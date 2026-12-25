//! The window controls Pro Wave draws where the system draws none: on Windows, whose title bar
//! the program hides as the egui app does, and on Linux when the desktop leaves the decorations
//! to the program (GNOME on Wayland always does). macOS keeps its own.
//!
//! The program turns them on with [`set_window_chrome`]; tests and screenshots do not. The menu
//! bar then ends in Minimize, Maximize and Close, its free part moves the window, and on Linux
//! the window's edges resize it (Windows resizes a window with no title bar by itself). A panel
//! window left without decorations gets a title bar of its own.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, App, CursorStyle, Decorations, Div, Global, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, ResizeEdge, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Tiling, Window, WindowControlArea,
};

use crate::control::point_of;
use crate::{dp, icon, tooltip, DpStyled, Icon, Theme};

/// The width of a window button, in points, as in the egui app.
const BUTTON_W: f32 = 40.0;
/// How far in from a side of the window a press resizes it, and how large a corner is.
const EDGE: f32 = 5.0;
const CORNER: f32 = 9.0;
/// The height of the title bar of a panel window that has no other.
const TITLE_H: f32 = 28.0;

/// What the window buttons are called (tooltips and screen readers), in the language in use.
pub struct ChromeLabels {
    pub minimize: SharedString,
    pub maximize: SharedString,
    pub restore: SharedString,
    pub close: SharedString,
}

/// What the program tells the kit about its windows.
#[derive(Clone, Copy)]
pub struct WindowChrome {
    pub labels: fn() -> ChromeLabels,
    /// The menu entry the close button picks: the program's Quit, which asks about unsaved
    /// changes first.
    pub close_id: &'static str,
}

impl Global for WindowChrome {}

/// Draws the window controls where the system draws none. Call it before the first window.
pub fn set_window_chrome(chrome: WindowChrome, cx: &mut App) {
    cx.set_global(chrome);
}

/// Which sides of a Linux window are tiled, if its decorations are left to the program.
fn client_side(window: &Window) -> Option<Tiling> {
    if !cfg!(any(target_os = "linux", target_os = "freebsd")) {
        return None;
    }
    match window.window_decorations() {
        Decorations::Client { tiling } => Some(tiling),
        Decorations::Server => None,
    }
}

/// The chrome of the main window, if the program draws it.
pub(crate) fn of_main(window: &Window, cx: &App) -> Option<WindowChrome> {
    let chrome = cx.try_global::<WindowChrome>().copied()?;
    (cfg!(target_os = "windows") || client_side(window).is_some()).then_some(chrome)
}

/// Whether Windows itself answers presses on the controls: it does for a window that is not
/// full screen, and then they must not act a second time.
fn native_hit_test(window: &Window) -> bool {
    cfg!(target_os = "windows") && !window.is_fullscreen()
}

/// The free part of a title bar: a drag moves the window and a double click maximizes it.
/// `grabbed` is kept by the owner between frames.
pub(crate) fn drag_area(
    area: Stateful<Div>,
    grabbed: &Rc<Cell<bool>>,
    window: &Window,
) -> Stateful<Div> {
    if native_hit_test(window) {
        return area.window_control_area(WindowControlArea::Drag);
    }
    let (down, up, moved) = (grabbed.clone(), grabbed.clone(), grabbed.clone());
    area.on_mouse_down(MouseButton::Left, move |event, window, _| {
        if event.click_count == 2 {
            down.set(false);
            window.zoom_window();
        } else {
            down.set(true);
        }
    })
    .on_mouse_up(MouseButton::Left, move |_, _, _| up.set(false))
    .on_mouse_move(move |event, window, _| {
        // The move begins with the first movement, so that a double click is still one.
        if event.pressed_button == Some(MouseButton::Left) && moved.replace(false) {
            window.start_window_move();
        }
    })
}

fn button(
    id: &'static str,
    label: SharedString,
    area: WindowControlArea,
    glyph: impl IntoElement,
    act: impl Fn(&mut Window, &mut App) + 'static,
    window: &Window,
    theme: Theme,
) -> Stateful<Div> {
    let hover = if area == WindowControlArea::Close {
        theme.record
    } else {
        theme.menu_bar_hot
    };
    let shown = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(dp(BUTTON_W))
        .h_full()
        .role(Role::Button)
        .aria_label(label.clone())
        .tooltip(tooltip(label))
        .hover(move |style| style.bg(hover))
        .child(glyph);
    if native_hit_test(window) {
        return shown.window_control_area(area);
    }
    shown
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| act(window, cx))
}

