//! The app's only log channel.
//!
//! A hosted app's stderr is a socket flipctl does not forward to the journal, so
//! `eprintln!` from here is invisible on the device. A file is the only channel that
//! survives: `tail -f ~/pttradio.log` while pressing keys.

use std::io::Write;
use std::path::PathBuf;

/// Append a line to `$PTTRADIO_LOG`, or `$HOME/pttradio.log` when it is not set.
pub fn log(message: &str) {
    let path = std::env::var_os("PTTRADIO_LOG")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join("pttradio.log")));
    let Some(path) = path else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{message}");
    }
}
