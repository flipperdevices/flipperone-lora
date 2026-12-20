//! The app's core against a module on a PC, without the panel: the same link and model,
//! with what changes printed and a few typed commands.
//!
//!     cargo run --example console
//!
//! The modem is found by its USB IDs, or named with MESHCORE_CLI and MESHCORE_MESH.
//! Commands: `ch` channels, `co` contacts, `me` the node, `say <slot> <text>`,
//! `dm <name> <text>`, `adv [flood]`, `q`.

use meshcore_companion::link::{self, Shared};
use meshcore_companion::model::{ChatId, Model, Status};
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
                println!("{dir} [{}] {}: {} ({:?})", m.chat_title(*chat), msg.from, msg.text, msg.status);
                if i < known.len() {
                    known[i] = msg.status;
                } else {
                    known.push(msg.status);
                }
            }
        }
    }
}

/// The time of day, UTC, for the log.
fn chrono_now() -> String {
    let t = link::unix_now() % 86_400;
    format!("{:02}:{:02}:{:02}Z", t / 3600, t / 60 % 60, t % 60)
}

/// One typed command; false to quit.
fn command(model: &Shared, line: &str) -> bool {
    let (cmd, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    let mut m = link::lock(model);
    match cmd {
        "q" => return false,
        "me" => println!("{:?}\n{:?}\nheard {} packets, last {:?}", m.me, m.dev, m.rx_packets, m.last_rx),
        "ch" => m.channels.iter().for_each(|c| println!("{}: {}", c.idx, c.name)),
        "co" => m.contacts.iter().for_each(|c| {
            println!("{:<24} kind {} hops {:?} heard {} key {:02x?}", c.name, c.kind, c.hops(), c.last_advert, &c.key[..6])
        }),
        "say" => {
            let (slot, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let ok = slot.parse().is_ok_and(|s| m.send(ChatId::Channel(s), text, link::unix_now()));
            println!("queued: {ok}");
        }
        // `join #name` adds a hashtag channel, `to #name <text>` sends to a channel by name
        "join" => {
            let have = m.channels.iter().any(|c| c.name == rest);
            let slot = if have { None } else { m.add_channel(rest, meshcore_companion::proto::hashtag_secret(rest)) };
            println!("join {rest}: already there {have}, new slot {slot:?}");
        }
        "to" => {
            let (name, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let idx = m.channels.iter().find(|c| c.name == name).map(|c| c.idx);
            let ok = idx.is_some_and(|i| m.send(ChatId::Channel(i), text, link::unix_now()));
            println!("{} queued to {name}: {ok} \"{text}\"", chrono_now());
        }
        "dm" => {
            let (name, text) = rest.split_once(' ').unwrap_or((rest, ""));
            let to = m.contacts.iter().find(|c| c.name.starts_with(name)).map(|c| c.prefix());
            let ok = to.is_some_and(|p| m.send(ChatId::Contact(p), text, link::unix_now()));
            println!("queued: {ok}");
        }
        "adv" => m.advert(rest == "flood"),
        "stats" => m.refresh_stats(),
        "st" => println!(
            "{:?}\nbattery {:?} mV, storage {:?} kB, autoadd {:?}, discovered {}",
            m.stats, m.battery_mv, m.storage_kb, m.autoadd, m.discovered.len()
        ),
        "chk" => m.channels.iter().for_each(|c| println!("{}: {} {}", c.idx, c.name, meshcore_companion::model::hex(&c.secret))),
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

    // MESHCORE_SCRIPT runs `;`-separated commands instead of reading them, `wait <s>` between
    // or MESHCORE_SCRIPT_FILE, one command a line, for text an environment would mangle
    let script = std::env::var("MESHCORE_SCRIPT_FILE")
        .ok()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|s| s.lines().collect::<Vec<_>>().join(";"))
        .or_else(|| std::env::var("MESHCORE_SCRIPT").ok());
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
