//! Channel EQ: eight bands in series (Logic: Channel EQ): a high-pass, a low shelf, four bells,
//! a high shelf and a low-pass, with an output gain, a Gain-Q couple and the choice of which
//! part of the stereo image it works on.
//!
//! Each band has four parameters: On, Frequency, Gain (Slope for the two pass filters) and Q.
use crate::dsp::{db_to_gain, Biquad, Shape, Smooth};
use crate::{p, pl, ParamInfo, Processor};
use std::f32::consts::FRAC_1_SQRT_2;

pub const BANDS: usize = 8;
/// Positions in the four parameters of a band.
pub const ON: usize = 0;
pub const FREQ: usize = 1;
/// Gain of a shelf or bell, slope of a pass filter.
pub const GAIN: usize = 2;
pub const Q: usize = 3;
pub const OUTPUT: usize = BANDS * 4;
pub const COUPLE: usize = OUTPUT + 1;
pub const PROCESSING: usize = OUTPUT + 2;
pub const COUNT: usize = OUTPUT + 3;

/// The index of parameter `field` of band `band`.
pub const fn index(band: usize, field: usize) -> usize {
    band * 4 + field
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BandKind {
    HighPass,
    LowShelf,
    Bell,
    HighShelf,
    LowPass,
}

pub const KINDS: [BandKind; BANDS] = [
    BandKind::HighPass,
    BandKind::LowShelf,
    BandKind::Bell,
    BandKind::Bell,
    BandKind::Bell,
    BandKind::Bell,
    BandKind::HighShelf,
    BandKind::LowPass,
];

pub const SLOPES: [&str; 6] = [
    "6 dB/Oct",
    "12 dB/Oct",
    "18 dB/Oct",
    "24 dB/Oct",
    "36 dB/Oct",
    "48 dB/Oct",
];
pub const COUPLES: [&str; 4] = ["Off", "Light", "Medium", "Strong"];
pub const PROCESSINGS: [&str; 5] = ["Stereo", "Left", "Right", "Mid", "Side"];

const fn on(name: &'static str, default: f32) -> ParamInfo {
    p(name, 0.0, 1.0, default, "")
}
const fn freq(name: &'static str, default: f32) -> ParamInfo {
    pl(name, 20.0, 20_000.0, default, "Hz")
}
const fn gain(name: &'static str) -> ParamInfo {
    p(name, -24.0, 24.0, 0.0, "dB")
}
const fn slope(name: &'static str) -> ParamInfo {
    p(name, 0.0, 5.0, 1.0, "")
}
const fn q(name: &'static str, default: f32) -> ParamInfo {
    pl(name, 0.1, 20.0, default, "")
}

pub const PARAMS: [ParamInfo; COUNT] = [
    on("Low Cut On", 0.0),
    freq("Low Cut Freq", 30.0),
    slope("Low Cut Slope"),
    q("Low Cut Q", 0.71),
    on("Low Shelf On", 1.0),
    freq("Low Shelf Freq", 120.0),
    gain("Low Shelf Gain"),
    pl("Low Shelf Q", 0.1, 2.0, 0.7, ""),
    on("Peak 1 On", 1.0),
    freq("Peak 1 Freq", 250.0),
    gain("Peak 1 Gain"),
    q("Peak 1 Q", 1.0),
    on("Peak 2 On", 1.0),
    freq("Peak 2 Freq", 750.0),
    gain("Peak 2 Gain"),
    q("Peak 2 Q", 1.0),
    on("Peak 3 On", 1.0),
    freq("Peak 3 Freq", 2_200.0),
    gain("Peak 3 Gain"),
    q("Peak 3 Q", 1.0),
    on("Peak 4 On", 1.0),
    freq("Peak 4 Freq", 5_000.0),
    gain("Peak 4 Gain"),
    q("Peak 4 Q", 1.0),
    on("High Shelf On", 1.0),
    freq("High Shelf Freq", 8_000.0),
    gain("High Shelf Gain"),
    pl("High Shelf Q", 0.1, 2.0, 0.7, ""),
    on("High Cut On", 0.0),
    freq("High Cut Freq", 16_000.0),
    slope("High Cut Slope"),
    q("High Cut Q", 0.71),
    p("Output Gain", -24.0, 24.0, 0.0, "dB"),
    p("Gain-Q Couple", 0.0, 3.0, 0.0, ""),
    p("Processing", 0.0, 4.0, 0.0, ""),
];

/// The most biquads one band uses (a 48 dB/octave pass filter).
const SECTIONS: usize = 4;

/// The settings of a Channel EQ saved before it had eight bands: `[low, mid, mid frequency,
/// mid Q, high]` with a low shelf at 120 Hz and a high shelf at 8 kHz. The result sounds the
/// same.
pub fn from_three_band(old: &[f32]) -> Vec<f32> {
    let get = |i: usize, fallback: f32| {
        old.get(i)
            .copied()
            .filter(|x| x.is_finite())
            .unwrap_or(fallback)
    };
    let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
    v[index(1, GAIN)] = get(0, 0.0);
    // The old bell was the third band here: the second bell, so the low one stays free.
    v[index(3, GAIN)] = get(1, 0.0);
    v[index(3, FREQ)] = get(2, 1_000.0);
    v[index(3, Q)] = get(3, 1.0);
    v[index(6, GAIN)] = get(4, 0.0);
    v
}

/// Where the old settings went, for moving automation lanes: old parameter to new.
pub const THREE_BAND_MOVES: [usize; 5] = [
    index(1, GAIN),
    index(3, GAIN),
    index(3, FREQ),
    index(3, Q),
    index(6, GAIN),
];

/// The filters of band `band` for the settings `v`, and how many of them are used.
fn design(v: &[f32], band: usize, sr: f32) -> ([Biquad; SECTIONS], usize) {
    let get = |i: usize| v.get(i).copied().unwrap_or(PARAMS[i].default);
    let mut out = [Biquad::unity(); SECTIONS];
    if get(index(band, ON)) < 0.5 {
        return (out, 0);
    }
    let hz = get(index(band, FREQ)).min(sr * 0.45);
    let q = get(index(band, Q));
    let kind = KINDS[band];
    match kind {
        BandKind::HighPass | BandKind::LowPass => {
            let high = kind == BandKind::HighPass;
            let shape = if high { Shape::High } else { Shape::Low };
            // Butterworth Qs for the cascade; the user's Q shapes the sharpest section.
            let slope = (get(index(band, GAIN)).round().max(0.0) as usize).min(SLOPES.len() - 1);
            let (first_order, qs): (bool, &[f32]) = match slope {
                0 => (true, &[]),
                1 => (false, &[FRAC_1_SQRT_2]),
                2 => (true, &[1.0]),
                3 => (false, &[0.541_2, 1.306_6]),
                4 => (false, &[0.517_6, FRAC_1_SQRT_2, 1.931_9]),
                _ => (false, &[0.509_8, 0.601_3, 0.899_9, 2.562_9]),
            };
            let mut n = 0;
            if first_order {
                out[n] = Biquad::first_order(high, hz, sr);
                n += 1;
            }
            for (i, section) in qs.iter().enumerate() {
                let user = if i + 1 == qs.len() {
                    q / FRAC_1_SQRT_2
                } else {
                    1.0
                };
                out[n] = Biquad::make(shape, hz, (section * user).min(20.0), 0.0, sr);
                n += 1;
            }
            (out, n)
        }
        _ => {
            let db = get(index(band, GAIN));
            if db == 0.0 {
                return (out, 0);
            }
            // Gain-Q couple narrows a bell as it is boosted or cut.
            let k = [0.0, 0.5, 1.0, 2.0][(get(COUPLE).round().max(0.0) as usize).min(3)];
            let (shape, q) = match kind {
                BandKind::LowShelf => (Shape::LowShelf, q),
                BandKind::HighShelf => (Shape::HighShelf, q),
                _ => (Shape::Peak, q * (1.0 + k * db.abs() / 24.0)),
            };
            out[0] = Biquad::make(shape, hz, q, db, sr);
            (out, 1)
        }
    }
}

/// The gain in dB of band `band` alone at `hz`.
pub fn band_response_db(v: &[f32], band: usize, hz: f32, sr: f32) -> f32 {
    let (filters, n) = design(v, band, sr);
    filters[..n].iter().map(|f| f.response_db(hz, sr)).sum()
}

/// The whole EQ's gain in dB at `hz`, output gain included.
pub fn response_db(v: &[f32], hz: f32, sr: f32) -> f32 {
    let output = v.get(OUTPUT).copied().unwrap_or(0.0);
    output
        + (0..BANDS)
            .map(|b| band_response_db(v, b, hz, sr))
            .sum::<f32>()
}

#[derive(Clone, Debug)]
pub struct ChannelEq {
    sr: f32,
    v: [f32; COUNT],
    filters: [[[Biquad; SECTIONS]; BANDS]; 2],
    used: [usize; BANDS],
    /// The Processing setting, rounded once.
    mode: i32,
    output: Smooth,
}

impl ChannelEq {
    pub fn new(sr: f32) -> Self {
        let mut eq = Self {
            sr,
            v: std::array::from_fn(|i| PARAMS[i].default),
            filters: [[[Biquad::unity(); SECTIONS]; BANDS]; 2],
            used: [0; BANDS],
            mode: 0,
            output: Smooth::default(),
        };
        eq.output.time(10.0, sr);
        let v = eq.v;
        eq.set(&v);
        eq
    }
}

impl Processor for ChannelEq {
    fn set(&mut self, v: &[f32]) {
        for (slot, x) in self.v.iter_mut().zip(v) {
            *slot = *x;
        }
        for band in 0..BANDS {
            let (new, n) = design(&self.v, band, self.sr);
            for ch in self.filters.iter_mut() {
                for (i, (old, n_filter)) in ch[band].iter_mut().zip(new).enumerate() {
                    // A section that comes back into use starts clean.
                    *old = if i < self.used[band] {
                        old.retuned(n_filter)
                    } else {
                        n_filter
                    };
                }
            }
            self.used[band] = n;
        }
        self.mode = self.v[PROCESSING].round() as i32;
        self.output.aim(db_to_gain(self.v[OUTPUT]));
    }

    fn process(&mut self, l: f32, r: f32, _key: Option<(f32, f32)>) -> (f32, f32) {
        let mode = self.mode;
        let (mut a, mut b) = match mode {
            3 | 4 => (0.5 * (l + r), 0.5 * (l - r)),
            _ => (l, r),
        };
        let [left, right] = &mut self.filters;
        let run = |x: f32, f: &mut [[Biquad; SECTIONS]; BANDS], used: &[usize; BANDS]| {
            f.iter_mut().zip(used).fold(x, |x, (band, &n)| {
                band[..n].iter_mut().fold(x, |x, s| s.tick(x))
            })
        };
        // Stereo filters both; the others only one of the two signals.
        if matches!(mode, 0 | 1 | 3) {
            a = run(a, left, &self.used);
        }
        if matches!(mode, 0 | 2 | 4) {
            b = run(b, right, &self.used);
        }
        let (l, r) = match mode {
            3 | 4 => (a + b, a - b),
            _ => (a, b),
        };
        let gain = self.output.next();
        (l * gain, r * gain)
    }

    fn reset(&mut self) {
        for f in self.filters.iter_mut().flatten().flatten() {
            *f = f.cleared();
        }
        self.output.reset();
    }

    fn clone_box(&self) -> Box<dyn Processor> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, sine};

    fn settings(set: &[(usize, f32)]) -> Vec<f32> {
        let mut v: Vec<f32> = PARAMS.iter().map(|p| p.default).collect();
        for &(i, x) in set {
            v[i] = x;
        }
        v
    }

    fn level(set: &[(usize, f32)], hz: f32) -> f32 {
        let mut eq = ChannelEq::new(48_000.0);
        eq.set(&settings(set));
        eq.reset();
        let out: Vec<f32> = sine(hz, 0.5, 0.25, 48_000.0)
            .into_iter()
            .map(|x| eq.process(x, x, None).0)
            .collect();
        20.0 * (rms(&out[12_000..]) / (0.25 / 2f32.sqrt())).log10()
    }

    #[test]
    fn a_flat_eq_changes_nothing() {
        for hz in [50.0, 1_000.0, 12_000.0] {
            assert!(level(&[], hz).abs() < 0.05);
        }
    }

    #[test]
    fn each_band_acts_where_it_is_set() {
        for band in 2..6 {
            let db = level(
                &[(index(band, FREQ), 1_000.0), (index(band, GAIN), 9.0)],
                1_000.0,
            );
            assert!((db - 9.0).abs() < 0.2, "bell {band}: {db}");
        }
        assert!((level(&[(index(1, GAIN), 6.0)], 30.0) - 6.0).abs() < 0.5);
        assert!((level(&[(index(6, GAIN), -6.0)], 18_000.0) + 6.0).abs() < 0.6);
    }

    #[test]
    fn the_pass_filters_get_steeper_with_the_slope() {
        let cut = |slope: f32| {
            level(
                &[
                    (index(7, ON), 1.0),
                    (index(7, FREQ), 1_000.0),
                    (index(7, GAIN), slope),
                ],
                4_000.0,
            )
        };
        let all: Vec<f32> = (0..6).map(|s| cut(s as f32)).collect();
        assert!(all.windows(2).all(|w| w[1] < w[0] - 3.0), "{all:?}");
        // Two octaves past a 12 dB/octave cut is about 24 dB down.
        assert!((all[1] + 24.0).abs() < 1.5, "{}", all[1]);
    }

    #[test]
    fn the_drawn_curve_is_what_plays() {
        let set = [
            (index(0, ON), 1.0),
            (index(0, FREQ), 200.0),
            (index(3, GAIN), 8.0),
            (index(3, Q), 3.0),
            (COUPLE, 2.0),
            (OUTPUT, -3.0),
        ];
        let v = settings(&set);
        for hz in [100.0, 750.0, 3_000.0] {
            let drawn = response_db(&v, hz, 48_000.0);
            assert!((level(&set, hz) - drawn).abs() < 0.3, "{hz}");
        }
    }

    #[test]
    fn mid_processing_leaves_the_sides_alone() {
        let mut eq = ChannelEq::new(48_000.0);
        eq.set(&settings(&[
            (index(2, FREQ), 1_000.0),
            (index(2, GAIN), 12.0),
            (PROCESSING, 3.0),
        ]));
        let side: Vec<f32> = sine(1_000.0, 0.2, 0.25, 48_000.0)
            .into_iter()
            .map(|x| eq.process(x, -x, None).0)
            .collect();
        assert!((rms(&side[4_800..]) - 0.25 / 2f32.sqrt()).abs() < 1e-3);
    }

    #[test]
    fn the_wildest_settings_still_die_away() {
        let mut eq = ChannelEq::new(48_000.0);
        eq.set(&PARAMS.map(|p| p.max));
        // The maximum of "Processing" is Side: feed it a side signal.
        eq.process(1.0, -1.0, None);
        let tail: Vec<f32> = (0..192_000).map(|_| eq.process(0.0, 0.0, None).0).collect();
        let (early, late) = (rms(&tail[..4_800]), rms(&tail[187_200..]));
        assert!(late.is_finite() && late < early * 1e-3, "{early} {late}");
    }

    #[test]
    fn three_band_settings_keep_their_sound() {
        let old = [4.0, -6.0, 600.0, 2.0, 3.0];
        let v = from_three_band(&old);
        let was = [
            Biquad::make(Shape::LowShelf, 120.0, 0.7, old[0], 48_000.0),
            Biquad::make(Shape::Peak, old[2], old[3], old[1], 48_000.0),
            Biquad::make(Shape::HighShelf, 8_000.0, 0.7, old[4], 48_000.0),
        ];
        for hz in [40.0, 120.0, 600.0, 3_000.0, 12_000.0] {
            let before: f32 = was.iter().map(|f| f.response_db(hz, 48_000.0)).sum();
            assert!(
                (response_db(&v, hz, 48_000.0) - before).abs() < 1e-3,
                "{hz}"
            );
        }
    }
}
