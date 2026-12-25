//! The modem's USB serial ports: found by their interface number, opened raw, read with
//! a timeout. On the Flipper One through termios; on a PC, for testing the core against
//! a module on the bench, through the serialport crate.

use std::io;
use std::time::Duration;

/// The modem's CLI (interface 2) and mesh console (interface 4).
pub struct Ports {
    pub cli: String,
    pub mesh: String,
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Ports;
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::time::Duration;

    pub fn find() -> Option<Ports> {
        let (mut cli, mut mesh) = (None, None);
        for entry in std::fs::read_dir("/dev/serial/by-id").ok()?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.contains("Radio_Modem") {
                continue;
            }
            let path = entry.path().to_string_lossy().into_owned();
            if name.ends_with("-if02") {
                cli = Some(path);
            } else if name.ends_with("-if04") {
                mesh = Some(path);
            }
        }
        Some(Ports { cli: cli?, mesh: mesh? })
    }

    pub struct Port(File);

    impl Port {
        pub fn open(path: &str) -> io::Result<Port> {
            let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open(path)?;
            let fd = file.as_raw_fd();
            // SAFETY: fd is open for the life of `file`, and termios is plain data.
            unsafe {
                let mut t: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(fd, &mut t) != 0 {
                    return Err(io::Error::last_os_error());
                }
                libc::cfmakeraw(&mut t);
                t.c_cc[libc::VMIN] = 0;
                t.c_cc[libc::VTIME] = 0;
                libc::cfsetspeed(&mut t, libc::B115200);
                if libc::tcsetattr(fd, libc::TCSANOW, &t) != 0 {
                    return Err(io::Error::last_os_error());
                }
                libc::tcflush(fd, libc::TCIOFLUSH);
            }
            Ok(Port(file))
        }

        pub fn read(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
            let mut p = libc::pollfd { fd: self.0.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one pollfd, valid for the call.
            let n = unsafe { libc::poll(&mut p, 1, timeout.as_millis() as i32) };
            if n < 0 {
                let e = io::Error::last_os_error();
                return if e.kind() == io::ErrorKind::Interrupted { Ok(0) } else { Err(e) };
            }
            if p.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
                return Err(super::gone());
            }
            if n == 0 {
                return Ok(0);
            }
            match self.0.read(buf)? {
                0 => Err(super::gone()),
                got => Ok(got),
            }
        }

        pub fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
            self.0.write_all(data)
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::Ports;
    use serialport::{SerialPort, SerialPortType};
    use std::io::{self, Read, Write};
    use std::time::Duration;

    /// `MESHCORE_CLI` and `MESHCORE_MESH` name the ports; otherwise the modem is looked
    /// for by its USB IDs.
    pub fn find() -> Option<Ports> {
        if let (Ok(cli), Ok(mesh)) = (std::env::var("MESHCORE_CLI"), std::env::var("MESHCORE_MESH")) {
            return Some(Ports { cli, mesh });
        }
        let (mut cli, mut mesh) = (None, None);
        for p in serialport::available_ports().ok()? {
            if let SerialPortType::UsbPort(u) = &p.port_type {
                if u.vid == 0x37c1 && u.pid == 0xf132 {
                    match u.interface {
                        Some(2) => cli = Some(p.port_name.clone()),
                        Some(4) => mesh = Some(p.port_name.clone()),
                        _ => {}
                    }
                }
            }
        }
        Some(Ports { cli: cli?, mesh: mesh? })
    }

    pub struct Port(Box<dyn SerialPort>);

    impl Port {
        pub fn open(path: &str) -> io::Result<Port> {
            let mut p = serialport::new(path, 115_200).timeout(Duration::from_millis(50)).open()?;
            p.write_data_terminal_ready(true)?;
            let _ = p.clear(serialport::ClearBuffer::All);
            Ok(Port(p))
        }

        pub fn read(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
            self.0.set_timeout(timeout)?;
            match self.0.read(buf) {
                Ok(0) => Err(super::gone()),
                Ok(n) => Ok(n),
                Err(e) if e.kind() == io::ErrorKind::TimedOut => Ok(0),
                Err(e) => Err(e),
            }
        }

        pub fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
            self.0.write_all(data)?;
            self.0.flush()
        }
    }
}

pub use imp::{find, Port};

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "modem gone")
}

/// Run `cmd` on the modem's CLI and return what its `Mode:` line says.
pub fn cli_mode(path: &str, cmd: &str, within: Duration) -> io::Result<String> {
    let mut port = Port::open(path)?;
    port.write_all(b"\x03\r")?;
    let mut buf = [0u8; 512];
    let quiet = std::time::Instant::now();
    while quiet.elapsed() < Duration::from_millis(300) {
        port.read(&mut buf, Duration::from_millis(50))?;
    }
    port.write_all(format!("{cmd}\r").as_bytes())?;
    let mut out = Vec::new();
    let asked = std::time::Instant::now();
    while asked.elapsed() < within {
        let n = port.read(&mut buf, Duration::from_millis(100))?;
        out.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&out);
        if let Some(line) = text.lines().find(|l| l.starts_with("Mode") && text.contains(&format!("{l}\r\n"))) {
            return Ok(line.split_once(':').map_or(line, |(_, r)| r).trim().to_string());
        }
    }
    Err(io::Error::new(io::ErrorKind::TimedOut, "no answer from the CLI"))
}
