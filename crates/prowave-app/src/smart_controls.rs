//! Smart Controls: a hardware-style consolidated control surface for the selected
//! channel. It uses the project's real automation targets and instrument parameters directly,
//! rather than storing a second copy of their values.
use crate::{
    automation,
    i18n::tr,
    model::{AutoMode, AutoTarget, Project, Track, TrackKind},
};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui,
};
use prowave_engine::{FxKind, ParamInfo};

const PANEL: Color32 = Color32::from_rgb(38, 38, 41);
const FACE: Color32 = Color32::from_rgb(51, 51, 54);
const BLACK: Color32 = Color32::from_rgb(25, 25, 27);
const EDGE: Color32 = Color32::from_rgb(77, 77, 80);
const TEXT: Color32 = Color32::from_rgb(233, 239, 244);
const DIM: Color32 = Color32::from_rgb(153, 165, 176);
const BLUE: Color32 = Color32::from_rgb(116, 179, 199);
const GOLD: Color32 = Color32::from_rgb(220, 158, 95);
const GREEN: Color32 = Color32::from_rgb(133, 216, 177);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Control {
    Auto(AutoTarget),
    Piano(usize),
    Sampler(usize),
    Mapped(usize),
}

#[derive(Clone, Copy)]
struct Dial {
    target: Control,
    info: ParamInfo,
    kind: Option<FxKind>,
    value: f32,
    locked: bool,
    automated: bool,
}

impl Dial {
    fn auto(
        t: &Track,
        target: AutoTarget,
        beat: f64,
        info: ParamInfo,
        kind: Option<FxKind>,
    ) -> Self {
        let v = automation::shown_value(t, target, beat);
        Self {
            target: Control::Auto(target),
            info,
            kind,
            value: if kind.is_some() { info.from_norm(v) } else { v },
            locked: !automation::editable(t, target),
            automated: !t.auto.lane(target).is_empty(),
        }
    }

    fn text(self, value: f32) -> String {
        if let Some(kind) = self.kind {
            crate::fx_ui::param_text(kind, &self.info, value)
        } else if self.target == Control::Auto(AutoTarget::Pan) {
            if value.abs() < 0.005 {
                "C".into()
            } else {
                format!(
                    "{} {:02.0}",
                    if value < 0.0 { "L" } else { "R" },
                    value.abs() * 100.0
                )
            }
        } else if self.info.unit == "%" {
            format!("{:.0}%", value * 100.0)
        } else if self.info.unit.is_empty() {
            format!("{value:.2}")
        } else {
            format!("{value:.1} {}", self.info.unit)
        }
    }
}

fn info(name: &'static str, min: f32, max: f32, default: f32, unit: &'static str) -> ParamInfo {
    ParamInfo {
        name,
        min,
        max,
        default,
        unit,
        log: false,
    }
}

fn supported(t: &Track) -> bool {
    matches!(
        t.kind,
        TrackKind::Instrument
            | TrackKind::Audio
            | TrackKind::Drummer
            | TrackKind::Bus
            | TrackKind::Aux
    )
}

/// Each dial has a real, editable parameter. This respects mixer group volume/pan settings
/// as well as automation. The existing project history records the completed pointer gesture.
fn apply(p: &mut Project, ti: usize, target: Control, value: f32, released: bool) {
    if !value.is_finite() || !p.tracks.get(ti).is_some_and(supported) {
        return;
    }
    match target {
        Control::Mapped(index) => {
            let t = &p.tracks[ti];
            let Some(m) = t.auto.smart_controls.get(index) else {
                return;
            };
            let bindings = resolved_targets(t, m);
            let values: Vec<_> = bindings
                .iter()
                .filter_map(|(target, binding)| {
                    let spec = target_spec(t, *target)?;
                    let norm = (binding.min + (binding.max - binding.min) * value.clamp(0., 1.))
                        .clamp(0., 1.);
                    Some((*target, spec.from_norm(norm)))
                })
                .collect();
            if let [(target, value)] = values.as_slice() {
                apply(p, ti, Control::Auto(*target), *value, released);
            } else if !values.is_empty() {
                apply_macro(p, ti, &values, released);
            }
        }
        Control::Auto(target) => {
            if !automation::editable(&p.tracks[ti], target) {
                return;
            }
            let mates = match target {
                AutoTarget::Volume => p.group_mates(ti, |g| g.volume),
                AutoTarget::Pan => p.group_mates(ti, |g| g.pan),
                _ => vec![],
            };
            let beat = p.position_beats;
            let playing = p.playing;
            let delta = value - automation::shown_value(&p.tracks[ti], target, beat);
            let t = &mut p.tracks[ti];
            if t.auto.mode == AutoMode::Write {
                t.auto.shown = target;
            }
            automation::moved(t, target, value);
            if released {
                automation::released(t, target, beat, playing);
            }
            for j in mates {
                let t = &mut p.tracks[j];
                if !automation::editable(t, target) {
                    continue;
                }
                let next = match target {
                    AutoTarget::Volume => t.volume_db + delta,
                    AutoTarget::Pan => t.pan + delta,
                    _ => continue,
                };
                if t.auto.mode == AutoMode::Write {
                    t.auto.shown = target;
                }
                automation::moved(t, target, next);
                if released {
                    automation::released(t, target, beat, playing);
                }
            }
        }
        Control::Piano(i) => {
            if let Some((piano, d)) = p.tracks[ti]
                .epiano
                .as_mut()
                .zip(prowave_engine::epiano::DIALS.get(i))
            {
                piano.params[i] = value.clamp(d.min, d.max);
            }
        }
        Control::Sampler(i) => {
            if let Some((sampler, d)) = p.tracks[ti]
                .sampler
                .as_mut()
                .zip(prowave_engine::sampler::DIALS.get(i))
            {
                sampler.params[i] = value.clamp(d.min, d.max);
            }
        }
    }
}

