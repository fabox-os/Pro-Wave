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
use crate::i18n::tr;
use crate::model::{Note, Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
use prowave_engine::drum_machine::{FIRST_KEY, PADS};

/// One step, in quarter notes (a sixteenth note).
const STEP: f32 = 0.25;
/// The velocity of a step that is switched on.
const VELOCITY: u8 = 100;
/// How far a note may be from its step's start and still be that step's note, in quarter notes.
const SLACK: f32 = 0.02;
const CELL_W: f32 = 24.0;
const CELL_H: f32 = 22.0;
const LABEL_W: f32 = 124.0;
const GAP: f32 = 3.0;
const GROUP_GAP: f32 = 7.0;
const GRID_HEAD: f32 = 31.0;
const PURPLE: Color32 = Color32::from_rgb(164, 139, 206);
const AMBER: Color32 = Color32::from_rgb(255, 190, 96);
const INK: Color32 = Color32::from_rgb(228, 223, 236);
const DIM: Color32 = Color32::from_rgb(161, 150, 179);

/// The step counts the grid can show.
const STEP_COUNTS: [usize; 3] = [16, 32, 64];

/// The Ripplegrid window.
pub struct RippleState {
    pub open: bool,
    /// Steps shown, one of [`STEP_COUNTS`].
    pub steps: usize,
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
            paint: None,
            dirty: false,
        }
    }
}

/// The index of the region the grid edits on track `ti`: the selected one when it is a plain MIDI
/// region, else the first plain one.
fn find_region(p: &Project, ti: usize, selected: Option<(usize, usize)>) -> Option<usize> {
    let track = p.tracks.get(ti)?;
    let plain =
        |r: &crate::model::Region| r.audio.is_none() && r.generated.is_none() && r.folder.is_none();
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
    let _ = show_window(ctx, p, s);
}

fn show_window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) -> Option<Rect> {
    if !s.ripple.open {
        finish_paint(p, &mut s.ripple);
        return None;
    }
    let ti = p.selected_track;
    let mut open = true;
    let selected = s.tracks.selected;
    let limit = (ctx.content_rect().size() - vec2(20., 20.)).max(vec2(180., 180.));
    let shown = egui::Window::new("Ripplegrid")
        .title_bar(false)
        .collapsible(false)
        // New ID adopts the compact default once instead of restoring the old giant size.
        .id(egui::Id::unique("ripplegrid_window_compact"))
        .open(&mut open)
        .resizable(true)
        .min_size(vec2(350., 260.).min(limit))
        .default_size(vec2(630., 430.).min(limit))
        .max_size(limit)
        .frame(crate::studio_panel::frame(PURPLE))
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, PURPLE);
            crate::studio_panel::window_header(ui, "Ripplegrid", tr("Step Sequencer"), PURPLE);
            let kit = p.tracks.get(ti).and_then(|t| t.drums.clone());
            match kit {
                None => {
                    finish_paint(p, &mut s.ripple);
                    no_drum_machine(ui, p, ti);
                }
                Some(kit) => {
                    let _ = grid(ui, ctx, p, s, ti, &kit, selected);
                }
            }
        });
    if !open {
        s.ripple.open = false;
        finish_paint(p, &mut s.ripple);
    }
    shown.map(|result| result.response.rect)
}

fn finish_paint(p: &mut Project, state: &mut RippleState) {
    if state.dirty {
        p.song_rev = p.song_rev.wrapping_add(1);
        state.dirty = false;
    }
    state.paint = None;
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
                t.drums = Some(DrumsUse::new());
                t.sampler = None;
                t.epiano = None;
                t.soundfont = None;
                p.song_rev = p.song_rev.wrapping_add(1);
            }
        }
    });
}

