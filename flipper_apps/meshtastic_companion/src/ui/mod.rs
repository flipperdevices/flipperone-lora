//! The pages, laid out after the Meshtastic web client: messages, nodes, channels and the
//! node's settings, each a menu, with a conversation painted so every script shows and
//! Write putting up the keyboard.

use radio_panel::nav::Nav;
use flipctl_app::paint::Surface;
use flipctl_app::theme::{color, metric, PANEL_W};
use flipctl_app::{heading, item, pair, rule, text, type_text, App, Item, Key, Page, Row, Text, Typing, Ui};
use meshtastic_companion::link::{self, Shared};
use meshtastic_companion::model::{error_label, preset_name, ChatId, Link, Model, Node, Status};
use meshtastic_companion::proto::pb;
use meshtastic_companion::text::{self as txt, Line, Piece};
use meshtastic_companion::unifont;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod actions;
mod app;
mod channels;
mod chat;
mod common;
mod home;
mod messages;
mod modules;
mod nodes;
mod settings;

use channels::*;
use chat::*;
use common::*;
use home::*;
use messages::*;
use modules::*;
use nodes::*;
use settings::*;

/// These modules are not run above 14 dBm.
const TX_LIMIT: i32 = 14;
const LABEL_PX: u32 = 150;

#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Home,
    Messages,
    NewDirect,
    Chat(ChatId),
    ChatMenu(ChatId),
    Nodes,
    NodeMenu(u32),
    NodeInfo(u32),
    Trace(u32),
    Channels,
    Channel(u8),
    ChannelInfo(u8),
    Settings,
    DeviceInfo,
    User,
    Lora,
    Device,
    Position,
    Power,
    Security,
    Modules,
    Module(Mod),
    Admin,
    Confirm(Danger),
}

/// The modules offered: the ones that need nothing the modem lacks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mod {
    RangeTest,
    Telemetry,
    NeighborInfo,
    StoreForward,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Danger {
    RemoveNode(u32),
    ClearChat(ChatId),
    DeleteChannel(u8),
    Reboot,
    ResetNodeDb,
    FactoryConfig,
    FactoryDevice,
}

/// What a keyboard is up for.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Message(ChatId),
    LongName,
    ShortName,
    ChannelName,
    NewChannel,
    Latitude,
    Longitude,
}

/// A value on a settings page that Left and Right (or Ok) change.
#[derive(Clone, Copy, Debug, PartialEq)]
enum F {
    Unmessagable,
    Region,
    UsePreset,
    Preset,
    HopLimit,
    TxPower,
    TxEnabled,
    FreqSlot,
    RxBoost,
    IgnoreMqtt,
    OkToMqtt,
    Role,
    Rebroadcast,
    NodeInfoSecs,
    PosSecs,
    SmartPos,
    GpsMode,
    PowerSaving,
    DebugLog,
    ChKey,
    ChPrecision,
    ChUplink,
    ChDownlink,
    ModEnabled,
    RangeSender,
    TeleDevice,
    TeleInterval,
    NeighborInterval,
    NeighborLora,
    SfHeartbeat,
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    None,
    Go(View),
    Ask(Ask),
    Back,
    Switch,
    /// Ask the modem's other app to close, so this one can have the modem.
    CloseOther,
    MarkAllRead,
    MarkRead(ChatId),
    Resend(ChatId, usize),
    Do(Danger),
    Traceroute(u32),
    RequestPosition(u32),
    ExchangeInfo(u32),
    Favourite(u32),
    Ignore(u32),
    BroadcastInfo,
    SyncTime,
    AddChannel,
    Field(F),
    Save,
    Filter,
    Sort,
}

/// The settings page being edited: a copy, sent when saved.
#[derive(Clone, Debug, PartialEq)]
enum Draft {
    None,
    User { long: String, short: String, unmessagable: bool },
    Config(pb::config::PayloadVariant),
    Module(pb::module_config::PayloadVariant),
    Channel(pb::Channel),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    All,
    Favourites,
    Recent,
    Direct,
    WithPosition,
}

const FILTERS: [Filter; 5] = [Filter::All, Filter::Favourites, Filter::Recent, Filter::Direct, Filter::WithPosition];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sort {
    Heard,
    Name,
    Hops,
    Snr,
}

const SORTS: [Sort; 4] = [Sort::Heard, Sort::Name, Sort::Hops, Sort::Snr];

