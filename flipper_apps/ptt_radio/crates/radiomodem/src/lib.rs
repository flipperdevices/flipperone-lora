//! The radio modem's RPC, as a Rust crate.
//!
//! The device is a transparent USB <-> SX1262 bridge: it applies a configuration
//! it is given, transmits opaque payloads and reports what it received. This
//! crate is the wire: COBS + CRC-16 framing, the protobuf messages generated from
//! `protobuf/radio_modem.proto`, port discovery by USB interface, and a
//! request/response client with asynchronous events.
//!
//! ```no_run
//! use std::time::Duration;
//! use radiomodem::{ports, RadioModemClient};
//!
//! let path = ports::find_port(ports::PortKind::Rpc).expect("a radio modem");
//! let client = RadioModemClient::open(path)?;
//! let info = client.get_device_info(Duration::from_secs(2))?;
//! println!("firmware {} ({})", info.firmware_version, info.git_hash);
//! # Ok::<(), radiomodem::ClientError>(())
//! ```

pub mod client;
pub mod framing;
pub mod ports;
pub mod proto;
pub mod transport;

pub use client::{ClientError, DeviceError, RadioModemClient};
pub use framing::{crc16, FrameDecoder};
pub use proto::pb;
pub use transport::TransportError;

/// Default timeouts, one per request kind: the slower a reply is to produce on the
/// device, the longer the wait.
pub mod timeouts {
    use std::time::Duration;

    pub const INFO: Duration = Duration::from_secs(2);
    pub const CONFIG: Duration = Duration::from_secs(3);
    pub const SEND: Duration = Duration::from_secs(3);
    pub const STATS: Duration = Duration::from_secs(2);
    pub const PING: Duration = Duration::from_secs(1);
    pub const RESET: Duration = Duration::from_secs(5);
}
