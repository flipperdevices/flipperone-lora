//! Codec bindings: Codec2 and Opus, loaded at run time.
//!
//! Both libraries already ship on the device (`libcodec2` for the three LoRa
//! modes, `libopus` for the two GFSK ones) and neither has a stable Rust binding
//! worth the dependency, so they are called through `libloading`. A missing
//! library is a normal outcome: the modes that need it are unavailable and the app
//! says so, rather than failing at startup.

use std::path::PathBuf;

use libloading::{Library, Symbol};

/// Codec2 modes this application uses (`CODEC2_MODE_*` from `codec2.h`).
pub const CODEC2_MODE_3200: i32 = 0;
pub const CODEC2_MODE_1200: i32 = 5;
pub const CODEC2_MODE_450: i32 = 10;

/// What a codec can go wrong at.
#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    #[error("{0} is not available: {1}")]
    Unavailable(&'static str, String),
    #[error("codec2 refused mode {0}")]
    UnsupportedMode(i32),
    #[error("codec2: expected {expected} samples per frame, got {got}")]
    FrameSamples { expected: usize, got: usize },
    #[error("codec2: expected {expected} bytes per frame, got {got}")]
    FrameBytes { expected: usize, got: usize },
    #[error("opus: {0}")]
    Opus(String),
}

/// Where the Codec2 library was found, for the UI and the logs.
pub fn codec2_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(path) = std::env::var_os("CODEC2_LIB") {
        out.push(PathBuf::from(path));
    }
    // A vendored build (codec2-dev, which has the 450 mode) sits beside the app,
    // in the crate's own `vendor/codec2`, or in the aarch64 one a bundle carries.
    let mut roots: Vec<PathBuf> = Vec::new();
    // A bundle carries the library in APPDIR and beside the program.
    if let Some(dir) = std::env::var_os("APPDIR") {
        roots.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    if let Some(dir) = std::env::var_os("CARGO_MANIFEST_DIR") {
        roots.push(PathBuf::from(dir));
    }
    for root in &roots {
        for up in 0..4 {
            let Some(base) = (0..up).try_fold(root.as_path(), |acc, _| acc.parent()) else {
                break;
            };
            // A checked-out tree keeps the vendored library under `vendor/`; an
            // installed bundle keeps it next to the binary.
            for relative in [
                "usr/lib/codec2",
                "vendor/codec2/lib",
                "vendor/codec2-aarch64/lib",
                "../vendor/codec2/lib",
                "../ptt_radio/vendor/codec2/lib",
                "flipper_apps/ptt_radio/vendor/codec2/lib",
            ] {
                out.push(base.join(relative));
            }
        }
    }
    let mut vendored: Vec<PathBuf> = Vec::new();
    for dir in &out {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("libcodec2.so") {
                vendored.push(entry.path());
            }
        }
    }
    // A `.so` symlink resolves to the versioned file; either is loadable.
    vendored.sort();
    let mut out = vendored;
    // The system library last: it may lack the 450 bit/s mode, and the probe
    // reports that rather than hiding a working vendored build. The bare
    // `libcodec2.so` is the linker's name and is usually absent from a runtime
    // image, so the versioned names come first and the soname is only a fallback.
    out.push(PathBuf::from("libcodec2.so.1.2"));
    out.push(PathBuf::from("libcodec2.so.1.1"));
    out.push(PathBuf::from("libcodec2.so.1.0"));
    out.push(PathBuf::from("libcodec2.so"));
    out
}

/// A loaded Codec2 library plus one encoder/decoder state.
pub struct Codec2 {
    // Kept alive for as long as the state: dropping the library first would leave
    // the function pointers dangling.
    _library: Library,
    pub handle: *mut std::ffi::c_void,
    create: unsafe extern "C" fn(i32) -> *mut std::ffi::c_void,
    destroy: unsafe extern "C" fn(*mut std::ffi::c_void),
    samples_per_frame: unsafe extern "C" fn(*mut std::ffi::c_void) -> i32,
    bytes_per_frame: unsafe extern "C" fn(*mut std::ffi::c_void) -> i32,
    encode: unsafe extern "C" fn(*mut std::ffi::c_void, *mut u8, *const i16),
    decode: unsafe extern "C" fn(*mut std::ffi::c_void, *mut i16, *const u8),
    pub mode: i32,
    pub frame_samples: usize,
    pub frame_bytes: usize,
}

// The state pointer is only touched behind `&mut self`, and the library is
// immutable once loaded.
unsafe impl Send for Codec2 {}

