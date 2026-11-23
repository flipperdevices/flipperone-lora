//! Fitting a sentence into the panel's dialog.
//!
//! The dialog is a fixed box: `modal_w` wide and `modal_h` tall, drawn in the
//! dialog's own face (`ROW`) with a fixed line height. `font::tw` measures the
//! *title* face, which is narrower, so measuring a dialog line with it would let a
//! line run past the frame on the right. Everything here measures `ROW`.

use flipctl_app::font::ROW;
use flipctl_app::theme::metric;

/// The width `text` takes in the dialog's face.
pub fn width(text: &str) -> i32 {
    i32::from(ROW.text_width(text))
}

/// The most lines a dialog can hold without leaving the frame.
pub fn max_lines() -> usize {
    (metric::MODAL_H / metric::MODAL_LINE_H).max(1) as usize
}

/// Break `text` into lines no wider than `budget`.
///
/// Words are kept whole while they fit; a word longer than the budget is cut
/// across lines rather than dropped, because the interesting part of a device
/// error is often the identifier in the middle of it. Explicit newlines in the
/// input start a new line, which lets the caller separate the sentence from the
/// detail.
pub fn wrap(text: &str, budget: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if width(&candidate) <= budget {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            // A single word wider than the line: cut it where it stops fitting.
            let mut rest = word;
            while width(rest) > budget {
                let mut cut = rest;
                while !cut.is_empty() && width(cut) > budget {
                    cut = &cut[..cut.len() - cut.chars().last().map_or(1, char::len_utf8)];
                }
                if cut.is_empty() {
                    break;
                }
                lines.push(cut.to_string());
                rest = &rest[cut.len()..];
            }
            line = rest.to_string();
        }
        lines.push(line);
    }
    // A paragraph that ended exactly on the boundary leaves an empty tail.
    while lines.last().is_some_and(|l| l.is_empty()) && lines.len() > 1 {
        lines.pop();
    }
    lines
}

/// The lines a dialog shows for `text`: wrapped, and cut to the frame with the last line
/// marked when something had to go.
///
/// `budget` is the frame the caller will draw it in, in the face it draws with: a portrait
/// page is narrower than the panel's own dialog, and a line measured against 212 columns
/// runs off a 144-wide page.
pub fn wrap_to(text: &str, budget: i32) -> Vec<String> {
    let mut lines = wrap(text, budget);
    let room = max_lines();
    if lines.len() > room {
        lines.truncate(room);
        if let Some(last) = lines.last_mut() {
            // "..", as `font::fit` uses: the panel's faces are printable ASCII and
            // have no ellipsis glyph.
            while width(&format!("{last}..")) > budget && !last.is_empty() {
                last.pop();
            }
            last.push_str("..");
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame the page draws a dialog in, which is what a test here wraps to.
    const BUDGET: i32 = crate::view::DIALOG_TEXT_W;

    #[test]
    fn the_dialog_holds_what_the_panel_dialog_holds() {
        // 60 tall at 11 a line leaves five lines and a little air.
        assert_eq!(max_lines(), 5);
    }

    #[test]
    fn a_short_sentence_is_one_line() {
        assert_eq!(wrap_to("No radio", BUDGET), ["No radio"]);
    }

    #[test]
    fn a_long_sentence_is_broken_on_words() {
        let text = "the radio refused its configuration, so the link never started";
        let lines = wrap(text, 100);
        assert!(lines.len() > 1, "should wrap: {lines:?}");
        for line in &lines {
            assert!(width(line) <= 100, "{line:?} is {} wide", width(line));
        }
        // Nothing is lost: every word is still there, in order.
        assert_eq!(lines.join(" ").replace("  ", " "), text);
    }

    #[test]
    fn a_newline_starts_a_new_line() {
        // The caller separates the sentence from the detail with one.
        let lines = wrap("first line\nsecond line", 200);
        assert_eq!(lines, ["first line", "second line"]);
    }

    #[test]
    fn a_word_wider_than_the_line_is_cut_not_dropped() {
        let long = "a".repeat(120);
        let lines = wrap(&long, 40);
        assert!(lines.len() > 1, "should cut: {lines:?}");
        for line in &lines {
            assert!(width(line) <= 40, "{line:?} is {} wide", width(line));
        }
        assert_eq!(lines.concat(), long, "every character survives the cut");
    }

    #[test]
    fn more_than_the_frame_holds_is_marked_with_dots() {
        let text = (0..40)
            .map(|i| format!("word{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let lines = wrap_to(&text, BUDGET);
        assert_eq!(lines.len(), max_lines());
        assert!(
            lines.last().unwrap().ends_with(".."),
            "the cut should be visible: {:?}",
            lines.last()
        );
        for line in &lines {
            assert!(width(line) <= BUDGET, "{line:?} is too wide");
        }
    }
}
