use super::*;

/// Doubles the sound and reports a latency; remembers parameter 0.
struct Doubler {
    param: f32,
}

impl BlockEffect for Doubler {
    fn set_param(&mut self, index: usize, norm: f32) {
        if index == 0 {
            self.param = norm;
        }
    }
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        for i in 0..in_l.len() {
            out_l[i] = in_l[i] * 2.0;
            out_r[i] = in_r[i] * 2.0 * self.param;
        }
    }
    fn latency_samples(&self) -> usize {
        7
    }
    fn reset(&mut self) {}
}

#[test]
fn an_empty_slot_passes_the_sound_one_block_late() {
    let mut slot = PluginSlot::empty();
    let mut heard = Vec::new();
    for i in 0..PLUGIN_BLOCK * 2 {
        heard.push(slot.tick(i as f32, -(i as f32), None).0);
    }
    assert!(heard[..PLUGIN_BLOCK].iter().all(|x| *x == 0.0));
    for i in 0..PLUGIN_BLOCK {
        assert_eq!(heard[PLUGIN_BLOCK + i], i as f32);
    }
    assert!(!slot.has_plugin());
}

/// Writes parameter 0 into every frame and notes the length of each block it is given.
struct Stepper {
    param: f32,
    lengths: std::sync::Arc<std::sync::Mutex<Vec<usize>>>,
}

impl BlockEffect for Stepper {
    fn set_param(&mut self, _index: usize, norm: f32) {
        self.param = norm;
    }
    fn process(&mut self, in_l: &[f32], _: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        self.lengths.lock().expect("lock").push(in_l.len());
        out_l.fill(self.param);
        out_r.fill(self.param);
    }
    fn reset(&mut self) {}
}

#[test]
fn a_parameter_that_moves_inside_a_block_splits_it() {
    let lengths = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Stepper {
        param: 0.0,
        lengths: lengths.clone(),
    }));
    let mut heard = Vec::new();
    for i in 0..PLUGIN_BLOCK * 3 {
        // A ramp that steps every 32 frames of the first block, then stands still while
        // it is still sent, as automation does.
        if i % 32 == 0 {
            slot.set_param(0, (i / 32).min(3) as f32 / 4.0);
        }
        heard.push(slot.tick(0.0, 0.0, None).0);
    }
    // Each part of the first block, one block later.
    for (part, value) in [0.0, 0.25, 0.5, 0.75].into_iter().enumerate() {
        let at = PLUGIN_BLOCK + part * 32;
        assert!(heard[at..at + 32].iter().all(|x| *x == value), "{part}");
    }
    assert!(heard[PLUGIN_BLOCK * 2..].iter().all(|x| *x == 0.75));
    assert_eq!(*lengths.lock().expect("lock"), [32, 32, 32, 32, 128, 128]);
}

#[test]
fn moving_parameters_does_not_allocate() {
    let lengths = std::sync::Arc::new(std::sync::Mutex::new(Vec::with_capacity(4096)));
    // A first lock allocates on macOS: take it before allocations are forbidden.
    drop(lengths.lock());
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Stepper {
        param: 0.0,
        lengths,
    }));
    assert_no_alloc::assert_no_alloc(|| {
        for i in 0..PLUGIN_BLOCK * 8 {
            for param in 0..MAX_MOVES + 4 {
                slot.set_param(param, (i % 101) as f32 / 101.0);
            }
            slot.tick(0.1, 0.1, None);
        }
    });
}

#[test]
fn a_plugin_processes_whole_blocks_and_hears_its_parameters() {
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Doubler { param: 0.0 }));
    slot.set_param(0, 0.5);
    assert_eq!(slot.reported_latency(), 7);
    let mut last = (0.0, 0.0);
    for _ in 0..PLUGIN_BLOCK * 2 {
        last = slot.tick(0.25, 0.25, None);
    }
    assert_eq!(last, (0.5, 0.25));
    // A position outside 0..1 is put into range.
    slot.set_param(0, 7.0);
    for _ in 0..PLUGIN_BLOCK * 2 {
        last = slot.tick(0.25, 0.25, None);
    }
    assert_eq!(last, (0.5, 0.5));
}

#[test]
fn a_copy_of_a_slot_has_no_plugin() {
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Doubler { param: 1.0 }));
    assert!(!slot.clone().has_plugin());
}

