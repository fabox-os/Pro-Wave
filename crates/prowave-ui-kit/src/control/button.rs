//! Buttons and toggles. A toggle is a button that says whether it is on, with [`Button::on`]:
//! its owner keeps that state and flips it when asked.

use std::rc::Rc;

use gpui::{
    div, App, ElementId, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, Rgba, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window,
};

use super::{focus_ring, hovered, pressed, shows_focus, Preview};
use crate::{dp, icon, DpStyled, Icon, Metrics, Theme};

pub(crate) type Press = Rc<dyn Fn(&mut Window, &mut App)>;
type Flip = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Where a button lives, which is what it looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonLook {
    /// A toolbar button: a grey face with a fine edge, blue when on.
    #[default]
    Face,
    /// A button in one of the control bar's capsules: bare until it is on.
    Bar,
    /// The small M, S, R and I of a track or a channel strip.
    Letter,
    /// A dark box showing a figure, such as a strip's peak level.
    Field,
    /// Text in a row of choices or filters: bare until it is on.
    Plain,
}

/// The keyboard focus of a control that has no other state.
struct Focus(FocusHandle);

/// The focus handle of the control `id`, a stop on the Tab round.
pub(crate) fn focus_of(id: ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    let state = window.use_keyed_state(id, cx, |_, cx| Focus(cx.focus_handle().tab_stop(true)));
    state.read(cx).0.clone()
}

/// Keeps a press on a control from moving the keyboard focus or reaching what is under it.
pub(crate) fn keep_press<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |_, window, cx| {
        window.prevent_default();
        cx.stop_propagation();
    })
}

/// A button or, once given [`Button::on`], a toggle.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    look: ButtonLook,
    icon: Option<(Icon, f32)>,
    text: Option<SharedString>,
    width: Option<f32>,
    height: Option<f32>,
    grow: bool,
    stacked: bool,
    min_width: Option<f32>,
    on: Option<bool>,
    lit: Option<Rgba>,
    ink: Option<Rgba>,
    lit_ink: Option<Rgba>,
    disabled: bool,
    preview: Preview,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    click: Option<Press>,
    flip: Option<Flip>,
    fitted: Option<f32>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            look: ButtonLook::Face,
            icon: None,
            text: None,
            width: None,
            height: None,
            fitted: None,
            grow: false,
            stacked: false,
            min_width: None,
            on: None,
            lit: None,
            ink: None,
            lit_ink: None,
            disabled: false,
            preview: Preview::Live,
            label: None,
            tooltip: None,
            click: None,
            flip: None,
        }
    }

    pub fn look(mut self, look: ButtonLook) -> Self {
        self.look = look;
        self
    }

    /// An icon `size` points square.
    pub fn icon(mut self, name: Icon, size: f32) -> Self {
        self.icon = Some((name, size));
        self
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Its width in points, instead of the look's.
    pub fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    /// Its height in points, instead of the look's.
    pub fn height(mut self, points: f32) -> Self {
        self.height = Some(points);
        self
    }

    /// Puts the icon over the text, which is small: a button of the Toolbar.
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// As wide as its text needs, and at least `points` wide.
    pub fn min_width(mut self, points: f32) -> Self {
        self.min_width = Some(points);
        self
    }

    /// Its text at `points`, cut with "…" where there is no room for all of it.
    pub fn fitted(mut self, points: f32) -> Self {
        self.fitted = Some(points);
        self
    }

    /// Takes an equal share of the room of its row.
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }

    /// Makes it a toggle, on or off.
    pub fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }

    /// The face of the toggle when it is on, instead of the look's.
    pub fn lit(mut self, color: Rgba) -> Self {
        self.lit = Some(color);
        self
    }

    /// The colour of the icon and text when off.
    pub fn ink(mut self, color: Rgba) -> Self {
        self.ink = Some(color);
        self
    }

    /// The colour of the icon and text when on.
    pub fn lit_ink(mut self, color: Rgba) -> Self {
        self.lit_ink = Some(color);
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

    /// Its name for screen readers, when the text does not say enough.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// What it does, shown when the pointer rests on it.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Called on a click, and on Enter or Space while it has the focus.
    pub fn on_click(mut self, click: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(click));
        self
    }

    /// Like [`Button::on_click`] for a toggle: called with the state asked for.
    pub fn on_toggle(mut self, flip: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.flip = Some(Rc::new(flip));
        self
    }
}

/// The face, the ink and the size of a look.
struct Dress {
    /// `None` leaves what is behind showing.
    face: Option<Rgba>,
    ink: Rgba,
    width: Option<f32>,
    height: f32,
    radius: f32,
    text: f32,
}

