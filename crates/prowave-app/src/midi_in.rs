//! MIDI keyboard input through OS MIDI ports. Automatic mode connects all usable inputs;
//! explicit mode connects the selected port. Hotplug discovery, per-device/channel key
//! ownership and sustain prevent disconnected or overlapping controllers leaving held notes.

use crate::recorder::LiveNote;
use midir::{MidiInput, MidiInputConnection};
use prowave_engine::{clock_us, LiveEvent, LiveKind, LiveSender};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Hotplug scans, bounded to avoid repeatedly polling device drivers on Windows.
const RESCAN: Duration = Duration::from_secs(3);
const CONNECTED_RESCAN: Duration = Duration::from_secs(6);
const MAX_PORTS: usize = 32;
const MAX_HELD: usize = MAX_PORTS * 16 * 128;

/// When a note was played and how it was dealt with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// [`clock_us`] when the thread that receives MIDI had the message.
    pub at_us: u64,
    /// The thread put the note on the engine's own queue, to start on the frame it was played
    /// on: the app does not send it to the engine again.
    pub direct: bool,
    /// Target at arrival, so pedal release after a selection change reaches the old instrument.
    pub track: Option<u16>,
}

impl Stamp {
    /// A note that has no time of its own (played on the computer's keys): now, not direct.
    pub fn now() -> Self {
        Self {
            at_us: clock_us(),
            direct: false,
            track: None,
        }
    }

    /// How long ago the note was played, in microseconds.
    pub fn age_us(&self) -> u32 {
        clock_us()
            .saturating_sub(self.at_us)
            .min(u64::from(u32::MAX)) as u32
    }
}

/// Where the thread that receives MIDI sends notes to sound, set by the app each frame.
pub struct LiveRoute {
    /// The track the keys play (`NO_TRACK`: none, the app sounds them itself).
    track: AtomicU32,
    /// The queue of the engine that is running, when there is one.
    sender: Mutex<Option<LiveSender>>,
}

const NO_TRACK: u32 = u32::MAX;

impl LiveRoute {
    fn new() -> Self {
        Self {
            track: AtomicU32::new(NO_TRACK),
            sender: Mutex::new(None),
        }
    }

    /// Puts the note on the engine's queue when there is a track to play it and room in the
    /// queue. `true`: it is on its way.
    fn send(&self, at_us: u64, kind: LiveKind) -> bool {
        let track = self.track.load(Ordering::Relaxed);
        let Ok(track) = u16::try_from(track) else {
            return false;
        };
        // Never wait for the app: a note that cannot be sent now goes the way it always did.
        let Ok(mut sender) = self.sender.try_lock() else {
            return false;
        };
        sender.as_mut().is_some_and(|s| {
            s.push(LiveEvent {
                stamp_us: at_us,
                track,
                kind,
            })
        })
    }
}

/// A low-latency event is sent directly when possible, and still reaches the recorder.
fn deliver_note(note: LiveNote, at_us: u64, route: &LiveRoute, tx: &SyncSender<(LiveNote, Stamp)>) {
    let track = u16::try_from(route.track.load(Ordering::Relaxed)).ok();
    let direct = match note {
        LiveNote::On { pitch, vel } => route.send(at_us, LiveKind::On { pitch, vel }),
        LiveNote::Off { pitch } => route.send(at_us, LiveKind::Off { pitch }),
        _ => false,
    };
    let _ = tx.try_send((
        note,
        Stamp {
            at_us,
            direct,
            track,
        },
    ));
}
#[cfg(test)]
fn deliver(msg: &[u8], at_us: u64, route: &LiveRoute, tx: &SyncSender<(LiveNote, Stamp)>) {
    if let Some(note) = parse(msg) {
        deliver_note(note, at_us, route, tx);
    }
}

