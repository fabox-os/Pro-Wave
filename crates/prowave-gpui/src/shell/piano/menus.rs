//! The bar's Edit, Functions and View menus and the pop-ups of the grid, the lane and the
//! scale: the egui app's entries, and what each of them does.

use gpui::{Context, Pixels, Point, Window};
use prowave_document::i18n::tr;
use prowave_document::note_edit::GRIDS;
use prowave_document::transform::Preset;
use prowave_document::undo::UndoCmd;
use prowave_studio::native_popup::Item;
use prowave_studio::note_select::{on_offer, NoteCommand, EDIT_MENU, SELECT_MENU};
use prowave_studio::piano_color::NoteColor;
use prowave_studio::piano_extras::{self, REPEAT_RATES};
use prowave_studio::piano_lane::{self, LaneParam};
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::piano_roll::edit::{self, NoteActions};
use prowave_studio::session::Session;
use prowave_ui_kit::{Anchoring, MenuSpec, Target};

use super::super::choices::{self, Choice, Menu};
use super::{on_surface, shown, view_of, Surface};
use crate::shell::Shell;

/// A menu of the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum PianoMenu {
    Edit,
    Functions,
    View,
    /// The Time Quantize grid and the groove templates.
    Grid,
    /// What the lane under the notes shows.
    Lane,
}

/// What picking in one of them does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::shell) enum Pick {
    Undo,
    Redo,
    Note(NoteCommand),
    Quantize,
    ScaleQuantize,
    Transform(Option<Preset>),
    Repeat(f32),
    Articulation(u8),
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Color(NoteColor),
    Handles,
    ShowFx,
    Grid(usize),
    Groove(usize),
    MakeGroove,
    Lane(LaneParam),
}

/// The key command shown beside an entry.
fn key_of(pick: &Pick) -> Option<&'static str> {
    Some(match pick {
        Pick::Undo => "Undo",
        Pick::Redo => "Redo",
        Pick::Quantize => "piano.quantize",
        Pick::Note(NoteCommand::Delete) => "piano.delete",
        Pick::Note(NoteCommand::SelectAll) => "piano.select_all",
        _ => return None,
    })
}

fn item(text: &str, on: bool, pick: Pick) -> Item<Pick> {
    Item::action(tr(text), pick).enabled(on)
}

