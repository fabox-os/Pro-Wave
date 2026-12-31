//! Bounded block instrument slot; receives the engine's actual live/timeline note events.
//! One-block latency, like a block effect. All storage is allocated on the UI thread.
use crate::HostPosition;
pub const INSTRUMENT_BLOCK: usize = 64;
pub const MAX_INSTRUMENT_EVENTS: usize = 256;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstrumentEvent {
    pub on: bool,
    pub offset: u32,
    pub pitch: u8,
    pub velocity: u8,
    pub note_id: i32,
    pub live: bool,
}
pub trait BlockInstrument: Send {
    fn set_offline(&mut self, _offline: bool) {}
    fn parameter_defaults(&self) -> Vec<f32> {
        Vec::new()
    }
    fn set_parameter(&mut self, _index: u32, _value: f32) {}
    /// MIDI data at its actual frame in the next fixed block: 0..127 CC, 128 bend, 129 pressure.
    /// Hosts should use only explicit controller assignments exposed by the instrument.
    fn control(&mut self, _number: u8, _value: u16, _offset: u32) {}

    /// Only call while the slot is owned outside the audio engine.
    fn save_state(&mut self) -> Option<Vec<u8>> {
        None
    }
    fn process(
        &mut self,
        events: &[InstrumentEvent],
        left: &mut [f32],
        right: &mut [f32],
        position: &HostPosition,
    );
}
#[derive(Clone, Copy, Default)]
struct Held {
    active: bool,
    pitch: u8,
    id: i32,
    end: f64,
    live: bool,
    released: bool,
    timeout: u32,
}
pub struct InstrumentSlot {
    instrument: Box<dyn BlockInstrument>,
    base: [Option<f32>; 128],
    automated: [Option<f32>; 128],
    notes: [Held; 128],
    events: [InstrumentEvent; MAX_INSTRUMENT_EVENTS],
    count: usize,
    id: i32,
    left: [f32; INSTRUMENT_BLOCK],
    right: [f32; INSTRUMENT_BLOCK],
    pos: usize,
    clock: HostPosition,
    start: HostPosition,
    rate: f32,
    since: u32,
    live_sustain: bool,
    timeline_sustain: bool,
}
impl InstrumentSlot {
    pub fn new(instrument: Box<dyn BlockInstrument>) -> Self {
        let mut base = [None; 128];
        for (dst, value) in base.iter_mut().zip(instrument.parameter_defaults()) {
            *dst = Some(value.clamp(0., 1.));
        }
        Self {
            instrument,
            base,
            automated: [None; 128],
            notes: [Held::default(); 128],
            events: [InstrumentEvent::default(); MAX_INSTRUMENT_EVENTS],
            count: 0,
            id: 0,
            left: [0.; INSTRUMENT_BLOCK],
            right: [0.; INSTRUMENT_BLOCK],
            pos: 0,
            clock: HostPosition::default(),
            start: HostPosition::default(),
            rate: 48000.,
            since: 0,
            live_sustain: false,
            timeline_sustain: false,
        }
    }
    pub(crate) fn set_parameter(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= self.base.len() || !value.is_finite() {
            return;
        }
        let v = value.clamp(0., 1.);
        self.base[i] = Some(v);
        if self.automated[i].is_none() {
            self.instrument.set_parameter(index, v);
        }
    }
    pub(crate) fn automate(&mut self, index: u8, value: f32) {
        let i = index as usize;
        if i >= self.base.len() || self.base[i].is_none() || !value.is_finite() {
            return;
        }
        let v = value.clamp(0., 1.);
        if self.automated[i] != Some(v) {
            self.automated[i] = Some(v);
            self.instrument.set_parameter(u32::from(index), v);
        }
    }
    pub(crate) fn restore_automation(&mut self) {
        for (i, previous) in self.automated.iter_mut().enumerate() {
            if previous.take().is_some() {
                if let Some(v) = self.base[i] {
                    self.instrument.set_parameter(i as u32, v);
                }
            }
        }
    }
    /// Only call after the engine has transferred slot ownership back to the UI.
    pub fn save_state(&mut self) -> Option<Vec<u8>> {
        self.instrument.save_state()
    }
    pub(crate) fn set_offline(&mut self, offline: bool) {
        self.instrument.set_offline(offline);
    }
    pub(crate) fn set_clock(&mut self, clock: &HostPosition, rate: f32) {
        self.clock = *clock;
        self.rate = rate;
        self.since = 0;
    }
    pub(crate) fn note_on(&mut self, pitch: u8, vel: u8, end: f64, live: bool) {
        let active = self.notes.iter().filter(|n| n.active).count();
        // Reserve room for every active note's off, including the newly started one.
        if self.count + active + 2 > MAX_INSTRUMENT_EVENTS {
            return;
        }
        let Some(i) = self.notes.iter().position(|n| !n.active) else {
            return;
        };
        self.id = self.id.checked_add(1).unwrap_or(1);
        self.notes[i] = Held {
            active: true,
            pitch,
            id: self.id,
            end,
            live,
            released: false,
            timeout: (self.rate * 30.) as u32,
        };
        self.events[self.count] = InstrumentEvent {
            on: true,
            offset: self.pos as u32,
            pitch,
            velocity: vel,
            note_id: self.id,
            live,
        };
        self.count += 1;
    }
    pub(crate) fn live_off(&mut self, pitch: u8) {
        for n in self
            .notes
            .iter_mut()
            .filter(|n| n.active && n.live && n.pitch == pitch)
        {
            n.released = true;
        }
    }
    /// Route controllers at the current block offset, without allocation. Merge the two
    /// pedal owners so transport stop never cuts a pedal the performer is physically holding.
    pub(crate) fn control(&mut self, number: u8, value: u16, live: bool) {
        if number > 129 {
            return;
        }
        let value = value.min(if number == 128 { 16383 } else { 127 });
        if matches!(number, 120 | 123) {
            // Channel-mode panic releases owned notes, even if the VST3 has no declared CC
            // mapping. Do not cut notes/pedal of the other (timeline/live) owner.
            for note in self.notes.iter_mut().filter(|n| n.active && n.live == live) {
                note.released = true;
            }
            self.control(64, 0, live);
            return;
        }
        if number == 64 {
            if live {
                self.live_sustain = value >= 64;
            } else {
                self.timeline_sustain = value >= 64;
            }
            if value < 64 && (self.live_sustain || self.timeline_sustain) {
                return;
            }
        }
        self.instrument.control(number, value, self.pos as u32);
    }

