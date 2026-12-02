use super::*;

#[test]
fn both_pages_are_walked_and_changed_the_same_way() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium"]);

    assert_eq!(state.screen, Screen::Main);
    assert_eq!(
        state.selected_row(),
        Row::Frequency,
        "the page opens on the frequency"
    );

    state.key(Key::Down);
    assert_eq!(state.selected_row(), Row::Volume);
    state.key(Key::Down);
    assert_eq!(
        state.selected_row(),
        Row::Power,
        "the third row is the transmit power"
    );
    state.key(Key::Down);
    assert_eq!(state.selected_row(), Row::Mode, "the fourth is the preset");
    state.key(Key::Down);
    assert_eq!(state.selected_row(), Row::Frequency, "and it wraps");

    state.key(Key::Down);
    let before = state.stats.volume;
    state.key(Key::Right);
    assert_eq!(
        state.stats.volume,
        before + VOLUME_STEP as u8,
        "Right turns the volume up"
    );
    state.key(Key::Left);
    assert_eq!(state.stats.volume, before, "and Left turns it down");
}

#[test]
fn the_frequency_steps_from_the_page() {
    let mut state = app();
    let before = state.stats.frequency_hz;
    state.key(Key::Right);
    assert_eq!(state.stats.frequency_hz, before + FREQ_STEP as u32);
    state.key(Key::Left);
    assert_eq!(state.stats.frequency_hz, before);
}

#[test]
fn every_row_of_both_pages_moves_its_value_without_a_radio() {
    for screen in [Screen::Main, Screen::Menu] {
        let mut state = app();
        if screen == Screen::Menu {
            state.key(Key::Run);
        }
        let rows: Vec<Row> = state.rows().to_vec();
        for (index, row) in rows.iter().enumerate() {
            state.selected = index;
            let before = state.row_value(*row);
            state.key(Key::Right);
            if state.row_value(*row) == before {
                state.key(Key::Left);
            }
            assert_ne!(
                before,
                state.row_value(*row),
                "{row:?} on {screen:?} is dead under both Right and Left"
            );
        }
    }
}

#[test]
fn the_picker_walks_and_closes_without_taking_one() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium"]);
    state.selected = 3; // the preset row
    state.picking = Some(0);
    state.key(Key::Down);
    assert_eq!(state.picking, Some(1));
    state.key(Key::Up);
    assert_eq!(state.picking, Some(0), "and wraps round the end");
    state.key(Key::Back);
    assert_eq!(
        state.picking, None,
        "Back closes the picker without taking one"
    );
    assert_eq!(state.screen, Screen::Main, "and leaves the page alone");
}

#[test]
fn a_step_is_drawn_before_the_link_confirms_it() {
    let mut state = app();
    let before = state.stats.frequency_hz;
    state.key(Key::Right);
    let wanted = before + FREQ_STEP as u32;
    assert_eq!(
        state.stats.frequency_hz, wanted,
        "the step moved the number"
    );
    assert_eq!(
        state.wanted_frequency,
        Some(wanted),
        "and the intent was recorded"
    );

    // A snapshot still carrying the old value must not undo the step: this is what a busy
    // link does for as long as `Link::set_frequency` waits for the transmitter to go idle.
    state.stats = live();
    state.wanted_frequency = Some(wanted);
    state.tick();
    assert_eq!(
        state.stats.frequency_hz, wanted,
        "the snapshot undid the step"
    );

    // Once the link agrees, the intent is let go, so a later change from elsewhere is seen.
    state.stats.frequency_hz = wanted;
    state.tick();
    assert_eq!(
        state.wanted_frequency, None,
        "a confirmed value keeps no intent"
    );
}

#[test]
fn a_power_step_is_drawn_before_the_link_confirms_it() {
    let mut state = app();
    // Power moved to the radio page: it is the setting a transmission is made with.
    state.screen = Screen::Main;
    state.selected = 2;
    assert_eq!(state.selected_row(), Row::Power);
    let before = state.stats.power_dbm;
    state.key(Key::Right);
    // Power wraps rather than stopping at its ceiling, which is deliberate: a row that
    // silently refuses at the top reads as dead. So the expectation is the wrapped value,
    // inside the window the device reported.
    let want = state.limits.wrap_power(before, POWER_STEP);
    assert_eq!(
        state.stats.power_dbm, want,
        "Right steps the power, wrapping at the top"
    );
    let wanted = state.stats.power_dbm;
    state.stats.power_dbm = before;
    state.wanted_power = Some(wanted);
    state.tick();
    assert_eq!(state.stats.power_dbm, wanted);
}

