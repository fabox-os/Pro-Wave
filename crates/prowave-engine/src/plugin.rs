//! Hosted effect plug-ins in the engine's Audio FX slot ([`BlockEffect`]).
//!
//! Logic Pro equivalent: a third-party plug-in in an Audio FX slot. The engine knows nothing
//! about plug-in formats: the app loads a LADSPA library (`prowave-ladspa`) and hands the engine
//! an object that implements [`BlockEffect`]. It is made, and dropped, off the audio thread (an
//! effect inside a [`crate::Chain`] leaves through the garbage queue with the chain), so a
//! plug-in's `instantiate` and `cleanup` never run on the audio thread. Only
//! [`BlockEffect::process`] and [`BlockEffect::set_param`] do.
//!
//! Plug-ins work on blocks, the engine on frames. [`PluginSlot`] gathers [`PLUGIN_BLOCK`]
//! frames, runs the plug-in once, and plays the result one block later. That is
//! [`PLUGIN_BLOCK`] samples of latency, which the mixer's delay compensation makes up for.

use std::fmt;

/// Frames a hosted effect processes at a time, and the latency it adds (2.7 ms at 48 kHz).
pub const PLUGIN_BLOCK: usize = 128;

/// Where the song is, as a hosted plug-in is told it (Logic: what a tempo-synced delay or
/// arpeggiator follows). Worked out once for each block the engine renders, and moved forward
/// to the first frame of the plug-in's own block by [`HostPosition::advanced`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostPosition {
    pub playing: bool,
    pub recording: bool,
    /// Quarter notes from the start of the song.
    pub beat: f64,
    /// Seconds from the start of the song.
    pub seconds: f64,
    /// Beats (quarter notes) per minute.
    pub tempo: f64,
    /// The time signature, as 3/4 is (3, 4).
    pub sig_num: u32,
    pub sig_den: u32,
    /// Quarter notes from the start of the song to the start of the bar `beat` is in.
    pub bar_start: f64,
    /// That bar's number, the first bar being 0.
    pub bar_number: i32,
    /// The cycle (loop), in quarter notes, while it is on.
    pub cycle: Option<(f64, f64)>,
}

impl Default for HostPosition {
    /// Stopped at the start of a 4/4 song at 120 BPM.
    fn default() -> Self {
        Self {
            playing: false,
            recording: false,
            beat: 0.0,
            seconds: 0.0,
            tempo: 120.0,
            sig_num: 4,
            sig_den: 4,
            bar_start: 0.0,
            bar_number: 0,
            cycle: None,
        }
    }
}

impl HostPosition {
    /// The position `frames` frames later at `rate`: while the song plays, the beat and the
    /// seconds move on at the tempo and the bar follows. (A tempo or signature change inside a
    /// block is not followed; the next block has it.)
    pub fn advanced(&self, frames: u32, rate: f32) -> Self {
        if !self.playing || frames == 0 || rate <= 0.0 {
            return *self;
        }
        let secs = f64::from(frames) / f64::from(rate);
        let mut next = *self;
        next.seconds += secs;
        next.beat += secs * self.tempo / 60.0;
        let bar_len = f64::from(self.sig_num) * 4.0 / f64::from(self.sig_den.max(1));
        if bar_len > 0.0 {
            let bars = ((next.beat - self.bar_start) / bar_len).floor();
            if bars >= 1.0 {
                next.bar_start += bars * bar_len;
                next.bar_number += bars as i32;
            }
        }
        next
    }
}

/// An effect plug-in, as the engine sees it. Stereo in, stereo out.
pub trait BlockEffect: Send {
    /// Sets parameter `index` (the plug-in's control inputs, in port order) to `norm`, a
    /// position from 0 to 1 along its range. An index the plug-in does not have is ignored.
    /// Called on the audio thread: it must not allocate or block.
    fn set_param(&mut self, index: usize, norm: f32);

    /// Processes `in_l.len()` frames (the four slices have equal length): [`PLUGIN_BLOCK`], or
    /// less where an automated parameter moves inside a block, which is then played in parts
    /// with the parameter set between them. Called on the audio thread.
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]);

    /// Where the song is at the first frame of the block [`BlockEffect::process`] is about to
    /// get: its tempo, position, time signature, bar, cycle and whether it plays. Called on the
    /// audio thread just before `process`; it must not allocate or block. A plug-in that does
    /// not follow the song ignores it, as the default does.
    fn set_position(&mut self, _pos: &HostPosition) {}

    /// The delay the plug-in itself reports, in samples, on top of [`PLUGIN_BLOCK`].
    fn latency_samples(&self) -> usize {
        0
    }

    /// Clears the plug-in's memory (tails, delay lines).
    fn reset(&mut self);

    /// Whether the effect's settings (the slot's parameter values) drive the plug-in. A plug-in
    /// that keeps its own settings and is moved only by automation says no.
    fn takes_settings(&self) -> bool {
        true
    }

    /// Another handle on the same plug-in, for a chain that is rebuilt while the plug-in plays
    /// (a plug-in that lives in its own process can be shared this way). Called off the audio
    /// thread; only one handle is ever played at a time. `None` (the default) means an
    /// instance cannot be shared: the copy of the slot passes the sound through.
    fn boxed_clone(&self) -> Option<Box<dyn BlockEffect>> {
        None
    }

    /// Offline rendering (see `EngineCore::set_offline`) is not in real time: a plug-in that runs
    /// in another process must answer every block instead of letting a late answer pass dry.
    /// A plug-in that runs on the engine's own thread needs nothing, so the default does nothing.
    fn set_offline(&mut self, _offline: bool) {}
}

