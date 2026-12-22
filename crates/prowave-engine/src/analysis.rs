//! Audio analysis for Smart Tempo and Flex Time: where the notes and hits start in a recording
//! (onsets) and the tempo they imply. Plain DSP on a mono mix, run off the audio thread.
//!
//! The method: the energy of the sound's first difference (which leaves out the low hum and
//! keeps the attacks) in blocks of 2.5 ms, as a logarithm; the rises of it are the onset
//! strength. Onsets are its peaks over a moving threshold. The tempo is the lag at which the
//! onset strength repeats (its autocorrelation, with the lags of two and four beats helping),
//! between 60 and 200 beats per minute, nudged towards the usual speeds and refined to a
//! fraction of a beat per minute.

/// Blocks of the onset strength per second.
const RATE: f64 = 400.0;
/// Blocks of [`Analysis::strength`] per second.
pub const STRENGTH_RATE: f64 = RATE;
/// The slowest and fastest tempo looked for.
pub const MIN_BPM: f64 = 60.0;
pub const MAX_BPM: f64 = 200.0;
/// Blocks the energy is taken over (20 ms): longer than a period of a low voice, so that the
/// swing of a held note's energy within one period is not heard as hits.
const WINDOW: usize = 8;
/// The smallest rise of the log energy that is an onset.
const MIN_RISE: f32 = 0.3;
/// No onset closer than this to the one before it, in seconds.
const MIN_GAP: f64 = 0.05;
/// Analysis stops here: ten minutes of a recording say what its tempo is.
pub const MAX_SECONDS: f64 = 600.0;
/// The shortest recording a tempo is guessed for, in seconds (about four beats at 120).
const MIN_SECONDS: f64 = 2.0;

/// A tempo guessed from audio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TempoEstimate {
    pub bpm: f64,
    /// 0 to 1: how much of the onset strength repeats at this tempo.
    pub confidence: f64,
}

/// What the analysis found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// Where hits and notes start, in seconds from the start of the file.
    pub onsets: Vec<f64>,
    pub tempo: Option<TempoEstimate>,
    /// The beats, in seconds from the start of the file: followed through tempo changes, so
    /// their spacing gives the tempo at each point (see [`tempo_curve`]).
    pub beats: Vec<f64>,
    /// The onset strength, [`STRENGTH_RATE`] values a second from the start of the file. Several
    /// files' strengths, added at their places in the song, give the tempo of all of them
    /// together ([`Analysis::from_strength`]).
    pub strength: Vec<f32>,
}

impl Analysis {
    /// The analysis of an onset strength (made by adding up the strengths of several files).
    pub fn from_strength(strength: Vec<f32>) -> Self {
        let tempo = estimate_tempo(&strength);
        let beats = tempo.map_or_else(Vec::new, |t| track_beats(&strength, t.bpm));
        Self {
            onsets: pick_onsets(&strength),
            tempo,
            beats,
            strength,
        }
    }
}

/// The tempo at each beat, from the beats' spacing: (seconds, beats per minute). Each value is
/// the median of the four intervals around the beat, so one late hit does not make a tempo
/// change.
pub fn tempo_curve(beats: &[f64]) -> Vec<(f64, f64)> {
    let gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    (0..gaps.len())
        .filter_map(|i| {
            let lo = i.saturating_sub(2);
            let hi = (i + 2).min(gaps.len());
            let mut near: Vec<f64> = gaps[lo..hi].iter().copied().filter(|g| *g > 0.0).collect();
            near.sort_by(f64::total_cmp);
            let median = *near.get(near.len() / 2)?;
            Some((beats[i], 60.0 / median))
        })
        .collect()
}

