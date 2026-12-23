//! The processing threads (Logic: Settings > Audio > Processing Threads): the strips of a
//! segment shared between the audio thread and helpers.
//!
//! The strips whose buses are complete are left in slots that any thread takes from, so a
//! thread that is late costs only the strip it holds, and no side takes a lock. Each thread
//! starts looking at its own place, so a strip tends to stay on the same core. The audio
//! thread adds the results in strip order, so the mix is the same with any number of threads.
//! Making and dropping a pool starts and joins its threads: never on the audio thread.

use super::slot::Slot;
use super::strip::StripJob;
use super::{flush_denormals, EngineCore, Garbage, MAX_TRACKS};
use crate::routing::MAX_BUSES;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// The most processing threads, the audio thread among them.
pub const MAX_THREADS: usize = 32;

/// The processing threads this machine can run at once, the number Automatic stands for.
/// 1 in a browser. Reads the operating system: not for the audio thread.
pub fn available_threads() -> usize {
    if cfg!(target_arch = "wasm32") {
        return 1;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_THREADS))
}

/// Job buffers of a pool, and so the most strips one wave holds.
const WAVE: usize = 64;
/// Turns a helper looks for work before it sleeps: long while bouncing, so that it is awake
/// for the next segment; short while playing, where the next callback is milliseconds away
/// and a spinning real-time thread would hold its core for nothing.
const BOUNCE_SPINS: u32 = 40_000;
const LIVE_SPINS: u32 = 2_000;
/// Turns the audio thread waits for a helper before it gives the processor up.
const MIXER_SPINS: u32 = 16_000;

/// What the audio thread and the helpers both see.
struct Shared {
    /// The strips of the wave that wait to be run, and those that ran, each at its place.
    waiting: [Slot<StripJob>; WAVE],
    ran: [Slot<StripJob>; WAVE],
    /// Places of the wave.
    len: AtomicUsize,
    /// Counts the waves handed out, so that a helper knows there is something new.
    wave: AtomicU32,
    stop: AtomicBool,
}

impl Shared {
    /// Takes a waiting strip, looking from place `from` round the wave.
    fn take(&self, from: usize) -> Option<(usize, Box<StripJob>)> {
        let len = self.len.load(Ordering::Relaxed).min(WAVE);
        (0..len)
            .map(|i| (from + i) % len)
            .find_map(|at| Some((at, self.waiting[at].take()?)))
    }
}

/// The helpers and their job buffers. See the module text.
pub struct Pool {
    shared: Arc<Shared>,
    helpers: Vec<JoinHandle<()>>,
    #[allow(clippy::vec_box)] // The boxes move through the slots.
    free: Vec<Box<StripJob>>,
    /// The strips of the wave that ran, in their order.
    done: Vec<Option<Box<StripJob>>>,
    /// Strips of the wave only the audio thread may run.
    #[allow(clippy::vec_box)] // The boxes move through the slots.
    mine: Vec<Box<StripJob>>,
    /// How many strips have to be added before strip `k` may start.
    after: Box<[u32]>,
    /// Strips only the audio thread may run.
    pinned: Box<[bool]>,
    /// Jobs left for the helpers so far.
    #[cfg(test)]
    pub(super) sent: usize,
}

impl std::fmt::Debug for Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pool")
            .field("threads", &self.threads())
            .finish()
    }
}

