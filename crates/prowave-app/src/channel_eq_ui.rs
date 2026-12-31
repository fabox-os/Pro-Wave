//! Dedicated, scalable Channel EQ hardware faceplate, based on the cyan glass design in the
//! 0.3.4 fork but drawn with 0.3.3's painted panel primitives (no external artwork).
use crate::fx_ui::Edit;
use crate::i18n::tr;
use crate::model::{AutoTarget, Insert, Track};
use crate::painted_panel::{self as panel, alpha, mix, Canvas};
use egui::{vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui};
use prowave_engine::{FxKind, MAX_FX_PARAMS};
use std::f32::consts::PI;

const W: f32 = 1840.0;
const H: f32 = 1060.0;
const RATE: f32 = 48_000.0;
const BLUE: Color32 = rgb(66, 207, 240);
const GOLD: Color32 = rgb(255, 180, 90);
const GREEN: Color32 = rgb(132, 230, 172);
const INK: Color32 = rgb(222, 239, 244);
const DIM: Color32 = rgb(125, 160, 176);
const STEEL: Color32 = rgb(52, 79, 91);
const GLASS: Color32 = rgb(9, 23, 31);
const X: [f32; 5] = [235.0, 605.0, 920.0, 1235.0, 1605.0];
const Y: f32 = 810.0;
const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Channel EQ-only panel: controls use the same Edit path and ranges as the old rack.
#[allow(clippy::too_many_arguments)]
pub(crate) fn window(
    ctx: &egui::Context,
    insert: &Insert,
    track: &Track,
    slot: usize,
    beat: f64,
    owner: &str,
) -> (Insert, Vec<Edit>, bool) {
    let mut edited = *insert;
    let mut edits = Vec::new();
    let mut open = true;
    panel::window(
        ctx,
        "channel_eq_faceplate",
        "Channel EQ".into(),
        vec2(W, H),
        |ui, cv| {
            face(cv);
            open = !header(ui, cv, &mut edited, owner);
            let mut shown = edited.params;
            for (i, dst) in shown.iter_mut().enumerate().take(5) {
                *dst = panel::shown(&edited, track, slot, i, beat);
            }
            let shown = FxKind::ChannelEq.clamp_params(shown);
            graph(ui, cv, &shown, track, slot, &mut edits);
            for (i, label) in [
                "LOW SHELF",
                "MID GAIN",
                "MID FREQUENCY",
                "MID Q",
                "HIGH SHELF",
            ]
            .iter()
            .enumerate()
            {
                knob(ui, cv, track, slot, i, label, shown[i], &mut edits);
            }
            cv.text(
                (W * 0.5, 1018.0),
                Align2::CENTER_CENTER,
                23.0,
                DIM,
                "Drag nodes or dials · Shift: fine adjustment · Double-click a dial to reset",
                false,
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique("channel_eq_test_canvas"), (cv.at, cv.k))
            });
        },
    );
    (edited, edits, open)
}

/// Channel EQ has its own balanced header: title truly centred and lowered,
/// contextual track at the left, dismiss button at the right, and controls on a
/// separate row so even long translations cannot crowd the title.
fn header(ui: &mut Ui, cv: &Canvas, edited: &mut Insert, owner: &str) -> bool {
    cv.text(
        (W * 0.5, 68.0),
        Align2::CENTER_CENTER,
        48.0,
        INK,
        "Channel EQ",
        true,
    );
    let pw = (cv.width_of(owner, 27.0) + 52.0).clamp(150.0, 460.0);
    let owner_pill = cv.r(84.0, 47.0, 84.0 + pw, 89.0);
    cv.fill(owner_pill, 21.0, GLASS);
    cv.outline(owner_pill, 21.0, 1.8, STEEL);
    cv.g.with_clip_rect(owner_pill).text(
        owner_pill.center(),
        Align2::CENTER_CENTER,
        owner,
        egui::FontId::proportional(27.0 * cv.k),
        DIM,
    );
    let x = W - 66.0;
    let close = ui.interact(
        cv.r(x - 29.0, 39.0, x + 29.0, 96.0),
        ui.scope_id().with("panel_close"),
        Sense::click(),
    );
    let ink = if close.hovered() { BLUE } else { DIM };
    cv.line((x - 11.0, 57.0), (x + 11.0, 79.0), 3.0, ink);
    cv.line((x + 11.0, 57.0), (x - 11.0, 79.0), 3.0, ink);

    cv.text((88.0, 148.0), Align2::LEFT_CENTER, 25.0, BLUE, "EQ", true);
    cv.text(
        (W * 0.5, 148.0),
        Align2::CENTER_CENTER,
        27.0,
        DIM,
        "THREE-BAND PARAMETRIC EQUALIZER",
        false,
    );
    let reset_width = (cv.width_of(tr("Reset"), 29.0) + 54.0).max(170.0);
    let right = W - 110.0;
    let reset = cv.r(right - reset_width, 119.0, right, 174.0);
    let rr = ui.interact(reset, ui.scope_id().with("panel_reset"), Sense::click());
    cv.fill(
        reset,
        20.0,
        if rr.hovered() {
            rgb(25, 82, 98)
        } else {
            rgb(13, 51, 65)
        },
    );
    cv.outline(reset, 20.0, 2.0, BLUE);
    cv.g.text(
        reset.center(),
        Align2::CENTER_CENTER,
        tr("Reset"),
        egui::FontId::proportional(29.0 * cv.k),
        INK,
    );
    if rr.clicked() {
        edited.params = edited.kind.defaults();
    }
    let right = right - reset_width - 20.0;
    let bypass_width = (cv.width_of(tr("Bypass"), 29.0) + 54.0).max(180.0);
    let bypass = cv.r(right - bypass_width, 119.0, right, 174.0);
    let br = ui.interact(bypass, ui.scope_id().with("panel_bypass"), Sense::click());
    let fill = if edited.bypass {
        BLUE
    } else if br.hovered() {
        rgb(25, 46, 60)
    } else {
        rgb(15, 26, 34)
    };
    cv.fill(bypass, 20.0, fill);
    cv.outline(bypass, 20.0, 2.0, STEEL);
    cv.g.text(
        bypass.center(),
        Align2::CENTER_CENTER,
        tr("Bypass"),
        egui::FontId::proportional(29.0 * cv.k),
        if edited.bypass { GLASS } else { INK },
    );
    if br.clicked() {
        edited.bypass = !edited.bypass;
    }
    close.clicked()
}

