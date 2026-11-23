//! What the app remembers between runs.
//!
//! Every test here passes its own path: the file's location is resolved once, at startup,
//! and a test that went through the environment would be racing the others for it.

use super::*;
use crate::settings::Settings;

/// A scratch file, removed by the test that made it.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pttradio-settings-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temp dir for the settings");
    dir.join("settings.json")
}

/// A settings file written by one run is read back by the next, field for field.
#[test]
fn the_settings_a_run_leaves_are_the_ones_the_next_run_reads() {
    let path = scratch("roundtrip");
    let written = Settings {
        frequency_hz: Some(145_500_000),
        power_dbm: Some(17),
        volume: Some(80),
        mode_index: Some(2),
        dsp_enabled: Some(false),
        audio_in: Some("alsa_input.usb".to_owned()),
        audio_out: Some("alsa_output.builtin".to_owned()),
    };
    written.save(&path);

    let read = Settings::load(&path);
    assert_eq!(read.frequency_hz, written.frequency_hz);
    assert_eq!(read.power_dbm, written.power_dbm);
    assert_eq!(read.volume, written.volume);
    assert_eq!(read.mode_index, written.mode_index);
    assert_eq!(
        read.dsp_enabled, written.dsp_enabled,
        "off is a value, not an absence"
    );
    assert_eq!(read.audio_in, written.audio_in);
    assert_eq!(read.audio_out, written.audio_out);

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}

/// Nothing kept, nothing invented: no file means the image's own defaults.
#[test]
fn a_missing_settings_file_is_not_a_failure() {
    let read = Settings::load(std::path::Path::new("/nonexistent/pttradio/settings.json"));
    assert_eq!(
        read.frequency_hz, None,
        "an absent file invents no frequency"
    );
    assert_eq!(read.volume, None, "and no volume either");
    assert_eq!(read.dsp_enabled, None);
}

/// A file an older build wrote has fewer fields, and a field that is absent has to mean
/// "whatever the radio is on": an omitted volume must not come back as silence.
#[test]
fn an_older_file_leaves_the_fields_it_never_heard_of_alone() {
    let path = scratch("older");
    std::fs::write(&path, r#"{"frequency_hz": 868300000}"#).expect("an older file");

    let read = Settings::load(&path);
    assert_eq!(read.frequency_hz, Some(868_300_000));
    assert_eq!(read.volume, None, "the older file never said a volume");
    assert_eq!(read.dsp_enabled, None, "nor a DSP state");

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}

/// A file that is not JSON costs the remembered values and nothing else: refusing to start
/// would be worse than starting on the image's defaults.
#[test]
fn a_broken_settings_file_does_not_stop_the_app() {
    let path = scratch("broken");
    std::fs::write(&path, "{ this is not json").expect("a broken file");

    let read = Settings::load(&path);
    assert_eq!(read.frequency_hz, None);
    assert_eq!(read.volume, None);

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}

/// A written file is JSON a person can read and edit by hand, which is how a frequency gets
/// set without rebuilding the app.
#[test]
fn the_file_is_readable_json() {
    let path = scratch("readable");
    Settings {
        frequency_hz: Some(145_500_000),
        ..Settings::default()
    }
    .save(&path);

    let text = std::fs::read_to_string(&path).expect("a written file");
    assert!(
        text.contains("\"frequency_hz\""),
        "the field is named in the file: {text}"
    );
    assert!(text.contains("145500000"), "and carries its value: {text}");

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}

/// A key that changes a setting leaves it in the file, without waiting for the app to close:
/// a file written only at exit is one a killed app never writes at all.
#[test]
fn a_key_press_is_written_out_at_once() {
    let path = scratch("keypress");
    let mut state = app();
    state.settings_path = Some(path.clone());

    let before = state.stats.volume;
    state.step_volume(1);
    assert_ne!(state.stats.volume, before, "the key moved the volume");

    let written = Settings::load(&path);
    assert_eq!(
        written.volume,
        Some(state.stats.volume),
        "the volume the key set is the one on disk"
    );
    assert_eq!(written.frequency_hz, Some(state.stats.frequency_hz));

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}

/// The DSP and the audio rows change on the page whether or not a radio is behind it - that
/// is what keeps them from reading as dead - so what they are set to has to reach the file
/// even with no session at all. Gating them on the session showed the change and dropped it.
#[test]
fn the_dsp_state_is_remembered_without_a_radio() {
    let path = scratch("dsp");
    // A headless app has no session: the rows still work, and that is the case that failed.
    let mut state = RadioApp::headless(live(), "");
    assert!(state.session.is_none(), "a headless app has no radio");
    state.settings_path = Some(path.clone());

    let before = state.stats.dsp_enabled;
    state.toggle_dsp();
    assert_ne!(state.stats.dsp_enabled, before, "the key moved the row");

    let written = Settings::load(&path);
    assert_eq!(
        written.dsp_enabled,
        Some(state.stats.dsp_enabled),
        "the DSP state the key set is the one on disk"
    );

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}

/// The same for the two audio rows: picking a device has to be remembered even when there is
/// no link to switch, because the choice is made on the page either way.
#[test]
fn the_audio_devices_are_remembered_without_a_radio() {
    let path = scratch("audio");
    let mut state = RadioApp::headless(live(), "");
    state.settings_path = Some(path.clone());
    state.audio_in = "alsa_input.usb-mic".to_owned();
    state.audio_out = "alsa_output.hdmi".to_owned();

    state.remember();

    let written = Settings::load(&path);
    assert_eq!(written.audio_in, Some("alsa_input.usb-mic".to_owned()));
    assert_eq!(written.audio_out, Some("alsa_output.hdmi".to_owned()));

    let _ = std::fs::remove_dir_all(path.parent().expect("a parent"));
}
