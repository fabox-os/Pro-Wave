//! Isolated VST3 instrument transport. One exclusive processor, MIDI and parameter events in
//! shared memory; state requests are serialized on the child's owning thread, never concurrently
//! with processing. A late/crashed instrument is silenced for the remainder of this instance:
//! dropping an individual MIDI event could otherwise leave a note stuck.
use super::*;
use crate::{
    InstrumentBlockError, InstrumentControlEvent, InstrumentControlKind, InstrumentNoteEvent,
    InstrumentNoteKind, SongPosition, MAX_INSTRUMENT_CONTROLS, MAX_INSTRUMENT_EVENTS,
};

/// Desktop 64-bit experimental process-isolated instrument. Loading/state calls off RT only;
/// audio processing has a bounded wait. No unrelated process or network isolation is implied.
pub struct SandboxedVst3Instrument {
    remote: Arc<Remote>,
    block: usize,
    offline: bool,
}
impl SandboxedVst3Instrument {
    pub fn load(info: &PluginInfo, rate: f64, block: usize, program: &Path) -> Result<Self, Error> {
        if !matches!(info.format, crate::Format::Vst3 | crate::Format::Clap)
            || !rate.is_finite()
            || !(8000.0..=384000.0).contains(&rate)
            || !(1..=MAX_BLOCK).contains(&block)
        {
            return Err(Error::Refused("invalid isolated instrument configuration"));
        }
        Remote::start_kind(info, rate, block, program, true).map(|remote| Self {
            remote,
            block,
            offline: false,
        })
    }
    pub fn parameters(&self) -> Vec<ParamInfo> {
        self.remote.params().to_vec()
    }
    pub fn parameter(&self, index: usize) -> f32 {
        self.remote.param(index)
    }
    pub fn latency_samples(&self) -> usize {
        self.remote.latency_samples()
    }
    pub fn crashed(&self) -> bool {
        self.remote.crashed()
    }
    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }
    fn answer(&self, request: &str) -> Option<String> {
        let result = self.remote.send_instrument(request);
        if result.is_none() {
            self.remote.mirror.dead.store(true, Ordering::Release);
        }
        result
    }
    pub fn load_state(&mut self, state: &[u8]) -> bool {
        if state.len() > 64 * 1024 * 1024 {
            return false;
        }
        self.answer(&format!("load\t{}", hex(state))).as_deref() == Some("ok")
    }
    pub fn save_state(&self) -> Option<Vec<u8>> {
        unhex(self.answer("save")?.strip_prefix("ok\t")?)
    }
    pub fn configure(&mut self, changes: &[(u32, f32)]) -> bool {
        if changes.len() > MAX_CHANGES
            || changes.iter().any(|(index, value)| {
                *index as usize >= self.remote.params().len()
                    || !value.is_finite()
                    || !(0.0..=1.0).contains(value)
            })
        {
            return false;
        }
        for &(index, value) in changes {
            if self
                .answer(&format!("configure\t{index}\t{value}"))
                .as_deref()
                != Some("ok")
            {
                return false;
            }
        }
        true
    }
    pub fn process(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        self.process_with_parameters(l, r, notes, &[], pos)
    }
    pub fn process_with_parameters(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        changes: &[(u32, f32)],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        self.process_with_controls(l, r, notes, &[], changes, pos)
    }
    pub fn process_with_controls(
        &mut self,
        l: &mut [f32],
        r: &mut [f32],
        notes: &[InstrumentNoteEvent],
        controls: &[InstrumentControlEvent],
        changes: &[(u32, f32)],
        pos: &SongPosition,
    ) -> Result<(), InstrumentBlockError> {
        l.fill(0.);
        r.fill(0.);
        if self.remote.crashed() {
            return Err(InstrumentBlockError::PluginRefused);
        }
        if l.is_empty() || l.len() != r.len() || l.len() > self.block || changes.len() > MAX_CHANGES
        {
            return Err(InstrumentBlockError::InvalidBlock);
        }
        if notes.len() > MAX_INSTRUMENT_EVENTS {
            return Err(InstrumentBlockError::TooManyEvents);
        }
        let mut last = 0;
        for n in notes {
            if n.sample_offset >= l.len() as u32
                || n.channel >= 16
                || n.pitch > 127
                || n.note_id < -1
                || !n.velocity.is_finite()
                || !(0.0..=1.0).contains(&n.velocity)
            {
                return Err(InstrumentBlockError::InvalidNote);
            }
            if n.sample_offset < last {
                return Err(InstrumentBlockError::UnsortedEvents);
            }
            last = n.sample_offset;
        }
        if changes.iter().any(|(i, v)| {
            *i as usize >= self.remote.params().len() || !v.is_finite() || !(0.0..=1.0).contains(v)
        }) {
            return Err(InstrumentBlockError::InvalidBlock);
        }
        if controls.len() > MAX_INSTRUMENT_CONTROLS
            || controls.iter().any(|c| {
                c.channel >= 16
                    || c.sample_offset >= l.len() as u32
                    || !c.value.is_finite()
                    || !(0.0..=1.0).contains(&c.value)
                    || matches!(c.kind,InstrumentControlKind::Cc(n) if n>127)
            })
            || controls
                .windows(2)
                .any(|w| w[0].sample_offset > w[1].sample_offset)
        {
            return Err(InstrumentBlockError::InvalidControl);
        }
        let shared = self.remote.map.get();
        for (n, slot) in notes.iter().zip(&shared.notes) {
            let header = u32::from(n.kind == InstrumentNoteKind::On)
                | (u32::from(n.channel) << 8)
                | (u32::from(n.pitch) << 16)
                | (u32::from(n.live) << 24);
            slot[0].store(header, Ordering::Relaxed);
            slot[1].store(n.sample_offset, Ordering::Relaxed);
            slot[2].store(n.velocity.to_bits(), Ordering::Relaxed);
            slot[3].store(n.note_id as u32, Ordering::Relaxed);
        }
        for (c, slot) in controls.iter().zip(&shared.controls) {
            let kind = match c.kind {
                InstrumentControlKind::Cc(n) => u32::from(n),
                InstrumentControlKind::ChannelPressure => 128,
                InstrumentControlKind::PitchBend => 129,
            };
            slot[0].store(kind | (u32::from(c.channel) << 8), Ordering::Relaxed);
            slot[1].store(c.sample_offset, Ordering::Relaxed);
            slot[2].store(c.value.to_bits(), Ordering::Relaxed);
        }
        shared
            .control_count
            .store(controls.len() as u32, Ordering::Relaxed);
        shared
            .note_count
            .store(notes.len() as u32, Ordering::Relaxed);
        for ((i, v), slot) in changes.iter().zip(&shared.changes) {
            slot[0].store(*i, Ordering::Relaxed);
            slot[1].store(v.to_bits(), Ordering::Relaxed);
        }
        shared
            .change_count
            .store(changes.len() as u32, Ordering::Relaxed);
        for (v, slot) in pos.sanitized().to_words().iter().zip(&shared.position) {
            slot.store(*v, Ordering::Relaxed);
        }
        shared.frames.store(l.len() as u32, Ordering::Relaxed);
        let asked = shared.asked.load(Ordering::Relaxed).wrapping_add(1);
        shared.asked.store(asked, Ordering::Release);
        self.remote.wake.post();
        // Bounded like the existing isolated effect host. On timeout, permanently refuse this
        // instance: no stale note-on/off is ever transmitted after missing a block.
        let timeout = if self.offline {
            OFFLINE_WAIT
        } else {
            Duration::from_millis(8)
        };
        let until = Instant::now() + timeout;
        while shared.done.load(Ordering::Acquire) != asked {
            if self.remote.crashed() || Instant::now() >= until {
                self.remote.mirror.dead.store(true, Ordering::Release);
                return Err(InstrumentBlockError::PluginRefused);
            }
            std::hint::spin_loop();
            std::thread::yield_now();
        }
        if shared.reset.load(Ordering::Acquire) != 0 {
            self.remote.mirror.dead.store(true, Ordering::Release);
            return Err(InstrumentBlockError::PluginRefused);
        }
        for (i, (a, b)) in l.iter_mut().zip(r).enumerate() {
            *a = f32::from_bits(shared.audio[0][i].load(Ordering::Relaxed));
            *b = f32::from_bits(shared.audio[1][i].load(Ordering::Relaxed));
        }
        Ok(())
    }
}

