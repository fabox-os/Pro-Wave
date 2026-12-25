//! A list of rows of one height of which only those in view are built, so that tens of
//! thousands scroll as a few do. GPUI's `uniform_list` with a scrollbar.

use std::ops::Range;

use gpui::{
    div, AnyElement, App, InteractiveElement, ParentElement, ScrollHandle, SharedString, Styled,
    UniformListScrollHandle, Window,
};

use crate::{scrollbar, ScrollAxis};

/// The [`ScrollHandle`] inside a list's handle, which a scrollbar or another view can follow.
pub fn list_scroll(handle: &UniformListScrollHandle) -> ScrollHandle {
    handle.0.borrow().base_handle.clone()
}

/// A list of `count` rows filling its parent. `rows` builds those of a range; all must have the
/// same height, that of the first. `name` is its identity; the scrollbar is `name-v`.
pub fn virtual_list(
    name: &'static str,
    count: usize,
    handle: &UniformListScrollHandle,
    rows: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
) -> gpui::Div {
    let mut list = gpui::uniform_list(name, count, rows)
        .debug_selector(move || name.to_string())
        .track_scroll(handle)
        .size_full();
    // A sideways wheel is not for the rows.
    list.style().restrict_scroll_to_axis = Some(true);
    div()
        .relative()
        .size_full()
        .min_w_0()
        .min_h_0()
        .child(list)
        .child(scrollbar(
            SharedString::from(format!("{name}-v")),
            &list_scroll(handle),
            ScrollAxis::Vertical,
        ))
}