/// A real value arc, knurled rotary cap, and recessed digital readout. The dot on each
/// control indicates existing automation; Read locks the control rather than editing its lane.
fn knob(
    ui: &mut Ui,
    dial: Dial,
    accent: Color32,
    mapped_name: Option<&str>,
) -> (Rect, Option<(f32, bool)>) {
    let (r, resp) = ui.allocate_exact_size(vec2(106., 110.), Sense::click_and_drag());
    let g = ui.painter_at(r);
    let center = pos2(r.center().x, r.top() + 47.);
    let norm = dial.info.to_norm(dial.value);
    let bezel = r.shrink(2.);
    g.rect_filled(bezel, 7., PANEL);
    g.rect_stroke(
        bezel,
        7.,
        Stroke::new(
            1.,
            if resp.hovered() && !dial.locked {
                accent.linear_multiply(0.65)
            } else {
                EDGE
            },
        ),
        StrokeKind::Inside,
    );
    g.line_segment(
        [
            pos2(bezel.left() + 8., bezel.top() + 1.),
            pos2(bezel.right() - 8., bezel.top() + 1.),
        ],
        Stroke::new(1., Color32::from_rgb(68, 86, 106)),
    );
    let arc_point = |n: f32, radius: f32| {
        let angle = (-225. + n * 270.).to_radians();
        center + vec2(angle.cos(), angle.sin()) * radius
    };
    for i in 0..=20 {
        let n = i as f32 / 20.;
        g.line_segment(
            [
                arc_point(n, 29.),
                arc_point(n, if i % 5 == 0 { 33. } else { 31. }),
            ],
            Stroke::new(
                1.0,
                if n <= norm && !dial.locked {
                    accent
                } else {
                    EDGE
                },
            ),
        );
    }
    let arc: Vec<_> = (0..=40)
        .map(|i| arc_point(norm * i as f32 / 40., 26.))
        .collect();
    if norm > 0.001 {
        g.add(egui::Shape::line(
            arc,
            Stroke::new(2.4, if dial.locked { DIM } else { accent }),
        ));
    }
    g.circle_filled(center + vec2(0., 2.), 25., Color32::BLACK);
    g.circle_stroke(
        center,
        25.,
        Stroke::new(1., Color32::from_rgb(84, 101, 121)),
    );
    g.circle_filled(center, 23., EDGE);
    for i in 0..32 {
        let a = i as f32 * std::f32::consts::TAU / 32.;
        let d = vec2(a.cos(), a.sin());
        g.line_segment(
            [center + d * 20., center + d * 23.],
            Stroke::new(1.2, BLACK),
        );
    }
    g.circle_filled(center, 19.5, BLACK);
    for i in 0..9 {
        g.circle_filled(
            center + vec2(-0.3, -0.5) * i as f32,
            18.5 - i as f32 * 0.9,
            Color32::from_rgb(48 + i * 4, 56 + i * 4, 69 + i * 4),
        );
    }
    let pointer = arc_point(norm, 16.);
    g.line_segment(
        [center + (pointer - center) * 0.45, pointer],
        Stroke::new(2.8, if dial.locked { DIM } else { TEXT }),
    );
    if dial.automated {
        g.circle_filled(
            pos2(r.right() - 9., r.top() + 9.),
            3.,
            if dial.locked { GOLD } else { GREEN },
        );
    }
    let label = crate::mixer::elide(
        &g,
        mapped_name.unwrap_or_else(|| {
            if matches!(dial.target, Control::Mapped(_)) {
                tr("Mapped Control")
            } else {
                tr(dial.info.name)
            }
        }),
        &FontId::proportional(11.),
        r.width() - 15.,
    );
    g.text(
        pos2(r.center().x, r.top() + 3.),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(11.),
        if dial.locked { DIM } else { TEXT },
    );
    let screen = Rect::from_min_size(
        pos2(r.left() + 6., r.bottom() - 27.),
        vec2(r.width() - 12., 22.),
    );
    g.rect_filled(screen, 3., BLACK);
    g.rect_stroke(screen, 3., Stroke::new(1., EDGE), StrokeKind::Inside);

    let mut edit = None;
    if !dial.locked {
        if resp.dragged() {
            let delta = ui.input(|i| i.pointer.delta().y);
            let fine = ui.input(|i| i.modifiers.shift);
            let n = (norm - delta * if fine { 0.0012 } else { 0.006 }).clamp(0., 1.);
            edit = Some((dial.info.from_norm(n), false));
        } else if resp.drag_stopped() {
            edit = Some((dial.value, true));
        } else if resp.double_clicked() {
            edit = Some((dial.info.default, true));
        }
    }
    let value = edit.map_or(dial.value, |e| e.0);
    let value_text = crate::mixer::elide(
        &g,
        &dial.text(value),
        &FontId::monospace(11.),
        screen.width() - 6.,
    );
    g.text(
        screen.center(),
        Align2::CENTER_CENTER,
        value_text,
        FontId::monospace(11.),
        if dial.locked { DIM } else { accent },
    );
    resp.on_hover_text(format!(
        "{} · {}",
        mapped_name.unwrap_or_else(|| if matches!(dial.target, Control::Mapped(_)) {
            tr("Mapped Control")
        } else {
            tr(dial.info.name)
        }),
        if dial.locked {
            tr("Automated")
        } else {
            tr("Double-click to reset")
        }
    ));
    (r, edit)
}

fn section(
    ui: &mut Ui,
    p: &mut Project,
    ti: usize,
    title: &str,
    accent: Color32,
    dials: &[Dial],
    locations: &mut Vec<(Control, Rect)>,
) {
    Frame::new()
        .fill(FACE)
        .stroke(Stroke::new(1., EDGE))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
            let g = ui.painter();
            for x in [r.left() + 5., r.right() - 5.] {
                let c = pos2(x, r.center().y);
                g.circle_filled(c, 3.8, BLACK);
                g.circle_stroke(c, 4., Stroke::new(0.7, EDGE));
                g.line_segment([c - vec2(2., 2.), c + vec2(2., 2.)], Stroke::new(1., DIM));
            }
            g.text(
                pos2(r.left() + 16., r.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(14.),
                accent,
            );
            ui.horizontal_wrapped(|ui| {
                for &dial in dials {
                    let (r, change) = ui
                        .push_id(format!("{:?}", dial.target), |ui| {
                            knob(ui, dial, accent, None)
                        })
                        .inner;
                    locations.push((dial.target, r));
                    if let Some((value, ended)) = change {
                        apply(p, ti, dial.target, value, ended);
                    }
                }
            });
        });
    ui.add_space(5.);
}

fn apply_macro(p: &mut Project, ti: usize, values: &[(AutoTarget, f32)], released: bool) {
    let beat = p.position_beats;
    let playing = p.playing;
    let mut tracks = std::collections::BTreeMap::<usize, Vec<(AutoTarget, f32)>>::new();
    for &(target, value) in values {
        if !automation::editable(&p.tracks[ti], target) {
            continue;
        }
        tracks.entry(ti).or_default().push((target, value));
        let mates = match target {
            AutoTarget::Volume => p.group_mates(ti, |g| g.volume),
            AutoTarget::Pan => p.group_mates(ti, |g| g.pan),
            _ => vec![],
        };
        let delta = value - automation::shown_value(&p.tracks[ti], target, beat);
        for j in mates {
            let t = &p.tracks[j];
            if automation::editable(t, target) {
                let next = match target {
                    AutoTarget::Volume => t.volume_db + delta,
                    AutoTarget::Pan => t.pan + delta,
                    _ => continue,
                };
                tracks.entry(j).or_default().push((target, next));
            }
        }
    }
    for (j, targets) in tracks {
        automation::moved_many(&mut p.tracks[j], &targets, beat, playing, released);
    }
}

type Mapping = prowave_project::SmartControlDoc;
type Binding = prowave_project::SmartControlTargetDoc;
const MAX_MAPPINGS: usize = 16;

fn target_spec(t: &Track, target: AutoTarget) -> Option<ParamInfo> {
    match target {
        AutoTarget::Volume => Some(info("Volume", -60., 6., 0., "dB")),
        AutoTarget::Pan => Some(info("Pan", -1., 1., 0., "")),
        AutoTarget::Send { slot } => t
            .sends
            .get(slot as usize)
            .filter(|s| s.bus.is_some())
            .map(|_| info("Level", 0., 1., 0., "%")),
        AutoTarget::Instrument { param } => t
            .vst3_instrument
            .as_ref()
            .and_then(|i| i.parameter_info.get(param as usize))
            .map(|(_, value)| info("Parameter", 0., 1., *value as f32 / 1_000_000., "%")),
        AutoTarget::Fx { slot, param } => {
            let ins = t.inserts.get(slot as usize)?;
            if ins.hosted != 0 || ins.plugin.is_some() || ins.kind == FxKind::Plugin {
                return None;
            }
            ins.kind.params().get(param as usize).copied()
        }
    }
}

