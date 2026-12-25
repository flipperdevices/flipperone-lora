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
                    if let ChatId::Direct(num) = chat {
                        if let Some(n) = m.nodes.get(&num) {
                            title = format!("{} · {}", title, if n.has_key { hops_label(n) } else { "no key".into() });
                        }
                    }
                    let lines = self.chat_lines(&m, chat);
                    let (first, _) = window(&lines, self.scroll);
                    chat_page(&txt::fit(&title, 240), &lines, first)
                }
                View::NodeInfo(num) => node_info(&m, num),
                View::Trace(num) => trace(&m, num),
                View::ChannelInfo(idx) => channel_info(&m, idx),
                View::DeviceInfo => device_info(&m),
                _ => Page::detail(Vec::new()),
            }
        };
        page.id(self.nav.id())
    }

    fn buttons(&self) -> [&str; 5] {
        match self.view() {
            View::Messages | View::Channels => ["Close", "Menu", "", "", ""],
            View::Chat(_) => ["Close", "Menu", "", "", "Write"],
            View::User | View::Lora | View::Device | View::Position | View::Power | View::Security | View::Module(_) | View::Channel(_) => {
                ["Close", "", "", "", "Save"]
            }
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
            View::Chat(_) => Some(Duration::from_millis(250)),
            // notices fade out on their own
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
        if let View::Chat(chat) = self.view() {
            self.lock().mark_read(chat);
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
                Key::View => match (view, &act) {
                    (View::Messages | View::Channels, Act::Go(View::Chat(chat))) => self.open(View::ChatMenu(*chat)),
                    _ => return false,
                },
                Key::Run if matches!(self.buttons()[4], "Save") => {
                    self.perform(Act::Save);
                }
                _ => return false,
            }
            return true;
        }
        match (view, key) {
            (View::Chat(chat), Key::Ok | Key::Run) => self.ask(Ask::Message(chat)),
            (View::Chat(chat), Key::View) => self.open(View::ChatMenu(chat)),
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
                if key == Key::Down && self.scroll.is_some_and(|f| window(&lines, Some(f)).1 >= lines.len()) {
                    self.scroll = None;
                }
            }
            _ => return false,
        }
        true
    }
}
