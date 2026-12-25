//! What these windows are made of: labelled rows, check boxes, pop-ups and figures that are
//! dragged or, after a double click, typed.

use std::rc::Rc;

use gpui::{
    div, AnyElement, AnyWindowHandle, AppContext, Context, Div, Entity, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window,
};
use prowave_document::model::{MAX_COUNT_IN_BARS, MAX_TUNING_HZ, MIN_CLICK_DB, MIN_TUNING_HZ};
use prowave_studio::low_latency::MAX_LIMIT_MS;
use prowave_studio::native_popup::Item;
use prowave_studio::new_track_dialog::MAX_COUNT;
use prowave_studio::recording_delay::MOST;
use prowave_studio::session::Session;
use prowave_ui_kit::{
    dp, tooltip, Anchoring, Button, ButtonLook, CommitBy, DragValue, Edit, Icon, MenuButton,
    MenuSpec, Slider, Taper, TextField, TextFieldEvent,
};

use super::super::choices::{say, studio_menu};
use super::super::{Look, Shell};

/// The width of a row's label.
const LABEL_W: f32 = 150.0;
/// The most characters typed as a figure.
const MAX_FIGURE: usize = 12;

/// A number of these windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Figure {
    ClickVolume,
    CountInBars,
    Tuning,
    LatencyLimit,
    RecordingDelay,
    TrackCount,
}

/// The figure being typed.
pub(in crate::shell) struct Typing {
    pub(super) figure: Figure,
    pub(super) window: AnyWindowHandle,
    pub(super) field: Entity<TextField>,
    /// A floating window of its own has still to give the field the keyboard.
    pub(super) fresh: bool,
    _events: Subscription,
}

impl Figure {
    pub(super) fn id(self) -> &'static str {
        match self {
            Figure::ClickVolume => "click-volume",
            Figure::CountInBars => "count-in-bars",
            Figure::Tuning => "tuning",
            Figure::LatencyLimit => "latency-limit",
            Figure::RecordingDelay => "recording-delay-samples",
            Figure::TrackCount => "new-track-count",
        }
    }

    fn range(self) -> (f32, f32) {
        match self {
            Figure::ClickVolume => (MIN_CLICK_DB, 0.0),
            Figure::CountInBars => (1.0, MAX_COUNT_IN_BARS as f32),
            Figure::Tuning => (MIN_TUNING_HZ, MAX_TUNING_HZ),
            Figure::LatencyLimit => (0.0, MAX_LIMIT_MS),
            Figure::RecordingDelay => (-MOST as f32, MOST as f32),
            Figure::TrackCount => (1.0, MAX_COUNT as f32),
        }
    }

    /// Whether it takes whole numbers only.
    fn whole(self) -> bool {
        matches!(
            self,
            Figure::CountInBars | Figure::RecordingDelay | Figure::TrackCount
        )
    }

    /// What a point of drag adds.
    fn per_point(self) -> f32 {
        if self == Figure::RecordingDelay {
            1.0
        } else {
            0.1
        }
    }

    pub(super) fn get(self, s: &Session) -> f32 {
        let (p, ui) = (&s.project, &s.ui);
        match self {
            Figure::ClickVolume => p.click_volume_db,
            Figure::CountInBars => p.count_in_bars as f32,
            Figure::Tuning => p.tuning_hz,
            Figure::LatencyLimit => ui.low_latency.limit_ms,
            Figure::RecordingDelay => ui.recording_delay.samples as f32,
            Figure::TrackCount => ui.new_track.count.max(1) as f32,
        }
    }

    fn set(self, s: &mut Session, value: f32) {
        let (low, high) = self.range();
        let value = value.clamp(low, high);
        let value = if self.whole() { value.round() } else { value };
        let (p, ui) = (&mut s.project, &mut s.ui);
        match self {
            Figure::ClickVolume => p.click_volume_db = value,
            Figure::CountInBars => p.count_in_bars = value as _,
            Figure::Tuning => p.tuning_hz = value,
            Figure::LatencyLimit => ui.low_latency.limit_ms = value,
            Figure::RecordingDelay => ui.recording_delay.samples = value as i32,
            Figure::TrackCount => ui.new_track.count = value as u32,
        }
    }

    /// Keeps the settings that are not the project's.
    fn save(self, s: &mut Session) {
        match self {
            Figure::LatencyLimit => s.ui.low_latency.save(),
            Figure::RecordingDelay => s.ui.recording_delay.save(),
            _ => {}
        }
    }

    pub(super) fn text(self, value: f32) -> String {
        match self {
            Figure::ClickVolume => format!("{value:.1} dB"),
            Figure::Tuning => format!("{value:.1} Hz"),
            Figure::LatencyLimit => format!("{value:.1} ms"),
            _ => format!("{value:.0}"),
        }
    }

    /// The number typed, without its unit.
    fn parse(text: &str) -> Option<f32> {
        let number = text
            .trim()
            .trim_end_matches(|c: char| c.is_alphabetic() || c == ' ')
            .replace(',', ".");
        number.parse::<f32>().ok().filter(|v| v.is_finite())
    }
}

