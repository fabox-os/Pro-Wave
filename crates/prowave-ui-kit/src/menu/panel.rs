//! How an open menu looks: the layer that catches clicks outside, and each menu of the stack
//! with its rows and, when it is cut to the window's height, the chevrons that scroll it.

use std::time::Duration;

use gpui::{
    anchored, deferred, div, point, px, Anchor, AnyElement, Bounds, BoxShadow, Context, Div,
    FontWeight, InteractiveElement, IntoElement, IsZero, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled, Toggled,
    Window,
};

use super::place::{content_height, frame, row_top, sub_frame, Anchoring, Frame, Sizes, BORDER};
use super::popup::PopupMenu;
use super::MenuEntry;
use crate::control::point_of;
use crate::{dp, icon, DpStyled, Icon, Metrics, Theme, FONT_FAMILY};

/// How often a chevron under the pointer scrolls, and by how many points.
const SCROLL_TICK: Duration = Duration::from_millis(40);
const SCROLL_STEP: f32 = 8.0;
/// How far a submenu lies over its parent, in points (Chromium's figure for macOS menus).
const OVERLAP: f32 = 3.0;
/// The padding of a pop-up button before its text, in points.
const BUTTON_PAD: f32 = 7.0;

fn has_checks(entries: &[MenuEntry]) -> bool {
    entries
        .iter()
        .any(|e| matches!(e, MenuEntry::Item(item) if item.checked.is_some()))
}

impl PopupMenu {
    fn sizes(&self, depth: usize, point: f32, m: &Metrics) -> Sizes {
        let entries = &self.levels[depth].entries;
        let chosen = match self.anchoring {
            Anchoring::Over(_, index) if depth == 0 => index,
            _ => 0,
        };
        Sizes {
            content: px(content_height(entries, m) * point),
            chosen_top: px(row_top(entries, chosen, m) * point),
            row: px(m.menu_row_h * point),
            margin: px(m.menu_margin * point),
        }
    }

    /// The frames of the open menus, the first from its anchoring and each submenu from the row
    /// that opened it, with the bounds a submenu goes beside.
    fn frames(&self, window: &Window, m: &Metrics) -> Vec<(Frame, Option<Bounds<Pixels>>)> {
        let point_px = point_of(window);
        let viewport = window.viewport_size();
        let mut frames: Vec<(Frame, Option<Bounds<Pixels>>)> = Vec::new();
        for depth in 0..self.levels.len() {
            let sizes = self.sizes(depth, point_px, m);
            let next = match frames.last() {
                None => {
                    let checks = has_checks(&self.levels[0].entries);
                    let column = if checks { m.menu_check_w } else { 0.0 };
                    let indent = px((m.menu_inset + column - BUTTON_PAD) * point_px);
                    (frame(&self.anchoring, sizes, indent, viewport), None)
                }
                Some(&(parent, _)) => {
                    let level = &self.levels[depth - 1];
                    let top = row_top(&level.entries, self.levels[depth].from, m) * point_px;
                    let row_y = parent.origin.y + px(top) + level.scroll.offset().y;
                    let edge = px(BORDER * point_px);
                    let inner = level.scroll.bounds();
                    let beside = Bounds {
                        origin: point(inner.left() - edge, row_y),
                        size: gpui::size(inner.size.width + edge + edge, sizes.row),
                    };
                    let pad = px((m.menu_pad + BORDER) * point_px);
                    let right = beside.right() - px(OVERLAP * point_px);
                    let frame = sub_frame(right, row_y, sizes, pad, viewport.height);
                    (frame, Some(beside))
                }
            };
            frames.push(next);
        }
        frames
    }

    /// Scrolls the menu under a chevron while the pointer rests there.
    fn autoscroll(
        &mut self,
        depth: usize,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = px(SCROLL_STEP * point_of(window));
        self.autoscrolling = Some(cx.spawn(async move |menu, cx| loop {
            cx.background_executor().timer(SCROLL_TICK).await;
            let more = menu.update(cx, |menu, cx| {
                let Some(level) = menu.levels.get(depth) else {
                    return false;
                };
                let mut offset = level.scroll.offset();
                let most = level.scroll.max_offset().y;
                let to = if down {
                    (offset.y - step).max(-most)
                } else {
                    (offset.y + step).min(Pixels::ZERO)
                };
                let moved = to != offset.y;
                offset.y = to;
                level.scroll.set_offset(offset);
                cx.notify();
                moved
            });
            if !matches!(more, Ok(true)) {
                break;
            }
        }));
    }

