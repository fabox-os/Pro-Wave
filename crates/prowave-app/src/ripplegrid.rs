//! Ripplegrid (Window > Ripplegrid): a grid of steps over the Drum Machine of the selected
//! track. Every pad is a row and every column a sixteenth note; a lit step is a note of the
//! pad's key (36 for pad 1, 37 for pad 2, ...) in a MIDI region of the track, so the timeline,
//! the Piano Roll and playback all see what the grid shows.
//!
//! Click an empty step to switch it on and drag to paint more; click a lit step to switch it
//! off (and drag to clear more); turn the mouse wheel over a lit step for its velocity. The
//! region is the selected plain MIDI region of the track, or else its first one; a track with
//! none gets one at bar 1 when the first step is switched on.
use crate::drum_kit::DrumsUse;
use crate::egui_edge::ToColor32;
use crate::i18n::tr;
use crate::model::{Note, Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
use prowave_engine::drum_machine::{BANK, FIRST_KEY, PADS};

/// One step, in quarter notes (a sixteenth note).
const STEP: f32 = 0.25;
/// The velocity of a step that is switched on.
const VELOCITY: u8 = 100;
/// How far a note may be from its step's start and still be that step's note, in quarter notes.
const SLACK: f32 = 0.02;
const CELL_W: f32 = 26.0;
const CELL_H: f32 = 22.0;
const LABEL_W: f32 = 96.0;
const GAP: f32 = 2.0;
const GROUP_GAP: f32 = 8.0;
/// The step counts the grid can show.
const STEP_COUNTS: [usize; 3] = [16, 32, 64];

/// The Ripplegrid window.
pub struct RippleState {
    pub open: bool,
    /// Steps shown, one of [`STEP_COUNTS`].
    pub steps: usize,
    /// The bank of 16 pads shown.
    pub bank: usize,
    /// While the mouse is down on the grid: whether it is painting steps on (or off), and the
    /// last cell it did that to.
    paint: Option<(bool, (usize, usize))>,
    /// A change was made while the mouse was down: the engine's song is rebuilt when it comes up.
    dirty: bool,
}

impl Default for RippleState {
    fn default() -> Self {
        Self {
            open: false,
            steps: 16,
            bank: 0,
            paint: None,
            dirty: false,
        }
    }
}

/// The index of the region the grid edits on track `ti`: the selected one when it is a plain MIDI
/// region, else the first plain one.
fn find_region(p: &Project, ti: usize, selected: Option<(usize, usize)>) -> Option<usize> {
    let track = p.tracks.get(ti)?;
    let plain = |r: &crate::model::Region| {
        r.audio.is_none() && r.generated.is_none() && r.aria.is_none() && r.folder.is_none()
    };
    if let Some((t, r)) = selected {
        if t == ti && track.regions.get(r).is_some_and(plain) {
            return Some(r);
        }
    }
    track.regions.iter().position(plain)
}

/// The note of step `k` of `pad` in `notes`, if it is on.
fn note_at(notes: &[Note], pad: usize, k: usize) -> Option<usize> {
    let pitch = FIRST_KEY + pad as u8;
    let at = k as f32 * STEP;
    notes
        .iter()
        .position(|n| n.pitch == pitch && (n.start - at).abs() < SLACK)
}

/// Switches step `k` of `pad` on or off in `notes`; returns whether anything changed.
fn set_step(notes: &mut Vec<Note>, pad: usize, k: usize, on: bool) -> bool {
    match (note_at(notes, pad, k), on) {
        (None, true) => {
            notes.push(Note {
                start: k as f32 * STEP,
                len: STEP,
                pitch: FIRST_KEY + pad as u8,
                vel: VELOCITY,
                ..Default::default()
            });
            notes.sort_by(|a, b| a.start.total_cmp(&b.start));
            true
        }
        (Some(i), false) => {
            notes.remove(i);
            true
        }
        _ => false,
    }
}

/// Makes region `ri` long enough to hold `steps` steps.
fn fit_region(p: &mut Project, ti: usize, ri: usize, steps: usize) {
    let Some(start_bar) = p
        .tracks
        .get(ti)
        .and_then(|t| t.regions.get(ri))
        .map(|r| r.start_bar)
    else {
        return;
    };
    let from = p.bar_to_beats(f64::from(start_bar) - 1.0);
    let need = from + steps as f64 * f64::from(STEP);
    let mut bars = 1.0_f32;
    while p.bar_to_beats(f64::from(start_bar) - 1.0 + f64::from(bars)) < need && bars < 1024.0 {
        bars += 1.0;
    }
    if let Some(r) = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri)) {
        if r.len_bars < bars {
            r.len_bars = bars;
        }
    }
}

