//! The shell's own little state, standing in for the project until the session is connected
//! (lot S): what the controls show and change, and a made-up signal for the meters.

use prowave_document::fader::{lin_to_db, SCALE};
use prowave_ui_kit::{Edit, MeterBallistics, SILENCE_DB};

use super::choices::{Choice, PluginAct, SendAct, Set, SlotAct};
use super::list_data::{self, Event, Marker};
use super::Pane;

/// The three strips of a new project. Tracks added to it follow them.
pub const AUDIO: usize = 0;
pub const STEREO_OUT: usize = 1;
pub const MASTER: usize = 2;

/// The most characters a track's name has, as in the egui app.
pub const MAX_TRACK_NAME: usize = 64;
/// How many notes the event list shows.
const EVENTS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insert {
    pub name: &'static str,
    pub bypass: bool,
}

#[derive(Debug, Default)]
pub struct Channel {
    pub name: String,
    pub volume_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub arm: bool,
    pub monitor: bool,
    /// The device input, counted from 1; 0 for No Input.
    pub input: u8,
    /// The bus the strip goes to; 0 for Stereo Out.
    pub output: u16,
    pub inserts: Vec<Insert>,
    /// The level of the send, once there is one, and its bus.
    pub send: Option<f32>,
    pub send_bus: u16,
    pub meter: MeterBallistics,
}

/// A value the shell holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    Volume(usize),
    Pan(usize),
    Send(usize),
    /// The control bar's slider, 0 to 1.
    MasterVolume,
    Tempo,
    /// The upper figure of the time signature.
    Beats,
    ZoomVertical,
    ZoomHorizontal,
    Velocity,
}

/// One undo step: what a whole gesture changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub param: Param,
    pub before: f32,
    pub after: f32,
}

#[derive(Debug)]
pub struct Demo {
    pub channels: Vec<Channel>,
    pub pane: Pane,
    pub inspector: bool,
    pub playing: bool,
    pub recording: bool,
    pub cycle: bool,
    pub master_volume: f32,
    pub tempo: f32,
    pub beats: f32,
    pub zoom: [f32; 2],
    pub velocity: f32,
    /// The Note Pad's text.
    pub notes: String,
    /// What the event and marker lists show.
    pub events: Vec<Event>,
    pub markers: Vec<Marker>,
    /// The height the editor pane was dragged to; `None` for the usual one.
    pub editor_h: Option<f32>,
    /// What each pop-up button shows, by [`Choice`].
    chosen: [usize; Choice::ALL.len()],
    /// The note value of the grid, in the Snap menu.
    pub division: u16,
    /// What the last menu entry chosen was, shown after the menus.
    pub status: Option<String>,
    /// The toggles that change nothing yet, by name.
    lit: Vec<&'static str>,
    pub history: Vec<Step>,
    /// The gesture under way and the value it started from.
    open: Option<(Param, f32)>,
    /// Seconds of made-up signal so far.
    clock: f32,
}

impl Demo {
    /// A new project with one audio track.
    pub fn new(pane: Pane) -> Self {
        let named = |name: &str| Channel {
            name: name.to_string(),
            ..Channel::default()
        };
        let mut channels = vec![named("Audio 1"), named("Stereo Out"), named("Master")];
        channels[AUDIO].input = 1;
        Self {
            channels,
            pane,
            inspector: true,
            playing: false,
            recording: false,
            cycle: false,
            master_volume: 0.8,
            tempo: 120.0,
            beats: 4.0,
            zoom: [0.4, 0.2],
            velocity: 0.6,
            notes: String::new(),
            events: list_data::events(EVENTS),
            markers: list_data::markers(),
            editor_h: None,
            chosen: Choice::ALL.map(Choice::default_index),
            division: 16,
            status: None,
            lit: vec![
                "filter Audio",
                "filter Inst",
                "filter Aux",
                "filter Bus",
                "filter Input",
                "filter Output",
                "filter Master/VCA",
                "filter MIDI",
                "tracks view",
                "waveform",
                "tracks",
                list_data::TABS[0],
            ],
            history: Vec::new(),
            open: None,
            clock: 0.0,
        }
    }

    /// The strips of the audio tracks, from the top of the Tracks area.
    pub fn tracks(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(AUDIO).chain(MASTER + 1..self.channels.len())
    }

