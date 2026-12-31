//! Original painted hardware panels for the integrated Guitarix and NAM effects. The graphics
//! are deliberately schematic, not fabricated signal or frequency meters. Every control keeps
//! the original plugin parameter index, normalisation, wording, default and automation lane.
use crate::fx_ui::Edit;
use crate::i18n::tr;
use crate::model::{AutoTarget, Track};
use crate::painted_panel::{self as panel, alpha, mix, Canvas};
use egui::{vec2, Align2, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_plugin_host::{BundledControl, ControlStyle, Instance, PluginInfo};

const W: f32 = 1840.;
const H: f32 = 1220.;
const PAGE: usize = 12;
const INK: Color32 = rgb(228, 235, 239);
const DARK: Color32 = rgb(7, 13, 18);
const DIM: Color32 = rgb(139, 159, 169);
const GOLD: Color32 = rgb(247, 181, 92);
const CYAN: Color32 = rgb(69, 214, 238);
const MINT: Color32 = rgb(129, 228, 173);
const PINK: Color32 = rgb(236, 120, 190);
const VIOLET: Color32 = rgb(175, 151, 248);
const ORANGE: Color32 = rgb(254, 131, 75);
const BLUE: Color32 = rgb(112, 172, 255);
const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Preamp,
    Power,
    Cabinet,
    Nam,
    Tone,
    Pedal,
    Wah,
    Dynamics,
    Modulation,
    Delay,
    Reverb,
    Utility,
}
impl Face {
    fn of(info: &PluginInfo) -> Self {
        if info.id == prowave_plugin_host::NAM_ID {
            return Self::Nam;
        }
        if info.id == "gx:cabinet" {
            return Self::Cabinet;
        }
        match prowave_plugin_host::bundled_group(&info.id) {
            "Preamp" => Self::Preamp,
            "Power Amp" => Self::Power,
            "Tone Stack" | "Tone Control" => Self::Tone,
            "Distortion" | "Fuzz" => Self::Pedal,
            "Modulation" => Self::Modulation,
            "Echo / Delay" => Self::Delay,
            "Reverb" => Self::Reverb,
            _ if info.id.contains("wah") || info.id == "gx:crybaby" => Self::Wah,
            _ if matches!(
                info.id.as_str(),
                "gx:compressor" | "gx:expander" | "gx:hardlim" | "gx:noise_shaper"
            ) =>
            {
                Self::Dynamics
            }
            _ if info.id == "gx:softclip" => Self::Pedal,
            _ => Self::Utility,
        }
    }
    fn theme(self) -> (Color32, Color32, &'static str) {
        match self {
            Self::Preamp => (rgb(46, 34, 25), GOLD, "VALVE PREAMPLIFIER"),
            Self::Power => (rgb(42, 27, 22), ORANGE, "POWER STAGE"),
            Self::Cabinet => (rgb(28, 36, 32), MINT, "LOUDSPEAKER CABINET"),
            Self::Nam => (rgb(22, 36, 49), CYAN, "NEURAL AMP CAPTURE"),
            Self::Tone => (rgb(28, 39, 42), CYAN, "TONE CONTROL"),
            Self::Pedal => (rgb(54, 27, 42), PINK, "DRIVE / STOMPBOX"),
            Self::Wah => (rgb(42, 38, 27), GOLD, "WAH PEDAL"),
            Self::Dynamics => (rgb(43, 31, 24), ORANGE, "DYNAMICS PROCESSOR"),
            Self::Modulation => (rgb(34, 28, 54), VIOLET, "MODULATION"),
            Self::Delay => (rgb(18, 36, 53), BLUE, "ECHO / DELAY"),
            Self::Reverb => (rgb(26, 35, 50), VIOLET, "REVERBERATION"),
            Self::Utility => (rgb(27, 42, 38), MINT, "SIGNAL PROCESSOR"),
        }
    }
}

pub(crate) struct Outcome {
    pub bypass: bool,
    pub open: bool,
    pub reload: bool,
    pub to_editor: bool,
    pub edits: Vec<Edit>,
}

