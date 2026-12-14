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
//!
//! Hovering lights the whole row and column of the cell under the pointer and links them
//! with a red line, so following a connection across the grid is easy. Destinations are
//! labelled diagonally underneath, Ardour-style.
use crate::i18n::tr;
use crate::model::{Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_engine::InputSource;

const BG: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x21);
const RAIL: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x30);
const CELL: Color32 = Color32::from_rgb(0x27, 0x27, 0x2b);
const CELL_LINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x38);
const HEAD: Color32 = Color32::from_rgb(0x31, 0x31, 0x36);
const OUT_BLUE: Color32 = Color32::from_rgb(0x3d, 0x8f, 0xe8);
const SEND_GREEN: Color32 = Color32::from_rgb(0x4e, 0xb0, 0x4a);
const RED: Color32 = Color32::from_rgb(0xd8, 0x3a, 0x3a);
const INK: Color32 = Color32::from_rgb(0xdc, 0xdc, 0xdc);
const INK_DIM: Color32 = Color32::from_rgb(0x8f, 0x8f, 0x94);

const ROW_H: f32 = 24.0;
const NAME_W: f32 = 170.0;
const CELL_W: f32 = 34.0;
const RAIL_W: f32 = 26.0;
const LABEL_H: f32 = 58.0;

/// The input choices of the first grid: every mono channel of the device, then every
/// stereo pair (1+2, 3+4, ...). At most the engine's input channel count.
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

/// A vertical section tab (Ardour's "Busses" / "Ardour Misc" rails): the label stacked
/// letter by letter, bottom to top, in a bordered box at the grid's left edge.
fn rail(g: &Painter, rect: Rect, text: &str) {
    g.rect_filled(rect, 3.0, RAIL);
    g.rect_stroke(
        rect.shrink(0.5),
        3.0,
        Stroke::new(1.0, CELL_LINE),
        egui::StrokeKind::Inside,
    );
    let font = FontId::proportional(11.0);
    let drawn = crate::mixer::elide(g, text, &font, rect.height() - 12.0);
    let chars: Vec<char> = drawn.chars().collect();
    let step = 11.0;
    let start_y = rect.center().y + (chars.len() as f32 - 1.0) * step / 2.0;
    for (i, ch) in chars.iter().enumerate() {
        g.text(
            pos2(rect.center().x, start_y - i as f32 * step),
            Align2::CENTER_CENTER,
            ch.to_string(),
            font.clone(),
            INK_DIM,
        );
    }
}

/// A destination label stepping diagonally down-right under its column (Ardour's
/// 45-degree destinations). Returns the label's box, for the hover outline.
fn diagonal_label(g: &Painter, top: Pos2, text: &str, hot: bool) -> Rect {
    let font = FontId::proportional(11.0);
    let shown = crate::mixer::elide(g, text, &font, 130.0);
    let chars: Vec<char> = shown.chars().collect();
    let step = vec2(7.5, 7.5);
    for (i, ch) in chars.iter().enumerate() {
        let p = top + step * i as f32;
        g.text(
            p,
            Align2::LEFT_CENTER,
            ch.to_string(),
            font.clone(),
            if hot { RED } else { INK_DIM },
        );
    }
    let end = top + step * chars.len().max(1) as f32;
    Rect::from_min_max(top + vec2(-3.0, -9.0), end + vec2(9.0, 9.0))
}

/// The cell under the pointer in a grid body, if any: (row, column). Over the name
/// column there is a row but no column.
fn hover_cell(body: Rect, pt: Pos2, rows: usize, cols: usize) -> Option<(usize, Option<usize>)> {
    if !body.contains(pt) {
        return None;
    }
    let row = (((pt.y - body.top()) / ROW_H) as usize).min(rows.saturating_sub(1));
    let col = if pt.x < body.left() + NAME_W {
        None
    } else {
        Some((((pt.x - body.left() - NAME_W) / CELL_W) as usize).min(cols.saturating_sub(1)))
    };
    Some((row, col))
}

/// What a cell shows: the track's output there, a send copy at a level, or its input.
#[derive(Clone, Copy)]
enum Marker {
    Output,
    Send(f32),
    Input,
}

/// What the pointer did in the grid this frame.
struct GridEvents {
    /// A row header was clicked: select that track.
    name_clicked: Option<usize>,
    /// (row, column) clicked.
    clicked: Option<(usize, usize)>,
    /// (row, column, vertical drag) for send levels.
    dragged: Option<(usize, usize, f32)>,
}

