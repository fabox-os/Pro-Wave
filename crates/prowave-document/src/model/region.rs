//! A region and what it holds: notes, audio, the settings it is generated from.
use super::*;

#[derive(Clone, Default)]
pub struct Region {
    pub name: String,
    pub start_bar: f32,
    pub len_bars: f32,
    pub notes: Vec<Note>,
    /// Controller events recorded with the notes.
    pub controls: Vec<Control>,
    /// A take folder: the takes of a cycle recording and the comp that picks among them. The
    /// region's own `notes` and `controls` are then the comp, kept up to date by
    /// [`TakeFolder::apply`].
    pub folder: Option<TakeFolder>,
    /// Set for audio regions backed by a file on disk.
    pub audio: Option<AudioRegion>,
    /// Region inspector parameters (non-destructive, applied when the song is built).
    pub params: RegionParams,
    /// A Pattern or Drummer region: the settings its `notes` are made from.
    pub generated: Option<Generated>,
    /// A region of an Aria track: the words and the voice that sing its notes.
    pub aria: Option<crate::aria_voice::AriaPart>,
    /// Automation kept in the region.
    pub auto: crate::region_automation::RegionAuto,
    pub extra: RegionExtra,
}

impl Region {
    /// A region that plays `audio`.
    pub fn from_audio(name: &str, start_bar: f32, len_bars: f32, audio: AudioRegion) -> Self {
        Self {
            name: name.to_string(),
            start_bar,
            len_bars,
            notes: Vec::new(),
            controls: Vec::new(),
            folder: None,
            generated: None,
            aria: None,
            audio: Some(audio),
            params: RegionParams::default(),
            ..Default::default()
        }
    }
}

/// What makes the notes of a Pattern or Drummer region (see `pattern.rs`).
#[derive(Clone, Debug, PartialEq)]
pub enum Generator {
    Pattern(PatternParams),
    Drummer(DrummerParams),
}

/// A region whose notes are made from settings. The notes are made again whenever the
/// settings, the length of the region or the bars under it change.
#[derive(Clone, Debug, PartialEq)]
pub struct Generated {
    pub source: Generator,
    /// What the notes were last made for: the bars the region covers (see
    /// [`Project::generated_key`]).
    pub made_for: u64,
    /// The region's start, length and the song revision when `made_for` was last compared with
    /// the bars, so a frame in which none changed does not look at the bars again.
    pub seen: (u32, u32, u64),
}

impl Generated {
    pub fn new(source: Generator) -> Self {
        Self {
            source,
            made_for: 0,
            seen: (0, 0, 0),
        }
    }
}

/// Most bars the notes of a generated region are made for.
pub(super) const MAX_GENERATED_BARS: usize = 1024;

/// Logic Pro Region Inspector values.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct RegionParams {
    pub mute: bool,
    /// Playback quantize grid in beats (`None` = Off).
    pub quantize: Option<f32>,
    /// Semitones.
    pub transpose: i8,
    /// Added to every note velocity.
    pub velocity: i8,
    /// Audio regions (Logic: Region Inspector Gain, Fade In / Out, Curve, Reverse), applied
    /// non-destructively by the engine. Gain in dB; fades in quarter-note beats.
    pub gain_db: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub fade_curve: prowave_engine::FadeCurve,
    pub reverse: bool,
    /// Crossfade with the audio region this one overlaps (Logic: Drag > X-Fade): it fades in
    /// over the overlap while the earlier region fades out, with the region's curve.
    pub crossfade: bool,

    /// The region's own colour (Tinge): it keeps it when its track's colour changes. `None`: the
    /// track's colour.
    pub color: Option<Rgb>,

    /// Eddy: how many quarter notes the region repeats for after its end (0: no loop). The
    /// repeats are played, bounced and exported as copies of the region (`Project::loop_repeats`).
    pub loop_beats: f32,

    /// MIDI regions: the Region Inspector's playback parameters (see `region_midi.rs`).
    pub midi: crate::region_midi::MidiParams,

    /// A software-instrument loop: the key it was made in, so that its notes follow the
    /// project's, and the semitones that takes now (kept up to date by `loops`, not saved).
    pub loop_key: Option<crate::loops::LoopKey>,
    pub loop_shift: i8,
}

