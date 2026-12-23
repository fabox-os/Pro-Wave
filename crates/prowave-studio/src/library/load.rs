//! Putting a patch on the selected track, and taking it back (Revert).
use super::catalog::CATEGORIES;
use super::factory;
use super::LibraryView;
use crate::instruments::pad_docs;
pub use crate::model::Project;
use crate::model::Track;
pub use crate::model::TrackKind;
use prowave_project::DrumsDoc;
use std::path::Path;

/// The strip the track had before patches were auditioned on it.
#[derive(Clone)]
pub struct Saved {
    pub track: usize,
    strip: Track,
    /// The strips of a Drum Machine's pads.
    pads: Option<DrumsDoc>,
}

/// Copies the channel strip and instrument of `from` onto `to`; regions, kind, mute, solo, the
/// output and the automation stay. `whole` also takes the level, pan, sends and MIDI FX, which
/// a factory patch leaves as they were.
fn copy_strip(to: &mut Track, from: &Track, whole: bool) {
    to.name.clone_from(&from.name);
    to.category = from.category;
    to.inserts.clone_from(&from.inserts);
    to.smart.clone_from(&from.smart);
    to.icon = from.icon;
    if whole {
        to.volume_db = from.volume_db;
        to.pan = from.pan;
        to.sends.clone_from(&from.sends);
        to.midi_fx.clone_from(&from.midi_fx);
    }
    // Only a track that plays notes takes the instrument.
    if matches!(to.kind, TrackKind::Instrument | TrackKind::Drummer) {
        to.instrument = from.instrument;
        to.no_instrument = from.no_instrument;
        to.soundfont.clone_from(&from.soundfont);
        to.sampler.clone_from(&from.sampler);
        to.epiano = from.epiano;
        to.deepwater.clone_from(&from.deepwater);
        to.synth.clone_from(&from.synth);
        to.drums.clone_from(&from.drums);
        to.acoustic = from.acoustic;
    }
}

/// [`copy_strip`] onto track `ti` of `p`; a Drum Machine's pad tracks follow the new kit and
/// take the strips of `pads`, when the patch holds them.
fn put_strip(p: &mut Project, ti: usize, from: &Track, whole: bool, pads: Option<&DrumsDoc>) {
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    let old = t.drums.clone();
    copy_strip(t, from, whole);
    // Through `set_drums`, so tracks still named after their pads follow.
    if let (Some(old), Some(new)) = (old, t.drums.clone()) {
        t.drums = Some(old);
        p.set_drums(ti, new);
    }
    p.sync_pad_tracks();
    if let Some(pads) = pads {
        pad_docs::strips_from(p, ti, pads);
    }
}

/// The selected track, if a patch can go on it: a folder only groups tracks and a VCA has no
/// strip of its own.
fn target(p: &Project) -> Option<usize> {
    let ti = p.selected_track;
    p.tracks
        .get(ti)
        .filter(|t| !matches!(t.kind, TrackKind::Folder | TrackKind::Vca))
        .map(|_| ti)
}

/// Keeps the strip of track `ti` for Revert, once per track.
fn remember(p: &Project, v: &mut LibraryView, ti: usize) {
    if v.saved.as_ref().is_none_or(|s| s.track != ti) {
        if let Some(t) = p.tracks.get(ti) {
            let mut strip = t.clone();
            strip.regions.clear();
            let pads = pad_docs::strips_of(p, ti);
            v.saved = Some(Saved {
                track: ti,
                strip,
                pads,
            });
        }
    }
}

/// Loads factory patch `patch` of category `cat`. Returns why it could not, if it could not.
pub fn factory_patch(
    p: &mut Project,
    v: &mut LibraryView,
    cat: usize,
    patch: usize,
    sounds: &Path,
) -> Result<(), String> {
    let Some(c) = CATEGORIES.get(cat) else {
        return Ok(());
    };
    let (Some(name), Some(ti)) = (c.patches.get(patch), target(p)) else {
        return Ok(());
    };
    remember(p, v, ti);
    let Some(t) = p.tracks.get(ti) else {
        return Ok(());
    };
    let mut strip = Track::new(*name, t.kind);
    strip.category = Some(c.name);
    strip.inserts = crate::model::inserts_from_names(c.fx);
    if matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer) {
        let voice = factory::voice(c.name, name);
        factory::install(&mut strip, &voice, sounds).map_err(|e| e.to_string())?;
    }
    put_strip(p, ti, &strip, false, None);
    if let Some(t) = p.tracks.get_mut(ti) {
        t.icon = None;
    }
    v.loaded = Some((cat, patch));
    v.loaded_user = None;
    Ok(())
}

