//! The Region Inspector.

use gpui::{div, Div, ParentElement, SharedString, Styled};
use prowave_document::model::RegionParams;
use prowave_studio::inspector::choices::{self, RegionFlag};
use prowave_studio::inspector::number::{dynamics_text, gate_text, RegionKind, RegionNum};
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, icon, Icon};

use super::rows::{check, head, line, number, popup, HEAD_H, ROW_H, VALUE_W};
use super::{region_line, selected_region, InspectorMenu};
use crate::shell::choices::say;
use crate::shell::controls::Param;
use crate::shell::Look;

/// Changes the parameters of region `at`, and rebuilds the song when that changed them.
pub(super) fn change_region(
    session: &mut Session,
    at: (usize, usize),
    change: impl FnOnce(&mut RegionParams, &Session),
) {
    let Some(mut params) = session
        .project
        .tracks
        .get(at.0)
        .and_then(|t| t.regions.get(at.1))
        .map(|r| r.params)
    else {
        return;
    };
    change(&mut params, session);
    let region = &mut session.project.tracks[at.0].regions[at.1];
    if region.params != params {
        region.params = params;
        session.project.song_rev += 1;
    }
}

struct Builder<'a, 'b> {
    look: &'a Look<'b>,
    at: Option<(usize, usize)>,
    params: RegionParams,
    kind: RegionKind,
    rows: Div,
    height: f32,
}

impl Builder<'_, '_> {
    fn add(&mut self, label: &str, enabled: bool, field: impl gpui::IntoElement) {
        let row = line(self.look, label, enabled, field);
        self.rows = std::mem::replace(&mut self.rows, div()).child(row);
        self.height += ROW_H;
    }

    fn flag(&mut self, label: &str, id: &'static str, flag: RegionFlag, enabled: bool) {
        let at = self.at;
        let box_ = check(
            self.look,
            id,
            label,
            flag.get(&self.params),
            enabled,
            move |s| {
                if let Some(at) = at {
                    change_region(s, at, |params, s| {
                        flag.toggle(params, &s.project, Some(at));
                    });
                }
            },
        );
        self.add(label, enabled, box_);
    }

    fn number(&mut self, label: &str, id: &'static str, num: RegionNum) {
        let n = num.get(&self.params, &self.kind);
        let enabled = n.enabled;
        let (t, r) = self.at.unwrap_or_default();
        let field = number(self.look, id, n, Param::Region(t, r, num), VALUE_W);
        self.add(label, enabled, field);
    }

    fn popup(
        &mut self,
        label: &str,
        id: &'static str,
        text: impl Into<SharedString>,
        enabled: bool,
        menu: fn(usize, usize) -> InspectorMenu,
    ) {
        let (t, r) = self.at.unwrap_or_default();
        let field = popup(self.look, id, label, text, enabled, menu(t, r));
        self.add(label, enabled, field);
    }
}

/// The box and its height in points.
pub(super) fn section(look: &Look) -> (Div, f32) {
    let open = look.view().inspector.region_open;
    let title = head(look, "region-head", region_line(look), open, |s| {
        s.ui.inspector.region_open = !s.ui.inspector.region_open;
    });
    let column = div().flex().flex_col().flex_shrink_0().child(title);
    if !open {
        return (column, HEAD_H);
    }
    let p = look.project();
    let at = selected_region(look);
    let params = at
        .map(|(t, r)| p.tracks[t].regions[r].params)
        .unwrap_or_default();
    let kind = RegionKind::of(p, at);
    let mut b = Builder {
        look,
        at,
        params,
        kind,
        rows: div().flex().flex_col().flex_shrink_0(),
        height: 0.0,
    };
    b.flag("Mute:", "region_mute", RegionFlag::Mute, kind.has);
    b.flag("Loop:", "region_loop", RegionFlag::Loop, kind.has);
    let quantize = choices::quantize_label(p, &params).to_string();
    b.popup(
        "Quantize:",
        "quantize",
        quantize,
        kind.midi,
        InspectorMenu::Quantize,
    );
    b.number("Q-Swing:", "region_q_swing", RegionNum::Swing);
    b.number("Transpose:", "region_transpose", RegionNum::Transpose);
    b.number("Velocity:", "region_velocity", RegionNum::Velocity);
    // Audio regions: gain, fades and reverse, applied by the engine; the file is not changed.
    b.number("Gain:", "region_gain", RegionNum::Gain);
    b.number("Fade In:", "region_fade_in", RegionNum::FadeIn);
    b.number("Fade Out:", "region_fade_out", RegionNum::FadeOut);
    let curve = choices::curve_label(params.fade_curve);
    b.popup(
        "Curve:",
        "fade_curve",
        curve,
        kind.audio,
        InspectorMenu::Curve,
    );
    b.flag(
        "Reverse:",
        "region_reverse",
        RegionFlag::Reverse,
        kind.audio,
    );
    let xfade = format!("{}:", say("X-Fade"));
    b.flag(&xfade, "region_xfade", RegionFlag::Crossfade, kind.audio);
    let more_open = look.view().inspector.more_open;
    let more = more_row(look, more_open);
    b.rows = b.rows.child(more);
    b.height += ROW_H;
    if more_open {
        let dynamics = dynamics_text(params.midi.dynamics);
        b.popup(
            "Dynamics:",
            "region_dynamics",
            dynamics,
            kind.midi,
            InspectorMenu::Dynamics,
        );
        let gate = gate_text(params.midi.gate);
        b.popup(
            "Gate Time:",
            "region_gate",
            gate,
            kind.midi,
            InspectorMenu::Gate,
        );
        b.flag(
            "Clip Length:",
            "region_clip_length",
            RegionFlag::ClipLength,
            kind.midi,
        );
        b.flag("Score:", "region_score", RegionFlag::Score, kind.midi);
        b.number("Q-Velocity:", "region_q_velocity", RegionNum::QVelocity);
        b.number("Q-Length:", "region_q_length", RegionNum::QLength);
        b.number("Q-Flam:", "region_q_flam", RegionNum::Flam);
        b.number("Q-Range:", "region_q_range", RegionNum::QRange);
        b.number("Q-Strength:", "region_q_strength", RegionNum::Strength);
    }
    let height = HEAD_H + b.height + 4.0;
    (column.child(b.rows).child(div().h(dp(4.0))), height)
}

/// The disclosure of the rest of Logic's region parameters.
fn more_row(look: &Look, open: bool) -> impl gpui::IntoElement {
    use gpui::{InteractiveElement, StatefulInteractiveElement};
    let triangle = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let click = look.act(|s| s.ui.inspector.more_open = !s.ui.inspector.more_open);
    div()
        .id("more")
        .debug_selector(|| "more".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(4.0))
        .h(dp(ROW_H))
        .px(dp(8.0))
        .text_color(look.theme.text_dim)
        .child(icon(triangle, 8.0, look.theme.text_dim))
        .child(say("More"))
        .on_click(move |_, window, cx| click(window, cx))
}