/// Inputs are merged deliberately as Omni into the selected instrument. Independent device and
/// channel ownership prevents another keyboard's Note Off from cutting a still-held key.
struct Merge {
    held: HashMap<(u64, u8, u8), bool>, // pressed (false means held by sustain)
    sustain: HashSet<(u64, u8)>,
    count: [u16; 128],
}
impl Default for Merge {
    fn default() -> Self {
        Self {
            held: HashMap::new(),
            sustain: HashSet::new(),
            count: [0; 128],
        }
    }
}
impl Merge {
    fn release(&mut self, key: (u64, u8, u8), emit: &mut impl FnMut(LiveNote)) {
        if self.held.remove(&key).is_some() {
            let count = &mut self.count[usize::from(key.2)];
            *count = count.saturating_sub(1);
            if *count == 0 {
                emit(LiveNote::Off { pitch: key.2 });
            }
        }
    }
    fn release_matching(
        &mut self,
        matches: impl Fn((u64, u8, u8), bool) -> bool,
        emit: &mut impl FnMut(LiveNote),
    ) {
        let keys: Vec<_> = self
            .held
            .iter()
            .filter_map(|(&k, &pressed)| matches(k, pressed).then_some(k))
            .collect();
        for k in keys {
            self.release(k, emit);
        }
    }
    fn pedal(&mut self, source: u64, channel: u8, down: bool, emit: &mut impl FnMut(LiveNote)) {
        let was = !self.sustain.is_empty();
        if down {
            self.sustain.insert((source, channel));
        } else {
            self.sustain.remove(&(source, channel));
            self.release_matching(
                |k, pressed| k.0 == source && k.1 == channel && !pressed,
                emit,
            );
        }
        if was != !self.sustain.is_empty() {
            emit(LiveNote::Sustain {
                val: if self.sustain.is_empty() { 0 } else { 127 },
            });
        }
    }
    fn disconnect(&mut self, source: u64, emit: &mut impl FnMut(LiveNote)) {
        self.release_matching(|k, _| k.0 == source, emit);
        let was = !self.sustain.is_empty();
        self.sustain.retain(|(s, _)| *s != source);
        if was && self.sustain.is_empty() {
            emit(LiveNote::Sustain { val: 0 });
        }
    }
    fn clear(&mut self, emit: &mut impl FnMut(LiveNote)) {
        self.release_matching(|_, _| true, emit);
        if !self.sustain.is_empty() {
            self.sustain.clear();
            emit(LiveNote::Sustain { val: 0 });
        }
    }
    fn message(&mut self, source: u64, msg: &[u8], mut emit: impl FnMut(LiveNote)) {
        let Some(&status) = msg.first() else {
            return;
        };
        let channel = status & 15;
        if status & 0xf0 == 0xb0 && msg.len() >= 3 && matches!(msg[1], 120 | 123) && msg[2] <= 127 {
            self.release_matching(|k, _| k.0 == source && k.1 == channel, &mut emit);
            self.pedal(source, channel, false, &mut emit);
            return;
        }
        match parse(msg) {
            Some(LiveNote::On { pitch, vel }) => {
                let key = (source, channel, pitch);
                let already = self.held.contains_key(&key);
                if !already && self.held.len() >= MAX_HELD {
                    return;
                }
                let count = &mut self.count[usize::from(pitch)];
                let other = *count > u16::from(already);
                if !already {
                    *count += 1;
                }
                self.held.insert(key, true);
                if !other {
                    emit(LiveNote::On { pitch, vel });
                }
            }
            Some(LiveNote::Off { pitch }) => {
                let key = (source, channel, pitch);
                if self.sustain.contains(&(source, channel)) {
                    if let Some(pressed) = self.held.get_mut(&key) {
                        *pressed = false;
                    }
                } else {
                    self.release(key, &mut emit);
                }
            }
            Some(LiveNote::Sustain { val }) => self.pedal(source, channel, val >= 64, &mut emit),
            Some(note) => emit(note),
            None => {}
        }
    }
}

struct InputConnection {
    id: String,
    name: String,
    source: u64,
    _connection: MidiInputConnection<()>,
}

pub struct MidiIn {
    connections: Vec<InputConnection>,
    avoided: Option<String>,
    preferred: Option<String>,
    tx: SyncSender<(LiveNote, Stamp)>,
    rx: Receiver<(LiveNote, Stamp)>,
    route: Arc<LiveRoute>,
    merge: Arc<Mutex<Merge>>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
    last_try: Option<Instant>,
    serial: u64,
}

/// Explicit mode never falls through to another device. Automatic mode excludes system MIDI
/// Through ports and the dedicated timecode input, but allows multiple physical/virtual devices.
fn pick_ports(names: &[String], preferred: Option<&str>, avoided: Option<&str>) -> Vec<usize> {
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| {
            !name.is_empty()
                && avoided != Some(name.as_str())
                && match preferred {
                    Some(want) => name.as_str() == want,
                    None => {
                        let n = name.to_lowercase();
                        !n.contains("through")
                            && !n.starts_with("pro wave")
                            && !n.starts_with("prowave")
                    }
                }
        })
        .map(|(i, _)| i)
        .take(MAX_PORTS)
        .collect()
}