fn face(cv: &Canvas) {
    let outer = cv.r(15.0, 15.0, W - 15.0, H - 15.0);
    cv.fill(outer, 30.0, rgb(8, 15, 20));
    cv.halo(outer, 30.0, BLUE, 24);
    cv.outline(outer, 30.0, 4.0, STEEL);
    let top = cv.r(29.0, 24.0, W - 29.0, 109.0);
    cv.fill(top, 14.0, rgb(21, 40, 52));
    cv.line((34.0, 111.0), (W - 34.0, 111.0), 2.0, alpha(BLUE, 120));
    cv.line((40.0, 188.0), (W - 40.0, 188.0), 2.0, STEEL);
    // Three satin hardware sections around the graph and individual controls.
    for (x0, x1, color) in [
        (66.0, 403.0, GOLD),
        (425.0, 1415.0, BLUE),
        (1437.0, 1774.0, GREEN),
    ] {
        let well = cv.r(x0, 667.0, x1, 979.0);
        cv.fill(well, 20.0, rgb(20, 33, 42));
        cv.outline(well, 20.0, 2.0, alpha(color, 125));
        cv.line((x0 + 20.0, 684.0), (x1 - 20.0, 684.0), 4.0, color);
    }
    for (x, y) in [
        (39.0, 39.0),
        (W - 39.0, 39.0),
        (39.0, H - 39.0),
        (W - 39.0, H - 39.0),
    ] {
        cv.dot((x, y), 10.0, STEEL);
        cv.circle((x, y), 7.0, 2.0, rgb(13, 23, 29));
        cv.line((x - 5.0, y + 3.0), (x + 5.0, y - 3.0), 2.0, DIM);
    }
}

fn plot_rect(cv: &Canvas) -> Rect {
    cv.r(122.0, 247.0, 1718.0, 578.0)
}

fn coords(rect: Rect, hz: f32, db: f32) -> Pos2 {
    Pos2::new(
        rect.left() + (hz / 20.0).log10() / 3.0 * rect.width(),
        rect.center().y - db.clamp(-24.0, 24.0) / 24.0 * rect.height() * 0.5,
    )
}

