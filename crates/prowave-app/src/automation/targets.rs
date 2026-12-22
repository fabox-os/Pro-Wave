//! What each kind of lane moves: the control's value, the lane's name, its text and its
//! height in the editor.

use crate::i18n::{tr, trf};
use crate::mixer::{db_to_frac, frac_to_db};
use crate::model::{AutoTarget, Automation, Track};

/// The lanes every strip has: its fader, its pan knob and, for a placed track, its position.
pub(super) fn of_the_strip(t: &Track) -> Vec<AutoTarget> {
    let mut choices = vec![AutoTarget::Volume, AutoTarget::Pan];
    choices.extend(crate::atmos::lane_choices(t).map(|c| c.1));
    choices
}

/// The value of a control in its lane's units: dB, pan, or for an effect parameter its
/// position 0..=1 along its range.
pub(crate) fn current(t: &Track, target: AutoTarget) -> f32 {
    match target {
        AutoTarget::Volume => t.volume_db,
        AutoTarget::Pan => t.pan,
        AutoTarget::Fx { slot, param } => t
            .inserts
            .get(slot as usize)
            .and_then(|i| {
                if i.hosted != 0 {
                    // A hosted plug-in keeps its own settings, as positions 0..=1.
                    return Some(crate::hosted_plugins::param(i.hosted, param as usize));
                }
                let info = i.kind.params().get(param as usize)?;
                Some(info.to_norm(i.params[param as usize]))
            })
            .unwrap_or(0.0),
        AutoTarget::Send { slot } => t.sends.get(slot as usize).map_or(0.0, |s| s.level),
        AutoTarget::Instrument { param } => crate::instrument_automation::current(t, param),
        AutoTarget::Position { axis } => t.params.spatial.position[usize::from(axis).min(2)],
    }
}

/// A lane value in the control's own units (an effect parameter's position 0..=1 becomes
/// its value in dB, Hz, ms...).
pub fn natural(t: &Track, target: AutoTarget, v: f32) -> f32 {
    match target {
        AutoTarget::Fx { slot, param } => t
            .inserts
            .get(slot as usize)
            .and_then(|i| i.kind.params().get(param as usize))
            .map_or(v, |info| info.from_norm(v)),
        _ => v,
    }
}

/// Sets a control without any automation state changing.
pub(super) fn set_control(t: &mut Track, target: AutoTarget, value: f32) {
    match target {
        AutoTarget::Volume => t.volume_db = value.clamp(-60.0, 6.0),
        AutoTarget::Pan => t.pan = value.clamp(-1.0, 1.0),
        AutoTarget::Fx { slot, param } => {
            if let Some(ins) = t.inserts.get_mut(slot as usize) {
                if ins.hosted != 0 {
                    crate::hosted_plugins::set_param(ins.hosted, param as usize, value);
                } else if let Some(info) = ins.kind.params().get(param as usize) {
                    if value.is_finite() {
                        ins.params[param as usize] = value.clamp(info.min, info.max);
                    }
                }
            }
        }
        AutoTarget::Send { slot } => {
            if let Some(s) = t.sends.get_mut(slot as usize) {
                s.level = value.clamp(0.0, 1.0);
            }
        }
        AutoTarget::Instrument { param } => crate::instrument_automation::set(t, param, value),
        AutoTarget::Position { axis } => crate::atmos::set_axis(t, axis, value),
    }
}

/// The name of a lane: "Volume", "Pan", or the effect and its parameter ("?" when the effect
/// is not there any more).
pub fn lane_label(t: &Track, target: AutoTarget) -> String {
    match target {
        AutoTarget::Volume => tr("Volume").to_string(),
        AutoTarget::Pan => tr("Pan").to_string(),
        AutoTarget::Fx { slot, param } => {
            let hosted = t.inserts.get(slot as usize).filter(|i| i.hosted != 0);
            if let Some(i) = hosted {
                let param = crate::hosted_plugins::param_name(i.hosted, param as usize);
                return format!("{} · {param}", i.name());
            }
            match t
                .inserts
                .get(slot as usize)
                .and_then(|i| Some((i, i.kind.params().get(param as usize)?)))
            {
                Some((i, info)) => format!("{} · {}", i.name(), info.name),
                None => "?".to_string(),
            }
        }
        // A send slot that was taken away has no lane name any more.
        AutoTarget::Send { slot } => match t.sends.get(slot as usize).filter(|s| s.bus.is_some()) {
            Some(_) => trf("Send {}", &[&(slot as usize + 1)]),
            None => "?".to_string(),
        },
        AutoTarget::Instrument { param } => crate::instrument_automation::label(t, param),
        AutoTarget::Position { axis } => crate::atmos::axis_label(axis).to_string(),
    }
}

/// The text of a lane value: "-3.2 dB", "L 40" / "C" / "R 40" for the pan, an effect
/// parameter in its own units.
pub fn value_text(t: &Track, target: AutoTarget, v: f32) -> String {
    match target {
        AutoTarget::Volume => format!("{v:.1} dB"),
        AutoTarget::Pan => {
            let n = (v * 64.0).round() as i32;
            match n {
                0 => "C".into(),
                n if n < 0 => format!("L {}", -n),
                n => format!("R {n}"),
            }
        }
        AutoTarget::Fx { slot, param } => {
            let Some(info) = t
                .inserts
                .get(slot as usize)
                .and_then(|i| i.kind.params().get(param as usize))
            else {
                return format!("{v:.2}");
            };
            let x = info.from_norm(v);
            if info.unit.is_empty() {
                if info.max <= 1.0 {
                    format!("{:.0} %", x * 100.0)
                } else {
                    format!("{x:.2}")
                }
            } else if x.abs() >= 100.0 {
                format!("{x:.0} {}", info.unit)
            } else {
                format!("{x:.1} {}", info.unit)
            }
        }
        AutoTarget::Send { .. } => format!("{:.0} %", v.clamp(0.0, 1.0) * 100.0),
        AutoTarget::Instrument { .. } => format!("{v:.2}"),
        AutoTarget::Position { axis } => crate::atmos::axis_text(axis, v),
    }
}

/// 0 (bottom) to 1 (top) for a lane value.
pub(crate) fn frac_of(target: AutoTarget, v: f32) -> f32 {
    match target {
        AutoTarget::Volume => db_to_frac(v),
        AutoTarget::Pan => (v.clamp(-1.0, 1.0) + 1.0) / 2.0,
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
            v.clamp(0.0, 1.0)
        }
        AutoTarget::Position { .. } => {
            let (lo, hi) = Automation::range(target);
            ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
        }
    }
}

pub(crate) fn value_of(target: AutoTarget, f: f32) -> f32 {
    let (lo, hi) = Automation::range(target);
    match target {
        AutoTarget::Volume => frac_to_db(f).clamp(lo, hi),
        AutoTarget::Pan => (f.clamp(0.0, 1.0) * 2.0 - 1.0).clamp(lo, hi),
        AutoTarget::Fx { .. } | AutoTarget::Send { .. } | AutoTarget::Instrument { .. } => {
            f.clamp(lo, hi)
        }
        AutoTarget::Position { .. } => lo + f.clamp(0.0, 1.0) * (hi - lo),
    }
}
