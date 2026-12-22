//! A PipeWire stream of 32-bit float, playing to the default output or recording from the
//! default input, as the session manager connects it. The stream has a loop thread of its own,
//! and its process callback runs on PipeWire's real-time data thread. When the server stops,
//! the stream's `lost` flag is set.

use super::pipewire_api::{self as ffi, api, Api};
use super::pipewire_pod::f32_format;
use super::{Duplex, MAX_FRAMES};
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The rate asked for; PipeWire converts when its graph runs at another.
pub(crate) const RATE: u32 = 48_000;
/// Frames per cycle asked for when the user chose none.
pub(crate) const DEFAULT_BUFFER: u32 = 256;
/// How long the server may take to start the stream.
const START: Duration = Duration::from_secs(2);

/// Which way the sound goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Stereo to the default output.
    Playback,
    /// This many channels from the default input, the device's channel `n` as channel `n`.
    Capture { channels: u32 },
}

impl Direction {
    fn channels(self) -> u32 {
        match self {
            Self::Playback => 2,
            Self::Capture { channels } => channels.max(1),
        }
    }
}

/// What the callbacks own. Its address is handed to PipeWire.
struct State {
    api: &'static Api,
    stream: *mut ffi::Stream,
    work: Box<dyn Duplex>,
    direction: Direction,
    /// The stream's state, as last told (`pw_stream_state`).
    status: AtomicI32,
    lost: Arc<AtomicBool>,
}

static EVENTS: ffi::Events = ffi::Events {
    version: ffi::EVENTS_VERSION,
    destroy: std::ptr::null(),
    state_changed: Some(state_changed),
    control_info: std::ptr::null(),
    io_changed: std::ptr::null(),
    param_changed: std::ptr::null(),
    add_buffer: std::ptr::null(),
    remove_buffer: std::ptr::null(),
    process: Some(process),
    drained: std::ptr::null(),
    command: std::ptr::null(),
    trigger_done: std::ptr::null(),
};

/// A running stream. Dropping it stops the sound.
pub(crate) struct Stream {
    api: &'static Api,
    thread: *mut ffi::ThreadLoop,
    context: *mut c_void,
    core: *mut c_void,
    /// Listens to the stream until the stream is destroyed; its address is PipeWire's.
    hook: *mut ffi::Hook,
    state: *mut State,
}

// SAFETY: PipeWire's objects are used under the thread loop's lock or after the loop stopped,
// which any thread may do.
unsafe impl Send for Stream {}

/// Whether there is a libpipewire and a server answers it.
pub(crate) fn available() -> bool {
    struct Silence;
    impl Duplex for Silence {
        fn block(&mut self, _: Option<&[f32]>, output: &mut [f32]) {
            output.fill(0.0);
        }
    }
    // Connecting is enough: the stream is not run, so nothing is linked or waited for.
    Stream::create(Box::new(Silence), None, Direction::Playback, Arc::default()).is_ok()
}

impl Stream {
    /// Starts calling `work` with cycles of about `buffer` frames at [`RATE`]. `lost` is set
    /// if the server goes away afterwards.
    pub(crate) fn start(
        work: Box<dyn Duplex>,
        buffer: Option<u32>,
        direction: Direction,
        lost: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let stream = Self::create(work, buffer, direction, lost)?;
        // SAFETY: the loop was made by `create` and is started once.
        if unsafe { (stream.api.loop_start)(stream.thread) } != 0 {
            return Err("PipeWire's thread loop did not start".into());
        }
        stream.wait_until_streaming()?;
        Ok(stream)
    }

    /// A stream connected to the server, with its loop not running yet.
    fn create(
        work: Box<dyn Duplex>,
        buffer: Option<u32>,
        direction: Direction,
        lost: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let api = api().ok_or("there is no PipeWire library")?;
        let buffer = buffer.unwrap_or(DEFAULT_BUFFER);
        let latency = CString::new(format!("{buffer}/{RATE}")).map_err(|e| e.to_string())?;
        // SAFETY: a NUL-terminated name and no properties.
        let thread = unsafe { (api.loop_new)(c"prowave-pipewire".as_ptr(), std::ptr::null()) };
        if thread.is_null() {
            return Err("PipeWire made no thread loop".into());
        }
        let state = Box::into_raw(Box::new(State {
            api,
            stream: std::ptr::null_mut(),
            work,
            direction,
            status: AtomicI32::new(0),
            lost,
        }));
        // From here `Self`'s drop stops the loop and frees everything.
        let mut stream = Self {
            api,
            thread,
            context: std::ptr::null_mut(),
            core: std::ptr::null_mut(),
            hook: Box::into_raw(Box::new(ffi::Hook::new())),
            state,
        };
        // SAFETY: the loop is not running yet, so nothing else touches it.
        unsafe {
            stream.connect_server()?;
            stream.connect(&latency, direction)?;
        }
        Ok(stream)
    }

