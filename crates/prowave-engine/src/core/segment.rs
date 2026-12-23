//! The mix a segment of frames at a time.
//!
//! The transport, the sources and the strips without effects are played frame by frame, and
//! the input of every other strip is kept. Each of those strips then runs over the whole
//! segment (see `strip.rs`) and its sends and output are added in strip order, so the sums are
//! those of one frame at a time. The master bus and the output follow.

use super::strip::{StripJob, MAIN, MAX_SEGMENT};
use super::{finite_or_zero, run_chain, EngineCore, MASTER_TRACK};
use crate::routing::{MAX_BUSES, MAX_SENDS};
use std::sync::atomic::Ordering;

/// The shortest segment worth sharing between threads: waking a helper costs more than a few
/// frames of one strip.
const SHARED_FRAMES: usize = 16;
/// Frames times strips the segment's buffers hold: with more than 64 strips the segments get
/// shorter.
const ARENA: usize = 64 * MAX_SEGMENT;

/// What the frames of the segment hold until they are mixed. Made off the audio thread.
pub(super) struct Segment {
    /// Frames collected.
    pub len: usize,
    /// Frames it takes before they are mixed, decided on its first.
    cap: usize,
    /// The longest segment a test allows.
    #[cfg(test)]
    pub limit: usize,
    /// Whether the faders or send knobs may move within it.
    moving: bool,
    /// What goes to the Stereo Out, per frame.
    mix: Box<[(f64, f64)]>,
    /// The test tone and the metronome, per frame (-0.0: silent).
    extra: Box<[[f32; 2]]>,
    /// The beat and whether the transport played, per frame.
    transport: Box<[(f64, bool)]>,
    /// The own sound of each strip with effects or sends: `strip * cap + frame`.
    input: Box<[[f64; 2]]>,
    /// The gains and send levels of each, when they move.
    gains: Box<[[f32; 4]]>,
    levels: Box<[[f32; MAX_SENDS]]>,
    /// What each bus carries: `bus * MAX_SEGMENT + frame`.
    bus: Box<[[f64; 2]]>,
    /// The job the audio thread uses when it mixes alone (`None` only while it does).
    job: Option<Box<StripJob>>,
}

impl Segment {
    pub fn new() -> Self {
        Self {
            len: 0,
            cap: 1,
            #[cfg(test)]
            limit: MAX_SEGMENT,
            moving: false,
            mix: vec![(0.0, 0.0); MAX_SEGMENT].into_boxed_slice(),
            extra: vec![[-0.0; 2]; MAX_SEGMENT].into_boxed_slice(),
            transport: vec![(0.0, false); MAX_SEGMENT].into_boxed_slice(),
            input: vec![[0.0; 2]; ARENA].into_boxed_slice(),
            gains: vec![[0.0; 4]; ARENA].into_boxed_slice(),
            levels: vec![[0.0; MAX_SENDS]; ARENA].into_boxed_slice(),
            bus: vec![[0.0; 2]; MAX_BUSES * MAX_SEGMENT].into_boxed_slice(),
            job: Some(StripJob::new()),
        }
    }

    pub fn full(&self) -> bool {
        self.len >= self.cap
    }
}

/// The output's peaks of one callback, after and before the master fader.
#[derive(Default)]
pub(super) struct Peaks {
    pub out: (f32, f32),
    pub pre: (f32, f32),
}

/// What bus `bus` (from 1) carried at `frame`, or before the segment (`None`) or above the
/// buses in use, what it carried last.
#[inline]
fn carried(
    buses: &[[f64; 2]],
    last: (&[f32], &[f32]),
    top: usize,
    bus: usize,
    frame: Option<usize>,
) -> Option<(f32, f32)> {
    let b = bus - 1;
    match frame {
        Some(i) if b < top => {
            let x = buses[b * MAX_SEGMENT + i];
            Some((x[0] as f32, x[1] as f32))
        }
        _ => Some((*last.0.get(b)?, *last.1.get(b)?)),
    }
}

impl EngineCore {
    /// The strips with effects or sends, in the order they run.
    pub(super) fn strip_count(&self) -> usize {
        self.complex.len() + self.fed.len() + self.aux.len()
    }

