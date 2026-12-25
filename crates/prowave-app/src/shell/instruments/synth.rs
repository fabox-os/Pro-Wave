//! What a software instrument's window shows: the settings in their sections, and the views
//! some instruments draw themselves (drawbars, pads, router). `synth_more.rs` has Alchemy,
//! Ultrabeat and the orchestra. The Electric Piano's window is here too.

use std::ops::Range;

use gpui::{div, AnyElement, IntoElement, ParentElement, SharedString, Styled};
use prowave_document::i18n::tr;
use prowave_document::model::Project;
use prowave_document::synth_use::SynthUse;
use prowave_studio::inspector::number::{piano_text, PIANO_ROWS};
use prowave_studio::instrument_slot::{current, Instrument};
use prowave_studio::prowave_instruments::{es2, organ, sculpture, Kind, ParamKind, ParamSpec};
use prowave_studio::session::Session;
use prowave_studio::synth_window::dials;
use prowave_ui_kit::{dp, Knob, Taper};

use super::follow::State;
use super::pads::{self, ACCENT};
use super::parts::{self, body, boxed, caption, knob_cell, line, weak};
use super::{hosted, synth_more};
use crate::shell::canvas::colour;
use crate::shell::{Look, ShellPanel};

/// The size of the window of `track`'s instrument.
pub(super) fn size(p: &Project, track: usize) -> (f32, f32) {
    match p.tracks.get(track).map(current) {
        Some(Instrument::Hosted(_)) => (540.0, 460.0),
        Some(Instrument::Plugin(_)) => (1060.0, 700.0),
        _ => (PIANO_ROWS.len() as f32 * dials::KNOB_SIZE.0 + 60.0, 130.0),
    }
}

pub(super) fn content(
    look: &Look,
    track: usize,
    state: &State,
    panel: &ShellPanel,
    height: f32,
) -> gpui::Div {
    let Some(t) = look.project().tracks.get(track) else {
        return div();
    };
    match (current(t), t.synth.as_ref()) {
        (Instrument::Hosted(plugin), _) => {
            hosted::content(look, track, plugin, state, panel, height)
        }
        (Instrument::Plugin(_), Some(synth)) => instrument(look, track, synth, state),
        _ => match t.epiano {
            Some(piano) => electric_piano(look, track, piano.params),
            None => div(),
        },
    }
}

/// The settings of the synth of `track` in the session.
pub(super) fn synth_of(session: &mut Session, track: usize) -> Option<&mut SynthUse> {
    session.project.tracks.get_mut(track)?.synth.as_mut()
}

/// Sets setting `index` of the synth of `track`.
pub(super) fn set(track: usize, index: usize) -> impl Fn(&mut Session, f32) + Clone + 'static {
    move |session, value| {
        if let Some(synth) = synth_of(session, track) {
            synth.set(index, value);
        }
    }
}

pub(super) fn id(track: usize, what: impl std::fmt::Display) -> SharedString {
    format!("synth{track}-{what}").into()
}

/// The whole window of a software instrument.
fn instrument(look: &Look, track: usize, s: &SynthUse, state: &State) -> gpui::Div {
    let all = 0..prowave_studio::prowave_instruments::params(s.kind).len();
    let keep = |spec: &ParamSpec| dials::shown(s, spec);
    let sections = |range: Range<usize>| sections(look, track, s, range, &keep);
    match s.kind {
        Kind::Organ => body().child(drawbars(look, track, s)).child(sections(all)),
        Kind::Es2 => body().child(sections(all)).child(
            line()
                .items_start()
                .child(vector(look, track, s))
                .child(router(look, track, s)),
        ),
        Kind::Sculpture => body().child(
            line()
                .items_start()
                .child(material(look, track, s))
                .child(sections(all)),
        ),
        Kind::Alchemy => synth_more::alchemy(look, track, s),
        Kind::Ultrabeat => synth_more::ultrabeat(look, track, s, state),
        Kind::Strings | Kind::Horns => synth_more::orchestra(look, track, s),
        Kind::RetroSynth | Kind::Clav => body().child(sections(all)),
    }
}

/// The settings of `range` that `keep` lets through, each section in its own box, as many boxes
/// in a row as fit.
pub(super) fn sections(
    look: &Look,
    track: usize,
    s: &SynthUse,
    range: Range<usize>,
    keep: &dyn Fn(&ParamSpec) -> bool,
) -> gpui::Div {
    let mut column = div().flex().flex_col().flex_none().gap(dp(6.0));
    for row in dials::section_rows(s, range, keep, 6.0) {
        let boxes = row.into_iter().map(|(title, settings)| {
            let controls = settings.into_iter().map(|i| control(look, track, s, i));
            boxed(look.theme, tr(title)).child(line().items_start().children(controls))
        });
        column = column.child(line().items_start().children(boxes));
    }
    column
}

