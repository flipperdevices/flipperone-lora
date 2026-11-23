//! Timing probe: how fast a packet's `TxDone` comes back, and whether events are
//! delivered one by one or in a burst.
//!
//! ```text
//! cargo run -p radiomodem --example event_timing -- /dev/ttyACM0 20
//! ```

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use radiomodem::proto::{self, Event};
use radiomodem::RadioModemClient;

fn main() -> anyhow::Result<()> {
    let mut argv = std::env::args().skip(1);
    let port = argv.next().unwrap_or_else(|| "/dev/ttyACM0".to_owned());
    let count: u32 = argv.next().and_then(|v| v.parse().ok()).unwrap_or(20);

    let client = Arc::new(RadioModemClient::open(&port)?);
    let started = Instant::now();
    let done = Arc::new(AtomicU32::new(0));
    let last = Arc::new(std::sync::Mutex::new(started));

    let sink_done = Arc::clone(&done);
    let sink_last = Arc::clone(&last);
    client.set_listener(Some(Box::new(move |event: &Event| {
        let Some(inner) = event.event.as_ref() else {
            return;
        };
        let now = Instant::now();
        let gap = {
            let mut last = sink_last.lock().unwrap();
            let gap = now.duration_since(*last);
            *last = now;
            gap
        };
        match inner {
            proto::EventKind::TxDone(tx) => {
                let n = sink_done.fetch_add(1, Ordering::SeqCst) + 1;
                println!(
                    "TxDone {n} tx_id {} depth {} airtime {}us  t={:5}ms gap={}ms",
                    tx.tx_id,
                    tx.queue_depth,
                    tx.airtime,
                    started.elapsed().as_millis(),
                    gap.as_millis()
                );
            }
            proto::EventKind::RxPacket(rx) => {
                println!(
                    "RxPacket {}B t={:5}ms gap={}ms",
                    rx.data.len(),
                    started.elapsed().as_millis(),
                    gap.as_millis()
                );
            }
            _ => {}
        }
    })));

    client.rx_start(0, false, Duration::from_secs(2))?;
    let payload = vec![0x5Au8; 60];
    for i in 0..count {
        let depth = client.send_packet(&payload, i + 1, 0, Duration::from_secs(2))?;
        println!(
            "send {i} -> depth {depth} t={:5}ms",
            started.elapsed().as_millis()
        );
        std::thread::sleep(Duration::from_millis(120));
    }

    let deadline = Instant::now() + Duration::from_secs(10);
    while done.load(Ordering::SeqCst) < count && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!(
        "{} of {} TxDone in {}ms",
        done.load(Ordering::SeqCst),
        count,
        started.elapsed().as_millis()
    );
    Ok(())
}
