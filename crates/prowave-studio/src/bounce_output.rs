//! What a bounce or an export does with its rendered mix: the level (Normalize), the file type,
//! the resolution and dither, one interleaved file or a split pair.
use crate::i18n::tr;
use prowave_export::level;
use prowave_export::pcm;
use prowave_export::Audio;
use prowave_export::Container;
pub use prowave_export::Dither;
use prowave_export::Format;
pub use prowave_export::Normalize;
pub use prowave_export::Resolution;
use std::io;
use std::path::Path;
use std::path::PathBuf;

/// The file types a bounce writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FileKind {
    #[default]
    Wave,
    Aiff,
    Caf,
    Flac,
    Mp3,
    M4a,
}

impl FileKind {
    pub const ALL: [Self; 6] = [
        Self::Wave,
        Self::Aiff,
        Self::Caf,
        Self::Flac,
        Self::Mp3,
        Self::M4a,
    ];

    /// Whether this build can offer it: a browser cannot run ffmpeg.
    pub fn offered(self) -> bool {
        !(cfg!(target_arch = "wasm32") && self.is_encoded())
    }

    /// Whether ffmpeg makes the file (see [`crate::bounce_encode`]).
    pub fn is_encoded(self) -> bool {
        matches!(self, Self::Mp3 | Self::M4a)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Wave => "WAVE",
            Self::Aiff => "AIFF",
            Self::Caf => "CAF",
            Self::Flac => "FLAC",
            Self::Mp3 => "MP3",
            Self::M4a => "M4A",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Wave => "wav",
            Self::Aiff => "aif",
            Self::Caf => "caf",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
        }
    }

    /// [`FileKind::extension`] as the filter of a file dialog takes it.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Wave => &["wav"],
            Self::Aiff => &["aif"],
            Self::Caf => &["caf"],
            Self::Flac => &["flac"],
            Self::Mp3 => &["mp3"],
            Self::M4a => &["m4a"],
        }
    }

    fn container(self) -> Option<Container> {
        match self {
            Self::Wave => Some(Container::Wave),
            Self::Aiff => Some(Container::Aiff),
            Self::Caf => Some(Container::Caf),
            Self::Flac | Self::Mp3 | Self::M4a => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Output {
    pub kind: FileKind,
    /// FLAC has no floating point: it is written in 24 bits instead.
    pub resolution: Resolution,
    pub dither: Dither,
    pub normalize: Normalize,
    /// Two mono files, `Name.L` and `Name.R`, instead of one stereo file (WAVE, AIFF and CAF).
    pub split: bool,
    /// MP3 and AAC: the bit rate in kbit/s.
    pub bit_rate: u16,
    /// M4A: Apple Lossless instead of AAC.
    pub lossless: bool,
}

impl Output {
    /// What is written when nothing was asked: the mix as heard, 32-bit float WAVE, or what the
    /// name's ending says (FLAC in 24 bits, MP3 or AAC at 256 kbit/s).
    pub fn for_path(path: &Path) -> Self {
        let kind = if crate::bounce::is_flac(path) {
            FileKind::Flac
        } else {
            let ending = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            [FileKind::Mp3, FileKind::M4a]
                .into_iter()
                .find(|k| ending.eq_ignore_ascii_case(k.extension()))
                .unwrap_or_default()
        };
        Self {
            kind,
            resolution: if kind == FileKind::Flac {
                Resolution::Int24
            } else {
                Resolution::Float32
            },
            dither: Dither::None,
            normalize: Normalize::Off,
            split: false,
            bit_rate: 256,
            lossless: false,
        }
    }

    /// The files [`Output::write`] makes for `path`.
    pub fn paths(&self, path: &Path) -> Vec<PathBuf> {
        if self.split && self.kind.container().is_some() {
            prowave_export::split_paths(path).to_vec()
        } else {
            vec![path.to_path_buf()]
        }
    }

    /// Sets the level of the interleaved stereo `samples`, which may go over full scale.
    fn set_level(&self, samples: &mut [f32]) {
        if self.normalize == Normalize::Off {
            // As heard: the engine's output stops at full scale.
            samples.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
        } else {
            level::normalize(samples, self.normalize);
        }
    }

    /// The files [`Output::write`] would make for `path`, as names and bytes, where there is no
    /// file system (a browser). MP3 and M4A need ffmpeg, which is not there.
    pub fn encode(
        &self,
        path: &Path,
        mut samples: Vec<f32>,
        rate: u32,
    ) -> io::Result<Vec<(String, Vec<u8>)>> {
        self.set_level(&mut samples);
        if self.kind.is_encoded() {
            return Err(io::Error::other("this file type needs ffmpeg"));
        }
        let name = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let Some(container) = self.kind.container() else {
            let (left, right, bits) = self.quantized(&samples, rate);
            let bytes = prowave_engine::encode_flac_int(&left, &right, rate, bits)?;
            return Ok(vec![(name(path), bytes)]);
        };
        let format = Format {
            container,
            resolution: self.resolution,
            dither: self.dither,
        };
        let paths = self.paths(path);
        let channels = if paths.len() == 2 { 1 } else { 2 };
        paths
            .iter()
            .enumerate()
            .map(|(side, path)| {
                let one;
                let samples: &[f32] = if channels == 1 {
                    one = pcm::channel(&samples, 2, side);
                    &one
                } else {
                    &samples
                };
                let audio = Audio {
                    samples,
                    channels,
                    sample_rate: rate,
                    first_channel: side as u16,
                };
                Ok((name(path), prowave_export::to_bytes(&audio, format)?))
            })
            .collect()
    }

    /// Sets the level of the interleaved stereo `samples` (which may go over full scale) and
    /// writes them.
    pub fn write(&self, path: &Path, mut samples: Vec<f32>, rate: u32) -> io::Result<()> {
        self.set_level(&mut samples);
        if self.kind.is_encoded() {
            return crate::bounce_encode::encode(path, &samples, rate, self);
        }
        if *self == Self::for_path(path) {
            // As bounces have always been written.
            return match self.kind {
                FileKind::Flac => prowave_engine::write_flac(path, &samples, rate),
                _ => prowave_engine::write_wav(path, &samples, rate),
            };
        }
        let Some(container) = self.kind.container() else {
            return self.write_flac(path, &samples, rate);
        };
        let format = Format {
            container,
            resolution: self.resolution,
            dither: self.dither,
        };
        let paths = self.paths(path);
        if let [left, right] = paths.as_slice() {
            for (side, path) in [left, right].into_iter().enumerate() {
                let one = pcm::channel(&samples, 2, side);
                let audio = Audio {
                    samples: &one,
                    channels: 1,
                    sample_rate: rate,
                    first_channel: side as u16,
                };
                prowave_export::write(path, &audio, format)?;
            }
            return Ok(());
        }
        prowave_export::write(path, &Audio::stereo(&samples, rate), format)
    }

    fn write_flac(&self, path: &Path, samples: &[f32], rate: u32) -> io::Result<()> {
        let (left, right, bits) = self.quantized(samples, rate);
        prowave_engine::write_flac_int(path, &left, &right, rate, bits)
    }

    /// The two channels as whole numbers of 16 or 24 bits, dithered, for a FLAC file.
    fn quantized(&self, samples: &[f32], rate: u32) -> (Vec<i32>, Vec<i32>, u32) {
        let bits = if self.resolution == Resolution::Int16 {
            16
        } else {
            24
        };
        let [left, right] = [0, 1].map(|c| {
            let mut q = prowave_export::dither::Quantizer::new(self.dither, bits, rate, c);
            samples
                .iter()
                .skip(c)
                .step_by(2)
                .map(|&s| q.next(s))
                .collect::<Vec<i32>>()
        });
        (left, right, bits)
    }
}

/// The words of the windows' choices.
pub fn resolution_name(resolution: Resolution) -> &'static str {
    match resolution {
        Resolution::Int16 => tr("16-bit"),
        Resolution::Int24 => tr("24-bit"),
        Resolution::Float32 => tr("32-bit float"),
    }
}

pub fn dither_name(dither: Dither) -> &'static str {
    match dither {
        Dither::None => tr("None"),
        Dither::Tpdf => "TPDF",
        Dither::Shaped => tr("TPDF, noise shaped"),
    }
}

