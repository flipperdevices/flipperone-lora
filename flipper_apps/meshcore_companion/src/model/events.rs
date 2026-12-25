//! What the node says, as it changes the model.

use super::*;

impl Model {
    pub fn on_event(&mut self, ev: Event, now_ms: u64) {
        self.now = now_ms;
        let wait = if ev.is_reply() { self.inflight.take().map(|(w, _)| w) } else { None };
        self.silent = 0;
        match ev {
            Event::Ok => match wait {
                Some(Await::Send(chat, i)) => self.set_status(chat, i, Status::Sent),
                Some(Await::Action(name)) => self.outcome(name, Outcome::Done),
                _ => {}
            },
            Event::Err(_) => {
                if let Some(w) = wait {
                    self.failed(w);
                }
            }
            Event::Sent { ack, timeout_ms, .. } => match wait {
                // a repeater's command line: no ACK comes, its reply will
                Some(Await::Send(chat @ ChatId::Contact(p), i)) if ack == 0 => {
                    self.set_status(chat, i, Status::Sent);
                    self.commands.insert(p, (i, now_ms));
                }
                Some(Await::Send(chat, i)) => {
                    self.set_status(chat, i, Status::Sent);
                    // the node's estimate, within reason, then a pause that doubles each try
                    let attempt = self.chats.get(&chat).and_then(|c| c.msgs.get(i)).map_or(0, |m| m.attempt);
                    let wait = u64::from(timeout_ms).clamp(2000, 45_000) + (1000 << attempt.min(5));
                    self.acks.push(Ack { code: ack, chat, i, deadline: now_ms + wait });
                }
                Some(Await::Login(p)) | Some(Await::Status(p)) => {
                    self.remote.insert(p, now_ms + REMOTE_TIMEOUT_MS.max(u64::from(timeout_ms) * 2));
                }
                Some(Await::Binary(p)) => {
                    self.binary.insert(ack, p);
                    self.remote.insert(p, now_ms + REMOTE_TIMEOUT_MS.max(u64::from(timeout_ms) * 2));
                }
                _ => {}
            },
            Event::SendConfirmed { ack, rtt_ms } => {
                if let Some(pos) = self.acks.iter().position(|a| a.code == ack) {
                    let a = self.acks.remove(pos);
                    self.set_status(a.chat, a.i, Status::Delivered { rtt_ms });
                }
            }
            Event::SelfInfo(s) => {
                self.me = Some(s);
                self.changed();
            }
            Event::DeviceInfo(d) => {
                if !self.queued(Await::Channel) {
                    for idx in 0..d.max_channels {
                        self.push(proto::get_channel(idx), Await::Channel);
                    }
                }
                self.dev = Some(d);
                self.changed();
            }
            Event::Battery { mv, used_kb, total_kb } => {
                self.battery_mv = Some(mv);
                self.storage_kb = Some((used_kb, total_kb));
                self.changed();
            }
            Event::Core { uptime_s, queue } => {
                self.stats.uptime_s = Some(uptime_s);
                self.stats.queue = queue;
                self.changed();
            }
            Event::Radio { noise_floor, rssi, snr, tx_air_s, rx_air_s } => {
                self.stats.noise_floor = Some(noise_floor);
                (self.stats.last_rssi, self.stats.last_snr) = (rssi, snr);
                (self.stats.tx_air_s, self.stats.rx_air_s) = (tx_air_s, rx_air_s);
                self.changed();
            }
            Event::Packets { recv, sent, recv_errors } => {
                (self.stats.recv, self.stats.sent, self.stats.recv_errors) = (recv, sent, recv_errors);
                self.changed();
            }
            Event::AutoAdd { config, max_hops } => {
                self.autoadd = Some((config, max_hops));
                // as meshcore-open: with auto-add on for everything, say so by type, so the
                // settings show what the node does and each type can be turned off
                if !self.migrated && self.me.as_ref().is_some_and(|m| m.manual_add & 1 == 0) {
                    self.migrated = true;
                    use proto::autoadd::*;
                    self.set_autoadd(config | CHAT | REPEATER | ROOM | SENSOR, max_hops);
                    self.set_other(|_| {});
                }
                self.changed();
            }
            Event::Binary { tag, data } => {
                if let Some(p) = self.binary.remove(&tag) {
                    self.remote.remove(&p);
                    if let Some((total, page)) = proto::parse_neighbours(&data) {
                        let entry = self.neighbours.entry(p).or_default();
                        entry.0 = total;
                        entry.1.extend(page);
                        let have = entry.1.len();
                        if have < usize::from(total) && have < NEIGHBOUR_PAGES * 14 && !data.is_empty() {
                            self.neighbours_page(&p, have as u16);
                        } else {
                            self.outcome("neighbours", Outcome::Done);
                        }
                    }
                    self.changed();
                }
            }
            Event::CliReply(text) => {
                let text = if text.trim().is_empty() { "OK".to_string() } else { text };
                self.node_cli.push((false, text));
                self.changed();
            }
            Event::ChannelInfo { idx, name, secret } => {
                self.channels.retain(|c| c.idx != idx);
                if !name.is_empty() {
                    self.channels.push(Channel { idx, name, secret });
                    self.channels.sort_by_key(|c| c.idx);
                }
                self.changed();
            }
            Event::ContactsStart(_) => self.loading.clear(),
            Event::Contact(c) => self.loading.push(c),
            Event::EndOfContacts(_) => {
                self.contacts = std::mem::take(&mut self.loading);
                // by when the node last heard of them: an advert's own time is the
                // sender's clock, which can be anything
                self.contacts.sort_by(|a, b| b.lastmod.cmp(&a.lastmod));
                let known: Vec<[u8; 32]> = self.contacts.iter().map(|c| c.key).collect();
                self.discovered.retain(|d| !known.contains(&d.key));
                if self.outcome_of("contacts") == Some(Outcome::Pending) {
                    self.outcome("contacts", Outcome::Done);
                }
                self.changed();
            }
            Event::ContactDeleted(key) => {
                self.contacts.retain(|c| c.key != key);
                self.changed();
            }
            Event::ChannelMsg { snr, channel, path_len, ts, text } => {
                let ts = self.sent_at(ts);
                let (from, body) = split_sender(&text);
                let msg = Msg { ts, from, text: body, out: false, status: Status::Received, snr, hops: hops(path_len), attempt: 0 };
                self.receive(ChatId::Channel(channel), msg);
                self.push(proto::sync_next_message(), Await::Sync);
            }
            Event::ContactMsg { snr, from, path_len, ts, author, text, .. } => {
                let ts = self.sent_at(ts);
                // a room server's post names its author; a repeater's reply is its own
                let name = match author {
                    Some(a) => self.name_by_prefix(&a),
                    None => self.contact_name(&from),
                };
                let msg = Msg { ts, from: name, text, out: false, status: Status::Received, snr, hops: hops(path_len), attempt: 0 };
                if let Some((i, at)) = self.commands.remove(&from) {
                    let rtt_ms = now_ms.saturating_sub(at).min(u64::from(u32::MAX)) as u32;
                    self.set_status(ChatId::Contact(from), i, Status::Delivered { rtt_ms });
                }
                self.receive(ChatId::Contact(from), msg);
                self.push(proto::sync_next_message(), Await::Sync);
            }
            Event::MsgWaiting => {
                if !self.queued(Await::Sync) {
                    self.push(proto::sync_next_message(), Await::Sync);
                }
            }
            Event::NewAdvert(c) => {
                self.discovered.retain(|d| d.key != c.key);
                self.discovered.insert(0, c);
                self.changed();
            }
            Event::Advert(_) | Event::PathUpdated(_) => self.refresh_contacts(),
            Event::ContactsFull => {}
            Event::LoginOk { from, admin } => {
                self.remote.remove(&from);
                self.logins.insert(from, Login::Ok { admin });
                self.changed();
            }
            Event::LoginFailed { from } => {
                self.remote.remove(&from);
                self.logins.insert(from, Login::Failed);
                self.changed();
            }
            Event::Status { from, stats } => {
                self.remote.remove(&from);
                self.statuses.insert(from, stats);
                self.changed();
            }
            Event::LogRx { snr, rssi } => {
                self.last_rx = Some((snr, rssi));
                self.rx_packets += 1;
                self.changed();
            }
            Event::NoMoreMessages | Event::CurrTime(_) | Event::Other(_) => {}
        }
    }

    /// The sender's time, unless its clock is plainly not set (a repeater after a restart
    /// counts from 1970), when ours stands in.
    fn sent_at(&self, ts: u32) -> u32 {
        const YEAR_2020: u32 = 1_577_836_800;
        if ts < YEAR_2020 && self.unix != 0 {
            self.unix
        } else {
            ts
        }
    }
}