/// The shortest part a block is split into where an automated parameter moves.
const PLUGIN_STEP: usize = 32;
/// The most parameter moves waiting inside one block, and parameters whose value is
/// remembered; past them a move applies to the whole block.
const MAX_MOVES: usize = 64;

/// The values parameters take on inside the block being gathered, and the last value of each.
#[derive(Clone, Copy)]
struct Moves {
    /// (frame of the block, parameter, value)
    queue: [(u8, u16, f32); MAX_MOVES],
    queued: usize,
    last: [(u16, f32); MAX_MOVES],
    known: usize,
}

impl Moves {
    const NONE: Self = Self {
        queue: [(0, 0, 0.0); MAX_MOVES],
        queued: 0,
        last: [(0, 0.0); MAX_MOVES],
        known: 0,
    };

    /// Remembers `value` for `param`; false when it already had it.
    fn moved(&mut self, param: u16, value: f32) -> bool {
        match self.last[..self.known].iter_mut().find(|l| l.0 == param) {
            Some(l) => std::mem::replace(&mut l.1, value) != value,
            None => {
                if let Some(l) = self.last.get_mut(self.known) {
                    *l = (param, value);
                    self.known += 1;
                }
                true
            }
        }
    }

    /// Queues a move at frame `at`; false when there is no room.
    fn push(&mut self, at: u8, param: u16, value: f32) -> bool {
        let same = self.queue[..self.queued]
            .iter_mut()
            .find(|m| (m.0, m.1) == (at, param));
        if let Some(m) = same {
            m.2 = value;
            return true;
        }
        let Some(m) = self.queue.get_mut(self.queued) else {
            return false;
        };
        *m = (at, param, value);
        self.queued += 1;
        true
    }
}

/// The audio thread's side of a hosted effect: the plug-in, and the block it is fed with.
pub(crate) struct PluginSlot {
    plugin: Option<Box<dyn BlockEffect>>,
    in_l: [f32; PLUGIN_BLOCK],
    in_r: [f32; PLUGIN_BLOCK],
    out_l: [f32; PLUGIN_BLOCK],
    out_r: [f32; PLUGIN_BLOCK],
    pos: usize,
    /// Where the song was at the first frame of the engine's current buffer, the sample rate,
    /// and the frames played since ([`PluginSlot::set_clock`]).
    clock: HostPosition,
    rate: f32,
    since: u32,
    /// Where the song is at the first frame of the block being gathered.
    block_start: HostPosition,
    moves: Moves,
}

impl PluginSlot {
    /// A slot with no plug-in: it passes the sound through, [`PLUGIN_BLOCK`] samples late, so a
    /// plug-in that could not be loaded does not change the song's timing.
    pub(crate) fn empty() -> Self {
        Self {
            plugin: None,
            in_l: [0.0; PLUGIN_BLOCK],
            in_r: [0.0; PLUGIN_BLOCK],
            out_l: [0.0; PLUGIN_BLOCK],
            out_r: [0.0; PLUGIN_BLOCK],
            pos: 0,
            clock: HostPosition::default(),
            rate: 48_000.0,
            since: 0,
            block_start: HostPosition::default(),
            moves: Moves::NONE,
        }
    }

    /// Tells the slot where the song is at the first frame of the buffer the engine renders
    /// next, and at what rate. Called once a buffer, on the audio thread.
    pub(crate) fn set_clock(&mut self, clock: &HostPosition, rate: f32) {
        self.clock = *clock;
        self.rate = rate;
        self.since = 0;
    }

    pub(crate) fn set_plugin(&mut self, plugin: Box<dyn BlockEffect>) {
        self.plugin = Some(plugin);
        self.moves = Moves::NONE;
        self.clear();
    }

    pub(crate) fn has_plugin(&self) -> bool {
        self.plugin.is_some()
    }

    /// The plug-in's own latency, in samples (not counting the block).
    pub(crate) fn reported_latency(&self) -> usize {
        self.plugin.as_ref().map_or(0, |p| p.latency_samples())
    }

