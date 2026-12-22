//! A JACK client: its output ports connected to the system's first physical playback ports,
//! its input ports to the physical capture ports. It never starts a server: without one running
//! there is no JACK. When the server stops, the client's `lost` flag is set.

use super::jack_api::{self as ffi, api, Api};
use super::{Duplex, MAX_FRAMES};
use std::ffi::{c_char, c_int, c_ulong, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The most ports a client registers in one direction.
pub(crate) const MAX_PORTS: usize = 32;

/// What the server gives, known before anything runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Server {
    pub rate: u32,
    /// Frames per callback.
    pub buffer: u32,
    /// Frames from a callback to its sound being heard, as the server reports them.
    pub output_latency: u32,
    /// Frames from the converter to the callback that hears it, as the server reports them.
    pub input_latency: u32,
}

/// Where the client's ports go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wiring {
    /// The physical playback ports (the first ones) and capture ports (in order).
    Physical,
    /// Its own outputs back into its own inputs (to measure the graph alone).
    Loopback,
    /// The first output to one named port and another named port into the first input.
    Named { playback: String, capture: String },
}

/// What the server tells a client about its life, from threads of libjack's that are not the
/// audio thread.
pub(crate) struct Events {
    /// A period came late.
    pub xrun: Box<dyn Fn() + Send + Sync>,
    /// Set when the server stops or drops the client: there will be no more callbacks.
    pub lost: Arc<AtomicBool>,
}

/// An open client that is not running yet.
pub(crate) struct Client {
    api: &'static Api,
    handle: *mut ffi::Client,
    outputs: Vec<*mut ffi::Port>,
    inputs: Vec<*mut ffi::Port>,
}

/// What the process callback owns. Its address is handed to libjack.
struct Callback {
    api: &'static Api,
    outputs: Box<[*mut ffi::Port]>,
    inputs: Box<[*mut ffi::Port]>,
    work: Box<dyn Duplex>,
    /// Interleaved, `inputs.len()` and `outputs.len()` channels.
    input: Box<[f32]>,
    output: Box<[f32]>,
}

/// A running client. Dropping it stops the callback and leaves the server.
pub(crate) struct Stream {
    client: Client,
    callback: *mut Callback,
    /// Has an allocation of its own, apart from [`Callback`]: other threads read it.
    events: *mut Events,
}

// SAFETY: the handle is used to stop the client, which libjack allows from any thread; the
// callback's state is touched by libjack's thread alone while the client is active.
unsafe impl Send for Stream {}

/// Whether there is a libjack and a server answers it.
pub(crate) fn available() -> bool {
    Client::connect("ProWave probe").is_ok()
}

/// The physical capture ports of the running server, if there is one.
pub(crate) fn capture_ports() -> Option<usize> {
    let client = Client::connect("ProWave probe").ok()?;
    // A port a client reads from is an output of the server.
    Some(client.physical(ffi::PORT_IS_OUTPUT).len())
}

impl Client {
    fn connect(name: &str) -> Result<Self, String> {
        let api = api().ok_or("there is no JACK library")?;
        let name = CString::new(name).map_err(|e| e.to_string())?;
        let mut status: c_int = 0;
        // SAFETY: a NUL-terminated name and an out-pointer for the status; no further
        // argument is read without the option that announces one.
        let handle = unsafe { (api.client_open)(name.as_ptr(), ffi::NO_START_SERVER, &mut status) };
        if handle.is_null() {
            return Err(format!("no JACK server answered (status {status:#x})"));
        }
        Ok(Self {
            api,
            handle,
            outputs: Vec::new(),
            inputs: Vec::new(),
        })
    }