    /// Joins the server with the configuration that gives the data thread real-time priority
    /// (`client-rt.conf`, where there is one; newer PipeWire does so in `client.conf`).
    ///
    /// # Safety
    /// The thread loop is not running.
    unsafe fn connect_server(&mut self) -> Result<(), String> {
        let api = self.api;
        let pw_loop = (api.loop_get)(self.thread);
        let properties = (api.properties_new)(
            c"config.name".as_ptr(),
            c"client-rt.conf".as_ptr(),
            std::ptr::null::<c_char>(),
        );
        // The context takes the properties over.
        self.context = (api.context_new)(pw_loop, properties, 0);
        if self.context.is_null() {
            self.context = (api.context_new)(pw_loop, std::ptr::null_mut(), 0);
        }
        if self.context.is_null() {
            return Err("PipeWire made no context".into());
        }
        self.core = (api.context_connect)(self.context, std::ptr::null_mut(), 0);
        if self.core.is_null() {
            return Err("PipeWire does not answer (is the server running?)".into());
        }
        Ok(())
    }

    /// # Safety
    /// The thread loop is not running and the server is joined.
    unsafe fn connect(&self, latency: &CString, direction: Direction) -> Result<(), String> {
        let api = self.api;
        let (category, node, port_direction) = match direction {
            Direction::Playback => (c"Playback", c"prowave", ffi::DIRECTION_OUTPUT),
            Direction::Capture { .. } => (c"Capture", c"prowave-input", ffi::DIRECTION_INPUT),
        };
        // The pairs end with a null pointer, as `pw_properties_new` reads them.
        let properties = (api.properties_new)(
            c"media.type".as_ptr(),
            c"Audio".as_ptr(),
            c"media.category".as_ptr(),
            category.as_ptr(),
            c"media.role".as_ptr(),
            c"Production".as_ptr(),
            c"node.name".as_ptr(),
            node.as_ptr(),
            c"node.latency".as_ptr(),
            latency.as_ptr(),
            std::ptr::null::<c_char>(),
        );
        // The stream takes the properties over.
        let stream = (api.stream_new)(self.core, c"Pro Wave".as_ptr(), properties);
        if stream.is_null() {
            return Err("PipeWire made no stream".into());
        }
        (*self.state).stream = stream;
        (api.stream_add_listener)(stream, self.hook, &EVENTS, self.state.cast());
        let format = f32_format(RATE, direction.channels());
        let params = [format.as_ptr()];
        let flags = ffi::AUTOCONNECT | ffi::MAP_BUFFERS | ffi::RT_PROCESS;
        // PipeWire copies the format before the call returns.
        let status =
            (api.stream_connect)(stream, port_direction, ffi::ANY, flags, params.as_ptr(), 1);
        if status < 0 {
            return Err(format!("PipeWire refused the stream ({status})"));
        }
        Ok(())
    }

    fn status(&self) -> c_int {
        // SAFETY: the state lives as long as `self`; `status` is atomic.
        unsafe { (*std::ptr::addr_of!((*self.state).status)).load(Ordering::Acquire) }
    }

