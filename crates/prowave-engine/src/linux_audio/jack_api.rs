//! The functions of `libjack.so.0` we call, found at run time. The declarations follow
//! `jack/jack.h`.

use libloading::Library;
use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::sync::OnceLock;

pub(super) type Client = c_void;
pub(super) type Port = c_void;

pub(super) const NO_START_SERVER: c_int = 0x01;
pub(super) const PORT_IS_INPUT: c_ulong = 0x1;
pub(super) const PORT_IS_OUTPUT: c_ulong = 0x2;
pub(super) const PORT_IS_PHYSICAL: c_ulong = 0x4;
pub(super) const CAPTURE_LATENCY: c_int = 0;
pub(super) const PLAYBACK_LATENCY: c_int = 1;
/// `JACK_DEFAULT_AUDIO_TYPE`.
pub(super) const AUDIO_TYPE: &std::ffi::CStr = c"32 bit float mono audio";

#[repr(C)]
pub(super) struct LatencyRange {
    pub min: u32,
    pub max: u32,
}

type ProcessCallback = unsafe extern "C" fn(u32, *mut c_void) -> c_int;
type XrunCallback = unsafe extern "C" fn(*mut c_void) -> c_int;
type ShutdownCallback = unsafe extern "C" fn(*mut c_void);
type MessageCallback = unsafe extern "C" fn(*const c_char);

macro_rules! api {
    ($($field:ident: $symbol:literal => $type:ty,)*) => {
        pub(super) struct Api {
            $(pub $field: $type,)*
            /// Keeps the functions above mapped.
            _library: Library,
        }

        impl Api {
            fn load() -> Result<Self, libloading::Error> {
                // SAFETY: loading libjack runs its initialisers, which are safe to run.
                let library = unsafe { Library::new("libjack.so.0") }?;
                // SAFETY: each symbol is declared with the signature of `jack/jack.h`.
                unsafe {
                    Ok(Self {
                        $($field: *library.get::<$type>($symbol)?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

api! {
    client_open: b"jack_client_open\0"
        => unsafe extern "C" fn(*const c_char, c_int, *mut c_int, ...) -> *mut Client,
    client_close: b"jack_client_close\0" => unsafe extern "C" fn(*mut Client) -> c_int,
    sample_rate: b"jack_get_sample_rate\0" => unsafe extern "C" fn(*mut Client) -> u32,
    buffer_size: b"jack_get_buffer_size\0" => unsafe extern "C" fn(*mut Client) -> u32,
    set_buffer_size: b"jack_set_buffer_size\0"
        => unsafe extern "C" fn(*mut Client, u32) -> c_int,
    set_process_callback: b"jack_set_process_callback\0"
        => unsafe extern "C" fn(*mut Client, ProcessCallback, *mut c_void) -> c_int,
    set_xrun_callback: b"jack_set_xrun_callback\0"
        => unsafe extern "C" fn(*mut Client, XrunCallback, *mut c_void) -> c_int,
    on_shutdown: b"jack_on_shutdown\0"
        => unsafe extern "C" fn(*mut Client, ShutdownCallback, *mut c_void),
    port_register: b"jack_port_register\0"
        => unsafe extern "C" fn(*mut Client, *const c_char, *const c_char, c_ulong, c_ulong)
            -> *mut Port,
    port_get_buffer: b"jack_port_get_buffer\0"
        => unsafe extern "C" fn(*mut Port, u32) -> *mut c_void,
    port_name: b"jack_port_name\0" => unsafe extern "C" fn(*const Port) -> *const c_char,
    port_by_name: b"jack_port_by_name\0"
        => unsafe extern "C" fn(*mut Client, *const c_char) -> *mut Port,
    port_latency: b"jack_port_get_latency_range\0"
        => unsafe extern "C" fn(*mut Port, c_int, *mut LatencyRange),
    activate: b"jack_activate\0" => unsafe extern "C" fn(*mut Client) -> c_int,
    deactivate: b"jack_deactivate\0" => unsafe extern "C" fn(*mut Client) -> c_int,
    get_ports: b"jack_get_ports\0"
        => unsafe extern "C" fn(*mut Client, *const c_char, *const c_char, c_ulong)
            -> *mut *const c_char,
    connect: b"jack_connect\0"
        => unsafe extern "C" fn(*mut Client, *const c_char, *const c_char) -> c_int,
    free: b"jack_free\0" => unsafe extern "C" fn(*mut c_void),
    set_error_function: b"jack_set_error_function\0"
        => unsafe extern "C" fn(MessageCallback),
    set_info_function: b"jack_set_info_function\0"
        => unsafe extern "C" fn(MessageCallback),
}

/// libjack prints on the terminal by itself; its messages go to the log instead.
unsafe extern "C" fn message(text: *const c_char) {
    if !text.is_null() {
        // SAFETY: libjack passes a NUL-terminated string that lives through the call.
        let text = unsafe { std::ffi::CStr::from_ptr(text) };
        tracing::debug!("JACK: {}", text.to_string_lossy());
    }
}

/// The library, or `None` when the system has no libjack.
pub(super) fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let api = Api::load()
            .map_err(|e| tracing::debug!("no JACK library: {e}"))
            .ok()?;
        // SAFETY: `message` has the signature asked for and stays for the whole run.
        unsafe {
            (api.set_error_function)(message);
            (api.set_info_function)(message);
        }
        Some(api)
    })
    .as_ref()
}
