//! The inspector left of the roll: the region, Time Quantize, Scale Quantize, Velocity and
//! what the lane under the notes shows.

use gpui::{div, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::note_edit::{GRIDS, MODES, ROOTS};
use prowave_studio::piano_lane::{self, LaneParam};
use prowave_studio::piano_quantize::Slide;
use prowave_studio::piano_roll::edit;
use prowave_ui_kit::{dp, Button, ButtonLook, DpStyled, Icon, MenuButton, Slider, Taper};

use super::super::choices::{say, Choice};
use super::super::controls::Param;
use super::super::Look;
use super::{view_of, PianoMenu, Surface};

/// The inspector's width in a window `width` points wide.
pub(super) fn width(look: &Look) -> f32 {
    if look.layout.main_w >= 900.0 {
        look.m.piano_inspector_w
    } else {
        190.0
    }
}

pub(super) fn inspector(look: &Look, surface: Surface, at: (usize, usize)) -> Div {
    let t = look.theme;
    let width = width(look);
    let inner = width - 20.0;
    div()
        .debug_selector(|| "piano-inspector".to_string())
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(width))
        .min_h_0()
        .bg(t.inspector)
        .border_r_dp(1.0)
        .border_color(t.split)
        .child(header(look, at))
        .child(
            div()
                .id("piano-inspector-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap(dp(2.0))
                .px(dp(10.0))
                .pb(dp(4.0))
                .child(time_quantize(look, surface, inner))
                .child(rule(look))
                .child(scale_quantize(look, surface, inner))
                .child(rule(look))
                .child(velocity(look, surface, at, inner))
                .child(
                    div()
                        .debug_selector(|| "notes-hint".to_string())
                        .text_color(t.text_dim)
                        .text_size(dp(10.0))
                        .child(say("Click: add · Drag: select · Del/Right-click: delete")),
                ),
        )
        .child(lane(look, surface, at, inner))
}

fn rule(look: &Look) -> Div {
    div()
        .flex_shrink_0()
        .h(dp(1.0))
        .my(dp(2.0))
        .bg(look.theme.split)
}

/// The region's name and track, as Logic's MIDI region inspector heads it.
fn header(look: &Look, (t, r): (usize, usize)) -> Div {
    let p = look.project();
    let name = p.tracks[t].regions[r].name.clone();
    let track = trf("on Track {}", &[&p.tracks[t].name]);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .px(dp(10.0))
        .h(dp(36.0))
        .border_b_dp(1.0)
        .border_color(look.theme.split)
        .child(prowave_ui_kit::icon(
            Icon::Keyboard,
            20.0,
            look.theme.meter_green,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .debug_selector(|| "piano-region-name".to_string())
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(name),
                )
                .child(
                    div()
                        .text_color(look.theme.text_dim)
                        .text_size(dp(10.0))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(track),
                ),
        )
}

/// A slider on one line, as Logic's inspector has it: its name, the track and the figure.
fn row(look: &Look, label: &str, value: String, slider: Slider, inner: f32) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(dp(18.0))
        .child(
            div()
                .w(dp(NAME_W))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_color(look.theme.text_dim)
                .child(say(label)),
        )
        .child(slider.width(inner - NAME_W - FIGURE_W))
        .child(div().flex().justify_end().w(dp(FIGURE_W)).child(value))
}

const NAME_W: f32 = 58.0;
const FIGURE_W: f32 = 30.0;

/// The square "Q" button that applies a quantize.
fn q_button(look: &Look, id: &'static str, surface: Surface, pick: super::Pick, on: bool) -> Div {
    let button = Button::new(id)
        .text("Q")
        .width(26.0)
        .disabled(!on)
        .on_click(look.on_shell(move |shell, window, cx| {
            shell.piano_pick(surface, pick, window, cx);
        }));
    div().flex_shrink_0().child(button)
}

