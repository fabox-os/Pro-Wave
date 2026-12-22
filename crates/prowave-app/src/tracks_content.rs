//! The Tracks area's Slide and Rotate tools.

use egui::Ui;

use crate::i18n::tr;
use crate::model::{AudioRegion, Note, Project, Region};
use crate::tracks_area::{TrackTool, TracksView};
use crate::tracks_tools::Ctx;

/// A Slide or Rotate drag under way.
pub(crate) struct ContentDrag {
    at: (usize, usize),
    from_beat: f64,
    /// The region as it was.
    was: Box<Region>,
    moved: f64,
}

/// The Slide and Rotate tools: dragging moves what is in the region while its edges stay put.
/// Slide shows other parts of the recording; Rotate brings what leaves one end in at the other.
pub(crate) fn content(
    ui: &Ui,
    p: &mut Project,
    v: &mut TracksView,
    status: &mut Option<String>,
    c: &Ctx,
    changed: &mut bool,
) {
    let (t, r) = c.at;
    if c.resp.drag_started() {
        let region = &p.tracks[t].regions[r];
        if let Some(message) = refusal(region) {
            *status = Some(message.into());
            return;
        }
        if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
            v.tools.content = Some(ContentDrag {
                at: c.at,
                from_beat: (c.beat_of)(o.x),
                was: Box::new(region.clone()),
                moved: 0.0,
            });
        }
    }
    let Some(mut drag) = v.tools.content.take().filter(|d| d.at == c.at) else {
        return;
    };
    if let Some(pt) = c.resp.interact_pointer_pos() {
        drag.moved = (c.snap)((c.beat_of)(pt.x)) - (c.snap)(drag.from_beat);
    }
    let rotate = c.tool == TrackTool::Rotate;
    let len = p.region_len_beats(&drag.was);
    let secs = {
        let map = p.tempo_map();
        let start = p.region_start_beats(&drag.was);
        map.seconds_at(start + drag.moved) - map.seconds_at(start)
    };
    if drag.was.audio.is_none() {
        let (notes, controls) = if rotate {
            rotated(&drag.was, drag.moved as f32, len as f32)
        } else {
            slid(&drag.was, drag.moved as f32, len as f32)
        };
        let region = &mut p.tracks[t].regions[r];
        region.notes = notes;
        region.controls = controls;
    } else if !rotate {
        if let Some(a) = &drag.was.audio {
            let by = (secs * f64::from(a.file.sample_rate)).round() as i64;
            let by = if drag.was.params.reverse { -by } else { by };
            p.tracks[t].regions[r].audio = Some(slid_audio(a, by));
        }
    }
    let shown = drag.moved;
    crate::drag_feedback::drag_feedback(ui.ctx(), c.resp, || format!("{shown:+.3}"));
    if c.resp.drag_stopped() {
        if let (true, Some(a)) = (rotate, &drag.was.audio) {
            let by = (secs * f64::from(a.file.sample_rate)).round() as i64;
            let by = if drag.was.params.reverse { -by } else { by };
            if by != 0 {
                match rotated_audio(a, by, &drag.was.name, &crate::project_io::recordings_dir()) {
                    Ok(audio) => p.tracks[t].regions[r].audio = Some(audio),
                    Err(e) => *status = Some(e),
                }
            }
        } else if drag.was.audio.as_ref() == p.tracks[t].regions[r].audio.as_ref()
            && drag.was.audio.is_some()
            && drag.moved != 0.0
        {
            *status = Some(tr("The region has nothing of its recording left to slide to").into());
        }
        *changed = true;
    } else {
        v.tools.content = Some(drag);
    }
}

