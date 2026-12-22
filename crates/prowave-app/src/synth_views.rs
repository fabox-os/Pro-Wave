//! What each instrument window shows: the settings in their sections, and the views some
//! instruments draw themselves (drawbars, pads, router). `synth_views_more.rs` has Alchemy,
//! Ultrabeat and the orchestra.
use crate::i18n::tr;
use crate::synth_use::SynthUse;
use crate::synth_widgets as w;
use egui::{Color32, Ui};
use prowave_instruments::{es2, organ, retro, sculpture, Kind, ParamKind, ParamSpec};
use std::ops::Range;

/// The widest a row of sections gets.
const ROW_WIDTH: f32 = 1_000.0;
/// The width of a list and its caption.
const LIST_WIDTH: f32 = 112.0;

/// The whole window's content. `beat` is the playhead while the song plays.
pub(crate) fn show(ui: &mut Ui, s: &mut SynthUse, beat: Option<f64>) {
    let all = 0..prowave_instruments::params(s.kind).len();
    match s.kind {
        Kind::Organ => {
            drawbars(ui, s);
            sections(ui, s, all, |spec| spec.section != "Drawbars");
        }
        Kind::Es2 => {
            sections(ui, s, all, |_| true);
            ui.horizontal_top(|ui| {
                vector(ui, s);
                router(ui, s);
            });
        }
        Kind::RetroSynth => {
            let shown = retro::engine_section(s.get(retro::ENGINE) as usize);
            sections(ui, s, all, |spec| {
                !spec.section.ends_with(" Engine") || spec.section == shown
            });
        }
        Kind::Sculpture => {
            ui.horizontal_top(|ui| {
                material(ui, s);
                ui.vertical(|ui| {
                    sections(ui, s, all, |_| true);
                });
            });
        }
        Kind::Alchemy => crate::synth_views_more::alchemy_view(ui, s),
        Kind::Ultrabeat => crate::synth_views_more::ultrabeat_view(ui, s, beat),
        Kind::Strings | Kind::Horns => crate::synth_views_more::orchestra_view(ui, s),
        Kind::Clav => sections(ui, s, all, |_| true),
    }
}

/// The short name over a list or a check box.
fn caption(ui: &mut Ui, name: &str) {
    ui.add(egui::Label::new(egui::RichText::new(name).size(10.0)).truncate());
}

/// One setting as a knob, a list or a check box.
pub(crate) fn control(ui: &mut Ui, s: &mut SynthUse, index: usize) {
    let Some(spec) = prowave_instruments::params(s.kind).get(index) else {
        return;
    };
    let value = s.get(index);
    let name = tr(spec.name);
    let next = match spec.kind {
        ParamKind::Knob(_) | ParamKind::Log(_) | ParamKind::Int(_) => {
            w::knob(ui, name, spec, value)
        }
        ParamKind::Choice(names) => labelled(ui, LIST_WIDTH, |ui| {
            caption(ui, name);
            let mut picked = value as usize;
            let shown = names.get(picked).map_or("", |n| tr(n));
            egui::ComboBox::from_id_salt(("synth-choice", index))
                .width(LIST_WIDTH - 8.0)
                .truncate()
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut picked, i, tr(n));
                    }
                });
            (picked != value as usize).then_some(picked as f32)
        }),
        ParamKind::Toggle => labelled(ui, w::KNOB_SIZE.x, |ui| {
            caption(ui, name);
            let mut on = value >= 0.5;
            ui.checkbox(&mut on, "")
                .changed()
                .then_some(f32::from(u8::from(on)))
        }),
        ParamKind::Hidden => None,
    };
    if let Some(v) = next {
        s.set(index, v);
    }
}

/// The width a setting takes in its section.
fn width_of(spec: &ParamSpec) -> f32 {
    match spec.kind {
        ParamKind::Choice(_) => LIST_WIDTH,
        _ => w::KNOB_SIZE.x,
    }
}

/// A column `width` wide and as high as a knob.
fn labelled<R>(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
    let size = egui::vec2(width, w::KNOB_SIZE.y);
    ui.allocate_ui(size, |ui| {
        ui.set_min_size(size);
        ui.set_max_width(width);
        ui.vertical_centered(content).inner
    })
    .inner
}

/// A titled box.
pub(crate) fn panel<R>(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.strong(title);
                content(ui)
            })
            .inner
        })
        .inner
}

