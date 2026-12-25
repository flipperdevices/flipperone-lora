//! The app's core: Meshtastic's client API, what the app knows of the node and the mesh,
//! and the link to the modem. None of it needs the panel, so it runs and is tested on a
//! PC as well, against a module on the bench.

pub mod link;
pub mod model;
pub mod proto;

pub mod text;

pub use radio_panel::{serial, unifont};
