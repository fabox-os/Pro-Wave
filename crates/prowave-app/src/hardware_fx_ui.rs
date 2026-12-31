//! Hand-painted instrument panels for Pro Wave's remaining built-in FX.
//!
//! The actual DSP and automation remain in the engine and fx_ui::finish. Each instrument has a
//! separate face design: its own chassis, control grouping and illustration. The views show
//! settings or the actual calculated response, never an invented live signal.
use crate::fx_ui::{param_text, Edit};
use crate::model::{AutoTarget, Insert, Track};
use crate::painted_panel::{self as panel, alpha, mix, Bars, Canvas};
use egui::{vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_engine::{FxKind, MAX_FX_PARAMS};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
const INK: Color32 = rgb(228, 237, 239);
const DARK: Color32 = rgb(8, 15, 20);
const DIM: Color32 = rgb(146, 167, 174);
const W: f32 = 1840.0;
type P = [f32; MAX_FX_PARAMS];

#[derive(Clone, Copy)]
struct Group {
    name: &'static str,
    rect: [f32; 4],
    params: &'static [usize],
    color: Color32,
}
const fn group(
    name: &'static str,
    rect: [f32; 4],
    params: &'static [usize],
    color: Color32,
) -> Group {
    Group {
        name,
        rect,
        params,
        color,
    }
}
struct Spec {
    family: &'static str,
    chassis: Color32,
    accent: Color32,
    height: f32,
    width: f32,
    display: [f32; 4],
    groups: Vec<Group>,
    tagline: &'static str,
}
const GOLD: Color32 = rgb(249, 183, 94);
const CYAN: Color32 = rgb(72, 215, 240);
const MINT: Color32 = rgb(126, 232, 181);
const LIME: Color32 = rgb(194, 229, 103);
const PINK: Color32 = rgb(238, 117, 185);
const VIOLET: Color32 = rgb(181, 152, 255);
const ORANGE: Color32 = rgb(255, 132, 81);
const BLUE: Color32 = rgb(113, 169, 255);

fn spec(kind: FxKind) -> Option<Spec> {
    use FxKind::*;
    let (family, chassis, accent, tagline): (_, _, _, _) = match kind {
        MultiEq => ("EQ", rgb(16, 30, 44), CYAN, "SIX-BAND PARAMETRIC EQUALIZER"),
        PultEq => ("EQ", rgb(43, 34, 27), GOLD, "PASSIVE TUBE EQUALIZER"),
        KestrelEq => ("EQ", rgb(29, 43, 35), MINT, "CONSOLE CHANNEL EQUALIZER"),
        Limiter => (
            "Dynamics",
            rgb(36, 28, 26),
            ORANGE,
            "PEAK CEILING / LEVEL CONTROL",
        ),
        FetComp => ("Dynamics", rgb(40, 34, 24), GOLD, "FET PEAK COMPRESSOR"),
        VortexPulse => ("Dynamics", rgb(61, 32, 62), PINK, "VCA COMPRESSION PEDAL"),
        Chorus => (
            "Modulation",
            rgb(15, 38, 53),
            CYAN,
            "STEREO CHORUS / DUAL LFO",
        ),
        Phaser => (
            "Modulation",
            rgb(37, 27, 57),
            VIOLET,
            "PHASE SWEEP / FEEDBACK",
        ),
        Filter => ("Filter", rgb(23, 40, 32), MINT, "RESONANT FREQUENCY SHAPER"),
        AutoPan => (
            "Modulation",
            rgb(13, 42, 41),
            MINT,
            "STEREO FIELD MODULATOR",
        ),
        FreqShift => (
            "Pitch",
            rgb(42, 25, 48),
            PINK,
            "SIGNED FREQUENCY TRANSLATION",
        ),
        Transient => (
            "Dynamics",
            rgb(43, 35, 27),
            ORANGE,
            "ATTACK / SUSTAIN SHAPER",
        ),
        Plumbline => (
            "Pitch",
            rgb(27, 42, 28),
            LIME,
            "TONAL CORRECTION / VOICE CONTROL",
        ),
        Gain => (
            "Utility",
            rgb(29, 40, 47),
            CYAN,
            "STEREO SIGNAL ROUTING / GAIN",
        ),
        Tremolo => (
            "Modulation",
            rgb(40, 31, 53),
            VIOLET,
            "AMPLITUDE MODULATION / DUAL LFO",
        ),
        SampleDelay => (
            "Delay",
            rgb(19, 38, 53),
            BLUE,
            "SAMPLE-ACCURATE STEREO ALIGNMENT",
        ),
        StereoSpread => ("Imaging", rgb(19, 43, 35), MINT, "MID / SIDE FIELD CONTROL"),
        Expander => (
            "Dynamics",
            rgb(47, 32, 25),
            ORANGE,
            "LINKED DOWNWARD EXPANSION",
        ),
        DeEsser => (
            "Dynamics",
            rgb(44, 29, 43),
            PINK,
            "FREQUENCY SELECTIVE SIBILANCE CONTROL",
        ),
        _ => return None,
    };
    let (height, width, display, groups) = match kind {
        MultiEq => (
            1350.0,
            W,
            [75.0, 215.0, 1765.0, 566.0],
            vec![
                group("LOW SHELF", [75., 595., 604., 935.], &[0, 1], GOLD),
                group("BELL 2", [655., 595., 1185., 935.], &[2, 3, 4], MINT),
                group("BELL 3", [1236., 595., 1765., 935.], &[5, 6, 7], CYAN),
                group("BELL 4", [75., 954., 604., 1270.], &[8, 9, 10], BLUE),
                group("BELL 5", [655., 954., 1185., 1270.], &[11, 12, 13], VIOLET),
                group("HIGH SHELF", [1236., 954., 1765., 1270.], &[14, 15], PINK),
            ],
        ),
        PultEq => (
            1130.,
            W,
            [75., 215., 1765., 495.],
            vec![
                group(
                    "TUBE STAGE",
                    [75., 523., 470., 1045.],
                    &[0, 1, 10, 11],
                    GOLD,
                ),
                group(
                    "LOW FREQUENCIES",
                    [490., 523., 1048., 1045.],
                    &[2, 3, 4],
                    ORANGE,
                ),
                group(
                    "HIGH FREQUENCIES",
                    [1068., 523., 1765., 1045.],
                    &[5, 6, 7, 8, 9],
                    GOLD,
                ),
            ],
        ),
        KestrelEq => (
            1060.,
            W,
            [75., 215., 1765., 500.],
            vec![
                group("TRANSFORMER", [75., 529., 556., 978.], &[0, 1, 2, 3], GOLD),
                group("HPF / LOW", [578., 529., 1030., 978.], &[4, 5, 6], MINT),
                group("MID / HIGH", [1052., 529., 1514., 978.], &[7, 8, 9], CYAN),
                group("OUTPUT", [1536., 529., 1765., 978.], &[10], GOLD),
            ],
        ),
        Limiter => (
            1000.,
            W,
            [75., 215., 1765., 574.],
            vec![
                group("INPUT", [75., 608., 610., 918.], &[0], GOLD),
                group("PEAK CEILING", [650., 608., 1190., 918.], &[1], ORANGE),
                group("TIMING", [1230., 608., 1765., 918.], &[2], CYAN),
            ],
        ),
        FetComp => (
            1100.,
            W,
            [75., 215., 1765., 588.],
            vec![
                group("AMPLIFIER", [75., 622., 548., 1015.], &[0, 1], GOLD),
                group(
                    "ATTACK / RELEASE",
                    [574., 622., 1068., 1015.],
                    &[2, 3],
                    ORANGE,
                ),
                group("RATIO / LINK", [1094., 622., 1516., 1015.], &[4, 6], GOLD),
                group("BLEND", [1542., 622., 1765., 1015.], &[5], CYAN),
            ],
        ),
        VortexPulse => (
            1250.,
            1480.,
            [75., 215., 1405., 610.],
            vec![
                group("LEVEL / COLOR", [75., 640., 724., 900.], &[0, 1], PINK),
                group(
                    "ATTACK / SUSTAIN",
                    [754., 640., 1405., 900.],
                    &[2, 3],
                    VIOLET,
                ),
                group("VCA CIRCUIT", [470., 930., 1010., 1165.], &[4], GOLD),
            ],
        ),
        Chorus => (
            1010.,
            W,
            [75., 215., 1765., 590.],
            vec![
                group("CLOCK", [75., 622., 610., 930.], &[0], CYAN),
                group("STEREO DEPTH", [650., 622., 1190., 930.], &[1], BLUE),
                group("WET / DRY", [1230., 622., 1765., 930.], &[2], MINT),
            ],
        ),
        Phaser => (
            1000.,
            W,
            [75., 215., 1765., 565.],
            vec![
                group("SWEEP", [75., 596., 898., 918.], &[0, 1], VIOLET),
                group("REGENERATION", [940., 596., 1765., 918.], &[2, 3], PINK),
            ],
        ),
        Filter => (
            1000.,
            W,
            [75., 215., 1280., 918.],
            vec![
                group("CUTOFF", [1310., 215., 1765., 433.], &[0], MINT),
                group("RESONANCE", [1310., 458., 1765., 676.], &[1], GOLD),
                group("MODE", [1310., 701., 1765., 918.], &[2], CYAN),
            ],
        ),
        AutoPan => (
            1000.,
            W,
            [75., 215., 1765., 570.],
            vec![
                group("MODULATOR", [75., 600., 1075., 918.], &[0, 1, 2], MINT),
                group("STEREO CENTER", [1110., 600., 1430., 918.], &[3], CYAN),
                group("BLEND", [1460., 600., 1765., 918.], &[4], GOLD),
            ],
        ),
        FreqShift => (
            980.,
            W,
            [75., 215., 1765., 574.],
            vec![
                group("TRANSLATION", [75., 602., 650., 898.], &[0], PINK),
                group("FEEDBACK", [680., 602., 1060., 898.], &[1], VIOLET),
                group("MIX / TRIM", [1090., 602., 1765., 898.], &[2, 3], GOLD),
            ],
        ),
        Transient => (
            1000.,
            W,
            [75., 215., 1765., 565.],
            vec![
                group("TRANSIENT", [75., 596., 490., 918.], &[0], ORANGE),
                group("BODY", [515., 596., 930., 918.], &[1], GOLD),
                group("FOLLOWER", [955., 596., 1285., 918.], &[2], CYAN),
                group("OUTPUT", [1310., 596., 1765., 918.], &[3, 4], MINT),
            ],
        ),
        Plumbline => (
            1450.,
            W,
            [75., 215., 1765., 510.],
            vec![
                group("TONAL TARGET", [75., 540., 898., 925.], &[0, 1, 2], LIME),
                group(
                    "CORRECTION / HUMANIZE",
                    [940., 540., 1765., 925.],
                    &[3, 4, 5, 13],
                    MINT,
                ),
                group("VIBRATO", [75., 954., 620., 1370.], &[6, 7, 8], CYAN),
                group(
                    "VOICE / FORMANT",
                    [645., 954., 1310., 1370.],
                    &[9, 10, 11, 12],
                    VIOLET,
                ),
                group("OUTPUT", [1335., 954., 1765., 1370.], &[14, 15], GOLD),
            ],
        ),
        Gain => (
            1000.,
            W,
            [75., 215., 1765., 565.],
            vec![
                group("LEVEL / BALANCE", [75., 595., 850., 918.], &[0, 1], CYAN),
                group(
                    "SIGNAL ROUTING",
                    [880., 595., 1765., 918.],
                    &[2, 3, 4, 5],
                    MINT,
                ),
            ],
        ),
        Tremolo => (
            1020.,
            W,
            [75., 215., 1765., 590.],
            vec![
                group("LFO", [75., 620., 950., 938.], &[0, 1, 2], VIOLET),
                group("FIELD / BLEND", [980., 620., 1765., 938.], &[3, 4], PINK),
            ],
        ),
        SampleDelay => (
            1010.,
            W,
            [75., 215., 1765., 610.],
            vec![
                group("LEFT CHANNEL", [75., 640., 898., 928.], &[0], BLUE),
                group("RIGHT CHANNEL", [942., 640., 1765., 928.], &[1], MINT),
            ],
        ),
        StereoSpread => (
            1000.,
            W,
            [75., 215., 1765., 565.],
            vec![
                group("STEREO WIDTH", [75., 595., 605., 918.], &[0], MINT),
                group("BASS MANAGEMENT", [635., 595., 1285., 918.], &[1, 2], GOLD),
                group("OUTPUT", [1315., 595., 1765., 918.], &[3], CYAN),
            ],
        ),
        Expander => (
            1000.,
            W,
            [75., 215., 1765., 565.],
            vec![
                group("TRANSFER", [75., 595., 895., 918.], &[0, 1, 2], ORANGE),
                group("TIMING", [925., 595., 1445., 918.], &[3, 4], GOLD),
                group("OUTPUT", [1475., 595., 1765., 918.], &[5], CYAN),
            ],
        ),
        DeEsser => (
            1100.,
            W,
            [75., 215., 1765., 590.],
            vec![
                group("SIDE CHAIN", [75., 620., 630., 1018.], &[0, 1, 7], PINK),
                group("DYNAMICS", [660., 620., 1195., 1018.], &[2, 3, 4], VIOLET),
                group("TIMING", [1225., 620., 1765., 1018.], &[5, 6], GOLD),
            ],
        ),
        _ => return None,
    };
    Some(Spec {
        family,
        chassis,
        accent,
        tagline,
        height,
        width,
        display,
        groups,
    })
}

/// A dedicated faceplate selected only for an effect with its own design.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    owner: &str,
    reduction: f32,
) -> Option<(Insert, Vec<Edit>, bool)> {
    let look = spec(insert.kind)?;
    let mut edited = *insert;
    let mut open = true;
    let mut edits = Vec::new();
    panel::window(
        ctx,
        insert.kind.name(),
        insert.kind.name().into(),
        vec2(look.width, look.height),
        |ui, cv| {
            chassis(cv, &look, insert.kind);
            let bars = Bars {
                title_x: 82.,
                title_size: 48.,
                close_x: look.width - 60.,
                family: look.family,
                family_x: 80.,
                family_y: 144.,
                accent: look.accent,
                reset_right: look.width - 90.,
                reset_width: 165.,
                bypass_width: 175.,
                gap: 18.,
                button_top: 112.,
                button_bottom: 172.,
                reset_fill: [
                    mix(look.chassis, look.accent, 0.12),
                    mix(look.chassis, look.accent, 0.25),
                ],
                reset_ring: look.accent,
                bypass_fill: [DARK, look.chassis],
                bypass_ring: mix(look.chassis, DIM, 0.5),
            };
            open = !panel::bars(ui, cv, &mut edited, owner, &bars);
            let mut shown = edited.params;
            for (i, dst) in shown
                .iter_mut()
                .enumerate()
                .take(insert.kind.params().len())
            {
                *dst = panel::shown(&edited, track, slot, i, beat);
            }
            let shown = edited.kind.clamp_params(shown);
            display(
                ui,
                cv,
                &look,
                &mut edited,
                &shown,
                track,
                slot,
                reduction,
                &mut edits,
            );
            for group in &look.groups {
                controls(
                    ui,
                    cv,
                    &look,
                    group,
                    edited.kind,
                    &shown,
                    track,
                    slot,
                    &mut edits,
                );
            }
            cv.text(
                (85., look.height - 39.),
                Align2::LEFT_CENTER,
                23.,
                DIM,
                "Drag to adjust · Shift for fine · Double-click to reset",
                false,
            );
            cv.text(
                (look.width - 85., look.height - 39.),
                Align2::RIGHT_CENTER,
                23.,
                look.accent,
                "PRO WAVE",
                true,
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique("hardware_test_canvas"),
                    (edited.kind, cv.at, cv.k),
                )
            });
        },
    );
    Some((edited, edits, open))
}

