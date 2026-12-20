//! The home menu, and the question asked before something that cannot be undone.

use super::*;

pub(super) fn home(m: &Model) -> Vec<(Item, Act)> {
    let unread: u32 = m.chats.values().map(|c| c.unread).sum();
    let switch = match m.link {
        Link::WrongMode(_) => Act::Switch,
        Link::Busy(_) => Act::CloseOther,
        _ => Act::None,
    };
    // a notice stands in for the modem's row for its few seconds, so no row moves
    let first = match m.notice() {
        Some(n) => item(txt::fit(n, 230)).dim(),
        None => item("Modem").status(link_status(&m.link)).dim(),
    };
    let mut rows = vec![(first, switch)];
    if m.lora().is_some_and(|l| l.region == 0) {
        rows.push((item("Set the LoRa region").status("not set"), Act::Go(View::Lora)));
    }
    let now = link::unix_now();
    let online = m.nodes.values().filter(|n| Some(n.num) != m.my_num && now.saturating_sub(n.last_heard) < 7200).count();
    let name = m.me().map_or(String::new(), |me| txt::fit(&me.long_name, 90));
    rows.extend([
        (item("Messages").status(unread_or(unread, String::new())), Act::Go(View::Messages)),
        (item("Nodes").status(format!("{online} / {}", m.nodes.len().saturating_sub(1))), Act::Go(View::Nodes)),
        (item("Channels").status(m.active_channels().len().to_string()), Act::Go(View::Channels)),
        (item("Settings").status(name).dim(), Act::Go(View::Settings)),
    ]);
    rows
}

pub(super) fn confirm(m: &Model, d: Danger) -> Vec<(Item, Act)> {
    let yes = match d {
        Danger::RemoveNode(num) => format!("Remove {}", m.node_name(num)),
        Danger::ClearChat(chat) => format!("Clear {}", m.chat_title(chat)),
        Danger::DeleteChannel(idx) => format!("Delete {}", m.channel_name(idx)),
        Danger::Reboot => "Reboot the node".into(),
        Danger::ResetNodeDb => "Reset node database".into(),
        Danger::FactoryConfig => "Factory reset settings".into(),
        Danger::FactoryDevice => "Factory reset everything".into(),
    };
    // Cancel first, where the cursor starts
    vec![(item("Cancel"), Act::Back), (item(fit(&yes)), Act::Do(d))]
}
