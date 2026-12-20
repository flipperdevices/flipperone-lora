//! Text for the panel: radio_panel's, and MeshCore's messages laid out with it.

pub use radio_panel::text::*;

use crate::model::{ChatId, Model, Msg, Status};

/// The mark after a message of ours. A channel message has no ACK: once it is on the air
/// it is as delivered as it gets.
fn mark(chat: ChatId, status: Status) -> String {
    match (status, chat) {
        (Status::Received, _) => String::new(),
        (Status::Sending, _) => " …".into(),
        (Status::Sent, ChatId::Channel(_)) => " √".into(),
        (Status::Sent, ChatId::Contact(_)) => " …".into(),
        (Status::Delivered { rtt_ms }, _) => format!(" √ {:.1}s", rtt_ms as f32 / 1000.0),
        (Status::Failed, _) => " × failed".into(),
    }
}

/// One message as log lines. `clock` turns a Unix time into what the panel shows for it.
pub fn message(chat: ChatId, m: &Msg, clock: &dyn Fn(u32) -> String) -> Vec<String> {
    let who = if m.out {
        "Me"
    } else if m.from.is_empty() {
        "?"
    } else {
        m.from.as_str()
    };
    wrap(&format!("{} {}: {}{}", clock(m.ts), who, m.text, mark(chat, m.status)), LOG_WIDTH)
}

/// A whole conversation as log lines, oldest first.
pub fn conversation(model: &Model, chat: ChatId, clock: &dyn Fn(u32) -> String) -> Vec<String> {
    match model.chats.get(&chat) {
        Some(c) if !c.msgs.is_empty() => c.msgs.iter().flat_map(|m| message(chat, m, clock)).collect(),
        _ => vec!["No messages yet.".into(), "Write sends one.".into()],
    }
}

/// A whole conversation laid out for drawing, oldest first, in every script Unifont has.
pub fn conversation_lines(model: &Model, chat: ChatId, clock: &dyn Fn(u32) -> String, max: u32) -> Vec<Line> {
    let Some(c) = model.chats.get(&chat).filter(|c| !c.msgs.is_empty()) else {
        return ["No messages yet.", "Write sends one."].iter().flat_map(|t| layout(t, max)).collect();
    };
    c.msgs
        .iter()
        .flat_map(|m| {
            let who = if m.out { "Me" } else if m.from.is_empty() { "?" } else { m.from.as_str() };
            layout(&format!("{} {}: {}{}", clock(m.ts), who, m.text, mark(chat, m.status)), max)
        })
        .collect()
}