fn signature(t: &Track, target: AutoTarget) -> String {
    match target {
        AutoTarget::Volume | AutoTarget::Pan => String::new(),
        AutoTarget::Instrument { .. } => t
            .vst3_instrument
            .as_ref()
            .map(|i| i.mapping_signature())
            .unwrap_or_default(),
        AutoTarget::Fx { slot, .. } => t
            .inserts
            .get(slot as usize)
            .map(|ins| ins.kind.name().to_owned())
            .unwrap_or_default(),
        AutoTarget::Send { slot } => t
            .sends
            .get(slot as usize)
            .and_then(|s| s.bus)
            .map(|bus| bus.to_string())
            .unwrap_or_default(),
    }
}

fn binding_target(t: &Track, m: &Binding) -> Option<AutoTarget> {
    let target = match m.target.as_str() {
        "volume" => AutoTarget::Volume,
        "pan" => AutoTarget::Pan,
        "send" => AutoTarget::Send { slot: m.slot },
        "instrument" => AutoTarget::Instrument { param: m.param },
        "fx" => AutoTarget::Fx {
            slot: m.slot,
            param: m.param,
        },
        _ => return None,
    };
    (target_spec(t, target).is_some() && signature(t, target) == m.signature).then_some(target)
}

fn assign_binding(t: &Track, m: &mut Binding, target: AutoTarget) {
    let (kind, slot, param) = match target {
        AutoTarget::Volume => ("volume", 0, 0),
        AutoTarget::Pan => ("pan", 0, 0),
        AutoTarget::Send { slot } => ("send", slot, 0),
        AutoTarget::Instrument { param } => ("instrument", 0, param),
        AutoTarget::Fx { slot, param } => ("fx", slot, param),
    };
    m.target = kind.into();
    m.slot = slot;
    m.param = param;
    m.signature = signature(t, target);
}

fn mapped_target(t: &Track, m: &Mapping) -> Option<AutoTarget> {
    binding_target(t, &m.primary())
}

fn assign(t: &Track, m: &mut Mapping, target: AutoTarget) {
    let mut primary = m.primary();
    assign_binding(t, &mut primary, target);
    m.set_primary(primary);
}

fn resolved_targets(t: &Track, m: &Mapping) -> Vec<(AutoTarget, Binding)> {
    let mut out = Vec::new();
    for binding in std::iter::once(m.primary()).chain(
        m.additional_targets
            .iter()
            .take(Mapping::MAX_TARGETS - 1)
            .cloned(),
    ) {
        if let Some(target) = binding_target(t, &binding) {
            if binding.valid() && !out.iter().any(|(old, _)| *old == target) {
                out.push((target, binding));
            }
        }
    }
    out
}

fn targets(t: &Track) -> Vec<AutoTarget> {
    let mut out = vec![AutoTarget::Volume, AutoTarget::Pan];
    if let Some(i) = t.vst3_instrument.as_ref() {
        out.extend(
            (0..i.parameter_info.len().min(128))
                .map(|param| AutoTarget::Instrument { param: param as u8 }),
        );
    }
    for (slot, s) in t.sends.iter().enumerate() {
        if s.bus.is_some() {
            out.push(AutoTarget::Send { slot: slot as u8 });
        }
    }
    for (slot, i) in t.inserts.iter().enumerate() {
        if i.hosted == 0 && i.plugin.is_none() && i.kind != FxKind::Plugin {
            out.extend((0..i.kind.params().len()).map(|param| AutoTarget::Fx {
                slot: slot as u8,
                param: param as u8,
            }));
        }
    }
    out
}
fn target_label(t: &Track, target: AutoTarget) -> String {
    match target {
        AutoTarget::Instrument { .. } => crate::automation::lane_label(t, target),
        AutoTarget::Fx { slot, param } => format!(
            "{:02} · {} · {}",
            slot + 1,
            t.inserts[slot as usize].kind.name(),
            tr(t.inserts[slot as usize].kind.params()[param as usize].name)
        ),
        AutoTarget::Send { slot } => format!(
            "{} {}",
            tr("Bus"),
            t.sends[slot as usize].bus.unwrap_or_default()
        ),
        _ => target_spec(t, target)
            .map(|s| tr(s.name).to_string())
            .unwrap_or_default(),
    }
}

fn mapped_dial(t: &Track, index: usize, beat: f64) -> Option<Dial> {
    let m = t.auto.smart_controls.get(index)?;
    let bindings = resolved_targets(t, m);
    let locked = bindings
        .iter()
        .all(|(target, _)| !automation::editable(t, *target));
    let automated = bindings
        .iter()
        .any(|(target, _)| !t.auto.lane(*target).is_empty());
    let (target, binding) = bindings
        .iter()
        .find(|(target, _)| automation::editable(t, *target))
        .or_else(|| bindings.first())?;
    let spec = target_spec(t, *target)?;
    let shown = automation::shown_value(t, *target, beat);
    let native = automation::natural(t, *target, shown);
    let normalized = spec.to_norm(native);
    let range = binding.max - binding.min;
    Some(Dial {
        target: Control::Mapped(index),
        info: info("Mapped Control", 0., 1., 0.5, "%"),
        kind: None,
        value: ((normalized - binding.min) / range).clamp(0., 1.),
        locked,
        automated,
    })
}

/// Arming a learn is session-only. The assigned CC is a project field, and selection or
/// mapping changes invalidate a pending learn instead of silently binding a different target.
#[derive(Default)]
pub struct LearnState {
    armed: Option<(usize, usize, String, Mapping)>,
}
impl LearnState {
    pub fn clear(&mut self) {
        self.armed = None;
    }
    fn arm(&mut self, p: &Project, ti: usize, index: usize) {
        if let Some(t) = p.tracks.get(ti) {
            if let Some(m) = t.auto.smart_controls.get(index) {
                self.armed = Some((ti, index, t.name.clone(), m.clone()));
            }
        }
    }
    fn is_armed(&self, ti: usize, index: usize) -> bool {
        self.armed
            .as_ref()
            .is_some_and(|(t, i, _, _)| *t == ti && *i == index)
    }
    /// True means this CC has been consumed by a mapped control, rather than sent as a raw CC
    /// to the instrument. Sustain (64) is intentionally reserved for playing the keyboard.
    pub fn input(
        &mut self,
        p: &mut Project,
        n: crate::recorder::LiveNote,
        learn_visible: bool,
    ) -> bool {
        use crate::recorder::LiveNote;
        let (cc, val) = match n {
            LiveNote::Controller { num, val } => (num, val),
            LiveNote::Modulation { val } => (1, val),
            _ => return false,
        };
        if cc >= 120 || cc == 64 {
            return false;
        }
        if !learn_visible {
            self.armed = None;
        }
        if let Some((t, i, name, before)) = self.armed.take() {
            if p.selected_track == t
                && p.tracks.get(t).is_some_and(|track| {
                    track.name == name && track.auto.smart_controls.get(i) == Some(&before)
                })
            {
                let m = &mut p.tracks[t].auto.smart_controls;
                for old in m.iter_mut() {
                    if old.midi_cc == Some(cc) {
                        old.midi_cc = None;
                    }
                }
                m[i].midi_cc = Some(cc);
                return true;
            }
        }
        let ti = p.selected_track;
        let Some(t) = p.tracks.get(ti) else {
            return false;
        };
        let Some(index) = t
            .auto
            .smart_controls
            .iter()
            .position(|m| m.midi_cc == Some(cc) && !resolved_targets(t, m).is_empty())
        else {
            return false;
        };
        apply(
            p,
            ti,
            Control::Mapped(index),
            f32::from(val.min(127)) / 127.,
            true,
        );
        true
    }
}

