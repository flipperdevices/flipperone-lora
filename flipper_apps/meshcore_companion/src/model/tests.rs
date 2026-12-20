use super::*;

fn device(max_channels: u8) -> DeviceInfo {
    DeviceInfo { max_channels, max_contacts: 100, ..DeviceInfo::default() }
}

fn drain(m: &mut Model, now: u64) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(c) = m.next_command(now) {
        out.push(c.clone());
        // answer every command with the reply it expects, as a quiet node would
        let reply = match c[0] {
            proto::cmd::DEVICE_QUERY => Event::DeviceInfo(device(4)),
            proto::cmd::GET_CHANNEL if c[1] == 0 => Event::ChannelInfo { idx: 0, name: "Public".into(), secret: proto::PUBLIC_SECRET },
            proto::cmd::GET_CHANNEL if c[1] == 1 => Event::ChannelInfo { idx: 1, name: "#test".into(), secret: [1; 16] },
            proto::cmd::GET_CHANNEL => Event::ChannelInfo { idx: c[1], name: String::new(), secret: [0; 16] },
            proto::cmd::GET_CONTACTS => Event::EndOfContacts(0),
            proto::cmd::SYNC_NEXT_MESSAGE => Event::NoMoreMessages,
            _ => Event::Ok,
        };
        m.on_event(reply, now);
    }
    out
}

fn ready() -> Model {
    let mut m = Model::new();
    m.start(1_700_000_000);
    drain(&mut m, 0);
    m
}

#[test]
fn handshake_reads_every_channel_slot() {
    let mut m = Model::new();
    m.start(1_700_000_000);
    let sent = drain(&mut m, 0);
    assert_eq!(sent[0], proto::device_query());
    assert_eq!(sent[2], proto::set_device_time(1_700_000_000));
    assert_eq!(sent.iter().filter(|c| c[0] == proto::cmd::GET_CHANNEL).count(), 4);
    let names: Vec<&str> = m.channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Public", "#test"]);
    assert_eq!(m.free_slot(), Some(2));
    assert_eq!(m.link, Link::Ready);
}

#[test]
fn channel_messages_are_drained_and_split() {
    let mut m = ready();
    m.on_event(Event::MsgWaiting, 0);
    assert_eq!(m.next_command(0), Some(proto::sync_next_message()));
    m.on_event(Event::ChannelMsg { snr: Some(10.0), channel: 1, path_len: 1, ts: 5, text: "Sk_br_MT: тест".into() }, 0);
    // a message in means there may be more: the next sync follows
    assert_eq!(m.next_command(0), Some(proto::sync_next_message()));
    m.on_event(Event::NoMoreMessages, 0);
    let chat = &m.chats[&ChatId::Channel(1)];
    assert_eq!((chat.msgs[0].from.as_str(), chat.msgs[0].text.as_str(), chat.msgs[0].hops, chat.unread), ("Sk_br_MT", "тест", Some(1), 1));
}

#[test]
fn direct_message_is_delivered() {
    let mut m = ready();
    let to = ChatId::Contact([1, 2, 3, 4, 5, 6]);
    assert!(m.send(to, " hi ", 10));
    assert_eq!(m.next_command(0), Some(proto::send_text(&[1, 2, 3, 4, 5, 6], 10, 0, "hi")));
    m.on_event(Event::Sent { flood: false, ack: 77, timeout_ms: 3000 }, 0);
    assert_eq!(m.chats[&to].msgs[0].status, Status::Sent);
    m.on_event(Event::SendConfirmed { ack: 77, rtt_ms: 1200 }, 1200);
    assert_eq!(m.chats[&to].msgs[0].status, Status::Delivered { rtt_ms: 1200 });
}

#[test]
fn an_unacked_message_is_tried_again_then_fails() {
    let mut m = ready();
    let to = ChatId::Contact([1, 2, 3, 4, 5, 6]);
    m.send(to, "again", 11);
    let mut now = 0;
    for attempt in 0..ATTEMPTS {
        let cmd = m.next_command(now).expect("a try");
        assert_eq!(cmd, proto::send_text(&[1, 2, 3, 4, 5, 6], 11, attempt, "again"));
        m.on_event(Event::Sent { flood: true, ack: 100 + u32::from(attempt), timeout_ms: 3000 }, now);
        now += 60_000;
        m.tick(now);
    }
    assert_eq!(m.chats[&to].msgs[0].status, Status::Failed);
    assert_eq!(m.next_command(now), None);
}

