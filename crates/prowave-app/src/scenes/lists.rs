//! The List Editors' tabs, MIDI Transform, MIDI FX, Add SysEx and the Performers pane: their
//! pictures, and the long lists the `frames` example measures.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::midi_fx::{FxSlot, MidiFx};
use prowave_document::model::{Note, Project, TrackKind};
use prowave_document::transform::Preset;
use prowave_studio::editor_pane::Pane;
use prowave_studio::event_list::ListTab;
use prowave_studio::session::Session;
use prowave_studio::Bottom;

use super::session::over;
use super::FaceSong;
use crate::shell::Shell;

/// A name and a heavy song for each list.
pub(super) const HEAVY: [FaceSong; 2] = [
    ("Event list: 5 000 notes in the region", || events(5_000)),
    ("Tempo list: 2 000 changes", || tempo(2_000)),
];

/// The demo song with its first region selected and the lists showing `tab`.
fn listed(tab: ListTab) -> Session {
    let mut s = over(Project::demo());
    s.project.selected_track = 0;
    s.ui.tracks.selected = Some((0, 0));
    s.ui.show_lists = true;
    s.ui.lists.tab = tab;
    s
}

/// The Event list on a region of `count` notes.
fn events(count: usize) -> Session {
    let mut s = listed(ListTab::Events);
    let region = &mut s.project.tracks[0].regions[0];
    region.notes = (0..count)
        .map(|i| Note {
            start: i as f32 * 0.25,
            len: 0.2 + (i % 5) as f32 * 0.1,
            pitch: 40 + (i * 7 % 40) as u8,
            vel: 30 + (i * 11 % 97) as u8,
            ..Note::default()
        })
        .collect();
    region.len_bars = (count as f32 / 16.0).ceil().max(1.0);
    s
}

/// The Tempo list on a song with `count` changes.
fn tempo(count: usize) -> Session {
    let mut s = listed(ListTab::Tempo);
    for i in 0..count {
        let beat = (i + 1) as f64 * 2.0;
        s.project.add_tempo_change(beat, 80.0 + (i * 7 % 90) as f32);
    }
    s
}

fn shell(session: Session, window: &mut Window, cx: &mut App) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    let opened = shell.clone();
    window.defer(cx, move |window, cx| {
        opened.update(cx, |shell, cx| {
            shell.focus(window, cx);
            shell.change(|_| {}, window, cx);
        });
    });
    shell.into()
}

pub(super) fn event_list(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = listed(ListTab::Events);
    s.project.position_beats = s
        .project
        .region_start_beats(&s.project.tracks[0].regions[0])
        + 5.0;
    s.ui.lists.selected = prowave_studio::event_list::shown_events(&s.project, &s.ui)
        .iter()
        .skip(2)
        .take(3)
        .map(|e| e.at)
        .collect();
    shell(s, window, cx)
}

pub(super) fn event_list_heavy(window: &mut Window, cx: &mut App) -> AnyView {
    shell(events(5_000), window, cx)
}

pub(super) fn marker_list(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = listed(ListTab::Markers);
    for (bar, name) in [(0.0, "Intro"), (4.0, "Verse"), (8.0, "Chorus")] {
        let at = s.project.add_marker(s.project.bar_to_beats(bar));
        s.project.markers[at].name = name.to_string();
    }
    s.project.position_beats = s.project.bar_to_beats(4.0);
    shell(s, window, cx)
}

pub(super) fn tempo_list(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = tempo(4);
    s.ui.lists.tempo.selected = Some(2);
    shell(s, window, cx)
}

pub(super) fn signature_list(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = listed(ListTab::Signature);
    s.project.set_signature_from(5, (3, 4));
    s.project.set_signature_from(9, (7, 8));
    shell(s, window, cx)
}

pub(super) fn transform(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = listed(ListTab::Events);
    s.ui.show_lists = false;
    s.ui.transform.open_with(Some(Preset::Humanize));
    shell(s, window, cx)
}

/// Scripter, an Arpeggiator and a Chord Trigger on the selected track.
pub(super) fn midi_fx(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = listed(ListTab::Events);
    s.ui.show_lists = false;
    let all = MidiFx::all_defaults();
    let wanted = |fx: &&MidiFx| {
        matches!(
            fx,
            MidiFx::Scripter { .. } | MidiFx::Arpeggiator { .. } | MidiFx::Scale { .. }
        )
    };
    s.project.tracks[0].midi_fx = all
        .iter()
        .filter(wanted)
        .map(|fx| FxSlot {
            fx: fx.clone(),
            on: true,
        })
        .collect();
    s.ui.show_midi_fx = true;
    shell(s, window, cx)
}

pub(super) fn sysex(window: &mut Window, cx: &mut App) -> AnyView {
    let mut s = listed(ListTab::Events);
    s.ui.sysex_entry = Some("F0 7E 7F 09 01".into());
    shell(s, window, cx)
}

pub(super) fn performers(window: &mut Window, cx: &mut App) -> AnyView {
    let mut p = Project::demo();
    let d = p.add_track(TrackKind::Drummer);
    let _ = p.add_generated_region(d, true, 1.0);
    let _ = p.add_generated_region(d, true, 9.0);
    let sing = p.add_track(TrackKind::Aria);
    if let Some(r) = p.add_generated_region(sing, false, 1.0) {
        p.tracks[sing].regions[r].generated = None;
        p.tracks[sing].regions[r].aria = Some(Default::default());
    }
    let mut s = over(p);
    s.ui.bottom = Bottom::Pane(Pane::Performers);
    shell(s, window, cx)
}
