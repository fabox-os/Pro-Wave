//! Native two-oscillator subtractive synthesizer editor. Every setting is a real SynthPatch
//! field, including real two-sine-operator phase modulation. No wavetable/sample engine. Voice settings apply to new notes.
use crate::{
    i18n::tr,
    model::{Project, Track, TrackKind},
    patches,
};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
use prowave_engine::{Kit, VoiceKind};
use prowave_project::{SynthDoc, SynthWaveDoc};

const CHASSIS: Color32 = Color32::from_rgb(27, 27, 30);
const FACE: Color32 = Color32::from_rgb(42, 42, 45);
const INSET: Color32 = Color32::from_rgb(22, 22, 24);
const EDGE: Color32 = Color32::from_rgb(72, 70, 77);
const BLUE: Color32 = Color32::from_rgb(167, 146, 202);
const GREEN: Color32 = Color32::from_rgb(119, 192, 175);
const GOLD: Color32 = Color32::from_rgb(245, 184, 100);
const TXT: Color32 = Color32::from_rgb(239, 234, 244);
use crate::painted_panel::{alpha, mix};
const PRESETS: [&str; 4] = [
    "Classic Analog Pad",
    "Bright Saw Lead",
    "Fat Mono Bass",
    "Hollow Pulse Lead",
];

pub fn is_active(t: &Track) -> bool {
    if !matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer)
        || t.vst3_instrument.is_some()
        || t.drums.is_some()
        || t.sampler.is_some()
        || t.epiano.is_some()
        || t.soundfont.is_some()
        || t.organ.is_some()
    {
        return false;
    }
    let p = patches::synth_patch(t);
    p.voice == VoiceKind::Subtractive && p.kit == Kit::None
}

pub fn select(p: &mut Project, ti: usize) {
    let Some(t) = p
        .tracks
        .get_mut(ti)
        .filter(|t| matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer))
    else {
        return;
    };
    let active = is_active(t);
    let s = if active {
        patches::synth_doc(patches::synth_patch(t))
    } else {
        patches::synth_preset("Classic Analog Pad")
    };
    t.vst3_instrument = None;
    t.soundfont = None;
    t.sampler = None;
    t.epiano = None;
    t.drums = None;
    t.organ = None;
    t.auto.end_pass();
    t.auto.held = None;
    t.auto.instrument.clear();
    t.instrument = Some("Pro Wave Synth");
    if !active {
        t.category = Some("Synthesizer");
    }
    t.synth = Some(s);
    p.song_rev = p.song_rev.wrapping_add(1);
}

fn screw(g: &egui::Painter, p: egui::Pos2) {
    g.circle_filled(p + vec2(0., 1.), 4., Color32::BLACK);
    g.circle_filled(p, 3.8, Color32::from_rgb(88, 82, 102));
    g.circle_stroke(p, 3.8, Stroke::new(0.7, EDGE));
    g.line_segment(
        [p - vec2(2., 1.), p + vec2(2., 1.)],
        Stroke::new(1.1, INSET),
    );
}

fn local_style(ui: &mut Ui) {
    let v = &mut ui.style_mut().visuals;
    v.override_text_color = Some(TXT);
    v.selection.bg_fill = Color32::from_rgb(78, 57, 104);
    v.selection.stroke = Stroke::new(1., BLUE);
    v.widgets.inactive.bg_fill = Color32::from_rgb(39, 36, 55);
    v.widgets.hovered.bg_fill = Color32::from_rgb(65, 51, 86);
    v.widgets.active.bg_fill = Color32::from_rgb(94, 71, 121);
    v.widgets.inactive.bg_stroke = Stroke::new(1., EDGE);
    v.widgets.hovered.bg_stroke = Stroke::new(1., BLUE);
}

