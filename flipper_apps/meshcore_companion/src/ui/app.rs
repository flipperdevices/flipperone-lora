//! The app as flipctl drives it: the page, the soft keys, the keys and the clock.

use super::*;

impl App for Companion {
    fn page(&self) -> Page {
        let view = self.view();
        let m = self.lock();
        let page = if Self::is_menu(view) {
            Page::menu(self.menu(&m, view).into_iter().map(|(i, _)| fit_row(i)).collect())
        } else {
            match view {
                View::Chat(chat) => {
                    let mut title = m.chat_title(chat);
                    if let ChatId::Contact(p) = chat {
                        if let Some(c) = m.contact(&p) {
                            title = format!("{} · {}", title, route(c));
                        }
                    }
                    let lines = self.chat_lines(&m, chat);
                    let (first, _) = window(&lines, self.scroll);
                    chat_page(&txt::fit(&title, 240), &lines, first)
                }
                View::NodeCli => Page::log("Companion CLI", self.log_lines(&m)),
                View::ChannelInfo(idx) => channel_info(&m, idx),
                View::ContactInfo(p) => contact_info(&m, p),
                View::Status(p) => status(&m, p),
                View::Neighbours(p) => neighbours(&m, p),
                View::DeviceInfo => device_info(&m),
                View::RadioStats => radio_stats(&m),
                View::CliCommands => cli_commands_page(NODE_COMMANDS, self.cli_sel),
                View::RepeaterCommands(_) => cli_commands_page(REPEATER_COMMANDS, self.rep_sel),
                _ => Page::detail(Vec::new()),
            }
        };
        page.id(self.nav.id())
    }

    fn buttons(&self) -> [&str; 5] {
        match self.view() {
            View::Channels | View::Contacts => ["Close", "Menu", "", "", ""],
            // a repeater's conversation is its command line
            View::Chat(chat) if self.repeater_of(chat).is_some() => ["Close", "Menu", "", "Cmds", "Write"],
            View::Chat(_) => ["Close", "Menu", "", "", "Write"],
            View::NodeCli => ["Close", "", "", "Cmds", "Write"],
            View::CliCommands if NODE_COMMANDS[self.cli_sel].1.is_empty() => ["Close", "", "", "", "Send"],
            View::CliCommands => ["Close", "", "", "", "Type"],
            View::RepeaterCommands(_) => {
                let (cmd, arg, _) = REPEATER_COMMANDS[self.rep_sel];
                if arg.is_empty() && !confirm_first(cmd) {
                    ["Close", "", "", "", "Send"]
                } else {
                    ["Close", "", "", "", "Type"]
                }
            }
            View::Radio => ["Close", "", "", "", "Save"],
            View::Status(_) | View::Neighbours(_) | View::DeviceInfo => ["Close", "", "", "", "Refresh"],
            _ => ["Close", "", "", "", ""],
        }
    }

    fn key(&mut self, key: Key, ui: &mut Ui) -> bool {
        let here = self.nav.id();
        let used = self.on_key(key, ui);
        settle(&mut self.nav, here, ui);
        used
    }

    fn every(&self) -> Option<Duration> {
        match self.view() {
            _ if self.typing.is_some() => Some(Duration::from_millis(250)),
            View::Chat(_) | View::NodeCli => Some(Duration::from_millis(250)),
            View::RadioStats | View::DeviceInfo | View::Status(_) | View::Neighbours(_) => Some(Duration::from_secs(1)),
            // outcomes ("sent", "saved") fade out on their own
            _ => Some(Duration::from_secs(1)),
        }
    }

    fn tick(&mut self, ui: &mut Ui) {
        if radio_apps::close_requested() {
            ui.close();
            return;
        }
        if let Some((_, typing)) = self.typing.as_ref() {
            if let Some(answer) = typing.take() {
                let (what, _) = self.typing.take().expect("typing");
                let here = self.nav.id();
                match answer {
                    Ok(Some(text)) => self.answered(what, text),
                    Ok(None) => {}
                    Err(e) => eprintln!("keyboard: {e}"),
                }
                settle(&mut self.nav, here, ui);
            }
        }
        let poll = self.polled.elapsed();
        match self.view() {
            View::Chat(chat) => self.lock().mark_read(chat),
            View::NodeCli => {
                if self.follow {
                    ui.scroll_to(usize::MAX);
                }
            }
            View::RadioStats if poll > Duration::from_secs(2) => {
                self.polled = Instant::now();
                self.lock().refresh_radio();
            }
            View::DeviceInfo if poll > Duration::from_secs(10) => {
                self.polled = Instant::now();
                self.lock().refresh_stats();
            }
            _ => {}
        }
    }