/// Draws one matrix grid and reports what the pointer did; the caller applies the
/// changes afterwards (no borrow held across the drawing).
fn grid(
    ui: &mut Ui,
    rail_label: &str,
    names: &[String],
    col_labels: &[String],
    selected_row: Option<usize>,
    id_prefix: &str,
    markers: &[(usize, usize, Marker)],
) -> GridEvents {
    let rows = names.len();
    let cols = col_labels.len();
    let mut events = GridEvents {
        name_clicked: None,
        clicked: None,
        dragged: None,
    };
    if rows == 0 || cols == 0 {
        return events;
    }
    let body_w = NAME_W + cols as f32 * CELL_W;
    let body_h = rows as f32 * ROW_H + LABEL_H;
    let total_w = RAIL_W + 6.0 + body_w;
    let (area, _) = ui.allocate_exact_size(vec2(total_w, body_h), Sense::hover());
    let g = ui.painter_at(area);
    let body = Rect::from_min_size(area.min + vec2(RAIL_W + 6.0, 0.0), vec2(body_w, body_h));
    rail(
        &g,
        Rect::from_min_size(area.min, vec2(RAIL_W, body_h - LABEL_H)),
        rail_label,
    );
    let hover = ui.input(|i| i.pointer.hover_pos()).and_then(|pt| {
        hover_cell(
            Rect::from_min_size(body.min, vec2(body_w, rows as f32 * ROW_H)),
            pt,
            rows,
            cols,
        )
    });
    let header_font = FontId::proportional(11.5);

    // Row headers.
    for (row, name) in names.iter().enumerate() {
        let y = body.top() + row as f32 * ROW_H;
        let rect = Rect::from_min_size(pos2(body.left(), y), vec2(NAME_W, ROW_H));
        let resp = ui.interact(
            rect,
            egui::Id::unique((id_prefix, "name", row)),
            Sense::click(),
        );
        if resp.clicked() {
            events.name_clicked = Some(row);
        }
        let hot = hover.is_some_and(|(r, _)| r == row);
        g.rect_filled(
            rect,
            2.0,
            if selected_row == Some(row) {
                HEAD
            } else {
                CELL
            },
        );
        if hot {
            g.rect_stroke(rect, 2.0, Stroke::new(1.6, RED), egui::StrokeKind::Inside);
        }
        g.text(
            pos2(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            crate::mixer::elide(&g, name, &header_font, NAME_W - 14.0),
            header_font.clone(),
            INK,
        );
    }
    // Cells, with their markers.
    for row in 0..rows {
        for col in 0..cols {
            let rect = Rect::from_min_size(
                pos2(
                    body.left() + NAME_W + col as f32 * CELL_W,
                    body.top() + row as f32 * ROW_H,
                ),
                vec2(CELL_W - 2.0, ROW_H - 2.0),
            );
            let resp = ui.interact(
                rect,
                egui::Id::unique((id_prefix, row, col)),
                Sense::click_and_drag(),
            );
            if resp.clicked() {
                events.clicked = Some((row, col));
            }
            if resp.dragged() {
                events.dragged = Some((row, col, resp.drag_delta().y));
            }
            g.rect_filled(rect, 2.0, CELL);
            g.rect_stroke(
                rect.shrink(0.5),
                2.0,
                Stroke::new(1.0, CELL_LINE),
                egui::StrokeKind::Inside,
            );
            for &(r, c, marker) in markers {
                if r == row && c == col {
                    match marker {
                        Marker::Output => diamond(&g, rect.center(), 8.0, OUT_BLUE),
                        Marker::Send(level) => {
                            diamond(&g, rect.center(), 4.0 + 6.0 * level, SEND_GREEN)
                        }
                        Marker::Input => diamond(&g, rect.center(), 7.0, SEND_GREEN),
                    }
                }
            }
        }
    }
    // Destination labels, diagonal underneath.
    let label_top = body.top() + rows as f32 * ROW_H + 10.0;
    for (col, label) in col_labels.iter().enumerate() {
        let x = body.left() + NAME_W + col as f32 * CELL_W + 4.0;
        let hot = hover.is_some_and(|(_, c)| c == Some(col));
        let label_box = diagonal_label(&g, pos2(x, label_top), label, hot);
        if hot {
            g.rect_stroke(
                label_box,
                2.0,
                Stroke::new(1.6, RED),
                egui::StrokeKind::Inside,
            );
        }
    }
    // The red link between the hovered row, its cell, and its column.
    if let Some((row, Some(col))) = hover {
        let cell_c = pos2(
            body.left() + NAME_W + col as f32 * CELL_W + CELL_W / 2.0,
            body.top() + row as f32 * ROW_H + ROW_H / 2.0,
        );
        let link = Stroke::new(1.8, RED);
        g.line_segment(
            [
                pos2(body.left() + NAME_W - 2.0, cell_c.y),
                pos2(cell_c.x - 10.0, cell_c.y),
            ],
            link,
        );
        g.line_segment([cell_c, pos2(cell_c.x, label_top - 2.0)], link);
    }
    events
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
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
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
    let col_labels: Vec<String> = choices
        .iter()
        .map(|source| match source {
            InputSource::Mono(c) => format!("Input {}", c + 1),
            InputSource::Stereo(c) => format!("Input {}+{}", c + 1, c + 2),
        })
        .collect();
    let tracks: Vec<usize> = p
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == TrackKind::Audio)
        .map(|(i, _)| i)
        .collect();
    ui.label(
        egui::RichText::new(tr("Inputs to Tracks"))
            .color(INK)
            .strong(),
    );
    ui.add_space(4.0);
    if tracks.is_empty() {
        ui.label(egui::RichText::new(tr("No audio tracks yet")).color(INK_DIM));
        return;
    }
    let names: Vec<String> = tracks.iter().map(|&ti| p.tracks[ti].name.clone()).collect();
    let markers: Vec<(usize, usize, Marker)> = tracks
        .iter()
        .enumerate()
        .flat_map(|(row, &ti)| {
            choices
                .iter()
                .position(|c| *c == p.tracks[ti].input)
                .map(|col| (row, col, Marker::Input))
        })
        .collect();
    let selected = tracks.iter().position(|&t| t == p.selected_track);
    let events = grid(
        ui,
        tr("Inputs"),
        &names,
        &col_labels,
        selected,
        "matrix_in",
        &markers,
    );
    if let Some(row) = events.name_clicked {
        p.selected_track = tracks[row];
    }
    if let Some((row, col)) = events.clicked {
        p.set_track_input(tracks[row], choices[col]);
    }
}

