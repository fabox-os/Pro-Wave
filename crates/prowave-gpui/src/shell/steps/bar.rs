//! The pattern's settings above its grid.

use gpui::{div, Div, InteractiveElement, ParentElement, Styled};
use prowave_document::pattern::{Direction, PatternParams, StepRate, MAX_ROWS};
use prowave_studio::native_popup::Item;
use prowave_studio::session::Session;
use prowave_studio::step_editor::{direction_name, edit, is_drum_track, EditMode};
use prowave_ui_kit::{dp, Button, DpStyled, DragValue, MenuButton, Target};

use super::super::choices::say;
use super::super::parts::{caption, spacer};
use super::super::Look;
use super::{name_of, on_surface, view_of};
use crate::shell::editors::Surface;
use crate::shell::Shell;

/// Changes the pattern of region `at` as `change` says, and makes its notes again.
fn set(session: &mut Session, at: (usize, usize), change: impl FnOnce(&mut PatternParams)) {
    let p = &mut session.project;
    if let Some(mut pat) = edit::pattern_of(p, at) {
        change(&mut pat);
        edit::commit(p, at, pat);
    }
}

/// A menu of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Rate,
    Direction,
    Mode,
}

#[derive(Clone, Copy)]
enum Pick {
    Rate(StepRate),
    Direction(Direction),
    Mode(EditMode),
}

impl Shell {
    fn open_step_menu(
        &mut self,
        surface: Surface,
        at: (usize, usize),
        menu: Menu,
        target: Target,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let (p, s) = (&self.session.project, &self.session.ui);
        let Some(pat) = edit::pattern_of(p, at) else {
            return;
        };
        let mode = view_of(s, surface).mode;
        let items: Vec<Item<Pick>> = match menu {
            Menu::Rate => StepRate::ALL
                .into_iter()
                .map(|r| Item::checked(r.name(), pat.rate == r, Pick::Rate(r)))
                .collect(),
            Menu::Direction => Direction::ALL
                .into_iter()
                .map(|d| Item::checked(direction_name(d), pat.direction == d, Pick::Direction(d)))
                .collect(),
            Menu::Mode => EditMode::ALL
                .into_iter()
                .map(|m| Item::checked(m.name(), mode == m, Pick::Mode(m)))
                .collect(),
        };
        self.editor_menu(
            items,
            target,
            true,
            move |session, pick| match pick {
                Pick::Rate(rate) => set(session, at, |pat| pat.rate = rate),
                Pick::Direction(d) => set(session, at, |pat| pat.direction = d),
                Pick::Mode(mode) => {
                    on_surface(&mut session.ui, surface, |s| s.steps.mode = mode);
                }
            },
            window,
            cx,
        );
    }
}