impl Shell {
    /// Follows a drag of a figure or of its slider.
    fn edit_figure(
        &mut self,
        figure: Figure,
        gesture: Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match gesture {
            Edit::Begin => self.driver.dragging = true,
            Edit::Change(value) => {
                figure.set(&mut self.session, value);
                self.tick(window, cx);
            }
            Edit::End => {
                figure.save(&mut self.session);
                self.driver.dragging = false;
                self.acted(window, cx);
            }
        }
    }

    /// A double click on a figure: a field takes its place.
    fn type_figure(&mut self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) {
        let home = self.home_focus(window).clone();
        let name = format!("{}-typed", figure.id());
        let field = cx.new(|cx| {
            TextField::new(name, window, cx)
                .limit(MAX_FIGURE)
                .home(home)
        });
        let now = figure.get(&self.session);
        let text = match figure.whole() {
            true => format!("{now:.0}"),
            false => format!("{}", (now * 10.0).round() / 10.0),
        };
        // A window of its own gives the keyboard away until it has drawn the field.
        let fresh = self.panel_of(window).is_some();
        field.update(cx, |field, cx| {
            field.set_text(&text, cx);
            field.select_all(cx);
            if !fresh {
                field.focus(window, cx);
            }
        });
        let events = cx.subscribe_in(&field, window, move |shell, _, event, window, cx| {
            let (typed, enter) = match event {
                TextFieldEvent::Commit { text, by } => {
                    (Figure::parse(text), *by == CommitBy::Enter)
                }
                TextFieldEvent::Cancel => (None, false),
                TextFieldEvent::Changed(_) => return,
            };
            shell.typing_figure = None;
            if let Some(value) = typed {
                figure.set(&mut shell.session, value);
                figure.save(&mut shell.session);
            }
            // Return in New Tracks creates them, as its Create button does.
            if enter && figure == Figure::TrackCount {
                shell.create_from_sheet(window, cx);
            } else {
                shell.acted(window, cx);
            }
        });
        self.typing_figure = Some(Typing {
            figure,
            window: window.window_handle(),
            field,
            fresh,
            _events: events,
        });
        cx.notify();
    }
}

/// The handler of a figure's drag.
fn edit(look: &Look, figure: Figure) -> impl Fn(&Edit, &mut Window, &mut gpui::App) {
    let shell = look.shell.clone();
    move |&gesture, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.edit_figure(figure, gesture, window, cx)
        });
    }
}

