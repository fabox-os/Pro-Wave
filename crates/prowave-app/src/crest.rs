//! Crest, the note editor for audio (View > Show Flex Editor): the notes Flex Pitch hears in the
//! selected audio region, drawn as bars on a pitch grid (time across, pitch up). Drag a note up
//! or down to move its pitch by whole semitones; double-click a note to put it on the nearest
//! note of the project's key; right-click it to take its change away.
//!
//! The changes are the region's Flex Pitch moves (`FlexEdit::pitch`, saved with the project). The
//! sound is made from them in the background like every Flex edit (see `flex_edit.rs`), so
//! playback plays the made file and nothing new runs on the audio thread; while a note is being
//! dragged the sound is made once it is let go, not for every position on the way there.
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::UiState;
use egui::{pos2, vec2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use prowave_engine::{DetectedNote, FlexMode, PitchShift};
use std::path::PathBuf;

/// The height of one semitone on the grid, in points.
const ROW_H: f32 = 14.0;
/// The width of the grid, in points.
const WIDTH: f32 = 720.0;
/// Two times this close (seconds) are the same moment.
const SAME: f64 = 1e-6;
/// Semitones shown above and below the notes.
const MARGIN: i32 = 3;

/// The notes found for one region.
struct Heard {
    track: usize,
    region: usize,
    /// The recording they were found in, to check it is still the same region.
    path: PathBuf,
    notes: Vec<DetectedNote>,
}

/// The note editor's state.
#[derive(Default)]
pub struct CrestState {
    pub open: bool,
    heard: Option<Heard>,
    /// A note is being dragged.
    dragging: bool,
}

impl CrestState {
    /// The notes of region `r` of track `t` were found.
    pub fn set_notes(&mut self, t: usize, r: usize, path: PathBuf, notes: Vec<DetectedNote>) {
        self.heard = Some(Heard {
            track: t,
            region: r,
            path,
            notes,
        });
    }
}

/// The region the editor works on: the selected region, when it is audio.
fn target(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    let (t, r) = s.tracks.selected?;
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()?;
    Some((t, r))
}

/// View > Show Flex Editor: opens or closes the window; opening finds the notes of the selected
/// audio region.
pub fn toggle(p: &Project, s: &mut UiState) {
    if s.crest.open {
        s.crest.open = false;
        return;
    }
    s.crest.open = true;
    if let Some((t, r)) = target(p, s) {
        crate::flex_edit::start(p, s, t, r, crate::flex_edit::Command::FindNotes);
    }
}

/// Whether the menu entry can be chosen: an audio region is selected.
pub fn can_open(p: &Project, s: &UiState) -> bool {
    s.crest.open || target(p, s).is_some()
}

/// The semitones the changes in `pitch` move `note` by (none: 0).
fn shift_of(pitch: &[PitchShift], note: &DetectedNote) -> f32 {
    pitch
        .iter()
        .find(|x| (x.start - note.start).abs() < SAME && (x.end - note.end).abs() < SAME)
        .map_or(0.0, |x| x.semitones)
}

/// Sets the change of `note` to `semitones`: a change that is none is taken away.
fn set_shift(pitch: &mut Vec<PitchShift>, note: &DetectedNote, semitones: f32) {
    pitch.retain(|x| !((x.start - note.start).abs() < SAME && (x.end - note.end).abs() < SAME));
    if semitones.abs() > 0.01 {
        pitch.push(PitchShift {
            start: note.start,
            end: note.end,
            semitones,
        });
        pitch.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
}

/// The pitch of `note` with the change in `pitch`.
fn pitch_now(pitch: &[PitchShift], note: &DetectedNote) -> f32 {
    note.pitch + shift_of(pitch, note)
}

/// Puts the change of `note` of region `(t, r)` at `semitones`, making the region's Flex edit
/// first when it has none. Returns whether anything changed.
fn apply(p: &mut Project, (t, r): (usize, usize), note: &DetectedNote, semitones: f32) -> bool {
    let mode = p
        .tracks
        .get(t)
        .and_then(|x| x.regions.get(r))
        .and_then(|x| x.audio.as_ref())
        .and_then(|a| a.flex.as_ref())
        .map_or(FlexMode::Monophonic, |f| f.mode);
    crate::flex_edit::set_mode(p, t, r, mode);
    let Some(f) = p
        .tracks
        .get_mut(t)
        .and_then(|x| x.regions.get_mut(r))
        .and_then(|x| x.audio.as_mut())
        .and_then(|a| a.flex.as_mut())
    else {
        return false;
    };
    let before = shift_of(&f.pitch, note);
    if (before - semitones).abs() < 1e-4 {
        return false;
    }
    set_shift(&mut f.pitch, note, semitones);
    true
}

/// The name of MIDI note `m` (60 is C3, as in the Piano Roll).
fn note_name(m: i32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[m.rem_euclid(12) as usize],
        m.div_euclid(12) - 2
    )
}

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.crest.open {
        return;
    }
    let tgt = target(p, s);
    let mut open = true;
    egui::Window::new("Crest")
        .id(egui::Id::unique("crest_window"))
        .open(&mut open)
        .default_width(WIDTH + 40.0)
        .show(ctx, |ui| {
            let Some(tgt) = tgt else {
                ui.label(tr("Flex: this region has no recorded audio"));
                return;
            };
            let heard = s
                .crest
                .heard
                .as_ref()
                .filter(|h| (h.track, h.region) == tgt)
                .filter(|h| {
                    p.tracks[tgt.0].regions[tgt.1]
                        .audio
                        .as_ref()
                        .is_some_and(|a| {
                            a.flex.as_ref().map_or(&a.file.path, |f| &f.original.path) == &h.path
                        })
                });
            let Some(heard) = heard else {
                ui.label(tr("Flex: analysing…"));
                if s.flex.busy() {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
                return;
            };
            let notes = heard.notes.clone();
            let pitch: Vec<PitchShift> = p.tracks[tgt.0].regions[tgt.1]
                .audio
                .as_ref()
                .and_then(|a| a.flex.as_ref())
                .map(|f| f.pitch.clone())
                .unwrap_or_default();
            let changed = canvas(ui, p, s, tgt, &notes, &pitch);
            if changed {
                p.song_rev += 1;
            }
        });
    if !s.crest.dragging {
        s.flex.dragging = false;
    }
    if !open {
        s.crest.open = false;
    }
}

/// The grid and the notes. Returns whether a change was made.
fn canvas(
    ui: &mut egui::Ui,
    p: &mut Project,
    s: &mut UiState,
    tgt: (usize, usize),
    notes: &[DetectedNote],
    pitch: &[PitchShift],
) -> bool {
    if notes.is_empty() {
        ui.label(tr("no notes with a clear pitch found"));
        return false;
    }
    let end = notes.iter().map(|n| n.end).fold(0.0, f64::max).max(1.0);
    let (lo, hi) = notes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), n| {
        let m = pitch_now(pitch, n).min(n.pitch);
        let x = pitch_now(pitch, n).max(n.pitch);
        (lo.min(m), hi.max(x))
    });
    let (low, high) = (lo.floor() as i32 - MARGIN, hi.ceil() as i32 + MARGIN);
    let rows = (high - low + 1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, rows * ROW_H), Sense::hover());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 2.0, Color32::from_gray(0x22));
    let y_of = |m: f32| rect.bottom() - (m - low as f32 + 0.5) * ROW_H;
    let x_of = |t: f64| rect.left() + (t / end) as f32 * rect.width();
    for m in low..=high {
        let y = rect.bottom() - (m - low) as f32 * ROW_H;
        let black = matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
        if black {
            g.rect_filled(
                Rect::from_min_max(pos2(rect.left(), y - ROW_H), pos2(rect.right(), y)),
                0.0,
                Color32::from_black_alpha(40),
            );
        }
        g.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, Color32::from_white_alpha(10)),
        );
        if m.rem_euclid(12) == 0 {
            g.text(
                pos2(rect.left() + 3.0, y - ROW_H / 2.0),
                egui::Align2::LEFT_CENTER,
                note_name(m),
                FontId::monospace(10.0),
                Color32::from_gray(0x90),
            );
        }
    }
    let fifths = crate::score::fifths(p.key);
    let mut changed = false;
    let mut any_drag = false;
    for (i, n) in notes.iter().enumerate() {
        let now = pitch_now(pitch, n);
        let r = Rect::from_min_max(
            pos2(x_of(n.start), y_of(now) - ROW_H * 0.4),
            pos2(
                x_of(n.end).max(x_of(n.start) + 3.0),
                y_of(now) + ROW_H * 0.4,
            ),
        );
        if (now - n.pitch).abs() > 0.01 {
            // Where it was, as a faint outline.
            let was = Rect::from_min_max(
                pos2(r.left(), y_of(n.pitch) - ROW_H * 0.4),
                pos2(r.right(), y_of(n.pitch) + ROW_H * 0.4),
            );
            g.rect_stroke(
                was,
                2.0,
                Stroke::new(1.0, Color32::from_white_alpha(60)),
                StrokeKind::Inside,
            );
        }
        let resp = ui.interact(
            r,
            egui::Id::unique(("crest_note", i)),
            Sense::click_and_drag(),
        );
        let shade = 0.5 + 0.5 * n.level.clamp(0.0, 1.0);
        let colour = Color32::from_rgb(
            (90.0 * shade) as u8,
            (170.0 * shade) as u8,
            (255.0 * shade) as u8,
        );
        g.rect_filled(
            r,
            2.0,
            if resp.hovered() {
                colour.gamma_multiply(1.25)
            } else {
                colour
            },
        );
        if resp.dragged() {
            any_drag = true;
            if let Some(pt) = resp.interact_pointer_pos() {
                // The semitone under the pointer.
                let m = (low as f32 + (rect.bottom() - pt.y) / ROW_H - 0.5).round();
                changed |= apply(p, tgt, n, m - n.pitch);
            }
        }
        if resp.double_clicked() {
            let to = crate::flex_edit::nearest_in_key(n.pitch, fifths);
            changed |= apply(p, tgt, n, to - n.pitch);
        }
        if resp.secondary_clicked() {
            changed |= apply(p, tgt, n, 0.0);
        }
    }
    s.crest.dragging = any_drag;
    s.flex.dragging = any_drag;
    ui.label(trf("{} notes", &[&notes.len()]));
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{AudioRegion, TrackKind};

    fn note(start: f64, end: f64, pitch: f32) -> DetectedNote {
        DetectedNote {
            start,
            end,
            pitch,
            level: 0.8,
        }
    }

    #[test]
    fn a_note_has_one_change_that_is_set_replaced_and_taken_away() {
        let n = note(1.0, 1.5, 60.2);
        let mut pitch = Vec::new();
        assert_eq!(shift_of(&pitch, &n), 0.0);
        set_shift(&mut pitch, &n, 2.0);
        assert_eq!(shift_of(&pitch, &n), 2.0);
        assert!((pitch_now(&pitch, &n) - 62.2).abs() < 1e-5);
        set_shift(&mut pitch, &n, -1.0);
        assert_eq!(pitch.len(), 1, "replaced, not added");
        assert_eq!(shift_of(&pitch, &n), -1.0);
        // Another note's change is not this one's.
        let other = note(2.0, 2.5, 64.0);
        set_shift(&mut pitch, &other, 3.0);
        assert_eq!(pitch.len(), 2);
        assert_eq!(shift_of(&pitch, &n), -1.0);
        assert!(pitch[0].start < pitch[1].start, "kept in time order");
        set_shift(&mut pitch, &n, 0.0);
        assert_eq!(pitch.len(), 1, "a change of none is taken away");
    }

    #[test]
    fn note_names_count_octaves_as_the_piano_roll_does() {
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(36), "C1");
        assert_eq!(note_name(0), "C-2");
    }

    /// A project with one audio track holding one audio region of a short file.
    fn rig(dir: &std::path::Path) -> (Project, UiState) {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        let path = dir.join("a.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 2], 48_000).unwrap();
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        p.tracks[0].regions.push(crate::model::Region {
            name: "A".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            audio: Some(AudioRegion {
                file,
                peaks: Default::default(),
                flex: None,
                start_frame: 0,
                len_frames: None,
            }),
            params: Default::default(),
            generated: None,
            aria: None,
        });
        (p, UiState::new())
    }

    #[test]
    fn moving_a_note_makes_the_flex_edit_and_sets_its_pitch_move() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, _) = rig(dir.path());
        let n = note(0.5, 1.0, 60.0);
        assert!(apply(&mut p, (0, 0), &n, 2.0));
        let f = p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(f.pitch.len(), 1);
        assert_eq!(f.pitch[0].semitones, 2.0);
        assert_eq!(f.mode, FlexMode::Monophonic);
        // The same move again changes nothing; back to none takes it away.
        assert!(!apply(&mut p, (0, 0), &n, 2.0));
        assert!(apply(&mut p, (0, 0), &n, 0.0));
        assert!(p.tracks[0].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap()
            .pitch
            .is_empty());
    }

    #[test]
    fn the_editor_works_on_the_selected_audio_region_only() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = rig(dir.path());
        assert!(!can_open(&p, &s), "nothing selected");
        s.tracks.select_only(0, 0);
        assert!(can_open(&p, &s));
        p.add_track(TrackKind::Instrument);
        let ri = p.add_empty_region(1, 1.0).unwrap();
        s.tracks.select_only(1, ri);
        assert!(!can_open(&p, &s), "a MIDI region has no audio");
        s.crest
            .set_notes(0, 0, PathBuf::from("x"), vec![note(0.0, 1.0, 60.0)]);
        assert!(s.crest.heard.is_some());
    }
}
