//! The small controls of the inspector's rows, used by the panels that look like it.

use super::*;

pub(crate) fn label(g: &Painter, panel_left: f32, y: f32, text: &str, enabled: bool) {
    let col = if enabled {
        Color32::from_gray(0xb0)
    } else {
        Color32::from_gray(0x6c)
    };
    // A long translation is drawn smaller, so that its beginning is not cut off.
    let size = 11.5;
    let width = g
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), col)
        .size()
        .x;
    let fit = ((LABEL_RIGHT - 3.0) / width.max(1.0)).min(1.0);
    g.text(
        pos2(panel_left + LABEL_RIGHT, y + ROW_H / 2.0),
        Align2::RIGHT_CENTER,
        text,
        FontId::proportional(size * fit),
        col,
    );
}

/// Small checkbox. Returns true when toggled.
pub(crate) fn checkbox(
    ui: &Ui,
    g: &Painter,
    at: Pos2,
    key: &str,
    value: bool,
    enabled: bool,
) -> bool {
    let r = Rect::from_min_size(at + vec2(0.0, (ROW_H - 12.0) / 2.0), vec2(12.0, 12.0));
    let clicked = enabled
        && ui
            .interact(r.expand(3.0), id(("check", key)), Sense::click())
            .clicked();
    let border = if enabled {
        Color32::from_gray(0x8a)
    } else {
        Color32::from_gray(0x55)
    };
    g.rect_filled(
        r,
        2.5,
        if value {
            crate::widgets::BLUE
        } else {
            Color32::from_gray(0x2c)
        },
    );
    g.rect_stroke(r, 2.5, Stroke::new(1.0, border), StrokeKind::Inside);
    if value {
        g.add(Shape::line(
            vec![
                r.left_center() + vec2(2.5, 0.0),
                r.center_bottom() + vec2(-1.0, -3.0),
                r.right_top() + vec2(-2.5, 3.0),
            ],
            Stroke::new(1.6, Color32::WHITE),
        ));
    }
    clicked
}

/// Compact popup ("Off ⇕"). Disabled ones are drawn dim and never open.
pub(crate) fn popup(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: &str,
    text: &str,
    enabled: bool,
) -> Option<egui::Response> {
    let col = if enabled {
        TEXT
    } else {
        Color32::from_gray(0x70)
    };
    let resp = enabled.then(|| ui.interact(r, id(("popup", key)), Sense::click()));
    let hovered = resp.as_ref().is_some_and(|r| r.hovered());
    g.rect_filled(
        r,
        3.0,
        if hovered {
            Color32::from_gray(0x5c)
        } else if enabled {
            BTN_BG
        } else {
            Color32::from_gray(0x44)
        },
    );
    g.text(
        pos2(r.left() + 6.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.5),
        col,
    );
    let c = pos2(r.right() - 8.0, r.center().y);
    g.add(Shape::line(
        vec![
            c + vec2(-2.5, -1.5),
            c + vec2(0.0, -4.0),
            c + vec2(2.5, -1.5),
        ],
        stroke(col),
    ));
    g.add(Shape::line(
        vec![c + vec2(-2.5, 1.5), c + vec2(0.0, 4.0), c + vec2(2.5, 1.5)],
        stroke(col),
    ));
    resp
}

/// Logic-style value field: drag up/down to change, double-click to reset.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drag_value(
    ui: &Ui,
    g: &Painter,
    r: Rect,
    key: &str,
    value: i32,
    range: (i32, i32),
    reset: i32,
    text: String,
    enabled: bool,
) -> Option<i32> {
    let col = if enabled {
        TEXT
    } else {
        Color32::from_gray(0x70)
    };
    g.rect_filled(r, 3.0, Color32::from_gray(0x30));
    g.text(
        pos2(r.left() + 6.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.5),
        col,
    );
    if !enabled {
        return None;
    }
    let resp = ui.interact(r, id(("drag", key)), Sense::click_and_drag());
    if resp.double_clicked() {
        return Some(reset);
    }
    if resp.dragged() {
        // Accumulate fractional drag in egui memory so slow drags still move the value.
        let acc_id = id(("drag_acc", key));
        let acc: f32 =
            ui.ctx().data(|d| d.get_temp(acc_id).unwrap_or(0.0)) - resp.drag_delta().y / 4.0;
        let steps = acc.trunc() as i32;
        ui.ctx()
            .data_mut(|d| d.insert_temp(acc_id, acc - steps as f32));
        if steps != 0 {
            return Some((value + steps).clamp(range.0, range.1));
        }
    }
    None
}
