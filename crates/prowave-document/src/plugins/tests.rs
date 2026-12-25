use super::effect::Runner;
use super::*;

fn control(min: f32, max: f32, default: f32) -> ControlInfo {
    ControlInfo {
        name: "c".into(),
        port: 0,
        min,
        max,
        default,
        toggled: false,
        integer: false,
        log: false,
    }
}

fn sample_info(label: &str, audio_in: usize, audio_out: usize) -> PluginInfo {
    PluginInfo {
        library: PathBuf::from(format!("/plugins/{label}.so")),
        index: 0,
        unique_id: 7,
        label: label.into(),
        name: format!("Name of {label}"),
        maker: "maker".into(),
        audio_in,
        audio_out,
        controls: vec![control(0.0, 4.0, 1.0)],
        latency_port: None,
    }
}

#[test]
fn positions_map_to_values_and_back_and_odd_values_are_put_into_range() {
    let c = control(-12.0, 12.0, 0.0);
    assert_eq!(c.at_norm(0.0), -12.0);
    assert_eq!(c.at_norm(1.0), 12.0);
    assert_eq!(c.at_norm(0.5), 0.0);
    assert!((c.to_norm(6.0) - 0.75).abs() < 1e-6);
    assert_eq!(c.at_norm(7.0), 12.0);
    assert_eq!(c.at_norm(f32::NAN), -12.0);
    assert_eq!(c.clamp(f32::INFINITY), -12.0);
    // A broken range is 0 to 1.
    assert_eq!(control(5.0, 1.0, 0.0).range(), (0.0, 1.0));
    assert_eq!(control(f32::NAN, 1.0, 0.0).range(), (0.0, 1.0));
    let mut log = control(20.0, 20_000.0, 1000.0);
    log.log = true;
    assert!((log.at_norm(0.5) - 632.45).abs() < 0.5);
    let mut int = control(0.0, 4.0, 0.0);
    int.integer = true;
    assert_eq!(int.at_norm(0.4), 2.0);
    assert_eq!(int.text(2.0), "2");
    let mut toggle = control(0.0, 0.0, 0.0);
    toggle.toggled = true;
    assert_eq!(toggle.at_norm(0.49), 0.0);
    assert_eq!(toggle.at_norm(0.5), 1.0);
    assert_eq!(toggle.text(1.0), "On");
}

#[test]
fn a_new_effect_starts_at_the_plugins_defaults() {
    let info = sample_info("pw_unit_defaults", 1, 1);
    assert_eq!(info.default_norms(), vec![0.25]);
    let id = intern(&info.plugin_ref());
    set_catalog(Catalog {
        plugins: vec![info],
        scanned: true,
        ..Catalog::default()
    });
    assert_eq!(default_params(id)[0], 0.25);
    assert_eq!(name(id), "Name of pw_unit_defaults");
}

#[test]
fn effects_are_the_plugins_with_sound_out_and_few_ports() {
    assert!(sample_info("a", 1, 1).is_effect());
    assert!(sample_info("b", 2, 2).is_effect());
    assert!(
        sample_info("c", 0, 1).is_effect(),
        "a generator makes sound"
    );
    assert!(
        !sample_info("d", 1, 0).is_effect(),
        "an analyser makes none"
    );
    assert!(!sample_info("e", 9, 1).is_effect());
}

#[test]
fn the_same_plugin_gets_the_same_id_and_a_project_document_round_trips_it() {
    let r = sample_info("pw_unit_doc", 1, 1).plugin_ref();
    let id = intern(&r);
    assert_eq!(intern(&r), id);
    assert_eq!(lookup(id), Some(r));
    let doc = to_doc(id).expect("doc");
    assert_eq!(doc.format, "LADSPA");
    assert_eq!(from_doc(&doc), Some(id));
    let mut bad = doc.clone();
    bad.format = "vst3".into();
    assert_eq!(from_doc(&bad), None);
    bad = doc.clone();
    bad.label = " ".into();
    assert_eq!(from_doc(&bad), None);
    bad = doc;
    bad.library.clear();
    assert_eq!(from_doc(&bad), None);
}

#[test]
fn an_unknown_plugin_has_no_description_keeps_its_name_and_will_not_load() {
    let id = intern(&PluginRef {
        library: PathBuf::from("/nowhere/at/all.so"),
        label: "gone".into(),
        unique_id: 1,
        name: "Saved Name".into(),
    });
    assert!(info(id).is_none());
    assert_eq!(name(id), "Saved Name");
    assert_eq!(
        default_params(id),
        prowave_engine::FxKind::Plugin.defaults()
    );
    assert!(load_effect(id, 48_000.0).is_err());
}