pub fn normalize_name(normalize: Normalize) -> &'static str {
    match normalize {
        Normalize::Off => tr("Off"),
        Normalize::OverloadProtection => tr("Overload Protection Only"),
        Normalize::On => tr("On"),
    }
}

/// What the choices of a window allow each other.
impl Output {
    /// Whether it is a compressed file that loses nothing.
    pub fn is_lossless_m4a(&self) -> bool {
        self.kind == FileKind::M4a && self.lossless
    }

    /// Whether it is a compressed file that loses detail.
    pub fn is_lossy(&self) -> bool {
        self.kind.is_encoded() && !self.is_lossless_m4a()
    }

    /// Whether the file can be written at `resolution`.
    pub fn allows(&self, resolution: Resolution) -> bool {
        let integer_only = self.kind == FileKind::Flac || self.is_lossless_m4a();
        !self.is_lossy() && !(integer_only && resolution == Resolution::Float32)
    }

    /// Takes back a resolution the file type cannot have.
    pub fn settle(&mut self) {
        let integer_only = self.kind == FileKind::Flac || self.is_lossless_m4a();
        if integer_only && self.resolution == Resolution::Float32 {
            self.resolution = Resolution::Int24;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn read(path: &Path) -> (Vec<f32>, u32) {
        let file = prowave_engine::AudioFile::open(path).unwrap();
        (file.read_stereo().unwrap(), file.sample_rate)
    }

    fn peak(path: &Path) -> f32 {
        level::peak(&read(path).0)
    }

    /// A stereo ramp that goes to 1.5 times full scale on the left, half that on the right.
    fn hot() -> Vec<f32> {
        (0..2000)
            .flat_map(|i| {
                let v = 1.5 * (i as f32 * 0.05).sin();
                [v, v * 0.5]
            })
            .collect()
    }

    #[test]
    fn every_type_and_resolution_reads_back_at_the_level_asked() {
        let dir = tempfile::tempdir().unwrap();
        for kind in FileKind::ALL.into_iter().filter(|k| !k.is_encoded()) {
            for resolution in [Resolution::Int16, Resolution::Int24, Resolution::Float32] {
                for normalize in [Normalize::OverloadProtection, Normalize::Off] {
                    let path = dir.path().join(format!("a.{}", kind.extension()));
                    let out = Output {
                        kind,
                        resolution,
                        dither: Dither::Tpdf,
                        normalize,
                        ..Output::for_path(&path)
                    };
                    out.write(&path, hot(), 44_100).unwrap();
                    let (samples, rate) = read(&path);
                    let what = format!("{kind:?} {resolution:?} {normalize:?}");
                    assert_eq!((samples.len(), rate), (4000, 44_100), "{what}");
                    assert!((peak(&path) - 1.0).abs() < 1e-3, "{what} {}", peak(&path));
                    // Frame 10: 1.5 sin(0.5) left, half right; protection turns both down.
                    let expected = 1.5 * 0.5f32.sin();
                    let gain = if normalize == Normalize::Off {
                        1.0
                    } else {
                        1.0 / level::peak(&hot())
                    };
                    assert!((samples[20] - expected * gain).abs() < 1e-3, "{what}");
                    assert!((samples[21] - expected * gain * 0.5).abs() < 1e-3, "{what}");
                }
            }
        }
    }

    #[test]
    fn split_writes_a_left_and_a_right_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Song.wav");
        let out = Output {
            split: true,
            normalize: Normalize::On,
            ..Output::for_path(&path)
        };
        out.write(&path, hot(), 48_000).unwrap();
        assert!(!path.exists());
        let [left, right] = [dir.path().join("Song.L.wav"), dir.path().join("Song.R.wav")];
        assert!((peak(&left) - 1.0).abs() < 1e-6);
        assert!((peak(&right) - 0.5).abs() < 1e-3, "{}", peak(&right));
    }

    #[test]
    fn the_default_is_the_mix_as_heard() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "a.flac"] {
            let path = dir.path().join(name);
            Output::for_path(&path).write(&path, hot(), 48_000).unwrap();
            assert!((peak(&path) - 1.0).abs() < 1e-3);
        }
    }
}
