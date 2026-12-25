//! Mixer (Logic Pro: Mixer in the main window): local toolbar, row labels and channel strips
//! with Setting, Gain Reduction, EQ, MIDI FX, Input, Audio FX, Sends, Output, Group, Automation,
//! the track icon, Pan, dB readouts, fader with scale, stereo meter, M/S and the coloured name
//! label.
//!
//! Works today: fader, pan, mute, solo (all reach the engine), real post-fader meters with
//! peak hold, strip selection, Single/Tracks/All, the strip-type filters, scrolling; the Audio
//! FX slots (pick an effect, open its window, bypass, reorder), the Gain Reduction meter and
//! the EQ curve, Sends to buses (with Sends on Faders) and the Aux strips that play them, and
//! the Automation modes (Read, Touch, Latch, Write) with the Automation editor. Groups are
//! drawn but not functional yet.
//!
//! The Inspector's two strips show the same.
use crate::model::Insert;
pub use crate::model::Project;
use crate::model::SendSlot;
pub use crate::model::TrackKind;
use crate::plugin_ui_prefs::PluginUiMode;
pub use prowave_document::fader::*;
use std::collections::HashMap;
pub use strip_keys::strip_keys;

use crate::i18n::trf;
use crate::native_popup::Item;
/// The filter buttons of the Mixer's menu bar, in the order of the view's filters.
pub const FILTERS: [&str; 8] = [
    "Audio",
    "Inst",
    "Aux",
    "Bus",
    "Input",
    "Output",
    "Master/VCA",
    "MIDI",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MixerMode {
    Single,
    Tracks,
    All,
}

pub struct MixerView {
    pub mode: MixerMode,
    /// Visibility per strip type, in [`FILTERS`] order.
    pub filters: [bool; 8],
    pub wide: bool,
    /// View > Show Signal Flow Channel Strips: only the strips the selected one's signal goes
    /// through, and the ones that feed it.
    pub signal_flow: bool,
    /// View > Channel Strip Components: the rows left out.
    pub hidden: components::Hidden,
    /// The tracks selected besides the selected one (Edit > Select Audio Channel Strips, or
    /// Shift and Command clicks on the track headers).
    pub also_selected: Vec<usize>,
    pub scroll_x: f32,
    /// Peak hold per strip (linear), shared with the Inspector strips.
    pub peak_hold: HashMap<StripKey, f32>,
    /// The effect whose window is open: (track, slot).
    pub fx_window: Option<(usize, usize)>,
    /// The Automation editor window.
    pub auto_editor: crate::automation::AutoEditor,
    /// Sends on Faders: the bus whose send levels the faders set.
    pub sends_on_faders: Option<u16>,
    /// Edit > Copy Channel Strip.
    pub copied: Option<CopiedStrip>,
    /// A strip's MIDI FX slot was clicked: the MIDI FX window opens (the Mixer and the
    /// Inspector take it into `ViewState::show_midi_fx`).
    pub midi_fx_asked: bool,
    /// An instrument was chosen in a strip's slot: its window opens (taken like
    /// `midi_fx_asked`).
    pub instrument_asked: Option<usize>,
    /// The audio input device that the Input slots choose from.
    pub inputs: crate::audio_rec::InputChoice,
    /// The plug-ins picked in the Audio FX menu, most recent first (see `plugin_picker`).
    pub recent_picks: Vec<crate::plugin_picker::Pick>,
    /// The text in a hosted plug-in window's parameter search field (see `fx_ui`).
    pub plugin_search: String,
    /// The saved view for hosted plug-ins: sliders (the portable default) or their own editor.
    pub preferred_plugin_ui: PluginUiMode,
    /// A one-off view chosen from an insert's menu, overriding the saved preference until Open.
    pub plugin_view_override: Option<PluginUiMode>,
    /// The hosted plug-in whose own window was asked for (see `fx_ui`).
    pub plugin_editor: Option<crate::fx_ui::EditorWindow>,
    /// The plug-in windows of an interface that shows several (see `plugin_windows`).
    pub plugin_windows: crate::plugin_windows::PluginWindows,
    /// What each Channel EQ window's analyzer shows, by strip and slot.
    pub eq_analyzers: HashMap<(usize, usize), crate::fx_curves::Analyzer>,
    /// The settings menu of each hosted plug-in's window.
    pub plugin_settings: HashMap<u32, crate::plugin_settings::SettingsRow>,
    /// What a plug-in window's Copy kept, for its Paste.
    pub plugin_clipboard: crate::plugin_history::Clipboard,
}

/// A channel strip's effects, sends, level and pan, as Copy Channel Strip keeps them.
#[derive(Clone)]
pub struct CopiedStrip {
    pub inserts: Vec<Insert>,
    pub sends: Vec<SendSlot>,
    pub volume_db: f32,
    pub pan: f32,
}

impl CopiedStrip {
    /// The settings of `t`'s strip.
    pub fn of(t: &crate::model::Track) -> Self {
        Self {
            inserts: t.inserts.clone(),
            sends: t.sends.clone(),
            volume_db: t.volume_db,
            pan: t.pan,
        }
    }

    /// Gives these settings to `t`'s strip.
    pub fn paste(&self, t: &mut crate::model::Track) {
        t.inserts.clone_from(&self.inserts);
        // Its own inserts, which no open plug-in window shows yet.
        for insert in &mut t.inserts {
            insert.id = crate::model::InsertId::new();
        }
        t.sends.clone_from(&self.sends);
        t.volume_db = self.volume_db;
        t.pan = self.pan;
    }
}

impl MixerView {
    /// A mixer whose hosted plug-ins open in `mode`, with no one-off view chosen yet.
    pub fn with_plugin_ui(mode: PluginUiMode) -> Self {
        Self {
            preferred_plugin_ui: mode,
            plugin_view_override: None,
            ..Self::unconfigured()
        }
    }

    /// The fields that do not depend on the saved plug-in view.
    fn unconfigured() -> Self {
        Self {
            mode: MixerMode::Tracks,
            filters: [true; 8],
            wide: false,
            signal_flow: false,
            hidden: Default::default(),
            also_selected: Vec::new(),
            scroll_x: 0.0,
            peak_hold: HashMap::new(),
            fx_window: None,
            auto_editor: Default::default(),
            sends_on_faders: None,
            copied: None,
            midi_fx_asked: false,
            instrument_asked: None,
            inputs: crate::audio_rec::InputChoice::default(),
            recent_picks: Vec::new(),
            plugin_search: String::new(),
            preferred_plugin_ui: PluginUiMode::default(),
            plugin_view_override: None,
            plugin_editor: None,
            plugin_windows: Default::default(),
            eq_analyzers: HashMap::new(),
            plugin_settings: HashMap::new(),
            plugin_clipboard: None,
        }
    }
}

impl Default for MixerView {
    fn default() -> Self {
        Self::with_plugin_ui(crate::plugin_ui_prefs::load())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StripKey {
    Track(usize),
    StereoOut,
    Master,
}

/// The number the effect window and the Audio FX menus use for the Stereo Out strip (no track
/// has it): its effects are `Project::master_inserts`.
pub const MASTER_STRIP: usize = usize::MAX;

/// Whether a strip of `kind` is shown with the toolbar's filter buttons set as `filters`
/// (Audio, Inst, Aux, Bus, Input, Output, Master/VCA, MIDI).
pub fn strip_visible(kind: TrackKind, filters: &[bool; 8]) -> bool {
    match kind {
        TrackKind::Audio => filters[0],
        TrackKind::Instrument | TrackKind::Drummer | TrackKind::Aria => filters[1],
        TrackKind::Aux => filters[2],
        TrackKind::Bus => filters[3],
        TrackKind::Output => filters[5],
        TrackKind::Vca => filters[6],
        TrackKind::ExternalMidi => filters[7],
        // A folder is only a way to group tracks; it has no channel strip.
        TrackKind::Folder => false,
    }
}

pub mod components;

pub mod edit;

pub mod insert_move;

pub mod menus;

pub mod slot_menus;

pub mod strip_keys;

pub mod pad_stack;

/// Live meter values handed in by the app each frame.
#[derive(Default)]
pub struct Meters {
    pub tracks: Vec<(f32, f32)>,
    /// Gain reduction in dB of each track's compressors.
    pub reduction: Vec<f32>,
    /// Level going into each track's Space Designer (linear).
    pub fx_input: Vec<f32>,
    /// What each track's pitch corrector last heard, made and aimed at (MIDI notes; NaN: none).
    pub pitch: Vec<[f32; 3]>,
    /// Gain reduction in dB and Space Designer input level of the Stereo Out strip's effects.
    pub master_reduction: f32,
    pub master_fx_input: f32,
    pub master: (f32, f32),
}

/// A bus in the send menus: "Bus N", or "Bus N › name" when an Aux strip listens to it.
pub fn bus_label(bus: u16, aux: &[(u16, String)]) -> String {
    match aux.iter().find(|(b, _)| *b == bus) {
        Some((_, name)) => trf("Bus {} › {}", &[&bus, name]),
        None => trf("Bus {}", &[&bus]),
    }
}

/// The buses of a Bus menu, as Logic lists the 256 of them: the first 32 as lines, a separator,
/// then submenus of 32 ("33 - 64" and so on up to "225 - 256"). `line` makes the line of a bus.
pub fn bus_pages<A>(line: impl Fn(u16) -> Item<A>) -> Vec<Item<A>> {
    let last = prowave_engine::MAX_BUSES;
    let lines = |range: std::ops::RangeInclusive<usize>| -> Vec<Item<A>> {
        range.map(|b| line(b as u16)).collect()
    };
    let mut items = lines(1..=BUS_MENU_PAGE.min(last));
    if last > BUS_MENU_PAGE {
        items.push(Item::Separator);
    }
    for first in (BUS_MENU_PAGE + 1..=last).step_by(BUS_MENU_PAGE) {
        let end = (first + BUS_MENU_PAGE - 1).min(last);
        items.push(Item::sub(format!("{first} - {end}"), lines(first..=end)));
    }
    items
}

/// The buses the Bus menu lists itself, and that each of its submenus holds.
const BUS_MENU_PAGE: usize = 32;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