/// The note, sustain pedal, pitch bend or channel pressure in a raw MIDI message, if it is one
/// (Note On with velocity 0 is a Note Off). The channel is ignored; other messages are too.
pub fn parse(msg: &[u8]) -> Option<LiveNote> {
    let status = *msg.first()?;
    match status & 0xf0 {
        // Pitch bend: two data bytes, the least significant 7 bits first.
        0xe0 => {
            let [_, lsb, msb, ..] = *msg else {
                return None;
            };
            (lsb <= 127 && msb <= 127).then_some(LiveNote::Bend {
                val: u16::from(lsb) | (u16::from(msb) << 7),
            })
        }
        // Channel pressure: one data byte.
        0xd0 => {
            let [_, val, ..] = *msg else {
                return None;
            };
            (val <= 127).then_some(LiveNote::Pressure { val })
        }
        _ => {
            let [_, pitch, vel, ..] = *msg else {
                return None;
            };
            if pitch > 127 || vel > 127 {
                return None;
            }
            match status & 0xf0 {
                0xb0 if pitch == crate::recorder::SUSTAIN => Some(LiveNote::Sustain { val: vel }),
                0xb0 if pitch == crate::recorder::MODULATION_WHEEL => {
                    Some(LiveNote::Modulation { val: vel })
                }
                0xb0 if pitch < 120 => Some(LiveNote::Controller {
                    num: pitch,
                    val: vel,
                }),
                0x90 if vel > 0 => Some(LiveNote::On {
                    pitch,
                    vel: vel.min(127),
                }),
                0x90 | 0x80 => Some(LiveNote::Off { pitch }),
                _ => None,
            }
        }
    }
}

