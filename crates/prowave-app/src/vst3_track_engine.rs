//! User-approved experimental VST3i instrument loader and realtime adapter. DSO loading and
//! destruction of rejected/retired instances stay off the audio callback.
use crate::model::{Project, TrackKind, Vst3InstrumentUse};
use prowave_engine::{Command, Engine, InstrumentSlot, MAX_TRACKS};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Spec {
    instrument: Vst3InstrumentUse,
    channel: u8,
}

struct Built {
    slot: Box<InstrumentSlot>,
    latency: usize,
    defaults: Vec<f32>,
    failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

struct Job {
    spec: Spec,
    revision: u64,
    rx: Option<Receiver<Result<Built, String>>>,
    failed: bool,
}

struct Active {
    spec: Spec,
    latency: usize,
    defaults: Vec<f32>,
    failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    reported_failure: bool,
    approval_revision: u64,
}

struct Snapshot {
    index: usize,
    token: u64,
    spec: Spec,
    rev: u64,
    started: std::time::Instant,
}
#[derive(Default)]
pub struct Vst3Tracks {
    jobs: Vec<Option<Job>>,
    active: Vec<Option<Active>>,
    notice: Option<String>,
    reset: bool,
    snapshot: Option<Snapshot>,
    serial: u64,
    block_revision: u64,
    #[cfg(test)]
    approved_fixture: Option<Vst3InstrumentUse>,
}

impl Vst3Tracks {
    pub fn reset(&mut self) {
        self.jobs.clear();
        self.reset = true;
    }

    pub fn latency(&self, index: usize) -> usize {
        self.active
            .get(index)
            .and_then(Option::as_ref)
            .map_or(0, |a| a.latency)
    }

    #[cfg(all(test, target_os = "linux", target_pointer_width = "64"))]
    pub(crate) fn approve_fixture_for_test(&mut self, instrument: Vst3InstrumentUse) {
        self.approved_fixture = Some(instrument);
        self.jobs.clear();
    }