fn rect(cv: &Canvas, r: [f32; 4]) -> Rect {
    cv.r(r[0], r[1], r[2], r[3])
}
fn chassis(cv: &Canvas, s: &Spec, kind: FxKind) {
    let w = s.width;
    let h = s.height;
    let outside = cv.r(18., 18., w - 18., h - 18.);
    cv.fill(outside, 35., DARK);
    cv.halo(outside, 35., s.accent, 32);
    cv.outline(outside, 35., 4., mix(s.chassis, DIM, 0.5));
    let inside = cv.r(35., 34., w - 35., h - 35.);
    cv.fill(inside, 24., s.chassis);
    // Satin highlights: the Pult's bronze, Kestrel's green metal and the other instrument
    // finishes come from their own chassis rather than a single recolored generic window.
    for i in 0..=32 {
        let y = 45. + i as f32 * 4.;
        cv.line(
            (46., y),
            (w - 46., y),
            3.,
            alpha(s.accent, (12 - i / 3).max(0) as u8),
        );
    }
    cv.line((45., 194.), (w - 45., 194.), 3., alpha(s.accent, 100));
    cv.line((45., h - 77.), (w - 45., h - 77.), 2., alpha(s.accent, 100));
    if matches!(kind, FxKind::PultEq | FxKind::FetComp | FxKind::KestrelEq) {
        for x in [52., w - 52.] {
            for i in 0..=8 {
                cv.line(
                    (x - 8., 224. + i as f32 * 28.),
                    (x + 8., 224. + i as f32 * 28.),
                    7.,
                    DARK,
                );
            }
        }
    }
    for (x, y) in [
        (52., 52.),
        (w - 52., 52.),
        (52., h - 50.),
        (w - 52., h - 50.),
    ] {
        cv.disc((x, y), 12., |a, _| {
            mix(DARK, DIM, (0.5 + 0.5 * a.cos()) * 0.75)
        });
        cv.line((x - 6., y + 4.), (x + 6., y - 4.), 2.5, DARK);
    }
}

