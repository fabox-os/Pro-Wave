//! A file dragged from a browser. The lanes of the Tracks area take it: onto a track that can
//! hold it, or elsewhere for a new one.

use std::path::PathBuf;

use gpui::{
    div, AppContext, Context, IntoElement, ParentElement, Pixels, Point, Render, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window,
};
use prowave_ui_kit::{dp, DpStyled, Theme};

/// What is being dragged.
#[derive(Clone, Debug)]
pub(in crate::shell) struct BrowserDrag {
    pub path: PathBuf,
    /// A software-instrument loop, which instrument and drummer tracks take too.
    pub instrument: bool,
}

/// The name that follows the pointer.
struct Label {
    name: SharedString,
    /// Where in the row the drag began, which GPUI keeps the label away from the pointer by.
    at: Point<Pixels>,
}

impl Render for Label {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        div().pl(self.at.x).pt(self.at.y).child(
            div()
                .ml(dp(14.0))
                .px(dp(6.0))
                .py(dp(2.0))
                .rounded(dp(4.0))
                .bg(theme.tooltip)
                .border_dp(1.0)
                .border_color(theme.tooltip_line)
                .text_color(theme.text)
                .text_size(dp(12.0))
                .whitespace_nowrap()
                .child(self.name.clone()),
        )
    }
}

/// `row` as the handle of a drag of the file `path`.
pub(super) fn draggable<E>(row: Stateful<E>, path: PathBuf, instrument: bool) -> Stateful<E>
where
    E: gpui::InteractiveElement + gpui::Element,
    Stateful<E>: StatefulInteractiveElement,
{
    let name: SharedString = path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .into();
    row.on_drag(BrowserDrag { path, instrument }, move |_, at, _, cx| {
        let name = name.clone();
        cx.new(|_| Label { name, at })
    })
}
