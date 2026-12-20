//! Text for the panel: radio_panel's, and Meshtastic's messages laid out with it.

pub use radio_panel::text::*;

use crate::model::{error_label, ChatId, Model, Msg, Status};

/// The mark after a message of ours. A broadcast heard repeated is as delivered as it gets;
/// a direct message waits for its recipient's ACK.
fn mark(chat: ChatId, status: Status) -> String {
    match (status, chat) {
        (Status::Received, _) => String::new(),
        (Status::Sending | Status::Sent, _) => " …".into(),
        (Status::Relayed, ChatId::Channel(_)) => " √".into(),
        (Status::Relayed, ChatId::Direct(_)) => " … relayed".into(),
        (Status::Delivered, _) => " √".into(),
        (Status::Failed(e), _) => format!(" × {}", error_label(e)),
    }
}

fn sender(model: &Model, m: &Msg) -> String {
    if m.out {
        return "Me".into();
    }
    match model.nodes.get(&m.from).map(|n| n.long_name.clone()) {
        Some(name) if !name.is_empty() => name,
        _ => m.name.clone(),
    }
}

/// A whole conversation laid out for drawing, oldest first, in every script Unifont has.
pub fn conversation_lines(model: &Model, chat: ChatId, clock: &dyn Fn(u32) -> String, max: u32) -> Vec<Line> {
    let Some(c) = model.chats.get(&chat).filter(|c| !c.msgs.is_empty()) else {
        return ["No messages yet.", "Write sends one."].iter().flat_map(|t| layout(t, max)).collect();
    };
    c.msgs
        .iter()
        .flat_map(|m| layout(&format!("{} {}: {}{}", clock(m.ts), sender(model, m), m.text, mark(chat, m.status)), max))
        .collect()
}
