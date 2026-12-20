//! The keys, and what each of them does.
//!
//! One navigator for both pages: Up and Down pick a row, Left and Right change the one
//! picked, Ok opens the list on a row that has one.
//!
//! Escape closes the app wherever it is - a page, an open picker, a dialog: the press goes
//! straight back to flipctl, which ends the run.
//!
//! Back is the one step back, in the order the pages stack: it closes an open picker, then
//! the setup page, and from the radio page it is not the app's - the key goes back to
//! flipctl, which puts the app in the background with the screen it was started from.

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

    /// One press. `false` hands the key back to flipctl: Escape closes the app, Back puts
    /// it in the background.
    pub fn key(&mut self, key: Key) -> bool {
        log(&format!(
            "key {key:?} on {:?} row {:?}",
            self.screen,
            self.selected_row()
        ));
        // Escape closes the app on every level: the page, an open picker, a dialog. `false`
        // hands the key to flipctl, whose default for an unused Escape ends the run.
        // Going one step back is Back's job, never this key's.
        if key == Key::Escape {
            return false;
        }
        // A page with no radio is blocked outright: there is nothing a key could do without
        // one, so the reason stays on screen and every press is spent on it. Back is spent
        // too - sending the app to the background would leave the same blocked page behind
        // it. Escape, handled above, is the way out.
        if !self.failure.is_empty() {
            // OK on "MeshCore is using the modem" or "The modem runs MeshCore" does what
            // the dialog says
            if key == Key::Ok {
                self.resolve_other();
            }
            return true;
        }
        // A failure the live link reported is acknowledged by any other press, and that
        // press does nothing else: it is the only thing on the page that blocks, so the
        // press that dismisses it must not also move a row underneath.
        if self.note_failed {
            self.dismiss_dialog();
            return true;
        }
        if let Some(highlighted) = self.picking {
            let total = self.options(self.selected_row()).len();
            match key {
                // Back cancels the list: it is the panel's own step back, and in a list a
                // step back means "not this one".
                Key::Back => self.picking = None,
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
            // One step back. The radio page has nothing above it, so there the key is not
            // the app's: `false` returns it to flipctl, whose default sends the app to the
            // background and puts back the screen it was started from. The app keeps
            // running there, which is the point of a handheld: the radio stays up while its
            // settings are looked at. Escape never comes here - it closes the app instead.
            Key::Back => {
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
