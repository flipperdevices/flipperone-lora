//! Helpers the pages share: fitting text to the panel, names of enums, times and statuses.

use super::*;

pub(super) fn utc_offset() -> i64 {
    let now = link::unix_now() as libc::time_t;
    // SAFETY: localtime_r writes only into the tm it is given.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            0
        } else {
            tm.tm_gmtoff as i64
        }
    }
}

pub(super) fn fit(s: &str) -> String {
    txt::fit(s, LABEL_PX)
}

/// From a menu row's label to the end of its status, in pixels.
const ROW_TEXT: u32 = 199;

/// A row's status cut to the room its label leaves, or dropped when that is too little.
/// Widths are measured in the log's face: the selected row's bold face is about a quarter
/// wider, the status face as much as a half.
pub(super) fn fit_row(mut i: Item) -> Item {
    if i.status.is_empty() || i.chevrons != 0 || i.bar.is_some() {
        return i;
    }
    let mut label = txt::px(&i.label) * 5 / 4;
    if !i.tag.is_empty() {
        label += txt::px(&i.tag) * 6 / 5 + 6;
    }
    let room = ROW_TEXT.saturating_sub(label + 12) * 2 / 3;
    i.status = if room < 24 { String::new() } else { txt::fit(&i.status, room) };
    i
}

pub(super) fn unread_or(n: u32, otherwise: String) -> String {
    if n > 0 {
        format!("{n} new")
    } else {
        otherwise
    }
}

pub(super) fn duration(s: u32) -> String {
    match s {
        0..=3599 => format!("{}m {}s", s / 60, s % 60),
        3600..=86_399 => format!("{}h {}m", s / 3600, s / 60 % 60),
        _ => format!("{}d {}h", s / 86_400, s / 3600 % 24),
    }
}

/// An interval in seconds, the way the settings show it.
pub(super) fn interval(s: u32) -> String {
    match s {
        0 => "default".into(),
        u32::MAX | 2_147_483_647 => "never".into(),
        s if s % 86_400 == 0 => format!("{} d", s / 86_400),
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

pub(super) fn on_off(v: bool) -> &'static str {
    if v {
        "On"
    } else {
        "Off"
    }
}

/// "LONG_FAST" as "Long Fast".
pub(super) fn words(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_string() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn role_name(role: i32) -> String {
    pb::config::device_config::Role::try_from(role).map_or(format!("{role}"), |r| words(r.as_str_name()))
}

pub(super) fn hw_name(hw: i32) -> String {
    pb::HardwareModel::try_from(hw).map_or(format!("{hw}"), |h| h.as_str_name().replace('_', " "))
}

pub(super) fn hops_label(n: &Node) -> String {
    let via = if n.via_mqtt { " MQTT" } else { "" };
    match n.hops {
        None => format!("?{via}"),
        Some(0) => format!("direct{via}"),
        Some(1) => format!("1 hop{via}"),
        Some(h) => format!("{h} hops{via}"),
    }
}

/// Whether the fresh notice is this one: the row whose action left it says so.
pub(super) fn sent(m: &Model, notice: &str) -> bool {
    m.notice() == Some(notice)
}

pub(super) fn heard(n: &Node) -> String {
    if n.last_heard == 0 {
        return "never".into();
    }
    let now = link::unix_now();
    match txt::ago(n.last_heard.min(now), now) {
        a if a == "now" => a,
        a => format!("{a} ago"),
    }
}

pub(super) fn link_status(link: &Link) -> String {
    match link {
        Link::Searching => "not found".into(),
        Link::Switching => "switching…".into(),
        Link::WrongMode(mode) => format!("{}: OK switches", mode.split_whitespace().next().unwrap_or("?")),
        Link::Busy(other) => format!("{other}: OK closes"),
        Link::Connecting => "loading…".into(),
        Link::Ready => "ready".into(),
    }
}

/// What a channel's key is, as the web client names it.
pub(super) fn key_kind(psk: &[u8]) -> &'static str {
    match psk.len() {
        0 => "No key",
        1 if psk[0] == 0 => "No encryption",
        1 if psk[0] == 1 => "Default key",
        1 => "Default key variant",
        16 => "AES-128",
        32 => "AES-256",
        _ => "Custom key",
    }
}

/// Base64, for showing a key the way the official clients do.
pub(super) fn base64(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A key in base64, in even lines of at most 24 characters: a detail row's font is wider
/// than the log's, whose widths `txt::wrap` knows.
pub(super) fn key_rows(b64: &str) -> Vec<Row> {
    let chars: Vec<char> = b64.chars().collect();
    let lines = chars.len().div_ceil(24).max(1);
    chars.chunks(chars.len().div_ceil(lines).max(1)).map(|c| text(c.iter().collect::<String>())).collect()
}