impl MidiIn {
    pub fn new() -> Self {
        let mut midi = Self::unconnected();
        midi.connect();
        midi
    }
    fn unconnected() -> Self {
        let (tx, rx) = sync_channel(4096);
        Self {
            connections: Vec::new(),
            avoided: None,
            preferred: None,
            tx,
            rx,
            route: Arc::new(LiveRoute::new()),
            merge: Arc::new(Mutex::new(Merge::default())),
            repaint: Arc::new(Mutex::new(None)),
            last_try: None,
            serial: 0,
        }
    }
    pub fn set_repaint(&self, ctx: &egui::Context) {
        if let Ok(mut repaint) = self.repaint.lock() {
            if repaint.is_none() {
                *repaint = Some(ctx.clone());
            }
        }
    }
    /// A timecode connection may require exclusive use of its port.
    pub fn avoid(&mut self, name: Option<&str>) {
        if self.avoided.as_deref() != name {
            self.avoided = name.map(str::to_string);
            self.last_try = None;
        }
    }
    pub fn prefer(&mut self, name: Option<&str>) {
        if self.preferred.as_deref() != name {
            self.preferred = name.map(str::to_string);
            self.last_try = None;
        }
    }
    fn connect(&mut self) {
        self.connect_filtered(|_| true);
    }
    fn connect_filtered(&mut self, accepts: impl Fn(&str) -> bool) {
        self.last_try = Some(Instant::now());
        let Ok(input) = MidiInput::new("Pro Wave") else {
            return;
        };
        let ports = input.ports();
        let names: Vec<_> = ports
            .iter()
            .map(|p| input.port_name(p).unwrap_or_default())
            .collect();
        let ids: Vec<_> = ports.iter().map(|p| p.id()).collect();
        let eligible: Vec<String> = names
            .iter()
            .map(|n| if accepts(n) { n.clone() } else { String::new() })
            .collect();
        let wanted = pick_ports(
            &eligible,
            self.preferred.as_deref(),
            self.avoided.as_deref(),
        );
        // Drop disconnected or deselected ports before opening new ones. Release their held
        // keys after the connection is closed so no late callback can recreate ownership.
        let mut keep = Vec::new();
        for old in self.connections.drain(..) {
            if wanted
                .iter()
                .any(|&i| ids[i] == old.id && names[i] == old.name)
            {
                keep.push(old);
            } else {
                let source = old.source;
                drop(old);
                if let Ok(mut merge) = self.merge.lock() {
                    merge.disconnect(source, &mut |n| {
                        deliver_note(n, clock_us(), &self.route, &self.tx)
                    });
                }
            }
        }
        self.connections = keep;
        for i in wanted {
            if self
                .connections
                .iter()
                .any(|c| c.id == ids[i] && c.name == names[i])
            {
                continue;
            }
            let Ok(input) = MidiInput::new("Pro Wave") else {
                continue;
            };
            let name = names[i].clone();
            let id = ids[i].clone();
            self.serial = self.serial.wrapping_add(1).max(1);
            let source = self.serial;
            let tx = self.tx.clone();
            let route = self.route.clone();
            let merge = self.merge.clone();
            let repaint = self.repaint.clone();
            let seen_as = name.clone();
            match input.connect(
                &ports[i],
                "prowave-in",
                move |_stamp, msg, _| {
                    crate::lantern::record(crate::lantern::Dir::In, &seen_as, msg);
                    if let Ok(mut m) = merge.lock() {
                        m.message(source, msg, |note| {
                            deliver_note(note, clock_us(), &route, &tx)
                        });
                    }
                    if let Ok(ctx) = repaint.lock() {
                        if let Some(ctx) = ctx.as_ref() {
                            ctx.request_repaint();
                        }
                    }
                },
                (),
            ) {
                Ok(connection) => {
                    tracing::info!("MIDI input: {name}");
                    self.connections.push(InputConnection {
                        id,
                        name,
                        source,
                        _connection: connection,
                    });
                }
                Err(e) => tracing::warn!("cannot open MIDI input {name}: {e}"),
            }
        }
    }
    /// Flush held notes on the previous track before rerouting the merged keyboards.
    pub fn set_route(&self, track: Option<u16>) {
        let next = track.map_or(NO_TRACK, u32::from);
        if let Ok(mut merge) = self.merge.lock() {
            if self.route.track.load(Ordering::Relaxed) != next {
                merge.clear(&mut |note| deliver_note(note, clock_us(), &self.route, &self.tx));
                self.route.track.store(next, Ordering::Relaxed);
            }
        }
    }
    pub fn attach(&self, sender: Option<LiveSender>) {
        if let Ok(mut slot) = self.route.sender.lock() {
            *slot = sender;
        }
    }
    pub fn poll(&mut self, out: &mut Vec<LiveNote>, stamps: &mut Vec<Stamp>) {
        let interval = if self.connections.is_empty() {
            RESCAN
        } else {
            CONNECTED_RESCAN
        };
        if self.last_try.is_none_or(|t| t.elapsed() >= interval) {
            self.connect();
        }
        while let Ok((note, stamp)) = self.rx.try_recv() {
            out.push(note);
            stamps.push(stamp);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn note_messages_become_live_notes_on_any_channel() {
        assert_eq!(
            parse(&[0x90, 60, 100]),
            Some(LiveNote::On {
                pitch: 60,
                vel: 100
            })
        );
        assert_eq!(
            parse(&[0x93, 72, 1]),
            Some(LiveNote::On { pitch: 72, vel: 1 })
        );
        assert_eq!(parse(&[0x80, 60, 64]), Some(LiveNote::Off { pitch: 60 }));
        // Note On with velocity 0 is a Note Off.
        assert_eq!(parse(&[0x90, 60, 0]), Some(LiveNote::Off { pitch: 60 }));
    }

    #[test]
    fn the_sustain_pedal_is_controller_64() {
        assert_eq!(
            parse(&[0xb0, 64, 127]),
            Some(LiveNote::Sustain { val: 127 })
        );
        assert_eq!(parse(&[0xb2, 64, 0]), Some(LiveNote::Sustain { val: 0 }));
    }

    #[test]
    fn pitch_bend_and_channel_pressure_are_live_events() {
        assert_eq!(
            parse(&[0xe0, 0, 64]),
            Some(LiveNote::Bend { val: 8192 }),
            "centre"
        );
        assert_eq!(
            parse(&[0xe3, 0x7f, 0x7f]),
            Some(LiveNote::Bend { val: 16383 })
        );
        assert_eq!(parse(&[0xe0, 0, 0]), Some(LiveNote::Bend { val: 0 }));
        assert_eq!(parse(&[0xd0, 90]), Some(LiveNote::Pressure { val: 90 }));
        assert_eq!(parse(&[0xd1, 127]), Some(LiveNote::Pressure { val: 127 }));
        assert_eq!(parse(&[0xe0, 0]), None, "cut short");
        assert_eq!(parse(&[0xd0]), None, "cut short");
    }

    #[test]
    fn other_messages_are_ignored() {
        assert_eq!(
            parse(&[0xb0, 1, 127]),
            Some(LiveNote::Modulation { val: 127 })
        );
        assert_eq!(
            parse(&[0xb2, 74, 55]),
            Some(LiveNote::Controller { num: 74, val: 55 })
        );
        assert_eq!(
            parse(&[0xb0, 123, 0]),
            None,
            "channel mode handled by the merger"
        );
        assert_eq!(parse(&[0xf8]), None, "clock");
        assert_eq!(parse(&[0x90, 60]), None, "cut short");
        assert_eq!(parse(&[0x90, 200, 100]), None, "pitch out of range");
        assert_eq!(parse(&[]), None);
    }

    /// An engine core with one live track, and its queue's sending end.
    fn engine() -> (prowave_engine::EngineCore, prowave_engine::LiveSender) {
        use prowave_engine::{Command, Song, TrackMix};
        let (mut cmds, rx) = rtrb::RingBuffer::new(8);
        let (gtx, _grx) = rtrb::RingBuffer::new(8);
        let mut core = prowave_engine::EngineCore::new(
            48_000,
            rx,
            gtx,
            std::sync::Arc::new(prowave_engine::Shared::new()),
        );
        let song = Song::new(Vec::new(), vec![TrackMix::default()]);
        assert!(cmds.push(Command::SetSong(Box::new(song))).is_ok());
        let mut first = vec![0.0f32; 64];
        core.process(&mut first);
        let sender = core.take_live_sender().unwrap();
        (core, sender)
    }

    /// The thread that receives MIDI hands each message to `deliver` with the route set.
    fn received(msgs: &[&[u8]], track: Option<u16>) -> (Vec<(LiveNote, Stamp)>, Vec<f32>) {
        let (mut core, sender) = engine();
        let route = LiveRoute::new();
        *route.sender.lock().unwrap() = Some(sender);
        route
            .track
            .store(track.map_or(NO_TRACK, u32::from), Ordering::Relaxed);
        let (tx, rx) = sync_channel(16);
        for msg in msgs {
            deliver(msg, clock_us(), &route, &tx);
        }
        let mut block = vec![0.0f32; 4096 * 2];
        core.process(&mut block);
        (
            rx.try_iter().collect(),
            block.iter().step_by(2).copied().collect(),
        )
    }

    #[test]
    fn a_note_for_a_track_goes_to_the_engine_stamped_and_is_not_sounded_again_by_the_app() {
        let (notes, sound) = received(&[&[0x90, 60, 100]], Some(0));
        assert_eq!(notes.len(), 1);
        assert!(notes[0].1.direct, "put on the engine's queue");
        assert!(
            sound.iter().any(|x| x.abs() > 1.0e-6),
            "and the engine sounds it"
        );
        // The note's own time is kept for recording.
        assert!(notes[0].1.at_us <= clock_us());
    }

    /// A real virtual MIDI port sends a note and a clock tick: the input receives them and
    /// Lantern lists the note, in words, as coming in on that port.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_comes_in_on_a_port_is_listed_in_lantern() {
        use midir::os::unix::VirtualOutput;
        let name = "Lantern test keyboard";
        let Ok(output) = midir::MidiOutput::new("Pro Wave test") else {
            println!("no MIDI system: skipped");
            return;
        };
        let Ok(mut source) = output.create_virtual(name) else {
            println!("no virtual MIDI port: skipped");
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        let Some(listed) = input_ports_named(name) else {
            println!("the virtual port is not listed: skipped");
            return;
        };
        let mut midi = MidiIn::new();
        midi.prefer(Some(&listed));
        let (mut heard, mut stamps) = (Vec::new(), Vec::new());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !midi.connections.iter().any(|c| c.name == listed)
            && std::time::Instant::now() < until
        {
            midi.poll(&mut heard, &mut stamps);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !midi.connections.iter().any(|c| c.name == listed) {
            println!("the input did not connect: skipped");
            return;
        }
        assert!(source.send(&[0x93, 64, 90]).is_ok());
        assert!(source.send(&[0xf8]).is_ok());
        let seen = loop {
            midi.poll(&mut heard, &mut stamps);
            let seen: Vec<_> = crate::lantern::recent()
                .into_iter()
                .filter(|e| e.port == listed)
                .collect();
            if !seen.is_empty() || std::time::Instant::now() > until {
                break seen;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(seen.len(), 1, "the clock tick is not a row: {seen:?}");
        assert_eq!(seen[0].dir, crate::lantern::Dir::In);
        assert_eq!(
            crate::lantern::describe(&seen[0].bytes, seen[0].len),
            "Note On E3 velocity 90, channel 4"
        );
    }

    /// The input port whose name contains `part`, as the system lists it.
    #[cfg(target_os = "linux")]
    fn input_ports_named(part: &str) -> Option<String> {
        crate::lantern::input_ports()
            .into_iter()
            .find(|n| n.contains(part))
    }

    #[test]
    fn without_a_track_or_for_what_is_not_a_note_the_app_deals_with_it_as_it_did() {
        // No track to play (an audio track is selected): not direct, and the engine is silent.
        let (notes, sound) = received(&[&[0x90, 60, 100]], None);
        assert!(!notes[0].1.direct);
        assert!(sound.iter().all(|x| *x == 0.0));
        // A pedal and a bend are read and stamped, and are not for the engine's queue.
        let (notes, _) = received(&[&[0xb0, 64, 127], &[0xe0, 0, 64], &[0xd0, 90]], Some(0));
        assert_eq!(notes.len(), 3);
        assert!(notes.iter().all(|(_, s)| !s.direct));
        // What is not understood is dropped, as before.
        let (notes, _) = received(&[&[0xb0, 1, 127], &[0xf8], &[]], Some(0));
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].0, LiveNote::Modulation { val: 127 });
    }

    #[test]
    fn a_full_queue_or_a_missing_engine_leaves_the_note_to_the_app() {
        let (_core, sender) = engine();
        let route = LiveRoute::new();
        route.track.store(0, Ordering::Relaxed);
        let (tx, rx) = sync_channel(1024);
        // No engine yet.
        deliver(&[0x90, 60, 100], clock_us(), &route, &tx);
        assert!(!rx.try_recv().unwrap().1.direct);
        *route.sender.lock().unwrap() = Some(sender);
        // The queue takes its size in notes, and the next is the app's.
        let mut direct = 0;
        for _ in 0..prowave_engine::LIVE_QUEUE + 20 {
            deliver(&[0x90, 60, 100], clock_us(), &route, &tx);
            direct += usize::from(rx.try_recv().unwrap().1.direct);
        }
        assert_eq!(direct, prowave_engine::LIVE_QUEUE);
    }

    #[test]
    fn an_age_is_how_long_ago_the_note_was_played() {
        let played = Stamp::now();
        std::thread::sleep(Duration::from_millis(30));
        let age = played.age_us();
        assert!((30_000..2_000_000).contains(&age), "{age}");
        // A stamp from the future (the clock read in another order) is no age at all.
        let future = Stamp {
            at_us: clock_us() + 10_000_000,
            direct: false,
            track: None,
        };
        assert_eq!(future.age_us(), 0);
    }

    #[test]
    fn pedal_release_on_reroute_keeps_the_previous_track_stamp() {
        let midi = MidiIn::unconnected();
        midi.set_route(Some(3));
        midi.merge
            .lock()
            .unwrap()
            .message(1, &[0xb0, 64, 127], |n| {
                deliver_note(n, clock_us(), &midi.route, &midi.tx)
            });
        midi.set_route(Some(4));
        let messages: Vec<_> = midi.rx.try_iter().collect();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].0, LiveNote::Sustain { val: 0 });
        assert_eq!(messages[1].1.track, Some(3));
        assert_eq!(midi.route.track.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn all_ports_or_only_explicit_port_are_selected_without_through() {
        let names = ["Midi Through", "Keys A", "Keys B"].map(String::from);
        assert_eq!(pick_ports(&names, None, None), vec![1, 2]);
        assert_eq!(pick_ports(&names, Some("Keys B"), None), vec![2]);
        assert!(pick_ports(&names, Some("missing"), None).is_empty());
        assert!(pick_ports(&names, Some("Keys B"), Some("Keys B")).is_empty());
        assert_eq!(pick_ports(&names, None, Some("Keys A")), vec![2]);
    }
    #[test]
    fn midi1_all_channels_notes_controls_and_bend_are_validated() {
        for channel in 0..16 {
            for pitch in 0..128 {
                for vel in [1, 64, 127] {
                    assert_eq!(
                        parse(&[0x90 | channel, pitch, vel]),
                        Some(LiveNote::On { pitch, vel })
                    );
                }
                assert_eq!(
                    parse(&[0x90 | channel, pitch, 0]),
                    Some(LiveNote::Off { pitch })
                );
                assert_eq!(
                    parse(&[0x80 | channel, pitch, 127]),
                    Some(LiveNote::Off { pitch })
                );
            }
            for num in 0..120 {
                for val in [0, 63, 64, 127] {
                    let expected = match num {
                        1 => LiveNote::Modulation { val },
                        64 => LiveNote::Sustain { val },
                        _ => LiveNote::Controller { num, val },
                    };
                    assert_eq!(parse(&[0xb0 | channel, num, val]), Some(expected));
                }
            }
            for val in 0..=16383u16 {
                assert_eq!(
                    parse(&[0xe0 | channel, (val & 127) as u8, (val >> 7) as u8]),
                    Some(LiveNote::Bend { val })
                );
            }
            for val in 0..128 {
                assert_eq!(
                    parse(&[0xd0 | channel, val]),
                    Some(LiveNote::Pressure { val })
                );
            }
            for invalid in [128, 255] {
                assert_eq!(parse(&[0x90 | channel, invalid, 100]), None);
                assert_eq!(parse(&[0x90 | channel, 60, invalid]), None);
                assert_eq!(parse(&[0xe0 | channel, 0, invalid]), None);
                assert_eq!(parse(&[0xd0 | channel, invalid]), None);
            }
        }
    }

    #[test]
    fn thirty_two_devices_all_channels_release_without_stuck_notes() {
        let mut merge = Merge::default();
        let mut events = Vec::new();
        for src in 1..=MAX_PORTS as u64 {
            for ch in 0..16 {
                for pitch in 0..128 {
                    merge.message(src, &[0x90 | ch, pitch, 100], |n| events.push(n));
                }
            }
        }
        assert_eq!(merge.held.len(), MAX_HELD);
        assert_eq!(events.len(), 128);
        for src in 1..MAX_PORTS as u64 {
            merge.disconnect(src, &mut |n| events.push(n));
        }
        assert_eq!(events.len(), 128, "other device still owns every note");
        for ch in 0..16 {
            merge.message(MAX_PORTS as u64, &[0xb0 | ch, 123, 0], |n| events.push(n));
        }
        assert_eq!(events.len(), 256);
        assert!(merge.held.is_empty());
        assert!(merge.count.iter().all(|n| *n == 0));
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn two_virtual_system_keyboards_are_actually_connected_and_merged() {
        use midir::{os::unix::VirtualOutput, MidiOutput};
        let token = format!("qa-keys-{}", std::process::id());
        let (Ok(a), Ok(b)) = (MidiOutput::new(&token), MidiOutput::new(&token)) else {
            assert!(
                std::env::var_os("PROWAVE_REQUIRE_NATIVE_MIDI").is_none(),
                "required OS MIDI service unavailable"
            );
            eprintln!("OS MIDI service unavailable; virtual port test skipped");
            return;
        };
        let mut a = a
            .create_virtual(&format!("{token}-A"))
            .expect("virtual MIDI A");
        let mut b = b
            .create_virtual(&format!("{token}-B"))
            .expect("virtual MIDI B");
        let mut input = MidiIn::unconnected();
        let (mut core, sender) = engine();
        input.set_route(Some(0));
        input.attach(Some(sender));
        for _ in 0..30 {
            input.connect_filtered(|n| n.contains(&token));
            if input.connections.len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            input.connections.len(),
            2,
            "connected both real virtual keyboards"
        );
        let drain = |input: &mut MidiIn| {
            let mut notes = Vec::new();
            let mut stamps = Vec::new();
            for _ in 0..20 {
                while let Ok((note, stamp)) = input.rx.try_recv() {
                    notes.push(note);
                    stamps.push(stamp);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            notes
        };
        a.send(&[0x90, 60, 90]).unwrap();
        assert_eq!(drain(&mut input), vec![LiveNote::On { pitch: 60, vel: 90 }]);
        let mut sound = vec![0.0f32; 8192];
        core.process(&mut sound);
        assert!(sound.iter().any(|x| x.is_finite() && x.abs() > 1e-6));
        b.send(&[0x91, 60, 100]).unwrap();
        assert!(drain(&mut input).is_empty());
        a.send(&[0x80, 60, 0]).unwrap();
        assert!(drain(&mut input).is_empty());
        b.send(&[0x91, 60, 0]).unwrap();
        assert_eq!(drain(&mut input), vec![LiveNote::Off { pitch: 60 }]);
        a.send(&[0xb0, 74, 55]).unwrap();
        assert_eq!(
            drain(&mut input),
            vec![LiveNote::Controller { num: 74, val: 55 }]
        );
        a.send(&[0xb0, 64, 127]).unwrap();
        assert_eq!(drain(&mut input), vec![LiveNote::Sustain { val: 127 }]);
        a.send(&[0x90, 65, 90]).unwrap();
        assert_eq!(drain(&mut input), vec![LiveNote::On { pitch: 65, vel: 90 }]);
        a.send(&[0x80, 65, 0]).unwrap();
        assert!(drain(&mut input).is_empty());
        a.send(&[0xb0, 64, 0]).unwrap();
        assert_eq!(
            drain(&mut input),
            vec![LiveNote::Off { pitch: 65 }, LiveNote::Sustain { val: 0 }]
        );
        b.send(&[0x91, 62, 90]).unwrap();
        assert_eq!(drain(&mut input), vec![LiveNote::On { pitch: 62, vel: 90 }]);
        drop(b);
        // Allow the OS to publish the removal before rescanning.
        for _ in 0..30 {
            input.connect_filtered(|n| n.contains(&token));
            if input.connections.len() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(input.connections.len(), 1);
        assert_eq!(drain(&mut input), vec![LiveNote::Off { pitch: 62 }]);
        let mut b = MidiOutput::new(&token)
            .unwrap()
            .create_virtual(&format!("{token}-B"))
            .unwrap();
        for _ in 0..30 {
            input.connect_filtered(|n| n.contains(&token));
            if input.connections.len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(input.connections.len(), 2);
        b.send(&[0x9f, 67, 127]).unwrap();
        assert_eq!(
            drain(&mut input),
            vec![LiveNote::On {
                pitch: 67,
                vel: 127
            }]
        );
        let a_name = input
            .connections
            .iter()
            .find(|c| c.name.contains("-A"))
            .unwrap()
            .name
            .clone();
        input.prefer(Some(&a_name));
        input.connect_filtered(|n| n.contains(&token));
        assert_eq!(input.connections.len(), 1);
        assert_eq!(drain(&mut input), vec![LiveNote::Off { pitch: 67 }]);
        b.send(&[0x9f, 69, 127]).unwrap();
        assert!(
            drain(&mut input).is_empty(),
            "excluded port cannot trigger notes"
        );
        a.send(&[0x90, 69, 127]).unwrap();
        assert_eq!(
            drain(&mut input),
            vec![LiveNote::On {
                pitch: 69,
                vel: 127
            }]
        );
        a.send(&[0xb0, 120, 0]).unwrap();
        assert_eq!(drain(&mut input), vec![LiveNote::Off { pitch: 69 }]);
        eprintln!("OS virtual MIDI: two sources, audio, CC, pedal, unplug/replug and port selection verified");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn native_windows_midi_backend_initializes() {
        let input = MidiInput::new("ProWave CI MIDI").expect("initialize WinMM input");
        let output = midir::MidiOutput::new("ProWave CI MIDI").expect("initialize WinMM output");
        eprintln!(
            "WinMM enumeration: {} inputs, {} outputs",
            input.ports().len(),
            output.ports().len()
        );
        // WinMM cannot create independent virtual devices. Zero ports is valid on a CI runner.
    }

    #[test]
    fn multi_device_notes_sustain_disconnect_and_panic_are_independent() {
        let mut m = Merge::default();
        let mut notes = Vec::new();
        let mut send = |device, msg: &[u8]| m.message(device, msg, |n| notes.push(n));
        send(1, &[0x90, 60, 90]);
        send(2, &[0x91, 60, 100]);
        send(1, &[0x80, 60, 0]);
        send(2, &[0xb1, 64, 127]);
        send(2, &[0x81, 60, 0]);
        send(2, &[0xb1, 64, 0]);
        assert_eq!(
            notes,
            vec![
                LiveNote::On { pitch: 60, vel: 90 },
                LiveNote::Sustain { val: 127 },
                LiveNote::Off { pitch: 60 },
                LiveNote::Sustain { val: 0 }
            ]
        );
        notes.clear();
        m.message(1, &[0x90, 61, 100], |n| notes.push(n));
        m.message(2, &[0x92, 62, 100], |n| notes.push(n));
        m.disconnect(1, &mut |n| notes.push(n));
        m.message(2, &[0xb2, 123, 0], |n| notes.push(n));
        assert_eq!(
            &notes[2..],
            &[LiveNote::Off { pitch: 61 }, LiveNote::Off { pitch: 62 }]
        );
        assert!(m.held.is_empty());
    }
}
