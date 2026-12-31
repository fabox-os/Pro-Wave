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

use crate::i18n::tr;
use crate::midi_out::MidiOut;
use crate::model::Project;
use egui::{vec2, Align2, Color32, FontId, RichText, ScrollArea, Sense};
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Messages kept in the activity list.
const MAX_ENTRIES: usize = 500;
/// Clock ticks kept per port: four quarter notes at 24 to the quarter.
const MAX_TICKS: usize = 97;
/// Bytes kept of one message (a System Exclusive message is longer: its length is kept).
const MAX_BYTES: usize = 32;
/// A gap this long between two clock ticks means the clock stopped: the next tick starts over.
const CLOCK_GAP: f64 = 1.0;
/// How often the window asks the system for its ports again.
const PORT_REFRESH: Duration = Duration::from_secs(3);
const ACCENT: Color32 = Color32::from_rgb(0x67, 0xd8, 0xc6);
const IN_BLUE: Color32 = Color32::from_rgb(0x85, 0xb9, 0xf6);
const OUT_GREEN: Color32 = Color32::from_rgb(0x83, 0xdf, 0xb9);
const INK: Color32 = Color32::from_rgb(0xe4, 0xef, 0xf5);
const MUTED: Color32 = Color32::from_rgb(0x92, 0xa5, 0xb9);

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

/// The activity list and the clock ticks, behind one lock.
#[derive(Default)]
struct Log {
    entries: VecDeque<Entry>,
    ticks: HashMap<(Dir, String), VecDeque<f64>>,
}

