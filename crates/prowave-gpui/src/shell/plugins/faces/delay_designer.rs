//! Delay Designer, laid out as Logic's: the sync settings at the left, the taps on a dark blue
//! display with one button for each thing they have, the master settings at the right and the
//! selected tap's settings along the bottom. Click the display to add a tap, drag one to move
//! it, right-click it to remove it; double-click a figure of the selected tap to type it.

use gpui::{
    div, AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Rgba,
    Styled, Window,
};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Insert;
use prowave_fx::delay_designer::{bank_of, idx, taps, Tap, MAX_TAPS};
use prowave_studio::fxp_delay_designer::{add_tap, remove_tap, span_ms, Plot, TapField, View};
use prowave_ui_kit::{
    dp, hex, Button, DragValue, Edit, Pad, PadEvent, TextField, TextFieldEvent, Theme,
};

use super::super::face::Face;
use super::super::graph;
use super::super::memory::Grabbed;
use crate::shell::canvas::{alpha, Area, Canvas};
use crate::shell::panel_view::ShellPanel;
use crate::shell::Shell;

const WIDTH: f32 = 880.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const VIEWS_H: f32 = 28.0;
const DISPLAY_H: f32 = 240.0;
const BAR_H: f32 = 52.0;
const LEFT_W: f32 = 134.0;
const RIGHT_W: f32 = 184.0;
/// What the window's frame takes from the face.
const FRAME: f32 = 4.0;
const DISPLAY_W: f32 = WIDTH - 2.0 * PAD - LEFT_W - RIGHT_W - 2.0 * GAP - FRAME;
/// From the display's edge to the area the taps are in, in points.
const MARGIN: f32 = 10.0;

/// The views and the colour of each one's button, in Logic's order.
const VIEW_BUTTONS: [(View, u32); 5] = [
    (View::Cutoff, 0xb8706a),
    (View::Resonance, 0x9a9650),
    (View::Pitch, 0x58a46a),
    (View::Pan, 0x8a6aa8),
    (View::Level, 0x90a4c0),
];

pub(crate) fn size(_: &Insert) -> (f32, f32) {
    (WIDTH, 2.0 * PAD + VIEWS_H + DISPLAY_H + BAR_H + 2.0 * GAP)
}

fn tap_list(face: &Face) -> Vec<Tap> {
    taps(&face.bank()).collect()
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let list = tap_list(face);
    let selected = face.memory.tap.min(list.len().saturating_sub(1));
    let column = |params: &[usize], width: f32| {
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .content_start()
            .justify_center()
            .w(dp(width))
            .children(params.iter().map(|&p| face.control(p)))
    };
    let middle = div()
        .flex()
        .gap(dp(GAP))
        .h(dp(DISPLAY_H))
        .child(column(&[idx::SYNC, idx::GRID, idx::REF_TEMPO], LEFT_W))
        .child(display(face, &list, selected))
        .child(column(
            &[
                idx::FEEDBACK_TAP,
                idx::FEEDBACK,
                idx::DRY,
                idx::WET,
                idx::SPREAD,
                idx::TRANSPOSE,
            ],
            RIGHT_W,
        ));
    div()
        .flex()
        .flex_col()
        .gap(dp(GAP))
        .p(dp(PAD))
        .child(views(face, list.len()))
        .child(middle)
        .child(tap_bar(face, &list, selected))
        .into_any_element()
}

/// The buttons of the views and how many taps there are.
fn views(face: &Face, count: usize) -> gpui::Div {
    let buttons = VIEW_BUTTONS.iter().map(|&(view, colour)| {
        let colour = hex(colour);
        let pick = face.remember(move |m| m.tap_view = view);
        let button = Button::new(face.id(format!("view-{view:?}")))
            .text(view.name())
            .width(96.0)
            .on(face.memory.tap_view == view)
            .lit(alpha(colour, 0.45))
            .on_toggle(move |_, window, cx| pick(window, cx));
        div()
            .border_1()
            .border_color(colour)
            .rounded(dp(4.0))
            .child(button)
    });
    let count = div()
        .id(face.id("tap-count"))
        .debug_selector({
            let name = face.id("tap-count");
            move || name.to_string()
        })
        .text_color(face.theme.text_dim)
        .child(trf("Taps: {} of {}", &[&count, &MAX_TAPS]));
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(dp(VIEWS_H))
        .child(div().flex().gap(dp(6.0)).children(buttons))
        .child(count)
}

