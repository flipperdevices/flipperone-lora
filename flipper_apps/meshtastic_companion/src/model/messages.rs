//! Text messages: sent, received, and how far ours got.

use super::*;

impl Model {
    /// Queue a text message; it shows at once as Sending.
    pub fn send_text(&mut self, chat: ChatId, text: &str) -> bool {
        let text = text.trim();
        let Some(me) = self.my_num else { return false };
        if text.is_empty() || !self.ready() {
            return false;
        }
        let text = clip(text, MAX_TEXT);
        let (to, channel) = match chat {
            ChatId::Channel(idx) => (BROADCAST, u32::from(idx)),
            ChatId::Direct(num) => (num, 0),
        };
        let id = random_id();
        let hop_limit = self.lora().map_or(3, |l| l.hop_limit).max(1);
        self.send_packet(pb::MeshPacket {
            to,
            channel,
            id,
            want_ack: true,
            hop_limit,
            payload_variant: Some(pb::mesh_packet::PayloadVariant::Decoded(pb::Data {
                portnum: pb::PortNum::TextMessageApp as i32,
                payload: text.as_bytes().to_vec(),
                ..pb::Data::default()
            })),
            ..pb::MeshPacket::default()
        });
        let name = self.node_name(me);
        let c = self.chats.entry(chat).or_default();
        c.msgs.push(Msg { id, ts: self.now_unix, from: me, name, text: text.to_string(), out: true, status: Status::Sending, snr: None, hops: None });
        let i = c.msgs.len() - 1;
        self.pending.push((id, chat, i, self.now + ACK_TIMEOUT_MS));
        self.changed();
        true
    }

    pub(super) fn on_text(&mut self, p: &pb::MeshPacket, data: &pb::Data) {
        if Some(p.from) == self.my_num {
            return;
        }
        let chat = if p.to == BROADCAST || Some(p.to) != self.my_num {
            ChatId::Channel(p.channel as u8)
        } else {
            ChatId::Direct(p.from)
        };
        let hops = (p.hop_start >= p.hop_limit && p.hop_start > 0).then(|| p.hop_start - p.hop_limit);
        let mut text = String::from_utf8_lossy(&data.payload).into_owned();
        if data.reply_id != 0 {
            // a reaction is the emoji with a flag set; a reply, text that answers a message
            let target = self.chats.get(&chat).and_then(|c| c.msgs.iter().find(|m| m.id == data.reply_id));
            let about = target.map(|m| crate::text::fit(&m.text, 90)).unwrap_or_default();
            text = if data.emoji != 0 { format!("reacted {text} to \u{201c}{about}\u{201d}") } else { format!("\u{21a9} {text}") };
        }
        let msg = Msg {
            id: p.id,
            ts: if p.rx_time != 0 { p.rx_time } else { self.now_unix },
            from: p.from,
            name: self.node_name(p.from),
            text,
            out: false,
            status: Status::Received,
            snr: (p.rx_snr != 0.0).then_some(p.rx_snr),
            hops,
        };
        let c = self.chats.entry(chat).or_default();
        // the same packet heard twice is one message
        if c.msgs.iter().any(|m| !m.out && m.id == msg.id && m.from == msg.from) {
            return;
        }
        c.msgs.push(msg);
        c.unread += 1;
        if c.msgs.len() > HISTORY {
            let cut = c.msgs.len() - HISTORY;
            c.msgs.drain(..cut);
            for p in self.pending.iter_mut().filter(|p| p.1 == chat) {
                p.2 = p.2.saturating_sub(cut);
            }
        }
    }

    /// Send a failed message again, as a new packet.
    pub fn resend(&mut self, chat: ChatId, i: usize) {
        let Some(m) = self.chats.get(&chat).and_then(|c| c.msgs.get(i)).cloned() else { return };
        if m.out && matches!(m.status, Status::Failed(_)) {
            if let Some(c) = self.chats.get_mut(&chat) {
                c.msgs.remove(i);
                for p in self.pending.iter_mut().filter(|p| p.1 == chat && p.2 > i) {
                    p.2 -= 1;
                }
            }
            self.send_text(chat, &m.text);
        }
    }

    pub fn clear_chat(&mut self, chat: ChatId) {
        self.pending.retain(|p| p.1 != chat);
        if self.chats.remove(&chat).is_some() {
            self.changed();
        }
    }

    pub(super) fn on_queue_status(&mut self, q: &pb::QueueStatus) {
        if q.mesh_packet_id == 0 {
            return;
        }
        let status = if q.res == 0 { Status::Sent } else { Status::Failed(q.res) };
        self.set_status_of(q.mesh_packet_id, status, |old| *old == Status::Sending);
    }

    /// An ACK or a NAK for one of ours: from its destination it is delivered, from our own
    /// node it means a neighbour was heard passing it on.
    pub(super) fn on_routing(&mut self, p: &pb::MeshPacket, data: &pb::Data, r: &pb::Routing) {
        let error = match r.variant {
            Some(pb::routing::Variant::ErrorReason(e)) => e,
            _ => return,
        };
        let id = data.request_id;
        if id == 0 {
            return;
        }
        if error != 0 {
            self.refused(id, error);
        }
        let Some(&(_, chat, i, _)) = self.pending.iter().find(|x| x.0 == id) else { return };
        let status = match (error, chat) {
            (0, ChatId::Direct(dest)) if p.from == dest => Status::Delivered,
            (0, _) => Status::Relayed,
            (e, _) => Status::Failed(e),
        };
        if matches!(status, Status::Delivered | Status::Failed(_)) {
            self.pending.retain(|x| x.0 != id);
        }
        self.set_status(chat, i, id, status);
    }

    fn set_status_of(&mut self, id: u32, status: Status, when: impl Fn(&Status) -> bool) {
        let Some(&(_, chat, i, _)) = self.pending.iter().find(|x| x.0 == id) else { return };
        if self.chats.get(&chat).and_then(|c| c.msgs.get(i)).is_some_and(|m| when(&m.status)) {
            self.set_status(chat, i, id, status);
        }
    }

    fn set_status(&mut self, chat: ChatId, i: usize, id: u32, status: Status) {
        if let Some(m) = self.chats.get_mut(&chat).and_then(|c| c.msgs.get_mut(i)) {
            // a delivered message stays delivered, whatever relay ACK comes late
            if m.id == id && m.status != Status::Delivered {
                m.status = status;
                self.changed();
            }
        }
    }
}

/// What a routing error means, as the web client says it.
pub fn error_label(code: i32) -> &'static str {
    match code {
        0 => "no answer",
        1 => "No route",
        2 | 3 | 5 => "Failed to deliver to mesh",
        4 => "No radio interface",
        6 => "Channel/key mismatch",
        7 => "Message is too large to send",
        8 => "No app response",
        9 => "Duty cycle limit",
        32 => "Invalid request",
        33 => "Not authorized",
        34 => "Could not send encrypted message",
        35 => "Recipient needs your key",
        36 => "Admin session expired",
        37 => "Admin key not authorized",
        38 => "Rate limited",
        39 => "Recipient key unavailable",
        _ => "Not delivered",
    }
}