fn section(ui: &mut Ui, title: &str, accent: Color32, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(FACE)
        .stroke(Stroke::new(1., EDGE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
            let g = ui.painter();
            g.rect_filled(r, 4., INSET);
            g.rect_filled(
                Rect::from_min_size(r.min + vec2(3., 4.), vec2(3., 17.)),
                1.,
                accent,
            );
            g.text(
                pos2(r.left() + 14., r.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(14.),
                accent,
            );
            for x in [r.right() - 9., r.right() - 22.] {
                screw(g, pos2(x, r.center().y));
            }
            ui.add_space(4.);
            add(ui);
        });
    ui.add_space(6.);
}

fn header(ui: &mut Ui, s: &SynthDoc) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::hover());
    let g = ui.painter_at(r);
    g.rect_filled(r, 8., INSET);
    for i in 0..28 {
        let t = i as f32 / 27.;
        let y = r.top() + 4. + (r.height() - 8.) * t;
        let h = (r.height() - 8.) / 27.;
        g.rect_filled(
            Rect::from_min_size(pos2(r.left() + 4., y), vec2(r.width() - 8., h + 0.5)),
            0.,
            mix(Color32::from_rgb(42, 35, 61), INSET, t),
        );
    }
    let crest = |o: f32| {
        (0..=50)
            .map(|i| {
                let n = i as f32 / 50.;
                pos2(
                    r.left() + 18. + n * 48.,
                    r.center().y + (n * std::f32::consts::TAU * 1.6 + o).sin() * 11.,
                )
            })
            .collect::<Vec<_>>()
    };
    g.add(egui::Shape::line(
        crest(0.),
        Stroke::new(6., alpha(GOLD, 38)),
    ));
    g.add(egui::Shape::line(crest(0.), Stroke::new(2., GOLD)));
    g.add(egui::Shape::line(crest(1.4), Stroke::new(1.4, BLUE)));
    let font = FontId::proportional(25.);
    let title = crate::mixer::elide(
        &g,
        tr("Native Synth"),
        &font,
        (r.width() - if r.width() > 425. { 245. } else { 90. }).max(65.),
    );
    g.text(
        pos2(r.left() + 80., r.top() + 12.),
        Align2::LEFT_TOP,
        title,
        font,
        TXT,
    );
    g.text(
        pos2(r.left() + 81., r.top() + 43.),
        Align2::LEFT_TOP,
        if s.fm { "PW / 2 OP" } else { "PW / 2 VCO" },
        FontId::monospace(11.),
        GOLD,
    );
    if r.width() > 425. {
        let badge = Rect::from_min_size(pos2(r.right() - 151., r.top() + 18.), vec2(132., 30.));
        g.rect_filled(badge, 4., INSET);
        g.rect_stroke(
            badge,
            4.,
            Stroke::new(1., if s.fm { BLUE } else { GOLD }),
            StrokeKind::Inside,
        );
        let text = if s.fm {
            tr("Two-Operator FM")
        } else {
            tr("Subtractive")
        };
        let text = crate::mixer::elide(&g, text, &FontId::proportional(11.), badge.width() - 10.);
        g.text(
            badge.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.),
            if s.fm { BLUE } else { GOLD },
        );
    }
    g.rect_filled(
        Rect::from_min_size(
            pos2(r.left() + 8., r.bottom() - 2.),
            vec2(r.width() - 16., 2.),
        ),
        0.,
        GOLD,
    );
}

