//! What the Flipper One mesh apps share, none of it tied to the panel's framework: the radio
//! modem's USB ports and its CLI, text laid out for the panel in every script Unifont has,
//! and the way back through the pages. Plain Rust, so it builds and is tested on a PC as
//! well.

pub mod nav;
pub mod serial;
pub mod text;
pub mod unifont;