/// One setting as a knob, a list or a box to tick.
pub(super) fn control(look: &Look, track: usize, s: &SynthUse, index: usize) -> AnyElement {
    let Some(spec) = prowave_studio::prowave_instruments::params(s.kind).get(index) else {
        return div().into_any_element();
    };
    let value = s.get(index);
    let name = tr(spec.name);
    let (w, h) = dials::KNOB_SIZE;
    let cell = |width: f32| {
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .gap(dp(4.0))
            .w(dp(width))
            .h(dp(h))
    };
    match spec.kind {
        ParamKind::Knob(_) | ParamKind::Log(_) | ParamKind::Int(_) => {
            let taper = Taper::mapped(
                move |v| dials::position(spec, v),
                move |t| dials::value_at(spec, t),
            );
            let mut knob = Knob::new(id(track, index), value, taper)
                .arc(ACCENT)
                .default_value(spec.default)
                .travel(150.0)
                .label(name)
                .tooltip(name)
                .on_edit(parts::held(&look.shell, set(track, index)));
            if spec.min < 0.0 && spec.max > 0.0 {
                knob = knob.bipolar();
            }
            knob_cell(look.theme, name, knob, dials::text(spec, value)).into_any_element()
        }
        ParamKind::Choice(names) => {
            let names = names.iter().map(|n| tr(n).to_string()).collect();
            let choose = set(track, index);
            cell(dials::LIST_WIDTH)
                .child(caption(look.theme, name))
                .child(parts::list(
                    &look.shell,
                    id(track, index),
                    names,
                    value as usize,
                    dials::LIST_WIDTH - 8.0,
                    move |session, i| choose(session, i as f32),
                ))
                .into_any_element()
        }
        ParamKind::Toggle => {
            let choose = set(track, index);
            cell(w)
                .child(caption(look.theme, name))
                .child(parts::check(
                    look,
                    id(track, index),
                    "",
                    value >= 0.5,
                    move |session, on| choose(session, f32::from(u8::from(on))),
                ))
                .into_any_element()
        }
        ParamKind::Hidden => div().into_any_element(),
    }
}

/// The nine drawbars of the organ, coloured as on the console.
fn drawbars(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let bars =
        organ::FOOTAGES
            .iter()
            .zip(dials::DRAWBARS)
            .enumerate()
            .map(|(i, (footage, color))| {
                let index = organ::BAR1 + i;
                pads::drawbar(
                    look,
                    id(track, format!("bar{i}")),
                    footage,
                    colour(color),
                    s.get(index),
                    set(track, index),
                )
            });
    boxed(look.theme, tr("Drawbars")).child(line().children(bars))
}

/// A setting as a small number that can be dragged or typed.
pub(super) fn number(
    look: &Look,
    track: usize,
    s: &SynthUse,
    index: usize,
    speed: f32,
) -> AnyElement {
    let Some(spec) = prowave_studio::prowave_instruments::params(s.kind).get(index) else {
        return div().into_any_element();
    };
    // A setting that moves by ones or more is a whole number.
    let decimals = if speed >= 0.1 && speed != 0.2 { 0 } else { 2 };
    parts::number(
        look,
        id(track, format!("n{index}")),
        s.get(index),
        (spec.min, spec.max),
        speed,
        46.0,
        move |v| format!("{v:.decimals$}"),
        set(track, index),
    )
    .into_any_element()
}

/// A cell of a table `width` points wide.
pub(super) fn cell(width: f32) -> gpui::Div {
    div().flex().flex_shrink_0().items_center().w(dp(width))
}

