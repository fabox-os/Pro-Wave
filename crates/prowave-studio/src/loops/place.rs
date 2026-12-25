use super::link::LoopLink;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use super::adapt;
use super::link::Timeline;
use super::notes;
use super::notes::LoopNotes;
use crate::apple_loops;
use crate::apple_loops::LoopTags;
use crate::i18n::tr;
use crate::i18n::trf;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::waker::Waker;
use crate::ViewState;
use std::path::Path;
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
/// A loop being made ready.
pub struct Job {
    pub source: PathBuf,
    pub target: Target,
    pub result: Receiver<Result<Ready, String>>,
}

/// Where a loop goes: a track (a new one when `None` or when it cannot take the loop) and the
/// bar it starts at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub track: Option<usize>,
    pub bar: f32,
}

/// The track under a drag onto the lanes, when it takes what is dragged: an audio track, or
/// for a software-instrument loop (`instrument`) an instrument or drummer track too. Without
/// one the drop makes a new track.
pub fn takes(p: &Project, row: Option<usize>, instrument: bool) -> Option<usize> {
    row.filter(|&i| {
        p.tracks.get(i).is_some_and(|t| {
            t.kind == TrackKind::Audio
                || instrument && matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer)
        })
    })
}

/// A file dropped on the lanes: audio lands at the target; anything else (MIDI, a movie, a
/// patch) opens as it does on a double click.
pub fn drop_file(p: &Project, s: &mut ViewState, path: &Path, target: Target) {
    if crate::import::is_audio_path(path) {
        add(p, s, path, target);
    } else {
        s.open_paths.push(path.to_path_buf());
    }
}

/// What the thread made of a loop.
pub enum Ready {
    Audio {
        file: PathBuf,
        link: Option<Box<LoopLink>>,
    },
    Notes {
        tags: Box<LoopTags>,
        notes: LoopNotes,
    },
}

/// Where the changed copies go until the project is saved.
pub fn loops_dir() -> PathBuf {
    crate::project_io::session_media_dir().join("loops")
}

/// The notes of `source`, if it is a software-instrument loop whose MIDI can be read. A loop
/// with MIDI that cannot be read is placed as its audio.
fn read_notes(source: &Path, tags: &LoopTags) -> Option<LoopNotes> {
    let bytes = apple_loops::read_midi(source).filter(|_| tags.midi)?;
    let file = prowave_midi::smf::parse(&bytes)
        .map_err(|e| tracing::warn!("MIDI of {}: {e}", source.display()))
        .ok()?;
    notes::read(&file, tags)
}

fn prepare(
    source: &Path,
    to_audio: bool,
    timeline: &Timeline,
    start: f64,
) -> Result<Ready, String> {
    let tags = apple_loops::read_file(source);
    if let Some(tags) = tags.as_ref().filter(|_| !to_audio) {
        if let Some(notes) = read_notes(source, tags) {
            return Ok(Ready::Notes {
                tags: Box::new(tags.clone()),
                notes,
            });
        }
    }
    let link = match &tags {
        Some(tags) => {
            let original = prowave_engine::AudioFile::open(source).map_err(|e| e.to_string())?;
            LoopLink::from_tags(original, tags)
        }
        None => None,
    };
    let Some(link) = link else {
        return Ok(Ready::Audio {
            file: source.to_path_buf(),
            link: None,
        });
    };
    let change = link.change(timeline, start, 0, 0);
    Ok(Ready::Audio {
        file: adapt::render_change(source, &change, &loops_dir())?,
        link: Some(Box::new(link.placed(&change))),
    })
}

