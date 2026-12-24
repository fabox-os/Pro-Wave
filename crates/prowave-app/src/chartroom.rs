//! The interface of [`prowave_studio::chartroom`].
pub(crate) use prowave_studio::chartroom::*;

use crate::egui_edge::KeyText;
use crate::i18n::tr;
use crate::menus;
use crate::model::Project;
use egui::{Align2, Color32, Key, Modifiers, RichText, ScrollArea, TextEdit};

/// Rows shown at once; more are reached by scrolling.
const VISIBLE_ROWS: f32 = 10.0;
const ROW_HEIGHT: f32 = 22.0;
const WIDTH: f32 = 480.0;

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut crate::UiState) {
    if !s.chartroom.open {
        return;
    }
    // The state lives in `UiState` so a command can reach it; take it out while it is drawn.
    let mut c = std::mem::take(&mut s.chartroom);
    let run = draw(ctx, &mut c, p, s);
    s.chartroom = c;
    if let Some(label) = run {
        s.chartroom.open = false;
        menus::apply(label, p, s);
    }
}

/// Draws the window; returns the command to run, if one was chosen.
fn draw(
    ctx: &egui::Context,
    c: &mut Chartroom,
    p: &Project,
    s: &crate::UiState,
) -> Option<&'static str> {
    let before = c.query.clone();
    let hits = rank(&before, &commands(), |label| menus::enabled(label, p, s));
    c.at = step(c.at, 0, hits.len());
    let (down, up, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Escape),
        )
    });
    if down {
        c.at = step(c.at, 1, hits.len());
    }
    if up {
        c.at = step(c.at, -1, hits.len());
    }
    let mut chosen = enter.then(|| hits.get(c.at).map(|h| h.label)).flatten();
    let window = egui::Window::new("chartroom")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_TOP, [0.0, 90.0])
        .default_width(WIDTH)
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            let field = ui.add(
                TextEdit::singleline(&mut c.query)
                    .hint_text(tr("Type a command…"))
                    .desired_width(f32::INFINITY),
            );
            if c.fresh {
                field.request_focus();
                c.fresh = false;
            }
            ui.add_space(4.0);
            if hits.is_empty() {
                ui.label(RichText::new(tr("No results")).weak());
            }
            ScrollArea::vertical()
                .max_height(VISIBLE_ROWS * ROW_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, hit) in hits.iter().enumerate() {
                        let selected = i == c.at;
                        let row = ui.horizontal(|ui| {
                            ui.set_min_height(ROW_HEIGHT);
                            let mark = if menus::checked(hit.label, p, s) {
                                "✓ "
                            } else {
                                ""
                            };
                            ui.label(RichText::new(format!("{mark}{}", tr(hit.label))).strong());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if let Some(k) = menus::shortcut(hit.label) {
                                        ui.label(RichText::new(ctx.key_text(k)).small().weak());
                                    }
                                    ui.label(
                                        RichText::new(tr(hit.menu)).small().color(Color32::GRAY),
                                    );
                                },
                            );
                        });
                        let resp = row.response.interact(egui::Sense::click());
                        if selected {
                            ui.painter().rect_filled(
                                row.response.rect.expand(2.0),
                                3.0,
                                Color32::from_rgba_unmultiplied(0x22, 0xd3, 0xee, 40),
                            );
                            if down || up {
                                ui.scroll_to_rect(row.response.rect, None);
                            }
                        }
                        if resp.hovered() {
                            c.at = i;
                        }
                        if resp.clicked() {
                            chosen = Some(hit.label);
                        }
                    }
                });
        });
    if c.query != before {
        c.at = 0;
    }
    let outside = window.is_some_and(|w| {
        ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .pointer_interact_pos()
                .is_some_and(|pos| !w.response.rect.contains(pos))
    });
    if escape || outside {
        c.open = false;
    }
    chosen
}
