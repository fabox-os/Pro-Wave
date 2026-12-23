//! The Live Loops window: the toolbar, the grid and the Remix FX pads.
use super::control::Queued;
use super::{add, cell, pads, set_cell, Mode, Quantize, MAX_SCENES};
use crate::egui_edge::ContextWaker;
use crate::egui_edge::ToColor32;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::widgets::context_menu;
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui};

const NAME_WIDTH: f32 = 128.0;
const CELL: egui::Vec2 = vec2(92.0, 40.0);

fn cell_width(s: &UiState) -> f32 {
    if s.live.wide {
        CELL.x * 2.0
    } else {
        CELL.x
    }
}

pub(super) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    add::poll(p, s, &ctx.waker());
    if !s.live.open {
        release_all(p, s);
        return;
    }
    let mut open = true;
    egui::Window::new(tr("Live Loops"))
        .id(egui::Id::unique("live-loops"))
        .open(&mut open)
        .collapsible(false)
        .default_size([760.0, 440.0])
        .default_pos([300.0, 120.0])
        .show(ctx, |ui| {
            toolbar(ui, p, s);
            ui.separator();
            let height = (ui.available_height() - 176.0).max(96.0);
            egui::ScrollArea::both()
                .id_salt("live-grid")
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| grid(ui, p, s));
            ui.separator();
            pads::show(ui, s);
        });
    if !ctx.input(|i| i.pointer.primary_down()) {
        s.live.release(p);
    }
    s.live.open &= open;
    if s.live.running() {
        ctx.request_repaint();
    }
}

/// With the window closed nothing is held, and no pad stays on.
fn release_all(p: &Project, s: &mut UiState) {
    s.live.release(p);
    s.live.remix = Default::default();
}

fn toolbar(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Quantize Start:"));
        egui::ComboBox::from_id_salt("live-quantize")
            .selected_text(p.live.quantize.shown())
            .show_ui(ui, |ui| {
                for q in Quantize::ALL {
                    ui.selectable_value(&mut p.live.quantize, q, q.shown());
                }
            });
        let recording = s.live.recording();
        if ui
            .selectable_label(recording, tr("Record Performance"))
            .clicked()
        {
            if recording {
                if s.live.end_record(p) {
                    s.tracks.clear_selection();
                }
            } else {
                s.live.record(p);
            }
        }
        if ui.button(tr("Stop All")).clicked() {
            s.live.stop_all(p);
        }
        if ui
            .add_enabled(
                s.live.owns_tracks(),
                egui::Button::new(tr("Back to Tracks")),
            )
            .clicked()
        {
            s.live.back_to_tracks(p);
        }
        if ui
            .add_enabled(
                p.live.scenes < MAX_SCENES,
                egui::Button::new(tr("Add Scene")),
            )
            .clicked()
        {
            p.live.scenes += 1;
        }
    });
}

fn grid(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    // Every scene with a loop is shown, whatever the setting says.
    let used = p.tracks.iter().map(|t| t.live.len()).max().unwrap_or(0);
    let scenes = p.live.scenes.max(used.min(usize::from(MAX_SCENES)) as u8);
    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
    ui.horizontal(|ui| {
        ui.allocate_exact_size(vec2(NAME_WIDTH, 22.0), Sense::hover());
        for scene in 0..scenes {
            let label = trf("Scene {}", &[&(u32::from(scene) + 1)]);
            let button = egui::Button::new(format!("▶ {label}")).selected(scene == s.live.focus);
            if ui.add_sized(vec2(cell_width(s), 22.0), button).clicked() {
                s.live.focus = scene;
                s.live.start_scene(p, scene);
            }
        }
    });
    for track in 0..p.tracks.len() {
        ui.horizontal(|ui| {
            name(ui, p, s, track);
            for scene in 0..scenes {
                slot(ui, p, s, track, scene);
            }
        });
    }
    ui.label(egui::RichText::new(tr("Right-click a cell to add a loop.")).weak());
}

/// The track's name and its stop button.
fn name(ui: &mut Ui, p: &Project, s: &mut UiState, track: usize) {
    let (rect, _) = ui.allocate_exact_size(vec2(NAME_WIDTH, CELL.y), Sense::hover());
    let Some(t) = p.tracks.get(track) else {
        return;
    };
    let stop = Rect::from_min_size(
        pos2(rect.right() - 24.0, rect.center().y - 11.0),
        vec2(22.0, 22.0),
    );
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 3.0, crate::theme::PANEL);
    g.rect_filled(rect.with_max_x(rect.left() + 4.0), 0.0, t.color.color32());
    g.with_clip_rect(rect.with_max_x(stop.left() - 2.0)).text(
        pos2(rect.left() + 9.0, rect.center().y),
        Align2::LEFT_CENTER,
        &t.name,
        FontId::proportional(12.0),
        crate::theme::TEXT,
    );
    let response = ui.put(stop, egui::Button::new("■"));
    if response.on_hover_text(tr("Stop Track")).clicked() {
        s.live.stop(p, track);
    }
}