#[test]
fn the_rows_stay_inside_the_window_the_device_reports() {
    let mut state = app();
    state.limits = Limits {
        freq_min_hz: 863_000_000,
        freq_max_hz: 870_000_000,
        power_min_dbm: 2,
        power_max_dbm: 14,
    };

    // The frequency row stops at the board's ends rather than at the chip's.
    state.screen = Screen::Main;
    state.selected = 0;
    state.stats.frequency_hz = 869_990_000;
    state.key(Key::Right);
    assert_eq!(
        state.stats.frequency_hz, 870_000_000,
        "the step stopped at the board's top, not {FREQ_STEP} past it"
    );
    state.stats.frequency_hz = 863_010_000;
    state.key(Key::Left);
    assert_eq!(
        state.stats.frequency_hz, 863_000_000,
        "and at its bottom"
    );

    // The power row wraps inside it.
    state.selected = 2;
    assert_eq!(state.selected_row(), Row::Power);
    state.stats.power_dbm = 14;
    state.key(Key::Right);
    assert_eq!(state.stats.power_dbm, 2, "the top wraps to the bottom");
    state.key(Key::Left);
    assert_eq!(state.stats.power_dbm, 14, "and the bottom to the top");
}

#[test]
fn ok_opens_the_list_on_a_row_that_has_one() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium"]);

    // A row with no options steps, as it always did.
    assert_eq!(state.selected_row(), Row::Frequency);
    let before = state.stats.frequency_hz;
    state.key(Key::Ok);
    assert_eq!(state.picking, None, "the frequency has no list");
    assert_ne!(state.stats.frequency_hz, before, "and Ok still steps it");

    // The mode row's list opens, with the current mode highlighted - the *option* the row
    // is set to, not the row's own number.
    //
    // Those two numbers were the same while the preset was the only row with a list and sat
    // at index 3 of four, so the bug could not show. It does the moment a second row offers
    // one, and it showed on the audio rows: they opened highlighting whatever option shared
    // their row number.
    state.selected = 3; // Frequency, Volume, Power, Preset
    assert_eq!(state.selected_row(), Row::Mode);
    let current = state
        .options(Row::Mode)
        .iter()
        .position(|m| *m == state.row_value(Row::Mode));
    state.key(Key::Ok);
    assert_eq!(
        state.picking, current,
        "Ok opened the preset's list on the mode it is set to, not on the row's index"
    );
    assert_ne!(
        state.picking,
        Some(3),
        "the row's index is not an option index"
    );
    assert!(state.view().picker.is_some(), "and the page draws it");
    // Back closes it without changing anything.
    state.key(Key::Back);
    assert_eq!(state.picking, None);
    assert!(state.view().picker.is_none());
}

/// Escape is the panel's Close key, and it ends the app on every level: over a picker, on
/// the setup page, on the radio page. The one step back is Back's work.
#[test]
fn escape_closes_the_app_at_any_level() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium"]);

    // Over an open list.
    state.selected = 3; // the preset row
    state.key(Key::Ok);
    assert!(state.picking.is_some(), "a picker is open");
    assert!(
        !state.key(Key::Escape),
        "Escape over a picker is handed to flipctl, which ends the app"
    );

    // On the setup page: the app must not step back on its way out.
    let mut state = app();
    state.key(Key::Run);
    assert_eq!(state.screen, Screen::Menu);
    assert!(
        !state.key(Key::Escape),
        "Escape on the setup page is handed to flipctl too"
    );
    assert_eq!(
        state.screen,
        Screen::Menu,
        "Escape did not turn into a step back"
    );

    // On the radio page, the level it used to close from.
    let mut state = app();
    assert!(
        !state.key(Key::Escape),
        "Escape from the radio page is handed to flipctl"
    );
}

/// Back is the one step back: it closes the picker, then leaves the setup page, and from
/// the radio page it is the framework's key - `false` hands it over, and flipctl puts the
/// app in the background with the screen it was started from put back.
#[test]
fn back_steps_back_then_backgrounds() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium"]);

    // A picker closes first: the list is a step too.
    state.selected = 3; // the preset row
    state.key(Key::Ok);
    assert!(state.picking.is_some(), "a picker is open");
    assert!(state.key(Key::Back), "Back is handled by the app here");
    assert_eq!(state.picking, None, "Back closed the picker");
    assert_eq!(state.screen, Screen::Main, "and left the page alone");

    // Then the setup page.
    state.key(Key::Run);
    assert_eq!(state.screen, Screen::Menu);
    assert!(state.key(Key::Back), "Back is handled on the setup page");
    assert_eq!(
        state.screen,
        Screen::Main,
        "Back left the setup page for the radio page"
    );

    // The radio page has nothing above it, so Back goes to flipctl, which sends the app to
    // the background rather than ending it.
    assert!(
        !state.key(Key::Back),
        "Back from the radio page is handed to flipctl"
    );
}

