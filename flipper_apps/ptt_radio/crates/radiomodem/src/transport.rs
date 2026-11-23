//! A serial port with a byte pump of its own.
//!
//! One reader thread turns bytes into frames and hands them to a callback; the
//! writer is behind a mutex so a request and a streamed payload cannot interleave
//! mid-frame. Configured for a raw 115200 8N1 link with no flow control and no
//! character translation, which is what a CDC ACM port wants.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::framing::{encode_frame, FrameDecoder, FrameError};

/// What the byte transport can fail at.
#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("cannot open {path}: {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("serial write failed: {0}")]
    Write(std::io::Error),
    #[error("serial port is not open")]
    Closed,
    #[error(transparent)]
    Frame(#[from] FrameError),
}

fn termios_configure(fd: i32) -> std::io::Result<()> {
    // `ioctl(TCGETS/TCSETS)` on a raw termios struct. Written out here rather than
    // taken from a crate: it is the whole of what a CDC port needs, and it keeps
    // the dependency list to the things that carry real weight.
    const TCGETS: std::ffi::c_ulong = 0x5401;
    const TCSETS: std::ffi::c_ulong = 0x5402;
    const NCCS: usize = 32;
    // Chosen so every write is a complete frame: no echo, no translation, no
    // signals, 8 bits, no parity, one stop bit, and reads return on the first byte.
    const CBAUD: u32 = 0o010017; // B115200
    const CS8: u32 = 0o000060;
    const CREAD: u32 = 0o000200;
    const CLOCAL: u32 = 0o004000;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Termios {
        c_iflag: u32,
        c_oflag: u32,
        c_cflag: u32,
        c_lflag: u32,
        c_line: u8,
        c_cc: [u8; NCCS],
        c_ispeed: u32,
        c_ospeed: u32,
    }

    #[repr(C)]
    struct Winsize {
        ws_row: u16,
        ws_col: u16,
        ws_xpixel: u16,
        ws_ypixel: u16,
    }

    extern "C" {
        fn ioctl(fd: std::ffi::c_int, request: std::ffi::c_ulong, ...) -> std::ffi::c_int;
    }

    let mut tio = Termios {
        c_iflag: 0,
        c_oflag: 0,
        c_cflag: CBAUD | CS8 | CREAD | CLOCAL,
        c_lflag: 0,
        c_line: 0,
        c_cc: [0; NCCS],
        c_ispeed: 115_200,
        c_ospeed: 115_200,
    };
    // VMIN = 0, VTIME = 1: a read returns as soon as a byte is there and gives
    // up after 100 ms of silence. Without the timeout the reader thread would
    // block in read() forever and close() could never join it.
    tio.c_cc[6] = 0; // VMIN
    tio.c_cc[5] = 1; // VTIME, in tenths of a second

    // SAFETY: `tio` is a valid termios struct for the lifetime of the call.
    let rc = unsafe { ioctl(fd, TCSETS, &tio as *const Termios) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let _ = TCGETS;
    let _ = std::mem::size_of::<Winsize>();
    Ok(())
}

type FrameCallback = Box<dyn FnMut(Vec<u8>) + Send>;

/// Bytes in, frames out, one writer.
pub struct SerialTransport {
    path: PathBuf,
    reader: Option<JoinHandle<()>>,
    writer: Arc<Mutex<Option<File>>>,
    stop: Arc<AtomicBool>,
    pub tx_frames: Arc<std::sync::atomic::AtomicU64>,
    pub rx_frames: Arc<std::sync::atomic::AtomicU64>,
    pub crc_errors: Arc<std::sync::atomic::AtomicU64>,
    /// Set once the reader thread saw an I/O error.
    pub failed: Arc<AtomicBool>,
}

impl SerialTransport {
    /// Open the port and start reading. Frames arrive on the callback thread.
    pub fn open(path: impl AsRef<Path>, on_frame: FrameCallback) -> Result<Self, TransportError> {
        let path = path.as_ref().to_path_buf();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(0)
            .open(&path)
            .map_err(|source| TransportError::Open {
                path: path.clone(),
                source,
            })?;
        termios_configure(file.as_raw_fd()).map_err(|source| TransportError::Open {
            path: path.clone(),
            source,
        })?;

        let writer = Arc::new(Mutex::new(Some(file.try_clone().map_err(|source| {
            TransportError::Open {
                path: path.clone(),
                source,
            }
        })?)));
        let stop = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let tx_frames = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let rx_frames = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let crc_errors = Arc::new(std::sync::atomic::AtomicU64::new(0));

        let reader_stop = Arc::clone(&stop);
        let reader_failed = Arc::clone(&failed);
        let reader_rx = Arc::clone(&rx_frames);
        let reader_crc = Arc::clone(&crc_errors);
        let mut on_frame = on_frame;
        let mut decoder = FrameDecoder::new();
        let mut port = file;

        let reader = std::thread::Builder::new()
            .name("radiomodem-rx".into())
            .spawn(move || {
                let mut buf = [0u8; 4096];
                while !reader_stop.load(Ordering::Relaxed) {
                    match port.read(&mut buf) {
                        // VTIME expiry, not end of stream.
                        Ok(0) => continue,
                        Ok(n) => {
                            for frame in decoder.feed(&buf[..n]) {
                                reader_rx.fetch_add(1, Ordering::Relaxed);
                                on_frame(frame);
                            }
                            reader_crc.store(u64::from(decoder.errors), Ordering::Relaxed);
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            reader_failed.store(true, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            })
            .map_err(|source| TransportError::Open {
                path: path.clone(),
                source,
            })?;

        Ok(Self {
            path,
            reader: Some(reader),
            writer,
            stop,
            tx_frames,
            rx_frames,
            crc_errors,
            failed,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Send one frame; returns once the kernel took it.
    pub fn send(&self, payload: &[u8]) -> Result<(), TransportError> {
        let frame = encode_frame(payload)?;
        let mut guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let file = guard.as_mut().ok_or(TransportError::Closed)?;
        file.write_all(&frame).map_err(TransportError::Write)?;
        self.tx_frames.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Wait until every byte written so far has left the host.
    pub fn drain(&self) {
        let guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = guard.as_ref() {
            let _ = file.sync_all();
        }
    }

    pub fn is_healthy(&self) -> bool {
        !self.failed.load(Ordering::SeqCst)
    }

    pub fn counters(&self) -> (u64, u64, u64) {
        (
            self.tx_frames.load(Ordering::Relaxed),
            self.rx_frames.load(Ordering::Relaxed),
            self.crc_errors.load(Ordering::Relaxed),
        )
    }

    /// Let the reader finish and drop the handle.
    pub fn close(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.reader.take() {
            let _ = handle.join();
        }
        let mut guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }
}

impl Drop for SerialTransport {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Wait for a predicate, polling; used by the client for its deadlines.
#[allow(dead_code)]
pub(crate) fn wait_until(deadline: Instant, mut ready: impl FnMut() -> bool) -> bool {
    let step = Duration::from_millis(2);
    loop {
        if ready() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(step.min(deadline.saturating_duration_since(Instant::now())));
    }
}