/// Slides (or, with `rotate`, turns round) what is in region `(t, r)` by `by` quarter notes, as
/// the Slide and Rotate tools do. The edges of the region stay where they are.
pub(crate) fn shift(
    p: &mut Project,
    (t, r): (usize, usize),
    by: f64,
    rotate: bool,
) -> Result<(), String> {
    let was = p.tracks[t].regions[r].clone();
    if let Some(why) = refusal(&was) {
        return Err(why.into());
    }
    let len = p.region_len_beats(&was);
    if let Some(a) = &was.audio {
        let map = p.tempo_map();
        let start = p.region_start_beats(&was);
        let secs = map.seconds_at(start + by) - map.seconds_at(start);
        let frames = (secs * f64::from(a.file.sample_rate)).round() as i64;
        let frames = if was.params.reverse { -frames } else { frames };
        p.tracks[t].regions[r].audio = Some(if rotate {
            rotated_audio(a, frames, &was.name, &crate::project_io::recordings_dir())?
        } else {
            slid_audio(a, frames)
        });
    } else {
        let (notes, controls) = if rotate {
            rotated(&was, by as f32, len as f32)
        } else {
            slid(&was, by as f32, len as f32)
        };
        let region = &mut p.tracks[t].regions[r];
        region.notes = notes;
        region.controls = controls;
    }
    p.song_rev += 1;
    Ok(())
}

/// Why what is in `region` cannot be moved.
fn refusal(region: &Region) -> Option<&'static str> {
    if region.folder.is_some() {
        Some(tr("Flatten the take folder first"))
    } else if region.generated.is_some() {
        Some(tr("Convert the region to MIDI first"))
    } else if region.audio.as_ref().is_some_and(|a| a.flex.is_some()) {
        Some(tr("Remove the region's Flex edits first"))
    } else {
        None
    }
}

/// The notes and controllers of `was` moved `by` beats; what leaves the region is dropped.
fn slid(was: &Region, by: f32, len: f32) -> (Vec<Note>, Vec<crate::model::Control>) {
    let inside = |start: f32| start >= 0.0 && start < len;
    let notes = was
        .notes
        .iter()
        .filter(|n| inside(n.start + by))
        .map(|n| Note {
            start: n.start + by,
            len: n.len.min(len - (n.start + by)),
            ..*n
        })
        .collect();
    let controls = was
        .controls
        .iter()
        .filter(|c| inside(c.start + by))
        .map(|c| crate::model::Control {
            start: c.start + by,
            ..*c
        })
        .collect();
    (notes, controls)
}

/// The notes and controllers of `was` turned round by `by` beats within the region.
fn rotated(was: &Region, by: f32, len: f32) -> (Vec<Note>, Vec<crate::model::Control>) {
    if len <= 0.0 {
        return (was.notes.clone(), was.controls.clone());
    }
    let turned = |start: f32| (start + by).rem_euclid(len);
    let mut notes: Vec<Note> = was
        .notes
        .iter()
        .map(|n| {
            let start = turned(n.start);
            Note {
                start,
                len: n.len.min(len - start),
                ..*n
            }
        })
        .collect();
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut controls: Vec<_> = was
        .controls
        .iter()
        .map(|c| crate::model::Control {
            start: turned(c.start),
            ..*c
        })
        .collect();
    controls.sort_by(|a, b| a.start.total_cmp(&b.start));
    (notes, controls)
}

/// `a` playing the part of its recording `by` frames earlier (its sound moves later), as far as
/// the recording goes.
fn slid_audio(a: &AudioRegion, by: i64) -> AudioRegion {
    let (start, len) = a.part();
    let last = a.file.frames.saturating_sub(len);
    let start = (start as i64 - by).clamp(0, last as i64) as u64;
    if (start, len) == a.part() {
        return a.clone();
    }
    AudioRegion {
        start_frame: start,
        len_frames: Some(len),
        ..a.clone()
    }
}

