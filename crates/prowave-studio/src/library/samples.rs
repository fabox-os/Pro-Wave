//! The sounds the factory Sampler and Quick Sampler patches play. Pro Wave makes them itself
//! (no recordings): a drum hit, a sung phrase, a one-bar beat and the "tapes" of the tape-replay
//! keyboard. They are written once, as WAV files, into a folder of the user's config folder, so a
//! saved project can point at them.
use std::f32::consts::TAU;
use std::path::Path;
use std::path::PathBuf;

pub const RATE: u32 = 32_000;
/// Seconds of one tape of the tape-replay keyboard; it ends when the tape runs out.
const TAPE_SECONDS: f32 = 4.0;
/// The keys the tapes are made at.
pub const TAPE_KEYS: [u8; 5] = [48, 54, 60, 66, 72];
/// Tempo of the beat and the sung phrase.
const PHRASE_BPM: f32 = 100.0;

/// What can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Hit,
    Vocal,
    Break,
    Tape(Tape, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tape {
    Strings,
    Choir,
    Flutes,
}

impl Sound {
    fn file_name(self) -> String {
        match self {
            Sound::Hit => "one-shot-hit.wav".into(),
            Sound::Vocal => "chopped-vocal.wav".into(),
            Sound::Break => "sliced-break.wav".into(),
            Sound::Tape(t, key) => {
                let name = match t {
                    Tape::Strings => "strings",
                    Tape::Choir => "choir",
                    Tape::Flutes => "flutes",
                };
                format!("tape-{name}-{key}.wav")
            }
        }
    }
}

/// A repeatable noise source.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

fn hz(key: u8) -> f32 {
    440.0 * 2f32.powf((f32::from(key) - 69.0) / 12.0)
}

/// The number of frames of the beat or phrase: two bars for the phrase, one for the beat.
fn frames_of_beats(beats: f32) -> usize {
    (beats * 60.0 / PHRASE_BPM * RATE as f32) as usize
}

/// Where the eight equal slices of a sound of `frames` frames start.
pub fn slices(frames: usize) -> Vec<u32> {
    (0..8).map(|i| (frames * i / 8) as u32).collect()
}

/// Frames of the sung phrase and of the beat, for their slice points.
pub fn phrase_frames(sound: Sound) -> usize {
    match sound {
        Sound::Vocal => frames_of_beats(8.0),
        Sound::Break => frames_of_beats(4.0),
        _ => 0,
    }
}

fn hit() -> Vec<f32> {
    let n = RATE as usize;
    let mut noise = Noise(0x2545_f491);
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += TAU * (48.0 + 120.0 * (-t * 30.0).exp()) / RATE as f32;
            let body = phase.sin() * (-t * 6.0).exp();
            let snap = noise.next() * (-t * 45.0).exp() * 0.5;
            (body + snap) * 0.65
        })
        .collect()
}

/// A kick, snare and hats on a two-handed one-bar pattern of eighths.
fn beat() -> Vec<f32> {
    let n = frames_of_beats(4.0);
    let step = n / 8;
    let mut out = vec![0.0f32; n];
    let mut noise = Noise(0x9e37_79b9);
    let kicks = [true, false, false, true, false, true, false, false];
    let snares = [false, false, true, false, false, false, true, false];
    for s in 0..8 {
        let mut phase = 0.0f32;
        let mut last = 0.0;
        for i in 0..step {
            let t = i as f32 / RATE as f32;
            let at = s * step + i;
            let mut v = 0.0;
            if kicks[s] {
                phase += TAU * (50.0 + 100.0 * (-t * 35.0).exp()) / RATE as f32;
                v += phase.sin() * (-t * 9.0).exp() * 0.8;
            }
            let r = noise.next();
            if snares[s] {
                let tone = (TAU * 190.0 * t).sin() * (-t * 20.0).exp();
                v += (r * (-t * 14.0).exp() + tone) * 0.45;
            }
            // Hats: noise with the low end taken out.
            let high = r - last;
            last = r;
            v += high * (-t * if s % 2 == 0 { 60.0 } else { 25.0 }).exp() * 0.18;
            if let Some(slot) = out.get_mut(at) {
                *slot = v.clamp(-1.0, 1.0);
            }
        }
    }
    out
}