fn cancel_mapping_write(p: &mut Project, ti: usize) {
    let group = p.tracks.get(ti).and_then(|t| t.group);
    for (j, t) in p.tracks.iter_mut().enumerate() {
        if j == ti || group.is_some() && group == t.group {
            t.auto.cancel_macro();
        }
    }
}

fn mapped_panel(
    ui: &mut Ui,
    p: &mut Project,
    ti: usize,
    locations: &mut Vec<(Control, Rect)>,
    learn: &mut LearnState,
) {
    let beat = p.position_beats;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Custom Controls")).color(GOLD).strong());
        ui.label(
            RichText::new(format!(
                "{:02} / {:02}",
                p.tracks[ti].auto.smart_controls.len(),
                MAX_MAPPINGS
            ))
            .color(DIM)
            .monospace()
            .small(),
        );
        if ui
            .add_enabled(
                p.tracks[ti].auto.smart_controls.len() < MAX_MAPPINGS,
                egui::Button::new(tr("Add Control")),
            )
            .clicked()
        {
            let index = p.tracks[ti].auto.smart_controls.len() + 1;
            p.tracks[ti].auto.smart_controls.push(Mapping {
                name: format!("{} {index}", tr("Control")),
                target: "volume".into(),
                slot: 0,
                param: 0,
                signature: String::new(),
                min: 0.,
                max: 1.,
                midi_cc: None,
                additional_targets: Vec::new(),
            });
        }
    });
    let count = p.tracks[ti].auto.smart_controls.len();
    let mut remove = None;
    for index in 0..count {
        let t = &p.tracks[ti];
        let mut m = t.auto.smart_controls[index].clone();
        let selected = mapped_target(t, &m);
        let choices = targets(t);
        let dial = mapped_dial(t, index, beat);
        let mut choice = selected;
        let mut turn = None;
        let mut toggle_learn = false;
        Frame::new()
            .fill(FACE)
            .stroke(Stroke::new(1., EDGE))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.push_id(("mapped", index), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{:02}", index + 1))
                                .color(GOLD)
                                .monospace()
                                .strong(),
                        );
                        ui.strong(&m.name);
                        if let Some(cc) = m.midi_cc {
                            ui.label(RichText::new(format!("CC {cc:03}")).color(BLUE).monospace());
                        }
                    });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if let Some(dial) = dial {
                            let (r, edit) = knob(ui, dial, GOLD, Some(&m.name));
                            locations.push((dial.target, r));
                            turn = edit;
                        } else {
                            ui.label(RichText::new(tr("Mapping unavailable")).color(GOLD));
                        }
                        ui.vertical(|ui| {
                            ui.set_max_width(ui.available_width().max(170.));
                            ui.horizontal_wrapped(|ui| {
                                ui.label(tr("Name"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut m.name)
                                        .char_limit(64)
                                        .desired_width(140.),
                                );
                                if ui.small_button("×").on_hover_text(tr("Remove")).clicked() {
                                    remove = Some(index);
                                }
                            });
                            egui::ComboBox::from_id_salt("target")
                                .selected_text(
                                    choice
                                        .map(|c| target_label(t, c))
                                        .unwrap_or_else(|| tr("Mapping unavailable").into()),
                                )
                                .show_ui(ui, |ui| {
                                    for target in choices.iter().copied().filter(|target| {
                                        !m.additional_targets
                                            .iter()
                                            .any(|b| binding_target(t, b) == Some(*target))
                                    }) {
                                        ui.selectable_value(
                                            &mut choice,
                                            Some(target),
                                            target_label(t, target),
                                        );
                                    }
                                });
                            ui.horizontal_wrapped(|ui| {
                                let armed = learn.is_armed(ti, index);
                                let learn_button = ui.selectable_label(armed, tr("MIDI Learn"));
                                #[cfg(test)]
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::unique(("smart_learn_button", index)),
                                        learn_button.rect,
                                    )
                                });
                                if learn_button.clicked() {
                                    toggle_learn = true;
                                }
                                if let Some(cc) = m.midi_cc {
                                    ui.label(format!("CC {cc}"));
                                    if ui.small_button(tr("Clear MIDI CC")).clicked() {
                                        m.midi_cc = None;
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(tr("Minimum"));
                                ui.add(
                                    egui::DragValue::new(&mut m.min)
                                        .range(0.0..=1.0)
                                        .speed(0.01)
                                        .fixed_decimals(2),
                                );
                                ui.label(tr("Maximum"));
                                ui.add(
                                    egui::DragValue::new(&mut m.max)
                                        .range(0.0..=1.0)
                                        .speed(0.01)
                                        .fixed_decimals(2),
                                );
                                if ui.small_button(tr("Invert")).clicked() {
                                    std::mem::swap(&mut m.min, &mut m.max);
                                }
                            });
                            ui.separator();
                            let mut remove_binding = None;
                            let mut used: Vec<_> = std::iter::once(choice)
                                .chain(m.additional_targets.iter().map(|b| binding_target(t, b)))
                                .collect();
                            for (i, binding) in m.additional_targets.iter_mut().enumerate() {
                                ui.push_id(("binding", i), |ui| {
                                    let old = binding.clone();
                                    let previous = binding_target(t, binding);
                                    let mut selected = previous;
                                    ui.horizontal_wrapped(|ui| {
                                        egui::ComboBox::from_id_salt("target")
                                            .selected_text(
                                                selected
                                                    .map(|c| target_label(t, c))
                                                    .unwrap_or_else(|| {
                                                        tr("Mapping unavailable").into()
                                                    }),
                                            )
                                            .show_ui(ui, |ui| {
                                                for target in
                                                    choices.iter().copied().filter(|target| {
                                                        !used.iter().enumerate().any(|(j, x)| {
                                                            j != i + 1 && *x == Some(*target)
                                                        })
                                                    })
                                                {
                                                    ui.selectable_value(
                                                        &mut selected,
                                                        Some(target),
                                                        target_label(t, target),
                                                    );
                                                }
                                            });
                                        if ui
                                            .small_button("×")
                                            .on_hover_text(tr("Remove"))
                                            .clicked()
                                        {
                                            remove_binding = Some(i);
                                        }
                                    });
                                    if selected != previous {
                                        if let Some(target) = selected {
                                            assign_binding(t, binding, target);
                                            used[i + 1] = Some(target);
                                        }
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(tr("Minimum"));
                                        ui.add(
                                            egui::DragValue::new(&mut binding.min)
                                                .range(0.0..=1.0)
                                                .speed(0.01)
                                                .fixed_decimals(2),
                                        );
                                        ui.label(tr("Maximum"));
                                        ui.add(
                                            egui::DragValue::new(&mut binding.max)
                                                .range(0.0..=1.0)
                                                .speed(0.01)
                                                .fixed_decimals(2),
                                        );
                                        if ui.small_button(tr("Invert")).clicked() {
                                            std::mem::swap(&mut binding.min, &mut binding.max);
                                        }
                                    });
                                    if !binding.valid() {
                                        binding.min = old.min;
                                        binding.max = old.max;
                                    }
                                });
                            }
                            if let Some(i) = remove_binding {
                                m.additional_targets.remove(i);
                            }
                            let candidate = choices
                                .iter()
                                .copied()
                                .find(|target| !used.contains(&Some(*target)));
                            let add = ui.add_enabled(
                                m.additional_targets.len() + 1 < Mapping::MAX_TARGETS
                                    && candidate.is_some(),
                                egui::Button::new(tr("Add Mapping")),
                            );
                            #[cfg(test)]
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::unique(("add_macro_mapping", index)),
                                    add.rect,
                                )
                            });
                            if add.clicked() {
                                if let Some(target) = candidate {
                                    let mut binding = Binding {
                                        target: String::new(),
                                        slot: 0,
                                        param: 0,
                                        signature: String::new(),
                                        min: 0.,
                                        max: 1.,
                                    };
                                    assign_binding(t, &mut binding, target);
                                    m.additional_targets.push(binding);
                                }
                            }
                        });
                    });
                });
            });
        if choice != selected {
            if let Some(target) = choice {
                assign(&p.tracks[ti], &mut m, target);
            }
        }
        if m.name.trim().is_empty() {
            m.name = tr("Control").into();
        }
        if (m.min - m.max).abs() < 0.001 {
            let previous = &p.tracks[ti].auto.smart_controls[index];
            m.min = previous.min;
            m.max = previous.max;
        }
        let previous = &p.tracks[ti].auto.smart_controls[index];
        if m.primary() != previous.primary() || m.additional_targets != previous.additional_targets
        {
            cancel_mapping_write(p, ti);
        }
        p.tracks[ti].auto.smart_controls[index] = m;
        if toggle_learn {
            if learn.is_armed(ti, index) {
                learn.clear();
            } else {
                learn.arm(p, ti, index);
            }
        }
        if let Some((value, ended)) = turn {
            apply(p, ti, Control::Mapped(index), value, ended);
        }
        ui.add_space(4.);
    }
    if let Some(index) = remove {
        learn.clear();
        cancel_mapping_write(p, ti);
        p.tracks[ti].auto.smart_controls.remove(index);
    }
}