/// The region's part of its recording turned round by `by` frames, written to a new file in
/// `dir`. The recording itself is not changed.
fn rotated_audio(
    a: &AudioRegion,
    by: i64,
    name: &str,
    dir: &std::path::Path,
) -> Result<AudioRegion, String> {
    let (start, len) = a.part();
    let all = a
        .file
        .read_stereo_up_to(crate::audio_takes::MAX_SECONDS, |_, _| true)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let from = (start as usize * 2).min(all.len());
    let to = ((start + len) as usize * 2).min(all.len());
    let mut part = all[from..to].to_vec();
    if part.len() >= 2 {
        let frames = (part.len() / 2) as i64;
        part.rotate_right(by.rem_euclid(frames) as usize * 2);
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(40)
        .collect();
    let file =
        crate::audio_takes::write(dir, &format!("{stem} rotated"), &part, a.file.sample_rate)?;
    Ok(crate::audio_takes::region_of(file))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Control, TrackKind};

    fn note(start: f32, len: f32) -> Note {
        Note {
            start,
            len,
            pitch: 60,
            vel: 90,
            art: 0,
            chan: 0,
        }
    }

    fn midi_region() -> Region {
        let mut p = Project::empty();
        let t = p.add_track(TrackKind::Instrument);
        let r = p.add_midi_region(t, 1.0, 1.0).unwrap();
        let mut region = p.tracks[t].regions[r].clone();
        region.notes = vec![note(0.0, 1.0), note(3.0, 1.0)];
        region.controls = vec![Control {
            start: 2.0,
            num: 64,
            val: 127,
            chan: 0,
        }];
        region
    }

    #[test]
    fn slide_drops_what_leaves_the_region_and_rotate_brings_it_round() {
        let region = midi_region();
        let (notes, controls) = slid(&region, 1.5, 4.0);
        assert_eq!(notes, vec![note(1.5, 1.0)]);
        assert_eq!(controls[0].start, 3.5);
        let (notes, controls) = rotated(&region, 1.5, 4.0);
        assert_eq!(notes, vec![note(0.5, 1.0), note(1.5, 1.0)]);
        assert_eq!(controls[0].start, 3.5);
        let (notes, _) = rotated(&region, -0.5, 4.0);
        assert_eq!(notes, vec![note(2.5, 1.0), note(3.5, 0.5)]);
    }

    fn audio(dir: &std::path::Path) -> AudioRegion {
        let path = dir.join("ramp.wav");
        let ramp: Vec<f32> = (0..1000).flat_map(|i| [i as f32 / 1000.0; 2]).collect();
        prowave_engine::write_wav(&path, &ramp, 48_000).unwrap();
        crate::audio_takes::region_of(prowave_engine::AudioFile::open(&path).unwrap())
    }

    #[test]
    fn sliding_audio_shows_another_part_and_stops_at_the_ends() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = audio(dir.path());
        (a.start_frame, a.len_frames) = (300, Some(400));
        assert_eq!(slid_audio(&a, 100).part(), (200, 400));
        assert_eq!(slid_audio(&a, -100).part(), (400, 400));
        assert_eq!(slid_audio(&a, 900).part(), (0, 400));
        assert_eq!(slid_audio(&a, -900).part(), (600, 400));
        (a.start_frame, a.len_frames) = (0, None);
        assert_eq!(slid_audio(&a, 50).len_frames, None, "nothing to slide to");
    }

    #[test]
    fn rotating_audio_writes_the_turned_part_and_leaves_the_recording() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = audio(dir.path());
        (a.start_frame, a.len_frames) = (100, Some(400));
        let turned = rotated_audio(&a, 100, "Vox", &dir.path().join("made")).unwrap();
        assert_eq!(turned.part(), (0, 400));
        let samples = turned.file.read_stereo().unwrap();
        // The last 100 frames of the part now come first.
        assert!((samples[0] - 0.4).abs() < 1e-3, "{}", samples[0]);
        assert!((samples[200] - 0.1).abs() < 1e-3, "{}", samples[200]);
        assert_eq!(a.file.read_stereo().unwrap().len(), 2000);
    }
}