impl Log {
    /// Notes one message passing at time `at`.
    fn add(&mut self, dir: Dir, port: &str, bytes: &[u8], at: f64) {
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
    fn snapshot(&self, now: f64) -> (Vec<Entry>, Vec<ClockReading>) {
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

fn log() -> std::sync::MutexGuard<'static, Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_secs() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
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

/// Fills the list with a short, made-up session (for the layout pictures): a track's notes
/// going out, a keyboard coming in, and two clocks running.
pub fn demo() {
    // Times from a few seconds in, so none is before the start.
    let now = now_secs().max(6.0);
    let mut log = log();
    let rows: [(f64, Dir, &str, &[u8]); 9] = [
        (4.2, Dir::Out, "IAC Driver Bus 1", &[0xc0, 4]),
        (3.9, Dir::Out, "IAC Driver Bus 1", &[0xb0, 7, 100]),
        (3.5, Dir::In, "Keystation 49", &[0x90, 60, 96]),
        (3.4, Dir::Out, "IAC Driver Bus 1", &[0x90, 64, 90]),
        (3.1, Dir::In, "Keystation 49", &[0xb0, 64, 127]),
        (2.6, Dir::In, "Keystation 49", &[0xe0, 0, 72]),
        (2.0, Dir::Out, "IAC Driver Bus 1", &[0x80, 64, 0]),
        (
            1.2,
            Dir::Out,
            "IAC Driver Bus 1",
            &[0xf0, 0x7e, 0x7f, 6, 1, 0xf7],
        ),
        (0.4, Dir::In, "Keystation 49", &[0x80, 60, 40]),
    ];
    for (ago, dir, port, bytes) in rows {
        log.add(dir, port, bytes, now - ago);
    }
    for k in 0..40 {
        let t = now - 1.0 + f64::from(k) * 0.020_833;
        log.add(
            Dir::Out,
            "IAC Driver Bus 1",
            &[0xf8],
            t + 0.000_08 * f64::from(k % 3),
        );
        log.add(Dir::In, "Keystation 49", &[0xf8], t + 0.0004);
    }
}

/// Empties the activity list (the clock readings go on).
pub fn clear() {
    log().entries.clear();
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

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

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

/// The window's state.
pub struct Lantern {
    pub open: bool,
    paused: bool,
    /// What the list showed when it was paused.
    frozen: Option<(Vec<Entry>, Vec<ClockReading>)>,
    out_ports: Vec<String>,
    in_ports: Vec<String>,
    refreshed: Option<Instant>,
    /// The port and channel (1-16) the tools send to.
    test_port: Option<String>,
    test_channel: u8,
    #[cfg(test)]
    controls: HashMap<&'static str, egui::Rect>,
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
            #[cfg(test)]
            controls: HashMap::new(),
        }
    }
}

impl Lantern {
    /// Makes the window list the ports again at its next frame.
    pub fn refresh_ports(&mut self) {
        self.refreshed = None;
    }
}

/// The tracks of `p` that send to `port`, by name.
fn tracks_sending_to(p: &Project, port: &str) -> Vec<String> {
    crate::midi_out::routes_of(p)
        .iter()
        .zip(&p.tracks)
        .filter(|(r, _)| r.port.as_deref() == Some(port))
        .map(|(_, t)| t.name.clone())
        .collect()
}

/// A port's name cut to fit a column.
fn short(name: &str, width: usize) -> String {
    if name.chars().count() <= width {
        name.to_string()
    } else {
        let head: String = name.chars().take(width.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

#[derive(Clone, Debug)]
struct PortRow {
    name: String,
    connected: bool,
    badges: Vec<String>,
}

/// Show both enumerated physical/virtual devices and project routes whose devices are absent.
/// The latter cannot send a test message, but are useful diagnostics.
fn routed_ports(p: &Project, state: &Lantern, dir: Dir) -> Vec<PortRow> {
    let ports = if dir == Dir::In {
        &state.in_ports
    } else {
        &state.out_ports
    };
    let mut names = ports.clone();
    let mut remember = |port: Option<&str>| {
        if let Some(port) = port.filter(|name| !name.is_empty()) {
            if !names.iter().any(|name| name == port) {
                names.push(port.into());
            }
        }
    };
    if dir == Dir::In {
        remember(p.midi_in_port.as_deref());
        remember(p.midi_clock_in.as_deref());
        remember(p.mtc_in.as_deref());
    } else {
        remember(p.midi_clock_out.as_deref());
        remember(p.mtc_out.as_deref());
        for route in crate::midi_out::routes_of(p) {
            remember(route.port.as_deref());
        }
    }
    names
        .into_iter()
        .map(|name| {
            let mut badges = Vec::new();
            if dir == Dir::In {
                if p.midi_in_port.as_deref() == Some(name.as_str()) {
                    badges.push(tr("MIDI Input").into());
                }
                if p.midi_clock_in.as_deref() == Some(name.as_str()) {
                    badges.push(tr("Clock").into());
                }
                if p.mtc_in.as_deref() == Some(name.as_str()) {
                    badges.push("MTC".into());
                }
            } else {
                if p.midi_clock_out.as_deref() == Some(name.as_str()) {
                    badges.push(tr("Clock").into());
                }
                if p.mtc_out.as_deref() == Some(name.as_str()) {
                    badges.push("MTC".into());
                }
                badges.extend(tracks_sending_to(p, &name));
            }
            let connected = ports.contains(&name);
            PortRow {
                name,
                connected,
                badges,
            }
        })
        .collect()
}

fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.13))
        .corner_radius(4)
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.40)))
        .inner_margin(egui::Margin::symmetric(7, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(color));
        });
}

