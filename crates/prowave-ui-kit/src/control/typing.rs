//! Typing a figure into a value field: the field that takes its place until the edit ends.

use std::rc::Rc;

use gpui::{App, AppContext, ElementId, Entity, SharedString, Subscription, Window};

use super::gesture::OnReset;
use super::{Edit, OnEdit};
use crate::{TextField, TextFieldEvent};

/// The most characters of a typed figure.
const MAX_FIGURE: usize = 32;

/// The field of one value box while a figure is being typed into it.
#[derive(Default)]
pub(super) struct Typing {
    field: Option<(Entity<TextField>, Subscription)>,
    /// The field is new and has not been given the keyboard.
    focus: bool,
}

pub(super) fn state(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Typing> {
    let key = SharedString::from(format!("{id}-typing"));
    window.use_keyed_state(ElementId::Name(key), cx, |_, _| Typing::default())
}

/// The field to draw in place of the box, while one is open. A new one takes the keyboard as it
/// is first drawn: focused any sooner, a window that keeps the focus within itself would take it
/// back from a field it has not drawn yet.
pub(super) fn open_field(
    state: &Entity<Typing>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<TextField>> {
    let (field, focus) = state.update(cx, |typing, _| {
        let field = typing.field.as_ref().map(|(field, _)| field.clone());
        (field, std::mem::take(&mut typing.focus))
    });
    let field = field?;
    if focus {
        field.update(cx, |field, cx| field.focus(window, cx));
    }
    Some(field)
}

/// What the field is opened with.
pub(super) struct Spec {
    pub state: Entity<Typing>,
    pub id: ElementId,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub step: Option<f32>,
    pub on_edit: Option<OnEdit>,
}

/// The figure `text` asks for, within the range and on the steps; `None` when it is no number.
fn parsed(text: &str, min: f32, max: f32, step: Option<f32>) -> Option<f32> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let value: f32 = text
        .replace(',', ".")
        .replace('\u{2212}', "-")
        .parse()
        .ok()?;
    if !value.is_finite() {
        return None;
    }
    let value = match step {
        Some(step) if step >= 1.0 => (value / step).round() * step,
        _ => value,
    };
    Some(value.clamp(min, max))
}

/// What a click on the box does: puts the field there with the figure selected.
pub(super) fn opener(spec: Spec) -> OnReset {
    let spec = Rc::new(spec);
    Rc::new(move |window: &mut Window, cx: &mut App| {
        let name = SharedString::from(format!("{}-field", spec.id));
        let field = cx.new(|cx| TextField::new(name, window, cx).limit(MAX_FIGURE));
        // Three decimals are all a figure of these boxes has.
        let text = format!("{}", (spec.value * 1000.0).round() / 1000.0);
        field.update(cx, |field, cx| {
            field.set_text(&text, cx);
            field.select_all(cx);
        });
        let done = spec.clone();
        let events = window.subscribe(&field, cx, move |_, event, window, cx| {
            let text = match event {
                TextFieldEvent::Commit { text, .. } => Some(text.clone()),
                TextFieldEvent::Cancel => None,
                TextFieldEvent::Changed(_) => return,
            };
            done.state.update(cx, |typing, cx| {
                typing.field = None;
                cx.notify();
            });
            let value = text.and_then(|t| parsed(&t, done.min, done.max, done.step));
            if let (Some(value), Some(on_edit)) = (value, &done.on_edit) {
                if value != done.value {
                    for edit in [Edit::Begin, Edit::Change(value), Edit::End] {
                        on_edit(&edit, window, cx);
                    }
                }
            }
            window.refresh();
        });
        spec.state.update(cx, |typing, cx| {
            (typing.field, typing.focus) = (Some((field, events)), true);
            cx.notify();
        });
        window.refresh();
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_is_read_within_its_range_and_steps() {
        assert_eq!(parsed(" 12 ", 0.0, 127.0, Some(1.0)), Some(12.0));
        assert_eq!(parsed("12.6", 0.0, 127.0, Some(1.0)), Some(13.0));
        assert_eq!(parsed("900", 0.0, 127.0, Some(1.0)), Some(127.0));
        assert_eq!(parsed("-4", -48.0, 48.0, Some(1.0)), Some(-4.0));
        assert_eq!(parsed("0,25", 0.01, 4.0, None), Some(0.25));
        assert_eq!(parsed("loud", 0.0, 127.0, None), None);
        assert_eq!(parsed("nan", 0.0, 127.0, None), None);
    }
}