impl Codec2 {
    /// Load Codec2 from the first place it is found and create one state.
    pub fn new(mode: i32) -> Result<Self, CodecError> {
        // Every candidate that was tried is reported, not just the last one: a
        // system library that loads but lacks the mode, followed by a bare name
        // that does not exist, used to report only the missing name and hide the
        // reason nothing worked.
        let mut attempts: Vec<String> = Vec::new();
        for candidate in codec2_candidates() {
            if candidate.is_absolute() && !candidate.exists() {
                attempts.push(format!("{}: not there", candidate.display()));
                continue;
            }
            let library = match unsafe { Library::new(&candidate) } {
                Ok(library) => library,
                Err(err) => {
                    attempts.push(format!("{}: {err}", candidate.display()));
                    continue;
                }
            };
            match Self::with_library(library, mode) {
                Ok(codec) => return Ok(codec),
                Err(CodecError::UnsupportedMode(_)) => {
                    attempts.push(format!(
                        "{}: loaded, but mode {mode} is not built in",
                        candidate.display()
                    ));
                    continue;
                }
                Err(err) => return Err(err),
            }
        }
        if attempts.is_empty() {
            attempts.push("no library was found".to_owned());
        }
        Err(CodecError::Unavailable("libcodec2", attempts.join("; ")))
    }

    fn with_library(library: Library, mode: i32) -> Result<Self, CodecError> {
        unsafe {
            let create: Symbol<unsafe extern "C" fn(i32) -> *mut std::ffi::c_void> =
                library.get(b"codec2_create\0").map_err(not_found)?;
            let destroy: Symbol<unsafe extern "C" fn(*mut std::ffi::c_void)> =
                library.get(b"codec2_destroy\0").map_err(not_found)?;
            let samples_per_frame: Symbol<unsafe extern "C" fn(*mut std::ffi::c_void) -> i32> =
                library
                    .get(b"codec2_samples_per_frame\0")
                    .map_err(not_found)?;
            let bytes_per_frame: Symbol<unsafe extern "C" fn(*mut std::ffi::c_void) -> i32> =
                library
                    .get(b"codec2_bytes_per_frame\0")
                    .map_err(not_found)?;
            let encode: Symbol<unsafe extern "C" fn(*mut std::ffi::c_void, *mut u8, *const i16)> =
                library.get(b"codec2_encode\0").map_err(not_found)?;
            let decode: Symbol<unsafe extern "C" fn(*mut std::ffi::c_void, *mut i16, *const u8)> =
                library.get(b"codec2_decode\0").map_err(not_found)?;

            // Copy the pointers out before the library is moved into the struct.
            let (create, destroy) = (*create, *destroy);
            let (samples_per_frame, bytes_per_frame) = (*samples_per_frame, *bytes_per_frame);
            let (encode, decode) = (*encode, *decode);

            let handle = create(mode);
            if handle.is_null() {
                return Err(CodecError::UnsupportedMode(mode));
            }
            let frame_samples = samples_per_frame(handle) as usize;
            let frame_bytes = bytes_per_frame(handle) as usize;
            Ok(Self {
                _library: library,
                handle,
                create,
                destroy,
                samples_per_frame,
                bytes_per_frame,
                encode,
                decode,
                mode,
                frame_samples,
                frame_bytes,
            })
        }
    }

    /// Encode one frame of `frame_samples` int16 samples.
    pub fn encode(&mut self, pcm: &[i16]) -> Result<Vec<u8>, CodecError> {
        if pcm.len() != self.frame_samples {
            return Err(CodecError::FrameSamples {
                expected: self.frame_samples,
                got: pcm.len(),
            });
        }
        let mut bits = vec![0u8; self.frame_bytes];
        unsafe { (self.encode)(self.handle, bits.as_mut_ptr(), pcm.as_ptr()) };
        Ok(bits)
    }

    /// Decode one frame into int16 samples.
    pub fn decode(&mut self, frame: &[u8]) -> Result<Vec<i16>, CodecError> {
        if frame.len() != self.frame_bytes {
            return Err(CodecError::FrameBytes {
                expected: self.frame_bytes,
                got: frame.len(),
            });
        }
        let mut out = vec![0i16; self.frame_samples];
        unsafe { (self.decode)(self.handle, out.as_mut_ptr(), frame.as_ptr()) };
        Ok(out)
    }

    /// A second state of the same mode, for the other direction.
    pub fn twin(&self) -> Result<Self, CodecError> {
        let library = codec2_candidates()
            .into_iter()
            .find_map(|path| unsafe { Library::new(&path).ok() })
            .ok_or_else(|| CodecError::Unavailable("libcodec2", "cannot reopen".into()))?;
        let mut other = Self::with_library(library, self.mode)?;
        // The fresh state was created by `create` above; nothing else to copy.
        other.reset();
        Ok(other)
    }

    fn reset(&mut self) {
        let _ = (self.samples_per_frame, self.bytes_per_frame, self.create);
    }
}

impl Drop for Codec2 {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.destroy)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

