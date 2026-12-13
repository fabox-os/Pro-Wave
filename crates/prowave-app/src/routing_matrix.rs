//! The Audio Routing Matrix (Window > Audio Routing Matrix): the project's wiring as a
//! grid, the way Ardour and Pro Tools show it.
//!
//! - **Inputs to Tracks:** one row per audio track, one column per device input (mono
//!   channels and stereo pairs). Clicking a cell makes that the track's input, the Input
//!   slot of its channel strip.
//! - **Tracks to Buses:** one row per track, one column per bus in use (plus Stereo Out).
//!   A blue diamond is the track's own output; a green diamond is a send copy (drag it
//!   vertically for its level). Clicking an empty cell routes the track's output there,
//!   clicking the output turns it into a send, clicking the send takes it away. **+ Bus**
//!   makes a new bus with an Aux strip listening to it.
use crate::i18n::tr;
use crate::model::{Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_engine::InputSource;

const BG: Color32 = Color32::from_rgb(0x23, 0x23, 0x26);
const HEAD_BG: Color32 = Color32::from_rgb(0x2e, 0x2e, 0x33);
const CELL: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2f);
const CELL_LINE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x40);
const OUT_BLUE: Color32 = Color32::from_rgb(0x3d, 0x8f, 0xe8);
const SEND_GREEN: Color32 = Color32::from_rgb(0x4e, 0xb0, 0x4a);
const INK: Color32 = Color32::from_rgb(0xdc, 0xdc, 0xdc);
const INK_DIM: Color32 = Color32::from_rgb(0x96, 0x96, 0x96);

const ROW_H: f32 = 24.0;
const NAME_W: f32 = 170.0;
const CELL_W: f32 = 34.0;
const COL_H: f32 = 30.0;

/// The input choices of the matrix's first grid: every mono channel of the device, then
/// every stereo pair (1+2, 3+4, ...). At most the engine's input channel count.
fn input_choices(channels: u16) -> Vec<InputSource> {
    let channels = channels.clamp(1, prowave_engine::MAX_INPUT_CHANNELS as u16);
    let mut out: Vec<InputSource> = (0..channels).map(InputSource::Mono).collect();
    out.extend(
        (0..channels)
            .step_by(2)
            .filter(|c| c + 1 < channels)
            .map(InputSource::Stereo),
    );
    out
}

fn diamond(g: &Painter, c: Pos2, r: f32, fill: Color32) {
    let pts = [
        pos2(c.x, c.y - r),
        pos2(c.x + r, c.y),
        pos2(c.x, c.y + r),
        pos2(c.x - r, c.y),
    ];
    g.add(Shape::convex_polygon(pts.to_vec(), fill, Stroke::NONE));
}

/// A grid cell: drawn, hoverable, clickable (and draggable where a drag means something).
fn cell(ui: &mut Ui, rect: Rect, id: egui::Id, hot: bool) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let g = ui.painter_at(rect);
    g.rect_filled(
        rect,
        2.0,
        if hot || resp.hovered() { HEAD_BG } else { CELL },
    );
    g.rect_stroke(
        rect.shrink(0.5),
        2.0,
        Stroke::new(1.0, CELL_LINE),
        egui::StrokeKind::Inside,
    );
    resp
}

/// The window, while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    if !s.show_routing_matrix {
        return;
    }
    if s.mixer.inputs.devices.is_empty() {
        s.mixer.inputs.refresh();
    }
    let mut open = true;
    egui::Window::new(tr("Audio Routing Matrix"))
        .id(egui::Id::unique("routing_matrix"))
        .open(&mut open)
        .resizable(true)
        .default_width(760.0)
        .default_height(520.0)
        .frame(egui::Frame::NONE.fill(BG).inner_margin(egui::Margin::same(10)))
        .show(ctx, |ui| {
            ui.set_min_width(420.0);
            let mut add_bus = false;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(p.free_bus().is_some(), egui::Button::new(format!("+ {}", tr("Bus"))))
                    .on_hover_text(tr("New Bus"))
                    .clicked()
                {
                    add_bus = true;
                }
                ui.label(
                    egui::RichText::new(tr(
                        "Blue: the track's output. Green: a send copy (drag for its level). Click a cell to change its routing.",
                    ))
                    .color(INK_DIM)
                    .small(),
                );
            });
            ui.add_space(6.0);
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                inputs_grid(ui, p, s);
                ui.add_space(18.0);
                buses_grid(ui, p);
            });
            if add_bus {
                p.add_bus();
            }
        });
    if !open {
        s.show_routing_matrix = false;
    }
}

