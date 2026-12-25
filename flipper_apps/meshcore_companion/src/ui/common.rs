//! Helpers the pages share: fitting text to the panel, routes, statuses.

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

pub(super) fn degrees(v: i32) -> String {
    format!("{:.6}", f64::from(v) / 1e6)
}

pub(super) fn parse_degrees(s: &str, max: f64) -> Option<i32> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    (v.abs() <= max).then(|| (v * 1e6).round() as i32)
}

pub(super) fn fit(s: &str) -> String {
    txt::fit(s, LABEL_PX)
}

/// From a menu row's label to the end of its status, in pixels.
pub(super) const ROW_TEXT: u32 = 199;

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

pub(super) fn kind_name(kind: u8) -> &'static str {
    match kind {
        adv::CHAT => "Chat",
        adv::REPEATER => "Repeater",
        adv::ROOM => "Room",
        adv::SENSOR => "Sensor",
        _ => "Unknown",
    }
}

pub(super) fn kind_tag(c: &Contact) -> String {
    let kind = match c.kind {
        adv::REPEATER => "rpt",
        adv::ROOM => "room",
        adv::SENSOR => "sens",
        _ => "",
    };
    if c.favourite() {
        format!("*{kind}")
    } else {
        kind.to_string()
    }
}

pub(super) fn route(c: &Contact) -> String {
    match c.hops() {
        None => "flood".into(),
        Some(0) => "direct".into(),
        Some(1) => "1 hop".into(),
        Some(n) => format!("{n} hops"),
    }
}

pub(super) fn outcome_tag(m: &Model, name: &str, done: &str) -> String {
    match m.outcome_of(name) {
        Some(Outcome::Pending) => "…".into(),
        Some(Outcome::Done) => done.into(),
        Some(Outcome::Failed) => "failed".into(),
        None => String::new(),
    }
}

pub(super) fn with_outcome(i: Item, m: &Model, name: &str, done: &str) -> Item {
    let tag = outcome_tag(m, name, done);
    if tag.is_empty() {
        i
    } else {
        i.status(tag)
    }
}

pub(super) fn link_status(link: &Link) -> String {
    match link {
        Link::Searching => "not found".into(),
        Link::Switching => "switching…".into(),
        Link::WrongMode(mode) => format!("{}: OK switches", mode.split_whitespace().next().unwrap_or("?")),
        Link::Busy(other) => format!("{other}: OK closes"),
        Link::Connecting => "starting…".into(),
        Link::Ready => "ready".into(),
    }
}

pub(super) fn duration(s: u32) -> String {
    match s {
        0..=3599 => format!("{}m {}s", s / 60, s % 60),
        3600..=86_399 => format!("{}h {}m", s / 3600, s / 60 % 60),
        _ => format!("{}d {}h", s / 86_400, s / 3600 % 24),
    }
}

pub(super) fn telemetry_label(v: u8) -> &'static str {
    match v {
        0 => "Deny all",
        1 => "Contacts I allow",
        _ => "Allow all",
    }
}

pub(super) fn on_off(v: bool) -> &'static str {
    if v {
        "On"
    } else {
        "Off"
    }
}
