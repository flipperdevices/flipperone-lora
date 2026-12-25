//! The radio modem on USB: finds its ports, puts it into Meshtastic mode as the app starts,
//! and carries frames between the node and the model on a thread of its own.

use crate::model::{Link, Model};
use crate::proto::{self, pb, Deframer};
use crate::serial::{self, Port};

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Asked for now and then: the node answers it with its queue status, so silence means
/// it has gone (switched to another mode, say).
const HEARTBEAT: Duration = Duration::from_secs(30);
const SILENT: Duration = Duration::from_secs(75);
const SAVE_AFTER: Duration = Duration::from_secs(5);

/// The app as the Apps list names it, which the modem's other apps find it by.
pub const APP: &str = "Meshtastic";

pub type Shared = Arc<Mutex<Model>>;
/// Called whenever the model has changed, from the link's thread.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

pub fn lock(model: &Shared) -> MutexGuard<'_, Model> {
    model.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn unix_now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32)
}

/// The model's clock: milliseconds since the app started, the same across sessions, so a
/// notice or a message waiting for its ACK outlives a reconnect.
fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Start the link. Setting the returned flag asks for Meshtastic mode again, when the modem
/// runs another one.
pub fn start(model: Shared, notify: Notify) -> Arc<AtomicBool> {
    let switch = Arc::new(AtomicBool::new(false));
    let flag = switch.clone();
    std::thread::spawn(move || run(&model, &flag, &notify));
    switch
}

fn set_link(model: &Shared, notify: &Notify, link: Link) {
    let mut m = lock(model);
    if m.link != link {
        m.set_link(link);
        drop(m);
        notify();
    }
}

fn run(model: &Shared, switch: &AtomicBool, notify: &Notify) {
    let mut switched = false;
    loop {
        // another of the modem's apps has it: left alone until that one closes, then
        // switched over as at the start
        if let Some(other) = radio_apps::other_running(APP) {
            set_link(model, notify, Link::Busy(other.name.to_string()));
            switched = false;
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        let Some(ports) = serial::find() else {
            set_link(model, notify, Link::Searching);
            switched = false;
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        let mode = match serial::cli_mode(&ports.cli, "mode", Duration::from_secs(3)) {
            Ok(mode) => mode,
            Err(e) => {
                eprintln!("mode: {e}");
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        if mode.starts_with("meshtastic") && !mode.contains("error") {
            set_link(model, notify, Link::Connecting);
            if let Err(e) = session(&ports.mesh, model, notify) {
                eprintln!("session: {e}");
            }
            save(model);
            set_link(model, notify, Link::Searching);
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        // switched over once, as the app starts or the modem comes back: after that a modem
        // another app has put in its own mode stays there until asked
        if switch.swap(false, Ordering::Relaxed) || !switched {
            switched = true;
            set_link(model, notify, Link::Switching);
            if let Err(e) = serial::cli_mode(&ports.cli, "mode meshtastic", Duration::from_secs(40)) {
                eprintln!("mode meshtastic: {e}");
            }
            continue;
        }
        set_link(model, notify, Link::WrongMode(mode));
        let idle = Instant::now();
        while idle.elapsed() < Duration::from_secs(10) && !switch.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn session(path: &str, model: &Shared, notify: &Notify) -> io::Result<()> {
    let mut port = Port::open(path)?;
    port.write_all(&proto::wake())?;
    std::thread::sleep(Duration::from_millis(100));
    let nonce = crate::model::random_id();
    lock(model).start(nonce, unix_now());
    port.write_all(&proto::frame(&pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::WantConfigId(nonce)) }))?;
    notify();

    let mut deframer = Deframer::default();
    let mut buf = [0u8; 1024];
    let mut drawn = lock(model).version;
    let (mut saved, mut changed_at) = (drawn, None::<Instant>);
    let (mut heartbeat, mut heard) = (Instant::now(), Instant::now());
    loop {
        let n = port.read(&mut buf, Duration::from_millis(50))?;
        let frames = deframer.push(&buf[..n]);
        if !frames.is_empty() {
            heard = Instant::now();
        }
        let mut m = lock(model);
        for msg in frames {
            m.on_from_radio(msg, now_ms(), unix_now());
        }
        if m.history_due() {
            if let Some(num) = m.my_num {
                if let Ok(json) = std::fs::read_to_string(history(num)) {
                    m.load(&json);
                }
                m.history = Some(num);
            }
        }
        m.tick(now_ms());
        let out: Vec<pb::ToRadio> = m.take_outbox();
        let (version, restart) = (m.version, m.restart);
        drop(m);
        for to in out {
            port.write_all(&proto::frame(&to))?;
        }
        if restart {
            return Err(io::Error::other("the node restarted"));
        }
        if heartbeat.elapsed() > HEARTBEAT {
            heartbeat = Instant::now();
            port.write_all(&proto::frame(&pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::Heartbeat(pb::Heartbeat::default())) }))?;
        }
        if heard.elapsed() > SILENT {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the node stopped answering"));
        }
        if version != drawn {
            drawn = version;
            changed_at.get_or_insert_with(Instant::now);
            notify();
        }
        if version != saved && changed_at.is_some_and(|t| t.elapsed() > SAVE_AFTER) {
            save(model);
            (saved, changed_at) = (version, None);
        }
    }
}

/// One history file per node, named by its node number.
fn history(num: u32) -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let home = home.map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join(".local/share/meshtastic-companion").join(format!("{num:08x}.json"))
}

/// The conversations to their node's file; nothing before that file has been read.
pub fn save(model: &Shared) {
    let m = lock(model);
    let Some(num) = m.history else { return };
    let json = m.save();
    drop(m);
    let path = history(num);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &path)).is_err() {
        eprintln!("could not save {}", path.display());
    }
}
