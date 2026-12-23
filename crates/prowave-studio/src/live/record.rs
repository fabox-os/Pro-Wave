//! Record Performance: what the grid plays is written to the Tracks area as regions, replacing
//! what was there.
use super::cell;
use super::control::State;
use super::LiveCell;
pub use crate::model::Project;
use crate::model::Region;

/// A loop that played from beat `from` to beat `to`; it was started at beat `origin`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stretch {
    row: usize,
    scene: u8,
    origin: f64,
    from: f64,
    to: f64,
}

/// A performance being recorded.
#[derive(Default)]
pub struct Take {
    /// The transport has run since the recording started: its stopping ends the take.
    ran: bool,
    open: Vec<Stretch>,
    done: Vec<Stretch>,
}

/// The most loop passes written for one stretch.
const MAX_PASSES: usize = 4096;

impl Take {
    fn close(&mut self, row: usize, at: f64) {
        if let Some(i) = self.open.iter().position(|s| s.row == row) {
            let mut stretch = self.open.swap_remove(i);
            stretch.to = at;
            if stretch.to - stretch.from > 1e-3 {
                self.done.push(stretch);
            }
        }
    }
}

impl State {
    pub fn recording(&self) -> bool {
        self.take.is_some()
    }

    /// Starts recording what plays from now on.
    pub fn record(&mut self, p: &Project) {
        let now = p.position_beats;
        let open = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row, r)| {
                let (scene, origin) = r.playing?;
                Some(Stretch {
                    row,
                    scene,
                    origin,
                    from: now,
                    to: now,
                })
            })
            .collect();
        self.changes.clear();
        self.take = Some(Take {
            ran: p.playing,
            open,
            done: Vec::new(),
        });
    }

    /// Ends the recording and writes it to the tracks. Says whether anything was written.
    pub fn end_record(&mut self, p: &mut Project) -> bool {
        let Some(mut take) = self.take.take() else {
            return false;
        };
        let now = p.position_beats;
        let rows: Vec<usize> = take.open.iter().map(|s| s.row).collect();
        for row in rows {
            take.close(row, now);
        }
        for stretch in &take.done {
            write(p, stretch);
        }
        if !take.done.is_empty() {
            p.song_rev += 1;
        }
        !take.done.is_empty()
    }
}

/// Once per frame: notes what started and stopped, and ends the recording with the transport.
pub fn follow(p: &mut Project, live: &mut State) {
    let changes = std::mem::take(&mut live.changes);
    let Some(take) = live.take.as_mut() else {
        return;
    };
    for change in changes {
        take.close(change.row, change.at);
        if let Some(scene) = change.scene {
            take.open.push(Stretch {
                row: change.row,
                scene,
                origin: change.at,
                from: change.at,
                to: change.at,
            });
        }
    }
    take.ran |= p.playing;
    // Recording can be turned on before anything plays.
    if take.ran && !p.playing {
        live.end_record(p);
    }
}

/// Empties track `t` between the two beats, cutting the regions that reach over them.
fn clear(p: &mut Project, t: usize, from: f64, to: f64) {
    for at in [from, to] {
        let count = p.tracks.get(t).map_or(0, |t| t.regions.len());
        for r in 0..count {
            if crate::region_edit::can_split_at_beat(p, t, r, at) {
                crate::region_edit::split_region(p, t, r, at);
            }
        }
    }
    let inside: Vec<bool> = p.tracks.get(t).map_or_else(Vec::new, |track| {
        track
            .regions
            .iter()
            .map(|r| {
                let start = p.region_start_beats(r);
                start >= from - 1e-3 && start + p.region_len_beats(r) <= to + 1e-3
            })
            .collect()
    });
    let mut inside = inside.into_iter();
    if let Some(track) = p.tracks.get_mut(t) {
        track.regions.retain(|_| !inside.next().unwrap_or(false));
    }
}

/// The part of `loop_cell` from beat `into` of the loop, `len` beats long, placed at beat `at`.
fn piece(p: &Project, loop_cell: &LiveCell, at: f64, into: f64, len: f64) -> Region {
    let mut region = loop_cell.region.clone();
    let bar = p.beats_to_bar(at);
    region.start_bar = bar as f32 + 1.0;
    region.len_bars = (p.beats_to_bar(at + len) - bar) as f32;
    region.folder = None;
    region.generated = None;
    region.params.loop_beats = 0.0;
    let (from, to) = (into as f32, (into + len) as f32);
    region.notes.retain(|n| n.start >= from && n.start < to);
    for n in &mut region.notes {
        n.len = n.len.min(to - n.start);
        n.start -= from;
    }
    region.controls.retain(|c| c.start >= from && c.start < to);
    for c in &mut region.controls {
        c.start -= from;
    }
    if let Some(audio) = region.audio.as_mut() {
        let (start, frames) = audio.part();
        let at_frame = |beat: f64| ((beat / loop_cell.beats) * frames as f64).round() as u64;
        let first = at_frame(into).min(frames);
        let last = at_frame(into + len).clamp(first, frames);
        // A reversed loop plays its part from the end of it.
        let skip = if region.params.reverse {
            frames - last
        } else {
            first
        };
        audio.start_frame = start + skip;
        audio.len_frames = Some(last - first);
    }
    region
}

/// Writes one stretch: a region for each pass of the loop.
fn write(p: &mut Project, stretch: &Stretch) {
    let Some(loop_cell) = cell(p, stretch.row, stretch.scene).cloned() else {
        return;
    };
    clear(p, stretch.row, stretch.from, stretch.to);
    let mut at = stretch.from;
    for _ in 0..MAX_PASSES {
        if stretch.to - at <= 1e-3 {
            break;
        }
        let into = (at - stretch.origin).rem_euclid(loop_cell.beats);
        // A rounding error must not leave a sliver at the end of a pass.
        let into = if loop_cell.beats - into < 1e-3 {
            0.0
        } else {
            into
        };
        let len = (loop_cell.beats - into).min(stretch.to - at);
        let region = piece(p, &loop_cell, at, into, len);
        if let Some(track) = p.tracks.get_mut(stretch.row) {
            track.regions.push(region);
        }
        at += len;
    }
}
