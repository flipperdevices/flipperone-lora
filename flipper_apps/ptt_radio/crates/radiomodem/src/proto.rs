//! Protobuf messages of the radio modem RPC.
//!
//! Included from `build.rs`, which compiles the shared
//! `protobuf/radio_modem.proto` with prost.
//! The module path carries the proto package (`flipperone.radio_modem`), so the
//! types are reachable as [`pb::flipperone::radio_modem`].

pub mod pb {
    /// The generated types, as prost lays them out: one module per proto package.
    #[allow(clippy::all)]
    pub mod flipperone {
        #[allow(clippy::all)]
        pub mod radio_modem {
            include!(concat!(env!("OUT_DIR"), "/flipperone.radio_modem.rs"));
        }
    }
}

pub use pb::flipperone::radio_modem::*;

/// The proto `Event` oneof, named for brevity in match arms.
pub type EventKind = event::Event;
/// The proto `Request` oneof.
pub type RequestKind = request::Request;
/// The proto `Response` oneof.
pub type ResponseKind = response::Response;
/// The proto `Status` enum (`STATUS_OK`, `STATUS_BUSY`, ...), re-exported.
pub use pb::flipperone::radio_modem::Status;

/// `Status::OK`, the only value a successful response carries.
pub const STATUS_OK: i32 = Status::Ok as i32;

/// The proto enum's own name for a status value (`STATUS_INVALID_PARAMETER`),
/// which is what the device's error strings are written against.
pub fn status_name(status: i32) -> String {
    match Status::try_from(status) {
        Ok(Status::Ok) => "STATUS_OK".to_owned(),
        Ok(Status::Error) => "STATUS_ERROR".to_owned(),
        Ok(Status::InvalidParameter) => "STATUS_INVALID_PARAMETER".to_owned(),
        Ok(Status::Busy) => "STATUS_BUSY".to_owned(),
        Ok(Status::Timeout) => "STATUS_TIMEOUT".to_owned(),
        Ok(Status::Unsupported) => "STATUS_UNSUPPORTED".to_owned(),
        Ok(Status::RadioError) => "STATUS_RADIO_ERROR".to_owned(),
        Err(_) => format!("STATUS_{status}"),
    }
}