    /// Offline export cannot silently substitute a native fallback or silence for a VST3i
    /// whose requested instance failed to load, is missing, or failed during processing.
    pub fn offline_failure(&self, p: &Project) -> Option<String> {
        for (index, t) in p.tracks.iter().enumerate() {
            let Some(want) = t
                .vst3_instrument
                .as_ref()
                .filter(|_| t.kind == TrackKind::Instrument)
            else {
                continue;
            };
            if self
                .jobs
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|job| job.failed)
            {
                return Some(format!(
                    "{} instrument '{}' on track '{}' failed to load",
                    want.host_format().name(),
                    want.name,
                    t.name
                ));
            }
            match self.active.get(index).and_then(Option::as_ref) {
                Some(active)
                    if active.spec.instrument.format == want.format
                        && active.spec.instrument.path == want.path
                        && active.spec.instrument.class_id == want.class_id =>
                {
                    if active.failed.load(std::sync::atomic::Ordering::Acquire) {
                        return Some(format!(
                            "{} instrument '{}' on track '{}' failed during rendering",
                            want.host_format().name(),
                            want.name,
                            t.name
                        ));
                    }
                }
                _ => {
                    return Some(format!(
                        "{} instrument '{}' on track '{}' was not loaded",
                        want.host_format().name(),
                        want.name,
                        t.name
                    ))
                }
            }
        }
        None
    }

    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn request_snapshot(&mut self, p: &Project, engine: &mut Engine, index: usize) -> bool {
        if p.playing || p.recording || self.snapshot.is_some() {
            return false;
        }
        let Some(active) = self.active.get(index).and_then(Option::as_ref) else {
            return false;
        };
        let Some(t) = p.tracks.get(index) else {
            return false;
        };
        if t.vst3_instrument.as_ref() != Some(&active.spec.instrument)
            || crate::hosted_plugins::library_blocked(
                active.spec.instrument.plugin_info().format,
                std::path::Path::new(&active.spec.instrument.path),
            )
        {
            return false;
        }
        self.serial = self.serial.wrapping_add(1).max(1);
        if !engine.request_instrument_snapshot(index as u16, self.serial) {
            return false;
        }
        self.snapshot = Some(Snapshot {
            index,
            token: self.serial,
            spec: active.spec.clone(),
            rev: p.song_rev,
            started: std::time::Instant::now(),
        });
        true
    }
    pub fn snapshot_pending(&self) -> bool {
        self.snapshot.is_some()
    }
    pub fn poll_snapshot(
        &mut self,
        p: &mut Project,
        engine: &mut Engine,
    ) -> Option<Result<(), String>> {
        let snap = self.snapshot.as_ref()?;
        let valid = !self.reset
            && !p.playing
            && !p.recording
            && !crate::hosted_plugins::library_blocked(
                snap.spec.instrument.plugin_info().format,
                std::path::Path::new(&snap.spec.instrument.path),
            )
            && p.song_rev == snap.rev
            && p.tracks
                .get(snap.index)
                .is_some_and(|t| t.vst3_instrument.as_ref() == Some(&snap.spec.instrument));
        if !valid || snap.started.elapsed() > std::time::Duration::from_secs(3) {
            engine.cancel_instrument_snapshot(snap.token);
            self.active[snap.index] = None;
            self.snapshot = None;
            return Some(Err(
                "VST3 snapshot cancelled; instrument will be restored by normal sync".into(),
            ));
        }
        let slot = engine.take_instrument_snapshot(snap.token)?;
        let index = snap.index;
        self.snapshot = None;
        let Some(mut slot) = slot else {
            return Some(Err("VST3 snapshot refused by engine".into()));
        };
        // Exclusively owned off the audio callback. Like all in-process native plug-ins,
        // a misbehaving component can hang here; no snapshot is permitted during playback.
        let state = slot
            .save_state()
            .filter(|s| s.len() <= prowave_project::Vst3InstrumentDoc::MAX_STATE_BYTES)
            .map(|s| s.iter().map(|b| format!("{b:02x}")).collect::<String>());
        if !engine.send(Command::SetTrackInstrument {
            track: index as u16,
            instrument: Some(slot),
        }) {
            self.active[index] = None;
            return Some(Err("VST3 snapshot reattach queued for reload".into()));
        }
        if let Some(state) = state {
            if let Some(i) = p.tracks[index].vst3_instrument.as_mut() {
                i.state_hex = state;
                if let Some(a) = self.active[index].as_mut() {
                    a.spec.instrument = i.clone();
                }
                p.song_rev = p.song_rev.wrapping_add(1);
                return Some(Ok(()));
            }
        }
        Some(Err("VST3 instrument did not return a bounded state".into()))
    }
    /// Returns false while a load/engine command remains pending; offline bounce uses the
    /// same settling path. A refused plug-in leaves the normal native source audible.
    pub fn sync(&mut self, p: &Project, engine: &mut Engine) -> bool {
        let n = p.tracks.len().min(MAX_TRACKS).max(self.active.len());
        self.active.resize_with(n, || None);
        self.jobs.resize_with(n, || None);
        if self.reset {
            if let Some(snapshot) = self.snapshot.take() {
                engine.cancel_instrument_snapshot(snapshot.token);
            }
            for (i, active) in self.active.iter_mut().enumerate() {
                if active.is_some() {
                    if !engine.send(Command::SetTrackInstrument {
                        track: i as u16,
                        instrument: None,
                    }) {
                        return false;
                    }
                    *active = None;
                }
            }
            self.reset = false;
        }
        let block_revision = crate::hosted_plugins::revision();
        let block_changed = self.block_revision != block_revision;
        let approval_revision = crate::vst3_track_ui::approval_revision();
        let revision = approval_revision.wrapping_add(block_revision);
        let sr = engine.sample_rate();
        let mut settled = true;
        for i in 0..n {
            if self.snapshot.as_ref().is_some_and(|snap| snap.index == i) {
                settled = false;
                continue;
            }
            let desired = p
                .tracks
                .get(i)
                .filter(|t| t.kind == TrackKind::Instrument)
                .and_then(|t| {
                    t.vst3_instrument
                        .as_ref()
                        .map(|instrument| (instrument, t.midi_channel.clamp(1, 16) - 1))
                });
            // State can be hundreds of kilobytes: do not clone it every UI frame for an
            // already-active instrument. Only a changed selection/state needs a new worker.
            if let Some((instrument, channel)) = desired {
                if let Some(active) = self.active[i].as_mut().filter(|a| {
                    (!block_changed
                        || !crate::hosted_plugins::library_blocked(
                            instrument.plugin_info().format,
                            std::path::Path::new(&instrument.path),
                        ))
                        && !(a.failed.load(std::sync::atomic::Ordering::Relaxed)
                            && a.approval_revision != approval_revision)
                        && a.spec.channel == channel
                        && a.spec.instrument.format == instrument.format
                        && a.spec.instrument.path == instrument.path
                        && a.spec.instrument.class_id == instrument.class_id
                        && a.spec.instrument.state_hex == instrument.state_hex
                }) {
                    if active.failed.load(std::sync::atomic::Ordering::Relaxed)
                        && !active.reported_failure
                    {
                        self.notice = Some(format!(
                            "{} · {}: processing failed; instrument is silent",
                            instrument.format_label(),
                            instrument.name
                        ));
                        active.reported_failure = true;
                    }
                    if active.spec.instrument.parameters != instrument.parameters {
                        let old = &active.spec.instrument.parameters;
                        let new = &instrument.parameters;
                        for &(index, value) in new {
                            if old
                                .iter()
                                .find(|(i, _)| *i == index)
                                .is_none_or(|(_, v)| *v != value)
                                && (index as usize) < active.defaults.len()
                                && !engine.send(Command::SetTrackInstrumentParameter {
                                    track: i as u16,
                                    index,
                                    value: (value.min(1_000_000) as f32) / 1_000_000.,
                                })
                            {
                                return false;
                            }
                        }
                        for &(index, _) in old {
                            if !new.iter().any(|(i, _)| *i == index) {
                                if let Some(&value) = active.defaults.get(index as usize) {
                                    if !engine.send(Command::SetTrackInstrumentParameter {
                                        track: i as u16,
                                        index,
                                        value,
                                    }) {
                                        return false;
                                    }
                                }
                            }
                        }
                        active.spec.instrument.parameters = new.clone();
                    }
                    if active.spec.instrument.parameter_info != instrument.parameter_info {
                        active.spec.instrument.parameter_info = instrument.parameter_info.clone();
                    }
                    if active.spec.instrument.name != instrument.name {
                        active.spec.instrument.name = instrument.name.clone();
                    }
                    self.jobs[i] = None;
                    continue;
                }
            }
            let want = desired.map(|(instrument, channel)| Spec {
                instrument: instrument.clone(),
                channel,
            });
            if self.active[i].is_some() {
                if !engine.send(Command::SetTrackInstrument {
                    track: i as u16,
                    instrument: None,
                }) {
                    return false;
                }
                self.active[i] = None;
            }
            let Some(want) = want else {
                self.jobs[i] = None;
                continue;
            };
            let keep = self.jobs[i]
                .as_ref()
                .is_some_and(|job| job.spec == want && !(job.failed && job.revision != revision));
            if !keep {
                let name = want.instrument.name.clone();
                let format = want.instrument.format_label();
                #[cfg(test)]
                let approved_fixture = self.approved_fixture.as_ref() == Some(&want.instrument);
                #[cfg(not(test))]
                let approved_fixture = false;
                #[cfg(test)]
                let approved =
                    approved_fixture || crate::vst3_track_ui::is_approved(&want.instrument);
                #[cfg(not(test))]
                let approved = true; // bounded binary hash verification is done on loader thread

                if approved {
                    let desired = want.clone();
                    let (tx, rx) = mpsc::channel();
                    let ok = std::thread::Builder::new()
                        .name("prowave-vst3i-load".into())
                        .spawn(move || {
                            let _ = tx.send(build(&desired, sr, approved_fixture));
                        })
                        .is_ok();
                    self.jobs[i] = Some(Job {
                        spec: want.clone(),
                        revision,
                        rx: ok.then_some(rx),
                        failed: !ok,
                    });
                    if ok {
                        self.notice =
                            Some(format!("{format} · {} {name}", crate::i18n::tr("Loading…")));
                    } else {
                        self.notice = Some(format!("{format} · {name}: loader could not start"));
                    }
                } else {
                    self.jobs[i] = Some(Job {
                        spec: want.clone(),
                        revision,
                        rx: None,
                        failed: true,
                    });
                    self.notice = Some(format!(
                        "{format} · {name}: {}",
                        if want.instrument.format == "clap" {
                            crate::i18n::tr("Reactivate CLAP instrument…")
                        } else {
                            crate::i18n::tr("Validate and activate VST3 instrument")
                        }
                    ));
                }
            }
            let Some(job) = self.jobs[i].as_mut() else {
                continue;
            };
            if job.failed {
                continue;
            }
            let result = match job.rx.as_ref().map(Receiver::try_recv) {
                Some(Ok(result)) => Some(result),
                Some(Err(TryRecvError::Disconnected)) => {
                    Some(Err("instrument loader disconnected".into()))
                }
                _ => None,
            };
            let Some(result) = result else {
                settled = false;
                continue;
            };
            job.rx = None;
            match result {
                Ok(built) => {
                    if crate::hosted_plugins::library_blocked(
                        want.instrument.plugin_info().format,
                        std::path::Path::new(&want.instrument.path),
                    ) {
                        job.failed = true;
                        self.notice = Some(format!(
                            "{} instrument library is blocked",
                            want.instrument.host_format().name()
                        ));
                        continue;
                    }
                    let latency = built.latency;
                    if !engine.send(Command::SetTrackInstrument {
                        track: i as u16,
                        instrument: Some(built.slot),
                    }) {
                        // A rejected command owns/drops its slot here; rebuild on a subsequent frame.
                        self.jobs[i] = None;
                        settled = false;
                        continue;
                    }
                    self.notice = Some(format!(
                        "{} · {} ✓",
                        want.instrument.format_label(),
                        want.instrument.name
                    ));
                    self.active[i] = Some(Active {
                        spec: want,
                        latency,
                        defaults: built.defaults,
                        failed: built.failed,
                        reported_failure: false,
                        approval_revision,
                    });
                    self.jobs[i] = None;
                }
                Err(error) => {
                    job.failed = true;
                    self.notice = Some(format!(
                        "{} · {}: {error}",
                        want.instrument.format_label(),
                        want.instrument.name
                    ));
                }
            }
        }
        self.block_revision = block_revision;
        settled
    }
}