/// One cell of the grid.
fn slot(ui: &mut Ui, p: &mut Project, s: &mut UiState, track: usize, scene: u8) {
    let size = vec2(cell_width(s), CELL.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    // A tap can go down and up within one frame: `clicked` catches it then.
    let pressed = (response.is_pointer_button_down_on() || response.clicked())
        && ui.input(|i| i.pointer.primary_pressed());
    if pressed {
        s.live.press(p, track, scene);
    }
    if let Some(dragged) = response.dnd_release_payload::<crate::loops::Dragged>() {
        add::add_file(p, s, track, scene, &dragged.path);
    }
    paint(ui, p, s, rect, track, scene);
    if scene == s.live.focus && track == p.selected_track {
        let stroke = Stroke::new(1.5, Color32::WHITE);
        ui.painter()
            .rect_stroke(rect, 3.0, stroke, StrokeKind::Inside);
    }
    menu(&response, p, s, track, scene);
}

fn paint(ui: &Ui, p: &Project, s: &UiState, rect: Rect, track: usize, scene: u8) {
    let g = ui.painter_at(rect);
    let Some(loop_cell) = cell(p, track, scene) else {
        g.rect_filled(rect, 3.0, crate::theme::GRID_BG);
        return;
    };
    let row = s.live.row(track);
    let playing = row.playing.filter(|(playing, _)| *playing == scene);
    let queued = match row.queued {
        Some(Queued::Start { scene: queued, .. }) => queued == scene,
        Some(Queued::Stop { .. }) => playing.is_some(),
        None => false,
    };
    let color = loop_cell
        .region
        .params
        .color
        .or_else(|| p.tracks.get(track).map(|t| t.color))
        .map_or(crate::theme::ACCENT_BLUE, ToColor32::color32);
    let dim = if playing.is_some() { 0.85 } else { 0.55 };
    g.rect_filled(rect, 3.0, color.gamma_multiply(dim));
    g.text(
        rect.left_top() + vec2(5.0, 4.0),
        Align2::LEFT_TOP,
        &loop_cell.region.name,
        FontId::proportional(11.0),
        Color32::WHITE,
    );
    g.text(
        rect.left_bottom() + vec2(5.0, -4.0),
        Align2::LEFT_BOTTOM,
        tr(loop_cell.mode.label()),
        FontId::proportional(10.0),
        Color32::from_white_alpha(150),
    );
    if let Some((_, origin)) = playing.filter(|_| p.playing) {
        let done = (p.position_beats - origin).rem_euclid(loop_cell.beats) / loop_cell.beats;
        let bar = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - 3.0),
            vec2(rect.width() * done as f32, 3.0),
        );
        g.rect_filled(bar, 0.0, Color32::WHITE);
    }
    // A queued cell blinks until it takes over.
    let blink = queued && (ui.input(|i| i.time) * 4.0).fract() < 0.5;
    let edge = if blink {
        Stroke::new(2.0, Color32::from_rgb(0xff, 0xd0, 0x40))
    } else if playing.is_some() {
        Stroke::new(2.0, Color32::from_rgb(0x60, 0xe0, 0x60))
    } else {
        Stroke::new(1.0, Color32::from_black_alpha(120))
    };
    g.rect_stroke(rect, 3.0, edge, StrokeKind::Inside);
}

fn menu(response: &egui::Response, p: &mut Project, s: &mut UiState, track: usize, scene: u8) {
    context_menu(response, |ui| {
        let can_add = add::selected_region(p, s).is_some();
        if ui
            .add_enabled(can_add, egui::Button::new(tr("Add Selected Region")))
            .clicked()
        {
            add::add_selected(p, s, track, scene);
            ui.close();
        }
        if ui.button(tr("Add Loop or Audio File…")).clicked() {
            ui.close();
            let picked = rfd::FileDialog::new()
                .add_filter(
                    tr("Audio"),
                    &["wav", "aif", "aiff", "caf", "flac", "mp3", "m4a", "ogg"],
                )
                .pick_file();
            if let Some(path) = picked {
                add::add_file(p, s, track, scene, &path);
            }
        }
        let Some(mode) = cell(p, track, scene).map(|c| c.mode) else {
            return;
        };
        ui.separator();
        ui.label(tr("Play Mode"));
        for choice in Mode::ALL {
            if ui.radio(mode == choice, tr(choice.label())).clicked() {
                let changed = cell(p, track, scene).cloned().map(|mut c| {
                    c.mode = choice;
                    c
                });
                set_cell(p, track, scene, changed);
                ui.close();
            }
        }
        ui.separator();
        if ui.button(tr("Clear Cell")).clicked() {
            set_cell(p, track, scene, None);
            ui.close();
        }
    });
}