fn shape_value(w: SynthWaveDoc, p: f32, pulse: f32) -> f32 {
    let p = p.rem_euclid(1.);
    match w {
        SynthWaveDoc::Sine => (p * std::f32::consts::TAU).sin(),
        SynthWaveDoc::Saw => 2. * p - 1.,
        SynthWaveDoc::Square => {
            if p < pulse {
                1.
            } else {
                -1.
            }
        }
        SynthWaveDoc::Triangle => 1. - 4. * (p - 0.5).abs(),
    }
}
fn scope_background(g: &egui::Painter, r: Rect) {
    g.rect_filled(r, 5., INSET);
    g.rect_stroke(r, 5., Stroke::new(1., EDGE), StrokeKind::Inside);
    for i in 1..8 {
        let x = r.left() + r.width() * i as f32 / 8.;
        g.line_segment(
            [pos2(x, r.top() + 3.), pos2(x, r.bottom() - 3.)],
            Stroke::new(0.6, alpha(EDGE, 100)),
        );
    }
    for i in 1..4 {
        let y = r.top() + r.height() * i as f32 / 4.;
        g.line_segment(
            [pos2(r.left() + 3., y), pos2(r.right() - 3., y)],
            Stroke::new(0.6, alpha(EDGE, 120)),
        );
    }
}
fn trace(g: &egui::Painter, r: Rect, accent: Color32, samples: impl Fn(f32) -> f32) {
    let points: Vec<_> = (0..=160)
        .map(|i| {
            let n = i as f32 / 160.;
            pos2(
                r.left() + 6. + (r.width() - 12.) * n,
                r.center().y - samples(n).clamp(-1., 1.) * (r.height() * 0.38),
            )
        })
        .collect();
    g.add(egui::Shape::line(
        points.clone(),
        Stroke::new(6., alpha(accent, 24)),
    ));
    g.add(egui::Shape::line(
        points.clone(),
        Stroke::new(3.2, alpha(accent, 65)),
    ));
    g.add(egui::Shape::line(points, Stroke::new(1.5, accent)));
}
/// Reference oscillator signal at A4 and 48 kHz, before the filter/envelope/noise. It
/// illustrates the actual mode/tuning/depth, not a live meter or captured audio waveform.
fn signal_preview(ui: &mut Ui, s: &SynthDoc) {
    ui.label(
        RichText::new(tr("Oscillator Preview"))
            .color(GOLD)
            .strong()
            .size(11.),
    );
    let (r, resp) =
        ui.allocate_exact_size(vec2(ui.available_width().max(80.), 70.), Sense::hover());
    let g = ui.painter_at(r);
    scope_background(&g, r);
    let ratio = 2f32.powf((s.semi_b + s.detune_b / 100.) / 12.);
    let dt_a = 440. / 48_000.;
    let dt_b = dt_a * ratio;
    let index =
        (s.fm_index * s.level_b).clamp(0., ((0.45 - dt_a) / dt_b.max(1e-6) - 1.).clamp(0., 12.));
    trace(&g, r, GOLD, |n| {
        let p = n * 2.;
        if s.fm {
            (p * std::f32::consts::TAU + index * (p * ratio * std::f32::consts::TAU).sin()).sin()
                * s.level_a
                / s.level_a.max(1.)
        } else {
            (shape_value(s.wave_a, p, s.pulse_width) * s.level_a
                + shape_value(s.wave_b, p * ratio, s.pulse_width) * s.level_b)
                / (s.level_a + s.level_b).max(1.)
        }
    });
    let _ = resp.on_hover_text(tr("Reference A4 before filter, envelope and noise."));
    ui.label(
        RichText::new(if s.fm {
            format!("I = {index:.2} rad · B/A {ratio:.2}")
        } else {
            format!("A + B · B/A {ratio:.2}")
        })
        .color(GOLD)
        .monospace()
        .size(10.),
    );
}

fn wave_name(w: SynthWaveDoc) -> &'static str {
    match w {
        SynthWaveDoc::Sine => tr("Sine"),
        SynthWaveDoc::Saw => tr("Saw"),
        SynthWaveDoc::Square => tr("Square"),
        SynthWaveDoc::Triangle => tr("Triangle"),
    }
}

fn oscillator(ui: &mut Ui, index: usize, wave: &mut SynthWaveDoc, pulse: f32, fm: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(80.), 70.), Sense::hover());
    let g = ui.painter_at(r);
    scope_background(&g, r);
    let w = if fm { SynthWaveDoc::Sine } else { *wave };
    trace(&g, r, if index == 0 { BLUE } else { GREEN }, |n| {
        shape_value(w, n * 2., pulse)
    });
    if fm {
        ui.label(tr("Sine"));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, w) in [
            SynthWaveDoc::Sine,
            SynthWaveDoc::Saw,
            SynthWaveDoc::Square,
            SynthWaveDoc::Triangle,
        ]
        .into_iter()
        .enumerate()
        {
            let resp = ui.selectable_value(wave, w, wave_name(w));
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::unique(("synth_wave", index, i)), resp.rect));
            #[cfg(not(test))]
            let _ = (index, i, resp);
        }
    });
}

