//! The Piano Roll's Time Quantize panel: a grid or one of the project's groove templates,
//! Strength, Swing, Q-Flam, Q-Range and, for a groove, Q-Velocity and Q-Length.
use crate::groove::Saved;
use crate::groove_quantize::quantize;
use crate::groove_quantize::Shape;
use crate::model::Note;
use crate::note_edit;
use crate::note_edit::GRIDS;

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
