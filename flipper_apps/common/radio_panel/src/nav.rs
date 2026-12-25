//! The way back through an app's pages, and the page ids flipctl keeps a page's cursor by.
//!
//! A page returned to finds its cursor where it was left; a page opened anew starts at its
//! top. flipctl keeps one cursor per page id and lets an app move only the cursor of the
//! page on screen, so: going on to a page leaves the one behind untouched; a page closed
//! while on screen has its cursor put back to the top by the app (see [`Nav::settle`]);
//! and a page closed without being on screen (a confirmation that goes back past it) keeps
//! its id out of use, the next page of its kind getting another id, whose cursor is at
//! the top.

use std::collections::{HashMap, HashSet};

pub struct Nav<V> {
    stack: Vec<(V, &'static str)>,
    /// Ids whose cursor may be anywhere: their page was closed while another was on screen.
    stale: HashSet<&'static str>,
    /// The ids made beyond each base name, by base and number.
    names: HashMap<(&'static str, usize), &'static str>,
}

impl<V: Copy> Nav<V> {
    pub fn new(root: V, base: &'static str) -> Self {
        Nav { stack: vec![(root, base)], stale: HashSet::new(), names: HashMap::new() }
    }

    /// The page on screen.
    pub fn view(&self) -> V {
        self.stack.last().expect("the root page stays").0
    }

    /// The id of the page on screen.
    pub fn id(&self) -> &'static str {
        self.stack.last().expect("the root page stays").1
    }

    /// How many pages deep: 1 on the root.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// Go on to a page, under an id whose cursor is at its top: `base`, or `base~n` when
    /// that one is on the way back or stale.
    pub fn open(&mut self, v: V, base: &'static str) {
        let mut n = 0;
        let id = loop {
            let id = self.name(base, n);
            if !self.stale.contains(id) && !self.stack.iter().any(|s| s.1 == id) {
                break id;
            }
            n += 1;
        };
        self.stack.push((v, id));
    }

    /// One page back; the root stays. The closed page's id is stale until [`Nav::settle`]
    /// is told the app put its cursor back.
    pub fn back(&mut self) -> bool {
        if self.stack.len() <= 1 {
            return false;
        }
        let (_, id) = self.stack.pop().expect("more than the root");
        self.stale.insert(id);
        true
    }

    /// After a key or a tick on the page that had `id`: true when that page has closed,
    /// and the app, which holds its cursor, is to put it back to the top now. Its id is
    /// then as good as new.
    pub fn settle(&mut self, id: &'static str) -> bool {
        if self.stack.iter().any(|s| s.1 == id) {
            return false;
        }
        self.stale.remove(id)
    }

    fn name(&mut self, base: &'static str, n: usize) -> &'static str {
        if n == 0 {
            return base;
        }
        // a few strings for the life of the app: one per page closed while off screen
        self.names.entry((base, n)).or_insert_with(|| Box::leak(format!("{base}~{n}").into_boxed_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum P {
        Home,
        List,
        Item(u8),
        Confirm,
    }

    #[test]
    fn a_page_returned_to_keeps_its_id_and_one_opened_again_is_fresh() {
        let mut nav = Nav::new(P::Home, "home");
        nav.open(P::List, "list");
        let list = nav.id();
        nav.open(P::Item(1), "item");
        let item = nav.id();
        // Back on the item's page: it closes on screen, its cursor goes back to the top
        assert!(nav.back());
        assert!(nav.settle(item));
        // the list is returned to, under the same id: its cursor is where it was
        assert_eq!((nav.view(), nav.id()), (P::List, list));
        assert!(!nav.settle(list));
        // and the next item's page has the same id again, its cursor at the top
        nav.open(P::Item(2), "item");
        assert_eq!(nav.id(), item);
    }

    #[test]
    fn a_page_closed_off_screen_gives_way_to_a_new_id() {
        let mut nav = Nav::new(P::Home, "home");
        nav.open(P::List, "list");
        nav.open(P::Item(1), "item");
        nav.open(P::Confirm, "confirm");
        let confirm = nav.id();
        // a confirmation that goes back past the item it was about
        nav.back();
        nav.back();
        assert_eq!(nav.view(), P::List);
        assert!(nav.settle(confirm));
        nav.open(P::Item(2), "item");
        assert_eq!(nav.id(), "item~1");
        // which in turn is reused once closed on screen
        nav.back();
        assert!(nav.settle("item~1"));
        nav.open(P::Item(3), "item");
        assert_eq!(nav.id(), "item~1");
    }

    #[test]
    fn the_root_stays() {
        let mut nav = Nav::new(P::Home, "home");
        assert!(!nav.back());
        assert_eq!((nav.view(), nav.depth()), (P::Home, 1));
    }
}
