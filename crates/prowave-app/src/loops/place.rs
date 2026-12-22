//! Putting a loop into the song: the work runs on a thread (reading the tags, stretching and
//! transposing), and the finished region is added when the UI next looks.
use super::adapt;
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::UiState;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Where a loop goes: a track (a new one when `None` or when it is not an audio track) and the
/// bar it starts at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub track: Option<usize>,
    pub bar: f32,
}

/// A loop being made ready.
pub struct Job {
    source: PathBuf,
    target: Target,
    result: Receiver<Result<PathBuf, String>>,
}

/// Where the changed copies go until the project is saved.
pub(crate) fn loops_dir() -> PathBuf {
    crate::project_io::session_media_dir().join("loops")
}

/// Starts putting `path` at `target`, matched to the tempo and key there.
pub fn add(p: &Project, s: &mut UiState, path: &Path, target: Target) {
    let bpm = p.tempo_at(p.bar_to_beats(f64::from(target.bar - 1.0)));
    let key = p.key;
    let source = path.to_path_buf();
    let (tx, result) = mpsc::channel();
    let spawned = crate::jobs::Builder::new()
        .name("prowave-loop".into())
        .spawn(move || {
            let tags = crate::apple_loops::read_file(&source);
            let plan = adapt::plan(tags.as_ref(), bpm, key);
            let _ = tx.send(adapt::render(&source, plan, &loops_dir()));
        });
    match spawned {
        Ok(_) => s.browser.jobs.push(Job {
            source: path.to_path_buf(),
            target,
            result,
        }),
        Err(e) => s.status = Some(trf("cannot import {}: {}", &[&path.display(), &e])),
    }
}

/// Adds the region of a finished job.
fn insert(
    p: &mut Project,
    s: &mut UiState,
    ctx: &egui::Context,
    job: &Job,
    file: &Path,
) -> Result<(), String> {
    let audio = prowave_engine::AudioFile::open(file).map_err(|e| e.to_string())?;
    let name = job
        .source
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("Loop")
        .to_string();
    let region = crate::import::region_at(p, audio, job.target.bar, name.clone(), ctx);
    let track = job
        .target
        .track
        .filter(|&t| p.tracks.get(t).is_some_and(|t| t.kind == TrackKind::Audio))
        .unwrap_or_else(|| {
            let t = p.add_track(TrackKind::Audio);
            p.tracks[t].name = name;
            t
        });
    p.tracks[track].regions.push(region);
    p.selected_track = track;
    s.tracks
        .select_only(track, p.tracks[track].regions.len() - 1);
    p.song_rev += 1;
    Ok(())
}

/// Once per frame: adds the loops that are ready. Says whether the song changed.
pub fn poll(p: &mut Project, s: &mut UiState, ctx: &egui::Context) -> bool {
    let mut changed = false;
    for job in std::mem::take(&mut s.browser.jobs) {
        let finished = match job.result.try_recv() {
            Err(TryRecvError::Empty) => {
                s.browser.jobs.push(job);
                continue;
            }
            Err(TryRecvError::Disconnected) => Err("the loop could not be read".to_string()),
            Ok(result) => result,
        };
        match finished.and_then(|file| insert(p, s, ctx, &job, &file)) {
            Ok(()) => changed = true,
            Err(e) => s.status = Some(trf("cannot import {}: {}", &[&job.source.display(), &e])),
        }
    }
    if !s.browser.jobs.is_empty() {
        s.status = Some(tr("Matching the loop to the project…").to_string());
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    } else if changed && s.status.as_deref() == Some(tr("Matching the loop to the project…")) {
        s.status = None;
    }
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn wait(p: &mut Project, s: &mut UiState) {
        let ctx = egui::Context::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !s.browser.jobs.is_empty() && std::time::Instant::now() < deadline {
            poll(p, s, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(s.browser.jobs.is_empty(), "the loop was not ready in time");
    }

    #[test]
    fn a_loop_lands_on_the_bar_as_long_as_its_beats_at_the_project_tempo() {
        let dir = tempfile::tempdir().unwrap();
        let folder = super::super::factory::write_all(dir.path()).unwrap();
        let mut p = Project::demo();
        p.tempo = 140.0;
        p.tempo_changes.clear();
        let mut s = UiState::new();
        let tracks = p.tracks.len();
        let target = Target {
            track: None,
            bar: 3.0,
        };
        add(&p, &mut s, &folder.join("Wave Bass 01.caf"), target);
        wait(&mut p, &mut s);
        assert_eq!(p.tracks.len(), tracks + 1);
        let track = &p.tracks[tracks];
        assert_eq!(track.kind, TrackKind::Audio);
        let region = &track.regions[0];
        assert_eq!(region.start_bar, 3.0);
        assert!((region.len_bars - 2.0).abs() < 0.01, "{}", region.len_bars);
        // Onto the same track the next loop joins it.
        let target = Target {
            track: Some(tracks),
            bar: 5.0,
        };
        add(&p, &mut s, &folder.join("Wave Beat 01.caf"), target);
        wait(&mut p, &mut s);
        assert_eq!(p.tracks.len(), tracks + 1);
        assert_eq!(p.tracks[tracks].regions.len(), 2);
        assert!((p.tracks[tracks].regions[1].len_bars - 2.0).abs() < 0.01);
    }

    #[test]
    fn a_missing_file_leaves_the_song_alone() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        let tracks = p.tracks.len();
        let target = Target {
            track: None,
            bar: 1.0,
        };
        add(&p, &mut s, Path::new("/nonexistent/x.caf"), target);
        wait(&mut p, &mut s);
        assert_eq!(p.tracks.len(), tracks);
        assert!(s.status.is_some());
    }
}
