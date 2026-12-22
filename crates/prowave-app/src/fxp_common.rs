//! What the faces of the effects crate's effects share: a control for any parameter (knob,
//! switch, list, side chain), automatable like the other effect windows', and the values'
//! wording.

use crate::automation;
use crate::fx_ui::Edit;
use crate::i18n::{tr, trf};
use crate::model::{AutoTarget, Insert, Track};
use egui::{vec2, Align, Color32, Layout, RichText, Ui};
use prowave_engine::{FxKind, ParamInfo};

/// The names of the choices of parameter `info` of `kind`, for a switch or a list.
pub(crate) fn choices(kind: FxKind, info: &ParamInfo) -> Option<&'static [&'static str]> {
    let index = kind.params().iter().position(|q| q.name == info.name)?;
    kind.ext()?.choices(index)
}

fn name_of(choice: &str) -> String {
    match choice {
        "Off" => tr("Off").to_string(),
        "On" => tr("On").to_string(),
        other => other.to_string(),
    }
}

/// The wording of a value of one of the effects crate's parameters; `None` for any other, or
/// when the plain number with its unit says it best.
pub(crate) fn value_text(kind: FxKind, info: &ParamInfo, v: f32) -> Option<String> {
    if info.name == "Side Chain" {
        let bus = v.round().max(0.0) as u32;
        return Some(match bus {
            0 => tr("Off").to_string(),
            n => trf("Bus {}", &[&n]),
        });
    }
    kind.ext()?;
    if let Some(names) = choices(kind, info) {
        let at = (v.round().max(0.0) as usize).min(names.len().saturating_sub(1));
        return names.get(at).map(|n| name_of(n));
    }
    if matches!(info.name, "Voices" | "Feedback Tap") {
        return Some(format!("{v:.0}"));
    }
    if info.unit == "Hz" && v.abs() >= 1_000.0 {
        return Some(format!("{:.2} kHz", v / 1_000.0));
    }
    None
}

/// The controls of one effect window for one frame: they read the insert and collect what
/// the user moved.
pub(crate) struct Ctl<'a> {
    pub(crate) insert: Insert,
    pub(crate) track: &'a Track,
    pub(crate) slot: usize,
    pub(crate) beat: f64,
    pub(crate) accent: Color32,
    pub(crate) edits: Vec<Edit>,
}

impl<'a> Ctl<'a> {
    pub(crate) fn new(
        insert: &Insert,
        track: &'a Track,
        slot: usize,
        beat: f64,
        accent: Color32,
    ) -> Self {
        Self {
            insert: *insert,
            track,
            slot,
            beat,
            accent,
            edits: Vec::new(),
        }
    }

    /// The effect's bank (see [`crate::fx_banks`]).
    pub(crate) fn bank(&self) -> Vec<f32> {
        crate::fx_banks::of(self.insert.kind, self.insert.bank)
    }

    pub(crate) fn set_bank(&mut self, bank: &[f32]) {
        if bank != self.bank() {
            self.insert.bank = Some(crate::fx_banks::intern(bank));
        }
    }

