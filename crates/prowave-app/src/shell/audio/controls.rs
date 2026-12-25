//! The bars over the waveform: the views and the zoom; the gain, direction and trim; and Flex
//! Time's mode, its settings, Quantize and the transient markers.

use gpui::{div, Context, Div, InteractiveElement, IntoElement, ParentElement, Styled, Window};
use prowave_document::i18n::tr;
use prowave_document::model::{MAX_REGION_GAIN, MIN_REGION_GAIN};
use prowave_studio::audio_editor::flex_settings::{self, Setting};
use prowave_studio::audio_editor::{self, View, QUANTIZE_GRIDS};
use prowave_studio::flex_edit::{self, Command};
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, Button, DpStyled, DragValue, MenuButton, Slider, Target};

use super::super::choices::say;
use super::super::editors::{self, Surface};
use super::super::parts::caption;
use super::super::Look;
use super::name_of;
use crate::shell::Shell;

type At = (usize, usize);

/// A bar that wraps, so that nothing is cut off in a narrow window.
pub(super) fn bar(look: &Look, selector: gpui::SharedString) -> Div {
    div()
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .gap_x(dp(6.0))
        .gap_y(dp(4.0))
        .px(dp(8.0))
        .py(dp(4.0))
        .min_h(dp(look.m.toolbar_h))
        .bg(look.theme.toolbar)
        .border_b_dp(1.0)
        .border_color(look.theme.split)
}

pub(super) fn button(surface: Surface, name: &str, label: &str) -> Button {
    Button::new(name_of(surface, name))
        .text(say(label))
        .height(20.0)
        .min_width(24.0)
}

/// The region's name, the three views, Remove Flex Edits and the zoom.
pub(super) fn toolbar(look: &Look, surface: Surface, at: At) -> Div {
    let (p, s) = (look.project(), look.view());
    let (t, r) = at;
    let name = p.tracks[t].regions[r].name.clone();
    let views = [
        (View::Track, "view-track", "Track"),
        (View::FlexTime, "view-time", "Flex Time"),
        (View::FlexPitch, "view-pitch", "Flex Pitch"),
    ]
    .map(|(view, id, label)| {
        button(surface, id, label)
            .on(s.audio_editor.view == view)
            .on_click(look.act(move |session| {
                audio_editor::set_view(&mut session.project, &mut session.ui, at, view);
            }))
    });
    let remove = audio_editor::mode_of(p, t, r).is_some().then(|| {
        button(surface, "remove-flex", "Remove Flex Edits")
            .on_click(look.act(move |session| audio_editor::remove_flex(&mut session.ui, at)))
    });
    let shell = look.shell.clone();
    let zoom = Slider::new(
        name_of(surface, "zoom"),
        s.audio_editor.zoom,
        editors::zoom_taper(2000.0),
    )
    .width(90.0)
    .label(say("Horizontal Zoom"))
    .on_edit(move |edit, _, cx| {
        if let prowave_ui_kit::Edit::Change(to) = *edit {
            shell.update(cx, |shell, cx| {
                shell.session.ui.audio_editor.zoom = to;
                cx.notify();
            });
        }
    });
    bar(look, name_of(surface, "bar"))
        .child(
            div()
                .flex_shrink_0()
                .text_color(look.theme.text)
                .child(name),
        )
        .children(views)
        .children(remove)
        .child(caption(look, "Zoom"))
        .child(zoom)
}

/// The transient marker tools, in the Track and Flex Time views.
fn transients(look: &Look, surface: Surface, at: At) -> Vec<gpui::AnyElement> {
    let edit = button(surface, "edit-transients", "Edit Transients")
        .on(look.view().audio_editor.edit_transients)
        .on_click(look.act(|session| {
            let on = &mut session.ui.audio_editor.edit_transients;
            *on = !*on;
        }));
    let steps = [("fewer", "−", -0.1f32), ("more", "+", 0.1)].map(|(id, label, step)| {
        Button::new(name_of(surface, id))
            .text(label)
            .height(20.0)
            .min_width(24.0)
            .width(20.0)
            .on_click(look.act(move |session| {
                let p = &mut session.project;
                let now = audio_editor::sensitivity(p, at);
                audio_editor::set_sensitivity(p, at, now + step);
            }))
            .into_any_element()
    });
    let mut out = vec![edit.into_any_element()];
    out.extend(steps);
    out.push(caption(look, "Transients").into_any_element());
    out
}

/// Gain, Reverse, Reset Trim and the transient tools.
pub(super) fn track(look: &Look, surface: Surface, at: At) -> Div {
    let p = look.project();
    let (t, r) = at;
    let params = &p.tracks[t].regions[r].params;
    let (gain, reverse) = (params.gain_db, params.reverse);
    let gain_control = DragValue::new(
        name_of(surface, "gain"),
        gain,
        MIN_REGION_GAIN,
        MAX_REGION_GAIN,
        0.1,
    )
    .label(say("Gain"))
    .width(64.0)
    .format(|v| format!("{v:.1} dB"))
    .on_edit(look.figure(false, move |session, v| {
        let p = &mut session.project;
        let reverse = p.tracks[at.0].regions[at.1].params.reverse;
        audio_editor::set_gain_reverse(p, at, v, reverse);
    }));
    bar(look, name_of(surface, "track-bar"))
        .child(caption(look, "Gain:"))
        .child(gain_control)
        .child(
            button(surface, "reverse", "Reverse")
                .on(reverse)
                .on_click(look.act(move |session| {
                    audio_editor::set_gain_reverse(&mut session.project, at, gain, !reverse);
                })),
        )
        .child(
            button(surface, "reset-trim", "Reset Trim")
                .disabled(!audio_editor::trimmed(p, at))
                .on_click(look.act(move |session| {
                    let p = &mut session.project;
                    prowave_studio::audio_editor_wave::trim(p, at, 0.0, f64::MAX);
                })),
        )
        .children(transients(look, surface, at))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Mode,
    Quantize,
}

