//! Keeps the loops in the song on the project's tempo and key: when either changes (or a
//! region moves to another tempo), the copy of each audio loop is made again on a thread and
//! swapped in; the notes of software-instrument loops are transposed as they play.
use super::link::{LoopLink, Timeline};
use super::place::loops_dir;
use crate::i18n::{tr, trf};
use crate::model::Project;
use crate::waker::Waker;
use crate::UiState;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Copies made at the same time.
const MAX_JOBS: usize = 2;
/// Finished copies remembered, so that going back to a tempo costs nothing.
const MAX_READY: usize = 64;

struct Job {
    fingerprint: u64,
    result: Receiver<Result<PathBuf, String>>,
}

#[derive(Default)]
pub struct FollowState {
    jobs: Vec<Job>,
    /// The copies made (or that could not be), by fingerprint.
    ready: HashMap<u64, Result<PathBuf, String>>,
}

impl FollowState {
    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }
}

/// Transposes the software-instrument loops to the project key. Says whether one moved.
pub(crate) fn shift_notes(p: &mut Project) -> bool {
    let key = p.key;
    let mut moved = false;
    for region in p.tracks.iter_mut().flat_map(|t| &mut t.regions) {
        let shift = region.params.loop_key.map_or(0, |k| k.shift_to(key) as i8);
        if region.params.loop_shift != shift {
            region.params.loop_shift = shift;
            moved = true;
        }
    }
    moved
}

fn collect(state: &mut FollowState, status: &mut Option<String>) {
    let ready = &mut state.ready;
    state.jobs.retain(|job| {
        let result = match job.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => Err("the loop could not be read".to_string()),
            Ok(result) => result,
        };
        if let Err(e) = &result {
            *status = Some(trf("cannot match the loop: {}", &[e]));
        }
        if ready.len() >= MAX_READY {
            ready.clear();
        }
        ready.insert(job.fingerprint, result);
        false
    });
}

/// Once per frame: makes and swaps in the copies of the loops that no longer fit. `hold`
/// keeps new copies from being started (while something is being dragged).
pub fn poll(p: &mut Project, s: &mut UiState, waker: &Waker, hold: bool) {
    let mut changed = shift_notes(p);
    let had_jobs = s.browser.follow.busy();
    collect(&mut s.browser.follow, &mut s.status);
    let linked = p
        .tracks
        .iter()
        .flat_map(|t| &t.regions)
        .any(|r| r.audio.as_ref().is_some_and(|a| a.follow.is_some()));
    if linked {
        let timeline = Timeline::of(p);
        for t in 0..p.tracks.len() {
            for r in 0..p.tracks[t].regions.len() {
                changed |= follow_region(p, s, waker, &timeline, (t, r), hold);
            }
        }
    }
    if changed {
        p.song_rev += 1;
    }
    let message = tr("Matching the loop to the project…");
    if s.browser.follow.busy() {
        s.status = Some(message.to_string());
        waker.wake_after(std::time::Duration::from_millis(50));
    } else if had_jobs && s.status.as_deref() == Some(message) {
        s.status = None;
    }
}

fn follow_region(
    p: &mut Project,
    s: &mut UiState,
    waker: &Waker,
    timeline: &Timeline,
    (t, r): (usize, usize),
    hold: bool,
) -> bool {
    let region = &p.tracks[t].regions[r];
    // A Flex edit works on the copy it was started on: the region no longer follows.
    let Some((a, link)) = region
        .audio
        .as_ref()
        .filter(|a| a.flex.is_none())
        .and_then(|a| Some((a, a.follow.as_ref()?)))
    else {
        return false;
    };
    let (from, _) = link.original_part(a);
    let start = p.region_start_beats(region);
    let change = link.change(timeline, start, from, i32::from(region.params.transpose));
    let fingerprint = link.fingerprint(&change);
    if link.has_made(fingerprint) {
        return false;
    }
    let file = if change.is_identity() {
        link.original.clone()
    } else {
        match s.browser.follow.ready.get(&fingerprint) {
            Some(Ok(path)) => match prowave_engine::AudioFile::open(path) {
                Ok(file) => file,
                Err(e) => {
                    let e = e.to_string();
                    s.status = Some(trf("cannot match the loop: {}", &[&e]));
                    s.browser.follow.ready.insert(fingerprint, Err(e));
                    return false;
                }
            },
            Some(Err(_)) => return false,
            None => {
                let jobs = &mut s.browser.follow.jobs;
                if !hold
                    && jobs.len() < MAX_JOBS
                    && jobs.iter().all(|j| j.fingerprint != fingerprint)
                {
                    jobs.extend(start_job(link, change, fingerprint));
                }
                return false;
            }
        }
    };
    let copy = crate::import::audio_region(file, waker);
    if let Some(a) = p.tracks[t].regions[r].audio.as_mut() {
        LoopLink::adopt(a, copy, &change);
    }
    true
}

fn start_job(link: &LoopLink, change: super::adapt::Change, fingerprint: u64) -> Option<Job> {
    let source = link.original.path.clone();
    let (tx, result) = mpsc::channel();
    crate::host::Builder::new()
        .name("prowave-loop-follow".into())
        .spawn(move || {
            let _ = tx.send(super::adapt::render_change(&source, &change, &loops_dir()));
        })
        .map_err(|e| tracing::warn!("cannot start matching a loop: {e}"))
        .ok()?;
    Some(Job {
        fingerprint,
        result,
    })
}
