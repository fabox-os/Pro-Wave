//! The global tracks between the ruler and the tracks, in Logic's order: Arrangement, Marker,
//! Movie, Chord, Signature, Tempo. Their names and values stand over the track headers; their
//! lanes are one canvas over the lanes, scrolled along with them.

mod edit;
mod menu;
mod movie;
mod paint;
mod pointer;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, Bounds, Div, HitboxBehavior, InteractiveElement, IntoElement, ParentElement,
    Pixels, Stateful, Styled,
};
use prowave_document::i18n::tr;
use prowave_studio::global_tracks;
use prowave_ui_kit::{dp, Button, DpStyled, Icon, Metrics, Theme};

use super::{beat_width, scroll, Look};
use crate::shell::canvas::Canvas;
use crate::shell::Shell;

pub(in crate::shell) use edit::NameField;
pub(in crate::shell) use pointer::Gesture;

/// One of the global tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Lane {
    Arrangement,
    Marker,
    Movie,
    Chord,
    Signature,
    Tempo,
}

impl Lane {
    /// In the order of the studio's `Shown`.
    pub(in crate::shell) const ALL: [Lane; 6] = [
        Lane::Arrangement,
        Lane::Marker,
        Lane::Movie,
        Lane::Chord,
        Lane::Signature,
        Lane::Tempo,
    ];

    fn name(self) -> &'static str {
        match self {
            Lane::Arrangement => "Arrangement",
            Lane::Marker => "Marker",
            Lane::Movie => "Movie",
            Lane::Chord => "Chord",
            Lane::Signature => "Signature",
            Lane::Tempo => "Tempo",
        }
    }

    /// What tests know the lane and its header by.
    fn selector(self) -> (&'static str, &'static str) {
        match self {
            Lane::Arrangement => ("global-arrangement", "global-header-arrangement"),
            Lane::Marker => ("global-marker", "global-header-marker"),
            Lane::Movie => ("global-movie", "global-header-movie"),
            Lane::Chord => ("global-chord", "global-header-chord"),
            Lane::Signature => ("global-signature", "global-header-signature"),
            Lane::Tempo => ("global-tempo", "global-header-tempo"),
        }
    }

    fn height(self, m: &Metrics) -> f32 {
        match self {
            Lane::Movie => m.global_movie_h,
            Lane::Tempo => m.global_tempo_h,
            _ => m.global_h,
        }
    }
}

/// The shown global tracks, each with its top and height under the ruler.
pub(in crate::shell) fn rows(s: &prowave_studio::ViewState, m: &Metrics) -> Vec<(Lane, f32, f32)> {
    let mut top = 0.0;
    Lane::ALL
        .into_iter()
        .zip(global_tracks::shown(s))
        .filter(|&(_, on)| on)
        .map(|(lane, _)| {
            let row = (lane, top, lane.height(m));
            top += row.2;
            row
        })
        .collect()
}

/// What the global tracks keep between frames, besides the session's view state.
#[derive(Default)]
pub(in crate::shell) struct State {
    pub(in crate::shell) gesture: Option<Gesture>,
    /// What the pointer is over, for its shape and the lit tempo point.
    pub(in crate::shell) hot: Option<(Lane, pointer::Hit)>,
    /// The part of the window the lanes show in, at the last frame.
    pub(in crate::shell) view: Rc<Cell<Bounds<Pixels>>>,
    /// The field renaming a marker or a section.
    pub(in crate::shell) field: Option<NameField>,
}

/// The row of the global tracks, when any is shown.
pub(super) fn global_row(look: &Look) -> Option<Stateful<Div>> {
    let rows = rows(look.view(), &look.m);
    let &(_, top, height) = rows.last()?;
    let shell = look.shell.clone();
    let header = look.view().view.track_header;
    Some(
        div()
            .id("global-row")
            .debug_selector(|| "global-row".to_string())
            .flex()
            .flex_shrink_0()
            .h(dp(top + height))
            .on_scroll(scroll::wheel(look))
            .on_pinch(scroll::pinch(look))
            // A press anywhere else lets go of the chosen section and chord.
            .on_mouse_down_out(move |_, _, cx| {
                shell.update(cx, |shell, cx| shell.global_let_go(cx));
            })
            .children(header.then(|| headers(look, &rows)))
            .children(header.then(|| div().flex_shrink_0().w(dp(1.0)).bg(look.theme.header_line)))
            .child(lanes(look, &rows)),
    )
}

/// The names of the tracks, with what each reads at the playhead.
fn headers(look: &Look, rows: &[(Lane, f32, f32)]) -> Div {
    let width = super::header_width(look);
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(width))
        .children(rows.iter().map(|&(lane, _, h)| header(look, lane, h)))
}

