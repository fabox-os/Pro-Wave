//! The mapping of the eight Smart Controls knobs onto what they move
//! ([`crate::smart_targets`]): the automatic one, the one the user made, and how it is saved.
use crate::model::Project;
use crate::smart_targets::{inserts, param_count, Instrument, Scope, Target};
use prowave_engine::{deepwater, epiano, sampler, FxKind};
use prowave_project::{SmartDoc, SmartKnobDoc, SmartMapDoc};

pub const KNOBS: usize = 8;
/// How many parameters one knob can move.
pub const MAX_MAPS: usize = 16;
const MAX_NAME: usize = 40;

/// A knob moving a target over part of its range.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mapping {
    pub target: Target,
    /// The target's position (0..=1) with the knob fully left.
    pub min: f32,
    /// Its position with the knob fully right.
    pub max: f32,
    pub invert: bool,
}

impl Mapping {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            min: 0.0,
            max: 1.0,
            invert: false,
        }
    }

    /// The target's position for the knob at `k`.
    pub fn scaled(&self, k: f32) -> f32 {
        let k = if self.invert { 1.0 - k } else { k };
        (self.min + (self.max - self.min) * k).clamp(0.0, 1.0)
    }

    /// Where the knob stands for the target at `n`: the inverse of [`Mapping::scaled`].
    pub fn knob(&self, n: f32) -> f32 {
        let span = self.max - self.min;
        if span.abs() < 1e-4 {
            return 0.0;
        }
        let k = ((n - self.min) / span).clamp(0.0, 1.0);
        if self.invert {
            1.0 - k
        } else {
            k
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Knob {
    /// Empty: the name of what the knob moves.
    pub name: String,
    pub maps: Vec<Mapping>,
}

/// The eight knobs of a patch.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    pub knobs: [Knob; KNOBS],
}

impl Layout {
    pub fn to_doc(&self) -> SmartDoc {
        SmartDoc {
            knobs: self
                .knobs
                .iter()
                .map(|k| SmartKnobDoc {
                    name: k.name.clone(),
                    maps: k.maps.iter().map(map_doc).collect(),
                })
                .collect(),
        }
    }

    /// Reads a saved layout. The file is untrusted: extra knobs and mappings are dropped, and
    /// so are mappings that name nothing.
    pub fn from_doc(doc: &SmartDoc) -> Self {
        let mut out = Layout::default();
        for (knob, saved) in out.knobs.iter_mut().zip(&doc.knobs) {
            knob.name = saved.name.chars().take(MAX_NAME).collect();
            knob.maps = saved
                .maps
                .iter()
                .filter_map(map_from_doc)
                .take(MAX_MAPS)
                .collect();
        }
        out
    }
}

fn map_doc(m: &Mapping) -> SmartMapDoc {
    let (target, effect, slot, param) = match m.target {
        Target::Volume => ("volume", "", 0, 0),
        Target::Pan => ("pan", "", 0, 0),
        Target::Send(slot) => ("send", "", slot, 0),
        Target::Fx { slot, kind, param } => ("fx", kind.name(), slot, param),
        Target::Dial { instrument, dial } => (instrument.key(), "", 0, dial),
    };
    SmartMapDoc {
        target: target.to_string(),
        effect: effect.to_string(),
        slot,
        param,
        min: m.min,
        max: m.max,
        invert: m.invert,
    }
}

fn map_from_doc(d: &SmartMapDoc) -> Option<Mapping> {
    let dial = |instrument: Instrument| {
        (usize::from(d.param) < instrument.dials()).then_some(Target::Dial {
            instrument,
            dial: d.param,
        })
    };
    let target = match d.target.as_str() {
        "volume" => Target::Volume,
        "pan" => Target::Pan,
        "send" => Target::Send(d.slot),
        "fx" => Target::Fx {
            slot: d.slot,
            kind: FxKind::from_name(&d.effect)?,
            param: d.param,
        },
        "epiano" => dial(Instrument::EPiano)?,
        "sampler" => dial(Instrument::Sampler)?,
        "deepwater" => dial(Instrument::Deepwater)?,
        _ => return None,
    };
    let unit = |v: f32, or: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { or };
    Some(Mapping {
        target,
        min: unit(d.min, 0.0),
        max: unit(d.max, 1.0),
        invert: d.invert,
    })
}

/// The layout the user made for `scope`, or the automatic one.
pub fn layout(p: &Project, scope: Scope) -> Layout {
    custom(p, scope)
        .cloned()
        .unwrap_or_else(|| automatic(p, scope))
}

pub fn custom(p: &Project, scope: Scope) -> Option<&Layout> {
    match scope {
        Scope::Track(t) => p.tracks.get(t)?.smart.as_deref(),
        Scope::Master => p.master_smart.as_deref(),
    }
}

/// Keeps `layout` as the user's one for `scope` (`None`: back to automatic).
pub fn set_custom(p: &mut Project, scope: Scope, layout: Option<Layout>) {
    let layout = layout.map(Box::new);
    match scope {
        Scope::Track(t) => {
            if let Some(t) = p.tracks.get_mut(t) {
                t.smart = layout;
            }
        }
        Scope::Master => p.master_smart = layout,
    }
}

/// Instrument dials worth a knob, most used first.
fn main_dials(i: Instrument) -> &'static [usize] {
    match i {
        Instrument::EPiano => &[
            epiano::dial::TONE,
            epiano::dial::BARK,
            epiano::dial::DECAY,
            epiano::dial::TREMOLO_DEPTH,
        ],
        Instrument::Sampler => &[sampler::dial::ATTACK, sampler::dial::RELEASE],
        Instrument::Deepwater => &[
            deepwater::DEEPWATER_DECAY,
            deepwater::DEEPWATER_RELEASE,
            deepwater::DEEPWATER_DRIVE,
            deepwater::DEEPWATER_PUNCH,
        ],
    }
}