/// The entries of `menu` for the editor of `surface`.
fn entries(menu: PianoMenu, surface: Surface, session: &Session) -> Vec<Item<Pick>> {
    let (p, s) = (&session.project, &session.ui);
    let v = view_of(s, surface);
    let chosen = &s.piano.selected;
    let has = !chosen.is_empty();
    let at = match shown(p, s, surface) {
        Shown::Notes(t, r) => Some((t, r)),
        _ => None,
    };
    match menu {
        PianoMenu::Edit => {
            let mut items = vec![
                item("Undo", s.can_undo, Pick::Undo),
                item("Redo", s.can_redo, Pick::Redo),
                Item::Separator,
            ];
            let paste = !s.piano.clipboard.is_empty();
            items.extend(EDIT_MENU.iter().map(|&(label, command, _)| {
                item(label, on_offer(command, has, paste), Pick::Note(command))
            }));
            let select = SELECT_MENU
                .iter()
                .map(|&(label, command, needs)| item(label, has || !needs, Pick::Note(command)))
                .collect();
            items.push(Item::sub(tr("Select"), select));
            items.push(Item::Separator);
            items.push(item("Quantize", true, Pick::Quantize));
            items
        }
        PianoMenu::Functions => {
            let mut items = vec![
                item(
                    "Scale Quantize",
                    v.scale_root.is_some(),
                    Pick::ScaleQuantize,
                ),
                Item::Separator,
            ];
            for (label, preset) in [
                ("MIDI Transform…", None),
                ("Transpose…", Some(Preset::Transpose)),
                ("Legato", Some(Preset::Legato)),
                ("Humanize…", Some(Preset::Humanize)),
                ("Fixed Velocity…", Some(Preset::FixedVelocity)),
                ("Velocity Limiter…", Some(Preset::VelocityLimiter)),
            ] {
                items.push(item(label, true, Pick::Transform(preset)));
            }
            let repeats = REPEAT_RATES
                .iter()
                .map(|&(label, rate)| item(label, true, Pick::Repeat(rate)))
                .collect();
            items.push(Item::sub(tr("Note Repeat"), repeats).enabled(has));
            if let Some((t, r)) = at {
                let track = &p.tracks[t];
                let notes = &track.regions[r].notes;
                let now = piano_extras::common_articulation(notes, chosen);
                let ids = (0..=piano_extras::most_articulation(track))
                    .map(|id| {
                        let text = piano_extras::articulation_label(track, id);
                        Item::checked(text, now == Some(id), Pick::Articulation(id))
                    })
                    .collect();
                items.push(Item::sub(tr("Articulation"), ids).enabled(has));
            }
            items
        }
        PianoMenu::View => {
            let colors = NoteColor::ALL
                .iter()
                .map(|&mode| {
                    let on = v.extras.color == mode;
                    Item::checked(tr(mode.label()), on, Pick::Color(mode))
                })
                .collect();
            vec![
                item("Zoom In", true, Pick::ZoomIn),
                item("Zoom Out", true, Pick::ZoomOut),
                Item::Separator,
                item("Zoom to Fit", true, Pick::ZoomFit),
                Item::Separator,
                Item::sub(tr("Note Colors"), colors),
                Item::checked(tr("Time Handles"), v.extras.show_handles, Pick::Handles),
                Item::checked(tr("Show MIDI FX Changes"), v.extras.show_fx, Pick::ShowFx),
            ]
        }
        PianoMenu::Grid => {
            let q = &v.quantize;
            let mut items: Vec<_> = GRIDS
                .iter()
                .enumerate()
                .map(|(i, (label, _))| {
                    let on = q.groove.is_none() && q.grid == i;
                    Item::checked(tr(label), on, Pick::Grid(i))
                })
                .collect();
            items.push(Item::Separator);
            for (i, groove) in p.groove_templates.iter().enumerate() {
                let on = q.groove == Some(i);
                items.push(Item::checked(groove.name.clone(), on, Pick::Groove(i)));
            }
            items.push(item("Make Groove Template", at.is_some(), Pick::MakeGroove));
            items
        }
        PianoMenu::Lane => {
            let used = at.map_or([false; 256], |(t, r)| {
                piano_lane::used(&p.tracks[t].regions[r].controls)
            });
            let line = |param: LaneParam| {
                let has = matches!(param, LaneParam::Control(n) if used[usize::from(n)]);
                let name = piano_lane::name(param);
                let text = if has { format!("• {name}") } else { name };
                Item::checked(text, v.lane.param == param, Pick::Lane(param))
            };
            let mut items = vec![line(LaneParam::Velocity), Item::Separator];
            items.extend(
                piano_lane::NAMED
                    .iter()
                    .map(|&n| line(LaneParam::Control(n))),
            );
            items.push(Item::Separator);
            let all = (0..piano_lane::CONTROLLERS)
                .map(|n| line(LaneParam::Control(n)))
                .collect();
            items.push(Item::sub(tr("All Controllers"), all));
            items
        }
    }
}

impl Shell {
    /// Opens a menu of the editor of `surface` against its button.
    pub(super) fn open_piano_menu(
        &mut self,
        surface: Surface,
        menu: PianoMenu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = entries(menu, surface, &self.session);
        let checked = items
            .iter()
            .position(|i| matches!(i, Item::Action { checked: true, .. }));
        let anchoring = match menu {
            PianoMenu::Grid | PianoMenu::Lane => Anchoring::Over(target, checked.unwrap_or(0)),
            _ => Anchoring::Below(target),
        };
        self.show_piano(surface, items, anchoring, window, cx);
    }

