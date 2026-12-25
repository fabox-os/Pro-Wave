//! The curves the effect windows draw: what an EQ, a compressor or a filter does to the sound,
//! the Channel EQ's analyzer and the decay of ChromaVerb. Both interfaces draw these numbers.

use crate::fxp_common::Values;
use prowave_engine::{FxKind, ParamInfo, MAX_FX_PARAMS};
use prowave_fx::channel_eq::{index, BandKind, BANDS, FREQ, GAIN, KINDS};
use prowave_fx::compressor::{auto_gain_db, idx, knee_db, reduction_for};
use prowave_fx::dsp::Fft;

/// An effect's settings, as the drawing of its curve takes them.
pub type Params = [f32; MAX_FX_PARAMS];

/// Sample rate the curve of the EQs is drawn for.
pub const CURVE_RATE: f32 = 48_000.0;

/// The frequency a fraction `t` of the way from 20 Hz to 20 kHz, in equal steps of pitch.
pub fn hz_at(t: f32) -> f32 {
    20.0 * 1000f32.powf(t)
}

/// Where `hz` is from 20 Hz (0) to 20 kHz (1).
pub fn hz_fraction(hz: f32) -> f32 {
    (hz / 20.0).log10() / 3.0
}

/// The nodes on the curve of a three-band EQ: each band's place in Hz and its gain in dB.
pub fn eq_nodes(params: &Params) -> [(f32, f32); 3] {
    [
        (70.0, params[0]),
        (1_000.0, params[6]),
        (11_000.0, params[12]),
    ]
}

/// The lowest input level a dynamics curve is drawn from, in dB under full scale: a gate's
/// threshold can sit at -80 dB, so it gets the wider scale.
pub fn transfer_span(kind: FxKind) -> f32 {
    if kind == FxKind::Gate {
        80.0
    } else {
        60.0
    }
}

/// The level that comes out of a compressor, gate or limiter for `x` dB going in.
pub fn transfer_out(kind: FxKind, params: &Params, x: f32) -> f32 {
    match kind {
        FxKind::Compressor => {
            let threshold = params[0];
            let ratio = params[1].max(1.0);
            let y = if x <= threshold {
                x
            } else {
                threshold + (x - threshold) / ratio
            };
            y + params[4]
        }
        FxKind::FetComp => prowave_engine::hornet::static_out_db(x, params),
        FxKind::Gate => {
            if x >= params[0] {
                x
            } else {
                x + params[1]
            }
        }
        _ => (x + params[0]).min(params[1]),
    }
}

/// The threshold of a compressor or gate, in dB; `None` for a limiter, which has a ceiling.
pub fn transfer_threshold(kind: FxKind, params: &Params) -> Option<f32> {
    match kind {
        // Hornet's threshold is fixed; Input moves the sound towards it.
        FxKind::FetComp => {
            Some(prowave_engine::hornet::THRESHOLD_DB - params[prowave_engine::hornet::idx::INPUT])
        }
        FxKind::Compressor | FxKind::Gate => Some(params[0]),
        _ => None,
    }
}

/// A band of the Multi-Band Compressor: where it starts and ends in Hz, and how it is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub from: f32,
    pub to: f32,
    pub name: &'static str,
    pub threshold: f32,
    pub ratio: f32,
}

/// The three bands of the Multi-Band Compressor, low first.
pub fn multicomp_bands(params: &Params) -> [Band; 3] {
    let low_mid = params[3].clamp(20.0, 20_000.0);
    let mid_high = params[7].clamp(low_mid, 20_000.0);
    let band = |from, to, name, at: usize| Band {
        from,
        to,
        name,
        threshold: params[at],
        ratio: params[at + 1],
    };
    [
        band(20.0, low_mid, "LOW", 0),
        band(low_mid, mid_high, "MID", 4),
        band(mid_high, 20_000.0, "HIGH", 8),
    ]
}

/// The gain of the phaser at `hz`, in dB, with its notches where the sweep has them at `beat`.
pub fn phaser_db(params: &Params, beat: f64, hz: f32) -> f32 {
    let rate = params[0].max(0.01);
    let depth = params[1].clamp(0.0, 1.0);
    let phase = ((beat * f64::from(rate)) as f32).fract() * std::f32::consts::TAU;
    let mut gain = 0.0f32;
    for notch in 0..4 {
        let center = 180.0 * 2.4f32.powi(notch) * (1.0 + 0.35 * depth * phase.sin());
        let d = (hz / center.max(1.0)).ln().abs();
        gain -= 14.0 * depth * (-(d * d) / 0.08).exp();
    }
    gain
}

