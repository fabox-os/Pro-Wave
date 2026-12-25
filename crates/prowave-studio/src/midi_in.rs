//! MIDI keyboard input: connects to the first MIDI input port (not the system's "Through"
//! port) and turns its note messages into [`LiveNote`]s for the app to play and record.
//! Without a MIDI device nothing happens; the app looks again every few seconds.

use crate::quick_access::{controller, Controller};
use crate::recorder::LiveNote;
use midir::{MidiInput, MidiInputConnection};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

/// How often to look for a MIDI keyboard while none is connected.
const RESCAN: Duration = Duration::from_secs(3);

pub struct MidiIn {
    connection: Option<MidiInputConnection<()>>,
    port: Option<String>,
    /// A port another input uses (MIDI Time Code): this one leaves it alone, since some systems
    /// let only one program or connection open a port.
    avoided: Option<String>,
    /// The port the project asks for (Project Settings > MIDI), used when it is there.
    preferred: Option<String>,
    tx: SyncSender<LiveNote>,
    rx: Receiver<LiveNote>,
    /// Control Changes, for Automation Quick Access.
    controllers: (SyncSender<Controller>, Receiver<Controller>),
    last_try: Option<Instant>,
    /// The channel (1..=16) the selected track listens to (0: all).
    channel: Arc<AtomicU8>,
}

/// Which of the ports to open: the one the project asks for if it is there, else the first
/// that is not a system "Through" port. A port another input uses (`avoided`) is never taken.
fn pick_port(names: &[String], preferred: Option<&str>, avoided: Option<&str>) -> Option<usize> {
    let usable = |name: &str| !name.is_empty() && avoided != Some(name);
    preferred
        .and_then(|want| names.iter().position(|n| n == want && usable(n)))
        .or_else(|| {
            names
                .iter()
                .position(|n| !n.to_lowercase().contains("through") && usable(n))
        })
}

/// The channel of a channel message, sent ahead of it: the instruments that choose an
/// articulation by channel and MPE recording both need it.
pub fn channel_of(msg: &[u8]) -> Option<LiveNote> {
    // The sustain pedal speaks for the whole keyboard.
    matches!(
        parse(msg),
        Some(
            LiveNote::On { .. }
                | LiveNote::Off { .. }
                | LiveNote::Bend { .. }
                | LiveNote::Pressure { .. }
                | LiveNote::Modulation { .. }
                | LiveNote::Control { .. }
        )
    )
    .then(|| LiveNote::Channel { val: msg[0] & 0x0f })
}

/// Whether a track listening to `channel` (0: all) takes `msg`. Note Offs and the pedal
/// coming up always pass, so no note hangs when the channel is changed.
fn heard(msg: &[u8], channel: u8) -> bool {
    let Some(&status) = msg.first() else {
        return false;
    };
    let releases = status & 0xf0 == 0x80
        || status & 0xf0 == 0x90 && msg.get(2) == Some(&0)
        || status & 0xf0 == 0xb0 && msg.get(2).is_some_and(|&v| v < 64);
    channel == 0 || releases || status & 0x0f == channel - 1
}

/// The note, controller, pitch bend or channel pressure in a raw MIDI message, if it is one
/// (Note On with velocity 0 is a Note Off). [`channel_of`] gives the channel; other messages are ignored.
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
            let [_, first, second, ..] = *msg else {
                return None;
            };
            if first > 127 {
                return None;
            }
            match status & 0xf0 {
                0xb0 => {
                    let val = second.min(127);
                    match first {
                        crate::recorder::SUSTAIN => Some(LiveNote::Sustain { val }),
                        crate::recorder::MODULATION_WHEEL => Some(LiveNote::Modulation { val }),
                        // 120-127 are channel mode messages (all notes off...), not data.
                        120.. => None,
                        number => Some(LiveNote::Control { number, val }),
                    }
                }
                0x90 if second > 0 => Some(LiveNote::On {
                    pitch: first,
                    vel: second.min(127),
                }),
                0x90 | 0x80 => Some(LiveNote::Off { pitch: first }),
                _ => None,
            }
        }
    }
}

