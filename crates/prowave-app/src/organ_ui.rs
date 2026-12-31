//! Native drawbar organ editor. All controls modify the actual additive voice registration;
//! no samples, vendor assets, fake meters or external plug-in are involved.
use crate::{
    i18n::tr,
    model::{Project, Track, TrackKind},
};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
use prowave_project::OrganDoc;

const WOOD: Color32 = Color32::from_rgb(73, 43, 26);
const FACE: Color32 = Color32::from_rgb(35, 29, 25);
const BLACK: Color32 = Color32::from_rgb(15, 13, 12);
const METAL: Color32 = Color32::from_rgb(129, 105, 78);
const CREAM: Color32 = Color32::from_rgb(244, 224, 184);
const AMBER: Color32 = Color32::from_rgb(244, 177, 80);
const BRONZE: Color32 = Color32::from_rgb(112, 72, 41);
use crate::painted_panel::{alpha, mix};
const LABELS: [&str; 9] = ["16′", "5⅓′", "8′", "4′", "2⅔′", "2′", "1⅗′", "1⅓′", "1′"];
const REGISTERS: [&str; 4] = [
    "Classic Rock Organ",
    "Gospel Drawbars",
    "Jazz Combo Organ",
    "Soft Ballad Organ",
];

/// A library organ from older projects is editable too; only the actually selected sound
/// source receives these controls. A sampler/VST3i may retain it as an inactive fallback.
pub fn is_active(t: &Track) -> bool {
    matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer)
        && t.vst3_instrument.is_none()
        && t.drums.is_none()
        && t.sampler.is_none()
        && t.epiano.is_none()
        && t.soundfont.is_none()
        && (t.organ.is_some() || t.category == Some("Vintage B3 Organ"))
}

pub fn select(p: &mut Project, ti: usize) {
    let Some(t) = p
        .tracks
        .get_mut(ti)
        .filter(|t| matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer))
    else {
        return;
    };
    t.vst3_instrument = None;
    t.soundfont = None;
    t.sampler = None;
    t.epiano = None;
    t.drums = None;
    t.auto.end_pass();
    t.auto.held = None;
    t.auto.instrument.clear();
    t.instrument = Some("Pro Wave Organ");
    t.category = Some("Vintage B3 Organ");
    t.synth = None;
    t.organ = Some(crate::patches::organ_settings("Jazz Combo Organ"));
    p.song_rev = p.song_rev.wrapping_add(1);
}

fn local_style(ui: &mut Ui) {
    let v = &mut ui.style_mut().visuals;
    v.override_text_color = Some(CREAM);
    v.selection.bg_fill = Color32::from_rgb(92, 59, 32);
    v.selection.stroke = Stroke::new(1., AMBER);
    v.widgets.inactive.bg_fill = Color32::from_rgb(50, 38, 27);
    v.widgets.hovered.bg_fill = Color32::from_rgb(81, 53, 31);
    v.widgets.active.bg_fill = Color32::from_rgb(108, 70, 37);
    v.widgets.inactive.bg_stroke = Stroke::new(1., METAL);
    v.widgets.hovered.bg_stroke = Stroke::new(1., AMBER);
}
fn screw(g: &egui::Painter, c: egui::Pos2) {
    g.circle_filled(c + vec2(0., 1.5), 4.5, BLACK);
    g.circle_filled(c, 4.2, BRONZE);
    g.circle_stroke(c, 4.2, Stroke::new(0.65, METAL));
    g.line_segment(
        [c - vec2(2.6, -1.), c + vec2(2.6, -1.)],
        Stroke::new(1.1, BLACK),
    );
}
fn teak(g: &egui::Painter, r: Rect) {
    g.rect_filled(r, 6., WOOD);
    for i in 0..28 {
        let t = i as f32 / 27.;
        let y = r.top() + 4. + t * (r.height() - 8.);
        let points = (0..=24)
            .map(|j| {
                let x = j as f32 / 24.;
                pos2(
                    r.left() + 4. + x * (r.width() - 8.),
                    y + (x * 19. + i as f32 * 1.7).sin() * 1.5,
                )
            })
            .collect::<Vec<_>>();
        let col = if i % 3 == 0 {
            Color32::from_rgb(123, 75, 43)
        } else {
            Color32::from_rgb(39, 24, 17)
        };
        g.add(egui::Shape::line(points, Stroke::new(0.8, alpha(col, 145))));
    }
    g.rect_stroke(r, 6., Stroke::new(1., METAL), StrokeKind::Inside);
}

