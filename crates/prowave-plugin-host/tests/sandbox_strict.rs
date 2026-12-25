//! `PROWAVE_PLUGIN_SANDBOX=strict`: the plug-in's process also loses the network, and on
//! Windows (an AppContainer) the user's files. Sound still crosses, a crash still costs only the
//! slot, and the process can still be started again. It is a test binary of its own because the
//! variable is read by every process started from here.
#![cfg(any(target_os = "linux", target_os = "macos", windows))]

use prowave_plugin_host::{scan_in_child, Format, Instance, Revival, ScanOutcome};
use std::path::Path;
use std::time::Duration;

mod common;
use common::eventually;

fn strict() {
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| {
        common::set_the_bait();
        std::env::set_var("PROWAVE_PLUGIN_SANDBOX", "strict");
    });
}

/// The gain effect in a strict process. `None` without the test plug-in, and under Wine, which
/// has no AppContainer: there the load must be refused, not done without one.
fn load() -> Option<Instance> {
    strict();
    let loaded = common::load_gain()?;
    if common::under_wine() {
        let why = loaded.err().expect("strict mode fails closed").to_string();
        assert!(why.contains("AppContainer"), "{why}");
        return None;
    }
    let instance = loaded.unwrap_or_else(|e| panic!("the strict process starts: {e}"));
    assert!(instance.restricted());
    Some(instance)
}

#[test]
fn a_strict_process_is_cut_off() {
    let Some(instance) = load() else {
        return;
    };
    let reach = common::reach(&instance);
    println!("{} strict: {reach:?}", std::env::consts::OS);
    assert!(!instance.crashed(), "{reach:?}");
    assert_eq!(reach.started_a_program, -1.0, "no new program: {reach:?}");
    assert_eq!(
        reach.connected, -1.0,
        "no network, loopback included: {reach:?}"
    );
    #[cfg(windows)]
    {
        assert_eq!(reach.in_app_container, 1.0, "{reach:?}");
        assert_eq!(
            reach.read_a_file, -1.0,
            "the user's files are closed: {reach:?}"
        );
        assert_eq!(reach.wrote_a_file, -1.0, "{reach:?}");
    }
    #[cfg(unix)]
    {
        assert_eq!(reach.local_socket, 1.0, "local sockets still: {reach:?}");
        assert_eq!(reach.read_a_file, 1.0, "files stay open here: {reach:?}");
    }
    #[cfg(target_os = "linux")]
    assert_eq!(reach.signalled_the_host, -1.0, "no signals: {reach:?}");
}

#[test]
fn a_strict_process_renders_and_is_started_again_after_a_crash() {
    let Some(instance) = load() else {
        return;
    };
    let mut processor = instance.processor();
    // "Gain" at a quarter is a half.
    instance.set_param(0, 0.25);
    let mut heard = |level: f32| {
        let (mut l, mut r) = ([level; 128], [level; 128]);
        processor.process(&mut l, &mut r);
        (l[127], r[0])
    };
    eventually("the sound comes through the plug-in", || {
        heard(0.5) == (0.25, 0.25)
    });
    let state = instance.save_state().expect("a state");
    // Loading the state 666 makes the fixture abort.
    assert!(!instance.load_state(&666.0f64.to_ne_bytes()));
    eventually("the crash is noticed", || instance.crashed());
    assert_eq!(heard(0.5), (0.5, 0.5), "dry while it is down");
    assert_eq!(instance.revive(Some(state)), Revival::Starting);
    eventually("it runs again", || !instance.crashed());
    eventually("with its state", || heard(0.5) == (0.25, 0.25));
    assert!(instance.restricted(), "restricted as before");
}

/// The file is listed by a process restricted the same way.
#[test]
fn a_strict_scan_lists_the_file() {
    strict();
    let Some(path) = common::fixture_path() else {
        return;
    };
    let outcome = scan_in_child(
        common::program(),
        Format::Clap,
        Path::new(path),
        Duration::from_secs(30),
    );
    if common::under_wine() {
        assert_eq!(outcome, ScanOutcome::Failed, "nothing is listed without it");
        return;
    }
    let ScanOutcome::Listed(found) = outcome else {
        panic!("the fixture lists: {outcome:?}");
    };
    assert_eq!(found.len(), 2, "{found:?}");
}

/// The plug-in's own window from inside the AppContainer.
#[cfg(windows)]
#[test]
fn a_contained_plug_in_still_shows_its_window() {
    let Some(instance) = load() else {
        return;
    };
    assert!(instance.has_editor());
    instance.open_editor("Track 1", false);
    eventually("the window is on screen", || instance.editor_open());
    instance.close_editor();
    eventually("the window is gone", || !instance.editor_open());
    assert!(!instance.crashed());
}
