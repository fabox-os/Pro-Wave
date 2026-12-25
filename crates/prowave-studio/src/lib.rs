//! The application's logic without a user interface: what the windows keep, the commands and
//! the menus they are picked from, and what carries them out.
// With `test-support`, what only the real program calls (reading the user's folder, the audio
// devices) is compiled out of the callers. The normal build still reports dead code.
#![cfg_attr(feature = "test-support", allow(dead_code))]

#[cfg(test)]
use prowave_document::chords;
use prowave_document::{
    alternatives, apple_loops, aria_voice, arrangement, arrangement_ripple, audio_takes,
    event_edit, event_ops, fx_banks, garageband, groove_quantize, host, hosted_plugins,
    hydrogen_archive, i18n, import, ir_files, logicx, logicx_import, midi_file, midi_fx, model,
    note_edit, pattern, piano_ops, plugins, project_assets, project_io, recent_files,
    region_automation, rex_import, rgb, sampler_load, scales, score_import, settings_store,
    smart_layout, synth_use, track_delay, track_icons, transform, transform_presets, trim, undo,
    waker,
};

/// The software instruments' settings tables, which the interfaces draw.
pub use prowave_instruments;

pub mod aaf_export;
pub mod aaf_mix;
pub mod about;
pub mod adm_export;
pub mod alternatives_ui;
pub mod aria_track;
pub mod aria_window;
pub mod arrangement_track;
pub mod atmos;
pub mod audio_editor;
pub mod audio_editor_wave;
pub mod audio_engine;
pub mod audio_prefs;
pub mod audio_rec;
pub mod automation;
pub mod automation_bezier;
pub mod automation_editor;
pub mod automation_lanes;
pub mod automation_menu;
pub mod automation_select;
pub mod bench;
pub mod bounce;
pub mod bounce_dialog;
pub mod bounce_encode;
pub mod bounce_output;
pub mod bounce_regions;
pub mod bounce_tail;
pub mod bounce_tracks;
pub mod capstone_ui;
pub mod chartroom;
pub mod chord_track;
pub mod chorus_ui;
pub mod clean_up;
pub mod clock_follow;
pub mod clock_in;
pub mod close_window;
pub mod consolidate;
pub mod control_bar;
pub mod count_in;
pub mod crest;
pub mod customize_toolbar;
pub mod deepwater_window;
pub mod drum_kit;
pub mod ebbtide;
pub mod editor_pane;
pub mod engine_sync;
pub mod event_list;
pub mod event_menus;
pub mod event_type;
pub mod export_job;
pub mod export_tracks;
pub mod file_browser;
pub mod file_commands;
pub mod file_dialog;
pub mod file_menu;
pub mod flex_edit;
pub mod fx_curves;
pub mod fx_tap;
pub mod fx_ui;
pub mod fxp_delay_designer;
pub mod fxp_match_eq;
pub mod fxp_pedalboard;
pub mod global_tracks;
pub mod goto_position;
pub mod groove;
pub mod groove_follow;
pub mod groups;
pub mod hornet_ui;
pub mod inkwave;
pub mod input_choice;
pub mod inspector;
pub mod instrument_slot;
pub mod instruments;
pub mod keys;
pub mod lantern;
pub mod launch;
pub mod library;
pub mod list_text;
pub mod live;
pub mod live_keys;
pub mod lookalike;
pub mod lookout_ui;
pub mod loops;
pub mod low_latency;
pub mod marker_track;
pub mod mastering_assistant;
pub mod menu_features;
pub mod menu_report;
pub mod menus;
pub mod midi_fx_fields;
pub mod midi_fx_slot;
pub mod midi_in;
pub mod midi_out;
pub mod midi_setups;
pub mod mix_bench;
pub mod mix_group;
pub mod mixer;
pub mod mixer_window;
pub mod mooring;
pub mod movie;
pub mod movie_decode;
pub mod movie_ffmpeg;
pub mod movie_jobs;
pub mod movie_track;
pub mod movie_view;
pub mod mpe_input;
pub mod mtc_in;
pub mod musical_typing;
pub mod new_track_dialog;
pub mod note_select;
pub mod page_setup;
pub mod pan_puck;
pub mod patches;
pub mod pdc;
pub mod pdf;
pub mod performers;
pub mod piano_color;
pub mod piano_extras;
pub mod piano_handles;
pub mod piano_lane;
pub mod piano_quantize;
pub mod piano_roll;
pub mod picture;
pub mod plugin_history;
pub mod plugin_list;
pub mod plugin_outputs;
pub mod plugin_picker;
pub mod plugin_settings;
pub mod plugin_ui_prefs;
pub mod plugin_windows;
pub mod plumbline_ui;
pub mod pre_fader;
pub mod print_arrange;
pub mod print_project;
pub mod print_score;
pub mod project_audio;
pub mod project_settings;
pub mod prompts;
pub mod punch;
pub mod quick_access;
pub mod quick_help;
pub mod recorder;
pub mod recording_delay;
pub mod redraw;
pub mod region_edit;
pub mod rename_project;
pub mod render_queue;
pub mod ripplegrid;
pub mod ruler_marks;
pub mod score;
pub mod score_engrave;
pub mod score_pane;
pub mod semaphore;
pub mod send_menu;
pub mod session;
pub mod session_player;
pub mod share_song;
pub mod shelf_kit;
pub mod shelf_sort;
pub mod shelf_ui;
pub mod signal_flow;
pub mod signature_track;
pub mod signing;
pub mod skimmer_ui;
pub mod smart_controls;
pub mod smart_mapping;
pub mod smart_targets;
pub mod smart_tempo;
pub mod smart_tempo_beats;
pub mod smart_tempo_canvas;
pub mod smart_tempo_editor;
pub mod smart_tempo_pane;
pub mod sound_library;
pub mod soundfonts;
pub mod space_designer_ui;
pub mod spotlight;
pub mod stack_dialog;
pub mod start_screen;
pub mod startup;
pub mod stem_splitter;
pub mod step_editor;
pub mod step_lanes;
pub mod step_pane;
pub mod swell;
pub mod sync_menu;
pub mod synth_sync;
pub mod synth_window;
pub mod sysex;
pub mod take_menu;
pub mod tape_delay_ui;
pub mod templates;
pub mod tempo_list;
pub mod tempo_track;
pub mod tidegauge_ui;
pub mod tidemark;
pub mod tinge;
pub mod to_sampler;
pub mod tooltips;
pub mod track_art;
pub mod track_dialogs;
pub mod tracks_area;
pub mod tracks_content;
pub mod tracks_tools;
pub mod transform_fields;
pub mod transform_ui;
pub mod ui_scale;
pub mod undertow;
#[cfg_attr(target_arch = "wasm32", path = "web_updater.rs")]
pub mod updater;
pub mod vamp;
pub mod view_options;
mod view_state;
pub mod vortex_ui;
pub mod waterline;
#[cfg_attr(target_arch = "wasm32", path = "web_remote_stub.rs")]
pub mod web_remote;
pub mod whirlpool;
pub mod window_commands;
pub use editor_pane::Bottom;
pub use view_state::ViewState;

pub mod native_popup;

pub mod fxp_common;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod export_samples_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod hosted_plugin_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod mix_dod_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod phase2_tests;
