//! What the Drum Machine's key commands do with the selected pad.
use super::{build_machine, DrumsUse, PadUse};
use crate::i18n::tr;
use crate::model::Project;
use crate::piano_roll::Audition;
use crate::UiState;
use prowave_engine::drum_machine::{key_of, PadKind, MAX_CHOKE, PADS};
use std::path::PathBuf;

/// How long Preview Pad holds its note, in seconds.
const PREVIEW_SECONDS: f64 = 0.5;
/// The longest sound Resample Pad records, in seconds.
const RESAMPLE_SECONDS: usize = 10;
const RESAMPLE_RATE: u32 = 48_000;

/// The track whose kit the commands work on: the Drum Machine window's, the selected track's,
/// or the one the selected pad track belongs to.
pub(crate) fn target(p: &mut Project, s: &mut UiState) -> Option<usize> {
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
pub(crate) fn select_step(p: &mut Project, s: &mut UiState, forward: bool) {
    let Some(ti) = target(p, s) else { return };
    let at = s.drum_pad.min(PADS - 1);
    s.drum_pad = if forward {
        (at + 1) % PADS
    } else {
        (at + PADS - 1) % PADS
    };
    s.show_drum_machine = Some(ti);
}

pub(crate) fn preview(p: &mut Project, s: &mut UiState) {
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

fn stop_preview(s: &mut UiState) {
    if let Some((pitch, _)) = s.key_commands.memory.pad_preview.take() {
        s.audition.push(Audition::Off { pitch });
    }
}

/// Lets go of the previewed pad once it has sounded long enough.
pub(crate) fn end_preview(ctx: &egui::Context, s: &mut UiState) {
    let Some((pitch, until)) = s.key_commands.memory.pad_preview else {
        return;
    };
    let now = ctx.input(|i| i.time);
    match until {
        None => s.key_commands.memory.pad_preview = Some((pitch, Some(now + PREVIEW_SECONDS))),
        Some(until) if now >= until => stop_preview(s),
        Some(_) => {}
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
}

/// Mutes or solos the selected pad's channel strip.
pub(crate) fn toggle(p: &mut Project, s: &mut UiState, solo: bool) {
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
fn edit(p: &mut Project, s: &mut UiState, change: impl FnOnce(&mut PadUse)) {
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
pub(crate) fn exclusive_group(p: &mut Project, s: &mut UiState, group: u8) {
    edit(p, s, |pad| pad.settings.choke = group.min(MAX_CHOKE));
}

pub(crate) fn clear(p: &mut Project, s: &mut UiState) {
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
pub(crate) fn resample(p: &mut Project, s: &mut UiState) {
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
mod tests {
    use super::*;

    fn kit_project() -> (Project, UiState) {
        let mut p = Project::empty();
        let t = p.add_track(crate::model::TrackKind::Instrument);
        p.set_drums(t, DrumsUse::new());
        p.selected_track = t;
        (p, UiState::new())
    }

    fn pad(p: &mut Project, s: &mut UiState) -> PadUse {
        let t = target(p, s).unwrap();
        p.tracks[t].drums.as_ref().unwrap().pads[s.drum_pad].clone()
    }

    #[test]
    fn pads_are_stepped_grouped_muted_cleared_and_resampled() {
        let (mut p, mut s) = kit_project();
        select_step(&mut p, &mut s, false);
        assert_eq!(s.drum_pad, PADS - 1);
        select_step(&mut p, &mut s, true);
        assert_eq!(s.drum_pad, 0);
        exclusive_group(&mut p, &mut s, 3);
        assert_eq!(pad(&mut p, &mut s).settings.choke, 3);
        toggle(&mut p, &mut s, false);
        let kit = target(&mut p, &mut s).unwrap();
        let t = p.pad_track(kit, 0).unwrap();
        assert!(p.tracks[t].mute);
        resample(&mut p, &mut s);
        let sampled = pad(&mut p, &mut s);
        let path = sampled.sample().expect("the pad has a sample now");
        let audio = prowave_engine::AudioFile::open(path).unwrap();
        assert!(audio.frames > 1_000, "the kick was recorded");
        clear(&mut p, &mut s);
        assert_eq!(pad(&mut p, &mut s).settings.kind, PadKind::Empty);
    }

    #[test]
    fn preview_plays_and_lets_go() {
        let (mut p, mut s) = kit_project();
        preview(&mut p, &mut s);
        assert!(matches!(
            s.audition.last(),
            Some(Audition::On { pitch: 36, .. })
        ));
        let ctx = egui::Context::default();
        end_preview(&ctx, &mut s);
        assert!(s.key_commands.memory.pad_preview.is_some());
        stop_preview(&mut s);
        assert!(matches!(
            s.audition.last(),
            Some(Audition::Off { pitch: 36 })
        ));
    }
}