    /// Adds audio tracks, for the scenes and tests that need more than the Tracks area shows.
    pub fn add_tracks(&mut self, count: usize) {
        for _ in 0..count {
            let number = self.tracks().count() + 1;
            self.channels.push(Channel {
                name: format!("Audio {number}"),
                input: 1,
                ..Channel::default()
            });
        }
    }

    /// Track > Rename Track, as the egui app: without the spaces round it, never to nothing.
    pub fn rename(&mut self, channel: usize, name: &str) {
        let name = name.trim();
        if let Some(strip) = self.channels.get_mut(channel).filter(|_| !name.is_empty()) {
            strip.name = name.chars().take(MAX_TRACK_NAME).collect();
        }
    }

    pub fn is_lit(&self, name: &str) -> bool {
        self.lit.contains(&name)
    }

    pub fn set_lit(&mut self, name: &'static str, on: bool) {
        self.lit.retain(|&n| n != name);
        if on {
            self.lit.push(name);
        }
    }

    /// The index of what a pop-up button shows, in the order of its menu.
    pub fn chosen(&self, choice: Choice) -> usize {
        self.chosen[choice as usize]
    }

    pub(super) fn set_choice(&mut self, choice: Choice, set: Set) {
        match set {
            Set::Index(index) => self.chosen[choice as usize] = index,
            Set::Grid => {
                let on = !self.is_lit("snap to grid");
                self.set_lit("snap to grid", on);
            }
            Set::Division(division) => self.division = division,
            Set::Relative(on) => self.set_lit("snap relative", on),
        }
    }

    /// Puts a plug-in in the Audio FX slot `k`, or empties it.
    pub(super) fn plug(&mut self, channel: usize, k: usize, act: PluginAct) {
        let inserts = &mut self.channels[channel].inserts;
        match act {
            PluginAct::NoPlugin if k < inserts.len() => {
                inserts.remove(k);
            }
            PluginAct::NoPlugin => {}
            PluginAct::Effect(kind) => {
                let insert = Insert {
                    name: kind.name(),
                    bypass: false,
                };
                match inserts.get_mut(k) {
                    Some(slot) => *slot = insert,
                    None => inserts.push(insert),
                }
            }
        }
    }

    /// What the context menu of a filled Audio FX slot does. Opening a plug-in comes with its
    /// window.
    pub(super) fn slot(&mut self, channel: usize, k: usize, act: SlotAct) {
        let inserts = &mut self.channels[channel].inserts;
        if k >= inserts.len() {
            return;
        }
        match act {
            SlotAct::Open => {}
            SlotAct::Bypass => inserts[k].bypass = !inserts[k].bypass,
            SlotAct::Up if k > 0 => inserts.swap(k, k - 1),
            SlotAct::Down if k + 1 < inserts.len() => inserts.swap(k, k + 1),
            SlotAct::Up | SlotAct::Down => {}
            SlotAct::Remove => {
                inserts.remove(k);
            }
        }
    }

    /// The choices of the send menu the shell can show: a bus, or no send.
    pub(super) fn send(&mut self, channel: usize, act: SendAct) {
        let strip = &mut self.channels[channel];
        match act {
            SendAct::Bus(bus) => {
                strip.send_bus = bus;
                strip.send.get_or_insert(0.5);
            }
            SendAct::NoSend => strip.send = None,
            _ => {}
        }
    }

    pub fn value(&self, param: Param) -> f32 {
        match param {
            Param::Volume(c) => self.channels[c].volume_db,
            Param::Pan(c) => self.channels[c].pan,
            Param::Send(c) => self.channels[c].send.unwrap_or(0.0),
            Param::MasterVolume => self.master_volume,
            Param::Tempo => self.tempo,
            Param::Beats => self.beats,
            Param::ZoomVertical => self.zoom[0],
            Param::ZoomHorizontal => self.zoom[1],
            Param::Velocity => self.velocity,
        }
    }

    fn set(&mut self, param: Param, value: f32) {
        match param {
            Param::Volume(c) => self.channels[c].volume_db = value,
            Param::Pan(c) => self.channels[c].pan = value,
            Param::Send(c) => self.channels[c].send = Some(value),
            Param::MasterVolume => self.master_volume = value,
            Param::Tempo => self.tempo = value,
            Param::Beats => self.beats = value,
            Param::ZoomVertical => self.zoom[0] = value,
            Param::ZoomHorizontal => self.zoom[1] = value,
            Param::Velocity => self.velocity = value,
        }
    }