#[derive(Clone, Copy)]
enum Pick {
    Mode(prowave_engine::FlexMode),
    Command(Command),
}

impl Shell {
    fn open_flex_menu(
        &mut self,
        at: At,
        menu: Menu,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &self.session.project;
        let mode = audio_editor::mode_of(p, at.0, at.1);
        let items: Vec<Item<Pick>> = match menu {
            Menu::Mode => prowave_engine::FlexMode::ALL
                .into_iter()
                .map(|m| Item::checked(flex_edit::mode_label(m), mode == Some(m), Pick::Mode(m)))
                .collect(),
            Menu::Quantize => {
                let mut items: Vec<Item<Pick>> = QUANTIZE_GRIDS
                    .iter()
                    .map(|&(label, grid)| {
                        Item::action(label, Pick::Command(Command::Quantize { grid }))
                    })
                    .collect();
                items.push(Item::Separator);
                let groove = Pick::Command(Command::QuantizeGroove(None));
                let has = prowave_document::groove::groove_track(p).is_some();
                items.push(Item::action(tr("Groove Track"), groove).enabled(has));
                items.extend(p.groove_templates.iter().enumerate().map(|(i, g)| {
                    let pick = Pick::Command(Command::QuantizeGroove(Some(i)));
                    Item::action(g.name.clone(), pick)
                }));
                items
            }
        };
        self.editor_menu(
            items,
            target,
            menu == Menu::Mode,
            move |session, pick| match pick {
                Pick::Mode(m) => flex_edit::set_mode(&mut session.project, at.0, at.1, m),
                Pick::Command(command) => {
                    let (p, s) = (&session.project, &mut session.ui);
                    flex_edit::start(p, s, at.0, at.1, command);
                }
            },
            window,
            cx,
        );
    }
}

fn change_setting(session: &mut Session, at: At, setting: Setting, to: f32) {
    let p = &mut session.project;
    if let Some((_, mut params)) = flex_settings::params(p, at) {
        setting.put(&mut params, to);
        flex_settings::set(p, at, params);
    }
}

/// Flex Time's mode and settings, Quantize, the markers and the transient tools.
pub(super) fn time(look: &Look, surface: Surface, at: At) -> Option<Div> {
    let p = look.project();
    let (mode, params) = flex_settings::params(p, at)?;
    let opened = |menu: Menu| {
        let shell = look.shell.clone();
        move |target, window: &mut Window, cx: &mut gpui::App| {
            shell.update(cx, |shell, cx| {
                shell.open_flex_menu(at, menu, target, window, cx);
            });
        }
    };
    let settings = flex_settings::of(mode).iter().map(|&setting| {
        let id = name_of(surface, &format!("flex-{setting:?}").to_lowercase());
        let shown = setting.get(&params);
        if setting.switch() {
            let on = shown > 0.5;
            return Button::new(id)
                .text(setting.label())
                .height(20.0)
                .min_width(24.0)
                .on(on)
                .on_click(look.act(move |session| {
                    change_setting(session, at, setting, if on { 0.0 } else { 1.0 });
                }))
                .into_any_element();
        }
        let (lo, hi) = setting.range();
        let unit = setting.unit();
        let control = DragValue::new(id, shown, lo, hi, (hi - lo) / 200.0)
            .label(setting.label())
            .width(64.0)
            .format(move |v| format!("{}{unit}", v.round()))
            .on_edit(look.figure(true, move |session, v| {
                change_setting(session, at, setting, v);
            }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(4.0))
            .child(setting.label())
            .child(control)
            .into_any_element()
    });
    Some(
        bar(look, name_of(surface, "time-bar"))
            .child(
                MenuButton::pop_up(name_of(surface, "mode"), flex_edit::mode_label(mode))
                    .width(120.0)
                    .label(say("Flex Mode"))
                    .on_open(opened(Menu::Mode)),
            )
            .children(settings)
            .child(
                MenuButton::pull_down(name_of(surface, "quantize"), say("Quantize"))
                    .on_open(opened(Menu::Quantize)),
            )
            .child(
                button(surface, "groove", "Make Groove Template").on_click(look.act(
                    move |session| {
                        let (p, s) = (&session.project, &mut session.ui);
                        flex_edit::start(p, s, at.0, at.1, Command::MakeGroove);
                    },
                )),
            )
            .child(button(surface, "reset-markers", "Reset Markers").on_click(
                look.act(move |session| audio_editor::reset_markers(&mut session.project, at)),
            ))
            .children(transients(look, surface, at)),
    )
}
