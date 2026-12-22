//! One line of a browser: an optional colour square, the name, a second line under it or a
//! note at the right; it can be clicked and dragged.
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Ui};

/// The height of a line with a second line under the name.
pub const TALL: f32 = 32.0;
/// The height of a plain line.
pub const PLAIN: f32 = 20.0;

pub struct Row<'a> {
    pub name: &'a str,
    pub below: &'a str,
    pub right: &'a str,
    pub square: Option<Color32>,
    pub selected: bool,
    pub height: f32,
}

impl Row<'_> {
    pub fn show(&self, ui: &mut Ui) -> Response {
        let width = ui.available_width();
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, self.height), Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, self.name.to_string())
        });
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        if self.selected {
            painter.rect_filled(rect, 2.0, visuals.selection.bg_fill);
        } else if response.hovered() {
            painter.rect_filled(rect, 2.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let mut left = rect.left() + 8.0;
        let first = rect.top() + PLAIN / 2.0;
        if let Some(color) = self.square {
            let square = Rect::from_center_size(pos2(left + 4.0, first), vec2(8.0, 8.0));
            painter.rect_filled(square, 1.0, color);
            left += 14.0;
        }
        let mut right = rect.right() - 6.0;
        if !self.right.is_empty() {
            let at = painter.text(
                pos2(right, first),
                Align2::RIGHT_CENTER,
                self.right,
                FontId::proportional(10.0),
                visuals.weak_text_color(),
            );
            right = at.left() - 6.0;
        }
        painter
            .with_clip_rect(Rect::from_min_max(
                pos2(left, rect.top()),
                pos2(right, rect.bottom()),
            ))
            .text(
                pos2(left, first),
                Align2::LEFT_CENTER,
                self.name,
                FontId::proportional(12.0),
                visuals.text_color(),
            );
        if !self.below.is_empty() {
            painter.text(
                pos2(left, rect.bottom() - 7.0),
                Align2::LEFT_CENTER,
                self.below,
                FontId::proportional(10.0),
                visuals.weak_text_color(),
            );
        }
        response
    }
}
