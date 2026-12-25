//! How a face plugs in. A face is what a plug-in window shows of one kind of effect under the
//! header: a [`FaceDef`] says its size and draws it from a [`Face`], which reads the settings
//! as the automation plays them and wires each control to the parameter it moves. To give an
//! effect a face of its own, write its two functions in `faces` and name them in [`face_of`];
//! until then its window shows the Controls.
//!
//! A face only lays things out: the gestures, the undo steps, the automation, the header and
//! the window are the frame's.

use gpui::{
    div, AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window,
};
use prowave_document::fx_banks;
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_engine::{FxKind, ParamInfo, AMP_CABS, AMP_MODELS};
use prowave_studio::fx_curves::{Analyzer, FILTER_MODES};
use prowave_studio::fx_tap::Tap;
use prowave_studio::fx_ui::{self, Family};
use prowave_studio::fxp_common::{choices, name_of, sections, Values};
use prowave_ui_kit::{
    dp, tooltip, Button, ButtonLook, DragValue, Edit, Knob, MenuButton, Taper, TextField, Theme,
};

use super::memory::Memory;
use super::{faces, Act};
use crate::shell::{Param, Shell};

/// How tall the cell of a knob, switch or list is, and how wide a knob's.
pub(super) const CELL_H: f32 = 80.0;
pub(super) const CELL_W: f32 = 92.0;

/// The face of one kind of effect.
#[derive(Clone, Copy)]
pub(super) struct FaceDef {
    /// The size of the face in points for this insert.
    pub size: fn(&Insert) -> (f32, f32),
    pub draw: fn(&Face) -> AnyElement,
}

/// The face of `insert`'s kind. A hosted plug-in has none: its face is its own window.
pub(super) fn face_of(insert: &Insert) -> Option<FaceDef> {
    use FxKind as K;
    let face = |size, draw| Some(FaceDef { size, draw });
    match insert.kind {
        _ if insert.hosted != 0 => None,
        K::ChannelEq => face(faces::channel_eq::size, faces::channel_eq::draw),
        K::Compressor => face(faces::compressor::size, faces::compressor::draw),
        K::Reverb => face(faces::space_designer::size, faces::space_designer::draw),
        K::DelayDesigner => face(faces::delay_designer::size, faces::delay_designer::draw),
        K::Pedalboard => face(faces::pedalboard::size, faces::pedalboard::draw),
        K::MatchEq => face(faces::match_eq::size, faces::match_eq::draw),
        K::Delay => face(faces::tape_delay::size, faces::tape_delay::draw),
        K::Chorus => face(faces::chorus::size, faces::chorus::draw),
        K::FetComp => face(faces::hornet::size, faces::hornet::draw),
        K::VortexPulse => face(faces::vortex::size, faces::vortex::draw),
        K::Plumbline => face(faces::plumbline::size, faces::plumbline::draw),
        K::Amp => face(faces::amp::size, faces::amp::draw),
        kind if !sections(kind).is_empty() => face(faces::grouped::size, faces::grouped::draw),
        _ => face(faces::rack::size, faces::rack::draw),
    }
}

/// The names of the values of a parameter that is a list in a window and not in the effects
/// crate.
pub(super) fn named_choices(kind: FxKind, info: &ParamInfo) -> Option<Vec<String>> {
    let names: &[&str] = match (kind, info.name) {
        (FxKind::Amp, "Amp") => &AMP_MODELS,
        (FxKind::Amp, "Cabinet") => &AMP_CABS,
        (FxKind::Filter, "Mode") => &FILTER_MODES,
        _ => return None,
    };
    Some(names.iter().map(|n| n.to_string()).collect())
}

/// The accent of the family `kind` belongs to.
pub(super) fn accent(kind: FxKind, theme: &Theme) -> Rgba {
    match fx_ui::family(kind).0 {
        Family::Eq => theme.family_eq,
        Family::Dynamics => theme.family_dynamics,
        Family::Space => theme.family_space,
        Family::Time => theme.family_time,
        Family::Drive => theme.family_drive,
        Family::Filter => theme.family_filter,
        Family::Pitch => theme.family_pitch,
    }
}

