//! A plug-in in a process of its own: the same answers as in-process, and a plug-in that
//! crashes or hangs while playing costs its slot, not the host.
#![cfg(any(unix, windows))]

use prowave_plugin_host::{
    load_sandboxed, scan_file, Format, Instance, Processor, Revival, SongPosition,
};
use std::path::Path;
use std::time::{Duration, Instant};

/// The fixture in its own process, or `None` when the build had no C compiler.
fn fixture() -> Option<Instance> {
    let path = option_env!("CLAP_FIXTURE")?;
    let info = scan_file(Format::Clap, Path::new(path))
        .expect("scan")
        .remove(0);
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    Some(load_sandboxed(&info, 48_000.0, 64, program).expect("the process starts"))
}

/// What one block of `level` sounds like after the plug-in.
fn heard(processor: &mut Processor, level: f32) -> f32 {
    let (mut l, mut r) = ([level; 64], [level; 64]);
    processor.process(&mut l, &mut r);
    l[63]
}

/// Waits until `done` is true (the other process answers within a few ticks).
fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < until, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_plug_in_in_its_own_process_answers_like_one_in_ours() {
    let Some(instance) = fixture() else {
        return;
    };
    assert_eq!(instance.params().len(), 5);
    assert_eq!(instance.params()[0].name, "Gain");
    assert_eq!(instance.param(0), 0.5);
    assert_eq!(instance.param_text(0), "loud");
    assert_eq!(instance.latency_samples(), 7);
    assert!(!instance.crashed());

    let mut processor = instance.processor();
    let (mut left, mut right) = ([0.5f32; 64], [-0.25f32; 64]);
    processor.process(&mut left, &mut right);
    assert_eq!((left[0], right[63]), (0.5, -0.25), "the default gain is 1");

    // A move on the main thread crosses the pipe, then the plug-in's own queue.
    instance.set_param(0, 0.25);
    assert_eq!(instance.param(0), 0.25);
    eventually("the gain is heard", || {
        let (mut l, mut r) = ([1.0f32; 64], [1.0f32; 64]);
        processor.process(&mut l, &mut r);
        l[0] == 0.5
    });
    assert_eq!(instance.param_text(0), "quiet");

    // Automation on the audio thread crosses in the shared memory with the block.
    processor.set_param_norm(0, 1.0);
    let (mut l, mut r) = ([0.5f32; 16], [0.5f32; 16]);
    processor.process(&mut l, &mut r);
    assert_eq!((l[0], r[15]), (1.0, 1.0));
    // ...and the plug-in's process reports the move back.
    eventually("the automated position is known", || {
        instance.param(0) == 1.0
    });
}

#[test]
fn state_crosses_the_process_boundary() {
    let (Some(a), Some(b)) = (fixture(), fixture()) else {
        return;
    };
    a.set_param(0, 0.75);
    let mut processor = a.processor();
    eventually("the move reached the plug-in", || {
        let (mut l, mut r) = ([1.0f32; 64], [1.0f32; 64]);
        processor.process(&mut l, &mut r);
        l[0] == 1.5
    });
    let state = a.save_state().expect("the plug-in has a state");
    assert_eq!(state, 1.5f64.to_ne_bytes());
    assert!(b.load_state(&state));
    eventually("the loaded position is known", || b.param(0) == 0.75);
    assert!(!b.load_state(&[1, 2, 3]), "a short state is refused");
}

#[test]
fn a_plug_in_that_crashes_while_playing_leaves_the_sound_dry() {
    let Some(instance) = fixture() else {
        return;
    };
    let mut processor = instance.processor();
    instance.set_param(0, 0.0);
    eventually("the plug-in is silencing the sound", || {
        let (mut l, mut r) = ([1.0f32; 64], [1.0f32; 64]);
        processor.process(&mut l, &mut r);
        l[0] == 0.0
    });
    // "Crash" past half: the plug-in calls abort() in its process callback.
    processor.set_param_norm(1, 1.0);
    let (mut l, mut r) = ([0.5f32; 64], [0.25f32; 64]);
    processor.process(&mut l, &mut r);
    eventually("the crash is noticed", || instance.crashed());
    let (mut l, mut r) = ([0.5f32; 64], [0.25f32; 64]);
    let started = Instant::now();
    processor.process(&mut l, &mut r);
    assert!(
        started.elapsed() < Duration::from_millis(5),
        "no waiting on a dead process"
    );
    assert_eq!(
        (l[0], r[63]),
        (0.5, 0.25),
        "the sound passes through the slot"
    );
    // The main-thread side answers at once too, with nothing.
    assert_eq!(instance.save_state(), None);
    assert!(!instance.has_editor());
}

