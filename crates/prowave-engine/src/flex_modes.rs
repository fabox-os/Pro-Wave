//! The behaviour of each Flex Time mode and its settings (Logic: the parameters of the track's
//! Flex mode), on top of the time map in [`crate::flex`].
//!
//! - **Slicing**: the sound is cut at the transients (and at the Flex markers) and every slice
//!   moves whole, never stretched. Slices can be shortened ([`FlexParams::slice_length`]) and
//!   the gaps filled by repeating the end of a slice, fading with [`FlexParams::decay`].
//! - **Rhythmic**: each slice keeps its attack and its own speed; when it has to last longer, the
//!   end of the slice is repeated as a crossfaded loop ([`FlexParams::loop_length`],
//!   [`FlexParams::loop_offset`]) that can fade out.
//! - **Monophonic**: pitch kept, time stretched; with [`FlexParams::percussive`] each transient
//!   starts a new stretch, so the attacks stay where they were put.
//! - **Polyphonic**: Tideway's phase-locked vocoder (in [`crate::flex`]).
//! - **Speed**: faster or slower with the pitch, like tape.
//! - **Tempophone**: grains of [`FlexParams::grain`] seconds read from where the time map says,
//!   without lining them up, crossfaded by [`FlexParams::grain_crossfade`].
use crate::flex::{self, FlexMode, WarpPoint, MAX_POINTS, MAX_SECONDS};

/// The settings of the Flex modes; a mode reads only its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlexParams {
    /// Slicing: fill the gap after a slice by repeating its end.
    pub fill_gaps: bool,
    /// Slicing and Rhythmic: how much the repeated part fades out, 0 to 1.
    pub decay: f32,
    /// Slicing: how much of each slice is heard, 0.05 to 1.
    pub slice_length: f32,
    /// Rhythmic: seconds of the end of a slice that are repeated.
    pub loop_length: f32,
    /// Rhythmic: seconds before the end of a slice where the repeated part stops.
    pub loop_offset: f32,
    /// Monophonic: every transient keeps its place (for percussive playing).
    pub percussive: bool,
    /// Tempophone: the length of a grain in seconds.
    pub grain: f32,
    /// Tempophone: the part of a grain that crossfades into the next, 0 to 1.
    pub grain_crossfade: f32,
}

impl Default for FlexParams {
    fn default() -> Self {
        Self {
            fill_gaps: true,
            decay: 0.0,
            slice_length: 1.0,
            loop_length: 0.08,
            loop_offset: 0.01,
            percussive: true,
            grain: 0.06,
            grain_crossfade: 0.25,
        }
    }
}

impl FlexParams {
    /// The settings inside their ranges (values from files are untrusted).
    pub fn clamped(self) -> Self {
        let d = Self::default();
        let c = |x: f32, lo: f32, hi: f32, or: f32| {
            if x.is_finite() {
                x.clamp(lo, hi)
            } else {
                or
            }
        };
        Self {
            fill_gaps: self.fill_gaps,
            decay: c(self.decay, 0.0, 1.0, d.decay),
            slice_length: c(self.slice_length, 0.05, 1.0, d.slice_length),
            loop_length: c(self.loop_length, 0.01, 0.5, d.loop_length),
            loop_offset: c(self.loop_offset, 0.0, 0.2, d.loop_offset),
            percussive: self.percussive,
            grain: c(self.grain, 0.01, 0.25, d.grain),
            grain_crossfade: c(self.grain_crossfade, 0.0, 1.0, d.grain_crossfade),
        }
    }

    /// Whether these settings change the sound of `mode` even with no marker moved.
    pub fn changes_sound(self, mode: FlexMode) -> bool {
        match mode {
            FlexMode::Slicing => self.clamped().slice_length < 0.999,
            _ => false,
        }
    }
}

/// Whether `mode` cuts or restarts the sound at transients.
pub fn uses_transients(mode: FlexMode, params: FlexParams) -> bool {
    match mode {
        FlexMode::Slicing | FlexMode::Rhythmic => true,
        FlexMode::Monophonic => params.percussive,
        _ => false,
    }
}

