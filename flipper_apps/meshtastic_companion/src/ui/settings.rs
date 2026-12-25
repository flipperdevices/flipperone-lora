//! The node's settings, as the web client groups them, and its administration.

use super::*;
use pb::config::PayloadVariant as C;

/// Regions the firmware has a frequency table for.
pub(super) const REGIONS: [(i32, &str); 25] = [
    (1, "US"),
    (2, "EU_433"),
    (3, "EU_868"),
    (4, "CN"),
    (5, "JP"),
    (6, "ANZ"),
    (7, "KR"),
    (8, "TW"),
    (9, "RU"),
    (10, "IN"),
    (11, "NZ_865"),
    (12, "TH"),
    (13, "LORA_24"),
    (14, "UA_433"),
    (15, "UA_868"),
    (16, "MY_433"),
    (17, "MY_919"),
    (18, "SG_923"),
    (19, "PH_433"),
    (21, "PH_915"),
    (22, "ANZ_433"),
    (23, "KZ_433"),
    (24, "KZ_863"),
    (25, "NP_865"),
    (26, "BR_902"),
];
/// Presets the firmware has parameters for, fastest-range first.
pub(super) const PRESETS: [(i32, &str); 8] = [
    (0, "Long Fast"),
    (7, "Long Moderate"),
    (9, "Long Turbo"),
    (3, "Medium Slow"),
    (4, "Medium Fast"),
    (5, "Short Slow"),
    (6, "Short Fast"),
    (8, "Short Turbo"),
];
pub(super) const ROLES: [(i32, &str); 11] = [
    (0, "Client"),
    (1, "Client Mute"),
    (8, "Client Hidden"),
    (12, "Client Base"),
    (5, "Tracker"),
    (6, "Sensor"),
    (7, "TAK"),
    (10, "TAK Tracker"),
    (9, "Lost And Found"),
    (2, "Router"),
    (11, "Router Late"),
];
pub(super) const REBROADCAST: [(i32, &str); 6] =
    [(0, "All"), (1, "All Skip Decoding"), (2, "Local Only"), (3, "Known Only"), (4, "None"), (5, "Core Portnums Only")];
pub(super) const GPS_MODES: [(i32, &str); 3] = [(0, "Disabled"), (1, "Enabled"), (2, "Not Present")];
pub(super) const NODEINFO_SECS: [u32; 5] = [3600, 10_800, 21_600, 43_200, 86_400];
pub(super) const POSITION_SECS: [u32; 9] = [60, 300, 900, 1800, 3600, 10_800, 21_600, 43_200, 86_400];

