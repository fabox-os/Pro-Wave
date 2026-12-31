//! Shared visual language for production tools: a dark instrument faceplate,
//! restrained accent, readable real controls. Style changes never escape the UI scope.
use egui::{Color32, Frame, Margin, RichText, Stroke, Ui, Vec2};

pub const FACE: Color32 = Color32::from_rgb(39, 39, 41);
pub const WELL: Color32 = Color32::from_rgb(28, 28, 30);
pub const EDGE: Color32 = Color32::from_rgb(77, 77, 81);
pub const TEXT: Color32 = Color32::from_rgb(235, 235, 237);
pub const MUTED: Color32 = Color32::from_rgb(169, 169, 174);

/// Neutral graphite frame for a studio window or module.
pub fn frame(accent: Color32) -> Frame {
    Frame::new()
        .fill(FACE)
        .stroke(Stroke::new(
            1.0,
            crate::painted_panel::mix(EDGE, accent, 0.12),
        ))
        .corner_radius(5)
        .inner_margin(Margin::same(8))
}

/// Reusable inset panel for meaningful sections, not a clickable object.
pub fn card() -> Frame {
    Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(5)
        .inner_margin(Margin::same(7))
}

/// Apply only inside a dedicated window or nested editor UI.
pub fn style(ui: &mut Ui, accent: Color32) {
    let style = ui.style_mut();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(7.0, 4.0);
    let visual = &mut style.visuals;
    visual.dark_mode = true;
    visual.override_text_color = None;
    visual.panel_fill = FACE;
    visual.window_fill = FACE;
    visual.extreme_bg_color = WELL;
    visual.faint_bg_color = Color32::from_rgb(46, 46, 49);
    visual.selection.bg_fill = crate::painted_panel::mix(WELL, accent, 0.36);
    visual.selection.stroke = Stroke::new(1.0, TEXT);
    visual.widgets.noninteractive.bg_fill = FACE;
    visual.widgets.noninteractive.weak_bg_fill = FACE;
    visual.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    visual.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    visual.widgets.inactive.bg_fill = Color32::from_rgb(53, 53, 56);
    visual.widgets.inactive.weak_bg_fill = visual.widgets.inactive.bg_fill;
    visual.widgets.inactive.bg_stroke = Stroke::new(1.0, EDGE);
    visual.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visual.widgets.hovered.bg_fill = crate::painted_panel::mix(FACE, accent, 0.12);
    visual.widgets.hovered.weak_bg_fill = visual.widgets.hovered.bg_fill;
    visual.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
    visual.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visual.widgets.active.bg_fill = crate::painted_panel::mix(FACE, accent, 0.25);
    visual.widgets.active.weak_bg_fill = visual.widgets.active.bg_fill;
    visual.widgets.active.bg_stroke = Stroke::new(1.0, accent);
    visual.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    visual.widgets.open.bg_fill = visual.widgets.active.bg_fill;
    visual.widgets.open.weak_bg_fill = visual.widgets.open.bg_fill;
    visual.widgets.open.bg_stroke = Stroke::new(1.0, accent);
    visual.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
}

/// A short, neutral engraved header. The accent is a small status stripe, not a
/// second whole-window colour. The close button is only shown by the floating
/// window variant; modal/embedded tools retain their own guarded close semantics.
#[cfg(test)]
pub fn header(ui: &mut Ui, title: &str, subtitle: &str, accent: Color32) {
    header_impl(ui, title, subtitle, accent, false, false);
}

pub fn window_header(ui: &mut Ui, title: &str, subtitle: &str, accent: Color32) {
    header_impl(ui, title, subtitle, accent, true, false);
}

/// Compact outer chrome for native instrument modules which have a separate
/// hardware faceplate below their window header.
pub fn window_chrome(ui: &mut Ui, title: &str, accent: Color32) {
    header_impl(ui, title, "", accent, true, true);
}