fn fit(cv: &Canvas, text: &str, size: f32, max: f32) -> f32 {
    (size * max / cv.width_of(text, size).max(max)).max(12.)
}
#[allow(clippy::too_many_arguments)] // Shared painted control context and effect parameters.
fn controls(
    ui: &mut Ui,
    cv: &Canvas,
    s: &Spec,
    g: &Group,
    kind: FxKind,
    p: &P,
    track: &Track,
    slot: usize,
    edits: &mut Vec<Edit>,
) {
    let [x0, y0, x1, y1] = g.rect;
    let well = rect(cv, g.rect);
    cv.fill(well, 17., mix(s.chassis, DARK, 0.53));
    cv.outline(well, 17., 2.5, alpha(g.color, 130));
    cv.line((x0 + 20., y0 + 12.), (x1 - 20., y0 + 12.), 4., g.color);
    cv.text(
        ((x0 + x1) * 0.5, y0 + 36.),
        Align2::CENTER_CENTER,
        24.,
        g.color,
        g.name,
        true,
    );
    // Multi-row controls for densely packed vintage strips, otherwise full-sized dials.
    let cols = if g.params.len() > 3 && x1 - x0 < 760. {
        g.params.len().div_ceil(2)
    } else {
        g.params.len()
    };
    let rows = g.params.len().div_ceil(cols);
    let cw = (x1 - x0 - 28.) / cols as f32;
    let ch = (y1 - y0 - 64.) / rows as f32;
    for (i, &param) in g.params.iter().enumerate() {
        let x = x0 + 14. + cw * (i % cols) as f32 + cw / 2.;
        let top = y0 + 52. + ch * (i / cols) as f32;
        let y = top + ch * 0.51;
        let radius = (cw * 0.27).min(ch * 0.29).clamp(23., 76.);
        dial(
            ui,
            cv,
            kind,
            p[param],
            param,
            (x, y),
            radius,
            cw,
            ch,
            g.color,
            track,
            slot,
            edits,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn dial(
    ui: &mut Ui,
    cv: &Canvas,
    kind: FxKind,
    value: f32,
    param: usize,
    c: (f32, f32),
    r: f32,
    w: f32,
    h: f32,
    color: Color32,
    track: &Track,
    slot: usize,
    edits: &mut Vec<Edit>,
) {
    let info = &kind.params()[param];
    let norm = info.to_norm(value);
    let locked = !panel::editable(track, slot, param);
    let color = if locked { DIM } else { color };
    let (x, y) = c;
    let title = info.name;
    cv.text(
        (x, y - h * 0.43),
        Align2::CENTER_CENTER,
        fit(cv, title, 23., w - 10.),
        INK,
        title,
        true,
    );
    let toggle = kind == FxKind::Gain && param >= 2 || kind == FxKind::DeEsser && param == 7;
    if toggle {
        let area = cv.r(x - w * 0.35, y - h * 0.18, x + w * 0.35, y + h * 0.18);
        let response = ui.interact(
            area,
            ui.scope_id().with(("utility_toggle", slot, param)),
            Sense::click(),
        );
        let on = value >= 0.5;
        cv.fill(area, 14., DARK);
        cv.outline(area, 14., 3., alpha(color, 180));
        let pill = cv.r(x - w * 0.31, y - h * 0.14, x + w * 0.31, y + h * 0.14);
        cv.fill(
            pill,
            10.,
            if on {
                mix(DARK, color, 0.6)
            } else {
                mix(DARK, DIM, 0.2)
            },
        );
        cv.text(
            (x, y),
            Align2::CENTER_CENTER,
            26.,
            INK,
            crate::i18n::tr(if on { "On" } else { "Off" }),
            true,
        );
        if !locked && response.clicked() {
            edits.push(Edit {
                param,
                value: if on { 0.0 } else { 1.0 },
                ended: true,
            });
        }
        if !track
            .auto
            .lane(AutoTarget::Fx {
                slot: slot as u8,
                param: param as u8,
            })
            .is_empty()
        {
            cv.dot((x + w * 0.4, y - h * 0.43), 5., color);
        }
        return;
    }
    cv.dot((x, y + 5.), r + 7., DARK);
    for j in 0..=16 {
        let a = panel::lit_to(j as f32 / 16.);
        let at = |rad| (x + a.sin() * rad, y - a.cos() * rad);
        cv.line(
            at(r + 11.),
            at(r + if j % 4 == 0 { 19. } else { 15. }),
            2.,
            DIM,
        );
    }
    cv.arc(
        c,
        r + 9.,
        panel::lit_to(0.),
        panel::lit_to(1.),
        5.,
        mix(DARK, DIM, 0.18),
    );
    cv.arc(c, r + 9., panel::lit_to(0.), panel::lit_to(norm), 7., color);
    cv.disc(c, r, |a, f| {
        let light = (0.5 + 0.5 * a.cos()) * (1. - 0.45 * f);
        mix(DARK, mix(color, DIM, 0.72), light)
    });
    cv.circle(c, r * 0.84, 2., alpha(DIM, 135));
    let a = panel::lit_to(norm);
    cv.line(
        (x + a.sin() * r * 0.48, y - a.cos() * r * 0.48),
        (x + a.sin() * r * 0.88, y - a.cos() * r * 0.88),
        5.,
        color,
    );
    let text = param_text(kind, info, value);
    let lcd = cv.r(
        x - w * 0.45,
        y + h * 0.37 - 18.,
        x + w * 0.45,
        y + h * 0.37 + 18.,
    );
    cv.fill(lcd, 7., DARK);
    cv.outline(lcd, 7., 1.5, alpha(color, 120));
    cv.text(
        (x, y + h * 0.37),
        Align2::CENTER_CENTER,
        fit(cv, &text, 24., w * 0.85),
        color,
        &text,
        true,
    );
    if !track
        .auto
        .lane(AutoTarget::Fx {
            slot: slot as u8,
            param: param as u8,
        })
        .is_empty()
    {
        cv.dot((x + w * 0.40, y - h * 0.43), 5., color);
    }
    if !locked {
        if kind == FxKind::SampleDelay {
            for (dx, label, step) in [(-w * 0.34, "−", -1.0), (w * 0.34, "+", 1.0)] {
                let c = cv.p(x + dx, y + h * 0.37);
                let area = Rect::from_center_size(c, vec2(48., 34.) * cv.k);
                let response = ui.interact(
                    area,
                    ui.scope_id().with(("sample_step", slot, param, label)),
                    Sense::click(),
                );
                cv.fill(
                    area,
                    6.,
                    mix(DARK, color, if response.hovered() { 0.45 } else { 0.22 }),
                );
                cv.g.text(
                    c,
                    Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(27. * cv.k),
                    INK,
                );
                if response.clicked() {
                    edits.push(Edit {
                        param,
                        value: (value.round() + step).clamp(info.min, info.max),
                        ended: true,
                    });
                }
            }
        }
        panel::turn_knob(
            ui,
            Rect::from_center_size(cv.p(x, y), vec2(2.4 * r, 2.4 * r) * cv.k),
            (kind.name(), slot, param),
            info,
            value,
            edits,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn display(
    ui: &mut Ui,
    cv: &Canvas,
    s: &Spec,
    edited: &mut Insert,
    p: &P,
    track: &Track,
    slot: usize,
    reduction: f32,
    edits: &mut Vec<Edit>,
) {
    let boxr = rect(cv, s.display);
    cv.halo(boxr, 18., s.accent, 30);
    cv.fill(boxr, 18., DARK);
    cv.outline(boxr, 18., 3., alpha(s.accent, 145));
    let [x0, y0, x1, y1] = s.display;
    cv.text(
        (x0 + 22., y0 + 26.),
        Align2::LEFT_CENTER,
        21.,
        s.accent,
        s.tagline,
        true,
    );
    let body = [x0 + 30., y0 + 57., x1 - 30., y1 - 28.];
    match edited.kind {
        FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => {
            eq_display(cv, body, edited.kind, p, s.accent)
        }
        FxKind::Limiter | FxKind::FetComp | FxKind::Expander => {
            dynamics(cv, body, edited.kind, p, s.accent, reduction)
        }
        FxKind::VortexPulse => pedal(ui, cv, body, edited, p, s.accent),
        FxKind::Chorus => chorus(cv, body, p),
        FxKind::Phaser => phaser(cv, body, p, s.accent),
        FxKind::Filter => filter(cv, body, p, s.accent),
        FxKind::AutoPan => stereo_pan(cv, body, p, s.accent),
        FxKind::FreqShift => frequency_shift(cv, body, p, s.accent),
        FxKind::Transient => transient(cv, body, p, s.accent),
        FxKind::Plumbline => pitch(ui, cv, body, p, track, slot, s.accent, edits),
        FxKind::Gain => gain_routing(cv, body, p, s.accent),
        FxKind::Tremolo => amplitude_scope(cv, body, p, s.accent),
        FxKind::SampleDelay => sample_alignment(cv, body, p),
        FxKind::StereoSpread => width_field(cv, body, p, s.accent),
        FxKind::DeEsser => deesser_display(cv, body, p, s.accent, reduction),
        _ => {}
    }
}
fn graph_grid(cv: &Canvas, r: Rect, vertical: usize, horizontal: usize, color: Color32) {
    let g = cv.g.with_clip_rect(r);
    for i in 0..=vertical {
        let x = r.left() + r.width() * i as f32 / vertical as f32;
        g.line_segment(
            [Pos2::new(x, r.top()), Pos2::new(x, r.bottom())],
            Stroke::new(cv.k, alpha(color, 72)),
        );
    }
    for i in 0..=horizontal {
        let y = r.top() + r.height() * i as f32 / horizontal as f32;
        g.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
            Stroke::new(cv.k, alpha(color, 72)),
        );
    }
}
fn curve(cv: &Canvas, r: Rect, points: Vec<Pos2>, color: Color32) {
    let g = cv.g.with_clip_rect(r);
    g.add(Shape::line(
        points.clone(),
        Stroke::new(13. * cv.k, alpha(color, 28)),
    ));
    g.add(Shape::line(
        points.clone(),
        Stroke::new(6. * cv.k, alpha(color, 80)),
    ));
    g.add(Shape::line(points, Stroke::new(2.8 * cv.k, color)));
}
fn eq_display(cv: &Canvas, b: [f32; 4], kind: FxKind, p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let r = cv.r(x0 + 36., y0 + 14., x1 - 18., y1 - 34.);
    graph_grid(cv, r, 10, 4, color);
    let px = |hz: f32| r.left() + r.width() * (hz / 20.).log10() / 3.;
    let py = |db: f32| r.center().y - r.height() * db.clamp(-24., 24.) / 48.;
    let freqs: Vec<_> = (0..=220)
        .map(|i| 20. * 1000f32.powf(i as f32 / 220.))
        .collect();
    let vals = prowave_engine::response_db(kind, *p, &freqs, 48000.);
    curve(
        cv,
        r,
        freqs
            .into_iter()
            .zip(vals)
            .map(|(f, v)| Pos2::new(px(f), py(v)))
            .collect(),
        color,
    );
    for hz in [20., 100., 1000., 10000., 20000.] {
        cv.g.text(
            Pos2::new(px(hz), r.bottom() + 8. * cv.k),
            Align2::CENTER_TOP,
            format!("{hz:.0}"),
            egui::FontId::monospace(19. * cv.k),
            DIM,
        );
    }
    for db in [-24., 0., 24.] {
        cv.g.text(
            Pos2::new(r.left() - 8. * cv.k, py(db)),
            Align2::RIGHT_CENTER,
            format!("{db:+.0}"),
            egui::FontId::monospace(18. * cv.k),
            DIM,
        );
    }
    if kind == FxKind::MultiEq {
        for (hz, ink) in [p[0], p[2], p[5], p[8], p[11], p[14]]
            .into_iter()
            .zip([GOLD, MINT, CYAN, BLUE, VIOLET, PINK])
        {
            let gain = prowave_engine::response_db(kind, *p, &[hz], 48000.)[0];
            cv.g.circle_filled(Pos2::new(px(hz), py(gain)), 8. * cv.k, ink);
        }
    }
}
fn dynamics(cv: &Canvas, b: [f32; 4], kind: FxKind, p: &P, color: Color32, reduction: f32) {
    let [x0, y0, x1, y1] = b;
    let width = x1 - x0;
    let r = cv.r(x0 + 40., y0 + 22., x0 + width * 0.63, y1 - 25.);
    graph_grid(cv, r, 8, 4, color);
    let px = |db: f32| r.left() + (db + 60.) / 60. * r.width();
    let py = |db: f32| r.bottom() - (db.clamp(-60., 0.) + 60.) / 60. * r.height();
    cv.g.line_segment([r.left_bottom(), r.right_top()], Stroke::new(cv.k, DIM));
    let pts = (0..=120)
        .map(|i| {
            let db = -60. + i as f32 * 0.5;
            let out = if kind == FxKind::Limiter {
                (db + p[0]).min(p[1])
            } else if kind == FxKind::Expander {
                prowave_engine::utility_fx::expander_out_db(db, p[0], p[1], p[2]) + p[5]
            } else {
                prowave_engine::hornet::static_out_db(db, p)
            };
            Pos2::new(px(db), py(out))
        })
        .collect();
    curve(cv, r, pts, color);
    cv.text(
        (x0 + 40., y0 + 5.),
        Align2::LEFT_CENTER,
        19.,
        DIM,
        "IN → OUT  /  dB",
        true,
    );
    let sx = x0 + width * 0.69;
    let tx = x1 - 14.;
    let cy = (y0 + y1) * 0.5;
    let label = if kind == FxKind::Limiter {
        format!("{:+.1} dB", p[1])
    } else if kind == FxKind::Expander {
        format!("{:.1}:1", p[1])
    } else {
        prowave_engine::hornet::ratio_name(p[4]).to_string()
    };
    cv.text(
        ((sx + tx) * 0.5, y0 + 30.),
        Align2::CENTER_CENTER,
        23.,
        DIM,
        if kind == FxKind::Limiter {
            "CEILING"
        } else {
            "RATIO"
        },
        true,
    );
    cv.text(
        ((sx + tx) * 0.5, y0 + 73.),
        Align2::CENTER_CENTER,
        48.,
        color,
        &label,
        true,
    );
    // Actual (existing) track reduction value, not invented effect-specific telemetry.
    cv.text(
        ((sx + tx) * 0.5, cy + 18.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        "TRACK GAIN REDUCTION",
        true,
    );
    let level = if reduction.is_nan() {
        0.
    } else {
        reduction.clamp(0., 24.)
    };
    for i in 0..24 {
        let x = sx + (tx - sx) * i as f32 / 24.;
        cv.fill(
            cv.r(x, cy + 38., x + (tx - sx) / 24. - 3., cy + 62.),
            3.,
            if (i as f32) < level {
                color
            } else {
                alpha(color, 35)
            },
        );
    }
    cv.text(
        ((sx + tx) * 0.5, cy + 91.),
        Align2::CENTER_CENTER,
        24.,
        INK,
        &format!("{level:.1} dB"),
        true,
    );
}
fn gain_routing(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let width = x1 - x0;
    for (i, (label, value)) in [
        (
            "POLARITY",
            format!(
                "L {} / R {}",
                if p[3] >= 0.5 { "−" } else { "+" },
                if p[4] >= 0.5 { "−" } else { "+" }
            ),
        ),
        (
            "ROUTING",
            if p[5] >= 0.5 {
                "R / L".into()
            } else {
                "L / R".into()
            },
        ),
        (
            "SUM",
            if p[2] >= 0.5 {
                "MONO".into()
            } else {
                "STEREO".into()
            },
        ),
        ("TRIM", format!("{:+.1} dB", p[0])),
        ("BALANCE", format!("{:+.0}%", p[1])),
    ]
    .into_iter()
    .enumerate()
    {
        let x = x0 + width * (i as f32 + 0.5) / 5.;
        let r = cv.r(x - width * 0.085, y0 + 30., x + width * 0.085, y1 - 25.);
        cv.fill(r, 12., mix(DARK, color, 0.10));
        cv.outline(r, 12., 2., alpha(color, 100));
        cv.text((x, y0 + 66.), Align2::CENTER_CENTER, 22., DIM, label, true);
        cv.text(
            (x, (y0 + y1) * 0.5 + 14.),
            Align2::CENTER_CENTER,
            fit(cv, &value, 38., width * 0.15),
            color,
            &value,
            true,
        );
        if i < 4 {
            let end = x + width * 0.11;
            cv.line(
                (x + width * 0.085, (y0 + y1) * 0.5),
                (end, (y0 + y1) * 0.5),
                4.,
                color,
            );
        }
    }
}
fn amplitude_scope(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let r = cv.r(x0 + 18., y0 + 22., x1 - 18., y1 - 32.);
    graph_grid(cv, r, 12, 4, color);
    for (offset, ink, label) in [(0., color, "L"), (p[3] / 360., MINT, "R")] {
        let pts = (0..=160)
            .map(|i| {
                let t = i as f32 / 160.;
                let gain = 1.
                    - p[4]
                        * 0.01
                        * (1.
                            - prowave_engine::utility_fx::tremolo_gain(
                                p[2].round() as u8,
                                t + offset,
                                p[1] * 0.01,
                            ));
                Pos2::new(r.left() + t * r.width(), r.bottom() - gain * r.height())
            })
            .collect();
        curve(cv, r, pts, ink);
        cv.text(
            (x0 + 30. + offset * 140., y0 + 3.),
            Align2::LEFT_CENTER,
            20.,
            ink,
            label,
            true,
        );
    }
    cv.text(
        (x1 - 15., y1 - 8.),
        Align2::RIGHT_CENTER,
        20.,
        DIM,
        &format!("{:.2} Hz  /  ONE CYCLE  /  GAIN 0–1", p[0]),
        false,
    );
}
fn sample_alignment(cv: &Canvas, b: [f32; 4], p: &P) {
    let [x0, y0, x1, y1] = b;
    let left = x0 + 90.;
    let right = x1 - 55.;
    let h = y1 - y0;
    let max = prowave_engine::utility_fx::MAX_SAMPLE_DELAY as f32;
    let x_of = |d: f32| left + d / max * (right - left);
    for i in 0..=8 {
        let x = x_of(max * i as f32 / 8.);
        cv.line((x, y0 + 33.), (x, y1 - 33.), 2., alpha(DIM, 72));
        cv.text(
            (x, y0 + 10.),
            Align2::CENTER_CENTER,
            19.,
            DIM,
            &format!("{:.0}", max * i as f32 / 8.),
            false,
        );
    }
    for (idx, ink, label) in [(0, BLUE, "LEFT"), (1, MINT, "RIGHT")] {
        let y = y0 + h * (0.30 + idx as f32 * 0.46);
        cv.line((left, y), (right, y), 3., DIM);
        cv.line((left, y), (x_of(p[idx]), y), 7., ink);
        cv.dot((x_of(p[idx]), y), 12., ink);
        cv.text((x0 + 6., y), Align2::LEFT_CENTER, 20., ink, label, true);
        cv.text(
            (x1 - 10., y + 35.),
            Align2::RIGHT_CENTER,
            27.,
            ink,
            &format!("{:.0} samples", p[idx]),
            true,
        );
    }
}
fn width_field(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let c = ((x0 + x1) * 0.5, (y0 + y1) * 0.5 + 28.);
    let radius = (y1 - y0) * 0.39;
    for i in 1..=4 {
        cv.arc(
            c,
            radius * i as f32 / 4.,
            -std::f32::consts::FRAC_PI_2,
            std::f32::consts::FRAC_PI_2,
            3.,
            alpha(color, 100),
        );
    }
    let angle = p[0] / 200. * std::f32::consts::FRAC_PI_2;
    for a in [-angle, angle] {
        let end = (c.0 + a.sin() * radius, c.1 - a.cos() * radius);
        cv.line(c, end, 8., color);
        cv.dot(end, 9., color);
    }
    cv.text(
        (x0 + 40., y0 + 55.),
        Align2::LEFT_CENTER,
        45.,
        color,
        &format!("{:.0}% WIDTH", p[0]),
        true,
    );
    cv.text(
        (x1 - 40., y0 + 55.),
        Align2::RIGHT_CENTER,
        27.,
        GOLD,
        &format!("BASS MONO {:.0}% · {:.0} Hz", p[2], p[1]),
        true,
    );
    cv.text(
        (c.0, c.1 + 32.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        "PREVIEW · MONO SUM PRESERVED",
        false,
    );
}
fn deesser_display(cv: &Canvas, b: [f32; 4], p: &P, color: Color32, reduction: f32) {
    let [x0, y0, x1, y1] = b;
    let width = x1 - x0;
    let r = cv.r(x0 + 45., y0 + 20., x0 + width * 0.69, y1 - 30.);
    graph_grid(cv, r, 10, 4, color);
    let freqs: Vec<_> = (0..=180)
        .map(|i| 20. * 1000f32.powf(i as f32 / 180.))
        .collect();
    let vals = prowave_engine::utility_fx::deesser_band_db(p[0], p[1], &freqs, 48000.);
    let points = freqs
        .iter()
        .zip(vals)
        .map(|(f, db)| {
            Pos2::new(
                r.left() + r.width() * (*f / 20.).log10() / 3.,
                r.top() - db.clamp(-48., 0.) / 48. * r.height(),
            )
        })
        .collect();
    curve(cv, r, points, color);
    cv.text(
        (x0 + 45., y1 - 10.),
        Align2::LEFT_CENTER,
        20.,
        DIM,
        "SIDE-CHAIN BAND · 20 Hz – 20 kHz",
        true,
    );
    let sx = x0 + width * 0.75;
    let tx = x1 - 12.;
    cv.text(
        ((sx + tx) * 0.5, y0 + 30.),
        Align2::CENTER_CENTER,
        30.,
        color,
        &format!("{:.0} Hz", p[0]),
        true,
    );
    cv.text(
        ((sx + tx) * 0.5, y0 + 75.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        if p[7] >= 0.5 { "LISTEN" } else { "PROCESS" },
        true,
    );
    let red = reduction.clamp(0., 24.);
    for i in 0..24 {
        let x = sx + (tx - sx) * i as f32 / 24.;
        cv.fill(
            cv.r(x, y0 + 118., x + (tx - sx) / 24. - 2., y0 + 150.),
            3.,
            if (i as f32) < red {
                color
            } else {
                alpha(color, 35)
            },
        );
    }
    cv.text(
        ((sx + tx) * 0.5, y0 + 184.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        "TRACK GAIN REDUCTION",
        true,
    );
}

fn pedal(ui: &mut Ui, cv: &Canvas, b: [f32; 4], edited: &mut Insert, p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let x = (x0 + x1) * 0.5;
    let y = (y0 + y1) * 0.5;
    // Engraved spiral: a distinctive VCA pedal face rather than another oscilloscope.
    for ring in 0..5 {
        let pts = (0..=100)
            .map(|i| {
                let t = i as f32 / 100.;
                let a = t * std::f32::consts::TAU * 1.6 + ring as f32 * 0.18;
                let r = 17. + t * 130. + ring as f32 * 5.;
                cv.p(x - 260. + r * a.cos(), y + r * a.sin())
            })
            .collect();
        cv.g.add(Shape::line(
            pts,
            Stroke::new(
                (2. + ring as f32 * 0.3) * cv.k,
                alpha(color, 125 - ring * 16),
            ),
        ));
    }
    cv.text(
        (x + 180., y0 + 36.),
        Align2::CENTER_CENTER,
        26.,
        color,
        "VORTEX PULSE",
        true,
    );
    cv.text(
        (x + 180., y0 + 78.),
        Align2::CENTER_CENTER,
        22.,
        DIM,
        &format!(
            "VCA · {}",
            prowave_engine::vortex_pulse::VCA_NAMES[usize::from(p[4] >= 0.5)]
        ),
        false,
    );
    let c = (x + 180., y + 55.);
    let r = 46.;
    let resp = ui.interact(
        Rect::from_center_size(cv.p(c.0, c.1), vec2(116., 116.) * cv.k),
        ui.scope_id().with("vortex_stomp"),
        Sense::click(),
    );
    cv.dot(c, r + 8., rgb(2, 7, 12));
    cv.disc(c, r, |a, f| {
        mix(
            rgb(39, 44, 50),
            rgb(205, 193, 201),
            (0.5 + 0.5 * a.cos()) * (1. - 0.4 * f),
        )
    });
    cv.circle(c, r - 9., 2., DIM);
    cv.dot(
        (c.0, c.1 - r - 32.),
        8.,
        if edited.bypass { DIM } else { color },
    );
    if resp.clicked() {
        edited.bypass = !edited.bypass;
    }
    cv.text(
        (c.0, c.1 + r + 24.),
        Align2::CENTER_CENTER,
        20.,
        INK,
        if edited.bypass { "BYPASS" } else { "ENGAGED" },
        true,
    );
}
fn chorus(cv: &Canvas, b: [f32; 4], p: &P) {
    let [x0, y0, x1, y1] = b;
    let r = cv.r(x0 + 16., y0 + 18., x1 - 16., y1 - 38.);
    graph_grid(cv, r, 12, 4, CYAN);
    for (offset, ink, label) in [(0., CYAN, "L"), (std::f32::consts::PI, MINT, "R")] {
        let pts = (0..=180)
            .map(|i| {
                let t = i as f32 / 180.;
                Pos2::new(
                    r.left() + t * r.width(),
                    r.center().y
                        + (t * p[0] * 2. * std::f32::consts::TAU + offset).sin() * p[1] / 8.
                            * r.height()
                            * 0.43,
                )
            })
            .collect();
        curve(cv, r, pts, ink);
        cv.text(
            (x0 + 30., y1 - 12. - offset * 7.),
            Align2::LEFT_CENTER,
            20.,
            ink,
            label,
            true,
        );
    }
    cv.text(
        (x1 - 22., y1 - 12.),
        Align2::RIGHT_CENTER,
        20.,
        DIM,
        "LFO DELAY MODULATION PREVIEW",
        false,
    );
}
fn phaser(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let width = x1 - x0;
    let c = (x0 + width * 0.18, (y0 + y1) / 2.);
    let rad = ((y1 - y0) * 0.39).min(125.);
    for i in 1..=4 {
        cv.circle(c, rad * i as f32 / 4., 2., alpha(color, 95));
    }
    for i in 0..=12 {
        let a = i as f32 * std::f32::consts::TAU / 12.;
        cv.line(
            (c.0 + rad * a.cos(), c.1 + rad * a.sin()),
            (c.0 + (rad + 12.) * a.cos(), c.1 + (rad + 12.) * a.sin()),
            2.,
            DIM,
        );
    }
    let a = p[1] * std::f32::consts::TAU;
    cv.line(c, (c.0 + a.sin() * rad, c.1 - a.cos() * rad), 6., color);
    cv.text(
        (c.0, c.1 + rad + 23.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        "SWEEP DEPTH",
        true,
    );
    let r = cv.r(x0 + width * 0.38, y0 + 12., x1 - 14., y1 - 25.);
    graph_grid(cv, r, 9, 4, color);
    let pts = (0..=160)
        .map(|i| {
            let t = i as f32 / 160.;
            let hz = 20. * 1000f32.powf(t);
            let cut = (0..4)
                .map(|n| {
                    let center = 180. * 2.4f32.powi(n);
                    let d = (hz / center).ln();
                    14. * p[1] * (-(d * d) / 0.08).exp()
                })
                .sum::<f32>();
            Pos2::new(
                r.left() + t * r.width(),
                r.top() + r.height() * cut.clamp(0., 24.) / 24.,
            )
        })
        .collect();
    curve(cv, r, pts, color);
    cv.text(
        (x1 - 12., y1 - 5.),
        Align2::RIGHT_CENTER,
        20.,
        DIM,
        "NOTCH DISTRIBUTION PREVIEW",
        false,
    );
}
fn filter(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let r = cv.r(x0 + 25., y0 + 50., x1 - 15., y1 - 50.);
    let mode = p[2].round() as usize;
    cv.text(
        ((x0 + x1) * 0.5, y0 + 10.),
        Align2::CENTER_CENTER,
        32.,
        color,
        ["LOW PASS", "HIGH PASS", "BAND PASS"][mode.min(2)],
        true,
    );
    graph_grid(cv, r, 10, 6, color);
    let pts = (0..=180)
        .map(|i| {
            let t = i as f32 / 180.;
            let hz = 20. * 1000f32.powf(t);
            let x = hz / p[0];
            let (db, peak) = match mode {
                0 => (-10. * (1. + x.powi(4)).log10(), 12.),
                1 => (-10. * (1. + (1. / x).powi(4)).log10(), 12.),
                _ => (-10. * (1. + ((x - 1. / x) * 2.).powi(2)).log10(), 9.),
            };
            let db = db + peak * (p[1] - 0.5) / 9.5 * (-(hz / p[0]).ln().powi(2) * 16.).exp();
            Pos2::new(
                r.left() + t * r.width(),
                r.top() + (18. - db.clamp(-36., 18.)) / 54. * r.height(),
            )
        })
        .collect();
    curve(cv, r, pts, color);
    let cx = r.left() + (p[0] / 20.).log10() / 3. * r.width();
    cv.g.line_segment(
        [Pos2::new(cx, r.top()), Pos2::new(cx, r.bottom())],
        Stroke::new(2. * cv.k, alpha(color, 160)),
    );
    cv.text(
        ((x0 + x1) * 0.5, y1 - 14.),
        Align2::CENTER_CENTER,
        24.,
        DIM,
        &format!(
            "CUTOFF {:.0} Hz  ·  Q {:.2}  /  RESPONSE PREVIEW",
            p[0], p[1]
        ),
        true,
    );
}
fn stereo_pan(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let width = x1 - x0;
    let cy = (y0 + y1) * 0.5;
    let r = cv.r(x0 + 12., y0 + 15., x0 + width * 0.68, y1 - 16.);
    graph_grid(cv, r, 8, 4, color);
    let pts = (0..=180)
        .map(|i| {
            let t = i as f32 / 180.;
            let sine = (t * std::f32::consts::TAU).sin();
            let wave = match p[2].round() as u8 {
                1 => 2. / std::f32::consts::PI * sine.asin(),
                2 => (4. * sine).tanh() / 4f32.tanh(),
                _ => sine,
            };
            let pan = ((p[3] + p[1] * wave) / 100.).clamp(-1., 1.);
            Pos2::new(
                r.left() + t * r.width(),
                r.center().y + pan * r.height() / 2.,
            )
        })
        .collect();
    curve(cv, r, pts, color);
    let c = (x0 + width * 0.85, cy + 10.);
    cv.arc(
        c,
        105.,
        -std::f32::consts::FRAC_PI_2,
        std::f32::consts::FRAC_PI_2,
        7.,
        DIM,
    );
    let a = p[3] / 100. * std::f32::consts::FRAC_PI_2;
    cv.line(c, (c.0 + a.sin() * 100., c.1 - a.cos() * 100.), 7., color);
    cv.dot(c, 12., color);
    cv.text(
        (c.0 - 120., c.1 + 9.),
        Align2::CENTER_CENTER,
        23.,
        INK,
        "L",
        true,
    );
    cv.text(
        (c.0 + 120., c.1 + 9.),
        Align2::CENTER_CENTER,
        23.,
        INK,
        "R",
        true,
    );
    cv.text(
        (c.0, c.1 + 46.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        "CENTER OFFSET",
        true,
    );
}
fn frequency_shift(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let x = (x0 + x1) * 0.5;
    let y = (y0 + y1) * 0.5;
    cv.text(
        (x, y0 + 38.),
        Align2::CENTER_CENTER,
        56.,
        color,
        &format!("{:+.0} Hz", p[0]),
        true,
    );
    let left = x0 + 90.;
    let right = x1 - 90.;
    let xx = |v: f32| left + (v + 1000.) / 2000. * (right - left);
    cv.line((left, y + 18.), (right, y + 18.), 4., DIM);
    for i in -10..=10 {
        let x = xx(i as f32 * 100.);
        cv.line(
            (x, y + 14.),
            (x, y + if i % 5 == 0 { 38. } else { 28. }),
            2.,
            DIM,
        );
        if i % 5 == 0 {
            cv.text(
                (x, y + 57.),
                Align2::CENTER_CENTER,
                20.,
                DIM,
                &format!("{:+}", i * 100),
                false,
            );
        }
    }
    cv.line((x, y + 18.), (xx(p[0]), y + 18.), 15., color);
    cv.dot((xx(p[0]), y + 18.), 13., color);
    cv.text(
        (x, y1 - 8.),
        Align2::CENTER_CENTER,
        20.,
        INK,
        if p[0] < 0. {
            "DOWNWARD TRANSLATION"
        } else if p[0] > 0. {
            "UPWARD TRANSLATION"
        } else {
            "NO FREQUENCY OFFSET"
        },
        true,
    );
}
fn transient(cv: &Canvas, b: [f32; 4], p: &P, color: Color32) {
    let [x0, y0, x1, y1] = b;
    let r = cv.r(x0 + 12., y0 + 22., x1 - 12., y1 - 24.);
    graph_grid(cv, r, 12, 4, color);
    let y_of = |t: f32, attack: f32, sustain: f32| {
        let front = (t / 0.055).min(1.) * (-t / 0.115).exp();
        let tail = (1. - (-t / 0.09).exp()) * (-t / 0.40).exp();
        (front * attack + tail * sustain) * 0.9
    };
    for (attack, sustain, ink) in [(1., 1., DIM), (1. + p[0] / 100., 1. + p[1] / 100., color)] {
        let pts = (0..=160)
            .map(|i| {
                let t = i as f32 / 160.;
                Pos2::new(
                    r.left() + t * r.width(),
                    r.bottom() - y_of(t, attack, sustain).clamp(0., 1.5) / 1.5 * r.height(),
                )
            })
            .collect();
        curve(cv, r, pts, ink);
    }
    cv.text(
        (x0 + 72., y0 + 8.),
        Align2::LEFT_CENTER,
        20.,
        color,
        "ATTACK",
        true,
    );
    cv.text(
        (x1 - 30., y0 + 8.),
        Align2::RIGHT_CENTER,
        20.,
        GOLD,
        "SUSTAIN",
        true,
    );
    cv.text(
        (x1 - 12., y1 - 5.),
        Align2::RIGHT_CENTER,
        19.,
        DIM,
        "ILLUSTRATIVE ENVELOPE · NOT LIVE SIGNAL",
        false,
    );
}
#[allow(clippy::too_many_arguments)]
fn pitch(
    ui: &mut Ui,
    cv: &Canvas,
    b: [f32; 4],
    p: &P,
    track: &Track,
    slot: usize,
    color: Color32,
    edits: &mut Vec<Edit>,
) {
    use prowave_engine::plumbline::{key_scale, mixer_value_text};
    let [x0, y0, x1, y1] = b;
    let left = x0 + 12.;
    let width = (x1 - x0 - 24.) / 12.;
    let mask = key_scale::mask(
        p[0].round() as i32,
        p[1].round() as i32,
        p[2].round() as u16,
        0,
        false,
    );
    cv.text(
        ((x0 + x1) * 0.5, y0 + 20.),
        Align2::CENTER_CENTER,
        30.,
        color,
        &format!(
            "{} · {}",
            mixer_value_text(0, p[0]),
            mixer_value_text(1, p[1])
        ),
        true,
    );
    for i in 0..12usize {
        let x = left + i as f32 * width;
        let r = cv.r(x, y0 + 50., x + width - 7., y1 - 35.);
        let allowed = mask & (1 << i) != 0;
        let black = matches!(i, 1 | 3 | 6 | 8 | 10);
        let base = if black {
            rgb(30, 40, 44)
        } else {
            rgb(65, 79, 79)
        };
        cv.fill(
            r,
            10.,
            if allowed {
                mix(base, color, 0.55)
            } else {
                base
            },
        );
        cv.outline(r, 10., 2., if allowed { color } else { DIM });
        cv.text(
            (x + width * 0.5, y1 - 57.),
            Align2::CENTER_CENTER,
            23.,
            if allowed { INK } else { DIM },
            key_scale::NAMES[i],
            true,
        );
        if p[1].round() as i32 == key_scale::SCALE_CUSTOM && panel::editable(track, slot, 2) {
            let response = ui.interact(r, ui.scope_id().with(("pitch_target", i)), Sense::click());
            if response.clicked() {
                edits.push(Edit {
                    param: 2,
                    value: ((p[2].round() as u16) ^ (1 << i)) as f32,
                    ended: true,
                });
            }
        }
    }
    cv.text(
        ((x0 + x1) * 0.5, y1 - 6.),
        Align2::CENTER_CENTER,
        20.,
        DIM,
        if p[1].round() as i32 == key_scale::SCALE_CUSTOM {
            "CUSTOM SCALE · CLICK TO TOGGLE NOTES"
        } else {
            "ALLOWED TARGET NOTES · NOT LIVE PITCH"
        },
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_utility_project_roundtrip_preserves_all_settings() {
        let mut p = crate::model::Project::empty();
        for kind in FxKind::UTILITY {
            let mut effect = Insert::new(kind);
            for (i, info) in kind.params().iter().enumerate() {
                effect.params[i] = info.max;
            }
            effect.bypass = true;
            p.tracks[0].inserts.push(effect);
        }
        let (doc, _) = crate::project_io::to_doc(&p);
        let (restored, warnings) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(restored.tracks[0].inserts, p.tracks[0].inserts);
    }

    #[test]
    fn native_gain_mono_switch_clicks_and_respects_read_automation() {
        use crate::{
            mixer::Meters,
            model::{AutoMode, Project},
            ui_test::Harness,
            UiState,
        };
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::Gain)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let m = Meters::default();
        let mut h = Harness::new(1200.0, 800.0);
        h.settle(|ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        let (kind, origin, k) = h
            .ctx
            .data(|d| d.get_temp::<(FxKind, Pos2, f32)>(egui::Id::unique("hardware_test_canvas")))
            .unwrap();
        assert_eq!(kind, FxKind::Gain);
        // Center of parameter 2, the first switch in Gain's routing section.
        let cw = (1765.0 - 880.0 - 28.0) / 4.0;
        let ch = 918.0 - 595.0 - 64.0;
        let toggle = origin + vec2(880.0 + 14.0 + cw * 0.5, 595.0 + 52.0 + ch * 0.51) * k;
        h.click(toggle, |ui| {
            crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m)
        });
        assert_eq!(p.tracks[0].inserts[0].params[2], 1.0);
        let target = AutoTarget::Fx { slot: 0, param: 2 };
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(target, 0.0, 1.0);
        h.click(toggle, |ui| {
            crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m)
        });
        assert_eq!(p.tracks[0].inserts[0].params[2], 1.0);
        assert_eq!(p.tracks[0].auto.lane(target).len(), 1);
    }

    #[test]
    fn native_sample_delay_buttons_change_one_sample_and_channel_independently() {
        use crate::{mixer::Meters, model::Project, ui_test::Harness, UiState};
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new(FxKind::SampleDelay)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        let m = Meters::default();
        let mut h = Harness::new(1200.0, 800.0);
        h.settle(|ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        let (kind, origin, k) = h
            .ctx
            .data(|d| d.get_temp::<(FxKind, Pos2, f32)>(egui::Id::unique("hardware_test_canvas")))
            .unwrap();
        assert_eq!(kind, FxKind::SampleDelay);
        let w = 898.0 - 75.0 - 28.0;
        let height = 928.0 - 640.0 - 64.0;
        let x = 75.0 + 14.0 + w * 0.5;
        let y = 640.0 + 52.0 + height * 0.51 + height * 0.37;
        let plus = origin + vec2(x + w * 0.34, y) * k;
        let minus = origin + vec2(x - w * 0.34, y) * k;
        h.click(plus, |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        assert_eq!(&p.tracks[0].inserts[0].params[..2], &[1.0, 0.0]);
        h.click(plus, |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        assert_eq!(&p.tracks[0].inserts[0].params[..2], &[2.0, 0.0]);
        h.click(minus, |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        assert_eq!(&p.tracks[0].inserts[0].params[..2], &[1.0, 0.0]);
    }

    #[test]
    fn hardware_designs_map_each_parameter_exactly_once() {
        let mut count = 0;
        for kind in FxKind::ALL {
            if let Some(s) = spec(kind) {
                count += 1;
                let mut ids: Vec<usize> = Vec::new();
                for g in s.groups {
                    ids.extend_from_slice(g.params);
                }
                ids.sort_unstable();
                assert_eq!(
                    ids,
                    (0..kind.params().len()).collect::<Vec<_>>(),
                    "{kind:?}"
                );
            }
        }
        assert_eq!(count, 19);
    }
}
