//! Nodes: the list with its filter and sort, a node's menu, its details and the last
//! traceroute to it.

use super::*;

fn shown(m: &Model, filter: Filter, sort: Sort) -> Vec<&Node> {
    let now = link::unix_now();
    let mut list: Vec<&Node> = m
        .nodes_by_heard()
        .into_iter()
        .filter(|n| match filter {
            Filter::All => true,
            Filter::Favourites => n.favorite,
            Filter::Recent => n.last_heard != 0 && now.saturating_sub(n.last_heard) < 7200,
            Filter::Direct => n.hops == Some(0),
            Filter::WithPosition => n.position().is_some(),
        })
        .collect();
    match sort {
        Sort::Heard => {}
        // the nameless, known only by number, after the named
        Sort::Name => list.sort_by_key(|n| (n.long_name.is_empty(), n.long_name.to_lowercase(), n.num)),
        Sort::Hops => list.sort_by_key(|n| n.hops.unwrap_or(u32::MAX)),
        Sort::Snr => list.sort_by(|a, b| b.snr.total_cmp(&a.snr)),
    }
    list
}

pub(super) fn nodes(m: &Model, filter: Filter, sort: Sort) -> Vec<(Item, Act)> {
    let f = FILTERS.iter().position(|x| *x == filter).unwrap_or(0);
    let s = SORTS.iter().position(|x| *x == sort).unwrap_or(0);
    let filter_name = ["All", "Favorites", "Heard < 2 h", "Direct", "Has position"][f];
    let sort_name = ["Last heard", "Name", "Hops", "SNR"][s];
    let mut rows = vec![(item("Show").range(filter_name, false, false), Act::Filter), (item("Sort").range(sort_name, false, false), Act::Sort)];
    for n in shown(m, filter, sort) {
        let tag = if n.favorite { format!("*{}", n.short_name) } else { n.short_name.clone() };
        let status = match sort {
            Sort::Snr => format!("{:.1} dB", n.snr),
            Sort::Heard if n.last_heard != 0 => heard(n),
            _ => hops_label(n),
        };
        rows.push((item(txt::fit(&m.node_name(n.num), LABEL_PX - 40)).tag(txt::fit(&tag, 40)).status(status), Act::Go(View::NodeMenu(n.num))));
    }
    rows
}

/// What can be asked of a node, the same from its menu and from its conversation's; each
/// row says how its request went, and a traceroute's answer gets a row of its own.
pub(super) fn node_actions(m: &Model, num: u32) -> Vec<(Item, Act)> {
    use pb::PortNum::{NodeinfoApp, PositionApp, TracerouteApp};
    let has_key = m.nodes.get(&num).is_some_and(|n| n.has_key);
    // why it was turned down, that it is still waited for, or how it went
    let status = |port, done: Option<&'static str>, otherwise: &'static str| {
        let refused = m.refusal(num, port).map(|e| match (port, e) {
            // NO_RESPONSE: nothing on that node answers it
            (PositionApp, 8) => "no position",
            (TracerouteApp, 8) => "not supported",
            (_, e) => error_label(e),
        });
        refused.or(m.waiting(num, port).then_some("waiting…")).or(done).unwrap_or(otherwise)
    };
    let key = status(NodeinfoApp, None, if has_key { "" } else { "no key yet" });
    let trace = match m.notice() {
        Some(n) if n.starts_with("TraceRoute can only") => "wait 30 s",
        Some("Traceroute answered") => status(TracerouteApp, Some("answered"), ""),
        _ => status(TracerouteApp, None, ""),
    };
    let pos = status(PositionApp, sent(m, "Position received").then_some("received"), "");
    let mut rows = vec![
        (item("Exchange user info").status(key), Act::ExchangeInfo(num)),
        (item("Traceroute").status(trace), Act::Traceroute(num)),
    ];
    if let Some(t) = m.traces.get(&num) {
        rows.push((item("Traceroute result").status(txt::hh_mm(t.at, utc_offset())), Act::Go(View::Trace(num))));
    }
    rows.push((item("Request position").status(pos), Act::RequestPosition(num)));
    rows
}

