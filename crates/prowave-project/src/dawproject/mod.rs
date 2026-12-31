//! Minimal DAWproject 1.0 interchange, independently implemented from Bitwig's open MIT
//! format specification (https://github.com/bitwig/dawproject, Project.xsd and MetaData.xsd).
//! Reads and writes beat-based MIDI and unwarped embedded audio regions, tempo/meter maps
//! and basic mixer data. No plugin code or external references are loaded. Unsupported content
//! is explicitly reported; this is an interchange subset, not a lossless native format.
use super::{ProjectDoc, SigChangeDoc};
use std::collections::BTreeSet;
use std::path::Path;

mod media;
mod read;
mod write;
pub use read::{read, read_with_media};
pub use write::{write, write_with_media};

const MAX_XML: u64 = 16 << 20;
const MAX_ENTRIES: usize = 8192;
const MAX_NODES: u32 = 300_000;
const MAX_TRACKS: usize = 1024;
const MAX_BARS: f64 = 9999.0;
const MAX_BEATS: f64 = MAX_BARS * 99.0 * 4.0;
type Result<T> = std::result::Result<T, String>;
type Warnings = BTreeSet<String>;

#[derive(Debug)]
pub struct Imported {
    pub doc: ProjectDoc,
    pub warnings: Vec<String>,
}

fn warn(w: &mut Warnings, message: &str) {
    w.insert(message.into());
}

fn bounded(value: f64, min: f64, max: f64, label: &str) -> Result<f64> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(format!("invalid {label}: {value}"))
    }
}

fn sig_len(sig: (u8, u8)) -> Result<f64> {
    if (1..=99).contains(&sig.0) && matches!(sig.1, 1 | 2 | 4 | 8 | 16 | 32 | 64) {
        Ok(f64::from(sig.0) * 4.0 / f64::from(sig.1))
    } else {
        Err(format!("unsupported meter {}/{}", sig.0, sig.1))
    }
}

/// The project's one-based bar positions and quarter-note beats are different units.
/// Store both boundaries; preserve a region spanning a meter change rather than multiplying
/// by the starting meter. Reject non-bar-aligned changes the native model cannot represent.
struct Meter(Vec<(f64, f64, f64)>); // (zero-based bar, beat, length in beats)
impl Meter {
    fn new(sig: (u8, u8), changes: &[SigChangeDoc]) -> Result<Self> {
        let mut points = vec![(0.0, 0.0, sig_len(sig)?)];
        let (mut bar, mut beat, mut len) = points[0];
        for change in changes {
            let next = f64::from(change.bar) - 1.0;
            if next <= bar || next >= MAX_BARS {
                return Err("meter changes must be strictly ordered on bar boundaries".into());
            }
            beat += (next - bar) * len;
            bar = next;
            len = sig_len((change.num, change.den))?;
            points.push((bar, beat, len));
        }
        Ok(Self(points))
    }
    fn bar_at(&self, beat: f64) -> f64 {
        let i = self.0.partition_point(|p| p.1 <= beat).saturating_sub(1);
        let (bar, start, len) = self.0[i];
        1.0 + bar + (beat - start) / len
    }
    fn beat_at(&self, bar: f64) -> f64 {
        let bar = bar - 1.0;
        let i = self.0.partition_point(|p| p.0 <= bar).saturating_sub(1);
        let (start, beat, len) = self.0[i];
        beat + (bar - start) * len
    }
}

