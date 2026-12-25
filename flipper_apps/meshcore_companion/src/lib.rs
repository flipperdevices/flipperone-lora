//! The app's core: the companion protocol, what the app knows of the node, the link to
//! the modem and the text the panel shows. None of it needs the panel, so it runs and is
//! tested on a PC as well, against a module on the bench.

pub mod link;
pub mod model;
pub mod presets;
pub mod proto;
pub mod text;

pub use radio_panel::{serial, unifont};
