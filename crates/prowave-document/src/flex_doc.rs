//! Flex edits and groove templates in the project file. Everything read back is checked: only
//! finite times inside the limits, in order; the sound is made again after the project opens.
use crate::flex_edit::{markers_from, FlexEdit};
use crate::groove::{Saved, Template, MAX_SLOTS};
use crate::groove_quantize::MAX_GROOVES;
use prowave_engine::{AudioFile, FlexMode, FlexParams, NoteShape, PitchShift};
use prowave_project::{FlexDoc, FlexParamsDoc, FlexPitchDoc, GrooveDoc, NoteShapeDoc};

/// Most Flex markers, pitch moves and transients a region keeps from a file.
const MAX_POINTS: usize = prowave_engine::MAX_FLEX_POINTS;

pub fn to_doc(f: &FlexEdit) -> FlexDoc {
    let p = f.params;
    FlexDoc {
        mode: f.mode.name().into(),
        markers: f.markers.iter().map(|m| [m.src, m.dst]).collect(),
        pitch: f
            .pitch
            .iter()
            .map(|p| FlexPitchDoc {
                start: p.start,
                end: p.end,
                semitones: p.semitones,
            })
            .collect(),
        keep_formants: f.keep_formants,
        params: (p != FlexParams::default()).then_some(FlexParamsDoc {
            fill_gaps: p.fill_gaps,
            decay: p.decay,
            slice_length: p.slice_length,
            loop_length: p.loop_length,
            loop_offset: p.loop_offset,
            percussive: p.percussive,
            grain: p.grain,
            grain_crossfade: p.grain_crossfade,
        }),
        shapes: f
            .shapes
            .iter()
            .filter(|n| !n.is_plain())
            .map(|n| NoteShapeDoc {
                start: n.start,
                end: n.end,
                drift: n.drift,
                drift_in: n.drift_in,
                drift_out: n.drift_out,
                vibrato: n.vibrato,
                formant: n.formant,
                gain_db: n.gain_db,
            })
            .collect(),
        transients: f.transients.clone(),
        sensitivity: (f.sensitivity != 0.5).then_some(f.sensitivity),
        follows_groove: f.groove.is_some(),
    }
}

fn time_ok(x: f64) -> bool {
    x.is_finite() && (0.0..=2400.0).contains(&x)
}

/// The edit of the recording `original` that `d` describes.
pub fn from_doc(d: &FlexDoc, original: AudioFile) -> FlexEdit {
    let mode = FlexMode::from_name(&d.mode).unwrap_or_default();
    let markers = markers_from(
        d.markers
            .iter()
            .take(MAX_POINTS)
            .filter(|m| time_ok(m[0]) && time_ok(m[1]))
            .map(|m| (m[0], m[1])),
    );
    let span = |a: f64, b: f64| time_ok(a) && time_ok(b) && b > a;
    let pitch = d
        .pitch
        .iter()
        .take(MAX_POINTS)
        .filter(|p| span(p.start, p.end) && p.semitones.is_finite())
        .map(|p| PitchShift {
            start: p.start,
            end: p.end,
            semitones: p.semitones.clamp(-24.0, 24.0),
        })
        .collect();
    let shapes = d
        .shapes
        .iter()
        .take(MAX_POINTS)
        .filter(|n| span(n.start, n.end))
        .map(|n| {
            NoteShape {
                start: n.start,
                end: n.end,
                drift: n.drift,
                drift_in: n.drift_in,
                drift_out: n.drift_out,
                vibrato: n.vibrato,
                formant: n.formant,
                gain_db: n.gain_db,
            }
            .clamped()
        })
        .collect();
    let transients = d.transients.as_ref().map(|t| {
        let mut t: Vec<f64> = t
            .iter()
            .take(MAX_POINTS)
            .copied()
            .filter(|t| time_ok(*t))
            .collect();
        t.sort_by(f64::total_cmp);
        t
    });
    let params = d.params.as_ref().map_or_else(FlexParams::default, |p| {
        FlexParams {
            fill_gaps: p.fill_gaps,
            decay: p.decay,
            slice_length: p.slice_length,
            loop_length: p.loop_length,
            loop_offset: p.loop_offset,
            percussive: p.percussive,
            grain: p.grain,
            grain_crossfade: p.grain_crossfade,
        }
        .clamped()
    });
    FlexEdit {
        placed_with: markers.clone(),
        markers,
        pitch,
        keep_formants: d.keep_formants,
        params,
        shapes,
        transients,
        sensitivity: d
            .sensitivity
            .filter(|s| s.is_finite())
            .map_or(0.5, |s| s.clamp(0.0, 1.0)),
        // Made again once, to the same markers.
        groove: d.follows_groove.then_some(0),
        ..FlexEdit::new(original, mode)
    }
}