#[derive(Clone, Copy)]
enum Scale {
    Linear,
    Log,
    Curve,
}
fn normalize(v: f32, min: f32, max: f32, scale: Scale) -> f32 {
    let f = ((v - min) / (max - min)).clamp(0., 1.);
    match scale {
        Scale::Linear => f,
        Scale::Log => (v.clamp(min, max) / min).ln() / (max / min).ln(),
        Scale::Curve => f.cbrt(),
    }
}
fn denormalize(t: f32, min: f32, max: f32, scale: Scale) -> f32 {
    let t = t.clamp(0., 1.);
    match scale {
        Scale::Linear => min + (max - min) * t,
        Scale::Log => min * (max / min).powf(t),
        Scale::Curve => min + (max - min) * t * t * t,
    }
}

#[allow(clippy::too_many_arguments)]
fn knob(
    ui: &mut Ui,
    key: &str,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    scale: Scale,
    unit: &str,
    accent: Color32,
) {
    let (r, response) = ui.allocate_exact_size(vec2(102., 116.), Sense::click_and_drag());
    let g = ui.painter_at(r);
    let c = pos2(r.center().x, r.top() + 48.);
    g.rect_filled(r.shrink(2.), 6., INSET);
    g.rect_stroke(r.shrink(2.), 6., Stroke::new(0.8, EDGE), StrokeKind::Inside);
    let n = normalize(*value, min, max, scale);
    let point = |x: f32, radius: f32| {
        let a = (-225. + 270. * x).to_radians();
        c + vec2(a.cos(), a.sin()) * radius
    };
    let glow: Vec<_> = (0..=40).map(|k| point(n * k as f32 / 40., 29.)).collect();
    if n > 0.001 {
        g.add(egui::Shape::line(
            glow.clone(),
            Stroke::new(7., alpha(accent, 20)),
        ));
        g.add(egui::Shape::line(glow, Stroke::new(2.6, accent)));
    }
    for k in 0..=20 {
        let x = k as f32 / 20.;
        g.line_segment(
            [point(x, 31.), point(x, if k % 5 == 0 { 36. } else { 33. })],
            Stroke::new(1.0, if x <= n { accent } else { EDGE }),
        );
    }
    g.circle_filled(c + vec2(0., 3.), 27., Color32::BLACK);
    g.circle_filled(c, 25., Color32::from_rgb(31, 28, 44));
    g.circle_stroke(c, 25., Stroke::new(1.4, EDGE));
    for i in 0..42 {
        let a = i as f32 * std::f32::consts::TAU / 42.;
        let d = vec2(a.cos(), a.sin());
        g.line_segment(
            [c + d * 20., c + d * 24.],
            Stroke::new(1.2, if i % 2 == 0 { INSET } else { EDGE }),
        );
    }
    for i in 0..14 {
        let t = i as f32 / 13.;
        g.circle_filled(
            c + vec2(-1.5, -2.) * t,
            20. - t * 18.,
            mix(
                Color32::from_rgb(46, 45, 57),
                Color32::from_rgb(95, 87, 116),
                t,
            ),
        );
    }
    let tip = point(n, 17.);
    g.line_segment(
        [c + (tip - c) * 0.45, tip],
        Stroke::new(5., alpha(accent, 40)),
    );
    g.line_segment([c + (tip - c) * 0.45, tip], Stroke::new(2.7, TXT));
    let label = crate::mixer::elide(&g, label, &FontId::proportional(11.), r.width() - 6.);
    g.text(
        pos2(r.center().x, r.top() + 3.),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(11.),
        TXT,
    );
    let readout = if unit == "%" {
        format!("{:.0}%", *value * 100.)
    } else if unit == "Hz" {
        format!("{:.0} Hz", *value)
    } else if unit == "s" && *value < 1. {
        format!("{:.0} ms", *value * 1000.)
    } else {
        format!("{:.2} {unit}", *value)
    };
    let display = Rect::from_center_size(pos2(c.x, r.bottom() - 14.), vec2(r.width() - 12., 20.));
    g.rect_filled(display, 3., Color32::BLACK);
    g.rect_stroke(display, 3., Stroke::new(1., EDGE), StrokeKind::Inside);
    g.line_segment(
        [
            display.left_top() + vec2(4., 2.),
            display.right_top() + vec2(-4., 2.),
        ],
        Stroke::new(0.7, alpha(accent, 75)),
    );
    g.text(
        display.center(),
        Align2::CENTER_CENTER,
        readout,
        FontId::monospace(10.),
        accent,
    );
    if response.dragged() {
        let delta = ui.input(|i| i.pointer.delta().y);
        let fine = ui.input(|i| i.modifiers.shift);
        *value = denormalize(
            n - delta * if fine { 0.001 } else { 0.005 },
            min,
            max,
            scale,
        );
    }
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(("synth_knob", key)), r));
    #[cfg(not(test))]
    let _ = key;
}

