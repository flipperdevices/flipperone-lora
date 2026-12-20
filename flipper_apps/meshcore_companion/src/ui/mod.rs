//! The pages, laid out after meshcore-open: channels, contacts and the node's settings,
//! each a menu, with a conversation as a log and Write putting up the keyboard.

use radio_panel::nav::Nav;
use flipctl_app::paint::Surface;
use flipctl_app::theme::{color, metric, PANEL_W};
use flipctl_app::{heading, item, pair, rule, text, type_text, App, Item, Key, Page, Row, Text, Typing, Ui};
use meshcore_companion::link::{self, Shared};
use meshcore_companion::model::{hex, ChatId, Link, Login, Model, Outcome, Status};
use meshcore_companion::presets::{self, BANDWIDTHS, PRESETS};
use meshcore_companion::proto::{self, adv, autoadd, Contact};
use meshcore_companion::text::{self as txt, Line, Piece};
use meshcore_companion::unifont;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod actions;
mod app;
mod channels;
mod chat;
mod cli;
mod common;
mod contacts;
mod home;
mod repeater;
mod settings;

use channels::*;
use chat::*;
use cli::*;
use common::*;
use contacts::*;
use home::*;
use repeater::*;
use settings::*;

/// These modules are not run above 14 dBm.
const TX_LIMIT: i8 = 14;

const LABEL_PX: u32 = 150;

#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Home,
    Channels,
    ChannelMenu(u8),
    ChannelInfo(u8),
    AddChannel,
    Contacts,
    ContactMenu([u8; 6]),
    ContactInfo([u8; 6]),
    Discovered,
    Chat(ChatId),
    ChatMenu(ChatId),
    Repeater([u8; 6]),
    Status([u8; 6]),
    Neighbours([u8; 6]),
    Settings,
    DeviceInfo,
    Radio,
    RadioStats,
    Location,
    Privacy,
    AutoAdd,
    NodeCli,
    CliCommands,
    RepeaterCommands([u8; 6]),
    Confirm(Danger),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Danger {
    RemoveContact([u8; 6]),
    DeleteChannel(u8),
    ClearChat(ChatId),
    ForgetDiscovered,
    Reboot,
}

/// What a keyboard is up for.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Message(ChatId),
    /// A message with something already typed: a command from a list.
    MessageWith(ChatId, String),
    NodeCli,
    NodeCliWith(String),
    Name,
    Frequency,
    Latitude,
    Longitude,
    Hashtag,
    PrivateName,
    JoinName,
    JoinKey(String),
    Password([u8; 6]),
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    None,
    Go(View),
    Ask(Ask),
    Advert(bool),
    Switch,
    /// Ask the modem's other app to close, so this one can have the modem.
    CloseOther,
    MarkAllRead,
    MarkRead(ChatId),
    JoinPublic,
    Favourite([u8; 6]),
    Share([u8; 6]),
    ForgetPath([u8; 6]),
    AddFound([u8; 32]),
    Resend(ChatId, usize),
    Do(Danger),
    Back,
    Filter,
    Sort,
    Preset,
    Bandwidth,
    Sf,
    Cr,
    Tx,
    SaveRadio,
    LocPolicy,
    MultiAcks,
    Telemetry(u8),
    AutoBit(u8),
    HopLimit,
    SyncTime,
    RefreshContacts,
    Cli(usize),
    RepeaterCli([u8; 6], usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    All,
    Favourites,
    Users,
    Repeaters,
    Rooms,
}

const FILTERS: [Filter; 5] = [Filter::All, Filter::Favourites, Filter::Users, Filter::Repeaters, Filter::Rooms];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sort {
    Heard,
    Latest,
    Name,
}

const SORTS: [Sort; 3] = [Sort::Heard, Sort::Latest, Sort::Name];

#[derive(Clone, Copy, Debug)]
struct Draft {
    freq_khz: u32,
    bw_hz: u32,
    sf: u8,
    cr: u8,
    tx: i8,
}