/// The overdrive's waveshaper: what comes out, from -1 to 1, for `x` going in.
pub fn drive_out(params: &Params, x: f32) -> f32 {
    let drive = 10f32.powf(params[0].clamp(0.0, 40.0) / 20.0);
    (x * drive).tanh() / drive.tanh().max(1e-3)
}

/// The filter's names of its modes.
pub const FILTER_MODES: [&str; 3] = ["Low Pass", "High Pass", "Band Pass"];

/// The filter's cutoff in Hz, resonance and mode (a place in [`FILTER_MODES`]).
pub fn filter_settings(params: &Params) -> (f32, f32, usize) {
    (
        params[0].clamp(20.0, 20_000.0),
        params[1].clamp(0.5, 10.0),
        params[2].round().clamp(0.0, 2.0) as usize,
    )
}

/// The filter's gain at `hz`, in dB.
pub fn filter_db(params: &Params, hz: f32) -> f32 {
    let (cutoff, resonance, mode) = filter_settings(params);
    let x = hz / cutoff;
    let (db, peak) = match mode {
        0 => (-10.0 * (1.0 + x.powi(4)).log10(), 12.0),
        1 => (-10.0 * (1.0 + (1.0 / x).powi(4)).log10(), 12.0),
        _ => (-10.0 * (1.0 + ((x - 1.0 / x) * 2.0).powi(2)).log10(), 9.0),
    };
    db + peak * (resonance - 0.5) / 9.5 * (-((hz / cutoff).ln() * 4.0).powi(2)).exp()
}

/// The Compressor's curve: what comes out for `x` dB going in, with its knee and make-up.
pub fn compressor_out(params: &Params, x: f32) -> f32 {
    let (threshold, ratio) = (params[idx::THRESHOLD], params[idx::RATIO].max(1.0));
    let makeup = params[idx::MAKE_UP] + auto_gain_db(params);
    x - reduction_for(x, threshold, ratio, knee_db(params)) + makeup
}

/// What the Channel EQ's analyzer shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Analyzer {
    #[default]
    Off,
    /// The sound coming into the EQ.
    Pre,
    /// The sound leaving it.
    Post,
}

impl Analyzer {
    pub const ALL: [Analyzer; 3] = [Analyzer::Off, Analyzer::Pre, Analyzer::Post];

    pub fn label(self) -> &'static str {
        match self {
            Analyzer::Off => crate::i18n::tr("Off"),
            Analyzer::Pre => "Pre",
            Analyzer::Post => "Post",
        }
    }

    /// The samples of `tap` it shows, `None` when it is off.
    pub fn source(self, tap: &crate::fx_tap::Tap) -> Option<&std::collections::VecDeque<f32>> {
        match self {
            Analyzer::Off => None,
            Analyzer::Pre => Some(tap.input()),
            Analyzer::Post => Some(tap.other()),
        }
    }
}

/// The level at the bottom of the analyzer, in dB under full scale.
pub const ANALYZER_FLOOR_DB: f32 = -90.0;

/// The level in dB of the sound at each of `n` points from 20 Hz to 20 kHz (equal steps of
/// pitch), from the last samples.
pub fn spectrum(samples: &[f32], rate: f32, n: usize) -> Vec<f32> {
    const SIZE: usize = 4_096;
    if samples.len() < SIZE || rate <= 0.0 {
        return vec![ANALYZER_FLOOR_DB; n];
    }
    let fft = Fft::new(SIZE);
    let mut re: Vec<f32> = samples[samples.len() - SIZE..]
        .iter()
        .enumerate()
        .map(|(i, x)| x * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos()))
        .collect();
    let mut im = vec![0.0; SIZE];
    fft.process(&mut re, &mut im, false);
    let bin_of = |hz: f32| (hz * SIZE as f32 / rate) as usize;
    let step = 1000f32.powf(1.0 / (n.max(2) - 1) as f32);
    (0..n)
        .map(|k| {
            let hz = 20.0 * step.powi(k as i32);
            let lo = bin_of(hz / step.sqrt()).clamp(1, SIZE / 2 - 1);
            let hi = bin_of(hz * step.sqrt()).clamp(lo, SIZE / 2 - 1);
            let peak = (lo..=hi)
                .map(|b| re[b] * re[b] + im[b] * im[b])
                .fold(0.0, f32::max);
            // A full-scale sine reads 0 dB through a Hann window.
            let amplitude = peak.sqrt() * 4.0 / SIZE as f32;
            (20.0 * amplitude.max(1e-6).log10()).max(ANALYZER_FLOOR_DB)
        })
        .collect()
}

