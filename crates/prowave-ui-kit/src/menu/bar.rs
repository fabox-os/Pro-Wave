//! The menu bar drawn in the window, where the system has none. A click opens a menu; while one
//! is open, the pointer and the Left and Right keys go from menu to menu.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, App, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window,
};

use super::place::{Anchoring, Target};
use super::popup::{MenuEvent, MenuSpec, PopupMenu};
use super::MenuEntry;
use crate::control::point_of;
use crate::{chrome, dp, tooltip, Metrics, Theme, FONT_FAMILY};

/// Makes the entries of the menu at an index, when it is opened.
type Build = Rc<dyn Fn(usize, &App) -> Vec<MenuEntry>>;

/// What the menu bar tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuBarEvent {
    Picked(SharedString),
}

struct Open {
    index: usize,
    menu: Entity<PopupMenu>,
    _subscription: Subscription,
}

pub struct MenuBar {
    /// The program's name, in bold before the menus.
    name: SharedString,
    titles: Vec<SharedString>,
    targets: Vec<Target>,
    build: Build,
    open: Option<Open>,
    status: Option<SharedString>,
    /// A lasting warning and what it says under the pointer.
    notice: Option<(SharedString, SharedString)>,
    /// The free part of the bar is held: a movement moves the window.
    grabbed: Rc<Cell<bool>>,
}

impl EventEmitter<MenuBarEvent> for MenuBar {}

impl MenuBar {
    pub fn new(
        name: impl Into<SharedString>,
        titles: Vec<SharedString>,
        build: impl Fn(usize, &App) -> Vec<MenuEntry> + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            targets: titles.iter().map(|_| Target::new()).collect(),
            titles,
            build: Rc::new(build),
            open: None,
            status: None,
            notice: None,
            grabbed: Rc::default(),
        }
    }

    pub fn titles(&self) -> &[SharedString] {
        &self.titles
    }

    /// A line of text after the menus.
    pub fn set_status(&mut self, status: Option<SharedString>, cx: &mut Context<Self>) {
        if self.status != status {
            self.status = status;
            cx.notify();
        }
    }

    pub fn status(&self) -> Option<&SharedString> {
        self.status.as_ref()
    }

    /// A warning that stays after the status line, with the hover text that explains it.
    pub fn set_notice(
        &mut self,
        notice: Option<(SharedString, SharedString)>,
        cx: &mut Context<Self>,
    ) {
        if self.notice != notice {
            self.notice = notice;
            cx.notify();
        }
    }

    pub fn notice(&self) -> Option<&(SharedString, SharedString)> {
        self.notice.as_ref()
    }

    /// The index of the open menu.
    pub fn open_index(&self) -> Option<usize> {
        self.open.as_ref().map(|open| open.index)
    }

    /// The open menu.
    pub fn menu(&self) -> Option<&Entity<PopupMenu>> {
        self.open.as_ref().map(|open| &open.menu)
    }

    /// Opens the menu at `index` with its first entry highlighted, as a key does.
    pub fn open_by_key(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.open(index, window, cx);
        if let Some(open) = &self.open {
            open.menu.update(cx, |menu, cx| menu.highlight_first(cx));
        }
    }

    /// Opens the menu at `index`, taking the place of the open one.
    pub fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.targets.get(index).cloned() else {
            return;
        };
        // Going from menu to menu, the focus still goes back to where it was before the first.
        let return_to = match self.open.take() {
            Some(open) => open.menu.read(cx).return_to(),
            None => window.focused(cx),
        };
        let bar = cx.global::<Metrics>().menu_bar_h * point_of(window);
        let bottom = target.get().bottom();
        let spec = MenuSpec {
            entries: (self.build)(index, cx),
            anchoring: Anchoring::Below(target),
            backdrop_top: if bottom > Pixels::ZERO {
                bottom
            } else {
                gpui::px(bar)
            },
        };
        let menu = cx.new(|cx| PopupMenu::open_returning(spec, return_to, window, cx));
        let subscription = cx.subscribe_in(&menu, window, move |bar, _, event, window, cx| {
            match event {
                MenuEvent::Picked(id) => {
                    bar.open = None;
                    cx.emit(MenuBarEvent::Picked(id.clone()));
                }
                MenuEvent::Closed => bar.open = None,
                MenuEvent::Move(by) => {
                    let count = bar.titles.len() as isize;
                    let to = (index as isize + by).rem_euclid(count);
                    bar.open_by_key(to as usize, window, cx);
                }
            }
            cx.notify();
        });
        self.open = Some(Open {
            index,
            menu,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Closes the open menu.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.open.take() {
            open.menu.update(cx, |menu, cx| menu.close(window, cx));
            cx.notify();
        }
    }
}

