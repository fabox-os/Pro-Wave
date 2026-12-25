use crate::{ParamInfo, Processor};

/// The effects of this crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Ensemble,
    Flanger,
    Tremolo,
    AutoFilter,
    Ringshifter,
    Distortion2,
    Bitcrusher,
    Exciter,
    SubBass,
    Voice,
    Echo,
    ChromaVerb,
    DelayDesigner,
    Pedalboard,
    MatchEq,
    AmpDesigner,
    ChannelEq,
    Compressor,
}

impl Kind {
    pub const ALL: [Kind; 18] = [
        Kind::Ensemble,
        Kind::Flanger,
        Kind::Tremolo,
        Kind::AutoFilter,
        Kind::Ringshifter,
        Kind::Distortion2,
        Kind::Bitcrusher,
        Kind::Exciter,
        Kind::SubBass,
        Kind::Voice,
        Kind::Echo,
        Kind::ChromaVerb,
        Kind::DelayDesigner,
        Kind::Pedalboard,
        Kind::MatchEq,
        Kind::AmpDesigner,
        Kind::ChannelEq,
        Kind::Compressor,
    ];

    /// Names, ranges and defaults of the parameters.
    pub fn params(self) -> &'static [ParamInfo] {
        match self {
            Kind::Ensemble => &crate::modulation::ensemble::PARAMS,
            Kind::Flanger => &crate::modulation::flanger::PARAMS,
            Kind::Tremolo => &crate::modulation::tremolo::PARAMS,
            Kind::AutoFilter => &crate::autofilter::PARAMS,
            Kind::Ringshifter => &crate::ringshifter::PARAMS,
            Kind::Distortion2 => &crate::distortion::DIST_PARAMS,
            Kind::Bitcrusher => &crate::distortion::CRUSH_PARAMS,
            Kind::Exciter => &crate::exciter::PARAMS,
            Kind::SubBass => &crate::subbass::PARAMS,
            Kind::Voice => &crate::voice::PARAMS,
            Kind::Echo => &crate::echo::PARAMS,
            Kind::ChromaVerb => &crate::chromaverb::PARAMS,
            Kind::DelayDesigner => &crate::delay_designer::PARAMS,
            Kind::Pedalboard => &crate::pedalboard::PARAMS,
            Kind::MatchEq => &crate::match_eq::PARAMS,
            Kind::AmpDesigner => &crate::amp::PARAMS,
            Kind::ChannelEq => &crate::channel_eq::PARAMS,
            Kind::Compressor => &crate::compressor::PARAMS,
        }
    }

    /// The names of the positions of parameter `i`, when it is a selector or a switch.
    pub fn choices(self, i: usize) -> Option<&'static [&'static str]> {
        const OFF_ON: [&str; 2] = ["Off", "On"];
        use crate::{autofilter, distortion, exciter, modulation::tremolo, ringshifter};
        match (self, i) {
            (Kind::Tremolo, tremolo::idx::SYNC) => Some(&OFF_ON),
            (Kind::Tremolo, tremolo::idx::NOTE) => Some(&crate::NOTE_NAMES),
            (Kind::AutoFilter, autofilter::idx::SLOPE) => Some(&autofilter::SLOPES),
            (Kind::AutoFilter, autofilter::idx::TYPE) => Some(&autofilter::TYPES),
            (Kind::AutoFilter, autofilter::idx::WAVE) => Some(&crate::dsp::Wave::NAMES),
            (Kind::AutoFilter, autofilter::idx::RETRIGGER) => Some(&OFF_ON),
            (Kind::Ringshifter, ringshifter::idx::MODE) => Some(&ringshifter::MODES),
            (Kind::Ringshifter, ringshifter::idx::WAVE) => Some(&crate::dsp::Wave::NAMES),
            (Kind::Distortion2, distortion::dist::TYPE) => Some(&distortion::DIST_TYPES),
            (Kind::Bitcrusher, distortion::crush::MODE) => Some(&distortion::CRUSH_MODES),
            (Kind::Exciter, exciter::idx::COLOR) => Some(&exciter::COLORS),
            (Kind::Exciter, exciter::idx::DRY_SIGNAL) => Some(&OFF_ON),
            (Kind::Voice, crate::voice::idx::ROBOT) => Some(&OFF_ON),
            (Kind::Echo, crate::echo::idx::SYNC) => Some(&OFF_ON),
            (Kind::Echo, crate::echo::idx::NOTE) => Some(&crate::NOTE_NAMES),
            (Kind::ChromaVerb, crate::chromaverb::idx::ROOM) => Some(&crate::chromaverb::NAMES),
            (Kind::ChromaVerb, crate::chromaverb::idx::FREEZE) => Some(&OFF_ON),
            (Kind::DelayDesigner, crate::delay_designer::idx::SYNC) => Some(&OFF_ON),
            (Kind::DelayDesigner, crate::delay_designer::idx::GRID) => Some(&crate::NOTE_NAMES),
            (Kind::AmpDesigner, crate::amp::idx::AMP) => Some(&crate::amp::AMP_MODELS),
            (Kind::AmpDesigner, crate::amp::idx::CABINET) => Some(&crate::amp::AMP_CABS),
            (Kind::AmpDesigner, crate::amp::idx::MIC_TYPE) => Some(&crate::amp::MIC_TYPES),
            (Kind::ChannelEq, i) if i < crate::channel_eq::OUTPUT => {
                use crate::channel_eq::{BandKind, GAIN, KINDS, ON, SLOPES};
                match i % 4 {
                    ON => Some(&OFF_ON),
                    GAIN if matches!(KINDS[i / 4], BandKind::HighPass | BandKind::LowPass) => {
                        Some(&SLOPES)
                    }
                    _ => None,
                }
            }
            (Kind::ChannelEq, crate::channel_eq::COUPLE) => Some(&crate::channel_eq::COUPLES),
            (Kind::ChannelEq, crate::channel_eq::PROCESSING) => {
                Some(&crate::channel_eq::PROCESSINGS)
            }
            (Kind::Compressor, crate::compressor::idx::MODEL) => Some(&crate::compressor::MODELS),
            (Kind::Compressor, crate::compressor::idx::AUTO_GAIN) => {
                Some(&crate::compressor::AUTO_GAINS)
            }
            (Kind::Compressor, crate::compressor::idx::DETECTOR) => {
                Some(&crate::compressor::DETECTORS)
            }
            (Kind::Compressor, crate::compressor::idx::DISTORTION) => {
                Some(&crate::compressor::DISTORTIONS)
            }
            (Kind::Compressor, crate::compressor::idx::LIMITER) => Some(&OFF_ON),
            _ => None,
        }
    }

    /// The parameter that names the side-chain bus, if the effect has a side chain.
    pub fn key_param(self) -> Option<usize> {
        match self {
            Kind::Compressor => Some(crate::compressor::idx::SIDE_CHAIN),
            Kind::MatchEq => Some(crate::match_eq::idx::SIDE_CHAIN),
            _ => None,
        }
    }

    /// Delay the effect adds, in samples.
    pub fn latency(self, _sample_rate: f32) -> usize {
        match self {
            Kind::Distortion2 => crate::dsp::HALFBAND_PAIR_LATENCY,
            Kind::Voice => crate::voice::FRAME,
            Kind::AmpDesigner => crate::amp::LATENCY,
            _ => 0,
        }
    }

    /// A new effect with every buffer it needs (call off the audio thread).
    pub fn make(self, sample_rate: f32) -> Box<dyn Processor> {
        let sr = sample_rate.clamp(8_000.0, 384_000.0);
        match self {
            Kind::Ensemble => Box::new(crate::modulation::ensemble::Ensemble::new(sr)),
            Kind::Flanger => Box::new(crate::modulation::flanger::Flanger::new(sr)),
            Kind::Tremolo => Box::new(crate::modulation::tremolo::Tremolo::new(sr)),
            Kind::AutoFilter => Box::new(crate::autofilter::AutoFilter::new(sr)),
            Kind::Ringshifter => Box::new(crate::ringshifter::Ringshifter::new(sr)),
            Kind::Distortion2 => Box::new(crate::distortion::Distortion2::new(sr)),
            Kind::Bitcrusher => Box::new(crate::distortion::Bitcrusher::new(sr)),
            Kind::Exciter => Box::new(crate::exciter::Exciter::new(sr)),
            Kind::SubBass => Box::new(crate::subbass::SubBass::new(sr)),
            Kind::Voice => Box::new(crate::voice::VoiceTransformer::new(sr)),
            Kind::Echo => Box::new(crate::echo::Echo::new(sr)),
            Kind::ChromaVerb => Box::new(crate::chromaverb::ChromaVerb::new(sr)),
            Kind::DelayDesigner => Box::new(crate::delay_designer::DelayDesigner::new(sr)),
            Kind::Pedalboard => Box::new(crate::pedalboard::Pedalboard::new(sr)),
            Kind::MatchEq => Box::new(crate::match_eq::MatchEq::new(sr)),
            Kind::AmpDesigner => Box::new(crate::amp::AmpDesigner::new(sr)),
            Kind::ChannelEq => Box::new(crate::channel_eq::ChannelEq::new(sr)),
            Kind::Compressor => Box::new(crate::compressor::Compressor::new(sr)),
        }
    }

    /// The settings bank of a new effect (empty for effects without one).
    pub fn default_bank(self) -> Vec<f32> {
        match self {
            Kind::DelayDesigner => crate::delay_designer::default_bank(),
            Kind::Pedalboard => crate::pedalboard::default_bank(),
            Kind::MatchEq => crate::match_eq::default_bank(),
            _ => Vec::new(),
        }
    }

    /// The most numbers a bank of this effect holds (0 for effects without one).
    pub fn bank_len(self) -> usize {
        match self {
            Kind::DelayDesigner => crate::delay_designer::MAX_BANK,
            Kind::Pedalboard => crate::pedalboard::MAX_BANK,
            Kind::MatchEq => crate::match_eq::BANK,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_no_alloc::assert_no_alloc;

    #[cfg(debug_assertions)]
    #[global_allocator]
    static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

    #[test]
    fn every_effect_has_consistent_parameters() {
        for k in Kind::ALL {
            assert!(k.params().len() <= 40, "{k:?}");
            for (i, p) in k.params().iter().enumerate() {
                assert!(
                    p.min < p.max && (p.min..=p.max).contains(&p.default),
                    "{k:?} {}",
                    p.name
                );
                assert!(!p.log || p.min > 0.0, "{k:?} {}", p.name);
                if let Some(c) = k.choices(i) {
                    assert_eq!(
                        (p.min, p.max),
                        (0.0, (c.len() - 1) as f32),
                        "{k:?} {}",
                        p.name
                    );
                }
            }
        }
    }

    #[test]
    fn processing_does_not_allocate_and_stays_finite() {
        for k in Kind::ALL {
            for set in 0..3 {
                let mut fx = k.make(48_000.0);
                let v: Vec<f32> = k
                    .params()
                    .iter()
                    .map(|p| [p.min, p.default, p.max][set])
                    .collect();
                let bank = k.default_bank();
                let mut peak = 0.0f32;
                assert_no_alloc(|| {
                    fx.set(&v);
                    fx.set_bank(&bank);
                    fx.set_tempo(95.0);
                    for i in 0..24_000 {
                        let x = 0.5 * (i as f32 * 0.06).sin();
                        let (l, r) = fx.process(x, -x, Some((x, x)));
                        assert!(l.is_finite() && r.is_finite(), "{k:?}");
                        peak = peak.max(l.abs()).max(r.abs());
                    }
                    fx.reset();
                });
                // An EQ with every band at its top legitimately adds far more than that.
                assert!(k == Kind::ChannelEq || peak < 200.0, "{k:?} {peak}");
            }
        }
    }
}