/// Minimize, Maximize (or Restore) and Close. `close` is what Close does where the system does
/// not send the window its own close request.
pub(crate) fn window_buttons(
    chrome: WindowChrome,
    close: impl Fn(&mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> [Stateful<Div>; 3] {
    let theme = *cx.global::<Theme>();
    let labels = (chrome.labels)();
    let ink = theme.menu_text;
    let square = |size: f32| div().size(dp(size)).border_dp(1.0).border_color(ink);
    let (maximize, label) = if window.is_maximized() {
        // Two squares, one behind the other.
        let both = div()
            .relative()
            .size(dp(10.0))
            .child(square(8.0).absolute().top_0().right_0())
            .child(square(8.0).absolute().bottom_0().left_0());
        (both, labels.restore)
    } else {
        (square(10.0), labels.maximize)
    };
    [
        button(
            "window-minimize",
            labels.minimize,
            WindowControlArea::Min,
            div().w(dp(10.0)).h(dp(1.0)).bg(ink),
            |window, _| window.minimize_window(),
            window,
            theme,
        ),
        button(
            "window-maximize",
            label,
            WindowControlArea::Max,
            maximize,
            |window, _| window.zoom_window(),
            window,
            theme,
        ),
        button(
            "window-close",
            labels.close,
            WindowControlArea::Close,
            icon(Icon::Close, 11.0, ink),
            close,
            window,
            theme,
        ),
    ]
}

fn edge(at: ResizeEdge, cursor: CursorStyle) -> Div {
    div().absolute().cursor(cursor).occlude().on_mouse_down(
        MouseButton::Left,
        move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.start_window_resize(at);
        },
    )
}

/// The sides and corners that resize a window left without a frame. Draw it last, over
/// everything. `None` where the system resizes the window, or nothing can.
pub fn resize_edges(window: &Window, cx: &App) -> Option<Div> {
    cx.try_global::<WindowChrome>()?;
    let tiled = client_side(window)?;
    if window.is_maximized() || window.is_fullscreen() {
        return None;
    }
    use CursorStyle::{
        ResizeLeftRight, ResizeUpDown, ResizeUpLeftDownRight, ResizeUpRightDownLeft,
    };
    let side = |at, cursor| edge(at, cursor);
    let across = |at| side(at, ResizeUpDown).left(dp(CORNER)).right(dp(CORNER));
    let along = |at| side(at, ResizeLeftRight).top(dp(CORNER)).bottom(dp(CORNER));
    let corner = |at, cursor| side(at, cursor).size(dp(CORNER));
    let (top, bottom, left, right) = (!tiled.top, !tiled.bottom, !tiled.left, !tiled.right);
    let parts = [
        top.then(|| across(ResizeEdge::Top).top_0().h(dp(EDGE))),
        bottom.then(|| across(ResizeEdge::Bottom).bottom_0().h(dp(EDGE))),
        left.then(|| along(ResizeEdge::Left).left_0().w(dp(EDGE))),
        right.then(|| along(ResizeEdge::Right).right_0().w(dp(EDGE))),
        (top && left).then(|| {
            corner(ResizeEdge::TopLeft, ResizeUpLeftDownRight)
                .top_0()
                .left_0()
        }),
        (top && right).then(|| {
            corner(ResizeEdge::TopRight, ResizeUpRightDownLeft)
                .top_0()
                .right_0()
        }),
        (bottom && left).then(|| {
            corner(ResizeEdge::BottomLeft, ResizeUpRightDownLeft)
                .bottom_0()
                .left_0()
        }),
        (bottom && right).then(|| {
            corner(ResizeEdge::BottomRight, ResizeUpLeftDownRight)
                .bottom_0()
                .right_0()
        }),
    ];
    let frame = div().absolute().top_0().left_0().size_full();
    Some(frame.children(parts.into_iter().flatten()))
}

/// The height the title bar of [`panel_title`] takes from a panel window.
pub fn panel_inset(window: &Window, cx: &App) -> Pixels {
    let drawn = cx.try_global::<WindowChrome>().is_some() && client_side(window).is_some();
    gpui::px(if drawn {
        TITLE_H * point_of(window)
    } else {
        0.0
    })
}

/// The title bar of a panel window the desktop gives none: its title, which moves it, and a
/// close button.
pub(crate) fn panel_title(
    title: SharedString,
    grabbed: &Rc<Cell<bool>>,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let chrome = cx.try_global::<WindowChrome>().copied()?;
    client_side(window)?;
    let theme = *cx.global::<Theme>();
    let name = div()
        .id("panel-title")
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(title);
    let close = button(
        "panel-window-close",
        (chrome.labels)().close,
        WindowControlArea::Close,
        icon(Icon::Close, 11.0, theme.menu_text),
        |window, _| window.remove_window(),
        window,
        theme,
    );
    let bar = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(dp(TITLE_H))
        .bg(theme.menu_bar)
        .text_color(theme.menu_text)
        .child(drag_area(name, grabbed, window))
        .child(close);
    Some(bar)
}
