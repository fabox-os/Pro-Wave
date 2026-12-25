//! Project model. UI never mutates the engine directly (see AGENTS.md: Command pattern);
//! this is the UI-side view model until `prowave-engine` lands.
// Some fields (pan, instrument, Bus/Output kinds) are reserved for upcoming mixer/instrument work.
#![allow(dead_code)]
mod automation_data;
mod demo;
mod events;
mod extras;
mod mix;
mod note_score;
mod project_regions;
mod region;
mod screensets;
mod signature;
mod stacks;
pub use stacks::Place;
mod strip;
mod tempo;
mod track;
mod track_views;

use crate::pattern::{drummer_notes, BarSpec, DrumStyle, DrummerParams, PatternParams};
use crate::rgb::Rgb;
use prowave_engine::AudioFile;
use std::sync::{Arc, OnceLock};

pub use automation_data::*;
pub use events::*;
pub use extras::*;
pub use note_score::*;
pub use region::*;
pub use screensets::*;
pub use signature::*;
pub use strip::*;
pub use tempo::*;
pub use track::*;
pub use track_views::MAX_TRACK_ALTERNATIVES;

/// Project Settings > Metronome: the click's level range in dB, and where it starts (the
/// engine's own, about -10.5 dB).
pub const MIN_CLICK_DB: f32 = -60.0;
pub const DEFAULT_CLICK_DB: f32 = -10.5;
/// Project Settings > Recording: the most bars of count-in.
pub const MAX_COUNT_IN_BARS: u8 = 4;
/// Project Settings > Tuning: Logic's range for A4 in Hz.
pub const MIN_TUNING_HZ: f32 = 427.0;
pub const MAX_TUNING_HZ: f32 = 453.0;

#[derive(Clone)]
pub struct Project {
    pub name: String,
    /// The other versions of the project (File > Alternatives).
    pub alternatives: crate::alternatives::Alternatives,
    /// File > Page Setup….
    pub page: crate::page_setup::PageSetup,
    /// The settings of the Live Loops grid.
    pub live: crate::live::Settings,
    /// Tempo at the start of the song (the first point of the Tempo track).
    pub tempo: f32,
    /// Whether the start tempo ramps to the first of `tempo_changes` (a tempo curve).
    pub tempo_ramp: bool,
    /// The hits of an audio Groove Track, in beats (found in the background, not saved).
    pub groove_onsets: std::sync::Arc<Vec<f64>>,
    /// What `groove_onsets` were found for (see `groove::poll`).
    pub groove_key: u64,
    /// The groove templates made from regions.
    pub groove_templates: Vec<crate::groove::Saved>,
    /// Later tempo changes, sorted by beat, all after the start (see [`Project::tidy_tempo`]).
    pub tempo_changes: Vec<TempoPoint>,
    /// Marker track, sorted by beat (see [`Project::tidy_markers`]).
    pub markers: Vec<Marker>,
    /// Chord track, sorted by beat, without overlaps (see [`Project::tidy_chords`]).
    pub chords: Vec<crate::chords::Chord>,
    /// Arrangement track, sorted by bar, without overlaps (see [`Project::tidy_arrangement`]).
    pub arrangement: Vec<crate::arrangement::Section>,
    /// The region held with the Solo tool: while it is set only that region is heard (not saved,
    /// not an undo step; see `spotlight.rs`).
    pub spotlight: Option<(usize, usize)>,
    /// Time signature of the first bar. Later changes are in `sig_changes`.
    pub sig: (u8, u8),
    /// Signature track: signature changes after bar 1, sorted by bar (see
    /// [`Project::tidy_signatures`]).
    pub sig_changes: Vec<SigChange>,
    /// Frame rate of the SMPTE display and of MIDI Time Code (Logic: Project Settings >
    /// Synchronization > Frame Rate).
    pub smpte_rate: prowave_engine::SmpteRate,
    /// SMPTE time of the project start: hours, minutes, seconds, frames.
    pub smpte_start: [u8; 4],
    /// MIDI output port (by name) that sends MIDI Time Code while the project plays.
    pub mtc_out: Option<String>,
    /// MIDI input port (by name) the transport chases MIDI Time Code from.
    pub mtc_in: Option<String>,
    /// Metronome click level in dB (Project Settings > Metronome), `MIN_CLICK_DB..=0`.
    pub click_volume_db: f32,
    /// The first beat of each bar clicks higher.
    pub click_accent: bool,
    /// Bars of count-in before recording, `1..=MAX_COUNT_IN_BARS`.
    pub count_in_bars: u8,
    /// Frequency of A4 in Hz (Project Settings > Tuning), Logic's 427 to 453.
    pub tuning_hz: f32,
    /// Dolby Atmos (Logic: Project Settings > Spatial Audio).
    pub atmos: crate::atmos::Atmos,
    /// MIDI input port (by name) that plays live notes; `None` picks the first keyboard.
    pub midi_in_port: Option<String>,
    /// MIDI output port (by name) that sends MIDI Clock while the song plays, if any.
    pub midi_clock_out: Option<String>,
    /// MIDI input port (by name) whose clock the song follows, if any.
    pub midi_clock_in: Option<String>,
    pub key: &'static str,
    pub tracks: Vec<Track>,
    pub playing: bool,
    pub recording: bool,
    pub cycle: bool,
    pub metronome: bool,
    /// Count-in before recording (the purple "1234" button).
    pub count_in: bool,
    /// The count-in is running: Play is on, the song has not started yet. Not saved.
    pub counting_in: bool,
    /// The Note Pad's text.
    pub notes: String,
    /// Cycle (left/right) locators, in beats.
    pub cycle_start: f64,
    pub cycle_end: f64,
    /// Autopunch: recording keeps only what is between the punch beats.
    pub autopunch: bool,
    pub punch_start: f64,
    pub punch_end: f64,
    pub position_beats: f64, // 0-based
    pub selected_track: usize,
    /// Low Latency Mode: a setting of the program, not saved with the project.
    pub low_latency: crate::low_latency::LowLatency,
    pub master_vol: f32,
    /// The effects on the Stereo Out strip, in order (they process the whole mix).
    pub master_inserts: Vec<Insert>,
    /// Mix groups; a track's `group` is an index into this list.
    pub groups: Vec<MixGroup>,
    /// Bumped whenever tracks/regions change so the engine song is rebuilt.
    pub song_rev: u64,
    /// Track > Show Master Track: the master strip under the tracks.
    pub show_master_track: bool,
    /// Parts hidden from every track header (Track > Configure Track Header). Empty: all shown.
    pub header_hidden: Vec<HeaderPart>,
    /// Enable/Disable Groups: while set, no group moves its tracks together. Not saved.
    pub groups_off: bool,
    /// The Smart Controls mapping of the Stereo Out, when the user made one.
    pub master_smart: Option<Box<crate::smart_layout::Layout>>,
    /// The movie that follows the playhead (File > Movie).
    pub movie: Option<crate::movie::MovieRef>,
    pub extras: ProjectExtras,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod stack_tests;
