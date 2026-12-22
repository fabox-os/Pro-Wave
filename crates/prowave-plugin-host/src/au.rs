//! Audio Unit hosting (macOS): the AudioToolbox C interface for effect units (`aufx`, `aumf`)
//! and instruments (`aumu`).
//!
//! The system keeps the list of Audio Units, so scanning runs no plug-in code. An effect unit
//! pulls its input through a callback and is asked for its output with `AudioUnitRender`.

use crate::{Backend, Error, Format, ParamInfo, PluginInfo};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering};

type OsStatus = i32;
type Component = *mut c_void;
type Unit = *mut c_void;
type CfRef = *const c_void;

const TYPE_EFFECT: u32 = fourcc(b"aufx");
const TYPE_MUSIC_EFFECT: u32 = fourcc(b"aumf");
const TYPE_INSTRUMENT: u32 = fourcc(b"aumu");
const FORMAT_LPCM: u32 = fourcc(b"lpcm");
/// Float, packed, one buffer for each channel.
const FORMAT_FLAGS: u32 = 1 | 8 | 32;

const SCOPE_GLOBAL: u32 = 0;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;

const PROP_CLASS_INFO: u32 = 0;
const PROP_PARAMETER_LIST: u32 = 3;
const PROP_PARAMETER_INFO: u32 = 4;
const PROP_STREAM_FORMAT: u32 = 8;
const PROP_LATENCY: u32 = 12;
const PROP_MAX_FRAMES: u32 = 14;
const PROP_RENDER_CALLBACK: u32 = 23;
const PROP_HOST_CALLBACKS: u32 = 27;
const PROP_COCOA_UI: u32 = 31;

const PARAM_CF_NAME_RELEASE: u32 = 1 << 4;
const PARAM_HAS_CF_NAME: u32 = 1 << 27;
const PARAM_IS_WRITABLE: u32 = 1 << 31;

const TIME_SAMPLE_VALID: u32 = 1;
const CF_UTF8: u32 = 0x0800_0100;
const PLIST_BINARY: isize = 200;
/// The largest state read back from a project (64 MiB).
const MAX_STATE: usize = 64 * 1024 * 1024;

const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Description {
    kind: u32,
    sub_kind: u32,
    manufacturer: u32,
    flags: u32,
    flags_mask: u32,
}

#[repr(C)]
#[derive(Default)]
struct StreamFormat {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    channels: u32,
    byte_size: u32,
    data: *mut c_void,
}

/// An `AudioBufferList` of two buffers (stereo, not interleaved).
#[repr(C)]
struct BufferList {
    count: u32,
    buffers: [Buffer; 2],
}

/// `AudioTimeStamp`: only the sample time is used; the rest is zero.
#[repr(C)]
struct TimeStamp {
    sample_time: f64,
    host_time: u64,
    rate_scalar: f64,
    word_clock_time: u64,
    smpte: [u8; 24],
    flags: u32,
    reserved: u32,
}

#[repr(C)]
struct RenderCallback {
    proc_: unsafe extern "C" fn(
        *mut c_void,
        *mut u32,
        *const TimeStamp,
        u32,
        u32,
        *mut BufferList,
    ) -> OsStatus,
    refcon: *mut c_void,
}

/// `HostCallbackInfo`: how a unit asks the host for the tempo, the musical position and the
/// transport (`kAudioUnitProperty_HostCallbacks`). Callbacks a unit may not call are null.
#[repr(C)]
struct HostCallbacks {
    host_data: *mut c_void,
    beat_and_tempo: Option<unsafe extern "C" fn(*mut c_void, *mut f64, *mut f64) -> OsStatus>,
    musical_time: Option<
        unsafe extern "C" fn(*mut c_void, *mut u32, *mut f32, *mut u32, *mut f64) -> OsStatus,
    >,
    transport: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut u8,
            *mut u8,
            *mut f64,
            *mut u8,
            *mut f64,
            *mut f64,
        ) -> OsStatus,
    >,
    transport2: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut u8,
            *mut u8,
            *mut u8,
            *mut f64,
            *mut u8,
            *mut f64,
            *mut f64,
        ) -> OsStatus,
    >,
}

/// What the host callbacks answer from: the song position of the block being rendered, the
/// sample rate, and the transport state the unit was last told (to say when it changed). Boxed
/// by its owner: the unit holds its address.
struct HostState {
    position: crate::song_position::SharedPosition,
    rate: f64,
    /// The playing and recording flags as last reported, plus one when it has been asked.
    reported: AtomicU32,
}

/// Writes `value` through `out` when it is not null.
unsafe fn put<T>(out: *mut T, value: T) {
    if !out.is_null() {
        // SAFETY: the caller gives a pointer the unit passed to a callback, valid for a `T`.
        unsafe { out.write(value) };
    }
}

