//! ES2's modulation router (ten slots: source, destination, amount) and vector envelope.
use super::params::*;
use super::voice::Voice;
use crate::filter::SvfCoefs;
use crate::param::Settings;

/// What a voice plays with until the next control block.
#[derive(Clone, Copy, Default)]
pub struct Mod {
    /// Cycles per sample of each oscillator.
    pub dt: [f32; 3],
    pub pw: [f32; 3],
    pub level: [f32; 3],
    pub fm: f32,
    pub filter1: SvfCoefs,
    pub filter2: SvfCoefs,
    pub volume: f32,
}

/// The state of the instrument the voices share.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub sample_rate: f32,
    pub sample_time: f32,
    pub tuning: f32,
    pub bend: f32,
    pub bend_semis: f32,
    pub wheel: f32,
    pub pressure: f32,
    pub lfo: [f32; 2],
    /// Where the vector pad is for the voice being prepared.
    pub vector: (f32, f32),
}

/// The vector pad position `age` seconds into a note that was released at `released`
/// seconds (0 while held).
pub fn vector_at(s: &Settings, age: f32, released: f32) -> (f32, f32) {
    if !s.on(VECTOR_ON) {
        return (s.get(PAD_X), s.get(PAD_Y));
    }
    let point = |i: usize| {
        let at = VECTOR_FIRST + i * POINT_FIELDS;
        (s.get(at), s.get(at + 1), s.get(at + 2))
    };
    let sustain = s.choice(VECTOR_SUSTAIN).clamp(2, VECTOR_POINTS) - 1;
    let to_sustain: f32 = (1..=sustain).map(|i| point(i).0).sum();
    let mut t = age;
    if released <= 0.0 {
        if s.on(VECTOR_LOOP) && to_sustain > 0.0 && t > to_sustain {
            // Loop between the second point and the sustain point.
            let first = point(1).0;
            let span = to_sustain - first;
            if span > 0.0 {
                t = first + (t - first) % span;
            }
        }
        walk(point, 0, sustain, t)
    } else {
        let after = age - released;
        walk(point, sustain, VECTOR_POINTS - 1, after)
    }
}

/// The position `t` seconds after point `from`, moving through the points up to `to`.
fn walk(
    point: impl Fn(usize) -> (f32, f32, f32),
    from: usize,
    to: usize,
    mut t: f32,
) -> (f32, f32) {
    let (_, mut x, mut y) = point(from);
    for i in from + 1..=to {
        let (time, nx, ny) = point(i);
        if t < time {
            let k = t / time;
            return (x + (nx - x) * k, y + (ny - y) * k);
        }
        t -= time;
        (x, y) = (nx, ny);
    }
    (x, y)
}

/// The summed modulation of every destination for `voice`.
pub fn route(s: &Settings, voice: &Voice, f: &Frame) -> [f32; 19] {
    let key = (f32::from(voice.note) - 60.0) / 60.0;
    let sources = [
        0.0,
        f.lfo[0],
        f.lfo[1],
        voice.env[0].level,
        voice.env[1].level,
        voice.env[2].level,
        voice.velocity,
        key,
        f.wheel,
        f.bend,
        f.vector.0,
        f.vector.1,
        f.pressure,
        1.0,
    ];
    let mut out = [0.0; 19];
    for slot in 0..ROUTER_SLOTS {
        let at = ROUTER_FIRST + slot * SLOT_FIELDS;
        let dest = s.choice(at + 1);
        if dest == 0 || dest >= out.len() {
            continue;
        }
        out[dest] += sources.get(s.choice(at)).copied().unwrap_or(0.0) * s.get(at + 2);
    }
    out
}
