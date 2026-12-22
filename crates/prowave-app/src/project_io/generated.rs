//! Pattern and Drummer regions to and from the project file.
use crate::model::{Generated, Generator};
use crate::pattern::{
    Direction, DrumStyle, DrummerParams, PatternParams, PatternRow, RowOptions, StepRate, MAX_ROWS,
    MAX_STEPS,
};
use prowave_project::{DrummerDoc, PatternDoc, PatternRowDoc, RegionDoc, RowOptionsDoc};

pub(crate) fn pattern_to_doc(p: &PatternParams) -> PatternDoc {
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
                opts: options_to_doc(&r.opts),
            })
            .collect(),
        direction: p.direction.name().into(),
        seed: p.seed,
        mono: p.mono,
    }
}

fn options_to_doc(o: &RowOptions) -> Option<RowOptionsDoc> {
    (*o != RowOptions::default()).then(|| RowOptionsDoc {
        name: o.name.clone(),
        mute: o.mute,
        solo: o.solo,
        rate: o.rate.map_or_else(String::new, |r| r.name().into()),
        direction: o.direction.map_or_else(String::new, |d| d.name().into()),
        loop_start: o.loop_start,
        loop_end: o.loop_end,
        offset: o.offset,
        gate: o.gate.clone(),
        note: o.note.clone(),
        octave: o.octave.clone(),
        skip: o.skip.clone(),
        subrows: o.subrows,
    })
}

fn options_from_doc(d: Option<&RowOptionsDoc>) -> RowOptions {
    let Some(d) = d else {
        return RowOptions::default();
    };
    let list = |n: usize| n.min(MAX_STEPS);
    RowOptions {
        name: d.name.clone(),
        mute: d.mute,
        solo: d.solo,
        rate: (!d.rate.is_empty()).then(|| StepRate::from_name(&d.rate)),
        direction: (!d.direction.is_empty()).then(|| Direction::from_name(&d.direction)),
        loop_start: d.loop_start,
        loop_end: d.loop_end,
        offset: d.offset,
        gate: d.gate[..list(d.gate.len())].to_vec(),
        note: d.note[..list(d.note.len())].to_vec(),
        octave: d.octave[..list(d.octave.len())].to_vec(),
        skip: d.skip[..list(d.skip.len())].to_vec(),
        subrows: d.subrows,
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
pub(crate) fn pattern_from_doc(d: &PatternDoc) -> PatternParams {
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
                opts: options_from_doc(row.opts.as_ref()),
            })
            .collect(),
        direction: Direction::from_name(&d.direction),
        seed: d.seed,
        mono: d.mono,
    };
    p.tidy();
    p
}

pub(super) fn generated_from_doc(r: &RegionDoc) -> Option<Generated> {
    if let Some(d) = &r.pattern {
        return Some(Generated::new(Generator::Pattern(pattern_from_doc(d))));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rows_settings_and_values_come_back() {
        let mut p = PatternParams::drums();
        p.mono = true;
        p.direction = Direction::Wander;
        let o = &mut p.rows[1].opts;
        o.name = "Rim".into();
        (o.mute, o.solo, o.subrows) = (true, true, true);
        o.rate = Some(StepRate::Eighth);
        o.direction = Some(Direction::Shuffle);
        (o.loop_start, o.loop_end, o.offset) = (2, 9, 3);
        o.set_gate(3, 40);
        o.set_note(4, -5);
        o.set_octave(5, 2);
        o.set_skip(6, true);
        p.tidy();
        assert_eq!(pattern_from_doc(&pattern_to_doc(&p)), p);
    }
}