/// The time map of `markers` with a point on every transient, so that each attack lands
/// exactly where the markers put it. Markers win over transients within 5 ms of them.
fn map_with_transients(markers: &[WarpPoint], transients: &[f64], src_len: f64) -> Vec<WarpPoint> {
    let map = flex::clean_points(markers, src_len);
    let mut all: Vec<WarpPoint> = map.iter().skip(1).copied().collect();
    let marked: Vec<f64> = all.iter().map(|p| p.src).collect();
    for &t in transients.iter().take(MAX_POINTS) {
        if !t.is_finite() || t <= 0.0 || t >= src_len {
            continue;
        }
        let at = marked.partition_point(|m| *m < t);
        let near = |i: usize| marked.get(i).is_some_and(|m| (m - t).abs() < 0.005);
        if near(at) || (at > 0 && near(at - 1)) {
            continue;
        }
        all.push(WarpPoint {
            src: t,
            dst: flex::forward(&map, t),
        });
    }
    flex::clean_points(&all, src_len)
}

/// A stereo recording (interleaved) moved in time as `markers` say, the way `mode` does it
/// with its settings. `transients` are the hits of the recording, in seconds.
pub fn warp_with(
    input: &[f32],
    sample_rate: u32,
    markers: &[WarpPoint],
    transients: &[f64],
    mode: FlexMode,
    params: FlexParams,
) -> Vec<f32> {
    let params = params.clamped();
    let sr = f64::from(sample_rate.max(1));
    let frames = input.len() / 2;
    let src_len = frames as f64 / sr;
    let map = if uses_transients(mode, params) {
        map_with_transients(markers, transients, src_len)
    } else {
        flex::clean_points(markers, src_len)
    };
    let dst_len = flex::forward(&map, src_len).min(MAX_SECONDS);
    let out_frames = (dst_len * sr).round() as usize;
    if frames == 0 || out_frames == 0 {
        return Vec::new();
    }
    match mode {
        FlexMode::Slicing => sliced(input, sr, &map, out_frames, params),
        FlexMode::Rhythmic => looped(input, sr, &map, out_frames, params),
        FlexMode::Speed => flex::varispeed(input, sr, &map, out_frames),
        FlexMode::Tempophone => granular(input, sr, &map, out_frames, params),
        FlexMode::Monophonic | FlexMode::Polyphonic => {
            flex::stretch_pieces(input, sr, &map, out_frames, mode)
        }
    }
}

/// The frames of each piece: where it is in the recording and where it goes.
fn pieces(
    map: &[WarpPoint],
    sr: f64,
    src_frames: usize,
    out_frames: usize,
) -> impl Iterator<Item = (usize, usize, usize, usize)> + '_ {
    map.iter().enumerate().filter_map(move |(k, a)| {
        let s0 = (a.src * sr) as usize;
        let d0 = (a.dst * sr) as usize;
        let (s1, d1) = match map.get(k + 1) {
            Some(b) => ((b.src * sr) as usize, (b.dst * sr) as usize),
            None => (src_frames, out_frames),
        };
        let (s1, d1) = (s1.min(src_frames), d1.min(out_frames));
        (s1 > s0 && d1 > d0 && s0 < src_frames).then_some((s0, s1, d0, d1))
    })
}

/// Whether a piece carries on from the one before it without a seam (both played as
/// recorded and next to each other in both times), so that no fade is needed between them.
#[derive(Default)]
struct Joins(Option<(usize, usize)>);

impl Joins {
    fn next(&mut self, (s0, s1, d0, d1): (usize, usize, usize, usize), natural: bool) -> bool {
        let near = |a: usize, b: usize| a.abs_diff(b) <= 1;
        let joined = natural
            && self
                .0
                .map_or(s0 == 0 && d0 == 0, |(s, d)| near(s, s0) && near(d, d0));
        self.0 = natural.then_some((s1, d1));
        joined || d0 == 0
    }
}

fn add(out: &mut [f32], at: usize, value: (f32, f32), gain: f32) {
    if let Some(f) = out.get_mut(2 * at..2 * at + 2) {
        f[0] += value.0 * gain;
        f[1] += value.1 * gain;
    }
}

/// A piece of the recording that is heard from `s0` on for `len` frames: the frames after
/// `loop_end` (counted from `s0`) repeat the `loop_len` frames before it, crossfading over
/// `xf` frames where the loop wraps.
struct Loop {
    s0: usize,
    loop_end: usize,
    loop_len: usize,
    xf: usize,
}

