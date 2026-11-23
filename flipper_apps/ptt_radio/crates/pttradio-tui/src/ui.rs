//! The screen: one frame drawn from a [`LinkStats`] snapshot.
//!
//! Title, port, mode row, frequency, PTT state, RF counters, audio meters, log. Every
//! draw is pure: it takes stats and returns widgets, which is what makes it testable
//! without a terminal.

use pttradio_core::{LinkStats, ModeTable};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Row, Table};
use ratatui::Frame;

/// How the log is written.
pub struct View {
    pub note: String,
    pub hint: String,
    pub port: String,
    pub firmware: String,
}

impl View {
    pub fn new(port: impl Into<String>, firmware: impl Into<String>) -> Self {
        Self {
            note: "q quit   1-5 mode   space PTT   d DSP   a abort   r reset".to_owned(),
            hint: "a device may need --input-device/--output-device".to_owned(),
            port: port.into(),
            firmware: firmware.into(),
        }
    }
}

/// A meter bar, `width` cells, on a floor of `floor_db`.
pub fn bar(value: f32, width: usize, floor_db: f64) -> String {
    if value <= 0.0 || width == 0 {
        return " ".repeat(width);
    }
    let db = (20.0 * f64::from(value.max(1e-12)).log10()).max(floor_db);
    let frac = ((db - floor_db) / -floor_db).clamp(0.0, 1.0);
    let filled = (frac * width as f64).round() as usize;
    let filled = filled.min(width);
    format!("{}{}", "#".repeat(filled), "-".repeat(width - filled))
}

/// `868.3000 MHz`
pub fn format_freq(hz: u32) -> String {
    format!("{:.4} MHz", f64::from(hz) / 1e6)
}

fn state_name(state: i32) -> &'static str {
    match state {
        0 => "idle",
        1 => "rx",
        2 => "tx",
        _ => "?",
    }
}

/// How many counter rows the RF block draws when the terminal is tall enough.
const RF_ROWS_FULL: usize = 6;
/// The smallest RF block worth drawing: signal, RX and TX.
const RF_ROWS_MIN: usize = 3;

/// Draw one frame.
///
/// The panel is laid out against the terminal's own height, because 24 rows (a
/// serial console, a split tmux pane) is not 40: a fixed layout pushes the TX and
/// USB rows off the bottom there. When the height is short, blocks give way in the
/// order that loses the least - the log first, then the device names under the
/// meters, then the tooltip lines of the RF block - and never a counter row that
/// says whether anything was sent.
pub fn draw(frame: &mut Frame<'_>, stats: &LinkStats, table: &ModeTable, view: &View) {
    let area = frame.area();
    let height = usize::from(area.height);

    // Rows with no choice about their size.
    let chrome = 1   // title
        + 1         // blank
        + 1         // port
        + 1         // record line
        + 1         // mode row
        + 1         // mode description
        + 1         // frequency
        + 1         // blank
        + 1         // PTT
        + 1         // blank
        + 1         // RF heading
        + 1         // blank
        + 1         // audio heading
        + 2         // footer + note
        ;
    let budget = height.saturating_sub(chrome);

    // Blocks in the order they are worth their rows: the counters first (they say
    // whether anything is happening at all), the meters next, the log last.
    let mut log = 0usize;
    let mut left = budget;

    // Three counter rows are the minimum worth showing: signal, RX and TX.
    let mut rf = left.min(RF_ROWS_MIN);
    left -= rf;
    // Then the meters.
    let mut audio = left.min(2);
    left -= audio;
    // Then whatever is left, back to the blocks that can use it, in the same order.
    let extra = left.min(RF_ROWS_FULL - rf);
    rf += extra;
    left -= extra;
    // The device names under the meters, if a row is spare.
    if left > 0 && audio == 2 {
        audio += 1;
        left -= 1;
    }
    // The log only if there is room for a border and at least one line.
    if left >= 3 {
        log = left.min(12);
    }

    let mut constraints = vec![
        Constraint::Length(1),            // title
        Constraint::Length(1),            // blank
        Constraint::Length(1),            // port
        Constraint::Length(1),            // record (or blank)
        Constraint::Length(1),            // mode row
        Constraint::Length(1),            // mode description
        Constraint::Length(1),            // frequency
        Constraint::Length(1),            // blank
        Constraint::Length(1),            // PTT
        Constraint::Length(1),            // blank
        Constraint::Length(1),            // RF heading
        Constraint::Length(rf as u16),    // RF counters
        Constraint::Length(1),            // blank
        Constraint::Length(1),            // Audio heading
        Constraint::Length(audio as u16), // meters (+ device names)
    ];
    if log > 0 {
        constraints.push(Constraint::Length(log as u16));
    }
    constraints.push(Constraint::Length(1)); // footer
    constraints.push(Constraint::Length(1)); // note
    let rows = Layout::vertical(constraints).split(area);

    // Every row the panel owns is painted, including the blanks: the alternate
    // screen starts out holding whatever the shell printed, and ratatui only
    // rewrites cells it has content for.
    for index in [1usize, 3, 7, 9, 12] {
        let blank = rows[index];
        frame.render_widget(
            Paragraph::new(Span::raw(" ".repeat(blank.width as usize))),
            blank,
        );
    }
    draw_title(frame, rows[0]);
    draw_port(frame, rows[2], rows[3], stats, view);
    draw_modes(frame, rows[4], rows[5], stats, table);
    draw_frequency(frame, rows[6], stats);
    draw_ptt(frame, rows[8], stats);
    draw_rf(frame, rows[10], rows[11], stats, rf);
    draw_audio(frame, rows[13], rows[14], stats, audio);

    let footer = 15 + usize::from(log > 0);
    if footer + 1 < rows.len() {
        if log > 0 {
            draw_log(frame, rows[15], stats);
        }
        draw_footer(frame, rows[footer], rows[footer + 1], view);
    }
}

