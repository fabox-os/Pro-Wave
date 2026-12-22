//! A JACK client with two outputs and two inputs, connected to the system's first physical
//! ports. It never starts a server: without one running there is no JACK.

use super::jack_api::{self as ffi, api, Api};
use super::{Duplex, MAX_FRAMES};
use std::ffi::{c_char, c_int, c_ulong, c_void, CStr, CString};

const CHANNELS: usize = 2;

/// What the server gives, known before anything runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Server {
    pub rate: u32,
    /// Frames per callback.
    pub buffer: u32,
    /// Frames from a callback to its sound being heard, as the server reports them.
    pub output_latency: u32,
}

/// Where the client's ports go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wiring {
    /// The first two physical playback and capture ports.
    Physical,
    /// Its own outputs back into its own inputs (to measure the graph alone).
    Loopback,
    /// The first output to one named port and another named port into the first input.
    Named { playback: String, capture: String },
}

/// An open client that is not running yet.
pub(crate) struct Client {
    api: &'static Api,
    handle: *mut ffi::Client,
    outputs: [*mut ffi::Port; CHANNELS],
    inputs: [*mut ffi::Port; CHANNELS],
}

/// What the callback owns. Its address is handed to libjack.
struct Callback {
    api: &'static Api,
    outputs: [*mut ffi::Port; CHANNELS],
    inputs: [*mut ffi::Port; CHANNELS],
    work: Box<dyn Duplex>,
    input: Box<[f32]>,
    output: Box<[f32]>,
}

/// Told of a late period, from a thread of libjack's that is not the audio thread: it has an
/// allocation of its own, apart from [`Callback`].
struct Xrun(Box<dyn Fn() + Send + Sync>);

/// A running client. Dropping it stops the callback and leaves the server.
pub(crate) struct Stream {
    client: Client,
    callback: *mut Callback,
    xrun: *mut Xrun,
}

// SAFETY: the handle is used to stop the client, which libjack allows from any thread; the
// callback's state is touched by libjack's thread alone while the client is active.
unsafe impl Send for Stream {}

