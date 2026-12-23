//! Quantizing to a groove template (Logic's Quantize menu > a groove): notes move to where the
//! groove's hits are, and Q-Velocity and Q-Length take on their velocities and lengths.
use crate::groove::Saved;
pub(crate) use prowave_document::groove_quantize::*;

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
    use crate::groove::Template;
    use crate::model::{Note, Project};

    fn note(start: f32, len: f32, vel: u8) -> Note {
        Note {
            start,
            len,
            pitch: 60,
            vel,
            ..Default::default()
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
