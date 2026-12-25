//! Groove templates the project keeps, made from a region, and quantizing to one.
use crate::groove::{template_of, Saved, Template};
use crate::model::{Note, Project};

/// The most groove templates a project keeps.
pub const MAX_GROOVES: usize = 64;

/// Ticks in a quarter note, the unit of Q-Range.
pub const TICKS: f64 = 960.0;

/// How closely notes follow the groove.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// Q-Strength in percent.
    pub strength: u8,
    /// Q-Range in ticks: above 0 only notes this close to their place move, below 0 only
    /// notes further from it; 0 moves all.
    pub range: i16,
    /// Q-Velocity and Q-Length in percent, -100 to 100: how far a note goes to the groove's
    /// velocity and length (below 0: away from them).
    pub velocity: i8,
    pub length: i8,
}

/// Whether Q-Range lets a note `away` ticks from its place move.
pub fn in_range(away: f64, range: i16) -> bool {
    let range = f64::from(range);
    !((range > 0.0 && away > range) || (range < 0.0 && away <= -range))
}

pub fn quantize(n: &mut Note, groove: &Template, shape: Shape) {
    let start = f64::from(n.start);
    let target = groove.quantize(start);
    if !in_range((target - start).abs() * TICKS, shape.range) {
        return;
    }
    n.start = (start + (target - start) * f64::from(shape.strength.min(100)) / 100.0) as f32;
    let slot = groove.slot((start * 4.0).round() / 4.0);
    let toward = |now: f64, groove: f64, percent: i8| {
        now + (groove - now) * f64::from(percent.clamp(-100, 100)) / 100.0
    };
    if let Some(&vel) = slot.and_then(|i| groove.vels.get(i)).filter(|v| **v > 0.0) {
        let new = toward(f64::from(n.vel), vel, shape.velocity);
        n.vel = new.round().clamp(1.0, 127.0) as u8;
    }
    if let Some(&len) = slot.and_then(|i| groove.lens.get(i)).filter(|v| **v > 0.0) {
        let new = toward(f64::from(n.len), len, shape.length);
        n.len = new.max(1.0 / TICKS) as f32;
    }
}

/// The groove of `notes`, played against bars of `bar` quarter notes.
pub fn template_of_notes(notes: &[Note], bar: f64) -> Option<Template> {
    let starts: Vec<f64> = notes.iter().map(|n| f64::from(n.start)).collect();
    let mut groove = template_of(&starts, bar)?;
    let slots = groove.slots.len();
    let mut sums = vec![(0.0f64, 0.0f64, 0usize); slots];
    for n in notes {
        let grid = (f64::from(n.start) * 4.0).round() / 4.0;
        if let Some(sum) = groove.slot(grid).and_then(|i| sums.get_mut(i)) {
            sum.0 += f64::from(n.vel);
            sum.1 += f64::from(n.len);
            sum.2 += 1;
        }
    }
    let average = |total: f64, count: usize| total / count.max(1) as f64;
    groove.vels = sums.iter().map(|s| average(s.0, s.2)).collect();
    groove.lens = sums.iter().map(|s| average(s.1, s.2)).collect();
    Some(groove)
}

/// Saves the groove of region `r` of track `t` in the project, under the region's name.
pub fn make_from_region(p: &mut Project, t: usize, r: usize) -> Option<String> {
    if p.groove_templates.len() >= MAX_GROOVES {
        return None;
    }
    let region = p.tracks.get(t)?.regions.get(r)?;
    let template = template_of_notes(&region.notes, p.bar_len(0))?;
    let name = region.name.clone();
    p.groove_templates.push(Saved {
        name: name.clone(),
        template,
    });
    Some(name)
}

/// The name of the groove a region is quantized to, if it is to one that exists.
pub fn chosen(grooves: &[Saved], groove: Option<u16>) -> Option<&str> {
    let groove = grooves.get(usize::from(groove?))?;
    Some(&groove.name)
}