    pub(super) fn strip_at(&self, mut k: usize) -> usize {
        for list in [&self.complex, &self.fed] {
            match list.get(k) {
                Some(&t) => return usize::from(t),
                None => k -= list.len(),
            }
        }
        usize::from(self.aux[k])
    }

    /// Whether strip `k` or a later one plays into `bus`.
    fn fed_from(&self, k: usize, bus: usize) -> bool {
        (k..self.strip_count()).any(|j| {
            let r = &self.routes[self.strip_at(j)];
            r.bus_in == 0
                && (usize::from(r.output) == bus
                    || r.sends.iter().any(|s| usize::from(s.bus) == bus))
        })
    }

    /// The frames the next segment may hold. One, when the Atmos room takes the strips frame
    /// by frame, or a side chain listens to a bus that is not complete before its strip runs.
    fn segment_cap(&self) -> usize {
        if self.spatial.active() || self.automation.len() > super::auto_play::MAX_REMEMBERED {
            return 1;
        }
        let strips = self.strip_count();
        for k in 0..strips {
            let Some(chain) = self.chains[self.strip_at(k)].as_ref() else {
                continue;
            };
            let waits = chain
                .fx
                .iter()
                .filter(|f| !f.bypassed())
                .any(|f| f.key_bus().is_some_and(|b| self.fed_from(k, b)));
            if waits {
                return 1;
            }
        }
        (ARENA / strips.max(1)).clamp(1, MAX_SEGMENT)
    }

    /// Takes this frame's sound of every strip into the segment.
    pub(super) fn collect_strips(&mut self) {
        let i = self.segment.len;
        if i == 0 {
            self.segment.cap = self.segment_cap();
            #[cfg(test)]
            {
                self.segment.cap = self.segment.cap.min(self.segment.limit);
            }
            self.segment.moving = self.auto_any || self.mix_ramp_remaining > 0;
        }
        let mut out = (0f64, 0f64);
        for k in 0..self.dirty.len() {
            let t = self.dirty[k] as usize;
            self.touched[t] = false;
            if self.strip_kind[t] != 0 {
                continue;
            }
            let (yl, yr) = (
                self.in_l[t] * self.track_gain_l[t] as f64
                    + self.in_r[t] * self.track_gain_rl[t] as f64,
                self.in_r[t] * self.track_gain_r[t] as f64
                    + self.in_l[t] * self.track_gain_lr[t] as f64,
            );
            self.pre_pk_l[t] = self.pre_pk_l[t].max(self.in_l[t].abs() as f32);
            self.pre_pk_r[t] = self.pre_pk_r[t].max(self.in_r[t].abs() as f32);
            self.in_l[t] = 0.0;
            self.in_r[t] = 0.0;
            self.spatial.emit(t, yl, yr, &mut out);
            self.track_pk_l[t] = self.track_pk_l[t].max(yl.abs() as f32);
            self.track_pk_r[t] = self.track_pk_r[t].max(yr.abs() as f32);
        }
        self.dirty.clear();
        self.segment.mix[i] = out;
        let strips = self.strip_count();
        for k in 0..strips {
            let t = self.strip_at(k);
            let at = k * self.segment.cap + i;
            self.segment.input[at] = [self.in_l[t], self.in_r[t]];
            self.in_l[t] = 0.0;
            self.in_r[t] = 0.0;
            if self.segment.moving {
                self.segment.gains[at] = self.gains_of(t);
                self.segment.levels[at] = self.levels_of(t);
            }
        }
        // What the instrument pads already sent to the buses.
        if strips > 0 {
            for b in 0..self.bus_top {
                self.segment.bus[b * MAX_SEGMENT + i] = [self.bus_l[b], self.bus_r[b]];
            }
            self.bus_l[..self.bus_top].fill(0.0);
            self.bus_r[..self.bus_top].fill(0.0);
        }
    }

    /// Ends the frame `collect_strips` began, with what joins the mix after the strips.
    pub(super) fn close_frame(&mut self, test: f32, click: f32) {
        let i = self.segment.len;
        self.segment.extra[i] = [test, click];
        self.segment.transport[i] = (self.beat, self.playing);
        self.segment.len += 1;
    }

