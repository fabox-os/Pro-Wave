//! What the menus, the inspector and the editor's keys do to the notes.
use crate::groove_quantize;
use crate::i18n::{tr, trf};
use crate::model::{Note, Project};
use crate::note_edit::{self, MODES};
use crate::note_select::{self, NoteCommand};
use crate::piano_ops;
use crate::ViewState;

/// What the menus and the inspector ask of the notes, done together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteActions {
    /// An Edit menu command.
    pub command: Option<NoteCommand>,
    pub quantize: bool,
    pub make_groove: bool,
    /// Scale Quantize.
    pub scale: bool,
    /// Note Repeat at this rate, in beats.
    pub repeat: Option<f32>,
    /// Give the selected notes this Articulation ID.
    pub articulation: Option<u8>,
}

/// The selected notes, or every note when none is selected.
fn targets(selected: &[usize], len: usize) -> Vec<usize> {
    if selected.is_empty() {
        (0..len).collect()
    } else {
        selected.to_vec()
    }
}

/// Does `act` to region `ri` of track `ti`, `len_beats` long. `position` is the playhead in
/// beats from the region's start, where Paste puts its notes.
pub fn apply(
    p: &mut Project,
    s: &mut ViewState,
    (ti, ri): (usize, usize),
    act: NoteActions,
    (position, len_beats): (f64, f32),
) {
    if act.make_groove {
        s.status = Some(match groove_quantize::make_from_region(p, ti, ri) {
            Some(name) => trf("Groove template saved: {}", &[&name]),
            None => tr("no hits found to quantize").into(),
        });
    }
    let v = &mut s.piano;
    let notes = &mut p.tracks[ti].regions[ri].notes;
    let targets = targets(&v.selected, notes.len());
    if act.quantize {
        v.quantize.apply(notes, &targets, &p.groove_templates);
        piano_ops::flam(notes, &targets, v.extras.flam_beats());
        v.dirty = true;
    }
    if act.scale {
        if let Some(root) = v.scale_root {
            note_edit::scale_quantize(notes, &targets, root, MODES[v.scale_mode].1);
            v.dirty = true;
        }
    }
    if let Some(rate) = act.repeat {
        v.selected = piano_ops::note_repeat(notes, &v.selected, rate);
        v.dirty = true;
    }
    if let Some(art) = act.articulation {
        for &i in &v.selected {
            if let Some(n) = notes.get_mut(i) {
                n.art = art;
                v.dirty = true;
            }
        }
    }
    if let Some(command) = act.command {
        let target = note_select::Target {
            notes,
            selected: &mut v.selected,
            clipboard: &mut v.clipboard,
            paste_at: (position.clamp(0.0, f64::from(len_beats))) as f32,
            color: v.extras.color,
        };
        v.dirty |= note_select::run(command, target);
    }
}

/// The velocity the inspector shows: the selection's average, or the one of new notes.
pub fn shown_velocity(selected: &[usize], new_velocity: u8, notes: &[Note]) -> f32 {
    if selected.is_empty() {
        return f32::from(new_velocity);
    }
    let sum: f32 = selected
        .iter()
        .filter_map(|&i| notes.get(i))
        .map(|n| f32::from(n.vel))
        .sum();
    sum / selected.len() as f32
}

/// The inspector's Velocity slider set to `new`: with a selection, every note moves by the
/// change of the average.
pub fn set_velocity(v: &mut super::PianoView, notes: &mut [Note], new: u8) {
    if v.selected.is_empty() {
        v.new_velocity = new;
        return;
    }
    let shown = shown_velocity(&v.selected, v.new_velocity, notes);
    let by = i32::from(new) - shown.round() as i32;
    for &i in &v.selected {
        if let Some(n) = notes.get_mut(i) {
            n.vel = (i32::from(n.vel) + by).clamp(1, 127) as u8;
        }
    }
    v.dirty = true;
}

/// Moves the selected notes `pitches` up and `beats` later.
pub fn nudge(v: &mut super::PianoView, notes: &mut [Note], pitches: i32, beats: f32) {
    if (pitches == 0 && beats == 0.0) || v.selected.is_empty() {
        return;
    }
    for &i in &v.selected {
        if let Some(n) = notes.get_mut(i) {
            n.pitch = (i32::from(n.pitch) + pitches).clamp(0, 127) as u8;
            n.start = (n.start + beats).max(0.0);
        }
    }
    v.dirty = true;
}

/// Rebuilds the engine's song once per gesture, not on every step of a drag: nothing is done
/// while a button is `down`.
pub fn commit(p: &mut Project, v: &mut super::PianoView, down: bool) {
    if v.dirty && !down {
        v.dirty = false;
        p.song_rev += 1;
    }
}
