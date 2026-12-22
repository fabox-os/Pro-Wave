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

    /// Whether the plug-in takes a move at a frame of its block
    /// ([`BlockEffect::set_param_at`]). One that does not (the default) has its block played
    /// in parts, with the parameter set between them.
    fn sample_accurate(&self) -> bool {
        false
    }

    /// Parameter `index` goes to `norm` at frame `offset` of the block `process` gets next.
    /// Only a [sample-accurate](BlockEffect::sample_accurate) plug-in is asked. Called on the
    /// audio thread.
    fn set_param_at(&mut self, _offset: u32, index: usize, norm: f32) {
        self.set_param(index, norm);
    }

    /// Processes `in_l.len()` frames (the four slices have equal length): [`PLUGIN_BLOCK`], or
    /// less where an automated parameter moves inside a block, which is then played in parts
    /// with the parameter set between them. Called on the audio thread.
    fn process(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]);

    /// Whether the plug-in has a side-chain input.
    fn has_side_chain(&self) -> bool {
        false
    }

    /// The side chain's signal, as long as the block [`BlockEffect::process`] is about to
    /// get. Only a plug-in that [has the input](BlockEffect::has_side_chain) is asked, and only
    /// when a bus feeds it; one that is not given it hears silence there. Called on the audio
    /// thread.
    fn set_side_chain(&mut self, _left: &[f32], _right: &[f32]) {}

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
pub(crate) struct Moves {
    /// (frame of the block, parameter, value)
    queue: [(u8, u16, f32); MAX_MOVES],
    queued: usize,
    last: [(u16, f32); MAX_MOVES],
    known: usize,
}

impl Moves {
    pub(crate) const NONE: Self = Self {
        queue: [(0, 0, 0.0); MAX_MOVES],
        queued: 0,
        last: [(0, 0.0); MAX_MOVES],
        known: 0,
    };

    /// Whether automation has to tell the plug-in that `param` goes to `value` at frame `at`
    /// of its block: when that is new, and once at the start of a block either way (the
    /// plug-in's own window may have moved it).
    pub(crate) fn tell(&mut self, at: usize, param: u16, value: f32) -> bool {
        self.moved(param, value) || at < PLUGIN_STEP
    }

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
    /// The side chain gathered beside the input, for a plug-in that has one.
    side: Option<Box<SideBlock>>,
}

/// The side chain's block being gathered.
#[derive(Clone, Copy)]
struct SideBlock {
    left: [f32; PLUGIN_BLOCK],
    right: [f32; PLUGIN_BLOCK],
    /// A bus fed some frame of this block.
    fed: bool,
}

impl SideBlock {
    const SILENT: Self = Self {
        left: [0.0; PLUGIN_BLOCK],
        right: [0.0; PLUGIN_BLOCK],
        fed: false,
    };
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
            side: None,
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
        self.side = plugin.has_side_chain().then(|| Box::new(SideBlock::SILENT));
        self.plugin = Some(plugin);
        self.moves = Moves::NONE;
        self.clear();
    }

    pub(crate) fn has_plugin(&self) -> bool {
        self.plugin.is_some()
    }

    pub(crate) fn has_side_chain(&self) -> bool {
        self.side.is_some()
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

    /// Moves a parameter from the frame being gathered on: at that frame for a plug-in that
    /// takes moves so, else from the [`PLUGIN_STEP`] before it. Allocation free.
    pub(crate) fn set_param(&mut self, index: usize, norm: f32) {
        let Some(p) = self.plugin.as_mut() else {
            return;
        };
        let norm = norm.clamp(0.0, 1.0);
        let param = u16::try_from(index).ok();
        if p.sample_accurate() {
            if param.is_none_or(|i| self.moves.tell(self.pos, i, norm)) {
                p.set_param_at(self.pos as u32, index, norm);
            }
            return;
        }
        let at = self.pos - self.pos % PLUGIN_STEP;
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
            if let Some(side) = self.side.as_ref().filter(|s| s.fed) {
                p.set_side_chain(&side.left[start..end], &side.right[start..end]);
            }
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
        if let Some(side) = self.side.as_mut() {
            side.fed = false;
        }
    }

    /// Offline rendering on or off for the plug-in (see [`BlockEffect::set_offline`]).
    pub(crate) fn set_offline(&mut self, offline: bool) {
        if let Some(p) = self.plugin.as_mut() {
            p.set_offline(offline);
        }
    }

    /// One frame in, one frame out ([`PLUGIN_BLOCK`] frames late), with the side chain's
    /// frame when a bus feeds it.
    #[inline]
    pub(crate) fn tick(&mut self, l: f32, r: f32, key: Option<(f32, f32)>) -> (f32, f32) {
        if let Some(side) = self.side.as_mut() {
            let (left, right) = key.unwrap_or_default();
            side.left[self.pos] = left;
            side.right[self.pos] = right;
            side.fed |= key.is_some();
        }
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
        if let Some(side) = self.side.as_mut() {
            **side = SideBlock::SILENT;
        }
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
        copy.side = copy.plugin.as_ref().and_then(|_| self.side.clone());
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
#[path = "plugin_tests.rs"]
mod tests;