/// Inputs (rows: audio tracks) to tracks (columns: device inputs).
fn inputs_grid(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let choices = input_choices(s.mixer.inputs.channels());
    let header_font = FontId::proportional(11.0);
    ui.label(
        egui::RichText::new(tr("Inputs to Tracks"))
            .color(INK)
            .strong(),
    );
    ui.add_space(4.0);
    let tracks: Vec<usize> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio)
        .map(|(i, _)| i)
        .collect();
    if tracks.is_empty() {
        ui.label(egui::RichText::new(tr("No audio tracks yet")).color(INK_DIM));
        return;
    }
    let width = NAME_W + choices.len() as f32 * CELL_W;
    let (area, _) = ui.allocate_exact_size(
        vec2(width, COL_H + tracks.len() as f32 * ROW_H),
        Sense::hover(),
    );
    let g = ui.painter_at(area);
    // Column headers: mono channels, then pairs.
    for (j, source) in choices.iter().enumerate() {
        let x = area.left() + NAME_W + j as f32 * CELL_W;
        let label = match source {
            InputSource::Mono(c) => format!("{}", c + 1),
            InputSource::Stereo(c) => format!("{}+{}", c + 1, c + 2),
        };
        g.text(
            pos2(x + CELL_W / 2.0, area.top() + COL_H / 2.0),
            Align2::CENTER_CENTER,
            label,
            header_font.clone(),
            INK_DIM,
        );
        let band = Rect::from_min_size(pos2(x, area.top()), vec2(CELL_W, COL_H));
        let _ = band;
    }
    for (row, &ti) in tracks.iter().enumerate() {
        let y = area.top() + COL_H + row as f32 * ROW_H;
        let name_rect = Rect::from_min_size(pos2(area.left(), y), vec2(NAME_W, ROW_H));
        let resp = ui.interact(
            name_rect,
            egui::Id::unique(("matrix_in_name", ti)),
            Sense::click(),
        );
        if resp.clicked() {
            p.selected_track = ti;
        }
        let name = p.tracks[ti].name.clone();
        g.rect_filled(
            name_rect,
            2.0,
            if p.selected_track == ti {
                HEAD_BG
            } else {
                CELL
            },
        );
        g.text(
            pos2(name_rect.left() + 8.0, name_rect.center().y),
            Align2::LEFT_CENTER,
            crate::mixer::elide(&g, &name, &header_font, NAME_W - 14.0),
            header_font.clone(),
            INK,
        );
        for (j, source) in choices.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(area.left() + NAME_W + j as f32 * CELL_W, y),
                vec2(CELL_W - 2.0, ROW_H - 2.0),
            );
            let on = p.tracks[ti].input == *source;
            let resp = cell(ui, rect, egui::Id::unique(("matrix_in", ti, j)), on);
            if resp.clicked() {
                let source = *source;
                p.set_track_input(ti, source);
            }
            if on {
                diamond(&g, rect.center(), 7.0, SEND_GREEN);
            }
        }
    }
}

