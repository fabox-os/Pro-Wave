//! Lantern (Window > Lantern): every MIDI port on this computer and what goes through it, to
//! watch and troubleshoot a MIDI rig from inside Pro Wave.
//!
//! - **Ports:** the outputs and the inputs, which output gets the project's MIDI Clock or Time
//!   Code, and which tracks send to it.
//! - **Activity:** the messages Pro Wave sends and receives, decoded, newest first, with the
//!   time they passed. MIDI Clock ticks and Active Sensing are left out of the list (they would
//!   bury everything else); the clock is read instead.
//! - **Clock:** per port, the tempo its MIDI Clock gives and how steady it is.
//! - **Tools:** a test note, and All Notes Off, to any output port and channel.
//!
//! The senders and receivers call [`record`] from their own threads; the window reads a copy.
//! Nothing here runs on the audio thread.
use web_time::Instant;

use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::OnceLock;
/// Which way a message went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    In,
    Out,
}

/// One message in the activity list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub dir: Dir,
    pub port: String,
    /// The first [`MAX_BYTES`] bytes.
    pub bytes: Vec<u8>,
    /// The message's real length.
    pub len: usize,
    /// Seconds since Pro Wave started.
    pub at: f64,
}

/// What a port's MIDI Clock says.
#[derive(Clone, Debug, PartialEq)]
pub struct ClockReading {
    pub dir: Dir,
    pub port: String,
    pub bpm: f64,
    /// The standard deviation of the time between two ticks, in milliseconds.
    pub jitter_ms: f64,
}

/// The window's state.
pub struct Lantern {
    pub open: bool,
    pub paused: bool,
    /// What the list showed when it was paused.
    pub frozen: Option<(Vec<Entry>, Vec<ClockReading>)>,
    pub out_ports: Vec<String>,
    pub in_ports: Vec<String>,
    pub refreshed: Option<Instant>,
    /// The port and channel (1-16) the tools send to.
    pub test_port: Option<String>,
    pub test_channel: u8,
}

impl Default for Lantern {
    fn default() -> Self {
        Self {
            open: false,
            paused: false,
            frozen: None,
            out_ports: Vec::new(),
            in_ports: Vec::new(),
            refreshed: None,
            test_port: None,
            test_channel: 1,
        }
    }
}

impl Lantern {
    /// Makes the window list the ports again at its next frame.
    pub fn refresh_ports(&mut self) {
        self.refreshed = None;
    }
}

/// Notes a MIDI message that went out of, or came into, `port`. Called from the sending and
/// receiving threads: it takes a lock for a moment and never waits on anything else.
pub fn record(dir: Dir, port: &str, bytes: &[u8]) {
    let at = now_secs();
    log().add(dir, port, bytes, at);
}

/// The activity list, newest first (for the tests).
#[cfg(test)]
pub fn recent() -> Vec<Entry> {
    log().snapshot(now_secs()).0
}

/// The names of the MIDI input ports on this computer.
pub fn input_ports() -> Vec<String> {
    let Ok(input) = midir::MidiInput::new("Pro Wave") else {
        return Vec::new();
    };
    input
        .ports()
        .iter()
        .filter_map(|p| input.port_name(p).ok())
        .filter(|n| !n.to_lowercase().contains("through"))
        .collect()
}

/// A MIDI message in words: "Note On C3 velocity 100, channel 1".
pub fn describe(bytes: &[u8], len: usize) -> String {
    let Some(&status) = bytes.first() else {
        return String::new();
    };
    let data = |i: usize| bytes.get(i).copied().unwrap_or(0);
    if status < 0x80 {
        return format!("Data byte {status:02X}");
    }
    if status < 0xf0 {
        let channel = (status & 0x0f) + 1;
        let text = match status & 0xf0 {
            0x80 => format!("Note Off {} velocity {}", note_name(data(1)), data(2)),
            0x90 if data(2) == 0 => format!("Note Off {}", note_name(data(1))),
            0x90 => format!("Note On {} velocity {}", note_name(data(1)), data(2)),
            0xa0 => format!("Key Pressure {} {}", note_name(data(1)), data(2)),
            0xb0 => match controller_name(data(1)) {
                Some(name) => format!("Controller {} {} = {}", data(1), name, data(2)),
                None => format!("Controller {} = {}", data(1), data(2)),
            },
            0xc0 => format!("Program Change {}", u32::from(data(1)) + 1),
            0xd0 => format!("Channel Pressure {}", data(1)),
            _ => {
                let bend = i32::from(data(1)) | (i32::from(data(2)) << 7);
                format!("Pitch Bend {:+}", bend - 8192)
            }
        };
        return format!("{text}, channel {channel}");
    }
    match status {
        0xf0 => format!("System Exclusive, {len} bytes"),
        0xf1 => format!("Time Code Quarter Frame {}", data(1) >> 4),
        0xf2 => format!(
            "Song Position {}",
            i32::from(data(1)) | (i32::from(data(2)) << 7)
        ),
        0xf3 => format!("Song Select {}", data(1)),
        0xf6 => "Tune Request".to_string(),
        0xf8 => "Clock".to_string(),
        0xfa => "Start".to_string(),
        0xfb => "Continue".to_string(),
        0xfc => "Stop".to_string(),
        0xfe => "Active Sensing".to_string(),
        0xff => "System Reset".to_string(),
        _ => format!("Status {status:02X}"),
    }
}