fn header(ui: &mut Ui, o: &OrganDoc) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::hover());
    let g = ui.painter_at(r);
    teak(&g, r);
    let plate = r.shrink2(vec2(9., 10.));
    g.rect_filled(plate, 5., FACE);
    g.rect_stroke(plate, 5., Stroke::new(1.2, METAL), StrokeKind::Inside);
    for p in [
        plate.left_top() + vec2(8., 8.),
        plate.right_top() + vec2(-8., 8.),
        plate.left_bottom() + vec2(8., -8.),
        plate.right_bottom() - vec2(8., 8.),
    ] {
        screw(&g, p);
    }
    let icon = pos2(plate.left() + 29., plate.center().y);
    for i in 0..3 {
        let y = icon.y - 12. + i as f32 * 11.;
        g.line_segment(
            [pos2(icon.x - 7., y), pos2(icon.x + 13., y)],
            Stroke::new(2., BRONZE),
        );
        g.rect_filled(
            Rect::from_center_size(pos2(icon.x - 1. + i as f32 * 4., y), vec2(8., 7.)),
            1.,
            AMBER,
        );
    }
    let font = FontId::proportional(23.);
    let title = crate::mixer::elide(
        &g,
        tr("Drawbar Organ"),
        &font,
        (plate.width() - if plate.width() > 540. { 295. } else { 65. }).max(65.),
    );
    g.text(
        pos2(plate.left() + 53., plate.top() + 8.),
        Align2::LEFT_TOP,
        title,
        font,
        CREAM,
    );
    g.text(
        pos2(plate.left() + 55., plate.bottom() - 10.),
        Align2::LEFT_BOTTOM,
        "PW / 9 H",
        FontId::monospace(11.),
        AMBER,
    );
    if plate.width() > 540. {
        let read = Rect::from_center_size(
            pos2(plate.right() - 118., plate.center().y),
            vec2(206., 34.),
        );
        g.rect_filled(read, 4., BLACK);
        g.rect_stroke(read, 4., Stroke::new(1., METAL), StrokeKind::Inside);
        let digits = format!(
            "{}{}{}  {}{}{}  {}{}{}",
            o.drawbars[0],
            o.drawbars[1],
            o.drawbars[2],
            o.drawbars[3],
            o.drawbars[4],
            o.drawbars[5],
            o.drawbars[6],
            o.drawbars[7],
            o.drawbars[8]
        );
        g.text(
            read.center() + vec2(0., 1.),
            Align2::CENTER_CENTER,
            &digits,
            FontId::monospace(21.),
            alpha(AMBER, 65),
        );
        g.text(
            read.center(),
            Align2::CENTER_CENTER,
            digits,
            FontId::monospace(20.),
            AMBER,
        );
    }
}

fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(FACE)
        .stroke(Stroke::new(1., METAL))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.), Sense::hover());
            let g = ui.painter();
            g.rect_filled(r, 3., BLACK);
            g.rect_filled(
                Rect::from_min_size(r.min + vec2(2., 3.), vec2(3., 17.)),
                1.,
                AMBER,
            );
            g.text(
                pos2(r.left() + 12., r.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(14.),
                AMBER,
            );
            screw(g, pos2(r.right() - 8., r.center().y));
            ui.add_space(4.);
            add(ui);
        });
    ui.add_space(5.);
}

