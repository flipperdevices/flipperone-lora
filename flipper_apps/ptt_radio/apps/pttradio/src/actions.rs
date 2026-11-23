//! What a key press does to the radio: one method per row's value.

use std::sync::atomic::Ordering;

use crate::model::{FREQ_MAX, FREQ_MIN, FREQ_STEP, POWER_MAX, POWER_MIN, VOLUME_STEP};
use crate::*;

impl RadioApp {
    /// Step the mode by `step`, the same thing the Preset row changes.
    pub fn step_mode(&mut self, step: i32) {
        let n = self.table.modes.len();
        if n == 0 {
            return;
        }
        let at = self
            .table
            .modes
            .iter()
            .position(|m| m.index == self.stats.mode_index)
            .unwrap_or(0);
        let next = (at as i32 + step).rem_euclid(n as i32) as usize;
        let Some(spec) = self.table.modes.get(next).cloned() else {
            return;
        };
        self.stats.mode_index = spec.index;
        self.stats.mode_name = spec.name.clone();
        self.select_mode(next);
    }

    pub fn options(&self, row: Row) -> Vec<String> {
        match row {
            Row::Mode => self.table.modes.iter().map(|m| m.name.clone()).collect(),
            // The audio rows offer the host's devices by name, the way the preset row offers
            // the mode table: the same picker, the same Up/Down, the same Ok.
            Row::AudioIn => self.audio_options(true),
            Row::AudioOut => self.audio_options(false),
            _ => Vec::new(),
        }
    }

    /// The names one side of the audio path can be set to.
    pub(crate) fn audio_options(&self, input: bool) -> Vec<String> {
        self.audio_devices(input)
            .into_iter()
            .map(|d| d.name)
            .collect()
    }

    /// The ids behind [`RadioApp::options`], for a row whose options are devices.
    ///
    /// Two lists rather than one of pairs, because the picker deals in names: it draws a
    /// `Vec<String>` and reports the index the person picked, and the index is what maps
    /// back to an id here.
    pub(crate) fn audio_ids(&self, input: bool) -> Vec<String> {
        self.audio_devices(input)
            .into_iter()
            .map(|d| d.id)
            .collect()
    }

    fn audio_devices(&self, input: bool) -> Vec<audio::Device> {
        if input {
            audio::sources()
        } else {
            audio::sinks()
        }
    }

    /// Which of the row's options it is set to now.
    ///
    /// The row's own value matched against the list it offers, so a picker opens with the
    /// current choice under the bar. Falls back to the first option when the row's value is
    /// not in the list at all - a device that has since been unplugged, say.
    pub(crate) fn current_option(&self, row: Row) -> usize {
        let value = self.row_value(row);
        match row {
            // A device's id is what the row keeps; its name is what the list shows.
            Row::AudioIn => self
                .audio_ids(true)
                .iter()
                .position(|id| *id == self.audio_in)
                .unwrap_or(0),
            Row::AudioOut => self
                .audio_ids(false)
                .iter()
                .position(|id| *id == self.audio_out)
                .unwrap_or(0),
            _ => self
                .options(row)
                .iter()
                .position(|name| *name == value)
                .unwrap_or(0),
        }
    }

    /// Step the frequency. The number moves first and the radio is told afterwards.
    ///
    /// A row must never be dead: a page whose value refuses to move reads as broken whether
    /// the radio is behind it or not, and the radio here is optional - the page is drawn
    /// from a snapshot. So the value is applied to the page and only then pushed, and a
    /// radio that will not take it says why.
    pub(crate) fn step_frequency(&mut self, steps: i32) {
        let next = (i64::from(self.stats.frequency_hz) + i64::from(steps) * FREQ_STEP)
            .clamp(FREQ_MIN, FREQ_MAX) as u32;
        self.stats.frequency_hz = next;
        self.wanted_frequency = Some(next);
        if let Some(session) = &self.session {
            if let Err(err) = session.set_frequency(next) {
                self.wanted_frequency = None;
                self.fail(format!("frequency: {err}"));
            }
        }
        self.remember();
    }

