//! Time stretching regions (Logic: Time Stretch Region Length to Locators, to Nearest Bar):
//! notes, controller events and region automation move with the length, and recorded audio is
//! stretched with Flex markers.

use prowave_engine::WarpPoint;

use crate::model::Project;

/// The length in beats a region is stretched to.
#[derive(Clone, Copy)]
pub(super) enum Target {
    /// As long as the cycle.
    Locators,
    /// Whole bars, the nearest number of them.
    NearestBar,
    /// Up to the next region of the track.
    NextRegion,
}

/// A region is stretched to no less than a quarter and no more than four times its length.
const FACTORS: std::ops::RangeInclusive<f64> = 0.25..=4.0;

/// The beat at which region `(t, r)` is to end.
fn target_end(p: &Project, t: usize, r: usize, target: Target) -> Option<f64> {
    let region = &p.tracks[t].regions[r];
    let start = p.region_start_beats(region);
    let end = match target {
        Target::Locators => start + (p.cycle_end - p.cycle_start),
        Target::NearestBar => {
            let first = f64::from(region.start_bar - 1.0);
            let bars = f64::from(region.len_bars).round().max(1.0);
            p.bar_to_beats(first + bars)
        }
        Target::NextRegion => p.tracks[t]
            .regions
            .iter()
            .map(|other| p.region_start_beats(other))
            .filter(|&at| at > start + 1e-3)
            .min_by(f64::total_cmp)?,
    };
    (end > start + 1e-3).then_some(end)
}

fn scale_midi(p: &mut Project, (t, r): (usize, usize), factor: f64) {
    let f = factor as f32;
    let region = &mut p.tracks[t].regions[r];
    for n in &mut region.notes {
        (n.start, n.len) = (n.start * f, n.len * f);
    }
    for c in &mut region.controls {
        c.start *= f;
    }
    for point in region.auto.lanes.iter_mut().flat_map(|l| &mut l.points) {
        point.beat *= factor;
    }
}

/// Stretches the whole recording by `factor` with Flex markers, so the part the region plays
/// grows with it.
fn stretch_audio(p: &mut Project, (t, r): (usize, usize), factor: f64) {
    let Some(mode) = p.tracks[t].regions[r].audio.as_ref().map(|a| {
        a.flex
            .as_ref()
            .map(|f| f.mode)
            .or(p.tracks[t].params.flex_mode)
            .unwrap_or(prowave_engine::FlexMode::Polyphonic)
    }) else {
        return;
    };
    crate::flex_edit::set_mode(p, t, r, mode);
    let Some(a) = p.tracks[t].regions[r].audio.as_mut() else {
        return;
    };
    a.start_frame = (a.start_frame as f64 * factor).round() as u64;
    a.len_frames = a.len_frames.map(|f| (f as f64 * factor).round() as u64);
    let Some(flex) = &mut a.flex else { return };
    let duration = flex.original.duration_secs();
    let length = flex.length();
    flex.markers.retain(|m| m.src < duration - 0.002);
    for m in &mut flex.markers {
        m.dst *= factor;
    }
    flex.markers.push(WarpPoint {
        src: duration,
        dst: length * factor,
    });
}

/// Stretches region `(t, r)` so that it ends at `end`; whether it did.
fn stretch(p: &mut Project, at: (usize, usize), end: f64) -> bool {
    let (t, r) = at;
    let region = &p.tracks[t].regions[r];
    if region.folder.is_some() || region.generated.is_some() {
        return false;
    }
    let (start, old_end) = (p.region_start_beats(region), p.region_end_beats(region));
    let audio = region.audio.is_some();
    // Audio keeps time in seconds, whatever the tempo does.
    let factor = if audio {
        let map = p.tempo_map();
        let seconds = |beat: f64| map.seconds_at(beat) - map.seconds_at(start);
        seconds(end) / seconds(old_end).max(1e-6)
    } else {
        (end - start) / (old_end - start).max(1e-6)
    };
    if !FACTORS.contains(&factor) || (factor - 1.0).abs() < 1e-4 {
        return false;
    }
    if audio {
        stretch_audio(p, at, factor);
    } else {
        scale_midi(p, at, factor);
    }
    let bars = p.beats_to_bar(end) as f32 - (p.tracks[t].regions[r].start_bar - 1.0);
    p.tracks[t].regions[r].len_bars = bars.max(1.0 / 64.0);
    true
}

/// Stretches every one of `picked`.
pub(super) fn run(p: &mut Project, picked: &[(usize, usize)], target: Target) {
    let mut changed = false;
    for &(t, r) in picked {
        if let Some(end) = target_end(p, t, r, target) {
            changed |= stretch(p, (t, r), end);
        }
    }
    if changed {
        p.song_rev += 1;
    }
}

#[cfg(test)]
#[path = "region_stretch_tests.rs"]
mod tests;