#[test]
fn a_plug_in_that_hangs_costs_one_late_block() {
    let Some(instance) = fixture() else {
        return;
    };
    let mut processor = instance.processor();
    let (mut l, mut r) = ([0.5f32; 64], [0.5f32; 64]);
    processor.process(&mut l, &mut r);
    // "Hang" past half: the plug-in never returns from its process callback.
    processor.set_param_norm(2, 1.0);
    let started = Instant::now();
    processor.process(&mut l, &mut r);
    let late = started.elapsed();
    assert!(
        late < Duration::from_millis(500),
        "the wait is bounded ({late:?})"
    );
    assert_eq!(l[0], 0.5, "the late block passes dry");
    for _ in 0..100 {
        let started = Instant::now();
        processor.process(&mut l, &mut r);
        assert!(
            started.elapsed() < Duration::from_millis(5),
            "no more waiting"
        );
        assert_eq!((l[0], r[0]), (0.5, 0.5));
    }
    assert!(!instance.crashed(), "it is stuck, not gone");
    // Dropping the instance ends the stuck process.
}

#[test]
fn the_song_position_crosses_the_process_boundary() {
    let Some(instance) = fixture() else {
        return;
    };
    // "Probe" makes the plug-in write the transport it was given into its output.
    instance.set_param(3, 1.0);
    let mut processor = instance.processor();
    let position = SongPosition {
        playing: true,
        recording: false,
        beat: 12.5,
        seconds: 6.25,
        tempo: 120.0,
        sig_num: 3,
        sig_den: 4,
        bar_start: 12.0,
        bar_number: 4,
        cycle: Some((8.0, 16.0)),
    };
    processor.set_position(&position);
    eventually("the plug-in is told where the song is", || {
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        processor.process(&mut l, &mut r);
        // tempo, beats, seconds, signature, bar, bar start, loop.
        l[0] == 120.0
            && l[1] == 12.5
            && l[2] == 6.25
            && (l[3], l[4]) == (3.0, 4.0)
            && (l[5], l[6]) == (4.0, 12.0)
            && (l[8], l[9]) == (8.0, 16.0)
            && (l[7] as u32 & 16) != 0
    });
}

#[test]
fn a_crashed_plug_in_is_started_again_with_its_state() {
    let Some(instance) = fixture() else {
        return;
    };
    let mut processor = instance.processor();
    instance.set_param(0, 0.0);
    eventually("the plug-in is silencing the sound", || {
        heard(&mut processor, 1.0) == 0.0
    });
    let state = instance.save_state().expect("a state");
    assert_eq!(instance.revive(Some(state.clone())), Revival::NotNeeded);
    // "Crash" past half.
    processor.set_param_norm(1, 1.0);
    heard(&mut processor, 1.0);
    eventually("the crash is noticed", || instance.crashed());
    assert_eq!(heard(&mut processor, 1.0), 1.0, "dry while it is down");

    assert_eq!(instance.revive(Some(state.clone())), Revival::Starting);
    eventually("it runs again", || !instance.crashed());
    // The same processor the engine holds plays the new process, with the state put back.
    eventually("the gain is back to nothing", || {
        heard(&mut processor, 1.0) == 0.0
    });
    eventually("and the position is known", || instance.param(0) == 0.0);
    assert!(!instance.crashed());
}

#[test]
fn a_plug_in_that_keeps_crashing_is_left_off() {
    let Some(instance) = fixture() else {
        return;
    };
    let mut processor = instance.processor();
    for round in 0..4 {
        processor.set_param_norm(1, 1.0);
        heard(&mut processor, 1.0);
        eventually("the crash is noticed", || instance.crashed());
        let revival = instance.revive(None);
        if round < 3 {
            assert_eq!(revival, Revival::Starting, "round {round}");
            eventually("it runs again", || !instance.crashed());
        } else {
            assert_eq!(revival, Revival::GaveUp);
        }
    }
    assert!(instance.crashed());
    assert_eq!(heard(&mut processor, 0.5), 0.5);
}

