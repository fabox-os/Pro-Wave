//! The two buttons that open menus: the pop-up button, which shows the choice made, and the
//! pull-down button, which shows a title. Like the other controls they keep nothing: they ask
//! their owner to open the menu against the [`Target`] they give.

use std::rc::Rc;

use gpui::{
    canvas, div, App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::place::Target;
use crate::control::button::focus_of;
use crate::control::{focus_ring, hovered, pressed, shows_focus, Preview};
use crate::{dp, icon, DpStyled, Icon, Metrics, Theme};

type Opener = Rc<dyn Fn(Target, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct MenuButton {
    id: ElementId,
    text: SharedString,
    pop_up: bool,
    width: Option<f32>,
    icon: Option<Icon>,
    label: Option<SharedString>,
    target: Option<Target>,
    disabled: bool,
    preview: Preview,
    on_open: Option<Opener>,
}

impl MenuButton {
    fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, pop_up: bool) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            pop_up,
            width: None,
            icon: None,
            label: None,
            target: None,
            disabled: false,
            preview: Preview::Live,
            on_open: None,
        }
    }

    /// A button that shows `value` and opens the choices over itself.
    pub fn pop_up(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self::new(id, value, true)
    }

    /// A button such as "Edit" that opens its menu under itself.
    pub fn pull_down(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self::new(id, title, false)
    }

    /// Its width in points.
    pub fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    /// An icon in place of the text, such as the tool in use. The text stays its name for
    /// screen readers.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Its name for screen readers.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Gives the owner the target to keep, to open the menu without a press.
    pub fn target(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = preview;
        self
    }

    /// Called on a press, and on Return, Space or an arrow while it has the focus: open the
    /// menu against the target given.
    pub fn on_open(mut self, open: impl Fn(Target, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(open));
        self
    }
}

/// The target of the button `id`, when its owner keeps none.
struct Kept(Target);

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (theme, m) = (*cx.global::<Theme>(), *cx.global::<Metrics>());
        let target = match self.target {
            Some(target) => target,
            None => {
                let kept = window.use_keyed_state(self.id.clone(), cx, |_, _| Kept(Target::new()));
                kept.read(cx).0.clone()
            }
        };
        let focus = focus_of(self.id.clone(), window, cx);
        let focused =
            !self.disabled && shows_focus(&focus, window) || self.preview == Preview::Focused;
        let selector = self.id.clone();
        let chevron = if self.icon.is_some() {
            icon(Icon::ChevronDown, 8.0, theme.text_dim)
        } else if self.pop_up {
            icon(Icon::ChevronUpDown, 10.0, theme.text_dim)
        } else {
            icon(Icon::ChevronDown, 9.0, theme.text_dim)
        };
        let shown = match self.preview {
            Preview::Hover => hovered(theme.button),
            Preview::Pressed => pressed(theme.button),
            _ => theme.button,
        };
        let measured = target.clone();
        let mut button = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(dp(m.popup_h))
            .rounded(dp(m.radius))
            .bg(shown)
            .border_dp(0.5)
            .border_color(theme.button_line)
            .whitespace_nowrap()
            .role(Role::Button)
            .aria_label(self.label.unwrap_or_else(|| self.text.clone()))
            .child(
                canvas(move |bounds, _, _| measured.set(bounds), |_, (), _, _| ())
                    .absolute()
                    .size_full(),
            )
            .child(match self.icon {
                Some(name) => div().child(icon(name, 13.0, theme.text)),
                None => div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.text),
            })
            .child(chevron)
            .children(focused.then(|| focus_ring(theme.focus_line, m.radius)));
        button = if self.icon.is_some() {
            button.gap(dp(3.0)).justify_center()
        } else if self.pop_up {
            button.px(dp(7.0)).gap(dp(4.0)).justify_between()
        } else {
            button.px(dp(8.0)).gap(dp(5.0)).justify_center()
        };
        if let Some(width) = self.width {
            button = button.w(dp(width));
        }
        if self.disabled {
            return button.opacity(0.4);
        }
        let opener = self.on_open;
        let open = move |window: &mut Window, cx: &mut App| {
            if let Some(opener) = &opener {
                opener(target.clone(), window, cx);
            }
        };
        let keys = open.clone();
        button
            .track_focus(&focus)
            .hover(move |style| style.bg(hovered(theme.button)))
            // Menus open as the button goes down, and the press moves no focus.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                open(window, cx);
            })
            .on_key_down(move |event, window, cx| {
                let key = &event.keystroke;
                let opens = matches!(key.key.as_str(), "enter" | "space" | "up" | "down");
                if opens && !key.modifiers.modified() {
                    cx.stop_propagation();
                    window.prevent_default();
                    keys(window, cx);
                }
            })
    }
}
