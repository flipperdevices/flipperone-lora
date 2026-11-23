//! Bisect the configuration the device refuses.
//!
//! The panel reports one line, the device answers with a status code, and the
//! difference between "the config is wrong" and "the modem is wedged" is only
//! visible by applying the pieces separately. This does that and prints each answer.

use std::path::PathBuf;

use pttradio_core::{config, ModeTable, Radio};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path: Option<PathBuf> = std::env::args().nth(1).map(PathBuf::from);
    let root = config::load(path.as_deref())?;
    let table = ModeTable::from_config(&root)?;
    let radio = Radio::connect(None)?;
    let mode = table.modes.first().cloned().ok_or("no modes")?;

    println!("--- device as found:");
    match radio.config() {
        Some(cfg) => println!(
            "    freq={} power={} modulation={:?}",
            cfg.frequency, cfg.tx_power, cfg.modulation
        ),
        None => println!("    (no config read)"),
    }

    // 1. the mode's own config, no overrides
    let bare = mode.radio_config(None, None);
    println!(
        "--- bare mode config: {:?}",
        radio
            .set_config(bare)
            .map(|_| "OK")
            .map_err(|e| e.to_string())
    );

    // 2. with the config's frequency
    let with_freq = mode.radio_config(Some(root.radio_defaults.frequency_hz), None);
    println!(
        "--- + freq {}: {:?}",
        root.radio_defaults.frequency_hz,
        radio
            .set_config(with_freq)
            .map(|_| "OK")
            .map_err(|e| e.to_string())
    );

    // 3. with the config's power as well
    let full = mode.radio_config(
        Some(root.radio_defaults.frequency_hz),
        Some(root.radio_defaults.tx_power_dbm),
    );
    println!(
        "--- + power {}: {:?}",
        root.radio_defaults.tx_power_dbm,
        radio
            .set_config(full)
            .map(|_| "OK")
            .map_err(|e| e.to_string())
    );

    // 4. what the device holds now
    println!("--- after:");
    match radio.config() {
        Some(cfg) => println!(
            "    freq={} power={} modulation={:?}",
            cfg.frequency, cfg.tx_power, cfg.modulation
        ),
        None => println!("    (no config read)"),
    }
    Ok(())
}
