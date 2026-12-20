//! What the keys and the keyboard ask for: rows acted on, values stepped, text typed.

use super::*;
use pb::config::PayloadVariant as C;
use pb::module_config::PayloadVariant as M;

impl Companion {
    pub(super) fn ask(&mut self, what: Ask) {
        if self.typing.is_some() {
            return;
        }
        let (title, start) = {
            let m = self.lock();
            let here = m.me().and_then(|me| me.position());
            match &what {
                Ask::Message(chat) => (format!("To {}", m.chat_title(*chat)), String::new()),
                Ask::LongName => ("Long name".into(), if let Draft::User { long, .. } = &self.draft { long.clone() } else { String::new() }),
                Ask::ShortName => ("Short name (4)".into(), if let Draft::User { short, .. } = &self.draft { short.clone() } else { String::new() }),
                Ask::ChannelName => (
                    "Channel name".into(),
                    if let Draft::Channel(c) = &self.draft { c.settings.as_ref().map(|s| s.name.clone()).unwrap_or_default() } else { String::new() },
                ),
                Ask::NewChannel => ("New channel name".into(), String::new()),
                Ask::Latitude => ("Latitude".into(), here.map(|h| format!("{:.6}", h.0)).unwrap_or_default()),
                Ask::Longitude => ("Longitude".into(), here.map(|h| format!("{:.6}", h.1)).unwrap_or_default()),
            }
        };
        self.typing = Some((what, type_text(&title, &start)));
    }

    /// What the keyboard gave back.
    pub(super) fn answered(&mut self, what: Ask, text: String) {
        let text = text.trim().to_string();
        match what {
            Ask::Message(chat) => {
                if link::lock(&self.model).send_text(chat, &text) {
                    self.scroll = None;
                }
            }
            Ask::LongName => {
                if let Draft::User { long, .. } = &mut self.draft {
                    if !text.is_empty() {
                        *long = meshtastic_companion::model::clip(&text, 39).to_string();
                    }
                }
            }
            Ask::ShortName => {
                if let Draft::User { short, .. } = &mut self.draft {
                    if !text.is_empty() {
                        *short = meshtastic_companion::model::clip(&text, 4).to_string();
                    }
                }
            }
            Ask::ChannelName => {
                if let Draft::Channel(c) = &mut self.draft {
                    c.settings.get_or_insert_with(Default::default).name = meshtastic_companion::model::clip(&text, 11).to_string();
                }
            }
            Ask::NewChannel => {
                let mut m = link::lock(&self.model);
                let free = m.channels.iter().find(|c| c.index > 0 && c.role == pb::channel::Role::Disabled as i32).map(|c| c.index);
                if let (Some(index), false) = (free, text.is_empty()) {
                    let channel = pb::Channel {
                        index,
                        role: pb::channel::Role::Secondary as i32,
                        settings: Some(pb::ChannelSettings {
                            name: meshtastic_companion::model::clip(&text, 11).to_string(),
                            psk: random_key(32),
                            ..Default::default()
                        }),
                    };
                    m.save_channel(channel);
                }
            }
            Ask::Latitude | Ask::Longitude => {
                let Ok(v) = text.replace(',', ".").parse::<f64>() else { return };
                let mut m = link::lock(&self.model);
                let (lat, lon) = m.me().and_then(|me| me.position()).unwrap_or((0.0, 0.0));
                let alt = m.me().and_then(|me| me.alt).unwrap_or(0);
                let (lat, lon) = if what == Ask::Latitude { (v, lon) } else { (lat, v) };
                if lat.abs() <= 90.0 && lon.abs() <= 180.0 {
                    m.set_fixed_position(lat, lon, alt);
                }
            }
        }
    }