pub(super) fn node_menu(m: &Model, num: u32) -> Vec<(Item, Act)> {
    let Some(n) = m.nodes.get(&num) else { return vec![(item("Node is gone").dim(), Act::Back)] };
    let chat = ChatId::Direct(num);
    let mut rows = vec![(item("Message").status(fit(&m.node_name(num))).dim(), Act::Go(View::Chat(chat)))];
    rows.extend(node_actions(m, num));
    rows.push((item(if n.favorite { "Remove from favorites" } else { "Add to favorites" }), Act::Favourite(num)));
    rows.push((item(if n.ignored { "Stop ignoring node" } else { "Ignore node" }), Act::Ignore(num)));
    rows.push((item("Node info"), Act::Go(View::NodeInfo(num))));
    rows.push((item("Remove node"), Act::Go(View::Confirm(Danger::RemoveNode(num)))));
    rows
}

pub(super) fn node_info(m: &Model, num: u32) -> Page {
    let Some(n) = m.nodes.get(&num) else { return Page::detail(vec![text("Node is gone")]) };
    let mut rows: Vec<Row> = vec![
        heading(txt::fit(&m.node_name(num), 230), ""),
        pair("Short name", n.short_name.clone()),
        pair("Node ID", format!("!{num:08x}")),
        pair("Role", role_name(n.role)),
        pair("Hardware", txt::fit(&hw_name(n.hw_model), 130)),
        pair("Last heard", heard(n)),
        pair("SNR", format!("{:.1} dB", n.snr)),
        pair("Hops", hops_label(n)),
        pair("Encryption", if n.has_key { "end-to-end" } else { "no key yet" }),
    ];
    if n.battery.is_some() || n.voltage.is_some() {
        rows.push(rule());
        if let Some(b) = n.battery {
            rows.push(pair("Battery", if b > 100 { "Plugged in".to_string() } else { format!("{b}%") }));
        }
        if let Some(v) = n.voltage {
            rows.push(pair("Voltage", format!("{v:.2} V")));
        }
        if let Some(u) = n.ch_util {
            rows.push(pair("Channel util.", format!("{u:.1}%")));
        }
        if let Some(u) = n.air_util {
            rows.push(pair("Air time TX", format!("{u:.1}%")));
        }
        if let Some(u) = n.uptime {
            rows.push(pair("Uptime", duration(u)));
        }
    }
    if let Some((lat, lon)) = n.position() {
        rows.push(rule());
        rows.push(pair("Position", format!("{lat:.5} {lon:.5}")));
        if let Some(a) = n.alt {
            rows.push(pair("Altitude", format!("{a} m")));
        }
        if let Some((mlat, mlon)) = m.me().and_then(|me| me.position()) {
            rows.push(pair("Distance", distance(mlat, mlon, lat, lon)));
        }
    }
    Page::detail(rows)
}

fn distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> String {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = ((lat2 - lat1).to_radians(), (lon2 - lon1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let d = 2.0 * 6_371_000.0 * a.sqrt().asin();
    if d < 1000.0 {
        format!("{d:.0} m")
    } else {
        format!("{:.1} km", d / 1000.0)
    }
}

pub(super) fn trace(m: &Model, num: u32) -> Page {
    let Some(t) = m.traces.get(&num) else { return Page::detail(vec![text("No traceroute yet")]) };
    let me = m.my_num.unwrap_or(0);
    let hop = |n: u32| if n == u32::MAX { "?".to_string() } else { txt::fit(&m.node_name(n), 120) };
    let snr = |s: Option<&Option<f32>>| s.copied().flatten().map_or("?".to_string(), |v| format!("{v:.1} dB"));
    // counted as the node list counts them: the nodes in between
    let hops = |n: usize| match n {
        0 => "direct".to_string(),
        1 => "1 hop".into(),
        n => format!("{n} hops"),
    };
    let back = if t.snr_back.is_empty() { "?".to_string() } else { hops(t.back.len()) };
    let mut rows = vec![
        heading(txt::fit(&m.node_name(num), 230), ""),
        pair("Answered", txt::hh_mm(t.at, utc_offset())),
        pair("There / back", format!("{} / {back}", hops(t.to.len()))),
        rule(),
        text("Route, SNR at each node"),
    ];
    let there: Vec<u32> = std::iter::once(me).chain(t.to.iter().copied()).chain(std::iter::once(num)).collect();
    for (i, n) in there.iter().enumerate().skip(1) {
        rows.push(pair(hop(*n), snr(t.snr_to.get(i - 1))));
    }
    if !t.snr_back.is_empty() {
        rows.push(rule());
        rows.push(text("Return route"));
        let back: Vec<u32> = std::iter::once(num).chain(t.back.iter().copied()).chain(std::iter::once(me)).collect();
        for (i, n) in back.iter().enumerate().skip(1) {
            rows.push(pair(hop(*n), snr(t.snr_back.get(i - 1))));
        }
    }
    Page::detail(rows)
}