fn envelope(ui: &mut Ui, s: &SynthDoc) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(100.), 88.), Sense::hover());
    let g = ui.painter_at(r);
    scope_background(&g, r);
    let total = (s.attack + s.decay + s.release + 0.25).max(0.01);
    let x = |t: f32| r.left() + 8. + (r.width() - 16.) * t / total;
    let y = |v: f32| r.bottom() - 8. - (r.height() - 16.) * v;
    let pts = vec![
        pos2(x(0.), y(0.)),
        pos2(x(s.attack), y(1.)),
        pos2(x(s.attack + s.decay), y(s.sustain)),
        pos2(x(s.attack + s.decay + 0.25), y(s.sustain)),
        pos2(x(total), y(0.)),
    ];
    for p in &pts {
        g.circle_filled(*p, 3., GREEN);
    }
    for pair in pts.windows(2) {
        g.add(egui::Shape::convex_polygon(
            vec![
                pair[0],
                pair[1],
                pos2(pair[1].x, y(0.)),
                pos2(pair[0].x, y(0.)),
            ],
            alpha(GREEN, 21),
            Stroke::NONE,
        ));
    }
    g.add(egui::Shape::line(
        pts.clone(),
        Stroke::new(5., alpha(GREEN, 30)),
    ));
    g.add(egui::Shape::line(pts, Stroke::new(1.8, GREEN)));
}