fn panel_with_learn(ui: &mut Ui, p: &mut Project, learn: &mut LearnState) -> Vec<(Control, Rect)> {
    let ti = p.selected_track;
    let Some(t) = p.tracks.get(ti).filter(|t| supported(t)) else {
        ui.label(tr("Select an audio or instrument channel."));
        return vec![];
    };
    let beat = p.position_beats;
    let mut mode = t.auto.mode;
    Frame::new()
        .fill(BLACK)
        .stroke(Stroke::new(1., GOLD.linear_multiply(0.6)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("PROWAVE").color(GOLD).monospace().strong());
                ui.separator();
                ui.label(
                    RichText::new(tr("Smart Controls"))
                        .color(TEXT)
                        .size(18.)
                        .strong(),
                );
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{:02}", ti + 1))
                        .monospace()
                        .color(GOLD),
                );
                ui.label(RichText::new(&t.name).color(TEXT).size(16.).strong());
                ui.separator();
                ui.label(RichText::new(tr("Automation")).color(DIM));
                egui::ComboBox::from_id_salt(("smart_mode", ti))
                    .selected_text(tr(mode.label()))
                    .show_ui(ui, |ui| {
                        for m in AutoMode::ALL {
                            ui.selectable_value(&mut mode, m, tr(m.label()));
                        }
                    });
            });
        });
    if mode != p.tracks[ti].auto.mode {
        automation::set_mode(&mut p.tracks[ti], mode, beat);
    }
    ui.add_space(7.);
    let mut locations = vec![];
    mapped_panel(ui, p, ti, &mut locations, learn);
    ui.add_space(7.);
    let t = &p.tracks[ti];
    let mut groups = vec![(
        tr("Channel").to_string(),
        GOLD,
        vec![
            Dial::auto(
                t,
                AutoTarget::Volume,
                beat,
                info("Volume", -60., 6., 0., "dB"),
                None,
            ),
            Dial::auto(t, AutoTarget::Pan, beat, info("Pan", -1., 1., 0., ""), None),
        ],
    )];
    let sends: Vec<_> = t
        .sends
        .iter()
        .enumerate()
        .filter_map(|(slot, s)| {
            s.bus.map(|_| {
                Dial::auto(
                    t,
                    AutoTarget::Send { slot: slot as u8 },
                    beat,
                    info("Level", 0., 1., 0., "%"),
                    None,
                )
            })
        })
        .collect();
    // One section per assigned bus keeps duplicate Level labels unambiguous.
    for d in sends {
        if let Control::Auto(AutoTarget::Send { slot }) = d.target {
            let bus = t.sends[slot as usize].bus.unwrap_or_default();
            groups.push((
                format!("{} · {} {bus}", tr("Sends"), tr("Bus")),
                BLUE,
                vec![d],
            ));
        }
    }
    // Show precisely the current instrument's editable controls, never an inactive source.
    if t.drums.is_none() && t.vst3_instrument.is_none() {
        if let Some(s) = &t.sampler {
            let dials = prowave_engine::sampler::DIALS
                .iter()
                .enumerate()
                .map(|(i, d)| Dial {
                    target: Control::Sampler(i),
                    info: info(d.name, d.min, d.max, d.default, d.unit),
                    kind: None,
                    value: s.params[i],
                    locked: false,
                    automated: false,
                })
                .collect();
            groups.push((tr("Sampler").to_string(), GREEN, dials));
        } else if let Some(s) = &t.epiano {
            let dials = prowave_engine::epiano::DIALS
                .iter()
                .enumerate()
                .map(|(i, d)| Dial {
                    target: Control::Piano(i),
                    info: info(d.name, d.min, d.max, d.default, d.unit),
                    kind: None,
                    value: s.params[i],
                    locked: false,
                    automated: false,
                })
                .collect();
            groups.push((tr("Electric Piano").to_string(), GREEN, dials));
        }
    }
    let mut foreign = false;
    for (slot, ins) in t.inserts.iter().enumerate() {
        if ins.hosted != 0 || ins.plugin.is_some() || ins.kind == FxKind::Plugin {
            foreign = true;
            continue;
        }
        let dials = ins
            .kind
            .params()
            .iter()
            .enumerate()
            .map(|(param, &d)| {
                Dial::auto(
                    t,
                    AutoTarget::Fx {
                        slot: slot as u8,
                        param: param as u8,
                    },
                    beat,
                    d,
                    Some(ins.kind),
                )
            })
            .collect();
        let label = format!(
            "{:02} · {}{}",
            slot + 1,
            ins.kind.name(),
            if ins.bypass {
                format!(" · {}", tr("Bypass"))
            } else {
                String::new()
            }
        );
        groups.push((label, GOLD, dials));
    }
    for (title, accent, dials) in groups {
        section(ui, p, ti, &title, accent, &dials, &mut locations);
    }
    if foreign {
        ui.label(
            RichText::new(tr("Open plug-in windows for external effects."))
                .color(DIM)
                .small(),
        );
    }
    locations
}

#[cfg(test)]
fn panel(ui: &mut Ui, p: &mut Project) -> Vec<(Control, Rect)> {
    panel_with_learn(ui, p, &mut LearnState::default())
}