pub(super) fn label_of(list: &[(i32, &'static str)], v: i32) -> String {
    list.iter().find(|x| x.0 == v).map_or(format!("{v}"), |x| x.1.to_string())
}

/// Unset is how a node comes, and it does not transmit until a region is chosen; it is
/// not offered to go back to.
pub(super) fn region_name(v: i32) -> String {
    if v == 0 { "Unset".into() } else { label_of(&REGIONS, v) }
}

/// The next value of an enum list from `v`, `by` steps on, round from end to start.
pub(super) fn step_list(list: &[(i32, &str)], v: i32, by: i32) -> i32 {
    let at = list.iter().position(|x| x.0 == v).map_or(0, |i| i as i32 + by);
    list[at.rem_euclid(list.len() as i32) as usize].0
}

pub(super) fn step_secs(list: &[u32], v: u32, by: i32) -> u32 {
    let at = list.iter().position(|x| *x == v).map_or(0, |i| i as i32 + by);
    list[at.rem_euclid(list.len() as i32) as usize]
}

pub(super) fn settings(m: &Model) -> Vec<(Item, Act)> {
    let name = m.me().map_or(String::new(), |me| me.long_name.clone());
    let radio = m.lora().map_or(String::new(), |l| format!("{} {}", region_name(l.region), preset_name(l)));
    let role = m.metadata.as_ref().map_or(String::new(), |d| role_name(d.role));
    vec![
        (item("Device Info"), Act::Go(View::DeviceInfo)),
        (item("User").status(fit(&name)), Act::Go(View::User)),
        (item("LoRa").status(radio), Act::Go(View::Lora)),
        (item("Channels"), Act::Go(View::Channels)),
        (item("Device").status(role), Act::Go(View::Device)),
        (item("Position"), Act::Go(View::Position)),
        (item("Power"), Act::Go(View::Power)),
        (item("Security"), Act::Go(View::Security)),
        (item("Modules"), Act::Go(View::Modules)),
        (item("Administration"), Act::Go(View::Admin)),
    ]
}

pub(super) fn device_info(m: &Model) -> Page {
    let Some(me) = m.me() else { return Page::detail(vec![pair("Modem", link_status(&m.link))]) };
    let mut rows = vec![
        heading(txt::fit(&me.long_name, 230), ""),
        pair("Short name", me.short_name.clone()),
        pair("Node ID", format!("!{:08x}", me.num)),
    ];
    if let Some(d) = m.metadata.as_ref() {
        rows.push(pair("Firmware", txt::fit(d.firmware_version.trim_matches('"'), 130)));
        rows.push(pair("Hardware", txt::fit(&hw_name(d.hw_model), 130)));
        rows.push(pair("Role", role_name(d.role)));
    }
    if let Some(l) = m.lora() {
        rows.push(pair("Region", region_name(l.region)));
        rows.push(pair("Preset", preset_name(l)));
        rows.push(pair("TX power", if l.tx_power == 0 { "region max".into() } else { format!("{} dBm", l.tx_power) }));
        rows.push(pair("Hop limit", l.hop_limit.to_string()));
    }
    if let Some(s) = m.stats.as_ref() {
        rows.push(rule());
        rows.push(pair("Uptime", duration(s.uptime_seconds)));
        rows.push(pair("Channel util.", format!("{:.1}%", s.channel_utilization)));
        rows.push(pair("Air time TX", format!("{:.1}%", s.air_util_tx)));
        rows.push(pair("Nodes online", format!("{} / {}", s.num_online_nodes, s.num_total_nodes)));
        rows.push(pair("Packets TX / RX", format!("{} / {}", s.num_packets_tx, s.num_packets_rx)));
        rows.push(pair("RX bad / dupe", format!("{} / {}", s.num_packets_rx_bad, s.num_rx_dupe)));
        rows.push(pair("Relayed", s.num_tx_relay.to_string()));
        if s.noise_floor != 0 {
            rows.push(pair("Noise floor", format!("{} dBm", s.noise_floor)));
        }
    } else {
        rows.push(text("Counters come every 15 minutes").dim());
    }
    if let Some(key) = m.my_user.as_ref().map(|u| u.public_key.clone()).filter(|k| !k.is_empty()) {
        rows.push(rule());
        rows.push(text("Public key"));
        rows.extend(key_rows(&base64(&key)));
    }
    Page::detail(rows)
}

fn save_row() -> (Item, Act) {
    (item("Save").status("restarts the node").dim(), Act::Save)
}

pub(super) fn user(draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::User { long, short, unmessagable } = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    vec![
        (item("Long name").status(fit(long)), Act::Ask(Ask::LongName)),
        (item("Short name").status(short.clone()), Act::Ask(Ask::ShortName)),
        (item("Unmessageable").toggle(on_off(*unmessagable)), Act::Field(F::Unmessagable)),
        save_row(),
    ]
}

pub(super) fn lora(draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Config(C::Lora(l)) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    let tx = if l.tx_power == 0 { "max".to_string() } else { format!("{} dBm", l.tx_power) };
    let mut rows = vec![
        (item("Region").range(region_name(l.region), false, false), Act::Field(F::Region)),
        (item("Use preset").toggle(on_off(l.use_preset)), Act::Field(F::UsePreset)),
    ];
    if l.use_preset {
        rows.push((item("Preset").range(label_of(&PRESETS, l.modem_preset), false, false), Act::Field(F::Preset)));
    }
    rows.extend([
        (item("Hop limit").range(l.hop_limit.to_string(), l.hop_limit == 0, l.hop_limit == 7), Act::Field(F::HopLimit)),
        (item("TX power").range(tx, l.tx_power == 1, l.tx_power == TX_LIMIT), Act::Field(F::TxPower)),
        (item("Transmit").toggle(on_off(l.tx_enabled)), Act::Field(F::TxEnabled)),
        (item("Frequency slot").range(if l.channel_num == 0 { "auto".into() } else { l.channel_num.to_string() }, l.channel_num == 0, false), Act::Field(F::FreqSlot)),
        (item("RX boosted gain").toggle(on_off(l.sx126x_rx_boosted_gain)), Act::Field(F::RxBoost)),
        (item("Ignore MQTT").toggle(on_off(l.ignore_mqtt)), Act::Field(F::IgnoreMqtt)),
        (item("OK to MQTT").toggle(on_off(l.config_ok_to_mqtt)), Act::Field(F::OkToMqtt)),
        save_row(),
    ]);
    rows
}

pub(super) fn device(draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Config(C::Device(d)) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    vec![
        (item("Role").range(label_of(&ROLES, d.role), false, false), Act::Field(F::Role)),
        (item("Rebroadcast").range(label_of(&REBROADCAST, d.rebroadcast_mode), false, false), Act::Field(F::Rebroadcast)),
        (item("Node info every").range(interval(d.node_info_broadcast_secs), false, false), Act::Field(F::NodeInfoSecs)),
        save_row(),
    ]
}

pub(super) fn position(m: &Model, draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Config(C::Position(p)) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    let here = m.me().and_then(|me| me.position());
    let show = |v: Option<f64>| v.map_or("not set".to_string(), |v| format!("{v:.5}"));
    vec![
        (item("Broadcast every").range(interval(p.position_broadcast_secs), false, false), Act::Field(F::PosSecs)),
        (item("Smart position").toggle(on_off(p.position_broadcast_smart_enabled)), Act::Field(F::SmartPos)),
        (item("GPS").range(label_of(&GPS_MODES, p.gps_mode), false, false), Act::Field(F::GpsMode)),
        save_row(),
        (item("Fixed latitude").status(show(here.map(|h| h.0))), Act::Ask(Ask::Latitude)),
        (item("Fixed longitude").status(show(here.map(|h| h.1))), Act::Ask(Ask::Longitude)),
    ]
}

pub(super) fn power(draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Config(C::Power(p)) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    vec![(item("Power saving").toggle(on_off(p.is_power_saving)), Act::Field(F::PowerSaving)), save_row()]
}

pub(super) fn security(draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Config(C::Security(s)) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    let admins = s.admin_key.iter().filter(|k| !k.is_empty()).count();
    vec![
        (item("Public key").status(if s.public_key.is_empty() { "none" } else { "in Device Info" }).dim(), Act::Go(View::DeviceInfo)),
        (item("Admin keys").status(admins.to_string()).dim(), Act::None),
        (item("Serial console").status("needed by this app").dim(), Act::None),
        (item("Debug log API").toggle(on_off(s.debug_log_api_enabled)), Act::Field(F::DebugLog)),
        save_row(),
    ]
}

pub(super) fn admin(m: &Model) -> Vec<(Item, Act)> {
    let done = |notice: &str| if sent(m, notice) { "sent" } else { "" };
    vec![
        (item("Sync time").status(done("Time sent")), Act::SyncTime),
        (item("Send Node Info").status(done("Node info sent")), Act::BroadcastInfo),
        (item("Reboot").status(done("The node restarts")), Act::Go(View::Confirm(Danger::Reboot))),
        (item("Reset node database"), Act::Go(View::Confirm(Danger::ResetNodeDb))),
        (item("Factory reset settings"), Act::Go(View::Confirm(Danger::FactoryConfig))),
        (item("Factory reset everything"), Act::Go(View::Confirm(Danger::FactoryDevice))),
    ]
}
