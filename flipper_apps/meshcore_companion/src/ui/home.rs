//! The home menu, and the question asked before something that cannot be undone.

use super::*;

pub(super) fn home(m: &Model) -> Vec<(Item, Act)> {
    let unread_ch: u32 = m.channels.iter().map(|c| m.unread(ChatId::Channel(c.idx))).sum();
    let unread_co: u32 = m.contacts.iter().map(|c| m.unread(ChatId::Contact(c.prefix()))).sum();
    let modem = match m.link {
        Link::WrongMode(_) => Act::Switch,
        Link::Busy(_) => Act::CloseOther,
        _ => Act::None,
    };
    let mut rows = vec![
        (item("Modem").status(link_status(&m.link)).dim(), modem),
        (item("Channels").status(unread_or(unread_ch, m.channels.len().to_string())), Act::Go(View::Channels)),
        (item("Contacts").status(unread_or(unread_co, m.contacts.len().to_string())), Act::Go(View::Contacts)),
    ];
    if !m.discovered.is_empty() {
        rows.push((item("Discovered Contacts").status(m.discovered.len().to_string()), Act::Go(View::Discovered)));
    }
    let name = m.me.as_ref().map_or(String::new(), |me| txt::fit(&me.name, 90));
    rows.push((item("Settings").status(name).dim(), Act::Go(View::Settings)));
    rows
}

pub(super) fn confirm(m: &Model, d: Danger) -> Vec<(Item, Act)> {
    let yes = match d {
        Danger::RemoveContact(p) => format!("Remove {}", m.contact_name(&p)),
        Danger::DeleteChannel(idx) => format!("Delete {}", m.chat_title(ChatId::Channel(idx))),
        Danger::ClearChat(chat) => format!("Clear {}", m.chat_title(chat)),
        Danger::ForgetDiscovered => "Delete all discovered".into(),
        Danger::Reboot => "Reboot the node".into(),
    };
    // Cancel first, where the cursor starts
    vec![(item("Cancel"), Act::Back), (item(fit(&yes)), Act::Do(d))]
}