/// Window > Ripplegrid.
pub fn toggle(s: &mut UiState) {
    s.ripple.open = !s.ripple.open;
}

/// Once per frame: draws the window while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.ripple.open {
        return;
    }
    let ti = p.selected_track;
    let mut open = true;
    let selected = s.tracks.selected;
    egui::Window::new("Ripplegrid")
        .id(egui::Id::unique("ripplegrid_window"))
        .open(&mut open)
        .resizable(false)
        .show(ctx, |ui| {
            let kit = p.tracks.get(ti).and_then(|t| t.drums.clone());
            match kit {
                None => no_drum_machine(ui, p, ti),
                Some(kit) => grid(ui, ctx, p, s, ti, &kit, selected),
            }
        });
    if !open {
        s.ripple.open = false;
        s.ripple.paint = None;
    }
}

/// The track has no Drum Machine: offers to make it one.
fn no_drum_machine(ui: &mut egui::Ui, p: &mut Project, ti: usize) {
    let can = p
        .tracks
        .get(ti)
        .is_some_and(|t| t.kind == TrackKind::Instrument);
    ui.add_enabled_ui(can, |ui| {
        if ui.button(tr("Drum Machine")).clicked() {
            if let Some(t) = p.tracks.get_mut(ti) {
                crate::instruments::clear(t);
                t.drums = Some(DrumsUse::new());
            }
        }
    });
}

/// The step counts, then one row of steps for each pad.
fn grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    kit: &DrumsUse,
    selected: Option<(usize, usize)>,
) {
    ui.horizontal(|ui| {
        for n in STEP_COUNTS {
            ui.selectable_value(&mut s.ripple.steps, n, n.to_string());
        }
        ui.separator();
        for bank in 0..PADS / BANK {
            let range = format!("{}–{}", bank * BANK + 1, (bank + 1) * BANK);
            ui.selectable_value(&mut s.ripple.bank, bank, range);
        }
    });
    let first = s.ripple.bank.min(PADS / BANK - 1) * BANK;
    let steps = s.ripple.steps.clamp(16, 64);
    let region = find_region(p, ti, selected);
    let notes: Vec<Note> = region
        .and_then(|ri| p.tracks[ti].regions.get(ri))
        .map(|r| r.notes.clone())
        .unwrap_or_default();
    // The playhead, as a step of the region.
    let playing_step = region.filter(|_| p.playing).and_then(|ri| {
        let r = p.tracks[ti].regions.get(ri)?;
        let at = (p.position_beats - p.region_start_beats(r)) as f32 / STEP;
        (at >= 0.0 && at < steps as f32).then_some(at as usize)
    });
    if playing_step.is_some() {
        crate::redraw::next_frame(ctx);
    }

    let width = LABEL_W + steps_width(steps);
    let height = BANK as f32 * (CELL_H + GAP);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let g = ui.painter_at(rect);
    let cell_rect = |pad: usize, k: usize| {
        let x = rect.left() + LABEL_W + step_x(k);
        let y = rect.top() + (pad - first) as f32 * (CELL_H + GAP);
        Rect::from_min_size(pos2(x, y), vec2(CELL_W, CELL_H))
    };
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let hovered = pointer.and_then(|pos| {
        (first..first + BANK)
            .flat_map(|pad| (0..steps).map(move |k| (pad, k)))
            .find(|&(pad, k)| cell_rect(pad, k).contains(pos))
    });
    for pad in first..first + BANK {
        let y = rect.top() + (pad - first) as f32 * (CELL_H + GAP);
        g.text(
            pos2(rect.left() + 4.0, y + CELL_H / 2.0),
            egui::Align2::LEFT_CENTER,
            kit.pad_label(pad),
            egui::FontId::proportional(12.0),
            ui.visuals().text_color(),
        );
        for k in 0..steps {
            let r = cell_rect(pad, k);
            let on = note_at(&notes, pad, k).map(|i| notes[i].vel);
            let beat_col = k % 4 == 0;
            let base = if beat_col {
                Color32::from_gray(0x44)
            } else {
                Color32::from_gray(0x36)
            };
            let colour = match on {
                Some(vel) => crate::piano_color::velocity_color(vel).color32(),
                None => base,
            };
            g.rect_filled(r, 3.0, colour);
            if playing_step == Some(k) {
                g.rect_stroke(r, 3.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
            }
        }
    }

    // The mouse: press on a step switches it, and dragging paints the same way.
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    if !down {
        if s.ripple.dirty {
            s.ripple.dirty = false;
            p.song_rev += 1;
        }
        s.ripple.paint = None;
    }
    if let Some((pad, k)) = hovered {
        let lit = note_at(&notes, pad, k).is_some();
        if pressed {
            s.ripple.paint = Some((!lit, (usize::MAX, usize::MAX)));
        }
        if let (true, Some((on, last))) = (down, s.ripple.paint) {
            if last != (pad, k) {
                s.ripple.paint = Some((on, (pad, k)));
                edit(p, s, ti, region, steps, pad, k, on);
            }
        }
        // The wheel over a lit step changes its velocity.
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if lit && wheel != 0.0 {
            if let Some(r) = region.and_then(|ri| p.tracks[ti].regions.get_mut(ri)) {
                if let Some(i) = note_at(&r.notes, pad, k) {
                    let v = i32::from(r.notes[i].vel) + (wheel / 4.0).round() as i32;
                    r.notes[i].vel = v.clamp(1, 127) as u8;
                    s.ripple.dirty = true;
                }
            }
        }
    }
}

/// Switches a step on or off, making the region first when the track has none.
#[allow(clippy::too_many_arguments)]
fn edit(
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    region: Option<usize>,
    steps: usize,
    pad: usize,
    k: usize,
    on: bool,
) {
    let ri = match region {
        Some(ri) => ri,
        None if on => match p.add_empty_region(ti, 1.0) {
            Some(ri) => ri,
            None => return,
        },
        None => return,
    };
    if on {
        fit_region(p, ti, ri, steps);
    }
    if let Some(r) = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri)) {
        if set_step(&mut r.notes, pad, k, on) {
            s.ripple.dirty = true;
        }
    }
}

