//! What is done with a movie beyond showing it: File > Movie > Import Audio from Movie,
//! Export Audio to Movie and Detect Cuts. Each runs ffmpeg on a thread of its own and hands its
//! result to the interface, which adds it to the song. Escape cancels.
use crate::file_dialog::{FileDialogSpec, Picker};
use crate::i18n::{tr, trf};
use crate::model::{Project, TrackKind};
use crate::movie::EXTENSIONS;
use crate::movie_decode::{self, Tools};
use crate::movie_ffmpeg::{self, Failure};
use crate::waker::Waker;
use crate::ViewState;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    ImportAudio,
    DetectCuts,
    Export,
}

impl Kind {
    pub fn progress(self) -> &'static str {
        match self {
            Kind::ImportAudio => tr("Importing the movie's sound… (Esc cancels)"),
            Kind::DetectCuts => tr("Detecting cuts… (Esc cancels)"),
            Kind::Export => tr("Exporting the audio to the movie… (Esc cancels)"),
        }
    }
}

pub enum Done {
    /// The extracted sound and the song time it starts at, in seconds.
    Audio(PathBuf, f64),
    /// Where the picture changes, in seconds of the movie.
    Cuts(Vec<f64>),
    Exported(PathBuf),
}

/// A job that is running. Dropping it stops it.
pub struct Job {
    pub kind: Kind,
    pub movie: String,
    pub result: Receiver<Result<Done, Failure>>,
    pub cancel: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// The sound an export keeps after the song's last region (reverb and delay tails).
const TAIL_SECONDS: f64 = 10.0;

/// Where extracted sound and the mix of an export go until the project is saved.
fn media_dir() -> PathBuf {
    crate::project_io::session_media_dir().join("movie")
}

fn message(failure: &Failure) -> &'static str {
    match failure {
        Failure::NoTools => tr(
            "Movies need the ffmpeg and ffprobe programs, which were not found. Install FFmpeg, then try again.",
        ),
        Failure::Unreadable => tr("This movie file cannot be opened"),
        Failure::NoSound => tr("This movie has no sound"),
        Failure::NothingToExport => tr("There is no sound of the song under the movie"),
        Failure::SameFile => tr("Choose another file: the movie itself cannot be replaced"),
        Failure::Cancelled => tr("Cancelled"),
        Failure::Failed => tr("ffmpeg could not do this"),
    }
}

/// The mix of the song under the movie, written beside the movie's picture into `out`.
fn export(
    tools: &Tools,
    mut song: Project,
    movie: &Path,
    start: f64,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    movie_ffmpeg::check_target(movie, out)?;
    let info = movie_decode::probe(tools, movie).ok_or(Failure::Unreadable)?;
    song.cycle = false;
    let (_, last) = crate::bounce::song_span(&song);
    let tempo = song.tempo_map();
    let until = (tempo.seconds_at(last) + TAIL_SECONDS).min(start + info.seconds);
    if last <= 0.0 || until <= start.max(0.0) {
        return Err(Failure::NothingToExport);
    }
    let end_beat = tempo.beat_at(until);
    let rendered = AtomicU64::new(0);
    let samples =
        crate::bounce::offline_mix(song, 0.0, end_beat, movie_ffmpeg::RATE, &rendered, cancel)
            .map_err(|_| Failure::Failed)?
            .ok_or(Failure::Cancelled)?;
    let dir = media_dir();
    std::fs::create_dir_all(&dir).map_err(|_| Failure::Failed)?;
    let mix = crate::bounce::free_path(&dir, "movie mix");
    prowave_engine::write_wav(&mix, &samples, movie_ffmpeg::RATE).map_err(|_| Failure::Failed)?;
    let done = movie_ffmpeg::mux(tools, movie, &mix, start, info.seconds, out, cancel);
    let _ = std::fs::remove_file(mix);
    done
}

fn work(
    kind: Kind,
    song: Project,
    movie: &Path,
    start: f64,
    out: Option<PathBuf>,
    cancel: &AtomicBool,
) -> Result<Done, Failure> {
    let tools = Tools::find().ok_or(Failure::NoTools)?;
    match kind {
        Kind::ImportAudio => {
            if !movie_decode::has_audio(&tools, movie) {
                return Err(Failure::NoSound);
            }
            let dir = media_dir();
            std::fs::create_dir_all(&dir).map_err(|_| Failure::Failed)?;
            let stem = movie.file_stem().unwrap_or_default().to_string_lossy();
            let file = crate::bounce::free_path(&dir, &stem);
            // What of the movie comes before the song starts is left out.
            movie_ffmpeg::extract_audio(&tools, movie, (-start).max(0.0), &file, cancel)?;
            Ok(Done::Audio(file, start.max(0.0)))
        }
        Kind::DetectCuts => Ok(Done::Cuts(movie_ffmpeg::scene_cuts(&tools, movie, cancel)?)),
        Kind::Export => {
            let out = out.ok_or(Failure::Failed)?;
            export(&tools, song, movie, start, &out, cancel)?;
            Ok(Done::Exported(out))
        }
    }
}

