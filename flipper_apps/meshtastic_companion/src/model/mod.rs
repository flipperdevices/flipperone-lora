//! Everything the app knows about the node and the mesh, independent of the screen and the
//! port.
//!
//! The link hands it the node's `FromRadio` messages (`on_from_radio`) and writes out what
//! it queues (`take_outbox`); the screen reads it and asks for changes. Unlike MeshCore,
//! Meshtastic pushes: the whole configuration and node list come after one request, and
//! packets arrive as they are heard, so there is no reply to wait for between commands.

use crate::proto::pb;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

mod admin;
mod events;
mod messages;
mod nodes;

pub use messages::error_label;
pub use nodes::{Node, Trace};

/// Kept per conversation, oldest dropped first.
const HISTORY: usize = 200;
/// The longest text a message may carry, in bytes.
pub const MAX_TEXT: usize = 200;
/// A message nobody has answered for this long has failed.
const ACK_TIMEOUT_MS: u64 = 120_000;
/// How long the screen shows a notice.
const NOTICE_MS: u64 = 6000;
/// A request (traceroute, position, user info) not answered in this long is not waited for.
const ASK_TIMEOUT_MS: u64 = 60_000;
pub const BROADCAST: u32 = 0xFFFF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChatId {
    Channel(u8),
    Direct(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Status {
    Received,
    /// Handed to the node.
    Sending,
    /// The node has it queued for the air.
    Sent,
    /// Heard repeated by another node: as far as a broadcast is confirmed.
    Relayed,
    /// Acknowledged by the node it was for.
    Delivered,
    /// The routing error the mesh gave, or 0 when nothing came back in time.
    Failed(i32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Msg {
    pub id: u32,
    pub ts: u32,
    pub from: u32,
    /// The sender's name when it came, for when the node is no longer known.
    pub name: String,
    pub text: String,
    pub out: bool,
    pub status: Status,
    pub snr: Option<f32>,
    pub hops: Option<u32>,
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
    /// The modem is being put into Meshtastic mode.
    Switching,
    /// A modem is there but runs another mode, and switching it did not take.
    WrongMode(String),
    /// Another of the modem's apps is running (PTT Radio, say): the modem is left to it.
    Busy(String),
    /// Connected, the node still sending its configuration.
    Connecting,
    Ready,
}

pub struct Model {
    pub link: Link,
    pub my_num: Option<u32>,
    pub metadata: Option<pb::DeviceMetadata>,
    pub nodes: HashMap<u32, Node>,
    /// The eight channel slots, by index.
    pub channels: Vec<pb::Channel>,
    pub config: Vec<pb::config::PayloadVariant>,
    pub modules: Vec<pb::module_config::PayloadVariant>,
    pub chats: HashMap<ChatId, Chat>,
    /// Raised on every change, so the screen knows when to draw again.
    pub version: u64,
    /// The node whose history file the conversations came from, once it is read.
    pub history: Option<u32>,
    /// The node rebooted or dropped the session: the link starts it again.
    pub restart: bool,
    /// Our own node's counters, pushed by it every quarter hour.
    pub stats: Option<pb::LocalStats>,
    /// Our node's user record, which "exchange user info" sends.
    pub my_user: Option<pb::User>,
    /// The last traceroute to each node.
    pub traces: HashMap<u32, Trace>,
    notices: Vec<(String, u64)>,
    /// Requests waiting for their answer: packet id, the node asked, the port, when.
    asked: Vec<(u32, u32, i32, u64)>,
    /// Requests turned down: the node, the port, the routing error, when.
    refusals: Vec<(u32, i32, i32, u64)>,
    nonce: u32,
    outbox: Vec<pb::ToRadio>,
    /// Our messages waiting for an answer: packet id, conversation, index, deadline.
    pending: Vec<(u32, ChatId, usize, u64)>,
    now: u64,
    now_unix: u32,
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

/// A packet id: random, never 0.
pub fn random_id() -> u32 {
    let mut b = [0u8; 4];
    let _ = getrandom::getrandom(&mut b);
    u32::from_le_bytes(b).max(1)
}

impl Model {
    pub fn new() -> Self {
        Model {
            link: Link::Searching,
            my_num: None,
            metadata: None,
            nodes: HashMap::new(),
            channels: Vec::new(),
            config: Vec::new(),
            modules: Vec::new(),
            chats: HashMap::new(),
            version: 0,
            history: None,
            restart: false,
            stats: None,
            my_user: None,
            traces: HashMap::new(),
            notices: Vec::new(),
            asked: Vec::new(),
            refusals: Vec::new(),
            nonce: 0,
            outbox: Vec::new(),
            pending: Vec::new(),
            now: 0,
            now_unix: 0,
        }
    }

    fn changed(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    pub fn set_link(&mut self, link: Link) {
        if self.link != link {
            if !matches!(link, Link::Ready | Link::Connecting) {
                self.outbox.clear();
            }
            self.link = link;
            self.changed();
        }
    }

    /// The port is open and the configuration asked for with `nonce`.
    pub fn start(&mut self, nonce: u32, now_unix: u32) {
        self.nonce = nonce;
        self.now_unix = now_unix;
        self.restart = false;
        self.outbox.clear();
        self.set_link(Link::Connecting);
    }

    pub fn ready(&self) -> bool {
        self.link == Link::Ready
    }

    /// What to write to the node now.
    pub fn take_outbox(&mut self) -> Vec<pb::ToRadio> {
        std::mem::take(&mut self.outbox)
    }

    fn send_packet(&mut self, p: pb::MeshPacket) {
        self.outbox.push(pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::Packet(p)) });
    }

    /// Something to tell the person, shown for a few seconds.
    pub fn note(&mut self, text: &str) {
        self.notices.push((text.to_string(), self.now));
        if self.notices.len() > 8 {
            self.notices.remove(0);
        }
        self.changed();
    }

    /// The newest notice, while it is fresh.
    pub fn notice(&self) -> Option<&str> {
        self.notices.last().filter(|(_, at)| self.now.saturating_sub(*at) < NOTICE_MS).map(|(t, _)| t.as_str())
    }

    /// The history file is to be read: the node is known and its file has not been.
    pub fn history_due(&self) -> bool {
        self.my_num.is_some() && self.history != self.my_num
    }

    /// Messages nobody answered in time have failed; requests nobody answered say so.
    pub fn tick(&mut self, now_ms: u64) {
        self.now = now_ms;
        let unanswered: Vec<u32> = self.asked.iter().filter(|a| now_ms.saturating_sub(a.3) >= ASK_TIMEOUT_MS).map(|a| a.0).collect();
        for id in unanswered {
            // 0: "no answer"
            self.refused(id, 0);
        }
        let late: Vec<(ChatId, usize)> = self.pending.iter().filter(|p| now_ms > p.3).map(|p| (p.1, p.2)).collect();
        if late.is_empty() {
            return;
        }
        self.pending.retain(|p| now_ms <= p.3);
        for (chat, i) in late {
            if let Some(m) = self.chats.get_mut(&chat).and_then(|c| c.msgs.get_mut(i)) {
                // a broadcast heard repeated is as good as it gets
                if matches!(m.status, Status::Sending | Status::Sent) {
                    m.status = Status::Failed(0);
                }
            }
            self.changed();
        }
    }

    // ---- what the screen reads

    pub fn me(&self) -> Option<&Node> {
        self.my_num.and_then(|n| self.nodes.get(&n))
    }

    pub fn lora(&self) -> Option<&pb::config::LoRaConfig> {
        self.config.iter().find_map(|c| match c {
            pb::config::PayloadVariant::Lora(l) => Some(l),
            _ => None,
        })
    }

    /// The channels in use, primary first.
    pub fn active_channels(&self) -> Vec<&pb::Channel> {
        self.channels.iter().filter(|c| c.role != pb::channel::Role::Disabled as i32).collect()
    }

    pub fn channel_name(&self, idx: u8) -> String {
        let c = self.channels.iter().find(|c| c.index == i32::from(idx));
        match c.and_then(|c| c.settings.as_ref()).map(|s| s.name.clone()) {
            Some(name) if !name.is_empty() => name,
            // an unnamed primary channel is named after the modem preset
            _ if idx == 0 => self.lora().map_or("Primary".into(), preset_name),
            _ => format!("Channel {idx}"),
        }
    }

    pub fn node_name(&self, num: u32) -> String {
        match self.nodes.get(&num).map(|n| n.long_name.clone()) {
            Some(name) if !name.is_empty() => name,
            _ => format!("!{num:08x}"),
        }
    }

    pub fn chat_title(&self, chat: ChatId) -> String {
        match chat {
            ChatId::Channel(idx) => self.channel_name(idx),
            ChatId::Direct(num) => self.node_name(num),
        }
    }

    pub fn unread(&self, chat: ChatId) -> u32 {
        self.chats.get(&chat).map_or(0, |c| c.unread)
    }

    pub fn mark_read(&mut self, chat: ChatId) {
        if let Some(c) = self.chats.get_mut(&chat) {
            if c.unread != 0 {
                c.unread = 0;
                self.changed();
            }
        }
    }

    /// The conversations, for the history file.
    pub fn save(&self) -> String {
        let list: Vec<(&ChatId, &Chat)> = self.chats.iter().collect();
        serde_json::to_string(&list).unwrap_or_default()
    }

    /// Conversations from the history file; one still being sent when it was saved never
    /// went out.
    pub fn load(&mut self, json: &str) {
        if let Ok(list) = serde_json::from_str::<Vec<(ChatId, Chat)>>(json) {
            for (id, mut chat) in list {
                for m in chat.msgs.iter_mut().filter(|m| matches!(m.status, Status::Sending | Status::Sent)) {
                    m.status = Status::Failed(0);
                }
                self.chats.insert(id, chat);
            }
            self.changed();
        }
    }
}

/// `s` cut to at most `max` bytes, on a character boundary.
pub fn clip(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// The name Meshtastic shows for a modem preset: "LongFast" and the like.
pub fn preset_name(lora: &pb::config::LoRaConfig) -> String {
    if !lora.use_preset {
        return "Custom".into();
    }
    pb::config::lo_ra_config::ModemPreset::try_from(lora.modem_preset)
        .map(|p| format!("{p:?}"))
        .unwrap_or_else(|_| "Primary".into())
}

#[cfg(test)]
mod tests;