fn header(look: &Look, lane: Lane, height: f32) -> Div {
    let (t, m) = (look.theme, look.m);
    let p = look.project();
    let right = |text: String, color| {
        div()
            .flex_shrink_0()
            .text_size(dp(11.0))
            .text_color(color)
            .child(text)
    };
    let value = match lane {
        Lane::Marker => p
            .marker_at(p.position_beats)
            .map(|i| right(p.markers[i].name.clone(), t.label)),
        Lane::Chord => p
            .chord_at(p.position_beats)
            .map(|i| right(p.chords[i].name(p.spells_flats()), t.label)),
        Lane::Signature => {
            let (num, den) = p.signature_of_bar(p.beats_to_bar(p.position_beats) as u32);
            Some(right(format!("{num}/{den}"), t.label))
        }
        Lane::Tempo => {
            let (lo, hi) = prowave_studio::tempo_track::range(p);
            let shown = look.view().tracks.global.tempo_range.unwrap_or((lo, hi));
            Some(right(format!("{:.0}–{:.0}", shown.0, shown.1), t.label))
        }
        Lane::Arrangement | Lane::Movie => None,
    };
    let add = match lane {
        Lane::Arrangement => Some(("global-add-arrangement", "Add Section")),
        Lane::Chord => Some(("global-add-chord", "Add Chord")),
        Lane::Signature => Some(("global-add-signature", "Add Signature")),
        _ => None,
    };
    let add = add.map(|(id, label)| {
        Button::new(id)
            .icon(Icon::Plus, 11.0)
            .label(tr(label))
            .tooltip(tr(label))
            .on_click(look.act(move |s| pointer::add(s, lane)))
    });
    let name = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(
            div()
                .text_size(dp(13.0))
                .line_height(dp(16.0))
                .text_color(t.text)
                .child(tr(lane.name())),
        )
        .children((lane == Lane::Tempo).then(|| {
            div()
                .debug_selector(|| "global-tempo-now".to_string())
                .text_size(dp(11.0))
                .line_height(dp(14.0))
                .text_color(t.tempo_line)
                .child(format!("{:.1} bpm", p.tempo_at(p.position_beats)))
        }));
    let selector = lane.selector().1;
    div()
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(6.0))
        .pl(dp(m.global_inset))
        .pr(dp(8.0))
        .h(dp(height))
        .bg(t.header)
        .border_b_dp(1.0)
        .border_color(t.header_line)
        .child(name)
        .children(value)
        .children(add)
}

/// The lanes: the canvas under the pointer, and what is open over it.
fn lanes(look: &Look, rows: &[(Lane, f32, f32)]) -> Div {
    let shell = look.shell.clone();
    let view = look.tracks.global.view.clone();
    let picture = canvas(
        move |bounds, window, _| {
            view.set(bounds);
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        },
        move |bounds, hitbox, window, cx| {
            let theme = *cx.global::<Theme>();
            let metrics = *cx.global::<Metrics>();
            shell.update(cx, |shell, cx| {
                let waker = shell.waker();
                let mut c = Canvas::new(window, cx, bounds.origin);
                paint::lanes(shell, &mut c, theme, &metrics, &waker);
                window.set_cursor_style(shell.global_cursor(), &hitbox);
            });
            pointer::listen(&shell, hitbox, bounds.origin, window);
        },
    )
    .absolute()
    .size_full();
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .children(rows.iter().map(|&(lane, top, h)| {
            let selector = lane.selector().0;
            div()
                .debug_selector(move || selector.to_string())
                .absolute()
                .left_0()
                .right_0()
                .top(dp(top))
                .h(dp(h))
        }))
        .child(picture.into_any_element())
        .children(edit::name_field(look, rows))
        .children(edit::signature_editor(look, rows))
}

/// Where the lanes' beats lie across the canvas.
#[derive(Clone, Copy)]
pub(super) struct Across {
    /// Points in a quarter note.
    pub ppb: f32,
    pub scroll: f32,
    pub width: f32,
}

impl Across {
    pub fn of(shell: &Shell, width: f32) -> Self {
        Self {
            ppb: beat_width(&shell.session),
            scroll: shell.session.ui.tracks.scroll_x,
            width,
        }
    }

    pub fn x_of(&self, beat: f64) -> f32 {
        beat as f32 * self.ppb - self.scroll
    }

    pub fn beat_of(&self, x: f32) -> f64 {
        f64::from((x + self.scroll) / self.ppb).max(0.0)
    }
}
