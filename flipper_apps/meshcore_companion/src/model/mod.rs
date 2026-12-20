//! Everything the app knows about the node, independent of the screen and the port.
//!
//! The link feeds it the node's frames (`on_event`) and asks it what to send next
//! (`next_command`); the screen reads it and asks for changes. One command is in flight
//! at a time, so every reply is matched to the request that caused it - including the
//! errors the node gives for an empty channel slot or an unknown recipient.

use crate::proto::{self, adv, Contact, DeviceInfo, Event, Neighbour, RepeaterStats, SelfInfo};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

mod events;
mod messages;
mod node;
mod channels;
mod contacts;

/// A reply that has not come in this long is given up on.
const REPLY_TIMEOUT_MS: u64 = 4000;

/// Kept per conversation, oldest dropped first.
const HISTORY: usize = 200;

/// A direct message is sent this many times before it counts as failed, as meshcore-open
/// does: four tries along the stored path, then one flood in case the path has gone stale.
pub const ATTEMPTS: u8 = 5;

/// Bytes a message may have: a channel message carries "<name>: " inside the same limit.
pub const MAX_DIRECT: usize = 156;

const MAX_CHANNEL: usize = 158;

/// Neighbour pages fetched at most, 14 each.
const NEIGHBOUR_PAGES: usize = 4;

/// A login or a status request with no answer in this long has failed.
const REMOTE_TIMEOUT_MS: u64 = 30_000;

