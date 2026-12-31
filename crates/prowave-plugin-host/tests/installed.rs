//! Manual opt-in checks for locally installed plug-ins. Set PROWAVE_TEST_PLUGINS to a
//! nonempty path (CLAP/VST3) or name/vendor (Audio Unit) fragment selecting plug-ins you trust:
//! `PROWAVE_TEST_PLUGINS=MyPlugin cargo test -p prowave-plugin-host --test installed -- --ignored --nocapture`.
//! Native effect workers are process-isolated on Unix. Windows effect hosting is not isolated
//! yet, so this test deliberately does not execute external Windows plug-ins.

// Only Unix currently guarantees load_sandboxed does not fall back to in-process hosting.
#![cfg(unix)]

use prowave_plugin_host::{
    installed, load_sandboxed, scan_audio_units, scan_file, Format, PluginInfo,
};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const CHILD_PATH: &str = "PROWAVE_TEST_INSTALLED_CHILD_PATH";
const CHILD_FORMAT: &str = "PROWAVE_TEST_INSTALLED_CHILD_FORMAT";
const PROCESS_TEST: &str = "installed_plugins_load_and_process";
const EDITOR_TEST: &str = "installed_plugins_show_their_own_window";

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"))
}

fn exercise(info: &PluginInfo) {
    let instance = load_sandboxed(info, 48_000.0, 64, program())
        .unwrap_or_else(|error| panic!("{:?} {}: {error}", info.format, info.name));
    let mut processor = instance.processor();
    processor.set_offline(true);
    let mut energy = 0.0f64;
    for block in 0..200 {
        let mut left = [0.0f32; 64];
        let mut right = [0.0f32; 64];
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            let t = (block * 64 + i) as f32 / 48_000.0;
            *l = 0.25 * (t * 440.0 * std::f32::consts::TAU).sin();
            *r = *l;
        }
        if block == 50 && !instance.params().is_empty() {
            instance.set_param(0, 0.75);
        }
        processor.process(&mut left, &mut right);
        assert!(!instance.crashed(), "{} crashed or timed out", info.name);
        assert!(left.iter().chain(&right).all(|s| s.is_finite()));
        energy += left.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
    }
    let state = instance.save_state();
    let restored = state.as_ref().map(|s| instance.load_state(s));
    assert_ne!(
        restored,
        Some(false),
        "{} rejected its own state",
        info.name
    );
    assert!(
        !instance.crashed(),
        "{} crashed during state I/O",
        info.name
    );
    println!(
        "  {:?} {} ({}): {} params, latency {}, energy {energy:.3}, state {:?} bytes, restored {restored:?}",
        info.format, info.name, info.vendor, instance.params().len(),
        instance.latency_samples(), state.map(|s| s.len()),
    );
}

