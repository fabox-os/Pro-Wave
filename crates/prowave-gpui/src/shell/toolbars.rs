//! The pull-down menus of the toolbars: the egui app's entries, greyed as it greys them, and
//! what each of them does.

use prowave_document::i18n::tr;
use prowave_document::model::{Project, TrackKind};
use prowave_document::undo::UndoCmd;
use prowave_studio::mixer::components::{Hidden, Part};
use prowave_studio::mixer::slot_menus::{self, SettingPick};
use prowave_studio::session::Session;
use prowave_studio::tracks_area::{delete_selected, repeat_selected, set_locators_by_region};
use prowave_studio::tracks_area::{zoom_to_fit, TracksView};
use prowave_studio::{global_tracks, region_edit, to_sampler};
use prowave_ui_kit::MenuEntry;

use super::choices::line;
use super::mixer::FILTERS;

/// The narrowest and widest a bar gets with Zoom In and Zoom Out.
const BAR_W: (f32, f32) = (6.0, 600.0);

/// A pull-down menu of a toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toolbar {
    TracksEdit,
    TracksFunctions,
    TracksView,
    MixerEdit,
    MixerOptions,
    MixerView,
    /// The strip filters, where there is no room for their buttons.
    MixerShow,
    EditorEdit,
    EditorFunctions,
    EditorView,
}

impl Toolbar {
    pub const ALL: [Toolbar; 10] = [
        Toolbar::TracksEdit,
        Toolbar::TracksFunctions,
        Toolbar::TracksView,
        Toolbar::MixerEdit,
        Toolbar::MixerOptions,
        Toolbar::MixerView,
        Toolbar::MixerShow,
        Toolbar::EditorEdit,
        Toolbar::EditorFunctions,
        Toolbar::EditorView,
    ];
}

fn undo(session: &Session) -> [MenuEntry; 2] {
    [
        line("Undo", session.ui.can_undo),
        line("Redo", session.ui.can_redo),
    ]
}

/// The entries of a toolbar menu.
pub(super) fn menu(menu: Toolbar, session: &Session) -> Vec<MenuEntry> {
    let (p, s) = (&session.project, &session.ui);
    let v = &s.tracks;
    let selected = v.selected.is_some();
    let sep = MenuEntry::separator;
    let check = |label, on| line(label, true).checked(on);
    match menu {
        Toolbar::TracksEdit => undo(session)
            .into_iter()
            .chain([
                sep(),
                line("Cut", selected),
                line("Copy", selected),
                line("Paste", region_edit::can_paste(p, &s.region_clip)),
                line("Delete", selected),
                sep(),
                line("Select All", p.tracks.iter().any(|t| !t.regions.is_empty())),
                line("Split Regions at Playhead", region_edit::can_split(p, v)),
                line("Join Regions", region_edit::can_join(p, v)),
                line("Repeat Regions", selected),
            ])
            .collect(),
        Toolbar::TracksFunctions => vec![
            line("Set Locators by Regions", selected),
            sep(),
            line("Quantize", region_edit::can_quantize(p, v)),
            line("Bounce in Place…", false),
            line(
                "Convert to New Sampler Track…",
                to_sampler::can_convert(p, v),
            ),
            line("Move to Playhead", selected),
        ],
        Toolbar::TracksView => vec![
            line("Zoom to Fit", true),
            line("Zoom In", true),
            line("Zoom Out", true),
            sep(),
            check("Catch Playhead", v.catch),
            check("Show Global Tracks", global_tracks::any(s)),
            line("Configure Track Header…", true),
        ],
        Toolbar::MixerEdit => undo(session)
            .into_iter()
            .chain([
                line(
                    "Copy Channel Strip",
                    p.tracks.get(p.selected_track).is_some(),
                ),
                line("Paste Channel Strip", s.mixer.copied.is_some()),
                line(
                    "Select Audio Channel Strips",
                    p.tracks.iter().any(|t| t.kind == TrackKind::Audio),
                ),
            ])
            .collect(),
        Toolbar::MixerOptions => vec![
            line("Create New Auxiliary Channel Strip", true),
            line("Create New Output Channel Strip", false),
            line("Create New VCA", true),
            line("Create Group…", !p.tracks.is_empty()),
        ],
        Toolbar::MixerView => {
            let mut parts: Vec<MenuEntry> = Part::ALL
                .iter()
                .map(|&part| check(part.name(), !s.mixer.hidden.has(part)))
                .collect();
            parts.push(sep());
            parts.push(line("Show All", true));
            vec![
                check("Wide Channel Strips", s.mixer.wide),
                check("Show Signal Flow Channel Strips", s.mixer.signal_flow),
                MenuEntry::submenu(tr("Channel Strip Components").to_string(), parts).enabled(true),
            ]
        }
        Toolbar::MixerShow => FILTERS
            .into_iter()
            .zip(s.mixer.filters)
            .map(|(name, on)| check(name, on))
            .collect(),
        // The notes are not shown yet, so nothing can be done to them from here.
        Toolbar::EditorEdit => undo(session).into_iter().collect(),
        Toolbar::EditorFunctions => vec![line("MIDI Transform…", true)],
        Toolbar::EditorView => vec![
            line("Zoom In", true),
            line("Zoom Out", true),
            sep(),
            line("Zoom to Fit", true),
        ],
    }
}

