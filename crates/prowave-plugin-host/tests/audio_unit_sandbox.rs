//! Apple's Audio Units in a process of their own, by default and under the strict seatbelt
//! profile: the same sound as in this process, an instrument's notes, and the unit's window.
//! One test, alone in its binary, because it changes the environment the processes start with.
#![cfg(target_os = "macos")]

use prowave_plugin_host::{load, load_sandboxed, scan_audio_units, MidiEvent, PluginInfo};

mod common;
use common::eventually;

const BLOCK: usize = 128;

fn apple(name: &str) -> PluginInfo {
    scan_audio_units()
        .into_iter()
        .find(|info| info.vendor == "Apple" && info.name == name)
        .unwrap_or_else(|| panic!("macOS has {name}"))
}

fn effect_matches(mode: &str) {
    let info = apple("AULowpass");
    let here = load(&info, 48_000.0, BLOCK).expect("here");
    let there = load_sandboxed(&info, 48_000.0, BLOCK, common::program())
        .unwrap_or_else(|e| panic!("{mode}: in its own process: {e}"));
    assert!(
        there.restricted(),
        "{mode}: the seatbelt profile was applied"
    );
    assert_eq!(there.params().len(), here.params().len());
    here.set_param(0, 0.1);
    there.set_param(0, 0.1);
    // The other process takes the value in its own time: ask it something, so that it has
    // answered, and so applied the value, before the first block.
    let _ = there.param_text(0);
    let (mut a, mut b) = (here.processor(), there.processor());
    b.set_offline(true);
    let mut worst = 0.0f32;
    let mut loudest = 0.0f32;
    let mut first_differs = None;
    for block in 0..50 {
        let mut al: [f32; BLOCK] =
            std::array::from_fn(|i| 0.5 * ((block * BLOCK + i) as f32 * 0.3).sin());
        let (mut ar, mut bl, mut br) = (al, al, al);
        a.process(&mut al, &mut ar);
        b.process(&mut bl, &mut br);
        for (x, y) in al.iter().zip(&bl) {
            if (x - y).abs() > 1e-5 {
                first_differs.get_or_insert((block, *x, *y));
            }
            worst = worst.max((x - y).abs());
            loudest = loudest.max(x.abs());
        }
    }
    println!(
        "{mode}: loudest {loudest}, largest difference {worst}, first difference (block, here, \
         there) {first_differs:?}"
    );
    assert!(loudest > 0.001 && worst < 1e-5, "{mode}: the same sound");
    assert!(!there.crashed(), "{mode}");
    let state = there.save_state().expect("a state crosses");
    assert!(here.load_state(&state));
}

fn instrument_sounds(mode: &str) {
    let there = load_sandboxed(&apple("DLSMusicDevice"), 48_000.0, BLOCK, common::program())
        .unwrap_or_else(|e| panic!("{mode}: in its own process: {e}"));
    let mut processor = there.processor();
    processor.set_offline(true);
    processor.send_midi(MidiEvent::note_on(0, 0, 69, 110));
    let mut heard = 0.0f32;
    for _ in 0..100 {
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        processor.process(&mut l, &mut r);
        heard = l.iter().fold(heard, |m, s| m.max(s.abs()));
    }
    println!("{mode}: the instrument peaks at {heard}");
    assert!(heard > 0.01, "{mode}: the note sounds");
}

fn window_opens(mode: &str) {
    let there = load_sandboxed(&apple("AUDelay"), 48_000.0, BLOCK, common::program())
        .unwrap_or_else(|e| panic!("{mode}: in its own process: {e}"));
    assert!(there.has_editor());
    there.open_editor("Track 1", false);
    eventually("the unit's window is on screen", || there.editor_open());
    there.close_editor();
    eventually("the window is gone", || !there.editor_open());
    assert!(!there.crashed(), "{mode}");
}

#[test]
fn apples_units_run_in_a_restricted_process_of_their_own() {
    for mode in ["default", "strict"] {
        if mode == "strict" {
            std::env::set_var("PROWAVE_PLUGIN_SANDBOX", "strict");
        }
        effect_matches(mode);
        instrument_sounds(mode);
        window_opens(mode);
    }
}