#[test]
fn the_slot_does_not_allocate_while_it_runs() {
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Doubler { param: 1.0 }));
    assert_no_alloc::assert_no_alloc(|| {
        for i in 0..PLUGIN_BLOCK * 4 {
            slot.set_param(0, 0.5);
            slot.tick(i as f32 * 0.001, 0.0, None);
        }
        slot.reset();
    });
    slot.set_plugin(adder());
    assert_no_alloc::assert_no_alloc(|| {
        for i in 0..PLUGIN_BLOCK * 4 {
            slot.tick(i as f32 * 0.001, 0.0, Some((0.5, 0.5)));
        }
        slot.reset();
    });
}

/// Remembers every position it was told before a block.
struct Listener {
    told: std::sync::Arc<std::sync::Mutex<Vec<HostPosition>>>,
}

impl BlockEffect for Listener {
    fn set_param(&mut self, _index: usize, _norm: f32) {}
    fn set_position(&mut self, pos: &HostPosition) {
        if let Ok(mut told) = self.told.lock() {
            told.push(*pos);
        }
    }
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        out_l.copy_from_slice(in_l);
        out_r.copy_from_slice(in_r);
    }
    fn reset(&mut self) {}
}

/// Playing at `beat` in 4/4: the bar it is in starts at the last multiple of four.
fn playing(beat: f64, tempo: f64) -> HostPosition {
    let bar = (beat / 4.0).floor();
    HostPosition {
        playing: true,
        beat,
        seconds: beat * 60.0 / tempo,
        tempo,
        bar_start: bar * 4.0,
        bar_number: bar as i32,
        ..HostPosition::default()
    }
}

#[test]
fn a_position_moves_on_with_the_tempo_while_playing() {
    let p = playing(8.0, 120.0);
    // 48000 frames at 48 kHz is a second: two beats at 120.
    let later = p.advanced(48_000, 48_000.0);
    assert_eq!((later.beat, later.seconds), (10.0, p.seconds + 1.0));
    // The bar follows: 4/4, bar 2 started at 8, so beat 10 is still bar 2...
    assert_eq!((later.bar_start, later.bar_number), (8.0, 2));
    // ...and six beats later it is the next bar.
    let next = p.advanced(48_000 * 3, 48_000.0);
    assert_eq!(
        (next.beat, next.bar_start, next.bar_number),
        (14.0, 12.0, 3)
    );
    // 3/4: a bar is three beats, so six beats on is two bars on.
    let waltz = HostPosition { sig_num: 3, ..p };
    let next = waltz.advanced(48_000 * 3, 48_000.0);
    assert_eq!((next.bar_start, next.bar_number), (14.0, 4));
    // Stopped, or no time, it stays.
    let stopped = HostPosition::default();
    assert_eq!(stopped.advanced(48_000, 48_000.0), stopped);
    assert_eq!(p.advanced(0, 48_000.0), p);
}

#[test]
fn a_plugin_is_told_the_song_at_the_first_frame_of_each_of_its_blocks() {
    let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Listener { told: told.clone() }));
    // The engine says where the song is at the start of a 512-frame buffer (four of the
    // plug-in's blocks)...
    slot.set_clock(&playing(8.0, 120.0), 48_000.0);
    for _ in 0..PLUGIN_BLOCK * 4 {
        slot.tick(0.0, 0.0, None);
    }
    // ...the next buffer starts 512 frames later, and says so again.
    let moved = playing(8.0, 120.0).advanced(512, 48_000.0);
    slot.set_clock(&moved, 48_000.0);
    for _ in 0..PLUGIN_BLOCK {
        slot.tick(0.0, 0.0, None);
    }
    let told = told.lock().map(|t| t.clone()).unwrap_or_default();
    let beat_of = |block: u32| 8.0 + f64::from(block * 128) / 48_000.0 * 2.0;
    assert_eq!(told.len(), 5);
    for (i, pos) in told.iter().enumerate() {
        assert!(
            (pos.beat - beat_of(i as u32)).abs() < 1e-9,
            "block {i}: {}",
            pos.beat
        );
        assert!(pos.playing && pos.tempo == 120.0);
    }
}

/// Keeps the last beat it was told, without allocating.
struct Tracker {
    beat: f64,
}

impl BlockEffect for Tracker {
    fn set_param(&mut self, _index: usize, _norm: f32) {}
    fn set_position(&mut self, pos: &HostPosition) {
        self.beat = pos.beat;
    }
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        out_l.copy_from_slice(in_l);
        out_r.copy_from_slice(in_r);
    }
    fn reset(&mut self) {}
}

