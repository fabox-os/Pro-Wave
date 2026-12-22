//! What the Smart Controls knobs move: the channel strip (level, pan, sends), the parameters of
//! the effects in the inserts, and the dials of the instrument. How the eight knobs are mapped
//! onto them is [`crate::smart_layout`].
use crate::automation;
use crate::i18n::{tr, trf};
use crate::mixer::lin_to_db;
use crate::model::{AutoTarget, Insert, Project, Track};
use prowave_engine::deepwater::{self, DEEPWATER_PARAMS};
use prowave_engine::{epiano, sampler, FxKind, ParamInfo};

/// The fader's range in dB.
const MIN_DB: f32 = -60.0;
const MAX_DB: f32 = 6.0;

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
    pub(crate) fn key(self) -> &'static str {
        match self {
            Instrument::EPiano => "epiano",
            Instrument::Sampler => "sampler",
            Instrument::Deepwater => "deepwater",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Instrument::EPiano => "Electric Piano",
            Instrument::Sampler => "Sampler",
            Instrument::Deepwater => "Deepwater",
        }
    }

    pub(crate) fn dials(self) -> usize {
        match self {
            Instrument::EPiano => epiano::PARAMS,
            Instrument::Sampler => sampler::PARAMS,
            Instrument::Deepwater => deepwater::PARAMS,
        }
    }

    /// The instrument a track plays, when it has dials.
    pub(crate) fn of(t: &Track) -> Option<Self> {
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

    fn dial_info(self, dial: usize) -> Option<ParamInfo> {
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

pub(crate) fn inserts(p: &Project, scope: Scope) -> &[Insert] {
    match scope {
        Scope::Track(t) => p.tracks.get(t).map_or(&[], |t| &t.inserts),
        Scope::Master => &p.master_inserts,
    }
}

/// How many parameters the effect has.
pub(crate) fn param_count(ins: &Insert) -> usize {
    let count = if ins.hosted != 0 {
        crate::hosted_plugins::param_count(ins.hosted)
    } else if let Some(id) = ins.plugin {
        crate::plugins::info(id).map_or(0, |i| i.controls.len())
    } else {
        ins.kind.params().len()
    };
    count.min(256)
}

/// The name of the effect in `ins`, as the plug-in windows show it.
fn effect_name(ins: &Insert) -> String {
    if ins.hosted != 0 {
        crate::hosted_plugins::name(ins.hosted).to_string()
    } else if let Some(info) = ins.plugin.and_then(crate::plugins::info) {
        info.name
    } else {
        ins.kind.name().to_string()
    }
}

/// Everything a knob of `scope` can move, in the order of the strip.
pub fn available(p: &Project, scope: Scope) -> Vec<Target> {
    let mut out = Vec::new();
    if let Scope::Track(t) = scope {
        if let Some(i) = p.tracks.get(t).and_then(Instrument::of) {
            out.extend((0..i.dials()).map(|d| Target::Dial {
                instrument: i,
                dial: d as u8,
            }));
        }
    }
    for (slot, ins) in inserts(p, scope).iter().enumerate() {
        out.extend((0..param_count(ins)).map(|k| Target::Fx {
            slot: slot as u8,
            kind: ins.kind,
            param: k as u8,
        }));
    }
    out.push(Target::Volume);
    if let Scope::Track(t) = scope {
        if let Some(t) = p.tracks.get(t) {
            out.push(Target::Pan);
            out.extend((0..t.sends.len()).map(|s| Target::Send(s as u8)));
        }
    }
    out
}

/// The effect a mapping names, when it is still there.
fn insert_of(p: &Project, scope: Scope, slot: u8, kind: FxKind, param: u8) -> Option<&Insert> {
    inserts(p, scope)
        .get(usize::from(slot))
        .filter(|i| i.kind == kind && usize::from(param) < param_count(i))
}

/// The range of built-in effect parameter `param` of `ins`.
fn fx_info(ins: &Insert, param: u8) -> Option<&'static ParamInfo> {
    (ins.hosted == 0 && ins.plugin.is_none())
        .then(|| ins.kind.params().get(usize::from(param)))
        .flatten()
}

fn auto_target(target: Target) -> Option<AutoTarget> {
    match target {
        Target::Volume => Some(AutoTarget::Volume),
        Target::Pan => Some(AutoTarget::Pan),
        Target::Send(slot) => Some(AutoTarget::Send { slot }),
        Target::Fx { slot, param, .. } => Some(AutoTarget::Fx { slot, param }),
        Target::Dial { .. } => None,
    }
}

fn db_norm(db: f32) -> f32 {
    ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0)
}

