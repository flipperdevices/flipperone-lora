//! Conversations: the channels in slot order, then direct messages, newest first, and the
//! node picker for a new one.

use super::*;

fn last_ts(m: &Model, chat: ChatId) -> u32 {
    m.chats.get(&chat).and_then(|c| c.msgs.last()).map_or(0, |msg| msg.ts)
}

pub(super) fn conversations(m: &Model) -> Vec<(Item, Act)> {
    let offset = utc_offset();
    let when = |chat: ChatId| {
        let ts = last_ts(m, chat);
        if ts == 0 {
            String::new()
        } else {
            txt::hh_mm(ts, offset)
        }
    };
    let mut rows: Vec<(Item, Act)> = m
        .active_channels()
        .iter()
        .map(|c| {
            let chat = ChatId::Channel(c.index as u8);
            (item(fit(&format!("# {}", m.channel_name(c.index as u8)))).status(unread_or(m.unread(chat), when(chat))), Act::Go(View::Chat(chat)))
        })
        .collect();
    let mut direct: Vec<ChatId> = m.chats.keys().copied().filter(|c| matches!(c, ChatId::Direct(_))).collect();
    direct.sort_by_key(|c| std::cmp::Reverse(last_ts(m, *c)));
    for chat in direct {
        rows.push((item(fit(&m.chat_title(chat))).status(unread_or(m.unread(chat), when(chat))), Act::Go(View::Chat(chat))));
    }
    rows.push((item("New direct message"), Act::Go(View::NewDirect)));
    if m.chats.values().any(|c| c.unread > 0) {
        rows.push((item("Mark All as Read"), Act::MarkAllRead));
    }
    rows
}

/// Nodes one can write to, most recently heard first; those whose key is known first, as a
/// direct message needs it.
pub(super) fn new_direct(m: &Model) -> Vec<(Item, Act)> {
    let mut list = m.nodes_by_heard();
    list.retain(|n| !n.ignored);
    list.sort_by_key(|n| !n.has_key);
    let rows: Vec<(Item, Act)> = list
        .iter()
        .take(60)
        .map(|n| {
            let tag = if n.has_key { "" } else { "no key" };
            (item(txt::fit(&n.long_name, LABEL_PX - 30)).tag(tag).status(heard(n)), Act::Go(View::Chat(ChatId::Direct(n.num))))
        })
        .collect();
    if rows.is_empty() {
        return vec![(item("No nodes heard yet").dim(), Act::Back)];
    }
    rows
}
