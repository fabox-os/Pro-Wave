#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Pro Wave desktop app. Pure Rust (egui/eframe) for Windows, Linux and macOS.
// The browser build (see `web`) leaves the desktop-only code unused.
#![cfg_attr(
    target_arch = "wasm32",
    allow(
        dead_code,
        unused_imports,
        unused_variables,
        unused_mut,
        unreachable_code
    )
)]
// Debug builds abort if the audio callback allocates (see `prowave-engine` output.rs).
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;
// A browser has no file dialog that answers at once: see `prowave_wasm::FileDialog`.
#[cfg(target_arch = "wasm32")]
extern crate prowave_wasm as rfd;

mod aaf_export;
mod about;
mod adm_export;
mod alternatives_ui;
mod aria_track;
mod arrangement_track;
mod atmos;
mod audio_editor;
mod audio_editor_pitch;
mod audio_editor_wave;
use prowave_studio::audio_engine;
mod automation;
mod automation_bezier;
mod automation_lanes;
mod automation_select;
mod bench;
mod bounce_dialog;
mod bounce_regions;
mod bounce_tracks;
mod capstone_ui;
mod channel_eq_graph;
mod channel_eq_ui;
mod chartroom;
mod chord_track;
mod chorus_ui;
mod clean_up;
use prowave_studio::clock_in;
mod close_window;
mod compressor_ui;
mod consolidate;
mod crest;
mod customize_toolbar;
mod deepwater_ui;
mod drag_feedback;
mod drum_kit;
mod drum_machine_ui;
mod drum_pad_ui;
mod eddy;
mod editor_pane;
mod egui_edge;
pub(crate) use editor_pane::Bottom;
mod event_list;
mod event_menus;
mod event_type;
mod export_job;
#[cfg(test)]
mod export_samples_tests;
mod export_tracks;
mod file_browser;
mod file_commands;
mod file_imports;
mod flex_edit;
mod fx_ui;
mod fxp_chromaverb;
mod fxp_common;
mod fxp_delay_designer;
mod fxp_match_eq;
mod fxp_panel;
mod fxp_pedalboard;
mod global_tracks;
mod goto_position;
mod graphics;
use prowave_studio::groove;
mod groove_quantize;
mod group_editor;
mod hornet_ui;
#[cfg(test)]
mod hosted_plugin_tests;
mod i18n;
mod inkwave;
mod inspector;
mod instrument_automation;
use prowave_studio::instrument_slot;
mod instruments;
mod key_focus;
mod keys;
mod lantern;
mod library;
mod live;
mod logicx;
mod lookout_ui;
mod loops;
mod marker_track;
mod mastering_assistant;
mod menu_features;
mod menus;
mod midi_fx_ui;
use prowave_studio::midi_in;
use prowave_studio::midi_out;
#[cfg(not(target_arch = "wasm32"))]
mod mix_bench;
#[cfg(test)]
mod mix_dod_tests;
mod mixer;
mod mixer_window;
mod movie_jobs;
mod movie_track;
mod movie_view;
mod musical_typing;
mod native_menu;
mod native_popup;
mod new_track_dialog;
mod note_lines;
mod note_select;
mod output_ui;
mod page_setup;
mod pan_puck;
mod patches;
mod performers;
#[cfg(test)]
mod phase2_tests;
mod piano_extras;
mod piano_handles;
mod piano_lane;
mod piano_quantize;
mod piano_roll;
mod plugin_manager;
mod plugin_outputs_ui;
use prowave_studio::plugin_picker;
mod plugin_settings_ui;
mod plugin_side_chain;
mod plumbline_ui;
mod print_project;
mod project_audio;
mod project_settings;
mod prompts;
mod punch;
mod quick_access;
mod recording_delay;
mod redraw;
mod region_midi;
mod rename_project;
mod render_queue;
mod ripplegrid;
mod score;
mod screenshot_scenes;
use screenshot_scenes::{shot_flex_scene, shot_mixer_scene};
mod score_edit;
mod score_pane;
use prowave_studio::send_menu;
mod session_player;
mod share_song;
mod shelf_ui;
mod side_panes;
mod signature_track;
mod signing;
mod skimmer_ui;
mod smart_controls;
mod smart_mapping;
use prowave_studio::smart_targets;
mod smart_tempo;
mod smart_tempo_canvas;
mod smart_tempo_editor;
mod smart_tempo_pane;
mod sound_library;
mod space_designer_ui;
mod stack_dialog;
mod start_screen;
mod stem_splitter;
mod step_editor;
mod step_lanes;
mod step_pane;
mod sync_menu;
mod synth_views;
mod synth_views_more;
mod synth_widgets;
mod synth_window;
mod sysex;
mod tape_delay_ui;
mod templates;
mod tempo_list;
mod tempo_track;
mod theme;
mod tidegauge_ui;
mod tidemark;
mod tinge;
mod track_alternatives;
mod track_dialogs;
mod track_icons;
mod track_inputs;
mod tracks_area;
mod tracks_content;
mod tracks_tools;
mod transform_ui;
mod transport;
mod ui_scale;
#[cfg(test)]
mod ui_test;
mod undo_history;
#[cfg_attr(target_arch = "wasm32", path = "web_updater.rs")]
mod updater;
mod view_options;
mod vortex_ui;
mod waymarks;
mod whirlpool;
mod widgets;
mod window_chrome;
// The browser build; its browserless parts are also tested on the desktop.
#[cfg(any(target_arch = "wasm32", test))]
mod web;
#[cfg(any(target_arch = "wasm32", test))]
mod web_app;
#[cfg_attr(target_arch = "wasm32", path = "web_remote_stub.rs")]
mod web_remote;
mod window_commands;