pub fn log() -> std::sync::MutexGuard<'static, Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn now_secs() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// A pitch as Logic names it: 60 is C3.
pub fn note_name(pitch: u8) -> String {
    format!(
        "{}{}",
        NOTE_NAMES[usize::from(pitch % 12)],
        i32::from(pitch) / 12 - 2
    )
}

/// What the common controllers are called.
fn controller_name(number: u8) -> Option<&'static str> {
    Some(match number {
        0 => "Bank Select MSB",
        1 => "Modulation",
        2 => "Breath",
        7 => "Volume",
        10 => "Pan",
        11 => "Expression",
        32 => "Bank Select LSB",
        64 => "Sustain",
        65 => "Portamento",
        66 => "Sostenuto",
        67 => "Soft Pedal",
        91 => "Reverb Send",
        93 => "Chorus Send",
        120 => "All Sound Off",
        121 => "Reset Controllers",
        123 => "All Notes Off",
        _ => return None,
    })
}

/// The activity list and the clock ticks, behind one lock.
#[derive(Default)]
pub struct Log {
    pub entries: VecDeque<Entry>,
    pub ticks: HashMap<(Dir, String), VecDeque<f64>>,
}

impl Log {
    /// Notes one message passing at time `at`.
    pub fn add(&mut self, dir: Dir, port: &str, bytes: &[u8], at: f64) {
        match bytes.first() {
            None => {}
            // Active Sensing: a heartbeat, not worth a row.
            Some(0xfe) => {}
            // A clock tick goes to the clock reading, not to the list.
            Some(0xf8) => {
                let ticks = self.ticks.entry((dir, port.to_string())).or_default();
                if ticks.back().is_some_and(|last| at - last > CLOCK_GAP) {
                    ticks.clear();
                }
                if ticks.len() == MAX_TICKS {
                    ticks.pop_front();
                }
                ticks.push_back(at);
            }
            Some(_) => {
                if self.entries.len() == MAX_ENTRIES {
                    self.entries.pop_front();
                }
                self.entries.push_back(Entry {
                    dir,
                    port: port.to_string(),
                    bytes: bytes[..bytes.len().min(MAX_BYTES)].to_vec(),
                    len: bytes.len(),
                    at,
                });
            }
        }
    }

    /// The activity, newest first, and the clock readings of the ports whose clock is running.
    pub fn snapshot(&self, now: f64) -> (Vec<Entry>, Vec<ClockReading>) {
        let entries = self.entries.iter().rev().cloned().collect();
        let mut clocks: Vec<ClockReading> = self
            .ticks
            .iter()
            .filter(|(_, t)| t.back().is_some_and(|last| now - last <= CLOCK_GAP))
            .filter_map(|((dir, port), t)| {
                let (bpm, jitter_ms) = clock_reading(t)?;
                Some(ClockReading {
                    dir: *dir,
                    port: port.clone(),
                    bpm,
                    jitter_ms,
                })
            })
            .collect();
        clocks.sort_by(|a, b| (a.port.as_str(), a.dir as u8).cmp(&(b.port.as_str(), b.dir as u8)));
        (entries, clocks)
    }
}

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Messages kept in the activity list.
pub const MAX_ENTRIES: usize = 500;

/// Clock ticks kept per port: four quarter notes at 24 to the quarter.
pub const MAX_TICKS: usize = 97;

/// Bytes kept of one message (a System Exclusive message is longer: its length is kept).
pub const MAX_BYTES: usize = 32;

/// A gap this long between two clock ticks means the clock stopped: the next tick starts over.
const CLOCK_GAP: f64 = 1.0;

/// The tempo and steadiness of a clock from the times of its ticks (seconds): 24 ticks to a
/// quarter note, so a tick every 20.83 ms is 120 BPM. `None` until there are enough ticks to
/// say.
pub fn clock_reading(ticks: &VecDeque<f64>) -> Option<(f64, f64)> {
    if ticks.len() < 13 {
        return None;
    }
    let gaps: Vec<f64> = ticks
        .iter()
        .zip(ticks.iter().skip(1))
        .map(|(a, b)| b - a)
        .collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    if !(mean.is_finite() && mean > 0.0) {
        return None;
    }
    let var = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64;
    Some((60.0 / (mean * 24.0), var.sqrt() * 1000.0))
}
