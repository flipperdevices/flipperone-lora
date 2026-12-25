//! What the keys and the keyboard ask for: rows acted on, values stepped, text typed.

use super::*;

impl Companion {
    pub(super) fn ask(&mut self, what: Ask) {
        if self.typing.is_some() {
            return;
        }
        let (title, start) = {
            let m = self.lock();
            match &what {
                Ask::Message(chat) => (format!("To {}", m.chat_title(*chat)), String::new()),
                Ask::MessageWith(chat, start) => (format!("To {}", m.chat_title(*chat)), start.clone()),
                Ask::NodeCli => ("Command".into(), String::new()),
                Ask::NodeCliWith(start) => ("Command".into(), start.clone()),
                Ask::Name => ("Node Name".into(), m.me.as_ref().map(|me| me.name.clone()).unwrap_or_default()),
                Ask::Frequency => {
                    ("Frequency (MHz)".into(), self.draft.map(|d| format!("{:.3}", d.freq_khz as f64 / 1000.0)).unwrap_or_default())
                }
                Ask::Latitude => ("Latitude".into(), m.me.as_ref().map(|me| degrees(me.lat)).unwrap_or_default()),
                Ask::Longitude => ("Longitude".into(), m.me.as_ref().map(|me| degrees(me.lon)).unwrap_or_default()),
                Ask::Hashtag => ("Enter hashtag".into(), "#".into()),
                Ask::PrivateName | Ask::JoinName => ("Channel Name".into(), String::new()),
                Ask::JoinKey(_) => ("PSK (Hex)".into(), String::new()),
                Ask::Password(p) => (format!("Password for {}", m.contact_name(p)), String::new()),
            }
        };
        self.typing = Some((what, type_text(&title, &start)));
    }

    /// What the keyboard gave back.
    pub(super) fn answered(&mut self, what: Ask, text: String) {
        let now = link::unix_now();
        let mut m = link::lock(&self.model);
        match what {
            Ask::Message(chat) | Ask::MessageWith(chat, _) => {
                let max = m.max_text(chat);
                if m.send(chat, proto::clip(&text, max), now) {
                    (self.follow, self.scroll) = (true, None);
                }
            }
            Ask::NodeCli | Ask::NodeCliWith(_) => {
                match text.trim().strip_prefix("set tx ").map(|v| v.trim().parse::<i32>()) {
                    Some(Ok(dbm)) if dbm > i32::from(TX_LIMIT) => m.note_cli(text.trim().to_string(), "Not sent: at most 14 dBm on these modules"),
                    _ => m.run_cli(&text),
                }
                (self.follow, self.scroll) = (true, None);
            }
            Ask::Name => m.set_name(&text),
            Ask::Frequency => {
                if let (Some(d), Ok(mhz)) = (self.draft.as_mut(), text.trim().replace(',', ".").parse::<f64>()) {
                    if (150.0..=2500.0).contains(&mhz) {
                        d.freq_khz = (mhz * 1000.0).round() as u32;
                    }
                }
            }
            Ask::Latitude | Ask::Longitude => {
                let Some(me) = m.me.clone() else { return };
                let Some(v) = parse_degrees(&text, if what == Ask::Latitude { 90.0 } else { 180.0 }) else { return };
                let (lat, lon) = if what == Ask::Latitude { (v, me.lon) } else { (me.lat, v) };
                m.set_position(lat, lon);
            }
            Ask::Hashtag => {
                let tag = text.trim().trim_start_matches('#');
                if !tag.is_empty() {
                    let name = format!("#{tag}");
                    if m.add_channel(&name, proto::hashtag_secret(&name)).is_some() {
                        drop(m);
                        self.back();
                    }
                }
            }
            Ask::PrivateName => {
                let name = text.trim();
                if let (false, Some(secret)) = (name.is_empty(), proto::random_secret()) {
                    if m.add_channel(name, secret).is_some() {
                        drop(m);
                        self.back();
                    }
                }
            }
            Ask::JoinName => {
                let name = text.trim().to_string();
                if !name.is_empty() {
                    drop(m);
                    self.ask(Ask::JoinKey(name));
                }
            }
            Ask::JoinKey(name) => match proto::parse_secret(&text) {
                Some(secret) => {
                    if m.add_channel(&name, secret).is_some() {
                        drop(m);
                        self.back();
                    }
                }
                None => m.note_failed("channel"),
            },
            Ask::Password(p) => m.login(&p, &text),
        }
    }