fn header_impl(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    accent: Color32,
    close: bool,
    compact: bool,
) -> Option<egui::Rect> {
    let mut button = None;
    let heading = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            let (strip, _) = ui.allocate_exact_size(
                Vec2::new(2.0, if compact { 22.0 } else { 34.0 }),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(strip, 1, crate::painted_panel::mix(TEXT, accent, 0.70));
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(if compact { 13.5 } else { 16.0 })
                        .strong()
                        .color(TEXT),
                );
                if !subtitle.is_empty() {
                    ui.label(RichText::new(subtitle).size(11.5).color(MUTED));
                }
            });
        });
    };
    Frame::new()
        .fill(Color32::from_rgb(46, 46, 48))
        .stroke(Stroke::new(1.0, Color32::from_rgb(79, 79, 82)))
        .corner_radius(5)
        .inner_margin(Margin::symmetric(10, if compact { 5 } else { 8 }))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if close {
                // A scrolling window can expose effectively unbounded vertical space.
                // Reserve a finite header row so the centred close/title cannot
                // expand the header and push the actual controls off-screen.
                let height = if compact {
                    29.0
                } else if subtitle.is_empty() {
                    36.0
                } else {
                    42.0
                };
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), height),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let r = ui
                            .add(
                                egui::Button::new(RichText::new("×").size(17.0).color(TEXT))
                                    .min_size(Vec2::new(26.0, 25.0))
                                    .fill(Color32::from_rgb(55, 55, 58)),
                            )
                            .on_hover_text(crate::i18n::tr("Close"));
                        button = Some(r.rect);
                        if r.clicked() {
                            ui.close_kind(egui::UiKind::Window);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), heading);
                    },
                );
            } else {
                heading(ui);
            }
        });
    ui.add_space(3.0);
    button
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn studio_style_is_scoped_and_header_renders_without_interaction() {
        let mut h = crate::ui_test::Harness::new(360., 220.);
        let accent = Color32::from_rgb(91, 207, 220);
        h.settle(|ui| {
            let previous = ui.visuals().widgets.inactive.bg_fill;
            ui.scope(|ui| {
                style(ui, accent);
                frame(accent).show(ui, |ui| {
                    header(ui, "ProWave", "1869", accent);
                    card().show(ui, |ui| {
                        ui.label("Test");
                    });
                });
                assert_eq!(ui.visuals().widgets.hovered.bg_stroke.color, accent);
            });
            assert_eq!(ui.visuals().widgets.inactive.bg_fill, previous);
        });
    }
    #[test]
    fn native_free_chrome_moves_and_closes_the_real_window() {
        let accent = Color32::from_rgb(103, 166, 177);
        let mut h = crate::ui_test::Harness::new(700., 500.);
        let mut open = true;
        let bounds = std::cell::Cell::new(egui::Rect::NOTHING);
        let close = std::cell::Cell::new(egui::Rect::NOTHING);
        let mut show = |ui: &mut Ui| {
            if let Some(window) = egui::Window::new("Studio chrome test")
                .id(egui::Id::unique("studio_chrome_test_window"))
                .title_bar(false)
                .collapsible(false)
                .movable(true)
                .open(&mut open)
                .default_pos(egui::pos2(90., 70.))
                .default_width(260.)
                .frame(frame(accent))
                .show(ui.ctx(), |ui| {
                    style(ui, accent);
                    close.set(
                        header_impl(ui, "Studio", "Real header", accent, true, false).unwrap(),
                    );
                    ui.label("Content");
                })
            {
                bounds.set(window.response.rect);
            }
        };
        h.settle(&mut show);
        // Keep the titlebar/close button distinct from the area drag.
        let original = bounds.get();
        let grab = egui::pos2(original.left() + 100., original.top() + 30.);
        h.drag(
            &[grab, grab + Vec2::new(30., 15.), grab + Vec2::new(60., 30.)],
            egui::PointerButton::Primary,
            &mut show,
        );
        assert!(
            bounds.get().left() > original.left() + 20.,
            "header drag moves window"
        );
        h.click(close.get().center(), &mut show);
        drop(show);
        assert!(!open, "custom close dismisses the actual window");
    }
}