    fn gains_of(&self, t: usize) -> [f32; 4] {
        [
            self.track_gain_l[t],
            self.track_gain_r[t],
            self.track_gain_lr[t],
            self.track_gain_rl[t],
        ]
    }

    fn levels_of(&self, t: usize) -> [f32; MAX_SENDS] {
        std::array::from_fn(|slot| {
            self.auto_send[t][slot].unwrap_or(self.routes[t].sends[slot].level)
        })
    }

    /// Mixes the collected frames into `out`, which holds as many.
    pub(super) fn mix_segment(&mut self, out: &mut [[f32; 2]], peaks: &mut Peaks) {
        self.run_strips();
        self.write_frames(out, peaks);
        self.segment.len = 0;
    }

    /// Runs the strips over the segment and adds what they put out, in strip order.
    fn run_strips(&mut self) {
        let n = self.segment.len;
        let strips = self.strip_count();
        // Taken out while the strips run; moving the boxes allocates nothing.
        let mut pool = self.pool.take();
        match pool.as_deref_mut() {
            Some(pool) if pool.threads() > 1 && strips > 1 && n >= SHARED_FRAMES => {
                self.share_strips(pool, strips);
            }
            _ => {
                if let Some(mut job) = self.segment.job.take() {
                    for k in 0..strips {
                        self.load_strip(&mut job, k);
                        self.run_strip(&mut job);
                        self.add_strip(&mut job);
                    }
                    self.segment.job = Some(job);
                }
            }
        }
        self.pool = pool;
        if strips > 0 && n > 0 {
            for b in 0..self.bus_top {
                let x = self.segment.bus[b * MAX_SEGMENT + n - 1];
                self.key_l[b] = x[0] as f32;
                self.key_r[b] = x[1] as f32;
            }
        }
        for mix in &mut self.segment.mix[..n] {
            self.spatial.finish(mix);
        }
    }

    /// Runs a loaded job on this thread, which has the buses the side chains listen to.
    pub(super) fn run_strip(&self, job: &mut StripJob) {
        let buses = &self.segment.bus;
        let last = (&self.key_l[..], &self.key_r[..]);
        let top = self.bus_top;
        job.run(|b, i| carried(buses, last, top, b, i.checked_sub(1)));
    }

    /// Hands the `k`th strip in order to `job`.
    pub(super) fn load_strip(&mut self, job: &mut StripJob, k: usize) {
        let t = self.strip_at(k);
        let route = self.routes[t];
        let (gains, levels) = (self.gains_of(t), self.levels_of(t));
        let segment = &self.segment;
        let n = segment.len;
        job.index = k;
        job.track = t;
        job.frames = n;
        job.route = route;
        job.audible = self.track_audible[t];
        job.width = self.pan_width[t];
        job.chain = self.chains[t].take();
        job.pdc = self.pdc[t].take();
        job.tap = match &self.fx_tap {
            Some(tap) if usize::from(tap.track) == t => self.fx_tap.take(),
            _ => None,
        };
        let at = k * segment.cap;
        for (i, &[mut l, mut r]) in segment.input[at..at + n].iter().enumerate() {
            // The bus an Aux strip listens to, or the bus an audio track monitors (never
            // both).
            for bus in [route.bus_in, route.input_bus] {
                if bus > 0 {
                    let x = segment.bus[(usize::from(bus) - 1) * MAX_SEGMENT + i];
                    l += x[0];
                    r += x[1];
                }
            }
            job.set_input(i, l, r);
        }
        if segment.moving {
            job.gains[..n].copy_from_slice(&segment.gains[at..at + n]);
            job.levels[..n].copy_from_slice(&segment.levels[at..at + n]);
        } else {
            job.gains[..n].fill(gains);
            job.levels[..n].fill(levels);
        }
    }