fn port_card(ui: &mut egui::Ui, rows: &[PortRow], dir: Dir) {
    let (label, colour, arrow) = if dir == Dir::In {
        (tr("Input"), IN_BLUE, "←")
    } else {
        (tr("Output"), OUT_GREEN, "→")
    };
    crate::studio_panel::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{arrow}  {label}"))
                    .strong()
                    .color(colour),
            );
            pill(
                ui,
                &rows.iter().filter(|r| r.connected).count().to_string(),
                colour,
            );
        });
        if rows.is_empty() {
            ui.label(RichText::new(tr("No ports")).color(MUTED));
            return;
        }
        ScrollArea::vertical()
            .id_salt(("lantern_ports", dir))
            .max_height(122.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for row in rows {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(short(&row.name, 45)).strong().color(INK))
                            .on_hover_text(&row.name);
                        if !row.connected {
                            pill(ui, tr("Not connected"), Color32::from_rgb(0xea, 0xb0, 0x68));
                        }
                    });
                    if !row.badges.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for name in &row.badges {
                                ui.label(RichText::new(short(name, 35)).small().color(colour))
                                    .on_hover_text(name);
                            }
                        });
                    }
                    ui.add_space(3.0);
                }
            });
    });
}

fn ports_section(ui: &mut egui::Ui, p: &Project, state: &mut Lantern) {
    let inputs = routed_ports(p, state, Dir::In);
    let outputs = routed_ports(p, state, Dir::Out);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Ports and routing")).strong().color(INK));
        let refresh = ui.button(tr("Refresh ports"));
        #[cfg(test)]
        state.controls.insert("refresh", refresh.rect);
        if refresh.clicked() {
            state.refresh_ports();
        }
    });
    if ui.available_width() >= 510.0 {
        ui.columns(2, |cols| {
            port_card(&mut cols[0], &inputs, Dir::In);
            port_card(&mut cols[1], &outputs, Dir::Out);
        });
    } else {
        port_card(ui, &inputs, Dir::In);
        port_card(ui, &outputs, Dir::Out);
    }
}

fn clock_section(ui: &mut egui::Ui, clocks: &[ClockReading]) {
    crate::studio_panel::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Clock")).strong().color(INK));
            pill(ui, &clocks.len().to_string(), ACCENT);
        });
        if clocks.is_empty() {
            ui.label(RichText::new(tr("Nothing yet")).color(MUTED));
        }
        ScrollArea::vertical()
            .id_salt("lantern_clocks")
            .max_height(120.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for clock in clocks {
                    let (arrow, colour) = if clock.dir == Dir::Out {
                        ("→", OUT_GREEN)
                    } else {
                        ("←", IN_BLUE)
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{arrow} {}", short(&clock.port, 25)))
                                .color(colour),
                        )
                        .on_hover_text(&clock.port);
                        ui.label(
                            RichText::new(format!("{:.1} BPM", clock.bpm))
                                .monospace()
                                .strong()
                                .color(INK),
                        );
                        ui.label(
                            RichText::new(format!("±{:.2} ms", clock.jitter_ms))
                                .monospace()
                                .color(MUTED),
                        );
                    });
                }
            });
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ToolAction {
    Test { port: String, channel: u8 },
    Panic { port: String },
}

/// Return an actual send operation only for a currently enumerated output and active sender.
fn tools_section(ui: &mut egui::Ui, state: &mut Lantern, sender_ready: bool) -> Option<ToolAction> {
    let mut action = None;
    crate::studio_panel::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(tr("Tools")).strong().color(INK));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Port"));
            let shown = state
                .test_port
                .as_deref()
                .map_or_else(|| tr("No ports").to_string(), |t| short(t, 26));
            ui.add_enabled_ui(!state.out_ports.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("lantern_port")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for port in &state.out_ports {
                            ui.selectable_value(&mut state.test_port, Some(port.clone()), port);
                        }
                    });
            });
            ui.label(tr("Channel"));
            ui.add(egui::DragValue::new(&mut state.test_channel).range(1..=16));
        });
        let port = state
            .test_port
            .as_ref()
            .filter(|port| sender_ready && state.out_ports.contains(port))
            .cloned();
        ui.horizontal_wrapped(|ui| {
            let test = ui.add_enabled(port.is_some(), egui::Button::new(tr("Send Test Note")));
            #[cfg(test)]
            state.controls.insert("test", test.rect);
            if test.clicked() {
                if let Some(port) = port.clone() {
                    action = Some(ToolAction::Test {
                        port,
                        channel: state.test_channel.clamp(1, 16),
                    });
                }
            }
            let panic = ui
                .add_enabled(port.is_some(), egui::Button::new(tr("All Notes Off")))
                .on_hover_text(tr("All 16 channels"));
            #[cfg(test)]
            state.controls.insert("panic", panic.rect);
            if panic.clicked() {
                if let Some(port) = port {
                    action = Some(ToolAction::Panic { port });
                }
            }
        });
    });
    action
}