/// A single persistent window; it follows the actual selected channel immediately.
pub fn show(ctx: &egui::Context, p: &mut Project, open: &mut bool, learn: &mut LearnState) {
    if !*open {
        learn.clear();
        for t in &mut p.tracks {
            if t.auto.mode == AutoMode::Touch {
                t.auto.cancel_macro();
            }
        }
        return;
    }
    egui::Window::new(tr("Smart Controls"))
        .title_bar(false)
        .collapsible(false)
        .frame(crate::studio_panel::frame(GOLD))
        .id(egui::Id::unique("smart_controls_beta"))
        .open(open)
        .default_size(vec2(560., 500.))
        .min_width(340.)
        .resizable(true)
        .show(ctx, |ui| {
            crate::studio_panel::style(ui, GOLD);
            crate::studio_panel::window_chrome(ui, tr("Smart Controls"), GOLD);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.push_id(p.selected_track, |ui| {
                        crate::studio_panel::style(ui, GOLD);
                        crate::studio_panel::frame(GOLD)
                            .show(ui, |ui| panel_with_learn(ui, p, learn));
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Insert, TrackKind},
        ui_test::Harness,
    };
    use egui::PointerButton;

    fn locate(h: &mut Harness, p: &mut Project, target: Control) -> egui::Pos2 {
        let mut center = None;
        h.settle(|ui| {
            center = panel(ui, p)
                .into_iter()
                .find(|(t, _)| *t == target)
                .map(|(_, r)| r.center());
        });
        center.expect("visible control")
    }
    fn turn(h: &mut Harness, p: &mut Project, target: Control) {
        let c = locate(h, p, target);
        h.drag(
            &[c, c - vec2(0., 12.), c - vec2(0., 30.)],
            PointerButton::Primary,
            |ui| {
                panel(ui, p);
            },
        );
    }

    fn macro_control() -> Mapping {
        Mapping {
            name: "Macro".into(),
            target: "volume".into(),
            slot: 0,
            param: 0,
            signature: String::new(),
            min: 0.,
            max: 1.,
            midi_cc: None,
            additional_targets: Vec::new(),
        }
    }

    #[test]
    fn compact_faceplate_keeps_macro_learn_and_knob_functional() {
        let mut p = Project::empty();
        p.tracks[0].volume_db = -27.;
        let mut mapping = macro_control();
        mapping.name = "Performance".into();
        p.tracks[0].auto.smart_controls.push(mapping);
        let mut learn = LearnState::default();
        let mut h = Harness::new(420., 980.);
        let draw = |ui: &mut Ui, p: &mut Project, learn: &mut LearnState| {
            crate::studio_panel::style(ui, GOLD);
            crate::studio_panel::frame(GOLD).show(ui, |ui| panel_with_learn(ui, p, learn));
        };
        h.settle(|ui| draw(ui, &mut p, &mut learn));
        let button = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("smart_learn_button", 0))))
            .unwrap();
        assert!(
            button.right() < 420. && button.bottom() < 980.,
            "{button:?}"
        );
        h.click(button.center(), |ui| draw(ui, &mut p, &mut learn));
        assert!(learn.is_armed(0, 0));
        assert!(learn.input(
            &mut p,
            crate::recorder::LiveNote::Controller { num: 71, val: 64 },
            true
        ));
        assert_eq!(p.tracks[0].auto.smart_controls[0].midi_cc, Some(71));
        let previous = p.tracks[0].volume_db;
        let mut knob_rect = Rect::NOTHING;
        h.settle(|ui| {
            crate::studio_panel::style(ui, GOLD);
            let dials = crate::studio_panel::frame(GOLD)
                .show(ui, |ui| panel_with_learn(ui, &mut p, &mut learn))
                .inner;
            knob_rect = dials
                .iter()
                .find(|(target, _)| *target == Control::Mapped(0))
                .unwrap()
                .1;
        });
        assert!(knob_rect.right() < 420. && knob_rect.bottom() < 980.);
        let c = knob_rect.center();
        h.drag(
            &[c, c - vec2(0., 8.), c - vec2(0., 20.)],
            PointerButton::Primary,
            |ui| draw(ui, &mut p, &mut learn),
        );
        assert!(p.tracks[0].volume_db > previous);
    }

    #[test]
    fn actual_add_mapping_button_and_knob_move_two_targets_with_inverted_ranges() {
        let mut p = Project::empty();
        p.tracks[0].volume_db = -27.;
        p.tracks[0].auto.smart_controls.push(macro_control());
        let mut h = Harness::new(740., 1000.);
        h.settle(|ui| {
            panel(ui, &mut p);
        });
        let add = h
            .ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::unique(("add_macro_mapping", 0))))
            .unwrap();
        h.click(add.center(), |ui| {
            panel(ui, &mut p);
        });
        assert_eq!(
            p.tracks[0].auto.smart_controls[0].additional_targets.len(),
            1
        );
        assert_eq!(
            p.tracks[0].auto.smart_controls[0].additional_targets[0].target,
            "pan"
        );
        let b = &mut p.tracks[0].auto.smart_controls[0].additional_targets[0];
        b.min = 1.;
        b.max = 0.;
        let mut history = crate::undo::History::new(&p);
        turn(&mut h, &mut p, Control::Mapped(0));
        assert!(p.tracks[0].volume_db > -27.);
        assert!(p.tracks[0].pan < 0.);
        let (doc, _) = crate::project_io::to_doc(&p);
        let (restored, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(
            restored.tracks[0].auto.smart_controls,
            p.tracks[0].auto.smart_controls
        );
        assert_eq!(restored.tracks[0].pan, p.tracks[0].pan);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[0].volume_db, -27.);
        assert_eq!(p.tracks[0].pan, 0.);
    }

    #[test]
    fn macro_midi_learn_read_touch_latch_write_and_lane_independence() {
        use crate::recorder::LiveNote;
        let mut p = Project::empty();
        let mut m = macro_control();
        m.midi_cc = Some(74);
        m.additional_targets.push(Binding {
            target: "pan".into(),
            slot: 0,
            param: 0,
            signature: String::new(),
            min: 1.,
            max: 0.,
        });
        p.tracks[0].auto.smart_controls.push(m);
        let mut learn = LearnState::default();
        p.tracks[0].auto.mode = AutoMode::Off;
        assert!(learn.input(&mut p, LiveNote::Controller { num: 74, val: 127 }, false));
        assert_eq!(p.tracks[0].volume_db, 6.);
        assert_eq!(p.tracks[0].pan, -1.);
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0., -13.);
        p.tracks[0].auto.mode = AutoMode::Read;
        assert!(learn.input(&mut p, LiveNote::Controller { num: 74, val: 0 }, false));
        assert_eq!(p.tracks[0].volume_db, 6., "Read lane remains untouched");
        assert_eq!(p.tracks[0].pan, 1., "unlocked secondary still responds");
        for mode in [AutoMode::Touch, AutoMode::Latch, AutoMode::Write] {
            p.tracks[0].auto.clear();
            automation::set_mode(&mut p.tracks[0], mode, 0.);
            p.playing = true;
            p.position_beats = 1.;
            apply(&mut p, 0, Control::Mapped(0), 0.25, false);
            p.position_beats = 2.;
            automation::tick(&mut p);
            p.position_beats = 3.;
            apply(&mut p, 0, Control::Mapped(0), 0.75, true);
            let t = &p.tracks[0];
            assert_eq!(t.auto.lane(AutoTarget::Volume).last().unwrap().value, -10.5);
            assert_eq!(t.auto.lane(AutoTarget::Pan).last().unwrap().value, -0.5);
            assert!(t
                .auto
                .lane(AutoTarget::Volume)
                .iter()
                .any(|pt| pt.beat == 1.));
            assert!(t.auto.lane(AutoTarget::Pan).iter().any(|pt| pt.beat == 1.));
            if mode == AutoMode::Touch {
                assert!(t.auto.macro_lanes.is_empty());
                assert!(t.auto.follows(AutoTarget::Pan));
            }
            p.playing = false;
            automation::tick(&mut p);
            if mode == AutoMode::Write {
                assert_eq!(p.tracks[0].auto.macro_lanes.len(), 2);
                p.playing = true;
                p.position_beats = 4.;
                automation::tick(&mut p);
                assert_eq!(
                    p.tracks[0].auto.lane(AutoTarget::Pan).last().unwrap().beat,
                    4.
                );
                p.playing = false;
            } else {
                assert!(p.tracks[0].auto.macro_lanes.is_empty());
            }
        }
    }

    #[test]
    fn macro_arms_before_play_and_cancels_stale_bus_or_mapping_and_undo_state() {
        let mut p = Project::empty();
        p.tracks[0].sends.push(crate::model::SendSlot {
            bus: Some(1),
            level: 0.,
            pre: false,
        });
        let mut m = macro_control();
        let mut binding = m.primary();
        assign_binding(&p.tracks[0], &mut binding, AutoTarget::Send { slot: 0 });
        m.additional_targets.push(binding);
        p.tracks[0].auto.smart_controls.push(m);
        p.tracks[0].auto.mode = AutoMode::Write;
        apply(&mut p, 0, Control::Mapped(0), 0.6, true);
        automation::tick(&mut p);
        assert_eq!(p.tracks[0].auto.macro_lanes.len(), 2);
        p.playing = true;
        p.position_beats = 1.;
        automation::tick(&mut p);
        assert_eq!(
            p.tracks[0]
                .auto
                .lane(AutoTarget::Send { slot: 0 })
                .last()
                .unwrap()
                .value,
            0.6
        );
        p.tracks[0].sends[0].bus = Some(2);
        p.position_beats = 2.;
        automation::tick(&mut p);
        assert!(
            p.tracks[0].auto.macro_lanes.is_empty(),
            "changed bus invalidates active macro"
        );
        assert_eq!(p.tracks[0].auto.lane(AutoTarget::Send { slot: 0 }).len(), 1);
        p.tracks[0].sends[0].bus = Some(1);
        automation::set_mode(&mut p.tracks[0], AutoMode::Latch, 2.);
        apply(&mut p, 0, Control::Mapped(0), 0.4, true);
        assert!(p.tracks[0].auto.held.is_some());
        cancel_mapping_write(&mut p, 0);
        assert!(p.tracks[0].auto.held.is_none());
        assert!(p.tracks[0].auto.macro_lanes.is_empty());
        apply(&mut p, 0, Control::Mapped(0), 0.3, true);
        let mut h = crate::undo::History::new(&p);
        p.tempo = 101.;
        assert!(h.record(&p));
        assert!(h.undo(&mut p));
        assert!(p.tracks[0].auto.macro_lanes.is_empty());
        assert!(p.tracks[0].auto.held.is_none());
        assert!(h.redo(&mut p));
        assert!(p.tracks[0].auto.macro_lanes.is_empty());
    }

    #[test]
    fn deleting_a_send_keeps_surviving_bus_mapping_and_automation_on_correct_slot() {
        let mut p = Project::empty();
        assert!(p.set_track_send(0, 1, 0.1));
        assert!(p.set_track_send(0, 2, 0.2));
        let mut m = macro_control();
        let mut binding = m.primary();
        assign_binding(&p.tracks[0], &mut binding, AutoTarget::Send { slot: 1 });
        m.additional_targets.push(binding);
        p.tracks[0].auto.smart_controls.push(m);
        p.tracks[0]
            .auto
            .set_point(AutoTarget::Send { slot: 0 }, 1., 0.1);
        p.tracks[0]
            .auto
            .set_point(AutoTarget::Send { slot: 1 }, 1., 0.8);
        assert!(p.clear_track_send(0, 1));
        let t = &p.tracks[0];
        assert_eq!(t.sends[0].bus, Some(2));
        assert_eq!(t.auto.lane(AutoTarget::Send { slot: 0 })[0].value, 0.8);
        assert!(t.auto.lane(AutoTarget::Send { slot: 1 }).is_empty());
        assert_eq!(t.auto.smart_controls[0].additional_targets[0].slot, 0);
        assert_eq!(resolved_targets(t, &t.auto.smart_controls[0]).len(), 2);
    }

    #[test]
    fn old_mapping_json_and_malformed_extra_mappings_are_bounded_on_load() {
        let old: Mapping = serde_json::from_str(r#"{"name":"Old","target":"volume","slot":0,"param":0,"signature":"","min":0.0,"max":1.0}"#).unwrap();
        assert!(old.additional_targets.is_empty());
        let p = Project::empty();
        let (mut doc, _) = crate::project_io::to_doc(&p);
        let mut m = old;
        m.name = "音".repeat(64);
        m.target = "invalid".into();
        let mut valid = m.primary();
        valid.target = "pan".into();
        m.additional_targets = vec![valid.clone(); 100];
        m.additional_targets[0].min = f32::NAN;
        m.midi_cc = Some(255);
        doc.tracks[0].smart_controls.push(m);
        let (q, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        let m = &q.tracks[0].auto.smart_controls[0];
        assert_eq!(m.name.chars().count(), 64);
        assert_eq!(m.target, "pan");
        assert_eq!(m.midi_cc, None);
        assert!(m.additional_targets.len() < Mapping::MAX_TARGETS);
        assert_eq!(resolved_targets(&q.tracks[0], m).len(), 1);
    }

    #[test]
    fn macro_effect_replacement_promotes_surviving_binding_and_swaps_slots() {
        let mut p = Project::empty();
        p.tracks[0].inserts.extend([
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ]);
        let mut m = macro_control();
        assign(&p.tracks[0], &mut m, AutoTarget::Fx { slot: 0, param: 0 });
        let mut binding = m.primary();
        assign_binding(
            &p.tracks[0],
            &mut binding,
            AutoTarget::Fx { slot: 1, param: 0 },
        );
        m.additional_targets.push(binding);
        m.midi_cc = Some(74);
        p.tracks[0].auto.smart_controls.push(m);
        let t = &mut p.tracks[0];
        t.inserts.swap(0, 1);
        t.auto.insert_swapped(0, 1);
        assert_eq!(
            resolved_targets(t, &t.auto.smart_controls[0])
                .iter()
                .map(|(target, _)| *target)
                .collect::<Vec<_>>(),
            vec![
                AutoTarget::Fx { slot: 1, param: 0 },
                AutoTarget::Fx { slot: 0, param: 0 }
            ]
        );
        t.inserts[1] = Insert::new(FxKind::Gate);
        t.auto.insert_replaced(1);
        assert_eq!(
            mapped_target(t, &t.auto.smart_controls[0]),
            Some(AutoTarget::Fx { slot: 0, param: 0 })
        );
        assert_eq!(t.auto.smart_controls[0].midi_cc, Some(74));
        assert!(t.auto.smart_controls[0].additional_targets.is_empty());
    }

    #[test]
    fn custom_control_gesture_range_inversion_read_lock_and_undo() {
        let mut p = Project::empty();
        p.tracks[0].volume_db = -27.;
        let mut history = crate::undo::History::new(&p);
        p.tracks[0].auto.smart_controls.push(Mapping {
            name: "Inverse gain".into(),
            target: "volume".into(),
            slot: 0,
            param: 0,
            signature: String::new(),
            min: 0.8,
            max: 0.2,
            midi_cc: None,
            additional_targets: Vec::new(),
        });
        let mut h = Harness::new(740., 1000.);
        turn(&mut h, &mut p, Control::Mapped(0));
        assert!(p.tracks[0].volume_db < -27.);
        assert!(p.tracks[0].volume_db >= -60. + 66. * 0.2);
        let value = p.tracks[0].volume_db;
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0., -13.);
        p.tracks[0].auto.mode = AutoMode::Read;
        turn(&mut h, &mut p, Control::Mapped(0));
        assert_eq!(p.tracks[0].volume_db, value);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert!(p.tracks[0].auto.smart_controls.is_empty());
    }

    #[test]
    fn midi_learn_binds_real_control_persists_and_respects_read_automation() {
        use crate::recorder::LiveNote;
        let mut p = Project::empty();
        p.tracks[0].auto.smart_controls.push(Mapping {
            name: "Fader".into(),
            target: "volume".into(),
            slot: 0,
            param: 0,
            signature: String::new(),
            min: 0.,
            max: 1.,
            midi_cc: None,
            additional_targets: Vec::new(),
        });
        let mut learn = LearnState::default();
        learn.arm(&p, 0, 0);
        assert!(learn.input(&mut p, LiveNote::Controller { num: 74, val: 10 }, true));
        assert_eq!(p.tracks[0].auto.smart_controls[0].midi_cc, Some(74));
        assert!(learn.input(&mut p, LiveNote::Controller { num: 74, val: 127 }, false));
        assert!((p.tracks[0].volume_db - 6.).abs() < 0.001);
        p.tracks[0].auto.set_point(AutoTarget::Volume, 0., -13.);
        p.tracks[0].auto.mode = AutoMode::Read;
        assert!(learn.input(&mut p, LiveNote::Controller { num: 74, val: 0 }, false));
        assert!((p.tracks[0].volume_db - 6.).abs() < 0.001);
        assert!(!learn.input(&mut p, LiveNote::Controller { num: 75, val: 0 }, false));
        let (doc, _) = crate::project_io::to_doc(&p);
        let (q, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[0].auto.smart_controls[0].midi_cc, Some(74));
    }

    #[test]
    fn custom_control_roundtrip_and_effect_slots_follow_swaps_and_replacements() {
        let mut p = Project::empty();
        p.tracks[0].inserts.extend([
            Insert::new(FxKind::ChannelEq),
            Insert::new(FxKind::Compressor),
        ]);
        let mut m = Mapping {
            name: "Threshold".into(),
            target: "volume".into(),
            slot: 0,
            param: 0,
            signature: String::new(),
            min: 0.1,
            max: 0.9,
            midi_cc: None,
            additional_targets: Vec::new(),
        };
        let target = AutoTarget::Fx { slot: 1, param: 0 };
        assign(&p.tracks[0], &mut m, target);
        p.tracks[0].auto.smart_controls.push(m.clone());
        let (doc, _) = crate::project_io::to_doc(&p);
        let (restored, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(restored.tracks[0].auto.smart_controls, vec![m]);
        let t = &mut p.tracks[0];
        t.inserts.swap(0, 1);
        t.auto.insert_swapped(0, 1);
        assert_eq!(
            mapped_target(t, &t.auto.smart_controls[0]),
            Some(AutoTarget::Fx { slot: 0, param: 0 })
        );
        t.inserts[0] = Insert::new(FxKind::Gate);
        t.auto.insert_replaced(0);
        assert!(t.auto.smart_controls.is_empty());
    }

    #[test]
    fn actual_volume_pan_native_insert_and_undo() {
        let mut p = Project::empty();
        p.tracks[0].volume_db = -12.;
        p.tracks[0].inserts.push(Insert::new(FxKind::ChannelEq));
        let mut history = crate::undo::History::new(&p);
        let mut h = Harness::new(740., 1000.);
        turn(&mut h, &mut p, Control::Auto(AutoTarget::Volume));
        assert!(p.tracks[0].volume_db > -12.);
        turn(&mut h, &mut p, Control::Auto(AutoTarget::Pan));
        assert!(p.tracks[0].pan > 0.);
        turn(
            &mut h,
            &mut p,
            Control::Auto(AutoTarget::Fx { slot: 0, param: 0 }),
        );
        assert!(p.tracks[0].inserts[0].params[0] > 0.);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(p.tracks[0].volume_db, -12.);
        assert_eq!(p.tracks[0].pan, 0.);
        assert_eq!(p.tracks[0].inserts[0].params[0], 0.);
    }

    #[test]
    fn read_lock_and_touch_write_real_lane() {
        let mut p = Project::empty();
        let target = AutoTarget::Pan;
        p.tracks[0].auto.set_point(target, 0., 0.25);
        p.tracks[0].auto.mode = AutoMode::Read;
        let mut h = Harness::new(740., 720.);
        turn(&mut h, &mut p, Control::Auto(target));
        assert_eq!(p.tracks[0].pan, 0.);
        assert_eq!(p.tracks[0].auto.lane(target)[0].value, 0.25);
        automation::set_mode(&mut p.tracks[0], AutoMode::Touch, 0.);
        p.playing = true;
        p.position_beats = 1.;
        turn(&mut h, &mut p, Control::Auto(target));
        assert!(p.tracks[0].pan > 0.25);
        assert!(p.tracks[0].auto.held.is_none());
        assert!(p.tracks[0]
            .auto
            .lane(target)
            .iter()
            .any(|pt| (pt.beat - 1.).abs() < 1e-6));
    }

    #[test]
    fn follows_selection_and_changes_real_instrument() {
        let mut p = Project::empty();
        p.tracks[0].epiano = Some(crate::model::EPianoUse::default());
        let index = prowave_engine::epiano::dial::TONE;
        let before = p.tracks[0].epiano.unwrap().params[index];
        let mut h = Harness::new(740., 900.);
        turn(&mut h, &mut p, Control::Piano(index));
        assert!(p.tracks[0].epiano.unwrap().params[index] > before);
        let i = p.add_track(TrackKind::Folder);
        assert_eq!(p.selected_track, i);
        h.settle(|ui| assert!(panel(ui, &mut p).is_empty()));
    }

    #[test]
    fn write_mode_targets_edited_insert_and_persistence_uses_project_model() {
        let mut p = Project::empty();
        p.tracks[0].inserts.push(Insert::new(FxKind::Compressor));
        p.tracks[0].auto.mode = AutoMode::Write;
        let target = AutoTarget::Fx { slot: 0, param: 0 };
        let mut h = Harness::new(740., 720.);
        turn(&mut h, &mut p, Control::Auto(target));
        assert_eq!(p.tracks[0].auto.shown, target);
        p.playing = true;
        p.position_beats = 2.;
        automation::tick(&mut p);
        assert!(!p.tracks[0].auto.lane(target).is_empty());
        let (doc, _) = crate::project_io::to_doc(&p);
        let (restored, _) =
            crate::project_io::from_doc(&doc, std::path::Path::new("."), &egui::Context::default());
        assert_eq!(
            restored.tracks[0].inserts[0].params[0],
            p.tracks[0].inserts[0].params[0]
        );
        assert_eq!(
            restored.tracks[0].auto.lane(target),
            p.tracks[0].auto.lane(target)
        );
    }
}