/// Loads a user patch already read from its file.
pub fn user_strip(p: &mut Project, v: &mut LibraryView, strip: &Track, path: &Path) {
    let Some(ti) = target(p) else { return };
    remember(p, v, ti);
    put_strip(p, ti, strip, true, super::user::pad_strips(path).as_ref());
    v.loaded = None;
    v.loaded_user = Some(path.to_path_buf());
}

/// Puts back what the track had before the first patch.
pub fn revert(p: &mut Project, v: &mut LibraryView) {
    if let Some(s) = v.saved.take() {
        put_strip(p, s.track, &s.strip, true, s.pads.as_ref());
        v.loaded = None;
        v.loaded_user = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument_slot::{current, Instrument};
    use prowave_instruments::Kind;

    fn category(name: &str) -> usize {
        CATEGORIES
            .iter()
            .position(|c| c.name == name)
            .unwrap_or(usize::MAX)
    }

    fn sounds() -> tempfile::TempDir {
        tempfile::tempdir().expect("dir")
    }

    fn instrument_track(p: &mut Project) -> usize {
        let i = p.add_track(TrackKind::Instrument);
        p.selected_track = i;
        i
    }

    #[test]
    fn loading_a_patch_updates_the_selected_track_and_revert_restores_it() {
        let dir = sounds();
        let mut p = Project::demo();
        let ti = instrument_track(&mut p);
        let before = p.tracks[ti].clone();
        let mut v = LibraryView::default();
        let organ = category("Vintage B3 Organ");
        factory_patch(&mut p, &mut v, organ, 1, dir.path()).expect("load");
        let t = &p.tracks[ti];
        assert_eq!(t.name, CATEGORIES[organ].patches[1]);
        assert_eq!(current(t), Instrument::Plugin(Kind::Organ));
        assert_eq!(
            t.inserts,
            crate::model::inserts_from_names(CATEGORIES[organ].fx)
        );
        assert_eq!(t.category, Some("Vintage B3 Organ"));
        // A second audition replaces the instrument and keeps the original for Revert.
        factory_patch(&mut p, &mut v, category("Studio Strings"), 0, dir.path()).expect("load");
        assert_eq!(current(&p.tracks[ti]), Instrument::Plugin(Kind::Strings));
        revert(&mut p, &mut v);
        let t = &p.tracks[ti];
        assert_eq!(
            (t.name.clone(), t.inserts.clone()),
            (before.name, before.inserts)
        );
        assert_eq!(current(t), Instrument::Synth);
        assert!(v.loaded.is_none());
    }

    #[test]
    fn the_guitar_amp_patches_put_the_amp_on_the_track() {
        let dir = sounds();
        let mut p = Project::demo();
        let ti = instrument_track(&mut p);
        let mut v = LibraryView::default();
        factory_patch(&mut p, &mut v, category("Guitar Amp"), 0, dir.path()).expect("load");
        assert_eq!(p.tracks[ti].category, Some("Guitar Amp"));
        assert!(p.tracks[ti]
            .inserts
            .iter()
            .any(|i| i.kind == prowave_engine::FxKind::Amp));
    }

    #[test]
    fn aux_and_audio_tracks_take_the_strip_but_no_instrument_and_folders_nothing() {
        let dir = sounds();
        let mut p = Project::demo();
        let aux = p.add_track(TrackKind::Aux);
        p.selected_track = aux;
        let mut v = LibraryView::default();
        factory_patch(&mut p, &mut v, category("Vintage B3 Organ"), 0, dir.path()).expect("load");
        assert!(p.tracks[aux].synth.is_none());
        assert_eq!(p.tracks[aux].category, Some("Vintage B3 Organ"));

        let folder = p.add_track(TrackKind::Folder);
        p.selected_track = folder;
        let name = p.tracks[folder].name.clone();
        factory_patch(&mut p, &mut v, category("Bass"), 0, dir.path()).expect("load");
        assert_eq!(p.tracks[folder].name, name);
        assert_eq!(p.tracks[folder].category, None);
    }
}