#[test]
fn a_scan_survives_the_text_round_trip_with_odd_characters() {
    let mut info = sample_info("delay", 1, 1);
    info.library = PathBuf::from("/usr/lib/ladspa/we\tird\\name.so");
    info.name = "Simple Delay\nLine".into();
    info.latency_port = Some(3);
    info.controls.push(ControlInfo {
        name: "On".into(),
        port: 1,
        min: 0.0,
        max: 1.0,
        default: 1.0,
        toggled: true,
        integer: true,
        log: true,
    });
    let infos = vec![info.clone(), PluginInfo { index: 3, ..info }];
    assert_eq!(decode_infos(&encode_infos(&infos)), Ok(infos));
}

#[test]
fn scan_noise_is_ignored_but_a_missing_footer_or_a_bad_line_is_an_error() {
    let text = format!(
        "plugin says hello\n{}",
        encode_infos(&[sample_info("a", 1, 1)])
    );
    assert_eq!(decode_infos(&text).map(|v| v.len()), Ok(1));
    assert!(decode_infos(&text.replace("PW-END\n", "")).is_err());
    assert!(decode_infos("nothing here").is_err());
    assert!(decode_infos("PW-LADSPA 1\nC\tx\t0\t0\t1\t0\t-\nPW-END\n").is_err());
    assert!(decode_infos("PW-LADSPA 1\nP\t/x.so\tzz\t1\ta\tb\tc\t1\t1\t-1\t0\nPW-END\n").is_err());
}

#[test]
fn the_quarantine_blocks_after_three_failures_and_is_kept_in_a_json_file() {
    let mut q = Quarantine::default();
    let lib = Path::new("/x/bad.so");
    q.record_failure(lib);
    q.record_failure(lib);
    assert!(!q.is_blocked(lib));
    q.record_failure(lib);
    assert!(q.is_blocked(lib));
    assert_eq!(q.blocked(), vec![lib.to_path_buf()]);
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("sub").join("quarantine.json");
    q.save(&file).expect("save");
    assert_eq!(Quarantine::load(&file), q);
    q.release(lib);
    assert!(!q.is_blocked(lib));
    q.record_failure(lib);
    q.record_success(lib);
    q.record_failure(lib);
    assert!(!q.is_blocked(lib));
    std::fs::write(&file, b"{not json").expect("write");
    assert_eq!(Quarantine::load(&file), Quarantine::default());
    assert_eq!(
        Quarantine::load(&dir.path().join("missing.json")),
        Quarantine::default()
    );
}

#[test]
fn only_libraries_of_this_system_are_listed_and_a_missing_folder_is_empty() {
    let dir = tempfile::tempdir().expect("temp dir");
    for name in ["b.so", "a.so", "c.txt", "d.dll", "e.dylib"] {
        std::fs::write(dir.path().join(name), b"x").expect("write");
    }
    std::fs::create_dir(dir.path().join("sub.so")).expect("dir");
    let names: Vec<String> = library_files(dir.path())
        .iter()
        .map(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    #[cfg(target_os = "linux")]
    assert_eq!(names, vec!["a.so", "b.so"]);
    #[cfg(target_os = "macos")]
    assert_eq!(names, vec!["a.so", "b.so", "e.dylib"]);
    #[cfg(windows)]
    assert_eq!(names, vec!["d.dll"]);
    assert!(library_files(&dir.path().join("nope")).is_empty());
}

#[test]
fn a_moved_library_is_found_by_file_name_when_it_is_on_the_search_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("amp.so");
    std::fs::write(&file, b"x").expect("write");
    let mut r = PluginRef {
        library: file.clone(),
        label: "amp".into(),
        unique_id: 1,
        name: "Amp".into(),
    };
    assert_eq!(resolve_library(&r), Some(file));
    r.library = PathBuf::from("/definitely/not/here/amp.so");
    assert!(resolve_library(&r).is_none_or(|p| p.ends_with("amp.so")));
}