fn not_found(err: libloading::Error) -> CodecError {
    CodecError::Unavailable("libcodec2", err.to_string())
}

/// Whether the loaded Codec2 has the 450 bit/s mode (it needs codec2-dev).
pub fn codec2_supports_450() -> bool {
    Codec2::new(CODEC2_MODE_450).is_ok()
}

// ---------------------------------------------------------------------- Opus

const OPUS_APPLICATION_VOIP: i32 = 2048;
const OPUS_SET_BITRATE_REQUEST: i32 = 4002;
const OPUS_SET_INBAND_FEC_REQUEST: i32 = 4012;
const OPUS_SET_PACKET_LOSS_PERC_REQUEST: i32 = 4014;
const OPUS_SET_SIGNAL_REQUEST: i32 = 4024;
const OPUS_SIGNAL_VOICE: i32 = 3001;
const OPUS_RESET_STATE: i32 = 4028;

type OpusEncoderCreate = unsafe extern "C" fn(i32, i32, i32, *mut i32) -> *mut std::ffi::c_void;
type OpusEncoderDestroy = unsafe extern "C" fn(*mut std::ffi::c_void);
type OpusEncode = unsafe extern "C" fn(*mut std::ffi::c_void, *const i16, i32, *mut u8, i32) -> i32;
type OpusDecoderCreate = unsafe extern "C" fn(i32, i32, *mut i32) -> *mut std::ffi::c_void;
type OpusDecoderDestroy = unsafe extern "C" fn(*mut std::ffi::c_void);
type OpusDecode =
    unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, i32, *mut i16, i32, i32) -> i32;
type OpusCtl = unsafe extern "C" fn(*mut std::ffi::c_void, i32, ...) -> i32;

struct OpusLib {
    _library: Library,
    encoder_create: OpusEncoderCreate,
    encoder_destroy: OpusEncoderDestroy,
    encode: OpusEncode,
    decoder_create: OpusDecoderCreate,
    decoder_destroy: OpusDecoderDestroy,
    decode: OpusDecode,
    encoder_ctl: OpusCtl,
    decoder_ctl: OpusCtl,
}

fn load_opus() -> Result<OpusLib, CodecError> {
    let mut last = String::from("not found");
    for name in ["libopus.so.0", "libopus.so"] {
        let Ok(library) = (unsafe { Library::new(name) }) else {
            last = format!("cannot load {name}");
            continue;
        };
        unsafe {
            macro_rules! sym {
                ($name:literal) => {
                    match library.get($name) {
                        Ok(symbol) => *symbol,
                        Err(err) => return Err(CodecError::Unavailable("libopus", err.to_string())),
                    }
                };
            }
            let lib = OpusLib {
                encoder_create: sym!(b"opus_encoder_create\0"),
                encoder_destroy: sym!(b"opus_encoder_destroy\0"),
                encode: sym!(b"opus_encode\0"),
                decoder_create: sym!(b"opus_decoder_create\0"),
                decoder_destroy: sym!(b"opus_decoder_destroy\0"),
                decode: sym!(b"opus_decode\0"),
                encoder_ctl: sym!(b"opus_encoder_ctl\0"),
                decoder_ctl: sym!(b"opus_decoder_ctl\0"),
                _library: library,
            };
            return Ok(lib);
        }
    }
    Err(CodecError::Unavailable("libopus", last))
}

/// An Opus encoder at a fixed bit rate and frame size.
pub struct OpusEncoder {
    lib: OpusLib,
    state: *mut std::ffi::c_void,
    pub frame_samples: usize,
    pub frame_bytes: usize,
}

unsafe impl Send for OpusEncoder {}

impl OpusEncoder {
    /// `bitrate_bps` and `frame_ms` come from the mode table.
    pub fn new(bitrate_bps: u32, sample_rate: u32, frame_ms: u32) -> Result<Self, CodecError> {
        let lib = load_opus()?;
        let mut error = 0i32;
        let state = unsafe {
            (lib.encoder_create)(sample_rate as i32, 1, OPUS_APPLICATION_VOIP, &mut error)
        };
        if state.is_null() || error != 0 {
            return Err(CodecError::Opus(format!("encoder_create -> {error}")));
        }
        unsafe {
            (lib.encoder_ctl)(state, OPUS_SET_BITRATE_REQUEST, bitrate_bps as i32);
            (lib.encoder_ctl)(state, OPUS_SET_SIGNAL_REQUEST, OPUS_SIGNAL_VOICE);
            (lib.encoder_ctl)(state, OPUS_SET_INBAND_FEC_REQUEST, 1);
            (lib.encoder_ctl)(state, OPUS_SET_PACKET_LOSS_PERC_REQUEST, 10);
        }
        let frame_samples = (sample_rate as usize * frame_ms as usize) / 1000;
        Ok(Self {
            lib,
            state,
            frame_samples,
            frame_bytes: (bitrate_bps as usize * frame_ms as usize) / 8000,
        })
    }

