//! What the commands that have no menu entry do.
use crate::model::{Project, Region, Track};
use crate::tracks_area::TrackTool;
use crate::UiState;

/// Bars Fast Rewind and Fast Forward jump by.
const FAST_BARS: f64 = 8.0;

pub fn play_stop(p: &mut Project, _: &mut UiState) {
    p.playing = !p.playing;
}

pub fn play(p: &mut Project, _: &mut UiState) {
    p.playing = true;
}

pub fn stop(p: &mut Project, _: &mut UiState) {
    p.playing = false;
    p.recording = false;
}

pub fn play_from_start(p: &mut Project, _: &mut UiState) {
    p.position_beats = if p.cycle { p.cycle_start } else { 0.0 };
    p.playing = true;
}

/// Moves to the bar line `bars` away; going back from inside a bar stops at its start first.
fn jump_bars(p: &mut Project, bars: f64) {
    let at = p.beats_to_bar(p.position_beats);
    let from = if bars < 0.0 {
        (at - 1e-6).ceil()
    } else {
        (at + 1e-6).floor()
    };
    p.position_beats = p.bar_to_beats((from + bars).max(0.0));
}

pub fn rewind_bar(p: &mut Project, _: &mut UiState) {
    jump_bars(p, -1.0);
}

pub fn forward_bar(p: &mut Project, _: &mut UiState) {
    jump_bars(p, 1.0);
}

pub fn fast_rewind(p: &mut Project, _: &mut UiState) {
    jump_bars(p, -FAST_BARS);
}

pub fn fast_forward(p: &mut Project, _: &mut UiState) {
    jump_bars(p, FAST_BARS);
}

pub fn rewind_beat(p: &mut Project, _: &mut UiState) {
    let unit = p.beat_unit_at(p.position_beats);
    p.position_beats = (p.position_beats - unit).max(0.0);
}

pub fn forward_beat(p: &mut Project, _: &mut UiState) {
    p.position_beats += p.beat_unit_at(p.position_beats);
}

pub fn cycle(p: &mut Project, _: &mut UiState) {
    p.cycle = !p.cycle;
}

pub fn metronome(p: &mut Project, _: &mut UiState) {
    p.metronome = !p.metronome;
}

pub fn count_in(p: &mut Project, _: &mut UiState) {
    p.count_in = !p.count_in;
}

pub fn left_locator(p: &mut Project, _: &mut UiState) {
    let length = (p.cycle_end - p.cycle_start).max(p.bar_len_at(p.position_beats));
    p.cycle_start = p.position_beats;
    if p.cycle_end <= p.cycle_start {
        p.cycle_end = p.cycle_start + length;
    }
}

pub fn right_locator(p: &mut Project, _: &mut UiState) {
    let length = (p.cycle_end - p.cycle_start).max(p.bar_len_at(p.position_beats));
    p.cycle_end = p.position_beats;
    if p.cycle_end <= p.cycle_start {
        p.cycle_start = (p.cycle_end - length).max(0.0);
        p.cycle_end = p.cycle_end.max(p.cycle_start + length);
    }
}

pub fn locators_by_region(p: &mut Project, s: &mut UiState) {
    crate::tracks_area::set_locators_by_region(p, &s.tracks);
}

pub fn panic(_: &mut Project, s: &mut UiState) {
    s.midi_panic = true;
}

fn selected_track(p: &mut Project) -> Option<&mut Track> {
    let i = p.selected_track;
    p.tracks.get_mut(i)
}

pub fn mute_track(p: &mut Project, _: &mut UiState) {
    if let Some(t) = selected_track(p) {
        t.mute = !t.mute;
    }
}

pub fn solo_track(p: &mut Project, _: &mut UiState) {
    if let Some(t) = selected_track(p) {
        t.solo = !t.solo;
    }
}

pub fn input_monitor(p: &mut Project, _: &mut UiState) {
    if let Some(t) = selected_track(p) {
        t.monitor = !t.monitor;
    }
}

pub fn next_track(p: &mut Project, _: &mut UiState) {
    p.selected_track = (p.selected_track + 1).min(p.tracks.len().saturating_sub(1));
}

pub fn previous_track(p: &mut Project, _: &mut UiState) {
    p.selected_track = p.selected_track.saturating_sub(1);
}

fn scale_height(p: &mut Project, factor: f32) {
    if let Some(t) = selected_track(p) {
        t.height = (t.height * factor).clamp(Track::MIN_HEIGHT, Track::MAX_HEIGHT);
    }
}

pub fn taller_track(p: &mut Project, _: &mut UiState) {
    scale_height(p, 1.25);
}

pub fn shorter_track(p: &mut Project, _: &mut UiState) {
    scale_height(p, 0.8);
}

pub fn reset_track_height(p: &mut Project, _: &mut UiState) {
    if let Some(t) = selected_track(p) {
        t.height = 1.0;
    }
}

pub fn reset_volume(p: &mut Project, _: &mut UiState) {
    if let Some(t) = selected_track(p) {
        t.volume_db = 0.0;
    }
}

pub fn center_pan(p: &mut Project, _: &mut UiState) {
    if let Some(t) = selected_track(p) {
        t.pan = 0.0;
    }
}

/// Changes every selected region and has the engine rebuild the song if anything changed.
fn each_region(p: &mut Project, s: &UiState, mut change: impl FnMut(&mut Region) -> bool) {
    let mut changed = false;
    for (t, r) in s.tracks.selection() {
        if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
            changed |= change(region);
        }
    }
    if changed {
        p.song_rev += 1;
    }
}

