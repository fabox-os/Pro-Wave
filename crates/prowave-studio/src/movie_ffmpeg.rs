//! The ffmpeg runs that read a movie's sound and cuts and write a new sound into it. They can
//! take minutes, so each is stopped when cancelled. What ffmpeg prints is untrusted: only a
//! limited part is kept.
use crate::movie_decode::command;
use crate::movie_decode::input;
use crate::movie_decode::stop;
use crate::movie_decode::Tools;
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

/// The sample rate of the sound taken from and given to a movie.
pub const RATE: u32 = 48_000;
/// The longest sound taken from a movie.
const MAX_AUDIO_SECONDS: u32 = 2 * 3600;
const LONGEST_RUN: Duration = Duration::from_secs(2 * 3600);
const MAX_MESSAGES: usize = 4 << 20;
pub const MAX_CUTS: usize = 500;
/// How different two pictures must be (0 to 1) to count as a cut.
const SCENE_THRESHOLD: f64 = 0.3;

/// Why a job gave nothing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Failure {
    NoTools,
    Unreadable,
    NoSound,
    NothingToExport,
    SameFile,
    Cancelled,
    Failed,
}

/// Reads `from` to its end and keeps the first [`MAX_MESSAGES`] bytes.
fn drain(mut from: impl Read) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Ok(n @ 1..) = from.read(&mut chunk) {
        let room = MAX_MESSAGES.saturating_sub(kept.len()).min(n);
        kept.extend_from_slice(&chunk[..room]);
    }
    kept
}

/// Runs `c` to its end, or until `cancel` is set, and returns what it wrote to standard error.
fn run(mut c: Command, cancel: &AtomicBool) -> Result<Vec<u8>, Failure> {
    let mut child = c
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Failure::Failed)?;
    let messages = child.stderr.take().ok_or(Failure::Failed)?;
    let reader = std::thread::spawn(move || drain(messages));
    let started = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break Ok(()),
            Ok(Some(_)) => break Err(Failure::Failed),
            Ok(None) if cancel.load(Ordering::Acquire) => break Err(Failure::Cancelled),
            Ok(None) if started.elapsed() < LONGEST_RUN => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => break Err(Failure::Failed),
        }
    };
    if ended.is_err() {
        stop(&mut child);
    }
    let messages = reader.join().map_err(|_| Failure::Failed)?;
    ended.map(|()| messages)
}

/// An ffmpeg run that reads local files only.
fn ffmpeg(tools: &Tools) -> Command {
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-nostats", "-nostdin"]);
    c
}

pub fn read(c: &mut Command, path: &Path) {
    c.args(["-protocol_whitelist", "file", "-i"])
        .arg(input(path));
}

/// Writes the movie's sound from `skip` seconds on to `out`, a stereo WAV file.
pub fn extract_audio(
    tools: &Tools,
    movie: &Path,
    skip: f64,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let mut c = ffmpeg(tools);
    c.args(["-v", "error", "-ss", &format!("{skip:.3}")]);
    read(&mut c, movie);
    c.args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2"])
        .args(["-ar", &RATE.to_string(), "-c:a", "pcm_s24le"])
        .args(["-t", &MAX_AUDIO_SECONDS.to_string(), "-f", "wav", "-y"])
        .arg(input(out));
    let done = run(c, cancel);
    if done.is_err() {
        let _ = std::fs::remove_file(out);
    }
    done.map(|_| ())
}

/// The movie times, in seconds, at which the picture changes all at once.
pub fn scene_cuts(tools: &Tools, movie: &Path, cancel: &AtomicBool) -> Result<Vec<f64>, Failure> {
    let mut c = ffmpeg(tools);
    c.args(["-v", "info"]);
    read(&mut c, movie);
    c.args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
        .arg(format!(
            "scale=320:-2,select='gt(scene,{SCENE_THRESHOLD})',showinfo"
        ))
        .args(["-f", "null", "-"]);
    Ok(parse_cuts(&String::from_utf8_lossy(&run(c, cancel)?)))
}