    fn close(&mut self) {
        link::save(&self.model);
    }
}

/// A page that has closed starts at its top next time: flipctl keeps its cursor by id, and
/// this, the key's or the tick's, is the only moment `ui` is that page's.
fn settle(nav: &mut Nav<View>, id: &'static str, ui: &mut Ui) {
    if nav.settle(id) {
        ui.select(0);
        ui.scroll_to(0);
    }
}

impl Companion {
    fn on_key(&mut self, key: Key, ui: &mut Ui) -> bool {
        let view = self.view();
        if key == Key::Back {
            if self.nav.depth() <= 1 {
                return false;
            }
            self.back();
            return true;
        }
        if Self::is_menu(view) {
            let act = {
                let m = self.lock();
                self.menu(&m, view).into_iter().nth(ui.selected()).map(|(_, a)| a).unwrap_or(Act::None)
            };
            match key {
                Key::Ok => self.perform(act),
                Key::Left => self.adjust(&act, -1),
                Key::Right => self.adjust(&act, 1),
                Key::View => {
                    let target = match (view, &act) {
                        (View::Channels, Act::Go(View::Chat(ChatId::Channel(idx)))) => Some(View::ChannelMenu(*idx)),
                        (View::Contacts, Act::Go(View::Chat(ChatId::Contact(p)) | View::Repeater(p) | View::ContactMenu(p))) => {
                            Some(View::ContactMenu(*p))
                        }
                        _ => None,
                    };
                    match target {
                        Some(v) => self.open(v),
                        None => return false,
                    }
                }
                Key::Run if view == View::Radio => self.perform(Act::SaveRadio),
                _ => return false,
            }
            return true;
        }
        match (view, key) {
            (View::Chat(chat), Key::Ok | Key::Run) => self.ask(Ask::Message(chat)),
            (View::Chat(chat), Key::View) => self.open(View::ChatMenu(chat)),
            (View::Chat(chat), Key::Edit) => match self.repeater_of(chat) {
                Some(p) => self.open(View::RepeaterCommands(p)),
                None => return false,
            },
            (View::NodeCli, Key::Ok | Key::Run) => self.ask(Ask::NodeCli),
            (View::NodeCli, Key::Edit) => self.open(View::CliCommands),
            (View::CliCommands, Key::Up) => self.cli_sel = (self.cli_sel + NODE_COMMANDS.len() - 1) % NODE_COMMANDS.len(),
            (View::CliCommands, Key::Down) => self.cli_sel = (self.cli_sel + 1) % NODE_COMMANDS.len(),
            (View::CliCommands, Key::Ok | Key::Run) => self.perform(Act::Cli(self.cli_sel)),
            (View::RepeaterCommands(_), Key::Up) => self.rep_sel = (self.rep_sel + REPEATER_COMMANDS.len() - 1) % REPEATER_COMMANDS.len(),
            (View::RepeaterCommands(_), Key::Down) => self.rep_sel = (self.rep_sel + 1) % REPEATER_COMMANDS.len(),
            (View::RepeaterCommands(p), Key::Ok | Key::Run) => self.perform(Act::RepeaterCli(p, self.rep_sel)),
            (View::Status(p), Key::Run) => self.lock().request_status(&p),
            (View::Neighbours(p), Key::Run) => self.lock().request_neighbours(&p),
            (View::DeviceInfo, Key::Run) => self.lock().refresh_stats(),
            (View::Chat(chat), Key::Up | Key::Down) => {
                let lines = self.chat_lines(&self.lock(), chat);
                let (first, end) = window(&lines, self.scroll);
                self.scroll = if key == Key::Up {
                    Some(first.saturating_sub(1))
                } else if end >= lines.len() {
                    None
                } else {
                    Some(first + 1)
                };
                if self.scroll.is_some_and(|f| window(&lines, Some(f)).1 >= lines.len() && key == Key::Down) {
                    self.scroll = None;
                }
            }
            (View::NodeCli, Key::Up) => {
                self.follow = false;
                return false;
            }
            (View::NodeCli, Key::Down) => {
                let total = self.log_lines(&self.lock()).len();
                let visible = flipctl_app::theme::count::LOG_VISIBLE_LINES as usize;
                if ui.offset() + 1 + visible >= total {
                    self.to_bottom();
                }
                return false;
            }
            _ => return false,
        }
        true
    }
}