/// Starts putting `path` at `target`, matched to the tempo and key there.
pub fn add(p: &Project, s: &mut ViewState, path: &Path, target: Target) {
    s.browser.preview.stop();
    let timeline = Timeline::of(p);
    let start = p.bar_to_beats(f64::from(target.bar - 1.0));
    let to_audio = target
        .track
        .and_then(|t| p.tracks.get(t))
        .is_some_and(|t| t.kind == TrackKind::Audio);
    let source = path.to_path_buf();
    let (tx, result) = mpsc::channel();
    let spawned = crate::host::Builder::new()
        .name("prowave-loop".into())
        .spawn(move || {
            let _ = tx.send(prepare(&source, to_audio, &timeline, start));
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
    s: &mut ViewState,
    waker: &Waker,
    job: &Job,
    ready: Ready,
) -> Result<(), String> {
    let name = job
        .source
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("Loop")
        .to_string();
    let bar = job.target.bar;
    let (track, region) = match ready {
        Ready::Audio { file, link } => {
            let audio = prowave_engine::AudioFile::open(&file).map_err(|e| e.to_string())?;
            let mut region = crate::import::region_at(p, audio, bar, name.clone(), waker);
            // A loop made to fit is exactly its beats long.
            if let Some(beats) = link.as_ref().and_then(|l| l.beats) {
                let from = f64::from(bar - 1.0);
                let len = p.beats_to_bar(p.bar_to_beats(from) + beats) - from;
                if (len - f64::from(region.len_bars)).abs() < 0.01 {
                    region.len_bars = len as f32;
                }
            }
            if let Some(a) = region.audio.as_mut() {
                a.follow = link.map(|l| *l);
            }
            let track = job
                .target
                .track
                .filter(|&t| p.tracks.get(t).is_some_and(|t| t.kind == TrackKind::Audio))
                .unwrap_or_else(|| {
                    let t = p.add_track(TrackKind::Audio);
                    p.tracks[t].name = name;
                    t
                });
            (track, region)
        }
        Ready::Notes { tags, notes } => {
            let existing = job.target.track.filter(|&t| {
                p.tracks
                    .get(t)
                    .is_some_and(|t| matches!(t.kind, TrackKind::Instrument | TrackKind::Drummer))
            });
            // A track that is there keeps its instrument.
            let track = existing.unwrap_or_else(|| instrument_track(p, s, &tags, &name));
            (track, notes::region(p, notes, &tags, name, bar))
        }
    };
    p.tracks[track].regions.push(region);
    p.selected_track = track;
    s.tracks
        .select_only(track, p.tracks[track].regions.len() - 1);
    p.song_rev += 1;
    Ok(())
}

/// A new track for a software-instrument loop, with an instrument chosen from its tags.
fn instrument_track(p: &mut Project, s: &mut ViewState, tags: &LoopTags, name: &str) -> usize {
    let (kind, category, patch) = notes::instrument(tags);
    let t = p.add_track(kind);
    if let Some((c, n)) = notes::patch_index(category, patch) {
        let sounds = s.library.sound_dir();
        let mut view = crate::library::LibraryView::default();
        if let Err(e) = crate::library::factory_patch(p, &mut view, c, n, &sounds) {
            s.status = Some(trf("cannot import {}: {}", &[&name, &e]));
        }
    }
    p.tracks[t].name = name.to_string();
    t
}

/// Once per frame: adds the loops that are ready. Says whether the song changed.
pub fn poll(p: &mut Project, s: &mut ViewState, waker: &Waker, pointer_down: bool) -> bool {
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
        match finished.and_then(|ready| insert(p, s, waker, &job, ready)) {
            Ok(()) => changed = true,
            Err(e) => s.status = Some(trf("cannot import {}: {}", &[&job.source.display(), &e])),
        }
    }
    if !s.browser.jobs.is_empty() {
        s.status = Some(tr("Matching the loop to the project…").to_string());
        waker.wake_after(std::time::Duration::from_millis(50));
    } else if changed && s.status.as_deref() == Some(tr("Matching the loop to the project…")) {
        s.status = None;
    }
    // Loops already in the song keep following it. Nothing new is made while the pointer is
    // held, so that dragging a tempo does not make a copy of every value on the way.
    super::follow::poll(p, s, waker, pointer_down);
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn wait(p: &mut Project, s: &mut ViewState) {
        let waker = Waker::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !s.browser.jobs.is_empty() && std::time::Instant::now() < deadline {
            poll(p, s, &waker, false);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(s.browser.jobs.is_empty(), "the loop was not ready in time");
    }

    fn put(p: &mut Project, s: &mut ViewState, path: &Path, track: Option<usize>, bar: f32) {
        add(p, s, path, Target { track, bar });
        wait(p, s);
    }

    fn song() -> (tempfile::TempDir, Project, ViewState) {
        let dir = tempfile::tempdir().unwrap();
        super::super::factory::write_all(dir.path()).unwrap();
        let mut p = Project::demo();
        p.tempo = 140.0;
        p.tempo_changes.clear();
        p.key = "Cmin";
        (dir, p, ViewState::new())
    }

    #[test]
    fn an_audio_loop_lands_on_the_bar_as_long_as_its_beats_at_the_project_tempo() {
        let (dir, mut p, mut s) = song();
        let beat = dir.path().join("Wave Beat 01.caf");
        let tracks = p.tracks.len();
        put(&mut p, &mut s, &beat, None, 3.0);
        assert_eq!(p.tracks.len(), tracks + 1);
        let track = &p.tracks[tracks];
        assert_eq!(track.kind, TrackKind::Audio);
        let region = &track.regions[0];
        assert_eq!(region.start_bar, 3.0);
        assert_eq!(region.len_bars, 2.0);
        let audio = region.audio.as_ref().unwrap();
        // Two bars at 140 BPM, whatever tempo the loop was made at.
        let want = 8.0 * 60.0 / 140.0;
        assert!((audio.file.duration_secs() - want).abs() < 0.01);
        assert!(audio.follow.is_some(), "it goes on following the project");
        // Onto the same track the next loop joins it.
        put(&mut p, &mut s, &beat, Some(tracks), 5.0);
        assert_eq!(p.tracks.len(), tracks + 1);
        assert_eq!(p.tracks[tracks].regions.len(), 2);
    }

    #[test]
    fn a_software_instrument_loop_comes_in_as_midi_with_an_instrument() {
        let (dir, mut p, mut s) = song();
        let bass = dir.path().join("Wave Bass 01.caf");
        let tracks = p.tracks.len();
        put(&mut p, &mut s, &bass, None, 3.0);
        assert_eq!(p.tracks.len(), tracks + 1);
        let track = &p.tracks[tracks];
        assert_eq!(track.kind, TrackKind::Instrument);
        assert_eq!(track.name, "Wave Bass 01");
        assert_eq!(p.selected_track, tracks);
        let region = &track.regions[0];
        assert!(region.audio.is_none());
        assert_eq!((region.start_bar, region.len_bars), (3.0, 2.0));
        assert_eq!(region.notes.len(), 10);
        assert_eq!(region.notes[0].pitch, 33, "written in its own key, A minor");
        assert_eq!(
            region.params.loop_shift, 3,
            "played in the project's C minor"
        );
        // On a software instrument track it joins it, and the track keeps its instrument.
        put(&mut p, &mut s, &bass, Some(tracks), 5.0);
        assert_eq!(p.tracks.len(), tracks + 1);
        assert_eq!(p.tracks[tracks].regions.len(), 2);
    }

    #[test]
    fn a_green_loop_on_an_audio_track_becomes_audio() {
        let (dir, mut p, mut s) = song();
        let audio_track = p.add_track(TrackKind::Audio);
        let bass = dir.path().join("Wave Bass 01.caf");
        put(&mut p, &mut s, &bass, Some(audio_track), 1.0);
        let region = &p.tracks[audio_track].regions[0];
        assert!(region.audio.is_some() && region.notes.is_empty());
    }

    #[test]
    fn a_missing_file_leaves_the_song_alone() {
        let mut p = Project::demo();
        let mut s = ViewState::new();
        let tracks = p.tracks.len();
        put(&mut p, &mut s, Path::new("/nonexistent/x.caf"), None, 1.0);
        assert_eq!(p.tracks.len(), tracks);
        assert!(s.status.is_some());
    }
}
