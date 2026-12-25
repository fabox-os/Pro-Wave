//! A slot of a channel strip: an effect, a send, an input or an output, or the empty place for
//! one. It reports what was asked of it; the menus are its owner's.
//!
//! As in the egui app (and Logic), a filled effect slot with [`Slot::zones`] has three parts:
//! the left edge bypasses, the right edge opens the plug-in menu and the middle opens the
//! plug-in. Any other slot opens its menu, which goes under it. A right click (on macOS also a
//! Control click) on a filled slot asks for its context menu, which goes at the pointer.

use std::rc::Rc;

use gpui::{
    canvas, div, App, ClickEvent, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, RenderOnce, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window,
};

use super::button::{focus_of, keep_press};
use super::{focus_ring, hovered, shows_focus, Preview};
use crate::{dp, icon, Icon, Metrics, Target, Theme};

/// The width of the two edges of a slot with zones, in points.
const EDGE_W: f32 = 14.0;

/// What kind of thing is in the slot, which colours it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlotTone {
    /// An effect or a send: blue.
    #[default]
    Plugin,
    /// An input: grey.
    Input,
    /// An output: a lighter grey.
    Output,
    /// A software instrument: green.
    Instrument,
    /// A mode, on the dark of an empty slot: what is read is in its ink.
    Field,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlotState {
    #[default]
    Active,
    /// Switched off, or in a strip that makes no sound.
    Bypassed,
    /// Its plug-in is not installed here.
    Missing,
}

/// Where the slot `id` was laid out.
struct Place(Target);

/// What the user asked of a slot. A position is where to put a menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotEvent {
    /// Open the plug-in.
    Open,
    ToggleBypass,
    /// Choose what goes in the slot.
    Menu(Point<Pixels>),
    ContextMenu(Point<Pixels>),
}

type Handler = Rc<dyn Fn(&SlotEvent, &mut Window, &mut App)>;

/// What the owner adds to the slot's element, such as dragging it and dropping on it.
type Decorate = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

#[derive(IntoElement)]
pub struct Slot {
    id: ElementId,
    text: Option<SharedString>,
    placeholder: SharedString,
    tone: SlotTone,
    state: SlotState,
    zones: bool,
    mark: Option<Icon>,
    disabled: bool,
    preview: Preview,
    on_event: Option<Handler>,
    tooltip: Option<SharedString>,
    decorate: Option<Decorate>,
    ink: Option<Rgba>,
    captioned: bool,
}