fn graph(
    ui: &mut Ui,
    cv: &Canvas,
    params: &[f32; MAX_FX_PARAMS],
    track: &Track,
    slot: usize,
    edits: &mut Vec<Edit>,
) {
    let glass = cv.r(68.0, 208.0, 1772.0, 645.0);
    cv.halo(glass, 20.0, BLUE, 38);
    cv.fill(glass, 20.0, GLASS);
    cv.outline(glass, 20.0, 3.0, alpha(BLUE, 130));
    let rect = plot_rect(cv);
    let g = cv.g.with_clip_rect(rect);
    // A logarithmic frequency grid and measured-response curve; no fabricated live spectrum.
    for hz in [
        20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0,
    ] {
        let x = coords(rect, hz, 0.0).x;
        g.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(cv.k, rgb(30, 53, 64)),
        );
        let name = if hz >= 1000.0 {
            format!("{:.0}k", hz / 1000.0)
        } else {
            format!("{hz:.0}")
        };
        cv.g.text(
            Pos2::new(x, rect.bottom() + 16.0 * cv.k),
            Align2::CENTER_TOP,
            name,
            egui::FontId::monospace(22.0 * cv.k),
            DIM,
        );
    }
    for db in [-24.0, -12.0, 0.0, 12.0, 24.0] {
        let y = coords(rect, 20.0, db).y;
        g.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(cv.k, if db == 0.0 { DIM } else { STEEL }),
        );
        cv.g.text(
            Pos2::new(rect.left() - 14.0 * cv.k, y),
            Align2::RIGHT_CENTER,
            format!("{db:+.0}"),
            egui::FontId::monospace(17.0 * cv.k),
            DIM,
        );
    }
    let freqs: Vec<_> = (0..=200)
        .map(|i| 20.0 * 1000f32.powf(i as f32 / 200.0))
        .collect();
    let response = prowave_engine::response_db(FxKind::ChannelEq, *params, &freqs, RATE);
    let points: Vec<_> = freqs
        .iter()
        .zip(response)
        .map(|(f, db)| coords(rect, *f, db))
        .collect();
    for (width, color) in [(18.0, alpha(BLUE, 20)), (8.0, alpha(BLUE, 60)), (3.2, BLUE)] {
        g.add(Shape::line(
            points.clone(),
            Stroke::new(width * cv.k, color),
        ));
    }
    cv.text(
        (W * 0.5, 225.0),
        Align2::CENTER_CENTER,
        19.0,
        INK,
        "FREQUENCY RESPONSE  /  dB",
        true,
    );
    cv.text(
        (1718.0, 225.0),
        Align2::RIGHT_CENTER,
        19.0,
        DIM,
        "20 Hz – 20 kHz",
        false,
    );
    // Nodes represent the three shelf/bell controls, not additional hidden parameters.
    for (i, (gain, freq, hz, color)) in [
        (0, None, 120.0, GOLD),
        (1, Some(2), params[2], BLUE),
        (4, None, 8000.0, GREEN),
    ]
    .into_iter()
    .enumerate()
    {
        let center = coords(rect, hz, params[gain]);
        let target = AutoTarget::Fx {
            slot: slot as u8,
            param: gain as u8,
        };
        let can_gain = crate::automation::editable(track, target);
        let can_freq = freq.is_some_and(|p| panel::editable(track, slot, p));
        let resp = ui.interact(
            Rect::from_center_size(center, vec2(60.0, 60.0) * cv.k),
            ui.scope_id().with(("channel_eq_node", i)),
            Sense::click_and_drag(),
        );
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if can_gain {
                    let value = ((rect.center().y - pos.y) / (rect.height() * 0.5) * 24.0)
                        .clamp(-18.0, 18.0);
                    edits.push(Edit {
                        param: gain,
                        value,
                        ended: false,
                    });
                }
                if let Some(p) = freq.filter(|_| can_freq) {
                    let info = &FxKind::ChannelEq.params()[p];
                    let value = (20.0 * 1000f32.powf((pos.x - rect.left()) / rect.width()))
                        .clamp(info.min, info.max);
                    edits.push(Edit {
                        param: p,
                        value,
                        ended: false,
                    });
                }
            }
        }
        if resp.drag_stopped() {
            if can_gain {
                edits.push(Edit {
                    param: gain,
                    value: params[gain],
                    ended: true,
                });
            }
            if let Some(p) = freq.filter(|_| can_freq) {
                edits.push(Edit {
                    param: p,
                    value: params[p],
                    ended: true,
                });
            }
        }
        let color = if can_gain || can_freq { color } else { DIM };
        cv.g.circle_filled(center, 25.0 * cv.k, alpha(color, 38));
        cv.g.circle_filled(center, 15.0 * cv.k, GLASS);
        cv.g.circle_stroke(center, 15.0 * cv.k, Stroke::new(4.0 * cv.k, color));
        cv.g.circle_filled(center, 4.0 * cv.k, INK);
    }
}