/// The beats through an onset strength at about `bpm` (dynamic programming: each beat is the
/// best place given the beat before it, a beat apart, with a cost for straying from the
/// tempo, so the beats follow a tempo that drifts or changes).
fn track_beats(flux: &[f32], bpm: f64) -> Vec<f64> {
    let n = flux.len();
    if n == 0 || bpm.is_nan() || bpm <= 0.0 {
        return Vec::new();
    }
    let period = 60.0 * RATE / bpm;
    let mean = flux.iter().map(|f| f64::from(*f)).sum::<f64>() / n as f64;
    let sd = (flux
        .iter()
        .map(|f| (f64::from(*f) - mean).powi(2))
        .sum::<f64>()
        / n as f64)
        .sqrt();
    if sd <= 1e-9 {
        return Vec::new();
    }
    let o: Vec<f64> = flux.iter().map(|f| f64::from(*f) / sd).collect();
    let tightness = 20.0;
    let (lo_gap, hi_gap) = (
        (period * 0.6).round() as usize,
        (period * 1.6).round() as usize,
    );
    let mut score = vec![0.0f64; n];
    let mut back = vec![usize::MAX; n];
    for t in 0..n {
        let mut best = f64::NEG_INFINITY;
        let mut from = usize::MAX;
        if t >= lo_gap {
            let first = t.saturating_sub(hi_gap);
            for (prev, earlier) in score[first..=t - lo_gap].iter().enumerate() {
                let prev = first + prev;
                let stray = ((t - prev) as f64 / period).ln();
                let s = earlier - tightness * stray * stray;
                if s > best {
                    best = s;
                    from = prev;
                }
            }
        }
        if best > 0.0 {
            score[t] = o[t] + best;
            back[t] = from;
        } else {
            score[t] = o[t];
        }
    }
    // The last beat: the best score in the last beat's worth of the recording.
    let tail = n.saturating_sub(period.round() as usize);
    let Some(mut t) = (tail..n).max_by(|a, b| score[*a].total_cmp(&score[*b])) else {
        return Vec::new();
    };
    let mut out = vec![t];
    while back[t] != usize::MAX && out.len() < n {
        t = back[t];
        out.push(t);
    }
    out.reverse();
    out.into_iter().map(|i| i as f64 / RATE).collect()
}

/// Feeds mono samples in; [`Analyzer::finish`] gives the result.
pub struct Analyzer {
    /// Samples per block: not a whole number at most rates (110.25 at 44.1 kHz), so blocks
    /// end at the sample nearest each block's true end and times do not drift.
    block: f64,
    samples: u64,
    filled: usize,
    energy: f64,
    last: f32,
    /// Energy and samples of the last [`WINDOW`] blocks.
    window: [(f64, usize); WINDOW],
    envelope: Vec<f32>,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let rate = f64::from(sample_rate.max(1));
        Self {
            block: (rate / RATE).max(1.0),
            samples: 0,
            filled: 0,
            energy: 0.0,
            last: 0.0,
            window: [(0.0, 0); WINDOW],
            envelope: Vec::new(),
        }
    }

    /// Whether enough has been read ([`MAX_SECONDS`]).
    pub fn is_full(&self) -> bool {
        self.envelope.len() as f64 / RATE >= MAX_SECONDS
    }

    pub fn push(&mut self, sample: f32) {
        // Not-a-number and infinite samples count as silence, as in playback.
        let x = if sample.is_finite() { sample } else { 0.0 };
        let d = f64::from(x - self.last);
        self.last = x;
        self.energy += d * d;
        self.filled += 1;
        self.samples += 1;
        let edge = ((self.envelope.len() + 1) as f64 * self.block).round() as u64;
        if self.samples >= edge {
            self.window[self.envelope.len() % WINDOW] = (self.energy, self.filled);
            let (energy, count) = self
                .window
                .iter()
                .fold((0.0, 0), |(e, n), w| (e + w.0, n + w.1));
            let rms = (energy / count.max(1) as f64).sqrt();
            self.envelope.push((1.0 + 1000.0 * rms).ln() as f32);
            self.filled = 0;
            self.energy = 0.0;
        }
    }

    pub fn finish(self) -> Analysis {
        analyze_envelope(&self.envelope)
    }
}

/// The result for an onset-strength curve of [`RATE`] blocks per second.
fn analyze_envelope(envelope: &[f32]) -> Analysis {
    // The rise into each block; the recording starts from silence, so a file that begins on a
    // hit has that beat too.
    let flux: Vec<f32> = std::iter::once(envelope.first().copied().unwrap_or(0.0))
        .chain(envelope.windows(2).map(|w| (w[1] - w[0]).max(0.0)))
        .take(envelope.len())
        .collect();
    Analysis::from_strength(flux)
}

/// The transients of an onset strength ([`Analysis::strength`]) with a `sensitivity` from 0
/// (only the strongest hits) to 1 (every small one); 0.5 finds [`Analysis::onsets`].
pub fn transients(strength: &[f32], sensitivity: f32) -> Vec<f64> {
    let s = if sensitivity.is_finite() {
        sensitivity.clamp(0.0, 1.0)
    } else {
        0.5
    };
    pick(strength, 2f32.powf((0.5 - s) * 6.0))
}

