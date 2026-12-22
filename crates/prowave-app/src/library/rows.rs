//! The rows and footer buttons of the Library pane.
use crate::widgets::{stroke, BTN_BG, TEXT, TEXT_DIM};
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Shape, Ui};

pub(super) const ROW_H: f32 = 19.0;
const SEL_BG: Color32 = Color32::from_rgb(0x5a, 0x5a, 0x5a);

pub(super) fn id(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique(("library", key))
}

/// A list row; returns the click response.
fn list_row(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: (u8, usize, usize),
    text: &str,
    selected: bool,
    chevron: bool,
) -> egui::Response {
    let resp = ui.interact(r, id(key), Sense::click());
    if selected {
        g.rect_filled(r, 3.0, SEL_BG);
    } else if resp.hovered() {
        g.rect_filled(r, 3.0, Color32::from_white_alpha(10));
    }
    let font = FontId::proportional(12.5);
    let max_w = r.width() - if chevron { 22.0 } else { 10.0 };
    let shown = crate::mixer::elide(g, text, &font, max_w);
    g.text(
        pos2(r.left() + 6.0, r.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        TEXT,
    );
    if chevron {
        let c = pos2(r.right() - 9.0, r.center().y);
        g.add(Shape::line(
            vec![
                c + vec2(-2.0, -4.0),
                c + vec2(2.0, 0.0),
                c + vec2(-2.0, 4.0),
            ],
            stroke(TEXT_DIM),
        ));
    }
    resp
}

/// Scrollable column of rows; returns the clicked index.
#[allow(clippy::too_many_arguments)]
pub(super) fn column(
    ui: &Ui,
    g: &Painter,
    rect: Rect,
    which: u8,
    scroll: &mut f32,
    items: &[String],
    selected: Option<usize>,
    chevrons: bool,
) -> Option<usize> {
    if ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|pt| rect.contains(pt))
    {
        *scroll -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    let content = items.len() as f32 * ROW_H;
    *scroll = scroll.clamp(0.0, (content - rect.height()).max(0.0));
    let gc = g.with_clip_rect(rect.intersect(g.clip_rect()));
    let mut clicked = None;
    for (i, text) in items.iter().enumerate() {
        let y = rect.top() + i as f32 * ROW_H - *scroll;
        if y + ROW_H < rect.top() || y > rect.bottom() {
            continue;
        }
        let r = Rect::from_min_size(pos2(rect.left() + 4.0, y), vec2(rect.width() - 8.0, ROW_H))
            .intersect(rect);
        if list_row(
            ui,
            &gc,
            r,
            (which, i, items.len()),
            text,
            selected == Some(i),
            chevrons,
        )
        .clicked()
        {
            clicked = Some(i);
        }
    }
    clicked
}

pub(super) fn footer_button(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: &str,
    label: &str,
    enabled: bool,
) -> bool {
    let resp = enabled.then(|| ui.interact(r, id(("footer", key)), Sense::click()));
    let hovered = resp.as_ref().is_some_and(|r| r.hovered());
    g.rect_filled(
        r,
        4.0,
        if hovered {
            Color32::from_gray(0x62)
        } else {
            BTN_BG
        },
    );
    g.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        if enabled {
            TEXT
        } else {
            Color32::from_gray(0x78)
        },
    );
    resp.is_some_and(|r| r.clicked())
}