pub struct Companion {
    model: Shared,
    switch: Arc<AtomicBool>,
    /// The way back, and the ids flipctl keeps each page's cursor by.
    nav: Nav<View>,
    typing: Option<(Ask, Typing)>,
    /// A conversation stays on its newest line until the person scrolls up.
    follow: bool,
    filter: Filter,
    sort: Sort,
    draft: Option<Draft>,
    polled: Instant,
    /// A conversation's first line on screen once the person has scrolled; none while it
    /// keeps to its newest line.
    scroll: Option<usize>,
    /// The command under the cursor in the node's command list, and in a repeater's.
    cli_sel: usize,
    rep_sel: usize,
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
            follow: true,
            filter: Filter::All,
            sort: Sort::Heard,
            draft: None,
            polled: Instant::now(),
            scroll: None,
            cli_sel: 0,
            rep_sel: 0,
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
            let mut m = link::lock(&self.model);
            match v {
                View::Chat(chat) => m.mark_read(chat),
                View::Status(p) => m.request_status(&p),
                View::Neighbours(p) => m.request_neighbours(&p),
                View::DeviceInfo => m.refresh_stats(),
                View::RadioStats => m.refresh_radio(),
                _ => {}
            }
            if v == View::Radio {
                self.draft = m.me.as_ref().map(|me| Draft {
                    freq_khz: me.freq_khz,
                    bw_hz: me.bw_hz,
                    sf: me.sf,
                    cr: me.cr,
                    tx: me.tx_power.min(TX_LIMIT),
                });
            }
        }
        match v {
            View::Chat(_) | View::NodeCli => self.to_bottom(),
            // a command list opened anew starts at its first command
            View::CliCommands => self.cli_sel = 0,
            View::RepeaterCommands(_) => self.rep_sel = 0,
            _ => {}
        }
        self.nav.open(v, id(v));
    }

    /// The repeater a conversation is with, if it is with one: its CLI.
    fn repeater_of(&self, chat: ChatId) -> Option<[u8; 6]> {
        match chat {
            ChatId::Contact(p) if self.lock().contact(&p).is_some_and(|c| c.kind == adv::REPEATER) => Some(p),
            _ => None,
        }
    }

    fn to_bottom(&mut self) {
        self.follow = true;
        self.scroll = None;
    }

    fn back(&mut self) {
        self.nav.back();
    }

    /// The rows of a menu page and what Ok does on each.
    fn menu(&self, m: &Model, view: View) -> Vec<(Item, Act)> {
        match view {
            View::Home => home(m),
            View::Channels => channels(m),
            View::ChannelMenu(idx) => channel_menu(m, idx),
            View::AddChannel => add_channel(m),
            View::Contacts => contacts(m, self.filter, self.sort),
            View::ContactMenu(p) => contact_menu(m, p),
            View::Discovered => discovered(m),
            View::ChatMenu(chat) => chat_menu(m, chat),
            View::Repeater(p) => repeater(m, p),
            View::Settings => settings(m),
            View::Radio => radio(m, self.draft),
            View::Location => location(m),
            View::Privacy => privacy(m),
            View::AutoAdd => auto_add(m),
            View::Confirm(d) => confirm(m, d),
            _ => Vec::new(),
        }
    }

    fn is_menu(view: View) -> bool {
        !matches!(
            view,
            View::Chat(_)
                | View::NodeCli
                | View::ChannelInfo(_)
                | View::ContactInfo(_)
                | View::Status(_)
                | View::Neighbours(_)
                | View::DeviceInfo
                | View::RadioStats
                | View::CliCommands
                | View::RepeaterCommands(_)
        )
    }
}

fn id(view: View) -> &'static str {
    match view {
        View::Home => "home",
        View::Channels => "channels",
        View::ChannelMenu(_) => "channel-menu",
        View::ChannelInfo(_) => "channel-info",
        View::AddChannel => "add-channel",
        View::Contacts => "contacts",
        View::ContactMenu(_) => "contact-menu",
        View::ContactInfo(_) => "contact-info",
        View::Discovered => "discovered",
        View::Chat(_) => "chat",
        View::ChatMenu(_) => "chat-menu",
        View::Repeater(_) => "repeater",
        View::Status(_) => "status",
        View::Neighbours(_) => "neighbours",
        View::Settings => "settings",
        View::DeviceInfo => "device",
        View::Radio => "radio",
        View::RadioStats => "radio-stats",
        View::Location => "location",
        View::Privacy => "privacy",
        View::AutoAdd => "auto-add",
        View::NodeCli => "node-cli",
        View::CliCommands => "cli-commands",
        View::RepeaterCommands(_) => "repeater-commands",
        View::Confirm(_) => "confirm",
    }
}
