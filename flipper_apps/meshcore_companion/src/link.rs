//! The radio modem on USB: finds its ports, puts it into MeshCore mode, and carries
//! frames between the node and the model on a thread of its own.

use crate::model::{Link, Model};
use crate::proto::{self, Deframer};
use crate::serial::{self, Port};

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A session whose node never says who it is is given up and started again.
const HELLO_TIMEOUT: Duration = Duration::from_secs(8);
const BATTERY_EVERY: Duration = Duration::from_secs(60);
const SAVE_AFTER: Duration = Duration::from_secs(5);
/// Replies missed in a row before the node counts as gone: switched to another mode, say.
const SILENT: u32 = 2;

/// The app as the Apps list names it, which the modem's other apps find it by.
pub const APP: &str = "MeshCore";

pub type Shared = Arc<Mutex<Model>>;
/// Called whenever the model has changed, from the link's thread.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

pub fn lock(model: &Shared) -> MutexGuard<'_, Model> {
    model.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn unix_now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32)
}

/// The model's clock: milliseconds since the app started, the same across sessions, so an
/// outcome or a message waiting for its ACK outlives a reconnect.
fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Start the link. Setting the returned flag asks for MeshCore mode again, when the modem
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
        if mode.starts_with("meshcore") && !mode.contains("error") {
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
        // another app (PTT Radio) has put in its own mode stays there until asked
        if switch.swap(false, Ordering::Relaxed) || !switched {
            switched = true;
            set_link(model, notify, Link::Switching);
            if let Err(e) = serial::cli_mode(&ports.cli, "mode meshcore", Duration::from_secs(40)) {
                eprintln!("mode meshcore: {e}");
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
    let begun = Instant::now();
    lock(model).start(unix_now());
    notify();

    let mut deframer = Deframer::default();
    let mut buf = [0u8; 512];
    let mut drawn = lock(model).version;
    let (mut saved, mut changed_at) = (drawn, None::<Instant>);
    let mut battery = Instant::now();
    loop {
        let n = port.read(&mut buf, Duration::from_millis(50))?;
        let mut m = lock(model);
        m.unix = unix_now();
        for frame in deframer.push(&buf[..n]) {
            if let Some(ev) = proto::parse(&frame) {
                m.on_event(ev, now_ms());
            }
        }
        if let Some(key) = m.me.as_ref().map(|me| me.key.clone()) {
            if m.history.as_deref() != Some(&key[..]) {
                if let Ok(json) = std::fs::read_to_string(history(&key)) {
                    m.load(&json);
                }
                m.history = Some(key);
            }
            m.tick(now_ms());
            if battery.elapsed() > BATTERY_EVERY {
                battery = Instant::now();
                m.refresh_battery();
            }
        } else if begun.elapsed() > HELLO_TIMEOUT {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the node did not answer"));
        }
        if m.silent >= SILENT {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the node stopped answering"));
        }
        let cmd = m.next_command(now_ms());
        let version = m.version;
        drop(m);
        if let Some(cmd) = cmd {
            port.write_all(&proto::frame(&cmd))?;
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

/// One history file per node, named by the start of its public key.
fn history(key: &[u8]) -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let home = home.map_or_else(|| PathBuf::from("."), PathBuf::from);
    let name: String = key.iter().take(4).map(|b| format!("{b:02x}")).collect();
    home.join(".local/share/meshcore-companion").join(format!("{name}.json"))
}

/// The conversations to their node's file; nothing before that file has been read.
pub fn save(model: &Shared) {
    let m = lock(model);
    let Some(key) = m.history.as_deref() else { return };
    let path = history(key);
    let json = m.save();
    drop(m);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &path)).is_err() {
        eprintln!("could not save {}", path.display());
    }
}