    pub(super) fn perform(&mut self, act: Act) {
        let now = link::unix_now();
        match act {
            Act::None => {}
            Act::Go(v) => self.open(v),
            Act::Ask(a) => self.ask(a),
            Act::Back => self.back(),
            Act::Advert(flood) => self.lock().advert(flood),
            Act::Switch => self.switch.store(true, Ordering::Relaxed),
            Act::CloseOther => {
                if let Some(other) = radio_apps::other_running(link::APP) {
                    radio_apps::ask_to_close(&other);
                }
            }
            Act::MarkAllRead => self.lock().mark_all_read(),
            Act::MarkRead(chat) => self.lock().mark_read(chat),
            Act::JoinPublic => {
                if self.lock().add_channel("Public", proto::PUBLIC_SECRET).is_some() {
                    self.back();
                }
            }
            Act::Favourite(p) => self.lock().toggle_favourite(&p),
            Act::Share(p) => self.lock().share_contact(&p),
            Act::ForgetPath(p) => self.lock().reset_path(&p),
            Act::AddFound(key) => self.lock().add_discovered(&key),
            Act::Resend(chat, i) => {
                self.lock().resend(chat, i, now);
                self.back();
                self.to_bottom();
            }
            Act::Do(danger) => {
                {
                    let mut m = self.lock();
                    match danger {
                        Danger::RemoveContact(p) => m.remove_contact(&p),
                        Danger::DeleteChannel(idx) => m.remove_channel(idx),
                        Danger::ClearChat(chat) => m.clear_chat(chat),
                        Danger::ForgetDiscovered => m.delete_all_discovered(),
                        Danger::Reboot => m.reboot(),
                    }
                }
                // back past the confirmation and whatever it was about
                self.back();
                if !matches!(danger, Danger::ClearChat(_) | Danger::Reboot | Danger::ForgetDiscovered) {
                    while matches!(self.view(), View::ChannelMenu(_) | View::ContactMenu(_) | View::Chat(_) | View::ChatMenu(_) | View::Repeater(_) | View::ContactInfo(_) | View::ChannelInfo(_)) {
                        self.back();
                    }
                }
                if let Danger::ClearChat(_) = danger {
                    if matches!(self.view(), View::ChatMenu(_)) {
                        self.back();
                    }
                }
            }
            Act::SaveRadio => {
                if let Some(d) = self.draft {
                    self.lock().set_radio(d.freq_khz, d.bw_hz, d.sf, d.cr, d.tx.min(TX_LIMIT));
                }
            }
            Act::SyncTime => self.lock().sync_time(now),
            Act::Cli(i) => {
                let (cmd, arg, _) = NODE_COMMANDS[i];
                if cmd == "reboot" {
                    self.open(View::Confirm(Danger::Reboot));
                } else if arg.is_empty() {
                    self.lock().run_cli(cmd);
                    self.back();
                    self.to_bottom();
                } else {
                    self.back();
                    self.ask(Ask::NodeCliWith(format!("{cmd} ")));
                }
            }
            Act::RefreshContacts => self.lock().reload_contacts(),
            Act::RepeaterCli(p, i) => {
                let (cmd, arg, _) = REPEATER_COMMANDS[i];
                let chat = ChatId::Contact(p);
                // back to the conversation, where the answer comes, whichever way the list was opened
                while matches!(self.view(), View::RepeaterCommands(_) | View::ChatMenu(_)) {
                    self.back();
                }
                if arg.is_empty() && !confirm_first(cmd) {
                    let mut m = self.lock();
                    let max = m.max_text(chat);
                    m.send(chat, proto::clip(cmd, max), now);
                    drop(m);
                    self.to_bottom();
                } else if arg.is_empty() {
                    self.ask(Ask::MessageWith(chat, cmd.to_string()));
                } else {
                    self.ask(Ask::MessageWith(chat, format!("{cmd} ")));
                }
            }
            // the rest are values Left and Right step; Ok steps them forward
            other => self.adjust(&other, 1),
        }
    }

    /// Left (-1) or Right (+1) on a row with a value.
    pub(super) fn adjust(&mut self, act: &Act, by: i32) {
        let step = |i: usize, n: usize| (i as i32 + by).rem_euclid(n as i32) as usize;
        match act {
            Act::Filter => self.filter = FILTERS[step(FILTERS.iter().position(|f| *f == self.filter).unwrap_or(0), FILTERS.len())],
            Act::Sort => self.sort = SORTS[step(SORTS.iter().position(|s| *s == self.sort).unwrap_or(0), SORTS.len())],
            Act::Preset => {
                if let Some(d) = self.draft.as_mut() {
                    let i = match presets::matching(d.freq_khz, d.bw_hz, d.sf, d.cr) {
                        Some(i) => step(i, PRESETS.len()),
                        None if by > 0 => 0,
                        None => PRESETS.len() - 1,
                    };
                    let p = &PRESETS[i];
                    *d = Draft { freq_khz: p.freq_khz, bw_hz: p.bw_hz, sf: p.sf, cr: p.cr, tx: p.tx_dbm.min(TX_LIMIT) };
                }
            }
            Act::Bandwidth => {
                if let Some(d) = self.draft.as_mut() {
                    let i = BANDWIDTHS.iter().position(|b| *b == d.bw_hz).unwrap_or(6);
                    d.bw_hz = BANDWIDTHS[(i as i32 + by).clamp(0, BANDWIDTHS.len() as i32 - 1) as usize];
                }
            }
            Act::Sf => {
                if let Some(d) = self.draft.as_mut() {
                    d.sf = (d.sf as i32 + by).clamp(5, 12) as u8;
                }
            }
            Act::Cr => {
                if let Some(d) = self.draft.as_mut() {
                    d.cr = (d.cr as i32 + by).clamp(5, 8) as u8;
                }
            }
            Act::Tx => {
                if let Some(d) = self.draft.as_mut() {
                    d.tx = (d.tx as i32 + by).clamp(-9, i32::from(TX_LIMIT)) as i8;
                }
            }
            Act::LocPolicy => self.lock().set_other(|me| me.loc_policy = u8::from(me.loc_policy == 0)),
            Act::MultiAcks => self.lock().set_other(|me| me.multi_acks = u8::from(me.multi_acks == 0)),
            Act::Telemetry(shift) => {
                let shift = *shift;
                self.lock().set_other(|me| {
                    let v = (me.telemetry >> shift) & 3;
                    let v = (v as i32 + by).rem_euclid(3) as u8;
                    me.telemetry = (me.telemetry & !(3 << shift)) | (v << shift);
                });
            }
            Act::AutoBit(bit) => {
                let mut m = self.lock();
                let (config, hops) = m.autoadd.unwrap_or((0, 0));
                m.set_autoadd(config ^ bit, hops);
            }
            Act::HopLimit => {
                let mut m = self.lock();
                let (config, hops) = m.autoadd.unwrap_or((0, 0));
                m.set_autoadd(config, (hops as i32 + by).clamp(0, 64) as u8);
            }
            _ => {}
        }
    }
}
