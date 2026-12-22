//! Automation of a hosted instrument's parameters (Logic: the instrument's parameters in the
//! track's automation menu): their lanes, their names, and which lane a slider of a plug-in's
//! parameter list writes.

use crate::hosted_plugins as plugins;
use crate::i18n::tr;
use crate::model::{AutoPoint, AutoTarget, Automation, Track};
use egui::Ui;

/// A lane names its parameter in one byte: a plug-in's first 256 can be automated.
pub(crate) const MAX_PARAMS: usize = 256;

/// The automation of one parameter of the track's instrument: its number and the points, whose
/// values are positions 0..=1 along the parameter's range.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct InstrumentLane {
    pub param: u8,
    pub points: Vec<AutoPoint>,
}

/// The points of `param`'s lane, made if it had none (see [`Automation::lane_mut`]).
pub(crate) fn lane_mut(lanes: &mut Vec<InstrumentLane>, param: u8) -> &mut Vec<AutoPoint> {
    let at = match lanes.iter().position(|l| l.param == param) {
        Some(at) => at,
        None => {
            lanes.push(InstrumentLane {
                param,
                points: Vec::new(),
            });
            lanes.len() - 1
        }
    };
    &mut lanes[at].points
}

impl Automation {
    /// The instrument was taken away or another picked: its parameters' lanes go.
    pub(crate) fn instrument_removed(&mut self) {
        self.instrument.clear();
        self.last = None;
        if matches!(self.held, Some(AutoTarget::Instrument { .. })) {
            self.held = None;
        }
        if matches!(self.shown, AutoTarget::Instrument { .. }) {
            self.shown = AutoTarget::Volume;
        }
    }
}

/// Which lanes the sliders of a plug-in's parameter list write.
#[derive(Clone, Copy)]
pub(crate) enum Lanes<'a> {
    /// None: the sliders only set the plug-in (the Stereo Out has no automation).
    None,
    /// Those of the effect in this slot of the strip.
    Effect(&'a Track, usize),
    /// Those of the strip's instrument.
    Instrument(&'a Track),
}

impl<'a> Lanes<'a> {
    /// The lane of parameter `index`, when it has one.
    pub(crate) fn of(self, index: usize) -> Option<(&'a Track, AutoTarget)> {
        let param = u8::try_from(index).ok()?;
        match self {
            Lanes::None => None,
            Lanes::Effect(t, slot) => Some((
                t,
                AutoTarget::Fx {
                    slot: slot as u8,
                    param,
                },
            )),
            Lanes::Instrument(t) => Some((t, AutoTarget::Instrument { param })),
        }
    }
}

/// Where parameter `param` of the track's instrument is.
pub(crate) fn current(t: &Track, param: u8) -> f32 {
    plugins::param(t.hosted_instrument, usize::from(param))
}

/// Moves parameter `param` of the track's instrument.
pub(crate) fn set(t: &Track, param: u8, value: f32) {
    plugins::set_param(t.hosted_instrument, usize::from(param), value);
}

/// "Synth · Cutoff" ("?" when the track plays no plug-in).
pub(crate) fn label(t: &Track, param: u8) -> String {
    match plugins::info(t.hosted_instrument) {
        Some(info) => {
            let name = plugins::param_name(t.hosted_instrument, usize::from(param));
            format!("{} · {name}", info.name)
        }
        None => "?".to_string(),
    }
}

/// The lanes the track's instrument can have.
pub(crate) fn targets(t: &Track) -> impl Iterator<Item = AutoTarget> {
    let count = plugins::param_count(t.hosted_instrument).min(MAX_PARAMS);
    (0..count).map(|k| AutoTarget::Instrument { param: k as u8 })
}

/// The instrument's submenu in a lane's list of what it can show: its parameters.
pub(crate) fn menu(ui: &mut Ui, t: &Track, pick: &mut Option<AutoTarget>) {
    let Some(info) = plugins::info(t.hosted_instrument) else {
        return;
    };
    let all: Vec<AutoTarget> = targets(t).collect();
    if all.is_empty() {
        return;
    }
    ui.menu_button(info.name, |ui| {
        ui.weak(tr("Controls"));
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(320.0).show_rows(
            ui,
            height,
            all.len(),
            |ui, rows| {
                for &target in all.get(rows).unwrap_or_default() {
                    let AutoTarget::Instrument { param } = target else {
                        continue;
                    };
                    let name = plugins::param_name(t.hosted_instrument, usize::from(param));
                    if ui.button(name).clicked() {
                        *pick = Some(target);
                        ui.close();
                    }
                }
            },
        );
    });
}
