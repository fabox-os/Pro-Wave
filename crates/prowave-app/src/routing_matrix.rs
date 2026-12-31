//! The Audio Routing Matrix (Window > Audio Routing Matrix): the project's wiring as a
//! grid, the way Ardour and Pro Tools show it.
//!
//! Every cell is a real input/output/send patch. The selected track and hovered endpoints
//! are illuminated; send level is painted numerically and responds to vertical drag.
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};
use prowave_engine::InputSource;

const ACCENT: Color32 = Color32::from_rgb(107, 178, 191);
const RAIL: Color32 = Color32::from_rgb(44, 44, 47);
const CELL: Color32 = Color32::from_rgb(36, 36, 39);
const CELL_LINE: Color32 = Color32::from_rgb(72, 72, 76);
const HEAD: Color32 = Color32::from_rgb(56, 56, 59);
const OUT_BLUE: Color32 = Color32::from_rgb(93, 164, 248);
const SEND_GREEN: Color32 = Color32::from_rgb(104, 211, 157);
const INK: Color32 = Color32::from_rgb(235, 239, 244);
const INK_DIM: Color32 = Color32::from_rgb(157, 177, 196);
const ROW_H: f32 = 29.0;
const NAME_W: f32 = 148.0;
const CELL_W: f32 = 76.0;
const HEAD_H: f32 = 43.0;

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

