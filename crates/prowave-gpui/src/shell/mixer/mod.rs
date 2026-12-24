//! The Mixer: its menu bar, the column of row labels and the strips. Only the strips in view
//! are made, so that a song with many tracks costs what one screen of strips costs.

mod bar;

use gpui::{div, App, Div, InteractiveElement, ParentElement, Styled};
use prowave_document::fader::db_to_frac;
use prowave_document::model::{Project, TrackKind, MAX_SENDS};
use prowave_studio::keys::command::Scope;
use prowave_studio::mixer::components::Part;
use prowave_studio::mixer::strip_keys;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, scroll_area, DpStyled, Metrics, ScrollAxes};

use super::choices::say;
use super::strip::{strip, Rows, DB_H};
use super::{Look, StripKey};

pub(super) use bar::FILTERS;

/// How much wider a wide channel strip is.
pub(super) const WIDE: f32 = 1.4;
/// The row labels' width where "Gain Reduction" is one of them.
const PANE_BORDER: f32 = 1.0;
const LONG_LABELS_W: f32 = 78.0;

/// The dB figures beside the faders, after Logic.
const FIGURES: [(f32, &str); 9] = [
    (6.0, "6"),
    (3.0, "3"),
    (0.0, "0"),
    (-3.0, "-3"),
    (-6.0, "-6"),
    (-10.0, "-10"),
    (-20.0, "-20"),
    (-40.0, "-40"),
    (-60.0, "∞"),
];

/// The Audio FX and send rows that show all of every strip.
pub(super) fn wanted(p: &Project, keys: &[StripKey]) -> (usize, usize) {
    keys.iter()
        .fold((1, 0), |(inserts, sends), &key| match key {
            StripKey::Track(i) => p.tracks.get(i).map_or((inserts, sends), |t| {
                let own = !matches!(t.kind, TrackKind::Aux | TrackKind::Vca);
                let room = |used: usize, most: usize| (used + 1).min(most);
                (
                    inserts.max(room(t.inserts.len(), prowave_engine::MAX_INSERTS)),
                    sends.max(if own {
                        room(t.sends.len(), MAX_SENDS)
                    } else {
                        0
                    }),
                )
            }),
            StripKey::StereoOut => {
                let used = (p.master_inserts.len() + 1).min(prowave_engine::MAX_INSERTS);
                (inserts.max(used), sends)
            }
            StripKey::Master => (inserts, sends),
        })
}

/// The height the Tracks area keeps over a Mixer that grew for its strips.
const MIN_TRACKS_H: f32 = 100.0;

/// The height of the Mixer pane in a window `height` points tall under its menu bar, where
/// the usual pane is `usual`: it grows until the strips are whole, while the Tracks area
/// keeps some room.
pub fn mixer_pane_height(session: &Session, height: f32, usual: f32, m: &Metrics) -> f32 {
    needed_height(session, m)
        .min(height - m.control_bar_h - MIN_TRACKS_H)
        .max(usual)
}

/// How tall the Mixer has to be for every strip to be whole, with its menu bar.
pub(super) fn needed_height(session: &Session, m: &Metrics) -> f32 {
    let p = &session.project;
    let (inserts, sends) = wanted(p, &strip_keys(p, &session.ui.mixer));
    let rows = Rows {
        inserts,
        sends,
        hidden: session.ui.mixer.hidden,
        icon: true,
    };
    // The pane's top border is inside its height.
    PANE_BORDER + m.toolbar_h + rows.need(m)
}

/// The width of the column of row labels.
fn labels_width(look: &Look) -> f32 {
    if look.view().mixer.hidden.has(Part::GainReduction) {
        look.m.mixer_label_w
    } else {
        LONG_LABELS_W
    }
}

/// The strips that show in `view` points scrolled by `offset`, each `width` wide: the first and
/// one past the last, with a strip to spare on each side.
pub(super) fn visible(count: usize, width: f32, view: f32, offset: f32) -> (usize, usize) {
    let offset = offset.clamp(0.0, (count as f32 * width - view).max(0.0));
    let first = ((offset / width) as usize).saturating_sub(1);
    let last = ((offset + view) / width).ceil() as usize + 1;
    (first.min(count), last.min(count))
}

