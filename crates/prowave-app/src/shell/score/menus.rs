//! The menus of the Score's bar: Layout, the key and the length of the selected note.

use gpui::{Context, Window};
use prowave_document::i18n::tr;
use prowave_document::score::page::ScoreSettings;
use prowave_studio::native_popup::Item;
use prowave_studio::score::pointer::{self as studio, LENGTHS};
use prowave_studio::score::{key_label, lanes, KEYS};
use prowave_ui_kit::{Anchoring, MenuSpec, Target};

use super::super::choices;
use super::{on_surface, shown};
use crate::shell::piano::Surface;
use crate::shell::Shell;

/// A menu of the Score's bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Menu {
    Layout,
    Key,
    Length,
}

/// What picking in one of them does.
#[derive(Clone, Copy)]
enum Pick {
    Layout(fn(&mut ScoreSettings) -> &mut bool),
    Key(&'static str),
    Length(f32),
}

/// The entries of the Layout menu and the setting each turns on and off.
type Setting = (&'static str, fn(&mut ScoreSettings) -> &mut bool);
const LAYOUT: [Setting; 5] = [
    ("Page View", |s| &mut s.page_view),
    ("Page Rulers", |s| &mut s.page_rulers),
    ("Instrument Names", |s| &mut s.instrument_names),
    ("Explode Polyphony", |s| &mut s.explode_polyphony),
    ("Explode Folders", |s| &mut s.explode_folders),
];

impl Shell {
    /// Opens a menu of the score of `surface` against its button.
    pub(super) fn open_score_menu(
        &mut self,
        surface: Surface,
        menu: Menu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some(Ok((t, r))) = shown(p, s, surface) else {
            return;
        };
        let regions: Vec<_> = lanes(p, t, r).iter().map(|l| (l.ti, l.ri)).collect();
        let selected = studio::selected_in(p, s, &regions);
        let items: Vec<Item<Pick>> = match menu {
            Menu::Layout => {
                let mut now = p.extras.score.clone();
                LAYOUT
                    .iter()
                    .map(|&(name, flag)| {
                        Item::checked(tr(name), *flag(&mut now), Pick::Layout(flag))
                    })
                    .collect()
            }
            Menu::Key => KEYS
                .iter()
                .map(|&(key, _)| Item::checked(key_label(key), p.key == key, Pick::Key(key)))
                .collect(),
            Menu::Length => {
                let Some(((t, r), i)) = selected else {
                    return;
                };
                let len = p.tracks[t].regions[r].notes[i].len;
                LENGTHS
                    .iter()
                    .map(|&(label, value)| {
                        Item::checked(label, (len - value).abs() < 1e-3, Pick::Length(value))
                    })
                    .collect()
            }
        };
        let checked = items
            .iter()
            .position(|i| matches!(i, Item::Action { checked: true, .. }));
        let anchoring = match menu {
            Menu::Layout => Anchoring::Below(target),
            _ => Anchoring::Over(target, checked.unwrap_or(0)),
        };
        let built = choices::studio_menu(items);
        let spec = MenuSpec::new(built.entries.clone(), anchoring);
        self.show(
            spec,
            move |shell, id, window, cx| {
                let Some(pick) = built.action(id) else {
                    return;
                };
                let (p, s) = (&mut shell.session.project, &mut shell.session.ui);
                on_surface(s, surface, |s| match pick {
                    Pick::Layout(flag) => {
                        let on = flag(&mut p.extras.score);
                        *on = !*on;
                    }
                    Pick::Key(key) => studio::set_key(p, key),
                    Pick::Length(len) => {
                        // The note chosen when the menu opened, if it is still the one.
                        if let Some(at) = selected.filter(|&at| s.score.selected == Some(at)) {
                            studio::set_length(p, at, len);
                        }
                    }
                });
                shell.acted(window, cx);
            },
            window,
            cx,
        );
    }
}
