//! The modem's mode, over its CLI port: which one it runs, and switching it. The mesh apps
//! have their own port code (radio_panel); this is the part PTT Radio needs as well.

use std::io;
use std::time::Duration;

/// The modem's modes, as its `mode` command names them.
pub const RAW: &str = "raw";

/// The CLI port of the radio modem on USB, by the name udev gives it.
#[cfg(target_os = "linux")]
pub fn cli_port() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/dev/serial/by-id")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().contains("Radio_Modem") && p.to_string_lossy().ends_with("-if02"))
}

#[cfg(not(target_os = "linux"))]
pub fn cli_port() -> Option<std::path::PathBuf> {
    None
}

/// Run `cmd` (`mode`, or `mode raw` to switch) on the modem's CLI and return what its
/// `Mode:` line says: `raw`, `meshcore`, `meshtastic`, with what the modem adds.
#[cfg(target_os = "linux")]
pub fn run(cmd: &str, within: Duration) -> io::Result<String> {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::time::Instant;

    let path = cli_port().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no radio modem"))?;
    let mut port = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open(path)?;
    let fd = port.as_raw_fd();
    // SAFETY: fd is open for the life of `port`, and termios is plain data.
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut t) != 0 {
            return Err(io::Error::last_os_error());
        }
        libc::cfmakeraw(&mut t);
        t.c_cc[libc::VMIN] = 0;
        t.c_cc[libc::VTIME] = 1;
        libc::cfsetspeed(&mut t, libc::B115200);
        if libc::tcsetattr(fd, libc::TCSANOW, &t) != 0 {
            return Err(io::Error::last_os_error());
        }
        libc::tcflush(fd, libc::TCIOFLUSH);
    }
    let mut buf = [0u8; 512];
    // a line half typed by someone else is cut off first
    port.write_all(b"\x03\r")?;
    let quiet = Instant::now();
    while quiet.elapsed() < Duration::from_millis(300) {
        let _ = port.read(&mut buf)?;
    }
    port.write_all(format!("{cmd}\r").as_bytes())?;
    let mut out = Vec::new();
    let asked = Instant::now();
    while asked.elapsed() < within {
        let n = port.read(&mut buf)?;
        out.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&out);
        if let Some(line) = text.lines().find(|l| l.starts_with("Mode") && text.contains(&format!("{l}\r\n"))) {
            return Ok(line.split_once(':').map_or(line, |(_, r)| r).trim().to_string());
        }
    }
    Err(io::Error::new(io::ErrorKind::TimedOut, "no answer from the modem's CLI"))
}

#[cfg(not(target_os = "linux"))]
pub fn run(_cmd: &str, _within: Duration) -> io::Result<String> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "the modem's CLI is looked for on the Flipper One only"))
}

/// The mode's name in a `Mode:` answer, "meshtastic (core 1 running)" being "meshtastic".
pub fn name(answer: &str) -> &str {
    answer.split_whitespace().next().unwrap_or(answer)
}

/// The mode as the apps' names have it, for a sentence: "Meshtastic", "the radio's".
pub fn app_name(mode: &str) -> &'static str {
    match name(mode) {
        "meshcore" => "MeshCore",
        "meshtastic" => "Meshtastic",
        _ => "another",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_answers_name_their_mode() {
        assert_eq!(name("meshtastic (core 1 running)"), "meshtastic");
        assert_eq!(name("raw"), RAW);
        assert_eq!(app_name("meshcore"), "MeshCore");
    }
}