    /// Takes its strip back from a job that ran and adds what it put out to the buses and
    /// the mix.
    pub(super) fn add_strip(&mut self, job: &mut StripJob) {
        let segment = &mut self.segment;
        let t = job.track;
        let n = job.frames;
        self.chains[t] = job.chain.take();
        self.pdc[t] = job.pdc.take();
        if let Some(tap) = job.tap.take() {
            self.fx_tap = Some(tap);
        }
        self.pre_pk_l[t] = self.pre_pk_l[t].max(job.pre_peak.0);
        self.pre_pk_r[t] = self.pre_pk_r[t].max(job.pre_peak.1);
        self.track_pk_l[t] = self.track_pk_l[t].max(job.peak.0);
        self.track_pk_r[t] = self.track_pk_r[t].max(job.peak.1);
        let route = job.route;
        let buses = &mut segment.bus;
        let mut add = |bus: u16, lane: &[[f64; 2]]| {
            let at = (usize::from(bus) - 1) * MAX_SEGMENT;
            for (sum, x) in buses[at..at + n].iter_mut().zip(lane) {
                sum[0] += x[0];
                sum[1] += x[1];
            }
        };
        if route.bus_in == 0 {
            for pre in [true, false] {
                for (slot, s) in route.sends.iter().enumerate() {
                    if s.bus > 0 && s.pre == pre {
                        add(s.bus, job.lane(slot));
                    }
                }
            }
        }
        if job.audible {
            if route.output > 0 {
                add(route.output, job.lane(MAIN));
            } else {
                for (mix, y) in segment.mix[..n].iter_mut().zip(job.lane(MAIN)) {
                    self.spatial.emit(t, y[0], y[1], mix);
                }
            }
        }
    }

    /// The master bus and what joins after it, into `out`.
    fn write_frames(&mut self, out: &mut [[f32; 2]], peaks: &mut Peaks) {
        let strips = self.strip_count() > 0;
        for (i, frame) in out.iter_mut().enumerate().take(self.segment.len) {
            let (ml, mr) = self.segment.mix[i];
            let [test, click] = self.segment.extra[i];
            let (beat, playing) = self.segment.transport[i];
            let mut l = 0.0 + ml + f64::from(test) + f64::from(click);
            let mut r = 0.0 + mr + f64::from(test) + f64::from(click);
            // The master effects: the whole mix goes through them, before the master fader.
            if let Some(chain) = self.master_chain.as_mut() {
                let tap = self
                    .fx_tap
                    .as_deref_mut()
                    .filter(|a| a.track == MASTER_TRACK);
                let x = (finite_or_zero(l as f32), finite_or_zero(r as f32));
                let buses = &self.segment.bus;
                let last = (&self.key_l[..], &self.key_r[..]);
                let top = self.bus_top;
                let now = strips.then_some(i);
                let (cl, cr) = run_chain(chain, tap, x, |b| carried(buses, last, top, b, now));
                (l, r) = (f64::from(cl), f64::from(cr));
            }
            (l, r) = self.live_remix(l, r, beat);
            (l, r) = self.preview_mix(l, r, playing.then_some(beat));
            peaks.pre.0 = peaks.pre.0.max(finite_or_zero(l as f32).abs());
            peaks.pre.1 = peaks.pre.1.max(finite_or_zero(r as f32).abs());
            let master = self.master.next() as f64;
            // `clamp` lets NaN through, so a non-finite sum becomes silence first.
            let l = finite_or_zero((l * master) as f32).clamp(-self.ceiling, self.ceiling);
            let r = finite_or_zero((r * master) as f32).clamp(-self.ceiling, self.ceiling);
            peaks.out.0 = peaks.out.0.max(l.abs());
            peaks.out.1 = peaks.out.1.max(r.abs());
            *frame = [l, r];
            // A bounce gets exactly what is heard: the mix after the master effects and fader.
            if let Some(capture) = self.capture.as_mut() {
                if capture.frames.push([l, r]).is_err() {
                    capture.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            if let Some(tap) = self.tide_tap.as_mut() {
                if tap.frames.push([l, r]).is_err() {
                    tap.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    /// The strips' signals of one frame, as a segment of its own.
    #[cfg(test)]
    pub(super) fn mix_strips(&mut self) -> (f64, f64) {
        assert_eq!(self.segment.len, 0);
        self.collect_strips();
        self.close_frame(-0.0, -0.0);
        self.run_strips();
        self.segment.len = 0;
        self.segment.mix[0]
    }
}