    /// The lane's menu where the pointer is.
    pub(super) fn open_lane_menu_at(
        &mut self,
        surface: Surface,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = entries(PianoMenu::Lane, surface, &self.session);
        self.show_piano(surface, items, Anchoring::At(at), window, cx);
    }

    fn show_piano(
        &mut self,
        surface: Surface,
        items: Vec<Item<Pick>>,
        anchoring: Anchoring,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu: Menu<Pick> = choices::studio_menu_keyed(items, key_of);
        let spec = MenuSpec::new(menu.entries.clone(), anchoring);
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(pick) = menu.action(id) {
                    shell.piano_pick(surface, pick, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// A pop-up of the inspector for the editor of `surface`.
    pub(super) fn open_surface_choice(
        &mut self,
        surface: Surface,
        choice: Choice,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = &mut self.session;
        let (menu, chosen) = swapped(session, surface, |session| {
            (choices::pop_up(choice, session), choice.index(session))
        });
        let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
        self.show(
            spec,
            move |shell, id, window, cx| {
                if let Some(set) = menu.action(id) {
                    swapped(&mut shell.session, surface, |session| {
                        choices::set(choice, session, set);
                    });
                    shell.acted(window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// Does what `pick` stands for in the editor of `surface`, as one undo step.
    pub(in crate::shell) fn piano_pick(
        &mut self,
        surface: Surface,
        pick: Pick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let at = match shown(p, s, surface) {
            Shown::Notes(t, r) => Some((t, r)),
            _ => None,
        };
        let region = at.map(|at| content::Region::new(p, at));
        on_surface(s, surface, |s| {
            let mut act = NoteActions::default();
            match pick {
                Pick::Undo => s.undo_cmd = Some(UndoCmd::Undo),
                Pick::Redo => s.undo_cmd = Some(UndoCmd::Redo),
                Pick::Note(command) => act.command = Some(command),
                Pick::Quantize => act.quantize = true,
                Pick::ScaleQuantize => act.scale = true,
                Pick::MakeGroove => act.make_groove = true,
                Pick::Repeat(rate) => act.repeat = Some(rate),
                Pick::Articulation(id) => act.articulation = Some(id),
                // The window is not here yet: the status line says so.
                Pick::Transform(preset) => s.transform.open_with(preset),
                Pick::ZoomIn => s.piano.zoom_in(),
                Pick::ZoomOut => s.piano.zoom_out(),
                Pick::ZoomFit => s.piano.fit_next(),
                Pick::Color(mode) => s.piano.extras.color = mode,
                Pick::Handles => s.piano.extras.show_handles ^= true,
                Pick::ShowFx => s.piano.extras.show_fx ^= true,
                Pick::Grid(i) => (s.piano.quantize.grid, s.piano.quantize.groove) = (i, None),
                Pick::Groove(i) => s.piano.quantize.groove = Some(i),
                Pick::Lane(param) => s.piano.lane.param = param,
            }
            if let (Some(at), Some(region)) = (at, &region) {
                if act != NoteActions::default() {
                    edit::apply(p, s, at, act, (region.position, region.len_beats));
                    edit::commit(p, &mut s.piano, false);
                }
            }
        });
        if let Pick::Note(command) = pick {
            // Copy and Cut put something on the system clipboard, so that a Paste is heard.
            if matches!(command, NoteCommand::Copy | NoteCommand::Cut) {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string("Pro Wave".into()));
            }
        }
        self.acted(window, cx);
    }
}

/// `run` with the floating window's view standing in for the docked one's.
fn swapped<R>(session: &mut Session, surface: Surface, run: impl FnOnce(&mut Session) -> R) -> R {
    if surface == Surface::Window {
        prowave_studio::piano_roll::swap_views(&mut session.ui);
    }
    let out = run(session);
    if surface == Surface::Window {
        prowave_studio::piano_roll::swap_views(&mut session.ui);
    }
    out
}