fn norm_db(n: f32) -> f32 {
    MIN_DB + (MAX_DB - MIN_DB) * n.clamp(0.0, 1.0)
}

fn dial_value(t: &Track, instrument: Instrument, dial: u8) -> Option<f32> {
    if Instrument::of(t) != Some(instrument) {
        return None;
    }
    let d = usize::from(dial);
    match instrument {
        Instrument::EPiano => t.epiano.and_then(|e| e.params.get(d).copied()),
        Instrument::Sampler => t.sampler.as_ref().and_then(|s| s.params.get(d).copied()),
        Instrument::Deepwater => t.deepwater.as_ref().and_then(|w| w.params.get(d).copied()),
    }
}

/// The target's own value in its units (dB, -1..1, the parameter's), or with `played` the one
/// its automation lane plays at the playhead. `None` when what it names is gone.
fn value(p: &Project, scope: Scope, target: Target, played: bool) -> Option<f32> {
    let track = match scope {
        Scope::Track(t) => Some(p.tracks.get(t)?),
        Scope::Master => None,
    };
    let lane = |own: f32| {
        match (track, auto_target(target)) {
            (Some(t), Some(a)) if played => t.auto.played(a, p.position_beats),
            _ => None,
        }
        .map_or((own, false), |v| (v, true))
    };
    Some(match target {
        Target::Volume => match track {
            Some(t) => lane(t.volume_db).0,
            None => lin_to_db(p.master_vol).clamp(MIN_DB, MAX_DB),
        },
        Target::Pan => lane(track?.pan).0,
        Target::Send(slot) => lane(track?.sends.get(usize::from(slot))?.level).0,
        Target::Fx { slot, kind, param } => {
            let ins = insert_of(p, scope, slot, kind, param)?;
            let own = if ins.hosted != 0 {
                crate::hosted_plugins::param(ins.hosted, usize::from(param))
            } else {
                *ins.params.get(usize::from(param))?
            };
            lane(own).0
        }
        Target::Dial { instrument, dial } => dial_value(track?, instrument, dial)?,
    })
}

/// The position (0..=1) of `v`, in the target's units, along its range.
fn to_norm(p: &Project, scope: Scope, target: Target, v: f32) -> f32 {
    match target {
        Target::Volume => db_norm(v),
        Target::Pan => (v + 1.0) / 2.0,
        Target::Send(_) => v,
        Target::Fx { slot, kind, param } => insert_of(p, scope, slot, kind, param)
            .and_then(|i| fx_info(i, param))
            .map_or(v, |info| info.to_norm(v)),
        Target::Dial { instrument, dial } => instrument
            .dial_info(usize::from(dial))
            .map_or(0.0, |info| info.to_norm(v)),
    }
    .clamp(0.0, 1.0)
}

/// The inverse of [`to_norm`].
fn from_norm(p: &Project, scope: Scope, target: Target, n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    match target {
        Target::Volume => norm_db(n),
        Target::Pan => n * 2.0 - 1.0,
        Target::Send(_) => n,
        Target::Fx { slot, kind, param } => insert_of(p, scope, slot, kind, param)
            .and_then(|i| fx_info(i, param))
            .map_or(n, |info| info.from_norm(n)),
        Target::Dial { instrument, dial } => {
            let stepped = instrument == Instrument::Deepwater
                && DEEPWATER_PARAMS
                    .get(usize::from(dial))
                    .is_some_and(|d| d.stepped);
            let v = instrument
                .dial_info(usize::from(dial))
                .map_or(0.0, |info| info.from_norm(n));
            if stepped {
                v.round()
            } else {
                v
            }
        }
    }
}

/// The position of the target as it sounds now; `None` when what it names is gone.
pub fn read(p: &Project, scope: Scope, target: Target) -> Option<f32> {
    let v = value(p, scope, target, true)?;
    Some(to_norm(p, scope, target, v))
}

/// The position of the control itself, whatever automation plays.
pub fn read_own(p: &Project, scope: Scope, target: Target) -> Option<f32> {
    let v = value(p, scope, target, false)?;
    Some(to_norm(p, scope, target, v))
}

/// Whether the user can move the target (not while its lane plays in Read mode).
pub fn editable(p: &Project, scope: Scope, target: Target) -> bool {
    match (scope, auto_target(target)) {
        (Scope::Track(t), Some(a)) => p.tracks.get(t).is_some_and(|t| automation::editable(t, a)),
        _ => true,
    }
}