/// The gain at the top and bottom of the Channel EQ's graph, in dB.
pub const CHANNEL_EQ_DB: f32 = 24.0;

/// The names of the Channel EQ's bands.
pub const BAND_NAMES: [&str; BANDS] = [
    "Low Cut",
    "Low Shelf",
    "Peak 1",
    "Peak 2",
    "Peak 3",
    "Peak 4",
    "High Shelf",
    "High Cut",
];

/// Whether a band has a gain (the pass filters have none).
pub fn band_has_gain(band: usize) -> bool {
    !matches!(KINDS[band], BandKind::HighPass | BandKind::LowPass)
}

/// Where a band's node sits: its frequency, and its gain (the pass filters sit on the zero).
pub fn band_node(values: &Values, band: usize) -> (f32, f32) {
    let hz = values.value(index(band, FREQ));
    let db = if band_has_gain(band) {
        values.value(index(band, GAIN))
    } else {
        0.0
    };
    (hz, db)
}

/// The wording of a value of the Channel EQ.
pub fn channel_eq_text(kind: FxKind, info: &ParamInfo, v: f32) -> String {
    if info.unit == "Hz" {
        return if v >= 1_000.0 {
            format!("{:.2} kHz", v / 1_000.0)
        } else {
            format!("{v:.0} Hz")
        };
    }
    if info.unit == "dB" {
        return format!("{v:+.1} dB");
    }
    crate::fxp_common::value_text(kind, info, v).unwrap_or_else(|| format!("{v:.2}"))
}

/// The decay time of ChromaVerb at `hz`, in seconds: its three bands, blended over an octave at
/// each corner.
pub fn decay_at(values: &Values, hz: f32) -> f32 {
    // Parameter positions of ChromaVerb.
    const DECAY: usize = 3;
    const LOW_DECAY: usize = 9;
    const LOW_FREQ: usize = 10;
    const MID_DECAY: usize = 11;
    const HIGH_DECAY: usize = 12;
    const HIGH_FREQ: usize = 13;
    let blend = |corner: f32| ((hz / corner).log2() + 0.5).clamp(0.0, 1.0);
    let (low, mid, high) = (
        values.value(LOW_DECAY),
        values.value(MID_DECAY),
        values.value(HIGH_DECAY),
    );
    let low_to_mid = low + (mid - low) * blend(values.value(LOW_FREQ));
    let ratio = low_to_mid + (high - low_to_mid) * blend(values.value(HIGH_FREQ));
    values.value(DECAY) * ratio
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_analyzer_finds_a_tone() {
        let samples: Vec<f32> = (0..8_192)
            .map(|i| (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin())
            .collect();
        let levels = spectrum(&samples, 48_000.0, 240);
        let loudest = (0..240)
            .max_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            .unwrap();
        let hz = 20.0 * 1000f32.powf(loudest as f32 / 239.0);
        assert!((hz / 1_000.0).log2().abs() < 0.15, "{hz}");
        assert!(levels[loudest].abs() < 1.5, "{}", levels[loudest]);
        assert!(spectrum(&[], 48_000.0, 10)
            .iter()
            .all(|v| *v == ANALYZER_FLOOR_DB));
    }

    #[test]
    fn the_curves_follow_the_settings() {
        let limiter = FxKind::Limiter.defaults();
        assert_eq!(transfer_out(FxKind::Limiter, &limiter, 0.0), limiter[1]);
        assert_eq!(transfer_threshold(FxKind::Limiter, &limiter), None);
        let gate = FxKind::Gate.defaults();
        assert_eq!(transfer_span(FxKind::Gate), 80.0);
        assert_eq!(transfer_out(FxKind::Gate, &gate, -70.0), -70.0 + gate[1]);
        let mut comp = FxKind::Compressor.defaults();
        comp[idx::THRESHOLD] = -20.0;
        comp[idx::RATIO] = 4.0;
        let low = compressor_out(&comp, -40.0);
        let high = compressor_out(&comp, 0.0);
        assert!(high - low < 40.0, "{low} {high}");
        let bands = multicomp_bands(&FxKind::MultiComp.defaults());
        assert_eq!((bands[0].to, bands[1].to), (bands[1].from, bands[2].from));
        assert!(drive_out(&FxKind::Overdrive.defaults(), 1.0) > 0.99);
        let mut low_pass = FxKind::Filter.defaults();
        low_pass[2] = 0.0;
        assert!(filter_db(&low_pass, 19_000.0) < filter_db(&low_pass, 30.0));
    }
}
