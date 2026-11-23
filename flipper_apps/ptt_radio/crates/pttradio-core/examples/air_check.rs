//! Over-the-air check: one board transmits a tone, the other records it.
//!
//! ```text
//! cargo run -p pttradio-core --example air_check -- --role tx --port /dev/ttyACM0
//! cargo run -p pttradio-core --example air_check -- --role rx --port /dev/ttyACM2 --seconds 8
//! ```
//!
//! Both roles run the real [`Link`]: the same threads, codecs, packetisation and
//! jitter buffer the TUI uses. The TX role feeds a 1 kHz tone through the null
//! backend so the test needs no microphone; the RX role records what it decodes
//! and prints the level and pitch, which is what tells a working link from a
//! silent one.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pttradio_core::audio::{AudioBackend, NullBackend};
use pttradio_core::{config, Link, LinkConfig, ModeTable, Radio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Tx,
    Rx,
}

struct Args {
    role: Role,
    port: String,
    mode: String,
    freq: u32,
    power: i32,
    seconds: f64,
    tone_hz: f32,
    record: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut role = Role::Tx;
    let mut port = String::new();
    let mut mode = "highest".to_owned();
    let mut freq = 868_300_000u32;
    let mut power = 14i32;
    let mut seconds = 6.0;
    let mut tone_hz = 1000.0;
    let mut record = None;

    let mut argv = std::env::args().skip(1);
    while let Some(arg) = argv.next() {
        let mut value = || argv.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--role" => {
                role = match value()?.as_str() {
                    "tx" => Role::Tx,
                    "rx" => Role::Rx,
                    other => return Err(format!("role must be tx or rx, got {other}")),
                }
            }
            "--port" => port = value()?,
            "--mode" => mode = value()?,
            "--freq" => freq = value()?.parse().map_err(|e| format!("--freq: {e}"))?,
            "--power" => power = value()?.parse().map_err(|e| format!("--power: {e}"))?,
            "--seconds" => seconds = value()?.parse().map_err(|e| format!("--seconds: {e}"))?,
            "--tone" => tone_hz = value()?.parse().map_err(|e| format!("--tone: {e}"))?,
            "--record" => record = Some(value()?),
            "-h" | "--help" => return Err("usage: air_check --role tx|rx [--port P] [--mode KEY] [--freq HZ] [--power DBM] [--seconds S] [--tone HZ] [--record FILE]".to_owned()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if port.is_empty() {
        return Err("--port is required (one board per role)".to_owned());
    }
    Ok(Args {
        role,
        port,
        mode,
        freq,
        power,
        seconds,
        tone_hz,
        record,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    let root = config::load(None)?;
    let table = ModeTable::from_config(&root)?;
    let mode = table
        .by_key(&args.mode)
        .cloned()
        .ok_or_else(|| format!("no mode {}", args.mode))?;
    println!(
        "{}: mode {} ({} ms packet, {} B) on {}",
        match args.role {
            Role::Tx => "TX",
            Role::Rx => "RX",
        },
        mode.name,
        mode.packet_ms(),
        mode.payload_bytes(),
        args.port
    );

    let radio = Radio::connect(Some(std::path::Path::new(&args.port)))?;
    println!(
        "firmware {} port {}",
        radio.info().version_string(),
        radio.port().display()
    );

    let audio: Box<dyn AudioBackend> = match args.role {
        Role::Tx => Box::new(NullBackend::new(args.tone_hz)),
        Role::Rx => Box::new(NullBackend::silent()),
    };
    let link = Link::new(
        Arc::clone(&radio),
        audio,
        mode,
        LinkConfig {
            mode_index: 0,
            frequency_hz: args.freq,
            power_dbm: args.power,
            preprocess: true,
            postprocess: false,
            record_path: args.record.clone(),
        },
    )?;
    link.start()?;

    let result = match args.role {
        Role::Tx => run_tx(&link, args.seconds),
        Role::Rx => run_rx(&link, args.seconds),
    };
    link.stop();
    result
}

fn run_tx(link: &Link, seconds: f64) -> Result<(), Box<dyn std::error::Error>> {
    link.set_ptt(true);
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs_f64(seconds) {
        std::thread::sleep(Duration::from_millis(100));
    }
    link.set_ptt(false);
    // The drain is what proves the last packet left the device queue.
    let release = Instant::now();
    while link.draining() && release.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let stats = link.snapshot();
    println!(
        "sent {} audio packets, {} bytes, drain {} ms",
        stats.tx_audio_packets,
        stats.tx_bytes,
        release.elapsed().as_millis()
    );
    if stats.tx_audio_packets == 0 {
        return Err("nothing was transmitted".into());
    }
    if link.draining() {
        return Err("the device queue never drained".into());
    }
    Ok(())
}

fn run_rx(link: &Link, seconds: f64) -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs_f64(seconds) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let stats = link.snapshot();
    println!(
        "received {} audio packets ({} raw, {} invalid), lost {} ({:.1}%), underruns {}",
        stats.rx_audio_packets,
        stats.rx_raw_packets,
        stats.rx_invalid_packets,
        stats.rx_lost,
        stats.loss_percent(),
        stats.underruns
    );
    for line in stats.logs.iter().rev().take(4).rev() {
        println!("  {line}");
    }
    if stats.rx_audio_packets == 0 {
        return Err("nothing was received".into());
    }
    Ok(())
}
