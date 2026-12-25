//! MP3 and M4A bounces. Pro Wave has no encoder of its own for them: the mix is written to a
//! temporary WAVE file that the ffmpeg program (also used for movies) encodes. The new file
//! takes its name only once it is whole.
use crate::bounce_output::FileKind;
use crate::bounce_output::Output;
use crate::i18n::tr;
use prowave_export::Audio;
use prowave_export::Container;
use prowave_export::Format;
use prowave_export::Resolution;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;

/// The bit rates offered, in kbit/s.
pub const BIT_RATES: [u16; 5] = [128, 160, 192, 256, 320];

/// The ffmpeg program, if it is installed.
pub fn encoder() -> Option<PathBuf> {
    crate::movie_decode::find("ffmpeg")
}

/// What a window says when [`encoder`] finds nothing.
pub fn missing() -> &'static str {
    tr("MP3 and M4A files need the ffmpeg program, which was not found. Install FFmpeg, then try again.")
}

/// Why `output` cannot be written on this computer, if it cannot.
pub fn blocked(output: &Output) -> Option<&'static str> {
    (output.kind.is_encoded() && encoder().is_none()).then(missing)
}

/// The sample rate of the encoded file: MP3 stops at 48 kHz and AAC at 96 kHz.
fn encoded_rate(rate: u32, output: &Output) -> u32 {
    let most = match output.kind {
        FileKind::Mp3 => 48_000,
        _ if output.lossless => return rate,
        _ => 96_000,
    };
    if rate <= most {
        rate
    } else if rate.is_multiple_of(44_100) {
        most / 48_000 * 44_100
    } else {
        most
    }
}

/// ffmpeg's arguments for the encoding, between the input and the output.
fn codec(rate: u32, output: &Output) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut add = |list: &[&str]| args.extend(list.iter().map(|a| a.to_string()));
    let bit_rate = format!("{}k", output.bit_rate);
    match output.kind {
        FileKind::Mp3 => add(&["-c:a", "libmp3lame", "-b:a", &bit_rate, "-f", "mp3"]),
        _ if output.lossless => {
            let depth = if output.resolution == Resolution::Int16 {
                "s16p"
            } else {
                "s32p"
            };
            add(&["-c:a", "alac", "-sample_fmt", depth, "-f", "ipod"]);
        }
        _ => add(&["-c:a", "aac", "-b:a", &bit_rate, "-f", "ipod"]),
    }
    let to = encoded_rate(rate, output);
    if to != rate {
        add(&["-ar", &to.to_string()]);
    }
    args
}

/// A file beside `path` that is removed when this is dropped.
struct Aside(PathBuf);