fn time_quantize(look: &Look, surface: Surface, inner: f32) -> Div {
    let v = view_of(look.view(), surface);
    let grooves = &look.project().groove_templates;
    let grid = v.quantize.groove.and_then(|i| grooves.get(i)).map_or_else(
        || tr(GRIDS[v.quantize.grid.min(GRIDS.len() - 1)].0).to_string(),
        |g| g.name.clone(),
    );
    let shell = look.shell.clone();
    let choose = MenuButton::pop_up("quantize", grid)
        .width(inner - 32.0)
        .label(say("Quantize"))
        .on_open(move |target, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_piano_menu(surface, PianoMenu::Grid, target, window, cx);
            });
        });
    let flam = v.extras.flam_ticks;
    let sliders = Slide::shown(&v.quantize).iter().map(|&slide| {
        let text = slide.text(&v.quantize, flam);
        let at = slide.position(&v.quantize, flam).clamp(0.0, 1.0);
        let id = match slide {
            Slide::Strength => "q-strength",
            Slide::Swing => "q-swing",
            Slide::Flam => "q-flam",
            Slide::Range => "q-range",
            Slide::Velocity => "q-velocity",
            Slide::Length => "q-length",
        };
        let slider = Slider::new(id, at, Taper::linear(0.0, 1.0))
            .label(slide.label())
            .on_edit(look.edit(Param::PianoQuantize(surface, slide)));
        row(look, slide.label(), text, slider, inner)
    });
    div()
        .flex()
        .flex_col()
        .gap(dp(2.0))
        .pt(dp(4.0))
        .child(
            div()
                .text_color(look.theme.text_dim)
                .child(say("Time Quantize (classic)")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(choose)
                .child(q_button(
                    look,
                    "q-time",
                    surface,
                    super::Pick::Quantize,
                    true,
                )),
        )
        .children(sliders)
}

fn scale_quantize(look: &Look, surface: Surface, inner: f32) -> Div {
    let v = view_of(look.view(), surface);
    let root = v.scale_root.is_some();
    let root_name = v
        .scale_root
        .map_or(tr("Off"), |r| ROOTS[usize::from(r % 12)]);
    let mode_name = tr(MODES[v.scale_mode.min(MODES.len() - 1)].0);
    let choose = |id: &'static str, choice: Choice, width: f32, value: &str| {
        let shell = look.shell.clone();
        let label = match choice {
            Choice::Scale => "Scale",
            _ => "Mode",
        };
        MenuButton::pop_up(id, value.to_string())
            .width(width)
            .label(say(label))
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_surface_choice(surface, choice, target, window, cx);
                });
            })
    };
    div()
        .flex()
        .flex_col()
        .gap(dp(4.0))
        .child(
            div()
                .text_color(look.theme.text_dim)
                .child(say("Scale Quantize")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(choose("scale", Choice::Scale, 56.0, root_name))
                .child(choose("mode", Choice::Mode, inner - 56.0 - 34.0, mode_name))
                .child(q_button(
                    look,
                    "q-scale",
                    surface,
                    super::Pick::ScaleQuantize,
                    root,
                )),
        )
}

fn velocity(look: &Look, surface: Surface, (t, r): (usize, usize), inner: f32) -> Div {
    let v = view_of(look.view(), surface);
    let notes = &look.project().tracks[t].regions[r].notes;
    let value = edit::shown_velocity(&look.view().piano.selected, v.new_velocity, notes);
    let at = (value / 127.0).clamp(0.0, 1.0);
    let slider = Slider::new("velocity", at, Taper::linear(0.0, 1.0))
        .label(say("Velocity"))
        .format(super::super::texts::velocity)
        .on_edit(look.edit(Param::PianoVelocity(surface)));
    let figure = format!("{}", value.round() as i32);
    row(look, "Velocity", figure, slider, inner)
}

/// Automation/MIDI: what the lane under the notes shows.
fn lane(look: &Look, surface: Surface, (t, r): (usize, usize), inner: f32) -> Div {
    let v = view_of(look.view(), surface);
    let used = piano_lane::used(&look.project().tracks[t].regions[r].controls);
    let param = v.lane.param;
    let mut name = piano_lane::name(param);
    if matches!(param, LaneParam::Control(n) if used[usize::from(n)]) {
        name = format!("• {name}");
    }
    let shell = look.shell.clone();
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .px(dp(10.0))
        .py(dp(6.0))
        .border_t_dp(1.0)
        .border_color(look.theme.split)
        .child(
            div()
                .text_color(look.theme.text_dim)
                .child(say("Automation/MIDI")),
        )
        .child(
            div()
                .flex()
                .gap(dp(4.0))
                .child(
                    Button::new("lane-power")
                        .icon(Icon::Power, 11.0)
                        .width(26.0)
                        .on(true)
                        .label(say("Automation/MIDI")),
                )
                .child(
                    Button::new("lane-region")
                        .look(ButtonLook::Plain)
                        .text(say("Region"))
                        .width(inner - 30.0)
                        .on(true),
                ),
        )
        .child(
            MenuButton::pop_up("lane-param", name)
                .width(inner)
                .label(say("Automation/MIDI"))
                .on_open(move |target, window, cx| {
                    shell.update(cx, |shell, cx| {
                        shell.open_piano_menu(surface, PianoMenu::Lane, target, window, cx);
                    });
                }),
        )
}