/// Tracks (rows) to Stereo Out and buses (columns).
fn buses_grid(ui: &mut Ui, p: &mut Project) {
    let mut buses: Vec<u16> = vec![0];
    buses.extend(p.buses_in_use());
    let col_labels: Vec<String> = buses
        .iter()
        .map(|bus| {
            if *bus == 0 {
                tr("Stereo Out").to_string()
            } else {
                format!("Bus {}", bus)
            }
        })
        .collect();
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
    ui.label(
        egui::RichText::new(tr("Tracks to Buses"))
            .color(INK)
            .strong(),
    );
    ui.add_space(4.0);
    if tracks.is_empty() {
        ui.label(egui::RichText::new(tr("No tracks yet")).color(INK_DIM));
        return;
    }
    let names: Vec<String> = tracks.iter().map(|&ti| p.tracks[ti].name.clone()).collect();
    let mut markers: Vec<(usize, usize, Marker)> = Vec::new();
    for (row, &ti) in tracks.iter().enumerate() {
        let t = &p.tracks[ti];
        for (col, &bus) in buses.iter().enumerate() {
            if t.output == bus {
                markers.push((row, col, Marker::Output));
            }
            if let Some(send) = t.sends.iter().find(|s| s.bus == Some(bus)) {
                markers.push((row, col, Marker::Send(send.level)));
            }
        }
    }
    let selected = tracks.iter().position(|&t| t == p.selected_track);
    let events = grid(
        ui,
        tr("Buses"),
        &names,
        &col_labels,
        selected,
        "matrix_bus",
        &markers,
    );
    if let Some(row) = events.name_clicked {
        p.selected_track = tracks[row];
    }
    if let Some((row, col)) = events.clicked {
        cycle_cell(p, tracks[row], buses[col]);
    }
    if let Some((row, col, dy)) = events.dragged {
        let (ti, bus) = (tracks[row], buses[col]);
        if let Some(level) = p.tracks[ti]
            .sends
            .iter()
            .find(|s| s.bus == Some(bus))
            .map(|s| s.level)
        {
            p.set_track_send(ti, bus, level - dy * 0.004);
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

    #[test]
    fn hover_cell_maps_pointer_to_row_and_column() {
        let body = Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 200.0));
        assert_eq!(
            hover_cell(body, pos2(100.0 + NAME_W + 5.0, 50.0 + 5.0), 4, 6),
            Some((0, Some(0)))
        );
        assert_eq!(
            hover_cell(
                body,
                pos2(
                    100.0 + NAME_W + CELL_W * 2.0 + 3.0,
                    50.0 + ROW_H * 2.0 + 3.0
                ),
                4,
                6
            ),
            Some((2, Some(2)))
        );
        assert_eq!(hover_cell(body, pos2(10.0, 10.0), 4, 6), None);
    }
}