/// What a face draws from.
pub(super) struct Face<'a> {
    pub shell: Entity<Shell>,
    pub theme: Theme,
    /// The window.
    pub key: u32,
    /// What the strip of the effect is called.
    pub strip: String,
    /// The effect's settings and its strip's automation, as the controls read them.
    pub values: Values<'a>,
    pub accent: Rgba,
    /// The gain reduction of the strip now, in dB.
    pub reduction: f32,
    /// The sound of the effect, for an analyzer.
    pub tap: &'a Tap,
    pub analyzer: Analyzer,
    /// The level going into the effect, linear.
    pub input: f32,
    /// What the face remembers of its effect.
    pub memory: Memory,
    /// The field a figure is typed in.
    pub field: Option<Entity<TextField>>,
}

impl Face<'_> {
    /// The settings kept in the effect's bank.
    pub fn bank(&self) -> Vec<f32> {
        let insert = self.values.insert;
        fx_banks::of(insert.kind, insert.bank)
    }

    /// A click that does something with the shell's window `key`.
    pub fn on_shell(
        &self,
        run: impl Fn(&mut Shell, u32, &mut Window, &mut Context<Shell>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        let (shell, key) = (self.shell.clone(), self.key);
        move |window, cx| shell.update(cx, |shell, cx| run(shell, key, window, cx))
    }

    /// A change of what the face remembers.
    pub fn remember(
        &self,
        change: impl Fn(&mut Memory) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        self.on_shell(move |shell, key, window, cx| shell.remember(key, &change, window, cx))
    }

    /// The gesture handler of a value control of something kept in the bank.
    pub fn bank_edit(
        &self,
        change: impl Fn(&mut Vec<f32>, f32) + 'static,
    ) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
        let (shell, key) = (self.shell.clone(), self.key);
        move |&edit, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.plugin_bank_edit(key, edit, &change, window, cx);
            });
        }
    }

    /// The name of a control of this window.
    pub fn id(&self, what: impl std::fmt::Display) -> SharedString {
        format!("fx{}-{what}", self.key).into()
    }

    pub fn info(&self, param: usize) -> &'static ParamInfo {
        self.values.info(param)
    }

    /// The gesture handler of a value control of `param`.
    pub fn edit(&self, param: usize) -> impl Fn(&Edit, &mut Window, &mut App) + 'static {
        let (shell, key) = (self.shell.clone(), self.key);
        move |&edit, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.edit(Param::Effect(key, param), edit, window, cx);
            });
        }
    }

    /// What a button does.
    pub fn act(&self, act: Act) -> impl Fn(&mut Window, &mut App) + 'static {
        let (shell, key) = (self.shell.clone(), self.key);
        move |window, cx| {
            let act = act.clone();
            shell.update(cx, |shell, cx| shell.plugin_act(key, act, window, cx));
        }
    }

    /// How a value of `param` reads.
    pub fn text(&self, param: usize, value: f32) -> String {
        fx_ui::param_text(self.values.insert.kind, self.info(param), value)
    }

    /// A knob of `param`, lit in the family's accent.
    pub fn knob(&self, param: usize) -> Knob {
        let info = self.info(param);
        let kind = self.values.insert.kind;
        let taper = Taper::mapped(|v| info.to_norm(v), |n| info.from_norm(n));
        Knob::new(
            self.id(format!("knob{param}")),
            self.values.value(param),
            taper,
        )
        .arc(self.accent)
        .default_value(info.default)
        .disabled(!self.values.free(param))
        .label(info.name)
        .format(move |v| fx_ui::param_text(kind, info, v))
        .on_edit(self.edit(param))
    }

    /// A knob with its name over it and its value under it.
    pub fn knob_cell(&self, param: usize) -> gpui::Div {
        let value = self.text(param, self.values.value(param));
        self.cell(
            self.info(param).name.into(),
            param,
            self.knob(param).into_any_element(),
            value,
        )
    }

    /// The cell of a control: its name, itself and its value, with a dot when automated.
    pub fn cell(
        &self,
        name: SharedString,
        param: usize,
        control: AnyElement,
        value: String,
    ) -> gpui::Div {
        let ink = |free| {
            if free {
                self.theme.text
            } else {
                self.theme.text_dim
            }
        };
        let free = self.values.free(param);
        let dot = self.values.automated(param).then(|| {
            div()
                .id(self.id(format!("auto{param}")))
                .debug_selector({
                    let name = self.id(format!("auto{param}"));
                    move || name.to_string()
                })
                .absolute()
                .top(dp(16.0))
                .left(dp(12.0))
                .size(dp(5.0))
                .rounded(dp(2.5))
                .bg(self.accent)
                .tooltip(tooltip(tr("Automated")))
        });
        // The dot is small: the name says it too.
        let heading = div()
            .id(self.id(format!("name{param}")))
            .debug_selector({
                let name = self.id(format!("name{param}"));
                move || name.to_string()
            })
            .h(dp(16.0))
            .text_size(dp(10.0))
            .text_color(self.theme.text_dim)
            .whitespace_nowrap()
            .child(name);
        let heading = match dot {
            Some(_) => heading.tooltip(tooltip(tr("Automated"))),
            None => heading,
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .w(dp(CELL_W))
            .h(dp(CELL_H))
            .child(heading)
            .child(control)
            .child(
                div()
                    .h(dp(14.0))
                    .text_size(dp(10.0))
                    .text_color(ink(free))
                    .whitespace_nowrap()
                    .child(value),
            )
            .children(dot)
    }

    /// The pop-up button of a parameter with a list of values.
    pub fn choice(&self, param: usize, width: f32) -> MenuButton {
        let info = self.info(param);
        let kind = self.values.insert.kind;
        let value = self.values.value(param);
        let at = (value - info.min).round().max(0.0) as usize;
        let text = match choices(kind, info) {
            Some(names) => names.get(at).map(|n| name_of(n)),
            None => named_choices(kind, info).and_then(|names| names.get(at).cloned()),
        };
        let text = text.unwrap_or_else(|| self.text(param, value));
        let (shell, key) = (self.shell.clone(), self.key);
        MenuButton::pop_up(self.id(format!("choice{param}")), text)
            .width(width)
            .label(info.name)
            .disabled(!self.values.free(param))
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_plugin_choice(key, param, target, window, cx);
                });
            })
    }

    /// An on/off switch with `name` on it.
    pub fn switch(&self, param: usize, name: SharedString) -> Button {
        let on = self.values.value(param) >= 0.5;
        let (shell, key) = (self.shell.clone(), self.key);
        Button::new(self.id(format!("switch{param}")))
            .look(ButtonLook::Face)
            .text(name)
            .width(CELL_W - 8.0)
            .on(on)
            .disabled(!self.values.free(param))
            .on_toggle(move |on, window, cx| {
                let act = Act::Set(param, f32::from(u8::from(on)));
                shell.update(cx, |shell, cx| shell.plugin_act(key, act, window, cx));
            })
    }

    /// The control that suits the parameter: a switch, a list or a knob.
    pub fn control(&self, param: usize) -> AnyElement {
        let info = self.info(param);
        let kind = self.values.insert.kind;
        let names = choices(kind, info);
        if names.is_some_and(|n| n == ["Off", "On"]) {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .w(dp(CELL_W))
                .h(dp(CELL_H))
                .child(self.switch(param, info.name.into()))
                .into_any_element();
        }
        if names.is_some() || named_choices(kind, info).is_some() {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(dp(4.0))
                .w(dp(134.0))
                .h(dp(CELL_H))
                .child(
                    div()
                        .text_size(dp(10.0))
                        .text_color(self.theme.text_dim)
                        .child(info.name),
                )
                .child(self.choice(param, 128.0))
                .into_any_element();
        }
        self.knob_cell(param).into_any_element()
    }

    /// The width in points [`Face::control`] takes.
    pub fn control_width(kind: FxKind, param: usize) -> f32 {
        let info = &kind.params()[param];
        match choices(kind, info) {
            Some(names) if names == ["Off", "On"] => CELL_W,
            Some(_) => 134.0,
            None if named_choices(kind, info).is_some() => 134.0,
            None => CELL_W,
        }
    }

    /// A box with the value of `param`: drag it up and down (Shift for fine steps), turn the
    /// wheel over it, or double-click it for the default.
    pub fn value_box(
        &self,
        param: usize,
        width: f32,
        text: impl Fn(&'static ParamInfo, f32) -> String + 'static,
    ) -> DragValue {
        let info = self.info(param);
        let taper = Taper::mapped(|v| info.to_norm(v), |n| info.from_norm(n));
        DragValue::new(
            self.id(format!("box{param}")),
            self.values.value(param),
            info.min,
            info.max,
            1.0,
        )
        // 0.6 % of the travel per point, as the knobs.
        .taper(taper, 1.0 / 0.006)
        .wheel()
        .default_value(info.default)
        .disabled(!self.values.free(param))
        .width(width)
        .label(info.name)
        .format(move |v| text(info, v))
        .on_edit(self.edit(param))
    }
}