/// The step counts, real quantization and region metadata, then a scrollable bank of pads.
fn grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    kit: &DrumsUse,
    selected: Option<(usize, usize)>,
) -> Rect {
    let region = find_region(p, ti, selected);
    let region_label = region
        .and_then(|ri| p.tracks[ti].regions.get(ri))
        .map_or_else(|| format!("{} 1", tr("Bar")), |r| r.name.clone());
    crate::studio_panel::card().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(tr("Step")).color(DIM).small());
            for n in STEP_COUNTS {
                ui.selectable_value(&mut s.ripple.steps, n, format!("{n:02}"));
            }
            ui.separator();
            ui.label(egui::RichText::new(tr("Quantize")).color(DIM).small());
            ui.label(
                egui::RichText::new("1/16")
                    .monospace()
                    .strong()
                    .color(PURPLE),
            );
            ui.separator();
            ui.label(egui::RichText::new(tr("Region")).color(DIM).small());
            ui.label(egui::RichText::new(&region_label).color(INK).strong());
        });
    });
    let steps = s.ripple.steps.clamp(16, 64);
    let notes: Vec<Note> = region
        .and_then(|ri| p.tracks[ti].regions.get(ri))
        .map(|r| r.notes.clone())
        .unwrap_or_default();
    let playing_step = region.filter(|_| p.playing).and_then(|ri| {
        let r = p.tracks[ti].regions.get(ri)?;
        let at = (p.position_beats - p.region_start_beats(r)) as f32 / STEP;
        (at >= 0.0 && at < steps as f32).then_some(at as usize)
    });
    if playing_step.is_some() {
        ctx.request_repaint();
    }
    ui.horizontal_wrapped(|ui| {
        let track = &p.tracks[ti];
        ui.label(egui::RichText::new(&track.name).strong().color(INK));
        ui.label(
            egui::RichText::new(format!("{}  {}", tr("Notes"), notes.len()))
                .monospace()
                .color(DIM),
        );
        if let Some(step) = playing_step {
            ui.label(
                egui::RichText::new(format!("▶ {:02}", step + 1))
                    .monospace()
                    .color(AMBER),
            );
        }
    });
    let viewport_height = ui
        .available_height()
        .clamp(72., ctx.content_rect().height().max(72.));
    let result = egui::ScrollArea::both()
        .id_salt("ripple_scroll")
        .max_height(viewport_height)
        .min_scrolled_height(72.)
        .min_scrolled_width(120.)
        .auto_shrink([false, false])
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: egui::scroll_area::DragScroll::Never,
            ..Default::default()
        })
        .show(ui, |ui| {
            draw_pads(ui, p, s, ti, kit, region, &notes, steps, playing_step)
        });
    let down = ui.input(|i| i.pointer.primary_down());
    if !down {
        finish_paint(p, &mut s.ripple);
    }
    result.inner
}

