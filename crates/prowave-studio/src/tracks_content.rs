//! The Tracks area's Slide and Rotate tools.
use crate::i18n::tr;
use crate::model::AudioRegion;
use crate::model::Note;
pub use crate::model::Project;
use crate::model::Region;

/// A Slide or Rotate drag under way.
pub struct ContentDrag {
    pub at: (usize, usize),
    pub from_beat: f64,
    /// The region as it was.
    pub was: Box<Region>,
    pub moved: f64,
}

/// Slides (or, with `rotate`, turns round) what is in region `(t, r)` by `by` quarter notes, as
/// the Slide and Rotate tools do. The edges of the region stay where they are.
pub fn shift(p: &mut Project, (t, r): (usize, usize), by: f64, rotate: bool) -> Result<(), String> {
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
pub fn refusal(region: &Region) -> Option<&'static str> {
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
pub fn slid(was: &Region, by: f32, len: f32) -> (Vec<Note>, Vec<crate::model::Control>) {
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
pub fn rotated(was: &Region, by: f32, len: f32) -> (Vec<Note>, Vec<crate::model::Control>) {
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
pub fn slid_audio(a: &AudioRegion, by: i64) -> AudioRegion {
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
pub fn rotated_audio(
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