/// The integrated plug-in's own front panel, with paged controls for even the largest unit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    info: &PluginInfo,
    plugin: u32,
    owner: &str,
    bypass: bool,
    crashed: bool,
    instance: Option<&Instance>,
    error: Option<&str>,
    search: &mut String,
    track: Option<&Track>,
    slot: usize,
    beat: f64,
) -> Outcome {
    let bundled = info.format == prowave_plugin_host::Format::Bundled;
    let face = if bundled {
        Face::of(info)
    } else {
        Face::Utility
    };
    let (body, accent, family) = face.theme();
    let family = if bundled { family } else { "EXTERNAL CONTROLS" };
    let mut out = Outcome {
        bypass,
        open: true,
        reload: false,
        to_editor: false,
        edits: Vec::new(),
    };
    let state_id = Id::unique(("bundled_pages", plugin, info.id.as_str()));
    panel::window(ctx, &info.id, info.name.clone(), vec2(W, H), |ui, cv| {
        chassis(cv, body, accent, face);
        title(cv, &info.name, owner, accent);
        if button(
            ui,
            cv,
            [1510., 25., 1692., 88.],
            ("bundled_bypass", plugin),
            tr("Bypass"),
            accent,
            out.bypass,
            true,
        ) {
            out.bypass = !out.bypass;
        }
        if button(
            ui,
            cv,
            [1720., 25., 1795., 88.],
            ("bundled_close", plugin),
            "×",
            accent,
            false,
            true,
        ) {
            out.open = false;
        }
        cv.text((75., 140.), Align2::LEFT_CENTER, 24., accent, family, true);
        let about = format!(
            "{}  /  {}",
            info.vendor,
            if bundled {
                prowave_plugin_host::bundled_group(&info.id)
            } else {
                info.format.name()
            }
        );
        cv.text(
            (75., 176.),
            Align2::LEFT_CENTER,
            fit(cv, &about, 21., 410.),
            DIM,
            &about,
            false,
        );
        if crashed {
            art(cv, face, accent, &info.id);
            let area = cv.r(65., 555., 1775., 1130.);
            cv.fill(area, 20., DARK);
            cv.outline(area, 20., 2., accent);
            cv.text(
                (920., 730.),
                Align2::CENTER_CENTER,
                31.,
                INK,
                tr("The plug-in stopped working. The sound passes through its slot."),
                false,
            );
            out.reload = button(
                ui,
                cv,
                [745., 820., 1095., 900.],
                ("bundled_reload", plugin),
                tr("Reload"),
                accent,
                true,
                true,
            );
            return;
        }
        let Some(instance) = instance else {
            art(cv, face, accent, &info.id);
            cv.text(
                (920., 810.),
                Align2::CENTER_CENTER,
                28.,
                DIM,
                error.unwrap_or_else(|| tr("Loading…")),
                false,
            );
            return;
        };
        if !bundled && instance.has_editor() {
            out.to_editor = button(
                ui,
                cv,
                [485., 115., 710., 173.],
                ("external_editor", plugin),
                tr("Editor"),
                accent,
                false,
                true,
            );
        }
        // Query and page controls are part of the faceplate, not a second generic control list.
        let query_before = search.clone();
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(cv.r(735., 113., 1250., 177.)),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(search)
                        .hint_text(tr("Search"))
                        .desired_width(510. * cv.k),
                );
            },
        );
        let rows = ordered_controls(instance, search);
        let pages = rows.len().max(1).div_ceil(PAGE);
        let mut page = ui
            .data(|d| d.get_temp::<usize>(state_id))
            .unwrap_or(0)
            .min(pages - 1);
        if query_before != *search {
            page = 0;
        }
        if button(
            ui,
            cv,
            [1280., 115., 1348., 173.],
            ("bundled_prev", plugin),
            "‹",
            accent,
            false,
            page > 0,
        ) {
            page -= 1;
        }
        cv.text(
            (1418., 144.),
            Align2::CENTER_CENTER,
            24.,
            INK,
            &format!("{} / {}", page + 1, pages),
            true,
        );
        if button(
            ui,
            cv,
            [1488., 115., 1556., 173.],
            ("bundled_next", plugin),
            "›",
            accent,
            false,
            page + 1 < pages,
        ) {
            page += 1;
        }
        ui.data_mut(|d| d.insert_temp(state_id, page));
        if button(
            ui,
            cv,
            [1580., 115., 1790., 173.],
            ("bundled_reset", plugin),
            tr("Reset"),
            accent,
            false,
            bundled,
        ) {
            for (i, p) in instance.params().iter().enumerate() {
                if editable(track, slot, i) {
                    out.edits.push(Edit {
                        param: i,
                        value: p.default,
                        ended: true,
                    });
                }
            }
        }
        art(cv, face, accent, &info.id);
        if bundled {
            readouts(cv, instance, track, slot, beat, accent);
        } else {
            let panel = cv.r(885., 230., 1775., 505.);
            cv.fill(panel, 20., DARK);
            cv.outline(panel, 20., 3., alpha(accent, 130));
            cv.text(
                (1330., 310.),
                Align2::CENTER_CENTER,
                40.,
                accent,
                info.format.name(),
                true,
            );
            cv.text(
                (1330., 375.),
                Align2::CENTER_CENTER,
                26.,
                INK,
                &format!("{} parameters", instance.params().len()),
                true,
            );
            cv.text(
                (1330., 440.),
                Align2::CENTER_CENTER,
                22.,
                DIM,
                tr("Controls"),
                false,
            );
        }
        if face == Face::Nam {
            // The existing dialog, state loading, error and model-name handling stay intact.
            let r = cv.r(885., 410., 1740., 485.);
            cv.fill(r, 12., mix(DARK, accent, 0.12));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(8. * cv.k)), |ui| {
                crate::fx_ui::nam_row(ui, plugin);
            });
        }
        let visible = &rows[(page * PAGE).min(rows.len())..((page + 1) * PAGE).min(rows.len())];
        let cols = visible.len().clamp(1, 6);
        let total_width = 1720.;
        let cw = total_width / cols as f32;
        let ch = 305.;
        #[cfg(test)]
        let mut geometry = Vec::new();
        for (i, &index) in visible.iter().enumerate() {
            let x = 60. + (i % cols) as f32 * cw;
            let y = 535. + (i / cols) as f32 * (ch + 20.);
            let card = [x + 7., y, x + cw - 7., y + ch];
            control(
                ui,
                cv,
                instance,
                track,
                slot,
                beat,
                index,
                card,
                accent,
                &mut out.edits,
            );
            #[cfg(test)]
            {
                let (x, y, w) = control_center(card);
                geometry.push((index, cv.p(x, y), cv.p(x + w * 0.34, card[3] - 36.)));
            }
        }
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::unique("bundled_test_geometry"), geometry));
        if visible.is_empty() {
            cv.text(
                (W / 2., 810.),
                Align2::CENTER_CENTER,
                27.,
                DIM,
                if instance.params().is_empty() {
                    tr("This plug-in has no settings.")
                } else {
                    tr("No plug-ins match")
                },
                false,
            );
        }
        cv.text(
            (75., 1190.),
            Align2::LEFT_CENTER,
            22.,
            DIM,
            "Drag to adjust · Shift for fine · Double-click to reset",
            false,
        );
        cv.text(
            (1765., 1190.),
            Align2::RIGHT_CENTER,
            22.,
            accent,
            &format!(
                "{} / {}  ·  PRO WAVE",
                visible.len(),
                instance.params().len()
            ),
            true,
        );
    });
    // Normalise only integrated controls, using precisely the engine's own selector mapping.
    for edit in &mut out.edits {
        if let Some(value) = instance.and_then(|i| i.bundled_canonical(edit.param, edit.value)) {
            edit.value = value;
        }
    }
    out
}

