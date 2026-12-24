//! End to end with a real plug-in: the host crate's C test plug-ins, built here, played
//! through the app's rack and engine. Skipped where there is no C compiler.
use crate::hosted_plugins::{self as plugins, Format, PluginInfo};
use crate::model::{AutoMode, AutoTarget, Note, Project, Track, TrackKind};
use crate::waker::Waker;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::OnceLock;

/// The fixture library, built once for this test run.
fn fixture() -> Option<&'static PathBuf> {
    static BUILT: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            if cfg!(windows) {
                return None;
            }
            let source = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../prowave-plugin-host/tests/fixture.c"
            );
            let out = std::env::temp_dir()
                .join(format!("prowave-app-fixture-{}.clap", std::process::id()));
            let flags: &[&str] = if cfg!(target_os = "macos") {
                &["-dynamiclib"]
            } else {
                &["-shared", "-fPIC"]
            };
            let built = std::process::Command::new("cc")
                .args(flags)
                .args(["-O2", "-o"])
                .arg(&out)
                .arg(source)
                .arg("-lm")
                .status()
                .ok()?;
            assert!(built.success(), "the C fixture did not build");
            Some(out)
        })
        .as_ref()
}

fn synth() -> Option<PluginInfo> {
    let path = fixture()?;
    prowave_plugin_host::scan_file(Format::Clap, path)
        .expect("the test plug-ins scan")
        .into_iter()
        .find(|i| i.instrument)
}

/// A song of one instrument track playing A 440 for two beats from the start.
fn song(plugin: u32) -> Project {
    let mut p = Project::demo();
    let mut region = p
        .tracks
        .iter()
        .flat_map(|t| &t.regions)
        .find(|r| !r.notes.is_empty())
        .expect("the demo has a MIDI region")
        .clone();
    region.start_bar = 0.0;
    region.len_bars = 1.0;
    region.controls.clear();
    region.folder = None;
    region.notes = vec![Note {
        start: 0.0,
        len: 2.0,
        pitch: 69,
        vel: 127,
        ..Default::default()
    }];
    let mut track = Track::new("Keys", TrackKind::Instrument);
    track.hosted_instrument = plugin;
    track.regions = vec![region];
    p.tracks = vec![track];
    p.master_inserts.clear();
    p
}

fn bounce(p: Project) -> Vec<f32> {
    let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
    crate::bounce::offline_mix(p, 0.0, 4.0, 48_000, &done, &cancel)
        .expect("renders")
        .expect("not cancelled")
        .chunks(2)
        .map(|frame| frame[0])
        .collect()
}

fn sign_changes(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|w| (w[0] > 0.0) != (w[1] > 0.0))
        .count()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn a_plug_in_instrument_plays_the_tracks_notes() {
    let Some(info) = synth() else {
        return;
    };
    let plugin = plugins::add(&info, None);
    let heard = bounce(song(plugin));
    // Two beats at 120 are one second: A 440 changes its sign 880 times in it.
    let half = &heard[4_800..28_800];
    assert!(peak(half) > 0.1, "{}", peak(half));
    let changes = sign_changes(half);
    assert!((438..=442).contains(&changes), "{changes}");
    assert_eq!(peak(&heard[52_800..]), 0.0, "the note has ended");
}

#[test]
fn a_saved_state_reaches_the_instrument() {
    let Some(info) = synth() else {
        return;
    };
    let loud = peak(&bounce(song(plugins::add(&info, None))));
    // The fixture's state is its "Level" parameter.
    let quiet = plugins::add(&info, Some(0.25f64.to_ne_bytes().to_vec()));
    let heard = peak(&bounce(song(quiet)));
    assert!((heard / loud - 0.25).abs() < 0.02, "{heard} of {loud}");
}

#[test]
fn a_blocked_instrument_is_silent_until_allowed() {
    let Some(mut info) = synth() else {
        return;
    };
    // A name of its own: the blocked list is shared by every test of this run.
    info.name = "Blocked For This Test".into();
    let plugin = plugins::add(&info, None);
    plugins::block(&info.name);
    assert!(plugins::blocked(&info));
    assert_eq!(peak(&bounce(song(plugin))), 0.0);
    plugins::set_blocked(&info, false);
    assert!(!plugins::blocked(&info));
    assert!(peak(&bounce(song(plugin))) > 0.1);
}

/// The texts the instrument's window shows for `plugin`.
fn window_texts(t: &mut Track) -> Vec<String> {
    fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => into.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| crate::synth_window::content(ui, t, None));
        out.textures_delta.clear();
        found.clear();
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
    }
    found
}