    pub(super) fn perform(&mut self, act: Act) {
        match act {
            Act::None => {}
            Act::Go(v) => self.open(v),
            Act::Ask(a) => self.ask(a),
            Act::Back => self.back(),
            Act::Switch => self.switch.store(true, Ordering::Relaxed),
            Act::CloseOther => {
                if let Some(other) = radio_apps::other_running(link::APP) {
                    radio_apps::ask_to_close(&other);
                }
            }
            Act::MarkAllRead => {
                let mut m = self.lock();
                let chats: Vec<ChatId> = m.chats.keys().copied().collect();
                for c in chats {
                    m.mark_read(c);
                }
            }
            Act::MarkRead(chat) => self.lock().mark_read(chat),
            Act::Resend(chat, i) => {
                self.lock().resend(chat, i);
                self.back();
                self.scroll = None;
            }
            Act::Traceroute(num) => _ = self.lock().traceroute(num),
            Act::RequestPosition(num) => _ = self.lock().request_position(num),
            Act::ExchangeInfo(num) => _ = self.lock().exchange_user_info(num),
            Act::Favourite(num) => {
                let mut m = self.lock();
                let on = !m.nodes.get(&num).is_some_and(|n| n.favorite);
                m.set_favourite(num, on);
            }
            Act::Ignore(num) => {
                let mut m = self.lock();
                let on = !m.nodes.get(&num).is_some_and(|n| n.ignored);
                m.set_ignored(num, on);
            }
            Act::BroadcastInfo => _ = self.lock().broadcast_node_info(),
            Act::SyncTime => {
                let mut m = self.lock();
                if m.set_time(link::unix_now()) {
                    m.note("Time sent");
                }
            }
            Act::AddChannel => self.ask(Ask::NewChannel),
            Act::Do(danger) => self.dangerous(danger),
            Act::Save => self.save(),
            other => self.adjust(&other, 1),
        }
    }

    fn dangerous(&mut self, danger: Danger) {
        {
            let mut m = self.lock();
            match danger {
                Danger::RemoveNode(num) => _ = m.remove_node(num),
                Danger::ClearChat(chat) => m.clear_chat(chat),
                Danger::DeleteChannel(idx) => {
                    let gone = pb::Channel { index: i32::from(idx), role: pb::channel::Role::Disabled as i32, settings: Some(pb::ChannelSettings::default()) };
                    m.save_channel(gone);
                    m.clear_chat(ChatId::Channel(idx));
                }
                Danger::Reboot => _ = m.reboot(),
                Danger::ResetNodeDb => _ = m.reset_nodedb(true),
                Danger::FactoryConfig => _ = m.factory_reset_config(),
                Danger::FactoryDevice => _ = m.factory_reset_device(),
            }
        }
        // back past the confirmation, and past the page of what is gone
        self.back();
        if matches!(danger, Danger::RemoveNode(_) | Danger::DeleteChannel(_) | Danger::ClearChat(_)) {
            while matches!(self.view(), View::NodeMenu(_) | View::NodeInfo(_) | View::Channel(_) | View::ChatMenu(_))
                || matches!((danger, self.view()), (Danger::DeleteChannel(idx), View::Chat(ChatId::Channel(at))) if idx == at)
            {
                self.back();
            }
        }
    }

    /// The page's draft to the node.
    fn save(&mut self) {
        let draft = std::mem::replace(&mut self.draft, Draft::None);
        let ok = {
            let mut m = self.lock();
            match draft.clone() {
                Draft::User { long, short, unmessagable } => m.save_owner(&long, &short, unmessagable),
                Draft::Config(c) => m.save_config(c),
                Draft::Module(v) => m.save_module(v),
                Draft::Channel(c) => {
                    let ok = m.save_channel(c);
                    if ok {
                        m.note("Channel saved");
                    }
                    ok
                }
                Draft::None => false,
            }
        };
        if ok {
            self.back();
        } else {
            self.draft = draft;
        }
    }