impl Loop {
    fn frame(&self, input: &[f32], j: usize) -> (f32, f32) {
        let start = self.loop_end - self.loop_len;
        // Where in the loop's cycle frame `j` is; before the loop it is the plain recording.
        let pos = if j < self.loop_end {
            j
        } else {
            start + (j - start) % self.loop_len.max(1)
        };
        let value = flex::frame_at(input, self.s0 + pos);
        // The last `xf` frames of a cycle fade into what comes before the loop's start, so
        // that jumping back there is smooth.
        if pos + self.xf >= self.loop_end && pos >= self.loop_len {
            let into = (pos + self.xf - self.loop_end) as f32 / self.xf.max(1) as f32;
            let before = flex::frame_at(input, self.s0 + pos - self.loop_len);
            return (
                value.0 + (before.0 - value.0) * into,
                value.1 + (before.1 - value.1) * into,
            );
        }
        value
    }

    /// Of the loops ending a little before or after `loop_end`, the one whose two ends match
    /// best, so the repetition does not click or cancel.
    fn lined_up(mut self, input: &[f32], reach: usize, limit: usize) -> Self {
        let mono = |i: usize| {
            let (l, r) = flex::frame_at(input, self.s0 + i);
            l + r
        };
        let window = self.xf.max(64);
        let mut best = (f32::NEG_INFINITY, self.loop_len);
        let lo = self.loop_len.saturating_sub(reach).max(self.xf + 1);
        for len in (lo..=self.loop_len + reach).step_by(2) {
            if len + window > self.loop_end || self.loop_end > limit {
                break;
            }
            let (mut dot, mut a, mut b) = (0.0f32, 0.0f32, 0.0f32);
            for i in (0..window).step_by(2) {
                let x = mono(self.loop_end - window + i);
                let y = mono(self.loop_end - len - window + i);
                dot += x * y;
                a += x * x;
                b += y * y;
            }
            let score = dot / (a * b).sqrt().max(1e-9);
            if score > best.0 {
                best = (score, len);
            }
        }
        self.loop_len = best.1.min(self.loop_end);
        self
    }
}

/// Copies `len` frames of `source` to `d0`, with a short fade in (unless it is the start of
/// the sound), a fade out at the end when it is `cut`, and the frames from `fade_from` on
/// fading towards `1 - decay`.
#[allow(clippy::too_many_arguments)]
fn lay(
    out: &mut [f32],
    d0: usize,
    len: usize,
    fade: usize,
    fade_in: bool,
    cut: bool,
    fade_from: usize,
    decay: f32,
    source: impl Fn(usize) -> (f32, f32),
) {
    for j in 0..len {
        let mut g = 1.0f32;
        if fade_in && j < fade {
            g = j as f32 / fade.max(1) as f32;
        }
        if cut && len - j <= fade {
            g = g.min((len - j) as f32 / fade.max(1) as f32);
        }
        if j > fade_from && len > fade_from {
            g *= 1.0 - decay * (j - fade_from) as f32 / (len - fade_from) as f32;
        }
        add(out, d0 + j, source(j), g);
    }
}

fn sliced(input: &[f32], sr: f64, map: &[WarpPoint], out_frames: usize, p: FlexParams) -> Vec<f32> {
    let mut out = vec![0.0f32; out_frames * 2];
    let fade = (0.003 * sr) as usize;
    let src_frames = input.len() / 2;
    let mut joins = Joins::default();
    for (s0, s1, d0, d1) in pieces(map, sr, src_frames, out_frames) {
        let slice = (((s1 - s0) as f64 * f64::from(p.slice_length)) as usize).max(1);
        let room = d1 - d0;
        let fill = p.fill_gaps && room > slice && p.slice_length >= 0.999;
        let len = if fill { room } else { slice.min(room) };
        // Where the piece is not played as recorded, its edges are faded.
        let natural = len == s1 - s0 && room == len;
        let joined = joins.next((s0, s1, d0, d1), natural);
        let cut = !natural;
        let xf = (0.005 * sr) as usize;
        let looping = Loop {
            s0,
            loop_end: slice.max(1),
            loop_len: ((0.05 * sr) as usize).min(slice / 2).max(1),
            xf: xf.min(slice / 4),
        };
        let looping = if fill {
            looping.lined_up(input, (0.005 * sr) as usize, s1 - s0)
        } else {
            looping
        };
        lay(&mut out, d0, len, fade, !joined, cut, slice, p.decay, |j| {
            if fill {
                looping.frame(input, j)
            } else {
                flex::frame_at(input, s0 + j)
            }
        });
    }
    out
}