#[test]
fn the_window_shows_the_plug_ins_parameters() {
    let Some(info) = synth() else {
        return;
    };
    let plugin = plugins::add(&info, None);
    let mut t = Track::new("Keys", TrackKind::Instrument);
    t.hosted_instrument = plugin;
    let before = window_texts(&mut t);
    assert!(before.iter().any(|s| s == "Loading…"), "{before:?}");
    let _player = plugins::instrument(plugin, 48_000.0);
    let shown = window_texts(&mut t);
    for text in ["Pro Wave · CLAP", "Level"] {
        assert!(shown.iter().any(|s| s == text), "{text}: {shown:?}");
    }
}

#[test]
fn a_project_keeps_its_plug_in_instrument() {
    let Some(info) = synth() else {
        return;
    };
    let plugin = plugins::add(&info, Some(0.5f64.to_ne_bytes().to_vec()));
    let p = song(plugin);
    let (doc, _) = crate::project_io::to_doc(&p);
    let saved = doc.tracks[0].instrument_plugin.as_ref().expect("saved");
    assert_eq!(
        (saved.format.as_str(), saved.name.as_str()),
        ("CLAP", "Test Synth")
    );
    let (read, _) = crate::project_io::from_doc(&doc, std::path::Path::new("."), &Waker::default());
    let again = read.tracks[0].hosted_instrument;
    assert_ne!(again, 0);
    assert!(plugins::info(again).is_some_and(|i| i.instrument && i.id == info.id));
    assert_eq!(plugins::state(again), Some(0.5f64.to_ne_bytes().to_vec()));
}

#[test]
fn a_plug_in_instruments_parameter_follows_its_lane() {
    let Some(info) = synth() else {
        return;
    };
    let mut p = song(plugins::add(&info, None));
    // "Level" stays full for a beat, then drops to a quarter.
    let lane = AutoTarget::Instrument { param: 0 };
    let auto = &mut p.tracks[0].auto;
    auto.mode = AutoMode::Read;
    for (beat, value) in [(0.0, 1.0), (0.999, 1.0), (1.0, 0.25)] {
        auto.set_point(lane, beat, value);
    }
    let heard = bounce(p);
    // Two beats at 120 are a second: beat 1 is 24000 samples in, one plug-in block later.
    let before = peak(&heard[4_800..23_000]);
    let after = peak(&heard[25_000..46_000]);
    assert!(before > 0.1, "{before}");
    assert!((after / before - 0.25).abs() < 0.01, "{after} of {before}");
}

#[test]
fn a_move_of_an_instruments_parameter_is_written_and_kept() {
    let Some(info) = synth() else {
        return;
    };
    let plugin = plugins::add(&info, None);
    let _player = plugins::instrument(plugin, 48_000.0);
    let mut p = song(plugin);
    let lane = AutoTarget::Instrument { param: 0 };
    assert_eq!(
        crate::automation::lane_label(&p.tracks[0], lane),
        "Test Synth · Level"
    );
    // Touch: the slider is held while the song plays, and the pass is written.
    p.tracks[0].auto.mode = AutoMode::Touch;
    p.playing = true;
    p.position_beats = 1.0;
    crate::automation::moved(&mut p.tracks[0], lane, 0.5);
    assert_eq!(plugins::param(plugin, 0), 0.5);
    crate::automation::tick(&mut p);
    p.position_beats = 2.0;
    crate::automation::released(&mut p.tracks[0], lane, 2.0, true);
    let written: Vec<(f64, f32)> = p.tracks[0]
        .auto
        .lane(lane)
        .iter()
        .map(|point| (point.beat, point.value))
        .collect();
    assert_eq!(written, [(1.0, 0.5), (2.0, 0.5)]);

    let (doc, _) = crate::project_io::to_doc(&p);
    let (read, _) = crate::project_io::from_doc(&doc, std::path::Path::new("."), &Waker::default());
    assert_eq!(read.tracks[0].auto.lane(lane), p.tracks[0].auto.lane(lane));

    // Another instrument in the slot: the parameters are not its, and their lanes go.
    crate::instruments::clear(&mut p.tracks[0]);
    assert!(p.tracks[0].auto.lane(lane).is_empty());
}

