//! The Audio FX slots, which are dragged from one place to another, and the sends.

use gpui::{
    div, prelude::FluentBuilder as _, AppContext, Context, Div, Entity, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window,
};
use prowave_document::i18n::trf;
use prowave_document::model::{TrackKind, MAX_SENDS};
use prowave_studio::mixer::insert_move::InsertAt;
use prowave_studio::mixer::{edit, menus, MASTER_STRIP};
use prowave_ui_kit::{dp, DpStyled, Icon, Knob, Slot, SlotState, Theme};

use super::{blank, inactive, row, track, Ids, Rows, SENDS_H};
use crate::shell::controls::Param;
use crate::shell::{texts, Look, Shell, SlotKind, StripKey};

/// An effect being dragged: where it was taken from.
#[derive(Clone)]
struct DraggedInsert {
    pub from: InsertAt,
    pub name: SharedString,
}

/// What follows the pointer while an effect is dragged.
struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        div()
            .px(dp(6.0))
            .py(dp(1.0))
            .rounded(dp(3.0))
            .bg(t.insert)
            .text_color(t.text)
            .text_size(dp(10.0))
            .opacity(0.85)
            .child(self.0.clone())
    }
}

/// Makes the element of an Audio FX slot take a dragged effect, and be dragged itself when it
/// holds one. Option (Alt) drops a copy.
fn draggable(
    shell: Entity<Shell>,
    to: InsertAt,
    held: Option<SharedString>,
) -> impl FnOnce(Stateful<Div>) -> Stateful<Div> {
    move |element| {
        element
            .when_some(held, |element, name| {
                element.on_drag(DraggedInsert { from: to, name }, |dragged, _, _, cx| {
                    let name = dragged.name.clone();
                    cx.new(|_| Ghost(name))
                })
            })
            .drag_over::<DraggedInsert>(|style, _, _, cx| {
                let line = cx.global::<Theme>().focus_line;
                style.border_dp(1.0).border_color(line)
            })
            .on_drop(move |dragged: &DraggedInsert, window, cx| {
                let copy = window.modifiers().alt;
                let from = dragged.from;
                shell.update(cx, |shell, cx| {
                    shell.drop_insert(from, to, copy, window, cx);
                });
            })
    }
}

pub(super) fn inserts(look: &Look, ids: Ids, rows: Rows) -> Div {
    let key = ids.key;
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .px(dp(4.0))
        .h(dp(rows.inserts as f32 * look.m.slot_pitch))
        .gap(dp(look.m.slot_pitch - look.m.slot_h));
    let channel = match key {
        StripKey::Track(i) => i,
        StripKey::StereoOut => MASTER_STRIP,
        StripKey::Master => return column,
    };
    let chain = edit::strip_inserts(look.project(), channel);
    let silent = inactive(look, key);
    // With more effects than rows, the last row counts the ones out of sight.
    let shown = if chain.len() > rows.inserts {
        rows.inserts - 1
    } else {
        rows.inserts
    };
    let column = (0..shown).fold(column, |column, k| {
        let at = (channel, k);
        if k > chain.len() || (k == chain.len() && k >= prowave_engine::MAX_INSERTS) {
            // A drop below the chain puts the effect at its end.
            let place = blank(look, look.theme.slot_empty).id(ids.id(&format!("fx{k}")));
            return column.child(draggable(look.shell.clone(), at, None)(place));
        }
        let mut slot: Slot = ids
            .slot(&format!("fx{k}"), "Audio FX")
            .on_event(look.slot(key, SlotKind::Effect(k)));
        let mut name = None;
        if let Some(fx) = chain.get(k) {
            let missing = fx.hosted != 0 && prowave_document::hosted_plugins::missing(fx.hosted);
            // A slot that makes no sound is grey whether or not its plug-in is installed.
            let state = if fx.bypass || silent {
                SlotState::Bypassed
            } else if missing {
                SlotState::Missing
            } else {
                SlotState::Active
            };
            if missing {
                slot = slot.tooltip(menus::missing_note(fx.hosted));
            }
            name = Some(SharedString::from(fx.name()));
            slot = slot.text(fx.name()).zones().state(state);
        }
        column.child(slot.decorate(draggable(look.shell.clone(), at, name)))
    });
    column.children((chain.len() > shown).then(|| {
        blank(look, look.theme.slot_empty)
            .text_color(look.theme.text_dim)
            .child(format!("+{}", chain.len() - shown))
    }))
}

/// The sends of the strip, and the empty slot that makes one.
pub(super) fn sends(look: &Look, ids: Ids, rows: Rows) -> Div {
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .h(dp(rows.sends as f32 * SENDS_H));
    // An Aux takes its signal from a bus: it has no sends of its own.
    let Some((i, t)) =
        track(look, ids.key).filter(|(_, t)| !matches!(t.kind, TrackKind::Aux | TrackKind::Vca))
    else {
        return column;
    };
    let shown = if t.sends.len() > rows.sends {
        rows.sends.saturating_sub(1)
    } else {
        rows.sends
    };
    let silent = inactive(look, ids.key);
    let column = (0..shown).fold(column, |column, k| {
        if k > t.sends.len() || (k == t.sends.len() && k >= MAX_SENDS) {
            return column.child(row(SENDS_H));
        }
        let name = if k == 0 {
            "send".to_string()
        } else {
            format!("send{k}")
        };
        let send = t.sends.get(k);
        let mut slot = ids
            .slot(&name, "Sends")
            .on_event(look.slot(ids.key, SlotKind::Send(k)));
        if let Some(send) = send {
            if let Some(bus) = send.bus {
                slot = slot.text(trf("Bus {}", &[&bus]));
                if silent {
                    slot = slot.state(SlotState::Bypassed);
                }
                // The eye Logic shows on a send taken before the fader.
                if send.pre {
                    slot = slot.mark(Icon::Eye);
                }
            }
        }
        let knob = send.map(|send| {
            let id = ids.id(&format!("send{k}-level"));
            Knob::send(id, send.level)
                .format(texts::send)
                .on_edit(look.edit(Param::Send(i, k)))
        });
        column.child(
            row(SENDS_H)
                .gap(dp(2.0))
                .child(div().flex_1().min_w_0().child(slot))
                .children(knob),
        )
    });
    column.children((t.sends.len() > shown).then(|| {
        row(SENDS_H)
            .text_color(look.theme.text_dim)
            .child(format!("+{}", t.sends.len() - shown))
    }))
}
