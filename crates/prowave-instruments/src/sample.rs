//! A sound given to an instrument by its host (which does the file reading).
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Sample {
    /// Mono samples.
    pub data: Arc<[f32]>,
    /// Rate the samples were recorded at, in Hz.
    pub rate: f32,
    /// The MIDI note that plays the file at its own speed.
    pub root: u8,
}

impl Sample {
    /// `None` for an empty sound or a rate that is not usable.
    pub fn new(data: Vec<f32>, rate: f32, root: u8) -> Option<Self> {
        (data.len() > 1 && rate.is_finite() && rate >= 1_000.0).then(|| Self {
            data: data.into(),
            rate,
            root: root.min(127),
        })
    }

    /// The sample at `pos`, between the two nearest; silence outside.
    pub fn at(&self, pos: f64) -> f32 {
        if pos.is_nan() || pos < 0.0 {
            return 0.0;
        }
        let i = pos as usize;
        let frac = (pos - i as f64) as f32;
        match (self.data.get(i), self.data.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * frac,
            (Some(a), None) => a * (1.0 - frac),
            _ => 0.0,
        }
    }
}
