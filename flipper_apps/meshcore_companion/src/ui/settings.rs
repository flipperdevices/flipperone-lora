//! The node's settings, as meshcore-open lays them out.

use super::*;

pub(super) fn settings(m: &Model) -> Vec<(Item, Act)> {
    let name = m.me.as_ref().map_or(String::new(), |me| txt::fit(&me.name, 100));
    let radio = m.me.as_ref().map_or(String::new(), |me| format!("{:.3} SF{}", me.freq_khz as f64 / 1000.0, me.sf));
    let mut rows = vec![
        (item("Device Info"), Act::Go(View::DeviceInfo)),
        (with_outcome(item("Node Name").status(name), m, "name", "saved"), Act::Ask(Ask::Name)),
        (item("Radio Settings").status(radio), Act::Go(View::Radio)),
        (item("Radio Stats"), Act::Go(View::RadioStats)),
        (item("Location"), Act::Go(View::Location)),
        (item("Privacy Settings"), Act::Go(View::Privacy)),
        (item("Contact Settings"), Act::Go(View::AutoAdd)),
    ];
    if m.dev.as_ref().is_some_and(|d| d.firmware_code >= 14) {
        rows.push((item("Companion CLI"), Act::Go(View::NodeCli)));
    }
    rows.push((with_outcome(item("Zero Hop Advert"), m, "advert", "sent"), Act::Advert(false)));
    rows.push((with_outcome(item("Flood Advert"), m, "flood advert", "sent"), Act::Advert(true)));
    rows.push((with_outcome(item("Sync Time"), m, "time", "done"), Act::SyncTime));
    rows.push((with_outcome(item("Refresh Contacts"), m, "contacts", "done"), Act::RefreshContacts));
    rows.push((with_outcome(item("Reboot Device"), m, "reboot", "sent"), Act::Go(View::Confirm(Danger::Reboot))));
    rows
}

pub(super) fn radio(m: &Model, draft: Option<Draft>) -> Vec<(Item, Act)> {
    let Some(d) = draft else { return vec![(item("Not connected").dim(), Act::Back)] };
    let preset = presets::matching(d.freq_khz, d.bw_hz, d.sf, d.cr).map_or("Custom", |i| PRESETS[i].name);
    let bw = format!("{} kHz", d.bw_hz as f64 / 1000.0);
    let saved = match (m.outcome_of("radio"), m.outcome_of("power")) {
        (Some(Outcome::Failed), _) | (_, Some(Outcome::Failed)) => "failed",
        (Some(Outcome::Pending), _) | (_, Some(Outcome::Pending)) => "…",
        (Some(Outcome::Done), _) => "saved",
        _ => "",
    };
    vec![
        (item("Preset").range(txt::fit(preset, 120), false, false), Act::Preset),
        (item("Frequency").status(format!("{:.3} MHz", d.freq_khz as f64 / 1000.0)), Act::Ask(Ask::Frequency)),
        (item("Bandwidth").range(bw, d.bw_hz == BANDWIDTHS[0], d.bw_hz == BANDWIDTHS[9]), Act::Bandwidth),
        (item("Spreading Factor").range(format!("SF{}", d.sf), d.sf == 5, d.sf == 12), Act::Sf),
        (item("Coding Rate").range(format!("4/{}", d.cr), d.cr == 5, d.cr == 8), Act::Cr),
        (item("TX Power").range(format!("{} dBm", d.tx), d.tx == -9, d.tx == TX_LIMIT), Act::Tx),
        (item("Save").status(saved), Act::SaveRadio),
    ]
}

pub(super) fn location(m: &Model) -> Vec<(Item, Act)> {
    let (lat, lon) = m.me.as_ref().map_or((0, 0), |me| (me.lat, me.lon));
    let unset = lat == 0 && lon == 0;
    let show = |v: i32| if unset { "not set".to_string() } else { degrees(v) };
    vec![
        (with_outcome(item("Latitude").status(show(lat)), m, "position", "saved"), Act::Ask(Ask::Latitude)),
        (item("Longitude").status(show(lon)), Act::Ask(Ask::Longitude)),
    ]
}

pub(super) fn privacy(m: &Model) -> Vec<(Item, Act)> {
    let Some(me) = m.me.as_ref() else { return Vec::new() };
    let tele = |shift: u8| telemetry_label((me.telemetry >> shift) & 3);
    vec![
        (with_outcome(item("Advert Location").toggle(on_off(me.loc_policy != 0)), m, "other", "saved"), Act::LocPolicy),
        (item("Multi-ACKs").toggle(on_off(me.multi_acks != 0)), Act::MultiAcks),
        (item("Battery, status").range(tele(0), false, false), Act::Telemetry(0)),
        (item("My location").range(tele(2), false, false), Act::Telemetry(2)),
        (item("Sensor data").range(tele(4), false, false), Act::Telemetry(4)),
    ]
}