fn draw_title(frame: &mut Frame<'_>, area: Rect) {
    let title = " PTT RADIO ";
    let style = Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    let rule = "=".repeat(area.width as usize);
    // The title sits in a band of `=` like the curses panel's, which also makes
    // the first row opaque: nothing the shell printed before can show through.
    frame.render_widget(
        Paragraph::new(rule).style(Style::default().add_modifier(Modifier::DIM)),
        area,
    );
    frame.render_widget(
        Paragraph::new(title)
            .alignment(Alignment::Center)
            .style(style),
        area,
    );
}

fn draw_port(frame: &mut Frame<'_>, area: Rect, record_area: Rect, stats: &LinkStats, view: &View) {
    let (text, style) = if stats.connected {
        (
            format!("Port: {}  [connected]  FW {}", view.port, view.firmware),
            Style::default().add_modifier(Modifier::DIM),
        )
    } else {
        (
            format!("Port: {}  [DISCONNECTED]", view.port),
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        )
    };
    frame.render_widget(Paragraph::new(format!("  {text}")).style(style), area);

    if !stats.record_path.is_empty() {
        frame.render_widget(
            Paragraph::new(format!("  REC {}", stats.record_path))
                .style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
            record_area,
        );
    }
}

fn mode_spans(stats: &LinkStats, table: &ModeTable) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(
        "Mode: ",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    for mode in &table.modes {
        let label = format!(" {} {} ", mode.index + 1, mode.name);
        let style = if mode.index == stats.mode_index {
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::default().add_modifier(Modifier::DIM)
        };
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
    }
    spans
}

fn draw_modes(
    frame: &mut Frame<'_>,
    area: Rect,
    description: Rect,
    stats: &LinkStats,
    table: &ModeTable,
) {
    frame.render_widget(Paragraph::new(Line::from(mode_spans(stats, table))), area);
    frame.render_widget(
        Paragraph::new(format!(
            "  {}   codec={}",
            stats.mode_description, stats.codec_name
        ))
        .style(Style::default().add_modifier(Modifier::DIM)),
        description,
    );
}

fn draw_frequency(frame: &mut Frame<'_>, area: Rect, stats: &LinkStats) {
    let mut text = format!(
        "  Frequency: {}   Power: {} dBm",
        format_freq(stats.frequency_hz),
        stats.power_dbm
    );
    if stats.ptt {
        text.push_str("   [TX]");
    } else if stats.draining {
        text.push_str("   [draining]");
    }
    frame.render_widget(Paragraph::new(text), area);
}

