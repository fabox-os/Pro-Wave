//! The right-click menus of the global tracks' lanes, and what their entries do.

use gpui::{Context, Pixels, Point, Window};
use prowave_document::chords;
use prowave_document::i18n::tr;
use prowave_document::model::{Project, MARKER_COLORS};
use prowave_studio::arrangement_track as arrangement;
use prowave_studio::native_popup::Item;
use prowave_studio::tempo_track as tempo;
use prowave_studio::{chord_track, marker_track};

use super::pointer::Hit;
use super::Lane;
use crate::shell::canvas::colour;
use crate::shell::{choices, Shell};

/// What the menus of the lanes do.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Section(arrangement::Action),
    Marker(marker_track::Action),
    Chord(chord_track::Action),
    EditSignature(u32),
    DeleteSignature(u32),
    Ramp(usize, bool),
    DeleteTempo(usize),
}

fn menu_items(p: &Project, lane: Lane, hit: Hit) -> Vec<Item<Act>> {
    use arrangement::Action as Section;
    use chord_track::Action as Chord;
    use marker_track::Action as Marker;
    let write = chords::can_write_region(p, p.selected_track);
    let make = Item::Action {
        text: tr("Create MIDI Region from Chords").to_string(),
        enabled: write,
        checked: false,
        action: Act::Chord(Chord::MakeRegion),
    };
    match (lane, hit) {
        (_, Hit::Section(i, _)) => {
            let Some(section) = p.arrangement.get(i) else {
                return Vec::new();
            };
            let act = |a| Act::Section(a);
            let mut items = vec![
                Item::action(tr("Rename Section…"), act(Section::Rename(i))),
                Item::Separator,
            ];
            items.extend(arrangement::names().map(|name| Item::Action {
                text: name.to_string(),
                enabled: true,
                checked: section.name == name,
                action: act(Section::Name(i, name)),
            }));
            items.push(Item::Separator);
            items.push(colours(section.color, |c| act(Section::Color(i, c))));
            items.extend([
                Item::Separator,
                Item::action(tr("Duplicate Section"), act(Section::Duplicate(i))),
                Item::Action {
                    text: tr("Clear Section").to_string(),
                    enabled: prowave_document::arrangement::has_regions(p, i),
                    checked: false,
                    action: act(Section::Clear(i)),
                },
                Item::action(tr("Delete Section"), act(Section::Delete(i))),
            ]);
            items
        }
        (_, Hit::Marker(i)) => {
            let Some(marker) = p.markers.get(i) else {
                return Vec::new();
            };
            vec![
                Item::action(tr("Rename Marker"), Act::Marker(Marker::Rename(i))),
                colours(marker.color, |c| Act::Marker(Marker::Color(i, c))),
                Item::Separator,
                Item::action(tr("Delete Marker"), Act::Marker(Marker::Delete(i))),
            ]
        }
        (_, Hit::Chord(i, _)) => vec![
            Item::action(tr("Edit Chord…"), Act::Chord(Chord::Edit(i))),
            Item::action(tr("Delete Chord"), Act::Chord(Chord::Delete(i))),
            Item::Separator,
            make,
        ],
        (Lane::Chord, Hit::Empty) => vec![
            make,
            Item::Action {
                text: tr("Delete All Chords").to_string(),
                enabled: !p.chords.is_empty(),
                checked: false,
                action: Act::Chord(Chord::Clear),
            },
        ],
        (_, Hit::Signature(bar)) => {
            let mut items = vec![Item::action(tr("Edit Signature…"), Act::EditSignature(bar))];
            if bar > 1 {
                items.push(Item::Separator);
                items.push(Item::action(
                    tr("Delete Signature Change"),
                    Act::DeleteSignature(bar),
                ));
            }
            items
        }
        (_, Hit::Tempo(i)) => {
            let points = p.tempo_points();
            let mut items = Vec::new();
            if let Some(point) = points.get(i).filter(|_| i + 1 < points.len()) {
                let text = if point.ramp {
                    tr("Hold Tempo Until Next Change")
                } else {
                    tr("Ramp to Next Tempo Change")
                };
                items.push(Item::action(text, Act::Ramp(i, !point.ramp)));
            }
            if i > 0 {
                items.push(Item::action(
                    tr("Delete Tempo Change"),
                    Act::DeleteTempo(i - 1),
                ));
            }
            items
        }
        _ => Vec::new(),
    }
}

/// The names of the marker colours, in their order.
const COLOURS: [&str; 8] = [
    "Blue", "Green", "Yellow", "Orange", "Red", "Pink", "Purple", "Teal",
];

fn colours<A>(
    now: prowave_document::rgb::Rgb,
    act: impl Fn(prowave_document::rgb::Rgb) -> A,
) -> Item<A> {
    let items = MARKER_COLORS
        .iter()
        .zip(COLOURS)
        .map(|(&c, name)| Item::Action {
            text: tr(name).to_string(),
            enabled: true,
            checked: c == now,
            action: act(c),
        })
        .collect();
    Item::Sub {
        text: tr("Color").to_string(),
        enabled: true,
        items,
    }
}

fn run(shell: &mut Shell, act: Act) {
    let (p, s) = (&mut shell.session.project, &mut shell.session.ui);
    match act {
        Act::Section(action) => s.arrangement.run(p, &mut s.tracks, action),
        Act::Marker(marker_track::Action::Rename(i)) => {
            if let Some(m) = p.markers.get(i) {
                s.tracks.global.marker_rename = Some((i, m.name.clone()));
            }
        }
        Act::Marker(action) => marker_track::run(p, action),
        Act::Chord(action) => s.chords.run(p, &mut s.tracks, action),
        Act::EditSignature(bar) => s.tracks.global.signature_edit = Some(bar),
        Act::DeleteSignature(bar) => {
            p.remove_signature_at(bar);
        }
        Act::Ramp(i, ramp) => p.set_tempo_ramp(i, ramp),
        Act::DeleteTempo(i) => tempo::delete(p, i),
    }
}

impl Shell {
    pub(super) fn open_global_menu(
        &mut self,
        lane: Lane,
        hit: Hit,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut menu = choices::studio_menu(menu_items(&self.session.project, lane, hit));
        if menu.entries.is_empty() {
            return;
        }
        choices::swatches(&mut menu, |act| match act {
            Act::Section(arrangement::Action::Color(_, c))
            | Act::Marker(marker_track::Action::Color(_, c)) => Some(colour(*c)),
            _ => None,
        });
        self.show_at(menu, at, |shell, act, _, _| run(shell, act), window, cx);
    }
}