fn fit(cv: &Canvas, text: &str, size: f32, max: f32) -> f32 {
    (size * max / cv.width_of(text, size).max(max)).max(12.)
}
#[allow(clippy::too_many_arguments)]
fn button(
    ui: &mut Ui,
    cv: &Canvas,
    r: [f32; 4],
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    color: Color32,
    on: bool,
    enabled: bool,
) -> bool {
    let area = cv.r(r[0], r[1], r[2], r[3]);
    let resp = ui.interact(
        area,
        ui.scope_id().with(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    cv.fill(
        area,
        10.,
        if on {
            mix(DARK, color, 0.55)
        } else {
            mix(DARK, color, if resp.hovered() { 0.23 } else { 0.10 })
        },
    );
    cv.outline(
        area,
        10.,
        2.,
        if enabled {
            alpha(color, 180)
        } else {
            alpha(DIM, 70)
        },
    );
    cv.text(
        ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5),
        Align2::CENTER_CENTER,
        fit(cv, label, 28., r[2] - r[0] - 10.),
        if enabled { INK } else { DIM },
        label,
        true,
    );
    enabled && resp.clicked()
}
fn title(cv: &Canvas, label: &str, owner: &str, accent: Color32) {
    cv.text(
        (75., 53.),
        Align2::LEFT_CENTER,
        fit(cv, label, 55., 1130.),
        INK,
        label,
        true,
    );
    let chip = cv.r(1230., 28., 1480., 86.);
    cv.fill(chip, 18., DARK);
    cv.outline(chip, 18., 2., alpha(accent, 115));
    cv.text(
        (1355., 57.),
        Align2::CENTER_CENTER,
        fit(cv, owner, 24., 225.),
        accent,
        owner,
        true,
    );
}
fn chassis(cv: &Canvas, body: Color32, accent: Color32, face: Face) {
    let shell = cv.r(15., 15., W - 15., H - 15.);
    cv.fill(shell, 35., DARK);
    cv.halo(shell, 35., accent, 24);
    cv.outline(shell, 35., 4., mix(body, DIM, 0.55));
    cv.fill(cv.r(30., 28., W - 30., H - 28.), 24., body);
    for i in 0..=30 {
        let y = 32. + i as f32 * 4.;
        cv.line(
            (45., y),
            (W - 45., y),
            3.,
            alpha(accent, (14 - i / 3).max(0) as u8),
        );
    }
    cv.line((44., 205.), (W - 44., 205.), 3., alpha(accent, 130));
    cv.line((44., 1163.), (W - 44., 1163.), 2., alpha(accent, 95));
    if matches!(face, Face::Preamp | Face::Power | Face::Cabinet | Face::Nam) {
        for y in (240..=450).step_by(24) {
            for x in [45., W - 45.] {
                cv.line((x - 8., y as f32), (x + 8., y as f32), 7., DARK);
            }
        }
    }
    for (x, y) in [
        (45., 45.),
        (W - 45., 45.),
        (45., H - 45.),
        (W - 45., H - 45.),
    ] {
        cv.disc((x, y), 12., |a, _| {
            mix(DARK, DIM, (0.5 + 0.5 * a.cos()) * 0.7)
        });
        cv.line((x - 6., y + 4.), (x + 6., y - 4.), 2.5, DARK);
    }
}

fn art(cv: &Canvas, face: Face, color: Color32, identity: &str) {
    let display = cv.r(65., 230., 855., 505.);
    cv.fill(display, 20., DARK);
    cv.halo(display, 20., color, 30);
    cv.outline(display, 20., 3., alpha(color, 130));
    let g = cv.g.with_clip_rect(display);
    let cx = 460.;
    let cy = 365.;
    match face {
        Face::Preamp | Face::Power => {
            let count = if face == Face::Preamp { 3 } else { 4 };
            for i in 0..count {
                let x = 145. + 630. * (i as f32 + 0.5) / count as f32;
                let tube = cv.r(x - 50., cy - 91., x + 50., cy + 80.);
                cv.halo(tube, 35., ORANGE, 70);
                cv.fill(tube, 35., rgb(62, 34, 18));
                cv.outline(tube, 35., 3., GOLD);
                for n in 0..4 {
                    let x = x - 31. + n as f32 * 20.;
                    cv.line((x, cy - 68.), (x, cy + 55.), 6., alpha(GOLD, 170));
                }
                cv.fill(
                    cv.r(x - 58., cy + 55., x + 58., cy + 91.),
                    8.,
                    rgb(42, 43, 44),
                );
                cv.outline(cv.r(x - 58., cy + 55., x + 58., cy + 91.), 8., 2., DIM);
            }
        }
        Face::Cabinet => {
            cv.fill(cv.r(108., 255., 812., 480.), 14., rgb(41, 42, 40));
            for y in (263..480).step_by(13) {
                for x in (118..807).step_by(15) {
                    cv.dot((x as f32, y as f32), 2.1, alpha(DIM, 80));
                }
            }
            for x in [300., 620.] {
                cv.disc((x, cy), 99., |a, f| {
                    mix(
                        rgb(5, 9, 10),
                        rgb(70, 80, 74),
                        (0.5 + 0.5 * a.cos()) * (1. - f * 0.4),
                    )
                });
                cv.circle((x, cy), 96., 5., color);
                cv.circle((x, cy), 67., 3., DIM);
                cv.dot((x, cy), 30., DARK);
            }
        }
        Face::Nam => {
            // A capture network illustration, not audio activity.
            let layers = [[300., 370., 440.], [280., 335., 390.], [305., 365., 425.]];
            for layer in 0..2 {
                for a in layers[layer] {
                    for b in layers[layer + 1] {
                        cv.line(
                            (210. + layer as f32 * 250., a),
                            (460. + layer as f32 * 250., b),
                            2.,
                            alpha(color, 90),
                        );
                    }
                }
            }
            for (i, ys) in layers.into_iter().enumerate() {
                for y in ys {
                    cv.dot((210. + 250. * i as f32, y), 14., color);
                    cv.dot((210. + 250. * i as f32, y), 5., INK);
                }
            }
        }
        Face::Tone => {
            // An abstract analog equalizer face: not a response plot.
            for i in 0..7 {
                let x = 145. + i as f32 * 105.;
                cv.fill(cv.r(x - 13., 263., x + 13., 455.), 7., rgb(24, 41, 48));
                for j in 0..5 {
                    cv.line(
                        (x - 22., 272. + j as f32 * 42.),
                        (x - 12., 272. + j as f32 * 42.),
                        2.,
                        DIM,
                    );
                }
                let y = cy + ((i as f32 * 1.6).sin()) * 50.;
                cv.fill(cv.r(x - 30., y - 16., x + 30., y + 16.), 7., color);
                cv.line((x - 18., y), (x + 18., y), 3., INK);
            }
        }
        Face::Pedal | Face::Wah => {
            let body = cv.r(265., 253., 655., 480.);
            cv.fill(body, 28., mix(DARK, color, 0.28));
            cv.outline(body, 28., 4., color);
            if face == Face::Wah {
                for i in 0..9 {
                    cv.line(
                        (294., 276. + i as f32 * 17.),
                        (626., 276. + i as f32 * 17.),
                        7.,
                        alpha(color, 120),
                    );
                }
            } else {
                for x in [345., 460., 575.] {
                    cv.circle((x, 292.), 24., 4., color);
                    cv.dot((x, 292.), 15., DIM);
                }
                cv.disc((cx, 415.), 38., |a, f| {
                    mix(DARK, DIM, (0.5 + 0.5 * a.cos()) * (1. - 0.4 * f))
                });
                cv.circle((cx, 415.), 39., 3., color);
            }
        }
        Face::Modulation => {
            for (offset, ink) in [(0., color), (std::f32::consts::PI, CYAN)] {
                let points = (0..=100)
                    .map(|i| {
                        let t = i as f32 / 100.;
                        cv.p(
                            105. + t * 710.,
                            cy + 65. * (t * std::f32::consts::TAU * 1.7 + offset).sin(),
                        )
                    })
                    .collect();
                g.add(Shape::line(points, Stroke::new(4. * cv.k, ink)));
            }
        }
        Face::Delay => {
            // Impulse-and-echo schematic; it does not purport to represent the fitted delay.
            cv.line((115., 448.), (815., 448.), 3., DIM);
            for i in 0..6 {
                let x = 150. + i as f32 * 122.;
                let h = 155. * 0.69f32.powi(i);
                cv.line((x, 448.), (x, 448. - h), 5., color);
                cv.dot((x, 448. - h), 7., color);
            }
        }
        Face::Reverb => {
            // A chamber motif with reflections.
            for i in 1..=6 {
                cv.arc(
                    (cx, cy + 55.),
                    28. * i as f32,
                    -1.23,
                    1.23,
                    3.,
                    alpha(color, (150 - i * 15) as u8),
                );
            }
            cv.dot((cx, cy + 55.), 10., color);
        }
        Face::Dynamics => {
            let r = cv.r(160., 277., 760., 457.);
            for i in 0..=8 {
                let x = r.left() + r.width() * i as f32 / 8.;
                g.line_segment(
                    [Pos2::new(x, r.top()), Pos2::new(x, r.bottom())],
                    Stroke::new(cv.k, alpha(DIM, 70)),
                );
            }
            g.line_segment([r.left_bottom(), r.right_top()], Stroke::new(cv.k, DIM));
            g.add(Shape::line(
                vec![r.left_bottom(), cv.p(455., 368.), cv.p(760., 322.)],
                Stroke::new(4. * cv.k, color),
            ));
        }
        Face::Utility => {
            for (i, label) in ["IN", "PROCESS", "OUT"].iter().enumerate() {
                let x = 180. + 280. * i as f32;
                cv.fill(
                    cv.r(x - 100., cy - 42., x + 100., cy + 42.),
                    12.,
                    mix(DARK, color, 0.17),
                );
                cv.outline(cv.r(x - 100., cy - 42., x + 100., cy + 42.), 12., 3., color);
                cv.text((x, cy), Align2::CENTER_CENTER, 24., INK, label, true);
                if i < 2 {
                    cv.line((x + 100., cy), (x + 180., cy), 4., color);
                }
            }
        }
    }
    let subtitle = if face == Face::Nam {
        "MODEL CAPTURE · SCHEMATIC"
    } else if matches!(
        face,
        Face::Modulation | Face::Delay | Face::Reverb | Face::Dynamics | Face::Tone
    ) {
        "SIGNAL CONCEPT · SCHEMATIC"
    } else {
        "HARDWARE CONCEPT"
    };
    cv.text((82., 244.), Align2::LEFT_CENTER, 19., color, subtitle, true);
    cv.text(
        (836., 492.),
        Align2::RIGHT_CENTER,
        fit(cv, identity, 19., 720.),
        DIM,
        identity,
        true,
    );
}

fn group(name: &str) -> (u8, &'static str, Color32) {
    let n = name.to_ascii_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|k| n.contains(k));
    if has(&[
        "input", "drive", "gain", "boost", "level", "volume", "output", "master",
    ]) {
        (0, "LEVEL / GAIN", GOLD)
    } else if has(&[
        "bass", "mid", "treble", "tone", "freq", "filter", "cut", "reson", "bright", "eq", "band",
    ]) {
        (1, "TONE", CYAN)
    } else if has(&["rate", "speed", "depth", "phase", "lfo", "shape"]) {
        (2, "MODULATION", VIOLET)
    } else if has(&[
        "delay", "time", "tempo", "feedback", "decay", "length", "room", "damp",
    ]) {
        (3, "TIME / SPACE", BLUE)
    } else if has(&[
        "attack",
        "release",
        "ratio",
        "threshold",
        "limit",
        "compress",
        "sustain",
        "knee",
    ]) {
        (4, "DYNAMICS", ORANGE)
    } else if has(&["mix", "wet", "dry", "blend", "stereo", "width", "pan"]) {
        (5, "BLEND / FIELD", MINT)
    } else {
        (6, "MODEL / CONTROL", PINK)
    }
}
fn ordered_controls(instance: &Instance, search: &str) -> Vec<usize> {
    let query = search.trim().to_ascii_lowercase();
    let mut indices: Vec<_> = instance
        .params()
        .iter()
        .enumerate()
        .filter(|(_, p)| query.is_empty() || p.name.to_ascii_lowercase().contains(&query))
        .map(|(i, _)| i)
        .collect();
    indices.sort_by_key(|&i| (group(&instance.params()[i].name).0, i));
    indices
}
fn target(slot: usize, index: usize) -> AutoTarget {
    AutoTarget::Fx {
        slot: slot as u8,
        param: index as u8,
    }
}
fn editable(track: Option<&Track>, slot: usize, index: usize) -> bool {
    track
        .filter(|_| index < 256)
        .is_none_or(|t| crate::automation::editable(t, target(slot, index)))
}
fn shown(instance: &Instance, track: Option<&Track>, slot: usize, index: usize, beat: f64) -> f32 {
    track
        .filter(|_| index < 256)
        .map_or_else(
            || instance.param(index),
            |t| crate::automation::shown_value(t, target(slot, index), beat),
        )
        .clamp(0., 1.)
}
fn text_at(instance: &Instance, index: usize, value: f32) -> String {
    instance
        .bundled_text_at(index, value)
        .unwrap_or_else(|| instance.param_text(index))
}
fn readouts(
    cv: &Canvas,
    instance: &Instance,
    track: Option<&Track>,
    slot: usize,
    beat: f64,
    color: Color32,
) {
    let panel = cv.r(885., 230., 1775., 505.);
    cv.fill(panel, 20., DARK);
    cv.outline(panel, 20., 3., alpha(color, 130));
    cv.text(
        (915., 253.),
        Align2::LEFT_CENTER,
        21.,
        color,
        "CURRENT SETTINGS",
        true,
    );
    for (n, index) in ordered_controls(instance, "")
        .into_iter()
        .take(if instance.info().id == prowave_plugin_host::NAM_ID {
            2
        } else {
            4
        })
        .enumerate()
    {
        let y = 290. + n as f32 * 43.;
        let value = shown(instance, track, slot, index, beat);
        let text = text_at(instance, index, value);
        let label = &instance.params()[index].name;
        cv.text(
            (915., y),
            Align2::LEFT_CENTER,
            fit(cv, label, 24., 355.),
            INK,
            label,
            false,
        );
        cv.text(
            (1745., y),
            Align2::RIGHT_CENTER,
            fit(cv, &text, 25., 350.),
            color,
            &text,
            true,
        );
        cv.line((1300., y + 12.), (1480., y + 12.), 2., alpha(DIM, 45));
    }
}
fn control_center(c: [f32; 4]) -> (f32, f32, f32) {
    ((c[0] + c[2]) * 0.5, c[1] + 145., c[2] - c[0])
}

