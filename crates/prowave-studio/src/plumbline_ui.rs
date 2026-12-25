//! What Plumbline's window shows in any interface, on the 1792 x 1024 grid of its design: the
//! knobs and their groups, the pitches of the last seconds and the graph made of them, and the
//! twelve notes of the key and scale.

use prowave_engine::plumbline::{key_scale, yin_tracker::VOICES, Plumbline};
use prowave_engine::FxKind;

/// The look of a knob.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Gold,
    Blue,
}

/// A knob: its parameter (the mixer's order), label, centre and look.
pub struct Knob {
    pub param: usize,
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub look: Look,
}

const fn knob(param: usize, label: &'static str, x: f32, y: f32, look: Look) -> Knob {
    Knob {
        param,
        label,
        x,
        y,
        look,
    }
}

pub const KNOBS: [Knob; 12] = [
    knob(0, "ROOT KEY", 141.0, 305.0, Look::Gold),
    knob(1, "SCALE", 322.0, 305.0, Look::Gold),
    knob(3, "RETUNE SPD", 141.0, 495.0, Look::Gold),
    knob(5, "FLEX-TUNE", 322.0, 495.0, Look::Gold),
    knob(4, "HUMANIZE", 141.0, 805.0, Look::Blue),
    knob(6, "VIBRATO", 322.0, 805.0, Look::Blue),
    knob(11, "TRANSPOSE", 1462.0, 305.0, Look::Blue),
    knob(9, "FORMANT", 1645.0, 305.0, Look::Blue),
    knob(10, "THROAT SIZE", 1462.0, 495.0, Look::Blue),
    knob(8, "VIB RATE", 1645.0, 495.0, Look::Blue),
    knob(14, "DRY / WET", 1464.0, 805.0, Look::Blue),
    knob(15, "OUTPUT GAIN", 1647.0, 805.0, Look::Blue),
];

/// The panels: title, rectangle, and whether the title is cyan.
pub const PANELS: [(&str, f32, f32, f32, f32, bool); 4] = [
    ("01.  PITCH CORE", 38.0, 142.0, 428.0, 605.0, false),
    ("02.  DYNAMICS", 38.0, 640.0, 428.0, 909.0, false),
    ("03.  FORMANT & VOICE", 1355.0, 142.0, 1752.0, 603.0, true),
    ("04.  OUTPUT MASTER", 1355.0, 636.0, 1752.0, 909.0, true),
];

/// How far from the aimed-at note the graph reaches, in semitones, up and down (a voice that
/// is further off than half a semitone is aimed at another note).
pub const SPAN_SEMITONES: f32 = 0.8;
/// The bars behind the curves.
pub const BARS: usize = 48;
/// How many readings each curve point is averaged over on each side.
const SMOOTH: usize = 4;
/// How many readings the graph keeps (about four seconds of frames).
pub const HISTORY: usize = 240;

/// The readings of one window, kept between frames: a ring that the newest reading overwrites
/// the oldest of, so the graph is swept from left to right like an oscilloscope's. A reading is
/// the pitch heard, made and aimed at, NaN when not voiced.
#[derive(Clone)]
pub struct Ring {
    slots: Vec<[f32; 3]>,
    head: usize,
}

impl Default for Ring {
    fn default() -> Self {
        Self {
            slots: vec![[f32::NAN; 3]; HISTORY],
            head: 0,
        }
    }
}

impl Ring {
    pub fn push(&mut self, reading: [f32; 3]) {
        self.slots[self.head] = reading;
        self.head = (self.head + 1) % HISTORY;
    }

    /// The slot of the newest reading.
    pub fn newest(&self) -> usize {
        (self.head + HISTORY - 1) % HISTORY
    }

    /// The newest voiced reading.
    fn latest(&self) -> Option<[f32; 3]> {
        (0..HISTORY)
            .map(|k| self.slots[(self.newest() + HISTORY - k) % HISTORY])
            .find(|r| r[0].is_finite() && r[2].is_finite())
    }

