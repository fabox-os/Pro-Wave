//! The functions and structures of `libpipewire-0.3.so.0` we use, found at run time. The
//! declarations follow `pipewire/stream.h`, `pipewire/thread-loop.h` and `spa/buffer/buffer.h`.

use libloading::Library;
use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;

pub(super) type ThreadLoop = c_void;
pub(super) type Loop = c_void;
pub(super) type Properties = c_void;
pub(super) type Stream = c_void;

pub(super) const DIRECTION_INPUT: c_int = 0;
pub(super) const DIRECTION_OUTPUT: c_int = 1;
/// `PW_ID_ANY`.
pub(super) const ANY: u32 = u32::MAX;
pub(super) const AUTOCONNECT: c_int = 1 << 0;
pub(super) const MAP_BUFFERS: c_int = 1 << 2;
pub(super) const RT_PROCESS: c_int = 1 << 4;
pub(super) const STATE_ERROR: c_int = -1;
pub(super) const STATE_UNCONNECTED: c_int = 0;
pub(super) const STATE_PAUSED: c_int = 2;
pub(super) const STATE_STREAMING: c_int = 3;
pub(super) const EVENTS_VERSION: u32 = 2;

/// `pw_stream_events`; the ones we do not listen to are null.
#[repr(C)]
pub(super) struct Events {
    pub version: u32,
    pub destroy: *const c_void,
    pub state_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char)>,
    pub control_info: *const c_void,
    pub io_changed: *const c_void,
    pub param_changed: *const c_void,
    pub add_buffer: *const c_void,
    pub remove_buffer: *const c_void,
    pub process: Option<unsafe extern "C" fn(*mut c_void)>,
    pub drained: *const c_void,
    pub command: *const c_void,
    pub trigger_done: *const c_void,
}

// SAFETY: a table of functions and nulls, never written.
unsafe impl Sync for Events {}

#[repr(C)]
pub(super) struct Chunk {
    pub offset: u32,
    pub size: u32,
    pub stride: i32,
    pub flags: i32,
}

#[repr(C)]
pub(super) struct Data {
    pub kind: u32,
    pub flags: u32,
    pub fd: i64,
    pub map_offset: u32,
    pub max_size: u32,
    pub data: *mut c_void,
    pub chunk: *mut Chunk,
}

#[repr(C)]
pub(super) struct SpaBuffer {
    pub metas_count: u32,
    pub datas_count: u32,
    pub metas: *mut c_void,
    pub datas: *mut Data,
}

#[repr(C)]
pub(super) struct Buffer {
    pub buffer: *mut SpaBuffer,
    pub user_data: *mut c_void,
    pub size: u64,
    /// Frames the graph asks for in this cycle (0 when it does not say).
    pub requested: u64,
}

/// `struct spa_fraction`.
#[repr(C)]
#[derive(Default)]
pub(super) struct Fraction {
    pub num: u32,
    pub denom: u32,
}

/// `struct pw_time`; only the fields up to `size` (1.0.5) are declared.
#[repr(C)]
#[derive(Default)]
pub(super) struct Time {
    pub now: i64,
    pub rate: Fraction,
    pub ticks: u64,
    /// Time from the stream to the device (or from the device to the stream), in `rate`.
    pub delay: i64,
    pub queued: u64,
    pub buffered: u64,
    pub queued_buffers: u32,
    pub avail_buffers: u32,
    pub size: u64,
}

/// `struct spa_hook`, filled in by the library; it must stay where it is while it listens.
#[repr(C)]
pub(super) struct Hook {
    opaque: [*mut c_void; 6],
}

impl Hook {
    pub fn new() -> Self {
        Self {
            opaque: [std::ptr::null_mut(); 6],
        }
    }
}