    fn chevron(
        &self,
        depth: usize,
        down: bool,
        t: &Theme,
        m: &Metrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = if down { "menu-down" } else { "menu-up" };
        let strip = div()
            .id((id, depth))
            .debug_selector(move || format!("{id}:{depth}"))
            .absolute()
            .left_0()
            .right_0()
            .h(dp(m.menu_row_h))
            .flex()
            .items_center()
            .justify_center()
            .bg(t.menu)
            .occlude()
            .on_hover(cx.listener(move |menu, hovered: &bool, window, cx| {
                if *hovered {
                    menu.autoscroll(depth, down, window, cx);
                } else {
                    menu.autoscrolling = None;
                }
            }))
            .child(icon(
                if down {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronUp
                },
                12.0,
                t.menu_text,
            ));
        if down {
            strip
                .bottom_0()
                .rounded_b(dp(m.menu_radius))
                .into_any_element()
        } else {
            strip
                .top_0()
                .rounded_t(dp(m.menu_radius))
                .into_any_element()
        }
    }

    fn row(&self, depth: usize, index: usize, checks: bool, cx: &mut Context<Self>) -> AnyElement {
        let (t, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let level = &self.levels[depth];
        let entry = &level.entries[index];
        // A menu where any entry has a picture keeps the column on all of them.
        let pictures = level.entries.iter().any(
            |e| matches!(e, MenuEntry::Item(item) if item.icon.is_some() || item.swatch.is_some()),
        );
        let (picture, swatch) = match entry {
            MenuEntry::Item(item) => (item.icon, item.swatch),
            _ => (None, None),
        };
        let (title, enabled, shortcut, check, submenu) = match entry {
            MenuEntry::Separator => return separator(&t, &m).into_any_element(),
            MenuEntry::Label(text) => {
                return div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .h(dp(m.menu_row_h))
                    .px(dp(m.menu_inset - BORDER))
                    .text_size(dp(m.menu_text - 2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.menu_dim)
                    .whitespace_nowrap()
                    .child(text.clone())
                    .into_any_element();
            }
            MenuEntry::Item(item) => (
                &item.title,
                item.enabled,
                item.shortcut.clone(),
                item.checked,
                false,
            ),
            MenuEntry::Submenu(menu) => (&menu.title, menu.enabled, None, None, true),
        };
        let hot = enabled && level.highlighted == Some(index);
        let ink = match (enabled, hot) {
            (false, _) => t.menu_disabled,
            (true, true) => t.menu_hot_text,
            (true, false) => t.menu_text,
        };
        let dim = match (enabled, hot) {
            (false, _) => t.menu_disabled,
            (true, true) => t.menu_hot_text,
            (true, false) => t.menu_dim,
        };
        let selector = format!("menu:{depth}:{title}");
        let mut row = div()
            .id(("menu-row", index))
            .debug_selector(move || selector)
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(dp(m.menu_row_h))
            .mx(dp(m.menu_hot_inset - BORDER))
            .px(dp(m.menu_inset - m.menu_hot_inset))
            .rounded(dp(m.menu_hot_radius))
            .whitespace_nowrap()
            .text_color(ink)
            .role(Role::MenuItem)
            .aria_label(title.clone())
            .children(checks.then(|| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .w(dp(m.menu_check_w))
                    .children((check == Some(true)).then(|| icon(Icon::Check, 12.0, ink)))
            }))
            .children(pictures.then(|| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .w(dp(m.menu_check_w + 3.0))
                    .children(picture.map(|name| icon(name, 14.0, ink)))
                    .children(swatch.map(|c| div().size(dp(12.0)).rounded(dp(3.0)).bg(c)))
            }))
            .child(div().flex_1().child(title.clone()))
            .children(shortcut.map(|keys| {
                div()
                    .flex_shrink_0()
                    .pl(dp(m.menu_key_gap))
                    .text_color(dim)
                    .child(keys)
            }))
            .children(submenu.then(|| {
                div().flex_shrink_0().pl(dp(m.menu_key_gap)).child(icon(
                    Icon::ChevronRight,
                    10.0,
                    dim,
                ))
            }))
            .on_mouse_move(
                cx.listener(move |menu, event: &MouseMoveEvent, window, cx| {
                    menu.hover(depth, index, event.position, window, cx);
                }),
            );
        if let Some(on) = check {
            row = row.aria_toggled(if on { Toggled::True } else { Toggled::False });
        }
        if hot {
            row = row.bg(t.menu_hot);
        }
        for button in [MouseButton::Left, MouseButton::Right] {
            row = row.on_mouse_up(
                button,
                cx.listener(move |menu, _: &MouseUpEvent, window, cx| {
                    menu.release(depth, index, window, cx);
                }),
            );
        }
        row.into_any_element()
    }