fn activity_row(ui: &mut egui::Ui, entry: &Entry) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 39.0), Sense::hover());
    let g = ui.painter_at(rect);
    let (arrow, colour) = if entry.dir == Dir::Out {
        ("→", OUT_GREEN)
    } else {
        ("←", IN_BLUE)
    };
    g.rect_filled(rect.shrink(1.0), 5.0, Color32::from_rgb(0x28, 0x28, 0x2a));
    g.rect_filled(
        egui::Rect::from_min_size(rect.left_top() + vec2(3.0, 5.0), vec2(3.0, 29.0)),
        1.5,
        colour,
    );
    let small = FontId::monospace(11.0);
    let text = FontId::proportional(13.0);
    let left = rect.left() + 13.0;
    let usable = (rect.right() - left - 12.0).max(0.0);
    let head = crate::mixer::elide(
        &g,
        &format!("{arrow}  {:9.3}   {}", entry.at, entry.port),
        &small,
        usable,
    );
    let message = describe(&entry.bytes, entry.len);
    let detail = crate::mixer::elide(&g, &message, &text, usable);
    g.text(
        egui::pos2(left, rect.top() + 5.0),
        Align2::LEFT_TOP,
        head,
        small,
        colour,
    );
    g.text(
        egui::pos2(left, rect.top() + 20.0),
        Align2::LEFT_TOP,
        detail,
        text,
        INK,
    );
    response.on_hover_text(format!(
        "{}
{}",
        entry.port, message
    ));
}

fn activity_section(
    ui: &mut egui::Ui,
    state: &mut Lantern,
    entries: &[Entry],
    clocks: &[ClockReading],
) {
    crate::studio_panel::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Activity")).strong().color(INK));
            pill(ui, &entries.len().to_string(), ACCENT);
            let label = if state.paused {
                tr("Resume")
            } else {
                tr("Pause")
            };
            let pause = ui.button(label);
            #[cfg(test)]
            state.controls.insert("pause", pause.rect);
            if pause.clicked() {
                state.paused = !state.paused;
                state.frozen = state.paused.then(|| (entries.to_vec(), clocks.to_vec()));
            }
            let clear_button = ui.button(tr("Clear"));
            #[cfg(test)]
            state.controls.insert("clear", clear_button.rect);
            if clear_button.clicked() {
                clear();
                state.frozen = None;
                state.paused = false;
            }
        });
        if entries.is_empty() {
            ui.label(RichText::new(tr("Nothing yet")).color(MUTED));
        }
        ScrollArea::vertical()
            .id_salt("lantern_activity")
            .max_height(240.0)
            .auto_shrink([false, true])
            .show_rows(ui, 39.0, entries.len(), |ui, range| {
                for e in &entries[range] {
                    activity_row(ui, e);
                }
            });
    });
}

