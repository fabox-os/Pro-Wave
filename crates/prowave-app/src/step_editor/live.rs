//! Notes played while the Step Sequencer learns rows or records live (Logic: Learn (Add) and
//! Live Record).
use crate::model::{Generator, Project};
use crate::pattern::{PatternParams, PatternRow, MAX_ROWS};
use crate::recorder::LiveNote;
use crate::UiState;

/// The Pattern region the Step Sequencer shows.
pub(crate) fn pattern_region(p: &Project, s: &UiState) -> Option<(usize, usize)> {
    crate::editor_pane::region_for(p, s, |r| {
        matches!(
            r.generated.as_ref().map(|g| &g.source),
            Some(Generator::Pattern(_))
        )
    })
}

/// The row of `pitch`, added at the bottom if the pattern has none and has room.
fn row_for(pat: &mut PatternParams, pitch: u8) -> Option<usize> {
    if let Some(r) = pat.rows.iter().position(|row| row.pitch == pitch) {
        return Some(r);
    }
    (pat.rows.len() < MAX_ROWS).then(|| {
        pat.rows.push(PatternRow::new(pitch));
        pat.rows.len() - 1
    })
}

/// Gives the notes just played to the Step Sequencer: Learn adds a row for a new pitch, Live
/// Record also switches on the step nearest the playhead.
pub(crate) fn hear(p: &mut Project, s: &mut UiState, notes: &[LiveNote]) {
    if !(s.steps.learn || s.steps.live) {
        return;
    }
    let Some((ti, ri)) = pattern_region(p, s) else {
        return;
    };
    let region = &p.tracks[ti].regions[ri];
    let beat = p.position_beats - p.region_start_beats(region);
    let recording = s.steps.live && p.playing && beat >= 0.0 && beat < p.region_len_beats(region);
    let Some(Generator::Pattern(mut pat)) = region.generated.as_ref().map(|g| g.source.clone())
    else {
        return;
    };
    let before = pat.clone();
    for note in notes {
        let LiveNote::On { pitch, vel } = *note else {
            continue;
        };
        if !(s.steps.learn || recording) {
            continue;
        }
        let Some(r) = row_for(&mut pat, pitch) else {
            continue;
        };
        if recording {
            let row = &pat.rows[r];
            let half = row.opts.rate.unwrap_or(pat.rate).beats() / 2.0;
            if let Some(k) = pat.row_step_at(row, beat + half) {
                pat.rows[r].steps[k] = vel.clamp(1, 127);
                pat.keep_mono(r, k);
            }
        }
    }
    if pat != before {
        pat.tidy();
        if let Some(g) = p.tracks[ti].regions[ri].generated.as_mut() {
            g.source = Generator::Pattern(pat);
        }
        p.regenerate(ti, ri);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn pattern(p: &Project, t: usize, r: usize) -> PatternParams {
        match &p.tracks[t].regions[r].generated.as_ref().unwrap().source {
            Generator::Pattern(x) => x.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn learn_adds_rows_and_live_record_writes_the_step_at_the_playhead() {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_generated_region(t, false, 1.0).unwrap();
        let mut s = UiState::new();
        s.tracks.select_only(t, r);
        p.selected_track = t;
        let on = |pitch| [LiveNote::On { pitch, vel: 77 }];
        let rows = pattern(&p, t, r).rows.len();

        hear(&mut p, &mut s, &on(31));
        assert_eq!(
            pattern(&p, t, r).rows.len(),
            rows,
            "nothing without a mode on"
        );
        s.steps.learn = true;
        hear(&mut p, &mut s, &on(31));
        hear(&mut p, &mut s, &on(31));
        assert_eq!(pattern(&p, t, r).rows.len(), rows + 1);
        assert!(p.tracks[t].regions[r].notes.iter().all(|n| n.pitch != 31));

        s.steps.learn = false;
        s.steps.live = true;
        // Stopped: nothing is written.
        hear(&mut p, &mut s, &on(31));
        assert!(p.tracks[t].regions[r].notes.iter().all(|n| n.pitch != 31));
        p.playing = true;
        // Just before the fifth sixteenth: it goes to that step.
        p.position_beats = 0.95;
        hear(&mut p, &mut s, &on(31));
        assert_eq!(pattern(&p, t, r).rows[rows].steps[4], 77);
        assert!(p.tracks[t].regions[r]
            .notes
            .iter()
            .any(|n| n.pitch == 31 && (n.start - 1.0).abs() < 1e-6));
    }
}
