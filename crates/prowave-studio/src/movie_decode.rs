//! Pictures of a movie, from the `ffmpeg` and `ffprobe` programs when the computer has them.
//! Every run is on a thread of its own, never the interface's or the audio's. The movie file
//! and what the programs print are untrusted: sizes, rates and lengths are checked, output is
//! read only up to a limit, a program that hangs is stopped, and they may open local files
//! only.
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::ChildStdout;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::time::Duration;
use std::time::Instant;

/// The largest picture asked of ffmpeg.
pub const FRAME_BOX: (usize, usize) = (640, 360);
pub const THUMB_BOX: (usize, usize) = (128, 72);
const MAX_FPS: f64 = 30.0;
const MAX_SIDE: u32 = 16_384;
const MAX_SECONDS: f64 = 24.0 * 3600.0;
const RUN_LIMIT: Duration = Duration::from_secs(20);
/// Further ahead than this, the decoder starts again at the new place instead of reading up.
const SEEK_AHEAD_SECONDS: f64 = 2.0;

/// Where `name` (`ffmpeg`, `ffprobe`) is: on the PATH, or where Homebrew puts it on a Mac
/// (an app started from the Finder does not have it on its PATH).
pub fn find(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

/// The two programs.
#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    ffprobe: PathBuf,
}

impl Tools {
    pub fn find() -> Option<Self> {
        Some(Self {
            ffmpeg: find("ffmpeg")?,
            ffprobe: find("ffprobe")?,
        })
    }
}

/// What a movie is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Info {
    /// The picture's size as shown (rotation and pixel shape applied).
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub seconds: f64,
}

impl Info {
    /// The size of the pictures asked for, inside `bounds`: the movie's shape, even sides.
    pub fn fit(&self, bounds: (usize, usize)) -> (usize, usize) {
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        let scale = (bounds.0 as f64 / w).min(bounds.1 as f64 / h).min(1.0);
        let even = |v: f64, most: usize| ((v / 2.0).round() as usize * 2).clamp(2, most);
        (even(w * scale, bounds.0), even(h * scale, bounds.1))
    }

    /// The rate pictures are asked at.
    pub fn play_fps(&self) -> f64 {
        self.fps.min(MAX_FPS)
    }
}

/// A picture: RGB, three bytes a pixel.
#[derive(Clone)]
pub struct Frame {
    pub size: (usize, usize),
    pub rgb: Arc<Vec<u8>>,
    /// Its time in the movie, in seconds.
    pub seconds: f64,
}

pub fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        c.creation_flags(0x0800_0000);
    }
    c
}

/// The movie's path as an argument that can only be read as a file.
pub fn input(path: &Path) -> std::ffi::OsString {
    let mut arg = std::ffi::OsString::from("file:");
    arg.push(path);
    arg
}

/// Runs a command to its end and returns at most `limit` bytes of what it printed; `None`
/// when it failed or took too long.
fn run(mut c: Command, limit: u64) -> Option<Vec<u8>> {
    let mut child = c.stdout(Stdio::piped()).spawn().ok()?;
    let out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let mut out = out.take(limit);
        out.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    });
    let started = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            // The reader is done: it has all it wants, or the program closed its output.
            Ok(None) if reader.is_finished() => {
                std::thread::sleep(Duration::from_millis(20));
                if let Ok(Some(status)) = child.try_wait() {
                    break status.success();
                }
                stop(&mut child);
                break true;
            }
            Ok(None) if started.elapsed() < RUN_LIMIT => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                stop(&mut child);
                break false;
            }
        }
    };
    let bytes = reader.join().ok()??;
    ok.then_some(bytes)
}

pub fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Asks ffprobe about the first video stream of `path`.
pub fn probe(tools: &Tools, path: &Path) -> Option<Info> {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-protocol_whitelist", "file"])
        .args(["-select_streams", "v:0", "-show_entries"])
        .arg(
            "stream=width,height,avg_frame_rate,r_frame_rate,sample_aspect_ratio,duration\
             :stream_side_data=rotation:format=duration",
        )
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(input(path));
    parse_probe(&String::from_utf8_lossy(&run(c, 64 * 1024)?))
}

/// Whether `path` has a sound stream.
pub fn has_audio(tools: &Tools, path: &Path) -> bool {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-protocol_whitelist", "file"])
        .args(["-select_streams", "a:0", "-show_entries"])
        .args(["stream=codec_type", "-of", "default=noprint_wrappers=1"])
        .arg(input(path));
    run(c, 4096).is_some_and(|out| out.starts_with(b"codec_type=audio"))
}

