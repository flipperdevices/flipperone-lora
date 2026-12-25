//! What the page says when something fails.
//!
//! The log keeps the chain - which port, which call, what the device answered - because
//! that is what a person debugging wants. The page gets a sentence: the dialog is a few
//! short lines wide, and the hand holding the device cannot read a stack.

use pttradio_core::{AudioError, ClientError, DeviceError, RadioError, TransportError};

/// Why there is no radio behind the page.
pub fn open(err: &anyhow::Error) -> String {
    if cause::<RadioError>(err).is_some_and(|e| matches!(e, RadioError::NoDevice)) {
        return "No radio modem.\nCheck the cable.".to_owned();
    }
    if let Some(transport) = cause::<TransportError>(err) {
        return match transport {
            TransportError::Open { .. } => {
                "The radio modem did not open.\nIt may be in use.".to_owned()
            }
            _ => "The radio modem went away.\nReplug it.".to_owned(),
        };
    }
    if cause::<ClientError>(err).is_some_and(|e| matches!(e, ClientError::Timeout(_))) {
        return "The radio modem is not answering.\nReplug it.".to_owned();
    }
    if cause::<DeviceError>(err).is_some() {
        return "The radio refused to start.\nReplug it to reset it.".to_owned();
    }
    format!("The app cannot start.\n{}", sentence(&root(err)))
}

/// Another of the modem's apps has it.
pub fn other_app(name: &str) -> String {
    format!("{name} is using the modem.\nOK closes {name}.")
}

/// The modem runs a mesh: another app put it there.
pub fn other_mode(mode: &str) -> String {
    format!("The modem runs {}.\nOK switches it to the radio.", radio_apps::modem::app_name(mode))
}

/// A setting the link would not take: the frequency, the power, a mode, a device.
pub fn setting(what: &str, err: &anyhow::Error) -> String {
    if cause::<DeviceError>(err).is_some() {
        return format!("The radio refused that {what}.");
    }
    if cause::<ClientError>(err).is_some_and(|e| matches!(e, ClientError::Timeout(_))) {
        return "The radio is not answering.".to_owned();
    }
    if let Some(audio) = cause::<AudioError>(err) {
        return match audio {
            AudioError::MissingTool { tool } => format!("This image has no {tool}."),
            AudioError::Spawn { tool, .. } => format!("Cannot start {tool}."),
        };
    }
    // The app's own sentences - "Highest needs Opus, which this image does not have" - are
    // what the page should say, so they are passed through rather than wrapped.
    sentence(&root(err))
}

/// The first error of this type in the chain, contexts included.
fn cause<'a, T: std::error::Error + 'static>(err: &'a anyhow::Error) -> Option<&'a T> {
    err.chain().find_map(|cause| cause.downcast_ref::<T>())
}

/// The innermost sentence, without the OS error tail a person cannot use.
fn root(err: &anyhow::Error) -> String {
    plain(&err.root_cause().to_string())
}

/// "Permission denied", not "Permission denied (os error 13)".
fn plain(text: &str) -> String {
    let text = text.trim();
    if let Some((head, tail)) = text.rsplit_once(" (os error ") {
        if tail.ends_with(')') && tail[..tail.len() - 1].chars().all(|c| c.is_ascii_digit()) {
            return head.to_owned();
        }
    }
    text.to_owned()
}

/// A sentence: one capital, one full stop. The panel's face has no ellipsis and no dashes,
/// and a line that ends without punctuation reads as cut off.
fn sentence(text: &str) -> String {
    let mut text = plain(text);
    let mut chars = text.chars();
    if let Some(first) = chars.next() {
        let mut out: String = first.to_uppercase().collect();
        out.push_str(chars.as_str());
        text = out;
    }
    if !text.ends_with(['.', '!', '?']) {
        text.push('.');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use pttradio_core::RadioError;

    fn device(message: &str) -> anyhow::Error {
        anyhow::Error::new(RadioError::Rpc(ClientError::Device(DeviceError {
            status: "STATUS_INVALID_PARAMETER".to_owned(),
            message: message.to_owned(),
        })))
    }

    #[test]
    fn no_modem_is_two_short_lines() {
        let err = anyhow::Error::new(RadioError::NoDevice).context("opening the radio modem");
        assert_eq!(open(&err), "No radio modem.\nCheck the cable.");
    }

    #[test]
    fn a_refused_setting_names_the_setting_and_not_the_status() {
        let err = device("invalid radio configuration").context("setting frequency");
        assert_eq!(setting("frequency", &err), "The radio refused that frequency.");
    }

    #[test]
    fn an_os_error_keeps_its_words_and_loses_the_tail() {
        let err = anyhow::anyhow!(
            "cannot open /dev/ttyACM0: Permission denied (os error 13)"
        );
        assert!(
            !open(&err).contains("os error"),
            "the page does not show errno: {}",
            open(&err)
        );
        assert!(open(&err).contains("Permission denied"));
    }

    #[test]
    fn a_sentence_gets_a_capital_and_a_full_stop() {
        assert_eq!(sentence("no radio"), "No radio.");
        assert_eq!(sentence("No radio."), "No radio.");
        assert_eq!(sentence("Highest needs Opus"), "Highest needs Opus.");
    }
}

#[cfg(test)]
mod fits {
    use super::*;

    /// Every sentence the page can show, with the line the view puts under it, has to fit
    /// the dialog without being cut to dots.
    #[test]
    fn every_message_fits_the_dialog() {
        let texts = [
            "No radio modem.\nCheck the cable.\nRetrying.",
            "The radio modem did not open.\nIt may be in use.\nRetrying.",
            "The radio modem went away.\nReplug it.\nRetrying.",
            "The radio modem is not answering.\nReplug it.\nRetrying.",
            "The radio refused to start.\nReplug it to reset it.\nRetrying.",
            "The app cannot start.\nNo mode can run here.\nRetrying.",
            "The radio refused that frequency.",
            "The radio refused that audio device.",
            "The radio is not answering.",
            "Only one audio device here.",
        ];
        for text in texts {
            let lines = crate::error_text::wrap_to(text, crate::view::DIALOG_TEXT_W);
            assert!(
                lines.len() <= crate::error_text::max_lines(),
                "{text:?} takes {} lines: {lines:?}",
                lines.len()
            );
            assert!(
                !lines.last().unwrap().ends_with(".."),
                "{text:?} is cut to dots: {lines:?}"
            );
        }
    }
}