/// Child owns the instance on one thread. Pipe reader wakes the semaphore for off-RT requests;
/// the child handles request and audio block serially, never concurrently accessing state.
pub(super) fn serve(
    info: &PluginInfo,
    rate: f64,
    block: usize,
    map: Map,
    wake: Wake,
    out: Arc<Out>,
) -> ! {
    let mut synth = match crate::ExperimentalInstrument::load(info, rate, block) {
        Ok(s) => s,
        Err(e) => {
            out.line(&format!("r\tfail\t{}", field(&e.to_string())));
            std::process::exit(1);
        }
    };
    fn values(synth: &crate::ExperimentalInstrument, out: &Out) {
        for (i, _) in synth.parameters().iter().enumerate() {
            out.line(&format!("e\tparam\t{i}\t{}", synth.parameter(i)));
        }
        out.line(&format!("e\tlatency\t{}", synth.latency_samples()));
    }
    out.line(&format!("r\tready\t{}\t0", synth.latency_samples()));
    for (i, p) in synth.parameters().iter().enumerate() {
        out.line(&format!(
            "r\tparam\t{}\t{}\t{}",
            p.default,
            synth.parameter(i),
            field(&p.name)
        ));
    }
    out.line("r\tend");
    let wake = Arc::new(wake);
    let reader_wake = wake.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else {
                break;
            };
            if tx.send(line).is_err() {
                break;
            }
            reader_wake.post();
        }
        drop(tx);
        reader_wake.post();
    });
    let shared = map.get();
    let mut l = vec![0.; block];
    let mut r = vec![0.; block];
    let empty = InstrumentNoteEvent {
        kind: InstrumentNoteKind::Off,
        sample_offset: 0,
        channel: 0,
        pitch: 0,
        velocity: 0.,
        note_id: -1,
        live: false,
    };
    let mut controls = [InstrumentControlEvent {
        kind: InstrumentControlKind::Cc(0),
        sample_offset: 0,
        channel: 0,
        value: 0.,
    }; MAX_INSTRUMENT_CONTROLS];
    let mut notes = [empty; MAX_INSTRUMENT_EVENTS];
    let mut changes = [(0, 0.); MAX_CHANGES];
    loop {
        wake.wait();
        if shared.quit.load(Ordering::Acquire) != 0 {
            std::process::exit(0);
        }
        loop {
            match rx.try_recv() {
                Ok(line) => {
                    let mut fields = line.split('\t');
                    match fields.next() {
                        Some("quit") => std::process::exit(0),
                        Some("save") => {
                            if let Some(state) = synth.save_state() {
                                out.line(&format!("r\tok\t{}", hex(&state)));
                            } else {
                                out.line("r\tfail");
                            }
                        }
                        Some("load") => {
                            let ok = fields
                                .next()
                                .and_then(unhex)
                                .is_some_and(|s| synth.load_state(&s));
                            if ok {
                                values(&synth, &out);
                            }
                            out.line(if ok { "r\tok" } else { "r\tfail" });
                        }
                        Some("configure") => {
                            let pair = fields
                                .next()
                                .and_then(|i| i.parse::<u32>().ok())
                                .zip(fields.next().and_then(|v| v.parse::<f32>().ok()));
                            let ok = pair.is_some_and(|v| synth.configure(&[v]));
                            if ok {
                                values(&synth, &out);
                            }
                            out.line(if ok { "r\tok" } else { "r\tfail" });
                        }
                        _ => out.line("r\tfail"),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => std::process::exit(0),
            }
        }
        let asked = shared.asked.load(Ordering::Acquire);
        if asked == shared.done.load(Ordering::Relaxed) {
            continue;
        }
        let count = (shared.note_count.load(Ordering::Relaxed) as usize).min(MAX_INSTRUMENT_EVENTS);
        for (n, slot) in notes[..count].iter_mut().zip(&shared.notes) {
            let h = slot[0].load(Ordering::Relaxed);
            *n = InstrumentNoteEvent {
                kind: if h & 1 == 1 {
                    InstrumentNoteKind::On
                } else {
                    InstrumentNoteKind::Off
                },
                sample_offset: slot[1].load(Ordering::Relaxed),
                channel: (h >> 8) as u8,
                pitch: (h >> 16) as u8,
                velocity: f32::from_bits(slot[2].load(Ordering::Relaxed)),
                note_id: slot[3].load(Ordering::Relaxed) as i32,
                live: h >> 24 != 0,
            };
        }
        let ncontrols =
            (shared.control_count.load(Ordering::Relaxed) as usize).min(MAX_INSTRUMENT_CONTROLS);
        for (c, slot) in controls[..ncontrols].iter_mut().zip(&shared.controls) {
            let h = slot[0].load(Ordering::Relaxed);
            let kind = match h & 255 {
                128 => InstrumentControlKind::ChannelPressure,
                129 => InstrumentControlKind::PitchBend,
                n => InstrumentControlKind::Cc(n as u8),
            };
            *c = InstrumentControlEvent {
                kind,
                channel: (h >> 8) as u8,
                sample_offset: slot[1].load(Ordering::Relaxed),
                value: f32::from_bits(slot[2].load(Ordering::Relaxed)),
            };
        }
        let nchanges = (shared.change_count.load(Ordering::Relaxed) as usize).min(MAX_CHANGES);
        for (v, slot) in changes[..nchanges].iter_mut().zip(&shared.changes) {
            *v = (
                slot[0].load(Ordering::Relaxed),
                f32::from_bits(slot[1].load(Ordering::Relaxed)),
            );
        }
        let mut words = [0; crate::song_position::WORDS];
        for (v, slot) in words.iter_mut().zip(&shared.position) {
            *v = slot.load(Ordering::Relaxed);
        }
        let frames = (shared.frames.load(Ordering::Relaxed) as usize).min(block);
        let ok = synth
            .process_with_controls(
                &mut l[..frames],
                &mut r[..frames],
                &notes[..count],
                &controls[..ncontrols],
                &changes[..nchanges],
                &SongPosition::from_words(words),
            )
            .is_ok();
        if ok {
            for i in 0..frames {
                shared.audio[0][i].store(l[i].to_bits(), Ordering::Relaxed);
                shared.audio[1][i].store(r[i].to_bits(), Ordering::Relaxed);
            }
        } else {
            shared.reset.store(1, Ordering::Relaxed);
        }
        shared.done.store(asked, Ordering::Release);
    }
}