fn editor(info: &PluginInfo) {
    let seconds = std::env::var("PROWAVE_TEST_SECONDS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(5)
        .clamp(1, 15);
    let instance = load_sandboxed(info, 48_000.0, 64, program())
        .unwrap_or_else(|error| panic!("{:?} {}: {error}", info.format, info.name));
    assert!(
        instance.has_editor(),
        "{} has no supported native editor",
        info.name
    );
    instance.open_editor(&format!("{:?} · {}", info.format, info.name), false);
    let mut processor = instance.processor();
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until {
        let (mut l, mut r) = ([0.1f32; 64], [0.1f32; 64]);
        processor.process(&mut l, &mut r);
        assert!(!instance.crashed(), "{} crashed", info.name);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(
        instance.editor_open(),
        "{} native editor did not open",
        info.name
    );
    instance.close_editor();
}

/// Scan runs inside one dedicated test child per selected library. The actual processing/editor
/// still uses the normal isolated host worker. An uncooperative scanner cannot crash the test
/// runner or run indefinitely; kill its private process group (including nested workers) on timeout.
fn child_library(test: &str, format: Format, path: &Path) {
    let mut child = Command::new(std::env::current_exe().expect("test program"))
        .args(["--ignored", "--exact", test, "--nocapture"])
        .env(CHILD_PATH, path)
        .env(CHILD_FORMAT, format.name())
        .process_group(0)
        .spawn()
        .expect("start dedicated plug-in test child");
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("poll child") {
            assert!(status.success(), "{}: child {status}", path.display());
            return;
        }
        if started.elapsed() > Duration::from_secs(60) {
            // SAFETY: the child owns a new process group identified by its PID, and the
            // child has not exited/reaped. The group contains only this test and its workers.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            let _ = child.wait();
            panic!("{}: plug-in test timed out", path.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn selected(test: &str, run: fn(&PluginInfo)) {
    let only = std::env::var("PROWAVE_TEST_PLUGINS").unwrap_or_default();
    assert!(
        !only.trim().is_empty(),
        "set PROWAVE_TEST_PLUGINS to select trusted local plug-ins explicitly"
    );
    if let Some(path) = std::env::var_os(CHILD_PATH) {
        let path = Path::new(&path);
        let format = Format::from_name(&std::env::var(CHILD_FORMAT).expect("child format"))
            .expect("known format");
        assert!(matches!(format, Format::Clap | Format::Vst3));
        assert!(path.to_string_lossy().contains(&only));
        let found =
            scan_file(format, path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(
            !found.is_empty(),
            "{}: no supported effect classes",
            path.display()
        );
        for info in &found {
            run(info);
        }
        return;
    }
    let mut count = 0;
    for format in [Format::Clap, Format::Vst3] {
        for path in installed(format) {
            if path.to_string_lossy().contains(&only) {
                count += 1;
                println!("{}", path.display());
                child_library(test, format, &path);
            }
        }
    }
    // Audio Unit discovery asks the OS for descriptors and runs no third-party plug-in code;
    // exercise uses the dedicated isolated host.
    for info in scan_audio_units() {
        if info.name.contains(&only) || info.vendor.contains(&only) {
            count += 1;
            run(&info);
        }
    }
    assert!(count > 0, "no installed plug-ins matched {only:?}");
}

#[test]
#[ignore = "manual opt-in: needs explicitly selected trusted installed plug-ins"]
fn installed_plugins_load_and_process() {
    selected(PROCESS_TEST, exercise);
}

#[test]
#[ignore = "manual opt-in: needs explicitly selected trusted plug-ins with supported native editors and a screen"]
fn installed_plugins_show_their_own_window() {
    selected(EDITOR_TEST, editor);
}

#[cfg(target_os = "linux")]
fn assert_editor_is_available(format: Format) {
    let display = std::env::var_os("DISPLAY").expect("run this test on an X11 display");
    assert!(
        !display.to_string_lossy().is_empty(),
        "DISPLAY is set but empty"
    );
    let only = std::env::var("PROWAVE_TEST_PLUGINS").unwrap_or_default();
    let program = std::path::Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    for path in installed(format) {
        if !path.to_string_lossy().contains(&only) {
            continue;
        }
        let found = match scan_file(format, &path) {
            Ok(found) => found,
            Err(error) => {
                println!("{}: {error}", path.display());
                continue;
            }
        };
        for info in found {
            match prowave_plugin_host::load_sandboxed(&info, 48_000.0, 64, program) {
                Ok(instance) => {
                    if instance.has_editor() {
                        println!("{:?} {}: editor available", info.format, info.name);
                        return;
                    }
                }
                Err(error) => println!("{:?} {}: {error}", info.format, info.name),
            }
        }
    }
    panic!("no installed {format:?} plug-in reported an editor on DISPLAY");
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs CLAP plug-ins installed on this computer, and a screen"]
fn clap_editor_is_available_on_x11() {
    assert_editor_is_available(Format::Clap);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs VST3 plug-ins installed on this computer, and a screen"]
fn vst3_editor_is_available_on_x11() {
    assert_editor_is_available(Format::Vst3);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs LV2 plug-ins installed on this computer, and a screen"]
fn lv2_editor_is_available_on_x11() {
    assert_editor_is_available(Format::Lv2);
}