    fn wait_until_streaming(&self) -> Result<(), String> {
        let until = Instant::now() + START;
        while Instant::now() < until {
            match self.status() {
                ffi::STATE_STREAMING => return Ok(()),
                ffi::STATE_ERROR => return Err(self.error()),
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        Err("PipeWire did not start the stream: is there a device and a session manager?".into())
    }

    fn error(&self) -> String {
        let mut error: *const c_char = std::ptr::null();
        // SAFETY: asked under the loop's lock; the text is copied before unlocking.
        unsafe {
            (self.api.loop_lock)(self.thread);
            (self.api.stream_state)((*self.state).stream, &mut error);
            let text = if error.is_null() {
                "PipeWire reported a stream error".to_string()
            } else {
                std::ffi::CStr::from_ptr(error)
                    .to_string_lossy()
                    .into_owned()
            };
            (self.api.loop_unlock)(self.thread);
            text
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: `loop_stop` joins the loop thread and `stream_destroy` removes the stream
        // from the data thread before the state is freed.
        unsafe {
            (self.api.loop_stop)(self.thread);
            let stream = (*self.state).stream;
            if !stream.is_null() {
                (self.api.stream_destroy)(stream);
            }
            if !self.core.is_null() {
                (self.api.core_disconnect)(self.core);
            }
            if !self.context.is_null() {
                (self.api.context_destroy)(self.context);
            }
            (self.api.loop_destroy)(self.thread);
            drop(Box::from_raw(self.hook));
            drop(Box::from_raw(self.state));
        }
    }
}

unsafe extern "C" fn state_changed(
    state: *mut c_void,
    old: c_int,
    new: c_int,
    _error: *const c_char,
) {
    let state = state.cast::<State>();
    // SAFETY: `state` is the `State` of a live stream; only the atomics are borrowed.
    let (status, lost) = unsafe {
        (
            &*std::ptr::addr_of!((*state).status),
            &*std::ptr::addr_of!((*state).lost),
        )
    };
    status.store(new, Ordering::Release);
    // A stream that was connected and is not any more: the server went away.
    if new == ffi::STATE_ERROR || (new == ffi::STATE_UNCONNECTED && old >= ffi::STATE_PAUSED) {
        lost.store(true, Ordering::Release);
    }
}

/// The delay between the stream and the device, at least the cycle of `frames` it works on
/// (the first sample of a block is that much older, or younger, than the block).
///
/// # Safety
/// `stream` is live; the call is made from its process callback.
unsafe fn latency_us(api: &Api, stream: *mut ffi::Stream, frames: usize) -> u32 {
    let period = frames as u64 * 1_000_000 / u64::from(RATE);
    let mut delay = 0;
    if let Some(stream_time) = api.stream_time {
        let mut time = ffi::Time::default();
        let size = std::mem::size_of::<ffi::Time>();
        // PipeWire writes at most `size` bytes.
        if stream_time(stream, &mut time, size) == 0 && time.delay > 0 && time.rate.denom > 0 {
            delay = (time.delay as u64).saturating_mul(u64::from(time.rate.num) * 1_000_000)
                / u64::from(time.rate.denom);
        }
    }
    delay.max(period).min(u64::from(u32::MAX)) as u32
}

unsafe extern "C" fn process(state: *mut c_void) {
    let state = state.cast::<State>();
    // SAFETY: `state` is the `State` of a live stream. Its fields are borrowed one by one, as
    // another thread may be storing `status`; this callback alone uses `work`.
    let (api, stream, work, direction) = unsafe {
        (
            (*state).api,
            (*state).stream,
            &mut *std::ptr::addr_of_mut!((*state).work),
            (*state).direction,
        )
    };
    // SAFETY: the stream is live; a buffer is given back below.
    let buffer = unsafe { (api.stream_dequeue)(stream) };
    if buffer.is_null() {
        return;
    }
    let channels = direction.channels() as usize;
    let stride = channels * std::mem::size_of::<f32>();
    // SAFETY: PipeWire hands a buffer of at least one data block; with `MAP_BUFFERS` its
    // memory is mapped, `max_size` bytes long, and ours until it is queued.
    unsafe {
        let spa = (*buffer).buffer;
        if !spa.is_null() && (*spa).datas_count > 0 {
            let data = &mut *(*spa).datas;
            let max = data.max_size as usize;
            if !data.data.is_null() && !data.chunk.is_null() && max >= stride {
                match direction {
                    Direction::Playback => {
                        let room = max / stride;
                        let asked = usize::try_from((*buffer).requested).unwrap_or(0);
                        let frames = if asked == 0 { room } else { asked.min(room) };
                        work.set_latency(latency_us(api, stream, frames));
                        let samples = std::slice::from_raw_parts_mut(
                            data.data.cast::<f32>(),
                            frames * channels,
                        );
                        for part in samples.chunks_mut(MAX_FRAMES * channels) {
                            work.block(None, part);
                        }
                        (*data.chunk).offset = 0;
                        (*data.chunk).stride = stride as i32;
                        (*data.chunk).size = (frames * stride) as u32;
                    }
                    Direction::Capture { .. } => {
                        // The chunk says which part of the buffer holds sound.
                        let offset = (*data.chunk).offset as usize % max;
                        let bytes = ((*data.chunk).size as usize).min(max - offset);
                        let frames = bytes / stride;
                        let start = data.data.cast::<u8>().add(offset).cast::<f32>();
                        if frames > 0 && start.is_aligned() {
                            work.set_latency(latency_us(api, stream, frames));
                            let samples = std::slice::from_raw_parts(start, frames * channels);
                            for part in samples.chunks(MAX_FRAMES * channels) {
                                work.block(Some(part), &mut []);
                            }
                        }
                    }
                }
            }
        }
        (api.stream_queue)(stream, buffer);
    }
}