use egui_edge::ContextWaker;
use model::Project;
use prowave_document::{
    alternatives, apple_loops, aria_voice, arrangement, audio_takes, chords, drum_tracks, drummers,
    event_edit, fx_banks, garageband, host, hosted_plugins, hydrogen_archive, import, ir_files,
    logicx_import, midi_file, midi_fx, model, note_edit, pattern, piano_ops, plugins,
    project_assets, project_io, recent_files, region_automation, rex_import, rgb, sampler_load,
    scales, score_export, score_import, scripter, settings_store, smart_layout, synth_use,
    track_delay, transform, transform_presets, undo, waker,
};
#[cfg(test)]
use prowave_studio::pdc;
use prowave_studio::session::{Levels, Session};
pub(crate) use prowave_studio::ViewState as UiState;
use prowave_studio::{
    aaf_mix, audio_prefs, audio_rec, bounce, bounce_encode, bounce_output, ebbtide, engine_sync,
    fx_tap, low_latency, mooring, movie, movie_decode, mtc_in, pdf, piano_color, picture,
    plugin_ui_prefs, print_arrange, print_score, recorder, region_edit, ruler_marks, score_engrave,
    shelf_kit, shelf_sort, smart_tempo_beats, soundfonts, spotlight, swell, to_sampler, tooltips,
    undertow, vamp,
};

struct App {
    /// The open project, the devices and everything that runs without the window.
    session: Session,
    /// macOS: the menus in the system menu bar (elsewhere they are drawn in the window).
    native_menu: Option<native_menu::NativeMenu>,
    /// `--bench <file>`: measuring startup, memory and DSP load, then closing.
    bench: Option<bench::Probe>,
    /// `--layout-shots <folder>`: pictures of the layout at several window sizes, then closing.
    shots: Option<bench::LayoutShots>,
    /// `--screenshot <file>`: one picture of the window, then closing.
    shot: Option<bench::Screenshot>,
    /// The exit code a failed `--screenshot` leaves for `main` (0 while it is fine).
    shot_exit: std::sync::Arc<std::sync::atomic::AtomicI32>,
    /// Looks for a newer release and installs it (Windows).
    updater: updater::Updater,
}

impl App {
    /// File > Export > Score as MusicXML…: asks where to write and exports every track's notes.
    fn export_score(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MusicXML", &["musicxml", "xml"])
            .set_file_name(format!("{}.musicxml", self.session.project.name))
            .save_file()
        else {
            return;
        };
        let project = &self.session.project;
        self.session.ui.status = Some(match score_export::export(project, &path) {
            Ok(notes) => i18n::trf("exported {} notes to {}", &[&notes, &path.display()]),
            Err(e) => e,
        });
    }

