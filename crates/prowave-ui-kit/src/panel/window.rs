//! A panel in a native window.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, px, size, AnyView, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Render, SharedString,
    Styled, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions,
};

use super::{above, Build, PanelSpec, Panels, Shown};
use crate::{chrome, dp, Metrics, Theme, FONT_FAMILY};

/// The id the desktop knows the program's windows by (Wayland's app id, X11's class): the name
/// of its `.desktop` file, which is the packages' `prowave-studio` and, in a Flatpak, the
/// Flatpak's own id.
pub fn window_app_id() -> String {
    std::env::var("FLATPAK_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "prowave-studio".to_string())
}

/// Closes a window once nothing is using it: a panel closes itself from its own button.
pub(super) fn remove(handle: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        // It may be closed already.
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    });
}

/// Gives a window a new title and, if given one, a new content size in pixels.
pub(super) fn retitle(
    handle: AnyWindowHandle,
    title: SharedString,
    size_px: Option<(f32, f32)>,
    cx: &mut App,
) {
    cx.defer(move |cx| {
        // It may be closed already.
        let _ = handle.update(cx, |root, window, cx| {
            window.set_window_title(&title);
            if let Ok(root) = root.downcast::<PanelRoot>() {
                root.update(cx, |root, cx| {
                    root.title = title;
                    cx.notify();
                });
            }
            if let Some((w, h)) = size_px {
                let inset = chrome::panel_inset(window, cx);
                window.resize(size(px(w), px(h) + inset));
            }
        });
    });
}

pub(super) fn activate(handle: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
    });
}

/// The root of a panel's window: the program's font and colours, and Tab between controls.
struct PanelRoot {
    view: AnyView,
    focus: FocusHandle,
    title: SharedString,
    /// The title bar drawn here is held: a movement moves the window.
    grabbed: Rc<Cell<bool>>,
    /// The window was made taller by that title bar.
    grown: bool,
}

impl Render for PanelRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        // A desktop that draws no title bar (GNOME on Wayland) leaves it to the window.
        let title = chrome::panel_title(self.title.clone(), &self.grabbed, window, cx);
        if title.is_some() && !self.grown {
            self.grown = true;
            let inset = chrome::panel_inset(window, cx);
            window.defer(cx, move |window, _| {
                let bounds = window.bounds().size;
                window.resize(size(bounds.width, bounds.height + inset));
            });
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(tab)
            .bg(theme.mixer_bg)
            .font_family(FONT_FAMILY)
            .text_size(dp(m.text))
            .line_height(dp(m.text * 1.3))
            .text_color(theme.text)
            .children(title)
            .child(div().flex_1().min_h_0().child(self.view.clone()))
            .children(chrome::resize_edges(window, cx))
    }
}

pub(super) fn rescale(handle: AnyWindowHandle, rem: Pixels, cx: &mut App) {
    // Later: the owner's window is the one being updated.
    cx.defer(move |cx| {
        // The window may be gone.
        let _ = handle.update(cx, |_, window, _| {
            window.set_rem_size(rem);
            window.refresh();
        });
    });
}

/// Tab and Shift-Tab between the controls of a panel.
pub(super) fn tab(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let key = &event.keystroke;
    if key.key == "tab" && !key.modifiers.control && !key.modifiers.platform {
        cx.stop_propagation();
        if key.modifiers.shift {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
    }
}

/// Opens the window of the opening `serial`, unless it was closed meanwhile.
pub(super) fn open(
    panels: Entity<Panels>,
    spec: PanelSpec,
    serial: u64,
    build: Build,
    owner: &mut Window,
    cx: &mut App,
) {
    if panels.update(cx, |panels, _| panels.by_serial(serial).is_none()) {
        return;
    }
    // The interface scale of the window that opens it.
    let rem = owner.rem_size();
    let point = f32::from(rem) / 16.0;
    let of = |(w, h): (f32, f32)| size(px(w * point), px(h * point));
    let title = spec.title.clone();
    let shown = spec.title.clone();
    // Over the middle of the window that opens it, on the same display.
    let step = px(26.0 * point * f32::from(spec.cascade));
    let middle = owner.bounds().center() + gpui::point(step, step);
    let bounds = Bounds::centered_at(middle, of(spec.size));
    let display = owner.display(cx).map(|display| display.id());
    let above = above::owner_of(owner);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: display,
        window_min_size: Some(of(spec.min_size)),
        is_resizable: spec.resizable,
        is_minimizable: false,
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            ..Default::default()
        }),
        // Stays in front of its parent, which GPUI takes to be the focused window.
        kind: WindowKind::Floating,
        app_id: Some(window_app_id()),
        ..Default::default()
    };
    let owner = panels.downgrade();
    let opened = cx.open_window(options, move |window, cx| {
        window.set_rem_size(rem);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let view = build(window, cx);
        let root = cx.new(|_| PanelRoot {
            view,
            focus,
            title: shown,
            grabbed: Rc::default(),
            grown: false,
        });
        // The root is released when its window closes, however it closes.
        cx.observe_release(&root, move |_, cx| {
            // The owner may be gone too.
            let _ = owner.update(cx, |panels, cx| panels.gone(serial, cx));
        })
        .detach();
        root
    });
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| {
            panels.update(cx, |panels, cx| {
                match (opened, panels.by_serial(serial)) {
                    (Ok(handle), Some(panel)) => {
                        panel.shown = Shown::Window(Some(handle.into()));
                        above::keep_above(handle.into(), above, cx);
                    }
                    // Closed while it was opening.
                    (Ok(handle), None) => remove(handle.into(), cx),
                    // The platform refused the window.
                    (Err(_), _) => panels.gone(serial, cx),
                }
                cx.notify();
            });
        });
    })
    .detach();
}