#[test]
fn a_missing_reply_fails_the_message() {
    let mut m = ready();
    assert!(m.send(ChatId::Channel(1), "x", 1));
    assert!(m.next_command(0).is_some());
    assert_eq!(m.next_command(1000), None);
    assert_eq!(m.next_command(REPLY_TIMEOUT_MS + 1), None);
    assert_eq!(m.chats[&ChatId::Channel(1)].msgs[0].status, Status::Failed);
}

#[test]
fn settings_report_how_they_went() {
    let mut m = ready();
    m.me = Some(SelfInfo { name: "Sk4".into(), telemetry: 0, ..SelfInfo::default() });
    m.set_name("Flipper");
    assert_eq!(m.outcome_of("name"), Some(Outcome::Pending));
    assert_eq!(m.next_command(0), Some(proto::set_name("Flipper")));
    m.on_event(Event::Err(6), 0);
    assert_eq!(m.outcome_of("name"), Some(Outcome::Failed));
    m.set_other(|me| me.manual_add = 1);
    drain(&mut m, 10);
    assert_eq!(m.outcome_of("other"), Some(Outcome::Done));
    m.tick(10 + OUTCOME_MS + 1);
    assert_eq!(m.outcome_of("other"), None);
}

#[test]
fn channels_are_added_in_a_free_slot_and_removed() {
    let mut m = ready();
    assert_eq!(m.add_channel("#mcb", [7; 16]), Some(2));
    assert_eq!(m.next_command(0), Some(proto::set_channel(2, "#mcb", &[7; 16])));
    // the same secret twice is refused
    m.on_event(Event::Ok, 0);
    m.on_event(Event::ChannelInfo { idx: 2, name: "#mcb".into(), secret: [7; 16] }, 0);
    assert_eq!(m.add_channel("#again", [7; 16]), None);
    m.remove_channel(2);
    drain(&mut m, 0);
    assert!(m.channels.iter().all(|c| c.idx != 2));
}

#[test]
fn login_and_status() {
    let mut m = ready();
    let mut raw = vec![0u8; 147];
    raw[..6].copy_from_slice(&[9; 6]);
    let rep = Contact { raw, key: [9; 32], kind: adv::REPEATER, flags: 0, out_path_len: 0xFF, name: "R".into(), last_advert: 0, lat: 0, lon: 0, lastmod: 0 };
    m.contacts.push(rep);
    m.login(&[9; 6], "pw");
    assert_eq!(m.next_command(0), Some(proto::login(&[9; 32], "pw")));
    m.on_event(Event::Sent { flood: true, ack: 1, timeout_ms: 5000 }, 0);
    assert_eq!(m.logins[&[9; 6]], Login::Pending);
    m.on_event(Event::LoginOk { from: [9; 6], admin: true }, 100);
    assert_eq!(m.logins[&[9; 6]], Login::Ok { admin: true });
    m.request_status(&[9; 6]);
    assert!(m.status_pending(&[9; 6]));
    assert_eq!(m.next_command(200), Some(proto::status_request(&[9; 32])));
    m.on_event(Event::Sent { flood: true, ack: 2, timeout_ms: 5000 }, 200);
    m.on_event(Event::Status { from: [9; 6], stats: RepeaterStats { batt_mv: 4000, ..RepeaterStats::default() } }, 900);
    assert!(!m.status_pending(&[9; 6]));
    assert_eq!(m.statuses[&[9; 6]].batt_mv, 4000);
    // a command line to a repeater goes as CLI text
    assert!(m.send(ChatId::Contact([9; 6]), "ver", 5));
    assert_eq!(m.next_command(1000), Some(proto::send_cli(&[9; 6], 5, "ver")));
    // no ACK comes for it: the reply says it arrived, and nothing is sent again meanwhile
    m.on_event(Event::Sent { flood: false, ack: 0, timeout_ms: 3000 }, 1000);
    m.tick(20_000);
    assert_eq!(m.next_command(20_000), None);
    let chat = ChatId::Contact([9; 6]);
    m.on_event(Event::ContactMsg { snr: None, from: [9; 6], path_len: 0, ts: 3, kind: 1, author: None, text: "v1.19.0".into() }, 21_000);
    assert_eq!(m.chats[&chat].msgs[0].status, Status::Delivered { rtt_ms: 20_000 });
    // the reply's fetch of the next message, answered
    assert_eq!(m.next_command(21_000), Some(proto::sync_next_message()));
    m.on_event(Event::NoMoreMessages, 21_100);
    // one the repeater never answers fails, still not sent again
    assert!(m.send(chat, "clock sync", 30));
    assert_eq!(m.next_command(22_000), Some(proto::send_cli(&[9; 6], 30, "clock sync")));
    m.on_event(Event::Sent { flood: false, ack: 0, timeout_ms: 3000 }, 22_000);
    m.tick(60_000);
    assert_eq!(m.next_command(60_000), None);
    assert_eq!(m.chats[&chat].msgs.last().unwrap().status, Status::Failed);
}