    pub(crate) fn info(&self, param: usize) -> &'static ParamInfo {
        &self.insert.kind.params()[param]
    }

    fn target(&self, param: usize) -> AutoTarget {
        AutoTarget::Fx {
            slot: self.slot as u8,
            param: param as u8,
        }
    }

    /// What the control shows: its lane's value while the strip plays one, else the setting.
    pub(crate) fn value(&self, param: usize) -> f32 {
        let info = self.info(param);
        self.track
            .auto
            .played(self.target(param), self.beat)
            .map_or(self.insert.params[param], |n| info.from_norm(n))
    }

    /// Whether the user may move the control now.
    pub(crate) fn free(&self, param: usize) -> bool {
        let target = self.target(param);
        self.track.auto.played(target, self.beat).is_none()
            && automation::editable(self.track, target)
    }

    /// Records that the user set `param`; `ended` when the gesture is over.
    pub(crate) fn set(&mut self, param: usize, value: f32, ended: bool) {
        let info = self.info(param);
        self.edits.push(Edit {
            param,
            value: value.clamp(info.min, info.max),
            ended,
        });
    }

    pub(crate) fn knob(&mut self, ui: &mut Ui, param: usize) {
        let info = self.info(param);
        let value = self.value(param);
        let locked = !self.free(param);
        let automated = !self.track.auto.lane(self.target(param)).is_empty();
        let change = crate::fx_ui::param_knob(
            ui,
            info,
            value,
            locked,
            automated,
            self.accent,
            self.insert.kind,
            None,
        );
        if let Some((v, ended)) = change {
            self.set(param, v, ended);
        }
    }

    /// A list of the parameter's choices.
    pub(crate) fn choice(&mut self, ui: &mut Ui, param: usize) {
        let info = self.info(param);
        let kind = self.insert.kind;
        let names: Vec<String> = match choices(kind, info) {
            Some(names) => names.iter().map(|n| name_of(n)).collect(),
            // The side chain: no bus, or one of the buses.
            None => (info.min as u32..=info.max as u32)
                .map(|i| value_text(kind, info, i as f32).unwrap_or_else(|| i.to_string()))
                .collect(),
        };
        let current = (self.value(param) - info.min).round().max(0.0) as usize;
        let current = current.min(names.len().saturating_sub(1));
        let mut picked = None;
        ui.add_enabled_ui(self.free(param), |ui| {
            egui::ComboBox::from_id_salt(("fxp_choice", self.slot, param))
                .width(120.0)
                .selected_text(names[current].as_str())
                .show_ui(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        if ui.selectable_label(i == current, name.as_str()).clicked() {
                            picked = Some(i);
                        }
                    }
                });
        });
        if let Some(i) = picked.filter(|i| *i != current) {
            self.set(param, info.min + i as f32, true);
        }
    }

    /// An on/off switch with the parameter's name.
    pub(crate) fn toggle(&mut self, ui: &mut Ui, param: usize) {
        let name = self.info(param).name;
        let mut on = self.value(param) >= 0.5;
        let free = self.free(param);
        if ui
            .add_enabled(free, egui::Checkbox::new(&mut on, name))
            .changed()
        {
            self.set(param, f32::from(u8::from(on)), true);
        }
    }

    /// A horizontal slider over the parameter's range.
    pub(crate) fn slider(&mut self, ui: &mut Ui, param: usize) {
        let info = self.info(param);
        let kind = self.insert.kind;
        let mut value = self.value(param);
        let response = ui.add_enabled(
            self.free(param),
            egui::Slider::new(&mut value, info.min..=info.max)
                .show_value(false)
                .logarithmic(info.log),
        );
        ui.label(crate::fx_ui::param_text(kind, info, value));
        if response.changed() {
            self.set(param, value, !response.dragged());
        } else if response.drag_stopped() {
            self.set(param, value, true);
        }
    }

    /// The control that suits the parameter: a switch, a list or a knob. Switches and lists
    /// sit in a cell as wide as a knob's so the rows stay even.
    pub(crate) fn control(&mut self, ui: &mut Ui, param: usize) {
        let info = self.info(param);
        let names = choices(self.insert.kind, info);
        let list = info.name == "Side Chain" || names.is_some_and(|n| n != ["Off", "On"]);
        let switch = names.is_some_and(|n| n == ["Off", "On"]);
        if !list && !switch {
            self.knob(ui, param);
            return;
        }
        let width = if switch { 94.0 } else { 134.0 };
        ui.allocate_ui_with_layout(vec2(width, 74.0), Layout::top_down(Align::Center), |ui| {
            ui.add_space(14.0);
            if switch {
                self.toggle(ui, param);
            } else {
                ui.label(RichText::new(info.name).size(9.5));
                self.choice(ui, param);
            }
        });
    }
}

/// A small knob for a setting outside the parameters (a tap's, a pedal's): `norm` is its
/// position (0..=1), drag up and down to turn it. Returns the new position.
pub(crate) fn mini_knob(ui: &mut Ui, norm: f32, radius: f32) -> Option<f32> {
    let side = radius * 2.0 + 4.0;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), egui::Sense::click_and_drag());
    crate::widgets::draw_knob(ui.painter(), rect.center(), radius, norm * 2.0 - 1.0);
    let delta = response.drag_delta().y;
    (response.dragged() && delta != 0.0).then(|| (norm - delta * 0.006).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(kind: FxKind, param: usize, v: f32) -> Option<String> {
        value_text(kind, &kind.params()[param], v)
    }

    #[test]
    fn values_have_the_right_words() {
        assert_eq!(text(FxKind::Amp, 0, 3.0).as_deref(), Some("Plexi Lead"));
        assert_eq!(text(FxKind::DelayDesigner, 3, 12.0).as_deref(), Some("12"));
        assert_eq!(text(FxKind::Compressor, 8, 0.0).as_deref(), Some("Off"));
        assert_eq!(text(FxKind::Compressor, 8, 4.0).as_deref(), Some("Bus 4"));
        assert_eq!(text(FxKind::Compressor, 0, -12.0), None);
        assert_eq!(text(FxKind::Reverb, 0, 1.0), None);
    }
}