/// The settings of `range` that `keep` lets through, each section in its own box, as many boxes
/// in a row as fit.
pub(crate) fn sections(
    ui: &mut Ui,
    s: &mut SynthUse,
    range: Range<usize>,
    keep: impl Fn(&ParamSpec) -> bool,
) {
    let specs = prowave_instruments::params(s.kind);
    let mut groups: Vec<(&'static str, Vec<usize>)> = Vec::new();
    for i in range {
        let Some(spec) = specs.get(i) else {
            break;
        };
        if spec.kind == ParamKind::Hidden || spec.section.is_empty() || !keep(spec) {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == spec.section) {
            Some(g) => g.1.push(i),
            None => groups.push((spec.section, vec![i])),
        }
    }
    let gap = ui.spacing().item_spacing.x;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut used = ROW_WIDTH;
    for (g, (_, list)) in groups.iter().enumerate() {
        let width = list.iter().map(|&i| width_of(&specs[i]) + gap).sum::<f32>() + 22.0;
        match rows.last_mut() {
            Some(row) if used + width <= ROW_WIDTH => {
                row.push(g);
                used += width;
            }
            _ => {
                rows.push(vec![g]);
                used = width;
            }
        }
    }
    for row in rows {
        ui.horizontal_top(|ui| {
            for g in row {
                let (title, list) = &groups[g];
                ui.push_id(title, |ui| {
                    panel(ui, tr(title), |ui| {
                        ui.horizontal_top(|ui| {
                            for &i in list {
                                control(ui, s, i);
                            }
                        });
                    });
                });
            }
        });
    }
}

/// The nine drawbars of the organ, coloured as on the console.
fn drawbars(ui: &mut Ui, s: &mut SynthUse) {
    const BROWN: Color32 = Color32::from_rgb(0x7a, 0x45, 0x2a);
    const WHITE: Color32 = Color32::from_rgb(0xee, 0xec, 0xe4);
    const BLACK: Color32 = Color32::from_rgb(0x20, 0x20, 0x22);
    const COLORS: [Color32; organ::DRAWBARS] = [
        BROWN, BROWN, WHITE, WHITE, BLACK, WHITE, BLACK, BLACK, WHITE,
    ];
    panel(ui, tr("Drawbars"), |ui| {
        ui.horizontal(|ui| {
            for (i, (footage, color)) in organ::FOOTAGES.iter().zip(COLORS).enumerate() {
                let index = organ::BAR1 + i;
                if let Some(v) = w::drawbar(ui, footage, color, s.get(index)) {
                    s.set(index, v);
                }
            }
        });
    });
}

/// ES2's vector envelope: the pad's start place, and the time and place of every point.
fn vector(ui: &mut Ui, s: &mut SynthUse) {
    panel(ui, tr("Vector Pad"), |ui| {
        let place = (
            (s.get(es2::PAD_X) + 1.0) / 2.0,
            (1.0 - s.get(es2::PAD_Y)) / 2.0,
        );
        let (_, next) = w::xy_pad(ui, 150.0, ["1", "2", "", "3"], place);
        if let Some((x, y)) = next {
            s.set(es2::PAD_X, x * 2.0 - 1.0);
            s.set(es2::PAD_Y, 1.0 - y * 2.0);
        }
        egui::Grid::new("es2-vector-points").show(ui, |ui| {
            for title in [tr("Point"), tr("Time"), "X", "Y"] {
                ui.small(title);
            }
            ui.end_row();
            for point in 0..es2::VECTOR_POINTS {
                ui.label(format!("{}", point + 1));
                for field in 0..es2::POINT_FIELDS {
                    let index = es2::VECTOR_FIRST + point * es2::POINT_FIELDS + field;
                    // The first point is where the envelope starts: it takes no time.
                    if point == 0 && field == 0 {
                        ui.label("–");
                    } else {
                        number(ui, s, index, 0.01);
                    }
                }
                ui.end_row();
            }
        });
    });
}

/// A setting as a small number that can be dragged or typed.
pub(crate) fn number(ui: &mut Ui, s: &mut SynthUse, index: usize, speed: f64) {
    let Some(spec) = prowave_instruments::params(s.kind).get(index) else {
        return;
    };
    let mut v = s.get(index);
    // A setting that moves by ones or more is a whole number.
    let decimals = if speed >= 0.1 && speed != 0.2 { 0 } else { 2 };
    let drag = egui::DragValue::new(&mut v)
        .range(spec.min..=spec.max)
        .speed(speed)
        .max_decimals(decimals);
    if ui.add(drag).changed() {
        s.set(index, v);
    }
}

/// A list without a caption, for the cells of a table.
fn list(ui: &mut Ui, s: &mut SynthUse, index: usize, width: f32) {
    let Some(ParamKind::Choice(names)) = prowave_instruments::params(s.kind)
        .get(index)
        .map(|p| p.kind)
    else {
        return;
    };
    let now = s.get(index) as usize;
    let mut picked = now;
    egui::ComboBox::from_id_salt(("synth-cell", index))
        .width(width)
        .selected_text(names.get(picked).map_or("", |n| tr(n)))
        .show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut picked, i, tr(n));
            }
        });
    if picked != now {
        s.set(index, picked as f32);
    }
}

/// ES2's router: ten slots, each sending a source to a destination by an amount.
fn router(ui: &mut Ui, s: &mut SynthUse) {
    panel(ui, tr("Router"), |ui| {
        egui::Grid::new("es2-router").show(ui, |ui| {
            for title in ["#", tr("Destination"), tr("Source"), tr("Amount")] {
                ui.small(title);
            }
            ui.end_row();
            for slot in 0..es2::ROUTER_SLOTS {
                let at = es2::ROUTER_FIRST + slot * es2::SLOT_FIELDS;
                ui.label(format!("{}", slot + 1));
                list(ui, s, at + 1, 120.0);
                list(ui, s, at, 100.0);
                number(ui, s, at + 2, 0.005);
                ui.end_row();
            }
        });
    });
}

/// Sculpture's material pad: the string moves between four materials.
fn material(ui: &mut Ui, s: &mut SynthUse) {
    panel(ui, tr("Material"), |ui| {
        let place = (s.get(sculpture::MATERIAL_X), s.get(sculpture::MATERIAL_Y));
        let corners = [tr("Nylon"), tr("Steel"), tr("Wood"), tr("Glass")];
        let (_, next) = w::xy_pad(ui, 170.0, corners, place);
        if let Some((x, y)) = next {
            s.set(sculpture::MATERIAL_X, x);
            s.set(sculpture::MATERIAL_Y, y);
        }
    });
}