/// Reads ffprobe's `key=value` lines.
fn parse_probe(text: &str) -> Option<Info> {
    let ratio = |v: &str, sep: char| -> Option<f64> {
        let (a, b) = v.split_once(sep)?;
        let r = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
        (r.is_finite() && r > 0.0).then_some(r)
    };
    let (mut width, mut height, mut seconds) = (0u32, 0u32, 0.0f64);
    let (mut average, mut base, mut pixel, mut rotation) = (None, None, 1.0, 0i64);
    for line in text.lines().take(100) {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        match key {
            "width" => width = value.parse().unwrap_or(0),
            "height" => height = value.parse().unwrap_or(0),
            "avg_frame_rate" => average = ratio(value, '/'),
            "r_frame_rate" => base = ratio(value, '/'),
            "sample_aspect_ratio" => {
                pixel = ratio(value, ':')
                    .filter(|r| (0.1..=10.0).contains(r))
                    .unwrap_or(1.0);
            }
            "rotation" => rotation = value.parse().unwrap_or(0),
            // The stream's length comes first, the file's last.
            "duration" => {
                if let Ok(v) = value.parse::<f64>() {
                    seconds = seconds.max(v);
                }
            }
            _ => {}
        }
    }
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return None;
    }
    let mut width = ((f64::from(width) * pixel).round() as u32).clamp(1, MAX_SIDE);
    if rotation.rem_euclid(180) == 90 {
        std::mem::swap(&mut width, &mut height);
    }
    let fps = average
        .or(base)
        .filter(|f| (0.5..=1000.0).contains(f))
        .unwrap_or(25.0);
    // A still picture has no length.
    let seconds = if seconds.is_finite() && seconds > 0.0 {
        seconds.min(MAX_SECONDS)
    } else {
        return None;
    };
    Some(Info {
        width,
        height,
        fps,
        seconds,
    })
}

/// The ffmpeg run that writes raw pictures of `size` from `seconds` on.
fn pictures(tools: &Tools, path: &Path, seconds: f64, size: (usize, usize), fps: f64) -> Command {
    let (w, h) = size;
    let mut c = command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-protocol_whitelist", "file"])
        .args(["-ss", &format!("{seconds:.3}"), "-i"])
        .arg(input(path))
        .args(["-an", "-sn", "-dn", "-map", "0:v:0", "-vf"])
        .arg(format!(
            "fps={fps},scale={w}:{h}:force_original_aspect_ratio=decrease,\
             pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"
        ))
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo"]);
    c
}

/// One picture at `seconds`.
pub fn still(
    tools: &Tools,
    path: &Path,
    seconds: f64,
    size: (usize, usize),
    fps: f64,
) -> Option<Frame> {
    let bytes = size.0 * size.1 * 3;
    let mut c = pictures(tools, path, seconds, size, fps);
    c.args(["-frames:v", "1", "pipe:1"]);
    let rgb = run(c, bytes as u64)?;
    (rgb.len() == bytes).then(|| Frame {
        size,
        rgb: Arc::new(rgb),
        seconds,
    })
}

#[derive(Default)]
struct Shared {
    /// The newest picture asked for.
    wanted: Option<f64>,
    frame: Option<Frame>,
    /// Counts the pictures published.
    serial: u64,
    child: Option<Child>,
    quit: bool,
}

/// A thread that keeps one ffmpeg running and hands out the picture for the time last asked
/// for. Playing reads on; going back or far ahead starts ffmpeg again.
pub struct Decoder {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    fps: f64,
    asked: Option<i64>,
}

