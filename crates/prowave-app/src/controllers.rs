//! Hardware controllers (Logic: Control Surfaces), through `prowave-ctlra`: Native Instruments'
//! Maschine and Traktor Kontrol units and the SpaceMouse, on Linux. Off until Window >
//! Hardware Controllers is ticked, since opening a controller takes it from other programs.
//!
//! A thread reads the devices; each frame the events are applied to the project: transport
//! buttons, faders and knobs on the tracks, pads as notes of the selected track.

use crate::model::{AutoTarget, Project};
use crate::recorder::LiveNote;
use crate::{automation, i18n, mixer};
use prowave_ctlra::{Event, Hub, Kind};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

/// The note of the first pad (Logic's Drum Machine Designer starts at C1).
const FIRST_PAD_NOTE: u32 = 36;
const FILE: &str = "controllers.txt";

/// Whether the last run left controllers switched on.
pub(crate) fn load() -> bool {
    crate::recent_files::config_dir()
        .is_some_and(|d| std::fs::read_to_string(d.join(FILE)).is_ok_and(|t| t.trim() == "on"))
}

/// Keeps the choice, best effort. Tests run menu entries; they must not change settings.
pub(crate) fn save(on: bool) {
    let Some(dir) = crate::recent_files::config_dir().filter(|_| !cfg!(test)) else {
        return;
    };
    let text = if on { "on\n" } else { "off\n" };
    let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(FILE), text));
    if let Err(e) = written {
        tracing::warn!("could not save the controllers choice: {e}");
    }
}

enum Message {
    /// How many controllers were there, or `None` when libusb could not be loaded.
    Opened(Option<usize>),
    Moved(Event),
}