/// The cell under the pointer in a grid body, if any: (row, column). Over the name
/// column there is a row but no column.
fn hover_cell(body: Rect, pt: Pos2, rows: usize, cols: usize) -> Option<(usize, Option<usize>)> {
    if rows == 0 || cols == 0 || !body.contains(pt) {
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
    #[cfg(test)]
    body: Rect,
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
        #[cfg(test)]
        body: Rect::NOTHING,
    };
    if rows == 0 || cols == 0 {
        return events;
    }
    let body_w = NAME_W + cols as f32 * CELL_W;
    let body_h = rows as f32 * ROW_H;
    let (area, _) = ui.allocate_exact_size(vec2(body_w, HEAD_H + body_h), Sense::hover());
    let g = ui.painter_at(area);
    let body = Rect::from_min_size(area.min + vec2(0., HEAD_H), vec2(body_w, body_h));
    #[cfg(test)]
    {
        events.body = body;
    }
    g.rect_filled(area, 7., crate::studio_panel::WELL);
    let hover = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|&pt| ui.clip_rect().contains(pt))
        .and_then(|pt| hover_cell(body, pt, rows, cols));
    let font = FontId::proportional(12.);
    let small = FontId::proportional(10.5);
    let mono = FontId::monospace(11.0);

    // Destination headers use real labels and readable channel/bus numbers rather
    // than diagonal letters or fictitious hardware indicators.
    let header = Rect::from_min_size(area.min + vec2(2., 2.), vec2(NAME_W - 5., HEAD_H - 6.));
    g.rect_filled(header, 5., RAIL);
    g.text(
        pos2(header.left() + 12., header.top() + 12.),
        Align2::LEFT_CENTER,
        tr("Tracks"),
        small.clone(),
        INK_DIM,
    );
    g.text(
        pos2(header.left() + 12., header.bottom() - 13.),
        Align2::LEFT_CENTER,
        rail_label,
        FontId::proportional(15.),
        INK,
    );
    for (col, label) in col_labels.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(area.left() + NAME_W + col as f32 * CELL_W, area.top() + 2.),
            vec2(CELL_W - 3., HEAD_H - 6.),
        );
        let hot = hover.is_some_and(|(_, c)| c == Some(col));
        g.rect_filled(r, 5., if hot { HEAD } else { RAIL });
        g.rect_filled(
            Rect::from_min_size(pos2(r.left() + 6., r.top() + 5.), vec2(r.width() - 12., 2.)),
            1.,
            if hot { ACCENT } else { CELL_LINE },
        );
        g.text(
            pos2(r.center().x, r.top() + 12.),
            Align2::CENTER_CENTER,
            format!("{:02}", col + 1),
            mono.clone(),
            INK_DIM,
        );
        g.text(
            pos2(r.center().x, r.bottom() - 11.),
            Align2::CENTER_CENTER,
            crate::mixer::elide(&g, label, &small, r.width() - 8.),
            small.clone(),
            INK,
        );
        ui.interact(
            r,
            egui::Id::unique((id_prefix, "destination", col)),
            Sense::hover(),
        )
        .on_hover_text(label);
    }
    // Build the per-cell state once. An output and send may both target the same bus;
    // show both instead of painting one marker over the other.
    #[derive(Clone, Copy, Default)]
    struct Patch {
        output: bool,
        input: bool,
        send: Option<f32>,
    }
    let mut patches = vec![Patch::default(); rows * cols];
    for &(r, c, marker) in markers {
        if r >= rows || c >= cols {
            continue;
        }
        let patch = &mut patches[r * cols + c];
        match marker {
            Marker::Input => patch.input = true,
            Marker::Output => patch.output = true,
            Marker::Send(level) => patch.send = Some(level),
        }
    }
    for (row, name) in names.iter().enumerate() {
        let y = body.top() + row as f32 * ROW_H;
        let r = Rect::from_min_size(pos2(body.left() + 2., y), vec2(NAME_W - 5., ROW_H - 3.));
        if !ui.clip_rect().intersects(r)
            && !ui.clip_rect().intersects(Rect::from_min_size(
                pos2(body.left(), y),
                vec2(body_w, ROW_H),
            ))
        {
            continue;
        }
        let resp = ui
            .interact(
                r,
                egui::Id::unique((id_prefix, "name", row)),
                Sense::click(),
            )
            .on_hover_text(name);
        if resp.clicked() {
            events.name_clicked = Some(row);
        }
        let hot = hover.is_some_and(|(r, _)| r == row);
        let selected = selected_row == Some(row);
        g.rect_filled(r, 5., if selected || hot { HEAD } else { RAIL });
        g.rect_filled(
            Rect::from_min_size(
                pos2(r.left() + 3., r.top() + 6.),
                vec2(3., r.height() - 12.),
            ),
            1.5,
            if selected { ACCENT } else { CELL_LINE },
        );
        g.text(
            pos2(r.left() + 13., r.center().y),
            Align2::LEFT_CENTER,
            format!("{:02}", row + 1),
            mono.clone(),
            INK_DIM,
        );
        g.text(
            pos2(r.left() + 36., r.center().y),
            Align2::LEFT_CENTER,
            crate::mixer::elide(&g, name, &font, r.width() - 42.),
            font.clone(),
            INK,
        );
        for col in 0..cols {
            let rect = Rect::from_min_size(
                pos2(body.left() + NAME_W + col as f32 * CELL_W, y),
                vec2(CELL_W - 3., ROW_H - 3.),
            );
            if !ui.clip_rect().intersects(rect) {
                continue;
            }
            let patch = patches[row * cols + col];
            let hot_col = hover.is_some_and(|(_, c)| c == Some(col));
            let exact = hover == Some((row, Some(col)));
            let active = patch.input || patch.output || patch.send.is_some();
            let bg = if exact {
                HEAD
            } else if hot || hot_col || selected {
                Color32::from_rgb(26, 42, 56)
            } else {
                CELL
            };
            g.rect_filled(rect, 5., bg);
            let colr = if patch.input {
                ACCENT
            } else if patch.output {
                OUT_BLUE
            } else if patch.send.is_some() {
                SEND_GREEN
            } else {
                CELL_LINE
            };
            g.rect_stroke(
                rect,
                5.,
                Stroke::new(
                    if exact || active { 1.4 } else { 0.8 },
                    if exact { ACCENT } else { colr },
                ),
                egui::StrokeKind::Inside,
            );
            let status = if patch.input {
                tr("Input")
            } else if patch.output {
                tr("Output")
            } else if patch.send.is_some() {
                tr("Sends")
            } else {
                "—"
            };
            let response = ui
                .interact(
                    rect,
                    egui::Id::unique((id_prefix, row, col)),
                    Sense::click_and_drag(),
                )
                .on_hover_text(format!(
                    "{name} → {} · {status}{}",
                    col_labels[col],
                    patch
                        .send
                        .map(|v| format!(" {:02}%", (v.clamp(0., 1.) * 100.).round()))
                        .unwrap_or_default()
                ));
            if response.clicked() {
                events.clicked = Some((row, col));
            }
            if response.dragged() && patch.send.is_some() {
                events.dragged = Some((row, col, response.drag_delta().y));
            }
            // Recessed port socket becomes illuminated for the actual route, not a
            // decorative fake meter. Send fill represents real normalized level.
            let socket = pos2(rect.left() + 12., rect.center().y);
            g.circle_filled(socket, 6.6, crate::studio_panel::WELL);
            g.circle_stroke(socket, 6.6, Stroke::new(1.0, colr));
            if active {
                g.circle_filled(socket, 3.8, colr);
            }
            if patch.input || patch.output {
                g.text(
                    pos2(rect.left() + 23., rect.top() + 4.),
                    Align2::LEFT_TOP,
                    crate::mixer::elide(
                        &g,
                        status,
                        &small,
                        if patch.send.is_some() {
                            rect.width() - 55.
                        } else {
                            rect.width() - 27.
                        },
                    ),
                    small.clone(),
                    colr,
                );
            }
            if let Some(level) = patch.send {
                let v = if level.is_finite() {
                    level.clamp(0., 1.)
                } else {
                    0.
                };
                let x = rect.left() + 23.;
                let bar =
                    Rect::from_min_size(pos2(x, rect.bottom() - 6.), vec2(rect.width() - 29., 3.));
                g.rect_filled(bar, 1., CELL_LINE);
                g.rect_filled(
                    Rect::from_min_size(bar.min, vec2(bar.width() * v, bar.height())),
                    1.,
                    SEND_GREEN,
                );
                g.text(
                    pos2(rect.right() - 5., rect.top() + 4.),
                    Align2::RIGHT_TOP,
                    format!("{:02}%", (v * 100.).round()),
                    mono.clone(),
                    SEND_GREEN,
                );
            } else if !active {
                g.text(
                    pos2(rect.center().x, rect.center().y),
                    Align2::CENTER_CENTER,
                    "·",
                    mono.clone(),
                    INK_DIM,
                );
            }
        }
    }
    events
}