#[test]
fn telling_a_slot_the_song_does_not_allocate() {
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Tracker { beat: 0.0 }));
    assert_no_alloc::assert_no_alloc(|| {
        let clock = playing(3.0, 100.0);
        for _ in 0..4 {
            slot.set_clock(&clock, 44_100.0);
            for _ in 0..PLUGIN_BLOCK {
                slot.tick(0.1, 0.1, None);
            }
        }
    });
}

/// A plug-in that takes moves at their frame: notes where each arrived.
struct Precise {
    moves: std::sync::Arc<std::sync::Mutex<Vec<(u32, usize, f32)>>>,
    blocks: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl BlockEffect for Precise {
    fn set_param(&mut self, _index: usize, _norm: f32) {
        unreachable!("a sample-accurate plug-in is told the frame");
    }
    fn sample_accurate(&self) -> bool {
        true
    }
    fn set_param_at(&mut self, offset: u32, index: usize, norm: f32) {
        self.moves.lock().expect("lock").push((offset, index, norm));
    }
    fn process(&mut self, in_l: &[f32], _: &[f32], _: &mut [f32], _: &mut [f32]) {
        assert_eq!(in_l.len(), PLUGIN_BLOCK, "its blocks are not split");
        self.blocks
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    fn reset(&mut self) {}
}

#[test]
fn a_sample_accurate_plugin_gets_each_move_at_its_frame() {
    let moves = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let blocks = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut slot = PluginSlot::empty();
    slot.set_plugin(Box::new(Precise {
        moves: moves.clone(),
        blocks: blocks.clone(),
    }));
    for i in 0..PLUGIN_BLOCK * 2 {
        // Automation sends a value again and again; only what is new goes on, and once at
        // the start of each block.
        if i % 16 == 3 {
            slot.set_param(2, if i < 41 { 0.25 } else { 0.5 });
        }
        slot.tick(0.0, 0.0, None);
    }
    assert_eq!(
        *moves.lock().expect("lock"),
        [
            (3, 2, 0.25),
            (19, 2, 0.25),
            (51, 2, 0.5),
            (3, 2, 0.5),
            (19, 2, 0.5),
        ]
    );
    assert_eq!(blocks.load(std::sync::atomic::Ordering::Relaxed), 2);
}

/// Adds its side chain to the sound, as the test plug-in in C does.
#[derive(Default)]
struct Adder {
    side: Vec<f32>,
    given: usize,
}

impl BlockEffect for Adder {
    fn set_param(&mut self, _index: usize, _norm: f32) {}
    fn has_side_chain(&self) -> bool {
        true
    }
    fn set_side_chain(&mut self, left: &[f32], _right: &[f32]) {
        self.given = left.len();
        self.side[..left.len()].copy_from_slice(left);
    }
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        let given = std::mem::take(&mut self.given);
        for i in 0..in_l.len() {
            out_l[i] = in_l[i] + if i < given { self.side[i] } else { 0.0 };
            out_r[i] = in_r[i];
        }
    }
    fn reset(&mut self) {}
}

fn adder() -> Box<Adder> {
    Box::new(Adder {
        side: vec![0.0; PLUGIN_BLOCK],
        given: 0,
    })
}

#[test]
fn a_side_chain_arrives_beside_the_frame_it_was_played_with() {
    let mut slot = PluginSlot::empty();
    slot.set_plugin(adder());
    assert!(slot.has_side_chain());
    let key = |i: usize| (i < PLUGIN_BLOCK).then_some((i as f32, 0.0));
    let heard: Vec<f32> = (0..PLUGIN_BLOCK * 3)
        .map(|i| slot.tick(1.0, 0.0, key(i)).0)
        .collect();
    // One block late: the first block carried the key, the second none.
    for i in 0..PLUGIN_BLOCK {
        assert_eq!(heard[PLUGIN_BLOCK + i], 1.0 + i as f32);
        assert_eq!(heard[PLUGIN_BLOCK * 2 + i], 1.0);
    }
}

#[test]
fn a_plugins_side_chain_listens_to_the_bus_chosen_for_its_slot() {
    use crate::fx::{Fx, FxKind};
    let mut fx = Fx::new(FxKind::Plugin, [0.0; crate::MAX_FX_PARAMS], false, 48_000.0);
    fx.set_side_bus(3);
    assert_eq!(fx.key_bus(), None, "no plug-in yet");
    fx.set_plugin(Box::new(Doubler { param: 0.0 }));
    assert_eq!(fx.key_bus(), None, "a plug-in without the input");
    fx.set_plugin(adder());
    assert_eq!(fx.key_bus(), Some(3));
    fx.set_side_bus(0);
    assert_eq!(fx.key_bus(), None);
}