/// The automatic mapping: the instrument's main dials, then the effects' first parameters taken
/// one effect after the other, then the sends; Pan and Volume are always the last two knobs.
pub fn automatic(p: &Project, scope: Scope) -> Layout {
    let mut targets = Vec::new();
    if let Scope::Track(t) = scope {
        if let Some(i) = p.tracks.get(t).and_then(Instrument::of) {
            targets.extend(main_dials(i).iter().map(|d| Target::Dial {
                instrument: i,
                dial: *d as u8,
            }));
        }
    }
    let fixed = match scope {
        Scope::Track(_) => vec![Target::Pan, Target::Volume],
        Scope::Master => vec![Target::Volume],
    };
    let room = KNOBS - fixed.len();
    let effects = inserts(p, scope);
    let longest = effects.iter().map(param_count).max().unwrap_or(0);
    'fill: for k in 0..longest {
        for (slot, ins) in effects.iter().enumerate() {
            if targets.len() >= room {
                break 'fill;
            }
            if !ins.bypass && k < param_count(ins) {
                targets.push(Target::Fx {
                    slot: slot as u8,
                    kind: ins.kind,
                    param: k as u8,
                });
            }
        }
    }
    if let Scope::Track(t) = scope {
        let sends = p.tracks.get(t).map_or(0, |t| t.sends.len());
        targets.extend((0..sends).map(|s| Target::Send(s as u8)));
    }
    targets.truncate(room);
    let mut out = Layout::default();
    let slots = (0..targets.len()).chain(KNOBS - fixed.len()..KNOBS);
    for (k, target) in slots.zip(targets.iter().chain(fixed.iter())) {
        out.knobs[k].maps.push(Mapping::new(*target));
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::smart_targets::tests::piano;

    fn targets(l: &Layout) -> Vec<Option<Target>> {
        l.knobs
            .iter()
            .map(|k| k.maps.first().map(|m| m.target))
            .collect()
    }

    #[test]
    fn the_automatic_mapping_takes_the_instrument_then_the_effects() {
        let (p, scope) = piano();
        let got = targets(&automatic(&p, scope));
        let dial = |d: usize| {
            Some(Target::Dial {
                instrument: Instrument::EPiano,
                dial: d as u8,
            })
        };
        assert_eq!(got[0], dial(epiano::dial::TONE));
        assert_eq!(got[3], dial(epiano::dial::TREMOLO_DEPTH));
        assert!(matches!(
            got[4],
            Some(Target::Fx {
                slot: 0,
                param: 0,
                ..
            })
        ));
        assert!(matches!(
            got[5],
            Some(Target::Fx {
                slot: 1,
                param: 0,
                ..
            })
        ));
        assert_eq!(got[6], Some(Target::Pan));
        assert_eq!(got[7], Some(Target::Volume));
        let master = targets(&automatic(&p, Scope::Master));
        assert_eq!(master[7], Some(Target::Volume));
        assert!(!master.contains(&Some(Target::Pan)));
    }

    #[test]
    fn a_mapping_scales_and_inverts_and_reads_back() {
        let mut m = Mapping::new(Target::Volume);
        (m.min, m.max) = (0.2, 0.6);
        assert!((m.scaled(0.5) - 0.4).abs() < 1e-6);
        assert!((m.knob(m.scaled(0.25)) - 0.25).abs() < 1e-6);
        m.invert = true;
        assert!((m.scaled(0.0) - 0.6).abs() < 1e-6);
        assert!((m.knob(m.scaled(0.25)) - 0.25).abs() < 1e-6);
        m.max = m.min;
        assert_eq!(m.knob(0.9), 0.0);
    }

    #[test]
    fn a_saved_layout_is_read_back_and_checked() {
        let (p, scope) = piano();
        let mut l = automatic(&p, scope);
        l.knobs[0].name = "Bright".into();
        l.knobs[0].maps[0].max = 0.5;
        l.knobs[0].maps[0].invert = true;
        assert_eq!(Layout::from_doc(&l.to_doc()), l);
        // A file can hold anything.
        let mut doc = l.to_doc();
        doc.knobs[0].name = "x".repeat(500);
        doc.knobs[0].maps[0].min = f32::NAN;
        let bad = |target: &str, param| SmartMapDoc {
            target: target.into(),
            param,
            ..SmartMapDoc::default()
        };
        doc.knobs[1].maps = vec![bad("nothing", 0), bad("epiano", 200), bad("fx", 0)];
        doc.knobs[2].maps = vec![bad("volume", 0); 100];
        doc.knobs.extend(vec![SmartKnobDoc::default(); 30]);
        let read = Layout::from_doc(&doc);
        assert_eq!(read.knobs[0].name.len(), MAX_NAME);
        assert_eq!(read.knobs[0].maps[0].min, 0.0);
        assert!(read.knobs[1].maps.is_empty());
        assert_eq!(read.knobs[2].maps.len(), MAX_MAPS);
    }
}