fn zoom(v: &mut TracksView, by: f32) {
    v.bar_w = (v.bar_w * by).clamp(BAR_W.0, BAR_W.1);
}

/// Does what the entry `label` of `menu` stands for.
pub(super) fn run(menu: Toolbar, label: &str, session: &mut Session) {
    let lanes_w = session.ui.tracks.lanes_w;
    let (p, s) = (&mut session.project, &mut session.ui);
    let track = p.selected_track;
    match (menu, label) {
        (_, "Undo") => s.undo_cmd = Some(UndoCmd::Undo),
        (_, "Redo") => s.undo_cmd = Some(UndoCmd::Redo),
        (_, "Cut") => region_edit::cut_selected(p, &mut s.tracks, &mut s.region_clip),
        (_, "Copy") => {
            region_edit::copy_selected(p, &s.tracks, &mut s.region_clip);
        }
        (_, "Paste") => region_edit::paste_at_playhead(p, &mut s.tracks, &s.region_clip),
        (_, "Delete") => delete_selected(p, &mut s.tracks),
        (_, "Select All") => s.tracks.select_all(p),
        (_, "Split Regions at Playhead") => region_edit::split_at_playhead(p, &mut s.tracks),
        (_, "Join Regions") => region_edit::join_selected(p, &mut s.tracks),
        (_, "Repeat Regions") => repeat_selected(p, &mut s.tracks),
        (_, "Set Locators by Regions") => set_locators_by_region(p, &s.tracks),
        (_, "Quantize") => region_edit::quantize_selected(p, &s.tracks),
        (_, "Convert to New Sampler Track…") => {
            to_sampler::convert(p, &mut s.tracks);
        }
        (_, "Move to Playhead") => region_edit::move_to_playhead(p, &s.tracks),
        (_, "Zoom to Fit") => zoom_to_fit(p, &mut s.tracks, lanes_w),
        (_, "Zoom In") => zoom(&mut s.tracks, 1.25),
        (_, "Zoom Out") => zoom(&mut s.tracks, 0.8),
        (_, "Catch Playhead") => s.tracks.catch = !s.tracks.catch,
        (_, "Show Global Tracks") => global_tracks::toggle(s),
        // These two open windows of their own, which the shell reports.
        (_, "Configure Track Header…") => {
            s.track_dialog = Some(prowave_studio::track_dialogs::TrackDialog::Header);
        }
        (_, "MIDI Transform…") => s.transform.open = true,
        (_, "Copy Channel Strip") => {
            slot_menus::apply_setting(p, &mut s.mixer, track, SettingPick::Copy);
        }
        (_, "Paste Channel Strip") => {
            if let Some(copied) = s.mixer.copied.clone() {
                let mut onto = s.tracks.track_extra.clone();
                onto.push(track);
                slot_menus::paste_strips(p, &copied, &onto);
            }
        }
        (_, "Select Audio Channel Strips") => {
            slot_menus::select_audio_strips(p, &mut s.tracks.track_extra);
        }
        (_, "Create New Auxiliary Channel Strip") => add(p, TrackKind::Aux),
        (_, "Create New VCA") => add(p, TrackKind::Vca),
        (_, "Create Group…") => slot_menus::new_group(p, track),
        (_, "Wide Channel Strips") => s.mixer.wide = !s.mixer.wide,
        (_, "Show Signal Flow Channel Strips") => s.mixer.signal_flow = !s.mixer.signal_flow,
        (Toolbar::MixerShow, name) => {
            if let Some(i) = FILTERS.iter().position(|&f| f == name) {
                s.mixer.filters[i] = !s.mixer.filters[i];
            }
        }
        (_, "Show All") => s.mixer.hidden = Hidden::default(),
        (_, name) => {
            if let Some(&part) = Part::ALL.iter().find(|p| p.name() == name) {
                s.mixer.hidden.toggle(part);
            }
        }
    }
}

fn add(p: &mut Project, kind: TrackKind) {
    p.add_track(kind);
}