/// Physical pull-out bars: 0 is fully in at the top, 8 is fully out. A click or a drag
/// changes a real harmonic, including the end stops, and double-click resets it.
fn drawbar(ui: &mut Ui, index: usize, value: &mut u8) {
    let (r, response) = ui.allocate_exact_size(vec2(53., 188.), Sense::click_and_drag());
    let g = ui.painter_at(r);
    let top = r.top() + 31.;
    let bottom = r.bottom() - 25.;
    let rail = Rect::from_min_max(
        pos2(r.center().x - 6., top - 5.),
        pos2(r.center().x + 6., bottom + 5.),
    );
    g.rect_filled(r.shrink(2.), 5., Color32::from_rgb(29, 23, 19));
    g.rect_stroke(
        r.shrink(2.),
        5.,
        Stroke::new(0.8, METAL),
        StrokeKind::Inside,
    );
    g.rect_filled(rail.expand(3.), 4., BRONZE);
    g.rect_filled(rail, 3., Color32::BLACK);
    g.rect_stroke(rail, 3., Stroke::new(1., METAL), StrokeKind::Inside);
    for step in 0..=8 {
        let y = top + (bottom - top) * step as f32 / 8.;
        g.line_segment(
            [pos2(r.left() + 6., y), pos2(r.left() + 11., y)],
            Stroke::new(1., METAL),
        );
        g.text(
            pos2(r.right() - 8., y),
            Align2::CENTER_CENTER,
            step.to_string(),
            FontId::monospace(8.),
            Color32::from_gray(128),
        );
    }
    if response.dragged() || response.clicked() {
        if let Some(ptr) = response.interact_pointer_pos() {
            *value = (((ptr.y - top) / (bottom - top)) * 8.)
                .round()
                .clamp(0., 8.) as u8;
        }
    }
    if response.double_clicked() {
        *value = 0;
    }
    let y = top + (bottom - top) * f32::from(*value) / 8.;
    let shaft = Rect::from_min_max(
        pos2(r.center().x - 3., top - 5.),
        pos2(r.center().x + 3., y + 5.),
    );
    g.rect_filled(shaft, 1., METAL);
    let cap = Rect::from_center_size(pos2(r.center().x, y), vec2(31., 20.));
    let color = match index {
        0 | 1 => Color32::from_rgb(148, 90, 52),
        2 | 3 | 5 | 8 => CREAM,
        _ => Color32::from_gray(38),
    };
    g.rect_filled(cap.translate(vec2(0., 2.)), 3., Color32::BLACK);
    g.rect_filled(cap, 3., color);
    g.rect_filled(cap.shrink2(vec2(2., 2.)), 2., mix(color, CREAM, 0.12));
    g.rect_filled(
        Rect::from_min_size(cap.left_top() + vec2(2., 14.), vec2(cap.width() - 4., 4.)),
        1.,
        mix(color, BLACK, 0.5),
    );
    g.rect_stroke(cap, 3., Stroke::new(1., METAL), StrokeKind::Inside);
    for dy in [-4., 0., 4.] {
        g.line_segment(
            [
                pos2(cap.left() + 4., y + dy),
                pos2(cap.right() - 4., y + dy),
            ],
            Stroke::new(0.7, Color32::from_black_alpha(85)),
        );
    }
    g.text(
        pos2(r.center().x, r.top() + 10.),
        Align2::CENTER_CENTER,
        LABELS[index],
        FontId::proportional(11.),
        CREAM,
    );
    let read = Rect::from_center_size(pos2(r.center().x, r.bottom() - 11.), vec2(27., 17.));
    g.rect_filled(read, 3., BLACK);
    g.rect_stroke(read, 3., Stroke::new(0.8, METAL), StrokeKind::Inside);
    g.text(
        read.center(),
        Align2::CENTER_CENTER,
        value.to_string(),
        FontId::monospace(13.),
        AMBER,
    );
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(("organ_drawbar", index)), r));
}