/// Peaks of the onset strength over a threshold that follows its surroundings.
fn pick_onsets(flux: &[f32]) -> Vec<f64> {
    pick(flux, 1.0)
}

/// [`pick_onsets`] with the thresholds scaled by `strictness`.
fn pick(flux: &[f32], strictness: f32) -> Vec<f64> {
    let half = (0.15 * RATE) as usize;
    let gap = (MIN_GAP * RATE) as usize;
    let max = flux.iter().copied().fold(0.0f32, f32::max);
    if max <= 0.0 {
        return Vec::new();
    }
    // A running sum gives each block's surrounding mean in constant time.
    let mut sums = Vec::with_capacity(flux.len() + 1);
    sums.push(0.0f64);
    for f in flux {
        sums.push(sums[sums.len() - 1] + f64::from(*f));
    }
    let mut out: Vec<f64> = Vec::new();
    let mut last: Option<usize> = None;
    for i in 1..flux.len().saturating_sub(1) {
        let f = flux[i];
        if f < flux[i - 1] || f <= flux[i + 1] {
            continue;
        }
        let (lo, hi) = (i.saturating_sub(half), (i + half + 1).min(flux.len()));
        let mean = (sums[hi] - sums[lo]) / (hi - lo) as f64;
        // Above the surroundings, and above a floor so that hiss does not count.
        // (a rise of the log energy of 0.3 is about a third more sound.)
        let threshold = (mean * 1.6 + f64::from(max) * 0.08) * f64::from(strictness);
        if f64::from(f) < threshold || f < MIN_RISE * strictness {
            continue;
        }
        if last.is_some_and(|l| i - l < gap) {
            continue;
        }
        last = Some(i);
        // The rise happened during the block before the peak.
        out.push(i as f64 / RATE);
    }
    out
}

/// The length of the pieces a drifting tempo is read from, in seconds.
const PIECE_SECONDS: f64 = 6.0;

/// The tempo of the recording: of the whole of it when it repeats well. A tempo that drifts
/// hardly repeats over the whole recording but does over a few seconds, so then it is the
/// middle of the tempos of its pieces.
fn estimate_tempo(flux: &[f32]) -> Option<TempoEstimate> {
    let heard = |e: &TempoEstimate| e.confidence > 0.05;
    let whole = repeating_tempo(flux);
    if whole.is_some_and(|e| e.confidence >= 0.3) {
        return whole;
    }
    let piece = (PIECE_SECONDS * RATE) as usize;
    let count = (flux.len().saturating_sub(piece) / (piece / 2)) + 1;
    let mut pieces: Vec<TempoEstimate> = (0..count)
        .filter_map(|k| flux.get(k * piece / 2..k * piece / 2 + piece))
        .filter_map(repeating_tempo)
        .filter(|e| e.confidence >= 0.3)
        .collect();
    if pieces.len() < 2 || pieces.len() * 2 < count {
        return whole.filter(heard);
    }
    pieces.sort_by(|a, b| a.bpm.total_cmp(&b.bpm));
    Some(pieces[pieces.len() / 2])
}

