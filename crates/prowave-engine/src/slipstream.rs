//! Slipstream: one Core Audio callback for the sound going out and the sound coming in.
//!
//! The usual way (a stream for the output and another for the input) gives two callbacks on
//! two clocks, so a monitored input has to be resampled and given a backlog to absorb the
//! drift between them. Slipstream asks Core Audio for a single callback of the default output
//! device that carries both: the input of that device arrives in the same call, at the same
//! rate and on the same clock as the output block, so monitoring goes straight through with no
//! drift and the smallest delay the device allows (Logic Pro: the I/O of one interface).
//!
//! It serves monitoring only; recording still opens its input the usual way. It is opt-in and
//! macOS only; if the device cannot be opened this way the engine starts the usual way.
//!
//! The pure part, [`Bridge`] (hand the input to the engine, then render the output), runs and
//! is tested everywhere. The Core Audio part is `device`, compiled on macOS.

use crate::monitor::InputFeed;
use crate::output::Renderer;
use rtrb::{Producer, RingBuffer};

/// Seconds of input the ring between the callback and the engine can hold.
const RING_SECONDS: f32 = 0.1;

/// What a device of the default output offers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Format {
    pub rate: u32,
    /// The rate the input arrives at: the output's own where the device gives both on one clock,
    /// another where the two sides of the device run at different rates (the feed converts).
    pub in_rate: u32,
    /// Channels of the first output stream, interleaved.
    pub out_channels: usize,
    /// Channels of the first input stream, interleaved; 0 when the device has no input.
    pub in_channels: usize,
    /// Frames per callback.
    pub buffer: u32,
    /// Microseconds from the callback to the sound being heard.
    pub latency_us: u32,
}

/// One callback's work: input in, output out. Lives on the audio thread.
pub(crate) struct Bridge {
    renderer: Renderer,
    input: Option<Producer<f32>>,
    in_channels: usize,
    out_channels: usize,
    latency_us: u32,
}

impl Bridge {
    /// A bridge, and the feed the engine monitors through (`None` without an input).
    pub(crate) fn new(renderer: Renderer, format: &Format) -> (Self, Option<Box<InputFeed>>) {
        let (input, feed) = if format.in_channels > 0 {
            // Never less than a few periods, however long the server's are.
            let frames =
                ((format.in_rate as f32 * RING_SECONDS) as usize).max(3 * format.buffer as usize);
            let slots = frames * format.in_channels;
            let (tx, rx) = RingBuffer::<f32>::new(slots.max(format.in_channels * 64));
            let feed = InputFeed::new(rx, format.in_channels, format.in_rate);
            (Some(tx), Some(Box::new(feed)))
        } else {
            (None, None)
        };
        let bridge = Self {
            renderer,
            input,
            in_channels: format.in_channels,
            out_channels: format.out_channels,
            latency_us: format.latency_us,
        };
        (bridge, feed)
    }

    /// The delay from a callback to its sound being heard, as it is now.
    #[cfg(target_os = "linux")]
    pub(crate) fn set_latency(&mut self, microseconds: u32) {
        self.latency_us = microseconds;
    }

    /// One callback. `input` is the interleaved input of this block, if the device gave any.
    /// Input that does not fit the ring is dropped (the engine is not keeping up) rather than
    /// waited for; nothing here allocates or locks.
    pub(crate) fn block(&mut self, input: Option<&[f32]>, output: &mut [f32]) {
        if let (Some(tx), Some(input)) = (self.input.as_mut(), input) {
            let whole = input.len() - input.len() % self.in_channels.max(1);
            if let Ok(mut chunk) = tx.write_chunk_uninit(whole) {
                let (a, b) = chunk.as_mut_slices();
                let split = a.len();
                for (slot, &s) in a.iter_mut().zip(&input[..split]) {
                    slot.write(s);
                }
                for (slot, &s) in b.iter_mut().zip(&input[split..whole]) {
                    slot.write(s);
                }
                // SAFETY: every one of the `whole` slots was written just above.
                unsafe { chunk.commit_all() };
            }
        }
        let whole = output.len() - output.len() % self.out_channels.max(1);
        let (output, rest) = output.split_at_mut(whole);
        rest.fill(0.0);
        self.renderer.fill(output, self.latency_us);
    }
}