/// The window, while it is open.
pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let _ = show_window(ctx, p, s);
}

fn show_window(ctx: &egui::Context, p: &mut Project, s: &mut UiState) -> Option<Rect> {
    if !s.show_routing_matrix {
        return None;
    }
    if s.mixer.inputs.devices.is_empty() {
        s.mixer.inputs.refresh();
    }
    let mut open = true;
    let limit = (ctx.content_rect().size() - vec2(20., 20.)).max(vec2(180., 180.));
    let shown = egui::Window::new(tr("Audio Routing Matrix"))
            .title_bar(false)
            .collapsible(false)
        .id(egui::Id::unique("routing_matrix_compact"))
        .open(&mut open)
        .resizable(true)
        .min_size(vec2(340.,250.).min(limit))
        .default_size(vec2(580.,410.).min(limit))
        .max_size(limit)
        .frame(crate::studio_panel::frame(ACCENT))
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, ACCENT);
            crate::studio_panel::window_header(ui, tr("Audio Routing Matrix"), tr("Routing"), ACCENT);
            let mut add_bus = false;
            crate::studio_panel::card().show(ui, |ui| ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(p.free_bus().is_some(), egui::Button::new(format!("+ {}", tr("Bus"))))
                    .on_hover_text(tr("New Bus"))
                    .clicked()
                {
                    add_bus = true;
                }
                for (text, color) in [(tr("Input"), ACCENT),(tr("Output"),OUT_BLUE),(tr("Sends"),SEND_GREEN)] {
                    ui.label(egui::RichText::new(format!("● {text}")).strong().color(color));
                }
                ui.label(egui::RichText::new("ⓘ").color(INK_DIM)).on_hover_text(tr(
                    "Blue: the track's output. Green: a send copy (drag for its level). Click a cell to change its routing.",
                ));
            }));
            ui.add_space(2.0);
            let viewport_height = ui.available_height().clamp(72.,ctx.content_rect().height().max(72.));
            egui::ScrollArea::both()
                .max_height(viewport_height)
                .min_scrolled_height(72.)
                .min_scrolled_width(120.)
                .auto_shrink([false, false])
                .scroll_source(egui::scroll_area::ScrollSource {
                    drag: egui::scroll_area::DragScroll::Never,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    inputs_grid(ui, p, s);
                    ui.add_space(8.0);
                    buses_grid(ui, p);
                });
            if add_bus {
                p.add_bus();
            }
        });
    if !open {
        s.show_routing_matrix = false;
    }
    shown.map(|result| result.response.rect)
}