/// Tracks (rows) to Stereo Out and buses (columns).
fn buses_grid(ui: &mut Ui, p: &mut Project) {
    let mut buses: Vec<u16> = vec![0];
    buses.extend(p.buses_in_use());
    let header_font = FontId::proportional(11.0);
    ui.label(
        egui::RichText::new(tr("Tracks to Buses"))
            .color(INK)
            .strong(),
    );
    ui.add_space(4.0);
    let tracks: Vec<usize> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            !matches!(
                t.kind,
                TrackKind::Folder | TrackKind::Vca | TrackKind::Output
            )
        })
        .map(|(i, _)| i)
        .collect();
    if tracks.is_empty() {
        ui.label(egui::RichText::new(tr("No tracks yet")).color(INK_DIM));
        return;
    }
    let width = NAME_W + buses.len() as f32 * CELL_W;
    let (area, _) = ui.allocate_exact_size(
        vec2(width, COL_H + tracks.len() as f32 * ROW_H),
        Sense::hover(),
    );
    let g = ui.painter_at(area);
    for (j, bus) in buses.iter().enumerate() {
        let x = area.left() + NAME_W + j as f32 * CELL_W;
        let label = if *bus == 0 {
            tr("Stereo Out").to_string()
        } else {
            format!("Bus {}", bus)
        };
        let shown = crate::mixer::elide(&g, &label, &header_font, CELL_W * 2.4);
        g.text(
            pos2(x + CELL_W / 2.0, area.top() + COL_H / 2.0),
            Align2::CENTER_CENTER,
            shown,
            header_font.clone(),
            INK_DIM,
        );
    }
    for (row, &ti) in tracks.iter().enumerate() {
        let y = area.top() + COL_H + row as f32 * ROW_H;
        let name_rect = Rect::from_min_size(pos2(area.left(), y), vec2(NAME_W, ROW_H));
        let resp = ui.interact(
            name_rect,
            egui::Id::unique(("matrix_bus_name", ti)),
            Sense::click(),
        );
        if resp.clicked() {
            p.selected_track = ti;
        }
        let name = p.tracks[ti].name.clone();
        g.rect_filled(
            name_rect,
            2.0,
            if p.selected_track == ti {
                HEAD_BG
            } else {
                CELL
            },
        );
        g.text(
            pos2(name_rect.left() + 8.0, name_rect.center().y),
            Align2::LEFT_CENTER,
            crate::mixer::elide(&g, &name, &header_font, NAME_W - 14.0),
            header_font.clone(),
            INK,
        );
        for (j, bus) in buses.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(area.left() + NAME_W + j as f32 * CELL_W, y),
                vec2(CELL_W - 2.0, ROW_H - 2.0),
            );
            // Copied out first: the click/drag below mutates the project.
            let (output, send_level) = {
                let t = &p.tracks[ti];
                (
                    t.output == *bus,
                    t.sends
                        .iter()
                        .find(|s| s.bus == Some(*bus))
                        .map(|s| s.level),
                )
            };
            let resp = cell(ui, rect, egui::Id::unique(("matrix_bus", ti, j)), output);
            if let Some(level) = send_level {
                diamond(&g, rect.center(), 4.0 + 6.0 * level, SEND_GREEN);
            }
            if output {
                diamond(&g, rect.center(), 8.0, OUT_BLUE);
            }
            if resp.clicked() {
                cycle_cell(p, ti, *bus);
            }
            if resp.dragged() {
                if let Some(send) = p.tracks[ti]
                    .sends
                    .iter()
                    .find(|s| s.bus == Some(*bus))
                    .map(|s| s.level)
                {
                    let dy = resp.drag_delta().y;
                    p.set_track_send(ti, *bus, send - dy * 0.004);
                }
            }
            if resp.hovered() {
                resp.on_hover_text(match (*bus, output, send_level) {
                    (0, true, _) => tr("Stereo Out (the track's output)").to_string(),
                    (0, _, _) => format!("{}: {}", tr("Stereo Out"), tr("click to route here")),
                    (_, true, Some(_)) => format!("Bus {}: {} + {}", bus, tr("output"), tr("send")),
                    (_, true, None) => format!("Bus {}: {}", bus, tr("output")),
                    (_, false, Some(level)) => {
                        format!("Bus {}: {} {:.0}%", bus, tr("send"), level * 100.0)
                    }
                    _ => format!("Bus {}: {}", bus, tr("click to route here")),
                });
            }
        }
    }
}

/// One click in the output grid: empty → output here → send only → empty. Stereo Out only
/// takes the output (it is every track's resting place).
fn cycle_cell(p: &mut Project, ti: usize, bus: u16) {
    let Some(t) = p.tracks.get(ti) else { return };
    if bus == 0 {
        p.set_track_output(ti, 0);
        return;
    }
    if t.output == bus {
        // Output becomes a send copy (if a slot is free; otherwise just back to Stereo Out).
        let made = p.set_track_send(ti, bus, 0.5);
        p.set_track_output(ti, 0);
        if !made {
            p.set_track_output(ti, bus);
        }
    } else if t.sends.iter().any(|s| s.bus == Some(bus)) {
        p.clear_track_send(ti, bus);
    } else {
        p.set_track_output(ti, bus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_choices_list_mono_channels_then_stereo_pairs() {
        assert_eq!(
            input_choices(4),
            vec![
                InputSource::Mono(0),
                InputSource::Mono(1),
                InputSource::Mono(2),
                InputSource::Mono(3),
                InputSource::Stereo(0),
                InputSource::Stereo(2),
            ]
        );
        assert_eq!(input_choices(0), vec![InputSource::Mono(0)]);
        assert_eq!(input_choices(1), vec![InputSource::Mono(0)]);
    }

    #[test]
    fn a_cell_click_cycles_empty_output_send_empty() {
        let mut p = Project::empty();
        let t = 0;
        p.tracks[t].output = 0;
        cycle_cell(&mut p, t, 3);
        assert_eq!(p.tracks[t].output, 3, "empty: output to the bus");
        cycle_cell(&mut p, t, 3);
        assert_eq!(p.tracks[t].output, 0, "output: back to Stereo Out...");
        assert_eq!(p.tracks[t].sends.len(), 1, "...as a send copy");
        assert_eq!(p.tracks[t].sends[0].bus, Some(3));
        cycle_cell(&mut p, t, 3);
        assert!(p.tracks[t].sends.is_empty(), "send: taken away");
        cycle_cell(&mut p, t, 0);
        assert_eq!(p.tracks[t].output, 0, "Stereo Out stays");
    }
}