pub(super) fn auto_add(m: &Model) -> Vec<(Item, Act)> {
    let Some((config, hops)) = m.autoadd else { return vec![(item("Reading…").dim(), Act::None)] };
    let bit = |b: u8| on_off(config & b != 0);
    let hop_label = match hops {
        0 => "No limit".to_string(),
        1 => "1 (direct only)".to_string(),
        n => n.to_string(),
    };
    vec![
        (with_outcome(item("Add users").toggle(bit(autoadd::CHAT)), m, "autoadd", "saved"), Act::AutoBit(autoadd::CHAT)),
        (item("Add repeaters").toggle(bit(autoadd::REPEATER)), Act::AutoBit(autoadd::REPEATER)),
        (item("Add room servers").toggle(bit(autoadd::ROOM)), Act::AutoBit(autoadd::ROOM)),
        (item("Add sensors").toggle(bit(autoadd::SENSOR)), Act::AutoBit(autoadd::SENSOR)),
        (item("Overwrite oldest").toggle(bit(autoadd::OVERWRITE_OLDEST)), Act::AutoBit(autoadd::OVERWRITE_OLDEST)),
        (item("Hop limit").range(hop_label, hops == 0, hops == 64), Act::HopLimit),
    ]
}

pub(super) fn device_info(m: &Model) -> Page {
    let mut rows = Vec::new();
    if let Some(d) = m.dev.as_ref() {
        rows.push(heading(txt::fit(&d.model, 230), ""));
        rows.push(pair("Firmware", txt::fit(&d.version, 130)));
        rows.push(pair("Build Date", txt::fit(&d.build_date, 130)));
        rows.push(pair("Contacts", format!("{} / {}", m.contacts.len(), d.max_contacts)));
        rows.push(pair("Channels", format!("{} / {}", m.channels.len(), d.max_channels)));
    }
    if let Some(mv) = m.battery_mv.filter(|mv| *mv > 0) {
        rows.push(pair("Battery", format!("{:.2} V", mv as f64 / 1000.0)));
    }
    if let Some((used, total)) = m.storage_kb {
        rows.push(pair("Storage", format!("{used} / {total} KB")));
    }
    if let Some(up) = m.stats.uptime_s {
        rows.push(pair("Uptime", duration(up)));
    }
    if let Some(me) = m.me.as_ref() {
        rows.push(rule());
        rows.push(pair("Frequency", format!("{:.3} MHz", me.freq_khz as f64 / 1000.0)));
        rows.push(pair("Bandwidth", format!("{} kHz", me.bw_hz as f64 / 1000.0)));
        rows.push(pair("SF / CR", format!("SF{} 4/{}", me.sf, me.cr)));
        rows.push(pair("TX Power", format!("{} dBm", me.tx_power)));
        if let Some(nf) = m.stats.noise_floor {
            rows.push(pair("Noise Floor", format!("{nf} dBm")));
        }
        rows.push(pair("Airtime TX / RX", format!("{} / {} s", m.stats.tx_air_s, m.stats.rx_air_s)));
        rows.push(pair("Multi-ACKs", on_off(me.multi_acks != 0)));
        rows.push(pair("Advert Location", on_off(me.loc_policy != 0)));
        rows.push(rule());
        rows.push(text("Public Key"));
        rows.push(text(hex(&me.key[..16.min(me.key.len())])));
        rows.push(text(hex(me.key.get(16..).unwrap_or(&[]))));
    }
    if rows.is_empty() {
        rows.push(pair("Modem", link_status(&m.link)));
    }
    Page::detail(rows)
}

pub(super) fn radio_stats(m: &Model) -> Page {
    let s = &m.stats;
    Page::detail(vec![
        pair("Noise floor", s.noise_floor.map_or("…".into(), |n| format!("{n} dBm"))),
        pair("Last RSSI", format!("{} dBm", s.last_rssi)),
        pair("Last SNR", format!("{:.1} dB", s.last_snr)),
        pair("TX airtime (total)", format!("{} s", s.tx_air_s)),
        pair("RX airtime (total)", format!("{} s", s.rx_air_s)),
        pair("Packets heard", m.rx_packets.to_string()),
    ])
}