    /// Step the transmit power, applied to the page first as [`Self::step_frequency`] does.
    ///
    /// Power wraps rather than stopping at its ends. Every other row that picks one of a set
    /// of values - the mode, the audio devices - wraps the same way, and a row that silently
    /// stops at its ceiling reads as dead: pressing Right at 22 dBm does nothing at all and
    /// the page gives no sign why.
    pub(crate) fn step_power(&mut self, steps: i32) {
        let span = POWER_MAX - POWER_MIN + 1;
        let at = self.stats.power_dbm - POWER_MIN;
        let next = POWER_MIN + (at + steps).rem_euclid(span);
        self.stats.power_dbm = next;
        self.wanted_power = Some(next);
        if let Some(session) = &self.session {
            if let Err(err) = session.set_power(next) {
                self.wanted_power = None;
                self.fail(format!("power: {err}"));
            }
        }
        self.remember();
    }

    /// Step the volume. A handheld has no mixer, so the gain is applied by the link to the
    /// samples it plays.
    pub fn step_volume(&mut self, step: i32) -> u8 {
        let current = i32::from(self.stats.volume);
        let next = (current + step * VOLUME_STEP).clamp(0, 100) as u8;
        if let Some(session) = &self.session {
            session.set_volume(next);
        }
        self.stats.volume = next;
        self.remember();
        next
    }

    /// Turn the DSP on or off. The row's own value moves first, as every other row's does:
    /// a row that will not change reads as broken whether there is a radio or not.
    pub fn toggle_dsp(&mut self) {
        self.stats.dsp_enabled = !self.stats.dsp_enabled;
        if let Some(session) = &self.session {
            self.stats.dsp_enabled = session.toggle_dsp();
        }
        self.remember();
    }

    pub(crate) fn set_ptt(&mut self, on: bool) {
        // A held key repeats, and every repeat arrives here. The link is told once per state
        // change, not once per press: `set_ptt` on the session stops the transmitter, waits
        // for it and starts it again, which on every repeat would be a stutter on the air.
        if self.ptt.load(Ordering::SeqCst) == on {
            return;
        }
        if !self.need_session() {
            return;
        }
        let Some(session) = &self.session else { return };
        self.ptt.store(on, Ordering::SeqCst);
        session.set_ptt(on);
        self.keyed_at = on.then(Instant::now);
    }

    /// Take the option at `position` for `row`: the mode, or an audio device.
    ///
    /// One key, whatever the row offers. The picker is the same list for both, so the code
    /// that closes it is too - before this it closed on `select_mode` for every row, so an
    /// open list of devices accepted a pick and set the *preset*.
    pub(crate) fn take_option(&mut self, row: Row, position: usize) {
        match row {
            Row::Mode => self.select_mode(position),
            Row::AudioIn => self.select_audio(true, position),
            Row::AudioOut => self.select_audio(false, position),
            _ => {}
        }
    }

    /// Point one side of the audio path at the device at `position`.
    pub(crate) fn select_audio(&mut self, input: bool, position: usize) {
        let ids = self.audio_ids(input);
        let Some(id) = ids.get(position).cloned() else {
            return;
        };
        if input {
            self.audio_in = id.clone();
        } else {
            self.audio_out = id.clone();
        }
        let Some(session) = &self.session else { return };
        let result = if input {
            session.set_audio(Some(&id), None)
        } else {
            session.set_audio(None, Some(&id))
        };
        if let Err(err) = result {
            self.fail(format!("audio: {err}"));
        }
        self.remember();
    }

    /// Switch to the mode at `position` in the table.
    pub fn select_mode(&mut self, position: usize) {
        log(&format!("select_mode({position})"));
        if !self.need_session() {
            return;
        }
        let Some(session) = &self.session else { return };
        let Some(spec) = self.table.modes.get(position).cloned() else {
            return;
        };
        if let Err(err) = session.set_mode(spec) {
            self.fail(format!("mode: {err}"));
        }
        self.remember();
    }

    /// Walk the host's devices for one side of the audio path.
    ///
    /// The same step the preset row takes, on the same keys: `Left` and `Right` walk, `Ok`
    /// opens the whole list. The name moves on the page first, as the other rows do, so the
    /// row is never dead; the backend swap is attempted after and reports its own failure.
    pub(crate) fn step_audio(&mut self, input: bool, step: i32) {
        let ids = self.audio_ids(input);
        if ids.len() < 2 {
            self.fail("audio: only one device on this host".to_owned());
            return;
        }
        let current = if input {
            &self.audio_in
        } else {
            &self.audio_out
        };
        let at = ids.iter().position(|id| id == current).unwrap_or(0);
        let next = (at as i32 + step).rem_euclid(ids.len() as i32) as usize;
        self.select_audio(input, next);
    }
}
