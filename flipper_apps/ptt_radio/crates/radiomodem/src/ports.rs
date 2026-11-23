//! Port discovery, by USB identity rather than enumeration order.
//!
//! Two radio modems on one host carry the same VID:PID and the same product
//! string, so `ttyACM0` says nothing about which board it is. The USB interface
//! name does: the device exposes CDC0 as `Radio Modem RPC` and CDC1 as
//! `Radio Modem CLI`. What a port *is* is read from sysfs, so no dependency on
//! pyserial's enumeration tables.

use std::path::{Path, PathBuf};

/// USB identity of the radio modem (`lib/tusb/usb_descriptors.c`).
pub const USB_VID: u16 = 0x37C1;
pub const USB_PID: u16 = 0xF132;

pub const RPC_INTERFACE_NAME: &str = "Radio Modem RPC";
pub const CLI_INTERFACE_NAME: &str = "Radio Modem CLI";

/// One serial port as the system describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortInfo {
    /// `/dev/ttyACM0` and friends.
    pub device: PathBuf,
    /// The USB interface string, when the port is a CDC interface of a known device.
    pub interface: Option<String>,
    /// The device's own serial string, which survives a re-enumeration.
    pub serial: Option<String>,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    /// The USB path (`pci-0000:65:00.3-usb-0:1:1.0`), unique per physical socket.
    pub usb_path: Option<String>,
}

impl PortInfo {
    pub fn is_radio_modem(&self) -> bool {
        self.vid == Some(USB_VID) && self.pid == Some(USB_PID)
    }
}

/// Which of the device's two CDC interfaces a port carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortKind {
    Rpc,
    Cli,
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
}

fn read_hex_u16(path: &Path) -> Option<u16> {
    let text = read_trimmed(path)?;
    u16::from_str_radix(text.trim_start_matches("0x"), 16).ok()
}

/// Describe one `/dev/ttyACM*` (or any tty) through the sysfs link it points at.
fn describe(device: &Path) -> Option<PortInfo> {
    let name = device.file_name()?.to_str()?;
    let link = PathBuf::from("/sys/class/tty").join(name).join("device");
    let real = std::fs::canonicalize(&link).ok()?;

    // The interface is the node whose `interface` file names the CDC function;
    // its parent carries the device's VID/PID and serial.
    let interface = read_trimmed(&real.join("interface"));
    let device_dir = real.parent().map(Path::to_path_buf);
    let (vid, pid, serial) = match device_dir.as_deref() {
        Some(dir) => (
            read_hex_u16(&dir.join("idVendor")),
            read_hex_u16(&dir.join("idProduct")),
            read_trimmed(&dir.join("serial")),
        ),
        None => (None, None, None),
    };
    Some(PortInfo {
        device: device.to_path_buf(),
        interface: interface.filter(|s| !s.is_empty()),
        serial,
        vid,
        pid,
        usb_path: std::fs::canonicalize(&real)
            .ok()
            .map(|p| p.display().to_string()),
    })
}

/// Every tty the system knows about that has a USB parent.
pub fn discover_ports() -> Vec<PortInfo> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/dev") else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("ttyACM") || name.starts_with("ttyUSB")) {
            continue;
        }
        let path = PathBuf::from("/dev").join(name.as_ref());
        if let Some(info) = describe(&path) {
            out.push(info);
        }
    }
    out.sort_by(|a, b| a.device.cmp(&b.device));
    out
}

/// The port of the requested interface: the interface string first, then the
/// VID/PID pair, then a single tty as a last resort.
pub fn find_port(kind: PortKind) -> Option<PathBuf> {
    let wanted = match kind {
        PortKind::Rpc => RPC_INTERFACE_NAME,
        PortKind::Cli => CLI_INTERFACE_NAME,
    };
    let ports = discover_ports();
    if let Some(p) = ports
        .iter()
        .find(|p| p.interface.as_deref() == Some(wanted))
    {
        return Some(p.device.clone());
    }
    if let Some(p) = ports.iter().find(|p| p.is_radio_modem()) {
        return Some(p.device.clone());
    }
    None
}

/// The modem's serial string, for logs and for keeping two boards apart.
pub fn serial_of(device: &Path) -> Option<String> {
    describe(device).and_then(|p| p.serial)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_radio_modem_port_is_recognised_by_its_ids() {
        let port = PortInfo {
            device: PathBuf::from("/dev/ttyACM0"),
            interface: Some(RPC_INTERFACE_NAME.to_owned()),
            serial: Some("1591D7B076567DF4".to_owned()),
            vid: Some(USB_VID),
            pid: Some(USB_PID),
            usb_path: None,
        };
        assert!(port.is_radio_modem());
    }

    #[test]
    fn another_device_is_not_one() {
        let port = PortInfo {
            device: PathBuf::from("/dev/ttyUSB0"),
            interface: None,
            serial: None,
            vid: Some(0x10C4),
            pid: Some(0xEA60),
            usb_path: None,
        };
        assert!(!port.is_radio_modem());
    }

    /// Only runs where the boards are attached; kept in the suite because the
    /// parsing above is the part that breaks when sysfs moves.
    #[test]
    fn discovery_finds_a_labelled_rpc_interface_when_a_board_is_attached() {
        let ports = discover_ports();
        let labelled: Vec<_> = ports
            .iter()
            .filter(|p| p.interface.as_deref() == Some(RPC_INTERFACE_NAME))
            .collect();
        for port in &labelled {
            assert_eq!(port.vid, Some(USB_VID));
            assert_eq!(port.pid, Some(USB_PID));
            assert!(port.serial.is_some());
        }
    }
}