fn rotary(ui: &mut Ui, label: &str, value: &mut f32, min: f32, max: f32, unit: &str) {
    let (r, response) = ui.allocate_exact_size(vec2(101., 108.), Sense::click_and_drag());
    let g = ui.painter_at(r);
    let center = pos2(r.center().x, r.top() + 46.);
    let norm = ((*value - min) / (max - min)).clamp(0., 1.);
    let polar = |n: f32, rad: f32| {
        let a = (-225. + 270. * n).to_radians();
        center + vec2(a.cos(), a.sin()) * rad
    };
    g.rect_filled(r.shrink(2.), 5., BLACK);
    g.rect_stroke(
        r.shrink(2.),
        5.,
        Stroke::new(0.8, METAL),
        StrokeKind::Inside,
    );
    let arc: Vec<_> = (0..=30)
        .map(|i| polar(norm * i as f32 / 30., 27.))
        .collect();
    if norm > 0.001 {
        g.add(egui::Shape::line(
            arc.clone(),
            Stroke::new(6., alpha(AMBER, 35)),
        ));
        g.add(egui::Shape::line(arc, Stroke::new(2.4, AMBER)));
    }
    for i in 0..=20 {
        let n = i as f32 / 20.;
        g.line_segment(
            [polar(n, 24.), polar(n, if i % 5 == 0 { 28. } else { 26. })],
            Stroke::new(1., if n <= norm { AMBER } else { METAL }),
        );
    }
    g.circle_filled(center + vec2(0., 3.), 25., Color32::BLACK);
    g.circle_filled(center, 23., BRONZE);
    g.circle_stroke(center, 23., Stroke::new(1.2, METAL));
    g.circle_filled(center, 20., METAL);
    for i in 0..24 {
        let a = i as f32 * std::f32::consts::TAU / 24.;
        let d = vec2(a.cos(), a.sin());
        g.line_segment([center + d * 17., center + d * 20.], Stroke::new(1., BLACK));
    }
    for i in 0..12 {
        let t = i as f32 / 11.;
        g.circle_filled(
            center + vec2(-1.5, -2.) * t,
            18. - t * 16.,
            mix(
                Color32::from_rgb(46, 37, 29),
                Color32::from_rgb(119, 100, 77),
                t,
            ),
        );
    }
    let tip = polar(norm, 14.);
    g.line_segment(
        [center + (tip - center) * 0.45, tip],
        Stroke::new(2.4, CREAM),
    );
    let fitted = crate::mixer::elide(&g, label, &FontId::proportional(11.), r.width() - 4.);
    g.text(
        pos2(r.center().x, r.top() + 2.),
        Align2::CENTER_TOP,
        fitted,
        FontId::proportional(11.),
        CREAM,
    );
    let text = if unit == "%" {
        format!("{:.0}%", *value * 100.)
    } else {
        format!("{:.2} {unit}", *value)
    };
    let read = Rect::from_center_size(
        pos2(r.center().x, r.bottom() - 12.),
        vec2(r.width() - 12., 19.),
    );
    g.rect_filled(read, 3., Color32::BLACK);
    g.rect_stroke(read, 3., Stroke::new(0.8, METAL), StrokeKind::Inside);
    g.text(
        read.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::monospace(11.),
        AMBER,
    );
    if response.dragged() {
        let dy = ui.input(|i| i.pointer.delta().y);
        let fine = ui.input(|i| i.modifiers.shift);
        *value = (norm - dy * if fine { 0.001 } else { 0.005 }).clamp(0., 1.) * (max - min) + min;
    }
}

/// Static rotor setting diagram (not motion or signal metering). Frequency is the actual
/// selected motor target; depth is the stored modulation amount.
fn rotor_diagram(ui: &mut Ui, o: &OrganDoc) {
    let (r, _) = ui.allocate_exact_size(vec2(154., 108.), Sense::hover());
    let g = ui.painter_at(r);
    g.rect_filled(r.shrink(2.), 5., BLACK);
    g.rect_stroke(r.shrink(2.), 5., Stroke::new(1., METAL), StrokeKind::Inside);
    let c = pos2(r.left() + 43., r.center().y);
    for rad in [34., 27., 20.] {
        g.circle_stroke(c, rad, Stroke::new(1., METAL));
    }
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::TAU / 12.;
        let q = vec2(a.cos(), a.sin());
        g.line_segment([c + q * 28., c + q * 32.], Stroke::new(1., BRONZE));
    }
    let horn = [
        c + vec2(-7., -4.),
        c + vec2(23., -17.),
        c + vec2(23., 17.),
        c + vec2(-7., 4.),
    ];
    g.add(egui::Shape::convex_polygon(
        horn.to_vec(),
        BRONZE,
        Stroke::new(1., METAL),
    ));
    g.circle_filled(c, 7., AMBER);
    let freq = match o.leslie {
        1 => 0.8,
        2 => 6.8,
        _ => 0.,
    };
    let text = format!("{freq:.1} Hz");
    g.text(
        pos2(r.left() + 88., r.top() + 25.),
        Align2::LEFT_TOP,
        text,
        FontId::monospace(11.),
        AMBER,
    );
    g.text(
        pos2(r.left() + 88., r.top() + 45.),
        Align2::LEFT_TOP,
        format!("{:.0}%", o.leslie_depth * 100.),
        FontId::monospace(11.),
        CREAM,
    );
    let groove = Rect::from_min_size(pos2(r.left() + 88., r.top() + 66.), vec2(53., 5.));
    g.rect_filled(groove, 2., FACE);
    g.rect_filled(
        Rect::from_min_size(groove.min, vec2(groove.width() * o.leslie_depth, 5.)),
        2.,
        AMBER,
    );
}