fn lock(m: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Decoder {
    /// Starts a decoder of `path`; `wake` is called after each new picture.
    pub fn new(tools: Tools, path: PathBuf, info: Info, wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new((Mutex::new(Shared::default()), Condvar::new()));
        let theirs = shared.clone();
        let _ = std::thread::Builder::new()
            .name("movie-decode".into())
            .spawn(move || decode(&theirs, &tools, &path, info, wake));
        Self {
            shared,
            fps: info.play_fps(),
            asked: None,
        }
    }

    /// Asks for the picture at `seconds`.
    pub fn want(&mut self, seconds: f64) {
        let index = (seconds * self.fps).floor() as i64;
        if self.asked != Some(index) {
            self.asked = Some(index);
            lock(&self.shared.0).wanted = Some(seconds);
            self.shared.1.notify_one();
        }
    }

    /// The newest picture and its number.
    pub fn frame(&self) -> (u64, Option<Frame>) {
        let s = lock(&self.shared.0);
        (s.serial, s.frame.clone())
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let mut s = lock(&self.shared.0);
        s.quit = true;
        // Killing ffmpeg ends a read the thread may be waiting in.
        if let Some(mut child) = s.child.take() {
            stop(&mut child);
        }
        drop(s);
        self.shared.1.notify_one();
    }
}

/// An open ffmpeg: its output and the number of the next picture in it.
struct Stream {
    out: ChildStdout,
    next: i64,
}

fn decode(
    shared: &(Mutex<Shared>, Condvar),
    tools: &Tools,
    path: &Path,
    info: Info,
    wake: impl Fn(),
) {
    let (lock_, wanted_changed) = shared;
    let fps = info.play_fps();
    let size = info.fit(FRAME_BOX);
    let mut rgb = vec![0u8; size.0 * size.1 * 3];
    let last = ((info.seconds * fps).ceil() as i64 - 1).max(0);
    let ahead = (SEEK_AHEAD_SECONDS * fps) as i64;
    let mut stream: Option<Stream> = None;
    loop {
        let seconds = {
            let mut s = lock(lock_);
            loop {
                if s.quit {
                    return;
                }
                if let Some(t) = s.wanted.take() {
                    break t;
                }
                s = wanted_changed.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        };
        let index = ((seconds * fps).floor() as i64).clamp(0, last);
        // The picture before the next one is the one on show: nothing to read.
        if stream.as_ref().is_some_and(|s| index == s.next - 1) {
            continue;
        }
        if stream
            .as_ref()
            .is_none_or(|s| index < s.next || index > s.next + ahead)
        {
            stream = None;
            let mut c = pictures(tools, path, index as f64 / fps, size, fps);
            c.arg("pipe:1").stdout(Stdio::piped());
            let mut s = lock(lock_);
            if let Some(mut old) = s.child.take() {
                stop(&mut old);
            }
            if s.quit {
                return;
            }
            let Ok(mut child) = c.spawn() else {
                continue;
            };
            stream = child.stdout.take().map(|out| Stream { out, next: index });
            s.child = Some(child);
        }
        let Some(open) = stream.as_mut() else {
            continue;
        };
        // Read up to the wanted picture, unless a newer one is asked for meanwhile.
        let mut got = false;
        while open.next <= index {
            if open.out.read_exact(&mut rgb).is_err() {
                stream = None;
                break;
            }
            open.next += 1;
            got = true;
            if lock(lock_).wanted.is_some() {
                break;
            }
        }
        if got {
            let number = stream.as_ref().map_or(index, |s| s.next - 1);
            let mut s = lock(lock_);
            s.serial += 1;
            s.frame = Some(Frame {
                size,
                rgb: Arc::new(rgb.clone()),
                seconds: number as f64 / fps,
            });
            drop(s);
            wake();
        }
    }
}

/// The test movie of this crate and of the interface.
#[cfg(any(test, feature = "test-support"))]
#[allow(clippy::unwrap_used)]
pub mod test_support {
    use super::*;

    /// A two second 320x240 test movie at 10 fps, when ffmpeg is here to make it.
    pub fn test_movie(dir: &Path) -> Option<(Tools, PathBuf)> {
        let tools = Tools::find()?;
        let path = dir.join("test movie.avi");
        let status = Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
            .arg("testsrc=size=320x240:rate=10:duration=2")
            .args(["-c:v", "mpeg4", "-y"])
            .arg(&path)
            .status()
            .ok()?;
        status.success().then_some((tools, path))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::test_support::test_movie;
    use super::*;

    #[test]
    fn probe_output_is_parsed_and_checked() {
        let text = "width=1920\nheight=1080\nsample_aspect_ratio=1:1\n\
                    r_frame_rate=30000/1001\navg_frame_rate=30000/1001\nduration=12.5\n";
        let info = parse_probe(text).unwrap();
        assert_eq!((info.width, info.height), (1920, 1080));
        assert!((info.fps - 29.97).abs() < 0.01);
        assert_eq!(info.fit(FRAME_BOX), (640, 360));
        // A phone's upright movie, and pixels that are not square.
        let turned = parse_probe("width=1920\nheight=1080\nrotation=-90\nduration=1\n").unwrap();
        assert_eq!((turned.width, turned.height), (1080, 1920));
        assert_eq!(turned.fit(FRAME_BOX), (202, 360));
        let wide = parse_probe(
            "width=720\nheight=576\nsample_aspect_ratio=16:11\nduration=1\navg_frame_rate=0/0\n",
        )
        .unwrap();
        assert_eq!((wide.width, wide.fps), (1047, 25.0));
        for bad in [
            "",
            "width=0\nheight=10\nduration=1",
            "width=999999999\nheight=10\nduration=1",
            "width=10\nheight=10",
            "width=10\nheight=10\nduration=nan",
        ] {
            assert_eq!(parse_probe(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ffmpeg_decodes_pictures_at_the_asked_time() {
        let dir = tempfile::tempdir().unwrap();
        let Some((tools, path)) = test_movie(dir.path()) else {
            eprintln!("skipped: no ffmpeg on this computer");
            return;
        };
        let info = probe(&tools, &path).unwrap();
        assert_eq!((info.width, info.height), (320, 240));
        assert!((info.fps - 10.0).abs() < 0.01 && (info.seconds - 2.0).abs() < 0.2);
        let size = info.fit(THUMB_BOX);
        let first = still(&tools, &path, 0.0, size, 10.0).unwrap();
        let later = still(&tools, &path, 1.5, size, 10.0).unwrap();
        assert_eq!(first.rgb.len(), size.0 * size.1 * 3);
        assert_ne!(first.rgb, later.rgb, "the test pattern moves");
        assert!(probe(&tools, &dir.path().join("none.avi")).is_none());
        // Forwards, far forwards and backwards.
        let mut decoder = Decoder::new(tools, path, info, || {});
        for want in [0.0, 0.3, 1.8, 0.5] {
            decoder.want(want);
            let started = Instant::now();
            loop {
                let (_, frame) = decoder.frame();
                if frame.is_some_and(|f| (f.seconds - want).abs() < 0.051) {
                    break;
                }
                assert!(started.elapsed() < RUN_LIMIT, "no picture for {want}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}
