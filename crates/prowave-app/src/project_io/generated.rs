//! Pattern and Drummer regions to and from the project file.
use crate::model::{Generated, Generator};
use crate::pattern::{
    Direction, DrumStyle, DrummerParams, PatternParams, PatternRow, StepRate, MAX_ROWS, MAX_STEPS,
};
use prowave_project::{DrummerDoc, PatternDoc, PatternRowDoc, RegionDoc};

pub(super) fn pattern_to_doc(p: &PatternParams) -> PatternDoc {
    PatternDoc {
        steps: p.steps,
        rate: p.rate.name().into(),
        swing: p.swing,
        gate: p.gate,
        rows: p
            .rows
            .iter()
            .map(|r| PatternRowDoc {
                pitch: r.pitch,
                // Trailing steps that are as a new step is are not written.
                steps: trimmed(&r.steps, 0),
                chance: trimmed(&r.chance, 100),
                tie: trimmed(&r.tie, false),
                repeat: trimmed(&r.repeat, 1),
            })
            .collect(),
        direction: p.direction.name().into(),
        seed: p.seed,
    }
}

/// `list` without the values at its end that are `default`.
fn trimmed<T: PartialEq + Copy>(list: &[T], default: T) -> Vec<T> {
    let end = list
        .iter()
        .rposition(|v| *v != default)
        .map_or(0, |i| i + 1);
    list[..end].to_vec()
}

pub(super) fn drummer_to_doc(d: &DrummerParams) -> DrummerDoc {
    DrummerDoc {
        style: d.style.name().into(),
        complexity: d.complexity,
        loudness: d.loudness,
        swing: d.swing,
        fills: d.fills,
        parts: d.parts,
        seed: d.seed,
        drummer: d.drummer,
        follow: d.follow.clone(),
    }
}

/// The settings a region document holds for a Pattern or Drummer region, repaired. The key of
/// the notes is set once the whole project is built (`Project::stamp_generated`).
pub(super) fn generated_from_doc(r: &RegionDoc) -> Option<Generated> {
    if let Some(d) = &r.pattern {
        let mut p = PatternParams {
            steps: d.steps,
            rate: StepRate::from_name(&d.rate),
            swing: d.swing,
            gate: d.gate,
            rows: d
                .rows
                .iter()
                .take(MAX_ROWS)
                .map(|row| PatternRow {
                    pitch: row.pitch,
                    steps: row.steps.iter().copied().take(MAX_STEPS).collect(),
                    chance: row.chance.iter().copied().take(MAX_STEPS).collect(),
                    tie: row.tie.iter().copied().take(MAX_STEPS).collect(),
                    repeat: row.repeat.iter().copied().take(MAX_STEPS).collect(),
                })
                .collect(),
            direction: Direction::from_name(&d.direction),
            seed: d.seed,
        };
        p.tidy();
        return Some(Generated::new(Generator::Pattern(p)));
    }
    r.drummer.as_ref().map(|d| {
        let mut p = DrummerParams {
            style: DrumStyle::from_name(&d.style),
            complexity: d.complexity,
            loudness: d.loudness,
            swing: d.swing,
            fills: d.fills,
            parts: d.parts,
            seed: d.seed,
            drummer: d.drummer,
            follow: d.follow.clone(),
        };
        p.tidy();
        Generated::new(Generator::Drummer(p))
    })
}