    /// Tells the session where this frame's gesture ended, if it did (a button let go, a key,
    /// text, a key command), and lets it record the edit and run Undo / Redo.
    fn track_history(&mut self, ctx: &egui::Context) {
        let by_key = keys::ran(ctx);
        let (ended, held) = ctx.input(|i| {
            let ended = i.pointer.any_released()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Text(_)
                            | egui::Event::Paste(_)
                    )
                });
            (ended, i.pointer.any_down())
        });
        if by_key || ended {
            self.session.end_gesture();
        }
        self.session.record_edits(held, &ctx.waker());
    }

    /// The window while the Project Chooser is up: the menu bar and the chooser, with the
    /// File key commands and prompts still working.
    fn chooser_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(menu) = self.native_menu.as_mut() {
            menu.update(ctx, &mut self.session.project, &mut self.session.ui);
        }
        let typing = ctx.egui_wants_keyboard_input();
        keys::dispatch(ctx, &mut self.session.project, &mut self.session.ui, typing);
        self.session.sync_engine();
        // Audio files dropped on the chooser go into the open project.
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        self.session.drop_on_chooser(&dropped, &ctx.waker());
        top_bar(ui, &mut self.session.project, &mut self.session.ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| start_screen::show(ui, &mut self.session.ui));
        if let Some(cmd) = self.session.ui.file_cmd.take() {
            self.run_file_cmd(cmd, ctx);
        }
        menu_features::show_all(ctx, &mut self.session.project, &mut self.session.ui);
        self.handle_close_request(ctx);
        self.show_save_prompt(ctx);
        self.show_recover_prompt(ctx);
        window_chrome::resize_edges(ctx);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let _frame_time = bench::frame_timer();
        #[cfg(target_arch = "wasm32")]
        web::frame(self, &ctx);
        let dt = ctx.input(|i| i.stable_dt) as f64;
        ui_scale::apply(&ctx, self.session.ui.ui_scale);
        let waker = ctx.waker();
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        // The frame is one tick of the session, in the stages of `Session::tick`: the panels
        // change the project between them.
        self.session.poll_jobs(&waker, pointer_down);
        if let Some(probe) = self.bench.as_mut() {
            if probe.frame(&ctx) {
                self.bench = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(shots) = self.shots.as_mut() {
            if shots.frame(&ctx) {
                self.shots = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Some(shot) = self.shot.as_mut() {
            if let Some(outcome) = shot.frame(&ctx) {
                self.shot = None;
                match outcome {
                    bench::ShotOutcome::Saved => {}
                    bench::ShotOutcome::Failed(message) => {
                        eprintln!("cannot save the picture: {message}");
                        self.shot_exit
                            .store(1, std::sync::atomic::Ordering::Release);
                    }
                    bench::ShotOutcome::TimedOut => {
                        eprintln!("the window did not hand out a picture in time");
                        self.shot_exit
                            .store(1, std::sync::atomic::Ordering::Release);
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.session.ui.chooser.is_some() {
            self.chooser_ui(ui, &ctx);
            return;
        }
        keys::capture(&ctx, &mut self.session.ui);
        // Read before the panels: Return leaves a text field in the frame it is pressed.
        let typing = ctx.egui_wants_keyboard_input();
        if let Some(menu) = self.native_menu.as_mut() {
            menu.update(&ctx, &mut self.session.project, &mut self.session.ui);
        }
        // Files an open instrument window takes go into it; the others are imported.
        let dropped =
            instruments::take_drops(&ctx, &mut self.session.project, &mut self.session.ui);
        self.session.import_all(&dropped, &waker);
        let levels = self.session.drive(&waker, dt);
        #[cfg(target_arch = "wasm32")]
        let levels = web::fill_meters(levels, self.session.project.tracks.len());
        let Levels {
            meters,
            master_peaks,
        } = levels;
        let time = ctx.input(|i| i.time);
        self.session.serve_remotes(&waker, time, &meters);

        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        top_bar(ui, p, s);
        egui::Panel::top("control")
            .exact_size(58.0)
            .frame(egui::Frame::new().fill(egui::Color32::from_gray(0x47)))
            .show(ui, |ui| transport::control_bar(ui, p, s, master_peaks));
        if s.show_library {
            egui::Panel::left("library")
                .exact_size(290.0)
                .frame(egui::Frame::new())
                .show(ui, |ui| library::show(ui, p, s));
        }
        if s.show_inspector {
            egui::Panel::left("inspector")
                .exact_size(inspector::WIDTH)
                .frame(egui::Frame::new())
                .show(ui, |ui| inspector::show(ui, p, s, &meters));
        }
        if s.show_toolbar {
            egui::Panel::top("toolbar")
                .exact_size(side_panes::TOOLBAR_HEIGHT)
                .show(ui, |ui| side_panes::toolbar(ui, p, s));
        }
        if s.browser.open.is_some() {
            egui::Panel::right("browser")
                .exact_size(file_browser::WIDTH)
                .show(ui, |ui| file_browser::show(ui, s));
        }
        if s.show_notes {
            egui::Panel::right("notes")
                .exact_size(side_panes::NOTES_WIDTH)
                .show(ui, |ui| side_panes::note_pad(ui, p));
        }
        if s.show_lists {
            egui::Panel::right("lists")
                .exact_size(event_list::WIDTH)
                .frame(egui::Frame::new())
                .show(ui, |ui| event_list::show(ui, p, s));
        }
        // Set again by the editor under the pointer, if one is shown.
        s.piano_focus = false;
        if s.show_mixer || s.bottom != Bottom::Mixer {
            // About half of the space under the control bar (500 points at most), so the Tracks
            // area keeps room on short screens, but never less than a whole channel strip tall:
            // a shorter panel cut every strip's fader off at the bottom (issue #36). The Piano
            // Roll can be pulled taller; the mixer has a fixed height, as in Logic. (It follows
            // the window, so it is never outside its range when the window shrinks.)
            let room = ui.available_height();
            let usual = (room * 0.48).clamp(160.0, 500.0);
            let panel = egui::Panel::bottom("bottom").frame(egui::Frame::new());
            let panel = if s.bottom == Bottom::Mixer {
                panel
                    .resizable(false)
                    .exact_size(mixer::panel_height(room, p, &s.mixer))
            } else {
                panel.resizable(true).default_size(usual)
            };
            panel.show(ui, |ui| match s.bottom {
                Bottom::Mixer if mixer_window::floats_over_dock(&ctx, s) => {
                    mixer_window::placeholder(ui)
                }
                Bottom::Mixer => mixer::show(ui, p, s, &meters),
                Bottom::PianoRoll => piano_roll::show(ui, p, s),
                Bottom::Pane(pane) => editor_pane::dock(ui, p, s, pane),
            });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                tracks_area::show(ui, p, s, &meters);
                key_focus::tracks(ui, s);
            });
        fx_ui::show(&ctx, p, s, &meters);
        mixer_window::show(&ctx, p, s, &meters);
        self.session.feed_fx_tap();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        plugin_manager::show(&ctx, p, s);
        lantern::show(&ctx, p, &mut s.lantern, self.session.midi_out.as_ref());
        tidegauge_ui::show(&ctx, &mut s.tidegauge, self.session.sync.as_mut());
        chartroom::show(&ctx, p, s);
        shelf_ui::show(&ctx, p, s);
        skimmer_ui::show(&ctx, p, s);
        capstone_ui::frame(&mut s.capstone, p, &ctx);
        aria_track::show(&ctx, p, s);
        hosted_plugins::idle();
        automation::show(&ctx, p, s);
        menu_features::show_all(&ctx, p, s);
        keys::show(&ctx, s);
        keys::naming::show(&ctx, p, s);
        keys::step_input::show(&ctx, p, s);
        undo_history::show(&ctx, p, s, &mut self.session.history);

        side_panes::quick_help(&ctx, &mut self.session.ui);
        let typed = musical_typing::typed(&ctx);
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        self.session
            .after_panels(&waker, pointer_down, escape, &typed);
        if std::mem::take(&mut self.session.ui.update_check) {
            self.updater.start_check(true);
        }
        let unsaved = || self.session.has_unsaved_changes();
        if self.updater.show(&ctx, &unsaved) == updater::Action::Quit {
            self.session.tidemark.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Without an engine of its own, the browser's worklet plays the live notes.
        #[cfg(target_arch = "wasm32")]
        if self.session.sync.is_none() {
            web::audition(&self.session.ui.audition);
        }
        self.session.forward_audition(&waker);
        keys::dispatch(
            &ctx,
            &mut self.session.project,
            &mut self.session.ui,
            typing,
        );
        let requests = self.session.take_requests();
        if let Some(cmd) = requests.file {
            self.run_file_cmd(cmd, &ctx);
        }
        if let Some(cmd) = requests.midi {
            self.run_midi_cmd(cmd);
        }
        if requests.export_score {
            self.export_score();
        }
        if let Some(cmd) = requests.import {
            self.run_import_cmd(cmd, &ctx);
        }
        if requests.import_audio {
            self.import_audio_file(&ctx);
        }
        self.session.start_queued_bounce();
        if requests.open_band {
            self.import_band(&ctx);
        }
        if std::mem::take(&mut self.session.ui.reveal_cmd) {
            self.session.reveal_project();
        }
        self.session.refresh_audio_info();
        project_settings::show(&ctx, &mut self.session.project, &mut self.session.ui);
        self.session.apply_audio_request();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        track_dialogs::show(&ctx, p, s);
        logicx::show_report(&ctx, &mut s.logicx_report);
        new_track_dialog::show(&ctx, p, s);
        stack_dialog::show(&ctx, p, s);
        midi_fx_ui::show(&ctx, p, s);
        transform_ui::show(&ctx, p, s);
        smart_tempo::show(&ctx, p, s);
        group_editor::show(&ctx, p, s);
        let typed = self.session.follow_typing_track();
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        musical_typing::show(&ctx, &mut s.typing, typed.as_deref());
        drum_machine_ui::show(&ctx, p, s);

        inkwave::show(&ctx, p, s);
        lookout_ui::show(&ctx, s);

        deepwater_ui::show(&ctx, p, s);
        ripplegrid::show(&ctx, p, s);

        tinge::show(&ctx, p, s);

        deepwater_ui::show(&ctx, p, s);
        crest::show(&ctx, p, s);

        self.handle_close_request(&ctx);
        self.session.write_due_recovery_copy(&waker);
        self.show_save_prompt(&ctx);
        self.show_recover_prompt(&ctx);
        self.show_revert_prompt(&ctx);
        self.track_history(&ctx);
        window_chrome::resize_edges(&ctx);
    }
}

/// The in-window menu bar; on macOS, where the menus are in the system menu bar, only a line
/// for errors and warnings while there is one.
fn top_bar(ui: &mut egui::Ui, p: &mut Project, s: &mut UiState) {
    let frame = egui::Frame::side_top_panel(ui.style()).fill(menus::bar_fill(s.light_menus));
    if menus::IN_WINDOW {
        let bar = egui::Panel::top("menu")
            .frame(frame)
            .show(ui, |ui| menus::menu_bar(ui, p, s));
        if window_chrome::CUSTOM {
            let fg = menus::bar_text(s.light_menus);
            window_chrome::bar_controls(ui, bar.response.rect, bar.inner + 8.0, fg);
        }
    } else if menus::has_status(p, s) {
        egui::Panel::top("status")
            .frame(frame)
            .show(ui, |ui| ui.horizontal(|ui| menus::status_line(ui, p, s)));
    }
}

/// Log to stderr; `RUST_LOG` overrides the default (warnings, plus info from ProWave; the
/// Vulkan loader's harmless layer-manifest warnings from `wgpu_hal` are hidden).
fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,wgpu_hal=error,prowave=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

/// The Pro Wave logo, 256×256 with transparency (generated from dist/icons/prowave-1024.png).
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");

/// The window's class (Wayland: its app id). Wayland desktops find the icon and the menu entry
/// by the `.desktop` file's name, which is `prowave-studio` for the packages and the Flatpak's
/// own id inside a Flatpak, so the class is the same; X11 desktops use `StartupWMClass`.
fn window_app_id() -> String {
    std::env::var("FLATPAK_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "prowave-studio".to_string())
}

/// What `--help` prints.
fn print_help() {
    println!(
        "Pro Wave {} — a music production app in Rust (egui + cpal)",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Usage: prowave [options] [project.prowave] [audio files...]");
    println!();
    println!("  --play                    start playing on launch");
    println!("  --piano                   open the Piano Roll on launch");
    println!("  -h, --help                print this help and exit");
    println!("  -V, --version             print the version and exit");
    println!("  --bench <file>            measure startup, memory and DSP load, then exit");
    println!(
        "  --layout-shots <folder>   save pictures of the layout at four window sizes, then exit"
    );
    println!("  --screenshot <file.png>   save one picture of the window, then exit");
    println!("  --scan-ladspa <file>      list the plug-ins in a LADSPA library, then exit (the");
    println!("                            Plugin Manager reads each library in a child process)");
    println!("  --scan-vamp <file>        list the analysers in a Vamp library, then exit");
    println!();
    println!("A .prowave path opens that project; other paths are imported as audio files.");
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    // The Plugin Manager reads each plug-in library in a copy of this program, so a plug-in
    // that crashes or hangs does not take the app with it: print what is in it and go.
    {
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        if let Some(code) = mix_bench::requested(&args) {
            std::process::exit(code);
        }
        if let [_, flag, path] = args.as_slice() {
            if flag == "--scan-ladspa" {
                std::process::exit(plugins::scan_main(std::path::Path::new(path)));
            }
            if flag == "--scan-vamp" {
                std::process::exit(vamp::scan_main(std::path::Path::new(path)));
            }
        }
    }
    bench::mark_start();
    // Started by an update that is waiting for the program to close: put the update in place.
    if updater::run_helper_if_requested() {
        return Ok(());
    }
    let all_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // A plug-in's own process is this program started with `--plugin-host` (see `plugins`): it
    // serves the plug-in and never comes back here.
    prowave_plugin_host::serve_if_requested(&all_args);
    // The child process that lists one plug-in file's plug-ins (see `plugins`).
    if hosted_plugins::run_scan_if_requested(&all_args) {
        return Ok(());
    }
    // `--version` and `--help` answer without opening a window.
    let flag = |name: &str| {
        let name = std::ffi::OsStr::new(name);
        all_args.iter().any(|a| a.as_os_str() == name)
    };
    if flag("--version") || flag("-V") {
        println!("Pro Wave {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if flag("--help") || flag("-h") {
        print_help();
        return Ok(());
    }
    let bench_out = bench::requested(&all_args);
    let shots_dir = bench::shots_requested(&all_args);
    let shot_out = bench::screenshot_requested(&all_args);
    // A `--screenshot` without a file is an error before the window opens: the session it
    // would otherwise start is not a measuring run and may change the user's settings.
    if shot_out.is_none() && all_args.iter().any(|a| a == bench::SCREENSHOT_ARG) {
        eprintln!("--screenshot needs a file name, for example: prowave --screenshot shot.png");
        std::process::exit(2);
    }
    let shot_exit = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0));
    if bench_out.is_none() && shots_dir.is_none() && shot_out.is_none() {
        updater::clean_up_after_update();
    }
    // Measuring runs leave the user's settings (recent projects, size) alone.
    let measuring = bench_out.is_some() || shots_dir.is_some() || shot_out.is_some();
    // Release builds: on a crash, write a report to the temp folder instead of a raw panic.
    human_panic::setup_panic!(human_panic::Metadata::new(
        "Pro Wave",
        env!("CARGO_PKG_VERSION")
    ));
    init_logging();
    i18n::init();
    project_io::remove_stale_media(
        std::time::Duration::from_secs(7 * 24 * 3600),
        &tidemark::protected_media_dirs(&tidemark::root()),
    );
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1600.0, 980.0])
        // Smaller than this the panels have no room left, even scaled down.
        .with_min_inner_size([800.0, 520.0])
        // Fill the screen, as Logic does; on a small screen 1600 x 980 would not fit.
        .with_maximized(true)
        // Just the app name, on every system: no project name or view in the title bar.
        .with_title("Pro Wave")
        // Window class: lets Linux desktops match the window to its .desktop entry and icon.
        .with_app_id(window_app_id())
        // Windows and Linux: no title bar from the system; the menu bar row has the window
        // buttons (see window_chrome.rs).
        .with_decorations(!window_chrome::CUSTOM);
    // Title bar / taskbar icon. A broken icon must not stop the app from starting.
    // macOS takes the Dock icon from the app bundle (prowave.icns, on the macOS icon tile);
    // setting one here would swap it for the bare logo once the app is running. An empty
    // icon tells eframe to leave the Dock icon alone instead of using its default egui logo.
    if cfg!(target_os = "macos") {
        viewport = viewport.with_icon(egui::IconData::default());
    } else {
        match eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
            Ok(icon) => viewport = viewport.with_icon(icon),
            Err(e) => tracing::warn!("app icon could not be decoded: {e}"),
        }
    }
    // `--screenshot`: a picture without stealing the focus, so whoever asked for it keeps
    // working in their own window while the app draws.
    if shot_out.is_some() {
        viewport = viewport.with_active(false);
    }
    let wgpu_options = graphics::config();
    let started_backends = graphics::started_backends(&wgpu_options);
    let opts = eframe::NativeOptions {
        viewport,
        wgpu_options,
        // macOS activates a newly launched app and puts it in front; the picture must not
        // pull the user away from what they are doing.
        #[cfg(target_os = "macos")]
        event_loop_builder: shot_out.as_ref().map(|_| {
            Box::new(
                |builder: &mut winit::event_loop::EventLoopBuilder<eframe::UserEvent>| {
                    use winit::platform::macos::EventLoopBuilderExtMacOS as _;
                    builder.with_activate_ignoring_other_apps(false);
                },
            ) as eframe::EventLoopBuilderHook
        }),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Pro Wave",
        opts,
        Box::new(|cc| {
            redraw::set_software(cc.wgpu_render_state.as_ref().is_some_and(|rs| {
                rs.adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu
            }));
            theme::apply(&cc.egui_ctx);
            // Cmd/Ctrl + = / - / 0 resize the interface through `ui_scale` instead, which
            // also keeps the fit for small windows.
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            // The plug-ins of the last run are listed at once, and the scan for new, changed and
            // removed ones runs in the background, as Logic does at every start.
            hosted_plugins::set_waker(cc.egui_ctx.waker());
            hosted_plugins::scan(false);
            // Every start begins clean; the picture runs need something to show.
            let project = if shots_dir.is_some() || shot_out.is_some() {
                Project::demo()
            } else {
                Project::empty()
            };
            let mut audio_error = None;
            let mut midi_out = None;
            let prefs = audio_prefs::AudioPrefs::load();
            let sync = match audio_engine::open_output(&prefs) {
                Ok((e, fell_back)) => {
                    if fell_back {
                        audio_error = Some(
                            i18n::tr(
                                "The saved output device is not available; using the system default",
                            )
                            .to_string(),
                        );
                    }
                    let mut sync = engine_sync::EngineSync::new(e, &project);
                    if !measuring {
                        midi_out = audio_engine::start_midi_out(&mut sync);
                    }
                    Some(sync)
                }
                Err(err) => {
                    tracing::warn!("audio disabled: {err}");
                    audio_error =
                        Some(i18n::trf("No sound: {}. Check your audio device.", &[&err]));
                    None
                }
            };
            let mut session = Session::new(project, env!("CARGO_PKG_VERSION"));
            if !measuring {
                session.tidemark = tidemark::Tidemark::start();
                session.midi = Some(midi_in::MidiIn::new());
                session.mtc_in = Some(mtc_in::MtcIn::new(cc.egui_ctx.waker()));
            }
            session.ui.audio_prefs = prefs;
            session.ui.low_latency = low_latency::LowLatency::load();
            session.ui.recording_delay = recording_delay::RecordingDelay::load();
            session.ui.quick_access = quick_access::QuickAccess::load();
            session.sync = sync;
            session.midi_out = midi_out;
            let mut app = App {
                session,
                native_menu: None,
                bench: bench_out.clone().map(bench::Probe::new),
                shots: shots_dir.clone().map(bench::LayoutShots::new),
                shot: shot_out.clone().map(bench::Screenshot::new),
                shot_exit: shot_exit.clone(),
                updater: updater::Updater::new(),
            };
            if !measuring {
                app.session.ui.update_auto = updater::auto_enabled();
                app.updater.check_at_startup();
            }
            #[cfg(target_os = "macos")]
            {
                app.native_menu = Some(native_menu::NativeMenu::install(&cc.egui_ctx));
            }
            app.session.ui.status = audio_error;
            if let Some(n) = measuring
                .then(|| {
                    std::env::var("PROWAVE_BENCH_TRACKS")
                        .ok()?
                        .parse::<usize>()
                        .ok()
                })
                .flatten()
            {
                app.session.project = bench::many_tracks(n.clamp(1, 1000));
                app.session.saved = file_commands::content(&app.session.project);
                app.session.history.reset(&app.session.project);
            }
            if app.shots.is_some() {
                // The pictures also show the Tempo track, with a few tempo changes.
                app.session.ui.tracks.show_tempo = true;
                app.session.ui.tracks.show_markers = true;
                app.session.ui.tracks.show_signatures = true;
                app.session.project.set_signature_from(5, (3, 4));
                app.session.project.set_signature_from(9, (6, 8));
                // A VCA and an External MIDI track near the front, to see their strips.
                {
                    use model::{Track, TrackKind};
                    let pr = &mut app.session.project;
                    pr.tracks.insert(1, Track::new("VCA 1", TrackKind::Vca));
                    pr.vca_inserted(1);
                    let mut ext = Track::new("External MIDI 1", TrackKind::ExternalMidi);
                    ext.midi_port = Some("USB MIDI Interface".into());
                    ext.midi_channel = 3;
                    pr.tracks.insert(2, ext);
                    pr.vca_inserted(2);
                    pr.assign_vca(0, Some(1));
                    pr.assign_vca(3, Some(1));
                    pr.tracks[1].volume_db = -4.0;
                }
                if let Some(r) = app
                    .session
                    .project
                    .tracks
                    .get_mut(4)
                    .and_then(|t| t.regions.get_mut(0))
                {
                    r.params.fade_in = 4.0;
                    r.params.fade_out = 8.0;
                }
                for (bar, name) in [(0.0, "Intro"), (4.0, "Verse"), (12.0, "Chorus")] {
                    let i = app
                        .session
                        .project
                        .add_marker(app.session.project.bar_to_beats(bar));
                    app.session.project.markers[i].name = name.into();
                }
                app.session.project.add_tempo_change(32.0, 132.0);
                app.session.project.add_tempo_change(48.0, 104.0);
                // A tempo curve from the first change to the second.
                app.session.project.set_tempo_ramp(1, true);
                // `PROWAVE_SHOT_SCENE=pattern` or `drummer` opens that editor on a new region
                // of the Drummer track.
                let scene = std::env::var("PROWAVE_SHOT_SCENE").unwrap_or_default();
                // `midi-out`: the External MIDI track selected, with a program and a bank set.
                if scene == "midi-out" {
                    if let Some(ti) = app
                        .session
                        .project
                        .tracks
                        .iter()
                        .position(|t| t.kind == crate::model::TrackKind::ExternalMidi)
                    {
                        app.session.project.selected_track = ti;
                        app.session.project.tracks[ti].midi_program = Some(40);
                        app.session.project.tracks[ti].midi_bank = Some(2);
                        app.session.ui.inspector.track_open = true;
                    }
                }
                // `select-all`: every region selected (Edit > Select All).
                if scene == "select-all" {
                    app.session.ui.tracks.select_all(&app.session.project);
                }
                // `tracks-extras`: the Master strip, two hidden header parts and a chosen icon.
                if scene == "tracks-extras" {
                    app.session.project.show_master_track = true;
                    app.session.project.header_hidden = vec![
                        crate::model::HeaderPart::Pan,
                        crate::model::HeaderPart::Volume,
                    ];
                    app.session.project.tracks[0].icon = Some(crate::track_icons::IconKind::Guitar);
                }
                // `settings-metronome` and the like open Project Settings on that tab.
                app.session.ui.settings_tab = match scene.as_str() {
                    "settings-general" => Some(project_settings::SettingsTab::General),
                    "settings-sync" => Some(project_settings::SettingsTab::Synchronization),
                    "settings-metronome" => Some(project_settings::SettingsTab::Metronome),
                    "settings-recording" => Some(project_settings::SettingsTab::Recording),
                    "settings-tuning" => Some(project_settings::SettingsTab::Tuning),
                    "settings-audio" => Some(project_settings::SettingsTab::Audio),
                    "settings-midi" => Some(project_settings::SettingsTab::Midi),
                    _ => None,
                };
                if scene == "score" || scene == "midifx" {
                    app.session.ui.tracks.select_only(0, 0);
                    app.session.project.selected_track = 0;
                    app.session.ui.bottom = Bottom::PianoRoll;
                    app.session.ui.score_tab = true;
                    app.session.ui.show_midi_fx = scene == "midifx";
                    app.session.project.tracks[0].midi_fx = vec![
                        midi_fx::FxSlot {
                            fx: midi_fx::MidiFx::Arpeggiator {
                                rate: pattern::StepRate::Eighth,
                                pattern: midi_fx::ArpPattern::UpDown,
                                octaves: 2,
                                gate: 80,
                            },
                            on: true,
                        },
                        midi_fx::FxSlot {
                            fx: midi_fx::MidiFx::Scale {
                                root: 0,
                                minor: true,
                            },
                            on: true,
                        },
                    ];
                }
                if scene == "shelf" {
                    shelf_ui::demo(&mut app.session.ui.shelf);
                }
                if let Some(kind) = scene.strip_prefix("flex") {
                    shot_flex_scene(&mut app, &cc.egui_ctx, kind);
                }
                if let Some(kind) = scene.strip_prefix("mix") {
                    shot_mixer_scene(&mut app, &cc.egui_ctx, kind);
                }
                if scene == "pattern" || scene == "drummer" {
                    let pr = &mut app.session.project;
                    if let Some(t) = pr
                        .tracks
                        .iter()
                        .position(|t| t.kind == model::TrackKind::Drummer)
                    {
                        if let Some(ri) = pr.add_generated_region(t, scene == "drummer", 40.0) {
                            pr.selected_track = t;
                            app.session.ui.tracks.select_only(t, ri);
                            app.session.ui.bottom = Bottom::PianoRoll;
                        }
                    }
                }
                app.session.saved = file_commands::content(&app.session.project);
                app.session.history.reset(&app.session.project);
            }
            if !measuring {
                app.session.ui.recent = recent_files::Recent::load();
                app.session.ui.ui_scale = ui_scale::load();
                app.session.ui.toolbar = customize_toolbar::load();
                keys::load_saved();
            }
            // `prowave song.prowave` opens a project; `prowave song.wav drums.aiff` imports each
            // file as an audio track (into the opened project, if any).
            // `--play` starts the transport on launch; `--piano` opens the Piano Roll.
            // A benchmark run takes no other arguments.
            let args: Vec<std::ffi::OsString> = if measuring {
                Vec::new()
            } else {
                std::env::args_os().skip(1).collect()
            };
            let is_project = |a: &std::ffi::OsString| {
                std::path::Path::new(a)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(prowave_project::EXTENSION))
            };
            if let Some(file) = args.iter().find(|a| is_project(a)) {
                app.open(std::path::Path::new(file), &cc.egui_ctx);
            }
            for arg in args.iter().filter(|a| !is_project(a)) {
                if arg == "--play" {
                    app.session.project.playing = true;
                } else if arg == "--piano" {
                    app.session.ui.bottom = Bottom::PianoRoll;
                } else {
                    app.session
                        .import(std::path::Path::new(arg), &cc.egui_ctx.waker());
                }
            }
            Ok(Box::new(app))
        }),
    );
    // The app (and with it the engine's open media files) is gone by now.
    project_io::remove_session_media();
    // OpenGL can't draw to this window: the app never started, so try the system's own API.
    let step = std::env::var(graphics::STEP_VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if let Some(how) = result.as_ref().err().and_then(|e| {
        graphics::next_relaunch(
            step,
            started_backends,
            e,
            wayland,
            cfg!(target_os = "linux"),
        )
    }) {
        tracing::warn!("the window could not be drawn; relaunching ({how:?})");
        match graphics::relaunch(&how) {
            Ok(code) => std::process::exit(code),
            Err(e) => tracing::error!("could not relaunch: {e}"),
        }
    }
    if let (Some(out), Err(e)) = (&bench_out, &result) {
        bench::report_without_window(out, &e.to_string());
        return Ok(());
    }
    // A `--screenshot` that failed to save or timed out is an error for the script that ran it.
    let shot_code = shot_exit.load(std::sync::atomic::Ordering::Acquire);
    if shot_code != 0 {
        std::process::exit(shot_code);
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_icon_decodes_as_a_square_rgba_image() {
        let icon = eframe::icon_data::from_png_bytes(super::APP_ICON_PNG).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