    /// The note aimed at and how far the singing is from it, in words.
    pub fn target(&self) -> (String, String) {
        match self.latest() {
            Some(r) => {
                let note = r[2].round() as i32;
                (
                    format!(
                        "{} ({:.0} Hz)",
                        key_scale::note_name(note),
                        key_scale::midi_to_hz(r[2], 440.0)
                    ),
                    format!("{:+.0} Cents", ((r[0] - r[2]) * 100.0).round() + 0.0),
                )
            }
            None => ("—".into(), "—".into()),
        }
    }

    /// How far the correction moved the pitch, across the width: one height, 0 to 1, for each
    /// of the [`BARS`].
    pub fn correction_bars(&self) -> Vec<f32> {
        let per_bar = HISTORY / BARS;
        let moved: Vec<f32> = self
            .slots
            .iter()
            .map(|r| {
                if r[0].is_finite() && r[1].is_finite() {
                    (r[1] - r[0]).abs()
                } else {
                    0.0
                }
            })
            .collect();
        // The neighbours lend a little, so the bars rise and fall in hills.
        let mean = |i: isize| {
            let i = i.clamp(0, BARS as isize - 1) as usize;
            moved[i * per_bar..(i + 1) * per_bar].iter().sum::<f32>() / per_bar as f32
        };
        (0..BARS as isize)
            .map(|b| {
                let level = (0.25 * mean(b - 1) + 0.5 * mean(b) + 0.25 * mean(b + 1)) / 0.6;
                level.clamp(0.0, 1.0)
            })
            .collect()
    }

    /// The `n`th oldest slot.
    fn order(&self, n: usize) -> usize {
        (self.head + n) % HISTORY
    }

    /// How far column `col` of the `n`th oldest reading is from its note, and the note.
    fn deviation(&self, n: usize, col: usize) -> Option<(f32, f32)> {
        let r = self.slots[self.order(n)];
        (r[col].is_finite() && r[2].is_finite()).then(|| (r[col] - r[2], r[2]))
    }

    /// The deviation averaged over a few neighbours of the same note.
    fn smooth(&self, n: usize, col: usize) -> Option<f32> {
        let (_, note) = self.deviation(n, col)?;
        let (mut sum, mut count) = (0.0f32, 0.0f32);
        for m in n.saturating_sub(SMOOTH)..=(n + SMOOTH).min(HISTORY - 1) {
            if let Some((d, t)) = self.deviation(m, col) {
                if (t - note).abs() < 0.01 {
                    sum += d;
                    count += 1.0;
                }
            }
        }
        Some(sum / count)
    }

    /// The curve of column `col` (0 heard, 1 made) as runs of `(slot, deviation)`: the readings
    /// in the order they came, broken where the sound is not voiced, the note changes or the
    /// sweep turns round.
    pub fn curve(&self, col: usize) -> Vec<Vec<(usize, f32)>> {
        let mut runs = Vec::new();
        let mut run: Vec<(usize, f32)> = Vec::new();
        let mut note = f32::NAN;
        let mut flush = |run: &mut Vec<(usize, f32)>| {
            if run.len() > 1 {
                runs.push(std::mem::take(run));
            }
            run.clear();
        };
        for n in 0..HISTORY {
            match (self.smooth(n, col), self.deviation(n, col)) {
                (Some(d), Some((_, t))) => {
                    let turned = self.order(n) == 0;
                    if turned || (!note.is_nan() && (t - note).abs() >= 0.01) {
                        flush(&mut run);
                    }
                    note = t;
                    run.push((self.order(n), d));
                }
                _ => {
                    flush(&mut run);
                    note = f32::NAN;
                }
            }
        }
        flush(&mut run);
        runs
    }