fn dress(look: ButtonLook, on: bool, theme: &Theme, m: &Metrics) -> Dress {
    let (face, ink, width, height, radius, text) = match look {
        ButtonLook::Face => (
            Some(if on { theme.button_on } else { theme.button }),
            theme.text,
            Some(26.0),
            m.popup_h,
            m.radius,
            m.text,
        ),
        ButtonLook::Bar => (
            on.then_some(theme.control_selected),
            if on {
                theme.control_icon_selected
            } else {
                theme.control_icon
            },
            Some(m.control_button_w),
            m.control_group_h,
            m.radius + 1.0,
            m.text,
        ),
        ButtonLook::Letter => (
            Some(if on {
                theme.button_on
            } else {
                theme.header_button
            }),
            theme.text,
            Some(18.0),
            14.0,
            m.radius - 1.0,
            10.0,
        ),
        ButtonLook::Field => (
            Some(theme.field),
            theme.text,
            None,
            m.slot_h,
            m.radius - 1.0,
            10.5,
        ),
        ButtonLook::Plain => (
            on.then_some(theme.button_on),
            theme.text,
            None,
            m.popup_h - 3.0,
            m.radius,
            m.text,
        ),
    };
    Dress {
        face,
        ink,
        width,
        height,
        radius,
        text,
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let m = *cx.global::<Metrics>();
        let on = self.on.unwrap_or(false);
        let look = dress(self.look, on, &theme, &m);
        let face = if on {
            self.lit.or(look.face)
        } else {
            look.face
        };
        let ink = if on {
            self.lit_ink.or(self.ink).unwrap_or(look.ink)
        } else {
            self.ink.unwrap_or(look.ink)
        };
        // A bare button still shows where the pointer is.
        let over = face.map_or(
            Rgba {
                a: 0.12,
                ..crate::hex(0xffffff)
            },
            hovered,
        );
        let down = face.map_or(
            Rgba {
                a: 0.18,
                ..crate::hex(0x000000)
            },
            pressed,
        );
        let focus = focus_of(self.id.clone(), window, cx);
        let focused =
            !self.disabled && shows_focus(&focus, window) || self.preview == Preview::Focused;
        let selector = self.id.clone();
        let label = self.label.or_else(|| self.text.clone());

        let mut button = div()
            .id(self.id)
            .debug_selector(move || selector.to_string())
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(dp(4.0))
            .h(dp(self.height.unwrap_or(look.height)))
            .rounded(dp(look.radius))
            .text_size(dp(look.text))
            .text_color(ink)
            .whitespace_nowrap()
            .role(Role::Button)
            .children(self.icon.map(|(name, size)| icon(name, size, ink)))
            .children(self.text.clone().filter(|_| self.fitted.is_none()))
            .children(
                self.text
                    .filter(|_| self.fitted.is_some())
                    .map(|text| div().min_w_0().px(dp(3.0)).truncate().child(text)),
            )
            .children(focused.then(|| focus_ring(theme.focus_line, look.radius)));
        if self.stacked {
            button = button.flex_col().gap(dp(1.0)).text_size(dp(9.5));
        }
        if let Some(points) = self.fitted {
            button = button.text_size(dp(points)).overflow_hidden();
        }
        if self.grow {
            button = button.flex_1().min_w_0();
        } else if let Some(least) = self.min_width {
            button = button.min_w(dp(least)).px(dp(5.0));
        } else if let Some(width) = self.width.or(look.width) {
            button = button.w(dp(width));
        } else {
            button = button.px(dp(7.0));
        }
        if let Some(label) = label {
            button = button.aria_label(label);
        }
        if let Some(text) = self.tooltip {
            button = button.tooltip(crate::tooltip(text));
        }
        if let Some(on) = self.on {
            button = button.aria_toggled(if on { Toggled::True } else { Toggled::False });
        }
        if self.look == ButtonLook::Face {
            button = button.border_dp(0.5).border_color(theme.button_line);
        }
        let shown = match self.preview {
            Preview::Hover => Some(over),
            Preview::Pressed => Some(down),
            _ => face,
        };
        if let Some(color) = shown {
            button = button.bg(color);
        }
        if self.disabled {
            return button.opacity(0.4);
        }
        let (click, flip) = (self.click, self.flip);
        keep_press(button)
            .track_focus(&focus)
            .hover(move |style| style.bg(over))
            .active(move |style| style.bg(down))
            // Enter and Space press the button (GPUI clicks it as the key comes up) and do
            // nothing else around it.
            .on_key_down(|event, _, cx| {
                let key = &event.keystroke;
                if !key.modifiers.modified() && matches!(key.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                }
            })
            .on_click(move |_, window, cx| {
                if let Some(click) = &click {
                    click(window, cx);
                }
                if let Some(flip) = &flip {
                    flip(!on, window, cx);
                }
            })
    }
}