unsafe fn host_state<'a>(data: *mut c_void) -> Option<&'a HostState> {
    // SAFETY: `data` is the `HostState` the backend boxed and set as the user data; it lives as
    // long as the unit.
    unsafe { data.cast::<HostState>().as_ref() }
}

unsafe extern "C" fn host_beat_and_tempo(
    data: *mut c_void,
    beat: *mut f64,
    tempo: *mut f64,
) -> OsStatus {
    // SAFETY: see `host_state` and `put`.
    unsafe {
        let Some(host) = host_state(data) else {
            return -50;
        };
        let pos = host.position.read();
        put(beat, pos.beat);
        put(tempo, pos.tempo);
    }
    0
}

unsafe extern "C" fn host_musical_time(
    data: *mut c_void,
    to_next_beat: *mut u32,
    numerator: *mut f32,
    denominator: *mut u32,
    downbeat: *mut f64,
) -> OsStatus {
    // SAFETY: see `host_state` and `put`.
    unsafe {
        let Some(host) = host_state(data) else {
            return -50;
        };
        let pos = host.position.read();
        // Frames to the next beat of the time signature (a quarter note in 4/4, an eighth in
        // 6/8): the beats left in this one, at this tempo.
        let unit = 4.0 / f64::from(pos.sig_den);
        let into = (pos.beat - pos.bar_start) / unit;
        let left = if into.fract() == 0.0 {
            0.0
        } else {
            1.0 - into.fract()
        };
        put(
            to_next_beat,
            (left * unit * 60.0 / pos.tempo * host.rate).round() as u32,
        );
        put(numerator, pos.sig_num as f32);
        put(denominator, pos.sig_den);
        put(downbeat, pos.bar_start);
    }
    0
}

/// The transport, for both versions of the callback (`recording` is only in the second).
#[allow(clippy::too_many_arguments)]
unsafe fn host_transport_state(
    data: *mut c_void,
    playing: *mut u8,
    recording: *mut u8,
    changed: *mut u8,
    sample: *mut f64,
    cycling: *mut u8,
    cycle_start: *mut f64,
    cycle_end: *mut f64,
) -> OsStatus {
    // SAFETY: see `host_state` and `put`.
    unsafe {
        let Some(host) = host_state(data) else {
            return -50;
        };
        let pos = host.position.read();
        let now = u32::from(pos.playing) | (u32::from(pos.recording) << 1) | 4;
        let before = host.reported.swap(now, Ordering::Relaxed);
        put(playing, u8::from(pos.playing));
        put(recording, u8::from(pos.recording));
        // Changed since the unit last asked (the first time it asks, it is told no).
        put(changed, u8::from(before & 4 != 0 && before != now));
        put(sample, pos.frames(host.rate) as f64);
        let (start, end) = pos.cycle.unwrap_or((0.0, 0.0));
        put(cycling, u8::from(pos.cycle.is_some()));
        put(cycle_start, start);
        put(cycle_end, end);
    }
    0
}

unsafe extern "C" fn host_transport(
    data: *mut c_void,
    playing: *mut u8,
    changed: *mut u8,
    sample: *mut f64,
    cycling: *mut u8,
    cycle_start: *mut f64,
    cycle_end: *mut f64,
) -> OsStatus {
    // SAFETY: the arguments are the unit's; see `host_transport_state`.
    unsafe {
        host_transport_state(
            data,
            playing,
            std::ptr::null_mut(),
            changed,
            sample,
            cycling,
            cycle_start,
            cycle_end,
        )
    }
}

unsafe extern "C" fn host_transport2(
    data: *mut c_void,
    playing: *mut u8,
    recording: *mut u8,
    changed: *mut u8,
    sample: *mut f64,
    cycling: *mut u8,
    cycle_start: *mut f64,
    cycle_end: *mut f64,
) -> OsStatus {
    // SAFETY: the arguments are the unit's; see `host_transport_state`.
    unsafe {
        host_transport_state(
            data,
            playing,
            recording,
            changed,
            sample,
            cycling,
            cycle_start,
            cycle_end,
        )
    }
}

#[repr(C)]
struct RawParam {
    name: [u8; 52],
    unit_name: CfRef,
    clump: u32,
    cf_name: CfRef,
    unit: u32,
    min: f32,
    max: f32,
    default: f32,
    flags: u32,
}