#[test]
fn a_dialog_is_dismissed_by_the_next_press_and_only_that() {
    let mut state = app();
    state.fail("audio: only one device on this host".to_owned());
    assert!(
        !state.view().dialog.is_empty(),
        "the failure earned a dialog"
    );

    let before = state.stats.frequency_hz;
    assert!(
        state.key(Key::Right),
        "the press is consumed, not passed on"
    );
    assert!(state.view().dialog.is_empty(), "and the dialog is gone");
    assert_eq!(
        state.stats.frequency_hz, before,
        "the press did not also move the row it was dismissed over"
    );

    // Any other key dismisses it, not just the two that used to mean something here.
    for key in [
        Key::Ok,
        Key::Back,
        Key::Up,
        Key::Down,
        Key::Run,
        Key::Ptt,
    ] {
        let mut state = app();
        state.fail("audio: only one device on this host".to_owned());
        assert!(
            state.key(key),
            "{key:?} was passed on instead of dismissing"
        );
        assert!(
            state.view().dialog.is_empty(),
            "{key:?} did not dismiss the dialog"
        );
    }

    // Escape is the exception: closing the app outranks acknowledging the dialog, so the
    // key is not consumed and flipctl ends the run.
    let mut state = app();
    state.fail("audio: only one device on this host".to_owned());
    assert!(
        !state.key(Key::Escape),
        "Escape over a dialog still closes the app"
    );
}

#[test]
fn a_page_waiting_for_the_radio_says_it_is_retrying() {
    let mut state = RadioApp::headless(live(), "no radio modem found");
    // Nothing scheduled: the page is a page, and the dialog is the whole of it.
    let quiet = state.view().dialog.join(" ");
    assert!(!quiet.contains("Retrying"), "{quiet:?}");

    // A retry is due or in flight: the dialog says the page will come back by itself.
    state.next_attempt = Some(Instant::now());
    let waiting = state.view().dialog.join(" ");
    assert!(
        waiting.contains("Retrying."),
        "the dialog says it will recover: {waiting:?}"
    );
}

#[test]
fn a_page_with_no_radio_is_blocked_by_the_reason_it_has_none() {
    let mut state = RadioApp::headless(live(), "no radio modem found");
    assert!(
        !state.view().dialog.is_empty(),
        "a failed open earns a dialog"
    );
    let before = state.stats.frequency_hz;
    // Every key is spent on the reason: no row moves, no page opens, and the dialog stays.
    for key in [Key::Right, Key::Down, Key::Up, Key::Ok, Key::Run, Key::Ptt] {
        assert!(state.key(key), "{key:?} was passed on instead of spent");
        assert!(
            !state.view().dialog.is_empty(),
            "{key:?} dismissed the reason"
        );
        assert_eq!(
            state.stats.frequency_hz, before,
            "{key:?} moved a row under the dialog"
        );
        assert_eq!(state.screen, Screen::Main, "{key:?} opened the setup page");
    }
    // Back is spent as well: backgrounding the app would leave the same blocked page.
    assert!(state.key(Key::Back), "Back is spent, not handed on");

    // Escape is the way out, and it closes the app.
    assert!(
        !state.key(Key::Escape),
        "Escape over the reason still closes the app"
    );
}

#[test]
fn a_new_failure_earns_a_new_dialog() {
    let mut state = app();
    state.fail("audio: only one device on this host".to_owned());
    state.key(Key::Ok);
    assert!(state.view().dialog.is_empty());
    state.fail("frequency: the modem refused".to_owned());
    assert!(
        !state.view().dialog.is_empty(),
        "the second failure is shown too"
    );
}

#[test]
fn the_audio_rows_open_a_list_of_devices() {
    let mut state = app();
    // The setup page's rows: Frequency, Mode, Dsp, AudioOut, AudioIn, ...
    let audio_out = (0..crate::SETTINGS.len())
        .find(|i| crate::SETTINGS[*i] == Row::AudioOut)
        .expect("the setup page has an output row");
    state.screen = Screen::Menu;
    state.selected = audio_out;
    assert_eq!(state.selected_row(), Row::AudioOut);

    // The row offers options, so Ok opens them rather than stepping the value.
    let options = state.options(Row::AudioOut);
    assert!(
        !options.is_empty(),
        "the output row offers the host's devices"
    );
    state.key(Key::Ok);
    assert!(state.picking.is_some(), "Ok opened the device list");
    let picker = state.view().picker.expect("the page draws the list");
    assert_eq!(
        picker.title,
        crate::row_name(Row::AudioOut),
        "the list is named after its row"
    );

    // Back closes it and changes nothing.
    let before = state.audio_out.clone();
    state.key(Key::Back);
    assert_eq!(state.picking, None);
    assert_eq!(state.audio_out, before, "closing the list picked nothing");
}
