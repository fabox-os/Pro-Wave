//! Musical Typing (Logic: Window > Show Musical Typing, Cmd+K): the computer keyboard as a MIDI
//! keyboard, with a small window that shows it.
//!
//! - **Notes:** the home row plays the white keys (A S D F G H J K L ; ' from C) and the row
//!   above plays the black ones (W E T Y U O P), 18 semitones in all.
//! - **Octave** (Z lower, X higher) and **Velocity** (C lower, V higher) are shown in the window.
//! - **Pitch Bend** (1 down, 2 up, held: it springs back to the centre) and **Modulation**
//!   (3 off, 4 to 7 steps, 8 maximum).
//! - **Sustain** (Tab, held): released keys keep sounding until it is let go.
//!
//! The typed keys become the same live notes a MIDI keyboard makes (`recorder::LiveNote`), so
//! they play the selected instrument and are recorded into the region while recording. The window
//! can also be played with the mouse. Only an instrument track is played (an audio track is not).
//! Keys are read from where they are on the keyboard (not what letter they print), and nothing is
//! taken while a text field has the focus or Ctrl, Cmd or Alt is held.
use crate::keys::Key;
use crate::recorder::LiveNote;

/// The modulation each of the keys 3 to 8 sets (the last is the maximum).
pub const MODULATION: [u8; 6] = [0, 25, 51, 76, 102, 127];

/// The octave of the lowest C of a drum kit's pads (C1 is note 36, the General MIDI kick).
const DRUM_OCTAVE: i8 = 1;

/// The lowest and highest octave of the lowest C (C-2 is note 0).
pub const MIN_OCTAVE: i8 = -2;
pub const MAX_OCTAVE: i8 = 7;
/// How much a velocity key changes the velocity.
const VELOCITY_STEP: i16 = 8;
/// The centre of the pitch bend and its two ends.
const BEND_CENTRE: u16 = 8192;
pub const BEND_MAX: u16 = 16383;

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Plays the note this many semitones above the lowest C.
    Note(u8),
    OctaveDown,
    OctaveUp,
    VelocityDown,
    VelocityUp,
    BendDown,
    BendUp,
    /// Sets the modulation to this step (0 to 5).
    Modulation(u8),
    Sustain,
}

/// One key or mouse press that is down: who is pressing, what it does, and for a note which
/// note it started (the octave may change while it is held).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Down {
    pub source: Source,
    action: Action,
    pitch: u8,
}

/// Where a press came from: a computer key, or the mouse on the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Key(Key),
    Mouse(Action),
}

/// A note key that went down or came up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEdge {
    /// The key at that place on the keyboard.
    pub key: Key,
    pub pressed: bool,
    pub repeat: bool,
    /// Ctrl, Cmd or Alt is held: the press is for a key command.
    pub modified: bool,
}

/// What Musical Typing hears of one tick's keyboard.
#[derive(Clone, Default, Debug)]
pub struct Typed {
    /// The keys that went down or came up, in order.
    pub edges: Vec<KeyEdge>,
    /// The keys down now.
    pub held: Vec<Key>,
    /// A text field has the keyboard.
    pub in_text: bool,
}

/// The semitone (from the lowest C) each note key plays.
pub const NOTE_KEYS: [(Key, u8); 18] = [
    (Key::A, 0),
    (Key::W, 1),
    (Key::S, 2),
    (Key::E, 3),
    (Key::D, 4),
    (Key::F, 5),
    (Key::T, 6),
    (Key::G, 7),
    (Key::Y, 8),
    (Key::H, 9),
    (Key::U, 10),
    (Key::J, 11),
    (Key::K, 12),
    (Key::O, 13),
    (Key::L, 14),
    (Key::P, 15),
    (Key::Semicolon, 16),
    (Key::Quote, 17),
];

/// What the key `key` does, if anything.
pub fn action_of(key: Key) -> Option<Action> {
    if let Some((_, semi)) = NOTE_KEYS.iter().find(|(k, _)| *k == key) {
        return Some(Action::Note(*semi));
    }
    Some(match key {
        Key::Z => Action::OctaveDown,
        Key::X => Action::OctaveUp,
        Key::C => Action::VelocityDown,
        Key::V => Action::VelocityUp,
        Key::Num1 => Action::BendDown,
        Key::Num2 => Action::BendUp,
        Key::Num3 => Action::Modulation(0),
        Key::Num4 => Action::Modulation(1),
        Key::Num5 => Action::Modulation(2),
        Key::Num6 => Action::Modulation(3),
        Key::Num7 => Action::Modulation(4),
        Key::Num8 => Action::Modulation(5),
        Key::Tab => Action::Sustain,
        _ => return None,
    })
}

/// The name of the C that is `octave` (Logic's numbering: middle C is C3).
pub fn octave_name(octave: i8) -> String {
    format!("C{octave}")
}

/// The label a key shows (its letter).
pub fn key_label(key: Key) -> &'static str {
    match key {
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Tab => "tab",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        other => other.name(),
    }
}

