//! The Score's element: its bar, the canvas the sheet is painted on, and the scrollbars; and
//! the docked pane of View > Show Score Editor.

use gpui::{
    canvas, div, Context, Div, HitboxBehavior, HoverListenerMode, InteractiveElement, IntoElement,
    ParentElement, Pixels, Stateful, StatefulInteractiveElement, Styled,
};
use prowave_studio::editor_pane::Pane;
use prowave_studio::piano_roll::Area;
use prowave_studio::score::pointer::{length_text, selected_in, zoom_at};
use prowave_studio::score::sheet::{compose, extent};
use prowave_studio::score::{key_label, lanes, CLEF_W};
use prowave_studio::Bottom;
use prowave_ui_kit::{
    dp, scrollbar_at, Button, ButtonLook, DpStyled, MenuButton, ScrollAxis, Slider, Taper, Theme,
};

use super::super::canvas::{self, Canvas};
use super::super::choices::say;
use super::super::controls::Param;
use super::super::parts::{caption, spacer, toolbar};
use super::super::Look;
use super::{on_surface, paint, pointer, shown, view_of, Menu};
use crate::shell::piano::Surface;
use crate::shell::Shell;

/// The editor of `surface` with `header` above its bar. It fills what holds it.
pub(in crate::shell) fn editor(
    look: &Look,
    surface: Surface,
    header: Option<Div>,
) -> Stateful<Div> {
    let id = match surface {
        Surface::Dock => "score-editor",
        Surface::Window => "score-window",
    };
    let (hovered, pressed) = (look.shell.clone(), look.shell.clone());
    let root = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        // GPUI takes the pointer for gone after a key press; the keys stay with what it is on.
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_hover(move |over, _, cx| {
            let over = *over;
            hovered.update(cx, |shell, cx| shell.score_hover(surface, over, cx));
        })
        .capture_any_mouse_down(move |_, _, cx| {
            pressed.update(cx, |shell, _| shell.score_pressed(surface));
        })
        .children(header);
    match shown(look.project(), look.view(), surface) {
        Some(Ok(at)) => root
            .child(bar(look, surface, at))
            .child(body(look, surface, at)),
        Some(Err(why)) => root.child(
            div()
                .debug_selector(|| "score-message".to_string())
                .flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .px(dp(16.0))
                .text_color(look.theme.text_dim)
                .child(why),
        ),
        None => root,
    }
}

/// The bottom pane with the Score Editor in it, under its title and close button.
pub(in crate::shell) fn pane(look: &Look) -> Div {
    let t = look.theme;
    let close = Button::new("score-close")
        .look(ButtonLook::Plain)
        .text("×")
        .label(say("Close"))
        .height(18.0)
        .width(20.0)
        .on_click(look.on_shell(|shell, window, cx| {
            shell.session.ui.bottom = Bottom::Mixer;
            shell.acted(window, cx);
        }));
    let header = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(dp(look.m.piano_tab_h))
        .px(dp(10.0))
        .bg(t.toolbar)
        .border_b_dp(1.0)
        .border_color(t.split)
        .child(say(Pane::Score.title()))
        .child(close);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        // The divider above it is the last point of its height.
        .h(dp(look.editor_h - 1.0))
        .bg(t.mixer_bg)
        .child(editor(look, Surface::Dock, Some(header)))
}

/// The bar: the Layout menu, the key, the length of the selected note and the zoom.
fn bar(look: &Look, surface: Surface, (t, r): (usize, usize)) -> Div {
    let (p, s) = (look.project(), look.view());
    let ids = match surface {
        Surface::Dock => ["score-layout", "score-key", "score-length", "score-zoom"],
        Surface::Window => [
            "score-window-layout",
            "score-window-key",
            "score-window-length",
            "score-window-zoom",
        ],
    };
    let opened = |menu: Menu| {
        let shell = look.shell.clone();
        move |target, window: &mut gpui::Window, cx: &mut gpui::App| {
            shell.update(cx, |shell, cx| {
                shell.open_score_menu(surface, menu, target, window, cx);
            });
        }
    };
    let regions: Vec<_> = lanes(p, t, r).iter().map(|l| (l.ti, l.ri)).collect();
    let length = selected_in(p, s, &regions).map(|((t, r), i)| {
        let len = p.tracks[t].regions[r].notes[i].len;
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(6.0))
            .child(caption(look, "Length:"))
            .child(
                MenuButton::pop_up(ids[2], length_text(len))
                    .width(70.0)
                    .label(say("Length"))
                    .on_open(opened(Menu::Length)),
            )
    });
    let zoom = Slider::new(
        ids[3],
        zoom_at(view_of(look.view(), surface).beat_px),
        Taper::linear(0.0, 1.0),
    )
    .width(80.0)
    .label(say("Horizontal Zoom"))
    .format(super::super::texts::percent)
    .on_edit(look.edit(Param::ScoreZoom(surface)));
    toolbar(look)
        .child(MenuButton::pull_down(ids[0], say("Layout")).on_open(opened(Menu::Layout)))
        .child(div().w(dp(6.0)))
        .child(caption(look, "Key:"))
        .child(
            MenuButton::pop_up(ids[1], key_label(p.key))
                .width(120.0)
                .label(say("Key"))
                .on_open(opened(Menu::Key)),
        )
        .children(length)
        .child(spacer())
        .child(zoom)
}