/// How long the screen shows how an action went.
const OUTCOME_MS: u64 = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChatId {
    Channel(u8),
    Contact([u8; 6]),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Status {
    Received,
    Sending,
    /// Out on the air; for a direct message the node now waits for the ACK.
    Sent,
    Delivered { rtt_ms: u32 },
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Msg {
    pub ts: u32,
    pub from: String,
    pub text: String,
    pub out: bool,
    pub status: Status,
    pub snr: Option<f32>,
    pub hops: Option<u8>,
    #[serde(default)]
    pub attempt: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Chat {
    pub msgs: Vec<Msg>,
    pub unread: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// No radio modem on USB.
    Searching,
    /// The modem is being put into MeshCore mode.
    Switching,
    /// A modem is there but runs another mode, and switching it did not take.
    WrongMode(String),
    /// Another of the modem's apps is running (PTT Radio, say): the modem is left to it.
    Busy(String),
    Connecting,
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub idx: u8,
    pub name: String,
    pub secret: [u8; 16],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeStats {
    pub uptime_s: Option<u32>,
    pub queue: u8,
    pub noise_floor: Option<i16>,
    pub last_rssi: i8,
    pub last_snr: f32,
    pub tx_air_s: u32,
    pub rx_air_s: u32,
    pub recv: u32,
    pub sent: u32,
    pub recv_errors: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Login {
    Pending,
    Ok { admin: bool },
    Failed,
}

/// How an action the person asked for went, for the screen to say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Pending,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Await {
    Plain,
    Info,
    Channel,
    Contacts,
    Sync,
    Send(ChatId, usize),
    Action(&'static str),
    Login([u8; 6]),
    Status([u8; 6]),
    Binary([u8; 6]),
    Cli,
}

#[derive(Clone, Copy, Debug)]
struct Ack {
    code: u32,
    chat: ChatId,
    i: usize,
    deadline: u64,
}

pub struct Model {
    pub link: Link,
    /// Our wall clock, Unix seconds, for messages from a node whose own is not set.
    pub unix: u32,
    pub me: Option<SelfInfo>,
    pub dev: Option<DeviceInfo>,
    pub contacts: Vec<Contact>,
    pub channels: Vec<Channel>,
    pub chats: HashMap<ChatId, Chat>,
    pub battery_mv: Option<u16>,
    pub storage_kb: Option<(u32, u32)>,
    pub stats: NodeStats,
    pub autoadd: Option<(u8, u8)>,
    /// Nodes heard while auto-add is off, for the person to add.
    pub discovered: Vec<Contact>,
    pub logins: HashMap<[u8; 6], Login>,
    pub statuses: HashMap<[u8; 6], RepeaterStats>,
    /// A repeater's neighbours: how many it knows, and those fetched so far.
    pub neighbours: HashMap<[u8; 6], (u16, Vec<Neighbour>)>,
    /// The node's own command line: what was typed, and what it answered.
    pub node_cli: Vec<(bool, String)>,
    pub last_rx: Option<(f32, i8)>,
    pub rx_packets: u32,
    /// Raised on every change, so the screen knows when to draw again.
    pub version: u64,
    /// The node whose history file the conversations came from, once it is read.
    pub history: Option<Vec<u8>>,
    /// Replies missed in a row since the node last said anything.
    pub silent: u32,
    outcomes: HashMap<&'static str, (Outcome, u64)>,
    remote: HashMap<[u8; 6], u64>,
    binary: HashMap<u32, [u8; 6]>,
    migrated: bool,
    loading: Vec<Contact>,
    queue: VecDeque<(Vec<u8>, Await)>,
    inflight: Option<(Await, u64)>,
    acks: Vec<Ack>,
    /// Command lines sent to a repeater, by the repeater: the message, and when it went.
    /// A command gets no ACK; the repeater's reply is what says it arrived.
    commands: HashMap<[u8; 6], (usize, u64)>,
    now: u64,
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

impl Model {
    pub fn new() -> Self {
        Model {
            link: Link::Searching,
            unix: 0,
            me: None,
            dev: None,
            contacts: Vec::new(),
            channels: Vec::new(),
            chats: HashMap::new(),
            battery_mv: None,
            storage_kb: None,
            stats: NodeStats::default(),
            autoadd: None,
            discovered: Vec::new(),
            logins: HashMap::new(),
            statuses: HashMap::new(),
            neighbours: HashMap::new(),
            node_cli: Vec::new(),
            last_rx: None,
            rx_packets: 0,
            version: 0,
            history: None,
            silent: 0,
            outcomes: HashMap::new(),
            remote: HashMap::new(),
            binary: HashMap::new(),
            migrated: false,
            loading: Vec::new(),
            queue: VecDeque::new(),
            inflight: None,
            acks: Vec::new(),
            commands: HashMap::new(),
            now: 0,
        }
    }

    fn changed(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    pub fn set_link(&mut self, link: Link) {
        if self.link != link {
            if link != Link::Ready {
                self.queue.clear();
                self.inflight = None;
            }
            self.link = link;
            self.changed();
        }
    }

    /// The port is open: ask for everything the screens show. `now_unix` is the
    /// Flipper One's clock, which the node takes when its own is behind.
    pub fn start(&mut self, now_unix: u32) {
        self.queue.clear();
        self.inflight = None;
        self.silent = 0;
        self.push(proto::device_query(), Await::Info);
        self.push(proto::app_start("Flipper One"), Await::Info);
        self.push(proto::set_device_time(now_unix), Await::Plain);
        self.push(proto::get_contacts(), Await::Contacts);
        self.push(proto::sync_next_message(), Await::Sync);
        self.push(proto::get_battery(), Await::Info);
        self.push(proto::get_autoadd(), Await::Info);
        self.set_link(Link::Ready);
    }

    fn push(&mut self, cmd: Vec<u8>, wait: Await) {
        self.queue.push_back((cmd, wait));
    }

    fn queued(&self, wait: Await) -> bool {
        self.inflight.map(|(w, _)| w) == Some(wait) || self.queue.iter().any(|(_, w)| *w == wait)
    }

    fn ready(&self) -> bool {
        self.link == Link::Ready
    }

    /// The next command to write, when none is waiting for its reply.
    pub fn next_command(&mut self, now_ms: u64) -> Option<Vec<u8>> {
        self.now = now_ms;
        if let Some((wait, since)) = self.inflight {
            if now_ms.saturating_sub(since) < REPLY_TIMEOUT_MS {
                return None;
            }
            // no reply: whatever it was did not happen
            self.inflight = None;
            self.silent += 1;
            self.failed(wait);
        }
        let (cmd, wait) = self.queue.pop_front()?;
        self.inflight = Some((wait, now_ms));
        Some(cmd)
    }

    fn failed(&mut self, wait: Await) {
        match wait {
            Await::Send(chat, i) => self.set_status(chat, i, Status::Failed),
            Await::Action(name) => self.outcome(name, Outcome::Failed),
            Await::Login(p) => {
                self.logins.insert(p, Login::Failed);
                self.changed();
            }
            Await::Status(_) => self.outcome("status", Outcome::Failed),
            Await::Binary(_) => self.outcome("neighbours", Outcome::Failed),
            Await::Cli => {
                self.node_cli.push((false, "No reply received.".into()));
                self.changed();
            }
            Await::Contacts if self.outcome_of("contacts") == Some(Outcome::Pending) => self.outcome("contacts", Outcome::Failed),
            _ => {}
        }
    }

    fn outcome(&mut self, name: &'static str, o: Outcome) {
        self.outcomes.insert(name, (o, self.now));
        self.changed();
    }

    /// An action the screen itself found wrong, such as a mistyped key.
    pub fn note_failed(&mut self, name: &'static str) {
        self.outcome(name, Outcome::Failed);
    }

    /// How the last `name` action went, while it is fresh.
    pub fn outcome_of(&self, name: &str) -> Option<Outcome> {
        self.outcomes
            .get(name)
            .filter(|(o, at)| *o == Outcome::Pending || self.now.saturating_sub(*at) < OUTCOME_MS)
            .map(|(o, _)| *o)
    }

    /// Messages whose ACK never came are sent again, then marked failed; logins that
    /// got no answer fail.
    pub fn tick(&mut self, now_ms: u64) {
        self.now = now_ms;
        let late: Vec<Ack> = self.acks.iter().filter(|a| now_ms > a.deadline).copied().collect();
        self.acks.retain(|a| now_ms <= a.deadline);
        for a in late {
            self.retry(a.chat, a.i);
        }
        // a command nobody answered: not sent again, a repeater would run it twice
        let unanswered: Vec<([u8; 6], usize)> =
            self.commands.iter().filter(|(_, c)| now_ms > c.1 + REMOTE_TIMEOUT_MS).map(|(p, c)| (*p, c.0)).collect();
        for (p, i) in unanswered {
            self.commands.remove(&p);
            self.set_status(ChatId::Contact(p), i, Status::Failed);
        }
        let gone: Vec<[u8; 6]> = self.remote.iter().filter(|(_, d)| now_ms > **d).map(|(p, _)| *p).collect();
        for p in gone {
            self.remote.remove(&p);
            if self.logins.get(&p) == Some(&Login::Pending) {
                self.logins.insert(p, Login::Failed);
            }
            self.changed();
        }
    }
}

/// A channel message's sender, which travels inside the text as "<name>: <message>": the
/// first colon, 1 to 49 characters in and not the last, with no colon or brackets before it.
pub fn split_sender(text: &str) -> (String, String) {
    if let Some(at) = text.find(':') {
        let name = &text[..at];
        let chars = name.chars().count();
        if (1..50).contains(&chars) && at + 1 < text.len() && !name.contains(['[', ']']) {
            let body = &text[at + 1..];
            return (name.to_string(), body.strip_prefix(' ').unwrap_or(body).to_string());
        }
    }
    (String::new(), text.to_string())
}

fn hops(path_len: u8) -> Option<u8> {
    (path_len != 0xFF).then_some(path_len & 0x3F)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests;