fn panel(ui: &mut Ui, s: &mut SynthDoc, reset: SynthDoc) {
    ui.scope(|ui| {
        local_style(ui);
        Frame::new()
            .fill(CHASSIS)
            .stroke(Stroke::new(1.2, EDGE))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| body(ui, s, reset));
    });
}
fn body(ui: &mut Ui, s: &mut SynthDoc, reset: SynthDoc) {
    header(ui, s);
    ui.small(tr(
        "Two oscillators, noise, filter and envelope. Changes apply to the next note.",
    ));
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Synthesis Mode"));
        ui.selectable_value(&mut s.fm, false, tr("Subtractive"));
        let fm = ui.selectable_value(&mut s.fm, true, tr("Two-Operator FM"));
        ui.separator();
        let reset_button = ui.button(tr("Reset"));
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("native_synth_reset"), reset_button.rect));
        if reset_button.clicked() {
            *s = reset;
        }
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("native_fm_mode"), fm.rect));
        #[cfg(not(test))]
        let _ = fm;
    });
    if s.fm {
        ui.small(tr(
            "Two sine operators: B modulates carrier A. Index and B level set modulation depth.",
        ));
    }
    ui.horizontal_wrapped(|ui| {
        for name in PRESETS {
            if ui.button(name).clicked() {
                *s = patches::synth_preset(name);
            }
        }
    });
    section(ui, tr("Oscillators"), BLUE, |ui| {
        if ui.available_width() >= 600. {
            ui.columns(3, |columns| {
                columns[0].label(
                    RichText::new(if s.fm { "A · SIN" } else { "A · VCO" })
                        .color(BLUE)
                        .strong(),
                );
                oscillator(&mut columns[0], 0, &mut s.wave_a, s.pulse_width, s.fm);
                columns[1].label(
                    RichText::new(if s.fm { "B · SIN" } else { "B · VCO" })
                        .color(GREEN)
                        .strong(),
                );
                oscillator(&mut columns[1], 1, &mut s.wave_b, s.pulse_width, s.fm);
                signal_preview(&mut columns[2], s);
            });
        } else {
            ui.columns(2, |columns| {
                columns[0].label(RichText::new("A").color(BLUE).strong());
                oscillator(&mut columns[0], 0, &mut s.wave_a, s.pulse_width, s.fm);
                columns[1].label(RichText::new("B").color(GREEN).strong());
                oscillator(&mut columns[1], 1, &mut s.wave_b, s.pulse_width, s.fm);
            });
            signal_preview(ui, s);
        }
        ui.horizontal_wrapped(|ui| {
            knob(
                ui,
                "a",
                if s.fm {
                    tr("Carrier Level")
                } else {
                    tr("Oscillator A Level")
                },
                &mut s.level_a,
                0.,
                4.,
                Scale::Linear,
                "%",
                BLUE,
            );
            knob(
                ui,
                "b",
                if s.fm {
                    tr("Modulator Level")
                } else {
                    tr("Oscillator B Level")
                },
                &mut s.level_b,
                0.,
                4.,
                Scale::Linear,
                "%",
                BLUE,
            );
            knob(
                ui,
                "semi",
                tr("Semitones"),
                &mut s.semi_b,
                -48.,
                48.,
                Scale::Linear,
                "st",
                BLUE,
            );
            knob(
                ui,
                "cents",
                tr("Detune"),
                &mut s.detune_b,
                -100.,
                100.,
                Scale::Linear,
                "ct",
                BLUE,
            );
            if s.fm {
                knob(
                    ui,
                    "fm_index",
                    tr("Modulation Index"),
                    &mut s.fm_index,
                    0.,
                    8.,
                    Scale::Linear,
                    "rad",
                    BLUE,
                );
            } else {
                knob(
                    ui,
                    "pulse",
                    tr("Pulse Width"),
                    &mut s.pulse_width,
                    0.05,
                    0.95,
                    Scale::Linear,
                    "%",
                    BLUE,
                );
            }
            knob(
                ui,
                "noise",
                tr("Noise"),
                &mut s.noise,
                0.,
                1.,
                Scale::Linear,
                "%",
                BLUE,
            );
        });
    });
    section(ui, tr("Filter"), GOLD, |ui| {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut s.highpass, false, tr("Low Pass"));
            ui.selectable_value(&mut s.highpass, true, tr("High Pass"));
        });
        ui.horizontal_wrapped(|ui| {
            knob(
                ui,
                "cutoff",
                tr("Cutoff"),
                &mut s.cutoff,
                20.,
                20_000.,
                Scale::Log,
                "Hz",
                GOLD,
            );
            knob(
                ui,
                "res",
                tr("Resonance"),
                &mut s.resonance,
                0.,
                1.,
                Scale::Linear,
                "%",
                GOLD,
            );
            knob(
                ui,
                "env",
                tr("Filter Envelope"),
                &mut s.filter_env,
                0.,
                1.5,
                Scale::Linear,
                "%",
                GOLD,
            );
            knob(
                ui,
                "gain",
                tr("Gain"),
                &mut s.gain,
                0.,
                4.,
                Scale::Linear,
                "%",
                GOLD,
            );
        });
    });
    section(ui, tr("Amplitude Envelope"), GREEN, |ui| {
        envelope(ui, s);
        ui.horizontal_wrapped(|ui| {
            knob(
                ui,
                "attack",
                tr("Attack"),
                &mut s.attack,
                0.001,
                60.,
                Scale::Log,
                "s",
                GREEN,
            );
            knob(
                ui,
                "decay",
                tr("Decay"),
                &mut s.decay,
                0.,
                60.,
                Scale::Curve,
                "s",
                GREEN,
            );
            knob(
                ui,
                "sustain",
                tr("Sustain"),
                &mut s.sustain,
                0.,
                1.,
                Scale::Linear,
                "%",
                GREEN,
            );
            knob(
                ui,
                "release",
                tr("Release"),
                &mut s.release,
                0.002,
                60.,
                Scale::Log,
                "s",
                GREEN,
            );
        });
    });
    section(ui, tr("Modulation"), BLUE, |ui| {
        ui.horizontal_wrapped(|ui| {
            knob(
                ui,
                "vrate",
                tr("Vibrato Rate"),
                &mut s.vibrato_hz,
                0.,
                20.,
                Scale::Linear,
                "Hz",
                BLUE,
            );
            knob(
                ui,
                "vdepth",
                tr("Vibrato Depth"),
                &mut s.vibrato_cents,
                0.,
                100.,
                Scale::Linear,
                "ct",
                BLUE,
            );
            knob(
                ui,
                "pdrop",
                tr("Pitch Envelope"),
                &mut s.pitch_drop,
                -48.,
                48.,
                Scale::Linear,
                "st",
                BLUE,
            );
            knob(
                ui,
                "pdecay",
                tr("Pitch Decay"),
                &mut s.pitch_decay,
                0.001,
                60.,
                Scale::Log,
                "s",
                BLUE,
            );
        });
    });
}

