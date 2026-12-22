//! The sampled and drum instruments and their windows: the Sampler (with its zone and group
//! editor), Quick Sampler and Drum Kit Designer. The Drum Machine's window is
//! `drum_machine_ui.rs`.
//!
//! The windows edit the track (`Track::sampler`, `Track::acoustic`); `engine_sync.rs` moves
//! the changes into the engine while it plays.

pub mod common;
pub mod docs;
pub mod exs;
mod exs_settings;
pub mod import;
mod kit_window;
mod map_view;
pub mod mapping;
pub mod pad_docs;
pub mod pad_quick;
pub mod patch;
pub mod quick;
pub(crate) mod quick_ops;
mod quick_slicing;
mod quick_wave;
mod quick_window;
pub use quick_window::load as load_quick;
mod record;
pub mod sample_scan;
#[cfg(test)]
pub(crate) use sampler_window::Tab as SamplerTab;
mod sampler_window;
pub mod sfz;
mod synth_ui;
pub mod waveform;
pub(crate) mod zone_ops;
mod zone_ui;
#[cfg(test)]
pub use zone_ui::LOOP_NAMES;

use std::path::Path;

use crate::menu_features::Feature;
use crate::model::{Project, SamplerUse};
use crate::sampler_load::SamplerSource;
use crate::UiState;

/// The instrument windows.
#[derive(Default)]
pub struct State {
    /// The track whose Sampler window is open.
    pub sampler: Option<usize>,
    /// The track whose Quick Sampler window is open.
    pub quick: Option<usize>,
    /// The track whose Drum Kit Designer window is open.
    pub kit: Option<usize>,
    pub editor: sampler_window::Editor,
    /// The settings Copy Zone Settings keeps.
    pub zone_clip: Option<mapping::ZoneDef>,
    pub quick_view: quick_window::View,
    pub kit_view: kit_window::View,
    pub waves: waveform::Cache,
    /// The key the mouse is holding in one of the windows.
    pub held: Option<u8>,
    /// Why the last thing asked for in a window could not be done.
    pub error: Option<String>,
    /// The track and pad whose Quick Sampler window is open.
    pub pad_quick: Option<(usize, usize)>,
    pub pad_quick_view: quick_window::View,
    /// What opens the input the Quick Sampler records, instead of the audio device.
    pub open_input: Option<Box<record::OpenInput>>,
}

pub(crate) const FEATURE: Feature = Feature {
    show: |ctx, p, s| show(ctx, p, s),
    ..Feature::NONE
};

/// Draws the open windows and lets go of held keys.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    sampler_window::show(ctx, p, s);
    quick_window::show(ctx, p, s);
    pad_quick::show(ctx, p, s);
    kit_window::show(ctx, p, s);
    common::release_keys(ctx, s);
}

/// Shows the Sampler window's Mapping (0), Sound (1) or Modulation (2) view.
pub(crate) fn sampler_tab(s: &mut UiState, n: usize) {
    use sampler_window::Tab;
    s.instruments.editor.tab = [Tab::Mapping, Tab::Sound, Tab::Modulation][n.min(2)];
}

/// Takes away every instrument the track plays.
pub fn clear(t: &mut crate::model::Track) {
    t.epiano = None;
    t.soundfont = None;
    t.deepwater = None;
    t.drums = None;
    t.sampler = None;
    t.acoustic = None;
    t.synth = None;
    t.hosted_instrument = 0;
    t.hosted_outputs.clear();
    t.auto.instrument_removed();
    t.no_instrument = false;
}

/// Makes track `ti` play the Sampler `use_` and not another instrument.
pub fn set_sampler(p: &mut Project, ti: usize, sampler: SamplerUse) {
    if let Some(t) = p.tracks.get_mut(ti) {
        clear(t);
        t.sampler = Some(sampler);
    }
}

/// Opens the Sampler's window on track `ti`, giving it an empty Sampler when it has none.
pub fn open_sampler(p: &mut Project, s: &mut UiState, ti: usize) {
    let Some(t) = p.tracks.get(ti) else { return };
    if t.sampler.is_none() {
        let empty = SamplerUse::new(SamplerSource::Custom("Sampler".into()));
        set_sampler(p, ti, empty);
    }
    s.instruments.sampler = Some(ti);
    s.instruments.editor = Default::default();
}

/// Opens the Quick Sampler on track `ti`, giving it an empty one when it has none. A track
/// that plays another kind of Sampler keeps it: the Quick Sampler then starts when a sound is
/// chosen.
pub fn open_quick(p: &mut Project, s: &mut UiState, ti: usize) {
    let Some(t) = p.tracks.get(ti) else { return };
    if t.sampler.is_none() {
        let empty = SamplerSource::Quick(Box::new(quick::QuickDef::new("")));
        set_sampler(p, ti, SamplerUse::new(empty));
    }
    s.instruments.quick = Some(ti);
    s.instruments.quick_view = Default::default();
}

/// Makes track `ti` play an acoustic kit and opens Drum Kit Designer.
pub fn open_kit(p: &mut Project, s: &mut UiState, ti: usize) {
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    if t.acoustic.is_none() {
        clear(t);
        t.acoustic = Some(Default::default());
    }
    s.instruments.kit = Some(ti);
}

/// Hands the files dropped on the program in this frame to the open instrument window and
/// returns those it does not take.
pub fn take_drops(
    ctx: &egui::Context,
    p: &mut Project,
    s: &mut UiState,
) -> Vec<std::path::PathBuf> {
    let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect()
    });
    dropped
        .into_iter()
        .filter(|path| !drop_file(p, s, path))
        .collect()
}

/// A file dropped on the program while an instrument window is open goes into that
/// instrument. Returns whether it was taken (otherwise it is imported as usual).
pub fn drop_file(p: &mut Project, s: &mut UiState, path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == patch::EXTENSION {
        let ti = s.instruments.sampler.unwrap_or(p.selected_track);
        let midi = p
            .tracks
            .get(ti)
            .is_some_and(|t| t.kind == crate::model::TrackKind::Instrument);
        if midi {
            match patch::load(path) {
                Ok(sampler) => {
                    set_sampler(p, ti, sampler);
                    open_sampler(p, s, ti);
                }
                Err(e) => s.status = Some(e),
            }
        }
        return midi;
    }
    if let Some((ti, pad)) = s.instruments.pad_quick.filter(|_| common::is_audio(path)) {
        pad_quick::load(p, s, ti, pad, path);
        return true;
    }
    if let Some(ti) = s.instruments.quick.filter(|_| common::is_audio(path)) {
        quick_window::load(p, s, ti, path);
        return true;
    }
    if let Some(ti) = s.instruments.sampler {
        return sampler_window::drop_file(p, s, ti, path, &ext);
    }
    if let Some(ti) = s.show_drum_machine.filter(|_| common::is_audio(path)) {
        return crate::drum_machine_ui::drop_sample(p, s, ti, path);
    }
    false
}

#[cfg(test)]
mod tests;