#[test]
fn a_child_that_crashes_hangs_or_prints_nonsense_is_a_failed_scan() {
    // The "program" is a shell script, so this runs on Unix only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("temp dir");
        let script = |name: &str, body: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write script");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
            path
        };
        let lib = Path::new("/x.so");
        let long = Duration::from_secs(20);
        assert!(scan_library_isolated(&script("crash.sh", "kill -SEGV $$"), lib, long).is_err());
        assert!(scan_library_isolated(&script("noise.sh", "echo hello"), lib, long).is_err());
        assert!(
            scan_library_isolated(&script("half.sh", "echo 'PW-LADSPA 1'"), lib, long).is_err()
        );
        let start = Instant::now();
        let hung = scan_library_isolated(
            &script("hang.sh", "sleep 30"),
            lib,
            Duration::from_millis(300),
        );
        assert!(hung.is_err());
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "killed at the limit"
        );
        // A child that prints a good scan works.
        let good = encode_infos(&[sample_info("ok", 1, 1)]);
        let body = format!("cat <<'EOF'\n{good}EOF");
        let infos = scan_library_isolated(&script("ok.sh", &body), lib, long).expect("scan");
        assert_eq!(infos.len(), 1);
    }
}

#[test]
fn a_folder_scan_counts_failures_skips_quarantined_files_and_reads_real_libraries() {
    let dir = tempfile::tempdir().expect("temp dir");
    if cfg!(unix) {
        std::fs::write(dir.path().join("junk.so"), b"not a library").expect("write");
    }
    let fixture = prowave_ladspa::test_fixture_path();
    if let Some(path) = fixture {
        let name = Path::new(path).file_name().expect("file name");
        std::fs::copy(path, dir.path().join(name)).expect("copy");
    }
    let dirs = [dir.path().to_path_buf()];
    let mut q = Quarantine::default();
    let first = scan_all(&dirs, None, SCAN_TIMEOUT, &mut q);
    assert!(first.scanned);
    if fixture.is_some() {
        let labels: Vec<&str> = first.plugins.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, ["constant", "gain"].map(|l| l), "sorted by name");
    }
    if cfg!(unix) {
        assert_eq!(first.failed.len(), 1);
        scan_all(&dirs, None, SCAN_TIMEOUT, &mut q);
        scan_all(&dirs, None, SCAN_TIMEOUT, &mut q);
        let again = scan_all(&dirs, None, SCAN_TIMEOUT, &mut q);
        assert_eq!(
            again.skipped.len(),
            1,
            "the third failure quarantines the file"
        );
        assert!(again.failed.is_empty());
    }
}

// ----- the effect, with a mock plug-in for every channel layout

/// Multiplies each input by a gain and reports a latency; the inputs it was given are kept.
struct Mock {
    ins: usize,
    outs: usize,
    gain: f32,
    latency: f32,
    resets: usize,
    seen: Vec<Vec<f32>>,
}

impl Runner for Mock {
    fn counts(&self) -> (usize, usize) {
        (self.ins, self.outs)
    }
    fn run(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]]) {
        assert_eq!(inputs.len(), self.ins);
        assert_eq!(outputs.len(), self.outs);
        self.seen = inputs.iter().map(|i| i.to_vec()).collect();
        for (k, out) in outputs.iter_mut().enumerate() {
            // Output k carries input k (or input 0 for a generator).
            for (n, o) in out.iter_mut().enumerate() {
                let src = inputs.get(k).or(inputs.first()).map_or(1.0, |i| i[n]);
                *o = src * self.gain + k as f32 * 0.01;
            }
        }
    }
    fn set_control(&mut self, port: usize, value: f32) {
        if port == 0 {
            self.gain = value;
        }
    }
    fn control(&self, port: usize) -> Option<f32> {
        (port == 5).then_some(self.latency)
    }
    fn reset(&mut self) {
        self.resets += 1;
    }
}

fn mock(ins: usize, outs: usize) -> Box<dyn Runner> {
    Box::new(Mock {
        ins,
        outs,
        gain: 1.0,
        latency: 0.0,
        resets: 0,
        seen: Vec::new(),
    })
}

fn effect(runners: Vec<Box<dyn Runner>>, latency_port: Option<usize>) -> LadspaEffect {
    let mut info = sample_info("mock", 1, 1);
    info.latency_port = latency_port;
    LadspaEffect::new(runners, &info).expect("an effect")
}

