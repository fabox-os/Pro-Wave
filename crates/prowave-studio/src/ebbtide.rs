//! Ebbtide, the Fade tool of the Tracks area beyond the plain fade of one region (Tool menu >
//! Fade Tool):
//! - A drag on a selected audio region sets the same fade on every selected audio region.
//! - Option-click (Alt-click) on a fade, or on a crossfade, removes it.
//!
//! The curve of a fade is Swell's (`swell.rs`).
pub use crate::model::Project;
pub use crate::model::TrackKind;

/// Whether region `r` of track `t` is an audio region on an audio track.
fn is_audio_region(p: &Project, t: usize, r: usize) -> bool {
    p.tracks.get(t).is_some_and(|tr| {
        tr.kind == TrackKind::Audio && tr.regions.get(r).is_some_and(|x| x.audio.is_some())
    })
}

/// The regions a Fade tool drag on `at` sets the fade of: every selected audio region when `at`
/// is one of them, else `at` alone.
pub fn targets(
    p: &Project,
    selection: &[(usize, usize)],
    at: (usize, usize),
) -> Vec<(usize, usize)> {
    if selection.contains(&at) {
        let audio: Vec<(usize, usize)> = selection
            .iter()
            .copied()
            .filter(|&(t, r)| is_audio_region(p, t, r))
            .collect();
        if !audio.is_empty() {
            return audio;
        }
    }
    vec![at]
}

/// Sets the fade in (`fade_in`) or fade out of every region in `targets` to `beats` quarter
/// notes, no longer than the region.
pub fn set_fade(p: &mut Project, targets: &[(usize, usize)], fade_in: bool, beats: f32) {
    for &(t, r) in targets {
        let Some(len) = p
            .tracks
            .get(t)
            .and_then(|x| x.regions.get(r))
            .map(|reg| p.region_len_beats(reg) as f32)
        else {
            continue;
        };
        let params = &mut p.tracks[t].regions[r].params;
        if fade_in {
            params.fade_in = beats.min(len);
        } else {
            params.fade_out = beats.min(len);
        }
    }
}

/// Option-click with the Fade tool at `at` (quarter notes) on region `(t, r)`: the fade there,
/// or the crossfade, is removed. Returns whether there was one.
pub fn remove_at(p: &mut Project, (t, r): (usize, usize), at: f64) -> bool {
    if !is_audio_region(p, t, r) {
        return false;
    }
    let reg = &p.tracks[t].regions[r];
    let (start, end) = (p.region_start_beats(reg), p.region_end_beats(reg));
    let (eff_in, eff_out) = p.effective_fades(t, r);
    let on_in = eff_in > 0.0 && at >= start - 1e-9 && at <= start + f64::from(eff_in) + 1e-9;
    let on_out = eff_out > 0.0 && at <= end + 1e-9 && at >= end - f64::from(eff_out) - 1e-9;
    if !on_in && !on_out {
        return false;
    }
    if on_in {
        // A crossfade at the start is this region's flag; its own fade is its own length.
        p.tracks[t].regions[r].params.fade_in = 0.0;
        p.tracks[t].regions[r].params.crossfade = false;
    } else {
        p.tracks[t].regions[r].params.fade_out = 0.0;
        // A crossfade at the end belongs to the region that starts inside this one.
        let end_regions: Vec<usize> = (0..p.tracks[t].regions.len())
            .filter(|&j| {
                j != r && p.tracks[t].regions[j].params.crossfade && {
                    let o = &p.tracks[t].regions[j];
                    let os = p.region_start_beats(o);
                    start < os && os < end && p.region_end_beats(o) >= end
                }
            })
            .collect();
        for j in end_regions {
            p.tracks[t].regions[j].params.crossfade = false;
        }
    }
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{AudioRegion, TrackKind};

    /// An audio track with regions at bars 1, 3 and 5 (1 bar each), and a MIDI track region.
    fn rig(dir: &std::path::Path) -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Audio);
        p.add_track(TrackKind::Instrument);
        let path = dir.join("a.wav");
        prowave_engine::write_wav(&path, &vec![0.1; 48_000 * 2 * 4], 48_000).unwrap();
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        for bar in [1.0, 3.0, 5.0] {
            p.tracks[0].regions.push(crate::model::Region {
                name: "A".into(),
                start_bar: bar,
                len_bars: 1.0,
                notes: Vec::new(),
                controls: Vec::new(),
                folder: None,
                audio: Some(AudioRegion {
                    file: file.clone(),
                    peaks: Default::default(),
                    flex: None,
                    follow: None,
                    start_frame: 0,
                    len_frames: None,
                }),
                params: Default::default(),
                generated: None,
                aria: None,
                ..Default::default()
            });
        }
        p.add_empty_region(1, 1.0).unwrap();
        p
    }

    #[test]
    fn a_drag_on_a_selected_audio_region_takes_every_selected_audio_region() {
        let dir = tempfile::tempdir().unwrap();
        let p = rig(dir.path());
        let sel = [(0, 0), (0, 2), (1, 0)];
        assert_eq!(
            targets(&p, &sel, (0, 0)),
            vec![(0, 0), (0, 2)],
            "not the MIDI one"
        );
        // On a region that is not selected: it alone.
        assert_eq!(targets(&p, &sel, (0, 1)), vec![(0, 1)]);
        assert_eq!(targets(&p, &[], (0, 1)), vec![(0, 1)]);
    }

    #[test]
    fn set_fade_sets_fade_in_or_out_no_longer_than_the_region() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = rig(dir.path());
        let len = p.region_len_beats(&p.tracks[0].regions[0]) as f32;
        set_fade(&mut p, &[(0, 0), (0, 2)], true, 1.5);
        assert_eq!(p.tracks[0].regions[0].params.fade_in, 1.5);
        assert_eq!(p.tracks[0].regions[2].params.fade_in, 1.5);
        assert_eq!(p.tracks[0].regions[1].params.fade_in, 0.0);
        set_fade(&mut p, &[(0, 0)], false, 999.0);
        assert_eq!(p.tracks[0].regions[0].params.fade_out, len);
    }

    #[test]
    fn option_click_removes_the_fade_under_it_and_a_crossfade() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = rig(dir.path());
        p.tracks[0].regions[0].params.fade_in = 1.0;
        p.tracks[0].regions[0].params.fade_out = 2.0;
        let (start, end) = {
            let r = &p.tracks[0].regions[0];
            (p.region_start_beats(r), p.region_end_beats(r))
        };
        // Not on a fade: nothing.
        assert!(!remove_at(&mut p, (0, 0), start + 1.5));
        assert!(remove_at(&mut p, (0, 0), start + 0.5));
        assert_eq!(p.tracks[0].regions[0].params.fade_in, 0.0);
        assert_eq!(
            p.tracks[0].regions[0].params.fade_out, 2.0,
            "the other fade stays"
        );
        assert!(remove_at(&mut p, (0, 0), end - 1.0));
        assert_eq!(p.tracks[0].regions[0].params.fade_out, 0.0);
        // A crossfade: region 1 overlaps region 0's end and crossfades with it.
        p.tracks[0].regions[1].start_bar = 1.5;
        p.tracks[0].regions[1].params.crossfade = true;
        let at = p.region_start_beats(&p.tracks[0].regions[1]) + 0.1;
        assert!(p.effective_fades(0, 1).0 > 0.0);
        assert!(remove_at(&mut p, (0, 1), at));
        assert!(!p.tracks[0].regions[1].params.crossfade);
        // A MIDI region has no fades to remove.
        assert!(!remove_at(&mut p, (1, 0), 0.5));
    }
}