    /// The newest reading on the corrected pitch, when it is voiced: its slot and deviation.
    pub fn node(&self) -> Option<(usize, f32)> {
        let newest = self.newest();
        let r = self.slots[newest];
        (r[1].is_finite() && r[2].is_finite())
            .then(|| (newest, self.smooth(HISTORY - 1, 1).unwrap_or(r[1] - r[2])))
    }

    /// For pictures: what the real effect reads while it corrects four seconds of a made-up
    /// voice (a tone near A2 that drifts a little sharp and flat), one reading a frame at 60
    /// frames a second.
    pub fn seeded() -> Self {
        let rate = 48_000u32;
        let mut values = FxKind::Plumbline.defaults();
        values[1] = key_scale::SCALE_CHROMATIC as f32;
        values[3] = 35.0;
        let mut fx = Plumbline::new(rate, &[]);
        fx.retune_mixer(&values);
        let block = (rate / 60) as usize;
        let mut phase = 0.0f64;
        let mut ring = Ring::default();
        for frame in 0..HISTORY {
            let t = frame as f64 / 60.0;
            // Pitch in semitones from A2: a slow drift of up to 0.25 and a wobble of 0.12.
            let semis = 0.25 * (t * 1.7).sin() + 0.12 * (t * std::f64::consts::TAU * 1.1).sin();
            let mut l = vec![0.0f32; block];
            for x in &mut l {
                phase += 220.0 * 2f64.powf(semis / 12.0) / f64::from(rate);
                let a = phase * std::f64::consts::TAU;
                *x = (0.4 * a.sin() + 0.2 * (2.0 * a).sin() + 0.1 * (3.0 * a).sin()) as f32;
            }
            let mut out_l = vec![0.0f32; block];
            let mut out_r = vec![0.0f32; block];
            fx.process((&l, &l), (&mut out_l, &mut out_r));
            ring.push(fx.reading());
        }
        ring
    }
}

/// The lowest and highest pitch the chosen voice is listened for, in Hz.
pub fn voice_range(params: &[f32]) -> (f32, f32) {
    let v = VOICES[(params[12].round().max(0.0) as usize).min(VOICES.len() - 1)];
    (v.1, v.2)
}

/// A pitch of `hz` as its note and frequency.
pub fn note_text(hz: f32) -> String {
    let n = key_scale::hz_to_midi(hz, 440.0).round() as i32;
    format!("{} ({:.1}Hz)", key_scale::note_name(n), hz)
}

/// The white keys, as pitch classes, from C.
pub const WHITES: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
/// The black keys: their pitch class and the white key boundary they sit on.
pub const BLACKS: [(usize, f32); 5] = [(1, 1.0), (3, 2.0), (6, 4.0), (8, 5.0), (10, 6.0)];
/// The keyboard: its ends, the top and bottom of the white keys, and the top of the black ones.
pub const KEYS: (f32, f32, f32, f32) = (500.0, 1287.0, 742.0, 885.0);
pub const BLACK_TOP: f32 = 790.0;
/// Half the width of a black key.
pub const BLACK_HALF: f32 = 20.0;

/// The notes the key and scale allow, one bit for each pitch class from C.
pub fn allowed_notes(params: &[f32]) -> u16 {
    key_scale::mask(
        params[0].round() as i32,
        params[1].round() as i32,
        params[2].round().clamp(0.0, 4095.0) as u16,
        0,
        false,
    )
}

/// What clicking the key of pitch class `pc` sets while `mask` is allowed: the note is locked
/// or unlocked and the scale becomes Custom, both as `(parameter, value)`.
pub fn toggled_note(mask: u16, pc: usize) -> [(usize, f32); 2] {
    let notes = (mask ^ (1 << pc)) & 0x0fff;
    // Locking every note away would leave nothing to sing to: all twelve then.
    let notes = if notes == 0 { 0x0fff } else { notes };
    [(2, f32::from(notes)), (1, key_scale::SCALE_CUSTOM as f32)]
}