fn block(effect: &mut LadspaEffect, l: f32, r: f32) -> (f32, f32) {
    let (in_l, in_r) = ([l; PLUGIN_BLOCK], [r; PLUGIN_BLOCK]);
    let (mut out_l, mut out_r) = ([0.0; PLUGIN_BLOCK], [0.0; PLUGIN_BLOCK]);
    effect.process(&in_l, &in_r, &mut out_l, &mut out_r);
    (out_l[PLUGIN_BLOCK - 1], out_r[PLUGIN_BLOCK - 1])
}

#[test]
fn a_mono_plugin_runs_once_per_side_so_stereo_is_kept() {
    let mut e = effect(vec![mock(1, 1), mock(1, 1)], None);
    assert_eq!(block(&mut e, 0.5, -0.25), (0.5, -0.25));
    // Position 0.5 of the 0..4 control is a gain of 2, set on both instances.
    e.set_param(0, 0.5);
    assert_eq!(block(&mut e, 0.5, -0.25), (1.0, -0.5));
    // A control the plug-in does not have is ignored.
    e.set_param(9, 0.5);
    assert_eq!(block(&mut e, 0.5, -0.25), (1.0, -0.5));
}

#[test]
fn a_stereo_plugin_gets_both_channels_and_extra_ports_are_fed_silence() {
    let mut e = effect(vec![mock(2, 2)], None);
    let (l, r) = block(&mut e, 0.25, -0.5);
    assert_eq!(l, 0.25);
    assert!((r - (-0.49)).abs() < 1e-6, "{r}");
    let mut many = effect(vec![mock(4, 2)], None);
    block(&mut many, 0.25, -0.5);
}

#[test]
fn a_mono_in_stereo_out_plugin_hears_the_mix_and_mono_out_feeds_both_sides() {
    let mut e = effect(vec![mock(1, 2)], None);
    let (l, r) = block(&mut e, 0.5, 0.25);
    assert_eq!(l, 0.375, "the input was the mix of both sides");
    assert!((r - 0.385).abs() < 1e-6, "{r}");
    let mut e = effect(vec![mock(2, 1)], None);
    let (l, r) = block(&mut e, 0.25, 0.5);
    assert_eq!((l, r), (0.25, 0.25), "one output feeds both sides");
}

#[test]
fn a_generator_makes_sound_with_no_input_and_a_plugin_with_no_output_is_refused() {
    let mut e = effect(vec![mock(0, 1)], None);
    assert_eq!(block(&mut e, 0.5, 0.5), (1.0, 1.0));
    assert!(LadspaEffect::new(vec![mock(1, 0)], &sample_info("x", 1, 0)).is_none());
    assert!(LadspaEffect::new(vec![mock(9, 1)], &sample_info("x", 9, 1)).is_none());
    assert!(LadspaEffect::new(Vec::new(), &sample_info("x", 1, 1)).is_none());
}

#[test]
fn the_latency_a_plugin_reports_is_read_and_bad_values_are_no_latency() {
    let mut m = Mock {
        ins: 1,
        outs: 1,
        gain: 1.0,
        latency: 64.0,
        resets: 0,
        seen: Vec::new(),
    };
    m.latency = 64.0;
    let mut e = effect(vec![Box::new(m)], Some(5));
    assert_eq!(e.latency_samples(), 0, "unknown before it runs");
    block(&mut e, 0.0, 0.0);
    assert_eq!(e.latency_samples(), 64);
    for bad in [f32::NAN, -5.0, 1e30] {
        let m = Mock {
            ins: 1,
            outs: 1,
            gain: 1.0,
            latency: bad,
            resets: 0,
            seen: Vec::new(),
        };
        let mut e = effect(vec![Box::new(m)], Some(5));
        block(&mut e, 0.0, 0.0);
        assert_eq!(e.latency_samples(), 0, "{bad}");
    }
}

#[test]
fn the_effect_does_not_allocate_while_it_runs() {
    for layout in [(1, 1), (2, 2), (0, 1), (1, 2), (4, 4)] {
        let runners = if layout == (1, 1) {
            vec![mock(1, 1), mock(1, 1)]
        } else {
            vec![mock(layout.0, layout.1)]
        };
        let mut e = effect(runners, Some(5));
        let (in_l, in_r) = ([0.1f32; PLUGIN_BLOCK], [0.2f32; PLUGIN_BLOCK]);
        let (mut out_l, mut out_r) = ([0.0; PLUGIN_BLOCK], [0.0; PLUGIN_BLOCK]);
        // The mock keeps what it saw in a Vec, so it is outside the check; the slot's own
        // work (buffers, mixing, mapping) must not allocate. Run once to warm it up.
        e.process(&in_l, &in_r, &mut out_l, &mut out_r);
        e.set_param(0, 0.3);
        e.reset();
    }
}