impl Default for MidiIn {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiIn {
    pub fn new() -> Self {
        // Bounded: a device that floods the port cannot fill the memory.
        let (tx, rx) = sync_channel(4096);
        let mut midi = Self {
            connection: None,
            port: None,
            avoided: None,
            preferred: None,
            tx,
            rx,
            controllers: sync_channel(1024),
            last_try: None,
            channel: Arc::default(),
        };
        midi.connect();
        midi
    }

    /// Notes, bend and pressure from other channels than `channel` (1..=16; 0: all) are left
    /// out from now on.
    pub fn listen_to(&self, channel: u8) {
        self.channel.store(channel, Ordering::Relaxed);
    }

    /// The name of the connected keyboard.
    pub fn port_name(&self) -> Option<&str> {
        self.port.as_deref()
    }

    /// Keeps away from the port named `name` (or stops doing so with `None`): a connection to
    /// it is closed, and the keyboard is looked for on the other ports.
    pub fn avoid(&mut self, name: Option<&str>) {
        if self.avoided.as_deref() == name {
            return;
        }
        self.avoided = name.map(str::to_string);
        if self.port.is_some() && self.port == self.avoided {
            self.connection = None;
            self.port = None;
        }
        // Look again at once: the port that was avoided may be the keyboard.
        self.last_try = None;
    }

    /// Asks for the port named `name` (or any keyboard again with `None`): a connection to
    /// another port is closed, and the wanted one is opened as soon as it is there.
    pub fn prefer(&mut self, name: Option<&str>) {
        if self.preferred.as_deref() == name {
            return;
        }
        self.preferred = name.map(str::to_string);
        if self.preferred.is_some() && self.port != self.preferred {
            self.connection = None;
            self.port = None;
        }
        self.last_try = None;
    }

    fn connect(&mut self) {
        self.last_try = Some(Instant::now());
        let Ok(input) = MidiInput::new("Pro Wave") else {
            return;
        };
        let ports = input.ports();
        let names: Vec<String> = ports
            .iter()
            .map(|p| input.port_name(p).unwrap_or_default())
            .collect();
        let Some(index) = pick_port(&names, self.preferred.as_deref(), self.avoided.as_deref())
        else {
            return;
        };
        let (port, name) = (&ports[index], names[index].clone());
        let tx = self.tx.clone();
        let controllers = self.controllers.0.clone();
        let seen_as = name.clone();
        let mut zones = prowave_midi::mpe::Detector::default();
        let wanted = self.channel.clone();
        match input.connect(
            port,
            "prowave-in",
            move |_stamp, msg, _| {
                crate::lantern::record(crate::lantern::Dir::In, &seen_as, msg);
                if let Some(control) = controller(msg) {
                    let _ = controllers.try_send(control);
                }
                // An MPE zone is announced on the manager channel, whatever the track hears.
                if let [status @ 0xb0..=0xbf, number, value, ..] = *msg {
                    if let Some(zone) = zones.control(status & 0x0f, number, value) {
                        let _ = tx.try_send(LiveNote::Zone {
                            members: zone.members,
                        });
                    }
                }
                if !heard(msg, wanted.load(Ordering::Relaxed)) {
                    return;
                }
                if let Some(channel) = channel_of(msg) {
                    let _ = tx.try_send(channel);
                }
                if let Some(note) = parse(msg) {
                    let _ = tx.try_send(note);
                }
            },
            (),
        ) {
            Ok(connection) => {
                tracing::info!("MIDI input: {name}");
                self.connection = Some(connection);
                self.port = Some(name);
            }
            Err(e) => tracing::warn!("cannot open MIDI input {name}: {e}"),
        }
    }

