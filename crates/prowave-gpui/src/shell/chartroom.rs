//! Window > Chartroom: type a few letters of a command of the menu bar and run it. It lies over
//! the window near its top; Up and Down choose, Return runs, Escape or a press outside closes.

use std::rc::Rc;

use gpui::{
    div, hsla, AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement,
    MouseButton, ParentElement, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    Subscription, UniformListScrollHandle, Window,
};
use prowave_document::i18n::tr;
use prowave_studio::chartroom::{commands, rank, step, Hit};
use prowave_studio::menus;
use prowave_ui_kit::{dp, virtual_list, DpStyled, TextField, TextFieldEvent, Theme};

use super::menubar::shortcut_text;
use super::{Look, Shell};

/// Rows shown at once; more are reached by scrolling. In points.
const VISIBLE_ROWS: usize = 10;
const ROW_H: f32 = 22.0;
const WIDTH: f32 = 480.0;
/// How far under the top of the window it lies.
const TOP: f32 = 90.0;

/// What is kept while it is open.
#[derive(Default)]
pub(super) struct State {
    field: Option<(Entity<TextField>, Subscription)>,
    scroll: UniformListScrollHandle,
}

impl Shell {
    /// The commands that match what is typed and can be chosen now, best first.
    fn chartroom_hits(&self) -> Vec<Hit> {
        let (p, s) = (&self.session.project, &self.session.ui);
        rank(&s.chartroom.query, &commands(), |label| {
            menus::enabled(label, p, s)
        })
    }

    /// The names listed now, best first (tests).
    pub fn chartroom_names(&self) -> Vec<&'static str> {
        self.chartroom_hits().iter().map(|h| h.label).collect()
    }

    pub(super) fn follow_chartroom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.ui.chartroom.open {
            if self.chartroom.field.take().is_some() {
                window.focus(&self.focus, cx);
            }
            return;
        }
        if !std::mem::take(&mut self.session.ui.chartroom.fresh) {
            return;
        }
        // Asked for from a floating window, the typing is wanted here.
        window.activate_window();
        let home = self.focus.clone();
        let field = cx.new(|cx| {
            TextField::new("chartroom", window, cx)
                .placeholder(tr("Type a command…"))
                .limit(100)
                .home(home)
        });
        let events = cx.subscribe(&field, |shell, _, event, cx| {
            if let TextFieldEvent::Changed(text) = event {
                let c = &mut shell.session.ui.chartroom;
                (c.query, c.at) = (text.to_string(), 0);
                shell
                    .chartroom
                    .scroll
                    .scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        let shown = field.clone();
        // Not before it is drawn, and after the key or the menu that opened it is done.
        cx.defer_in(window, move |_, window, cx| {
            shown.update(cx, |field, cx| field.focus(window, cx));
        });
        self.chartroom.field = Some((field, events));
    }

    fn close_chartroom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session.ui.chartroom.open = false;
        window.focus(&self.focus, cx);
        self.tick(window, cx);
    }

    /// Runs the command in row `at`, as its menu entry does.
    fn run_command(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(label) = self.chartroom_hits().get(at).map(|h| h.label) else {
            return;
        };
        self.session.ui.chartroom.open = false;
        window.focus(&self.focus, cx);
        self.pick(label, window, cx);
    }

    /// The keys the Chartroom takes while it is open. Returns whether it took `key`.
    pub(super) fn chartroom_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.session.ui.chartroom.open {
            return false;
        }
        let at = self.session.ui.chartroom.at;
        let by = match key {
            "up" => -1,
            "down" => 1,
            "enter" => {
                self.run_command(at, window, cx);
                return true;
            }
            "escape" => {
                self.close_chartroom(window, cx);
                return true;
            }
            _ => return false,
        };
        let to = step(at, by, self.chartroom_hits().len());
        self.session.ui.chartroom.at = to;
        self.chartroom
            .scroll
            .scroll_to_item(to, ScrollStrategy::Nearest);
        cx.notify();
        true
    }
}

fn hit_row(shell: &Entity<Shell>, i: usize, hit: &Hit, chosen: bool, cx: &App) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let session = shell.read(cx).session();
    let mark = if menus::checked(hit.label, &session.project, &session.ui) {
        "✓ "
    } else {
        ""
    };
    let keys = menus::shortcut(hit.label)
        .map(|k| shortcut_text(k, cfg!(target_os = "macos")))
        .unwrap_or_default();
    let (hover, run) = (shell.clone(), shell.clone());
    let row = div()
        .id(("command", i))
        .debug_selector(move || format!("command:{i}"))
        .flex()
        .w_full()
        .h(dp(ROW_H))
        .items_center()
        .gap(dp(8.0))
        .px(dp(8.0))
        .rounded(dp(3.0))
        .whitespace_nowrap()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .child(SharedString::from(format!("{mark}{}", tr(hit.label)))),
        )
        .child(
            div()
                .text_size(dp(10.0))
                .text_color(theme.text_dim)
                .child(tr(hit.menu)),
        )
        .child(
            div()
                .text_size(dp(10.0))
                .text_color(theme.text_dim)
                .child(keys),
        )
        .on_mouse_move(move |_, _, cx| {
            hover.update(cx, |shell, cx| {
                if shell.session.ui.chartroom.at != i {
                    shell.session.ui.chartroom.at = i;
                    cx.notify();
                }
            });
        })
        .on_click(move |_, window, cx| {
            run.update(cx, |shell, cx| shell.run_command(i, window, cx));
        });
    if chosen {
        row.bg(theme.menu_hot)
            .text_color(theme.menu_hot_text)
            .into_any_element()
    } else {
        row.into_any_element()
    }
}

/// The Chartroom over the window, while it is open.
pub(super) fn overlay(look: &Look, state: &State) -> Option<AnyElement> {
    let c = &look.view().chartroom;
    let (field, _) = state.field.as_ref().filter(|_| c.open)?;
    let t = look.theme;
    let shell_read = look.shell.clone();
    let p = look.project();
    let hits = Rc::new(rank(&c.query, &commands(), |label| {
        menus::enabled(label, p, look.view())
    }));
    let at = step(c.at, 0, hits.len());
    let list: AnyElement = if hits.is_empty() {
        div()
            .px(dp(8.0))
            .py(dp(4.0))
            .text_color(t.text_dim)
            .child(tr("No results"))
            .into_any_element()
    } else {
        let count = hits.len();
        div()
            .h(dp(count.min(VISIBLE_ROWS) as f32 * ROW_H))
            .child(virtual_list(
                "chartroom-list",
                count,
                &state.scroll,
                move |range, _, cx| {
                    range
                        .filter_map(|i| Some(hit_row(&shell_read, i, hits.get(i)?, i == at, cx)))
                        .collect()
                },
            ))
            .into_any_element()
    };
    let close = look.on_shell(|shell, window, cx| shell.close_chartroom(window, cx));
    let sheet = div()
        .debug_selector(|| "chartroom".to_string())
        .occlude()
        .flex()
        .flex_col()
        .gap(dp(6.0))
        .w(dp(WIDTH))
        .p(dp(8.0))
        .rounded(dp(8.0))
        .bg(t.menu)
        .border_dp(1.0)
        .border_color(t.menu_line)
        .text_color(t.menu_text)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(field.clone())
        .child(list);
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .pt(dp(TOP))
            .bg(hsla(0.0, 0.0, 0.0, 0.15))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| close(window, cx))
            .child(sheet)
            .into_any_element(),
    )
}