#[cfg(target_os = "linux")]
pub(crate) use crate::slipstream_alsa::{probe, Stream};
#[cfg(windows)]
pub(crate) use crate::slipstream_wasapi::{start, Stream};
#[cfg(target_os = "macos")]
pub(crate) use device::{probe, Stream};

/// The Core Audio side: the default output device, its format, and the callback.
#[cfg(target_os = "macos")]
mod device {
    use super::{Bridge, Format};
    use std::ffi::c_void;

    type OsStatus = i32;
    type ObjectId = u32;

    const fn code(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }

    const SYSTEM_OBJECT: ObjectId = 1;
    const DEFAULT_OUTPUT: u32 = code(b"dOut");
    const NOMINAL_RATE: u32 = code(b"nsrt");
    const STREAM_CONFIGURATION: u32 = code(b"slay");
    const BUFFER_FRAMES: u32 = code(b"fsiz");
    const LATENCY: u32 = code(b"ltnc");
    const SAFETY_OFFSET: u32 = code(b"saft");
    const GLOBAL: u32 = code(b"glob");
    const INPUT: u32 = code(b"inpt");
    const OUTPUT: u32 = code(b"outp");
    const MAIN: u32 = 0;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[repr(C)]
    struct Buffer {
        channels: u32,
        bytes: u32,
        data: *mut c_void,
    }

    /// `AudioBufferList`: a count, then that many buffers (declared with one).
    #[repr(C)]
    struct BufferList {
        count: u32,
        buffers: [Buffer; 1],
    }

