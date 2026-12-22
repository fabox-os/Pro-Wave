//! The wavetables, built in code from their spectra: each has a number of frames to move
//! through, and each frame one copy per octave with no harmonic above the Nyquist limit.
use std::sync::OnceLock;

const SIZE: usize = 1024;
pub const FRAMES: usize = 16;
pub const TABLES: usize = 4;
/// Copies holding 512, 256, ... 1 harmonics.
const LEVELS: usize = 10;

/// In-place inverse Fourier transform of `re`/`im` (length a power of two).
fn inverse_fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (angle * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - x;
                im[b] = im[a] - y;
                re[a] += x;
                im[a] += y;
            }
        }
        len *= 2;
    }
}

/// The level of harmonic `h` (from 1) in frame position `p` (0 to 1) of `table`.
fn harmonic(table: usize, p: f32, h: usize) -> f32 {
    let hf = h as f32;
    let odd = !h.is_multiple_of(2);
    match table {
        // Sine, then triangle, sawtooth and square.
        0 => {
            let sine = if h == 1 { 1.0 } else { 0.0 };
            let tri = if odd {
                let sign = if (h / 2).is_multiple_of(2) { 1.0 } else { -1.0 };
                sign / (hf * hf)
            } else {
                0.0
            };
            let saw = 1.0 / hf;
            let square = if odd { 1.0 / hf } else { 0.0 };
            let shapes = [sine, tri, saw, square];
            let x = p * 3.0;
            let i = (x as usize).min(2);
            let k = x - i as f32;
            shapes[i] * (1.0 - k) + shapes[i + 1] * k
        }
        // A voice: two formants that move from "ah" to "ee".
        1 => {
            let f1 = 7.0 - 4.0 * p;
            let f2 = 11.0 + 12.0 * p;
            let formant = |f: f32| (-((hf - f) / 2.0).powi(2)).exp();
            (formant(f1) + 0.6 * formant(f2) + 0.05) / hf.sqrt()
        }
        // Hard digital spectra: every n-th harmonic, n growing with the position.
        2 => {
            let step = 1 + (p * 6.0) as usize;
            if h % step == 1 % step || h <= 2 {
                1.0 / hf.sqrt() / 2.0
            } else {
                0.0
            }
        }
        // Drawbar-like stacks of octaves and fifths, brighter along the table.
        _ => {
            let partials = [1, 2, 3, 4, 6, 8, 10, 12, 16];
            partials
                .iter()
                .position(|&n| n == h)
                .map_or(0.0, |i| (-(i as f32) * (1.0 - p) * 0.8).exp() / 2.0)
        }
    }
}

struct Set {
    /// `TABLES * FRAMES * LEVELS` waves of `SIZE` samples.
    data: Vec<f32>,
}

fn build() -> Set {
    let mut data = vec![0.0; TABLES * FRAMES * LEVELS * SIZE];
    let mut re = vec![0.0; SIZE];
    let mut im = vec![0.0; SIZE];
    for table in 0..TABLES {
        for frame in 0..FRAMES {
            let p = frame as f32 / (FRAMES - 1) as f32;
            let spectrum: Vec<f32> = (1..=SIZE / 2 - 1).map(|h| harmonic(table, p, h)).collect();
            // The loudness of the full wave sets the gain of all its copies.
            let mut gain = 0.0;
            for level in 0..LEVELS {
                let limit = (SIZE / 2) >> level;
                re.fill(0.0);
                im.fill(0.0);
                for (i, a) in spectrum.iter().enumerate().take(limit.min(spectrum.len())) {
                    let h = i + 1;
                    // A sine wave: -j/2 at h and +j/2 at -h.
                    im[h] = -a / 2.0;
                    im[SIZE - h] = a / 2.0;
                }
                inverse_fft(&mut re, &mut im);
                if level == 0 {
                    let peak = re.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    gain = if peak > 0.0 { 0.9 / peak } else { 0.0 };
                }
                let at = (((table * FRAMES) + frame) * LEVELS + level) * SIZE;
                for (slot, v) in data[at..at + SIZE].iter_mut().zip(&re) {
                    *slot = v * gain;
                }
            }
        }
    }
    Set { data }
}

fn set() -> &'static Set {
    static SET: OnceLock<Set> = OnceLock::new();
    SET.get_or_init(build)
}

/// Builds the tables now (it allocates; do it before the audio thread needs them).
pub fn prepare() {
    let _ = set();
}

/// The wave of `table` at position `pos` (0 to 1) and phase `phase` (0 to 1), for a note of
/// `dt` cycles per sample.
pub fn read(table: usize, pos: f32, phase: f32, dt: f32) -> f32 {
    let set = set();
    let harmonics = (0.5 / dt.max(1e-6)).max(1.0);
    let level = ((512.0 / harmonics).log2().ceil().max(0.0) as usize).min(LEVELS - 1);
    let p = pos.clamp(0.0, 1.0) * (FRAMES - 1) as f32;
    let f0 = p as usize;
    let f1 = (f0 + 1).min(FRAMES - 1);
    let k = p - f0 as f32;
    let x = phase * SIZE as f32;
    let i = (x as usize) & (SIZE - 1);
    let j = (i + 1) & (SIZE - 1);
    let frac = x - x.floor();
    let wave = |frame: usize| {
        let at = (((table.min(TABLES - 1) * FRAMES) + frame) * LEVELS + level) * SIZE;
        let (a, b) = (set.data[at + i], set.data[at + j]);
        a + (b - a) * frac
    };
    wave(f0) * (1.0 - k) + wave(f1) * k
}
