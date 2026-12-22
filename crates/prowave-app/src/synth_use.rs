//! A software instrument of `prowave_instruments` on a track: which one, its settings and the
//! sample it plays. It is kept in the project, and it is what the editor window changes and
//! `synth_sync.rs` sends to the engine.
use crate::model::Track;
use prowave_instruments::Kind;
use prowave_project::InstrumentDoc;

#[derive(Clone, Debug, PartialEq)]
pub struct SynthUse {
    pub kind: Kind,
    /// Every setting of `prowave_instruments::params(kind)`, in its order.
    pub params: Vec<f32>,
    /// The audio file of an instrument that plays one (Alchemy).
    pub sample: Option<String>,
}

impl SynthUse {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            params: prowave_instruments::defaults(kind),
            sample: None,
        }
    }

    pub fn get(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, index: usize, value: f32) {
        let spec = prowave_instruments::params(self.kind).get(index);
        if let (Some(spec), Some(slot)) = (spec, self.params.get_mut(index)) {
            *slot = spec.clamp(value);
        }
    }

    pub fn to_doc(&self) -> InstrumentDoc {
        InstrumentDoc {
            kind: self.kind.id().to_string(),
            params: self.params.clone(),
            sample: self.sample.clone().unwrap_or_default(),
        }
    }

    /// The instrument a project file names; `None` for one this version does not know.
    pub fn from_doc(doc: &InstrumentDoc) -> Option<Self> {
        let kind = Kind::from_id(&doc.kind)?;
        Some(Self {
            kind,
            params: prowave_instruments::clamped(kind, &doc.params),
            sample: Some(doc.sample.clone()).filter(|s| !s.is_empty()),
        })
    }
}

/// Whether the track plays something that takes the place of its software instrument.
pub fn overridden(t: &Track) -> bool {
    t.drums.is_some()
        || t.deepwater.is_some()
        || t.sampler.is_some()
        || t.epiano.is_some()
        || t.soundfont.is_some()
        || t.acoustic.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_the_project_and_stay_in_range() {
        for kind in Kind::ALL {
            let mut s = SynthUse::new(kind);
            s.set(0, 1e9);
            let spec = &prowave_instruments::params(kind)[0];
            assert!(s.get(0) <= spec.max);
            s.sample = Some("/tmp/a.wav".into());
            assert_eq!(SynthUse::from_doc(&s.to_doc()), Some(s));
        }
    }

    #[test]
    fn an_unknown_instrument_is_left_out_and_broken_numbers_are_repaired() {
        let doc = InstrumentDoc {
            kind: "theremin".into(),
            ..Default::default()
        };
        assert_eq!(SynthUse::from_doc(&doc), None);
        let doc = InstrumentDoc {
            kind: "b3".into(),
            params: vec![f32::NAN, 99.0],
            sample: String::new(),
        };
        let s = SynthUse::from_doc(&doc);
        assert!(s.is_some_and(|s| s.params.iter().all(|v| v.is_finite()) && s.sample.is_none()));
    }
}
