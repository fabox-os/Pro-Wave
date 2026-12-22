//! The Piano Roll's Time Quantize panel: a grid or one of the project's groove templates,
//! Strength, Swing, Q-Flam, Q-Range and, for a groove, Q-Velocity and Q-Length.
use egui::{pos2, vec2, Align2, FontId, Painter, Rect, Ui};

use crate::groove::Saved;
use crate::groove_quantize::{quantize, Shape};
use crate::i18n::tr;
use crate::model::Note;
use crate::note_edit::{self, GRIDS};
use crate::piano_roll::{id, small_q};
use crate::widgets::{popup_button, slider_h, TEXT, TEXT_DIM};

/// The most Q-Range either way, in ticks: a quarter note.
const MOST_RANGE: f32 = 960.0;

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// The place in [`GRIDS`], used when no groove is chosen.
    pub grid: usize,
    /// The groove template's place in the project's list.
    pub groove: Option<usize>,
    pub strength: f32,
    pub swing: f32,
    /// In ticks: see [`Shape::range`].
    pub range: i16,
    /// -100 to 100 percent: see [`Shape::velocity`].
    pub velocity: i8,
    pub length: i8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            grid: 3,
            groove: None,
            strength: 1.0,
            swing: 0.0,
            range: 0,
            velocity: 0,
            length: 0,
        }
    }
}

impl Settings {
    /// Quantizes `notes[targets]`.
    pub fn apply(&self, notes: &mut [Note], targets: &[usize], grooves: &[Saved]) {
        let groove = self.groove.and_then(|i| grooves.get(i));
        if let Some(groove) = groove {
            let shape = Shape {
                strength: (self.strength.clamp(0.0, 1.0) * 100.0).round() as u8,
                range: self.range,
                velocity: self.velocity,
                length: self.length,
            };
            for &i in targets {
                if let Some(n) = notes.get_mut(i) {
                    quantize(n, &groove.template, shape);
                }
            }
            return;
        }
        let grid = GRIDS[self.grid.min(GRIDS.len() - 1)].1;
        let mut inside: Vec<usize> = targets.to_vec();
        inside.retain(|&i| {
            notes.get(i).is_some_and(|n| {
                let away = (n.start - (n.start / grid).round() * grid).abs();
                crate::groove_quantize::in_range(f64::from(away) * 960.0, self.range)
            })
        });
        note_edit::quantize(notes, &inside, grid, self.strength, self.swing);
    }
}

/// What the panel asks for.
#[derive(Default)]
pub struct Asked {
    pub quantize: bool,
    pub make_groove: bool,
}

fn row_text(g: &Painter, left: f32, right: f32, y: f32, label: &str, value: String) {
    let font = FontId::proportional(11.5);
    g.text(
        pos2(left, y),
        Align2::LEFT_TOP,
        label,
        font.clone(),
        TEXT_DIM,
    );
    g.text(pos2(right, y), Align2::RIGHT_TOP, value, font, TEXT);
}

/// A labelled slider row. `at` is where the handle stands, 0 to 1.
fn slider(
    ui: &mut Ui,
    g: &Painter,
    (ix, iw): (f32, f32),
    y: &mut f32,
    (label, key): (&str, &str),
    value: String,
    at: f32,
) -> Option<f32> {
    row_text(g, ix, ix + iw, *y, label, value);
    *y += 15.0;
    let r = Rect::from_min_size(pos2(ix, *y), vec2(iw, 14.0));
    *y += 18.0;
    slider_h(ui, g, r, id(key), at, true)
}

/// A slider centred on zero, from `-most` to `most` in steps of `step`.
fn centred(
    ui: &mut Ui,
    g: &Painter,
    at: (f32, f32),
    y: &mut f32,
    name: (&str, &str),
    value: f32,
    (most, step): (f32, f32),
) -> f32 {
    let text = format!("{}", value.round() as i32);
    match slider(ui, g, at, y, name, text, 0.5 + value / most / 2.0) {
        Some(n) => ((n - 0.5) * 2.0 * most / step).round() * step,
        None => value,
    }
}

