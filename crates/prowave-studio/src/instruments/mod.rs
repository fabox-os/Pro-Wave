//! The sampled and drum instruments and their windows: the Sampler (with its zone and group
//! editor), Quick Sampler and Drum Kit Designer. The Drum Machine's window is
//! `drum_machine_ui.rs`.
//!
//! The windows edit the track (`Track::sampler`, `Track::acoustic`); `engine_sync.rs` moves
//! the changes into the engine while it plays.

pub use prowave_document::instruments::{import, mapping, pad_docs, patch, quick, sample_scan};
#[cfg(any(test, feature = "test-support"))]
pub use sampler_window::Tab as SamplerTab;
pub mod kit_window;

pub mod dropped;
pub use dropped::{drop_file, is_audio};

pub mod map_view;

pub mod sound_rows;

pub mod pad_quick;

pub mod quick_ops;

pub mod quick_slicing;

pub mod quick_wave;

pub mod quick_window;
pub use quick_window::load as load_quick;

pub mod record;

pub mod sampler_window;

pub mod waveform;

pub mod zone_ops;

pub mod zone_view;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::model::SamplerUse;
use crate::sampler_load::SamplerSource;
use crate::ViewState;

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
    /// The tracks whose instrument window (synth, Electric Piano or hosted plug-in) is open.
    pub windows: Vec<usize>,
    /// Why the last thing asked for in a window could not be done.
    pub error: Option<String>,
    /// The track and pad whose Quick Sampler window is open.
    pub pad_quick: Option<(usize, usize)>,
    pub pad_quick_view: quick_window::View,
    /// What opens the input the Quick Sampler records, instead of the audio device.
    pub open_input: Option<Box<record::OpenInput>>,
}

pub const FEATURE: Feature = Feature {
    window: Some(WindowId::Instruments),
    ..Feature::NONE
};

/// Shows the Sampler window's Mapping (0), Sound (1) or Modulation (2) view.
pub fn sampler_tab(s: &mut ViewState, n: usize) {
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
pub fn open_sampler(p: &mut Project, s: &mut ViewState, ti: usize) {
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
pub fn open_quick(p: &mut Project, s: &mut ViewState, ti: usize) {
    let Some(t) = p.tracks.get(ti) else { return };
    if t.sampler.is_none() {
        let empty = SamplerSource::Quick(Box::new(quick::QuickDef::new("")));
        set_sampler(p, ti, SamplerUse::new(empty));
    }
    s.instruments.quick = Some(ti);
    s.instruments.quick_view = Default::default();
}

/// Makes track `ti` play an acoustic kit and opens Drum Kit Designer.
pub fn open_kit(p: &mut Project, s: &mut ViewState, ti: usize) {
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    if t.acoustic.is_none() {
        clear(t);
        t.acoustic = Some(Default::default());
    }
    s.instruments.kit = Some(ti);
}

/// Plays `key` on track `track` until [`stop_key`]: what the windows' keyboards, pads and
/// pieces do while the pointer holds them.
pub fn hold_key(s: &mut ViewState, track: usize, key: u8, vel: u8) {
    if s.instruments.held == Some(key) {
        return;
    }
    stop_key(s);
    s.instruments.held = Some(key);
    s.audition.push(crate::piano_roll::Audition::On {
        pitch: key,
        vel,
        track: track.min(usize::from(u16::MAX)) as u16,
    });
}

/// Ends the key being held, if any.
pub fn stop_key(s: &mut ViewState) {
    if let Some(key) = s.instruments.held.take() {
        s.audition
            .push(crate::piano_roll::Audition::Off { pitch: key });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
