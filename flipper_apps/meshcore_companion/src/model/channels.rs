//! Channel slots: finding a free one, adding and clearing.

use super::*;

impl Model {
    /// The first slot no channel uses.
    pub fn free_slot(&self) -> Option<u8> {
        let max = self.dev.as_ref().map_or(8, |d| d.max_channels);
        (0..max).find(|i| self.channels.iter().all(|c| c.idx != *i))
    }

    pub fn add_channel(&mut self, name: &str, secret: [u8; 16]) -> Option<u8> {
        let idx = self.free_slot()?;
        if self.channels.iter().any(|c| c.secret == secret) {
            self.outcome("channel", Outcome::Failed);
            return None;
        }
        self.chats.remove(&ChatId::Channel(idx));
        if self.act("channel", proto::set_channel(idx, name, &secret)) {
            self.push(proto::get_channel(idx), Await::Channel);
        }
        Some(idx)
    }

    pub fn remove_channel(&mut self, idx: u8) {
        if self.act("channel", proto::set_channel(idx, "", &[0; 16])) {
            self.chats.remove(&ChatId::Channel(idx));
            self.push(proto::get_channel(idx), Await::Channel);
        }
    }
}