/// Reads the times from the `showinfo` lines ffmpeg prints for the pictures after a cut.
fn parse_cuts(messages: &str) -> Vec<f64> {
    let mut cuts: Vec<f64> = Vec::new();
    for line in messages.lines() {
        if !line.starts_with("[Parsed_showinfo") {
            continue;
        }
        let time = line
            .split_once("pts_time:")
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .and_then(|t| t.parse::<f64>().ok())
            .filter(|t| t.is_finite() && *t >= 0.0);
        let Some(time) = time else {
            continue;
        };
        // Two cuts closer than a tenth of a second are one (a flash).
        if cuts.last().is_none_or(|last| time - last >= 0.1) {
            cuts.push(time);
        }
        if cuts.len() >= MAX_CUTS {
            break;
        }
    }
    cuts
}

/// Refuses to write over the movie that is read.
pub fn check_target(movie: &Path, out: &Path) -> Result<(), Failure> {
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    if movie == out || real(out).is_some_and(|o| real(movie) == Some(o)) {
        return Err(Failure::SameFile);
    }
    Ok(())
}

/// The sound codec a container of this ending takes.
fn sound_codec(out: &Path) -> &'static [&'static str] {
    let ending = out
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    match ending.as_str() {
        "webm" => &["libopus", "-b:a", "192k"],
        "avi" => &["pcm_s16le"],
        _ => &["aac", "-b:a", "320k"],
    }
}

/// The filters that put the song's sound where the movie is: the movie's start is at `start`
/// seconds of the song.
fn placing(start: f64) -> String {
    if start > 0.0 {
        format!("atrim=start={start:.3},asetpts=PTS-STARTPTS,apad")
    } else if start < 0.0 {
        format!("adelay=delays={}:all=1,apad", (-start * 1000.0).round())
    } else {
        "apad".to_string()
    }
}

/// `name.part.ext` beside `out`, so ffmpeg still knows the container.
fn part_of(out: &Path) -> PathBuf {
    let mut name = OsString::from(out.file_stem().unwrap_or_default());
    name.push(".part.");
    name.push(out.extension().unwrap_or_default());
    out.with_file_name(name)
}

/// Writes `out`: the movie's pictures as they are, with the sound of `mix` instead of its own.
pub fn mux(
    tools: &Tools,
    movie: &Path,
    mix: &Path,
    start: f64,
    seconds: f64,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let part = part_of(out);
    let mut c = ffmpeg(tools);
    c.args(["-v", "error"]);
    read(&mut c, movie);
    read(&mut c, mix);
    c.args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"])
        .args(["-af", &placing(start), "-c:a"])
        .args(sound_codec(out))
        .args(["-t", &format!("{seconds:.3}"), "-y"])
        .arg(input(&part));
    let done =
        run(c, cancel).and_then(|_| std::fs::rename(&part, out).map_err(|_| Failure::Failed));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn showinfo_lines_give_the_cut_times() {
        let text = "  title           : [Parsed_showinfo pts_time:9\n\
                    [Parsed_showinfo_2 @ 0x1] n:0 pts:10 pts_time:1       duration:1\n\
                    [Parsed_showinfo_2 @ 0x1] n:1 pts:11 pts_time:1.04    duration:1\n\
                    [Parsed_showinfo_2 @ 0x1] n:2 pts:20 pts_time:2.5 x\n\
                    [Parsed_showinfo_2 @ 0x1] n:3 pts_time:nan\n\
                    [Parsed_showinfo_2 @ 0x1] config in\n";
        assert_eq!(parse_cuts(text), [1.0, 2.5]);
        let many: String = (0..2000)
            .map(|i| format!("[Parsed_showinfo] pts_time:{i}\n"))
            .collect();
        assert_eq!(parse_cuts(&many).len(), MAX_CUTS);
    }

    #[test]
    fn the_song_is_placed_where_the_movie_is() {
        assert_eq!(placing(0.0), "apad");
        assert_eq!(placing(2.5), "atrim=start=2.500,asetpts=PTS-STARTPTS,apad");
        assert_eq!(placing(-1.5), "adelay=delays=1500:all=1,apad");
        assert_eq!(
            part_of(Path::new("/a/film.final.mp4")),
            Path::new("/a/film.final.part.mp4")
        );
        assert_eq!(sound_codec(Path::new("a.WEBM"))[0], "libopus");
        assert_eq!(sound_codec(Path::new("a.mov"))[0], "aac");
        assert_eq!(
            check_target(Path::new("a.mov"), Path::new("a.mov")),
            Err(Failure::SameFile)
        );
        assert_eq!(check_target(Path::new("a.mov"), Path::new("b.mov")), Ok(()));
    }
}