/// Draw the live dashboard while it is open. Hardware is read on a bounded timer;
/// activity and clock data always come from the MIDI log (or its explicit pause snapshot).
pub fn show(ctx: &egui::Context, p: &Project, state: &mut Lantern, out: Option<&MidiOut>) {
    if !state.open {
        return;
    }
    if state.refreshed.is_none_or(|t| t.elapsed() >= PORT_REFRESH) {
        state.out_ports = crate::midi_out::ports();
        state.in_ports = input_ports();
        state.refreshed = Some(Instant::now());
        if state
            .test_port
            .as_ref()
            .is_none_or(|t| !state.out_ports.contains(t))
        {
            state.test_port = state.out_ports.first().cloned();
        }
    }
    let (entries, clocks) = match (&state.frozen, state.paused) {
        (Some(frozen), true) => frozen.clone(),
        _ => log().snapshot(now_secs()),
    };
    let mut open = true;
    let screen = ctx.content_rect();
    let size = [
        (screen.width() - 34.0).clamp(240.0, 590.0),
        (screen.height() - 62.0).clamp(220.0, 460.0),
    ];
    let mut action = None;
    egui::Window::new(tr("Lantern"))
        .title_bar(false)
        .collapsible(false)
        .open(&mut open)
        .default_size(size)
        .min_width(230.0)
        .frame(crate::studio_panel::frame(ACCENT))
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, ACCENT);
            crate::studio_panel::window_header(ui, tr("MIDI monitor"), tr("Lantern"), ACCENT);
            ScrollArea::vertical()
                .id_salt("lantern_dashboard")
                .auto_shrink([false, false])
                .max_height((screen.height() - 80.0).max(180.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pill(
                            ui,
                            if state.paused {
                                tr("Paused")
                            } else {
                                tr("Monitoring")
                            },
                            if state.paused { MUTED } else { ACCENT },
                        );
                        pill(
                            ui,
                            &format!("{} {}", tr("Input"), state.in_ports.len()),
                            IN_BLUE,
                        );
                        pill(
                            ui,
                            &format!("{} {}", tr("Output"), state.out_ports.len()),
                            OUT_GREEN,
                        );
                    });
                    ui.add_space(4.0);
                    ports_section(ui, p, state);
                    ui.add_space(4.0);
                    clock_section(ui, &clocks);
                    ui.add_space(4.0);
                    action = tools_section(ui, state, out.is_some());
                    ui.add_space(4.0);
                    activity_section(ui, state, &entries, &clocks);
                });
        });
    if let Some(out) = out {
        match action {
            Some(ToolAction::Test { port, channel }) => out.test_note(&port, channel),
            Some(ToolAction::Panic { port }) => out.all_notes_off(&port),
            None => {}
        }
    }
    state.open = open;
    ctx.request_repaint_after(Duration::from_millis(100));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(gap: f64, n: usize) -> VecDeque<f64> {
        (0..n).map(|i| 10.0 + i as f64 * gap).collect()
    }

    #[test]
    fn notes_are_named_as_logic_names_them() {
        assert_eq!(note_name(60), "C3");
        assert_eq!(note_name(61), "C#3");
        assert_eq!(note_name(21), "A-1");
        assert_eq!(note_name(0), "C-2");
        assert_eq!(note_name(127), "G8");
    }

    #[test]
    fn messages_are_described_in_words() {
        let d = |b: &[u8]| describe(b, b.len());
        assert_eq!(d(&[0x90, 60, 100]), "Note On C3 velocity 100, channel 1");
        assert_eq!(d(&[0x90, 60, 0]), "Note Off C3, channel 1");
        assert_eq!(d(&[0x8f, 60, 64]), "Note Off C3 velocity 64, channel 16");
        assert_eq!(
            d(&[0xb2, 64, 127]),
            "Controller 64 Sustain = 127, channel 3"
        );
        assert_eq!(d(&[0xb0, 20, 5]), "Controller 20 = 5, channel 1");
        assert_eq!(d(&[0xc0, 0]), "Program Change 1, channel 1");
        assert_eq!(d(&[0xd0, 77]), "Channel Pressure 77, channel 1");
        assert_eq!(d(&[0xa0, 61, 9]), "Key Pressure C#3 9, channel 1");
        assert_eq!(d(&[0xe0, 0, 64]), "Pitch Bend +0, channel 1");
        assert_eq!(d(&[0xe0, 127, 127]), "Pitch Bend +8191, channel 1");
        assert_eq!(d(&[0xe0, 0, 0]), "Pitch Bend -8192, channel 1");
        assert_eq!(
            describe(&[0xf0, 0x7e, 0x7f], 120),
            "System Exclusive, 120 bytes"
        );
        assert_eq!(d(&[0xf2, 0x00, 0x01]), "Song Position 128");
        assert_eq!(d(&[0xf1, 0x35]), "Time Code Quarter Frame 3");
        assert_eq!(d(&[0xfa]), "Start");
        assert_eq!(d(&[0xfc]), "Stop");
        assert_eq!(d(&[0xff]), "System Reset");
        assert_eq!(d(&[0x40]), "Data byte 40");
        assert_eq!(d(&[]), "");
        // Missing data bytes read as zero instead of failing.
        assert_eq!(d(&[0x90]), "Note Off C-2, channel 1");
    }

    #[test]
    fn the_clock_gives_a_tempo_and_how_steady_it_is() {
        // 20.833 ms between ticks is 120 BPM, and perfectly even has no jitter.
        let (bpm, jitter) = clock_reading(&ticks(60.0 / 120.0 / 24.0, 50)).expect("enough ticks");
        assert!((bpm - 120.0).abs() < 1e-9, "{bpm}");
        assert!(jitter < 1e-9, "{jitter}");
        let (bpm, _) = clock_reading(&ticks(60.0 / 90.0 / 24.0, 20)).expect("enough ticks");
        assert!((bpm - 90.0).abs() < 1e-9, "{bpm}");
        // Alternate ticks 1 ms early and late: a jitter of about 1 ms.
        let mut t = VecDeque::new();
        let mut at = 5.0;
        for i in 0..40 {
            at += 0.020_833 + if i % 2 == 0 { 0.001 } else { -0.001 };
            t.push_back(at);
        }
        let (_, jitter) = clock_reading(&t).expect("enough ticks");
        assert!((jitter - 1.0).abs() < 0.1, "{jitter}");
        // Too few ticks, or none that move, say nothing.
        assert_eq!(clock_reading(&ticks(0.02, 5)), None);
        assert_eq!(clock_reading(&ticks(0.0, 30)), None);
    }

    #[test]
    fn the_log_keeps_messages_and_reads_the_clock_apart() {
        let mut log = Log::default();
        log.add(Dir::Out, "A", &[0x90, 60, 100], 1.0);
        log.add(Dir::In, "B", &[0xb0, 1, 5], 2.0);
        log.add(Dir::In, "B", &[0xfe], 2.5);
        log.add(Dir::In, "B", &[], 2.6);
        for i in 0..30 {
            log.add(Dir::Out, "A", &[0xf8], 3.0 + f64::from(i) * 0.020_833);
        }
        let (entries, clocks) = log.snapshot(3.6);
        // Newest first; ticks, Active Sensing and empty messages are not rows.
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].port.as_str(), entries[0].at), ("B", 2.0));
        assert_eq!(entries[1].dir, Dir::Out);
        assert_eq!(clocks.len(), 1);
        assert_eq!((clocks[0].port.as_str(), clocks[0].dir), ("A", Dir::Out));
        assert!((clocks[0].bpm - 120.0).abs() < 0.01, "{}", clocks[0].bpm);
        // A clock that stopped is no longer shown.
        let (_, later) = log.snapshot(9.0);
        assert!(later.is_empty());
    }

    #[test]
    fn the_list_is_bounded_and_a_stopped_clock_starts_over() {
        let mut log = Log::default();
        for i in 0..MAX_ENTRIES + 50 {
            log.add(Dir::In, "A", &[0x90, 60, 100], i as f64);
        }
        let (entries, _) = log.snapshot(0.0);
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].at, (MAX_ENTRIES + 49) as f64, "the newest stay");
        // A long message keeps its length but not all its bytes.
        let mut sysex = vec![0xf0];
        sysex.extend(std::iter::repeat_n(0x11, 5000));
        sysex.push(0xf7);
        log.add(Dir::Out, "A", &sysex, 1e6);
        let (entries, _) = log.snapshot(0.0);
        assert_eq!((entries[0].bytes.len(), entries[0].len), (MAX_BYTES, 5002));
        // Ticks 5 s apart are two clocks, not one slow one.
        let mut log = Log::default();
        for i in 0..20 {
            log.add(Dir::In, "C", &[0xf8], f64::from(i) * 0.02);
        }
        log.add(Dir::In, "C", &[0xf8], 20.0);
        let (_, clocks) = log.snapshot(20.1);
        assert!(clocks.is_empty(), "one tick after a gap says nothing yet");
        // The ticks of a port are bounded too.
        let mut log = Log::default();
        for i in 0..500 {
            log.add(Dir::In, "C", &[0xf8], f64::from(i) * 0.02);
        }
        assert!(log.ticks.values().all(|t| t.len() <= MAX_TICKS));
    }

    #[test]
    fn the_tracks_sending_to_a_port_are_the_external_midi_tracks_routed_to_it() {
        use crate::model::TrackKind;
        let mut p = Project::empty();
        let a = p.add_track(TrackKind::ExternalMidi);
        p.tracks[a].midi_port = Some("IAC Bus".to_string());
        let b = p.add_track(TrackKind::ExternalMidi);
        p.tracks[b].midi_port = Some("Other".to_string());
        // An instrument track that has a stale port left over does not send there.
        let c = p.add_track(TrackKind::Instrument);
        p.tracks[c].midi_port = Some("IAC Bus".to_string());
        assert_eq!(tracks_sending_to(&p, "IAC Bus"), [p.tracks[a].name.clone()]);
        assert!(tracks_sending_to(&p, "Nowhere").is_empty());
    }

    #[test]
    fn the_window_opens_from_the_menu_and_draws_in_every_state() {
        use crate::ui_test::Harness;
        let mut p = Project::empty();
        let mut s = crate::UiState::new();
        let mut h = Harness::new(1000.0, 800.0);
        // Closed, it draws nothing and asks nothing of the system.
        for _ in 0..2 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut s.lantern, None));
        }
        assert!(!s.lantern.open && s.lantern.refreshed.is_none());
        // Window > Lantern opens it and has it list the ports again.
        assert!(crate::menus::enabled("Lantern", &p, &s));
        crate::menus::apply("Lantern", &mut p, &mut s);
        assert!(s.lantern.open && s.lantern.refreshed.is_none());
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut s.lantern, None));
        }
        assert!(s.lantern.open && s.lantern.refreshed.is_some());
        // Paused, with a long list, a System Exclusive message and every clock, it still draws.
        let entries: Vec<Entry> = (0..300)
            .map(|i| Entry {
                dir: if i % 2 == 0 { Dir::In } else { Dir::Out },
                port: "A port with a very long name that has to be cut to fit".to_string(),
                bytes: vec![0xf0, 1, 2, 3],
                len: 5000,
                at: f64::from(i),
            })
            .collect();
        let clocks = vec![ClockReading {
            dir: Dir::Out,
            port: "IAC".to_string(),
            bpm: 120.0,
            jitter_ms: 0.03,
        }];
        s.lantern.paused = true;
        s.lantern.frozen = Some((entries, clocks));
        for _ in 0..3 {
            h.frame(vec![], |ui| show(ui.ctx(), &p, &mut s.lantern, None));
        }
        assert!(s.lantern.open);
    }

    #[test]
    fn long_port_names_are_cut_to_fit() {
        assert_eq!(short("IAC Driver Bus 1", 40), "IAC Driver Bus 1");
        assert_eq!(short("A very long MIDI port name indeed", 10), "A very lo…");
        assert_eq!(short("é".repeat(50).as_str(), 5).chars().count(), 5);
    }
    #[test]
    fn routed_dashboard_shows_connected_and_missing_project_device_status() {
        let mut p = Project::empty();
        let index = p.add_track(crate::model::TrackKind::ExternalMidi);
        p.tracks[index].midi_port = Some("Disconnected synth".into());
        p.midi_clock_in = Some("Clock controller".into());
        p.midi_in_port = Some("Keyboard".into());
        let state = Lantern {
            in_ports: vec!["Keyboard".into()],
            out_ports: vec!["Virtual synth".into()],
            ..Default::default()
        };
        let outs = routed_ports(&p, &state, Dir::Out);
        assert!(outs
            .iter()
            .any(|r| r.name == "Virtual synth" && r.connected));
        assert!(outs.iter().any(|r| r.name == "Disconnected synth"
            && !r.connected
            && r.badges.contains(&p.tracks[index].name)));
        let ins = routed_ports(&p, &state, Dir::In);
        assert!(ins
            .iter()
            .any(|r| r.name == "Clock controller" && !r.connected));
        assert!(ins
            .iter()
            .any(|r| r.name == "Keyboard" && r.connected && !r.badges.is_empty()));
    }

    #[test]
    fn actual_tool_button_gestures_emit_selected_port_channel_and_no_disconnected_send() {
        use crate::ui_test::Harness;
        let mut state = Lantern {
            out_ports: vec!["Test output".into()],
            test_port: Some("Test output".into()),
            test_channel: 4,
            ..Default::default()
        };
        let mut h = Harness::new(460.0, 230.0);
        let mut result = None;
        h.settle(|ui| {
            tools_section(ui, &mut state, true);
        });
        let button = state.controls["test"].center();
        h.click(button, |ui| {
            if let Some(action) = tools_section(ui, &mut state, true) {
                result = Some(action);
            }
        });
        assert_eq!(
            result.take(),
            Some(ToolAction::Test {
                port: "Test output".into(),
                channel: 4
            })
        );
        let button = state.controls["panic"].center();
        h.click(button, |ui| {
            if let Some(action) = tools_section(ui, &mut state, true) {
                result = Some(action);
            }
        });
        assert_eq!(
            result.take(),
            Some(ToolAction::Panic {
                port: "Test output".into()
            })
        );
        state.out_ports.clear();
        h.settle(|ui| {
            tools_section(ui, &mut state, true);
        });
        let button = state.controls["test"].center();
        h.click(button, |ui| {
            if let Some(action) = tools_section(ui, &mut state, true) {
                result = Some(action);
            }
        });
        assert!(result.is_none());
    }

    #[test]
    fn pause_and_resume_are_real_gestures_and_narrow_dashboard_draws() {
        use crate::ui_test::Harness;
        let p = Project::empty();
        let mut state = Lantern {
            open: true,
            refreshed: Some(Instant::now()),
            ..Default::default()
        };
        let entries = vec![Entry {
            dir: Dir::In,
            port: "Input".into(),
            bytes: vec![0x90, 60, 100],
            len: 3,
            at: 1.0,
        }];
        let clocks = vec![];
        let mut h = Harness::new(460.0, 300.0);
        h.settle(|ui| activity_section(ui, &mut state, &entries, &clocks));
        let button = state.controls["pause"].center();
        h.click(button, |ui| {
            activity_section(ui, &mut state, &entries, &clocks)
        });
        assert!(state.paused);
        assert_eq!(state.frozen.as_ref().unwrap().0, entries);
        let button = state.controls["pause"].center();
        h.click(button, |ui| {
            activity_section(ui, &mut state, &entries, &clocks)
        });
        assert!(!state.paused && state.frozen.is_none());
        let mut narrow = Harness::new(360.0, 480.0);
        state.in_ports = vec!["A very long input device name to check truncation".into()];
        state.out_ports = vec!["Virtual output".into()];
        narrow.settle(|ui| show(ui.ctx(), &p, &mut state, None));
        assert!(state.open);
    }
}
