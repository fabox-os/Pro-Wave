//! Commands that open and close editors and lists, and that zoom and scroll the Tracks area.
use super::common::selection;
use super::common::span;
use super::naming::ask;
use super::naming::What;
use super::Reg;
use crate::editor_pane;
use crate::editor_pane::Pane;
use crate::event_list::ListTab;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
pub use crate::model::TrackKind;
pub use crate::Bottom;
use crate::ViewState;

const PLAIN: Modifiers = Modifiers::NONE;
const ALT: Modifiers = Modifiers::ALT;
const CMD: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const ALT_CMD: Modifiers = Modifiers { alt: true, ..CMD };
const ALT_SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..ALT_CMD
};
const CTRL_ALT_SHIFT: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ..Modifiers::CTRL
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Windows", Scope::Global);
    windows(&mut reg);
    let mut reg = Reg::new(out, "Zoom", Scope::Global);
    zoom(&mut reg);
    let mut reg = Reg::new(out, "Global Tracks", Scope::Global);
    global_tracks(&mut reg);
}

fn global_tracks(reg: &mut Reg) {
    reg.cmd(
        "global.signature_change",
        "Create Time Signature Change",
        |p, s| {
            let bar = p.beats_to_bar(p.position_beats).floor() as u32 + 1;
            let (num, den) = p.signature_of_bar(bar - 1);
            ask(s, What::Signature(bar), format!("{num}/{den}"));
        },
    )
    .mac_key(CTRL_ALT_SHIFT, Key::T);
    reg.cmd("global.chord_up", "Transpose Chords +1 Semitone", |p, s| {
        transpose_chord(p, s, 1);
    })
    .key(ALT_SHIFT_CMD, Key::ArrowUp);
    reg.cmd(
        "global.chord_down",
        "Transpose Chords -1 Semitone",
        |p, s| {
            transpose_chord(p, s, 11);
        },
    )
    .key(ALT_SHIFT_CMD, Key::ArrowDown);
}

/// Moves the chord selected on the Chord track, or else every chord, `by` semitones up.
fn transpose_chord(p: &mut Project, s: &ViewState, by: u8) {
    let selected = s.chords.selected.filter(|&i| i < p.chords.len());
    let up = |note: u8| (note % 12 + by) % 12;
    for (i, chord) in p.chords.iter_mut().enumerate() {
        if selected.is_none_or(|x| x == i) {
            chord.root = up(chord.root);
            chord.bass = chord.bass.map(up);
        }
    }
    p.song_rev += 1;
}

fn windows(reg: &mut Reg) {
    reg.cmd("window.event_list", "Open Event List", |_, s| {
        list(s, ListTab::Events);
    })
    .key(CMD, Key::Num7);
    reg.cmd("window.tempo_list", "Open Tempo List", |_, s| {
        list(s, ListTab::Tempo);
    })
    .key(ALT_SHIFT, Key::T);
    reg.cmd("window.signature_list", "Open Signature List", |_, s| {
        list(s, ListTab::Signature);
    });
    reg.cmd("window.transform", "Open Transform", |_, s| {
        s.transform.open = true;
    })
    .key(CMD, Key::Num9);
    reg.cmd("window.editor", "Show/Hide Editor", editor)
        .key(PLAIN, Key::E);
    reg.cmd(
        "window.audio_editor",
        "Show/Hide Audio File Editor",
        |_, s| {
            editor_pane::toggle(s, Pane::AudioEditor);
        },
    )
    .key(PLAIN, Key::W);
    reg.cmd(
        "window.step_input",
        "Show/Hide Step Input Keyboard",
        |_, s| {
            let open = &mut s.key_commands.memory.step_input.open;
            *open = !*open;
        },
    )
    .key(ALT_CMD, Key::K);
    reg.cmd("window.browser", "Show/Hide Browser", |_, s| {
        s.browser.open = match s.browser.open {
            Some(_) => None,
            None => Some(crate::file_browser::Tab::Files),
        };
    });
    reg.cmd("window.close_all", "Close All Floating Windows", |_, s| {
        s.editors.score = false;
        s.editors.steps = false;
        s.editors.audio = false;
        s.mixer_window.open = false;
        s.transform.open = false;
        s.show_groups = false;
        s.show_colors = false;
        s.key_commands.memory.step_input.open = false;
    });
    reg.cmd("window.hide_bottom", "Close the Editor Area", |_, s| {
        s.bottom = Bottom::Mixer;
        s.show_mixer = false;
    });
    reg.cmd(
        "window.marker_track_only",
        "Show/Hide Marker Track Only",
        |_, s| {
            marker_only(s);
        },
    )
    .key(PLAIN, Key::Quote);
}