struct Reader {
    messages: Receiver<Message>,
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

fn start(ctx: egui::Context) -> Option<Reader> {
    let (tx, messages) = std::sync::mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("controllers".into())
        .spawn(move || {
            let hub = Hub::open(None::<&Path>);
            let _ = tx.send(Message::Opened(hub.as_ref().map(Hub::found)));
            ctx.request_repaint();
            let Some(mut hub) = hub else { return };
            while !seen.load(Ordering::Acquire) {
                let mut moved = false;
                while let Some(event) = hub.poll() {
                    moved = true;
                    if tx.send(Message::Moved(event)).is_err() {
                        return;
                    }
                }
                if moved {
                    ctx.request_repaint();
                }
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
        })
        .ok()?;
    Some(Reader {
        messages,
        stop,
        thread,
    })
}

#[derive(Default)]
pub(crate) struct Controllers {
    reader: Option<Reader>,
    /// The thread ended by itself (no libusb): not started again until switched off and on.
    failed: bool,
    /// The pads held down, as notes.
    held: BTreeSet<u8>,
    notes: Vec<LiveNote>,
}

impl Controllers {
    /// Starts or stops reading as `on` says, and applies what arrived since the last frame.
    pub(crate) fn update(
        &mut self,
        on: bool,
        p: &mut Project,
        status: &mut Option<String>,
        ctx: &egui::Context,
    ) {
        if !on {
            self.failed = false;
            self.close();
            return;
        }
        if self.reader.is_none() && !self.failed {
            self.reader = start(ctx.clone());
        }
        let Some(reader) = &self.reader else { return };
        let mut events = Vec::new();
        loop {
            match reader.messages.try_recv() {
                Ok(Message::Opened(Some(n))) => {
                    *status = Some(i18n::trf("Controllers found: {}", &[&n]));
                }
                Ok(Message::Opened(None)) => {
                    self.failed = true;
                    *status = Some(
                        i18n::tr("Controllers cannot be used: libusb is not installed.").into(),
                    );
                }
                Ok(Message::Moved(event)) => events.push(event),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        for event in &events {
            self.apply(event, p);
        }
        if self.failed {
            self.close();
        }
    }

    fn close(&mut self) {
        if let Some(reader) = self.reader.take() {
            reader.stop.store(true, Ordering::Release);
            let _ = reader.thread.join();
        }
        // A pad held as the controllers go would sound forever.
        for pitch in std::mem::take(&mut self.held) {
            self.notes.push(LiveNote::Off { pitch });
        }
    }

    /// The notes the pads played since the last call.
    pub(crate) fn take_notes(&mut self) -> Vec<LiveNote> {
        std::mem::take(&mut self.notes)
    }

    fn apply(&mut self, e: &Event, p: &mut Project) {
        match e.kind {
            Kind::Pad => self.pad(e),
            Kind::Button if e.value > 0.5 => button(&e.name, p),
            Kind::Button => {}
            Kind::Slider => slider(&e.name, e.value, p),
            Kind::Encoder => encoder(&e.name, e.value, p),
        }
    }

    fn pad(&mut self, e: &Event) {
        // A 4 x 4 grid is numbered from the top left; notes rise from the bottom left, as on
        // a drum pad. A larger grid (Maschine Jam) rises with its numbers.
        let place = if e.id < 16 && !e.device.contains("Jam") {
            (3 - e.id / 4) * 4 + e.id % 4
        } else {
            e.id
        };
        let pitch = (FIRST_PAD_NOTE + place).min(127) as u8;
        if e.value > 0.0 {
            if self.held.insert(pitch) {
                let vel = (e.value * 127.0).round().clamp(1.0, 127.0) as u8;
                self.notes.push(LiveNote::On { pitch, vel });
            }
        } else if self.held.remove(&pitch) {
            self.notes.push(LiveNote::Off { pitch });
        }
    }
}

fn button(name: &str, p: &mut Project) {
    let selected = p.selected_track;
    let last = p.tracks.len().saturating_sub(1);
    match name.to_ascii_lowercase().as_str() {
        "play" => p.playing = !p.playing,
        "stop" => {
            p.playing = false;
            p.recording = false;
        }
        "rec" | "record" => p.recording = !p.recording,
        "restart" => p.position_beats = 0.0,
        "mute" => {
            if let Some(t) = p.tracks.get_mut(selected) {
                t.mute = !t.mute;
            }
        }
        "solo" => {
            if let Some(t) = p.tracks.get_mut(selected) {
                t.solo = !t.solo;
            }
        }
        "left arrow" | "arrow left" | "arrow (left)" | "dpad left" => {
            // The start of this bar, or of the one before when already there.
            let bar = p.beats_to_bar(p.position_beats);
            let back = if bar.fract() < 1e-6 {
                bar - 1.0
            } else {
                bar.floor()
            };
            p.position_beats = p.bar_to_beats(back.max(0.0));
        }
        "right arrow" | "arrow right" | "arrow (right)" | "dpad right" => {
            p.position_beats = p.next_bar_start(p.position_beats);
        }
        "dpad up" | "enc. up" => p.selected_track = selected.saturating_sub(1),
        "dpad down" | "enc. down" => p.selected_track = (selected + 1).min(last),
        _ => {}
    }
}

/// The number at the end of names like "Fader 3", as a track's place (0 for the first).
fn numbered(name: &str, start: &str) -> Option<usize> {
    name.strip_prefix(start)?
        .trim()
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
}

fn slider(name: &str, value: f32, p: &mut Project) {
    let fader = numbered(name, "Fader ")
        .or_else(|| numbered(name, "Strip "))
        .or(match name {
            "Fader (L)" => Some(0),
            "Fader (R)" => Some(1),
            _ => None,
        });
    if let Some(track) = fader {
        set(p, track, AutoTarget::Volume, mixer::frac_to_db(value));
    } else if let Some(track) = numbered(name, "Filter ") {
        // The knobs above a controller's faders: pan.
        set(p, track, AutoTarget::Pan, value * 2.0 - 1.0);
    }
}

fn encoder(name: &str, turn: f32, p: &mut Project) {
    if turn == 0.0 {
        return;
    }
    // "Enc. 3 Turn" (Maschine Mk3's eight knobs): the pan of that track.
    let knob = name
        .strip_suffix(" Turn")
        .and_then(|n| numbered(n, "Enc. "));
    if let Some(track) = knob {
        if let Some(pan) = p.tracks.get(track).map(|t| t.pan) {
            let step = if turn.abs() >= 1.0 { turn * 0.05 } else { turn };
            set(p, track, AutoTarget::Pan, pan + step);
        }
    } else {
        // Any other encoder moves the playhead, a beat for each click.
        p.position_beats = (p.position_beats + f64::from(turn.signum())).max(0.0);
    }
}

fn set(p: &mut Project, track: usize, target: AutoTarget, value: f32) {
    let (beat, playing) = (p.position_beats, p.playing);
    if let Some(t) = p.tracks.get_mut(track) {
        automation::moved(t, target, value);
        automation::released(t, target, beat, playing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    fn event(kind: Kind, name: &str, id: u32, value: f32) -> Event {
        Event {
            device: "Kontrol F1".into(),
            name: name.into(),
            kind,
            id,
            value,
        }
    }

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        for _ in 0..3 {
            p.add_track(TrackKind::Instrument);
        }
        p.selected_track = 0;
        p
    }

    #[test]
    fn transport_buttons_and_faders_move_the_project() {
        let (mut c, mut p) = (Controllers::default(), project());
        let mut press = |name: &str, p: &mut Project| {
            c.apply(&event(Kind::Button, name, 0, 1.0), p);
            c.apply(&event(Kind::Button, name, 0, 0.0), p);
        };
        press("Play", &mut p);
        press("Rec", &mut p);
        assert!(p.playing && p.recording);
        press("Stop", &mut p);
        assert!(!p.playing && !p.recording);
        press("Mute", &mut p);
        press("DPad Down", &mut p);
        press("Solo", &mut p);
        assert!(p.tracks[0].mute && p.tracks[1].solo);

        c.apply(&event(Kind::Slider, "Fader 2", 5, 1.0), &mut p);
        c.apply(&event(Kind::Slider, "Fader 3", 6, 0.0), &mut p);
        c.apply(&event(Kind::Slider, "Filter 1", 0, 0.0), &mut p);
        assert!(p.tracks[1].volume_db > 5.9, "{}", p.tracks[1].volume_db);
        assert!(p.tracks[2].volume_db <= -59.9, "{}", p.tracks[2].volume_db);
        assert_eq!(p.tracks[0].pan, -1.0);
        // A fader with no track does nothing.
        c.apply(&event(Kind::Slider, "Fader 4", 7, 1.0), &mut p);

        c.apply(&event(Kind::Encoder, "Encoder", 0, 1.0), &mut p);
        c.apply(&event(Kind::Encoder, "Encoder", 0, 1.0), &mut p);
        c.apply(&event(Kind::Encoder, "Encoder", 0, -1.0), &mut p);
        assert_eq!(p.position_beats, 1.0);
    }

    #[test]
    fn pads_play_notes_and_none_is_left_sounding() {
        let (mut c, mut p) = (Controllers::default(), project());
        // Pad 12 is the bottom left of a 4 x 4 grid.
        c.apply(&event(Kind::Pad, "", 12, 1.0), &mut p);
        c.apply(&event(Kind::Pad, "", 12, 0.5), &mut p);
        c.apply(&event(Kind::Pad, "", 0, 0.5), &mut p);
        c.apply(&event(Kind::Pad, "", 12, 0.0), &mut p);
        assert_eq!(
            c.take_notes(),
            [
                LiveNote::On {
                    pitch: 36,
                    vel: 127
                },
                LiveNote::On { pitch: 48, vel: 64 },
                LiveNote::Off { pitch: 36 },
            ]
        );
        c.close();
        assert_eq!(c.take_notes(), [LiveNote::Off { pitch: 48 }]);
    }
}