/// Where step `k` starts across the grid, in points (a wider gap every four steps).
fn step_x(k: usize) -> f32 {
    k as f32 * (CELL_W + GAP) + (k / 4) as f32 * GROUP_GAP
}

fn steps_width(steps: usize) -> f32 {
    step_x(steps.saturating_sub(1)) + CELL_W
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_a_note_of_its_pads_key_on_its_sixteenth() {
        let mut notes = Vec::new();
        assert!(set_step(&mut notes, 2, 5, true));
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].pitch, FIRST_KEY + 2);
        assert_eq!(notes[0].start, 1.25);
        assert_eq!(note_at(&notes, 2, 5), Some(0));
        assert_eq!(note_at(&notes, 3, 5), None, "another pad");
        assert_eq!(note_at(&notes, 2, 6), None, "another step");
        // On again changes nothing; off removes it.
        assert!(!set_step(&mut notes, 2, 5, true));
        assert!(set_step(&mut notes, 2, 5, false));
        assert!(notes.is_empty());
        assert!(!set_step(&mut notes, 2, 5, false));
    }

    #[test]
    fn steps_stay_in_time_order_and_a_slightly_early_note_is_still_its_step() {
        let mut notes = vec![Note {
            start: 0.99,
            len: 0.25,
            pitch: FIRST_KEY,
            vel: 90,
            ..Default::default()
        }];
        assert_eq!(note_at(&notes, 0, 4), Some(0), "0.99 is step 4 (1.0)");
        set_step(&mut notes, 1, 0, true);
        set_step(&mut notes, 0, 8, true);
        let starts: Vec<f32> = notes.iter().map(|n| n.start).collect();
        assert_eq!(starts, vec![0.0, 0.99, 2.0]);
    }

    #[test]
    fn the_region_grows_to_hold_the_steps_and_never_shrinks() {
        let mut p = Project::demo();
        let ti = p
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Instrument)
            .unwrap();
        let ri = p.add_empty_region(ti, 1.0).unwrap();
        p.tracks[ti].regions[ri].len_bars = 1.0;
        fit_region(&mut p, ti, ri, 64);
        assert!(p.tracks[ti].regions[ri].len_bars >= 4.0, "64 sixteenths");
        let long = p.tracks[ti].regions[ri].len_bars;
        fit_region(&mut p, ti, ri, 16);
        assert_eq!(p.tracks[ti].regions[ri].len_bars, long);
    }

    #[test]
    fn the_grid_edits_the_selected_plain_region_or_the_first() {
        let mut p = Project::demo();
        let ti = p
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Instrument)
            .unwrap();
        p.tracks[ti].regions.clear();
        assert_eq!(find_region(&p, ti, None), None);
        let a = p.add_empty_region(ti, 1.0).unwrap();
        let b = p.add_empty_region(ti, 5.0).unwrap();
        assert_eq!(find_region(&p, ti, None), Some(a));
        assert_eq!(find_region(&p, ti, Some((ti, b))), Some(b));
        assert_eq!(find_region(&p, ti, Some((ti + 1, b))), Some(a));
    }

    #[test]
    fn a_group_of_four_steps_is_set_apart() {
        assert!(step_x(4) - step_x(3) > step_x(3) - step_x(2));
        assert!(steps_width(16) > 16.0 * CELL_W);
    }
}