    pub fn encode(&mut self, pcm: &[i16]) -> Result<Vec<u8>, CodecError> {
        if pcm.len() != self.frame_samples {
            return Err(CodecError::FrameSamples {
                expected: self.frame_samples,
                got: pcm.len(),
            });
        }
        let mut out = vec![0u8; self.frame_bytes + 64];
        let n = unsafe {
            (self.lib.encode)(
                self.state,
                pcm.as_ptr(),
                self.frame_samples as i32,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        if n < 0 {
            return Err(CodecError::Opus(format!("encode -> {n}")));
        }
        out.truncate(n as usize);
        Ok(out)
    }

    pub fn reset(&mut self) {
        unsafe { (self.lib.encoder_ctl)(self.state, OPUS_RESET_STATE) };
    }
}

impl Drop for OpusEncoder {
    fn drop(&mut self) {
        if !self.state.is_null() {
            unsafe { (self.lib.encoder_destroy)(self.state) };
            self.state = std::ptr::null_mut();
        }
    }
}

/// An Opus decoder, with packet-loss concealment and in-band FEC.
pub struct OpusDecoder {
    lib: OpusLib,
    state: *mut std::ffi::c_void,
    pub frame_samples: usize,
}

unsafe impl Send for OpusDecoder {}

impl OpusDecoder {
    pub fn new(sample_rate: u32, frame_ms: u32) -> Result<Self, CodecError> {
        let lib = load_opus()?;
        let mut error = 0i32;
        let state = unsafe { (lib.decoder_create)(sample_rate as i32, 1, &mut error) };
        if state.is_null() || error != 0 {
            return Err(CodecError::Opus(format!("decoder_create -> {error}")));
        }
        Ok(Self {
            lib,
            state,
            frame_samples: (sample_rate as usize * frame_ms as usize) / 1000,
        })
    }

    /// Decode a frame. `None` asks for packet-loss concealment; `fec` asks for the
    /// in-band copy of the *previous* frame instead of this one's audio.
    pub fn decode(&mut self, frame: Option<&[u8]>, fec: bool) -> Result<Vec<i16>, CodecError> {
        let mut out = vec![0i16; self.frame_samples];
        let (ptr, len) = match frame {
            Some(bytes) => (bytes.as_ptr(), bytes.len() as i32),
            None => (std::ptr::null(), 0),
        };
        let n = unsafe {
            (self.lib.decode)(
                self.state,
                ptr,
                len,
                out.as_mut_ptr(),
                self.frame_samples as i32,
                i32::from(fec),
            )
        };
        if n < 0 {
            return Err(CodecError::Opus(format!("decode -> {n}")));
        }
        out.truncate(n as usize);
        Ok(out)
    }

    pub fn reset(&mut self) {
        unsafe { (self.lib.decoder_ctl)(self.state, OPUS_RESET_STATE) };
    }
}

impl Drop for OpusDecoder {
    fn drop(&mut self) {
        if !self.state.is_null() {
            unsafe { (self.lib.decoder_destroy)(self.state) };
            self.state = std::ptr::null_mut();
        }
    }
}

/// Which codecs this machine can actually run, for the UI and the mode filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CodecSupport {
    pub codec2: bool,
    pub codec2_450: bool,
    pub opus: bool,
}

impl CodecSupport {
    /// Probe both libraries once, without keeping a state.
    pub fn probe() -> Self {
        let codec2 = Codec2::new(CODEC2_MODE_3200).is_ok();
        let codec2_450 = codec2 && Codec2::new(CODEC2_MODE_450).is_ok();
        let opus = load_opus().is_ok();
        Self {
            codec2,
            codec2_450,
            opus,
        }
    }

    /// Whether a mode of `codec` (and `codec_mode`) can run here.
    pub fn supports(&self, codec: crate::modes::Codec, codec_mode: i32) -> bool {
        match codec {
            crate::modes::Codec::Codec2 => {
                if codec_mode == CODEC2_MODE_450 {
                    self.codec2_450
                } else {
                    self.codec2
                }
            }
            crate::modes::Codec::Opus => self.opus,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_probe_does_not_panic_without_the_libraries() {
        let support = CodecSupport::probe();
        // Whatever the machine has, the probe answers; on this host all three are
        // expected but the assertion only needs the call to be safe.
        let _ = format!("{support:?}");
    }

    #[test]
    fn a_450_mode_is_only_reported_when_the_library_has_it() {
        let support = CodecSupport::probe();
        if support.codec2_450 {
            assert!(support.codec2);
        }
    }
}
