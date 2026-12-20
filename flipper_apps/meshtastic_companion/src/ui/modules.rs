//! Modules: the ones the modem can run, each with its main settings.

use super::*;
use pb::module_config::PayloadVariant as M;

const MODULES: [(Mod, &str, u32); 4] = [
    (Mod::RangeTest, "Range Test", 0x10),
    (Mod::Telemetry, "Telemetry", 0x20),
    (Mod::NeighborInfo, "Neighbor Info", 0x200),
    (Mod::StoreForward, "Store & Forward", 0x8),
];
pub(super) const SENDER_SECS: [u32; 7] = [0, 15, 30, 60, 300, 900, 3600];
pub(super) const TELEMETRY_SECS: [u32; 6] = [900, 1800, 3600, 10_800, 21_600, 43_200];
pub(super) const NEIGHBOR_SECS: [u32; 4] = [14_400, 21_600, 43_200, 86_400];

pub(super) fn module_of(m: &Model, md: Mod) -> Option<M> {
    m.modules
        .iter()
        .find(|v| matches!((md, v), (Mod::RangeTest, M::RangeTest(_)) | (Mod::Telemetry, M::Telemetry(_)) | (Mod::NeighborInfo, M::NeighborInfo(_)) | (Mod::StoreForward, M::StoreForward(_))))
        .cloned()
}

fn enabled(v: &M) -> bool {
    match v {
        M::RangeTest(c) => c.enabled,
        M::Telemetry(c) => c.device_telemetry_enabled,
        M::NeighborInfo(c) => c.enabled,
        M::StoreForward(c) => c.enabled,
        _ => false,
    }
}

/// Left out of the modem's Meshtastic build (`MESHTASTIC_EXCLUDE_*` in the firmware's
/// CMakeLists.txt) although its metadata does not say so: range test, store and forward,
/// neighbour info.
const NOT_BUILT: u32 = 0x10 | 0x8 | 0x200;

pub(super) fn modules(m: &Model) -> Vec<(Item, Act)> {
    let excluded = m.metadata.as_ref().map_or(0, |d| d.excluded_modules) | NOT_BUILT;
    MODULES
        .iter()
        .filter(|(_, _, bit)| excluded & bit == 0)
        .filter_map(|(md, name, _)| module_of(m, *md).map(|v| (item(*name).status(on_off(enabled(&v))), Act::Go(View::Module(*md)))))
        .collect()
}

pub(super) fn module(draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Module(v) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    let save = (item("Save").status("restarts the node").dim(), Act::Save);
    match v {
        M::RangeTest(c) => vec![
            (item("Enabled").toggle(on_off(c.enabled)), Act::Field(F::ModEnabled)),
            (item("Send every").range(if c.sender == 0 { "off".into() } else { interval(c.sender) }, false, false), Act::Field(F::RangeSender)),
            save,
        ],
        M::Telemetry(c) => vec![
            (item("Broadcast metrics").toggle(on_off(c.device_telemetry_enabled)), Act::Field(F::TeleDevice)),
            (item("Every").range(interval(c.device_update_interval), false, false), Act::Field(F::TeleInterval)),
            save,
        ],
        M::NeighborInfo(c) => vec![
            (item("Enabled").toggle(on_off(c.enabled)), Act::Field(F::ModEnabled)),
            (item("Every").range(interval(c.update_interval), false, false), Act::Field(F::NeighborInterval)),
            (item("Over LoRa").toggle(on_off(c.transmit_over_lora)), Act::Field(F::NeighborLora)),
            save,
        ],
        M::StoreForward(c) => vec![
            (item("Enabled").toggle(on_off(c.enabled)), Act::Field(F::ModEnabled)),
            (item("Heartbeat").toggle(on_off(c.heartbeat)), Act::Field(F::SfHeartbeat)),
            save,
        ],
        _ => vec![(item("Not offered").dim(), Act::Back)],
    }
}