/// The white keys of the window's piano and the semitone of each.
pub const WHITE_KEYS: [(Key, u8); 11] = [
    (Key::A, 0),
    (Key::S, 2),
    (Key::D, 4),
    (Key::F, 5),
    (Key::G, 7),
    (Key::H, 9),
    (Key::J, 11),
    (Key::K, 12),
    (Key::L, 14),
    (Key::Semicolon, 16),
    (Key::Quote, 17),
];

/// The black keys, their semitones and the white key each sits after.
pub const BLACK_KEYS: [(Key, u8, usize); 7] = [
    (Key::W, 1, 0),
    (Key::E, 3, 1),
    (Key::T, 6, 3),
    (Key::Y, 8, 4),
    (Key::U, 10, 5),
    (Key::O, 13, 7),
    (Key::P, 15, 8),
];

/// The colour groups of the small keys: Logic's blue, purple, gold, orange and green.
pub const BEND_KEYS: [(Key, &str, Action); 2] = [
    (Key::Num1, "-", Action::BendDown),
    (Key::Num2, "+", Action::BendUp),
];
pub const MODULATION_KEYS: [(Key, &str, Action); 6] = [
    (Key::Num3, "off", Action::Modulation(0)),
    (Key::Num4, "", Action::Modulation(1)),
    (Key::Num5, "", Action::Modulation(2)),
    (Key::Num6, "", Action::Modulation(3)),
    (Key::Num7, "", Action::Modulation(4)),
    (Key::Num8, "max", Action::Modulation(5)),
];
pub const OCTAVE_KEYS: [(Key, &str, Action); 2] = [
    (Key::Z, "-", Action::OctaveDown),
    (Key::X, "+", Action::OctaveUp),
];
pub const VELOCITY_KEYS: [(Key, &str, Action); 2] = [
    (Key::C, "-", Action::VelocityDown),
    (Key::V, "+", Action::VelocityUp),
];

/// The state of Musical Typing.
#[derive(Debug)]
pub struct MusicalTyping {
    /// Whether the window is shown (and the keys are taken).
    pub open: bool,
    octave: i8,
    /// The track Musical Typing last followed, so the octave is set once for a drum kit and
    /// then left to the user.
    followed: Option<usize>,
    velocity: u8,
    modulation: u8,
    /// Which of the pitch bend keys are held, so both held is the centre.
    bend_down: bool,
    bend_up: bool,
    sustain: bool,
    pub down: Vec<Down>,
    /// Notes whose key came up while Sustain was held: they end when it is let go.
    pub sustained: Vec<u8>,
    /// The live notes made since the app last took them.
    pending: Vec<LiveNote>,
}