pub(super) fn bar(look: &Look, surface: Surface, at: (usize, usize)) -> Div {
    let t = look.theme;
    let (p, s) = (look.project(), look.view());
    let row = div()
        .debug_selector(move || name_of(surface, "bar").to_string())
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .gap_x(dp(6.0))
        .gap_y(dp(4.0))
        .px(dp(8.0))
        .py(dp(4.0))
        .min_h(dp(look.m.toolbar_h))
        .bg(t.toolbar)
        .border_b_dp(1.0)
        .border_color(t.split);
    let Some(pat) = edit::pattern_of(p, at) else {
        return row;
    };
    let view = view_of(s, surface);
    let id = |name: &str| name_of(surface, name);
    // A label and its figure or menu keep together when the bar wraps.
    let pair = |name: &'static str, control: gpui::AnyElement| {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(4.0))
            .child(caption(look, name))
            .child(control)
    };
    let figure = |name: &str,
                  label: &'static str,
                  value: f32,
                  (min, max): (f32, f32),
                  unit: &'static str,
                  put: fn(&mut PatternParams, f32)| {
        use gpui::IntoElement;
        DragValue::new(id(name), value, min, max, 1.0)
            .step(1.0)
            .label(say(label))
            .format(move |v| format!("{}{unit}", v.round()))
            .on_edit(look.figure(false, move |session, v| {
                set(session, at, |pat| put(pat, v.round()));
            }))
            .into_any_element()
    };
    let menu = |name: &str, label: &'static str, text: &str, width: f32, which: Menu| {
        use gpui::IntoElement;
        let shell = look.shell.clone();
        MenuButton::pop_up(id(name), text.to_string())
            .width(width)
            .label(say(label))
            .on_open(move |target, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.open_step_menu(surface, at, which, target, window, cx);
                });
            })
            .into_any_element()
    };
    let toggle = |name: &str, label: &'static str, on: bool, flip: fn(&mut Shell, Surface)| {
        Button::new(id(name))
            .text(say(label))
            .on(on)
            .height(20.0)
            .min_width(24.0)
            .on_click(look.on_shell(move |shell, window, cx| {
                flip(shell, surface);
                shell.acted(window, cx);
            }))
    };
    let button = |name: &str, label: &'static str, run: fn(&mut Session, (usize, usize))| {
        Button::new(id(name))
            .text(say(label))
            .height(20.0)
            .min_width(24.0)
            .on_click(look.act(move |session| run(session, at)))
    };
    row.child(pair(
        "Steps:",
        figure(
            "steps",
            "Steps",
            pat.steps as f32,
            (1.0, 64.0),
            "",
            |p, v| {
                p.steps = v as usize;
            },
        ),
    ))
    .child(pair(
        "Rate:",
        menu("rate", "Rate", pat.rate.name(), 64.0, Menu::Rate),
    ))
    .child(pair(
        "Swing:",
        figure(
            "swing",
            "Swing",
            (pat.swing * 100.0).round(),
            (0.0, 50.0),
            " %",
            |p, v| p.swing = v / 100.0,
        ),
    ))
    .child(pair(
        "Gate:",
        figure(
            "gate",
            "Gate",
            (pat.gate * 100.0).round(),
            (5.0, 100.0),
            " %",
            |p, v| p.gate = v / 100.0,
        ),
    ))
    .child(pair(
        "Direction:",
        menu(
            "direction",
            "Direction",
            direction_name(pat.direction),
            90.0,
            Menu::Direction,
        ),
    ))
    .child(pair(
        "Edit:",
        menu("mode", "Edit Mode", view.mode.name(), 120.0, Menu::Mode),
    ))
    .child(toggle(
        "browser",
        "Browser",
        view.browser,
        |shell, surface| {
            on_surface(&mut shell.session.ui, surface, |s| {
                s.steps.browser = !s.steps.browser;
            });
            shell.load_pattern_libraries();
        },
    ))
    .child(toggle("learn", "Learn", s.steps.learn, |shell, _| {
        let v = &mut shell.session.ui.steps;
        v.learn = !v.learn;
    }))
    .child(toggle("live", "Live Record", s.steps.live, |shell, _| {
        let v = &mut shell.session.ui.steps;
        v.live = !v.live;
    }))
    .child(
        button("mono", "Mono", |session, at| {
            set(session, at, edit::toggle_mono)
        })
        .on(pat.mono),
    )
    // It keeps its room while it is not there: the bar must not wrap anew under a pointer
    // that is dragging a chance down, or the grid would move under it.
    .child({
        let variation = button("variation", "New Variation", |session, at| {
            set(session, at, |pat| pat.seed = pat.seed.wrapping_add(1));
        });
        let room = div().flex_shrink_0();
        if edit::can_vary(&pat) {
            room.child(variation)
        } else {
            room.invisible().child(variation.disabled(true))
        }
    })
    .child(
        button("add-row", "Add Row", |session, at| {
            let drums = is_drum_track(&session.project.tracks[at.0]);
            set(session, at, |pat| {
                edit::add_row(pat, drums);
            });
        })
        .disabled(pat.rows.len() >= MAX_ROWS),
    )
    .child(spacer())
    .child(button(
        "convert",
        "Convert to MIDI Region",
        |session, at| {
            session.project.convert_to_midi_region(at.0, at.1);
        },
    ))
}
