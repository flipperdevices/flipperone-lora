//! The terminal client: a curses-style panel over one radio link.
//!
//! It opens a radio over the RPC port, wires the audio backend, and draws the panel -
//! mode row, frequency, PTT, RF counters, meters and log - from one snapshot per frame.
//! Audio runs in the link's own threads, so the UI only reads state and sends commands.

mod cli;
mod session;
mod ui;

use std::io::stdout;

use anyhow::Result;
use clap::Parser;
use crossterm::cursor::{Hide, Show};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use cli::Args;
use session::Session;

/// How long the loop waits for a key before redrawing.
const TICK: std::time::Duration = std::time::Duration::from_millis(100);

fn main() -> Result<()> {
    let args = Args::parse();

    if args.modes {
        let root = pttradio_core::config::load(args.config.as_deref())?;
        let table = pttradio_core::ModeTable::from_config(&root)?;
        print!("{}", pttradio_core::table_text(&table));
        return Ok(());
    }
    if args.list_ports {
        let ports = radiomodem::ports::discover_ports();
        if ports.is_empty() {
            println!("no serial ports found");
        }
        for port in ports {
            println!(
                "{:20} {:04x}:{:04x}  {:<20} {}",
                port.device.display(),
                port.vid.unwrap_or(0),
                port.pid.unwrap_or(0),
                port.interface.clone().unwrap_or_default(),
                port.usb_path.clone().unwrap_or_default()
            );
        }
        return Ok(());
    }

    let mut session = Session::open(&args)?;
    session.start()?;

    let outcome = run_ui(&session);
    session.shutdown();
    outcome
}

/// The panel loop. Returns when the user quits or the terminal fails.
fn run_ui(session: &Session) -> Result<()> {
    enable_raw_mode()?;
    let mut out = stdout();
    execute!(out, EnterAlternateScreen, Hide)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(out))?;

    let mut view = ui::View::new(session.port_name(), session.firmware());

    let result = loop {
        let stats = session.stats();
        if let Err(err) = terminal.draw(|frame| ui::draw(frame, &stats, session.table(), &view)) {
            break Err(err.into());
        }
        match event::poll(TICK) {
            Ok(true) => match event::read() {
                Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                    if !handle_key(key, session, &mut view) {
                        break Ok(());
                    }
                }
                Ok(_) => {}
                Err(err) => break Err(err.into()),
            },
            Ok(false) => {}
            Err(err) => break Err(err.into()),
        }
    };

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, Show)?;
    terminal.show_cursor()?;
    result
}

/// Act on one key press; `false` means quit.
fn handle_key(key: KeyEvent, session: &Session, view: &mut ui::View) -> bool {
    let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
    if ctrl_c {
        return false;
    }
    match key.code {
        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => return false,
        KeyCode::Char(digit @ '1'..='5') => {
            let index = digit as u8 - b'1';
            match session.set_mode(index) {
                Ok(name) => view.note = format!("mode set to {name}"),
                Err(err) => view.note = format!("mode change failed: {err}"),
            }
        }
        KeyCode::Char(' ') | KeyCode::Char('p') | KeyCode::Char('P') => {
            if session.stats().draining {
                session.abort();
                view.note = "PTT aborted".to_owned();
            } else {
                let on = session.toggle_ptt();
                view.note = if on { "PTT on" } else { "PTT off" }.to_owned();
            }
        }
        KeyCode::Char('a') | KeyCode::Char('A') => {
            session.abort();
            view.note = "PTT aborted".to_owned();
        }
        KeyCode::Char('d') | KeyCode::Char('D') => {
            let on = session.toggle_dsp();
            view.note = format!("DSP {}", if on { "on" } else { "off" });
        }
        KeyCode::Char('r') | KeyCode::Char('R') => {
            session.reset_stats();
            view.note = "statistics reset".to_owned();
        }
        KeyCode::Char('+' | '=') => view.note = session.frequency_step(1),
        KeyCode::Char('-' | '_') => view.note = session.frequency_step(-1),
        KeyCode::Char('[' | '{') => view.note = session.power_step(-1),
        KeyCode::Char(']' | '}') => view.note = session.power_step(1),
        KeyCode::Char('h' | 'H' | '?') => {
            view.note = "1-5 mode  space PTT  d DSP  a abort  r reset  +/- freq  [/] power  q quit"
                .to_owned();
        }
        _ => {}
    }
    true
}