#[allow(clippy::too_many_arguments)]
fn control(
    ui: &mut Ui,
    cv: &Canvas,
    instance: &Instance,
    track: Option<&Track>,
    slot: usize,
    beat: f64,
    index: usize,
    card: [f32; 4],
    accent: Color32,
    edits: &mut Vec<Edit>,
) {
    let param = &instance.params()[index];
    let descriptor = instance.bundled_control(index).unwrap_or(BundledControl {
        style: ControlStyle::Continuous,
        min: 0.,
        max: 1.,
        logarithmic: false,
    });
    let value = shown(instance, track, slot, index, beat);
    let locked = !editable(track, slot, index);
    let automated = track
        .filter(|_| index < 256)
        .is_some_and(|t| !t.auto.lane(target(slot, index)).is_empty());
    let text = text_at(instance, index, value);
    paint_control(
        ui,
        cv,
        slot,
        index,
        card,
        accent,
        &param.name,
        param.default,
        descriptor.style,
        value,
        &text,
        locked,
        automated,
        |step| instance.bundled_step(index, value, step),
        edits,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_control(
    ui: &mut Ui,
    cv: &Canvas,
    slot: usize,
    index: usize,
    card: [f32; 4],
    accent: Color32,
    name: &str,
    default: f32,
    style: ControlStyle,
    value: f32,
    text: &str,
    locked: bool,
    automated: bool,
    step_value: impl Fn(i32) -> Option<f32>,
    edits: &mut Vec<Edit>,
) {
    let (x, y, w) = control_center(card);
    let (_, label, group_color) = group(name);
    let color = if locked {
        DIM
    } else {
        mix(accent, group_color, 0.55)
    };
    let cardr = cv.r(card[0], card[1], card[2], card[3]);
    cv.fill(cardr, 15., DARK);
    cv.outline(cardr, 15., 2., alpha(color, 125));
    cv.line(
        (card[0] + 14., card[1] + 8.),
        (card[2] - 14., card[1] + 8.),
        3.,
        color,
    );
    cv.text(
        (x, card[1] + 30.),
        Align2::CENTER_CENTER,
        fit(cv, label, 20., w - 18.),
        color,
        label,
        true,
    );
    cv.text(
        (x, card[1] + 63.),
        Align2::CENTER_CENTER,
        fit(cv, name, 24., w - 14.),
        INK,
        name,
        true,
    );
    let lcd = [card[0] + 12., card[3] - 61., card[2] - 12., card[3] - 14.];
    cv.fill(cv.r(lcd[0], lcd[1], lcd[2], lcd[3]), 8., rgb(12, 26, 32));
    cv.outline(
        cv.r(lcd[0], lcd[1], lcd[2], lcd[3]),
        8.,
        1.5,
        alpha(color, 105),
    );
    cv.text(
        (x, card[3] - 37.),
        Align2::CENTER_CENTER,
        fit(
            cv,
            text,
            26.,
            w * if style == ControlStyle::Stepped {
                0.54
            } else {
                0.86
            },
        ),
        color,
        text,
        true,
    );
    if automated {
        cv.dot((card[2] - 19., card[1] + 31.), 6., color);
    }
    if style == ControlStyle::Switch {
        let on = value >= 0.5;
        let area = [x - w * 0.31, y - 32., x + w * 0.31, y + 32.];
        if button(
            ui,
            cv,
            area,
            ("bundle_switch", slot, index),
            if on { tr("On") } else { tr("Off") },
            color,
            on,
            !locked,
        ) {
            edits.push(Edit {
                param: index,
                value: if on { 0.0 } else { 1.0 },
                ended: true,
            });
        }
        return;
    }
    let r = (w * 0.23).clamp(28., 67.);
    let c = (x, y);
    cv.dot((x, y + 5.), r + 9., DARK);
    for j in 0..=16 {
        let a = panel::lit_to(j as f32 / 16.);
        let at = |rad| (x + a.sin() * rad, y - a.cos() * rad);
        cv.line(
            at(r + 13.),
            at(r + if j % 4 == 0 { 21. } else { 17. }),
            2.,
            DIM,
        );
    }
    cv.arc(
        c,
        r + 8.,
        panel::lit_to(0.),
        panel::lit_to(1.),
        5.,
        mix(DARK, DIM, 0.23),
    );
    cv.arc(
        c,
        r + 8.,
        panel::lit_to(0.),
        panel::lit_to(value),
        7.,
        color,
    );
    cv.disc(c, r, |a, f| {
        mix(
            DARK,
            mix(color, DIM, 0.72),
            (0.5 + 0.5 * a.cos()) * (1. - 0.38 * f),
        )
    });
    cv.circle(c, r * 0.83, 2., alpha(DIM, 130));
    let a = panel::lit_to(value);
    cv.line(
        (x + a.sin() * r * 0.48, y - a.cos() * r * 0.48),
        (x + a.sin() * r * 0.88, y - a.cos() * r * 0.88),
        5.,
        color,
    );
    // Disabled controls remain visually informative but cannot emit a parameter change.
    if locked {
        return;
    }
    let id = ui.scope_id().with(("bundle_knob", slot, index));
    let response = ui.interact(
        Rect::from_center_size(cv.p(x, y), vec2(2.4 * r, 2.4 * r) * cv.k),
        id,
        Sense::click_and_drag(),
    );
    let raw_id = id.with("raw");
    if response.drag_started() {
        ui.data_mut(|d| d.insert_temp(raw_id, value));
    }
    if response.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) {
            0.0012
        } else {
            0.006
        };
        let raw = ui.data(|d| d.get_temp::<f32>(raw_id)).unwrap_or(value);
        let raw = (raw - response.drag_delta().y * fine).clamp(0., 1.);
        ui.data_mut(|d| d.insert_temp(raw_id, raw));
        edits.push(Edit {
            param: index,
            value: raw,
            ended: false,
        });
    } else if response.drag_stopped() {
        edits.push(Edit {
            param: index,
            value,
            ended: true,
        });
    } else if response.double_clicked() {
        edits.push(Edit {
            param: index,
            value: default,
            ended: true,
        });
    } else if response.hovered() {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel != 0.0 {
            let next = if style == ControlStyle::Stepped {
                step_value(wheel.signum() as i32).unwrap_or(value)
            } else {
                (value
                    + wheel.signum()
                        * if ui.input(|i| i.modifiers.shift) {
                            0.002
                        } else {
                            0.01
                        })
                .clamp(0., 1.)
            };
            edits.push(Edit {
                param: index,
                value: next,
                ended: true,
            });
        }
    }
    if style == ControlStyle::Stepped {
        for (dx, label, step) in [(-w * 0.34, "−", -1), (w * 0.34, "+", 1)] {
            let r = [x + dx - 20., card[3] - 54., x + dx + 20., card[3] - 18.];
            if button(
                ui,
                cv,
                r,
                ("bundle_step", slot, index, step),
                label,
                color,
                false,
                true,
            ) {
                if let Some(next) = step_value(step) {
                    edits.push(Edit {
                        param: index,
                        value: next,
                        ended: true,
                    });
                }
            }
        }
    }
}

