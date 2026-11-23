//! Recording decoded RX audio to a WAV file.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The rate every backend and the recorder share.
pub const RECORD_RATE: u32 = 48_000;

/// A 16-bit mono WAV writer that fixes its header up as it closes.
pub struct WavRecorder {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    frames: u32,
    started: bool,
}

impl WavRecorder {
    /// Create the file (and its directories) and write a zeroed header.
    pub fn create(path: impl AsRef<Path>, rate: u32) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(&path)?;
        let mut writer = BufWriter::new(file);
        write_header(&mut writer, rate, 0)?;
        Ok(Self {
            path,
            writer: Some(writer),
            frames: 0,
            started: false,
        })
    }

    pub fn start(&mut self) {
        self.started = true;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Append one block of decoded audio.
    pub fn write(&mut self, pcm: &[i16]) {
        if !self.started || pcm.is_empty() {
            return;
        }
        let Some(writer) = self.writer.as_mut() else {
            return;
        };
        let mut bytes = Vec::with_capacity(pcm.len() * 2);
        for sample in pcm {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        if writer.write_all(&bytes).is_ok() {
            self.frames += pcm.len() as u32;
        }
    }

    /// Write the final sizes into the header and flush.
    pub fn close(&mut self) {
        if let Some(mut writer) = self.writer.take() {
            let _ = writer.flush();
            // The header is at the start: go back and fill in the sizes.
            let data_bytes = self.frames * 2;
            if let Ok(file) = writer.get_mut().try_clone() {
                let mut sized = file;
                let _ = sized.seek(SeekFrom::Start(0));
                let _ = write_header(&mut sized, RECORD_RATE, data_bytes as u32);
                let _ = sized.flush();
            }
        }
    }
}

impl Drop for WavRecorder {
    fn drop(&mut self) {
        self.close();
    }
}

/// A canonical 44-byte PCM WAV header.
fn write_header(writer: &mut impl Write, rate: u32, data_bytes: u32) -> std::io::Result<()> {
    let channels: u16 = 1;
    let bits: u16 = 16;
    let byte_rate = rate * u32::from(channels) * u32::from(bits) / 8;
    let block_align = channels * bits / 8;
    let riff_size = 36 + data_bytes;

    writer.write_all(b"RIFF")?;
    writer.write_all(&riff_size.to_le_bytes())?;
    writer.write_all(b"WAVE")?;
    writer.write_all(b"fmt ")?;
    writer.write_all(&16u32.to_le_bytes())?;
    writer.write_all(&1u16.to_le_bytes())?; // PCM
    writer.write_all(&channels.to_le_bytes())?;
    writer.write_all(&rate.to_le_bytes())?;
    writer.write_all(&byte_rate.to_le_bytes())?;
    writer.write_all(&block_align.to_le_bytes())?;
    writer.write_all(&bits.to_le_bytes())?;
    writer.write_all(b"data")?;
    writer.write_all(&data_bytes.to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn the_wav_header_describes_48k_mono_16_bit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rx/decoded.wav");
        {
            let mut recorder = WavRecorder::create(&path, RECORD_RATE).unwrap();
            recorder.start();
            recorder.write(&[1, -1, 2, -2]);
            recorder.close();
        }
        let mut file = File::open(&path).unwrap();
        let mut header = vec![0u8; 44];
        file.read_exact(&mut header).unwrap();
        assert_eq!(&header[0..4], b"RIFF");
        assert_eq!(&header[8..12], b"WAVE");
        assert_eq!(&header[36..40], b"data");
        // 4 frames of 2 bytes each.
        let data_bytes = u32::from_le_bytes([header[40], header[41], header[42], header[43]]);
        assert_eq!(data_bytes, 8);
        let rate = u32::from_le_bytes([header[24], header[25], header[26], header[27]]);
        assert_eq!(rate, 48_000);
        let channels = u16::from_le_bytes([header[22], header[23]]);
        assert_eq!(channels, 1);
        assert_eq!(file.metadata().unwrap().len(), 44 + 8);
    }

    #[test]
    fn writing_before_start_records_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("idle.wav");
        let mut recorder = WavRecorder::create(&path, RECORD_RATE).unwrap();
        recorder.write(&[1, 2, 3]);
        recorder.close();
        // A header-only file: 44 bytes, no data.
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 44);
    }
}