/// A figure dragged up or down, or typed after a double click.
pub(super) fn figure(
    look: &Look,
    typing: Option<&Typing>,
    figure: Figure,
    enabled: bool,
) -> AnyElement {
    let here = |t: &&Typing| t.figure == figure && t.window == look.window;
    if let Some(typing) = typing.filter(here) {
        return div()
            .w(dp(72.0))
            .flex_shrink_0()
            .child(typing.field.clone())
            .into_any_element();
    }
    let (low, high) = figure.range();
    let drag = DragValue::new(
        figure.id(),
        figure.get(look.session),
        low,
        high,
        figure.per_point(),
    );
    let drag = if figure.whole() { drag.step(1.0) } else { drag };
    drag.width(72.0)
        .disabled(!enabled)
        .format(move |v| figure.text(v))
        .on_edit(edit(look, figure))
        .on_reset(look.on_shell(move |shell, window, cx| shell.type_figure(figure, window, cx)))
        .into_any_element()
}

/// The slider beside a figure.
pub(super) fn slider(look: &Look, figure: Figure, label: &str, enabled: bool) -> Slider {
    let (low, high) = figure.range();
    let id = SharedString::from(format!("{}-slider", figure.id()));
    Slider::new(id, figure.get(look.session), Taper::linear(low, high))
        .width(160.0)
        .label(say(label))
        .disabled(!enabled)
        .format(move |v| figure.text(v))
        .on_edit(edit(look, figure))
}

/// The body of a window.
pub(super) fn body() -> Div {
    div().flex().flex_col().gap(dp(8.0)).p(dp(12.0))
}

pub(in crate::shell) fn line() -> Div {
    div().flex().items_center().gap(dp(8.0)).min_h(dp(22.0))
}

/// A row: its label right-aligned, as in Logic's Settings, and its controls.
pub(in crate::shell) fn row(label: &str) -> Div {
    row_of(say(label))
}

/// [`row`] with a label that is translated already.
pub(in crate::shell) fn row_of(label: impl IntoElement) -> Div {
    line().child(
        div()
            .flex()
            .flex_shrink_0()
            .justify_end()
            .w(dp(LABEL_W))
            .child(label),
    )
}

/// A row without a label, under the controls of the others.
pub(in crate::shell) fn indented() -> Div {
    line().child(div().flex_shrink_0().w(dp(LABEL_W)))
}

pub(super) fn button(id: &'static str, text: &str) -> Button {
    Button::new(id).text(say(text)).min_width(72.0)
}

/// A box with its text beside it.
pub(in crate::shell) fn check(
    look: &Look,
    id: impl Into<SharedString>,
    text: SharedString,
    on: bool,
    enabled: bool,
    set: impl Fn(&mut Session, bool) + 'static,
) -> Div {
    let square = Button::new(id.into())
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(text.clone())
        .lit(look.theme.button_on)
        .disabled(!enabled);
    let square = if on {
        square.icon(Icon::Check, 10.0)
    } else {
        square
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .min_h(dp(20.0))
        .child(look.toggle(square, on, set))
        .child(text)
}

/// A hover text over a control that takes none itself.
pub(super) fn hinted(id: &'static str, hint: &str, control: impl IntoElement) -> impl IntoElement {
    div().id(id).tooltip(tooltip(say(hint))).child(control)
}

/// A pop-up button that shows `value` and offers `items`, read as it opens.
pub(in crate::shell) fn pop_up<A: Clone + 'static>(
    look: &Look,
    id: impl Into<SharedString>,
    value: String,
    width: f32,
    items: impl Fn(&Session) -> Vec<Item<A>> + 'static,
    apply: impl Fn(&mut Session, A) + 'static,
) -> MenuButton {
    let shell = look.shell.clone();
    let apply = Rc::new(apply);
    MenuButton::pop_up(id.into(), SharedString::from(value))
        .width(width)
        .on_open(move |target, window, cx| {
            let apply = apply.clone();
            shell.update(cx, |shell, cx| {
                let menu = studio_menu(items(&shell.session));
                let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Below(target));
                shell.show(
                    spec,
                    move |shell, id, window, cx| {
                        if let Some(action) = menu.action(id) {
                            apply(&mut shell.session, action);
                            shell.acted(window, cx);
                        }
                    },
                    window,
                    cx,
                );
            });
        })
}