pub struct Companion {
    model: Shared,
    switch: Arc<AtomicBool>,
    /// The way back, and the ids flipctl keeps each page's cursor by.
    nav: Nav<View>,
    typing: Option<(Ask, Typing)>,
    /// A conversation's first line on screen once the person has scrolled; none while it
    /// keeps to its newest line.
    scroll: Option<usize>,
    filter: Filter,
    sort: Sort,
    draft: Draft,
}

impl Companion {
    pub fn new() -> Self {
        let model = Arc::new(Mutex::new(Model::new()));
        radio_apps::watch_close_requests();
        let switch = link::start(model.clone(), Arc::new(flipctl_app::redraw));
        Companion {
            model,
            switch,
            nav: Nav::new(View::Home, id(View::Home)),
            typing: None,
            scroll: None,
            filter: Filter::All,
            sort: Sort::Heard,
            draft: Draft::None,
        }
    }

    fn view(&self) -> View {
        self.nav.view()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Model> {
        link::lock(&self.model)
    }

    fn open(&mut self, v: View) {
        {
            let m = link::lock(&self.model);
            let config = |want: fn(&pb::config::PayloadVariant) -> bool| m.config.iter().find(|c| want(c)).cloned();
            use pb::config::PayloadVariant as C;
            let draft = match v {
                View::User => m.me().map(|me| Draft::User {
                    long: me.long_name.clone(),
                    short: me.short_name.clone(),
                    unmessagable: m.my_user.as_ref().and_then(|u| u.is_unmessagable).unwrap_or(false),
                }),
                View::Lora => config(|c| matches!(c, C::Lora(_))).map(Draft::Config),
                View::Device => config(|c| matches!(c, C::Device(_))).map(Draft::Config),
                View::Position => config(|c| matches!(c, C::Position(_))).map(Draft::Config),
                View::Power => config(|c| matches!(c, C::Power(_))).map(Draft::Config),
                View::Security => config(|c| matches!(c, C::Security(_))).map(Draft::Config),
                View::Module(md) => module_of(&m, md).map(Draft::Module),
                View::Channel(idx) => m.channels.iter().find(|c| c.index == i32::from(idx)).cloned().map(Draft::Channel),
                _ => None,
            };
            if let Some(d) = draft {
                self.draft = d;
            }
        }
        if let View::Chat(chat) = v {
            self.lock().mark_read(chat);
            self.scroll = None;
        }
        self.nav.open(v, id(v));
    }

    fn back(&mut self) {
        self.nav.back();
    }

    /// The rows of a menu page and what Ok does on each.
    fn menu(&self, m: &Model, view: View) -> Vec<(Item, Act)> {
        match view {
            View::Home => home(m),
            View::Messages => conversations(m),
            View::NewDirect => new_direct(m),
            View::ChatMenu(chat) => chat_menu(m, chat),
            View::Nodes => nodes(m, self.filter, self.sort),
            View::NodeMenu(num) => node_menu(m, num),
            View::Channels => channels(m),
            View::Channel(idx) => channel(idx, &self.draft),
            View::Settings => settings(m),
            View::User => user(&self.draft),
            View::Lora => lora(&self.draft),
            View::Device => device(&self.draft),
            View::Position => position(m, &self.draft),
            View::Power => power(&self.draft),
            View::Security => security(&self.draft),
            View::Modules => modules(m),
            View::Module(_) => module(&self.draft),
            View::Admin => admin(m),
            View::Confirm(d) => confirm(m, d),
            _ => Vec::new(),
        }
    }

    fn is_menu(view: View) -> bool {
        !matches!(view, View::Chat(_) | View::NodeInfo(_) | View::Trace(_) | View::ChannelInfo(_) | View::DeviceInfo)
    }
}

fn id(view: View) -> &'static str {
    match view {
        View::Home => "home",
        View::Messages => "messages",
        View::NewDirect => "new-direct",
        View::Chat(_) => "chat",
        View::ChatMenu(_) => "chat-menu",
        View::Nodes => "nodes",
        View::NodeMenu(_) => "node-menu",
        View::NodeInfo(_) => "node-info",
        View::Trace(_) => "trace",
        View::Channels => "channels",
        View::Channel(_) => "channel",
        View::ChannelInfo(_) => "channel-info",
        View::Settings => "settings",
        View::DeviceInfo => "device-info",
        View::User => "user",
        View::Lora => "lora",
        View::Device => "device",
        View::Position => "position",
        View::Power => "power",
        View::Security => "security",
        View::Modules => "modules",
        View::Module(_) => "module",
        View::Admin => "admin",
        View::Confirm(_) => "confirm",
    }
}
