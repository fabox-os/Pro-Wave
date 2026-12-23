//! What the Drum Machine's key commands do with the selected pad.
pub(crate) use prowave_studio::drum_kit::ops::*;

#[cfg(test)]
use super::DrumsUse;
#[cfg(test)]
use super::PadUse;
#[cfg(test)]
use crate::model::Project;
#[cfg(test)]
use crate::piano_roll::Audition;
use crate::UiState;
#[cfg(test)]
use prowave_engine::drum_machine::PadKind;
#[cfg(test)]
use prowave_engine::drum_machine::PADS;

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
