//! What Match EQ's window (Logic: Match EQ) does: learn the reference (from the side chain's
//! bus, or from this strip while the reference plays on it) and the current sound, and make the
//! correction curve. Learning runs here, off the audio thread.
use prowave_fx::match_eq::{band_hz, curve, Learner, BANDS, CURRENT, CURVE, REFERENCE, UNKNOWN};
use std::sync::{Arc, Mutex, MutexGuard};

/// The decibels above and below the middle of the graph.
pub const GRAPH_DB: f32 = 30.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Learning {
    Reference,
    Current,
}

/// A learning under way. Its copies share what was heard.
#[derive(Clone)]
pub struct Learn {
    pub what: Learning,
    learner: Arc<Mutex<Learner>>,
}

impl Learn {
    /// Starts to learn at `rate` samples a second (48 kHz when there is no engine to say).
    pub fn new(what: Learning, rate: f32) -> Self {
        let rate = if rate > 0.0 { rate } else { 48_000.0 };
        Self {
            what,
            learner: Arc::new(Mutex::new(Learner::new(rate))),
        }
    }

    fn learner(&self) -> MutexGuard<'_, Learner> {
        // A panic while the lock was held leaves plain data behind: carry on with it.
        self.learner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes what the effect heard, as `[input, side chain or output]` pairs. The reference
    /// comes from the side chain when the effect has one.
    pub fn listen(&self, heard: &[[f32; 2]], side: bool) {
        let mut learner = self.learner();
        for &[input, other] in heard {
            let x = if side && self.what == Learning::Reference {
                other
            } else {
                input
            };
            learner.push(x);
        }
    }

    /// The frames analyzed so far.
    pub fn frames(&self) -> u32 {
        self.learner().frames()
    }

    /// Puts what was heard into the bank; nothing when no frame was analyzed.
    pub fn finish(&self, bank: &mut [f32], smoothing: f32) {
        let learner = self.learner();
        if learner.frames() > 0 {
            learned(bank, self.what, &learner.spectrum(), smoothing);
        }
    }
}

/// A Learn button: ending a learning keeps what it heard, and starting another ends the first.
pub fn press_learn(
    learn: &mut Option<Learn>,
    what: Learning,
    bank: &mut [f32],
    smoothing: f32,
    rate: f32,
) {
    let active = learn.as_ref().is_some_and(|l| l.what == what);
    if let Some(l) = learn.take() {
        l.finish(bank, smoothing);
    }
    if !active {
        *learn = Some(Learn::new(what, rate));
    }
}

/// Puts a learned spectrum into the bank and makes the curve again.
pub fn learned(bank: &mut [f32], what: Learning, spectrum: &[f32; BANDS], smoothing: f32) {
    let at = match what {
        Learning::Reference => REFERENCE,
        Learning::Current => CURRENT,
    };
    if let Some(part) = bank.get_mut(at..at + BANDS) {
        part.copy_from_slice(spectrum);
    }
    recompute(bank, smoothing);
}

/// The curve from the two spectra of the bank; true when it changed.
pub fn recompute(bank: &mut [f32], smoothing: f32) -> bool {
    let (Some(reference), Some(current)) = (
        bank.get(REFERENCE..REFERENCE + BANDS),
        bank.get(CURRENT..CURRENT + BANDS),
    ) else {
        return false;
    };
    let new = curve(reference, current, smoothing);
    let Some(old) = bank.get_mut(CURVE..CURVE + BANDS) else {
        return false;
    };
    let changed = old.iter().zip(new).any(|(a, b)| (*a - b).abs() > 0.01);
    if changed {
        old.copy_from_slice(&new);
    }
    changed
}

/// Where `hz` is across the graph, 20 Hz at 0 and 20 kHz at 1.
pub fn across(hz: f32) -> f32 {
    (hz / 20.0).log10() / 3.0
}

/// Where `db` is down the graph, +30 dB at 0 and -30 dB at 1. A bank read from a file can hold
/// numbers large enough to add up to none; those are drawn in the middle.
pub fn down(db: f32) -> f32 {
    let db = if db.is_nan() { 0.0 } else { db };
    0.5 - db.clamp(-GRAPH_DB, GRAPH_DB) / GRAPH_DB / 2.0
}