/// Inputs (rows: audio tracks) to tracks (columns: device inputs).
fn inputs_grid(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    let choices = input_choices(s.mixer.inputs.channels());
    let col_labels: Vec<String> = choices
        .iter()
        .map(|source| crate::audio_rec::input_label(*source))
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
                trf("Bus {}", &[bus])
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
    apply_bus_events(p, &tracks, &buses, events);
}

fn apply_bus_events(p: &mut Project, tracks: &[usize], buses: &[u16], events: GridEvents) {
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
        let already_send = t.sends.iter().any(|s| s.bus == Some(bus));
        if already_send || p.set_track_send(ti, bus, 0.5) {
            p.set_track_output(ti, 0);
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
    #[test]
    fn real_patchbay_click_routes_then_drag_changes_send_level() {
        let mut p = Project::empty();
        let track = p.add_track(TrackKind::Instrument);
        let tracks = [track];
        let buses = [0, 3];
        let labels = [String::from("Stereo Out"), String::from("Bus 3")];
        let names = [String::from("Instrument")];
        let mut h = crate::ui_test::Harness::new(340., 225.);
        let body = std::cell::Cell::new(Rect::NOTHING);
        {
            let mut frame = |ui: &mut Ui| {
                let t = &p.tracks[track];
                let mut marks = vec![];
                for (col, &bus) in buses.iter().enumerate() {
                    if t.output == bus {
                        marks.push((0, col, Marker::Output));
                    }
                    if let Some(send) = t.sends.iter().find(|send| send.bus == Some(bus)) {
                        marks.push((0, col, Marker::Send(send.level)));
                    }
                }
                let events = grid(
                    ui,
                    "Buses",
                    &names,
                    &labels,
                    Some(0),
                    "gesture_test",
                    &marks,
                );
                body.set(events.body);
                apply_bus_events(&mut p, &tracks, &buses, events);
            };
            h.settle(&mut frame);
            let area = body.get();
            let target = pos2(area.left() + NAME_W + CELL_W * 1.5, area.top() + ROW_H / 2.);
            h.click(target, &mut frame);
            h.click(target, &mut frame);
            h.drag(
                &[target, target - vec2(0., 15.), target - vec2(0., 28.)],
                egui::PointerButton::Primary,
                &mut frame,
            );
        }
        assert_eq!(p.tracks[track].output, 0);
        assert_eq!(p.tracks[track].sends[0].bus, Some(3));
        assert!(p.tracks[track].sends[0].level > 0.5);
    }

    #[test]
    fn output_and_existing_send_cycle_preserves_send_level() {
        let mut p = Project::empty();
        let track = 0;
        assert!(p.set_track_output(track, 3));
        assert!(p.set_track_send(track, 3, 0.2));
        cycle_cell(&mut p, track, 3);
        assert_eq!(p.tracks[track].output, 0);
        assert_eq!(p.tracks[track].sends[0].level, 0.2);
    }
    #[test]
    fn compact_floating_window_bounds_wide_patchbay_on_small_screens() {
        let mut p = Project::empty();
        for _ in 0..8 {
            p.add_track(TrackKind::Audio);
            p.add_bus();
        }
        let mut state = UiState::new();
        state.show_routing_matrix = true;
        state.mixer.inputs.devices = vec![prowave_engine::InputInfo {
            id: "fixture".into(),
            name: "Fixture interface".into(),
            channels: 32,
            is_default: true,
        }];
        let mut h = crate::ui_test::Harness::new(1024., 768.);
        let ctx = h.ctx.clone();
        let mut window = Rect::NOTHING;
        h.settle(|_| window = show_window(&ctx, &mut p, &mut state).expect("routing window"));
        assert!(
            window.width() <= 605. && window.height() <= 435.,
            "{window:?}"
        );
        h.size = vec2(420., 330.);
        h.settle(|_| window = show_window(&ctx, &mut p, &mut state).expect("routing window"));
        assert!(
            window.width() <= 420. && window.height() <= 330.,
            "{window:?}"
        );
    }
}