impl Default for MusicalTyping {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicalTyping {
    pub fn new() -> Self {
        Self {
            open: false,
            octave: 3,
            followed: None,
            velocity: 93,
            modulation: 0,
            bend_down: false,
            bend_up: false,
            sustain: false,
            down: Vec::new(),
            sustained: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub fn octave(&self) -> i8 {
        self.octave
    }

    /// Tells Musical Typing which track is played. A drum kit (the Drum Machine, a Hydrogen kit
    /// or a SoundFont drum kit) has its pads from C1, so the keyboard moves down to octave C1
    /// the first time such a track is selected; at C3 (the first octave) the keys play above
    /// the pads and nothing sounds. The user's own octave changes are kept afterwards.
    pub fn follow_track(&mut self, track: Option<usize>, is_drum_kit: bool) {
        if track == self.followed {
            return;
        }
        self.followed = track;
        if is_drum_kit && self.down.is_empty() {
            self.octave = DRUM_OCTAVE;
        }
    }

    pub fn velocity(&self) -> u8 {
        self.velocity
    }

    pub fn sustaining(&self) -> bool {
        self.sustain
    }

    /// The pitch bend now, 0 to 16383 (8192 is the centre).
    pub fn bend(&self) -> u16 {
        match (self.bend_down, self.bend_up) {
            (true, false) => 1,
            (false, true) => BEND_MAX,
            _ => BEND_CENTRE,
        }
    }

    /// The modulation now, 0 to 127.
    pub fn modulation(&self) -> u8 {
        self.modulation
    }

    /// Whether the note `semi` above the lowest C is held (for the window to light the key).
    pub fn is_down(&self, action: Action) -> bool {
        self.down.iter().any(|d| d.action == action)
    }

    /// Whether the small key of `action` is lit: held, or for the modulation and the pedal,
    /// what is set.
    pub fn lit(&self, action: Action) -> bool {
        match action {
            Action::Modulation(step) => MODULATION.get(usize::from(step)) == Some(&self.modulation),
            Action::Sustain => self.sustain,
            _ => self.is_down(action),
        }
    }

    /// The pitch bend as the window says it.
    pub fn bend_sign(&self) -> &'static str {
        match self.bend() {
            BEND_MAX => "+",
            1 => "-",
            _ => "0",
        }
    }

    /// Plays what the keys did since the last tick; nothing while the window is closed (a key
    /// that was down then is let go).
    pub fn read(&mut self, typed: &Typed) {
        if !self.open {
            if !self.down.is_empty() || !self.sustained.is_empty() {
                self.release_all();
            }
            return;
        }
        // Typing in a text field is typing, not playing.
        if typed.in_text {
            self.release_all();
            return;
        }
        for edge in &typed.edges {
            let Some(action) = action_of(edge.key) else {
                continue;
            };
            if edge.pressed {
                // Ctrl, Cmd and Alt are for the app's own key commands (Ctrl+Z, Cmd+K…).
                if edge.repeat || edge.modified {
                    continue;
                }
                self.press(Source::Key(edge.key), action);
            } else {
                self.release(Source::Key(edge.key));
            }
        }
        // A key that was let go while the window had no focus never sends its release: the
        // keys that are no longer down are let go.
        let held: Vec<Source> = self.down.iter().map(|d| d.source).collect();
        for s in held {
            if let Source::Key(k) = s {
                if !typed.held.contains(&k) {
                    self.release(s);
                }
            }
        }
    }

    /// The live notes made since the last call.
    pub fn take(&mut self) -> Vec<LiveNote> {
        std::mem::take(&mut self.pending)
    }

    /// The lowest note of the keyboard (the lowest C).
    fn base(&self) -> i32 {
        (i32::from(self.octave) + 2) * 12
    }

    /// A key or the mouse goes down on `action`.
    pub fn press(&mut self, source: Source, action: Action) {
        if self.down.iter().any(|d| d.source == source) {
            return;
        }
        let mut pitch = 0;
        match action {
            Action::Note(semi) => {
                let note = self.base() + i32::from(semi);
                if !(0..=127).contains(&note) {
                    return;
                }
                pitch = note as u8;
                // The same note again while it is held by the pedal starts it afresh.
                if let Some(i) = self.sustained.iter().position(|p| *p == pitch) {
                    self.sustained.remove(i);
                    self.pending.push(LiveNote::Off { pitch });
                }
                self.pending.push(LiveNote::On {
                    pitch,
                    vel: self.velocity,
                });
            }
            Action::OctaveDown => self.octave = (self.octave - 1).max(MIN_OCTAVE),
            Action::OctaveUp => self.octave = (self.octave + 1).min(MAX_OCTAVE),
            Action::VelocityDown => {
                self.velocity = (i16::from(self.velocity) - VELOCITY_STEP).clamp(1, 127) as u8
            }
            Action::VelocityUp => {
                self.velocity = (i16::from(self.velocity) + VELOCITY_STEP).clamp(1, 127) as u8
            }
            Action::BendDown => {
                self.bend_down = true;
                self.pending.push(LiveNote::Bend { val: self.bend() });
            }
            Action::BendUp => {
                self.bend_up = true;
                self.pending.push(LiveNote::Bend { val: self.bend() });
            }
            Action::Modulation(step) => {
                self.modulation = MODULATION[usize::from(step).min(MODULATION.len() - 1)];
                self.pending.push(LiveNote::Modulation {
                    val: self.modulation,
                });
            }
            Action::Sustain => self.sustain = true,
        }
        self.down.push(Down {
            source,
            action,
            pitch,
        });
    }

    /// The key or the mouse that went down on `source` comes up.
    pub fn release(&mut self, source: Source) {
        let Some(i) = self.down.iter().position(|d| d.source == source) else {
            return;
        };
        let d = self.down.remove(i);
        match d.action {
            Action::Note(_) => {
                // Another press on the same note (key and mouse together) keeps it sounding.
                let still_held = self
                    .down
                    .iter()
                    .any(|o| o.pitch == d.pitch && matches!(o.action, Action::Note(_)));
                if still_held {
                    return;
                }
                if self.sustain {
                    if !self.sustained.contains(&d.pitch) {
                        self.sustained.push(d.pitch);
                    }
                } else {
                    self.pending.push(LiveNote::Off { pitch: d.pitch });
                }
            }
            Action::BendDown => {
                self.bend_down = false;
                self.pending.push(LiveNote::Bend { val: self.bend() });
            }
            Action::BendUp => {
                self.bend_up = false;
                self.pending.push(LiveNote::Bend { val: self.bend() });
            }
            Action::Sustain => {
                self.sustain = false;
                // The notes the pedal was holding end now, except any that are held again.
                for pitch in std::mem::take(&mut self.sustained) {
                    self.pending.push(LiveNote::Off { pitch });
                }
            }
            _ => {}
        }
    }

    /// Lets go of everything (the window closed, or the app lost the keyboard): every note ends,
    /// the bend returns to the centre and the pedal comes up.
    pub fn release_all(&mut self) {
        let sources: Vec<Source> = self.down.iter().map(|d| d.source).collect();
        self.sustain = false;
        for s in sources {
            self.release(s);
        }
        for pitch in std::mem::take(&mut self.sustained) {
            self.pending.push(LiveNote::Off { pitch });
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
