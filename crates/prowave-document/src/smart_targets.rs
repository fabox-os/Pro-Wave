//! What a Smart Control can drive.
use crate::model::{Insert, Project, Track};
use prowave_engine::deepwater::{self, DEEPWATER_PARAMS};
use prowave_engine::{epiano, sampler, FxKind, ParamInfo};

/// Whose controls are shown: a track's or the Stereo Out's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Track(usize),
    Master,
}

/// The instruments with dials of their own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Instrument {
    EPiano,
    Sampler,
    Deepwater,
}

impl Instrument {
    pub fn key(self) -> &'static str {
        match self {
            Instrument::EPiano => "epiano",
            Instrument::Sampler => "sampler",
            Instrument::Deepwater => "deepwater",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Instrument::EPiano => "Electric Piano",
            Instrument::Sampler => "Sampler",
            Instrument::Deepwater => "Deepwater",
        }
    }

    pub fn dials(self) -> usize {
        match self {
            Instrument::EPiano => epiano::PARAMS,
            Instrument::Sampler => sampler::PARAMS,
            Instrument::Deepwater => deepwater::PARAMS,
        }
    }

    /// The instrument a track plays, when it has dials.
    pub fn of(t: &Track) -> Option<Self> {
        if t.drums.is_some() || t.acoustic.is_some() {
            None
        } else if t.deepwater.is_some() {
            Some(Instrument::Deepwater)
        } else if t.sampler.is_some() {
            Some(Instrument::Sampler)
        } else {
            t.epiano.map(|_| Instrument::EPiano)
        }
    }

    pub fn dial_info(self, dial: usize) -> Option<ParamInfo> {
        let info = |name, min, max, default, unit, log| ParamInfo {
            name,
            min,
            max,
            default,
            unit,
            log,
        };
        match self {
            Instrument::EPiano => epiano::DIALS
                .get(dial)
                .map(|d| info(d.name, d.min, d.max, d.default, d.unit, false)),
            Instrument::Sampler => sampler::DIALS
                .get(dial)
                .map(|d| info(d.name, d.min, d.max, d.default, d.unit, false)),
            Instrument::Deepwater => DEEPWATER_PARAMS.get(dial).map(|d| {
                let log = matches!(
                    dial,
                    deepwater::DEEPWATER_DECAY
                        | deepwater::DEEPWATER_RELEASE
                        | deepwater::DEEPWATER_HIGH_PASS
                );
                let default = deepwater::defaults().get(dial).copied().unwrap_or(d.lo);
                info(d.name, d.lo, d.hi, default, d.unit, log)
            }),
        }
    }
}

/// One thing a knob can move.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Volume,
    Pan,
    Send(u8),
    /// Parameter `param` of the effect in insert `slot`, when that is still a `kind`.
    Fx {
        slot: u8,
        kind: FxKind,
        param: u8,
    },
    Dial {
        instrument: Instrument,
        dial: u8,
    },
}

pub fn inserts(p: &Project, scope: Scope) -> &[Insert] {
    match scope {
        Scope::Track(t) => p.tracks.get(t).map_or(&[], |t| &t.inserts),
        Scope::Master => &p.master_inserts,
    }
}

/// How many parameters the effect has.
pub fn param_count(ins: &Insert) -> usize {
    let count = if ins.hosted != 0 {
        crate::hosted_plugins::param_count(ins.hosted)
    } else if let Some(id) = ins.plugin {
        crate::plugins::info(id).map_or(0, |i| i.controls.len())
    } else {
        ins.kind.params().len()
    };
    count.min(256)
}
