//! Above the Flex Pitch grid: the scale it is corrected to, and the figures of the note
//! chosen.

use gpui::{div, Context, Div, ParentElement, Styled, Window};
use prowave_document::scales::{Scale, ROOTS};
use prowave_engine::DetectedNote;
use prowave_studio::audio_editor::pitch::{self, Figure};
use prowave_studio::crest;
use prowave_studio::flex_edit;
use prowave_studio::native_popup::Item;
use prowave_ui_kit::{dp, Button, DragValue, MenuButton, Target};

use super::super::choices::say;
use super::super::parts::caption;
use super::super::Look;
use super::controls::{bar, button};
use super::name_of;
use super::pitch::{grid_area, notes, At};
use crate::shell::editors::{Part, Surface};
use crate::shell::Shell;

/// What a pick in the scale's menus sets.
#[derive(Clone, Copy)]
enum Pick {
    Root(u8),
    Scale(Scale),
}

/// The Flex Pitch view: the bars over the grid.
pub(super) fn view(look: &Look, surface: Surface, at: At) -> Div {
    let (p, s) = (look.project(), look.view());
    let found = notes(p, s, at).ok();
    let note = found.and_then(|notes| {
        let i = s.audio_editor.selected_note?;
        notes.get(i).copied()
    });
    let settings = match note {
        Some(note) => note_controls(look, surface, at, note),
        None => bar(look, name_of(surface, "note-bar"))
            .text_color(look.theme.text_dim)
            .child(say("Click a note to edit it; drag it to change its pitch.")),
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(scale_controls(look, surface, at))
        .child(settings)
        .child(grid_area(look, Part::Pitch, surface))
}

impl Shell {
    fn open_scale_menu(
        &mut self,
        scale: bool,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = &self.session.ui.audio_editor;
        let items: Vec<Item<Pick>> = if scale {
            Scale::ALL
                .into_iter()
                .map(|s| Item::checked(s.label(), editor.scale == s, Pick::Scale(s)))
                .collect()
        } else {
            (0u8..)
                .zip(ROOTS)
                .map(|(i, name)| Item::checked(name, editor.root == i, Pick::Root(i)))
                .collect()
        };
        self.editor_menu(
            items,
            target,
            true,
            |session, pick| {
                let editor = &mut session.ui.audio_editor;
                match pick {
                    Pick::Root(root) => editor.root = root,
                    Pick::Scale(scale) => editor.scale = scale,
                }
            },
            window,
            cx,
        );
    }
}

/// Root, scale and strength of Scale Quantize, Keep Formants and Reset All Notes.
fn scale_controls(look: &Look, surface: Surface, at: At) -> Div {
    let (p, s) = (look.project(), look.view());
    let editor = &s.audio_editor;
    let opened = |scale: bool| {
        let shell = look.shell.clone();
        move |target, window: &mut Window, cx: &mut gpui::App| {
            shell.update(cx, |shell, cx| {
                shell.open_scale_menu(scale, target, window, cx);
            });
        }
    };
    let amount = DragValue::new(
        name_of(surface, "amount"),
        f32::from(editor.amount),
        0.0,
        100.0,
        1.0,
    )
    .step(1.0)
    .label(say("Scale Quantize Strength"))
    .format(|v| format!("{} %", v.round()))
    .on_edit(look.figure(false, |session, v| {
        session.ui.audio_editor.amount = v.round().clamp(0.0, 100.0) as u8;
    }));
    let keep = flex_edit::audio_of(p, at.0, at.1)
        .and_then(|a| a.flex.as_ref())
        .map(|f| f.keep_formants);
    let keep = keep.map(|keep| {
        button(surface, "formants", "Keep Formants")
            .on(keep)
            .on_click(look.act(move |session| {
                pitch::set_keep_formants(&mut session.project, at, !keep);
            }))
    });
    let root = ROOTS[usize::from(editor.root % 12)];
    bar(look, name_of(surface, "scale-bar"))
        .child(caption(look, "Scale Quantize"))
        .child(
            MenuButton::pop_up(name_of(surface, "root"), root)
                .width(50.0)
                .label(say("Root"))
                .on_open(opened(false)),
        )
        .child(
            MenuButton::pop_up(name_of(surface, "scale"), editor.scale.label())
                .width(120.0)
                .label(say("Scale"))
                .on_open(opened(true)),
        )
        .child(amount)
        .child(
            button(surface, "correct", "Correct Pitch to Scale").on_click(look.act(
                move |session| {
                    pitch::correct(&session.project, &mut session.ui, at);
                },
            )),
        )
        .children(keep)
        .child(
            button(surface, "reset-all", "Reset All Notes").on_click(look.act(move |session| {
                pitch::reset_all(&mut session.project, at);
            })),
        )
}

/// The settings of the selected note.
fn note_controls(look: &Look, surface: Surface, at: At, note: DetectedNote) -> Div {
    let p = look.project();
    let was = pitch::figures(p, at, &note);
    let name = crest::note_name(pitch::pitch_of(p, at, &note).round() as i32);
    let figures = Figure::ALL.into_iter().map(|figure| {
        let (lo, hi) = figure.range();
        let unit = figure.unit();
        let id = name_of(surface, &format!("note-{figure:?}").to_lowercase());
        let control = DragValue::new(id, was.get(figure), lo, hi, (hi - lo) / 400.0)
            .label(figure.label())
            .format(move |v| {
                let tenths = (v * 10.0).round() / 10.0;
                format!("{tenths}{unit}")
            })
            .on_edit(look.figure(true, move |session, v| {
                let p = &mut session.project;
                let was = pitch::figures(p, at, &note);
                let mut now = was;
                now.put(figure, v);
                pitch::set_figures(p, at, &note, was, now);
            }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(4.0))
            .child(figure.label())
            .child(control)
    });
    bar(look, name_of(surface, "note-bar"))
        .child(
            div()
                .flex_shrink_0()
                .text_color(look.theme.text)
                .child(name),
        )
        .children(figures)
        .child(
            Button::new(name_of(surface, "reset-note"))
                .text(say("Reset Note"))
                .height(20.0)
                .min_width(24.0)
                .on_click(look.act(move |session| {
                    pitch::reset_note(&mut session.project, at, &note);
                })),
        )
}