#[test]
fn senders_are_split_as_meshcore_open_does() {
    assert_eq!(split_sender("Sk_br_MT: тест"), ("Sk_br_MT".into(), "тест".into()));
    assert_eq!(split_sender("a:b"), ("a".into(), "b".into()));
    assert_eq!(split_sender("no sender"), ("".into(), "no sender".into()));
    assert_eq!(split_sender("[x]: y"), ("".into(), "[x]: y".into()));
    assert_eq!(split_sender("tail:"), ("".into(), "tail:".into()));
}

#[test]
fn neighbours_are_fetched_page_by_page() {
    let mut m = ready();
    let mut raw = vec![0u8; 147];
    raw[..6].copy_from_slice(&[9; 6]);
    m.contacts.push(Contact { raw, key: [9; 32], kind: adv::REPEATER, flags: 0, out_path_len: 0xFF, name: "R".into(), last_advert: 0, lat: 0, lon: 0, lastmod: 0 });
    m.request_neighbours(&[9; 6]);
    assert_eq!(m.next_command(0), Some(proto::neighbours_request(&[9; 32], 0)));
    m.on_event(Event::Sent { flood: true, ack: 55, timeout_ms: 3000 }, 0);
    let page = |n: u16| {
        let mut d = vec![20, 0];
        d.extend_from_slice(&n.to_le_bytes());
        for _ in 0..n {
            d.extend_from_slice(&[1, 2, 3, 4, 10, 0, 0, 0, 8]);
        }
        d
    };
    m.on_event(Event::Binary { tag: 55, data: page(14) }, 100);
    assert_eq!(m.next_command(100), Some(proto::neighbours_request(&[9; 32], 14)));
    m.on_event(Event::Sent { flood: true, ack: 56, timeout_ms: 3000 }, 100);
    m.on_event(Event::Binary { tag: 56, data: page(6) }, 200);
    assert_eq!(m.neighbours[&[9; 6]].1.len(), 20);
    assert_eq!(m.next_command(200), None);
    assert_eq!(m.outcome_of("neighbours"), Some(Outcome::Done));
}

#[test]
fn a_node_that_stops_answering_is_noticed() {
    let mut m = ready();
    m.refresh_battery();
    assert!(m.next_command(0).is_some());
    assert_eq!(m.next_command(REPLY_TIMEOUT_MS + 1), None);
    assert_eq!(m.silent, 1);
    m.on_event(Event::MsgWaiting, REPLY_TIMEOUT_MS + 2);
    assert_eq!(m.silent, 0);
}

#[test]
fn history_round_trip() {
    let mut m = ready();
    m.send(ChatId::Channel(0), "kept", 3);
    let json = m.save();
    let mut n = Model::new();
    n.load(&json);
    let msg = &n.chats[&ChatId::Channel(0)].msgs[0];
    assert_eq!((msg.text.as_str(), msg.status), ("kept", Status::Failed));
}