fn panel(ui: &mut Ui, o: &mut OrganDoc, reset: OrganDoc) {
    ui.scope(|ui| {
        local_style(ui);
        Frame::new()
            .fill(WOOD)
            .stroke(Stroke::new(1.4, METAL))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(9))
            .show(ui, |ui| {
                header(ui, o);
                ui.add_space(6.);
                section(ui, tr("Registration"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for &name in &REGISTERS {
                            if ui.button(name).clicked() {
                                *o = crate::patches::organ_settings(name);
                            }
                        }
                        ui.separator();
                        if ui.button(tr("Reset")).clicked() {
                            *o = reset;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (i, value) in o.drawbars.iter_mut().enumerate() {
                            drawbar(ui, i, value);
                        }
                    });
                });
                if ui.available_width() >= 600. {
                    ui.columns(2, |cols| {
                        section(&mut cols[0], tr("Percussion"), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.selectable_value(&mut o.percussion, 0, tr("Off"));
                                ui.selectable_value(&mut o.percussion, 2, "2×");
                                ui.selectable_value(&mut o.percussion, 3, "3×");
                            });
                            ui.horizontal_wrapped(|ui| {
                                rotary(
                                    ui,
                                    tr("Percussion Level"),
                                    &mut o.percussion_level,
                                    0.,
                                    1.,
                                    "%",
                                );
                                rotary(
                                    ui,
                                    tr("Percussion Decay"),
                                    &mut o.percussion_decay,
                                    0.02,
                                    2.,
                                    "s",
                                );
                                rotary(ui, tr("Key Click"), &mut o.key_click, 0., 1., "%");
                            });
                        });
                        section(&mut cols[1], tr("Rotor"), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.selectable_value(&mut o.leslie, 0, tr("Off"));
                                ui.selectable_value(&mut o.leslie, 1, tr("Slow"));
                                ui.selectable_value(&mut o.leslie, 2, tr("Fast"));
                            });
                            ui.horizontal_wrapped(|ui| {
                                rotor_diagram(ui, o);
                                rotary(ui, tr("Rotor Depth"), &mut o.leslie_depth, 0., 1., "%");
                            });
                        });
                    });
                } else {
                    section(ui, tr("Percussion"), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut o.percussion, 0, tr("Off"));
                            ui.selectable_value(&mut o.percussion, 2, "2×");
                            ui.selectable_value(&mut o.percussion, 3, "3×");
                        });
                        ui.horizontal_wrapped(|ui| {
                            rotary(
                                ui,
                                tr("Percussion Level"),
                                &mut o.percussion_level,
                                0.,
                                1.,
                                "%",
                            );
                            rotary(
                                ui,
                                tr("Percussion Decay"),
                                &mut o.percussion_decay,
                                0.02,
                                2.,
                                "s",
                            );
                            rotary(ui, tr("Key Click"), &mut o.key_click, 0., 1., "%");
                        });
                    });
                    section(ui, tr("Rotor"), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut o.leslie, 0, tr("Off"));
                            ui.selectable_value(&mut o.leslie, 1, tr("Slow"));
                            ui.selectable_value(&mut o.leslie, 2, tr("Fast"));
                        });
                        ui.horizontal_wrapped(|ui| {
                            rotor_diagram(ui, o);
                            rotary(ui, tr("Rotor Depth"), &mut o.leslie_depth, 0., 1., "%");
                        });
                    });
                }
                section(ui, tr("Modulation"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        rotary(ui, tr("Vibrato Rate"), &mut o.vibrato_hz, 0.1, 12., "Hz");
                        rotary(ui, tr("Vibrato Depth"), &mut o.vibrato_cents, 0., 50., "ct");
                    });
                });
                ui.label(
                    RichText::new(tr("Drawbars and rotor respond while notes are held."))
                        .small()
                        .color(CREAM),
                );
            });
    });
}

