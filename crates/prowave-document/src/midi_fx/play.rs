//! Running a track's MIDI effects over the notes it plays.
use super::*;

/// An effect in a chain, which can be switched off without losing its settings.
#[derive(Clone, Debug, PartialEq)]
pub struct FxSlot {
    pub fx: MidiFx,
    pub on: bool,
}

/// A small generator for the same numbers every time.
pub(super) fn noise(seed: u32, a: u64, b: u64) -> f32 {
    let mut x = u64::from(seed)
        ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ b.wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    (x >> 40) as f32 / 16_777_216.0 * 2.0 - 1.0
}

pub(super) const MAJOR: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

pub(super) const MINOR: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];

/// `pitch` moved to the nearest note of the scale (down first when two are as near).
pub fn in_scale(pitch: u8, root: u8, minor: bool) -> u8 {
    let scale = if minor { &MINOR } else { &MAJOR };
    let mut best = pitch;
    let mut best_d = i32::MAX;
    for delta in 0..=6i32 {
        for sign in [-1, 1] {
            let p = i32::from(pitch) + sign * delta;
            if !(0..=127).contains(&p) {
                continue;
            }
            let degree = ((p - i32::from(root)).rem_euclid(12)) as u8;
            if scale.contains(&degree) && delta < best_d {
                best_d = delta;
                best = p as u8;
            }
        }
        if best_d != i32::MAX {
            break;
        }
    }
    best
}

pub(super) fn clamp_pitch(p: i32) -> Option<u8> {
    (0..=127).contains(&p).then_some(p as u8)
}

/// Runs `notes` (absolute beats, any order) through the chain; the result is sorted by start.
pub fn apply(chain: &[FxSlot], mut notes: Vec<NoteEvent>) -> Vec<NoteEvent> {
    for slot in chain.iter().filter(|s| s.on) {
        notes = run(&slot.fx, notes);
        notes.truncate(MAX_FX_NOTES);
    }
    notes.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
    notes
}

/// The LFO of a Modulator at `beat`, from -1 to 1.
pub(super) fn lfo(shape: LfoShape, period: u8, seed: u32, beat: f64) -> f64 {
    let len = MOD_PERIODS[(period as usize).min(MOD_PERIODS.len() - 1)];
    let cycles = beat / len;
    shape.at(cycles, cycles.floor() as i64, seed)
}

/// The controller changes the Modulators of `chain` make between the beats `from` and `to`: a
/// change each time the controller's value moves, at the smallest every sixteenth of a beat.
pub fn controls(chain: &[FxSlot], from: f64, to: f64) -> Vec<ModControl> {
    let mut out = Vec::new();
    if !(from.is_finite() && to.is_finite()) || to <= from {
        return out;
    }
    for slot in chain.iter().filter(|s| s.on) {
        let MidiFx::Modulator {
            shape,
            period,
            depth,
            target: ModTarget::Controller { number },
            seed,
        } = slot.fx
        else {
            continue;
        };
        let len = MOD_PERIODS[(period as usize).min(MOD_PERIODS.len() - 1)];
        let step = (len / 16.0).max(1.0 / 16.0);
        let mut last: Option<u8> = None;
        let mut beat = from;
        let mut count = 0usize;
        while beat <= to && count < MAX_FX_NOTES {
            let swing = lfo(shape, period, seed, beat) * f64::from(depth) / 100.0 * 63.0;
            let value = (64.0 + swing).round().clamp(0.0, 127.0) as u8;
            if last != Some(value) {
                out.push(ModControl {
                    beat,
                    number,
                    value,
                });
                last = Some(value);
                count += 1;
            }
            beat += step;
        }
    }
    out.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    out
}

