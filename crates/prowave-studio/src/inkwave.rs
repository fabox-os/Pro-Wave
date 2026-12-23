//! Inkwave, Paint Image to Audio (File > Import, or the Tracks area's right-click menu): a
//! picture becomes a sound whose spectrogram shows it. The
//! picture's columns are time, its rows frequency (bottom = low) and its brightness loudness;
//! the sound is worked out on a worker thread (`prowave_engine::ink`, fast Griffin–Lim),
//! saved as a WAV file next to the recent projects and added as a new audio track at the
//! playhead, and the Spectrogram window (Lookout) opens on it so the picture can be seen.
use crate::picture::Picture;
use prowave_engine::Canvas;
use prowave_engine::InkSettings;
use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use crate::i18n::trf;
use std::path::Path;
/// Paint Image to Audio: the dialog and the paintings running.
#[derive(Default)]
pub struct InkwaveState {
    /// The menu entry was chosen: ask for a picture next frame.
    pub pick: bool,
    pub dialog: Option<Dialog>,
    pub jobs: Vec<Job>,
}

/// The options dialog for one picture.
pub struct Dialog {
    pub name: String,
    pub picture: Arc<Canvas>,
    /// The picture's own size, before any scaling down.
    pub size: (u32, u32),
    pub preview: Option<Picture>,
    pub settings: InkSettings,
}

pub struct Job {
    pub name: String,
    pub progress: Arc<AtomicU32>,
    pub result: Receiver<Result<PathBuf, String>>,
}

impl InkwaveState {
    /// What the running paintings are doing, for the status line.
    pub fn progress(&self) -> Option<String> {
        let job = self.jobs.first()?;
        let done = job.progress.load(Ordering::Relaxed) / 10;
        Some(trf("Painting {}: {}%", &[&job.name, &done]))
    }

    pub fn running(&self) -> bool {
        !self.jobs.is_empty()
    }
}

/// The picture at `path` as brightness (transparent pixels count as black), at most
/// [`MAX_SIDE`] on a side, and its own size.
pub fn load_picture(path: &Path) -> Result<(Canvas, (u32, u32)), String> {
    let img = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let size = (img.width(), img.height());
    let img = if size.0 > MAX_SIDE || size.1 > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let la = img.to_luma_alpha32f();
    let (width, height) = (la.width() as usize, la.height() as usize);
    let luma = la.pixels().map(|p| p.0[0] * p.0[1]).collect();
    Ok((
        Canvas {
            width,
            height,
            luma,
        },
        size,
    ))
}

/// The length a picture is painted at unless changed: 8 seconds for a square one, longer
/// for a wide one and shorter for a tall one (so it keeps its shape on a spectrogram about
/// twice as wide as it is tall), from 2 to 30 seconds.
pub fn default_seconds(width: usize, height: usize) -> f32 {
    if width == 0 || height == 0 {
        return 8.0;
    }
    (8.0 * width as f32 / height as f32).clamp(2.0, 30.0)
}

/// Paints `picture` and saves it as a stereo WAV file at `path` (the same sound in both
/// channels, so it cannot cancel when summed to mono).
pub fn render(
    picture: &Canvas,
    settings: &InkSettings,
    path: &Path,
    progress: &AtomicU32,
) -> Result<(), String> {
    let mono = prowave_engine::ink(picture, settings, progress);
    let stereo: Vec<f32> = mono.iter().flat_map(|v| [*v, *v]).collect();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    prowave_engine::write_wav(path, &stereo, settings.clamped().sample_rate)
        .map_err(|e| e.to_string())
}

/// The longest side a picture is read at: larger ones are scaled down first (the sound has
/// fewer frames and frequency bins than that anyway).
const MAX_SIDE: u32 = 2048;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_png_is_read_as_brightness_and_painted_to_a_stereo_wav_with_its_tone() {
        let dir = tempfile::tempdir().unwrap();
        // 40 × 100: black, one white row a quarter of the way up, a half-transparent pixel.
        let mut img = image::RgbaImage::new(40, 100);
        for x in 0..40 {
            img.put_pixel(x, 75, image::Rgba([255, 255, 255, 255]));
        }
        img.put_pixel(0, 0, image::Rgba([255, 255, 255, 0]));
        let png = dir.path().join("line.png");
        img.save(&png).unwrap();
        let (pic, size) = load_picture(&png).unwrap();
        assert_eq!(size, (40, 100));
        assert_eq!((pic.width, pic.height), (40, 100));
        assert!((pic.luma[75 * 40 + 3] - 1.0).abs() < 1e-3);
        assert_eq!(pic.luma[0], 0.0, "transparent counts as black");

        let settings = InkSettings {
            seconds: 1.0,
            iterations: 4,
            ..InkSettings::default()
        };
        let wav = dir.path().join("out").join("line.wav");
        let progress = AtomicU32::new(0);
        render(&pic, &settings, &wav, &progress).unwrap();
        assert_eq!(progress.load(Ordering::Relaxed), 1000);
        let file = prowave_engine::AudioFile::open(&wav).unwrap();
        assert_eq!(
            (file.channels, file.sample_rate, file.frames),
            (2, 48_000, 48_000)
        );
        let stereo = file.read_stereo().unwrap();
        let mono: Vec<f32> = stereo.chunks(2).map(|f| f[0]).collect();
        assert!(
            stereo.chunks(2).all(|f| f[0] == f[1]),
            "same in both channels"
        );
        let sp = prowave_engine::lookout(&mono, 48_000, 4096, 1024);
        let m = sp.frames / 2;
        let k = (0..sp.bins)
            .max_by(|a, b| sp.at(m, *a).total_cmp(&sp.at(m, *b)))
            .unwrap();
        let want = settings.hz_at(1.0 - 75.5 / 100.0);
        let got = sp.bin_hz(k as f32);
        assert!((got / want - 1.0).abs() < 0.05, "{got} Hz vs {want} Hz");
    }

    #[test]
    fn the_default_length_follows_the_shape_of_the_picture() {
        assert_eq!(default_seconds(500, 500), 8.0);
        assert_eq!(default_seconds(1000, 500), 16.0);
        assert_eq!(default_seconds(100, 1000), 2.0);
        assert_eq!(default_seconds(10_000, 100), 30.0);
        assert_eq!(default_seconds(0, 0), 8.0);
    }
}