    /// Appends the Control Changes received since the last call to `out`.
    pub fn poll_controllers(&mut self, out: &mut Vec<Controller>) {
        while let Ok(control) = self.controllers.1.try_recv() {
            out.push(control);
        }
    }

    /// Appends the notes played since the last call to `out`.
    pub fn poll(&mut self, out: &mut Vec<LiveNote>) {
        if self.connection.is_none() && self.last_try.is_none_or(|t| t.elapsed() >= RESCAN) {
            self.connect();
        }
        while let Ok(note) = self.rx.try_recv() {
            out.push(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_hears_its_channel_and_every_release() {
        let on = |channel: u8| [0x90 | channel, 60, 100];
        assert!(heard(&on(0), 0) && heard(&on(9), 0));
        assert!(heard(&on(2), 3) && !heard(&on(3), 3));
        assert!(!heard(&[0xe1, 0, 64], 1));
        for release in [[0x85, 60, 0], [0x95, 60, 0], [0xb5, 64, 0]] {
            assert!(heard(&release, 1), "{release:?}");
        }
        assert!(!heard(&[0xb5, 64, 127], 1));
        assert!(!heard(&[], 0));
    }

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
        assert_eq!(parse(&[0xb0, 123, 0]), None, "all notes off");
        assert_eq!(parse(&[0xf8]), None, "clock");
        assert_eq!(parse(&[0x90, 60]), None, "cut short");
        assert_eq!(parse(&[0x90, 200, 100]), None, "pitch out of range");
        assert_eq!(parse(&[]), None);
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
        let mut heard = Vec::new();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while midi.port_name() != Some(listed.as_str()) && std::time::Instant::now() < until {
            midi.poll(&mut heard);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if midi.port_name() != Some(listed.as_str()) {
            println!("the input did not connect: skipped");
            return;
        }
        assert!(source.send(&[0x93, 64, 90]).is_ok());
        assert!(source.send(&[0xf8]).is_ok());
        let seen = loop {
            midi.poll(&mut heard);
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
    fn the_wanted_port_wins_when_it_is_there() {
        let names: Vec<String> = ["Midi Through", "Keys A", "Keys B"]
            .map(String::from)
            .to_vec();
        // Nothing asked for: the first one that is not the system's Through port.
        assert_eq!(pick_port(&names, None, None), Some(1));
        assert_eq!(pick_port(&names, Some("Keys B"), None), Some(2));
        // The wanted port is gone: any keyboard does.
        assert_eq!(pick_port(&names, Some("Keys C"), None), Some(1));
        // A port another input uses is left alone, even when it is the wanted one.
        assert_eq!(pick_port(&names, Some("Keys B"), Some("Keys B")), Some(1));
        assert_eq!(pick_port(&names, None, Some("Keys A")), Some(2));
        assert_eq!(pick_port(&[], Some("Keys A"), None), None);
    }

    #[test]
    fn other_controllers_are_live_events() {
        assert_eq!(
            parse(&[0xb0, 1, 127]),
            Some(LiveNote::Modulation { val: 127 })
        );
        assert_eq!(
            parse(&[0xb1, 11, 80]),
            Some(LiveNote::Control {
                number: 11,
                val: 80
            })
        );
    }

    #[test]
    fn channel_messages_say_their_channel() {
        assert_eq!(
            channel_of(&[0x93, 60, 100]),
            Some(LiveNote::Channel { val: 3 })
        );
        for msg in [
            &[0x93, 60, 0][..],
            &[0x83, 60, 64],
            &[0xe3, 0, 64],
            &[0xd3, 9],
            &[0xb3, 74, 9],
        ] {
            assert_eq!(
                channel_of(msg),
                Some(LiveNote::Channel { val: 3 }),
                "{msg:?}"
            );
        }
        assert_eq!(channel_of(&[0xb3, 64, 127]), None, "the pedal");
        assert_eq!(channel_of(&[]), None);
    }
}