fn looped(input: &[f32], sr: f64, map: &[WarpPoint], out_frames: usize, p: FlexParams) -> Vec<f32> {
    let mut out = vec![0.0f32; out_frames * 2];
    let fade = (0.003 * sr) as usize;
    let src_frames = input.len() / 2;
    let mut joins = Joins::default();
    for (s0, s1, d0, d1) in pieces(map, sr, src_frames, out_frames) {
        let piece = s1 - s0;
        let room = d1 - d0;
        let joined = joins.next((s0, s1, d0, d1), room == piece);
        let offset = ((f64::from(p.loop_offset) * sr) as usize).min(piece / 4);
        let loop_end = piece - offset;
        let loop_len = ((f64::from(p.loop_length) * sr) as usize)
            .min(loop_end / 2)
            .max(1);
        let looping = Loop {
            s0,
            loop_end: loop_end.max(1),
            loop_len,
            xf: ((0.01 * sr) as usize).min(loop_len / 3),
        };
        let stretch = room > piece;
        let looping = if stretch {
            looping.lined_up(input, (0.006 * sr) as usize, loop_end)
        } else {
            looping
        };
        lay(
            &mut out,
            d0,
            room,
            fade,
            !joined,
            room != piece,
            if stretch { piece } else { room },
            p.decay,
            |j| {
                if stretch {
                    looping.frame(input, j)
                } else {
                    flex::frame_at(input, s0 + j)
                }
            },
        );
    }
    out
}