/// Starts `kind` on the project's movie. `out` is the file an export writes.
pub fn start(p: &Project, s: &mut ViewState, kind: Kind, out: Option<PathBuf>) {
    let Some(movie) = p.movie.clone() else {
        return;
    };
    if s.movie.job.is_some() {
        return;
    }
    let (tx, result) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (song, theirs) = (p.clone(), cancel.clone());
    let path = PathBuf::from(&movie.path);
    let spawned = std::thread::Builder::new()
        .name("movie-job".into())
        .spawn(move || {
            let _ = tx.send(work(kind, song, &path, movie.start_secs, out, &theirs));
        });
    if spawned.is_ok() {
        s.status = Some(kind.progress().to_string());
        s.movie.job = Some(Job {
            kind,
            movie: movie.path,
            result,
            cancel,
        });
    }
}

/// The ending of the project's movie, which an export keeps.
fn ending(movie: &Path) -> String {
    movie
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The dialog of File > Movie > Export Audio to Movie…: beside the movie, with its ending.
/// `None` without a movie.
pub fn export_dialog(p: &Project) -> Option<FileDialogSpec> {
    let movie = Path::new(&p.movie.as_ref()?.path);
    let stem = movie.file_stem().unwrap_or_default().to_string_lossy();
    let ending = ending(movie);
    let spec = FileDialogSpec::new(Picker::SaveFile).name(format!("{stem} - {}.{ending}", p.name));
    let known = EXTENSIONS
        .iter()
        .position(|e| e.eq_ignore_ascii_case(&ending));
    Some(match known {
        Some(i) => spec.filter(tr("Movie"), &EXTENSIONS[i..=i]),
        None => spec,
    })
}

/// Starts the export into the file chosen, which gets the movie's ending if it has none.
pub fn export_to(p: &Project, s: &mut ViewState, path: PathBuf) {
    let Some(movie) = &p.movie else {
        return;
    };
    let path = match path.extension() {
        Some(_) => path,
        None => path.with_extension(ending(Path::new(&movie.path))),
    };
    start(p, s, Kind::Export, Some(path));
}

fn add_audio(
    p: &mut Project,
    s: &mut ViewState,
    waker: &Waker,
    file: &Path,
    song_secs: f64,
) -> Result<(), Failure> {
    let audio = prowave_engine::AudioFile::open(file).map_err(|_| Failure::NoSound)?;
    if audio.duration_secs() <= 0.0 {
        return Err(Failure::NoSound);
    }
    let beat = p.tempo_map().beat_at(song_secs);
    let bar = p.beats_to_bar(beat) as f32 + 1.0;
    let name = tr("Movie audio").to_string();
    let region = crate::import::region_at(p, audio, bar, name.clone(), waker);
    let track = p.add_track(TrackKind::Audio);
    p.tracks[track].name = name;
    p.tracks[track].regions.push(region);
    p.selected_track = track;
    s.tracks.select_only(track, 0);
    p.song_rev += 1;
    Ok(())
}

/// Adds a marker named "Cut n" at each cut that falls in the song. Returns how many.
fn add_cuts(p: &mut Project, s: &mut ViewState, start: f64, cuts: &[f64]) -> usize {
    let mut added = 0;
    for &seconds in cuts {
        let song = start + seconds;
        if song < 0.0 {
            continue;
        }
        let beat = p.tempo_map().beat_at(song);
        // A marker already there is the user's: leave its name.
        if p.markers.iter().any(|m| (m.beat - beat).abs() <= 1e-6) {
            continue;
        }
        let i = p.add_marker(beat);
        added += 1;
        p.markers[i].name = trf("Cut {}", &[&added]);
    }
    if added > 0 {
        s.tracks.show_markers = true;
        p.song_rev += 1;
    }
    added
}

/// Once per tick: takes the result of the running job. Says whether the song changed.
pub fn poll(p: &mut Project, s: &mut ViewState, waker: &Waker, escape: bool) -> bool {
    let Some(job) = s.movie.job.take() else {
        return false;
    };
    if escape {
        job.cancel.store(true, Ordering::Release);
    }
    let result = match job.result.try_recv() {
        Err(TryRecvError::Empty) => {
            s.status = Some(job.kind.progress().to_string());
            s.movie.job = Some(job);
            waker.wake_after(std::time::Duration::from_millis(100));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err(Failure::Failed),
        Ok(result) => result,
    };
    let start = p
        .movie
        .as_ref()
        .filter(|m| m.path == job.movie)
        .map(|m| m.start_secs);
    let mut changed = false;
    let said = match result {
        Ok(Done::Exported(out)) => Ok(trf("Exported to {}", &[&out.display()])),
        // Another movie, or another project, since the job started.
        Ok(_) if start.is_none() => Err(Failure::Cancelled),
        Ok(Done::Audio(file, song_secs)) => add_audio(p, s, waker, &file, song_secs).map(|()| {
            changed = true;
            tr("Movie audio added").to_string()
        }),
        Ok(Done::Cuts(cuts)) => {
            let added = add_cuts(p, s, start.unwrap_or(0.0), &cuts);
            changed = added > 0;
            Ok(trf("Cuts marked: {}", &[&added]))
        }
        Err(e) => Err(e),
    };
    s.status = Some(said.unwrap_or_else(|e| message(&e).to_string()));
    changed
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{Note, Region, RegionParams};
    use crate::movie::MovieRef;
    use std::process::Command;
    use std::time::{Duration, Instant};

    /// Three seconds: a second each of red, blue and green, with a 440 Hz tone.
    fn movie_with_sound(dir: &Path) -> Option<(Tools, PathBuf)> {
        let tools = Tools::find()?;
        let path = dir.join("three scenes.avi");
        let mut c = Command::new(&tools.ffmpeg);
        c.args(["-v", "error", "-nostdin"]);
        for colour in ["red", "blue", "green"] {
            c.args(["-f", "lavfi", "-i"])
                .arg(format!("color=c={colour}:s=160x120:r=25:d=1"));
        }
        c.args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=3",
        ])
        .args(["-filter_complex", "[0][1][2]concat=n=3:v=1[v]"])
        .args(["-map", "[v]", "-map", "3:a", "-c:v", "mpeg4"])
        .args(["-c:a", "pcm_s16le", "-y"])
        .arg(&path);
        c.status().ok()?.success().then_some((tools, path))
    }

    /// The sound of a file, mono at 48 kHz.
    fn sound(tools: &Tools, path: &Path) -> Vec<f32> {
        let out = Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(path)
            .args(["-vn", "-ac", "1", "-ar", "48000", "-f", "f32le", "pipe:1"])
            .output()
            .unwrap();
        let samples = out.stdout.as_chunks::<4>().0.iter();
        samples.map(|b| f32::from_le_bytes(*b)).collect()
    }

    fn loudest(samples: &[f32], from: f64, to: f64) -> f32 {
        let at = |s: f64| ((s * 48_000.0) as usize).min(samples.len());
        samples[at(from)..at(to)]
            .iter()
            .fold(0.0, |m, s| m.max(s.abs()))
    }

    /// An empty 120 BPM project with `movie` starting at `start` seconds of the song.
    fn project(movie: &Path, start: f64) -> Project {
        let mut p = Project::empty();
        p.tempo = 120.0;
        p.movie = Some(MovieRef {
            path: movie.to_string_lossy().into_owned(),
            start_secs: start,
        });
        p
    }

    /// Runs a job to its end; whether it changed the song, and what it said.
    fn done(
        p: &mut Project,
        s: &mut ViewState,
        kind: Kind,
        out: Option<PathBuf>,
    ) -> (bool, String) {
        let waker = Waker::default();
        start(p, s, kind, out);
        assert!(s.movie.job.is_some(), "it starts");
        let started = Instant::now();
        loop {
            let changed = poll(p, s, &waker, false);
            if s.movie.job.is_none() {
                return (changed, s.status.clone().unwrap_or_default());
            }
            assert!(started.elapsed() < Duration::from_secs(60), "{kind:?} ends");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    macro_rules! movie_or_skip {
        ($dir:expr) => {
            match movie_with_sound($dir) {
                Some(found) => found,
                None => {
                    eprintln!("skipped: no ffmpeg on this computer");
                    return;
                }
            }
        };
    }

    #[test]
    fn the_movie_sound_becomes_an_audio_track_where_the_movie_is() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, movie) = movie_or_skip!(dir.path());
        // Two seconds in: bar 2 at 120 BPM, a bar and a half long.
        let mut p = project(&movie, 2.0);
        let mut s = ViewState::new();
        let (changed, said) = done(&mut p, &mut s, Kind::ImportAudio, None);
        assert!(changed, "{said}");
        let track = p.tracks.last().unwrap();
        assert_eq!(track.name, "Movie audio");
        let region = &track.regions[0];
        assert!(
            (region.start_bar - 2.0).abs() < 1e-3,
            "{}",
            region.start_bar
        );
        assert!((region.len_bars - 1.5).abs() < 0.05, "{}", region.len_bars);
        // A movie that starts before the song gives only what is in the song.
        let mut p = project(&movie, -1.0);
        assert!(done(&mut p, &mut s, Kind::ImportAudio, None).0);
        let region = &p.tracks.last().unwrap().regions[0];
        assert_eq!(region.start_bar, 1.0);
        assert!((region.len_bars - 1.0).abs() < 0.05, "{}", region.len_bars);
        // The tone, at its pitch: 440 Hz crosses zero upwards 440 times a second.
        let out = dir.path().join("sound.wav");
        movie_ffmpeg::extract_audio(&tools, &movie, 0.0, &out, &AtomicBool::new(false)).unwrap();
        let samples = sound(&tools, &out);
        let rising = samples.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        let hz = rising.count() as f64 / (samples.len() as f64 / 48_000.0);
        assert!((hz - 440.0).abs() < 2.0, "{hz}");
    }

    #[test]
    fn a_movie_without_sound_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let Some((_, movie)) = movie_decode::test_support::test_movie(dir.path()) else {
            eprintln!("skipped: no ffmpeg on this computer");
            return;
        };
        let mut p = project(&movie, 0.0);
        let mut s = ViewState::new();
        let tracks = p.tracks.len();
        let (changed, said) = done(&mut p, &mut s, Kind::ImportAudio, None);
        assert!(!changed && p.tracks.len() == tracks);
        assert_eq!(said, "This movie has no sound");
    }

    #[test]
    fn detect_cuts_marks_the_changes_of_scene() {
        let dir = tempfile::tempdir().unwrap();
        let (_, movie) = movie_or_skip!(dir.path());
        let mut p = project(&movie, 1.0);
        let mut s = ViewState::new();
        let (changed, said) = done(&mut p, &mut s, Kind::DetectCuts, None);
        assert!(changed && s.tracks.show_markers, "{said}");
        assert_eq!(said, "Cuts marked: 2");
        // Cuts at 1 s and 2 s of the movie: 2 s and 3 s of the song, beats 4 and 6.
        let beats: Vec<f64> = p.markers.iter().map(|m| m.beat).collect();
        assert!(
            (beats[0] - 4.0).abs() < 0.1 && (beats[1] - 6.0).abs() < 0.1,
            "{beats:?}"
        );
        assert_eq!(p.markers[1].name, "Cut 2");
        // Again: the markers are there already.
        assert!(!done(&mut p, &mut s, Kind::DetectCuts, None).0);
        assert_eq!(p.markers.len(), 2);
    }

    #[test]
    fn export_writes_the_song_under_the_movie() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, movie) = movie_or_skip!(dir.path());
        // The movie starts a second before the song: its first second is silent.
        let mut p = project(&movie, -1.0);
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.tracks[0].regions = vec![Region {
            name: "Lead".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: vec![Note {
                start: 0.0,
                len: 4.0,
                pitch: 69,
                vel: 100,
                ..Default::default()
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            generated: None,
            aria: None,
            ..Default::default()
        }];
        let mut s = ViewState::new();
        let out = dir.path().join("with song.avi");
        let (changed, said) = done(&mut p, &mut s, Kind::Export, Some(out.clone()));
        assert!(!changed, "the song is not touched");
        assert!(said.starts_with("Exported to "), "{said}");
        let samples = sound(&tools, &out);
        let seconds = samples.len() as f64 / 48_000.0;
        assert!((seconds - 3.0).abs() < 0.1, "the movie's length: {seconds}");
        assert!(loudest(&samples, 0.0, 0.95) < 1e-3, "before the song");
        assert!(loudest(&samples, 1.1, 2.0) > 0.01, "the note");
        let info = movie_decode::probe(&tools, &out).unwrap();
        assert_eq!((info.width, info.height), (160, 120));
        assert!(!dir.path().join("with song.part.avi").exists());
        // Never over the movie itself, and not when the song is elsewhere.
        let said = done(&mut p, &mut s, Kind::Export, Some(movie.clone())).1;
        assert_eq!(
            said,
            "Choose another file: the movie itself cannot be replaced"
        );
        p.movie = Some(MovieRef {
            start_secs: -10.0,
            ..p.movie.clone().unwrap()
        });
        let said = done(&mut p, &mut s, Kind::Export, Some(out)).1;
        assert_eq!(said, "There is no sound of the song under the movie");
    }
}
