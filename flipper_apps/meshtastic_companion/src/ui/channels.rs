//! Channels: the eight slots, each opening its chat, a channel's settings (from the chat's
//! menu), and adding one. A channel change is sent at once and needs no reboot.

use super::*;

pub(super) fn channels(m: &Model) -> Vec<(Item, Act)> {
    let mut rows: Vec<(Item, Act)> = m
        .active_channels()
        .iter()
        .map(|c| {
            let idx = c.index as u8;
            let role = if c.role == pb::channel::Role::Primary as i32 { "Primary" } else { "Secondary" };
            let key = c.settings.as_ref().map_or("No key", |s| key_kind(&s.psk));
            let chat = ChatId::Channel(idx);
            (item(fit(&m.channel_name(idx))).tag(role).status(unread_or(m.unread(chat), key.to_string())), Act::Go(View::Chat(chat)))
        })
        .collect();
    if m.channels.iter().any(|c| c.role == pb::channel::Role::Disabled as i32 && c.index > 0) {
        rows.push((item("Add Channel"), Act::AddChannel));
    }
    rows
}

/// Position sharing on a channel: off, an area, or precise.
pub(super) const PRECISION: [(u32, &str); 12] = [
    (0, "Off"),
    (10, "23 km"),
    (11, "12 km"),
    (12, "5.8 km"),
    (13, "2.9 km"),
    (14, "1.5 km"),
    (15, "700 m"),
    (16, "350 m"),
    (17, "200 m"),
    (18, "90 m"),
    (19, "50 m"),
    (32, "Precise"),
];

pub(super) fn channel(idx: u8, draft: &Draft) -> Vec<(Item, Act)> {
    let Draft::Channel(c) = draft else { return vec![(item("Not loaded").dim(), Act::Back)] };
    let s = c.settings.clone().unwrap_or_default();
    let precision = s.module_settings.as_ref().map_or(0, |ms| ms.position_precision);
    let precision = PRECISION.iter().find(|p| p.0 == precision).map_or("Custom", |p| p.1);
    let mut rows = vec![
        (item("Name").status(if s.name.is_empty() { "(preset)".into() } else { fit(&s.name) }), Act::Ask(Ask::ChannelName)),
        (item("Key").range(key_kind(&s.psk), false, false), Act::Field(F::ChKey)),
        (item("Position").range(precision, false, false), Act::Field(F::ChPrecision)),
        (item("MQTT uplink").toggle(on_off(s.uplink_enabled)), Act::Field(F::ChUplink)),
        (item("MQTT downlink").toggle(on_off(s.downlink_enabled)), Act::Field(F::ChDownlink)),
        (item("Save"), Act::Save),
        (item("Channel Info"), Act::Go(View::ChannelInfo(idx))),
    ];
    if c.role == pb::channel::Role::Secondary as i32 {
        rows.push((item("Delete Channel"), Act::Go(View::Confirm(Danger::DeleteChannel(idx)))));
    }
    rows
}

pub(super) fn channel_info(m: &Model, idx: u8) -> Page {
    let Some(c) = m.channels.iter().find(|c| c.index == i32::from(idx)) else { return Page::detail(vec![text("Channel is gone")]) };
    let s = c.settings.clone().unwrap_or_default();
    let n = m.chats.get(&ChatId::Channel(idx)).map_or(0, |c| c.msgs.len());
    let mut rows = vec![
        heading(txt::fit(&m.channel_name(idx), 230), ""),
        pair("Slot", idx.to_string()),
        pair("Role", if c.role == pb::channel::Role::Primary as i32 { "Primary" } else { "Secondary" }),
        pair("Encryption", key_kind(&s.psk)),
        pair("Messages", n.to_string()),
        rule(),
        text("PSK (base64)"),
    ];
    rows.extend(key_rows(&base64(&s.psk)));
    Page::detail(rows)
}

/// The key types a channel can be switched between: a new random key each time one is chosen.
pub(super) fn next_key(psk: &[u8], by: i32) -> Vec<u8> {
    let kinds = ["Default key", "AES-128", "AES-256", "No encryption"];
    let at = kinds.iter().position(|k| *k == key_kind(psk)).unwrap_or(0) as i32;
    match kinds[(at + by).rem_euclid(4) as usize] {
        "AES-128" => random_key(16),
        "AES-256" => random_key(32),
        "No encryption" => vec![0],
        _ => vec![1],
    }
}

pub(super) fn random_key(n: usize) -> Vec<u8> {
    let mut k = vec![0u8; n];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = std::io::Read::read_exact(&mut f, &mut k);
    }
    k
}
