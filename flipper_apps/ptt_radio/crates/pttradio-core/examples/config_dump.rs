//! Print the config the app sends, field by field, so the one the device rejects
//! can be compared against `sx1262_config_validate`.
//!
//! The proto carries only what the board fixes for itself: the PA, the TCXO and the
//! fallback mode belong to the firmware, not to the host.

use std::path::PathBuf;

use pttradio_core::{config, ModeTable};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path: Option<PathBuf> = std::env::args().nth(1).map(PathBuf::from);
    let root = config::load(path.as_deref())?;
    let table = ModeTable::from_config(&root)?;

    for mode in &table.modes {
        let cfg = mode.radio_config(
            Some(root.radio_defaults.frequency_hz),
            Some(root.radio_defaults.tx_power_dbm),
        );
        println!("=== {}", mode.name);
        println!("{cfg:#?}");
    }
    Ok(())
}