impl Slot {
    /// An empty slot. `placeholder` names it while the pointer is over it, and to screen
    /// readers.
    pub fn new(id: impl Into<ElementId>, placeholder: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: None,
            placeholder: placeholder.into(),
            tone: SlotTone::Plugin,
            state: SlotState::Active,
            zones: false,
            mark: None,
            disabled: false,
            preview: Preview::Live,
            on_event: None,
            tooltip: None,
            decorate: None,
            ink: None,
            captioned: false,
        }
    }

    /// The colour of its text and marks, instead of its tone's.
    pub fn ink(mut self, color: Rgba) -> Self {
        self.ink = Some(color);
        self
    }

    /// An empty slot names itself all the time, as the inspector's do.
    pub fn captioned(mut self, captioned: bool) -> Self {
        self.captioned = captioned;
        self
    }

    /// Shown when the pointer rests on it.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Gives the slot's element to `decorate` once it is made: for what a slot does not do by
    /// itself, such as being dragged or taking a drop.
    pub fn decorate(
        mut self,
        decorate: impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static,
    ) -> Self {
        self.decorate = Some(Box::new(decorate));
        self
    }

    /// Fills it.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn tone(mut self, tone: SlotTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn state(mut self, state: SlotState) -> Self {
        self.state = state;
        self
    }

    /// Gives a filled slot its three parts: bypass, open, menu.
    pub fn zones(mut self) -> Self {
        self.zones = true;
        self
    }

    /// A small icon at the left of the text, such as an input's channel format.
    pub fn mark(mut self, mark: Icon) -> Self {
        self.mark = Some(mark);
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

    pub fn on_event(
        mut self,
        on_event: impl Fn(&SlotEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_event = Some(Rc::new(on_event));
        self
    }
}

fn face(tone: SlotTone, state: SlotState, theme: &Theme) -> (Rgba, Rgba) {
    match (state, tone) {
        (SlotState::Bypassed, _) => (theme.slot_bypassed, theme.text_dim),
        (SlotState::Missing, _) => (theme.slot_missing, theme.text),
        (SlotState::Active, SlotTone::Plugin) => (theme.insert, theme.text),
        (SlotState::Active, SlotTone::Input) => (theme.slot_input, theme.text),
        (SlotState::Active, SlotTone::Output) => (theme.slot_output, theme.text),
        (SlotState::Active, SlotTone::Instrument) => (theme.slot_instrument, theme.text),
        (SlotState::Active, SlotTone::Field) => (theme.slot_empty, theme.text),
    }
}

/// The event a click asks for, or the context menu if it was a Control click on macOS.
fn asked(click: &ClickEvent, filled: bool, event: SlotEvent) -> SlotEvent {
    let control = cfg!(target_os = "macos") && click.modifiers().control;
    if control && filled {
        SlotEvent::ContextMenu(click.position())
    } else {
        event
    }
}

impl RenderOnce for Slot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let m = *cx.global::<Metrics>();
        let radius = m.radius - 1.0;
        let filled = self.text.is_some();
        let zoned = filled && self.zones;
        let (rest, ink) = if filled {
            face(self.tone, self.state, &theme)
        } else {
            (theme.slot_empty, theme.text)
        };
        let ink = self.ink.unwrap_or(ink);
        let focus = focus_of(self.id.clone(), window, cx);
        let place = {
            let key = SharedString::from(format!("{}-place", self.id));
            let kept = window.use_keyed_state(key, cx, |_, _| Place(Target::new()));
            kept.read(cx).0.clone()
        };
        let focused =
            !self.disabled && shows_focus(&focus, window) || self.preview == Preview::Focused;
        let name = self.id.to_string();
        let lit = self.preview == Preview::Hover;
        let label = match &self.text {
            Some(text) => format!("{}: {text}", self.placeholder),
            None => self.placeholder.to_string(),
        };

        // One name for the hover group of this slot, so that slots do not light each other.
        let group = SharedString::from(format!("{name}-hover"));
        let chevrons = |group: SharedString| {
            div()
                .absolute()
                .right(dp(2.0))
                .invisible()
                .group_hover(group, |style| style.visible())
                .child(icon(Icon::ChevronUpDown, 10.0, ink))
        };

        let mut slot = div()
            .id(self.id.clone())
            .debug_selector({
                let name = name.clone();
                move || name
            })
            .group(group.clone())
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(dp(3.0))
            .w_full()
            .h(dp(m.slot_h))
            .px(dp(1.0))
            .rounded(dp(radius))
            // "Channel EQ" fits a 69 point strip, as in Logic.
            .text_size(dp(10.0))
            .line_height(dp(m.slot_h))
            .text_color(ink)
            .whitespace_nowrap()
            .role(Role::Button)
            .aria_label(SharedString::from(label))
            .bg(if lit { hovered(rest) } else { rest })
            .child({
                let place = place.clone();
                canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| ())
                    .absolute()
                    .size_full()
            });
        match self.text {
            Some(text) => {
                slot = slot
                    .children(self.mark.map(|mark| icon(mark, 9.0, ink)))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(text),
                    );
            }
            // The empty slot shows what it is while the pointer is over it.
            None => {
                let placeholder = div().child(self.placeholder.clone());
                slot = slot
                    .child(if lit || self.captioned {
                        placeholder
                    } else {
                        placeholder
                            .invisible()
                            .group_hover(group.clone(), |style| style.visible())
                    })
                    .child(if lit {
                        chevrons(group.clone()).visible()
                    } else {
                        chevrons(group.clone())
                    });
            }
        }
        slot = slot.children(focused.then(|| focus_ring(theme.focus_line, radius)));
        if let Some(text) = self.tooltip {
            slot = slot.tooltip(crate::tooltip(text));
        }
        if self.disabled {
            return slot.opacity(0.4);
        }
        if let Some(decorate) = self.decorate {
            slot = decorate(slot);
        }

        let handler = self.on_event;
        let send = move |event: SlotEvent, window: &mut Window, cx: &mut App| {
            if let Some(handler) = &handler {
                handler(&event, window, cx);
            }
        };
        slot = keep_press(slot)
            .track_focus(&focus)
            .hover(move |style| style.bg(hovered(rest)));
        let context = send.clone();
        slot = slot.on_aux_click(move |click, window, cx| {
            if click.is_right_click() && filled {
                context(SlotEvent::ContextMenu(click.position()), window, cx);
            }
        });
        let under = move |place: &Target| SlotEvent::Menu(place.get().bottom_left());
        if !zoned {
            return slot.on_click(move |click, window, cx| {
                send(asked(click, filled, under(&place)), window, cx);
            });
        }

        // Enter and Space open the plug-in; the other parts need the pointer.
        let keys = send.clone();
        slot = slot.on_key_down(move |event, window, cx| {
            let key = &event.keystroke;
            if !key.modifiers.modified() && matches!(key.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                keys(SlotEvent::Open, window, cx);
            }
        });
        let zone = |part: &'static str, mark: Option<Icon>| {
            let group = SharedString::from(format!("{name}-{part}"));
            let selector = format!("{name}-{part}");
            div()
                .id(part)
                .debug_selector(move || selector)
                .group(group.clone())
                .absolute()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .justify_center()
                .children(mark.map(|mark| {
                    let part = div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size_full()
                        .rounded(dp(radius))
                        .bg(hovered(rest))
                        .child(icon(mark, 10.0, ink));
                    if lit {
                        part
                    } else {
                        part.invisible().group_hover(group, |style| style.visible())
                    }
                }))
        };
        let (bypass, open, menu) = (send.clone(), send.clone(), send);
        slot.child(
            zone("bypass", Some(Icon::Power))
                .left_0()
                .w(dp(EDGE_W))
                .on_click(move |click, window, cx| {
                    let event = asked(click, true, SlotEvent::ToggleBypass);
                    bypass(event, window, cx);
                }),
        )
        .child(
            zone("open", None)
                .left(dp(EDGE_W))
                .right(dp(EDGE_W))
                .on_click(move |click, window, cx| {
                    open(asked(click, true, SlotEvent::Open), window, cx);
                }),
        )
        .child(
            zone("menu", Some(Icon::ChevronUpDown))
                .right_0()
                .w(dp(EDGE_W))
                .on_click(move |click, window, cx| {
                    menu(asked(click, true, under(&place)), window, cx);
                }),
        )
    }
}