impl Aside {
    fn new(path: &Path, extension: &str) -> Self {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let stem: String = stem.chars().take(60).collect();
        Self(path.with_file_name(format!(
            ".{stem}.{}.encoding.{extension}",
            std::process::id()
        )))
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Encodes the interleaved stereo `samples`, already at their level, into `path`. Blocks until
/// ffmpeg is done.
pub fn encode(path: &Path, samples: &[f32], rate: u32, output: &Output) -> io::Result<()> {
    let ffmpeg = encoder().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, missing()))?;
    let source = Aside::new(path, "wav");
    // A lossless file holds our own rounding and dither; a lossy one gets everything.
    let format = Format {
        container: Container::Wave,
        resolution: match output.resolution {
            _ if !output.lossless || output.kind == FileKind::Mp3 => Resolution::Float32,
            Resolution::Int16 => Resolution::Int16,
            _ => Resolution::Int24,
        },
        dither: output.dither,
    };
    prowave_export::write(&source.0, &Audio::stereo(samples, rate), format)?;
    let made = Aside::new(path, output.kind.extension());
    let done = crate::movie_decode::command(&ffmpeg)
        .args(["-hide_banner", "-nostdin", "-v", "error", "-y"])
        .args(["-protocol_whitelist", "file", "-i"])
        .arg(crate::movie_decode::input(&source.0))
        .args(["-map", "0:a:0"])
        .args(codec(rate, output))
        .arg(crate::movie_decode::input(&made.0))
        .stdout(Stdio::null())
        .status()?;
    if !done.success() {
        return Err(io::Error::other(tr("ffmpeg could not encode the file")));
    }
    std::fs::rename(&made.0, path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use prowave_export::{Dither, Normalize};

    fn output(kind: FileKind, lossless: bool, resolution: Resolution) -> Output {
        Output {
            kind,
            resolution,
            dither: Dither::Tpdf,
            normalize: Normalize::Off,
            split: false,
            bit_rate: 192,
            lossless,
        }
    }

    /// One second of a 440 Hz tone at half scale, both sides.
    fn tone(rate: u32) -> Vec<f32> {
        (0..rate)
            .flat_map(|i| {
                let t = f64::from(i) / f64::from(rate);
                let v = (0.5 * (t * 440.0 * std::f64::consts::TAU).sin()) as f32;
                [v, v]
            })
            .collect()
    }

    /// What ffprobe says of the audio stream: codec, rate, channels, bits, seconds.
    fn probe(path: &Path) -> Option<Vec<String>> {
        let out = std::process::Command::new(crate::movie_decode::find("ffprobe")?)
            .args(["-v", "error", "-show_entries"])
            .arg("stream=codec_name,sample_rate,channels,bits_per_raw_sample:format=duration")
            .args(["-of", "default=noprint_wrappers=1:nokey=1"])
            .arg(path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        Some(text.lines().map(str::to_string).collect())
    }

    #[test]
    fn mp3_and_m4a_hold_what_was_asked() {
        if encoder().is_none() || crate::movie_decode::find("ffprobe").is_none() {
            eprintln!("skipped: no ffmpeg here");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        for (kind, lossless, resolution, rate, expected) in [
            (
                FileKind::Mp3,
                false,
                Resolution::Float32,
                44_100,
                ["mp3", "44100", "2"],
            ),
            (
                FileKind::Mp3,
                false,
                Resolution::Int24,
                96_000,
                ["mp3", "48000", "2"],
            ),
            (
                FileKind::M4a,
                false,
                Resolution::Float32,
                48_000,
                ["aac", "48000", "2"],
            ),
            (
                FileKind::M4a,
                true,
                Resolution::Int16,
                44_100,
                ["alac", "44100", "2"],
            ),
            (
                FileKind::M4a,
                true,
                Resolution::Int24,
                96_000,
                ["alac", "96000", "2"],
            ),
        ] {
            let out = output(kind, lossless, resolution);
            let path = dir.path().join(format!("a.{}", kind.extension()));
            encode(&path, &tone(rate), rate, &out).unwrap();
            let found = probe(&path).unwrap();
            assert_eq!(found[..3], expected, "{found:?}");
            let seconds: f64 = found.last().unwrap().parse().unwrap();
            assert!((0.99..1.1).contains(&seconds), "{found:?}");
            if lossless {
                let bits = if resolution == Resolution::Int16 {
                    "16"
                } else {
                    "24"
                };
                assert_eq!(found[3], bits, "{found:?}");
            }
            std::fs::remove_file(&path).unwrap();
        }
        // Nothing is left beside the files.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_file_that_cannot_be_made_leaves_nothing_behind() {
        if encoder().is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("taken.mp3");
        std::fs::create_dir(&path).unwrap();
        let out = output(FileKind::Mp3, false, Resolution::Float32);
        assert!(encode(&path, &tone(8_000), 8_000, &out).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn rates_stay_within_what_each_format_allows() {
        let mp3 = output(FileKind::Mp3, false, Resolution::Float32);
        let aac = output(FileKind::M4a, false, Resolution::Float32);
        let alac = output(FileKind::M4a, true, Resolution::Int24);
        for (rate, expected) in [(44_100, 44_100), (88_200, 44_100), (192_000, 48_000)] {
            assert_eq!(encoded_rate(rate, &mp3), expected);
        }
        assert_eq!(encoded_rate(176_400, &aac), 88_200);
        assert_eq!(encoded_rate(192_000, &aac), 96_000);
        assert_eq!(encoded_rate(192_000, &alac), 192_000);
    }
}