    type IoProc = extern "C" fn(
        ObjectId,
        *const c_void,
        *const BufferList,
        *const c_void,
        *mut BufferList,
        *const c_void,
        *mut c_void,
    ) -> OsStatus;

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectGetPropertyData(
            object: ObjectId,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> OsStatus;
        fn AudioObjectGetPropertyDataSize(
            object: ObjectId,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> OsStatus;
        fn AudioObjectSetPropertyData(
            object: ObjectId,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            data: *const c_void,
        ) -> OsStatus;
        fn AudioDeviceCreateIOProcID(
            device: ObjectId,
            proc_: IoProc,
            client: *mut c_void,
            id: *mut *mut c_void,
        ) -> OsStatus;
        fn AudioDeviceStart(device: ObjectId, id: *mut c_void) -> OsStatus;
        fn AudioDeviceStop(device: ObjectId, id: *mut c_void) -> OsStatus;
        fn AudioDeviceDestroyIOProcID(device: ObjectId, id: *mut c_void) -> OsStatus;
    }

    fn address(selector: u32, scope: u32) -> Address {
        Address {
            selector,
            scope,
            element: MAIN,
        }
    }

    fn check(what: &str, status: OsStatus) -> Result<(), String> {
        if status == 0 {
            Ok(())
        } else {
            Err(format!("{what} failed (Core Audio status {status})"))
        }
    }

    /// A fixed-size property of `object`.
    fn get<T: Copy + Default>(object: ObjectId, selector: u32, scope: u32) -> Result<T, String> {
        let mut value = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        let a = address(selector, scope);
        // SAFETY: `value` is `size` bytes and lives through the call; `a` is a valid address.
        check("reading a device property", unsafe {
            AudioObjectGetPropertyData(
                object,
                &a,
                0,
                std::ptr::null(),
                &mut size,
                (&mut value as *mut T).cast(),
            )
        })?;
        Ok(value)
    }

    /// The channels of the first stream of `scope` (0 when there is none).
    fn first_stream_channels(device: ObjectId, scope: u32) -> Result<usize, String> {
        let a = address(STREAM_CONFIGURATION, scope);
        let mut size = 0u32;
        // SAFETY: `size` is a valid out-pointer.
        check("sizing the stream configuration", unsafe {
            AudioObjectGetPropertyDataSize(device, &a, 0, std::ptr::null(), &mut size)
        })?;
        if (size as usize) < std::mem::size_of::<u32>() {
            return Ok(0);
        }
        // u64 words keep the list aligned for its pointers.
        let mut bytes = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: `bytes` holds at least `size` bytes.
        check("reading the stream configuration", unsafe {
            AudioObjectGetPropertyData(
                device,
                &a,
                0,
                std::ptr::null(),
                &mut size,
                bytes.as_mut_ptr().cast(),
            )
        })?;
        // SAFETY: Core Audio filled a `BufferList`; the first buffer is read only if the
        // count says it is there and the size covers it.
        let list = unsafe { &*(bytes.as_ptr().cast::<BufferList>()) };
        let covers = std::mem::size_of::<u32>() * 2 + std::mem::size_of::<Buffer>();
        Ok(if list.count > 0 && size as usize >= covers {
            list.buffers[0].channels as usize
        } else {
            0
        })
    }

    /// The default output device and what it offers; asks it for `buffer_frames` if given.
    pub(crate) fn probe(buffer_frames: Option<u32>) -> Result<(ObjectId, Format), String> {
        let device: ObjectId = get(SYSTEM_OBJECT, DEFAULT_OUTPUT, GLOBAL)?;
        if device == 0 {
            return Err("no default output device".into());
        }
        if let Some(n) = buffer_frames {
            let a = address(BUFFER_FRAMES, GLOBAL);
            // SAFETY: a `u32` value of the size given. A refusal leaves the device's size.
            unsafe {
                AudioObjectSetPropertyData(
                    device,
                    &a,
                    0,
                    std::ptr::null(),
                    4,
                    (&n as *const u32).cast(),
                );
            }
        }
        let rate: f64 = get(device, NOMINAL_RATE, GLOBAL)?;
        let buffer: u32 = get(device, BUFFER_FRAMES, GLOBAL)?;
        let out_channels = first_stream_channels(device, OUTPUT)?;
        if out_channels == 0 {
            return Err("the default output has no output stream".into());
        }
        let in_channels = first_stream_channels(device, INPUT).unwrap_or(0);
        let latency: u32 = get(device, LATENCY, OUTPUT).unwrap_or(0);
        let safety: u32 = get(device, SAFETY_OFFSET, OUTPUT).unwrap_or(0);
        let rate_hz = rate.round().max(1.0);
        let frames = f64::from(latency) + f64::from(safety) + f64::from(buffer);
        Ok((
            device,
            Format {
                rate: rate_hz as u32,
                in_rate: rate_hz as u32,
                out_channels,
                in_channels,
                buffer,
                latency_us: (frames / rate_hz * 1e6).min(f64::from(u32::MAX)) as u32,
            },
        ))
    }

    /// What the callback is handed: the bridge and the channel counts it was made for.
    struct Client {
        bridge: Bridge,
        out_channels: usize,
        in_channels: usize,
    }

    /// The running duplex callback. Dropping it stops the sound.
    pub(crate) struct Stream {
        device: ObjectId,
        id: *mut c_void,
        // Boxed so its address stays put for the callback.
        client: *mut Client,
    }

    // SAFETY: the handle is only used to stop the callback; Core Audio's calls to start, stop
    // and destroy may come from any thread.
    unsafe impl Send for Stream {}

    impl Stream {
        /// Starts calling `bridge` on `device`.
        pub(crate) fn start(
            device: ObjectId,
            bridge: Bridge,
            format: &Format,
        ) -> Result<Self, String> {
            let client = Box::into_raw(Box::new(Client {
                bridge,
                out_channels: format.out_channels,
                in_channels: format.in_channels,
            }));
            let mut id: *mut c_void = std::ptr::null_mut();
            // SAFETY: `client` stays valid until `Drop`, which stops the callback first.
            let made = check("creating the callback", unsafe {
                AudioDeviceCreateIOProcID(device, callback, client.cast(), &mut id)
            });
            // SAFETY: `id` was just made, if `made` is Ok.
            let started = made.and_then(|()| {
                check("starting the device", unsafe {
                    AudioDeviceStart(device, id)
                })
                .inspect_err(|_| unsafe {
                    AudioDeviceDestroyIOProcID(device, id);
                })
            });
            match started {
                Ok(()) => Ok(Self { device, id, client }),
                Err(e) => {
                    // SAFETY: the callback never ran, or was destroyed above.
                    drop(unsafe { Box::from_raw(client) });
                    Err(e)
                }
            }
        }
    }

    impl Drop for Stream {
        fn drop(&mut self) {
            // SAFETY: stop and destroy wait for a running callback to finish, so after them
            // nothing touches `client`, which is then freed.
            unsafe {
                AudioDeviceStop(self.device, self.id);
                AudioDeviceDestroyIOProcID(self.device, self.id);
                drop(Box::from_raw(self.client));
            }
        }
    }

    /// The samples of the first buffer if it holds `channels` interleaved 32-bit floats.
    ///
    /// # Safety
    /// `list` is null or a buffer list that stays valid for `'a`.
    unsafe fn first<'a>(list: *const BufferList, channels: usize) -> Option<&'a mut [f32]> {
        let list = list.as_ref()?;
        if list.count == 0 {
            return None;
        }
        let b = &list.buffers[0];
        let samples = b.bytes as usize / 4;
        if b.data.is_null()
            || b.channels as usize != channels
            || !samples.is_multiple_of(channels.max(1))
        {
            return None;
        }
        Some(std::slice::from_raw_parts_mut(
            b.data.cast::<f32>(),
            samples,
        ))
    }

    extern "C" fn callback(
        _device: ObjectId,
        _now: *const c_void,
        input: *const BufferList,
        _input_time: *const c_void,
        output: *mut BufferList,
        _output_time: *const c_void,
        client: *mut c_void,
    ) -> OsStatus {
        // A panic must not unwind into Core Audio.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: `client` is the `Client` made in `Stream::start`, alive until the
            // callback is stopped; Core Audio calls it from one thread at a time.
            let client = unsafe { &mut *client.cast::<Client>() };
            // SAFETY: Core Audio's lists are valid for this call.
            let out = unsafe { first(output, client.out_channels) };
            let input = unsafe { first(input, client.in_channels) };
            // The streams after the first stay silent.
            if let Some(list) = unsafe { output.as_mut() } {
                let count = list.count as usize;
                let buffers = list.buffers.as_mut_ptr();
                for i in 1..count {
                    // SAFETY: `count` buffers follow the header.
                    let b = unsafe { &mut *buffers.add(i) };
                    if !b.data.is_null() {
                        unsafe { std::ptr::write_bytes(b.data.cast::<u8>(), 0, b.bytes as usize) };
                    }
                }
            }
            match out {
                Some(out) => client.bridge.block(input.as_deref(), out),
                None => {
                    // A format this does not understand: silence rather than noise.
                    if let Some(list) = unsafe { output.as_mut() } {
                        for i in 0..list.count as usize {
                            let b = unsafe { &mut *list.buffers.as_mut_ptr().add(i) };
                            if !b.data.is_null() {
                                unsafe {
                                    std::ptr::write_bytes(b.data.cast::<u8>(), 0, b.bytes as usize)
                                };
                            }
                        }
                    }
                }
            }
        }));
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{EngineCore, Shared};
    use rtrb::RingBuffer as Ring;
    use std::sync::Arc;

    fn format(in_channels: usize) -> Format {
        Format {
            rate: 48_000,
            in_rate: 48_000,
            out_channels: 2,
            in_channels,
            buffer: 64,
            latency_us: 1500,
        }
    }

    fn bridge(f: &Format) -> (Bridge, Option<Box<InputFeed>>) {
        let (_tx, rx) = Ring::new(16);
        let (gtx, _grx) = Ring::new(16);
        let shared = Arc::new(Shared::new());
        let core = EngineCore::new(f.rate, rx, gtx, shared.clone());
        Bridge::new(Renderer::new(core, shared, f.out_channels, f.rate), f)
    }

    #[test]
    fn no_input_means_no_feed() {
        let (_, feed) = bridge(&format(0));
        assert!(feed.is_none());
        let (_, feed) = bridge(&format(2));
        assert!(feed.is_some());
    }

    #[test]
    fn a_block_with_input_renders_clean_audio() {
        let f = format(2);
        let (mut b, feed) = bridge(&f);
        assert!(feed.is_some());
        let input = vec![0.5f32; 64 * 2];
        let mut out = vec![1.0f32; 64 * 2];
        for _ in 0..8 {
            b.block(Some(&input), &mut out);
            assert!(out.iter().all(|s| s.is_finite()));
        }
        // An empty song with nothing monitored is silent.
        assert!(out.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn a_full_ring_drops_input_instead_of_blocking() {
        let f = format(2);
        let (mut b, _feed) = bridge(&f);
        let input = vec![0.25f32; 4800 * 2];
        let mut out = vec![0.0f32; 64 * 2];
        // Far more than the ring holds, never consumed: must return every time.
        for _ in 0..50 {
            b.block(Some(&input), &mut out);
        }
    }

    #[test]
    fn a_partial_frame_of_output_is_left_silent() {
        let f = format(0);
        let (mut b, _) = bridge(&f);
        let mut out = vec![1.0f32; 64 * 2 + 1];
        b.block(None, &mut out);
        assert_eq!(out[64 * 2], 0.0);
    }
}