/// Standard LADSPA has no vendor editor. Render its real ports in the hardware wrapper,
/// with exact toggle/integer/log steps rather than guessing from the plug-in's name.
pub(crate) fn ladspa_window(
    ctx: &egui::Context,
    insert: crate::model::Insert,
    track: Option<&Track>,
    slot: usize,
    beat: f64,
    owner: &str,
    search: &mut String,
) -> (crate::model::Insert, Vec<Edit>, bool) {
    let info = insert.plugin.and_then(crate::plugins::info);
    let mut edited = insert;
    let mut edits = Vec::new();
    let mut open = true;
    let label = insert.label();
    let color = MINT;
    let state_id = Id::unique(("ladspa_page", slot, label.as_str()));
    panel::window(
        ctx,
        "ladspa_hardware",
        label.clone(),
        vec2(W, H),
        |ui, cv| {
            chassis(cv, rgb(27, 41, 39), color, Face::Utility);
            title(cv, &label, owner, color);
            if button(
                ui,
                cv,
                [1510., 25., 1692., 88.],
                ("ladspa_bypass", slot),
                tr("Bypass"),
                color,
                edited.bypass,
                true,
            ) {
                edited.bypass = !edited.bypass;
            }
            if button(
                ui,
                cv,
                [1720., 25., 1795., 88.],
                ("ladspa_close", slot),
                "×",
                color,
                false,
                true,
            ) {
                open = false;
            }
            cv.text(
                (75., 140.),
                Align2::LEFT_CENTER,
                24.,
                color,
                "LADSPA CONTROLS",
                true,
            );
            let Some(info) = &info else {
                art(cv, Face::Utility, color, "LADSPA");
                cv.text(
                    (920., 810.),
                    Align2::CENTER_CENTER,
                    27.,
                    DIM,
                    tr("This plug-in is not on this computer; the sound passes through."),
                    false,
                );
                return;
            };
            cv.text(
                (75., 176.),
                Align2::LEFT_CENTER,
                fit(cv, &info.maker, 21., 630.),
                DIM,
                &info.maker,
                false,
            );
            let query_before = search.clone();
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(cv.r(735., 113., 1250., 177.)),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(search)
                            .hint_text(tr("Search"))
                            .desired_width(510. * cv.k),
                    );
                },
            );
            let query = search.trim().to_ascii_lowercase();
            let mut rows: Vec<_> = info
                .controls
                .iter()
                .enumerate()
                .filter(|(_, c)| query.is_empty() || c.name.to_ascii_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect();
            rows.sort_by_key(|&i| (group(&info.controls[i].name).0, i));
            let pages = rows.len().max(1).div_ceil(PAGE);
            let mut page = ui
                .data(|d| d.get_temp::<usize>(state_id))
                .unwrap_or(0)
                .min(pages - 1);
            if *search != query_before {
                page = 0;
            }
            if button(
                ui,
                cv,
                [1280., 115., 1348., 173.],
                ("ladspa_prev", slot),
                "‹",
                color,
                false,
                page > 0,
            ) {
                page -= 1;
            }
            cv.text(
                (1418., 144.),
                Align2::CENTER_CENTER,
                24.,
                INK,
                &format!("{} / {}", page + 1, pages),
                true,
            );
            if button(
                ui,
                cv,
                [1488., 115., 1556., 173.],
                ("ladspa_next", slot),
                "›",
                color,
                false,
                page + 1 < pages,
            ) {
                page += 1;
            }
            ui.data_mut(|d| d.insert_temp(state_id, page));
            if button(
                ui,
                cv,
                [1580., 115., 1790., 173.],
                ("ladspa_reset", slot),
                tr("Reset"),
                color,
                false,
                true,
            ) {
                for (i, c) in info.controls.iter().enumerate() {
                    if editable(track, slot, i) {
                        edits.push(Edit {
                            param: i,
                            value: c.to_norm(c.default),
                            ended: true,
                        });
                    }
                }
            }
            art(cv, Face::Utility, color, &info.label);
            let panel = cv.r(885., 230., 1775., 505.);
            cv.fill(panel, 20., DARK);
            cv.outline(panel, 20., 3., alpha(color, 130));
            cv.text(
                (1330., 310.),
                Align2::CENTER_CENTER,
                38.,
                color,
                "LADSPA",
                true,
            );
            cv.text(
                (1330., 375.),
                Align2::CENTER_CENTER,
                26.,
                INK,
                &format!(
                    "{} controls · {} in / {} out",
                    info.controls.len(),
                    info.audio_in,
                    info.audio_out
                ),
                true,
            );
            cv.text(
                (1330., 440.),
                Align2::CENTER_CENTER,
                22.,
                DIM,
                &info.maker,
                false,
            );
            let visible = &rows[(page * PAGE).min(rows.len())..((page + 1) * PAGE).min(rows.len())];
            let cols = visible.len().clamp(1, 6);
            let cw = 1720. / cols as f32;
            let ch = 305.;
            for (i, &index) in visible.iter().enumerate() {
                let c = &info.controls[index];
                let value = track
                    .and_then(|t| t.auto.played(target(slot, index), beat))
                    .unwrap_or(insert.params[index]);
                let locked = !editable(track, slot, index);
                let automated = track.is_some_and(|t| !t.auto.lane(target(slot, index)).is_empty());
                let style = if c.toggled {
                    ControlStyle::Switch
                } else if c.integer {
                    ControlStyle::Stepped
                } else {
                    ControlStyle::Continuous
                };
                let text = c.text(c.at_norm(value));
                let x = 60. + (i % cols) as f32 * cw;
                let y = 535. + (i / cols) as f32 * (ch + 20.);
                let card = [x + 7., y, x + cw - 7., y + ch];
                paint_control(
                    ui,
                    cv,
                    slot,
                    index,
                    card,
                    color,
                    &c.name,
                    c.to_norm(c.default),
                    style,
                    value,
                    &text,
                    locked,
                    automated,
                    |step| Some(c.to_norm(c.at_norm(value) + step as f32)),
                    &mut edits,
                );
            }
            if visible.is_empty() {
                cv.text(
                    (920., 810.),
                    Align2::CENTER_CENTER,
                    27.,
                    DIM,
                    if info.controls.is_empty() {
                        tr("This plug-in has no settings.")
                    } else {
                        tr("No plug-ins match")
                    },
                    false,
                );
            }
            cv.text(
                (75., 1190.),
                Align2::LEFT_CENTER,
                22.,
                DIM,
                "Drag to adjust · Shift for fine · Double-click to reset",
                false,
            );
            cv.text(
                (1765., 1190.),
                Align2::RIGHT_CENTER,
                22.,
                color,
                &format!("{} / {}  ·  PRO WAVE", visible.len(), info.controls.len()),
                true,
            );
        },
    );
    if let Some(info) = &info {
        for edit in &mut edits {
            if let Some(c) = info.controls.get(edit.param) {
                edit.value = c.to_norm(c.at_norm(edit.value));
            }
        }
    }
    (edited, edits, open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mixer::Meters,
        model::{AutoMode, Insert, Project},
        ui_test::Harness,
        UiState,
    };

    #[test]
    fn all_bundled_hardware_panels_render_real_metadata_without_mutating_controls() {
        let catalog = prowave_plugin_host::bundled_effects();
        assert_eq!(catalog.len(), 113);
        let mut seen = Vec::new();
        // One local instance at a time; the test does not populate the production global rack.
        let mut h = Harness::new(1100., 800.);
        for info in catalog {
            let instance = prowave_plugin_host::load(&info, 48000., 256).unwrap();
            let before: Vec<_> = (0..instance.params().len())
                .map(|i| instance.param(i))
                .collect();
            for i in 0..instance.params().len() {
                assert!(
                    instance.bundled_control(i).is_some(),
                    "{} param {i}",
                    info.name
                );
            }
            let mut rows = ordered_controls(&instance, "");
            rows.sort_unstable();
            assert_eq!(rows, (0..instance.params().len()).collect::<Vec<_>>());
            let mut search = String::new();
            for _ in 0..2 {
                h.frame(vec![], |ui| {
                    let result = window(
                        ui.ctx(),
                        &info,
                        0,
                        "Test",
                        false,
                        false,
                        Some(&instance),
                        None,
                        &mut search,
                        None,
                        0,
                        0.,
                    );
                    assert!(result.open);
                    assert!(result.edits.is_empty());
                });
            }
            assert_eq!(
                before,
                (0..instance.params().len())
                    .map(|i| instance.param(i))
                    .collect::<Vec<_>>()
            );
            let face = Face::of(&info);
            if !seen.contains(&face) {
                seen.push(face);
            }
        }
        assert_eq!(seen.len(), 12);
    }

    fn actual(id: &str) -> (Project, UiState, Instance) {
        let info = prowave_plugin_host::bundled_effects()
            .into_iter()
            .find(|i| i.id == id)
            .unwrap();
        let plugin = crate::hosted_plugins::add(&info, None);
        let _fx = crate::hosted_plugins::fx(plugin, false, 48000.);
        let instance = crate::hosted_plugins::instance(plugin).unwrap();
        let mut p = Project::empty();
        p.tracks[0].inserts = vec![Insert::new_hosted(plugin)];
        let mut s = UiState::new();
        s.mixer.fx_window = Some((0, 0));
        (p, s, instance)
    }
    fn geometry(h: &Harness, index: usize) -> (Pos2, Pos2) {
        let entries = h
            .ctx
            .data(|d| d.get_temp::<Vec<(usize, Pos2, Pos2)>>(Id::unique("bundled_test_geometry")))
            .unwrap();
        let (_, knob, plus) = entries.into_iter().find(|(i, _, _)| *i == index).unwrap();
        (knob, plus)
    }
    #[test]
    fn actual_nam_normalize_is_a_switch_and_read_automation_locks_it() {
        let (mut p, mut s, instance) = actual(prowave_plugin_host::NAM_ID);
        assert_eq!(
            instance.bundled_control(2).unwrap().style,
            ControlStyle::Switch
        );
        let m = Meters::default();
        let mut h = Harness::new(1200., 800.);
        h.settle(|ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        let (switch, _) = geometry(&h, 2);
        assert_eq!(instance.param(2), 1.);
        h.click(switch, |ui| {
            crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m)
        });
        assert_eq!(instance.param(2), 0.);
        let t = target(0, 2);
        p.tracks[0].auto.mode = AutoMode::Read;
        p.tracks[0].auto.set_point(t, 0., 0.);
        h.click(switch, |ui| {
            crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m)
        });
        assert_eq!(instance.param(2), 0.);
        assert_eq!(p.tracks[0].auto.lane(t).len(), 1);
    }
    #[test]
    fn actual_cabinet_selector_steps_one_real_cabinet_and_preserves_level() {
        let (mut p, mut s, instance) = actual("gx:cabinet");
        assert_eq!(
            instance.bundled_control(0).unwrap().style,
            ControlStyle::Stepped
        );
        let before = instance.param(0);
        let level = instance.param(1);
        let expected = instance.bundled_step(0, before, 1).unwrap();
        let text = instance.bundled_text_at(0, expected).unwrap();
        assert_ne!(instance.param_text(0), text);
        let m = Meters::default();
        let mut h = Harness::new(1200., 800.);
        h.settle(|ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        let (_, plus) = geometry(&h, 0);
        h.click(plus, |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        assert!((instance.param(0) - expected).abs() < 1e-6);
        assert_eq!(instance.param_text(0), text);
        assert_eq!(instance.param(1), level);
    }
    #[test]
    fn actual_guitarix_continuous_dial_moves_original_parameter() {
        let (mut p, mut s, instance) = actual("gx:chorus");
        let index = (0..instance.params().len())
            .find(|&i| instance.bundled_control(i).unwrap().style == ControlStyle::Continuous)
            .unwrap();
        let before = instance.param(index);
        let m = Meters::default();
        let mut h = Harness::new(1200., 800.);
        h.settle(|ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m));
        let (knob, _) = geometry(&h, index);
        let dy = if before > 0.5 { 40.0 } else { -40.0 };
        h.drag(
            &[knob, knob + vec2(0., dy * 0.5), knob + vec2(0., dy)],
            egui::PointerButton::Primary,
            |ui| crate::fx_ui::show(ui.ctx(), &mut p, &mut s, &m),
        );
        assert_ne!(instance.param(index), before);
    }
}