    pub(crate) fn snapshot_stop(&mut self) {
        if self.live_sustain || self.timeline_sustain {
            self.live_sustain = false;
            self.timeline_sustain = false;
            self.instrument.control(64, 0, self.pos as u32);
        }
        for n in self.notes.iter_mut().filter(|n| n.active) {
            n.released = true;
        }
        self.left.fill(0.);
        self.right.fill(0.);
    }
    pub(crate) fn kill_timeline(&mut self) {
        if std::mem::replace(&mut self.timeline_sustain, false) && !self.live_sustain {
            self.instrument.control(64, 0, self.pos as u32);
        }
        for n in self.notes.iter_mut().filter(|n| n.active && !n.live) {
            n.released = true;
        }
    }
    pub(crate) fn render(&mut self, beat: f64, playing: bool) -> (f32, f32) {
        if self.pos == 0 {
            self.start = self.clock.advanced(self.since, self.rate);
        }
        for n in self.notes.iter_mut().filter(|n| n.active) {
            if n.live {
                n.timeout = n.timeout.saturating_sub(1);
            }
            if n.released || (n.live && n.timeout == 0) || (!n.live && (!playing || beat >= n.end))
            {
                // Capacity is reserved by note_on and no other path inserts events.
                self.events[self.count] = InstrumentEvent {
                    on: false,
                    offset: self.pos as u32,
                    pitch: n.pitch,
                    velocity: 0,
                    note_id: n.id,
                    live: n.live,
                };
                self.count += 1;
                n.active = false;
            }
        }
        let out = (self.left[self.pos], self.right[self.pos]);
        self.pos += 1;
        self.since = self.since.saturating_add(1);
        if self.pos == INSTRUMENT_BLOCK {
            self.left.fill(0.);
            self.right.fill(0.);
            self.instrument.process(
                &self.events[..self.count],
                &mut self.left,
                &mut self.right,
                &self.start,
            );
            self.count = 0;
            self.pos = 0;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeline_and_live_pedals_have_independent_ownership_and_snapshot_releases_both() {
        use std::sync::{
            atomic::{AtomicU32, AtomicUsize, Ordering},
            Arc,
        };
        struct Pedal(Arc<([AtomicU32; 8], AtomicUsize)>);
        impl BlockInstrument for Pedal {
            fn control(&mut self, n: u8, v: u16, offset: u32) {
                assert_eq!(n, 64);
                let i = self.0 .1.fetch_add(1, Ordering::Relaxed);
                self.0 .0[i].store((u32::from(v) << 8) | offset, Ordering::Relaxed);
            }
            fn process(
                &mut self,
                _: &[InstrumentEvent],
                l: &mut [f32],
                r: &mut [f32],
                _: &HostPosition,
            ) {
                l.fill(0.);
                r.fill(0.);
            }
        }
        let log = Arc::new((
            std::array::from_fn(|_| AtomicU32::new(0)),
            AtomicUsize::new(0),
        ));
        let mut slot = InstrumentSlot::new(Box::new(Pedal(log.clone())));
        slot.control(64, 127, true);
        for _ in 0..10 {
            slot.render(0., true);
        }
        slot.control(64, 127, false);
        slot.kill_timeline();
        assert_eq!(
            log.1.load(Ordering::Relaxed),
            2,
            "live sustain remains active"
        );
        slot.control(64, 0, true);
        assert_eq!(
            log.0[2].load(Ordering::Relaxed),
            10,
            "actual release offset retained"
        );
        slot.control(64, 127, false);
        slot.snapshot_stop();
        assert_eq!(log.1.load(Ordering::Relaxed), 5);
        assert_eq!(log.0[4].load(Ordering::Relaxed), 10);
    }

    #[test]
    fn channel_mode_panic_releases_only_notes_of_its_origin() {
        let mut slot = InstrumentSlot::new(Box::new(Probe { held: 0 }));
        slot.note_on(60, 100, 4., false);
        slot.note_on(62, 100, 4., true);
        slot.control(123, 0, false);
        slot.render(0., true);
        assert!(slot.notes.iter().any(|n| n.active && n.live));
        assert!(!slot.notes.iter().any(|n| n.active && !n.live));
        slot.control(120, 0, true);
        slot.render(0., true);
        assert!(!slot.notes.iter().any(|n| n.active));
    }
    struct Probe {
        held: i32,
    }
    impl BlockInstrument for Probe {
        fn process(
            &mut self,
            events: &[InstrumentEvent],
            left: &mut [f32],
            right: &mut [f32],
            _: &HostPosition,
        ) {
            let mut events = events.iter().peekable();
            for i in 0..left.len() {
                while events.peek().is_some_and(|e| e.offset == i as u32) {
                    if let Some(e) = events.next() {
                        self.held += if e.on { 1 } else { -1 };
                    }
                }
                left[i] = self.held as f32;
                right[i] = left[i];
            }
        }
    }
    #[test]
    fn live_and_timeline_notes_and_dense_batches_do_not_allocate_or_stick() {
        let mut slot = InstrumentSlot::new(Box::new(Probe { held: 0 }));
        assert_no_alloc::assert_no_alloc(|| {
            for p in 0..128 {
                slot.note_on(p, 100, 10., true);
            }
            // Every accepted note has a reserved note-off slot, even in one block.
            for p in 0..128 {
                slot.live_off(p);
            }
            for _ in 0..(2 * INSTRUMENT_BLOCK) {
                assert_eq!(slot.render(0., false), (0., 0.));
            }
            slot.note_on(60, 100, 1., false);
            for _ in 0..INSTRUMENT_BLOCK {
                slot.render(0., true);
            }
            assert_eq!(slot.render(0., true), (1., 1.));
            slot.kill_timeline();
            for _ in 0..(2 * INSTRUMENT_BLOCK) {
                slot.render(0., false);
            }
            assert_eq!(slot.render(0., false), (0., 0.));
        });
    }
    struct Gain(f32);
    impl BlockInstrument for Gain {
        fn parameter_defaults(&self) -> Vec<f32> {
            vec![self.0]
        }
        fn set_parameter(&mut self, index: u32, value: f32) {
            if index == 0 {
                self.0 = value;
            }
        }
        fn process(
            &mut self,
            _: &[InstrumentEvent],
            left: &mut [f32],
            right: &mut [f32],
            _: &HostPosition,
        ) {
            left.fill(self.0);
            right.fill(self.0);
        }
    }
    #[test]
    fn live_manual_base_and_automation_values_are_separate_and_realtime_safe() {
        let mut slot = InstrumentSlot::new(Box::new(Gain(0.5)));
        assert_no_alloc::assert_no_alloc(|| {
            slot.automate(0, 0.25);
            for _ in 0..INSTRUMENT_BLOCK {
                slot.render(0., true);
            }
            assert_eq!(slot.render(0., true), (0.25, 0.25));
            slot.set_parameter(0, 0.75); // manual base changes without overriding the Read lane
            for _ in 0..INSTRUMENT_BLOCK {
                slot.render(0., true);
            }
            assert_eq!(slot.render(0., true), (0.25, 0.25));
            slot.restore_automation();
            for _ in 0..INSTRUMENT_BLOCK {
                slot.render(0., true);
            }
            assert_eq!(slot.render(0., true), (0.75, 0.75));
            slot.automate(255, 1.);
            slot.automate(0, f32::NAN);
        });
    }
}