    /// The slot's settings, one per parameter, for a plug-in that is driven by them.
    pub(crate) fn apply_settings(&mut self, settings: &[f32]) {
        if let Some(p) = self.plugin.as_mut().filter(|p| p.takes_settings()) {
            for (i, v) in settings.iter().enumerate() {
                p.set_param(i, v.clamp(0.0, 1.0));
            }
        }
    }

    /// Moves a parameter from the frame being gathered on (to the nearest [`PLUGIN_STEP`]
    /// before it). Allocation free.
    pub(crate) fn set_param(&mut self, index: usize, norm: f32) {
        let Some(p) = self.plugin.as_mut() else {
            return;
        };
        let norm = norm.clamp(0.0, 1.0);
        let at = self.pos - self.pos % PLUGIN_STEP;
        let param = u16::try_from(index).ok();
        let moved = param.is_none_or(|i| self.moves.moved(i, norm));
        if at > 0 {
            // A value it already has needs no split; `at` is below the block's 128 frames.
            if !moved || param.is_some_and(|i| self.moves.push(at as u8, i, norm)) {
                return;
            }
        }
        p.set_param(index, norm);
    }

    /// Plays the gathered block through the plug-in, in parts where parameters move.
    fn run(&mut self) {
        let Some(p) = self.plugin.as_mut() else {
            self.out_l = self.in_l;
            self.out_r = self.in_r;
            return;
        };
        let queue = &self.moves.queue[..self.moves.queued];
        let mut start = 0;
        loop {
            let end = queue
                .iter()
                .map(|m| usize::from(m.0))
                .filter(|&at| at > start)
                .min()
                .unwrap_or(PLUGIN_BLOCK);
            p.set_position(&self.block_start.advanced(start as u32, self.rate));
            p.process(
                &self.in_l[start..end],
                &self.in_r[start..end],
                &mut self.out_l[start..end],
                &mut self.out_r[start..end],
            );
            if end >= PLUGIN_BLOCK {
                break;
            }
            for &(_, index, value) in queue.iter().filter(|m| usize::from(m.0) == end) {
                p.set_param(usize::from(index), value);
            }
            start = end;
        }
        self.moves.queued = 0;
    }

    /// Offline rendering on or off for the plug-in (see [`BlockEffect::set_offline`]).
    pub(crate) fn set_offline(&mut self, offline: bool) {
        if let Some(p) = self.plugin.as_mut() {
            p.set_offline(offline);
        }
    }

    /// One frame in, one frame out ([`PLUGIN_BLOCK`] frames late).
    #[inline]
    pub(crate) fn tick(&mut self, l: f32, r: f32) -> (f32, f32) {
        let out = (self.out_l[self.pos], self.out_r[self.pos]);
        if self.pos == 0 {
            // A new block starts here: this is where the plug-in will be told the song is.
            self.block_start = self.clock.advanced(self.since, self.rate);
        }
        self.since = self.since.saturating_add(1);
        self.in_l[self.pos] = l;
        self.in_r[self.pos] = r;
        self.pos += 1;
        if self.pos == PLUGIN_BLOCK {
            self.pos = 0;
            self.run();
        }
        out
    }

    fn clear(&mut self) {
        self.in_l.fill(0.0);
        self.in_r.fill(0.0);
        self.out_l.fill(0.0);
        self.out_r.fill(0.0);
        self.pos = 0;
        self.moves.queued = 0;
    }

    pub(crate) fn reset(&mut self) {
        self.clear();
        if let Some(p) = self.plugin.as_mut() {
            p.reset();
        }
    }
}

impl Clone for PluginSlot {
    /// A copy shares the plug-in when it can ([`BlockEffect::boxed_clone`]); otherwise it has
    /// none and passes the sound through.
    fn clone(&self) -> Self {
        let mut copy = Self::empty();
        copy.plugin = self.plugin.as_ref().and_then(|p| p.boxed_clone());
        copy
    }
}

impl fmt::Debug for PluginSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginSlot")
            .field("loaded", &self.plugin.is_some())
            .field("pos", &self.pos)
            .finish()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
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
            heard.push(slot.tick(i as f32, -(i as f32)).0);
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
            heard.push(slot.tick(0.0, 0.0).0);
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
                slot.tick(0.1, 0.1);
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
            last = slot.tick(0.25, 0.25);
        }
        assert_eq!(last, (0.5, 0.25));
        // A position outside 0..1 is put into range.
        slot.set_param(0, 7.0);
        for _ in 0..PLUGIN_BLOCK * 2 {
            last = slot.tick(0.25, 0.25);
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
                slot.tick(i as f32 * 0.001, 0.0);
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
            slot.tick(0.0, 0.0);
        }
        // ...the next buffer starts 512 frames later, and says so again.
        let moved = playing(8.0, 120.0).advanced(512, 48_000.0);
        slot.set_clock(&moved, 48_000.0);
        for _ in 0..PLUGIN_BLOCK {
            slot.tick(0.0, 0.0);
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
                    slot.tick(0.1, 0.1);
                }
            }
        });
    }
}