/// ES2's vector envelope: the pad's start place, and the time and place of every point.
fn vector(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let place = (
        (s.get(es2::PAD_X) + 1.0) / 2.0,
        (1.0 - s.get(es2::PAD_Y)) / 2.0,
    );
    let corners = ["1".into(), "2".into(), String::new(), "3".into()];
    let pad = pads::xy(
        look,
        id(track, "vector"),
        150.0,
        corners,
        place,
        move |session, x, y| {
            if let Some(synth) = synth_of(session, track) {
                synth.set(es2::PAD_X, x * 2.0 - 1.0);
                synth.set(es2::PAD_Y, 1.0 - y * 2.0);
            }
        },
    );
    let titles = [tr("Point"), tr("Time"), "X", "Y"];
    let head = line().children(titles.map(|t| cell(46.0).child(weak(look.theme, t))));
    let rows = (0..es2::VECTOR_POINTS).map(|point| {
        let mut row = line().child(cell(46.0).child(format!("{}", point + 1)));
        for field in 0..es2::POINT_FIELDS {
            let index = es2::VECTOR_FIRST + point * es2::POINT_FIELDS + field;
            // The first point is where the envelope starts: it takes no time.
            row = row.child(if point == 0 && field == 0 {
                cell(46.0).child("–")
            } else {
                cell(46.0).child(number(look, track, s, index, 0.01))
            });
        }
        row
    });
    boxed(look.theme, tr("Vector Pad"))
        .child(pad)
        .child(head)
        .children(rows)
}

/// ES2's router: ten slots, each sending a source to a destination by an amount.
fn router(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let titles = [
        ("#".to_string(), 24.0),
        (tr("Destination").to_string(), 128.0),
        (tr("Source").to_string(), 108.0),
        (tr("Amount").to_string(), 46.0),
    ];
    let head = line().children(titles.map(|(t, w)| cell(w).child(weak(look.theme, t))));
    let rows = (0..es2::ROUTER_SLOTS).map(|slot| {
        let at = es2::ROUTER_FIRST + slot * es2::SLOT_FIELDS;
        line()
            .child(cell(24.0).child(format!("{}", slot + 1)))
            .child(cell(128.0).child(choice(look, track, s, at + 1, 120.0)))
            .child(cell(108.0).child(choice(look, track, s, at, 100.0)))
            .child(cell(46.0).child(number(look, track, s, at + 2, 0.005)))
    });
    boxed(look.theme, tr("Router")).child(head).children(rows)
}

/// A list without a caption, for the cells of a table.
fn choice(look: &Look, track: usize, s: &SynthUse, index: usize, width: f32) -> AnyElement {
    let spec = prowave_studio::prowave_instruments::params(s.kind).get(index);
    let Some(ParamKind::Choice(names)) = spec.map(|p| p.kind) else {
        return div().into_any_element();
    };
    let names = names.iter().map(|n| tr(n).to_string()).collect();
    let choose = set(track, index);
    parts::list(
        &look.shell,
        id(track, format!("cell{index}")),
        names,
        s.get(index) as usize,
        width,
        move |session, i| choose(session, i as f32),
    )
    .into_any_element()
}

/// Sculpture's material pad: the string moves between four materials.
fn material(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let place = (s.get(sculpture::MATERIAL_X), s.get(sculpture::MATERIAL_Y));
    let corners = [tr("Nylon"), tr("Steel"), tr("Wood"), tr("Glass")].map(String::from);
    let pad = pads::xy(
        look,
        id(track, "material"),
        170.0,
        corners,
        place,
        move |session, x, y| {
            if let Some(synth) = synth_of(session, track) {
                synth.set(sculpture::MATERIAL_X, x);
                synth.set(sculpture::MATERIAL_Y, y);
            }
        },
    );
    boxed(look.theme, tr("Material")).child(pad)
}

/// The Electric Piano's dials as knobs. The dials are the Inspector's.
fn electric_piano(
    look: &Look,
    track: usize,
    params: [f32; prowave_engine::epiano::PARAMS],
) -> gpui::Div {
    let defaults = prowave_engine::epiano::defaults();
    let knobs = PIANO_ROWS
        .into_iter()
        .map(|(dial, name, per_unit, (low, high))| {
            let steps = (params[dial] * per_unit).round();
            let label = tr(name).trim_end_matches([':', '：']);
            let set = move |session: &mut Session, value: f32| {
                let t = session.project.tracks.get_mut(track);
                if let Some(piano) = t.and_then(|t| t.epiano.as_mut()) {
                    let mut params = piano.params;
                    params[dial] = value.round() / per_unit;
                    piano.params = prowave_engine::epiano::clamp(params);
                }
            };
            let knob = Knob::new(
                id(track, format!("piano{dial}")),
                steps,
                Taper::linear(low as f32, high as f32),
            )
            .arc(ACCENT)
            .default_value((defaults[dial] * per_unit).round())
            .travel(150.0)
            .label(label)
            .on_edit(parts::held(&look.shell, set));
            knob_cell(look.theme, label, knob, piano_text(dial, steps as i32))
        });
    body().child(boxed(look.theme, tr("Electric Piano")).child(line().children(knobs)))
}