// AUGenericView, the system's view for a unit that has none of its own.
#[link(name = "CoreAudioKit", kind = "framework")]
extern "C" {}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    fn AudioComponentFindNext(after: Component, desc: *const Description) -> Component;
    fn AudioComponentGetDescription(component: Component, out: *mut Description) -> OsStatus;
    fn AudioComponentCopyName(component: Component, out: *mut CfRef) -> OsStatus;
    fn AudioComponentInstanceNew(component: Component, out: *mut Unit) -> OsStatus;
    fn AudioComponentInstanceDispose(unit: Unit) -> OsStatus;
    fn AudioUnitInitialize(unit: Unit) -> OsStatus;
    fn AudioUnitUninitialize(unit: Unit) -> OsStatus;
    fn AudioUnitReset(unit: Unit, scope: u32, element: u32) -> OsStatus;
    fn AudioUnitGetPropertyInfo(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        size: *mut u32,
        writable: *mut u8,
    ) -> OsStatus;
    fn AudioUnitGetProperty(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> OsStatus;
    fn AudioUnitSetProperty(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
    ) -> OsStatus;
    fn AudioUnitGetParameter(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        value: *mut f32,
    ) -> OsStatus;
    fn AudioUnitSetParameter(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        value: f32,
        offset: u32,
    ) -> OsStatus;
    fn MusicDeviceMIDIEvent(
        unit: Unit,
        status: u32,
        data1: u32,
        data2: u32,
        offset: u32,
    ) -> OsStatus;
    fn AudioUnitRender(
        unit: Unit,
        flags: *mut u32,
        time: *const TimeStamp,
        bus: u32,
        frames: u32,
        data: *mut BufferList,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(object: CfRef);
    fn CFStringGetCString(string: CfRef, buffer: *mut u8, size: isize, encoding: u32) -> u8;
    fn CFDataCreate(allocator: CfRef, bytes: *const u8, length: isize) -> CfRef;
    fn CFDataGetLength(data: CfRef) -> isize;
    fn CFDataGetBytePtr(data: CfRef) -> *const u8;
    fn CFPropertyListCreateData(
        allocator: CfRef,
        plist: CfRef,
        format: isize,
        options: usize,
        error: *mut CfRef,
    ) -> CfRef;
    fn CFPropertyListCreateWithData(
        allocator: CfRef,
        data: CfRef,
        options: usize,
        format: *mut isize,
        error: *mut CfRef,
    ) -> CfRef;
}

/// The text of a CFString (empty for null or text that does not fit).
///
/// # Safety
/// `string` is null or a valid CFString.
unsafe fn cf_text(string: CfRef) -> String {
    if string.is_null() {
        return String::new();
    }
    let mut buffer = [0u8; 512];
    // SAFETY: `buffer` is writable for the size given; the call NUL-terminates on success.
    if unsafe { CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as isize, CF_UTF8) }
        == 0
    {
        return String::new();
    }
    crate::buffer_text(&buffer)
}

