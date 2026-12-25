//! Selection commands for regions.
use super::common::every_region;
use super::common::locator_bars;
use super::common::select;
use super::common::selection;
use super::common::span;
use super::common::EPS;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::model::Region;
pub use crate::model::TrackKind;
use crate::ViewState;

const GROUP: &str = "Selection";
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Tracks);
    reg.cmd("select.following", "Select All Following", |p, s| {
        let from = from_beat(p, s);
        pick(p, s, |p, at| span(p, at).0 >= from - EPS);
    })
    .key(SHIFT, Key::F);
    reg.cmd(
        "select.following_track",
        "Select All Following of Same Track",
        |p, s| {
            let from = from_beat(p, s);
            let track = selection(p, s).first().map_or(p.selected_track, |r| r.0);
            pick(p, s, |p, at| at.0 == track && span(p, at).0 >= from - EPS);
        },
    )
    .mac_key(CTRL_SHIFT, Key::F);
    reg.cmd(
        "select.inside_locators",
        "Select All Inside Locators",
        |p, s| {
            let (a, b) = locator_bars(p);
            let (a, b) = (p.bar_to_beats(f64::from(a)), p.bar_to_beats(f64::from(b)));
            pick(p, s, |p, at| {
                let (start, end) = span(p, at);
                start < b - EPS && end > a + EPS
            });
        },
    )
    .key(SHIFT, Key::L);
    reg.cmd("select.overlapped", "Select Overlapped Regions", |p, s| {
        pick(p, s, |p, at| {
            let (start, end) = span(p, at);
            (0..p.tracks[at.0].regions.len()).any(|r| {
                let (a, b) = span(p, (at.0, r));
                r != at.1 && a < end - EPS && b > start + EPS
            })
        });
    })
    .key(SHIFT, Key::O);
    reg.cmd("select.muted", "Select Muted Regions", |p, s| {
        pick(p, s, |p, at| region(p, at).params.mute);
    });
    reg.cmd("select.looped", "Select Looped Regions", |p, s| {
        pick(p, s, |p, at| region(p, at).params.loop_beats > 0.0);
    });
    reg.cmd("select.audio", "Select All Audio Regions", |p, s| {
        pick(p, s, |p, at| region(p, at).audio.is_some());
    });
    reg.cmd("select.midi", "Select All MIDI Regions", |p, s| {
        pick(p, s, |p, at| {
            region(p, at).audio.is_none() && p.tracks[at.0].kind != TrackKind::Audio
        });
    });
    reg.cmd("select.empty", "Select Empty Regions", |p, s| {
        pick(p, s, |p, at| {
            let r = region(p, at);
            r.audio.is_none() && r.notes.is_empty() && r.controls.is_empty()
        });
    });
    reg.cmd("select.subpositions", "Select Same Subpositions", |p, s| {
        let at: Vec<f64> = selection(p, s)
            .into_iter()
            .map(|r| subposition(p, r))
            .collect();
        pick(p, s, |p, r| {
            at.iter().any(|a| (a - subposition(p, r)).abs() < 1e-4)
        });
    })
    .key(SHIFT, Key::P);
    reg.cmd(
        "select.same_track",
        "Select All Regions of Same Track",
        |p, s| {
            let tracks: Vec<usize> = match selection(p, s) {
                picked if picked.is_empty() => vec![p.selected_track],
                picked => picked.into_iter().map(|r| r.0).collect(),
            };
            pick(p, s, |_, at| tracks.contains(&at.0));
        },
    );
    reg.cmd("select.invert", "Invert Selection", |p, s| {
        let now = selection(p, s);
        pick(p, s, |_, at| !now.contains(&at));
    });
    reg.cmd("select.first", "Select First Region", |p, s| {
        end_region(p, s, false);
    })
    .key(SHIFT, Key::Home);
    reg.cmd("select.last", "Select Last Region", |p, s| {
        end_region(p, s, true);
    })
    .key(SHIFT, Key::End);
    reg.cmd("select.add_previous", "Toggle Previous Region", |p, s| {
        toggle_beside(p, s, false);
    })
    .key(SHIFT, Key::ArrowLeft)
    .repeats();
    reg.cmd("select.add_next", "Toggle Next Region", |p, s| {
        toggle_beside(p, s, true);
    })
    .key(SHIFT, Key::ArrowRight)
    .repeats();
    reg.cmd(
        "select.at_playhead",
        "Select Regions at Playhead",
        |p, s| {
            let at = p.position_beats;
            pick(p, s, |p, r| {
                let (start, end) = span(p, r);
                start <= at + EPS && end > at + EPS
            });
        },
    );
    reg.cmd("select.scroll_to", "Scroll to Selection", |p, s| {
        if let Some(&at) = selection(p, s).first() {
            let bar = p.beats_to_bar(span(p, at).0) as f32;
            s.tracks.scroll_x = (bar - 1.0).max(0.0) * s.tracks.bar_w;
        }
    })
    .key(SHIFT, Key::Backtick);
}

fn region(p: &Project, (t, r): (usize, usize)) -> &Region {
    &p.tracks[t].regions[r]
}

/// Selects the regions `wanted` takes.
fn pick(p: &mut Project, s: &mut ViewState, wanted: impl Fn(&Project, (usize, usize)) -> bool) {
    let picked: Vec<(usize, usize)> = every_region(p)
        .into_iter()
        .filter(|&at| wanted(p, at))
        .collect();
    select(p, s, &picked);
}

/// Where "following" counts from: the first selected region, else the playhead.
fn from_beat(p: &Project, s: &ViewState) -> f64 {
    let first = selection(p, s)
        .into_iter()
        .map(|at| span(p, at).0)
        .fold(f64::INFINITY, f64::min);
    if first.is_finite() {
        first
    } else {
        p.position_beats
    }
}

/// How far into its bar a region starts.
fn subposition(p: &Project, at: (usize, usize)) -> f64 {
    let start = span(p, at).0;
    start - p.bar_start(start)
}

/// The first or last region of the selected track in time.
fn end_region(p: &mut Project, s: &mut ViewState, last: bool) {
    let t = p.selected_track;
    let Some(track) = p.tracks.get(t) else {
        return;
    };
    let by_start =
        |a: &(usize, &Region), b: &(usize, &Region)| a.1.start_bar.total_cmp(&b.1.start_bar);
    let found = if last {
        track.regions.iter().enumerate().max_by(by_start)
    } else {
        track.regions.iter().enumerate().min_by(by_start)
    };
    if let Some((r, _)) = found {
        select(p, s, &[(t, r)]);
    }
}

/// Adds the region before (or after) the selected ones to the selection, or takes it out.
fn toggle_beside(p: &mut Project, s: &mut ViewState, forward: bool) {
    let picked = selection(p, s);
    let Some(&(t, _)) = picked.first() else {
        return;
    };
    let regions = &p.tracks[t].regions;
    let mut order: Vec<usize> = (0..regions.len()).collect();
    order.sort_by(|&a, &b| regions[a].start_bar.total_cmp(&regions[b].start_bar));
    if !forward {
        order.reverse();
    }
    let last = order.iter().rposition(|r| picked.contains(&(t, *r)));
    if let Some(&next) = last.and_then(|i| order.get(i + 1)) {
        s.tracks.toggle(t, next);
    }
}
