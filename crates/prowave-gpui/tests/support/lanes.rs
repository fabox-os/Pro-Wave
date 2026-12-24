//! Where things are in the Tracks area of a test window, and the pointer on them.

use gpui::{
    point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, VisualTestContext,
};
use prowave_document::model::{Project, TrackKind};
use prowave_gpui::shell::Shell;
use prowave_studio::session::Session;
use prowave_studio::tracks_area::row_layout;

use super::{open_session, read};

/// A project with no audio files: instrument tracks, each with the regions `(bar, bars)`.
pub fn project(tracks: &[&[(f32, f32)]]) -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    for regions in tracks {
        let t = p.add_track(TrackKind::Instrument);
        for &(bar, bars) in *regions {
            p.add_midi_region(t, bar, bars).expect("a region");
        }
    }
    p.selected_track = 0;
    p
}

pub fn open_project(
    cx: &mut TestAppContext,
    p: Project,
) -> (Entity<Shell>, &mut VisualTestContext) {
    let mut session = Session::new(p, "test");
    session.ui.control_on = false;
    // The tests of the other areas are without the Library a new session opens.
    session.ui.show_library = false;
    open_session(cx, session, true)
}

fn points_per_beat(s: &Session) -> f32 {
    s.ui.tracks.bar_w / s.project.bar_len(0) as f32
}

/// The window position of `beat`, `down` points under the top of track `t`'s row.
pub fn lane(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    beat: f64,
    t: usize,
    down: f32,
) -> Point<Pixels> {
    let ppb = read(shell, cx, points_per_beat);
    let top = read(shell, cx, |s| {
        row_layout(&s.project, s.ui.tracks.row_h)[t].0
    });
    let song = cx.debug_bounds("lanes").expect("the lanes are drawn");
    song.origin + point(px(beat as f32 * ppb), px(top + down))
}

/// The window position of the middle of track `t`'s row at `beat`.
pub fn middle(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    beat: f64,
    t: usize,
) -> Point<Pixels> {
    let h = read(shell, cx, |s| {
        row_layout(&s.project, s.ui.tracks.row_h)[t].1
    });
    lane(shell, cx, beat, t, h / 2.0)
}

/// Presses at `from`, moves to `to` in a few steps and lets go there.
pub fn drag_with(
    cx: &mut VisualTestContext,
    from: Point<Pixels>,
    to: Point<Pixels>,
    keys: Modifiers,
) {
    cx.simulate_mouse_move(from, None, keys);
    cx.simulate_mouse_down(from, MouseButton::Left, keys);
    for part in 1..=4 {
        let k = part as f32 / 4.0;
        let at = point(from.x + (to.x - from.x) * k, from.y + (to.y - from.y) * k);
        cx.simulate_mouse_move(at, MouseButton::Left, keys);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, keys);
    cx.run_until_parked();
}

pub fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    drag_with(cx, from, to, Modifiers::none());
}

pub fn click_with(cx: &mut VisualTestContext, at: Point<Pixels>, keys: Modifiers) {
    cx.simulate_mouse_move(at, None, keys);
    cx.simulate_click(at, keys);
    cx.run_until_parked();
}

pub fn click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    click_with(cx, at, Modifiers::none());
}

pub fn double_click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    click_at(cx, at);
    cx.simulate_event(MouseDownEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position: at,
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
    });
    cx.run_until_parked();
}

/// The start and length in bars of every region of track `t`.
pub fn bars(shell: &Entity<Shell>, cx: &mut VisualTestContext, t: usize) -> Vec<(f32, f32)> {
    read(shell, cx, |s| {
        let regions = &s.project.tracks[t].regions;
        regions.iter().map(|r| (r.start_bar, r.len_bars)).collect()
    })
}