/// The tempo at which the onset strength repeats.
fn repeating_tempo(flux: &[f32]) -> Option<TempoEstimate> {
    if (flux.len() as f64) < MIN_SECONDS * RATE {
        return None;
    }
    // Each hit is spread over 25 ms, so that hits a little early or late still repeat.
    let spread = 4;
    let smooth: Vec<f64> = (0..flux.len())
        .map(|i| {
            (i.saturating_sub(spread)..(i + spread + 1).min(flux.len()))
                .map(|j| f64::from(flux[j]) * (spread + 1 - i.abs_diff(j)) as f64)
                .sum::<f64>()
                / (spread + 1) as f64
        })
        .collect();
    let mean = smooth.iter().sum::<f64>() / smooth.len() as f64;
    let x: Vec<f64> = smooth.iter().map(|f| f - mean).collect();
    let zero: f64 = x.iter().map(|v| v * v).sum();
    if zero <= 1e-9 {
        return None;
    }
    let acf = |lag: usize| -> f64 {
        if lag >= x.len() {
            return 0.0;
        }
        // Normalised by the overlap, so a short recording does not favour short lags.
        let n = x.len() - lag;
        x[..n]
            .iter()
            .zip(&x[lag..])
            .map(|(a, b)| a * b)
            .sum::<f64>()
            / n as f64
            / (zero / x.len() as f64)
    };
    let lag_of = |bpm: f64| (60.0 * RATE / bpm).round() as usize;
    let (min_lag, max_lag) = (lag_of(MAX_BPM), lag_of(MIN_BPM));
    // Score of a beat length: it, and two and four of them, should all repeat.
    let score = |lag: usize| -> f64 {
        let bpm = 60.0 * RATE / lag as f64;
        // A mild liking for the usual speeds (a bump around 120 on a log scale).
        let pref = (-0.5 * ((bpm / 120.0).ln() / 0.9).powi(2)).exp();
        (acf(lag) + 0.5 * acf(2 * lag) + 0.25 * acf(4 * lag)) * (0.6 + 0.4 * pref)
    };
    let scores: Vec<f64> = (min_lag..=max_lag).map(score).collect();
    let (best, best_score) = scores
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    if best_score <= 0.0 {
        return None;
    }
    // Refine between blocks with a parabola through the peak and its neighbours.
    let mut lag = (min_lag + best) as f64;
    if best > 0 && best + 1 < scores.len() {
        let (a, b, c) = (scores[best - 1], scores[best], scores[best + 1]);
        let denom = a - 2.0 * b + c;
        if denom.abs() > 1e-12 {
            lag += (0.5 * (a - c) / denom).clamp(-0.5, 0.5);
        }
    }
    // A beat length also scores well for two beats at half of it (a 150 would be read as 75):
    // when the half repeats nearly as strongly, it is the beat.
    let mut at = min_lag + best;
    while at / 2 >= min_lag {
        let half = at / 2;
        // Summed over neighbouring lags: half of a beat length is rarely a whole block.
        let wide = |l: usize| acf(l.saturating_sub(1)) + acf(l) + acf(l + 1);
        let (local, strength) = (half.saturating_sub(2)..=half + 2)
            .map(|l| (l, wide(l)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((half, 0.0));
        if strength < 0.7 * wide(at) {
            break;
        }
        lag = local as f64;
        at = local;
    }
    let bpm = 60.0 * RATE / lag;
    let confidence = (acf(at).clamp(0.0, 1.0)).sqrt();
    bpm.is_finite().then_some(TempoEstimate { bpm, confidence })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const SR: u32 = 44_100;

    /// A click track: a short burst of noise at every beat of `bpm`, with a little hiss.
    fn clicks(bpm: f64, seconds: f64, offset: f64) -> Vec<f32> {
        let n = (seconds * f64::from(SR)) as usize;
        let mut s = vec![0.0f32; n];
        let mut seed = 0x1234_5678u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        for v in s.iter_mut() {
            *v = noise() * 0.002;
        }
        let beat = 60.0 / bpm;
        let mut t = offset;
        while t < seconds {
            let at = (t * f64::from(SR)) as usize;
            for k in 0..(0.012 * f64::from(SR)) as usize {
                if at + k < n {
                    let decay = (-(k as f32) / 250.0).exp();
                    s[at + k] += noise() * 0.6 * decay;
                }
            }
            t += beat;
        }
        s
    }

    fn analyze(samples: &[f32], sr: u32) -> Analysis {
        let mut a = Analyzer::new(sr);
        for s in samples {
            a.push(*s);
        }
        a.finish()
    }

    #[test]
    fn the_tempo_of_a_click_track_is_found() {
        for bpm in [64.0, 75.0, 90.0, 100.0, 120.0, 128.0, 140.0, 150.0, 174.0] {
            let found = analyze(&clicks(bpm, 20.0, 0.3), SR);
            let t = found.tempo.unwrap_or_else(|| panic!("no tempo for {bpm}"));
            assert!((t.bpm - bpm).abs() < 1.0, "{bpm}: found {}", t.bpm);
            assert!(t.confidence > 0.3, "{bpm}: {}", t.confidence);
        }
    }

    #[test]
    fn beats_follow_a_tempo_change_inside_the_recording() {
        // 10 s at 100 BPM, then 10 s at 130.
        let mut s = clicks(100.0, 10.0, 0.2);
        let last = 0.2 + (((10.0 - 0.2) / 0.6) as usize) as f64 * 0.6;
        let start2 = last + 60.0 / 130.0 - 10.0;
        s.extend(clicks(130.0, 10.0, start2));
        let found = analyze(&s, SR);
        assert!(found.beats.len() > 30, "{}", found.beats.len());
        let curve = tempo_curve(&found.beats);
        let at = |sec: f64| {
            curve
                .iter()
                .min_by(|a, b| (a.0 - sec).abs().total_cmp(&(b.0 - sec).abs()))
                .map(|c| c.1)
                .unwrap()
        };
        assert!((at(5.0) - 100.0).abs() < 2.0, "{}", at(5.0));
        assert!((at(15.0) - 130.0).abs() < 2.0, "{}", at(15.0));
        // Each beat is on a click.
        for b in &found.beats[2..found.beats.len() - 2] {
            let first = if *b < 10.0 { 0.2 } else { 10.0 + start2 };
            let beat = if *b < 10.0 { 0.6 } else { 60.0 / 130.0 };
            let k = ((b - first) / beat).round();
            assert!((b - (first + k * beat)).abs() < 0.03, "beat {b}");
        }
    }

    #[test]
    fn strengths_of_several_files_add_up() {
        // Two half-speed parts that interleave make the full tempo together.
        let a = analyze(&clicks(60.0, 12.0, 0.2), SR);
        let b = analyze(&clicks(60.0, 12.0, 0.7), SR);
        let n = a.strength.len().max(b.strength.len());
        let sum: Vec<f32> = (0..n)
            .map(|i| a.strength.get(i).unwrap_or(&0.0) + b.strength.get(i).unwrap_or(&0.0))
            .collect();
        let both = Analysis::from_strength(sum);
        let t = both.tempo.unwrap();
        assert!((t.bpm - 120.0).abs() < 1.0, "{}", t.bpm);
        assert!(Analysis::from_strength(Vec::new()).tempo.is_none());
    }

    #[test]
    fn onsets_are_where_the_clicks_are() {
        let found = analyze(&clicks(120.0, 10.0, 0.25), SR);
        // 10 s at two beats a second, the first at 0.25 s.
        assert!(
            (19..=21).contains(&found.onsets.len()),
            "{}",
            found.onsets.len()
        );
        for (i, t) in found.onsets.iter().enumerate() {
            let expected = 0.25 + i as f64 * 0.5;
            assert!((t - expected).abs() < 0.03, "{i}: {t} vs {expected}");
        }
    }

    #[test]
    fn a_recording_that_starts_on_a_hit_has_a_beat_there() {
        let sr = 44_100u32;
        let mut a = Analyzer::new(sr);
        for i in 0..sr * 4 {
            let since = f64::from(i % (sr / 2)) / f64::from(sr);
            let hit = (std::f64::consts::TAU * 200.0 * since).sin() * (-since * 40.0).exp();
            a.push(hit as f32);
        }
        let beats = a.finish().beats;
        assert!(beats[0] < 0.02, "{beats:?}");
    }

    #[test]
    fn a_tempo_that_speeds_up_is_followed() {
        let sr = 44_100u32;
        // Hits speeding up from 90 to 120 BPM.
        let mut at = vec![0.0f64];
        for k in 0..23 {
            at.push(at[k] + 60.0 / (90.0 + 30.0 * k as f64 / 23.0));
        }
        let mut a = Analyzer::new(sr);
        for i in 0..(f64::from(sr) * (at[23] + 1.0)) as u64 {
            let t = i as f64 / f64::from(sr);
            let since = at.iter().rev().map(|x| t - x).find(|d| *d >= 0.0);
            let since = since.unwrap_or(1.0);
            a.push(((std::f64::consts::TAU * 200.0 * since).sin() * (-since * 40.0).exp()) as f32);
        }
        let found = a.finish();
        let tempo = found.tempo.unwrap();
        assert!(tempo.confidence > 0.3, "{tempo:?}");
        for hit in &at {
            let off = found.beats.iter().map(|b| (b - hit).abs());
            assert!(
                off.fold(f64::MAX, f64::min) < 0.03,
                "{hit}: {:?}",
                found.beats
            );
        }
    }

    #[test]
    fn a_held_note_with_vibrato_is_one_onset() {
        let sr = 44_100u32;
        let mut a = Analyzer::new(sr);
        let mut phase = 0.0f64;
        for i in 0..sr * 2 {
            let t = f64::from(i) / f64::from(sr);
            let midi = 60.0 + 0.3 * (std::f64::consts::TAU * 5.5 * t).sin();
            let hz = 440.0 * 2f64.powf((midi - 69.0) / 12.0);
            phase += std::f64::consts::TAU * hz / f64::from(sr);
            let env = ((t - 0.5) / 0.008).clamp(0.0, 1.0);
            a.push(((phase.sin() + 0.5 * (2.0 * phase).sin()) * 0.3 * env) as f32);
        }
        let found = a.finish().onsets;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0] - 0.5).abs() < 0.008, "{found:?}");
    }

    #[test]
    fn a_higher_sensitivity_finds_more_transients() {
        // Loud clicks on the beats, soft ones between.
        let loud = clicks(120.0, 10.0, 0.25);
        let soft = clicks(120.0, 10.0, 0.5);
        let mix: Vec<f32> = loud.iter().zip(&soft).map(|(a, b)| a + b * 0.008).collect();
        let found = analyze(&mix, SR);
        let few = transients(&found.strength, 0.1).len();
        let usual = transients(&found.strength, 0.5);
        let many = transients(&found.strength, 0.9).len();
        assert_eq!(usual, found.onsets);
        assert!(
            few <= usual.len() && usual.len() < many,
            "{few} {} {many}",
            usual.len()
        );
        assert!((19..=21).contains(&few), "the loud ones stay: {few}");
        assert!(many >= 36, "the soft ones appear: {many}");
        assert!(transients(&[], f32::NAN).is_empty());
    }

    #[test]
    fn other_sample_rates_give_the_same_answer() {
        for sr in [22_050u32, 48_000, 96_000] {
            let n = (12.0 * f64::from(sr)) as usize;
            let mut s = vec![0.0f32; n];
            let mut seed = 99u32;
            let beat = 60.0 / 110.0;
            let mut t = 0.1;
            while t < 12.0 {
                let at = (t * f64::from(sr)) as usize;
                for k in 0..(0.012 * f64::from(sr)) as usize {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    if at + k < n {
                        s[at + k] = ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 1.2;
                    }
                }
                t += beat;
            }
            let t = analyze(&s, sr).tempo.expect("a tempo");
            assert!((t.bpm - 110.0).abs() < 1.0, "{sr}: {}", t.bpm);
        }
    }

    #[test]
    fn silence_noise_and_short_clips_have_no_tempo() {
        let quiet = analyze(&vec![0.0; 44_100 * 10], SR);
        assert!(quiet.onsets.is_empty() && quiet.tempo.is_none() && quiet.beats.is_empty());
        assert!(analyze(&[], SR).tempo.is_none());
        assert!(
            analyze(&clicks(120.0, 1.0, 0.1), SR).tempo.is_none(),
            "too short"
        );
        // Steady noise has no beat: no onsets worth the name, and at most a weak tempo.
        let mut seed = 7u32;
        let noise: Vec<f32> = (0..44_100 * 10)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.5
            })
            .collect();
        let found = analyze(&noise, SR);
        assert!(found.onsets.len() < 20, "{}", found.onsets.len());
        assert!(found.tempo.is_none_or(|t| t.confidence < 0.5));
    }

    #[test]
    fn odd_samples_and_extreme_rates_do_not_break_it() {
        let mut s = clicks(120.0, 5.0, 0.2);
        s[1000] = f32::NAN;
        s[2000] = f32::INFINITY;
        s[3000] = f32::NEG_INFINITY;
        assert!(analyze(&s, SR).tempo.is_some());
        // A silly sample rate is clamped rather than dividing by zero.
        for sr in [0u32, 1, 8, 384_000] {
            let _ = analyze(&clicks(120.0, 0.5, 0.0)[..2000], sr);
        }
        let mut full = Analyzer::new(8000);
        assert!(!full.is_full());
        for _ in 0..(8000.0 * MAX_SECONDS) as usize + 8000 {
            full.push(0.0);
        }
        assert!(full.is_full());
    }

    #[test]
    fn the_work_is_bounded() {
        // Ten minutes of audio analyse in a few seconds even in a debug build.
        let began = std::time::Instant::now();
        let mut a = Analyzer::new(SR);
        let beat = (SR as f32 * 0.5) as usize;
        for i in 0..(f64::from(SR) * MAX_SECONDS) as usize {
            let level = if i % beat < 400 { 0.5 } else { 0.0 };
            a.push(if i % 2 == 0 { level } else { -level });
        }
        let found = a.finish();
        assert!(found.tempo.is_some());
        assert!(began.elapsed().as_secs() < 40, "{:?}", began.elapsed());
    }
}
