//! Channels: the list, a channel's menu and details, and adding one.

use super::*;

pub(super) fn channel_kind(c: &meshcore_companion::model::Channel) -> &'static str {
    if c.secret == proto::PUBLIC_SECRET {
        "Public"
    } else if c.name.starts_with('#') {
        "Hashtag"
    } else {
        "Private"
    }
}

pub(super) fn channels(m: &Model) -> Vec<(Item, Act)> {
    let mut rows: Vec<(Item, Act)> = m
        .channels
        .iter()
        .map(|c| {
            let chat = ChatId::Channel(c.idx);
            let n = m.chats.get(&chat).map_or(0, |c| c.msgs.len());
            (item(fit(&c.name)).status(unread_or(m.unread(chat), n.to_string())), Act::Go(View::Chat(chat)))
        })
        .collect();
    rows.push((item("Add Channel").status(outcome_tag(m, "channel", "added")), Act::Go(View::AddChannel)));
    if m.chats.values().any(|c| c.unread > 0) {
        rows.push((item("Mark All as Read"), Act::MarkAllRead));
    }
    rows
}

pub(super) fn channel_menu(m: &Model, idx: u8) -> Vec<(Item, Act)> {
    let chat = ChatId::Channel(idx);
    let name = m.chat_title(chat);
    vec![
        (item("Open Chat").status(fit(&name)).dim(), Act::Go(View::Chat(chat))),
        (item("Mark as read"), Act::MarkRead(chat)),
        (item("Channel Info"), Act::Go(View::ChannelInfo(idx))),
        (item("Clear Chat"), Act::Go(View::Confirm(Danger::ClearChat(chat)))),
        (item("Delete Channel"), Act::Go(View::Confirm(Danger::DeleteChannel(idx)))),
    ]
}

pub(super) fn add_channel(m: &Model) -> Vec<(Item, Act)> {
    let note = match (m.free_slot(), m.outcome_of("channel")) {
        (None, _) => "slots full",
        (_, Some(Outcome::Failed)) => "failed",
        _ => "",
    };
    let mut rows = vec![(item("Join a Hashtag Channel").status(note), Act::Ask(Ask::Hashtag))];
    rows.push((item("Create a Private Channel"), Act::Ask(Ask::PrivateName)));
    rows.push((item("Join a Private Channel"), Act::Ask(Ask::JoinName)));
    if m.channels.iter().all(|c| c.secret != proto::PUBLIC_SECRET) {
        rows.push((item("Join the Public Channel"), Act::JoinPublic));
    }
    rows
}

pub(super) fn channel_info(m: &Model, idx: u8) -> Page {
    let Some(c) = m.channels.iter().find(|c| c.idx == idx) else {
        return Page::detail(vec![text("Channel is gone")]);
    };
    let key = hex(&c.secret);
    let n = m.chats.get(&ChatId::Channel(idx)).map_or(0, |c| c.msgs.len());
    Page::detail(vec![
        heading(txt::fit(&c.name, 230), ""),
        pair("Type", channel_kind(c)),
        pair("Slot", idx.to_string()),
        pair("Messages", n.to_string()),
        rule(),
        text("PSK (Hex)"),
        text(key),
    ])
}