    /// Follows a control's gesture: the value at once, and one undo step at the end.
    pub fn edit(&mut self, param: Param, edit: &Edit) {
        match *edit {
            Edit::Begin => self.open = Some((param, self.value(param))),
            Edit::Change(value) => self.set(param, value),
            Edit::End => {
                if let Some((param, before)) = self.open.take() {
                    let after = self.value(param);
                    if before != after {
                        self.history.push(Step {
                            param,
                            before,
                            after,
                        });
                    }
                }
            }
        }
    }

    /// Whether the strip makes no sound.
    pub fn silent(&self, channel: usize) -> bool {
        let strip = &self.channels[channel];
        let track = channel != STEREO_OUT && channel != MASTER;
        let soloed = track || strip.solo;
        let others = self.channels.iter().any(|c| c.solo);
        strip.mute || (soloed && others && !strip.solo)
    }

    /// The made-up levels of a strip in dB, after its fader and pan.
    fn levels(&self, channel: usize) -> [f32; 2] {
        if !self.playing || self.silent(AUDIO) || self.silent(channel) {
            return [SILENCE_DB; 2];
        }
        let strip = &self.channels[channel];
        let through = if channel != STEREO_OUT && channel != MASTER {
            0.0
        } else {
            self.channels[AUDIO].volume_db
        };
        std::array::from_fn(|side| {
            let t = self.clock * 7.0 + side as f32 * 0.6;
            let source = -14.0 + 8.0 * t.sin() + 4.0 * (t * 2.7).sin();
            let pan = if side == 0 {
                1.0 - strip.pan
            } else {
                1.0 + strip.pan
            };
            source + strip.volume_db + through + lin_to_db(pan.min(1.0))
        })
    }

    /// Advances the meters by `dt` seconds. Returns whether there is more to draw.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.clock += dt;
        for channel in 0..self.channels.len() {
            let levels = self.levels(channel);
            self.channels[channel].meter.update(levels, dt);
        }
        self.animating()
    }

    pub fn animating(&self) -> bool {
        self.playing || self.channels.iter().any(|c| c.meter.moving())
    }
}

/// The values that get a tick beside a fader: the law's own scale.
pub(super) fn fader_marks() -> &'static [f32] {
    &SCALE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gesture_is_one_undo_step_and_an_empty_one_none() {
        let mut demo = Demo::new(Pane::Mixer);
        let pan = Param::Pan(AUDIO);
        demo.edit(pan, &Edit::Begin);
        demo.edit(pan, &Edit::Change(0.3));
        demo.edit(pan, &Edit::Change(0.5));
        demo.edit(pan, &Edit::End);
        let step = Step {
            param: pan,
            before: 0.0,
            after: 0.5,
        };
        assert_eq!(demo.history, [step]);
        demo.edit(pan, &Edit::Begin);
        demo.edit(pan, &Edit::Change(0.1));
        demo.edit(pan, &Edit::Change(0.5));
        demo.edit(pan, &Edit::End);
        assert_eq!(demo.history, [step]);
    }

    #[test]
    fn the_meters_follow_the_fader_mute_and_solo() {
        let mut demo = Demo::new(Pane::Mixer);
        assert!(!demo.tick(0.03), "nothing plays");
        demo.playing = true;
        demo.tick(0.03);
        let loud = demo.levels(AUDIO);
        demo.channels[AUDIO].volume_db = -10.0;
        assert!((demo.levels(AUDIO)[0] - (loud[0] - 10.0)).abs() < 1e-4);
        demo.channels[AUDIO].pan = 1.0;
        assert_eq!(demo.levels(AUDIO)[0], loud[0] - 10.0 + lin_to_db(0.0));
        demo.channels[AUDIO].mute = true;
        assert_eq!(demo.levels(STEREO_OUT), [SILENCE_DB; 2]);
        demo.channels[AUDIO].mute = false;
        demo.channels[STEREO_OUT].solo = true;
        assert!(demo.silent(AUDIO));
        demo.channels[AUDIO].solo = true;
        assert!(!demo.silent(AUDIO));
    }
}
