//! Contacts: the list with its filter and sort, a contact's menu and details, and the nodes heard
//! while auto-add is off.

use super::*;

pub(super) fn shown_contacts(m: &Model, filter: Filter, sort: Sort) -> Vec<&Contact> {
    let mut list: Vec<&Contact> = m
        .contacts
        .iter()
        .filter(|c| match filter {
            Filter::All => true,
            Filter::Favourites => c.favourite(),
            Filter::Users => c.kind == adv::CHAT,
            Filter::Repeaters => c.kind == adv::REPEATER,
            Filter::Rooms => c.kind == adv::ROOM,
        })
        .collect();
    let latest = |c: &Contact| m.chats.get(&ChatId::Contact(c.prefix())).and_then(|ch| ch.msgs.last()).map_or(0, |msg| msg.ts);
    match sort {
        Sort::Heard => list.sort_by(|a, b| b.lastmod.cmp(&a.lastmod)),
        Sort::Latest => list.sort_by(|a, b| latest(b).cmp(&latest(a)).then_with(|| a.name.cmp(&b.name))),
        Sort::Name => list.sort_by_key(|c| c.name.to_lowercase()),
    }
    list
}

pub(super) fn contacts(m: &Model, filter: Filter, sort: Sort) -> Vec<(Item, Act)> {
    let f = FILTERS.iter().position(|x| *x == filter).unwrap_or(0);
    let s = SORTS.iter().position(|x| *x == sort).unwrap_or(0);
    let filter_name = ["All", "Favorites", "Users", "Repeaters", "Room servers"][f];
    let sort_name = ["Heard recently", "Latest messages", "A-Z"][s];
    let mut rows = vec![(item("Show").range(filter_name, false, false), Act::Filter), (item("Sort").range(sort_name, false, false), Act::Sort)];
    for c in shown_contacts(m, filter, sort) {
        let p = c.prefix();
        let status = unread_or(m.unread(ChatId::Contact(p)), route(c));
        let act = match c.kind {
            adv::REPEATER => Act::Go(View::Repeater(p)),
            adv::CHAT | adv::ROOM => Act::Go(View::Chat(ChatId::Contact(p))),
            _ => Act::Go(View::ContactMenu(p)),
        };
        rows.push((item(txt::fit(&c.name, LABEL_PX - 30)).tag(kind_tag(c)).status(status), act));
    }
    rows
}

pub(super) fn contact_menu(m: &Model, p: [u8; 6]) -> Vec<(Item, Act)> {
    let Some(c) = m.contact(&p) else { return vec![(item("Contact is gone").dim(), Act::Back)] };
    let chat = ChatId::Contact(p);
    let mut rows = Vec::new();
    match c.kind {
        adv::REPEATER => rows.push((item("Manage Repeater"), Act::Go(View::Repeater(p)))),
        adv::ROOM => {
            rows.push((item("Open Chat"), Act::Go(View::Chat(chat))));
            rows.push((item("Room Server Login").status(login_status(m, &p)), Act::Ask(Ask::Password(p))));
        }
        adv::CHAT => rows.push((item("Open Chat"), Act::Go(View::Chat(chat)))),
        _ => {}
    }
    let fav = if c.favourite() { "Remove from favorites" } else { "Add to favorites" };
    rows.push((with_outcome(item(fav), m, "favourite", "saved"), Act::Favourite(p)));
    rows.push((with_outcome(item("Share contact by advert"), m, "share", "sent"), Act::Share(p)));
    // always there, so forgetting the path moves no row
    let flood = if c.hops().is_none() { "flood" } else { "" };
    rows.push((with_outcome(item("Forget path").status(flood), m, "path", "done"), Act::ForgetPath(p)));
    rows.push((item("Contact Info"), Act::Go(View::ContactInfo(p))));
    rows.push((item("Remove from contacts"), Act::Go(View::Confirm(Danger::RemoveContact(p)))));
    // whose menu this is, on its first row
    rows[0].0 = rows[0].0.clone().status(txt::fit(&c.name, 100)).dim();
    rows
}

pub(super) fn discovered(m: &Model) -> Vec<(Item, Act)> {
    let now = link::unix_now();
    let mut rows: Vec<(Item, Act)> = m
        .discovered
        .iter()
        .map(|c| {
            let heard = txt::ago(c.last_advert.min(now), now);
            (item(txt::fit(&c.name, LABEL_PX - 30)).tag(kind_tag(c)).status(heard), Act::AddFound(c.key))
        })
        .collect();
    if rows.is_empty() {
        rows.push((item("Nothing new heard").dim(), Act::None));
    } else {
        rows.push((item("Delete All Discovered Contacts"), Act::Go(View::Confirm(Danger::ForgetDiscovered))));
    }
    rows
}

pub(super) fn contact_info(m: &Model, p: [u8; 6]) -> Page {
    let Some(c) = m.contact(&p) else { return Page::detail(vec![text("Contact is gone")]) };
    let now = link::unix_now();
    let route = match c.hops() {
        None => "Flood (auto)".to_string(),
        Some(0) => "Direct".to_string(),
        Some(n) => format!("{n} hops"),
    };
    let mut rows: Vec<Row> = vec![
        heading(txt::fit(&c.name, 230), ""),
        pair("Type", kind_name(c.kind)),
        pair("Path", route),
    ];
    let path = c.path();
    if !path.is_empty() {
        for line in txt::wrap(&path.join(" > "), 230) {
            rows.push(text(line.trim().to_string()));
        }
    }
    rows.push(pair("Heard", format!("{} ago", txt::ago(c.lastmod.min(now), now))));
    if c.lat != 0 || c.lon != 0 {
        rows.push(pair("Location", format!("{:.5} {:.5}", c.lat as f64 / 1e6, c.lon as f64 / 1e6)));
    }
    rows.push(rule());
    rows.push(text("Public Key"));
    rows.push(text(hex(&c.key[..16])));
    rows.push(text(hex(&c.key[16..])));
    Page::detail(rows)
}
