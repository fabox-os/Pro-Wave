//! The text field in each of its states, and a table with a sorted column and both scrollbars.

use gpui::{
    div, AnyElement, AppContext, Context, Entity, EntityInputHandler, IntoElement, ParentElement,
    Render, SharedString, Styled, Window,
};
use prowave_ui_kit::{dp, Column, DpStyled, Grow, Splitter, Table, TextField, Theme, FONT_FAMILY};

pub(crate) struct Fields {
    /// Each with the state it shows.
    lines: Vec<(&'static str, Entity<TextField>)>,
    notes: Entity<TextField>,
    table: Entity<Table>,
}

impl Fields {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut line = |name: &'static str, text: &str| {
            let field = cx.new(|cx| {
                let mut field = TextField::new(name, window, cx).placeholder("Search Sounds");
                field.set_text(text, cx);
                field
            });
            (name, field)
        };
        let lines = vec![
            line("empty", ""),
            line("idle", "Audio 1"),
            line("composing", "Track "),
            line("disabled", "Cannot be changed"),
            line(
                "long",
                "A name far too long for its field, cut at the edge of the box",
            ),
            line("focused and selected", "Bass drum loop 92 BPM"),
        ];
        let (composing, disabled, focused) =
            (lines[2].1.clone(), lines[3].1.clone(), lines[5].1.clone());
        composing.update(cx, |field, cx| {
            // What a romaji input method shows before it converts: underlined.
            field.replace_and_mark_text_in_range(None, "nihongo", Some(7..7), window, cx);
        });
        disabled.update(cx, |field, cx| field.set_disabled(true, cx));
        let notes = cx.new(|cx| {
            let mut notes = TextField::new("notes-scene", window, cx).multiline();
            let text: Vec<String> = (1..=14)
                .map(|i| format!("Line {i}: a sentence long enough to wrap onto a second row."))
                .collect();
            notes.set_text(&text.join("\n"), cx);
            notes
        });
        let table = cx.new(|cx| {
            let columns = vec![
                Column::new("Name", 130.0).sortable(),
                Column::new("Type", 70.0).sortable(),
                Column::new("Manufacturer", 140.0).sortable(),
                Column::new("Latency", 70.0).end(),
            ];
            let cell = |row: usize, column: usize, _: &mut Window, _: &mut gpui::App| {
                let text = match column {
                    0 => format!("Plug-in {}", row + 1),
                    1 => "CLAP".to_string(),
                    2 => "A manufacturer".to_string(),
                    _ => format!("{}", row * 64 % 704),
                };
                SharedString::from(text).into_any_element()
            };
            Table::new("scene-table", columns, cell, cx)
        });
        table.update(cx, |table, cx| {
            table.set_rows(10_000, cx);
            table.set_sort(Some((0, true)), cx);
            table.select([2, 4, 5], cx);
        });
        focused.update(cx, |field, cx| {
            field.focus(window, cx);
            field.set_selected_text_range(5..14, window, cx);
        });
        Self {
            lines,
            notes,
            table,
        }
    }
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let rows = self.lines.iter().map(|(state, field)| {
            div()
                .flex()
                .items_center()
                .gap(dp(10.0))
                .child(div().w(dp(130.0)).text_color(theme.label).child(*state))
                .child(div().w(dp(200.0)).child(field.clone()))
        });
        let boxed = |child: AnyElement, w: f32, h: f32| {
            div()
                .w(dp(w))
                .h(dp(h))
                .border_dp(1.0)
                .border_color(theme.split)
                .child(child)
        };
        div()
            .size_full()
            .flex()
            .gap(dp(30.0))
            .p(dp(20.0))
            .bg(theme.mixer_bg)
            .font_family(FONT_FAMILY)
            .text_size(dp(11.5))
            .line_height(dp(15.0))
            .text_color(theme.text)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(dp(10.0))
                    .children(rows)
                    .child(boxed(self.notes.clone().into_any_element(), 340.0, 130.0)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(dp(10.0))
                    .child(boxed(self.table.clone().into_any_element(), 320.0, 200.0))
                    .child(
                        div()
                            .flex()
                            .w(dp(320.0))
                            .h(dp(60.0))
                            .child(div().flex_1().bg(theme.grid))
                            .child(Splitter::new("scene-split", 100.0, 40.0, 200.0, Grow::Left))
                            .child(div().w(dp(100.0)).bg(theme.inspector)),
                    ),
            )
    }
}