pub(super) fn run(fx: &MidiFx, notes: Vec<NoteEvent>) -> Vec<NoteEvent> {
    match *fx {
        // A script that fails leaves the notes as they were (the window says what is wrong).
        MidiFx::Scripter { ref source } => crate::scripter::run(source, &notes).unwrap_or(notes),
        MidiFx::Modulator {
            shape,
            period,
            depth,
            target,
            seed,
        } => notes
            .into_iter()
            .filter_map(|n| {
                let x = lfo(shape, period, seed, n.start_beat) * f64::from(depth) / 100.0;
                match target {
                    ModTarget::Velocity => Some(NoteEvent {
                        vel: (f64::from(n.vel) + x * 63.0).round().clamp(1.0, 127.0) as u8,
                        ..n
                    }),
                    ModTarget::Pitch => Some(NoteEvent {
                        pitch: clamp_pitch(i32::from(n.pitch) + (x * 12.0).round() as i32)?,
                        ..n
                    }),
                    // A controller does not change the notes.
                    ModTarget::Controller { .. } => Some(n),
                }
            })
            .collect(),
        MidiFx::Transposer { semitones } => notes
            .into_iter()
            .filter_map(|n| {
                let pitch = clamp_pitch(i32::from(n.pitch) + i32::from(semitones))?;
                Some(NoteEvent { pitch, ..n })
            })
            .collect(),
        MidiFx::Velocity { add, scale } => notes
            .into_iter()
            .map(|n| {
                let v =
                    (f32::from(n.vel) * f32::from(scale) / 100.0).round() as i32 + i32::from(add);
                NoteEvent {
                    vel: v.clamp(1, 127) as u8,
                    ..n
                }
            })
            .collect(),
        MidiFx::Scale { root, minor } => notes
            .into_iter()
            .map(|n| NoteEvent {
                pitch: in_scale(n.pitch, root, minor),
                ..n
            })
            .collect(),
        MidiFx::Chord { kind } => {
            let mut out = Vec::with_capacity((notes.len() * 3).min(MAX_FX_NOTES));
            for n in notes {
                if out.len() >= MAX_FX_NOTES {
                    break;
                }
                out.push(n);
                for &i in kind.intervals() {
                    if let Some(pitch) = clamp_pitch(i32::from(n.pitch) + i) {
                        out.push(NoteEvent { pitch, ..n });
                    }
                }
            }
            out
        }
        MidiFx::Repeater { rate } => {
            let step = rate.beats();
            let mut out = Vec::new();
            for n in notes {
                if out.len() >= MAX_FX_NOTES {
                    break;
                }
                let mut at = n.start_beat;
                let mut count = 0;
                while at < n.end_beat - 1e-6 && count < 512 {
                    out.push(NoteEvent {
                        start_beat: at,
                        end_beat: (at + step * 0.9).min(n.end_beat),
                        ..n
                    });
                    at += step;
                    count += 1;
                }
            }
            out
        }
        MidiFx::Arpeggiator {
            rate,
            pattern,
            octaves,
            gate,
        } => arpeggiate(notes, rate.beats(), pattern, octaves.clamp(1, 4), gate),
        MidiFx::Randomizer {
            pitch,
            velocity,
            timing,
            seed,
        } => notes
            .into_iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let key = (n.start_beat * 960.0) as u64;
                let id = i as u64 ^ (u64::from(n.pitch) << 40);
                let dp = (noise(seed, key, id) * (f32::from(pitch) + 0.999)).trunc() as i32;
                let dv = (noise(seed ^ 1, key, id) * (f32::from(velocity) + 0.999)).trunc() as i32;
                let dt = f64::from(noise(seed ^ 2, key, id)) * f64::from(timing) / 100.0 * 0.25;
                let p = clamp_pitch(i32::from(n.pitch) + dp)?;
                let start = (n.start_beat + dt).max(0.0);
                Some(NoteEvent {
                    start_beat: start,
                    end_beat: (n.end_beat + (start - n.start_beat)).max(start + 1e-3),
                    pitch: p,
                    vel: (i32::from(n.vel) + dv).clamp(1, 127) as u8,
                    ..n
                })
            })
            .collect(),
    }
}

/// Replaces each group of notes that start together by the notes one after the other.
pub(super) fn arpeggiate(
    mut notes: Vec<NoteEvent>,
    step: f64,
    pattern: ArpPattern,
    octaves: u8,
    gate: u8,
) -> Vec<NoteEvent> {
    notes.sort_by(|a, b| {
        a.start_beat
            .total_cmp(&b.start_beat)
            .then(a.pitch.cmp(&b.pitch))
    });
    let mut out = Vec::new();
    let mut i = 0;
    while i < notes.len() {
        // The notes that start within a hair of the first one are a chord, on the same track.
        let first = notes[i];
        let mut j = i;
        while j < notes.len()
            && notes[j].start_beat - first.start_beat < 0.02
            && notes[j].track == first.track
        {
            j += 1;
        }
        let group = &notes[i..j];
        let end = group
            .iter()
            .map(|n| n.end_beat)
            .fold(first.end_beat, f64::max);
        let vel = group.iter().map(|n| n.vel).max().unwrap_or(first.vel);
        let mut pitches: Vec<u8> = Vec::new();
        for o in 0..octaves {
            pitches.extend(
                group
                    .iter()
                    .filter_map(|n| clamp_pitch(i32::from(n.pitch) + 12 * i32::from(o))),
            );
        }
        let order = sequence(&pitches, pattern, first.start_beat);
        let mut at = first.start_beat;
        let mut k = 0usize;
        while at < end - 1e-6 && !order.is_empty() && k < 4096 && out.len() < MAX_FX_NOTES {
            out.push(NoteEvent {
                start_beat: at,
                end_beat: (at + step * f64::from(gate) / 100.0).min(end),
                pitch: order[k % order.len()],
                vel,
                track: first.track,
            });
            at += step;
            k += 1;
        }
        i = j;
    }
    out
}

/// The order the arpeggio plays `pitches` in, over one run (it then starts again).
pub(super) fn sequence(pitches: &[u8], pattern: ArpPattern, seed: f64) -> Vec<u8> {
    let mut up = pitches.to_vec();
    up.sort_unstable();
    up.dedup();
    match pattern {
        ArpPattern::Up => up,
        ArpPattern::Down => {
            up.reverse();
            up
        }
        ArpPattern::UpDown => {
            let mut v = up.clone();
            if up.len() > 2 {
                v.extend(up[1..up.len() - 1].iter().rev());
            } else if up.len() == 2 {
                v.push(up[0]);
                v.pop();
            }
            v
        }
        ArpPattern::Random => {
            let mut v = up;
            let key = (seed * 960.0) as u64;
            for k in (1..v.len()).rev() {
                let r = ((noise(7, key, k as u64) + 1.0) / 2.0 * (k as f32 + 1.0)) as usize;
                v.swap(k, r.min(k));
            }
            v
        }
        ArpPattern::AsPlayed => pitches.to_vec(),
    }
}