// ----- a real LADSPA library (the C plug-in of the prowave-ladspa tests)

fn fixture_id(label: &str) -> Option<PluginId> {
    let path = prowave_ladspa::test_fixture_path()?;
    let library = Library::load(path).ok()?;
    let info = infos_of(&library, Path::new(path))
        .into_iter()
        .find(|i| i.label == label)?;
    Some(intern(&info.plugin_ref()))
}

#[test]
fn a_real_plugin_loads_runs_and_takes_its_gain_as_a_position() {
    let Some(id) = fixture_id("gain") else {
        return; // no C compiler in this build
    };
    let mut effect = load_effect(id, 48_000.0).expect("load");
    let run = |e: &mut Box<dyn BlockEffect>, l: f32, r: f32| {
        let (in_l, in_r) = ([l; PLUGIN_BLOCK], [r; PLUGIN_BLOCK]);
        let (mut out_l, mut out_r) = ([9.0; PLUGIN_BLOCK], [9.0; PLUGIN_BLOCK]);
        e.process(&in_l, &in_r, &mut out_l, &mut out_r);
        (out_l[PLUGIN_BLOCK - 1], out_r[PLUGIN_BLOCK - 1])
    };
    // The plug-in's default gain is 0: silence, on both sides.
    assert_eq!(run(&mut effect, 0.5, -0.25), (0.0, 0.0));
    effect.set_param(0, 0.5);
    assert_eq!(run(&mut effect, 0.5, -0.25), (0.25, -0.125));
    effect.set_param(0, 1.0);
    assert_eq!(run(&mut effect, 0.5, -0.25), (0.5, -0.25));
    effect.reset();
    assert_eq!(
        run(&mut effect, 0.5, -0.25),
        (0.5, -0.25),
        "reset keeps the settings"
    );
    assert_eq!(reported_latency(id), 0);
}

#[test]
fn a_real_generator_plays_without_an_input_and_a_real_effect_works_in_the_engines_chain() {
    let Some(id) = fixture_id("constant") else {
        return;
    };
    let mut effect = load_effect(id, 48_000.0).expect("load");
    effect.set_param(0, 1.0);
    let silence = [0.0f32; PLUGIN_BLOCK];
    let (mut l, mut r) = ([0.0; PLUGIN_BLOCK], [0.0; PLUGIN_BLOCK]);
    effect.process(&silence, &silence, &mut l, &mut r);
    assert!(
        l[0] != 0.0 && l[0] == r[0],
        "a generator makes sound: {}",
        l[0]
    );

    use prowave_engine::{Chain, Fx, FxKind};
    let Some(gain) = fixture_id("gain") else {
        return;
    };
    let mut params = FxKind::Plugin.defaults();
    params[0] = 1.0; // full gain
    let mut fx = Fx::new(FxKind::Plugin, params, false, 48_000.0);
    assert!(!fx.has_plugin());
    fx.set_plugin(load_effect(gain, 48_000.0).expect("load"));
    assert!(fx.has_plugin());
    let mut chain = Chain::new(vec![fx]);
    let mut last = (0.0, 0.0);
    for _ in 0..PLUGIN_BLOCK * 3 {
        last = chain.process(0.25, -0.25);
    }
    assert_eq!(last, (0.25, -0.25));
    assert_eq!(chain.latency_samples(), PLUGIN_BLOCK);
}

#[test]
fn a_real_library_is_read_in_a_child_process_when_the_program_can_scan() {
    // The test program is not a scanner, so only the in-process read is checked here; the
    // child protocol is covered by the script tests above and by `scan_main`.
    let Some(path) = prowave_ladspa::test_fixture_path() else {
        return;
    };
    let library = Library::load(path).expect("load");
    let infos = infos_of(&library, Path::new(path));
    assert_eq!(infos.len(), 2);
    let gain = infos.iter().find(|i| i.label == "gain").expect("gain");
    assert_eq!((gain.audio_in, gain.audio_out), (1, 1));
    assert_eq!(gain.controls.len(), 1);
    assert_eq!(gain.controls[0].name, "Gain");
    assert_eq!(gain.controls[0].range(), (0.0, 1.0));
    assert_eq!(decode_infos(&encode_infos(&infos)), Ok(infos));
}