/// Moves the target to position `n`, writing automation as the strip's own controls do.
pub fn write(p: &mut Project, scope: Scope, target: Target, n: f32) {
    if value(p, scope, target, false).is_none() || !editable(p, scope, target) {
        return;
    }
    let v = from_norm(p, scope, target, n);
    match scope {
        Scope::Track(t) => {
            let Some(track) = p.tracks.get_mut(t) else {
                return;
            };
            if let Some(a) = auto_target(target) {
                automation::moved(track, a, v);
            } else if let Target::Dial { instrument, dial } = target {
                let d = usize::from(dial);
                let slot = match instrument {
                    Instrument::EPiano => track.epiano.as_mut().and_then(|e| e.params.get_mut(d)),
                    Instrument::Sampler => track.sampler.as_mut().and_then(|s| s.params.get_mut(d)),
                    Instrument::Deepwater => {
                        track.deepwater.as_mut().and_then(|w| w.params.get_mut(d))
                    }
                };
                if let Some(slot) = slot {
                    *slot = v;
                }
            }
        }
        Scope::Master => match target {
            Target::Volume => {
                p.master_vol = if n <= 0.0 {
                    0.0
                } else {
                    10f32.powf(v / 20.0).min(2.0)
                };
            }
            Target::Fx { slot, param, .. } => {
                if let Some(ins) = p.master_inserts.get_mut(usize::from(slot)) {
                    if ins.hosted != 0 {
                        crate::hosted_plugins::set_param(ins.hosted, usize::from(param), v);
                    } else if let Some(x) = ins.params.get_mut(usize::from(param)) {
                        *x = v;
                    }
                }
            }
            _ => {}
        },
    }
}

/// The user let go of the knob that moved the target.
pub fn release(p: &mut Project, scope: Scope, target: Target) {
    let (beat, playing) = (p.position_beats, p.playing);
    if let (Scope::Track(t), Some(a)) = (scope, auto_target(target)) {
        if let Some(track) = p.tracks.get_mut(t) {
            automation::released(track, a, beat, playing);
        }
    }
}

/// The position of the target's start value.
pub fn default_norm(p: &Project, scope: Scope, target: Target) -> f32 {
    match target {
        Target::Volume => db_norm(0.0),
        Target::Pan => 0.5,
        Target::Send(_) => 0.0,
        Target::Fx { slot, kind, param } => {
            let ins = insert_of(p, scope, slot, kind, param);
            match ins.and_then(|i| fx_info(i, param)) {
                Some(info) => info.to_norm(info.default),
                None => ins
                    .and_then(|i| i.plugin)
                    .map(crate::plugins::default_params)
                    .and_then(|d| d.get(usize::from(param)).copied())
                    .unwrap_or(0.5),
            }
        }
        Target::Dial { instrument, dial } => instrument
            .dial_info(usize::from(dial))
            .map_or(0.0, |info| info.to_norm(info.default)),
    }
}

/// The name of a target: what it belongs to and which parameter of it.
pub fn label(p: &Project, scope: Scope, target: Target) -> (String, String) {
    let strip = || tr("Channel Strip").to_string();
    match target {
        Target::Volume => (strip(), tr("Volume").to_string()),
        Target::Pan => (strip(), tr("Pan").to_string()),
        Target::Send(slot) => {
            let bus = match scope {
                Scope::Track(t) => p
                    .tracks
                    .get(t)
                    .and_then(|t| t.sends.get(usize::from(slot)))
                    .and_then(|s| s.bus),
                Scope::Master => None,
            };
            let name = match bus {
                Some(bus) => trf("Send to Bus {}", &[&bus]),
                None => trf("Send {}", &[&(slot + 1)]),
            };
            (strip(), name)
        }
        Target::Fx { slot, kind, param } => {
            let Some(ins) = insert_of(p, scope, slot, kind, param) else {
                return (kind.name().to_string(), tr("Missing").to_string());
            };
            let k = usize::from(param);
            let name = if ins.hosted != 0 {
                crate::hosted_plugins::param_name(ins.hosted, k)
            } else if let Some(info) = ins.plugin.and_then(crate::plugins::info) {
                info.controls
                    .get(k)
                    .map_or_else(String::new, |c| c.name.clone())
            } else {
                ins.kind
                    .params()
                    .get(k)
                    .map_or_else(String::new, |i| i.name.to_string())
            };
            (effect_name(ins), name)
        }
        Target::Dial { instrument, dial } => (
            instrument.name().to_string(),
            instrument
                .dial_info(usize::from(dial))
                .map_or_else(String::new, |i| i.name.to_string()),
        ),
    }
}

