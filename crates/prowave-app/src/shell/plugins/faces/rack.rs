//! The face of the effects without one of their own: their graph, if any, over one knob for
//! each parameter (for a LADSPA plug-in, for each of its controls).

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::Insert;
use prowave_document::plugins::{self, ControlInfo};
use prowave_engine::FxKind;
use prowave_studio::fxp_common::side_chain_param;
use prowave_ui_kit::{dp, Knob, Taper};

use super::super::face::{Face, CELL_H, CELL_W};
use super::visuals;

const PAD: f32 = 12.0;

fn width_of(kind: FxKind) -> f32 {
    match kind {
        FxKind::ChannelEq | FxKind::MultiEq | FxKind::PultEq | FxKind::KestrelEq => 656.0,
        FxKind::MultiComp => 628.0,
        _ => 600.0,
    }
}

fn has_graph(kind: FxKind) -> bool {
    use FxKind as K;
    matches!(
        kind,
        K::MultiEq
            | K::PultEq
            | K::KestrelEq
            | K::Gate
            | K::Limiter
            | K::MultiComp
            | K::Phaser
            | K::Overdrive
            | K::Filter
    )
}

/// The parameters that get a knob: all but the side chain, which the header chooses.
fn knobs(kind: FxKind) -> Vec<usize> {
    let side = side_chain_param(kind);
    (0..kind.params().len())
        .filter(|&i| Some(i) != side)
        .collect()
}

pub(crate) fn size(insert: &Insert) -> (f32, f32) {
    let kind = insert.kind;
    let width = width_of(kind);
    let cells = match insert.plugin.and_then(plugins::info) {
        Some(info) if kind == FxKind::Plugin => info.controls.len(),
        _ if kind == FxKind::Plugin => 0,
        _ => knobs(kind).len(),
    };
    let per_row = (((width - 2.0 * PAD) / CELL_W) as usize).max(1);
    let rows = cells.div_ceil(per_row);
    let graph = if has_graph(kind) {
        visuals::HEIGHT + 10.0
    } else {
        0.0
    };
    let knobs = (rows as f32 * (CELL_H + 4.0)).max(40.0);
    (width, (2.0 * PAD + graph + knobs).min(560.0))
}

pub(crate) fn draw(face: &Face) -> AnyElement {
    let insert = face.values.insert;
    let width = width_of(insert.kind);
    let graph = visuals::visual(face, width - 2.0 * PAD);
    let mut rack = div().flex().flex_wrap().gap(dp(4.0));
    if insert.kind == FxKind::Plugin {
        match insert.plugin.and_then(plugins::info) {
            None => {
                rack = rack.child(tr(
                    "This plug-in is not on this computer; the sound passes through.",
                ));
            }
            Some(info) if info.controls.is_empty() => {
                rack = rack.child(tr("This plug-in has no settings."));
            }
            Some(info) => {
                for (k, control) in info.controls.iter().enumerate() {
                    rack = rack.child(ladspa(face, k, control.clone()));
                }
            }
        }
    } else {
        for k in knobs(insert.kind) {
            rack = rack.child(face.control(k));
        }
    }
    div()
        .flex()
        .flex_col()
        .gap(dp(10.0))
        .p(dp(PAD))
        .children(graph)
        .child(rack)
        .into_any_element()
}

/// The knob of the `k`th control of a LADSPA plug-in, whose settings are positions from 0 to 1.
fn ladspa(face: &Face, k: usize, control: ControlInfo) -> gpui::Div {
    let norm = face.values.value(k);
    let name: gpui::SharedString = control.name.clone().into();
    let shown = control.clone();
    let text = control.text(control.at_norm(norm));
    let default = control.to_norm(control.clamp(control.default));
    let knob = Knob::new(face.id(format!("knob{k}")), norm, Taper::linear(0.0, 1.0))
        .arc(face.accent)
        .default_value(default)
        .disabled(!face.values.free(k))
        .label(name.clone())
        .format(move |n| shown.text(shown.at_norm(n)))
        .on_edit(face.edit(k));
    face.cell(name, k, knob.into_any_element(), text)
}