#[allow(clippy::too_many_arguments)]
fn knob(
    ui: &mut Ui,
    cv: &Canvas,
    track: &Track,
    slot: usize,
    i: usize,
    label: &str,
    value: f32,
    edits: &mut Vec<Edit>,
) {
    let x = X[i];
    let c = (x, Y);
    let info = &FxKind::ChannelEq.params()[i];
    let norm = info.to_norm(value);
    let color = match i {
        0 => GOLD,
        4 => GREEN,
        _ => BLUE,
    };
    let locked = !panel::editable(track, slot, i);
    let color = if locked { DIM } else { color };
    cv.text((x, 710.0), Align2::CENTER_CENTER, 25.0, INK, label, true);
    cv.dot((x, Y + 7.0), 74.0, rgb(4, 10, 14));
    cv.circle(c, 74.0, 3.0, STEEL);
    for j in 0..=20 {
        let a = panel::lit_to(j as f32 / 20.0);
        let point = |r| (x + a.sin() * r, Y - a.cos() * r);
        cv.line(
            point(78.0),
            point(if j % 5 == 0 { 92.0 } else { 84.0 }),
            2.0,
            DIM,
        );
    }
    cv.arc(
        c,
        71.0,
        panel::lit_to(0.0),
        panel::lit_to(1.0),
        5.0,
        rgb(12, 30, 39),
    );
    cv.arc(c, 71.0, panel::lit_to(0.0), panel::lit_to(norm), 7.0, color);
    cv.disc(c, 61.0, |a, f| {
        let shine = (0.5 + 0.5 * a.cos()) * (1.0 - f * 0.42);
        mix(rgb(18, 30, 38), rgb(123, 158, 174), shine)
    });
    cv.circle(c, 53.0, 2.0, rgb(112, 139, 151));
    let a = (norm - 0.5) * 1.5 * PI;
    cv.line(
        (x + a.sin() * 32.0, Y - a.cos() * 32.0),
        (x + a.sin() * 52.0, Y - a.cos() * 52.0),
        6.0,
        color,
    );
    let readout = match i {
        2 => format!("{value:.0} Hz"),
        3 => format!("{value:.2} Q"),
        _ => format!("{value:+.1} dB"),
    };
    let lcd = cv.r(x - 111.0, 910.0, x + 111.0, 960.0);
    cv.fill(lcd, 7.0, GLASS);
    cv.outline(lcd, 7.0, 2.0, STEEL);
    cv.text(
        (x, 935.0),
        Align2::CENTER_CENTER,
        28.0,
        color,
        &readout,
        true,
    );
    if !track
        .auto
        .lane(AutoTarget::Fx {
            slot: slot as u8,
            param: i as u8,
        })
        .is_empty()
    {
        cv.dot((x + 87.0, 710.0), 6.0, color);
    }
    if !locked {
        panel::turn_knob(
            ui,
            Rect::from_center_size(cv.p(x, Y), vec2(156.0, 156.0) * cv.k),
            ("channel_eq", slot, i),
            info,
            value,
            edits,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mixer::Meters, model::Project, ui_test::Harness, UiState};
    #[test]
    fn channel_eq_dedicated_faceplate_edits_knob_and_node_and_resets() {
        let mut project = Project::empty();
        project.tracks[0].inserts = vec![Insert::new(FxKind::ChannelEq)];
        let mut state = UiState::new();
        state.mixer.fx_window = Some((0, 0));
        let meters = Meters::default();
        let mut h = Harness::new(1100.0, 800.0);
        let mut draw =
            |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), &mut project, &mut state, &meters);
        h.settle(&mut draw);
        let (origin, k) = h
            .ctx
            .data(|d| d.get_temp::<(Pos2, f32)>(egui::Id::unique("channel_eq_test_canvas")))
            .expect("dedicated faceplate");
        let p = |x, y| origin + vec2(x, y) * k;
        h.drag(
            &[p(X[0], Y), p(X[0], Y - 60.0), p(X[0], Y - 130.0)],
            egui::PointerButton::Primary,
            &mut draw,
        );
        assert!(project.tracks[0].inserts[0].params[0] > 0.0);
        let mut draw =
            |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), &mut project, &mut state, &meters);
        let rect = Rect::from_min_max(p(122.0, 247.0), p(1718.0, 578.0));
        let node = coords(rect, 1000.0, 0.0);
        h.drag(
            &[node, node + vec2(15.0, -15.0), node + vec2(35.0, -35.0)],
            egui::PointerButton::Primary,
            &mut draw,
        );
        assert!(project.tracks[0].inserts[0].params[1] > 0.0);
        assert!(project.tracks[0].inserts[0].params[2] > 1000.0);
        let mut draw =
            |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), &mut project, &mut state, &meters);
        h.click(p(1700.0, 145.0), &mut draw);
        assert_eq!(
            project.tracks[0].inserts[0].params,
            FxKind::ChannelEq.defaults()
        );
        let mut draw =
            |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), &mut project, &mut state, &meters);
        h.click(p(1450.0, 145.0), &mut draw);
        assert!(
            project.tracks[0].inserts[0].bypass,
            "the new bypass button works"
        );
        let mut draw =
            |ui: &mut Ui| crate::fx_ui::show(ui.ctx(), &mut project, &mut state, &meters);
        h.click(p(1774.0, 68.0), &mut draw);
        assert!(
            state.mixer.fx_window.is_none(),
            "close stays reachable in the centered header"
        );
    }
}
