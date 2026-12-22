//! Moving about the Tracks area: pages, zooms, navigation snapshots and tools.
use super::common::{selection, span};
use super::Reg;
use crate::keys::command::{Command, Scope};
use crate::model::{Project, Track};
use crate::tracks_area::{zoom_to_fit, TrackTool, TracksView};
use crate::UiState;

/// The most navigation snapshots kept.
const MOST_SNAPSHOTS: usize = 32;
/// How far a page up or down scrolls, in points.
const PAGE_H: f32 = 400.0;

/// The zoom and scroll of the Tracks area: bar width, row height, scroll x and y.
pub(crate) type Snapshot = [f32; 4];

pub(super) fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, "Navigate", Scope::Global);
    reg.cmd("nav.fit_locators", "Zoom to Fit Locators", |p, s| {
        fit(p, s, (p.cycle_start, p.cycle_end));
        store(s);
    });
    reg.cmd(
        "nav.toggle_fit",
        "Toggle Zoom to Fit Selection or All Contents",
        toggle_fit,
    );
    reg.cmd("nav.store", "Store Navigation Snapshot", |_, s| store(s));
    reg.cmd("nav.back", "Navigation: Back", |_, s| travel(s, false));
    reg.cmd("nav.forward", "Navigation: Forward", |_, s| travel(s, true));
    reg.cmd("nav.page_up", "Page Up", |_, s| {
        s.tracks.scroll_y = (s.tracks.scroll_y - PAGE_H).max(0.0);
    })
    .repeats();
    reg.cmd("nav.page_down", "Page Down", |p, s| {
        let tallest = p.tracks.len() as f32 * s.tracks.row_h * Track::MAX_HEIGHT;
        s.tracks.scroll_y = (s.tracks.scroll_y + PAGE_H).min(tallest);
    })
    .repeats();
    reg.cmd("nav.page_left", "Page Left", |_, s| {
        s.tracks.scroll_x = (s.tracks.scroll_x - s.tracks.lanes_w).max(0.0);
    })
    .repeats();
    reg.cmd("nav.page_right", "Page Right", |_, s| {
        s.tracks.scroll_x += s.tracks.lanes_w;
    })
    .repeats();
    reg.cmd("nav.track_zoom_in", "Individual Track Zoom In", |p, _| {
        height(p, |h| h * 1.25)
    })
    .repeats();
    reg.cmd("nav.track_zoom_out", "Individual Track Zoom Out", |p, _| {
        height(p, |h| h / 1.25)
    })
    .repeats();
    reg.cmd(
        "nav.track_zoom_reset",
        "Reset Individual Track Zoom",
        |p, _| height(p, |_| 1.0),
    );
    reg.cmd("nav.next_tool", "Set Next Tool", |_, s| tool(s, 1));
    reg.cmd("nav.previous_tool", "Set Previous Tool", |_, s| {
        tool(s, TrackTool::MENU.len() - 1);
    });
}

/// Fills the width of the lanes with the song between two positions (in quarter notes).
fn fit(p: &Project, s: &mut UiState, (start, end): (f64, f64)) {
    if !start.is_finite() || end <= start {
        return;
    }
    let (from, to) = (p.beats_to_bar(start) as f32, p.beats_to_bar(end) as f32);
    let width = s.tracks.lanes_w.max(400.0);
    let fresh = TracksView::default();
    let bar_w = width / (to - from).max(1.0 / 16.0);
    s.tracks.bar_w = bar_w.clamp(fresh.bar_w / 16.0, fresh.bar_w * 32.0);
    s.tracks.scroll_x = from * s.tracks.bar_w;
}

/// Zooms to the selection; when the view already shows it, to the whole song.
fn toggle_fit(p: &mut Project, s: &mut UiState) {
    let spans: Vec<(f64, f64)> = selection(p, s).into_iter().map(|at| span(p, at)).collect();
    let start = spans.iter().fold(f64::INFINITY, |a, x| a.min(x.0));
    let end = spans.iter().fold(0.0f64, |a, x| a.max(x.1));
    let before = (s.tracks.bar_w, s.tracks.scroll_x);
    fit(p, s, (start, end));
    let moved = (s.tracks.bar_w - before.0).abs() + (s.tracks.scroll_x - before.1).abs();
    if moved < 0.5 {
        let width = s.tracks.lanes_w.max(400.0);
        zoom_to_fit(p, &mut s.tracks, width);
    }
}

fn snapshot(s: &UiState) -> Snapshot {
    let t = &s.tracks;
    [t.bar_w, t.row_h, t.scroll_x, t.scroll_y]
}

fn store(s: &mut UiState) {
    let now = snapshot(s);
    let m = &mut s.key_commands.memory;
    // Storing after going back drops what was ahead.
    m.snapshots.truncate(m.snapshot_at.map_or(0, |at| at + 1));
    if m.snapshots.last() != Some(&now) {
        m.snapshots.push(now);
    }
    if m.snapshots.len() > MOST_SNAPSHOTS {
        m.snapshots.remove(0);
    }
    m.snapshot_at = Some(m.snapshots.len() - 1);
}

/// Goes to the stored view before or after the current one.
fn travel(s: &mut UiState, forward: bool) {
    let now = snapshot(s);
    let m = &mut s.key_commands.memory;
    let Some(at) = m.snapshot_at else { return };
    let next = if forward {
        (at + 1).min(m.snapshots.len().saturating_sub(1))
    } else if m.snapshots.get(at) != Some(&now) {
        // The view moved since: back returns to the snapshot first.
        at
    } else {
        at.saturating_sub(1)
    };
    let Some(&[bar_w, row_h, x, y]) = m.snapshots.get(next) else {
        return;
    };
    m.snapshot_at = Some(next);
    let t = &mut s.tracks;
    (t.bar_w, t.row_h, t.scroll_x, t.scroll_y) = (bar_w, row_h, x, y);
}

/// Changes the height of the selected track alone.
fn height(p: &mut Project, change: impl Fn(f32) -> f32) {
    if let Some(t) = p.tracks.get_mut(p.selected_track) {
        t.height = change(t.height).clamp(Track::MIN_HEIGHT, Track::MAX_HEIGHT);
    }
}

fn tool(s: &mut UiState, by: usize) {
    let tools = TrackTool::MENU;
    let at = tools.iter().position(|t| *t == s.tracks.tool).unwrap_or(0);
    s.tracks.tool = tools[(at + by) % tools.len()];
}