fn draw_ptt(frame: &mut Frame<'_>, area: Rect, stats: &LinkStats) {
    let (text, style) = if stats.ptt {
        (
            "PTT: TRANSMITTING",
            Style::default()
                .fg(Color::Red)
                .add_modifier(Modifier::BOLD | Modifier::SLOW_BLINK),
        )
    } else if stats.draining {
        (
            "PTT: draining queue",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        (
            "PTT: receive",
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        )
    };
    frame.render_widget(Paragraph::new(format!("  {text}")).style(style), area);

    // The state line is the first thing dropped on a narrow terminal, but the DSP
    // switch is not: it is the only readout of a setting the user can change, so it
    // rides on this row when the full line would not fit.
    let full = format!(
        "firmware state: {}   TX queue: {}/{}   inflight: {}   DSP: {}",
        state_name(stats.radio_state),
        stats.tx_queue,
        stats.tx_queue_max.max(8),
        stats.inflight,
        if stats.dsp_enabled { "on" } else { "off" }
    );
    if area.width > full.len() as u16 + 40 {
        let right = Rect {
            x: area.x + 34,
            width: area.width.saturating_sub(34),
            ..area
        };
        frame.render_widget(
            Paragraph::new(full).style(Style::default().add_modifier(Modifier::DIM)),
            right,
        );
    } else {
        let short = format!(
            "queue {}/{}   DSP: {}",
            stats.tx_queue,
            stats.tx_queue_max.max(8),
            if stats.dsp_enabled { "on" } else { "off" }
        );
        let right = Rect {
            x: area.x + 26,
            width: area.width.saturating_sub(26),
            ..area
        };
        frame.render_widget(
            Paragraph::new(short).style(Style::default().add_modifier(Modifier::DIM)),
            right,
        );
    }
}

fn draw_rf(
    frame: &mut Frame<'_>,
    heading: Rect,
    body: Rect,
    stats: &LinkStats,
    rows_budget: usize,
) {
    frame.render_widget(
        Paragraph::new("  RF")
            .style(Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)),
        heading,
    );
    // Ordered by what a user needs first: signal, what arrived, what was sent, then
    // the error and bus detail. A short terminal keeps the first three.
    let all = vec![
        Row::new(vec![
            "RSSI".to_owned(),
            format!("{:7.1} dBm", stats.rssi),
            "SNR".to_owned(),
            format!("{:5.1} dB", stats.snr),
            "freq error".to_owned(),
            format!("{:+6} Hz", stats.freq_error_hz),
        ]),
        Row::new(vec![
            "RX".to_owned(),
            format!("{:8} pkts", stats.rx_packets),
            "audio".to_owned(),
            format!("{:8}", stats.rx_audio_packets),
            "lost".to_owned(),
            format!("{} ({:.1}%)", stats.rx_lost, stats.loss_percent()),
        ]),
        Row::new(vec![
            "TX".to_owned(),
            format!("{:8} pkts", stats.tx_packets),
            "audio".to_owned(),
            format!("{:8}", stats.tx_audio_packets),
            "airtime".to_owned(),
            format!("{:.1} ms", stats.tx_airtime_ms),
        ]),
        Row::new(vec![
            "errors".to_owned(),
            format!("tx {}", stats.tx_errors),
            "drops".to_owned(),
            format!("{}", stats.tx_drops),
            "underruns".to_owned(),
            format!("{}", stats.underruns),
        ]),
        Row::new(vec![
            "crc".to_owned(),
            format!("CRC {}", stats.rx_crc),
            "header".to_owned(),
            format!("{}", stats.rx_header_errors),
            "invalid".to_owned(),
            format!("{}", stats.rx_invalid_packets),
        ]),
        Row::new(vec![
            "USB".to_owned(),
            format!("tx {} frames", stats.usb_tx),
            "rx".to_owned(),
            format!("{} frames", stats.usb_rx),
            "crc".to_owned(),
            format!("{}", stats.usb_crc),
        ]),
    ];
    let rows = all.into_iter().take(rows_budget).collect::<Vec<_>>();
    let widths = [
        Constraint::Length(8),
        Constraint::Length(20),
        Constraint::Length(9),
        Constraint::Length(14),
        Constraint::Length(11),
        Constraint::Fill(1),
    ];
    let table_widget = Table::new(rows, widths).column_spacing(1);
    let inner = Rect {
        x: body.x + 2,
        width: body.width.saturating_sub(2),
        ..body
    };
    frame.render_widget(table_widget, inner);
}

fn draw_audio(
    frame: &mut Frame<'_>,
    heading: Rect,
    body: Rect,
    stats: &LinkStats,
    rows_budget: usize,
) {
    frame.render_widget(
        Paragraph::new("  Audio")
            .style(Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)),
        heading,
    );
    let levels = stats.levels;
    let mut lines = vec![
        Line::from(format!(
            "    in  [{}]  rms {:6.1} dBFS",
            bar(levels.capture_peak, 16, -60.0),
            levels.capture_dbfs()
        )),
        Line::from(format!(
            "    out [{}]  rms {:6.1} dBFS",
            bar(levels.playback_peak, 16, -60.0),
            levels.playback_dbfs()
        )),
    ];
    if rows_budget > 2 {
        lines.push(Line::from(Span::styled(
            format!("    in: {}   out: {}", stats.audio_in, stats.audio_out),
            Style::default().add_modifier(Modifier::DIM),
        )));
    }
    frame.render_widget(Paragraph::new(lines), body);
}

fn draw_log(frame: &mut Frame<'_>, area: Rect, stats: &LinkStats) {
    let block = Block::bordered()
        .title(" Last events ")
        .border_style(Style::default().add_modifier(Modifier::DIM));
    let inner_height = area.height.saturating_sub(2) as usize;
    let mut lines: Vec<Line<'_>> = stats
        .logs
        .iter()
        .rev()
        .take(inner_height)
        .rev()
        .map(|line| {
            Line::from(Span::styled(
                line.clone(),
                Style::default().add_modifier(Modifier::DIM),
            ))
        })
        .collect();
    if !stats.last_error.is_empty() {
        if let Some(last) = lines.last_mut() {
            *last = Line::from(Span::styled(
                format!("ERR {}", stats.last_error),
                Style::default().fg(Color::Red),
            ));
        } else {
            lines.push(Line::from(Span::styled(
                format!("ERR {}", stats.last_error),
                Style::default().fg(Color::Red),
            )));
        }
    }
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, note_area: Rect, view: &View) {
    frame.render_widget(
        Paragraph::new(format!("  {}", view.note)).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        area,
    );
    frame.render_widget(
        Paragraph::new(format!("  {}", view.hint))
            .style(Style::default().add_modifier(Modifier::DIM)),
        note_area,
    );
}

#[cfg(test)]
mod tests;
