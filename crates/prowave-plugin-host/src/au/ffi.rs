//! The C declarations of AudioToolbox and Core Foundation the host calls, written out here
//! (no SDK is linked), and the constants of the properties it uses.

use std::ffi::c_void;

pub(super) type OsStatus = i32;
pub(super) type Component = *mut c_void;
pub(super) type Unit = *mut c_void;
pub(super) type CfRef = *const c_void;

pub(super) const TYPE_EFFECT: u32 = fourcc(b"aufx");
pub(super) const TYPE_MUSIC_EFFECT: u32 = fourcc(b"aumf");
pub(super) const TYPE_INSTRUMENT: u32 = fourcc(b"aumu");
pub(super) const FORMAT_LPCM: u32 = fourcc(b"lpcm");
/// Float, packed, one buffer for each channel.
pub(super) const FORMAT_FLAGS: u32 = 1 | 8 | 32;

pub(super) const SCOPE_GLOBAL: u32 = 0;
pub(super) const SCOPE_INPUT: u32 = 1;
pub(super) const SCOPE_OUTPUT: u32 = 2;

pub(super) const PROP_CLASS_INFO: u32 = 0;
pub(super) const PROP_PARAMETER_LIST: u32 = 3;
pub(super) const PROP_PARAMETER_INFO: u32 = 4;
pub(super) const PROP_STREAM_FORMAT: u32 = 8;
pub(super) const PROP_LATENCY: u32 = 12;
pub(super) const PROP_MAX_FRAMES: u32 = 14;
pub(super) const PROP_RENDER_CALLBACK: u32 = 23;
pub(super) const PROP_HOST_CALLBACKS: u32 = 27;
pub(super) const PROP_COCOA_UI: u32 = 31;

pub(super) const PARAM_CF_NAME_RELEASE: u32 = 1 << 4;
pub(super) const PARAM_HAS_CF_NAME: u32 = 1 << 27;
pub(super) const PARAM_IS_WRITABLE: u32 = 1 << 31;

pub(super) const TIME_SAMPLE_VALID: u32 = 1;
pub(super) const CF_UTF8: u32 = 0x0800_0100;
pub(super) const PLIST_BINARY: isize = 200;
/// The largest state read back from a project (64 MiB).
pub(super) const MAX_STATE: usize = 64 * 1024 * 1024;

pub(super) const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Description {
    pub(super) kind: u32,
    pub(super) sub_kind: u32,
    pub(super) manufacturer: u32,
    pub(super) flags: u32,
    pub(super) flags_mask: u32,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct StreamFormat {
    pub(super) sample_rate: f64,
    pub(super) format_id: u32,
    pub(super) format_flags: u32,
    pub(super) bytes_per_packet: u32,
    pub(super) frames_per_packet: u32,
    pub(super) bytes_per_frame: u32,
    pub(super) channels: u32,
    pub(super) bits_per_channel: u32,
    pub(super) reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Buffer {
    pub(super) channels: u32,
    pub(super) byte_size: u32,
    pub(super) data: *mut c_void,
}

/// An `AudioBufferList` of two buffers (stereo, not interleaved).
#[repr(C)]
pub(super) struct BufferList {
    pub(super) count: u32,
    pub(super) buffers: [Buffer; 2],
}

/// `AudioTimeStamp`: only the sample time is used; the rest is zero.
#[repr(C)]
pub(super) struct TimeStamp {
    pub(super) sample_time: f64,
    pub(super) host_time: u64,
    pub(super) rate_scalar: f64,
    pub(super) word_clock_time: u64,
    pub(super) smpte: [u8; 24],
    pub(super) flags: u32,
    pub(super) reserved: u32,
}

#[repr(C)]
pub(super) struct RenderCallback {
    pub(super) proc_: unsafe extern "C" fn(
        *mut c_void,
        *mut u32,
        *const TimeStamp,
        u32,
        u32,
        *mut BufferList,
    ) -> OsStatus,
    pub(super) refcon: *mut c_void,
}

#[repr(C)]
pub(super) struct RawParam {
    pub(super) name: [u8; 52],
    pub(super) unit_name: CfRef,
    pub(super) clump: u32,
    pub(super) cf_name: CfRef,
    pub(super) unit: u32,
    pub(super) min: f32,
    pub(super) max: f32,
    pub(super) default: f32,
    pub(super) flags: u32,
}

// AUGenericView, the system's view for a unit that has none of its own.
#[link(name = "CoreAudioKit", kind = "framework")]
extern "C" {}

#[link(name = "AudioToolbox", kind = "framework")]
extern "C" {
    pub(super) fn AudioComponentFindNext(after: Component, desc: *const Description) -> Component;
    pub(super) fn AudioComponentGetDescription(
        component: Component,
        out: *mut Description,
    ) -> OsStatus;
    pub(super) fn AudioComponentCopyName(component: Component, out: *mut CfRef) -> OsStatus;
    pub(super) fn AudioComponentInstanceNew(component: Component, out: *mut Unit) -> OsStatus;
    pub(super) fn AudioComponentInstanceDispose(unit: Unit) -> OsStatus;
    pub(super) fn AudioUnitInitialize(unit: Unit) -> OsStatus;
    pub(super) fn AudioUnitUninitialize(unit: Unit) -> OsStatus;
    pub(super) fn AudioUnitReset(unit: Unit, scope: u32, element: u32) -> OsStatus;
    pub(super) fn AudioUnitGetPropertyInfo(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        size: *mut u32,
        writable: *mut u8,
    ) -> OsStatus;
    pub(super) fn AudioUnitGetProperty(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> OsStatus;
    pub(super) fn AudioUnitSetProperty(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
    ) -> OsStatus;
    pub(super) fn AudioUnitGetParameter(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        value: *mut f32,
    ) -> OsStatus;
    pub(super) fn AudioUnitSetParameter(
        unit: Unit,
        id: u32,
        scope: u32,
        element: u32,
        value: f32,
        offset: u32,
    ) -> OsStatus;
    pub(super) fn MusicDeviceMIDIEvent(
        unit: Unit,
        status: u32,
        data1: u32,
        data2: u32,
        offset: u32,
    ) -> OsStatus;
    pub(super) fn AudioUnitRender(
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
    pub(super) fn CFRelease(object: CfRef);
    pub(super) fn CFStringGetCString(
        string: CfRef,
        buffer: *mut u8,
        size: isize,
        encoding: u32,
    ) -> u8;
    pub(super) fn CFDataCreate(allocator: CfRef, bytes: *const u8, length: isize) -> CfRef;
    pub(super) fn CFDataGetLength(data: CfRef) -> isize;
    pub(super) fn CFDataGetBytePtr(data: CfRef) -> *const u8;
    pub(super) fn CFPropertyListCreateData(
        allocator: CfRef,
        plist: CfRef,
        format: isize,
        options: usize,
        error: *mut CfRef,
    ) -> CfRef;
    pub(super) fn CFPropertyListCreateWithData(
        allocator: CfRef,
        data: CfRef,
        options: usize,
        format: *mut isize,
        error: *mut CfRef,
    ) -> CfRef;
}