/// The plot of the taps within a display of this size, with the time at its right edge.
fn plot_of(span: f32) -> Plot {
    Plot {
        width: DISPLAY_W - 2.0 * MARGIN,
        height: DISPLAY_H - 2.0 * MARGIN,
        span,
    }
}

fn display(face: &Face, list: &[Tap], selected: usize) -> impl IntoElement {
    let view = face.memory.tap_view;
    let span = face
        .memory
        .grabbed
        .map_or_else(|| span_ms(list), |g| g.span);
    let plot = plot_of(span);
    let shown: Vec<Tap> = list.to_vec();
    let paint = move |c: &mut Canvas, a: Area, theme: Theme| {
        c.shaded(
            &[
                (a.x, a.y),
                (a.right(), a.y),
                (a.right(), a.bottom()),
                (a.x, a.bottom()),
            ],
            hex(0x14223f),
            hex(0x34567c),
        );
        let area = a.shrunk(MARGIN, MARGIN);
        for k in 1..10 {
            let x = area.x + area.w * k as f32 / 10.0;
            c.rect(
                Area::new(x, a.y, 1.0, a.h),
                alpha(crate::shell::canvas::WHITE, 0.07),
            );
        }
        let base = area.y + area.h * (1.0 - view.base());
        c.rect(
            Area::new(area.x, base, area.w, 1.0),
            alpha(crate::shell::canvas::WHITE, 0.18),
        );
        c.text(a.x + 6.0, a.bottom() - 8.0, 9.0, theme.text_dim, "0 ms");
        let end = format!("{:.1} s", plot.span / 1000.0);
        c.text_right(a.right() - 6.0, a.bottom() - 8.0, 9.0, theme.text_dim, &end);
        for (i, t) in shown.iter().enumerate() {
            let (x, y) = plot.place(t, view);
            let (x, y) = (area.x + x, area.y + y);
            let colour: Rgba = if t.mute { hex(0x70767e) } else { hex(0x6fd6e6) };
            c.rect(
                Area::new(x - 1.0, y.min(base), 2.0, (y - base).abs()),
                colour,
            );
            c.round(Area::new(x - 4.5, y - 4.5, 9.0, 9.0), 4.5, colour);
            if i == selected {
                c.outline(
                    Area::new(x - 8.0, y - 8.0, 16.0, 16.0),
                    8.0,
                    1.5,
                    crate::shell::canvas::WHITE,
                );
            }
            let number = format!("{}", i + 1);
            let width = c.width_of(&number, 9.0);
            c.text(x - width / 2.0, a.y + 8.0, 9.0, colour, &number);
        }
    };
    let (shell, key) = (face.shell.clone(), face.key);
    let pad = Pad::new(face.id("taps"))
        .cursor(gpui::CursorStyle::Crosshair)
        .on_event(move |&event, window, cx| {
            shell.update(cx, |shell, cx| shell.tap_pad(key, event, window, cx));
        });
    graph::graph(
        face.id("tap-display"),
        (DISPLAY_W, DISPLAY_H),
        paint,
        [pad.into_any_element()],
    )
}

