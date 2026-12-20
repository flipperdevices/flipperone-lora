//! Contacts and the nodes behind them: paths, favourites, logins, status, neighbours.

use super::*;

impl Model {
    pub fn contact(&self, prefix: &[u8; 6]) -> Option<&Contact> {
        self.contacts.iter().find(|c| &c.key[..6] == prefix)
    }

    pub(super) fn contact_key(&self, prefix: &[u8; 6]) -> Option<[u8; 32]> {
        self.contact(prefix).map(|c| c.key)
    }

    pub fn reset_path(&mut self, prefix: &[u8; 6]) {
        if let Some(key) = self.contact_key(prefix) {
            if self.act("path", proto::reset_path(&key)) {
                self.refresh_contacts();
            }
        }
    }

    pub fn share_contact(&mut self, prefix: &[u8; 6]) {
        if let Some(key) = self.contact_key(prefix) {
            self.act("share", proto::share_contact(&key));
        }
    }

    pub fn remove_contact(&mut self, prefix: &[u8; 6]) {
        if let Some(key) = self.contact_key(prefix) {
            if self.act("remove", proto::remove_contact(&key)) {
                self.chats.remove(&ChatId::Contact(*prefix));
                self.refresh_contacts();
            }
        }
    }

    pub fn toggle_favourite(&mut self, prefix: &[u8; 6]) {
        let Some(c) = self.contact(prefix) else { return };
        let record = c.with_flags(c.flags ^ proto::FAVOURITE);
        if self.act("favourite", proto::add_contact(&record)) {
            self.refresh_contacts();
        }
    }

    /// Add a node heard while auto-add is off.
    pub fn add_discovered(&mut self, key: &[u8; 32]) {
        let Some(c) = self.discovered.iter().find(|d| &d.key == key).cloned() else { return };
        if self.act("add", proto::add_contact(&c.raw)) {
            self.discovered.retain(|d| &d.key != key);
            self.refresh_contacts();
        }
    }

    pub fn login(&mut self, prefix: &[u8; 6], password: &str) {
        let Some(key) = self.contact_key(prefix) else { return };
        if self.ready() {
            self.push(proto::login(&key, password), Await::Login(*prefix));
            self.logins.insert(*prefix, Login::Pending);
            self.changed();
        }
    }

    pub fn logout(&mut self, prefix: &[u8; 6]) {
        let Some(key) = self.contact_key(prefix) else { return };
        if self.ready() {
            self.push(proto::logout(&key), Await::Plain);
            self.logins.remove(prefix);
            self.changed();
        }
    }

    pub fn request_status(&mut self, prefix: &[u8; 6]) {
        let Some(key) = self.contact_key(prefix) else { return };
        if self.ready() && !self.status_pending(prefix) {
            self.push(proto::status_request(&key), Await::Status(*prefix));
            self.changed();
        }
    }

    pub fn status_pending(&self, prefix: &[u8; 6]) -> bool {
        self.remote.contains_key(prefix) || self.queued(Await::Status(*prefix)) || self.queued(Await::Binary(*prefix))
    }

    /// Ask a repeater for its neighbours, from the start.
    pub fn request_neighbours(&mut self, prefix: &[u8; 6]) {
        if self.ready() && !self.status_pending(prefix) {
            self.neighbours.remove(prefix);
            self.outcome("neighbours", Outcome::Pending);
            self.neighbours_page(prefix, 0);
        }
    }

    pub(super) fn neighbours_page(&mut self, prefix: &[u8; 6], offset: u16) {
        if let Some(key) = self.contact_key(prefix) {
            self.push(proto::neighbours_request(&key, offset), Await::Binary(*prefix));
        }
    }

    /// A neighbour's name, when it is one of the contacts.
    pub fn name_of_prefix(&self, prefix: &[u8]) -> String {
        self.name_by_prefix(prefix)
    }

    pub fn delete_discovered(&mut self, key: &[u8; 32]) {
        self.discovered.retain(|d| &d.key != key);
        self.changed();
    }

    pub fn delete_all_discovered(&mut self) {
        self.discovered.clear();
        self.changed();
    }
}