/// Draws the panel from `y` down, in the column starting at `ix`, `iw` wide.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    g: &Painter,
    at: (f32, f32),
    y: &mut f32,
    v: &mut Settings,
    flam_ticks: &mut f32,
    grooves: &[Saved],
) -> Asked {
    let (ix, iw) = at;
    let mut asked = Asked::default();
    g.text(
        pos2(ix, *y),
        Align2::LEFT_TOP,
        tr("Time Quantize (classic)"),
        FontId::proportional(11.5),
        TEXT_DIM,
    );
    *y += 18.0;
    let grid_r = Rect::from_min_size(pos2(ix, *y), vec2(iw - 38.0, 20.0));
    let groove = v.groove.and_then(|i| grooves.get(i));
    let text = groove.map_or_else(
        || tr(GRIDS[v.grid.min(GRIDS.len() - 1)].0),
        |g| g.name.as_str(),
    );
    let popup = popup_button(ui, g, grid_r, id("grid_popup"), text);
    egui::Popup::menu(&popup).show(|ui| {
        for (i, (label, _)) in GRIDS.iter().enumerate() {
            let on = v.groove.is_none() && v.grid == i;
            if ui.selectable_label(on, tr(label)).clicked() {
                (v.grid, v.groove) = (i, None);
                ui.close();
            }
        }
        ui.separator();
        for (i, groove) in grooves.iter().enumerate() {
            if ui
                .selectable_label(v.groove == Some(i), &groove.name)
                .clicked()
            {
                v.groove = Some(i);
                ui.close();
            }
        }
        if ui.button(tr("Make Groove Template")).clicked() {
            asked.make_groove = true;
            ui.close();
        }
    });
    let button = Rect::from_min_size(pos2(ix + iw - 30.0, *y), vec2(30.0, 20.0));
    asked.quantize = small_q(ui, g, button, "time", true);
    *y += 27.0;
    for (label, key, value) in [
        (tr("Strength"), "strength", &mut v.strength),
        (tr("Swing"), "swing", &mut v.swing),
    ] {
        // A groove brings its own swing.
        if key == "swing" && v.groove.is_some() {
            continue;
        }
        let text = format!("{}", (*value * 100.0).round() as i32);
        if let Some(n) = slider(ui, g, at, y, (label, key), text, *value) {
            *value = n;
        }
    }
    // Q-Flam, centred: left rolls a chord downwards, right upwards.
    let most = crate::piano_extras::MOST_FLAM;
    *flam_ticks = centred(
        ui,
        g,
        at,
        y,
        (tr("Q-Flam"), "flam"),
        *flam_ticks,
        (most, 5.0),
    );
    let range = f32::from(v.range);
    let name = (tr("Q-Range"), "q_range");
    v.range = centred(ui, g, at, y, name, range, (MOST_RANGE, 10.0)) as i16;
    if v.groove.is_some() {
        for (name, value) in [
            ((tr("Q-Velocity"), "q_velocity"), &mut v.velocity),
            ((tr("Q-Length"), "q_length"), &mut v.length),
        ] {
            let now = f32::from(*value);
            *value = centred(ui, g, at, y, name, now, (100.0, 1.0)) as i8;
        }
    }
    asked
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::groove_quantize::template_of_notes;

    fn note(start: f32, vel: u8) -> Note {
        Note {
            start,
            len: 0.25,
            pitch: 60,
            vel,
            art: 0,
            chan: 0,
        }
    }

    #[test]
    fn q_range_limits_a_grid_quantize() {
        // 0.02 of a beat is 19 ticks, 0.1 is 96.
        let mut notes = [note(1.02, 90), note(2.1, 90)];
        let near = Settings {
            range: 30,
            ..Settings::default()
        };
        near.apply(&mut notes, &[0, 1], &[]);
        assert_eq!((notes[0].start, notes[1].start), (1.0, 2.1));
        let mut notes = [note(1.02, 90), note(2.1, 90)];
        let far = Settings {
            range: -30,
            ..Settings::default()
        };
        far.apply(&mut notes, &[0, 1], &[]);
        assert_eq!((notes[0].start, notes[1].start), (1.02, 2.0));
    }

    #[test]
    fn a_chosen_groove_replaces_the_grid() {
        let grooves = [Saved {
            name: "late".into(),
            template: template_of_notes(&[note(0.08, 30)], 4.0).unwrap(),
        }];
        let mut notes = [note(4.0, 90)];
        let settings = Settings {
            groove: Some(0),
            velocity: 100,
            ..Settings::default()
        };
        settings.apply(&mut notes, &[0], &grooves);
        assert!((notes[0].start - 4.08).abs() < 1e-5 && notes[0].vel == 30);
        // A groove that is gone leaves the grid.
        settings.apply(&mut notes, &[0], &[]);
        assert_eq!(notes[0].start, 4.0);
    }
}
