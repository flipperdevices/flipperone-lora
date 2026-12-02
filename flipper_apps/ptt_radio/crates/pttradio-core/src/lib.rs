//! The PTT voice radio, as a library: modes, packets, codecs, the link.
//!
//! The radio itself is the `radiomodem` crate; this crate is everything above it,
//! and the only thing a UI needs to touch.

pub mod airtime;
pub mod audio;
pub mod codec;
pub mod config;
pub mod dsp;
pub mod link;
pub mod modes;
pub mod packet;
pub mod radio;
pub mod radio_config;
pub mod recorder;
pub mod resample;

pub use audio::{AudioBackend, AudioError, BackendKind, Levels, NullBackend};
pub use codec::{CodecSupport, CODEC2_MODE_450};
pub use config::ConfigError;
pub use link::{Link, LinkConfig, LinkError, LinkStats};
pub use modes::{table_text, Codec, ModeSpec, ModeTable};
pub use radio::{DeviceInfo, Limits, Radio, RadioError};
pub use radiomodem::{ClientError, DeviceError, TransportError};
