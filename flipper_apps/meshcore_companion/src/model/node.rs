//! The node's own settings and counters, and its command line.

use super::*;

impl Model {
    pub(super) fn act(&mut self, name: &'static str, cmd: Vec<u8>) -> bool {
        if !self.ready() {
            return false;
        }
        self.push(cmd, Await::Action(name));
        self.outcome(name, Outcome::Pending);
        true
    }

    pub(super) fn refresh_self(&mut self) {
        if !self.queue.iter().any(|(c, _)| c.first() == Some(&proto::cmd::APP_START)) {
            self.push(proto::app_start("Flipper One"), Await::Info);
        }
    }

    pub fn refresh_contacts(&mut self) {
        if self.ready() && !self.queued(Await::Contacts) {
            self.push(proto::get_contacts(), Await::Contacts);
        }
    }

    /// The contact list read again because the person asked: its row says how it went.
    pub fn reload_contacts(&mut self) {
        if self.ready() {
            self.outcome("contacts", Outcome::Pending);
            self.refresh_contacts();
        }
    }

    pub fn refresh_battery(&mut self) {
        if self.ready() && !self.queue.iter().any(|(c, _)| c.first() == Some(&proto::cmd::GET_BATT_AND_STORAGE)) {
            self.push(proto::get_battery(), Await::Info);
        }
    }

    /// Battery, storage and the node's counters, for the node's page.
    pub fn refresh_stats(&mut self) {
        if self.ready() && !self.queue.iter().any(|(c, _)| c.first() == Some(&proto::cmd::GET_STATS)) {
            for kind in 0..3 {
                self.push(proto::get_stats(kind), Await::Info);
            }
            self.refresh_battery();
        }
    }

    /// Noise floor and airtime, for the radio stats page.
    pub fn refresh_radio(&mut self) {
        if self.ready() && !self.queue.iter().any(|(c, _)| c.first() == Some(&proto::cmd::GET_STATS)) {
            self.push(proto::get_stats(1), Await::Info);
        }
    }

    pub fn advert(&mut self, flood: bool) {
        self.act(if flood { "flood advert" } else { "advert" }, proto::send_self_advert(flood));
    }

    pub fn set_name(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && self.act("name", proto::set_name(name)) {
            self.refresh_self();
        }
    }

    pub fn set_radio(&mut self, freq_khz: u32, bw_hz: u32, sf: u8, cr: u8, tx_dbm: i8) {
        if self.act("radio", proto::set_radio(freq_khz, bw_hz, sf, cr)) {
            self.push(proto::set_tx_power(tx_dbm), Await::Action("power"));
            self.refresh_self();
        }
    }

    /// Millionths of a degree.
    pub fn set_position(&mut self, lat: i32, lon: i32) {
        if self.act("position", proto::set_position(lat, lon)) {
            self.refresh_self();
        }
    }

    /// The flags `SET_OTHER_PARAMS` carries, from the current ones with `change` applied.
    /// Auto-add stays on by type (`set_autoadd`), so `manual_add` is always 1 here.
    pub fn set_other(&mut self, change: impl FnOnce(&mut SelfInfo)) {
        let Some(mut me) = self.me.clone() else { return };
        change(&mut me);
        if self.act("other", proto::set_other(1, me.telemetry, me.loc_policy, me.multi_acks)) {
            self.refresh_self();
        }
    }

    pub fn set_autoadd(&mut self, config: u8, max_hops: u8) {
        if self.act("autoadd", proto::set_autoadd(config, max_hops)) {
            self.push(proto::get_autoadd(), Await::Info);
        }
    }

    pub fn sync_time(&mut self, now_unix: u32) {
        self.act("time", proto::set_device_time(now_unix));
    }

    /// A line for the node's own command line.
    pub fn run_cli(&mut self, line: &str) {
        let line = line.trim();
        if line.len() >= 2 && self.ready() {
            self.node_cli.push((true, line.to_string()));
            self.push(proto::run_cli(line), Await::Cli);
            self.changed();
        }
    }

    /// A line in the node's command log that the app wrote itself, with what it said.
    pub fn note_cli(&mut self, typed: String, answer: &str) {
        self.node_cli.push((true, typed));
        self.node_cli.push((false, answer.to_string()));
        self.changed();
    }

    /// The node restarts without answering: its row says the command went.
    pub fn reboot(&mut self) {
        if self.ready() {
            self.push(proto::reboot(), Await::Plain);
            self.outcome("reboot", Outcome::Done);
        }
    }
}
