//! The automation of a track from the project file.

use super::{is_hosted_doc, points_from_doc};

/// The automation of a track in a file, with every point made safe.
pub(super) fn automation_from_doc(t: &prowave_project::TrackDoc) -> crate::model::Automation {
    use crate::model::{AutoMode, AutoTarget, Automation};
    let mut a = Automation {
        trim: t.auto_trim,
        mode: AutoMode::ALL
            .into_iter()
            .find(|m| m.label() == t.auto_mode)
            .unwrap_or_default(),
        ..Automation::default()
    };
    a.volume = points_from_doc(AutoTarget::Volume, &t.auto_volume);
    a.pan = points_from_doc(AutoTarget::Pan, &t.auto_pan);
    for l in t.auto_fx.iter().take(MAX_FX_LANES) {
        // A hosted plug-in has more parameters than Pro Wave's own effects do.
        let hosted =
            t.fx.get(usize::from(l.slot))
                .is_some_and(|d| d.plugin.as_ref().is_some_and(is_hosted_doc));
        let known = usize::from(l.slot) < prowave_engine::MAX_INSERTS
            && (hosted || usize::from(l.param) < prowave_engine::MAX_FX_PARAMS);
        let target = AutoTarget::Fx {
            slot: l.slot,
            param: l.param,
        };
        if known && a.lane(target).is_empty() {
            let points = points_from_doc(target, &l.points);
            if !points.is_empty() {
                a.fx.push(crate::model::FxLane {
                    slot: l.slot,
                    param: l.param,
                    points,
                });
            }
        }
    }
    for l in t.auto_send.iter().take(crate::model::MAX_SENDS) {
        let target = AutoTarget::Send { slot: l.slot };
        if usize::from(l.slot) < crate::model::MAX_SENDS && a.lane(target).is_empty() {
            let points = points_from_doc(target, &l.points);
            if !points.is_empty() {
                a.sends.push(crate::model::SendLane {
                    slot: l.slot,
                    points,
                });
            }
        }
    }
    for l in t
        .auto_instrument
        .iter()
        .take(crate::instrument_automation::MAX_PARAMS)
    {
        let target = AutoTarget::Instrument { param: l.param };
        if t.instrument_plugin.is_some() && a.lane(target).is_empty() {
            let points = points_from_doc(target, &l.points);
            if !points.is_empty() {
                a.instrument.push(crate::model::InstrumentLane {
                    param: l.param,
                    points,
                });
            }
        }
    }
    a
}

/// Most effect lanes of one track a file may have (15 effects, 16 parameters each).
const MAX_FX_LANES: usize = prowave_engine::MAX_INSERTS * prowave_engine::MAX_FX_PARAMS;