/// Logic Pro's region gain range, in dB.
pub const MIN_REGION_GAIN: f32 = -96.0;

pub const MAX_REGION_GAIN: f32 = 24.0;

impl RegionParams {
    /// The audio edits as the engine applies them.
    pub fn clip_edit(&self) -> prowave_engine::ClipEdit {
        prowave_engine::ClipEdit {
            gain_db: self.gain_db,
            fade_in_beats: self.fade_in as f64,
            fade_out_beats: self.fade_out as f64,
            fade_curve: self.fade_curve,
            reverse: self.reverse,
        }
    }

    /// Region gain that brings a file whose loudest sample is `peak` (0..1) to 0 dBFS
    /// (Logic: Normalize Region Gain). `None` for a silent file.
    pub fn normalize_gain(peak: f32) -> Option<f32> {
        (peak.is_finite() && peak > 1e-6)
            .then(|| (-20.0 * peak.log10()).clamp(MIN_REGION_GAIN, MAX_REGION_GAIN))
    }
}

#[derive(Clone)]
pub struct AudioRegion {
    pub file: AudioFile,
    /// Min/max overview, filled by a background thread after import.
    pub peaks: Arc<OnceLock<Vec<(f32, f32)>>>,
    /// Flex Time and Flex Pitch: when set, `file` is the sound made from this edit.
    pub flex: Option<crate::flex_edit::FlexEdit>,
    /// An Apple Loop region: `file` is the copy made for the project's tempo and key, and
    /// is made again when they change.
    pub follow: Option<crate::loops::link::LoopLink>,
    /// Where the region's sound starts in `file`, in the file's own frames: 0 for a region
    /// that plays its file from the start. Split puts the right-hand piece further in.
    pub start_frame: u64,
    /// How many frames of the file the region plays from `start_frame`; `None` plays to the
    /// end of the file (the case of every region that was not split).
    pub len_frames: Option<u64>,
}

/// Two regions are the same when they play the same part of the same file.
impl PartialEq for AudioRegion {
    fn eq(&self, other: &Self) -> bool {
        (&self.file.path, self.start_frame, self.len_frames)
            == (&other.file.path, other.start_frame, other.len_frames)
    }
}

impl std::fmt::Debug for AudioRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioRegion")
            .field("path", &self.file.path)
            .field("start_frame", &self.start_frame)
            .field("len_frames", &self.len_frames)
            .finish()
    }
}

impl AudioRegion {
    /// A region that plays `file` from its start to its end.
    pub fn whole(file: AudioFile, peaks: Arc<OnceLock<Vec<(f32, f32)>>>) -> Self {
        Self {
            file,
            peaks,
            flex: None,
            follow: None,
            start_frame: 0,
            len_frames: None,
        }
    }

    /// The frames of the file the region plays: where it starts and how many (to the end of the
    /// file when it is not cut short), kept inside the file.
    pub fn part(&self) -> (u64, u64) {
        let frames = self.file.frames;
        let start = self.start_frame.min(frames);
        (
            start,
            self.len_frames
                .unwrap_or(frames - start)
                .min(frames - start),
        )
    }

    /// Whether the region plays only a piece of its file (as the parts of a split do).
    pub fn plays_part(&self) -> bool {
        self.part() != (0, self.file.frames)
    }

    /// The part of the file the engine streams for this region.
    pub fn span(&self) -> prowave_engine::FileSpan {
        prowave_engine::FileSpan {
            start: self.start_frame,
            len: self.len_frames,
        }
    }

    /// The part of the file's overview (`peaks`, one entry per slice of the whole file) that
    /// the region plays. The whole overview when the region plays the whole file.
    pub fn peaks_part<'a>(&self, peaks: &'a [(f32, f32)]) -> &'a [(f32, f32)] {
        let (start, len) = self.part();
        let frames = self.file.frames.max(1) as f64;
        let n = peaks.len() as f64;
        let hi = (((start + len) as f64 / frames) * n).ceil() as usize;
        let hi = hi.min(peaks.len());
        let lo = ((start as f64 / frames) * n).floor() as usize;
        &peaks[lo.min(hi)..hi]
    }
}
