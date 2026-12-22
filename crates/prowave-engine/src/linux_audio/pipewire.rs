//! A PipeWire playback stream: stereo float, connected to the default output by the session
//! manager. The stream has a loop thread of its own, and its process callback runs on
//! PipeWire's real-time data thread.

use super::pipewire_api::{self as ffi, api, Api};
use super::pipewire_pod::stereo_f32;
use super::{Duplex, MAX_FRAMES};
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

/// The rate asked for; PipeWire converts when its graph runs at another.
pub(crate) const RATE: u32 = 48_000;
/// Frames per cycle asked for when the user chose none.
pub(crate) const DEFAULT_BUFFER: u32 = 256;
/// How long the server may take to start the stream.
const START: Duration = Duration::from_secs(2);
const CHANNELS: usize = 2;

/// What the callbacks own. Its address is handed to PipeWire.
struct State {
    api: &'static Api,
    stream: *mut ffi::Stream,
    work: Box<dyn Duplex>,
    /// The stream's state, as last told (`pw_stream_state`).
    status: AtomicI32,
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
    Stream::create(Box::new(Silence), None).is_ok()
}

impl Stream {
    /// Starts calling `work` with cycles of about `buffer` frames at [`RATE`].
    pub(crate) fn start(work: Box<dyn Duplex>, buffer: Option<u32>) -> Result<Self, String> {
        let stream = Self::create(work, buffer)?;
        // SAFETY: the loop was made by `create` and is started once.
        if unsafe { (stream.api.loop_start)(stream.thread) } != 0 {
            return Err("PipeWire's thread loop did not start".into());
        }
        stream.wait_until_streaming()?;
        Ok(stream)
    }

    /// A stream connected to the server, with its loop not running yet.
    fn create(work: Box<dyn Duplex>, buffer: Option<u32>) -> Result<Self, String> {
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
            status: AtomicI32::new(0),
        }));
        // From here `Self`'s drop stops the loop and frees everything.
        let stream = Self { api, thread, state };
        // SAFETY: the loop is not running yet, so nothing else touches it.
        unsafe { stream.connect(&latency)? };
        Ok(stream)
    }

    /// # Safety
    /// The thread loop is not running.
    unsafe fn connect(&self, latency: &CString) -> Result<(), String> {
        let api = self.api;
        // The pairs end with a null pointer, as `pw_properties_new` reads them.
        let properties = (api.properties_new)(
            c"media.type".as_ptr(),
            c"Audio".as_ptr(),
            c"media.category".as_ptr(),
            c"Playback".as_ptr(),
            c"media.role".as_ptr(),
            c"Production".as_ptr(),
            c"node.name".as_ptr(),
            c"prowave".as_ptr(),
            c"node.latency".as_ptr(),
            latency.as_ptr(),
            std::ptr::null::<c_char>(),
        );
        // The stream takes the properties over.
        let stream = (api.stream_new)(
            (api.loop_get)(self.thread),
            c"Pro Wave".as_ptr(),
            properties,
            &EVENTS,
            self.state.cast(),
        );
        if stream.is_null() {
            return Err("PipeWire made no stream (is the server running?)".into());
        }
        (*self.state).stream = stream;
        let format = stereo_f32(RATE);
        let params = [format.as_ptr()];
        let flags = ffi::AUTOCONNECT | ffi::MAP_BUFFERS | ffi::RT_PROCESS;
        // PipeWire copies the format before the call returns.
        let status = (api.stream_connect)(
            stream,
            ffi::DIRECTION_OUTPUT,
            ffi::ANY,
            flags,
            params.as_ptr(),
            1,
        );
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
        Err("PipeWire did not start the stream: is there an output and a session manager?".into())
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
            (self.api.loop_destroy)(self.thread);
            drop(Box::from_raw(self.state));
        }
    }
}

unsafe extern "C" fn state_changed(
    state: *mut c_void,
    _old: c_int,
    new: c_int,
    _error: *const c_char,
) {
    // SAFETY: `state` is the `State` of a live stream; only the atomic is borrowed.
    let status = unsafe { &*std::ptr::addr_of!((*state.cast::<State>()).status) };
    status.store(new, Ordering::Release);
}

unsafe extern "C" fn process(state: *mut c_void) {
    let state = state.cast::<State>();
    // SAFETY: `state` is the `State` of a live stream. Its fields are borrowed one by one, as
    // another thread may be storing `status`; this callback alone uses `work`.
    let (api, stream, work) = unsafe {
        (
            (*state).api,
            (*state).stream,
            &mut *std::ptr::addr_of_mut!((*state).work),
        )
    };
    // SAFETY: the stream is live; a buffer is given back below.
    let buffer = unsafe { (api.stream_dequeue)(stream) };
    if buffer.is_null() {
        return;
    }
    // SAFETY: PipeWire hands a buffer of at least one data block; with `MAP_BUFFERS` its
    // memory is mapped, `max_size` bytes long, and ours until it is queued.
    unsafe {
        let spa = (*buffer).buffer;
        if !spa.is_null() && (*spa).datas_count > 0 {
            let data = &mut *(*spa).datas;
            let stride = CHANNELS * std::mem::size_of::<f32>();
            let room = data.max_size as usize / stride;
            let asked = usize::try_from((*buffer).requested).unwrap_or(0);
            let frames = if asked == 0 { room } else { asked.min(room) };
            if !data.data.is_null() && !data.chunk.is_null() {
                let samples =
                    std::slice::from_raw_parts_mut(data.data.cast::<f32>(), frames * CHANNELS);
                for part in samples.chunks_mut(MAX_FRAMES * CHANNELS) {
                    work.block(None, part);
                }
                (*data.chunk).offset = 0;
                (*data.chunk).stride = stride as i32;
                (*data.chunk).size = (frames * stride) as u32;
            }
        }
        (api.stream_queue)(stream, buffer);
    }
}
