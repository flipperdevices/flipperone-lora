//! A repeater: logging in, its status and its neighbours.

use super::*;

pub(super) fn login_status(m: &Model, p: &[u8; 6]) -> String {
    match m.logins.get(p) {
        Some(Login::Pending) => "…".into(),
        Some(Login::Ok { admin: true }) => "admin".into(),
        Some(Login::Ok { admin: false }) => "guest".into(),
        Some(Login::Failed) => "no answer".into(),
        None => String::new(),
    }
}

/// A stock repeater answers only those logged in, even for its status.
fn login_hint(m: &Model, p: &[u8; 6]) -> Vec<Row> {
    if matches!(m.logins.get(p), Some(Login::Ok { .. })) {
        return Vec::new();
    }
    vec![rule(), text("Not logged in: a repeater").dim(), text("may answer only after Login.").dim()]
}

pub(super) fn repeater(m: &Model, p: [u8; 6]) -> Vec<(Item, Act)> {
    let name = m.contact_name(&p);
    let admin = m.logins.get(&p) == Some(&Login::Ok { admin: true });
    let mut cli = item("CLI");
    if !admin {
        cli = cli.status("login first").dim();
    }
    vec![
        (item("Status").status(txt::fit(&name, 140)).dim(), Act::Go(View::Status(p))),
        (item("Login").status(login_status(m, &p)), Act::Ask(Ask::Password(p))),
        (item("Neighbors"), Act::Go(View::Neighbours(p))),
        (cli, Act::Go(View::Chat(ChatId::Contact(p)))),
        (item("Contact Info"), Act::Go(View::ContactInfo(p))),
        (item("More…"), Act::Go(View::ContactMenu(p))),
    ]
}

pub(super) fn status(m: &Model, p: [u8; 6]) -> Page {
    let name = m.contact_name(&p);
    let mut rows = vec![heading(txt::fit(&name, 230), "")];
    match m.statuses.get(&p) {
        None if m.status_pending(&p) => rows.push(text("Waiting for the repeater…")),
        None => {
            rows.push(text(if m.outcome_of("status") == Some(Outcome::Failed) { "No answer" } else { "Refresh asks again" }));
            rows.extend(login_hint(m, &p));
        }
        Some(s) => {
            let air = s.tx_air_s + s.rx_air_s;
            let use_pct = if s.uptime_s > 0 { air as f64 * 100.0 / s.uptime_s as f64 } else { 0.0 };
            if m.status_pending(&p) {
                rows.push(text("Refreshing…").dim());
            }
            rows.extend([
                pair("Battery", format!("{:.2} V", s.batt_mv as f64 / 1000.0)),
                pair("Uptime", duration(s.uptime_s)),
                pair("Noise Floor", format!("{} dBm", s.noise_floor)),
                pair("Last RSSI", format!("{} dBm", s.last_rssi)),
                pair("Last SNR", format!("{:.1} dB", s.last_snr)),
                pair("Queue Length", s.queue.to_string()),
                rule(),
                pair("Received", format!("{} ({} flood)", s.recv, s.recv_flood)),
                pair("Sent", format!("{} ({} flood)", s.sent, s.sent_flood)),
                pair("Duplicates", format!("{} / {}", s.direct_dups, s.flood_dups)),
                pair("TX Airtime", duration(s.tx_air_s)),
                pair("RX Airtime", duration(s.rx_air_s)),
                pair("Channel Use", format!("{use_pct:.1}%")),
            ]);
        }
    }
    Page::detail(rows)
}

pub(super) fn neighbours(m: &Model, p: [u8; 6]) -> Page {
    let mut rows = vec![heading(txt::fit(&m.contact_name(&p), 230), "")];
    match m.neighbours.get(&p) {
        None if m.status_pending(&p) => rows.push(text("Waiting for the repeater…")),
        None => {
            rows.push(text(if m.outcome_of("neighbours") == Some(Outcome::Failed) { "No answer" } else { "Refresh asks again" }));
            rows.extend(login_hint(m, &p));
        }
        Some((total, list)) => {
            rows.push(pair("Neighbors", format!("{} of {}", list.len(), total)));
            rows.push(rule());
            for n in list {
                let name = txt::fit(&m.name_of_prefix(&n.prefix), 130);
                rows.push(pair(name, format!("{:.1} dB {}", n.snr, txt::ago(0, n.heard_ago_s))));
            }
        }
    }
    Page::detail(rows)
}