/// Whether there is a libjack and a server answers it.
pub(crate) fn available() -> bool {
    Client::connect("ProWave probe").is_ok()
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
            outputs: [std::ptr::null_mut(); CHANNELS],
            inputs: [std::ptr::null_mut(); CHANNELS],
        })
    }

    /// Joins the server as `name` with its ports, asking for `buffer` frames a callback (the
    /// server's period, which every client of it shares).
    pub(crate) fn open(name: &str, buffer: Option<u32>) -> Result<(Self, Server), String> {
        let mut client = Self::connect(name)?;
        for i in 0..CHANNELS {
            client.outputs[i] = client.register(&format!("out_{}", i + 1), ffi::PORT_IS_OUTPUT)?;
            client.inputs[i] = client.register(&format!("in_{}", i + 1), ffi::PORT_IS_INPUT)?;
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
            output_latency: client.playback_latency().max(buffer),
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

    /// The most frames the first physical playback port says it adds (0 when there is none).
    fn playback_latency(&self) -> u32 {
        // A port a client writes to is an input of the server.
        let Some(name) = self.physical(ffi::PORT_IS_INPUT).into_iter().next() else {
            return 0;
        };
        // SAFETY: the client is open, the name is NUL-terminated, and `range` is writable.
        unsafe {
            let port = (self.api.port_by_name)(self.handle, name.as_ptr());
            if port.is_null() {
                return 0;
            }
            let mut range = ffi::LatencyRange { min: 0, max: 0 };
            (self.api.port_latency)(port, ffi::PLAYBACK_LATENCY, &mut range);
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
                let playback = self.physical(ffi::PORT_IS_INPUT);
                if playback.is_empty() {
                    return Err("the JACK server has no playback port".into());
                }
                // A mono device gets both channels.
                for (i, &port) in self.outputs.iter().enumerate() {
                    let to = &playback[i.min(playback.len() - 1)];
                    self.link(name(port), to.as_ptr());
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
                if !self.link(name(self.outputs[0]), playback.as_ptr())
                    || !self.link(capture.as_ptr(), name(self.inputs[0]))
                {
                    return Err("JACK refused to connect to the ports named".into());
                }
            }
        }
        Ok(())
    }

    /// Starts calling `work`, and connects the ports. `xrun` is called on a late period.
    pub(crate) fn start(
        self,
        work: Box<dyn Duplex>,
        xrun: Box<dyn Fn() + Send + Sync>,
        wiring: &Wiring,
    ) -> Result<Stream, String> {
        let callback = Box::into_raw(Box::new(Callback {
            api: self.api,
            outputs: self.outputs,
            inputs: self.inputs,
            work,
            input: vec![0.0; MAX_FRAMES * CHANNELS].into_boxed_slice(),
            output: vec![0.0; MAX_FRAMES * CHANNELS].into_boxed_slice(),
        }));
        let xrun = Box::into_raw(Box::new(Xrun(xrun)));
        // From here `Stream`'s drop stops the client and frees the callback.
        let stream = Stream {
            client: self,
            callback,
            xrun,
        };
        let (api, handle) = (stream.client.api, stream.client.handle);
        // SAFETY: `callback` and `xrun` stay valid until the drop, which deactivates first.
        let started = unsafe {
            (api.set_process_callback)(handle, process, callback.cast()) == 0
                && (api.set_xrun_callback)(handle, late, xrun.cast()) == 0
                && {
                    (api.on_shutdown)(handle, shutdown, std::ptr::null_mut());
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

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: the client was opened by `connect` and is closed once.
        unsafe { (self.api.client_close)(self.handle) };
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: after `deactivate` returns no callback runs, so the state can be freed; the
        // client is closed afterwards by its own drop.
        unsafe {
            (self.client.api.deactivate)(self.client.handle);
            drop(Box::from_raw(self.callback));
            drop(Box::from_raw(self.xrun));
        }
    }
}

unsafe extern "C" fn process(frames: u32, state: *mut c_void) -> c_int {
    // SAFETY: `state` is the `Callback` of the running stream, used by this thread only.
    let state = unsafe { &mut *state.cast::<Callback>() };
    let api = state.api;
    // SAFETY: inside the process callback every registered port has a buffer of `frames`
    // floats; inputs and outputs are different buffers.
    let buffers = |port: *mut ffi::Port| unsafe {
        let data = (api.port_get_buffer)(port, frames).cast::<f32>();
        (!data.is_null()).then(|| std::slice::from_raw_parts_mut(data, frames as usize))
    };
    let inputs = state.inputs.map(buffers);
    let mut outputs = state.outputs.map(buffers);
    let mut done = 0;
    while done < frames as usize {
        let n = (frames as usize - done).min(MAX_FRAMES);
        for (c, port) in inputs.iter().enumerate() {
            for i in 0..n {
                state.input[i * CHANNELS + c] = port.as_ref().map_or(0.0, |p| p[done + i]);
            }
        }
        state.work.block(
            Some(&state.input[..n * CHANNELS]),
            &mut state.output[..n * CHANNELS],
        );
        for (c, port) in outputs.iter_mut().enumerate() {
            if let Some(port) = port {
                for i in 0..n {
                    port[done + i] = state.output[i * CHANNELS + c];
                }
            }
        }
        done += n;
    }
    0
}

unsafe extern "C" fn late(state: *mut c_void) -> c_int {
    // SAFETY: the `Xrun` of the running stream, never borrowed mutably.
    let xrun = unsafe { &*state.cast::<Xrun>() };
    (xrun.0)();
    0
}

unsafe extern "C" fn shutdown(_: *mut c_void) {
    tracing::warn!("the JACK server stopped: there is no sound until the output is restarted");
}