/// Beat/second conversion for ordinary audio across step or linear BPM changes. Prefix
/// times and binary searches make repeated clip conversions bounded even in large projects.
struct Clock(Vec<(f64, f64, f64, f64)>); // beat, seconds, bpm, slope
impl Clock {
    fn new(doc: &ProjectDoc) -> Result<Self> {
        let mut points = vec![(
            0.0,
            bounded(f64::from(doc.tempo), 5.0, 990.0, "tempo")?,
            doc.tempo_ramp,
        )];
        for p in &doc.tempo_changes {
            let beat = bounded(p.beat, 0.0, MAX_BEATS, "tempo point")?;
            if beat <= points.last().map_or(0.0, |p| p.0) {
                return Err("unordered tempo points".into());
            }
            points.push((
                beat,
                bounded(f64::from(p.bpm), 5.0, 990.0, "tempo")?,
                p.ramp,
            ));
        }
        let mut seconds = 0.0;
        let mut segments = Vec::with_capacity(points.len());
        for (i, &(beat, bpm, ramp)) in points.iter().enumerate() {
            let next = points.get(i + 1);
            let slope = next
                .filter(|_| ramp)
                .map_or(0.0, |n| (n.1 - bpm) / (n.0 - beat));
            segments.push((beat, seconds, bpm, slope));
            if let Some(n) = next {
                seconds += Self::elapsed(bpm, slope, n.0 - beat);
            }
        }
        Ok(Self(segments))
    }
    fn elapsed(bpm: f64, slope: f64, beats: f64) -> f64 {
        if slope.abs() < 1e-14 {
            beats * 60.0 / bpm
        } else {
            60.0 / slope * (slope * beats / bpm).ln_1p()
        }
    }
    fn seconds_at(&self, beat: f64) -> f64 {
        let i = self.0.partition_point(|p| p.0 <= beat).saturating_sub(1);
        let (start, seconds, bpm, slope) = self.0[i];
        seconds + Self::elapsed(bpm, slope, beat - start)
    }
    fn beat_at(&self, seconds: f64) -> f64 {
        let i = self.0.partition_point(|p| p.1 <= seconds).saturating_sub(1);
        let (beat, start, bpm, slope) = self.0[i];
        beat + if slope.abs() < 1e-14 {
            (seconds - start) * bpm / 60.0
        } else {
            bpm / slope * ((seconds - start) * slope / 60.0).exp_m1()
        }
    }
}

/// CLI entry point. Returns None for an ordinary app launch; otherwise the exit status.
/// New files only: no in-place conversion of either project format.
pub fn run_cli(args: &[std::ffi::OsString]) -> Option<i32> {
    let mode = args.first()?.to_str()?;
    let importing = match mode {
        "--dawproject-import" => true,
        "--dawproject-export" => false,
        _ => return None,
    };
    let run = || -> Result<Vec<String>> {
        let [_, src, dst] = args else {
            return Err(format!("usage: prowave {mode} SOURCE NEW_DESTINATION"));
        };
        let (src, dst) = (Path::new(src), Path::new(dst));
        let expected = if importing { "prowave" } else { "dawproject" };
        if dst.extension().and_then(|e| e.to_str()) != Some(expected) || dst.exists() {
            return Err(format!("destination must be a new .{expected} file"));
        }
        if importing {
            let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
            let media_dir = temp.path().join("extracted");
            let imported = read_with_media(src, &media_dir)?;
            let media = media::native_media(&imported.doc, &media_dir);
            // Publish a completed native archive atomically, never clobbering a destination.
            let parent = dst
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
            let archive = stage.path().join("import.prowave");
            super::save(&archive, &imported.doc, &media).map_err(|e| e.to_string())?;
            tempfile::TempPath::try_from_path(archive)
                .map_err(|e| e.to_string())?
                .persist_noclobber(dst)
                .map_err(|e| e.to_string())?;
            Ok(imported.warnings)
        } else {
            let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
            let dir = temp.path().join("extracted");
            let doc = super::load(src, &dir).map_err(|e| e.to_string())?;
            write_with_media(dst, &doc, &media::native_media(&doc, &dir))
        }
    };
    Some(match run() {
        Ok(warnings) => {
            for warning in warnings {
                eprintln!("Warning: {warning}");
            }
            println!("DAWproject audio/MIDI interchange complete.");
            0
        }
        Err(err) => {
            eprintln!("DAWproject: {err}");
            1
        }
    })
}

#[cfg(test)]
mod tests;