/// The value of a target as text.
pub fn value_text(p: &Project, scope: Scope, target: Target) -> String {
    let Some(v) = value(p, scope, target, true) else {
        return "—".into();
    };
    match target {
        Target::Volume => format!("{v:.1} dB"),
        Target::Pan => {
            let pan = (v * 64.0).round() as i32;
            match pan {
                0 => "C".into(),
                p if p < 0 => format!("L {}", -p),
                p => format!("R {p}"),
            }
        }
        Target::Send(_) => format!("{:.0} %", v * 100.0),
        Target::Fx { slot, kind, param } => {
            let Some(ins) = insert_of(p, scope, slot, kind, param) else {
                return "—".into();
            };
            if let Some(info) = fx_info(ins, param) {
                crate::fx_ui::param_text(kind, info, v)
            } else if let Some(c) = ins
                .plugin
                .and_then(crate::plugins::info)
                .and_then(|i| i.controls.get(usize::from(param)).cloned())
            {
                c.text(c.clamp(c.at_norm(v)))
            } else {
                format!("{:.0} %", v * 100.0)
            }
        }
        Target::Dial { instrument, dial } => {
            let unit = instrument
                .dial_info(usize::from(dial))
                .map_or("", |i| i.unit);
            let digits = if v.abs() >= 100.0 {
                0
            } else if v.abs() >= 10.0 {
                1
            } else {
                2
            };
            format!("{v:.digits$} {unit}").trim_end().to_string()
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{AutoMode, EPianoUse, SendSlot, TrackKind};

    /// A project with an Electric Piano track that has effects and a send.
    pub(crate) fn piano() -> (Project, Scope) {
        let mut p = Project::demo();
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].epiano = Some(EPianoUse::default());
        p.tracks[t].inserts = vec![Insert::new(FxKind::Compressor), Insert::new(FxKind::Reverb)];
        p.tracks[t].sends = vec![SendSlot {
            bus: Some(1),
            level: 0.5,
            pre: false,
            tap: Default::default(),
        }];
        (p, Scope::Track(t))
    }

    #[test]
    fn every_target_reads_back_what_was_written() {
        let (mut p, scope) = piano();
        for target in available(&p, scope) {
            for n in [0.0, 1.0] {
                write(&mut p, scope, target, n);
                let got = read(&p, scope, target).unwrap();
                assert!((got - n).abs() < 1e-3, "{target:?} {n} read {got}");
                let (from, name) = label(&p, scope, target);
                assert!(!from.is_empty() && !name.is_empty(), "{target:?}");
                assert!(!value_text(&p, scope, target).is_empty());
            }
        }
        for target in available(&p, Scope::Master) {
            write(&mut p, Scope::Master, target, 1.0);
            assert!(read(&p, Scope::Master, target).unwrap() > 0.99);
        }
        write(&mut p, Scope::Master, Target::Volume, 0.0);
        assert_eq!(p.master_vol, 0.0);
    }

    #[test]
    fn a_mapping_to_a_removed_effect_moves_nothing() {
        let (mut p, scope) = piano();
        let Scope::Track(t) = scope else { return };
        let target = Target::Fx {
            slot: 1,
            kind: FxKind::Reverb,
            param: 0,
        };
        assert!(read(&p, scope, target).is_some());
        p.tracks[t].inserts.truncate(1);
        assert!(read(&p, scope, target).is_none());
        p.tracks[t].inserts.push(Insert::new(FxKind::Limiter));
        let before = p.tracks[t].inserts[1].params;
        write(&mut p, scope, target, 1.0);
        assert_eq!(p.tracks[t].inserts[1].params, before);
    }

    #[test]
    fn a_lane_in_read_mode_holds_the_control_and_is_shown() {
        let (mut p, scope) = piano();
        let Scope::Track(t) = scope else { return };
        p.tracks[t].auto.set_point(AutoTarget::Volume, 0.0, -30.0);
        p.tracks[t].auto.mode = AutoMode::Read;
        assert!(!editable(&p, scope, Target::Volume));
        assert!((read(&p, scope, Target::Volume).unwrap() - db_norm(-30.0)).abs() < 1e-3);
        let before = p.tracks[t].volume_db;
        write(&mut p, scope, Target::Volume, 1.0);
        assert_eq!(p.tracks[t].volume_db, before);
    }
}