/// The row labels and the strips, `width` by `height` points.
fn area(look: &Look, cx: &App, width: f32, height: f32) -> Div {
    let mixer = &look.view().mixer;
    let keys = strip_keys(look.project(), mixer);
    let (inserts, sends) = wanted(look.project(), &keys);
    let rows = Rows::fitting(height, &look.m, inserts, sends, mixer.hidden, true);
    let strip_w = if mixer.wide {
        look.m.strip_w * WIDE
    } else {
        look.m.strip_w
    };
    let scrolled = -f32::from(look.scrolls.mixer.offset().x) / look.point;
    let room = width - labels_width(look);
    let (first, last) = visible(keys.len(), strip_w, room, scrolled);
    // The strips out of view are empty room of their width.
    let gap = |strips: usize| {
        div()
            .flex_shrink_0()
            .w(dp(strips as f32 * strip_w))
            .h_full()
    };
    let strips = div()
        .flex()
        .h_full()
        .child(gap(first))
        .children(
            keys[first..last]
                .iter()
                .map(|&key| strip(look, "mixer", key, rows, strip_w)),
        )
        .child(gap(keys.len() - last));
    // The row names stay; the strips scroll sideways under the pointer.
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(labels(look, rows))
        .child(div().flex_1().min_w_0().h_full().child(scroll_area(
            "strips",
            &look.scrolls.mixer,
            ScrollAxes::Horizontal,
            strips,
            cx,
        )))
}

/// The Mixer, `width` by `height` points, with its menu bar.
pub(super) fn content(look: &Look, cx: &App, width: f32, height: f32) -> Div {
    let focus = look.on_shell(|shell, _, _| {
        shell.session.ui.key_commands.memory.focus = Some(Scope::Mixer);
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w_full()
        .h(dp(height))
        .bg(look.theme.mixer_bg)
        // The Mixer's own key commands come first from now on.
        .capture_any_mouse_down(move |_, window, cx| focus(window, cx))
        .child(bar::bar(look, width))
        .child(area(look, cx, width, height - look.m.toolbar_h))
}

/// The Mixer pane of the main window. While the Mixer has a window of its own, the pane says
/// so: two Mixers would be two of every control.
pub(super) fn pane(look: &Look, cx: &App) -> Div {
    let t = look.theme;
    let pane = if look.view().mixer_window.open {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(dp(look.layout.pane_h))
            .bg(t.mixer_bg)
            .text_color(t.text_dim)
            .child(say("The Mixer is open in its own window."))
    } else {
        content(look, cx, look.layout.main_w, look.layout.pane_h)
    };
    pane.border_t_dp(PANE_BORDER).border_color(t.split)
}

fn labels(look: &Look, rows: Rows) -> Div {
    let t = look.theme;
    let line = |text: &'static str, height: f32| {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_end()
            .h(dp(height))
            .pr(dp(6.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .child(say(text))
    };
    // A short fader has room for every other figure only.
    let fader = look.layout.pane_h - look.m.toolbar_h - rows.above(&look.m) - DB_H;
    let step = if fader - Rows::below(&look.m) < 140.0 {
        2
    } else {
        1
    };
    let figures = FIGURES.iter().step_by(step).fold(
        div().relative().flex_1().min_h_0(),
        |column, &(db, figure)| {
            // As the fader places its ticks: the ends are half a cap inside the area.
            let (cap, at) = (look.m.fader_cap_h, 1.0 - db_to_frac(db));
            column.child(
                div()
                    .absolute()
                    .right(dp(6.0))
                    .top(gpui::relative(at))
                    .mt(dp(cap / 2.0 - at * cap - 5.0))
                    .text_size(dp(8.0))
                    .line_height(dp(10.0))
                    .child(figure),
            )
        },
    );
    let rows_named = Part::ALL
        .into_iter()
        .filter(|&part| rows.shows(part))
        .map(|part| {
            let height = rows.height(part, &look.m);
            // The icon needs no name.
            if part == Part::Icon {
                div().flex_shrink_0().h(dp(height))
            } else {
                line(part.name(), height)
            }
        });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(dp(labels_width(look)))
        .h_full()
        .border_r_dp(1.0)
        .border_color(t.split)
        .text_size(dp(10.0))
        .text_color(t.label)
        .children(rows_named)
        .child(line("dB", DB_H))
        .child(figures)
        // R I, M S and the name block below the faders.
        .child(div().h(dp(Rows::below(&look.m))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_strips_in_view_are_made() {
        assert_eq!(visible(64, 69.0, 690.0, 0.0), (0, 11));
        assert_eq!(visible(64, 69.0, 690.0, 690.0), (9, 21));
        // Scrolled past the end: the last screen.
        assert_eq!(visible(64, 69.0, 690.0, 1e6), (53, 64));
        assert_eq!(visible(3, 69.0, 690.0, 0.0), (0, 3));
        assert_eq!(visible(0, 69.0, 690.0, 0.0), (0, 0));
    }
}