impl Render for MenuBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (t, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let open = self.open_index();
        // Where the system draws no window controls, the bar has them at its end, and what is
        // free of it moves the window.
        let chrome = chrome::of_main(window, cx);
        let status = self.status.clone().map(|status| {
            div()
                .debug_selector(|| "menubar-status".to_string())
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .pl(dp(14.0))
                .text_color(t.status)
                .child(status)
        });
        let notice = self.notice.clone().map(|(text, hover)| {
            div()
                .id("menubar-notice")
                .debug_selector(|| "menubar-notice".to_string())
                .flex_shrink_0()
                .pl(dp(14.0))
                .text_color(t.status)
                .child(text)
                .tooltip(tooltip(hover))
        });
        let (status, (notice, free)) = match chrome {
            Some(_) => {
                let area = div()
                    .id("menubar-free")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .children(status)
                    .children(notice);
                (
                    None,
                    (None, Some(chrome::drag_area(area, &self.grabbed, window))),
                )
            }
            None => (status, (notice, None)),
        };
        let buttons = chrome.map(|chrome| {
            let bar = cx.weak_entity();
            let close = move |_: &mut Window, cx: &mut App| {
                // The bar may be gone.
                let _ = bar.update(cx, |_, cx| {
                    cx.emit(MenuBarEvent::Picked(chrome.close_id.into()));
                });
            };
            chrome::window_buttons(chrome, close, window, cx)
        });
        let titles = self.titles.iter().enumerate().map(|(index, title)| {
            let target = self.targets[index].clone();
            let selector = format!("menubar:{title}");
            let mut pill = div()
                .flex()
                .items_center()
                .h(dp(m.menu_bar_h - 4.0))
                .px(dp(9.0))
                .rounded(dp(5.0));
            if open == Some(index) {
                pill = pill.bg(t.menu_bar_hot);
            }
            div()
                .id(("menubar", index))
                .debug_selector(move || selector)
                .relative()
                .flex()
                .flex_shrink_0()
                .items_center()
                .h_full()
                .role(Role::MenuItem)
                .aria_label(title.clone())
                .child(
                    canvas(move |bounds, _, _| target.set(bounds), |_, (), _, _| ())
                        .absolute()
                        .size_full(),
                )
                .child(pill.child(title.clone()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |bar, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        if bar.open_index() == Some(index) {
                            bar.close(window, cx);
                        } else {
                            bar.open(index, window, cx);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(move |bar, _, window, cx| {
                    if bar.open_index().is_some_and(|open| open != index) {
                        bar.open(index, window, cx);
                    }
                }))
        });
        div()
            .id("menubar")
            .flex()
            .flex_shrink_0()
            .items_center()
            .overflow_hidden()
            .h(dp(m.menu_bar_h))
            .pl(dp(8.0))
            .pr(dp(if chrome.is_some() { 0.0 } else { 8.0 }))
            .bg(t.menu_bar)
            .font_family(FONT_FAMILY)
            .text_size(dp(m.menu_text))
            .text_color(t.menu_text)
            .whitespace_nowrap()
            .role(Role::MenuBar)
            // A click on the bar beside the titles is a click outside the menu.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|bar, _, window, cx| {
                    if bar.open.is_some() {
                        window.prevent_default();
                        cx.stop_propagation();
                        bar.close(window, cx);
                    }
                }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(dp(9.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.name.clone()),
            )
            .children(titles)
            .children(status)
            .children(notice)
            .children(free)
            .children(buttons.into_iter().flatten())
            .children(self.menu().cloned())
    }
}