/// A file's velocities or lengths, kept only when there is one sensible value per sixteenth.
fn per_slot(values: &[f64], slots: usize, most: f64) -> Vec<f64> {
    let fits = values.len() == slots && values.iter().all(|x| (0.0..=most).contains(x));
    if fits {
        values.to_vec()
    } else {
        Vec::new()
    }
}

pub fn grooves_to_doc(grooves: &[Saved]) -> Vec<GrooveDoc> {
    grooves
        .iter()
        .map(|g| GrooveDoc {
            name: g.name.clone(),
            slots: g.template.slots.clone(),
            vels: g.template.vels.clone(),
            lens: g.template.lens.clone(),
        })
        .collect()
}

pub fn grooves_from_doc(docs: &[GrooveDoc]) -> Vec<Saved> {
    docs.iter()
        .take(MAX_GROOVES)
        .filter(|g| {
            !g.slots.is_empty()
                && g.slots.len() <= MAX_SLOTS
                && g.slots.iter().all(|x| x.is_finite() && x.abs() <= 0.25)
        })
        .map(|g| Saved {
            name: g.name.chars().take(128).collect(),
            template: Template {
                slots: g.slots.clone(),
                vels: per_slot(&g.vels, g.slots.len(), 127.0),
                lens: per_slot(&g.lens, g.slots.len(), 4096.0),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> AudioFile {
        AudioFile {
            path: "x.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        }
    }

    #[test]
    fn every_setting_comes_back_and_the_usual_ones_are_not_written() {
        let mut f = FlexEdit::new(file(), FlexMode::Tempophone);
        let doc = to_doc(&f);
        assert!(doc.params.is_none() && doc.shapes.is_empty() && doc.transients.is_none());
        assert!(doc.sensitivity.is_none() && !doc.follows_groove);
        f.params = FlexParams {
            grain: 0.1,
            percussive: false,
            ..FlexParams::default()
        };
        f.shapes = vec![NoteShape {
            vibrato: 0.5,
            ..NoteShape::new(0.2, 0.7)
        }];
        f.transients = Some(vec![0.1, 0.5]);
        f.sensitivity = 0.8;
        f.groove = Some(9);
        let back = from_doc(&to_doc(&f), file());
        assert_eq!(back.params, f.params);
        assert_eq!(back.shapes, f.shapes);
        assert_eq!(back.transients, f.transients);
        assert_eq!(back.sensitivity, 0.8);
        assert_eq!(back.groove, Some(0));
        assert_eq!(back.mode, FlexMode::Tempophone);
    }

    #[test]
    fn wild_values_in_a_file_are_tamed() {
        let d = FlexDoc {
            shapes: vec![
                NoteShapeDoc {
                    start: f64::NAN,
                    end: 1.0,
                    ..NoteShapeDoc::default()
                },
                NoteShapeDoc {
                    start: 0.0,
                    end: 1.0,
                    vibrato: 1e9,
                    ..NoteShapeDoc::default()
                },
            ],
            transients: Some(vec![3.0, f64::INFINITY, -1.0, 1.0]),
            sensitivity: Some(f32::NAN),
            ..FlexDoc::default()
        };
        let f = from_doc(&d, file());
        assert_eq!(f.shapes.len(), 1);
        assert_eq!(f.shapes[0].vibrato, 4.0);
        assert_eq!(f.transients, Some(vec![1.0, 3.0]));
        assert_eq!(f.sensitivity, 0.5);
        let grooves = grooves_from_doc(&[
            GrooveDoc {
                name: "ok".into(),
                slots: vec![0.01; 16],
                ..Default::default()
            },
            GrooveDoc {
                name: "nan".into(),
                slots: vec![f64::NAN],
                ..Default::default()
            },
            GrooveDoc {
                name: "long".into(),
                slots: vec![0.0; 10_000],
                ..Default::default()
            },
        ]);
        assert_eq!(grooves.len(), 1);
        assert_eq!(grooves_to_doc(&grooves)[0].slots.len(), 16);
    }
}