fn zoom(reg: &mut Reg) {
    reg.cmd("zoom.selection", "Zoom to Fit Selection", zoom_selection);
    reg.numbered(
        "zoom.save_",
        "Save as Zoom {}",
        1..=3,
        |n| n.to_string(),
        |_, s, n| {
            let at = (s.tracks.bar_w, s.tracks.row_h);
            s.key_commands.memory.zooms[usize::from(n) - 1] = Some(at);
        },
    );
    reg.numbered(
        "zoom.recall_",
        "Recall Zoom {}",
        1..=3,
        |n| n.to_string(),
        |_, s, n| {
            if let Some((bar_w, row_h)) = s.key_commands.memory.zooms[usize::from(n) - 1] {
                (s.tracks.bar_w, s.tracks.row_h) = (bar_w, row_h);
            }
        },
    );
    reg.cmd("zoom.reset", "Zoom Reset", |_, s| {
        let fresh = crate::tracks_area::TracksView::default();
        (s.tracks.bar_w, s.tracks.row_h) = (fresh.bar_w, fresh.row_h);
    });
    reg.cmd("zoom.scroll_start", "Scroll to Beginning", |_, s| {
        s.tracks.scroll_x = 0.0;
    });
    reg.cmd("zoom.scroll_playhead", "Scroll to Playhead", |p, s| {
        let bar = p.beats_to_bar(p.position_beats) as f32;
        s.tracks.scroll_x = ((bar - 1.0) * s.tracks.bar_w - s.tracks.lanes_w / 2.0).max(0.0);
    });
    reg.cmd("zoom.catch", "Catch Playhead On/Off", |_, s| {
        s.tracks.catch = !s.tracks.catch;
    });
    reg.cmd("zoom.waveform", "Toggle Waveform Zoom", |_, s| {
        s.tracks.tools.wave_zoom = !s.tracks.tools.wave_zoom;
    });
}

fn list(s: &mut ViewState, tab: ListTab) {
    s.show_lists = true;
    s.lists.tab = tab;
}

/// Opens the editor of the selected track's kind, or closes the one that is open.
fn editor(p: &mut Project, s: &mut ViewState) {
    let audio = p
        .tracks
        .get(p.selected_track)
        .is_some_and(|t| t.kind == TrackKind::Audio);
    let wanted = if audio {
        Bottom::Pane(Pane::AudioEditor)
    } else {
        Bottom::PianoRoll
    };
    s.bottom = if s.bottom == wanted {
        Bottom::Mixer
    } else {
        wanted
    };
}

/// Shows only the marker track of the global tracks, or hides it again.
fn marker_only(s: &mut ViewState) {
    const MARKER: crate::global_tracks::Shown = [false, true, false, false, false, false];
    let now = crate::global_tracks::shown(s);
    let next = if now == MARKER { [false; 6] } else { MARKER };
    crate::global_tracks::set_shown(s, next);
}

fn zoom_selection(p: &mut Project, s: &mut ViewState) {
    let spans: Vec<(f64, f64)> = selection(p, s).into_iter().map(|at| span(p, at)).collect();
    let start = spans.iter().fold(f64::INFINITY, |a, x| a.min(x.0));
    let end = spans.iter().fold(0.0f64, |a, x| a.max(x.1));
    if !start.is_finite() || end <= start {
        return;
    }
    let (from, to) = (p.beats_to_bar(start) as f32, p.beats_to_bar(end) as f32);
    let width = s.tracks.lanes_w.max(400.0);
    let fresh = crate::tracks_area::TracksView::default();
    let bar_w = width / (to - from).max(1.0 / 16.0);
    s.tracks.bar_w = bar_w.clamp(fresh.bar_w / 16.0, fresh.bar_w * 32.0);
    s.tracks.scroll_x = from * s.tracks.bar_w;
}