fn granular(
    input: &[f32],
    sr: f64,
    map: &[WarpPoint],
    out_frames: usize,
    p: FlexParams,
) -> Vec<f32> {
    let grain = ((f64::from(p.grain) * sr) as usize).max(16);
    // At least a millisecond of fade, or every grain edge clicks.
    let fade = ((grain as f64 * f64::from(p.grain_crossfade) * 0.5) as usize)
        .max((0.001 * sr) as usize)
        .min(grain / 2);
    let hop = grain - fade;
    let mut out = vec![0.0f32; out_frames * 2];
    let mut o = 0usize;
    while o < out_frames {
        let from = (flex::backward(map, o as f64 / sr) * sr) as usize;
        for j in 0..grain.min(out_frames - o) {
            let mut g = 1.0f32;
            if o > 0 && j < fade {
                g = j as f32 / fade.max(1) as f32;
            }
            if j >= hop {
                g = g.min((grain - j) as f32 / fade.max(1) as f32);
            }
            add(&mut out, o + j, flex::frame_at(input, from + j), g);
        }
        o += hop.max(1);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const SR: u32 = 44_100;

    fn sine(hz: f64, seconds: f64) -> Vec<f32> {
        let n = (seconds * f64::from(SR)) as usize;
        (0..n)
            .flat_map(|i| {
                let s = (std::f64::consts::TAU * hz * i as f64 / f64::from(SR)).sin() as f32 * 0.5;
                [s, s]
            })
            .collect()
    }

    /// Bursts of a sine of 500 Hz at `times`, 100 ms long, decaying.
    fn hits(times: &[f64], seconds: f64) -> Vec<f32> {
        let n = (seconds * f64::from(SR)) as usize;
        let mut v = vec![0.0f32; n * 2];
        for t in times {
            let a = (t * f64::from(SR)) as usize;
            for k in 0..4410 {
                if a + k < n {
                    let s = (std::f64::consts::TAU * 500.0 * k as f64 / f64::from(SR)).sin() as f32
                        * 0.8
                        * (1.0 - k as f32 / 4410.0);
                    v[2 * (a + k)] = s;
                    v[2 * (a + k) + 1] = s;
                }
            }
        }
        v
    }

    fn rms(x: &[f32], from: f64, to: f64) -> f64 {
        let (a, b) = (
            (from * f64::from(SR)) as usize,
            (to * f64::from(SR)) as usize,
        );
        let n = (b - a) as f64;
        ((a..b)
            .map(|i| f64::from(x[2 * i]) * f64::from(x[2 * i]))
            .sum::<f64>()
            / n)
            .sqrt()
    }

    fn pt(src: f64, dst: f64) -> WarpPoint {
        WarpPoint { src, dst }
    }

    #[test]
    fn slicing_moves_each_transient_without_stretching_it() {
        let input = hits(&[0.5, 1.0, 1.5], 2.0);
        let params = FlexParams {
            fill_gaps: false,
            ..FlexParams::default()
        };
        // One marker on the second hit pulls it 0.2 s later; the third stays where it is.
        let out = warp_with(
            &input,
            SR,
            &[pt(0.5, 0.5), pt(1.0, 1.2), pt(1.5, 1.5)],
            &[0.5, 1.0, 1.5],
            FlexMode::Slicing,
            params,
        );
        // Nothing where the second hit was; the hit is whole at its new place.
        assert!(rms(&out, 1.01, 1.09) < 1e-3, "{}", rms(&out, 1.01, 1.09));
        assert!(rms(&out, 1.205, 1.25) > 0.2);
        assert!(rms(&out, 1.505, 1.55) > 0.2);
        assert!(rms(&out, 0.505, 0.55) > 0.2);
    }

    #[test]
    fn slicing_fills_gaps_and_shortens_slices() {
        let input = sine(440.0, 1.0);
        let markers = [pt(0.5, 1.0)];
        let gap = |p: FlexParams| {
            let out = warp_with(&input, SR, &markers, &[0.5], FlexMode::Slicing, p);
            (rms(&out, 0.7, 0.9), out)
        };
        let base = FlexParams::default();
        let (filled, _) = gap(base);
        assert!(
            filled > 0.3,
            "the gap repeats the end of the slice: {filled}"
        );
        let (empty, _) = gap(FlexParams {
            fill_gaps: false,
            ..base
        });
        assert!(empty < 1e-4, "{empty}");
        let (faded, out) = gap(FlexParams { decay: 1.0, ..base });
        assert!(faded < filled * 0.6, "{faded} vs {filled}");
        assert!(rms(&out, 0.97, 0.99) < 0.05);
        // Half the slice length: each slice stops half way.
        let (_, out) = gap(FlexParams {
            slice_length: 0.5,
            ..base
        });
        assert!(rms(&out, 0.3, 0.45) < 1e-4);
        assert!(rms(&out, 0.1, 0.2) > 0.3);
        assert!(FlexParams {
            slice_length: 0.5,
            ..base
        }
        .changes_sound(FlexMode::Slicing));
        assert!(!base.changes_sound(FlexMode::Slicing));
    }

    #[test]
    fn rhythmic_keeps_the_pitch_by_looping_and_leaves_attacks_alone() {
        let input = sine(440.0, 1.0);
        let out = warp_with(
            &input,
            SR,
            &[pt(0.999, 2.0)],
            &[],
            FlexMode::Rhythmic,
            FlexParams::default(),
        );
        assert!((out.len() as f64 / 2.0 / f64::from(SR) - 2.0).abs() < 0.01);
        // The looped half is at the same pitch and level, with no jumps.
        let mono: Vec<f32> = out.chunks(2).map(|c| c[0]).collect();
        let track = flex::pitch_track(&mono[SR as usize + 4410..], SR);
        let found: Vec<f32> = track.iter().flatten().copied().collect();
        assert!(!found.is_empty() && found.iter().all(|hz| (hz - 440.0).abs() < 8.0));
        assert!(rms(&out, 1.2, 1.9) > 0.3);
        let step = mono
            .windows(2)
            .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(step < 0.06, "no click where the loop wraps: {step}");
        // The part before the loop is the recording itself.
        assert!(out[..SR as usize]
            .iter()
            .zip(&input[..SR as usize])
            .all(|(a, b)| (a - b).abs() < 1e-6));
    }

    #[test]
    fn rhythmic_decay_fades_the_loop_and_a_shorter_piece_is_cut() {
        let input = sine(440.0, 1.0);
        let params = FlexParams {
            decay: 1.0,
            ..FlexParams::default()
        };
        let out = warp_with(
            &input,
            SR,
            &[pt(0.999, 2.0)],
            &[],
            FlexMode::Rhythmic,
            params,
        );
        assert!(rms(&out, 1.9, 1.98) < rms(&out, 0.9, 0.98) * 0.3);
        let short = warp_with(
            &input,
            SR,
            &[pt(0.999, 0.5)],
            &[],
            FlexMode::Rhythmic,
            FlexParams::default(),
        );
        assert!(short[..SR as usize / 4]
            .iter()
            .zip(&input[..SR as usize / 4])
            .all(|(a, b)| (a - b).abs() < 1e-6));
    }

    #[test]
    fn tempophone_grains_keep_the_pitch_and_follow_the_grain_size() {
        let input = sine(440.0, 1.0);
        let run = |grain: f32| {
            warp_with(
                &input,
                SR,
                &[pt(0.999, 2.0)],
                &[],
                FlexMode::Tempophone,
                FlexParams {
                    grain,
                    ..FlexParams::default()
                },
            )
        };
        let (small, big) = (run(0.02), run(0.12));
        assert_eq!(small.len(), big.len());
        assert_ne!(small, big, "the grain size is heard");
        let mono: Vec<f32> = big.chunks(2).map(|c| c[0]).collect();
        let found: Vec<f32> = flex::pitch_track(&mono, SR)
            .iter()
            .flatten()
            .copied()
            .collect();
        let mut sorted = found.clone();
        sorted.sort_by(f32::total_cmp);
        assert!((sorted[sorted.len() / 2] - 440.0).abs() < 10.0);
    }

    #[test]
    fn monophonic_percussive_puts_every_transient_exactly_on_the_map() {
        let input = hits(&[0.5, 1.0, 1.5], 2.0);
        let start = |percussive: bool| {
            let out = warp_with(
                &input,
                SR,
                &[pt(1.9, 2.85)],
                &[0.5, 1.0, 1.5],
                FlexMode::Monophonic,
                FlexParams {
                    percussive,
                    ..FlexParams::default()
                },
            );
            // Where the third hit starts, at 1.5 times its old place.
            (2 * SR as usize..3 * SR as usize)
                .find(|i| out[2 * i].abs() > 0.3)
                .map(|i| i as f64 / f64::from(SR))
                .unwrap()
        };
        assert!((start(true) - 2.25).abs() < 0.005, "{}", start(true));
    }

    #[test]
    fn nothing_moved_is_the_recording_itself() {
        let input = sine(330.0, 1.0);
        for mode in [FlexMode::Slicing, FlexMode::Rhythmic] {
            let out = warp_with(
                &input,
                SR,
                &[],
                &[0.25, 0.5, 0.75],
                mode,
                FlexParams::default(),
            );
            assert_eq!(out.len(), input.len(), "{mode:?}");
            assert!(
                out.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-6),
                "{mode:?}: no dip at the transients"
            );
        }
    }

    #[test]
    fn markers_win_over_transients_and_wild_values_are_tamed() {
        let map = map_with_transients(&[pt(1.0, 1.5)], &[0.999, 1.001, 0.5, f64::NAN, 9.0], 2.0);
        assert_eq!(
            map.iter().map(|p| p.src).collect::<Vec<_>>(),
            [0.0, 0.5, 1.0]
        );
        assert_eq!(map[1].dst, 0.75);
        let wild = FlexParams {
            decay: f32::NAN,
            slice_length: -1.0,
            loop_length: 1e9,
            loop_offset: -5.0,
            grain: f32::INFINITY,
            grain_crossfade: 7.0,
            ..FlexParams::default()
        };
        let input = sine(100.0, 0.2);
        for mode in FlexMode::ALL {
            let _ = warp_with(&input, SR, &[pt(0.1, 0.4)], &[0.05], mode, wild);
            let _ = warp_with(&[], SR, &[], &[1.0], mode, wild);
            let _ = warp_with(&input, 0, &[pt(0.1, 1e12)], &[0.001], mode, wild);
        }
    }
}
