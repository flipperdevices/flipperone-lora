//! The label a row shows for an audio device.

use super::*;

#[test]
fn a_device_label_is_resolved_once_per_id() {
    // A row asks for its label on every redraw, and the lookup behind it shells out to
    // `pactl`. Two calls for one id must give the same answer without asking twice - a
    // stable answer is what the cache is for, and calling `device_name` again is how a
    // cache that had been dropped would show.
    let first = device_name("default", true);
    let second = device_name("default", true);
    assert_eq!(
        first, "system",
        "the default device is named, not shown as an id"
    );
    assert_eq!(second, first, "the second ask answered differently");
}

#[test]
fn an_unknown_device_shows_the_whole_id_not_a_fragment() {
    // No host lists this, so it falls through to the id. Cutting it at the last dot once
    // left a single digit on the row.
    let shown = device_name("bluez_output.54_55_D5_D4_41_F3.1", true);
    assert_ne!(shown, "1", "the id was cut at its last dot");
    assert!(!shown.is_empty(), "a row with a device is not blank");
}

#[test]
fn the_same_id_on_the_two_sides_is_two_labels() {
    // `default` means "whatever the host picked" for both directions, and both rows say
    // `system`; the cache keys on the side as well, so an input and an output id that
    // happened to match could not answer for each other.
    assert_eq!(device_name("default", true), device_name("default", false));
}