#[test]
fn a_crash_on_the_main_thread_side_is_survived_too() {
    let Some(instance) = fixture() else {
        return;
    };
    // Loading the state 666 makes the fixture abort.
    assert!(!instance.load_state(&666.0f64.to_ne_bytes()));
    eventually("the crash is noticed", || instance.crashed());
    assert_eq!(instance.save_state(), None);
    assert_eq!(instance.revive(None), Revival::Starting);
    eventually("it runs again", || !instance.crashed());
    assert_eq!(instance.param_text(0), "loud");
}

#[test]
fn a_hung_plug_in_is_ended_and_can_be_started_again() {
    let Some(instance) = fixture() else {
        return;
    };
    let mut processor = instance.processor();
    heard(&mut processor, 1.0);
    processor.set_param_norm(2, 1.0);
    heard(&mut processor, 1.0);
    let started = Instant::now();
    while !instance.crashed() {
        assert!(started.elapsed() < Duration::from_secs(20), "never ended");
        instance.idle();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(started.elapsed() >= Duration::from_secs(4), "not too soon");
    assert_eq!(instance.revive(None), Revival::Starting);
    eventually("it runs again", || !instance.crashed());
    eventually("it answers", || {
        processor.set_param_norm(0, 0.0);
        heard(&mut processor, 1.0) == 0.0
    });
}

#[test]
fn a_main_thread_stuck_while_nothing_plays_is_noticed_by_its_heartbeat() {
    let Some(instance) = fixture() else {
        return;
    };
    // An answering plug-in is left alone, however long it is idle.
    let calm = Instant::now();
    while calm.elapsed() < Duration::from_secs(17) {
        instance.idle();
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!instance.crashed());
    // Loading the state 667 never returns: no audio block shows it.
    assert!(!instance.load_state(&667.0f64.to_ne_bytes()));
    let started = Instant::now();
    while !instance.crashed() {
        assert!(started.elapsed() < Duration::from_secs(30), "never ended");
        instance.idle();
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(instance.revive(None), Revival::Starting);
    eventually("it runs again", || !instance.crashed());
    assert_eq!(instance.param_text(0), "loud");
}

#[test]
fn a_crash_while_loading_is_an_error_not_a_crash() {
    let Some(good) = option_env!("CLAP_FIXTURE") else {
        return;
    };
    let Some(bad) = option_env!("CLAP_FIXTURE_CRASH") else {
        return;
    };
    let mut info = scan_file(Format::Clap, Path::new(good))
        .expect("scan")
        .remove(0);
    info.path = bad.into();
    let program = Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"));
    assert!(load_sandboxed(&info, 48_000.0, 64, program).is_err());
}

#[test]
fn a_plug_ins_process_may_not_reach_what_it_has_no_need_of() {
    let Some(instance) = fixture() else {
        return;
    };
    let mut processor = instance.processor();
    // "Reach" makes the fixture try what a restricted process is refused.
    processor.set_param_norm(4, 1.0);
    let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
    processor.process(&mut l, &mut r);
    #[cfg(target_os = "linux")]
    assert_eq!(
        (l[0], l[1], l[2]),
        (1.0, 1.0, -1.0),
        "the network and local sockets by default, no signals to others"
    );
    // Wine takes the job's one-process limit and does not enforce it: only Windows can show it.
    #[cfg(windows)]
    if !under_wine() {
        assert_eq!(l[0], -1.0, "no new process");
    }
}

#[cfg(windows)]
fn under_wine() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(name: *const u8) -> *mut std::ffi::c_void;
        fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
    }
    // SAFETY: NUL-terminated names; `ntdll` is loaded in every process.
    unsafe {
        let ntdll = GetModuleHandleA(c"ntdll".as_ptr().cast());
        !GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_null()
    }
}

/// On Windows the fixture has a window of its own; it goes in the host's window.
#[cfg(windows)]
#[test]
fn the_plug_ins_window_opens_and_closes() {
    let Some(instance) = fixture() else {
        return;
    };
    assert!(instance.has_editor());
    instance.open_editor("Track 1", false);
    eventually("the window is on screen", || instance.editor_open());
    // Time to look at it (the screenshot check of this test sets it).
    let hold = std::env::var("PROWAVE_TEST_EDITOR_SECONDS").unwrap_or_default();
    std::thread::sleep(Duration::from_secs(hold.parse().unwrap_or(0)));
    instance.close_editor();
    eventually("the window is gone", || !instance.editor_open());
    instance.open_editor("Track 1", true);
    eventually("and can be opened again", || instance.editor_open());
}