#[allow(clippy::too_many_arguments)]
fn draw_pads(
    ui: &mut egui::Ui,
    p: &mut Project,
    s: &mut UiState,
    ti: usize,
    kit: &DrumsUse,
    region: Option<usize>,
    notes: &[Note],
    steps: usize,
    playing_step: Option<usize>,
) -> Rect {
    let width = LABEL_W + steps_width(steps);
    let height = GRID_HEAD + PADS as f32 * (CELL_H + GAP);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 7.0, Color32::from_rgb(31, 31, 34));
    let cell_rect = |pad: usize, k: usize| {
        let x = rect.left() + LABEL_W + step_x(k);
        let y = rect.top() + GRID_HEAD + pad as f32 * (CELL_H + GAP);
        Rect::from_min_size(pos2(x, y), vec2(CELL_W, CELL_H))
    };
    let mut velocity = [[None; 64]; PADS];
    for note in notes {
        let pad = note.pitch.saturating_sub(FIRST_KEY) as usize;
        let step = (note.start / STEP).round();
        if note.pitch >= FIRST_KEY
            && pad < PADS
            && step.is_finite()
            && step >= 0.
            && step < steps as f32
            && (note.start - step * STEP).abs() < SLACK
        {
            velocity[pad][step as usize].get_or_insert(note.vel);
        }
    }
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let hovered = pointer
        .filter(|&pos| ui.clip_rect().contains(pos) && rect.contains(pos))
        .and_then(|pos| {
            (0..PADS)
                .flat_map(|pad| (0..steps).map(move |k| (pad, k)))
                .find(|&(pad, k)| cell_rect(pad, k).contains(pos))
        });
    let font = egui::FontId::proportional(11.0);
    let mono = egui::FontId::monospace(11.0);
    g.text(
        pos2(rect.left() + 12., rect.top() + 19.),
        egui::Align2::LEFT_CENTER,
        tr("Drum Machine"),
        font.clone(),
        DIM,
    );
    // Distinct four-sixteenth group rails, numbered steps and a true transport indicator.
    for k in 0..steps {
        let r = cell_rect(0, k);
        let x = r.center().x;
        let group = k / 4;
        if k % 4 == 0 {
            let group_r = Rect::from_min_max(
                pos2(r.left() - 2., rect.top() + 3.),
                pos2(
                    cell_rect(0, (k + 3).min(steps - 1)).right() + 2.,
                    rect.bottom(),
                ),
            );
            g.rect_filled(
                group_r,
                4.,
                if group % 2 == 0 {
                    Color32::from_rgb(43, 43, 46)
                } else {
                    Color32::from_rgb(37, 37, 40)
                },
            );
        }
        let hot = playing_step == Some(k);
        g.text(
            pos2(x, rect.top() + 11.),
            egui::Align2::CENTER_CENTER,
            format!("{:02}", k + 1),
            mono.clone(),
            if hot {
                AMBER
            } else if k % 4 == 0 {
                INK
            } else {
                DIM
            },
        );
        let lamp = Rect::from_center_size(pos2(x, rect.top() + 23.), vec2(16., 3.));
        g.rect_filled(
            lamp,
            1.5,
            if hot {
                AMBER
            } else {
                Color32::from_rgb(60, 59, 66)
            },
        );
    }
    for (pad, row) in velocity.iter().enumerate() {
        let y = cell_rect(pad, 0).top();
        let label_rect = Rect::from_min_size(pos2(rect.left() + 4., y), vec2(LABEL_W - 8., CELL_H));
        let pad_active = row[..steps].iter().any(Option::is_some);
        g.rect_filled(
            label_rect,
            5.,
            if pad % 2 == 0 {
                Color32::from_rgb(50, 50, 54)
            } else {
                Color32::from_rgb(44, 44, 48)
            },
        );
        g.circle_filled(
            pos2(label_rect.left() + 10., label_rect.center().y),
            3.5,
            if pad_active {
                PURPLE
            } else {
                Color32::from_rgb(78, 76, 84)
            },
        );
        g.text(
            pos2(label_rect.left() + 20., label_rect.center().y),
            egui::Align2::LEFT_CENTER,
            format!("{:02}", pad + 1),
            mono.clone(),
            DIM,
        );
        let name = kit.pad_label(pad);
        ui.interact(
            label_rect,
            egui::Id::unique(("ripple_pad_label", pad)),
            Sense::hover(),
        )
        .on_hover_text(&name);
        g.text(
            pos2(label_rect.left() + 42., label_rect.center().y),
            egui::Align2::LEFT_CENTER,
            crate::mixer::elide(&g, &name, &font, LABEL_W - 55.),
            font.clone(),
            INK,
        );
        for (k, on) in row[..steps].iter().copied().enumerate() {
            let r = cell_rect(pad, k);
            if !ui.clip_rect().intersects(r) {
                continue;
            }
            let hot = hovered == Some((pad, k));
            let base = if k % 4 == 0 {
                Color32::from_rgb(57, 55, 62)
            } else {
                Color32::from_rgb(49, 47, 54)
            };
            g.rect_filled(r, 5., Color32::from_rgb(24, 24, 26));
            let face = r.shrink2(vec2(1., 2.));
            match on {
                Some(vel) => {
                    let v = f32::from(vel) / 127.;
                    g.rect_filled(face, 4., PURPLE.gamma_multiply(0.35 + v * 0.55));
                    g.rect_stroke(face, 4., Stroke::new(1., PURPLE), StrokeKind::Inside);
                    let bar = Rect::from_min_size(
                        pos2(face.left() + 3., face.bottom() - 5.),
                        vec2((face.width() - 6.) * v, 3.),
                    );
                    g.rect_filled(bar, 1., AMBER);
                    g.text(
                        face.center() - vec2(0., 2.),
                        egui::Align2::CENTER_CENTER,
                        vel.to_string(),
                        egui::FontId::monospace(10.),
                        Color32::WHITE,
                    );
                }
                None => {
                    g.rect_filled(face, 4., base);
                    g.rect_stroke(
                        face,
                        4.,
                        Stroke::new(1., Color32::from_rgb(72, 70, 77)),
                        StrokeKind::Inside,
                    );
                }
            }
            if hot || playing_step == Some(k) {
                g.rect_stroke(
                    r,
                    5.,
                    Stroke::new(
                        1.6,
                        if playing_step == Some(k) {
                            AMBER
                        } else {
                            Color32::WHITE
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
        }
    }
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    if let Some((pad, k)) = hovered {
        let lit = velocity[pad][k].is_some();
        if pressed && response.contains_pointer() {
            s.ripple.paint = Some((!lit, (usize::MAX, usize::MAX)));
        }
        if let (true, Some((on, last))) = (down, s.ripple.paint) {
            if last != (pad, k) {
                s.ripple.paint = Some((on, (pad, k)));
                edit(p, s, ti, region, steps, pad, k, on);
            }
        }
        if lit && response.contains_pointer() {
            let wheel = ui.input_mut(|i| {
                let w = i.smooth_scroll_delta.y;
                i.smooth_scroll_delta.y = 0.;
                w
            });
            if wheel != 0. {
                if let Some(r) = region.and_then(|ri| p.tracks[ti].regions.get_mut(ri)) {
                    if let Some(i) = note_at(&r.notes, pad, k) {
                        let v = i32::from(r.notes[i].vel) + (wheel / 4.).round() as i32;
                        let v = v.clamp(1, 127) as u8;
                        if v != r.notes[i].vel {
                            r.notes[i].vel = v;
                            s.ripple.dirty = true;
                        }
                    }
                }
            }
        }
    }
    rect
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
    #[test]
    fn production_grid_renders_and_paints_real_notes_with_pointer_gesture() {
        let mut p = Project::empty();
        let ti = p.add_track(TrackKind::Instrument);
        let kit = DrumsUse::new();
        p.tracks[ti].drums = Some(kit.clone());
        let mut state = UiState::new();
        state.ripple.open = true;
        let mut h = crate::ui_test::Harness::new(900., 650.);
        let ctx = h.ctx.clone();
        let mut rect = Rect::NOTHING;
        h.settle(|ui| rect = grid(ui, &ctx, &mut p, &mut state, ti, &kit, None));
        let at = |pad, k| {
            pos2(
                rect.left() + LABEL_W + step_x(k) + CELL_W / 2.,
                rect.top() + GRID_HEAD + pad as f32 * (CELL_H + GAP) + CELL_H / 2.,
            )
        };
        let a = at(0, 0);
        let b = at(0, 1);
        let rev = p.song_rev;
        h.drag(&[a, b], egui::PointerButton::Primary, |ui| {
            let _ = grid(ui, &ctx, &mut p, &mut state, ti, &kit, None);
        });
        let ri = find_region(&p, ti, None).unwrap();
        assert_eq!(p.tracks[ti].regions[ri].notes.len(), 2);
        assert!(note_at(&p.tracks[ti].regions[ri].notes, 0, 0).is_some());
        assert!(note_at(&p.tracks[ti].regions[ri].notes, 0, 1).is_some());
        assert!(p.song_rev > rev);
        h.click(a, |ui| {
            let _ = grid(ui, &ctx, &mut p, &mut state, ti, &kit, None);
        });
        assert!(note_at(&p.tracks[ti].regions[ri].notes, 0, 0).is_none());
        assert!(note_at(&p.tracks[ti].regions[ri].notes, 0, 1).is_some());
        state.ripple.steps = 64;
        h.size = vec2(400., 300.);
        h.settle(|ui| {
            let _ = grid(ui, &ctx, &mut p, &mut state, ti, &kit, None);
        });
        assert_eq!(state.ripple.steps, 64);
    }
    #[test]
    fn compact_floating_window_bounds_sixty_four_steps_on_small_screens() {
        let mut p = Project::empty();
        let ti = p.add_track(TrackKind::Instrument);
        p.selected_track = ti;
        p.tracks[ti].drums = Some(DrumsUse::new());
        let mut state = UiState::new();
        state.ripple.open = true;
        state.ripple.steps = 64;
        let mut h = crate::ui_test::Harness::new(1024., 768.);
        let ctx = h.ctx.clone();
        let mut window = Rect::NOTHING;
        h.settle(|_| window = show_window(&ctx, &mut p, &mut state).unwrap());
        assert!(
            window.width() <= 655. && window.height() <= 455.,
            "{window:?}"
        );
        h.size = vec2(430., 340.);
        h.settle(|_| window = show_window(&ctx, &mut p, &mut state).unwrap());
        assert!(
            window.width() <= 430. && window.height() <= 340.,
            "{window:?}"
        );
        assert_eq!(state.ripple.steps, 64);
    }

    #[test]
    fn small_grid_still_receives_cell_gestures() {
        let mut p = Project::empty();
        let ti = p.add_track(TrackKind::Instrument);
        let kit = DrumsUse::new();
        p.tracks[ti].drums = Some(kit.clone());
        let mut state = UiState::new();
        state.ripple.steps = 64;
        let mut h = crate::ui_test::Harness::new(400., 320.);
        let ctx = h.ctx.clone();
        let mut rect = Rect::NOTHING;
        h.settle(|ui| rect = grid(ui, &ctx, &mut p, &mut state, ti, &kit, None));
        let target = pos2(
            rect.left() + LABEL_W + CELL_W / 2.,
            rect.top() + GRID_HEAD + CELL_H / 2.,
        );
        h.click(target, |ui| {
            let _ = grid(ui, &ctx, &mut p, &mut state, ti, &kit, None);
        });
        let ri = find_region(&p, ti, None).unwrap();
        assert!(note_at(&p.tracks[ti].regions[ri].notes, 0, 0).is_some());
        assert_eq!(state.ripple.steps, 64);
    }
}