fn code_text(code: u32) -> String {
    code.to_be_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The three codes of an id written by [`scan`] (`type:subtype:manufacturer`, in hexadecimal).
fn parse_id(id: &str) -> Option<Description> {
    let mut codes = id.split(':').map(|c| u32::from_str_radix(c, 16).ok());
    let desc = Description {
        kind: codes.next()??,
        sub_kind: codes.next()??,
        manufacturer: codes.next()??,
        flags: 0,
        flags_mask: 0,
    };
    codes.next().is_none().then_some(desc)
}

pub(crate) fn scan() -> Vec<PluginInfo> {
    let mut out = Vec::new();
    for kind in [TYPE_EFFECT, TYPE_MUSIC_EFFECT, TYPE_INSTRUMENT] {
        let wanted = Description {
            kind,
            ..Description::default()
        };
        let mut component: Component = std::ptr::null_mut();
        // The system's list is finite; the cap only guards against a broken one.
        for _ in 0..10_000 {
            // SAFETY: `component` is null or the previous result; `wanted` lives for the call.
            component = unsafe { AudioComponentFindNext(component, &wanted) };
            if component.is_null() {
                break;
            }
            let mut desc = Description::default();
            let mut name: CfRef = std::ptr::null();
            // SAFETY: `component` is a valid component; both out pointers are writable. The
            // copied name is released below.
            let full = unsafe {
                if AudioComponentGetDescription(component, &mut desc) != 0 {
                    continue;
                }
                AudioComponentCopyName(component, &mut name);
                let text = cf_text(name);
                if !name.is_null() {
                    CFRelease(name);
                }
                text
            };
            // The system writes "Vendor: Name".
            let (vendor, name) = match full.split_once(": ") {
                Some((vendor, name)) => (vendor.to_string(), name.to_string()),
                None => (String::new(), full),
            };
            if name.is_empty() {
                continue;
            }
            out.push(PluginInfo {
                format: Format::AudioUnit,
                id: format!(
                    "{}:{}:{}",
                    code_text(desc.kind),
                    code_text(desc.sub_kind),
                    code_text(desc.manufacturer)
                ),
                name,
                vendor,
                path: PathBuf::new(),
                instrument: desc.kind == TYPE_INSTRUMENT,
            });
        }
    }
    out
}

struct Param {
    id: u32,
    min: f32,
    max: f32,
}

/// What the audio thread uses in `process`; boxed so the unit's callback can point to it.
struct Audio {
    block: usize,
    input: [Vec<f32>; 2],
    output: [Vec<f32>; 2],
    sample_time: f64,
}

pub(crate) struct AuBackend {
    unit: Unit,
    params: Vec<Param>,
    names: Vec<ParamInfo>,
    rate: f64,
    audio: Box<UnsafeCell<Audio>>,
    /// What the unit's host callbacks answer from (see [`HostState`]).
    host: Box<HostState>,
    /// The unit's own view once made (null before), and its size when last looked at.
    view: AtomicPtr<c_void>,
    view_size: AtomicU64,
}

/// The unit asks for its input: the block `process` put in `Audio::input`.
unsafe extern "C" fn pull_input(
    refcon: *mut c_void,
    _flags: *mut u32,
    _time: *const TimeStamp,
    _bus: u32,
    frames: u32,
    data: *mut BufferList,
) -> OsStatus {
    if refcon.is_null() || data.is_null() {
        return -50;
    }
    // SAFETY: `refcon` is the backend's `Audio`, which outlives the unit; the unit calls this
    // inside `AudioUnitRender`, on the thread that is in `process`.
    let audio = unsafe { &mut *refcon.cast::<UnsafeCell<Audio>>().cast::<Audio>() };
    // SAFETY: the unit gives a buffer list with `count` buffers (two were asked for).
    let list = unsafe { &mut *data };
    let frames = (frames as usize).min(audio.block);
    for (channel, buffer) in list
        .buffers
        .iter_mut()
        .enumerate()
        .take(list.count as usize)
    {
        let source = &mut audio.input[channel.min(1)];
        if buffer.data.is_null() {
            buffer.data = source.as_mut_ptr().cast();
        } else {
            let n = frames.min(buffer.byte_size as usize / 4);
            // SAFETY: the unit's buffer holds `byte_size` bytes; `n` samples fit both sides.
            unsafe {
                std::ptr::copy_nonoverlapping(source.as_ptr(), buffer.data.cast::<f32>(), n);
            }
        }
    }
    0
}

pub(crate) fn load(info: &PluginInfo, rate: f64, block: usize) -> Result<AuBackend, Error> {
    let id = info.id.as_str();
    let instrument = info.instrument;
    let desc =
        parse_id(id).ok_or_else(|| Error::NotAPlugin(format!("a bad Audio Unit id {id}")))?;
    // SAFETY: `desc` lives for the call; a null start searches from the beginning.
    let component = unsafe { AudioComponentFindNext(std::ptr::null_mut(), &desc) };
    if component.is_null() {
        return Err(Error::NotAPlugin(format!("no Audio Unit {id}")));
    }
    let mut unit: Unit = std::ptr::null_mut();
    // SAFETY: `component` is valid and `unit` writable.
    if unsafe { AudioComponentInstanceNew(component, &mut unit) } != 0 || unit.is_null() {
        return Err(Error::Refused("make the Audio Unit"));
    }
    let audio = Box::new(UnsafeCell::new(Audio {
        block,
        input: [vec![0.0; block], vec![0.0; block]],
        output: [vec![0.0; block], vec![0.0; block]],
        sample_time: 0.0,
    }));
    let fail = |step| {
        // SAFETY: a unit that failed to start is disposed of; nothing else holds it.
        unsafe { AudioComponentInstanceDispose(unit) };
        Error::Refused(step)
    };
    let set = |id: u32, scope: u32, data: *const c_void, size: usize| {
        // SAFETY: `data` points to `size` readable bytes of the property's type.
        unsafe { AudioUnitSetProperty(unit, id, scope, 0, data, size as u32) == 0 }
    };
    let format = StreamFormat {
        sample_rate: rate,
        format_id: FORMAT_LPCM,
        format_flags: FORMAT_FLAGS,
        bytes_per_packet: 4,
        frames_per_packet: 1,
        bytes_per_frame: 4,
        channels: 2,
        bits_per_channel: 32,
        reserved: 0,
    };
    let format_ptr = std::ptr::from_ref(&format).cast::<c_void>();
    let format_size = std::mem::size_of::<StreamFormat>();
    // An instrument has no input.
    if (!instrument && !set(PROP_STREAM_FORMAT, SCOPE_INPUT, format_ptr, format_size))
        || !set(PROP_STREAM_FORMAT, SCOPE_OUTPUT, format_ptr, format_size)
    {
        fail("");
        return Err(Error::NotAnEffect);
    }
    let frames = block as u32;
    set(
        PROP_MAX_FRAMES,
        SCOPE_GLOBAL,
        std::ptr::from_ref(&frames).cast(),
        4,
    );
    let callback = RenderCallback {
        proc_: pull_input,
        refcon: std::ptr::from_ref::<UnsafeCell<Audio>>(&audio)
            .cast_mut()
            .cast(),
    };
    if !instrument
        && !set(
            PROP_RENDER_CALLBACK,
            SCOPE_INPUT,
            std::ptr::from_ref(&callback).cast(),
            std::mem::size_of::<RenderCallback>(),
        )
    {
        return Err(fail("take an input"));
    }
    // The tempo, position and transport the unit may ask the host for. Units that do not ask
    // (most effects) ignore this; a refusal is not an error either.
    let host = Box::new(HostState {
        position: crate::song_position::SharedPosition::new(),
        rate,
        reported: AtomicU32::new(0),
    });
    let callbacks = HostCallbacks {
        host_data: std::ptr::from_ref::<HostState>(&host).cast_mut().cast(),
        beat_and_tempo: Some(host_beat_and_tempo),
        musical_time: Some(host_musical_time),
        transport: Some(host_transport),
        transport2: Some(host_transport2),
    };
    set(
        PROP_HOST_CALLBACKS,
        SCOPE_GLOBAL,
        std::ptr::from_ref(&callbacks).cast(),
        std::mem::size_of::<HostCallbacks>(),
    );
    // SAFETY: `unit` is a valid, configured unit.
    if unsafe { AudioUnitInitialize(unit) } != 0 {
        return Err(fail("start"));
    }

    let mut params = Vec::new();
    let mut names = Vec::new();
    let mut size = 0u32;
    // SAFETY: `unit` is valid; `size` is writable and the writable flag may be null.
    let listed = unsafe {
        AudioUnitGetPropertyInfo(
            unit,
            PROP_PARAMETER_LIST,
            SCOPE_GLOBAL,
            0,
            &mut size,
            std::ptr::null_mut(),
        )
    } == 0;
    if listed && size >= 4 {
        let mut ids = vec![0u32; (size as usize / 4).min(crate::MAX_PARAMS)];
        let mut bytes = (ids.len() * 4) as u32;
        // SAFETY: `ids` is writable for `bytes` bytes.
        let ok = unsafe {
            AudioUnitGetProperty(
                unit,
                PROP_PARAMETER_LIST,
                SCOPE_GLOBAL,
                0,
                ids.as_mut_ptr().cast(),
                &mut bytes,
            )
        } == 0;
        ids.truncate(if ok { bytes as usize / 4 } else { 0 });
        for id in ids {
            // SAFETY: `RawParam` is plain data; all-zero is a valid value.
            let mut raw: RawParam = unsafe { std::mem::zeroed() };
            let mut raw_size = std::mem::size_of::<RawParam>() as u32;
            // SAFETY: `raw` is writable for `raw_size` bytes; the element is the parameter id.
            let ok = unsafe {
                AudioUnitGetProperty(
                    unit,
                    PROP_PARAMETER_INFO,
                    SCOPE_GLOBAL,
                    id,
                    std::ptr::from_mut(&mut raw).cast(),
                    &mut raw_size,
                )
            } == 0;
            if !ok {
                continue;
            }
            let name = if raw.flags & PARAM_HAS_CF_NAME != 0 && !raw.cf_name.is_null() {
                // SAFETY: the flag says `cf_name` is a CFString; it is released when the unit
                // says the caller owns it.
                unsafe {
                    let text = cf_text(raw.cf_name);
                    if raw.flags & PARAM_CF_NAME_RELEASE != 0 {
                        CFRelease(raw.cf_name);
                    }
                    text
                }
            } else {
                crate::buffer_text(&raw.name)
            };
            let usable = raw.flags & PARAM_IS_WRITABLE != 0
                && raw.min.is_finite()
                && raw.max.is_finite()
                && raw.max > raw.min;
            if !usable {
                continue;
            }
            let default = ((raw.default - raw.min) / (raw.max - raw.min)).clamp(0.0, 1.0);
            names.push(ParamInfo {
                name,
                default: if default.is_finite() { default } else { 0.0 },
            });
            params.push(Param {
                id,
                min: raw.min,
                max: raw.max,
            });
        }
    }
    Ok(AuBackend {
        unit,
        params,
        names,
        rate,
        audio,
        host,
        view: AtomicPtr::new(std::ptr::null_mut()),
        view_size: AtomicU64::new(0),
    })
}

impl Backend for AuBackend {
    fn params(&self) -> Vec<ParamInfo> {
        self.names.clone()
    }

    fn main_param(&self, index: usize) -> f32 {
        let Some(param) = self.params.get(index) else {
            return 0.0;
        };
        let mut value = 0.0f32;
        // SAFETY: `unit` is valid until `drop`; reading a parameter is allowed on any thread.
        if unsafe { AudioUnitGetParameter(self.unit, param.id, SCOPE_GLOBAL, 0, &mut value) } != 0
            || !value.is_finite()
        {
            return 0.0;
        }
        ((value - param.min) / (param.max - param.min)).clamp(0.0, 1.0)
    }

    fn main_text(&self, index: usize, norm: f32) -> String {
        match self.params.get(index) {
            Some(param) => format!("{:.2}", param.min + (param.max - param.min) * norm),
            None => String::new(),
        }
    }

    fn main_latency(&self) -> usize {
        let mut seconds = 0.0f64;
        let mut size = 8u32;
        // SAFETY: `seconds` is writable for the eight bytes of the latency property.
        let ok = unsafe {
            AudioUnitGetProperty(
                self.unit,
                PROP_LATENCY,
                SCOPE_GLOBAL,
                0,
                std::ptr::from_mut(&mut seconds).cast(),
                &mut size,
            )
        } == 0;
        if ok && seconds.is_finite() && seconds > 0.0 {
            (seconds * self.rate).round().min(1e7) as usize
        } else {
            0
        }
    }

    fn main_save(&self) -> Option<Vec<u8>> {
        let mut plist: CfRef = std::ptr::null();
        let mut size = std::mem::size_of::<CfRef>() as u32;
        // SAFETY: the class info property is one CFPropertyList the caller owns; `plist` is
        // writable for a pointer. Every object made here is released.
        unsafe {
            if AudioUnitGetProperty(
                self.unit,
                PROP_CLASS_INFO,
                SCOPE_GLOBAL,
                0,
                std::ptr::from_mut(&mut plist).cast(),
                &mut size,
            ) != 0
                || plist.is_null()
            {
                return None;
            }
            let data = CFPropertyListCreateData(
                std::ptr::null(),
                plist,
                PLIST_BINARY,
                0,
                std::ptr::null_mut(),
            );
            CFRelease(plist);
            if data.is_null() {
                return None;
            }
            let length = CFDataGetLength(data).max(0) as usize;
            let bytes = std::slice::from_raw_parts(CFDataGetBytePtr(data), length).to_vec();
            CFRelease(data);
            Some(bytes)
        }
    }

    fn main_load(&self, state: &[u8]) -> bool {
        if state.is_empty() || state.len() > MAX_STATE {
            return false;
        }
        // SAFETY: `state` is readable for its length; the data and the property list made from
        // it are released here, and the unit keeps its own reference to what it needs.
        unsafe {
            let data = CFDataCreate(std::ptr::null(), state.as_ptr(), state.len() as isize);
            if data.is_null() {
                return false;
            }
            let plist = CFPropertyListCreateWithData(
                std::ptr::null(),
                data,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            CFRelease(data);
            if plist.is_null() {
                return false;
            }
            let ok = AudioUnitSetProperty(
                self.unit,
                PROP_CLASS_INFO,
                SCOPE_GLOBAL,
                0,
                std::ptr::from_ref(&plist).cast(),
                std::mem::size_of::<CfRef>() as u32,
            ) == 0;
            CFRelease(plist);
            ok
        }
    }

    fn process(&self, left: &mut [f32], right: &mut [f32], block: &crate::Block) {
        let (changes, events, pos) = (block.changes, block.events, block.pos);
        // What a unit's host callbacks say during this block.
        self.host.position.write(pos);
        for change in changes {
            if let Some(param) = self.params.get(change.index as usize) {
                let value = param.min + (param.max - param.min) * change.norm;
                let at = change.offset;
                // SAFETY: `unit` is valid until `drop`; setting a parameter is real-time safe
                // by the Audio Unit contract. The last argument is the frame of the next
                // render at which the value is reached.
                unsafe { AudioUnitSetParameter(self.unit, param.id, SCOPE_GLOBAL, 0, value, at) };
            }
        }
        // SAFETY: only the audio thread calls `process`, one call at a time (see `Shared`).
        // The input callback reaches the same `Audio` from inside `AudioUnitRender` below, so
        // no reference to it is held across that call.
        let audio = self.audio.get();
        let frames = unsafe {
            let audio = &mut *audio;
            let frames = left.len().min(right.len()).min(audio.block);
            audio.input[0][..frames].copy_from_slice(&left[..frames]);
            audio.input[1][..frames].copy_from_slice(&right[..frames]);
            frames
        };
        if frames == 0 {
            return;
        }
        // Per-note expression is not passed to Audio Units.
        for event in events.iter().filter_map(|e| e.flattened()) {
            let [status, a, b] = event.data.map(u32::from);
            // SAFETY: a MIDI message with its frame in the block that is rendered next; a unit
            // that takes no MIDI answers with an error, which changes nothing.
            unsafe { MusicDeviceMIDIEvent(self.unit, status, a, b, event.offset) };
        }
        // SAFETY: as above; the pointers stay valid because the vectors are never resized.
        let (out_l, out_r, sample_time) = unsafe {
            let audio = &mut *audio;
            (
                audio.output[0].as_mut_ptr(),
                audio.output[1].as_mut_ptr(),
                audio.sample_time,
            )
        };
        let buffer = |data: *mut f32| Buffer {
            channels: 1,
            byte_size: (frames * 4) as u32,
            data: data.cast(),
        };
        let mut list = BufferList {
            count: 2,
            buffers: [buffer(out_l), buffer(out_r)],
        };
        let time = TimeStamp {
            sample_time,
            host_time: 0,
            rate_scalar: 0.0,
            word_clock_time: 0,
            smpte: [0; 24],
            flags: TIME_SAMPLE_VALID,
            reserved: 0,
        };
        let mut flags = 0u32;
        // SAFETY: `unit` is initialised; `list` has two buffers of `frames` samples; the call
        // is real-time safe by the Audio Unit contract.
        let status =
            unsafe { AudioUnitRender(self.unit, &mut flags, &time, 0, frames as u32, &mut list) };
        // SAFETY: back from the render call, this is the only reference to `Audio`.
        unsafe { (*audio).sample_time += frames as f64 };
        if status != 0 {
            return;
        }
        // The unit may have pointed the list at its own buffers.
        for (channel, out) in [left, right].into_iter().enumerate() {
            let data = list.buffers[channel].data.cast::<f32>();
            if !data.is_null() && list.buffers[channel].byte_size as usize >= frames * 4 {
                // SAFETY: the buffer holds at least `frames` samples (checked above).
                out[..frames].copy_from_slice(unsafe { std::slice::from_raw_parts(data, frames) });
            }
        }
    }

    fn main_has_editor(&self) -> bool {
        // A unit without a view of its own gets the system's generic one.
        true
    }

    fn main_editor_open(&self, parent: crate::EditorParent) -> Option<(u32, u32)> {
        // macOS has one kind of parent, so this always matches.
        let crate::EditorParent::Cocoa(parent) = parent;
        use crate::mac::{class, frame, msg, Id, Rect, Size};
        // SAFETY: AppKit and AudioToolbox calls on the main thread, each with its own argument
        // types. The Cocoa UI property is a bundle URL followed by class names, all owned by
        // the caller; the first class makes the view.
        unsafe {
            let mut view: Id = self.view.load(Ordering::Relaxed);
            if view.is_null() {
                let mut size = 0u32;
                let listed = AudioUnitGetPropertyInfo(
                    self.unit,
                    PROP_COCOA_UI,
                    SCOPE_GLOBAL,
                    0,
                    &mut size,
                    std::ptr::null_mut(),
                ) == 0;
                let pointers = size as usize / std::mem::size_of::<CfRef>();
                if listed && (2..=64).contains(&pointers) {
                    let mut info: Vec<CfRef> = vec![std::ptr::null(); pointers];
                    if AudioUnitGetProperty(
                        self.unit,
                        PROP_COCOA_UI,
                        SCOPE_GLOBAL,
                        0,
                        info.as_mut_ptr().cast(),
                        &mut size,
                    ) == 0
                    {
                        let bundle = msg!(Id, class("NSBundle"), "bundleWithURL:",
                            Id: info[0].cast_mut());
                        if !bundle.is_null() {
                            let made = msg!(Id, bundle, "classNamed:", Id: info[1].cast_mut());
                            if !made.is_null() {
                                let factory = msg!(Id, msg!(Id, made, "alloc"), "init");
                                view = msg!(Id, factory, "uiViewForAudioUnit:withSize:",
                                    *mut c_void: self.unit, Size: Size { w: 0.0, h: 0.0 });
                            }
                        }
                        for object in info.into_iter().filter(|o| !o.is_null()) {
                            CFRelease(object);
                        }
                    }
                }
                if view.is_null() {
                    let generic = class("AUGenericView");
                    if generic.is_null() {
                        return None;
                    }
                    view = msg!(Id, msg!(Id, generic, "alloc"), "initWithAudioUnit:",
                        *mut c_void: self.unit);
                }
                if view.is_null() {
                    return None;
                }
                let at = frame(view);
                msg!((), view, "setFrame:",
                    Rect: Rect { x: 0.0, y: 0.0, w: at.w, h: at.h });
                msg!((), parent.cast::<c_void>(), "addSubview:", Id: view);
                self.view.store(view, Ordering::Relaxed);
            }
            let at = frame(view);
            let (width, height) = (at.w.max(1.0) as u32, at.h.max(1.0) as u32);
            self.view_size.store(
                (u64::from(width) << 32) | u64::from(height),
                Ordering::Relaxed,
            );
            Some((width, height))
        }
    }

    fn main_editor_close(&self) {
        let view = self.view.swap(std::ptr::null_mut(), Ordering::Relaxed);
        if !view.is_null() {
            // SAFETY: `view` is the live NSView made in `main_editor_open`.
            unsafe { crate::mac::msg!((), view, "removeFromSuperview") };
        }
    }

    /// An Audio Unit's view sizes itself; the window follows when its size has changed.
    fn main_editor_resized(&self) -> Option<(u32, u32)> {
        let view = self.view.load(Ordering::Relaxed);
        if view.is_null() {
            return None;
        }
        // SAFETY: `view` is the live NSView made in `main_editor_open`.
        let at = unsafe { crate::mac::frame(view) };
        let (width, height) = (at.w.max(1.0) as u32, at.h.max(1.0) as u32);
        let size = (u64::from(width) << 32) | u64::from(height);
        (self.view_size.swap(size, Ordering::Relaxed) != size).then_some((width, height))
    }

    fn reset(&self) {
        // SAFETY: `unit` is valid until `drop`.
        unsafe { AudioUnitReset(self.unit, SCOPE_GLOBAL, 0) };
    }
}

impl Drop for AuBackend {
    fn drop(&mut self) {
        self.main_editor_close();
        // SAFETY: the last handle is gone, so no thread is rendering; the unit is ours.
        unsafe {
            AudioUnitUninitialize(self.unit);
            AudioComponentInstanceDispose(self.unit);
        }
    }
}

#[cfg(test)]
mod host_callback_tests {
    use super::*;

    fn host(pos: &crate::SongPosition) -> Box<HostState> {
        let host = Box::new(HostState {
            position: crate::song_position::SharedPosition::new(),
            rate: 48_000.0,
            reported: AtomicU32::new(0),
        });
        host.position.write(pos);
        host
    }

    fn data(host: &HostState) -> *mut c_void {
        std::ptr::from_ref(host).cast_mut().cast()
    }

    fn song() -> crate::SongPosition {
        crate::SongPosition {
            playing: true,
            recording: false,
            beat: 37.25,
            seconds: 18.625,
            tempo: 120.0,
            sig_num: 7,
            sig_den: 8,
            bar_start: 35.0,
            bar_number: 10,
            cycle: Some((32.0, 48.0)),
        }
    }

    #[test]
    fn a_unit_asks_for_the_beat_and_the_tempo() {
        let host = host(&song());
        let (mut beat, mut tempo) = (0.0f64, 0.0f64);
        // SAFETY: valid user data and writable outputs.
        let status = unsafe { host_beat_and_tempo(data(&host), &mut beat, &mut tempo) };
        assert_eq!((status, beat, tempo), (0, 37.25, 120.0));
        // A unit may ask for only one of them.
        // SAFETY: as above; a null output is skipped.
        let status = unsafe { host_beat_and_tempo(data(&host), std::ptr::null_mut(), &mut tempo) };
        assert_eq!(status, 0);
        // Without user data there is nothing to answer from.
        // SAFETY: a null user data is refused.
        assert_ne!(
            unsafe { host_beat_and_tempo(std::ptr::null_mut(), &mut beat, &mut tempo) },
            0
        );
    }

    #[test]
    fn a_unit_asks_for_the_bar_and_the_next_beat() {
        let host = host(&song());
        let (mut to_next, mut num, mut den, mut downbeat) = (0u32, 0.0f32, 0u32, 0.0f64);
        // SAFETY: valid user data and writable outputs.
        let status = unsafe {
            host_musical_time(data(&host), &mut to_next, &mut num, &mut den, &mut downbeat)
        };
        assert_eq!((status, num, den, downbeat), (0, 7.0, 8, 35.0));
        // 4.5 eighth-note beats into the bar: half an eighth (a quarter of a quarter note)
        // is left, which is 0.125 s at 120 BPM: 6000 frames at 48 kHz.
        assert_eq!(to_next, 6000);
    }

    #[test]
    fn a_unit_asks_for_the_transport() {
        let host = host(&song());
        let (mut playing, mut recording, mut changed, mut cycling) = (0u8, 9u8, 9u8, 0u8);
        let (mut sample, mut start, mut end) = (0.0f64, 0.0f64, 0.0f64);
        // SAFETY: valid user data and writable outputs.
        let status = unsafe {
            host_transport2(
                data(&host),
                &mut playing,
                &mut recording,
                &mut changed,
                &mut sample,
                &mut cycling,
                &mut start,
                &mut end,
            )
        };
        assert_eq!(status, 0);
        assert_eq!((playing, recording, cycling), (1, 0, 1));
        assert_eq!((sample, start, end), (894_000.0, 32.0, 48.0));
        // The first time it asks, it is told nothing changed; asking again changes nothing.
        assert_eq!(changed, 0);
        // SAFETY: as above, the older callback without `recording`.
        unsafe {
            host_transport(
                data(&host),
                &mut playing,
                &mut changed,
                &mut sample,
                &mut cycling,
                &mut start,
                &mut end,
            )
        };
        assert_eq!(changed, 0);
        // The song stops: the unit is told the transport changed, once.
        host.position.write(&crate::SongPosition::default());
        // SAFETY: as above.
        unsafe {
            host_transport(
                data(&host),
                &mut playing,
                &mut changed,
                &mut sample,
                &mut cycling,
                &mut start,
                &mut end,
            )
        };
        assert_eq!((playing, changed, cycling), (0, 1, 0));
        // SAFETY: as above.
        unsafe {
            host_transport(
                data(&host),
                &mut playing,
                &mut changed,
                &mut sample,
                &mut cycling,
                &mut start,
                &mut end,
            )
        };
        assert_eq!(changed, 0);
    }
}