    fn panel(&self, depth: usize, frame: Frame, window: &Window, cx: &mut Context<Self>) -> Div {
        let (t, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let point_px = point_of(window);
        let level = &self.levels[depth];
        level.height.set(frame.height);
        let checks = has_checks(&level.entries);
        let rows: Vec<AnyElement> = (0..level.entries.len())
            .map(|i| self.row(depth, i, checks, cx))
            .collect();
        let content = px(content_height(&level.entries, &m) * point_px);
        let (up, down) = clipped(&level.scroll, content - frame.height);
        let shadow = BoxShadow {
            color: gpui::hsla(0.0, 0.0, 0.0, 0.45),
            offset: point(px(0.0), px(6.0 * point_px)),
            blur_radius: px(18.0 * point_px),
            spread_radius: px(0.0),
            inset: false,
        };
        let inner = frame.height - px(2.0 * BORDER * point_px);
        let list = div()
            .id(("menu-list", depth))
            .flex()
            .flex_col()
            .h(inner)
            .py(dp(m.menu_pad))
            .overflow_y_scroll()
            .track_scroll(&level.scroll)
            .children(rows);
        div().child(
            div()
                .id(("menu-panel", depth))
                .debug_selector(move || format!("menu-panel:{depth}"))
                .relative()
                .flex()
                .flex_col()
                .min_w(dp(m.menu_min_w))
                .h(frame.height)
                .bg(t.menu)
                .border_dp(BORDER)
                .border_color(t.menu_line)
                .rounded(dp(m.menu_radius))
                .shadow(vec![shadow])
                .font_family(FONT_FAMILY)
                .font_weight(FontWeight::NORMAL)
                .text_size(dp(m.menu_text))
                .line_height(dp(m.menu_row_h))
                .text_color(t.menu_text)
                .role(Role::Menu)
                .occlude()
                .on_any_mouse_down(cx.listener(|menu, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    menu.press();
                }))
                .on_hover(cx.listener(move |menu, hovered: &bool, _, cx| {
                    if !hovered {
                        menu.leave(depth, cx);
                    }
                }))
                // The chevrons follow the wheel.
                .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                .child(list)
                .children(up.then(|| self.chevron(depth, false, &t, &m, cx)))
                .children(down.then(|| self.chevron(depth, true, &t, &m, cx))),
        )
    }
}

/// Whether a list scrolled within `most` has entries hidden above, and below.
fn clipped(scroll: &ScrollHandle, most: Pixels) -> (bool, bool) {
    let gone = -scroll.offset().y;
    (gone > px(0.5), gone < most - px(0.5))
}

fn separator(t: &Theme, m: &Metrics) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(dp(m.menu_separator_h))
        .px(dp(m.menu_inset - BORDER))
        .child(div().w_full().h(dp(1.0)).bg(t.menu_separator))
}

impl Render for PopupMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = *cx.global::<Metrics>();
        let frames = self.frames(window, &m);
        // A menu opened over a long list starts where its chosen entry is, once its button has
        // been laid out.
        let laid_out = match &self.anchoring {
            Anchoring::Over(target, _) | Anchoring::Below(target) => {
                !target.get().size.width.is_zero()
            }
            Anchoring::At(_) => true,
        };
        if laid_out && !self.scrolled.get() {
            self.scrolled.set(true);
            if let (Some(level), Some((frame, _))) = (self.levels.first(), frames.first()) {
                level.scroll.set_offset(point(px(0.0), -frame.scroll));
            }
        }
        let viewport = window.viewport_size();
        let top = self.backdrop_top;
        let backdrop = anchored().position(point(px(0.0), top)).child(
            div()
                .id("menu-backdrop")
                .debug_selector(|| "menu-backdrop".to_string())
                .w(viewport.width)
                .h(viewport.height - top)
                .occlude()
                .on_any_mouse_down(cx.listener(|menu, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    menu.close(window, cx);
                })),
        );
        let panels: Vec<AnyElement> = frames
            .into_iter()
            .enumerate()
            .map(|(depth, (frame, beside))| {
                let panel = self.panel(depth, frame, window, cx);
                let place = match beside {
                    // GPUI puts it on the other side of the parent menu if this one is full.
                    Some(beside) => anchored()
                        .attach(beside, Anchor::TopRight)
                        .anchor(Anchor::TopLeft)
                        .offset(point(
                            frame.origin.x - beside.right(),
                            frame.origin.y - beside.top(),
                        )),
                    None => {
                        let place = anchored().position(frame.origin);
                        match self.anchoring {
                            // To the other side of the pointer near the right edge.
                            Anchoring::At(_) => place,
                            _ => place.snap_to_window_with_margin(px(m.menu_margin)),
                        }
                    }
                };
                deferred(place.child(panel))
                    .with_priority(2 + depth)
                    .into_any_element()
            })
            .collect();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_0()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(deferred(backdrop).with_priority(1))
            .children(panels)
    }
}