    /// Left (-1) or Right (+1) on a row with a value; Ok steps it forward.
    pub(super) fn adjust(&mut self, act: &Act, by: i32) {
        let step = |i: usize, n: usize| (i as i32 + by).rem_euclid(n as i32) as usize;
        let flip = |b: &mut bool| *b = !*b;
        match act {
            Act::Filter => self.filter = FILTERS[step(FILTERS.iter().position(|f| *f == self.filter).unwrap_or(0), FILTERS.len())],
            Act::Sort => self.sort = SORTS[step(SORTS.iter().position(|s| *s == self.sort).unwrap_or(0), SORTS.len())],
            Act::Field(f) => match (&mut self.draft, *f) {
                (Draft::User { unmessagable, .. }, F::Unmessagable) => flip(unmessagable),
                (Draft::Config(C::Lora(l)), f) => match f {
                    F::Region => l.region = step_list(&REGIONS, l.region, by),
                    F::UsePreset => flip(&mut l.use_preset),
                    F::Preset => l.modem_preset = step_list(&PRESETS, l.modem_preset, by),
                    F::HopLimit => l.hop_limit = (l.hop_limit as i32 + by).clamp(0, 7) as u32,
                    // 0 is "the region's maximum", which these modules are not run at
                    F::TxPower => l.tx_power = (l.tx_power.max(1) + by).clamp(1, TX_LIMIT),
                    F::TxEnabled => flip(&mut l.tx_enabled),
                    F::FreqSlot => l.channel_num = (l.channel_num as i32 + by).clamp(0, 104) as u32,
                    F::RxBoost => flip(&mut l.sx126x_rx_boosted_gain),
                    F::IgnoreMqtt => flip(&mut l.ignore_mqtt),
                    F::OkToMqtt => flip(&mut l.config_ok_to_mqtt),
                    _ => {}
                },
                (Draft::Config(C::Device(d)), f) => match f {
                    F::Role => d.role = step_list(&ROLES, d.role, by),
                    F::Rebroadcast => d.rebroadcast_mode = step_list(&REBROADCAST, d.rebroadcast_mode, by),
                    F::NodeInfoSecs => d.node_info_broadcast_secs = step_secs(&NODEINFO_SECS, d.node_info_broadcast_secs, by),
                    _ => {}
                },
                (Draft::Config(C::Position(p)), f) => match f {
                    F::PosSecs => p.position_broadcast_secs = step_secs(&POSITION_SECS, p.position_broadcast_secs, by),
                    F::SmartPos => flip(&mut p.position_broadcast_smart_enabled),
                    F::GpsMode => p.gps_mode = step_list(&GPS_MODES, p.gps_mode, by),
                    _ => {}
                },
                (Draft::Config(C::Power(p)), F::PowerSaving) => flip(&mut p.is_power_saving),
                (Draft::Config(C::Security(s)), F::DebugLog) => flip(&mut s.debug_log_api_enabled),
                (Draft::Channel(c), f) => {
                    let s = c.settings.get_or_insert_with(Default::default);
                    match f {
                        F::ChKey => s.psk = next_key(&s.psk, by),
                        F::ChPrecision => {
                            let ms = s.module_settings.get_or_insert_with(Default::default);
                            let at = PRECISION.iter().position(|p| p.0 == ms.position_precision).unwrap_or(0);
                            ms.position_precision = PRECISION[step(at, PRECISION.len())].0;
                        }
                        F::ChUplink => flip(&mut s.uplink_enabled),
                        F::ChDownlink => flip(&mut s.downlink_enabled),
                        _ => {}
                    }
                }
                (Draft::Module(v), f) => match (v, f) {
                    (M::RangeTest(c), F::ModEnabled) => flip(&mut c.enabled),
                    (M::RangeTest(c), F::RangeSender) => c.sender = step_secs(&SENDER_SECS, c.sender, by),
                    (M::Telemetry(c), F::TeleDevice) => {
                        flip(&mut c.device_telemetry_enabled);
                        // the firmware keeps "never" while it is off: on means its default
                        if c.device_telemetry_enabled && c.device_update_interval >= 2_147_483_647 {
                            c.device_update_interval = 1800;
                        }
                    }
                    (M::Telemetry(c), F::TeleInterval) => c.device_update_interval = step_secs(&TELEMETRY_SECS, c.device_update_interval, by),
                    (M::NeighborInfo(c), F::ModEnabled) => flip(&mut c.enabled),
                    (M::NeighborInfo(c), F::NeighborInterval) => c.update_interval = step_secs(&NEIGHBOR_SECS, c.update_interval, by),
                    (M::NeighborInfo(c), F::NeighborLora) => flip(&mut c.transmit_over_lora),
                    (M::StoreForward(c), F::ModEnabled) => flip(&mut c.enabled),
                    (M::StoreForward(c), F::SfHeartbeat) => flip(&mut c.heartbeat),
                    _ => {}
                },
                _ => {}
            },
            _ => {}
        }
    }
}
