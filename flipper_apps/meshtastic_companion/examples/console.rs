//! The app's core against a module on a PC, without the panel: the same link and model,
//! with what changes printed and a few typed commands.
//!
//!     cargo run --example console
//!
//! The modem is found by its USB IDs, or named with MESHCORE_CLI and MESHCORE_MESH.
//! Commands: `me`, `nodes`, `ch`, `cfg`, `say <slot> <text>`, `dm <name or !hex> <text>`,
//! `info <name or !hex>` (exchange user info: both nodes learn the other's key),
//! `forget <name or !hex>` (drop it from the node's database, a stale key with it),
//! `trace <name or !hex>`, `traces`, `q`.
//! MESHTASTIC_SCRIPT ("wait 8; me; q") or MESHTASTIC_SCRIPT_FILE (one a line) runs them.

use meshtastic_companion::link::{self, Shared};
use meshtastic_companion::model::{ChatId, Model, Status};
use std::collections::HashMap;
use std::io::BufRead;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Seen {
    link: String,
    msgs: HashMap<ChatId, Vec<Status>>,
}

fn report(model: &Shared, seen: &Mutex<Seen>) {
    let m = link::lock(model);
    let mut seen = seen.lock().unwrap();
    let link = format!("{:?}", m.link);
    if seen.link != link {
        println!("link: {link}");
        seen.link = link;
    }
    for (chat, c) in &m.chats {
        let known = seen.msgs.entry(*chat).or_default();
        for (i, msg) in c.msgs.iter().enumerate() {
            if known.get(i) != Some(&msg.status) {
                let dir = if msg.out { ">" } else { "<" };
                println!("{dir} [{}] {}: {} ({:?})", m.chat_title(*chat), msg.name, msg.text, msg.status);
                if i < known.len() {
                    known[i] = msg.status;
                } else {
                    known.push(msg.status);
                }
            }
        }
    }
}

/// A node by `!hex`, or by the start of its long name or its short name.
fn node(m: &Model, who: &str) -> Option<u32> {
    match who.strip_prefix('!') {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => m.nodes.values().find(|n| n.long_name.starts_with(who) || n.short_name == who).map(|n| n.num),
    }
}

/// One typed command; false to quit.
fn command(model: &Shared, line: &str) -> bool {
    let (cmd, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    let mut m = link::lock(model);
    match cmd {
        "q" => return false,
        "me" => println!("{:?}\n{:?}", m.me(), m.metadata),
        "nodes" => {
            for n in m.nodes_by_heard() {
                println!(
                    "!{:08x} {:<24} {:<5} snr {:>6.2} hops {:?} heard {} batt {:?} pos {:?} key {} fav {}",
                    n.num, n.long_name, n.short_name, n.snr, n.hops, n.last_heard, n.battery, n.position(), n.has_key, n.favorite
                );
            }
        }
        "ch" => {
            for c in m.active_channels() {
                println!("{}: {} role {} psk {} bytes", c.index, m.channel_name(c.index as u8), c.role, c.settings.as_ref().map_or(0, |s| s.psk.len()));
            }
        }
        "cfg" => {
            for c in &m.config {
                println!("{}", format!("{c:?}").chars().take(300).collect::<String>());
            }
        }
        "say" => {
            let (slot, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let ok = slot.parse().is_ok_and(|s| m.send_text(ChatId::Channel(s), text));
            println!("queued: {ok}");
        }
        "dm" => {
            let (who, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let ok = node(&m, who).is_some_and(|n| m.send_text(ChatId::Direct(n), text));
            println!("queued: {ok}");
        }
        "trace" => {
            let ok = node(&m, rest.trim()).is_some_and(|n| m.traceroute(n));
            println!("queued: {ok}");
        }
        "traces" => {
            for (num, t) in &m.traces {
                println!("{}: {t:?}", m.node_name(*num));
            }
        }
        "forget" => {
            let ok = node(&m, rest.trim()).is_some_and(|n| m.remove_node(n));
            println!("queued: {ok}");
        }
        "info" => {
            let ok = node(&m, rest.trim()).is_some_and(|n| m.exchange_user_info(n));
            println!("queued: {ok}");
        }
        "" => {}
        other => println!("unknown command {other}"),
    }
    true
}

fn main() {
    let model: Shared = Arc::new(Mutex::new(Model::new()));
    let seen = Arc::new(Mutex::new(Seen::default()));
    let notify = {
        let (model, seen) = (model.clone(), seen.clone());
        Arc::new(move || report(&model, &seen))
    };
    link::start(model.clone(), notify);

    let script = std::env::var("MESHTASTIC_SCRIPT_FILE")
        .ok()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|s| s.lines().collect::<Vec<_>>().join(";"))
        .or_else(|| std::env::var("MESHTASTIC_SCRIPT").ok());
    if let Some(script) = script {
        for cmd in script.split(';').map(str::trim) {
            if let Some(secs) = cmd.strip_prefix("wait ") {
                std::thread::sleep(std::time::Duration::from_secs_f32(secs.parse().unwrap_or(1.0)));
            } else if !command(&model, cmd) {
                break;
            }
        }
    } else {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if !command(&model, &line) {
                break;
            }
        }
    }
    link::save(&model);
}