/// The selected tap's settings, as Logic's tap parameter bar.
fn tap_bar(face: &Face, list: &[Tap], selected: usize) -> gpui::Div {
    let bar = div()
        .flex()
        .items_center()
        .justify_between()
        .h(dp(BAR_H))
        .px(dp(8.0))
        .rounded(dp(5.0))
        .bg(hex(0xcfe0f6))
        .text_color(hex(0x1c2a3c))
        .text_size(dp(11.0));
    let Some(tap) = list.get(selected).copied() else {
        return bar.child(
            div()
                .id(face.id("tap-none"))
                .debug_selector({
                    let name = face.id("tap-none");
                    move || name.to_string()
                })
                .child(tr("Click the display to add a tap.")),
        );
    };
    let cell = |name: &str, control: AnyElement| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(div().text_size(dp(9.0)).child(name.to_string()))
            .child(control)
    };
    let fields = TapField::ALL.map(|field| {
        let value = field.get(&tap);
        let typed = face.memory.typing == Some(field);
        let control = match face.field.clone().filter(|_| typed) {
            Some(entity) => div()
                .w(dp(70.0))
                .text_color(face.theme.text)
                .child(entity)
                .into_any_element(),
            None => number(face, field, value, selected),
        };
        cell(field.name(), control)
    });
    let mute = {
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.change_taps(key, window, cx, |list| {
                if let Some(t) = list.get_mut(selected) {
                    t.mute = !t.mute;
                }
            });
        });
        Button::new(face.id("tap-mute"))
            .text(tr("Mute"))
            .width(48.0)
            .on(tap.mute)
            .on_toggle(move |_, window, cx| run(window, cx))
    };
    let delete = {
        let run = face.on_shell(move |shell, key, window, cx| {
            shell.delete_tap(key, selected, window, cx);
        });
        Button::new(face.id("tap-delete"))
            .text(tr("Delete"))
            .width(56.0)
            .on_click(move |window, cx| run(window, cx))
    };
    bar.child(
        div()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(trf("Tap {}", &[&(selected + 1)])),
    )
    .children(fields)
    .child(mute)
    .child(delete)
}

/// A figure of the selected tap: dragged up and down, double-clicked to type it.
fn number(face: &Face, field: TapField, value: f32, selected: usize) -> AnyElement {
    let (lo, hi) = field.range();
    let type_it = face.remember(move |m| m.typing = Some(field));
    DragValue::new(
        face.id(format!("tap-{field:?}")),
        value,
        lo,
        hi,
        field.per_point(),
    )
    .bare()
    .ink(hex(0x1c2a3c))
    .width(70.0)
    .height(22.0)
    .label(field.name())
    .format(move |v| field.text(v))
    .on_edit(face.bank_edit(move |bank, v| {
        let mut list: Vec<Tap> = taps(bank).collect();
        if let Some(t) = list.get_mut(selected) {
            field.set(t, v);
            *bank = bank_of(&list);
        }
    }))
    .on_reset(move |window, cx| type_it(window, cx))
    .into_any_element()
}

