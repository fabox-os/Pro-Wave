//! View > Show Performers: a row for every track that plays by itself. Choosing one selects its
//! region and opens its editor (the studio's `performers`).

use gpui::{div, App, Div, InteractiveElement, ParentElement, SharedString, Styled};
use prowave_studio::performers::{self, Performer};
use prowave_ui_kit::{dp, scroll_area, Button, ButtonLook, ScrollAxes};

use super::canvas::colour;
use super::editors;
use super::{Look, Shell};

/// The height of a row.
const ROW_H: f32 = 22.0;

impl Shell {
    fn open_performer(
        &mut self,
        who: Performer,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        performers::open(p, s, who);
        self.acted(window, cx);
    }
}

fn row(look: &Look, i: usize, who: Performer) -> Div {
    let p = look.project();
    let color = p.tracks.get(who.track).map(|t| colour(t.color));
    let (name, role, style, count) = performers::texts(p, who);
    let dim = look.theme.text_dim;
    let button = Button::new(("performer", i))
        .look(ButtonLook::Plain)
        .text(SharedString::from(name))
        .min_width(24.0)
        .height(18.0)
        .on_click(look.on_shell(move |shell, window, cx| {
            shell.open_performer(who, window, cx);
        }));
    let dot = div().w(dp(8.0)).h(dp(8.0)).rounded(dp(4.0));
    div()
        .debug_selector(move || format!("performer-row-{i}"))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(ROW_H))
        .px(dp(8.0))
        .child(match color {
            Some(color) => dot.bg(color),
            None => dot,
        })
        .child(button)
        .child(div().text_color(dim).child(role))
        .children(style.map(|style| div().text_color(dim).child(style)))
        .child(div().text_color(dim).child(count))
}

/// The pane's body.
pub(super) fn body(look: &Look, cx: &App) -> Div {
    let list = performers::performers(look.project());
    if list.is_empty() {
        return editors::empty(
            look,
            "No performers yet: add a Drummer region or an Aria track.",
            "New Drummer Region",
        );
    }
    let rows = list
        .into_iter()
        .enumerate()
        .fold(div().flex().flex_col().pt(dp(4.0)), |rows, (i, who)| {
            rows.child(row(look, i, who))
        });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(scroll_area(
            "performers",
            &look.scrolls.mappings,
            ScrollAxes::Vertical,
            rows,
            cx,
        ))
}
