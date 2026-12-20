//! A conversation, painted so that every script shows, and its menu.

use super::*;

pub(super) fn chat_menu(m: &Model, chat: ChatId) -> Vec<(Item, Act)> {
    let mut rows = vec![(item("Write").status(txt::fit(&m.chat_title(chat), 140)).dim(), Act::Ask(Ask::Message(chat)))];
    let failed = m.chats.get(&chat).and_then(|c| c.msgs.iter().rposition(|msg| msg.out && msg.status == Status::Failed));
    if let Some(i) = failed {
        rows.push((item("Retry failed message"), Act::Resend(chat, i)));
    }
    rows.push((item("Mark as read"), Act::MarkRead(chat)));
    match chat {
        ChatId::Contact(p) => {
            if m.contact(&p).is_some_and(|c| c.kind == adv::REPEATER) {
                rows.push((item("Commands"), Act::Go(View::RepeaterCommands(p))));
            }
            if m.contact(&p).is_some_and(|c| c.kind == adv::ROOM) {
                rows.push((item("Room Server Login").status(login_status(m, &p)), Act::Ask(Ask::Password(p))));
            }
            // always there, so forgetting the path moves no row
            let flood = m.contact(&p).is_some_and(|c| c.hops().is_none());
            rows.push((with_outcome(item("Forget path").status(if flood { "flood" } else { "" }), m, "path", "done"), Act::ForgetPath(p)));
            rows.push((item("Contact Info"), Act::Go(View::ContactInfo(p))));
        }
        ChatId::Channel(idx) => rows.push((item("Channel Info"), Act::Go(View::ChannelInfo(idx)))),
    }
    rows.push((item("Clear Chat"), Act::Go(View::Confirm(Danger::ClearChat(chat)))));
    rows
}

/// Where the lines go: under the title and its rule, above the soft keys.
pub(super) const CHAT_TOP: i32 = metric::STATUS_BAR_H + 18;

pub(super) const CHAT_BOTTOM: i32 = 130;

pub(super) const CHAT_LEFT: i32 = 8;

/// The lines on screen, from `first` to before `end`: from `scroll` down, or the newest
/// that fit when there is none.
pub(super) fn window(lines: &[Line], scroll: Option<usize>) -> (usize, usize) {
    let room = (CHAT_BOTTOM - CHAT_TOP) as u32;
    let fits_from = |first: usize| {
        let mut used = 0;
        let mut end = first;
        while end < lines.len() && used + lines[end].height() <= room {
            used += lines[end].height();
            end += 1;
        }
        end.max((first + 1).min(lines.len()))
    };
    match scroll {
        Some(first) => {
            let first = first.min(lines.len().saturating_sub(1));
            (first, fits_from(first))
        }
        None => {
            let mut used = 0;
            let mut first = lines.len();
            while first > 0 && used + lines[first - 1].height() <= room {
                used += lines[first - 1].height();
                first -= 1;
            }
            (first.min(lines.len().saturating_sub(1)), lines.len())
        }
    }
}

/// A conversation as the log page shows one, but painted: text the panel's font has is
/// drawn in it, the rest in Unifont, glyph by glyph.
pub(super) fn chat_page(title: &str, lines: &[Line], first: usize) -> Page {
    let mut surface = Surface::panel();
    // -1 sets text from its x; the default centres it there
    let mut texts = vec![Text { x: 8.0, y: (metric::STATUS_BAR_H + 2) as f32, text: title.to_string(), align: -1, ..Text::default() }];
    surface.hline(0, metric::STATUS_BAR_H + 15, i32::from(PANEL_W), color::DIVIDER);
    let mut y = CHAT_TOP;
    let mut shown = 0;
    for line in lines.iter().skip(first) {
        let h = line.height() as i32;
        if y + h > CHAT_BOTTOM && shown > 0 {
            break;
        }
        // a tall line's glyphs sit on a baseline 14 down; the panel font's is 10 down
        let text_y = if line.tall { y + 4 } else { y };
        for piece in &line.pieces {
            match piece {
                Piece::Panel { x, text } => texts.push(Text {
                    x: (CHAT_LEFT + *x as i32) as f32,
                    y: text_y as f32,
                    text: text.clone(),
                    align: -1,
                    ..Text::default()
                }),
                Piece::Glyph { x, c } => {
                    if let Some(g) = unifont::glyph(*c) {
                        let gx = CHAT_LEFT + *x as i32;
                        g.for_each_pixel(|dx, dy| surface.pixel(gx + dx, y + dy, color::BLACK));
                    }
                }
            }
        }
        y += h;
        shown += 1;
    }
    if shown < lines.len() {
        let track = CHAT_BOTTOM - CHAT_TOP;
        surface.dotted_vline(253, CHAT_TOP, track, color::BLACK);
        let range = track - 2;
        let thumb = ((range as usize * shown / lines.len()) as i32).max(5);
        let last_first = lines.len().saturating_sub(shown).max(1);
        let top = CHAT_TOP + 1 + (range - thumb) * first.min(last_first) as i32 / last_first as i32;
        surface.rect(252, top, 3, thumb, color::BLACK);
    }
    Page::canvas(flipctl_app::picture(&surface), texts)
}

impl Companion {
    pub(super) fn chat_lines(&self, m: &Model, chat: ChatId) -> Vec<Line> {
        let offset = utc_offset();
        txt::conversation_lines(m, chat, &move |ts: u32| txt::hh_mm(ts, offset), txt::LOG_WIDTH)
    }
}
