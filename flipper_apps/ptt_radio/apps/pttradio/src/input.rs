//! The keys, and what each of them does.
//!
//! One navigator for both pages: Up and Down pick a row, Left and Right change the one
//! picked, Ok opens the list on a row that has one. Escape goes up one level, and leaves
//! from the top: it closes a picker, then the setup page, and from the radio page it leaves.

use crate::model::{Row, Screen};
use crate::*;

impl RadioApp {
    fn move_row(&mut self, forward: bool) {
        let n = self.rows().len();
        if n == 0 {
            return;
        }
        self.selected = if forward {
            (self.selected + 1) % n
        } else {
            (self.selected + n - 1) % n
        };
    }

    /// A key coming back up.
    ///
    /// Only PTT means anything by it: every other key finished its work when it went down.
    pub fn key_up(&mut self, key: Key) {
        if key == Key::Ptt {
            self.set_ptt(false);
        }
    }

    /// One press. `false` asks the event loop to quit.
    pub fn key(&mut self, key: Key) -> bool {
        log(&format!(
            "key {key:?} on {:?} row {:?}",
            self.screen,
            self.selected_row()
        ));
        // A dialog is acknowledged by any press, and that press does nothing else: it is the
        // only thing on the page that blocks, so the press that dismisses it must not also
        // move a row underneath.
        if self.note_failed {
            self.note_failed = false;
            self.note.clear();
            return true;
        }
        if let Some(highlighted) = self.picking {
            let total = self.options(self.selected_row()).len();
            match key {
                Key::Escape => self.picking = None,
                Key::Down if total > 0 => self.picking = Some((highlighted + 1) % total),
                Key::Up if total > 0 => self.picking = Some((highlighted + total - 1) % total),
                Key::Ok | Key::Run => {
                    self.picking = None;
                    self.take_option(self.selected_row(), highlighted);
                }
                _ => {}
            }
            return true;
        }

        self.navigate(key)
    }

    pub(crate) fn navigate(&mut self, key: Key) -> bool {
        match key {
            // Escape from the radio page has nothing above it, so it leaves the app.
            Key::Escape => {
                return match self.screen {
                    Screen::Main => false,
                    Screen::Menu => {
                        self.screen = Screen::Main;
                        true
                    }
                }
            }
            Key::Run if self.screen == Screen::Main => {
                self.screen = Screen::Menu;
                self.selected = 0;
            }
            Key::Run => self.screen = Screen::Main,
            Key::Down => self.move_row(true),
            Key::Up => self.move_row(false),
            Key::Left => self.change_row(-1),
            Key::Right => self.change_row(1),
            // Ok on a row that offers a list of options opens that list, on the value the
            // row has now rather than on its index among the rows. A row that offers none
            // steps forward instead.
            Key::Ok => {
                let row = self.selected_row();
                if self.options(row).is_empty() {
                    self.change_row(1);
                } else {
                    self.picking = Some(self.current_option(row));
                }
            }
            // Held, not toggled: the key means "I am speaking" for as long as it is down.
            // As a toggle, the panel's key repeat flipped it on and off while a thumb rested
            // on it, and the block strobed between receive and transmit.
            Key::Ptt => self.set_ptt(true),
            _ => {}
        }
        true
    }

    /// Step the value of the row under the cursor. `Ok` arrives as a forward step for the
    /// rows that have nothing to open.
    pub(crate) fn change_row(&mut self, step: i32) {
        match self.selected_row() {
            Row::Frequency => self.step_frequency(step),
            Row::Volume => {
                self.step_volume(step);
            }
            Row::Mode => self.step_mode(step),
            Row::Power => self.step_power(step),
            Row::Dsp => self.toggle_dsp(),
            Row::AudioIn => self.step_audio(true, step),
            Row::AudioOut => self.step_audio(false, step),
        }
    }
}