#[test]
fn a_bus_feeds_a_plug_ins_side_chain_and_is_kept_with_the_song() {
    let Some(path) = fixture() else {
        return;
    };
    let effect = prowave_plugin_host::scan_file(Format::Clap, path)
        .expect("the test plug-ins scan")
        .into_iter()
        .find(|i| !i.instrument)
        .expect("an effect");
    // A silent audio track through the effect (which adds its side input), and the synth on
    // another, sending only to bus 2.
    let mut p = song(plugins::add(&synth().expect("the synth"), None));
    p.tracks[0].volume_db = -96.0;
    p.tracks[0].sends = vec![crate::model::SendSlot {
        bus: Some(2),
        level: 1.0,
        pre: true,
        ..Default::default()
    }];
    let mut ducked = Track::new("Pad", TrackKind::Audio);
    let mut insert = crate::model::Insert::new_hosted(plugins::add(&effect, None));
    insert.side = 2;
    ducked.inserts = vec![insert];
    p.tracks.push(ducked);
    let heard = bounce(p.clone());
    assert!(peak(&heard[4_800..23_000]) > 0.1, "{}", peak(&heard));

    let (doc, _) = crate::project_io::to_doc(&p);
    let (read, _) = crate::project_io::from_doc(&doc, std::path::Path::new("."), &Waker::default());
    assert_eq!(read.tracks[1].inserts[0].side, 2);

    p.tracks[1].inserts[0].side = 0;
    // Only what the synth's fader, at its lowest, lets through.
    let unfed = peak(&bounce(p));
    assert!(unfed < 1e-4, "no bus, nothing from the side chain: {unfed}");
}

/// The plug-in's settings row, and where each of its texts is.
struct SettingsRow {
    ctx: egui::Context,
    row: prowave_studio::plugin_settings::SettingsRow,
    plugin: u32,
    info: PluginInfo,
    config: tempfile::TempDir,
    time: f64,
    shown: Vec<(String, egui::Pos2)>,
}

impl SettingsRow {
    fn frame(&mut self, events: Vec<egui::Event>) {
        fn texts(shape: &egui::Shape, into: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Text(t) => {
                    let centre = t.pos + t.galley.rect.center().to_vec2();
                    into.push((t.galley.text().to_string(), centre));
                }
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, into)),
                _ => {}
            }
        }
        self.time += 0.5;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(700.0, 400.0),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let instance = plugins::instance(self.plugin).expect("loaded");
        let (row, info, dir) = (&mut self.row, &self.info, self.config.path());
        let mut out = self.ctx.run_ui(input, |ui| {
            crate::plugin_settings_ui::row(ui, row, &instance, info, Some(dir));
        });
        out.textures_delta.clear();
        self.shown.clear();
        for s in &out.shapes {
            texts(&s.shape, &mut self.shown);
        }
    }

    fn click(&mut self, text: &str) {
        self.frame(vec![]);
        let at = self.shown.iter().find(|(t, _)| t == text);
        let pos = at.unwrap_or_else(|| panic!("{text}: {:?}", self.shown)).1;
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![]);
    }
}

#[test]
fn a_setting_is_saved_stepped_to_and_deleted_from_the_window() {
    let Some(info) = synth() else {
        return;
    };
    let plugin = plugins::add(&info, None);
    let _player = plugins::instrument(plugin, 48_000.0);
    let mut row = SettingsRow {
        ctx: egui::Context::default(),
        row: Default::default(),
        plugin,
        info: info.clone(),
        config: tempfile::tempdir().expect("a folder"),
        time: 0.0,
        shown: Vec::new(),
    };
    let folder = plugins::settings::folder(row.config.path(), &info);
    // The fixture's state is its "Level" parameter.
    let level = |value: f64| {
        let instance = plugins::instance(plugin).expect("loaded");
        assert!(instance.load_state(&value.to_ne_bytes()));
    };
    level(0.75);
    row.click("Save As…");
    row.click("Setting name");
    row.frame(vec![egui::Event::Text("Warm".into())]);
    row.click("Save");
    assert_eq!(plugins::settings::list(&folder), ["Warm"]);

    level(0.125);
    assert_eq!(plugins::param(plugin, 0), 0.125);
    row.click("▶");
    assert_eq!(plugins::param(plugin, 0), 0.75);

    row.click("Delete");
    assert!(plugins::settings::list(&folder).is_empty());
}

#[test]
fn a_further_output_is_heard_on_its_aux_strip_and_kept_with_the_song() {
    let Some(info) = synth() else {
        return;
    };
    // The instrument's own strip at its lowest: only its outputs 3-4 can be heard.
    let mut p = song(plugins::add(&info, None));
    p.tracks[0].volume_db = -96.0;
    let unrouted = peak(&bounce(p.clone()));
    assert!(unrouted < 1e-4, "no bus, nothing heard: {unrouted}");

    p.tracks[0].hosted_outputs = vec![3];
    p.add_aux_for_bus(3).expect("an Aux strip");
    let heard = bounce(p.clone());
    let half = &heard[4_800..23_000];
    assert!(peak(half) > 0.05, "{}", peak(half));
    let changes = sign_changes(half);
    assert!((331..=335).contains(&changes), "A 440: {changes}");

    let (doc, _) = crate::project_io::to_doc(&p);
    let (read, _) = crate::project_io::from_doc(&doc, std::path::Path::new("."), &Waker::default());
    assert_eq!(read.tracks[0].hosted_outputs, [3]);
}