    /// Joins the server as `name` with `outputs` output ports and as many input ports as
    /// `inputs` says, given the number of physical capture ports (each at most [`MAX_PORTS`]).
    /// Asks for `buffer` frames a callback (the server's period, which every client of it
    /// shares).
    pub(crate) fn open(
        name: &str,
        buffer: Option<u32>,
        outputs: usize,
        inputs: impl FnOnce(usize) -> usize,
    ) -> Result<(Self, Server), String> {
        let mut client = Self::connect(name)?;
        for i in 0..outputs.min(MAX_PORTS) {
            let port = client.register(&format!("out_{}", i + 1), ffi::PORT_IS_OUTPUT)?;
            client.outputs.push(port);
        }
        let inputs = inputs(client.physical(ffi::PORT_IS_OUTPUT).len()).min(MAX_PORTS);
        for i in 0..inputs {
            let port = client.register(&format!("in_{}", i + 1), ffi::PORT_IS_INPUT)?;
            client.inputs.push(port);
        }
        let (api, handle) = (client.api, client.handle);
        if let Some(frames) = buffer {
            // SAFETY: `handle` is open. A server that refuses keeps its period.
            unsafe {
                if (api.buffer_size)(handle) != frames && (api.set_buffer_size)(handle, frames) != 0
                {
                    tracing::warn!("JACK refused a period of {frames} frames");
                }
            }
        }
        // SAFETY: `handle` is open.
        let (rate, buffer) = unsafe { ((api.sample_rate)(handle), (api.buffer_size)(handle)) };
        if rate == 0 || buffer == 0 {
            return Err("the JACK server gave no sample rate or period".into());
        }
        let server = Server {
            rate,
            buffer,
            output_latency: client
                .latency(ffi::PORT_IS_INPUT, ffi::PLAYBACK_LATENCY)
                .max(buffer),
            input_latency: client.latency(ffi::PORT_IS_OUTPUT, ffi::CAPTURE_LATENCY),
        };
        Ok((client, server))
    }

    fn register(&self, name: &str, flags: c_ulong) -> Result<*mut ffi::Port, String> {
        let port_name = CString::new(name).map_err(|e| e.to_string())?;
        // SAFETY: the client is open and both strings are NUL-terminated.
        let port = unsafe {
            (self.api.port_register)(
                self.handle,
                port_name.as_ptr(),
                ffi::AUDIO_TYPE.as_ptr(),
                flags,
                0,
            )
        };
        if port.is_null() {
            return Err(format!("JACK port {name} was refused"));
        }
        Ok(port)
    }

    /// The names of the physical audio ports with `flags`.
    fn physical(&self, flags: c_ulong) -> Vec<CString> {
        let mut names = Vec::new();
        // SAFETY: the client is open; the list, if any, ends with a null pointer, its strings
        // live until it is freed with `jack_free`, and they are copied before that.
        unsafe {
            let list = (self.api.get_ports)(
                self.handle,
                std::ptr::null(),
                ffi::AUDIO_TYPE.as_ptr(),
                flags | ffi::PORT_IS_PHYSICAL,
            );
            if list.is_null() {
                return names;
            }
            let mut at = 0;
            while !(*list.add(at)).is_null() {
                names.push(CStr::from_ptr(*list.add(at)).to_owned());
                at += 1;
            }
            (self.api.free)(list.cast());
        }
        names
    }

    /// The most frames of latency the first physical port with `flags` reports in `mode`
    /// (0 when there is none).
    fn latency(&self, flags: c_ulong, mode: c_int) -> u32 {
        let Some(name) = self.physical(flags).into_iter().next() else {
            return 0;
        };
        // SAFETY: the client is open, the name is NUL-terminated, and `range` is writable.
        unsafe {
            let port = (self.api.port_by_name)(self.handle, name.as_ptr());
            if port.is_null() {
                return 0;
            }
            let mut range = ffi::LatencyRange { min: 0, max: 0 };
            (self.api.port_latency)(port, mode, &mut range);
            range.max
        }
    }

    fn link(&self, from: *const c_char, to: *const c_char) -> bool {
        // SAFETY: the client is active and both names are NUL-terminated.
        unsafe { (self.api.connect)(self.handle, from, to) == 0 }
    }

    fn wire(&self, wiring: &Wiring) -> Result<(), String> {
        // SAFETY: the ports were registered by this client; libjack owns the names.
        let name = |port| unsafe { (self.api.port_name)(port) };
        match wiring {
            Wiring::Physical => {
                if !self.outputs.is_empty() {
                    let playback = self.physical(ffi::PORT_IS_INPUT);
                    if playback.is_empty() {
                        return Err("the JACK server has no playback port".into());
                    }
                    // A mono device gets both channels.
                    for (i, &port) in self.outputs.iter().enumerate() {
                        let to = &playback[i.min(playback.len() - 1)];
                        self.link(name(port), to.as_ptr());
                    }
                }
                for (from, &port) in self.physical(ffi::PORT_IS_OUTPUT).iter().zip(&self.inputs) {
                    self.link(from.as_ptr(), name(port));
                }
            }
            Wiring::Loopback => {
                for (&out, &input) in self.outputs.iter().zip(&self.inputs) {
                    if !self.link(name(out), name(input)) {
                        return Err("JACK refused to loop the client back".into());
                    }
                }
            }
            Wiring::Named { playback, capture } => {
                let playback = CString::new(playback.as_str()).map_err(|e| e.to_string())?;
                let capture = CString::new(capture.as_str()).map_err(|e| e.to_string())?;
                let (Some(&out), Some(&input)) = (self.outputs.first(), self.inputs.first()) else {
                    return Err("the client has no ports to connect".into());
                };
                if !self.link(name(out), playback.as_ptr())
                    || !self.link(capture.as_ptr(), name(input))
                {
                    return Err("JACK refused to connect to the ports named".into());
                }
            }
        }
        Ok(())
    }