/// A line of the graph.
#[derive(Clone, PartialEq, Debug)]
pub struct Lines {
    /// The learned spectra, as fractions of the graph's width and height; empty until learned.
    pub reference: Vec<(f32, f32)>,
    pub current: Vec<(f32, f32)>,
    /// The correction as `apply` percent of it is applied.
    pub curve: Vec<(f32, f32)>,
}

/// The learned spectra (levels around their own average) and the correction as applied.
pub fn lines(bank: &[f32], apply: f32) -> Lines {
    let part = |at: usize| bank.get(at..at + BANDS);
    let place = |values: &[f32], offset: f32| {
        values
            .iter()
            .enumerate()
            .map(|(i, v)| (across(band_hz(i)), down(v - offset)))
            .collect::<Vec<_>>()
    };
    let spectrum = |at: usize| {
        let Some(s) = part(at).filter(|s| s.iter().any(|v| *v > UNKNOWN + 1.0)) else {
            return Vec::new();
        };
        let heard: Vec<f32> = s.iter().copied().filter(|v| *v > -90.0).collect();
        let mean = heard.iter().sum::<f32>() / heard.len().max(1) as f32;
        place(s, mean)
    };
    let curve = part(CURVE).map_or_else(Vec::new, |c| {
        let applied: Vec<f32> = c.iter().map(|v| v * apply / 100.0).collect();
        place(&applied, 0.0)
    });
    Lines {
        reference: spectrum(REFERENCE),
        current: spectrum(CURRENT),
        curve,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of a tone, as the tap hands it over.
    fn tone(hz: f32) -> Vec<[f32; 2]> {
        (0..48_000)
            .map(|i| {
                let x = (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin() * 0.5;
                [x, -x]
            })
            .collect()
    }

    #[test]
    fn the_learn_buttons_keep_what_was_heard_and_make_the_curve() {
        let mut bank = prowave_fx::match_eq::default_bank();
        let mut learn = None;
        press_learn(&mut learn, Learning::Reference, &mut bank, 0.0, 48_000.0);
        learn
            .as_ref()
            .expect("learning")
            .listen(&tone(100.0), false);
        assert!(learn.as_ref().is_some_and(|l| l.frames() > 5));
        // The other button ends the first and starts the second.
        press_learn(&mut learn, Learning::Current, &mut bank, 0.0, 48_000.0);
        assert!(!lines(&bank, 100.0).reference.is_empty());
        assert!(lines(&bank, 100.0).current.is_empty());
        learn
            .as_ref()
            .expect("learning")
            .listen(&tone(5_000.0), true);
        press_learn(&mut learn, Learning::Current, &mut bank, 0.0, 48_000.0);
        assert!(learn.is_none(), "pressed again it stops");
        assert!(bank[CURVE..].iter().any(|v| v.abs() > 3.0), "a curve");
        // Nothing heard leaves the bank alone.
        let before = bank.clone();
        press_learn(&mut learn, Learning::Current, &mut bank, 0.0, 0.0);
        press_learn(&mut learn, Learning::Current, &mut bank, 0.0, 0.0);
        assert_eq!(bank, before);
    }

    #[test]
    fn a_side_chain_gives_the_reference_and_short_banks_are_left_alone() {
        let learn = Learn::new(Learning::Reference, 48_000.0);
        // Silence on the strip, a tone on the side chain.
        let quiet: Vec<[f32; 2]> = tone(1_000.0).iter().map(|&[_, x]| [0.0, x]).collect();
        learn.listen(&quiet, false);
        assert_eq!(learn.frames(), 0, "silence says nothing");
        learn.listen(&quiet, true);
        assert!(learn.frames() > 0);
        let mut short = vec![0.0; 3];
        learn.finish(&mut short, 0.0);
        assert!(!recompute(&mut short, 0.0));
        assert_eq!(lines(&short, 100.0).curve, []);
        // Numbers from a file that add up to none still have a place.
        let wild = vec![f32::MAX; prowave_fx::match_eq::BANK];
        let drawn = lines(&wild, -100.0);
        let all = [drawn.reference, drawn.current, drawn.curve].concat();
        assert!(all.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