/// A resonant band pass used to give the sung syllables their vowel.
struct Formant {
    a1: f32,
    a2: f32,
    gain: f32,
    y1: f32,
    y2: f32,
}

impl Formant {
    fn new(freq: f32, width: f32) -> Self {
        let r = (-std::f32::consts::PI * width / RATE as f32).exp();
        Self {
            a1: 2.0 * r * (TAU * freq / RATE as f32).cos(),
            a2: -r * r,
            gain: 1.0 - r,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.gain * x + self.a1 * self.y1 + self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Formant frequencies of the vowels a, e, i, o and u.
const VOWELS: [[f32; 3]; 5] = [
    [800.0, 1150.0, 2900.0],
    [400.0, 2000.0, 2600.0],
    [300.0, 2300.0, 3000.0],
    [500.0, 800.0, 2800.0],
    [350.0, 650.0, 2700.0],
];

/// Eight sung syllables, one on each slice.
fn vocal() -> Vec<f32> {
    let n = frames_of_beats(8.0);
    let step = n / 8;
    let mut out = vec![0.0f32; n];
    let keys = [57u8, 60, 62, 64, 62, 57, 60, 55];
    let vowels = [0usize, 1, 2, 3, 4, 0, 3, 1];
    for s in 0..8 {
        let mut formants = VOWELS[vowels[s]].map(|f| Formant::new(f, 90.0 + f * 0.04));
        let mut phase = 0.0f32;
        for i in 0..step {
            let t = i as f32 / RATE as f32;
            let len = step as f32 / RATE as f32;
            let vib = 1.0 + 0.008 * (TAU * 5.5 * t).sin() * (t * 3.0).min(1.0);
            phase = (phase + hz(keys[s]) * vib / RATE as f32).fract();
            // A glottal pulse train: a falling ramp.
            let source = 1.0 - 2.0 * phase;
            let v: f32 = formants.iter_mut().map(|f| f.run(source)).sum();
            let env = (t / 0.02).min(1.0) * ((len - t) / 0.08).clamp(0.0, 1.0);
            if let Some(slot) = out.get_mut(s * step + i) {
                *slot = (v * env * 1.4).clamp(-1.0, 1.0);
            }
        }
    }
    out
}

/// One "tape" of the tape-replay keyboard at `key`: wow and flutter, a soft top and tape hiss.
fn tape(kind: Tape, key: u8) -> Vec<f32> {
    let n = (TAPE_SECONDS * RATE as f32) as usize;
    let mut noise = Noise(0x1234_5678 ^ u32::from(key));
    let f0 = hz(key);
    let voices: &[f32] = match kind {
        Tape::Strings => &[-7.0, 0.0, 6.0],
        Tape::Choir => &[-9.0, 0.0, 8.0],
        Tape::Flutes => &[0.0],
    };
    let mut phases = vec![0.0f32; voices.len()];
    let mut formants = VOWELS[0].map(|f| Formant::new(f, 110.0 + f * 0.05));
    let mut low = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let wow = 1.0 + 0.0025 * (TAU * 0.7 * t).sin() + 0.0012 * (TAU * 6.3 * t).sin();
            let vib = 1.0 + 0.004 * (TAU * 5.2 * t).sin() * ((t - 0.3) * 2.0).clamp(0.0, 1.0);
            let mut v = 0.0;
            for (phase, cents) in phases.iter_mut().zip(voices) {
                let detune = 2f32.powf(cents / 1200.0);
                *phase = (*phase + f0 * wow * vib * detune / RATE as f32).fract();
                v += match kind {
                    Tape::Strings | Tape::Choir => 1.0 - 2.0 * *phase,
                    Tape::Flutes => {
                        (TAU * *phase).sin()
                            + 0.25 * (TAU * 2.0 * *phase).sin()
                            + 0.08 * (TAU * 3.0 * *phase).sin()
                    }
                };
            }
            v /= voices.len() as f32;
            let v = match kind {
                Tape::Choir => formants.iter_mut().map(|f| f.run(v)).sum::<f32>() * 3.0,
                _ => v,
            };
            // The tape head's soft top.
            low += 0.45 * (v - low);
            let breath = if kind == Tape::Flutes {
                noise.next() * 0.025
            } else {
                0.0
            };
            let hiss = noise.next() * 0.004;
            let attack = match kind {
                Tape::Flutes => 0.05,
                _ => 0.18,
            };
            let env = (t / attack).min(1.0) * ((TAPE_SECONDS - t) / 0.2).clamp(0.0, 1.0);
            ((low + breath) * 0.6 * env + hiss).clamp(-1.0, 1.0)
        })
        .collect()
}

/// The mono samples of `sound`.
pub fn render(sound: Sound) -> Vec<f32> {
    match sound {
        Sound::Hit => hit(),
        Sound::Vocal => vocal(),
        Sound::Break => beat(),
        Sound::Tape(kind, key) => tape(kind, key),
    }
}

/// The file of `sound` in `dir`, made when it is not there yet.
pub fn file(dir: &Path, sound: Sound) -> std::io::Result<PathBuf> {
    let path = dir.join(sound.file_name());
    if path.metadata().is_ok_and(|m| m.len() > 44) {
        return Ok(path);
    }
    std::fs::create_dir_all(dir)?;
    let stereo: Vec<f32> = render(sound).iter().flat_map(|&v| [v, v]).collect();
    let tmp = path.with_extension("wav.tmp");
    prowave_engine::write_wav(&tmp, &stereo, RATE)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Where the factory sounds go: `<config folder>/factory-samples`, or a temporary folder when
/// there is no config folder.
pub fn default_dir() -> PathBuf {
    crate::recent_files::config_dir()
        .unwrap_or_else(|| crate::host::temp_dir().join("prowave"))
        .join("factory-samples")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pitch(samples: &[f32]) -> f32 {
        // Autocorrelation over a steady second.
        let x = &samples[RATE as usize..RATE as usize * 2];
        let corr = |lag: usize| -> f32 { x.iter().zip(&x[lag..]).map(|(a, b)| a * b).sum() };
        let (lo, hi) = (RATE as usize / 1000, RATE as usize / 60);
        let best = (lo..hi)
            .max_by(|&a, &b| corr(a).total_cmp(&corr(b)))
            .unwrap_or(lo);
        RATE as f32 / best as f32
    }

    #[test]
    fn the_tapes_play_at_their_key_and_the_sounds_are_audible_and_finite() {
        for tape in [Tape::Strings, Tape::Flutes] {
            let found = pitch(&render(Sound::Tape(tape, 60)));
            assert!((found / hz(60) - 1.0).abs() < 0.03, "{tape:?}: {found} Hz");
        }
        for s in [
            Sound::Hit,
            Sound::Vocal,
            Sound::Break,
            Sound::Tape(Tape::Choir, 48),
        ] {
            let x = render(s);
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(x.iter().all(|v| v.is_finite()), "{s:?}");
            assert!(peak > 0.2 && peak <= 1.0, "{s:?}: peak {peak}");
        }
        assert_eq!(render(Sound::Break).len(), phrase_frames(Sound::Break));
        assert_eq!(slices(800), [0, 100, 200, 300, 400, 500, 600, 700]);
    }

    #[test]
    fn a_sound_is_written_once_and_reads_back() {
        let dir = tempfile::tempdir().expect("dir");
        let path = file(dir.path(), Sound::Hit).expect("write");
        let first = std::fs::metadata(&path).expect("meta").modified().ok();
        assert_eq!(file(dir.path(), Sound::Hit).expect("again"), path);
        assert_eq!(
            std::fs::metadata(&path).expect("meta").modified().ok(),
            first
        );
        let audio = prowave_engine::AudioFile::open(&path).expect("open");
        assert!((audio.duration_secs() - 1.0).abs() < 0.01);
    }
}
