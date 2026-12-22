//! The host callbacks a unit asks for the tempo, the musical position and the transport.

use super::ffi::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

/// `HostCallbackInfo`: how a unit asks the host for the tempo, the musical position and the
/// transport (`kAudioUnitProperty_HostCallbacks`). Callbacks a unit may not call are null.
#[repr(C)]
pub(super) struct HostCallbacks {
    pub(super) host_data: *mut c_void,
    pub(super) beat_and_tempo:
        Option<unsafe extern "C" fn(*mut c_void, *mut f64, *mut f64) -> OsStatus>,
    pub(super) musical_time: Option<
        unsafe extern "C" fn(*mut c_void, *mut u32, *mut f32, *mut u32, *mut f64) -> OsStatus,
    >,
    pub(super) transport: Option<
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
    pub(super) transport2: Option<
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
pub(super) struct HostState {
    pub(super) position: crate::song_position::SharedPosition,
    pub(super) rate: f64,
    /// The playing and recording flags as last reported, plus one when it has been asked.
    pub(super) reported: AtomicU32,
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

pub(super) unsafe extern "C" fn host_beat_and_tempo(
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

pub(super) unsafe extern "C" fn host_musical_time(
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

pub(super) unsafe extern "C" fn host_transport(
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

pub(super) unsafe extern "C" fn host_transport2(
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

#[cfg(test)]
mod host_callback_tests {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::AtomicU32;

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
