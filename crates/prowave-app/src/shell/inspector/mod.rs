//! The inspector: the Region and Track boxes, then the selected track's strip and its output.
//! It scrolls as one column when the window is short.

mod menus;
mod region;
mod rows;
mod track;

use gpui::{
    div, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
};
use prowave_studio::mixer::components::Hidden;
use prowave_ui_kit::{dp, scrollbar, DpStyled, ScrollAxis};

use super::choices::say;
use super::strip::{strip, Rows};
use super::{mixer, Look, StripKey};

pub(super) use menus::InspectorMenu;

/// The least height of the two strips, as in the egui app.
const STRIPS_MIN_H: f32 = 430.0;

/// The selected region, if it is there.
fn selected_region(look: &Look) -> Option<(usize, usize)> {
    let p = look.project();
    look.view()
        .tracks
        .selected
        .filter(|&(t, r)| p.tracks.get(t).is_some_and(|tr| r < tr.regions.len()))
}

/// The selected region's name; with none selected, what new regions start from.
pub(super) fn region_line(look: &Look) -> SharedString {
    let region = selected_region(look).map(|(t, r)| &look.project().tracks[t].regions[r]);
    let name = match region {
        Some(region) => region.name.clone(),
        None => say("MIDI Defaults").to_string(),
    };
    format!("{} {name}", say("Region:")).into()
}

pub(super) fn inspector(look: &Look) -> Div {
    let t = look.theme;
    let p = look.project();
    let selected = (!p.tracks.is_empty()).then(|| p.selected_track.min(p.tracks.len() - 1));
    let (region, region_h) = region::section(look);
    let (track, track_h) = match selected {
        Some(i) => track::section(look, i),
        None => (div(), 0.0),
    };
    // The strips take what the boxes leave of the window, and never less than a whole strip.
    let keys: Vec<StripKey> = selected
        .map(StripKey::Track)
        .into_iter()
        .chain([StripKey::StereoOut])
        .collect();
    let left = look.layout.height - look.m.control_bar_h - region_h - track_h;
    let height = left.max(STRIPS_MIN_H);
    let (inserts, sends) = mixer::wanted(p, &keys);
    let rows = Rows::fitting(height, &look.m, inserts, sends, Hidden::default(), false);
    let width = (look.m.inspector_w - 1.0) / 2.0;
    let strips = div()
        .flex()
        .flex_shrink_0()
        .h(dp(height))
        .border_t_dp(1.0)
        .border_color(t.split)
        .children(
            keys.into_iter()
                .map(|key| strip(look, "inspector", key, rows, width)),
        );
    let column = div()
        .id("inspector")
        .debug_selector(|| "inspector".to_string())
        .flex()
        .flex_col()
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&look.scrolls.inspector)
        .child(region.text_size(dp(rows::TEXT)))
        .child(track.text_size(dp(rows::TEXT)))
        .child(strips);
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(look.m.inspector_w))
        .h_full()
        .bg(t.inspector)
        .border_r_dp(1.0)
        .border_color(t.split)
        .child(column)
        .child(scrollbar(
            "inspector-v",
            &look.scrolls.inspector,
            ScrollAxis::Vertical,
        ))
}