#[cfg(all(any(unix, windows), target_pointer_width = "64", not(test)))]
type InstrumentHost = prowave_plugin_host::SandboxedVst3Instrument;
// Unit-test executable does not dispatch child host commands. The native sandbox integration
// suite separately exercises the real child process on Windows, macOS and Linux.
#[cfg(all(target_pointer_width = "64", any(not(any(unix, windows)), test)))]
type InstrumentHost = prowave_plugin_host::ExperimentalInstrument;
#[cfg(target_pointer_width = "64")]
struct Adapter {
    host: InstrumentHost,
    failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    channel: u8,
    notes: [prowave_plugin_host::InstrumentNoteEvent; prowave_plugin_host::MAX_INSTRUMENT_EVENTS],
    controls:
        [prowave_plugin_host::InstrumentControlEvent; prowave_plugin_host::MAX_INSTRUMENT_CONTROLS],
    control_count: usize,
    pending: [(u32, f32); 128],
    pending_count: usize,
}

#[cfg(target_pointer_width = "64")]
impl prowave_engine::BlockInstrument for Adapter {
    fn control(&mut self, number: u8, value: u16, offset: u32) {
        use prowave_plugin_host::{InstrumentControlEvent, InstrumentControlKind};
        let kind = match number {
            0..=127 => InstrumentControlKind::Cc(number),
            128 => InstrumentControlKind::PitchBend,
            129 => InstrumentControlKind::ChannelPressure,
            _ => return,
        };
        let value = if number == 128 {
            f32::from(value.min(16383)) / 16383.
        } else {
            f32::from(value.min(127)) / 127.
        };
        if self.control_count == self.controls.len() {
            // Keep the most recent value of a controller; never append an out-of-order offset.
            let replace = self
                .controls
                .iter()
                .position(|c| c.kind == kind && c.channel == self.channel)
                .or_else(|| {
                    if number == 64 && value == 0. {
                        self.controls.iter().position(|c| {
                            !matches!(c.kind, InstrumentControlKind::Cc(64)) || c.value > 0.
                        })
                    } else {
                        None
                    }
                });
            let Some(index) = replace else {
                return;
            };
            self.controls
                .copy_within(index + 1..self.control_count, index);
            self.control_count -= 1;
        }
        self.controls[self.control_count] = InstrumentControlEvent {
            kind,
            sample_offset: offset,
            channel: self.channel,
            value,
        };
        self.control_count += 1;
    }
    fn set_offline(&mut self, offline: bool) {
        #[cfg(all(any(unix, windows), not(test)))]
        self.host.set_offline(offline);
        #[cfg(any(not(any(unix, windows)), test))]
        let _ = offline;
    }
    fn parameter_defaults(&self) -> Vec<f32> {
        (0..self.host.parameters().len().min(128))
            .map(|i| self.host.parameter(i))
            .collect()
    }
    fn set_parameter(&mut self, index: u32, value: f32) {
        if let Some(p) = self.pending[..self.pending_count]
            .iter_mut()
            .find(|p| p.0 == index)
        {
            p.1 = value;
        } else if self.pending_count < self.pending.len() {
            self.pending[self.pending_count] = (index, value);
            self.pending_count += 1;
        }
    }
    fn save_state(&mut self) -> Option<Vec<u8>> {
        if self.pending_count > 0 {
            if !self.host.configure(&self.pending[..self.pending_count]) {
                return None;
            }
            self.pending_count = 0;
        }
        self.host.save_state()
    }
    fn process(
        &mut self,
        events: &[prowave_engine::InstrumentEvent],
        left: &mut [f32],
        right: &mut [f32],
        position: &prowave_engine::HostPosition,
    ) {
        use prowave_plugin_host::{InstrumentNoteEvent, InstrumentNoteKind, SongPosition};
        if events.len() > self.notes.len() {
            left.fill(0.);
            right.fill(0.);
            return;
        }
        for (out, ev) in self.notes.iter_mut().zip(events) {
            *out = InstrumentNoteEvent {
                kind: if ev.on {
                    InstrumentNoteKind::On
                } else {
                    InstrumentNoteKind::Off
                },
                sample_offset: ev.offset,
                channel: self.channel,
                pitch: ev.pitch,
                velocity: f32::from(ev.velocity.min(127)) / 127.,
                note_id: ev.note_id,
                live: ev.live,
            };
        }
        let pos = SongPosition {
            playing: position.playing,
            recording: position.recording,
            beat: position.beat,
            seconds: position.seconds,
            tempo: position.tempo,
            sig_num: position.sig_num,
            sig_den: position.sig_den,
            bar_start: position.bar_start,
            bar_number: position.bar_number,
            cycle: position.cycle,
        };
        if self
            .host
            .process_with_controls(
                left,
                right,
                &self.notes[..events.len()],
                &self.controls[..self.control_count],
                &self.pending[..self.pending_count],
                &pos,
            )
            .is_err()
        {
            left.fill(0.);
            right.fill(0.);
            self.failed
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.pending_count = 0;
        self.control_count = 0;
        for sample in left.iter_mut().chain(right.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.;
            }
        }
    }
}

