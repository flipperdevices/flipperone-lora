
use super::*;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

fn stats() -> LinkStats {
    LinkStats {
        connected: true,
        mode_name: "Low".to_owned(),
        mode_description: "LoRa SF7/125k CR4/5 + Codec2 1200".to_owned(),
        frequency_hz: 868_300_000,
        power_dbm: 22,
        tx_queue_max: 8,
        rx_audio_packets: 90,
        rx_lost: 10,
        codec_name: "codec2".to_owned(),
        dsp_enabled: true,
        ..Default::default()
    }
}

fn render(stats: &LinkStats) -> String {
    render_at(stats, 100, 34)
}

/// Render at an explicit size: the panel must work on a serial console and in a
/// narrow tmux pane, not only on a large window.
fn render_at(stats: &LinkStats, width: u16, height: u16) -> String {
    let table = pttradio_core::ModeTable::from_config(&pttradio_core::config::load(None).unwrap())
        .expect("shipped modes");
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| draw(frame, stats, &table, &View::new("/dev/ttyACM0", "0.1.0")))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

#[test]
fn the_panel_shows_port_mode_frequency_and_ptt() {
    let text = render(&stats());
    assert!(text.contains("PTT RADIO"));
    assert!(text.contains("/dev/ttyACM0"));
    assert!(text.contains("Mode:"));
    assert!(text.contains("868.3000 MHz"));
    assert!(text.contains("22 dBm"));
    assert!(text.contains("PTT: receive"));
    assert!(text.contains("DSP: on") || text.contains("DSP on"));
}

#[test]
fn a_transmission_turns_the_ptt_row_red() {
    let text = render(&LinkStats {
        ptt: true,
        ..stats()
    });
    assert!(text.contains("PTT: TRANSMITTING"));
}

#[test]
fn a_drain_says_so_instead_of_rx() {
    let text = render(&LinkStats {
        draining: true,
        ..stats()
    });
    assert!(text.contains("PTT: draining queue"));
}

#[test]
fn a_disconnected_radio_is_flagged() {
    let text = render(&LinkStats {
        connected: false,
        ..stats()
    });
    assert!(text.contains("[DISCONNECTED]"));
}

#[test]
fn the_loss_percentage_is_drawn_beside_the_counter() {
    let text = render(&stats());
    assert!(text.contains("10 (10.0%)"), "loss row missing: {text}");
}

#[test]
fn the_record_path_shows_when_recording() {
    let text = render(&LinkStats {
        record_path: "/tmp/rx.wav".to_owned(),
        ..stats()
    });
    assert!(text.contains("REC /tmp/rx.wav"));
}

#[test]
fn a_meter_is_empty_at_zero_and_full_at_unity() {
    assert_eq!(bar(0.0, 8, -60.0), " ".repeat(8));
    assert_eq!(bar(1.0, 8, -60.0), "########");
    // 0.001 is exactly the -60 dB floor, so it is still empty; -40 dB is not.
    assert_eq!(bar(0.001, 8, -60.0), "-".repeat(8));
    let half = bar(0.01, 8, -60.0);
    assert!(
        half.contains('#') && half.contains('-'),
        "half meter was {half}"
    );
}

#[test]
fn a_twenty_four_row_terminal_keeps_every_counter_row() {
    // The size a serial console or a split tmux pane gives: the TX row is what
    // falls off a fixed layout, and losing it hides whether anything was sent.
    let text = render_at(&stats(), 80, 24);
    for needle in [
        "RSSI",
        "RX ",
        "TX ",
        "errors",
        "Audio",
        "PTT: receive",
        "DSP",
    ] {
        assert!(
            text.contains(needle),
            "{needle:?} is missing from a 24-row panel:\n{text}"
        );
    }
    assert!(
        text.contains("868.3000 MHz"),
        "the frequency row was squeezed out"
    );
}

#[test]
fn a_short_terminal_drops_the_log_before_a_counter() {
    // 24 rows fit every counter but not a log box; 18 fit neither the log nor
    // the meters, and the counters are still the last thing to go.
    let text = render_at(&stats(), 80, 18);
    assert!(
        text.contains("TX"),
        "TX row lost on an 18-row panel:\n{text}"
    );
    assert!(
        !text.contains("Last events"),
        "the log should give way first"
    );
}

#[test]
fn the_dsp_switch_shows_on_a_narrow_terminal() {
    // The full state line does not fit in 80 columns; the DSP setting must
    // still be readable, since it is the only sign the user's `d` did anything.
    let text = render_at(
        &LinkStats {
            dsp_enabled: true,
            ..stats()
        },
        80,
        24,
    );
    assert!(
        text.contains("DSP: on") || text.contains("DSP on"),
        "DSP state missing at 80 columns:\n{text}"
    );
    let narrow = render_at(
        &LinkStats {
            dsp_enabled: false,
            ..stats()
        },
        60,
        24,
    );
    assert!(
        narrow.contains("DSP: off") || narrow.contains("DSP off"),
        "DSP state missing at 60 columns:\n{narrow}"
    );
}

#[test]
fn a_frequency_keeps_four_decimals() {
    assert_eq!(format_freq(868_300_000), "868.3000 MHz");
    assert_eq!(format_freq(145_500_000), "145.5000 MHz");
}