macro_rules! api {
    ($($field:ident: $symbol:literal => $type:ty,)*) => {
        pub(super) struct Api {
            $(pub $field: $type,)*
            /// `pw_stream_get_time_n`, from 0.3.50 on.
            pub stream_time: Option<unsafe extern "C" fn(*mut Stream, *mut Time, usize) -> c_int>,
            /// Keeps the functions above mapped.
            _library: Library,
        }

        impl Api {
            fn load() -> Result<Self, libloading::Error> {
                // SAFETY: loading libpipewire runs its initialisers, which are safe to run.
                let library = unsafe { Library::new("libpipewire-0.3.so.0") }?;
                // SAFETY: each symbol is declared with the signature of its header.
                unsafe {
                    Ok(Self {
                        $($field: *library.get::<$type>($symbol)?,)*
                        stream_time: library
                            .get(b"pw_stream_get_time_n\0")
                            .ok()
                            .map(|f| *f),
                        _library: library,
                    })
                }
            }
        }
    };
}

api! {
    init: b"pw_init\0" => unsafe extern "C" fn(*mut c_int, *mut c_void),
    context_new: b"pw_context_new\0"
        => unsafe extern "C" fn(*mut Loop, *mut Properties, usize) -> *mut c_void,
    context_connect: b"pw_context_connect\0"
        => unsafe extern "C" fn(*mut c_void, *mut Properties, usize) -> *mut c_void,
    context_destroy: b"pw_context_destroy\0" => unsafe extern "C" fn(*mut c_void),
    core_disconnect: b"pw_core_disconnect\0" => unsafe extern "C" fn(*mut c_void) -> c_int,
    proxy_destroy: b"pw_proxy_destroy\0" => unsafe extern "C" fn(*mut c_void),
    loop_new: b"pw_thread_loop_new\0"
        => unsafe extern "C" fn(*const c_char, *const c_void) -> *mut ThreadLoop,
    loop_get: b"pw_thread_loop_get_loop\0" => unsafe extern "C" fn(*mut ThreadLoop) -> *mut Loop,
    loop_start: b"pw_thread_loop_start\0" => unsafe extern "C" fn(*mut ThreadLoop) -> c_int,
    loop_stop: b"pw_thread_loop_stop\0" => unsafe extern "C" fn(*mut ThreadLoop),
    loop_destroy: b"pw_thread_loop_destroy\0" => unsafe extern "C" fn(*mut ThreadLoop),
    loop_lock: b"pw_thread_loop_lock\0" => unsafe extern "C" fn(*mut ThreadLoop),
    loop_unlock: b"pw_thread_loop_unlock\0" => unsafe extern "C" fn(*mut ThreadLoop),
    properties_new: b"pw_properties_new\0"
        => unsafe extern "C" fn(*const c_char, ...) -> *mut Properties,
    stream_new: b"pw_stream_new\0"
        => unsafe extern "C" fn(*mut c_void, *const c_char, *mut Properties) -> *mut Stream,
    stream_add_listener: b"pw_stream_add_listener\0"
        => unsafe extern "C" fn(*mut Stream, *mut Hook, *const Events, *mut c_void),
    stream_connect: b"pw_stream_connect\0"
        => unsafe extern "C" fn(*mut Stream, c_int, u32, c_int, *const *const u32, u32) -> c_int,
    stream_state: b"pw_stream_get_state\0"
        => unsafe extern "C" fn(*mut Stream, *mut *const c_char) -> c_int,
    stream_dequeue: b"pw_stream_dequeue_buffer\0"
        => unsafe extern "C" fn(*mut Stream) -> *mut Buffer,
    stream_queue: b"pw_stream_queue_buffer\0"
        => unsafe extern "C" fn(*mut Stream, *mut Buffer) -> c_int,
    stream_destroy: b"pw_stream_destroy\0" => unsafe extern "C" fn(*mut Stream),
}

/// The library, initialised, or `None` when the system has no libpipewire.
pub(super) fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let api = Api::load()
            .map_err(|e| tracing::debug!("no PipeWire library: {e}"))
            .ok()?;
        // SAFETY: `pw_init` accepts null for both arguments.
        unsafe { (api.init)(std::ptr::null_mut(), std::ptr::null_mut()) };
        Some(api)
    })
    .as_ref()
}