#[cfg(target_pointer_width = "64")]
fn build(spec: &Spec, sample_rate: u32, approved_fixture: bool) -> Result<Built, String> {
    use prowave_plugin_host::{InstrumentNoteEvent, InstrumentNoteKind};
    if !approved_fixture && !crate::vst3_track_ui::is_approved(&spec.instrument) {
        return Err(format!(
            "{} instrument must be explicitly approved for this binary",
            spec.instrument.host_format().name()
        ));
    }
    if crate::hosted_plugins::library_blocked(
        spec.instrument.plugin_info().format,
        std::path::Path::new(&spec.instrument.path),
    ) {
        return Err(format!(
            "{} instrument library is blocked",
            spec.instrument.host_format().name()
        ));
    }
    #[cfg(all(any(unix, windows), not(test)))]
    let mut host = InstrumentHost::load(
        &spec.instrument.plugin_info(),
        f64::from(sample_rate),
        prowave_engine::INSTRUMENT_BLOCK,
        &std::env::current_exe().map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    #[cfg(any(not(any(unix, windows)), test))]
    let mut host = InstrumentHost::load(
        &spec.instrument.plugin_info(),
        f64::from(sample_rate),
        prowave_engine::INSTRUMENT_BLOCK,
    )
    .map_err(|e| e.to_string())?;
    if !spec.instrument.state_hex.is_empty() {
        let hex = &spec.instrument.state_hex;
        if !prowave_project::Vst3InstrumentDoc::valid_state_hex(hex) {
            return Err("invalid VST3 instrument state".into());
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if !host.load_state(&bytes) {
            return Err(format!(
                "{} instrument refused saved state",
                spec.instrument.host_format().name()
            ));
        }
    }
    let defaults: Vec<f32> = (0..host.parameters().len().min(128))
        .map(|i| host.parameter(i))
        .collect();
    let changes: Vec<_> = spec
        .instrument
        .parameters
        .iter()
        .copied()
        .filter(|(index, _)| (*index as usize) < defaults.len())
        .take(128)
        .map(|(index, value)| (index, value.min(1_000_000) as f32 / 1_000_000.))
        .collect();
    if !changes.is_empty() && !host.configure(&changes) {
        return Err(format!(
            "{} instrument refused saved parameter overrides",
            spec.instrument.host_format().name()
        ));
    }
    let latency = prowave_engine::INSTRUMENT_BLOCK.saturating_add(host.latency_samples());
    if latency > 262_144 {
        return Err("unsupported instrument latency".into());
    }
    let empty = InstrumentNoteEvent {
        kind: InstrumentNoteKind::Off,
        sample_offset: 0,
        channel: spec.channel,
        pitch: 0,
        velocity: 0.,
        note_id: -1,
        live: false,
    };
    if !approved_fixture && !crate::vst3_track_ui::is_approved(&spec.instrument) {
        return Err(format!(
            "{} instrument changed while loading; revalidation required",
            spec.instrument.host_format().name()
        ));
    }
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let adapter = Adapter {
        host,
        failed: failed.clone(),
        channel: spec.channel,
        notes: [empty; prowave_plugin_host::MAX_INSTRUMENT_EVENTS],
        controls: [prowave_plugin_host::InstrumentControlEvent {
            kind: prowave_plugin_host::InstrumentControlKind::Cc(0),
            sample_offset: 0,
            channel: spec.channel,
            value: 0.,
        }; prowave_plugin_host::MAX_INSTRUMENT_CONTROLS],
        control_count: 0,
        pending: [(0, 0.); 128],
        pending_count: 0,
    };
    Ok(Built {
        slot: Box::new(InstrumentSlot::new(Box::new(adapter))),
        latency,
        defaults,
        failed,
    })
}

#[cfg(not(target_pointer_width = "64"))]
fn build(_spec: &Spec, _sample_rate: u32, _approved_fixture: bool) -> Result<Built, String> {
    Err("VST3 instrument beta requires a 64-bit build".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unapproved_project_path_never_starts_native_loader() {
        let mut engine = Engine::offline(48_000).unwrap();
        let mut p = Project::empty();
        let track = p.add_track(TrackKind::Instrument);
        p.tracks[track].vst3_instrument = Some(Vst3InstrumentUse {
            format: "vst3".into(),
            path: "/nonexistent/unapproved-test.vst3".into(),
            class_id: "00000000000000000000000000000000".into(),
            name: "unapproved fixture".into(),
            state_hex: String::new(),
            parameters: Vec::new(),
            parameter_info: Vec::new(),
        });
        let mut slots = Vst3Tracks::default();
        assert!(slots.sync(&p, &mut engine));
        assert!(slots.jobs[track]
            .as_ref()
            .is_some_and(|j| j.failed && j.rx.is_none()));
        assert!(
            slots.offline_failure(&p).is_some(),
            "offline export must reject the fallback"
        );
        assert!(slots.active[track].is_none());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn approved_clap_instrument_plays_actual_track_and_its_state_survives_native_reopen() {
        use prowave_engine::{NoteEvent, Song, TrackMix};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("instrument.clap");
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../prowave-plugin-host/tests/fixture.c");
        let status = std::process::Command::new("cc")
            .args(["-std=c11", "-shared", "-fPIC", "-O2", "-o"])
            .arg(&path)
            .arg(source)
            .status();
        if matches!(&status,Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            return;
        }
        assert!(status.unwrap().success());
        let info = prowave_plugin_host::ExperimentalInstrument::scan(
            prowave_plugin_host::Format::Clap,
            &path,
        )
        .unwrap()
        .remove(0);
        let reference = Vst3InstrumentUse {
            format: "clap".into(),
            path: path.to_string_lossy().into_owned(),
            class_id: info.id,
            name: info.name,
            state_hex: 0.5f64
                .to_ne_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            parameters: vec![],
            parameter_info: vec![("Gain".into(), 250_000)],
        };
        let mut p = Project::empty();
        let track = p.add_track(TrackKind::Instrument);
        p.tracks[track].midi_channel = 4;
        p.tracks[track].vst3_instrument = Some(reference.clone());
        let native = dir.path().join("hosted-clap.prowave");
        crate::project_io::save_project(&p, &native).unwrap();
        let (p, _) = crate::project_io::open_project(&native, &egui::Context::default()).unwrap();
        assert_eq!(p.tracks[track].vst3_instrument.as_ref(), Some(&reference));
        let mut slots = Vst3Tracks::default();
        slots.approve_fixture_for_test(reference.clone());
        let mut engine = Engine::offline(48000).unwrap();
        let mut audio = [0.; 2048];
        let mut ready = false;
        for _ in 0..400 {
            let settled = slots.sync(&p, &mut engine);
            engine.render_offline(&mut audio).unwrap();
            if settled && slots.active[track].is_some() {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(ready, "approved CLAP track could not load");
        assert!(slots.offline_failure(&p).is_none());
        let mixes = vec![TrackMix::default(); p.tracks.len()];
        let note = NoteEvent {
            track: track as u16,
            pitch: 61,
            vel: 100,
            start_beat: 0.001,
            end_beat: 0.05,
        };
        assert!(engine.send(Command::SetSong(Box::new(Song::new(vec![note], mixes)))));
        assert!(engine.send(Command::Play));
        engine.render_offline(&mut audio).unwrap();
        assert!(audio
            .as_chunks::<2>()
            .0
            .iter()
            .any(|f| f[0] > 0.05 && f[1] < -0.05));
        assert!(slots.offline_failure(&p).is_none());
        let peak = audio.iter().copied().map(f32::abs).fold(0., f32::max);
        assert!(
            peak < 0.5,
            "saved half-gain CLAP state must be used: {peak}"
        );
    }
}
