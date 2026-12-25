use super::build_machine;
use super::DrumsUse;
use super::PadUse;
use crate::i18n::tr;
pub use crate::model::Project;
use crate::piano_roll::Audition;
use crate::ViewState;
use prowave_engine::drum_machine::key_of;
use prowave_engine::drum_machine::PadKind;
use prowave_engine::drum_machine::MAX_CHOKE;
use prowave_engine::drum_machine::PADS;
use std::path::PathBuf;

/// How long Preview Pad holds its note, in seconds.
pub const PREVIEW_SECONDS: f64 = 0.5;

/// The longest sound Resample Pad records, in seconds.
const RESAMPLE_SECONDS: usize = 10;

const RESAMPLE_RATE: u32 = 48_000;

/// The track whose kit the commands work on: the Drum Machine window's, the selected track's,
/// or the one the selected pad track belongs to.
pub fn target(p: &mut Project, s: &mut ViewState) -> Option<usize> {
    p.sync_pad_tracks();
    let has_kit = |p: &Project, t: usize| p.tracks.get(t).is_some_and(|t| t.drums.is_some());
    let at = p.selected_track;
    let found = s
        .show_drum_machine
        .filter(|&t| has_kit(p, t))
        .or_else(|| has_kit(p, at).then_some(at))
        .or_else(|| p.drum_parent_of(at));
    if found.is_none() {
        s.status = Some(tr("Select a Drum Machine track first").into());
    }
    found
}

/// Selects the pad after or before the selected one and shows it.
pub fn select_step(p: &mut Project, s: &mut ViewState, forward: bool) {
    let Some(ti) = target(p, s) else { return };
    let at = s.drum_pad.min(PADS - 1);
    s.drum_pad = if forward {
        (at + 1) % PADS
    } else {
        (at + PADS - 1) % PADS
    };
    s.show_drum_machine = Some(ti);
}

/// Ends the preview of a pad once it has sounded long enough, `now` in seconds. Returns
/// whether one still sounds, to be looked at again soon.
pub fn end_preview(s: &mut ViewState, now: f64) -> bool {
    let Some((pitch, until)) = s.key_commands.memory.pad_preview else {
        return false;
    };
    match until {
        None => s.key_commands.memory.pad_preview = Some((pitch, Some(now + PREVIEW_SECONDS))),
        Some(until) if now >= until => stop_preview(s),
        Some(_) => {}
    }
    true
}

pub fn preview(p: &mut Project, s: &mut ViewState) {
    let Some(ti) = target(p, s) else { return };
    stop_preview(s);
    let pitch = key_of(s.drum_pad.min(PADS - 1));
    s.audition.push(Audition::On {
        pitch,
        vel: 110,
        track: u16::try_from(ti).unwrap_or(u16::MAX),
    });
    s.key_commands.memory.pad_preview = Some((pitch, None));
    s.show_drum_machine = Some(ti);
}

pub fn stop_preview(s: &mut ViewState) {
    if let Some((pitch, _)) = s.key_commands.memory.pad_preview.take() {
        s.audition.push(Audition::Off { pitch });
    }
}

/// Mutes or solos the selected pad's channel strip.
pub fn toggle(p: &mut Project, s: &mut ViewState, solo: bool) {
    let Some(ti) = target(p, s) else { return };
    let pad = s.drum_pad.min(PADS - 1);
    let Some(track) = p.pad_track(ti, pad).and_then(|t| p.tracks.get_mut(t)) else {
        s.status = Some(tr("A pad with a sound has a channel strip").into());
        return;
    };
    if solo {
        track.solo = !track.solo;
    } else {
        track.mute = !track.mute;
    }
    p.song_rev += 1;
}

/// Changes the selected pad.
fn edit(p: &mut Project, s: &mut ViewState, change: impl FnOnce(&mut PadUse)) {
    let Some(ti) = target(p, s) else { return };
    let Some(mut kit) = p.tracks[ti].drums.clone() else {
        return;
    };
    change(&mut kit.pads[s.drum_pad.min(PADS - 1)]);
    s.show_drum_machine = Some(ti);
    if p.tracks[ti].drums.as_ref() != Some(&kit) {
        p.set_drums(ti, kit);
        p.song_rev += 1;
    }
}

/// Assigns the pad to an exclusive (choke) group, 0 for none.
pub fn exclusive_group(p: &mut Project, s: &mut ViewState, group: u8) {
    edit(p, s, |pad| pad.settings.choke = group.min(MAX_CHOKE));
}

pub fn clear(p: &mut Project, s: &mut ViewState) {
    edit(p, s, |pad| {
        pad.settings = PadKind::Empty.settings();
        pad.sampler = None;
    });
}

/// What the pad plays, rendered on its own.
fn render(kit: &DrumsUse, pad: usize) -> Vec<f32> {
    let mut alone = kit.clone();
    for (i, other) in alone.pads.iter_mut().enumerate() {
        if i != pad {
            other.settings = PadKind::Empty.settings();
            other.sampler = None;
        }
    }
    let mut machine = build_machine(&alone, RESAMPLE_RATE as f32);
    machine.note_on(key_of(pad), 110);
    let rate = RESAMPLE_RATE as usize;
    let mut pcm = Vec::new();
    let mut quiet = 0;
    while pcm.len() < RESAMPLE_SECONDS * rate * 2 && quiet < rate / 2 {
        let (l, r) = machine.render();
        pcm.extend([l, r]);
        quiet = if l.abs().max(r.abs()) < 1e-4 {
            quiet + 1
        } else {
            0
        };
    }
    let heard = pcm
        .iter()
        .rposition(|x| x.abs() >= 1e-4)
        .map_or(0, |i| i + 1);
    pcm.truncate(heard.next_multiple_of(2));
    pcm
}

/// Resample Pad: what the pad plays becomes its sample, in a new file.
pub fn resample(p: &mut Project, s: &mut ViewState) {
    let Some(ti) = target(p, s) else { return };
    let pad = s.drum_pad.min(PADS - 1);
    let Some(kit) = p.tracks[ti].drums.clone() else {
        return;
    };
    let pcm = render(&kit, pad);
    if pcm.is_empty() {
        s.status = Some(tr("This pad makes no sound").into());
        return;
    }
    match write(&pcm, pad) {
        Ok(path) => edit(p, s, |used| {
            used.set_sound(pad, &path);
            used.settings.tune = 0.0;
        }),
        Err(e) => s.status = Some(e),
    }
}

fn write(pcm: &[f32], pad: usize) -> Result<PathBuf, String> {
    let dir = crate::project_io::session_media_dir().join("resampled");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = |n: u32| dir.join(format!("Pad {} {n}.wav", pad + 1));
    let path = (1..10_000)
        .map(name)
        .find(|path| !path.exists())
        .ok_or_else(|| tr("Too many files").to_string())?;
    prowave_engine::write_wav(&path, pcm, RESAMPLE_RATE).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