impl Shell {
    /// Changes the taps of the window's Delay Designer in one step.
    fn change_taps(
        &mut self,
        key: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Vec<Tap>),
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let mut list: Vec<Tap> =
            taps(&prowave_document::fx_banks::of(insert.kind, insert.bank)).collect();
        change(&mut list);
        self.plugin_bank(key, &bank_of(&list), window, cx);
    }

    fn delete_tap(&mut self, key: u32, tap: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let mut selected = self.plugins.memories.of(insert.id).tap;
        self.change_taps(key, window, cx, |list| {
            remove_tap(list, tap, &mut selected);
        });
        self.remember(key, |m| m.tap = selected, window, cx);
    }

    /// The pointer on the display of the taps.
    fn tap_pad(&mut self, key: u32, event: PadEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, insert)) = self.plugin(key) else {
            // The window closed under a drag: what it did is still one step.
            if matches!(event, PadEvent::Up { dragged: true, .. }) {
                self.drag_dropped(window, cx);
            }
            return;
        };
        let memory = self.plugins.memories.of(insert.id);
        let list: Vec<Tap> =
            taps(&prowave_document::fx_banks::of(insert.kind, insert.bank)).collect();
        let view = memory.tap_view;
        let inside = |(x, y): (f32, f32)| (x - MARGIN, y - MARGIN);
        let plot = plot_of(span_ms(&list));
        match event {
            PadEvent::Down { at, .. } => {
                let hit = plot.hit(&list, view, inside(at));
                let change = |m: &mut super::super::memory::Memory| {
                    m.typing = None;
                    m.grabbed = hit.map(|tap| Grabbed {
                        tap,
                        span: plot.span,
                        moved: false,
                    });
                    m.tap = hit.unwrap_or(m.tap);
                };
                self.remember(key, change, window, cx);
            }
            PadEvent::Drag { at, .. } => {
                let Some(grabbed) = memory.grabbed else {
                    return;
                };
                if !grabbed.moved {
                    self.plugins.memories.of_mut(insert.id).grabbed = Some(Grabbed {
                        moved: true,
                        ..grabbed
                    });
                    self.plugin_bank_edit(key, Edit::Begin, |_, _| {}, window, cx);
                }
                let plot = plot_of(grabbed.span);
                let change = |bank: &mut Vec<f32>, _| {
                    let mut list: Vec<Tap> = taps(bank).collect();
                    if let Some(t) = list.get_mut(grabbed.tap) {
                        plot.move_tap(t, view, inside(at));
                        *bank = bank_of(&list);
                    }
                };
                self.plugin_bank_edit(key, Edit::Change(0.0), change, window, cx);
            }
            PadEvent::Up { at, dragged } => {
                self.plugins.memories.of_mut(insert.id).grabbed = None;
                match memory.grabbed {
                    Some(g) if g.moved => {
                        self.plugin_bank_edit(key, Edit::End, |_, _| {}, window, cx);
                    }
                    None if !dragged => {
                        let mut new = None;
                        self.change_taps(key, window, cx, |list| {
                            new = add_tap(list, plot, view, inside(at));
                        });
                        if let Some(new) = new {
                            self.remember(key, |m| m.tap = new, window, cx);
                        }
                    }
                    _ => {}
                }
                self.tick(window, cx);
            }
            PadEvent::Secondary { at } => {
                if let Some(tap) = plot.hit(&list, view, inside(at)) {
                    self.delete_tap(key, tap, window, cx);
                }
            }
        }
    }

    /// What was typed for a figure of the selected tap; `None` leaves it.
    fn type_tap(
        &mut self,
        key: u32,
        text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, insert)) = self.plugin(key) else {
            return;
        };
        let memory = self.plugins.memories.of(insert.id);
        let Some(field) = memory.typing else {
            return;
        };
        if let Some(value) = text.and_then(|t| field.parse(t)) {
            self.change_taps(key, window, cx, |list| {
                let selected = memory.tap.min(list.len().saturating_sub(1));
                if let Some(t) = list.get_mut(selected) {
                    field.set(t, value);
                }
            });
        }
        self.remember(key, |m| m.typing = None, window, cx);
    }
}

impl ShellPanel {
    /// Keeps the field a tap's figure is typed in, when the window shows Delay Designer.
    pub(crate) fn follow_tap_field(
        &mut self,
        key: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fields.len() == 2 {
            let field = cx.new(|cx| TextField::new(format!("fx{key}-tap-value"), window, cx));
            let events = cx.subscribe_in(&field, window, move |panel, _, event, window, cx| {
                let text = match event {
                    TextFieldEvent::Commit { text, .. } => Some(text.to_string()),
                    TextFieldEvent::Cancel => None,
                    TextFieldEvent::Changed(_) => return,
                };
                panel.shell().update(cx, |shell, cx| {
                    shell.type_tap(key, text.as_deref(), window, cx);
                });
            });
            self.fields.push((field, events));
        }
        let shell = self.shell().read(cx);
        let typed = shell.plugin(key).and_then(|(_, insert)| {
            let memory = shell.plugins.memories.of(insert.id);
            let field = memory.typing?;
            let list: Vec<Tap> =
                taps(&prowave_document::fx_banks::of(insert.kind, insert.bank)).collect();
            let tap = list.get(memory.tap.min(list.len().saturating_sub(1)))?;
            Some((field, field.get(tap)))
        });
        let opened = typed.map(|(field, _)| field) != self.typing;
        self.typing = typed.map(|(field, _)| field);
        let (Some((_, value)), true, Some((entity, _))) = (typed, opened, self.fields.get(2))
        else {
            return;
        };
        let entity = entity.clone();
        // Not before the field has been drawn once, as the setting's name.
        cx.defer_in(window, move |_, window, cx| {
            entity.update(cx, |field, cx| {
                field.set_text(&format!("{}", (value * 10.0).round() / 10.0), cx);
                field.select_all(cx);
                field.focus(window, cx);
            });
        });
    }
}