/// The score with its scrollbars.
fn body(look: &Look, surface: Surface, at: (usize, usize)) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .debug_selector(move || match surface {
            Surface::Dock => "score-sheet".to_string(),
            Surface::Window => "score-window-sheet".to_string(),
        })
        .child(score(look, surface))
        .children(bars(look, surface, at))
}

/// The painted part, which also hears the pointer.
fn score(look: &Look, surface: Surface) -> impl IntoElement {
    let view = look.score.view(surface);
    let (bounds, point) = (view.bounds.clone(), view.point.clone());
    let (resized, shell) = (look.shell.clone(), look.shell.clone());
    canvas(
        move |area, window, cx| {
            point.set(f32::from(window.rem_size()) / 16.0);
            // The scrollbars are as long as the size asks.
            if bounds.replace(area) != area {
                let shell = resized.clone();
                cx.defer(move |cx| shell.update(cx, |_, cx| cx.notify()));
            }
            window.insert_hitbox(area, HitboxBehavior::Normal)
        },
        move |area, hitbox, window, cx| {
            shell.update(cx, |shell, cx| {
                let cursor = shell.score_cursor(surface);
                shell.paint_score(surface, area, window, cx);
                window.set_cursor_style(cursor, &hitbox);
            });
            pointer::listen(&shell, surface, hitbox, area.origin, window);
        },
    )
    .size_full()
}

/// The scrollbars the score needs, over its right and bottom edges.
fn bars(look: &Look, surface: Surface, at: (usize, usize)) -> Vec<Div> {
    let view = look.score.view(surface);
    let (bounds, point) = (view.bounds.get(), view.point.get());
    if bounds.size.width <= Pixels::ZERO {
        return Vec::new();
    }
    let (w, h) = (
        f32::from(bounds.size.width) / point,
        f32::from(bounds.size.height) / point,
    );
    let shown = view_of(look.view(), surface);
    let e = extent(look.project(), shown, at, Area::new(0.0, 0.0, w, h));
    let thick = look.m.scrollbar_w;
    let mut bars = Vec::new();
    let mut bar = |id: &'static str, axis, area: Area, values| {
        let shell = look.shell.clone();
        let scroll = scrollbar_at(id, axis, values, move |to, _, cx| {
            shell.update(cx, |shell, cx| shell.score_scroll(surface, axis, to, cx));
        });
        bars.push(
            div()
                .absolute()
                .left(dp(area.x))
                .top(dp(area.y))
                .w(dp(area.w))
                .h(dp(area.h))
                .child(scroll),
        );
    };
    let (h_id, v_id) = match surface {
        Surface::Dock => ("score-h", "score-v"),
        Surface::Window => ("score-window-h", "score-window-v"),
    };
    if e.content_w > e.view_w && e.view_w > 0.0 {
        let area = Area::new(CLEF_W, h - thick, w - CLEF_W - thick, thick);
        let values = (e.view_w, e.content_w - e.view_w, shown.scroll_x);
        bar(h_id, ScrollAxis::Horizontal, area, values);
    }
    if e.content_h > e.view_h && e.view_h > 0.0 {
        let area = Area::new(w - thick, 0.0, thick, h - thick);
        let values = (e.view_h, e.content_h - e.view_h, shown.scroll_y);
        bar(v_id, ScrollAxis::Vertical, area, values);
    }
    bars
}

impl Shell {
    fn score_scroll(
        &mut self,
        surface: Surface,
        axis: ScrollAxis,
        to: f32,
        cx: &mut Context<Self>,
    ) {
        on_surface(&mut self.session.ui, surface, |s| match axis {
            ScrollAxis::Horizontal => s.score.scroll_x = to,
            ScrollAxis::Vertical => s.score.scroll_y = to,
        });
        cx.notify();
    }

    /// Composes the sheet of `surface` in `area` and paints it.
    fn paint_score(
        &mut self,
        surface: Surface,
        area: gpui::Bounds<Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let theme = *cx.global::<Theme>();
        let mut canvas = Canvas::new(window, cx, area.origin);
        let (w, h) = (
            f32::from(area.size.width) / canvas.point,
            f32::from(area.size.height) / canvas.point,
        );
        let (p, s) = (&self.session.project, &mut self.session.ui);
        let Some(Ok(at)) = shown(p, s, surface) else {
            return;
        };
        let selected = s.score.selected;
        let sheet = on_surface(s, surface, |s| {
            let body = Area::new(0.0, 0.0, w, h);
            compose(p, &mut s.score, at, body, &mut |text, size| {
                (canvas.width_of(text, size), size * 1.3)
            })
        });
        let bar = sheet.targets.duration_bar(p, selected);
        let whole = canvas::Area::new(0.0, 0.0, w, h);
        paint::sheet(&mut canvas, &sheet, whole, selected, bar, &theme);
        // What is not drawn, under the signatures, cannot be pressed.
        let clear = sheet.clear;
        let mut targets = sheet.targets;
        targets.heads.retain(|head| head.at.0 >= clear);
        targets.signs.retain(|(r, ..)| r.x + r.w >= clear);
        for row in &mut targets.rows {
            row.rect.w = (row.rect.right() - clear).max(0.0);
            row.rect.x = clear;
        }
        self.score.view_mut(surface).targets = targets;
    }
}