    /// Input ports registered.
    pub(crate) fn inputs(&self) -> usize {
        self.inputs.len()
    }

    /// Starts calling `work`, and connects the ports.
    pub(crate) fn start(
        self,
        work: Box<dyn Duplex>,
        events: Events,
        wiring: &Wiring,
    ) -> Result<Stream, String> {
        let callback = Box::into_raw(Box::new(Callback {
            api: self.api,
            outputs: self.outputs.clone().into_boxed_slice(),
            inputs: self.inputs.clone().into_boxed_slice(),
            work,
            input: vec![0.0; MAX_FRAMES * self.inputs.len()].into_boxed_slice(),
            output: vec![0.0; MAX_FRAMES * self.outputs.len()].into_boxed_slice(),
        }));
        let events = Box::into_raw(Box::new(events));
        // From here `Stream`'s drop stops the client and frees the callback.
        let stream = Stream {
            client: self,
            callback,
            events,
        };
        let (api, handle) = (stream.client.api, stream.client.handle);
        // SAFETY: `callback` and `events` stay valid until the drop, which deactivates first.
        let started = unsafe {
            (api.set_process_callback)(handle, process, callback.cast()) == 0
                && (api.set_xrun_callback)(handle, late, events.cast()) == 0
                && {
                    (api.on_shutdown)(handle, shutdown, events.cast());
                    (api.activate)(handle) == 0
                }
        };
        if !started {
            return Err("JACK did not activate the client".into());
        }
        stream.client.wire(wiring)?;
        Ok(stream)
    }
}

impl Client {
    /// Leaves the server, once. libjack allows this after the server is gone.
    fn close(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: the client was opened by `connect`; the handle is forgotten here.
            unsafe { (self.api.client_close)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.close();
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: after `deactivate` returns no callback runs; the threads of libjack's that
        // report a shutdown or a late period are stopped by the close. Both allocations are
        // freed only then.
        unsafe {
            (self.client.api.deactivate)(self.client.handle);
            self.client.close();
            drop(Box::from_raw(self.callback));
            drop(Box::from_raw(self.events));
        }
    }
}

unsafe extern "C" fn process(frames: u32, state: *mut c_void) -> c_int {
    // SAFETY: `state` is the `Callback` of the running stream, used by this thread only.
    let state = unsafe { &mut *state.cast::<Callback>() };
    let api = state.api;
    // SAFETY: inside the process callback every registered port has a buffer of `frames`
    // floats; inputs and outputs are different buffers.
    let buffer = |port: *mut ffi::Port| unsafe {
        let data = (api.port_get_buffer)(port, frames).cast::<f32>();
        (!data.is_null()).then(|| std::slice::from_raw_parts_mut(data, frames as usize))
    };
    let (ins, outs) = (state.inputs.len(), state.outputs.len());
    let mut done = 0;
    while done < frames as usize {
        let n = (frames as usize - done).min(MAX_FRAMES);
        for (c, &port) in state.inputs.iter().enumerate() {
            let port = buffer(port);
            for i in 0..n {
                state.input[i * ins + c] = port.as_ref().map_or(0.0, |p| p[done + i]);
            }
        }
        state
            .work
            .block(Some(&state.input[..n * ins]), &mut state.output[..n * outs]);
        for (c, &port) in state.outputs.iter().enumerate() {
            if let Some(port) = buffer(port) {
                for i in 0..n {
                    port[done + i] = state.output[i * outs + c];
                }
            }
        }
        done += n;
    }
    0
}

unsafe extern "C" fn late(state: *mut c_void) -> c_int {
    // SAFETY: the `Events` of the running stream, never borrowed mutably.
    let events = unsafe { &*state.cast::<Events>() };
    (events.xrun)();
    0
}

unsafe extern "C" fn shutdown(state: *mut c_void) {
    // SAFETY: the `Events` of the running stream, never borrowed mutably. No JACK function may
    // be called here.
    let events = unsafe { &*state.cast::<Events>() };
    events.lost.store(true, Ordering::Release);
    tracing::warn!("the JACK server stopped");
}