/// Runs waiting strips until the pool is dropped. A live helper (`realtime` has the callback
/// size in frames and the sample rate) asks the system to schedule it as an audio thread, and
/// takes no strip if the system refuses: the audio thread waits for the strips helpers hold,
/// and must not wait for a thread of normal priority.
fn run_helper(shared: &Shared, place: (usize, usize), realtime: Option<(u32, u32)>) {
    flush_denormals();
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    let _priority = match realtime.map(|(frames, rate)| {
        audio_thread_priority::promote_current_thread_to_real_time(frames, rate)
    }) {
        Some(Err(_)) => return,
        promoted => promoted,
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    if realtime.is_some() {
        return;
    }
    let (me, threads) = place;
    let stopped = || shared.stop.load(Ordering::Acquire);
    let spins = if realtime.is_some() {
        LIVE_SPINS
    } else {
        BOUNCE_SPINS
    };
    while !stopped() {
        let wave = shared.wave.load(Ordering::Acquire);
        let from = me * shared.len.load(Ordering::Relaxed) / threads;
        while let Some((at, mut job)) = shared.take(from) {
            // Strips with a side chain stay on the audio thread, which has the buses.
            assert_no_alloc::assert_no_alloc(|| job.run(|_, _| None));
            // The place was emptied before the strip was left to be run.
            let _ = shared.ran[at].put(job);
        }
        let news = || shared.wave.load(Ordering::Acquire) != wave || stopped();
        let mut turns = 0;
        while !news() && turns < spins {
            std::hint::spin_loop();
            turns += 1;
        }
        // A wave handed out since the look above has unparked this thread already, so `park`
        // returns at once.
        if !news() {
            std::thread::park();
        }
    }
}

impl Pool {
    /// A pool for `threads` processing threads, the audio thread being one of them: 1 (or a
    /// browser, which has no threads) starts none. `realtime` is the callback size in frames
    /// and the sample rate of a live engine. Allocates and starts threads.
    pub fn new(threads: usize, realtime: Option<(u32, u32)>) -> Box<Self> {
        let wanted = if cfg!(target_arch = "wasm32") {
            0
        } else {
            threads.clamp(1, MAX_THREADS) - 1
        };
        let shared = Arc::new(Shared {
            waiting: std::array::from_fn(|_| Slot::new()),
            ran: std::array::from_fn(|_| Slot::new()),
            len: AtomicUsize::new(0),
            wave: AtomicU32::new(0),
            stop: AtomicBool::new(false),
        });
        // A system out of threads mixes with those it gave.
        let helpers: Vec<_> = (1..=wanted)
            .map_while(|me| {
                let shared = shared.clone();
                std::thread::Builder::new()
                    .name(format!("prowave-mix-{me}"))
                    .spawn(move || run_helper(&shared, (me, wanted + 1), realtime))
                    .ok()
            })
            .collect();
        let buffers = if wanted == 0 { 0 } else { WAVE };
        let strips = if wanted == 0 { 0 } else { MAX_TRACKS };
        Box::new(Self {
            shared,
            helpers,
            free: (0..buffers).map(|_| StripJob::new()).collect(),
            done: (0..buffers).map(|_| None).collect(),
            mine: Vec::with_capacity(buffers),
            after: vec![0; strips].into_boxed_slice(),
            pinned: vec![false; strips].into_boxed_slice(),
            #[cfg(test)]
            sent: 0,
        })
    }

    /// The processing threads, the audio thread among them.
    pub fn threads(&self) -> usize {
        self.helpers.len() + 1
    }

    /// Leaves the job at place `at` of the wave for any thread.
    fn post(&mut self, at: usize, job: Box<StripJob>) {
        match self.shared.waiting[at].put(job) {
            None => {
                #[cfg(test)]
                {
                    self.sent += 1;
                }
            }
            // Cannot happen: the wave before was taken in full.
            Some(job) => self.mine.push(job),
        }
    }

    /// Tells the helpers that a wave of `len` places, `posted` of them for any thread, is out.
    fn announce(&self, len: usize, posted: usize) {
        self.shared.len.store(len, Ordering::Relaxed);
        if posted == 0 {
            return;
        }
        self.shared.wave.fetch_add(1, Ordering::Release);
        // The audio thread takes one itself.
        for helper in self.helpers.iter().take(posted - 1) {
            helper.thread().unpark();
        }
    }

    /// Puts a job that ran back in its place in the wave, which starts at strip `first`.
    fn place(&mut self, job: Box<StripJob>, first: usize) {
        let at = job.index - first;
        self.done[at] = Some(job);
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        for thread in self.helpers.drain(..) {
            thread.thread().unpark();
            // A helper that panicked has nothing left to wait for.
            let _ = thread.join();
        }
    }
}

impl EngineCore {
    /// Mixes with `pool` from now on; the one before goes back to be dropped.
    pub(super) fn set_pool(&mut self, pool: Box<Pool>) {
        if let Some(old) = self.pool.replace(pool) {
            let _ = self.trash.push(Garbage::Pool(old));
        }
    }

    /// Works out for each strip which strips it waits for, and whether only the audio thread
    /// may run it: it listens to a side chain, is tapped, or hosts a plug-in.
    fn plan(&self, pool: &mut Pool, strips: usize) {
        // For each bus, the number of strips up to its last writer so far.
        let mut written = [0u32; MAX_BUSES + 1];
        for k in 0..strips {
            let t = self.strip_at(k);
            let route = &self.routes[t];
            let mut after = 0;
            let mut wait_for = |bus: usize| after = after.max(written.get(bus).map_or(0, |&w| w));
            wait_for(usize::from(route.bus_in));
            wait_for(usize::from(route.input_bus));
            let mut pinned = self
                .fx_tap
                .as_ref()
                .is_some_and(|a| usize::from(a.track) == t);
            for f in self.chains[t].iter().flat_map(|c| &c.fx) {
                pinned |= f.has_plugin();
                if let Some(bus) = f.key_bus().filter(|_| !f.bypassed()) {
                    pinned = true;
                    wait_for(bus);
                }
            }
            pool.after[k] = after;
            pool.pinned[k] = pinned;
            // Bus 0 is no bus: nothing waits for it.
            if route.bus_in == 0 {
                let done = k as u32 + 1;
                for bus in route.sends.iter().map(|s| s.bus).chain([route.output]) {
                    if bus > 0 {
                        written[usize::from(bus)] = done;
                    }
                }
            }
        }
    }

    /// [`Self::run_strips`] with the helpers of `pool`, a wave at a time: the strips whose
    /// buses are complete are shared out, run, and added in order. Allocation and lock free.
    pub(super) fn share_strips(&mut self, pool: &mut Pool, strips: usize) {
        self.plan(pool, strips);
        let mut added = 0;
        while added < strips {
            let mut end = added;
            while end < strips && pool.after[end] as usize <= added && end - added < WAVE {
                end += 1;
            }
            // `after[k]` is at most `k`, so the wave holds a strip at least.
            let count = end - added;
            let mut posted = 0;
            for (at, k) in (added..end).enumerate() {
                let Some(mut job) = pool.free.pop() else {
                    break;
                };
                self.load_strip(&mut job, k);
                // A strip alone is not worth handing over.
                if pool.pinned[k] || count == 1 {
                    pool.mine.push(job);
                } else {
                    pool.post(at, job);
                    posted += 1;
                }
            }
            pool.announce(count, posted);
            let mut back = 0;
            while let Some(mut job) = pool.mine.pop() {
                self.run_strip(&mut job);
                pool.place(job, added);
                back += 1;
            }
            // Then whatever no helper has taken yet.
            while let Some((_, mut job)) = pool.shared.take(0) {
                self.run_strip(&mut job);
                pool.place(job, added);
                back += 1;
            }
            let mut idle = 0u32;
            while back < count {
                for at in 0..count {
                    if let Some(job) = pool.shared.ran[at].take() {
                        pool.place(job, added);
                        back += 1;
                        idle = 0;
                    }
                }
                if idle < MIXER_SPINS {
                    idle += 1;
                    std::hint::spin_loop();
                } else {
                    // The helper waited for may need this processor.
                    std::thread::yield_now();
                }
            }
            for at in 0..count {
                if let Some(mut job) = pool.done[at].take() {
                    self.add_strip(&mut job);
                    pool.free.push(job);
                }
            }
            added = end;
        }
    }
}