pub fn show(ctx: &egui::Context, p: &mut Project, window: &mut Option<usize>) {
    let Some(ti) = *window else {
        return;
    };
    let Some(t) = p.tracks.get(ti).filter(|t| is_active(t)) else {
        *window = None;
        return;
    };
    let before = t
        .synth
        .unwrap_or_else(|| patches::synth_doc(patches::synth_patch(t)));
    let mut original = t.clone();
    original.synth = None;
    let reset = patches::synth_doc(patches::synth_patch(&original));
    let mut edited = before;
    let mut open = true;
    let title = format!("{} · {}", tr("Native Synth"), t.name);
    egui::Window::new(title.clone())
        .title_bar(false)
        .collapsible(false)
        .frame(crate::studio_panel::frame(GOLD))
        .id(egui::Id::unique("native_synth_window"))
        .open(&mut open)
        .default_width(620.)
        .default_height(560.)
        .min_width(330.)
        .resizable(true)
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, GOLD);
            crate::studio_panel::window_chrome(ui, &title, GOLD);
            egui::ScrollArea::vertical().show(ui, |ui| panel(ui, &mut edited, reset));
        });
    let edited = edited.sanitized();
    if edited != before {
        p.tracks[ti].synth = Some(edited);
    }
    if !open {
        *window = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_panel_renders_at_narrow_and_wide_sizes_without_changing_parameters() {
        for width in [360., 820.] {
            for fm in [false, true] {
                let ctx = egui::Context::default();
                let mut value = SynthDoc {
                    fm,
                    ..SynthDoc::default()
                };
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
                    "hardware panel really paints: {}",
                    output.shapes.len()
                );
                let r = ctx
                    .data(|d| d.get_temp::<Rect>(egui::Id::unique(("synth_knob", "a"))))
                    .unwrap();
                assert!(
                    r.left() >= 0. && r.right() <= width + 3.,
                    "knob fits {width}: {r:?}"
                );
            }
        }
    }

    #[test]
    fn actual_wave_and_knob_gestures_persist_and_undo() {
        let mut p = Project::empty();
        select(&mut p, 0);
        let before = p.tracks[0].synth.unwrap();
        let mut history = crate::undo::History::new(&p);
        let mut h = crate::ui_test::Harness::new(1000., 850.);
        let mut window = Some(0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut window));
        let button = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("synth_wave", 0usize, 2usize))))
            .expect("wave control");
        h.click(button.center(), |ui| show(ui.ctx(), &mut p, &mut window));
        assert_eq!(p.tracks[0].synth.unwrap().wave_a, SynthWaveDoc::Square);
        let rect = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("synth_knob", "a"))))
            .expect("actual level knob");
        let c = rect.center();
        h.drag(
            &[c, c - vec2(0., 22.), c - vec2(0., 40.)],
            egui::PointerButton::Primary,
            |ui| show(ui.ctx(), &mut p, &mut window),
        );
        let after = p.tracks[0].synth.unwrap();
        assert!(after.level_a > before.level_a);
        let (doc, _) = crate::project_io::to_doc(&p);
        let (restored, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(restored.tracks[0].synth, Some(after));
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[0].synth, Some(before));
    }

    #[test]
    fn actual_fm_switch_and_index_gesture_persist_and_undo() {
        let mut p = Project::empty();
        select(&mut p, 0);
        let before = p.tracks[0].synth.unwrap();
        assert!(!before.fm);
        let mut history = crate::undo::History::new(&p);
        let mut window = Some(0);
        let mut h = crate::ui_test::Harness::new(1000., 850.);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut window));
        let button = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique("native_fm_mode")))
            .expect("FM mode");
        h.click(button.center(), |ui| show(ui.ctx(), &mut p, &mut window));
        assert!(p.tracks[0].synth.unwrap().fm);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut window));
        let knob = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("synth_knob", "fm_index"))))
            .expect("FM modulation index");
        let c = knob.center();
        h.drag(
            &[c, c - vec2(0., 18.), c - vec2(0., 34.)],
            egui::PointerButton::Primary,
            |ui| show(ui.ctx(), &mut p, &mut window),
        );
        let after = p.tracks[0].synth.unwrap();
        assert!(after.fm_index > before.fm_index);
        let patch = patches::synth_patch(&p.tracks[0]);
        assert!(patch.fm);
        assert_eq!(patch.fm_index, after.fm_index);
        let (doc, _) = crate::project_io::to_doc(&p);
        let (reopened, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(reopened.tracks[0].synth, Some(after));
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[0].synth, Some(before));
        let mut old = serde_json::to_value(SynthDoc::default()).unwrap();
        old.as_object_mut().unwrap().remove("fm");
        old.as_object_mut().unwrap().remove("fm_index");
        let loaded: SynthDoc = serde_json::from_value(old).unwrap();
        assert!(!loaded.fm);
        assert!(!patches::synth_from_doc(loaded).fm);
    }

    #[test]
    fn custom_waveforms_produce_the_expected_real_audio_harmonics() {
        use prowave_engine::{Command, EngineCore, Shared, Song, TrackMix};
        let audio = |wave| {
            let (mut tx, rx) = rtrb::RingBuffer::<Command>::new(16);
            let (trash_tx, _trash_rx) = rtrb::RingBuffer::new(16);
            let mut e = EngineCore::new(48_000, rx, trash_tx, std::sync::Arc::new(Shared::new()));
            let patch = patches::synth_from_doc(SynthDoc {
                wave_a: wave,
                level_b: 0.,
                ..SynthDoc::default()
            });
            assert!(tx
                .push(Command::SetSong(Box::new(Song::new(
                    vec![],
                    vec![TrackMix::default()]
                ))))
                .is_ok());
            assert!(tx.push(Command::SetTrackPatch { track: 0, patch }).is_ok());
            assert!(tx
                .push(Command::NoteOn {
                    track: 0,
                    pitch: 69,
                    vel: 110
                })
                .is_ok());
            let mut out = vec![0.; 24_000];
            e.process(&mut out);
            out[4800..].iter().step_by(2).copied().collect::<Vec<_>>()
        };
        let energy = |samples: &[f32], hz: f32| {
            let (a, b) = samples.iter().enumerate().fold((0., 0.), |(a, b), (i, v)| {
                let p = std::f32::consts::TAU * hz * i as f32 / 48_000.;
                (a + v * p.cos(), b + v * p.sin())
            });
            (a * a + b * b).sqrt() / samples.len() as f32
        };
        let sine = audio(SynthWaveDoc::Sine);
        let square = audio(SynthWaveDoc::Square);
        assert!(sine.iter().chain(&square).all(|s| s.is_finite()));
        assert!(energy(&sine, 440.) > 0.005);
        assert!(energy(&square, 1320.) > energy(&sine, 1320.) * 10.);
    }
}