pub fn repeat_region(p: &mut Project, s: &mut UiState) {
    crate::tracks_area::repeat_selected(p, &mut s.tracks);
}

pub fn mute_region(p: &mut Project, s: &mut UiState) {
    each_region(p, s, |r| {
        r.params.mute = !r.params.mute;
        true
    });
}

/// Loops each selected region up to the next one on its track (four times its length when it is
/// the last), or stops its loop.
pub fn loop_region(p: &mut Project, s: &mut UiState) {
    let selection = s.tracks.selection();
    for (t, r) in selection {
        let Some(region) = p.tracks.get(t).and_then(|t| t.regions.get(r)) else {
            continue;
        };
        let loop_beats = if region.params.loop_beats > 0.0 {
            0.0
        } else {
            let end = p.region_end_beats(region);
            let length = end - p.region_start_beats(region);
            let next = p.tracks[t]
                .regions
                .iter()
                .map(|other| p.region_start_beats(other))
                .filter(|&start| start >= end - 1e-6)
                .fold(f64::INFINITY, f64::min);
            if next.is_finite() {
                (next - end).max(0.0) as f32
            } else {
                (length * 3.0) as f32
            }
        };
        if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
            region.params.loop_beats = loop_beats;
            p.song_rev += 1;
        }
    }
}

pub fn reverse_region(p: &mut Project, s: &mut UiState) {
    each_region(p, s, |r| {
        let audio = r.audio.is_some();
        r.params.reverse ^= audio;
        audio
    });
}

pub fn normalize_region(p: &mut Project, s: &mut UiState) {
    for (t, r) in s.tracks.selection() {
        crate::tracks_area::start_normalize(p, s, t, r);
    }
}

fn transpose(p: &mut Project, s: &UiState, semitones: i8) {
    each_region(p, s, |r| {
        let was = r.params.transpose;
        r.params.transpose = was.saturating_add(semitones).clamp(-96, 96);
        r.params.transpose != was
    });
}

pub fn transpose_up(p: &mut Project, s: &mut UiState) {
    transpose(p, s, 1);
}

pub fn transpose_down(p: &mut Project, s: &mut UiState) {
    transpose(p, s, -1);
}

pub fn octave_up(p: &mut Project, s: &mut UiState) {
    transpose(p, s, 12);
}

pub fn octave_down(p: &mut Project, s: &mut UiState) {
    transpose(p, s, -12);
}

fn nudge(p: &mut Project, s: &UiState, direction: f64) {
    let mut changed = false;
    for (t, r) in s.tracks.selection() {
        let Some(region) = p.tracks.get(t).and_then(|t| t.regions.get(r)) else {
            continue;
        };
        let start = p.region_start_beats(region);
        let moved = (start + direction * p.beat_unit_at(start)).max(0.0);
        let bar = p.beats_to_bar(moved) as f32 + 1.0;
        p.tracks[t].regions[r].start_bar = bar;
        changed = true;
    }
    if changed {
        p.song_rev += 1;
    }
}

pub fn nudge_left(p: &mut Project, s: &mut UiState) {
    nudge(p, s, -1.0);
}

pub fn nudge_right(p: &mut Project, s: &mut UiState) {
    nudge(p, s, 1.0);
}

/// Selects the region after (or before) the selected one on its track, or the first (last) of
/// the selected track.
fn step_region(p: &mut Project, s: &mut UiState, forward: bool) {
    let (track, current) = match s.tracks.selected {
        Some((t, r)) => (t, Some(r)),
        None => (p.selected_track, None),
    };
    let Some(t) = p.tracks.get(track) else {
        return;
    };
    let mut order: Vec<usize> = (0..t.regions.len()).collect();
    order.sort_by(|&a, &b| t.regions[a].start_bar.total_cmp(&t.regions[b].start_bar));
    if !forward {
        order.reverse();
    }
    let next = match current.and_then(|c| order.iter().position(|&i| i == c)) {
        Some(at) => order.get(at + 1),
        None => order.first(),
    };
    if let Some(&region) = next {
        p.selected_track = track;
        s.tracks.select_only(track, region);
    }
}

pub fn next_region(p: &mut Project, s: &mut UiState) {
    step_region(p, s, true);
}

pub fn previous_region(p: &mut Project, s: &mut UiState) {
    step_region(p, s, false);
}

pub fn pointer_tool(_: &mut Project, s: &mut UiState) {
    s.tracks.tool = TrackTool::Pointer;
}

pub fn pencil_tool(_: &mut Project, s: &mut UiState) {
    s.tracks.tool = TrackTool::Pencil;
}

pub fn solo_tool(_: &mut Project, s: &mut UiState) {
    s.tracks.tool = TrackTool::Solo;
}

pub fn fade_tool(_: &mut Project, s: &mut UiState) {
    s.tracks.tool = TrackTool::Fade;
}

pub fn marquee_tool(_: &mut Project, s: &mut UiState) {
    s.tracks.tool = TrackTool::Marquee;
}

pub fn snap(_: &mut Project, s: &mut UiState) {
    s.tracks.mooring.on = !s.tracks.mooring.on;
}

pub fn zoom_tracks_in(_: &mut Project, s: &mut UiState) {
    s.tracks.row_h = (s.tracks.row_h * 1.2).min(crate::tracks_area::MAX_ROW_H);
}

pub fn zoom_tracks_out(_: &mut Project, s: &mut UiState) {
    s.tracks.row_h = (s.tracks.row_h / 1.2).max(crate::tracks_area::MIN_ROW_H);
}