/// Track-specific native editor; closes if its source was replaced.
pub fn show(ctx: &egui::Context, p: &mut Project, window: &mut Option<usize>) {
    let Some(ti) = *window else {
        return;
    };
    let Some(track) = p.tracks.get(ti).filter(|t| is_active(t)) else {
        *window = None;
        return;
    };
    let before = track
        .organ
        .unwrap_or_else(|| crate::patches::organ_settings(&track.name));
    let reset = crate::patches::organ_settings(if REGISTERS.contains(&track.name.as_str()) {
        &track.name
    } else {
        "Jazz Combo Organ"
    });
    let mut edited = before;
    let mut open = true;
    let title = format!("{} · {}", tr("Drawbar Organ"), track.name);
    egui::Window::new(title.clone())
        .title_bar(false)
        .collapsible(false)
        .frame(crate::studio_panel::frame(AMBER))
        .id(egui::Id::unique("native_organ_window"))
        .open(&mut open)
        .default_width(610.)
        .default_height(560.)
        .min_width(330.)
        .resizable(true)
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, AMBER);
            crate::studio_panel::window_chrome(ui, &title, AMBER);
            egui::ScrollArea::vertical().show(ui, |ui| panel(ui, &mut edited, reset));
        });
    let edited = edited.sanitized();
    if edited != before {
        p.tracks[ti].organ = Some(edited);
    }
    if !open {
        *window = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_organ_panel_renders_at_narrow_and_wide_sizes_without_mutation() {
        for width in [360., 780.] {
            let ctx = egui::Context::default();
            let mut value = OrganDoc::default();
            let before = value;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 660.))),
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| panel(ui, &mut value, before));
                },
            );
            output.textures_delta.clear();
            assert_eq!(value, before);
            assert!(
                output.shapes.len() > 100,
                "organ hardware panel really paints"
            );
            for i in 0..9usize {
                let r = ctx
                    .data(|d| d.get_temp::<Rect>(egui::Id::unique(("organ_drawbar", i))))
                    .unwrap();
                assert!(
                    r.left() >= 0. && r.right() <= width + 3.,
                    "drawbar fits {width}: {r:?}"
                );
            }
        }
    }

    #[test]
    fn actual_drawbar_gesture_changes_synth_patch_persists_and_undoes() {
        let mut p = Project::empty();
        select(&mut p, 0);
        let before = p.tracks[0].organ.unwrap();
        assert_eq!(before.drawbars[3], 0);
        let mut history = crate::undo::History::new(&p);
        let mut window = Some(0);
        let mut h = crate::ui_test::Harness::new(900., 720.);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut window));
        let rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("organ_drawbar", 3usize))))
            .expect("real drawbar");
        h.click(pos2(rect.center().x, rect.bottom() - 27.), |ui| {
            show(ui.ctx(), &mut p, &mut window)
        });
        let after = p.tracks[0].organ.unwrap();
        assert!(after.drawbars[3] >= 7);
        let patch = crate::patches::synth_patch(&p.tracks[0]);
        assert_eq!(patch.voice, prowave_engine::VoiceKind::DrawbarOrgan);
        assert_eq!(patch.drawbars, after.drawbars);
        let (doc, _) = crate::project_io::to_doc(&p);
        let (restored, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(restored.tracks[0].organ, Some(after));
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[0].organ, Some(before));
    }

    #[test]
    fn malformed_optional_registration_does_not_break_project_and_ranges_are_bounded() {
        let mut p = Project::empty();
        select(&mut p, 0);
        let (doc, _) = crate::project_io::to_doc(&p);
        let mut encoded = serde_json::to_value(doc).unwrap();
        encoded["tracks"][0]["organ"]["drawbars"] = serde_json::json!([1, 2]);
        let decoded: prowave_project::ProjectDoc = serde_json::from_value(encoded).unwrap();
        assert!(decoded.tracks[0].organ.is_none());
        let bad = OrganDoc {
            drawbars: [255; 9],
            percussion: 255,
            leslie: 255,
            percussion_decay: f32::NAN,
            vibrato_cents: 999.,
            ..OrganDoc::default()
        }
        .sanitized();
        assert_eq!(bad.drawbars, [8; 9]);
        assert_eq!(bad.percussion, 0);
        assert_eq!(bad.leslie, 2);
        assert!(bad.percussion_decay.is_finite());
        assert_eq!(bad.vibrato_cents, 50.);
    }

    #[test]
    fn source_replacement_closes_editor_and_legacy_patch_remains_editable() {
        let mut p = Project::empty();
        p.tracks[0].category = Some("Vintage B3 Organ");
        p.tracks[0].name = "Soft Ballad Organ".into();
        assert!(is_active(&p.tracks[0]));
        let patch = crate::patches::synth_patch(&p.tracks[0]);
        assert_eq!(patch.voice, prowave_engine::VoiceKind::DrawbarOrgan);
        p.tracks[0].epiano = Some(crate::model::EPianoUse::default());
        let mut window = Some(0);
        let mut h = crate::ui_test::Harness::new(700., 500.);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut window));
        assert!(window.is_none());
        assert!(p.tracks[0].organ.is_none());
    }
}
