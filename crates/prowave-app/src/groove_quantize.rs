//! Quantizing to a groove template (Logic's Quantize menu > a groove): notes move to where the
//! groove's hits are, and Q-Velocity and Q-Length take on their velocities and lengths.
use crate::groove::{template_of, Saved, Template};
use crate::model::{Note, Project};

/// The most groove templates a project keeps.
pub const MAX_GROOVES: usize = 64;
/// Ticks in a quarter note, the unit of Q-Range.
const TICKS: f64 = 960.0;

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

/// The grooves under the grids in the Region Inspector's Quantize menu; picking one clears
/// the `grid`. True when Make Groove Template was picked.
pub fn region_menu(
    ui: &mut egui::Ui,
    grooves: &[Saved],
    grid: &mut Option<f32>,
    groove: &mut Option<u16>,
) -> bool {
    ui.separator();
    for (i, saved) in (0u16..).zip(grooves) {
        if ui
            .selectable_label(*groove == Some(i), &saved.name)
            .clicked()
        {
            (*grid, *groove) = (None, Some(i));
            ui.close();
        }
    }
    let make = ui.button(crate::i18n::tr("Make Groove Template")).clicked();
    if make {
        ui.close();
    }
    make
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn note(start: f32, len: f32, vel: u8) -> Note {
        Note {
            start,
            len,
            pitch: 60,
            vel,
            art: 0,
            chan: 0,
        }
    }

    /// Late, loud and long on the beat; early, soft and short on the off-beat eighth.
    fn groove() -> Template {
        let notes: Vec<Note> = (0..4)
            .flat_map(|b| {
                let b = b as f32;
                [note(b + 0.05, 0.4, 120), note(b + 0.48, 0.1, 40)]
            })
            .collect();
        template_of_notes(&notes, 4.0).unwrap()
    }

    #[test]
    fn notes_take_the_grooves_places_velocities_and_lengths() {
        let g = groove();
        let shape = Shape {
            strength: 100,
            range: 0,
            velocity: 100,
            length: 100,
        };
        let mut n = note(1.0, 1.0, 80);
        quantize(&mut n, &g, shape);
        assert!((n.start - 1.05).abs() < 1e-5 && (n.len - 0.4).abs() < 1e-5);
        assert_eq!(n.vel, 120);
        // Half way, and away from the groove below zero.
        let mut n = note(1.5, 0.3, 80);
        let half = Shape {
            strength: 50,
            velocity: 50,
            length: -50,
            ..shape
        };
        quantize(&mut n, &g, half);
        assert!((n.start - 1.49).abs() < 1e-5, "{}", n.start);
        assert_eq!(n.vel, 60);
        assert!((n.len - 0.4).abs() < 1e-5, "{}", n.len);
        // A place the groove has no hit on keeps the note's velocity and length.
        let mut n = note(1.25, 0.3, 80);
        quantize(&mut n, &g, shape);
        assert_eq!((n.len, n.vel), (0.3, 80));
    }

    #[test]
    fn q_range_leaves_notes_alone_and_q_velocity_of_zero_keeps_velocities() {
        let g = groove();
        let shape = Shape {
            strength: 100,
            range: 24,
            velocity: 0,
            length: 0,
        };
        // 0.05 beats is 48 ticks: outside a range of 24.
        let mut n = note(2.0, 0.3, 80);
        quantize(&mut n, &g, shape);
        assert_eq!(n, note(2.0, 0.3, 80));
        quantize(
            &mut n,
            &g,
            Shape {
                range: -24,
                ..shape
            },
        );
        assert!((n.start - 2.05).abs() < 1e-5);
        assert_eq!((n.len, n.vel), (0.3, 80));
    }

    #[test]
    fn a_region_gives_a_groove_named_after_it() {
        let mut p = Project::demo();
        let (t, r) = (0, 0);
        p.tracks[t].regions[r].notes = vec![note(0.02, 0.5, 100)];
        let name = make_from_region(&mut p, t, r).unwrap();
        assert_eq!(name, p.tracks[t].regions[r].name);
        assert_eq!(p.groove_templates.len(), 1);
        assert!((p.groove_templates[0].template.vels[0] - 100.0).abs() < 1e-9);
        p.tracks[t].regions[r].notes.clear();
        assert_eq!(make_from_region(&mut p, t, r), None, "no notes, no groove");
    }

    #[test]
    fn a_region_quantized_to_a_groove_plays_it() {
        use crate::model::TrackKind;
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        p.add_midi_region(0, 3.0, 1.0).unwrap();
        // The first region makes the groove, the second is quantized to it.
        p.tracks[0].regions[0].notes = vec![note(0.06, 0.5, 120)];
        p.tracks[0].regions[1].notes = vec![note(0.02, 0.25, 60)];
        make_from_region(&mut p, 0, 0).unwrap();
        let midi = &mut p.tracks[0].regions[1].params.midi;
        (midi.groove, midi.q_velocity, midi.q_length) = (Some(0), 50, 100);
        let played = crate::engine_sync::song_notes_for_test(&p);
        let second = played.iter().find(|n| n.start_beat >= 8.0).unwrap();
        assert!(
            (second.start_beat - 8.06).abs() < 1e-5,
            "{}",
            second.start_beat
        );
        assert!((second.end_beat - second.start_beat - 0.5).abs() < 1e-5);
        assert_eq!(second.vel, 90);
    }
}
