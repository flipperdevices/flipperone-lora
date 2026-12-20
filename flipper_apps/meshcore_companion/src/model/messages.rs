//! Conversations: sending and trying again, reading, the history file.

use super::*;

impl Model {
    pub(super) fn retry(&mut self, chat: ChatId, i: usize) {
        let ChatId::Contact(to) = chat else { return };
        let Some(m) = self.chats.get(&chat).and_then(|c| c.msgs.get(i)).cloned() else { return };
        // a command line again would run twice, and as plain text besides
        let repeater = self.contact(&to).is_some_and(|c| c.kind == adv::REPEATER);
        if m.attempt + 1 >= ATTEMPTS || !self.ready() || repeater {
            self.set_status(chat, i, Status::Failed);
            return;
        }
        // the last try forgets the path, so the node floods
        if m.attempt + 2 == ATTEMPTS {
            if let Some(c) = self.contact(&to) {
                if c.hops().is_some() {
                    let key = c.key;
                    self.push(proto::reset_path(&key), Await::Plain);
                }
            }
        }
        if let Some(msg) = self.chats.get_mut(&chat).and_then(|c| c.msgs.get_mut(i)) {
            msg.attempt += 1;
            msg.status = Status::Sending;
        }
        self.push(proto::send_text(&to, m.ts, m.attempt + 1, &m.text), Await::Send(chat, i));
        self.changed();
    }

    /// Queue a message; it shows at once as Sending. To a repeater it is a command line.
    pub fn send(&mut self, chat: ChatId, text: &str, now_unix: u32) -> bool {
        let text = text.trim();
        if text.is_empty() || !self.ready() {
            return false;
        }
        let cmd = match chat {
            ChatId::Channel(idx) => proto::send_channel_text(idx, now_unix, text),
            ChatId::Contact(to) if self.contact(&to).is_some_and(|c| c.kind == adv::REPEATER) => {
                proto::send_cli(&to, now_unix, text)
            }
            ChatId::Contact(to) => proto::send_text(&to, now_unix, 0, text),
        };
        let from = self.me.as_ref().map(|m| m.name.clone()).unwrap_or_default();
        let c = self.chats.entry(chat).or_default();
        c.msgs.push(Msg { ts: now_unix, from, text: text.to_string(), out: true, status: Status::Sending, snr: None, hops: None, attempt: 0 });
        let i = c.msgs.len() - 1;
        self.push(cmd, Await::Send(chat, i));
        self.changed();
        true
    }

    /// Send a failed direct message again, from the first try.
    pub fn resend(&mut self, chat: ChatId, i: usize, now_unix: u32) {
        let Some(m) = self.chats.get(&chat).and_then(|c| c.msgs.get(i)).cloned() else { return };
        if m.out && m.status == Status::Failed {
            if let Some(c) = self.chats.get_mut(&chat) {
                c.msgs.remove(i);
            }
            self.send(chat, &m.text, now_unix);
        }
    }

    pub fn mark_read(&mut self, chat: ChatId) {
        if let Some(c) = self.chats.get_mut(&chat) {
            if c.unread != 0 {
                c.unread = 0;
                self.changed();
            }
        }
    }

    pub fn mark_all_read(&mut self) {
        for c in self.chats.values_mut() {
            c.unread = 0;
        }
        self.changed();
    }

    pub fn clear_chat(&mut self, chat: ChatId) {
        self.acks.retain(|a| a.chat != chat);
        if self.chats.remove(&chat).is_some() {
            self.changed();
        }
    }

    /// How many bytes a message to `chat` may have.
    pub fn max_text(&self, chat: ChatId) -> usize {
        match chat {
            ChatId::Contact(_) => MAX_DIRECT,
            ChatId::Channel(_) => {
                let name = self.me.as_ref().map_or(0, |m| m.name.len());
                MAX_CHANNEL.saturating_sub(name + 2)
            }
        }
    }

    pub fn unread(&self, chat: ChatId) -> u32 {
        self.chats.get(&chat).map_or(0, |c| c.unread)
    }

    pub fn contact_name(&self, prefix: &[u8; 6]) -> String {
        self.contact(prefix).map(|c| c.name.clone()).unwrap_or_else(|| hex(prefix))
    }

    pub(super) fn name_by_prefix(&self, prefix: &[u8]) -> String {
        if self.me.as_ref().is_some_and(|m| m.key.starts_with(prefix)) {
            return self.me.as_ref().map(|m| m.name.clone()).unwrap_or_default();
        }
        self.contacts.iter().find(|c| c.key.starts_with(prefix)).map(|c| c.name.clone()).unwrap_or_else(|| hex(prefix))
    }

    pub fn chat_title(&self, chat: ChatId) -> String {
        match chat {
            ChatId::Channel(idx) => {
                self.channels.iter().find(|c| c.idx == idx).map(|c| c.name.clone()).unwrap_or_else(|| format!("Channel {idx}"))
            }
            ChatId::Contact(p) => self.contact_name(&p),
        }
    }

    pub(super) fn receive(&mut self, chat: ChatId, msg: Msg) {
        let c = self.chats.entry(chat).or_default();
        c.msgs.push(msg);
        c.unread += 1;
        if c.msgs.len() > HISTORY {
            let cut = c.msgs.len() - HISTORY;
            c.msgs.drain(..cut);
            // indexes of messages still waiting move down with the cut
            for a in self.acks.iter_mut().filter(|a| a.chat == chat) {
                a.i = a.i.saturating_sub(cut);
            }
        }
        self.changed();
    }

    pub(super) fn set_status(&mut self, chat: ChatId, i: usize, status: Status) {
        if let Some(m) = self.chats.get_mut(&chat).and_then(|c| c.msgs.get_mut(i)) {
            m.status = status;
            self.changed();
        }
    }

    /// The conversations, for the history file.
    pub fn save(&self) -> String {
        let list: Vec<(&ChatId, &Chat)> = self.chats.iter().collect();
        serde_json::to_string(&list).unwrap_or_default()
    }

    /// Conversations from the history file; one still Sending when it was saved never
    /// went out.
    pub fn load(&mut self, json: &str) {
        if let Ok(list) = serde_json::from_str::<Vec<(ChatId, Chat)>>(json) {
            for (id, mut chat) in list {
                for m in chat.msgs.iter_mut().filter(|m| m.status == Status::Sending) {
                    m.status = Status::Failed;
                }
                self.chats.insert(id, chat);
            }
            self.changed();
        }
    }
}
