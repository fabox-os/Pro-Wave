//! Flex Time and Flex Pitch on audio regions (Logic: the Flex mode of a track, Quantize of
//! audio, Flex Pitch's Pitch Correction and "Create MIDI Track from Flex Pitch Data").
//!
//! An edit is kept as data on the region ([`FlexEdit`]): the mode, the Flex markers (a moment
//! of the recording and where it now plays) and the pitch moves. The sound the region plays
//! is made from it in the background (`prowave_engine::warp` and `shift_pitch`) and written to
//! a file in the temporary folder; until it is ready the region plays what it played before.
//! The recording itself is never changed, and the edit is saved with the project and made
//! again when the project opens.
//!
//! The commands that need to know the recording (where the hits are, which notes are sung)
//! read it on a thread too and apply their result when it comes back, if the region is still
//! there.
use crate::i18n::{tr, trf};
use crate::model::{AudioRegion, Note, Project, Region, Track, TrackKind};
use crate::UiState;
use prowave_engine::{AudioFile, FlexMode, PitchShift, TempoMap, WarpPoint};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Independent gain adjustment for one source-time span. Keeping source coordinates means
/// it follows the actual sung note when the user changes Flex Time afterwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GainShift {
    pub start: f64,
    pub end: f64,
    pub db: f32,
}

/// Only finite, bounded, ordered, non-overlapping gain ranges are accepted. Invalid overlapping
/// data on disk is conservatively omitted rather than repeatedly multiplying the same audio.
pub(crate) fn clean_gain_ranges(ranges: impl IntoIterator<Item = GainShift>) -> Vec<GainShift> {
    let mut ranges: Vec<_> = ranges
        .into_iter()
        .take(prowave_engine::MAX_FLEX_POINTS)
        .filter(|r| {
            r.start.is_finite()
                && r.end.is_finite()
                && r.start >= 0.0
                && r.end > r.start
                && r.db.is_finite()
                && (-30.0..=12.0).contains(&r.db)
                && r.db.abs() > 0.001
        })
        .collect();
    ranges.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut end = 0.0;
    ranges.retain(|range| {
        if range.start < end {
            false
        } else {
            end = range.end;
            true
        }
    });
    ranges
}

/// The Flex edit of an audio region.
#[derive(Clone, Debug)]
pub struct FlexEdit {
    pub mode: FlexMode,
    /// Flex markers: `src` seconds into the recording plays at `dst` seconds from the start of
    /// the region.
    pub markers: Vec<WarpPoint>,
    /// Flex Pitch: stretches of the result (seconds from the region's start) moved in pitch.
    pub pitch: Vec<PitchShift>,
    /// Per-note gain in source seconds (transformed through Flex Time at render).
    pub gain: Vec<GainShift>,
    /// Flex Pitch keeps the formants of a voice where they were, so a voice moved up does not
    /// sound smaller (for voices: on a plain tone a big move down sounds worse with it).
    pub keep_formants: bool,
    /// The recording the edit starts from (the region's `file` is the result).
    pub original: AudioFile,
    /// The [`FlexEdit::fingerprint`] the region's `file` was made for (0: not made yet).
    pub rendered: u64,
}

impl FlexEdit {
    pub fn new(original: AudioFile, mode: FlexMode) -> Self {
        Self {
            mode,
            markers: Vec::new(),
            pitch: Vec::new(),
            gain: Vec::new(),
            keep_formants: false,
            original,
            rendered: 0,
        }
    }

    /// A number that changes with anything that changes the sound.
    pub fn fingerprint(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |w: u64| h = (h ^ w).wrapping_mul(0x0000_0100_0000_01b3);
        for b in self.original.path.to_string_lossy().bytes() {
            mix(u64::from(b));
        }
        // The recording itself: a file that was replaced under the same name is another sound.
        mix(self.original.frames);
        mix(u64::from(self.original.sample_rate));
        mix(self.original.channels as u64);
        mix(std::fs::metadata(&self.original.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs()));
        for b in self.mode.name().bytes() {
            mix(u64::from(b));
        }
        mix(u64::from(self.keep_formants));
        for m in &self.markers {
            mix(m.src.to_bits());
            mix(m.dst.to_bits());
        }
        mix(0xfeed);
        for p in &self.pitch {
            mix(p.start.to_bits());
            mix(p.end.to_bits());
            mix(u64::from(p.semitones.to_bits()));
        }
        // Old gain-free caches retain their identity. A gain edit invalidates only its own
        // rendered sound, just like time and pitch edits.
        if !self.gain.is_empty() {
            mix(0x6a11);
            for g in &self.gain {
                mix(g.start.to_bits());
                mix(g.end.to_bits());
                mix(u64::from(g.db.to_bits()));
            }
        }
        mix(u64::from(self.keep_formants));
        h.max(1)
    }

    /// The length of the sound the edit makes, in seconds: the rendered result has this length.
    /// The region's end and the Flex markers on screen are both placed by it.
    pub fn length(&self) -> f64 {
        let duration = self.original.duration_secs().max(0.0);
        match self.markers.last() {
            Some(m) => m.dst + (duration - m.src).max(0.0),
            None => duration,
        }
    }

    /// Nothing is moved: the region plays the recording itself.
    pub fn is_neutral(&self) -> bool {
        self.markers.is_empty() && self.pitch.is_empty() && self.gain.is_empty()
    }

    /// Where moment `src` of the recording plays, in seconds from the region's start.
    pub fn place_of(&self, src: f64) -> f64 {
        let mut prev = WarpPoint { src: 0.0, dst: 0.0 };
        for m in &self.markers {
            if src < m.src {
                let span = m.src - prev.src;
                return if span > 0.0 {
                    prev.dst + (src - prev.src) * (m.dst - prev.dst) / span
                } else {
                    m.dst
                };
            }
            prev = *m;
        }
        prev.dst + (src - prev.src)
    }
}

/// What a command does once the recording has been read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Flex markers on the hits, moved to the nearest step of `grid` beats.
    Quantize { grid: f64 },
    /// Flex markers on the beats, moved to the project's beats: the region follows the
    /// project's tempo (Smart Tempo: Adapt Region Tempo).
    FollowProjectTempo,
    /// Flex Pitch: every note moved to the nearest note of the project's key.
    CorrectPitch,
    /// A new software instrument track with the notes Flex Pitch hears.
    MidiFromPitch,
    /// Detect original monophonic notes for the non-destructive per-note editor.
    PitchEditor,
    /// The notes Flex Pitch hears, kept for the note editor (Crest) to show.
    FindNotes,
}

/// What the background work found.
enum Outcome {
    Markers {
        markers: Vec<WarpPoint>,
        /// The length of the result, in seconds.
        length: f64,
    },
    Pitch(Vec<PitchShift>),
    Notes(Vec<prowave_engine::DetectedNote>),
    EditorNotes(Vec<prowave_engine::DetectedNote>),
    /// The notes of the recording as the note editor shows them.
    Heard(Vec<prowave_engine::DetectedNote>),
}

struct Task {
    track: usize,
    region: usize,
    /// The recording it was started for, to check it is still the same region.
    path: PathBuf,
    command: Command,
    result: Receiver<Result<Outcome, String>>,
    pitch_target: Option<PitchTarget>,
}

struct Render {
    fingerprint: u64,
    result: Receiver<Result<AudioFile, String>>,
}

/// The Flex work running in the background.
#[derive(Default)]
pub struct FlexState {
    tasks: Vec<Task>,
    renders: Vec<Render>,
    /// Regions whose edits are to be removed (it needs the context, which the menus lack).
    removals: Vec<(usize, usize)>,
    /// A Flex marker is being dragged with the pointer: the sound is made once it is let go,
    /// not for every position on the way there.
    pub marker_dragging: bool,
    pitch_editor: Option<PitchEditor>,
}

impl FlexState {
    /// Whether anything is still being worked on.
    pub fn busy(&self) -> bool {
        !self.tasks.is_empty() || !self.renders.is_empty() || !self.removals.is_empty()
    }

    /// Removes the Flex edits of region `r` of track `t` on the next [`poll`].
    pub fn remove_later(&mut self, t: usize, r: usize) {
        self.removals.push((t, r));
    }
}

/// Keep the pitch editor to complete recordings that the existing bounded Flex renderer can
/// actually render, without silently cutting off the end or allocating very large buffers.
const MAX_PITCH_EDITOR_SECONDS: f64 = 180.0;
const MAX_PITCH_EDITOR_FRAMES: u64 = 16_000_000;

/// The region and its source-time mapping that the detected notes describe. Pitch shifts may
/// change while the editor is open (including Undo), but changing the source or time mapping
/// invalidates the analysis. Editor jobs are discarded on project replacement as well.
#[derive(Clone, Debug, PartialEq)]
struct PitchTarget {
    track: usize,
    region: usize,
    track_name: String,
    region_name: String,
    start_bar: f32,
    len_bars: f32,
    path: PathBuf,
    frames: u64,
    rate: u32,
    channels: usize,
    modified: Option<std::time::SystemTime>,
    markers: Vec<WarpPoint>,
}

impl PitchTarget {
    fn of(p: &Project, t: usize, r: usize) -> Option<Self> {
        let track = p.tracks.get(t)?;
        let region = track.regions.get(r)?;
        let audio = region.audio.as_ref()?;
        if audio.plays_part() {
            return None;
        }
        let recording = recording_of(audio);
        let modified = std::fs::metadata(&recording.path)
            .and_then(|m| m.modified())
            .ok();
        Some(Self {
            track: t,
            region: r,
            track_name: track.name.clone(),
            region_name: region.name.clone(),
            start_bar: region.start_bar,
            len_bars: region.len_bars,
            path: recording.path.clone(),
            frames: recording.frames,
            rate: recording.sample_rate,
            channels: recording.channels,
            modified,
            markers: audio
                .flex
                .as_ref()
                .map_or_else(Vec::new, |f| f.markers.clone()),
        })
    }

    fn still_there(&self, p: &Project) -> bool {
        Self::of(p, self.track, self.region).as_ref() == Some(self)
    }
}

struct PitchEditor {
    target: PitchTarget,
    notes: Vec<prowave_engine::DetectedNote>,
    waiting: bool,
    error: Option<String>,
    selected: usize,
    draft: f32,
    last_seen: f32,
    draft_gain: f32,
    last_gain: f32,
    pitch_dirty: bool,
    gain_dirty: bool,
}

impl PitchEditor {
    fn new(target: PitchTarget) -> Self {
        Self {
            target,
            notes: Vec::new(),
            waiting: true,
            error: None,
            selected: 0,
            draft: 0.0,
            last_seen: 0.0,
            draft_gain: 0.0,
            last_gain: 0.0,
            pitch_dirty: false,
            gain_dirty: false,
        }
    }
}

/// Replace only one detected note's pitch span; retain older pitch data outside the span,
/// including partially overlapping edits, and never touch the original audio or Flex Time.
/// The order of old overlapping ranges is kept, so their pre-existing precedence is unchanged.
fn replace_pitch_span(
    old: &[PitchShift],
    start: f64,
    end: f64,
    semitones: f32,
) -> Option<Vec<PitchShift>> {
    if !(start.is_finite()
        && end.is_finite()
        && start >= 0.0
        && end > start
        && semitones.is_finite()
        && (-24.0..=24.0).contains(&semitones))
    {
        return None;
    }
    let mut next = Vec::with_capacity(old.len().min(prowave_engine::MAX_FLEX_POINTS) + 2);
    for &shift in old {
        if shift.end <= start || shift.start >= end {
            next.push(shift);
        } else {
            if shift.start < start {
                next.push(PitchShift {
                    end: start,
                    ..shift
                });
            }
            if shift.end > end {
                next.push(PitchShift {
                    start: end,
                    ..shift
                });
            }
        }
        if next.len() > prowave_engine::MAX_FLEX_POINTS {
            return None;
        }
    }
    if semitones.abs() > 0.001 {
        next.push(PitchShift {
            start,
            end,
            semitones,
        });
    }
    (next.len() <= prowave_engine::MAX_FLEX_POINTS).then_some(next)
}

/// Replace one gain edit in source time without changing any other edit; a zero value clears
/// only that span. The validated, sorted result makes rendering linear in audio length.
fn replace_gain_span(old: &[GainShift], start: f64, end: f64, db: f32) -> Option<Vec<GainShift>> {
    if !(start.is_finite()
        && end.is_finite()
        && start >= 0.0
        && end > start
        && db.is_finite()
        && (-30.0..=12.0).contains(&db))
    {
        return None;
    }
    let mut next = Vec::with_capacity(old.len().min(prowave_engine::MAX_FLEX_POINTS) + 2);
    for &range in old {
        if range.end <= start || range.start >= end {
            next.push(range);
        } else {
            if range.start < start {
                next.push(GainShift {
                    end: start,
                    ..range
                });
            }
            if range.end > end {
                next.push(GainShift {
                    start: end,
                    ..range
                });
            }
        }
        if next.len() > prowave_engine::MAX_FLEX_POINTS {
            return None;
        }
    }
    if db.abs() > 0.001 {
        next.push(GainShift { start, end, db });
    }
    (next.len() <= prowave_engine::MAX_FLEX_POINTS).then(|| clean_gain_ranges(next))
}

fn gain_at(p: &Project, target: &PitchTarget, note: prowave_engine::DetectedNote) -> f32 {
    let mid = source_at(&target.markers, (note.start + note.end) * 0.5);
    audio_of(p, target.track, target.region)
        .and_then(|a| a.flex.as_ref())
        .and_then(|f| f.gain.iter().find(|g| g.start <= mid && g.end > mid))
        .map_or(0.0, |g| g.db)
}

fn pitch_at(p: &Project, target: &PitchTarget, note: prowave_engine::DetectedNote) -> f32 {
    let mid = (note.start + note.end) * 0.5;
    audio_of(p, target.track, target.region)
        .and_then(|a| a.flex.as_ref())
        .and_then(|f| f.pitch.iter().rev().find(|s| s.start <= mid && s.end > mid))
        .map_or(0.0, |s| s.semitones)
}

/// Apply the selected note's edit as one document change, letting the real background Flex
/// render pipeline make the new sound. The original source and all other notes stay intact.
fn apply_note_edit(
    p: &mut Project,
    target: &PitchTarget,
    note: prowave_engine::DetectedNote,
    shift: Option<f32>,
    gain_db: Option<f32>,
) -> Result<bool, &'static str> {
    if !target.still_there(p) {
        return Err(tr("The region changed. Reopen Flex Pitch."));
    }
    let edit = audio_of(p, target.track, target.region).and_then(|a| a.flex.as_ref());
    let current_pitch = edit.map_or(&[][..], |f| f.pitch.as_slice());
    let current_gain = edit.map_or(&[][..], |f| f.gain.as_slice());
    // Only the parameters explicitly edited by the user are replaced. Editing gain alone
    // must not flatten a previously non-uniform pitch adjustment on this note (and vice versa).
    let next_pitch = match shift {
        Some(shift) => replace_pitch_span(current_pitch, note.start, note.end, shift)
            .ok_or_else(|| tr("Flex Pitch: too many edit ranges"))?,
        None => current_pitch.to_vec(),
    };
    let next_gain = match gain_db {
        Some(db) => replace_gain_span(
            current_gain,
            source_at(&target.markers, note.start),
            source_at(&target.markers, note.end),
            db,
        )
        .ok_or_else(|| tr("Flex Pitch: too many edit ranges"))?,
        None => current_gain.to_vec(),
    };
    if current_pitch == next_pitch && current_gain == next_gain {
        return Ok(false);
    }
    let mode = flex_mode_of(p, target.track, target.region);
    set_mode(p, target.track, target.region, mode);
    if let Some(f) = p.tracks[target.track].regions[target.region]
        .audio
        .as_mut()
        .and_then(|a| a.flex.as_mut())
    {
        f.pitch = next_pitch;
        f.gain = next_gain;
        p.song_rev += 1;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn pitch_label(pitch: f32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let key = pitch.round() as i32;
    let cents = ((pitch - key as f32) * 100.0).round() as i32;
    format!(
        "{}{} {:+}¢",
        NAMES[key.rem_euclid(12) as usize],
        key.div_euclid(12) - 1,
        cents
    )
}

/// A real per-note Flex Pitch editor, accessible from each whole audio region's context menu.
/// Selecting a note or adjusting the draft does not change the project until Apply is clicked.
pub fn show_pitch_editor(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(editor) = s.flex.pitch_editor.as_mut() else {
        return;
    };
    let mut open = true;
    let mut apply = None;
    let was_valid = editor.target.still_there(p);
    if !was_valid {
        editor.error = Some(tr("The region changed. Reopen Flex Pitch.").to_string());
    }
    egui::Window::new(tr("Flex Pitch Editor…"))
        .id(egui::Id::unique("flex_pitch_editor"))
        .default_width(430.0)
        .resizable(true)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.heading(&editor.target.region_name);
            if let Some(error) = &editor.error {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
                return;
            }
            if editor.waiting {
                ui.spinner();
                ui.label(tr("Flex: analysing…"));
                return;
            }
            if editor.notes.is_empty() {
                ui.label(tr("no notes with a clear pitch found"));
                return;
            }
            let mut selected = editor.selected.min(editor.notes.len() - 1);
            ui.horizontal(|ui| {
                ui.strong(tr("Note"));
                ui.strong(tr("Time"));
                ui.strong(tr("Pitch"));
                ui.strong(tr("Gain"));
            });
            egui::ScrollArea::vertical().max_height(240.0).show_rows(
                ui,
                23.0,
                editor.notes.len(),
                |ui, rows| {
                    for i in rows {
                        let note = editor.notes[i];
                        let row = ui.selectable_label(
                            i == selected,
                            format!(
                                "{:>3}   {:>7.2}–{:>7.2} s    {}    {:+.1} dB",
                                i + 1,
                                note.start,
                                note.end,
                                pitch_label(note.pitch + pitch_at(p, &editor.target, note)),
                                gain_at(p, &editor.target, note)
                            ),
                        );
                        #[cfg(test)]
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::unique(("flex_pitch_test_note", i)), row.rect)
                        });
                        if row.clicked() {
                            selected = i;
                        }
                    }
                },
            );
            let note = editor.notes[selected];
            let current = pitch_at(p, &editor.target, note);
            let current_gain = gain_at(p, &editor.target, note);
            if selected != editor.selected || current != editor.last_seen {
                editor.draft = current;
                editor.last_seen = current;
                editor.pitch_dirty = false;
            }
            if selected != editor.selected || current_gain != editor.last_gain {
                editor.draft_gain = current_gain;
                editor.last_gain = current_gain;
                editor.gain_dirty = false;
            }
            editor.selected = selected;
            ui.separator();
            ui.label(format!(
                "{} → {}",
                pitch_label(note.pitch),
                pitch_label(note.pitch + editor.draft)
            ));
            ui.horizontal(|ui| {
                ui.label(tr("Pitch:"));
                let pitch = ui.add(
                    egui::DragValue::new(&mut editor.draft)
                        .range(-24.0..=24.0)
                        .speed(0.01)
                        .fixed_decimals(2)
                        .suffix(format!(" {}", tr("semitones"))),
                );
                editor.pitch_dirty |= pitch.changed();
                if ui.button(tr("Reset")).clicked() {
                    editor.draft = 0.0;
                    editor.pitch_dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Gain:"));
                let gain = ui.add(
                    egui::DragValue::new(&mut editor.draft_gain)
                        .range(-30.0..=12.0)
                        .speed(0.1)
                        .fixed_decimals(1)
                        .suffix(" dB"),
                );
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique("flex_pitch_test_gain"), gain.rect)
                });
                editor.gain_dirty |= gain.changed();
                let reset = ui.button(tr("Reset"));
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique("flex_pitch_test_reset_gain"), reset.rect)
                });
                if reset.clicked() {
                    editor.draft_gain = 0.0;
                    editor.gain_dirty = true;
                }
            });
            ui.horizontal(|ui| {
                let correct = ui.button(tr("Correct Pitch to Key"));
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique("flex_pitch_test_correct"), correct.rect)
                });
                if correct.clicked() {
                    editor.draft = (nearest_in_key(note.pitch, crate::score::fifths(p.key))
                        - note.pitch)
                        .clamp(-24.0, 24.0);
                    editor.pitch_dirty = true;
                }
                let btn = ui.add_enabled(
                    !s.picker_busy
                        && !s.flex.marker_dragging
                        && !p.recording
                        && (editor.pitch_dirty || editor.gain_dirty),
                    egui::Button::new(tr("Apply")),
                );
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique("flex_pitch_test_apply"), btn.rect)
                });
                if btn.clicked() {
                    apply = Some((
                        editor.target.clone(),
                        note,
                        editor.pitch_dirty.then_some(editor.draft),
                        editor.gain_dirty.then_some(editor.draft_gain),
                    ));
                }
            });
        });
    if !open {
        s.flex.pitch_editor = None;
        return;
    }
    if let Some((target, note, shift, gain)) = apply {
        match apply_note_edit(p, &target, note, shift, gain) {
            Ok(_) => {
                if let Some(e) = &mut s.flex.pitch_editor {
                    e.last_seen = pitch_at(p, &target, note);
                    e.draft = e.last_seen;
                    e.last_gain = gain_at(p, &target, note);
                    e.draft_gain = e.last_gain;
                    e.pitch_dirty = false;
                    e.gain_dirty = false;
                }
            }
            Err(error) => s.status = Some(error.to_string()),
        }
    }
}

pub(crate) fn audio_of(p: &Project, t: usize, r: usize) -> Option<&AudioRegion> {
    p.tracks.get(t)?.regions.get(r)?.audio.as_ref()
}

/// The recording under region `r`: the original of its Flex edit, or its file.
fn recording_of(a: &AudioRegion) -> &AudioFile {
    a.flex.as_ref().map_or(&a.file, |f| &f.original)
}

/// The source path used to identify the recording across Flex renders.
pub(crate) fn recording_path(a: &AudioRegion) -> &std::path::Path {
    &recording_of(a).path
}

/// Turns Flex Pitch's formant keeping on or off for a region with a Flex edit.
pub fn toggle_keep_formants(p: &mut Project, t: usize, r: usize) {
    if let Some(f) = p
        .tracks
        .get_mut(t)
        .and_then(|t| t.regions.get_mut(r))
        .and_then(|r| r.audio.as_mut())
        .and_then(|a| a.flex.as_mut())
    {
        f.keep_formants = !f.keep_formants;
    }
}

/// The name of a Flex mode, translated.
pub fn mode_label(mode: FlexMode) -> &'static str {
    match mode {
        FlexMode::Slicing => tr("Slicing"),
        FlexMode::Rhythmic => tr("Rhythmic"),
        FlexMode::Monophonic => tr("Monophonic"),
        FlexMode::Polyphonic => tr("Polyphonic"),
        FlexMode::Speed => tr("Speed"),
        FlexMode::Tempophone => tr("Tempophone"),
    }
}

/// Sets the Flex mode of an audio region (turning Flex on for it).
pub fn set_mode(p: &mut Project, t: usize, r: usize, mode: FlexMode) {
    let Some(a) = p
        .tracks
        .get_mut(t)
        .and_then(|t| t.regions.get_mut(r))
        .and_then(|r| r.audio.as_mut())
    else {
        return;
    };
    // A piece of a split cannot take Flex: its edit would be made from the whole recording.
    if a.plays_part() {
        return;
    }
    match &mut a.flex {
        Some(f) => f.mode = mode,
        None => a.flex = Some(FlexEdit::new(a.file.clone(), mode)),
    }
}

/// Removes the Flex edits of a region: it plays its recording again.
pub fn remove(p: &mut Project, t: usize, r: usize, ctx: &egui::Context) {
    // When a time edit changed the region's duration, removing it restores the recording's
    // natural length on the current project's tempo map, not the old warped span.
    let unwarped_len = p
        .tracks
        .get(t)
        .and_then(|track| track.regions.get(r))
        .and_then(|region| {
            let flex = region.audio.as_ref()?.flex.as_ref()?;
            if flex.markers.is_empty() {
                return None;
            }
            let start = p.region_start_beats(region);
            let end = p.tempo_map().advance(start, flex.original.duration_secs());
            let len = (p.beats_to_bar(end) - (f64::from(region.start_bar) - 1.0)) as f32;
            (len.is_finite() && len > 0.0).then_some(len)
        });
    let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
        return;
    };
    let Some(a) = region.audio.as_mut() else {
        return;
    };
    if let Some(f) = a.flex.take() {
        *a = crate::import::audio_region(f.original, ctx);
        if let Some(len) = unwarped_len {
            region.len_bars = len;
        }
        p.song_rev += 1;
    }
}

/// Starts a command on region `r` of track `t`.
pub fn start(p: &Project, s: &mut UiState, t: usize, r: usize, command: Command) {
    let Some(a) = audio_of(p, t, r) else {
        s.status = Some(tr("Flex: this region has no recorded audio").into());
        return;
    };
    // Flex reads the whole recording, which a piece of a split does not play.
    if a.plays_part() {
        s.status = Some(tr("This region plays only part of its recording, which this command cannot handle yet").into());
        return;
    }
    let pitch_target = if command == Command::PitchEditor {
        let Some(target) = PitchTarget::of(p, t, r) else {
            return;
        };
        let original = recording_of(a);
        let rendered_len = a
            .flex
            .as_ref()
            .map_or(original.duration_secs(), FlexEdit::length);
        if original.duration_secs() > MAX_PITCH_EDITOR_SECONDS
            || rendered_len > MAX_PITCH_EDITOR_SECONDS
            || original.frames > MAX_PITCH_EDITOR_FRAMES
            || rendered_len * f64::from(original.sample_rate) > MAX_PITCH_EDITOR_FRAMES as f64
        {
            s.status = Some(tr("This recording is too long for the Flex Pitch editor").to_string());
            return;
        }
        // At most one pitch editor analysis is running, even if the previous window was closed.
        if let Some(task) = s
            .flex
            .tasks
            .iter()
            .find(|job| job.command == Command::PitchEditor)
        {
            if task.pitch_target.as_ref() == Some(&target) {
                s.flex.pitch_editor = Some(PitchEditor::new(target));
            } else {
                s.status = Some(tr("Flex: analysing…").into());
            }
            return;
        }
        Some(target)
    } else {
        None
    };
    if s.flex.tasks.iter().any(|j| {
        (j.track, j.region, j.command) == (t, r, command)
            && (command != Command::FindNotes || j.path == recording_path(a))
    }) {
        return;
    }
    let file = recording_of(a).clone();
    let edit = if command == Command::FindNotes {
        None
    } else {
        a.flex.clone()
    };
    let path = file.path.clone();
    let map = p.tempo_map();
    let origin = p.region_start_beats(&p.tracks[t].regions[r]);
    let fifths = crate::score::fifths(p.key);
    let (tx, result) = channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-flex".into())
        .spawn(move || {
            let _ = tx.send(work(&file, edit.as_ref(), &map, origin, fifths, command));
        });
    match spawned {
        Ok(_) => {
            s.flex.tasks.push(Task {
                track: t,
                region: r,
                path,
                command,
                result,
                pitch_target: pitch_target.clone(),
            });
            if let Some(target) = pitch_target {
                s.flex.pitch_editor = Some(PitchEditor::new(target));
            }
            if command != Command::FindNotes {
                s.status = Some(tr("Flex: analysing…").into());
            }
        }
        Err(e) => {
            let message = format!("cannot start the Flex analysis: {e}");
            if command == Command::FindNotes {
                s.crest.set_notes(t, r, path, Err(message));
            } else {
                s.status = Some(message);
            }
        }
    }
}

/// Flex markers that put the moments `src` of the recording at `dst`, kept in order (a
/// marker that would go back in time, or land on another, is left out).
pub fn markers_from(pairs: impl IntoIterator<Item = (f64, f64)>) -> Vec<WarpPoint> {
    let mut out: Vec<WarpPoint> = Vec::new();
    for (src, dst) in pairs {
        if !(src.is_finite() && dst.is_finite() && src > 0.0 && dst > 0.0) {
            continue;
        }
        if out
            .last()
            .is_some_and(|m| src <= m.src + 0.002 || dst <= m.dst + 0.002)
        {
            continue;
        }
        out.push(WarpPoint { src, dst });
    }
    out
}

/// The marker nearest `dst` (seconds of the result) within `tol` seconds, for a click at
/// `dst` (Logic: the Flex marker under the pointer).
pub fn marker_near(markers: &[WarpPoint], dst: f64, tol: f64) -> Option<usize> {
    if !(dst.is_finite() && tol.is_finite() && tol >= 0.0) {
        return None;
    }
    markers
        .iter()
        .enumerate()
        .map(|(i, m)| (i, (m.dst - dst).abs()))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Moves marker `i` to `dst` seconds of the result. It stays after the marker before it and
/// before the one after it, so the markers keep their order.
pub fn move_marker(markers: &mut [WarpPoint], i: usize, dst: f64) {
    /// The least distance between two markers, in seconds.
    const GAP: f64 = 0.002;
    if !dst.is_finite() || i >= markers.len() {
        return;
    }
    let low = match i.checked_sub(1).and_then(|k| markers.get(k)) {
        Some(m) => m.dst + GAP,
        None => 0.0,
    };
    let high = markers.get(i + 1).map_or(f64::INFINITY, |m| m.dst - GAP);
    if high > low {
        markers[i].dst = dst.clamp(low, high);
    }
}

/// Adds a marker: moment `src` of the recording plays at moment `dst` of the result. Returns
/// its index. Nothing is added for a value that is not finite, that lands on another marker,
/// or that would put the markers out of order.
pub fn add_marker(markers: &mut Vec<WarpPoint>, src: f64, dst: f64) -> Option<usize> {
    const GAP: f64 = 0.002;
    if !(src.is_finite() && dst.is_finite() && src > 0.0 && dst > 0.0) {
        return None;
    }
    let at = markers
        .iter()
        .position(|m| m.src > src)
        .unwrap_or(markers.len());
    if at > 0 {
        let before = &markers[at - 1];
        if src <= before.src + GAP || dst <= before.dst + GAP {
            return None;
        }
    }
    if let Some(after) = markers.get(at) {
        if src >= after.src - GAP || dst >= after.dst - GAP {
            return None;
        }
    }
    markers.insert(at, WarpPoint { src, dst });
    Some(at)
}

/// Removes marker `i`. False when there is no such marker.
pub fn remove_marker(markers: &mut Vec<WarpPoint>, i: usize) -> bool {
    if i < markers.len() {
        markers.remove(i);
        true
    } else {
        false
    }
}

/// Where moment `dst` of the result is in the recording: the inverse of
/// [`FlexEdit::place_of`].
pub fn source_at(markers: &[WarpPoint], dst: f64) -> f64 {
    let mut prev = WarpPoint { src: 0.0, dst: 0.0 };
    for m in markers {
        if dst < m.dst {
            let span = m.dst - prev.dst;
            return if span > 0.0 {
                prev.src + (dst - prev.dst) * (m.src - prev.src) / span
            } else {
                m.src
            };
        }
        prev = *m;
    }
    prev.src + (dst - prev.dst)
}

/// The markers that make the beats `beats` (seconds into the recording) land on the project's
/// beats, from the beat nearest the first one on. Also the result's length.
pub fn follow_tempo(
    beats: &[f64],
    duration: f64,
    map: &TempoMap,
    origin: f64,
) -> (Vec<WarpPoint>, f64) {
    let Some(first) = beats.first() else {
        return (Vec::new(), duration);
    };
    let s0 = map.seconds_at(origin);
    let k0 = (map.beat_at(s0 + first) - origin).round().max(0.0);
    let markers = markers_from(
        beats
            .iter()
            .enumerate()
            .map(|(k, b)| (*b, map.seconds_at(origin + k0 + k as f64) - s0)),
    );
    let length = match markers.last() {
        Some(m) => m.dst + (duration - m.src).max(0.0),
        None => duration,
    };
    (markers, length)
}

/// Flex markers that put `beats` (seconds into the recording, as the Smart Tempo Editor has
/// them) on the project's beats, set on region `r` of track `t` at once.
pub fn follow_beats(p: &mut Project, t: usize, r: usize, beats: &[f64]) {
    let Some(a) = audio_of(p, t, r) else { return };
    let duration = recording_of(a).duration_secs();
    let origin = p.region_start_beats(&p.tracks[t].regions[r]);
    let map = p.tempo_map();
    // The editor's beats are of the file the region plays; with an edit already there they are
    // taken back to the recording.
    let edit = a.flex.clone();
    let src: Vec<f64> = match &edit {
        Some(e) if !e.markers.is_empty() => {
            beats.iter().map(|b| source_at(&e.markers, *b)).collect()
        }
        _ => beats.to_vec(),
    };
    let (markers, length) = follow_tempo(&src, duration, &map, origin);
    let mode = flex_mode_of(p, t, r);
    set_mode(p, t, r, mode);
    let end = map.beat_at(map.seconds_at(origin) + length);
    let bar_end = p.beats_to_bar(end);
    let region = &mut p.tracks[t].regions[r];
    if let Some(f) = region.audio.as_mut().and_then(|a| a.flex.as_mut()) {
        f.markers = markers;
    }
    region.len_bars = (bar_end as f32 - (region.start_bar - 1.0)).max(1.0 / 64.0);
    p.song_rev += 1;
}

/// The nearest MIDI note to `pitch` that is in the key with `fifths` sharps or flats.
pub fn nearest_in_key(pitch: f32, fifths: i8) -> f32 {
    const NATURAL: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let alt = crate::score::alterations(fifths);
    let pcs: Vec<i32> = (0..7)
        .map(|l| (NATURAL[l] + i32::from(alt[l])).rem_euclid(12))
        .collect();
    let base = pitch.round() as i32;
    (-6..=6)
        .map(|d| base + d)
        .filter(|m| pcs.contains(&m.rem_euclid(12)))
        .min_by(|a, b| {
            (*a as f32 - pitch)
                .abs()
                .total_cmp(&(*b as f32 - pitch).abs())
        })
        .unwrap_or(base) as f32
}

fn work(
    file: &AudioFile,
    edit: Option<&FlexEdit>,
    map: &TempoMap,
    origin: f64,
    fifths: i8,
    command: Command,
) -> Result<Outcome, String> {
    let found = file.analyze().map_err(|e| e.to_string())?;
    let place = |src: f64| edit.map_or(src, |e| e.place_of(src));
    match command {
        Command::Quantize { grid } => {
            let grid = if grid.is_finite() && grid > 0.0 {
                grid
            } else {
                0.25
            };
            let s0 = map.seconds_at(origin);
            let markers = markers_from(found.onsets.iter().map(|t| {
                let beat = map.beat_at(s0 + t) - origin;
                let q = (beat / grid).round() * grid;
                (*t, map.seconds_at(origin + q.max(0.0)) - s0)
            }));
            let length = match markers.last() {
                Some(m) => m.dst + (file.duration_secs() - m.src).max(0.0),
                None => file.duration_secs(),
            };
            if markers.is_empty() {
                return Err(tr("no hits found to quantize").into());
            }
            Ok(Outcome::Markers { markers, length })
        }
        Command::FollowProjectTempo => {
            if found.beats.len() < 2 {
                return Err(tr("no steady beat found").into());
            }
            let (markers, length) = follow_tempo(&found.beats, file.duration_secs(), map, origin);
            Ok(Outcome::Markers { markers, length })
        }
        Command::CorrectPitch
        | Command::MidiFromPitch
        | Command::PitchEditor
        | Command::FindNotes => {
            let stereo = file.read_stereo().map_err(|e| e.to_string())?;
            let mono: Vec<f32> = stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
            let notes = prowave_engine::detect_notes(&mono, file.sample_rate, &found.onsets);
            if command == Command::FindNotes {
                return Ok(Outcome::Heard(notes));
            }
            if notes.is_empty() {
                return Err(tr("no notes with a clear pitch found").into());
            }
            // Into the time of the result (after any Flex Time markers).
            let notes: Vec<_> = notes
                .into_iter()
                .map(|n| prowave_engine::DetectedNote {
                    start: place(n.start),
                    end: place(n.end),
                    ..n
                })
                .collect();
            if command == Command::PitchEditor {
                if notes.len() > prowave_engine::MAX_FLEX_POINTS {
                    return Err(tr("Flex Pitch: too many edit ranges").into());
                }
                return Ok(Outcome::EditorNotes(notes));
            }
            if command == Command::MidiFromPitch {
                return Ok(Outcome::Notes(notes));
            }
            Ok(Outcome::Pitch(
                notes
                    .iter()
                    .filter_map(|n| {
                        let semitones = nearest_in_key(n.pitch, fifths) - n.pitch;
                        (semitones.abs() > 0.05).then_some(PitchShift {
                            start: n.start,
                            end: n.end,
                            semitones,
                        })
                    })
                    .collect(),
            ))
        }
    }
}

/// Applies the commands that finished and the sounds that are ready, and starts making the
/// sound of edits that changed. Call once per frame.
pub fn poll(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    // A drag that ended without the marker seeing its release (the region was deleted under
    // the pointer, say) must not keep the sound from being made.
    if s.flex.marker_dragging && !ctx.input(|i| i.pointer.any_down()) {
        s.flex.marker_dragging = false;
    }
    for (t, r) in std::mem::take(&mut s.flex.removals) {
        remove(p, t, r, ctx);
    }
    poll_tasks(p, s);
    if let Some(editor) = &mut s.flex.pitch_editor {
        if editor.waiting
            && !s
                .flex
                .tasks
                .iter()
                .any(|t| t.command == Command::PitchEditor)
        {
            editor.waiting = false;
            editor.error = Some(tr("Could not be read").into());
        }
    }
    start_renders(ctx, p, s);
    poll_renders(ctx, p, s);
    if s.flex.busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

fn poll_tasks(p: &mut Project, s: &mut UiState) {
    if s.flex.tasks.is_empty() {
        return;
    }
    let mut finished = Vec::new();
    s.flex.tasks.retain(|job| {
        let result = match job.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Err(e @ TryRecvError::Disconnected) if job.command == Command::FindNotes => {
                Err(e.to_string())
            }
            Err(TryRecvError::Disconnected) => return false,
            Ok(result) => result,
        };
        finished.push((
            job.track,
            job.region,
            job.path.clone(),
            job.command,
            job.pitch_target.clone(),
            result,
        ));
        false
    });
    for (t, r, path, command, target, result) in finished {
        if command == Command::PitchEditor {
            if let Some(editor) = s
                .flex
                .pitch_editor
                .as_mut()
                .filter(|e| Some(&e.target) == target.as_ref())
            {
                editor.waiting = false;
                if !editor.target.still_there(p) {
                    editor.error = Some(tr("The region changed. Reopen Flex Pitch.").into());
                } else {
                    match result {
                        Ok(Outcome::EditorNotes(notes)) => {
                            editor.notes = notes;
                            if let Some(&note) = editor.notes.first() {
                                editor.draft = pitch_at(p, &editor.target, note);
                                editor.last_seen = editor.draft;
                                editor.draft_gain = gain_at(p, &editor.target, note);
                                editor.last_gain = editor.draft_gain;
                            }
                        }
                        Err(e) => editor.error = Some(e),
                        _ => {}
                    }
                }
                s.status = None;
            }
            continue;
        }
        let same = audio_of(p, t, r).is_some_and(|a| {
            recording_path(a) == path && (command != Command::FindNotes || !a.plays_part())
        });
        if !same {
            continue;
        }
        if command == Command::FindNotes {
            if s.tracks.selected == Some((t, r)) {
                match result {
                    Ok(Outcome::Heard(notes)) => s.crest.set_notes(t, r, path, Ok(notes)),
                    Err(e) => s.crest.set_notes(t, r, path, Err(e)),
                    _ => {}
                }
            }
            continue;
        }
        let outcome = match result {
            Ok(o) => o,
            Err(e) => {
                s.status = Some(trf("Flex: {}", &[&e]));
                continue;
            }
        };
        s.status = None;
        match outcome {
            Outcome::Markers { markers, length } => {
                let mode = flex_mode_of(p, t, r);
                set_mode(p, t, r, mode);
                let origin = p.region_start_beats(&p.tracks[t].regions[r]);
                let map = p.tempo_map();
                let end = map.beat_at(map.seconds_at(origin) + length);
                let bar_end = p.beats_to_bar(end);
                let region = &mut p.tracks[t].regions[r];
                if let Some(f) = region.audio.as_mut().and_then(|a| a.flex.as_mut()) {
                    f.markers = markers;
                }
                // The region covers the whole result.
                region.len_bars = (bar_end as f32 - (region.start_bar - 1.0)).max(1.0 / 64.0);
                s.status = Some(tr("Flex: markers set").into());
            }
            Outcome::Pitch(shifts) => {
                let mode = flex_mode_of(p, t, r);
                set_mode(p, t, r, mode);
                let n = shifts.len();
                if let Some(f) = p.tracks[t].regions[r]
                    .audio
                    .as_mut()
                    .and_then(|a| a.flex.as_mut())
                {
                    f.pitch = shifts;
                }
                s.status = Some(trf("Flex Pitch: {} notes corrected", &[&n]));
            }
            Outcome::EditorNotes(_) => continue,
            Outcome::Notes(notes) => {
                let made = midi_track_from(p, t, r, &notes);
                s.status = Some(trf("Flex Pitch: {} notes on a new track", &[&made]));
            }
            Outcome::Heard(_) => continue,
        }
        p.song_rev += 1;
    }
}

/// The region's Flex mode, or the one that suits its track (Monophonic for most recordings).
fn flex_mode_of(p: &Project, t: usize, r: usize) -> FlexMode {
    audio_of(p, t, r)
        .and_then(|a| a.flex.as_ref())
        .map_or(FlexMode::Monophonic, |f| f.mode)
}

/// Adds a software instrument track under track `t` with a region at the place of region `r`
/// holding `notes`. Returns how many notes it has.
fn midi_track_from(
    p: &mut Project,
    t: usize,
    r: usize,
    notes: &[prowave_engine::DetectedNote],
) -> usize {
    let src = &p.tracks[t].regions[r];
    let origin = p.region_start_beats(src);
    let map = p.tempo_map();
    let s0 = map.seconds_at(origin);
    let beats = |sec: f64| (map.beat_at(s0 + sec) - origin) as f32;
    let midi: Vec<Note> = notes
        .iter()
        .map(|n| {
            let start = beats(n.start).max(0.0);
            Note {
                start,
                len: (beats(n.end) - start).max(1.0 / 32.0),
                pitch: n.pitch.round().clamp(0.0, 127.0) as u8,
                vel: (40.0 + 87.0 * n.level.clamp(0.0, 1.0)).round() as u8,
            }
        })
        .collect();
    let region = Region {
        name: format!("{} (Flex Pitch)", src.name),
        start_bar: src.start_bar,
        len_bars: src.len_bars,
        notes: midi,
        controls: Vec::new(),
        folder: None,
        audio: None,
        params: crate::model::RegionParams::default(),
        generated: None,
        aria: None,
    };
    let mut track = Track::new(
        format!("{} (Flex Pitch)", p.tracks[t].name),
        TrackKind::Instrument,
    );
    let made = region.notes.len();
    track.regions.push(region);
    p.tracks.insert(t + 1, track);
    made
}

/// The folder the sounds of Flex edits are written to: the user's own config folder (a shared
/// temporary folder could be prepared by another user), the temporary one only when there is
/// none.
fn cache_dir() -> PathBuf {
    crate::recent_files::config_dir()
        .map(|d| d.join("flex-cache"))
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("prowave-flex-{}", std::process::id()))
        })
}

/// How long a made sound is kept after it was last made, in days.
const CACHE_DAYS: u64 = 14;
/// Renders running at once: each reads a whole recording.
const MAX_RENDERS: usize = 4;

/// Removes sounds nobody asked for in a while (once per run), so the folder does not grow
/// without end.
pub(crate) fn clean_cache(dir: &std::path::Path, days: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let limit = std::time::Duration::from_secs(days * 86_400);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > limit);
        let ours = e
            .path()
            .extension()
            .is_some_and(|x| x == "wav" || x == "part");
        if old && ours {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn start_renders(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    // Wait for marker or note edits to settle before rendering the sound.
    if s.flex.marker_dragging || s.crest.dragging() {
        return;
    }
    static CLEANED: std::sync::Once = std::sync::Once::new();
    for track in &mut p.tracks {
        for region in &mut track.regions {
            let Some(a) = region.audio.as_mut() else {
                continue;
            };
            let Some(f) = a.flex.as_mut() else { continue };
            let fp = f.fingerprint();
            if f.rendered == fp || s.flex.renders.iter().any(|r| r.fingerprint == fp) {
                continue;
            }
            if f.is_neutral() {
                // Nothing moved: the recording itself plays. Restore its original waveform
                // overview as well, not the peaks cached for the previous rendered edit.
                f.rendered = fp;
                if a.file.path != f.original.path {
                    let original = f.original.clone();
                    let edit = a.flex.take();
                    *a = crate::import::audio_region(original, ctx);
                    a.flex = edit;
                    p.song_rev += 1;
                }
                continue;
            }
            if s.flex.renders.len() >= MAX_RENDERS {
                // The rest wait their turn (this runs every frame).
                return;
            }
            CLEANED.call_once(|| clean_cache(&cache_dir(), CACHE_DAYS));
            let edit = f.clone();
            let (tx, result) = channel();
            let spawned = std::thread::Builder::new()
                .name("prowave-flex-render".into())
                .spawn(move || {
                    let _ = tx.send(render(&edit, fp));
                });
            if spawned.is_ok() {
                s.flex.renders.push(Render {
                    fingerprint: fp,
                    result,
                });
            }
        }
    }
}

/// Apply note gain once after time/pitch processing, stereo-linked, with a five-millisecond
/// fade wholly inside each edited range to avoid clicks. Source times are mapped through the
/// current Flex Time markers. Sorted, non-overlapping ranges make work bounded by sound length.
fn render_note_gain(stereo: &mut [f32], rate: u32, edit: &FlexEdit) {
    let frames = stereo.len() / 2;
    let sr = f64::from(rate.max(1));
    let mut last_end = 0;
    let fade = (0.005 * sr).round().max(1.0) as usize;
    for g in clean_gain_ranges(edit.gain.iter().copied()) {
        let a = ((edit.place_of(g.start).max(0.0) * sr).round() as usize)
            .min(frames)
            .max(last_end);
        let b = ((edit.place_of(g.end).max(0.0) * sr).round() as usize).min(frames);
        if b <= a {
            continue;
        }
        last_end = b;
        let gain = 10.0f32.powf(g.db / 20.0);
        let fade = fade.min((b - a) / 2).max(1) as f32;
        for (i, pair) in stereo[a * 2..b * 2]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .enumerate()
        {
            let w = (i.min(b - a - 1 - i) as f32 / fade).min(1.0);
            let amp = 1.0 + (gain - 1.0) * w;
            pair[0] *= amp;
            pair[1] *= amp;
        }
    }
}

/// Makes the sound of an edit (or finds it already made).
fn render(edit: &FlexEdit, fingerprint: u64) -> Result<AudioFile, String> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{fingerprint:016x}.wav"));
    if let Ok(f) = AudioFile::open(&path) {
        return Ok(f);
    }
    let sr = edit.original.sample_rate;
    let input = edit.original.read_stereo().map_err(|e| e.to_string())?;
    let timed = if edit.markers.is_empty() {
        input
    } else {
        prowave_engine::warp(&input, sr, &edit.markers, edit.mode)
    };
    let mut pitched = if edit.pitch.is_empty() {
        timed
    } else {
        // Pitch moves keep the time; every mode moves pitch with Tideway.
        prowave_engine::shift_pitch_keeping(&timed, sr, &edit.pitch, edit.keep_formants)
    };
    render_note_gain(&mut pitched, sr, edit);
    prowave_engine::write_wav(&path, &pitched, sr).map_err(|e| e.to_string())?;
    AudioFile::open(&path).map_err(|e| e.to_string())
}

fn poll_renders(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let mut done = Vec::new();
    s.flex.renders.retain(|job| match job.result.try_recv() {
        Err(TryRecvError::Empty) => true,
        Err(TryRecvError::Disconnected) => false,
        Ok(result) => {
            done.push((job.fingerprint, result));
            false
        }
    });
    for (fp, result) in done {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                s.status = Some(trf("Flex: cannot make the sound: {}", &[&e]));
                continue;
            }
        };
        for track in &mut p.tracks {
            for region in &mut track.regions {
                let Some(a) = region.audio.as_mut() else {
                    continue;
                };
                // Only the region whose edit was rendered takes the sound; an edit changed since
                // then stays as it is (taking it first would drop its pitch and markers).
                if !a.flex.as_ref().is_some_and(|f| f.fingerprint() == fp) {
                    continue;
                }
                let Some(mut f) = a.flex.take() else {
                    continue;
                };
                f.rendered = fp;
                *a = crate::import::audio_region(file.clone(), ctx);
                a.flex = Some(f);
                p.song_rev += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stereo 16-bit WAV with a click at each of `times` (seconds).
    pub(crate) fn write_clicks(path: &std::path::Path, times: &[f64], seconds: f64) {
        const RATE: u32 = 44_100;
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut v = vec![0i16; frames];
        for t in times {
            let a = (t * f64::from(RATE)) as usize;
            for k in 0..300 {
                if a + k < frames {
                    v[a + k] = if k % 2 == 0 { 20_000 } else { -20_000 };
                }
            }
        }
        let data_len = (frames * 4) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&RATE.to_le_bytes());
        b.extend_from_slice(&(RATE * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in v {
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    /// A stereo 16-bit WAV of sine notes: (start, end, MIDI pitch).
    pub(crate) fn write_notes(path: &std::path::Path, notes: &[(f64, f64, f32)], seconds: f64) {
        const RATE: u32 = 44_100;
        let frames = (seconds * f64::from(RATE)) as usize;
        let mut v = vec![0i16; frames];
        for (a, b, m) in notes {
            let hz = 440.0 * 2f64.powf((f64::from(*m) - 69.0) / 12.0);
            let (from, to) = (
                (a * f64::from(RATE)) as usize,
                ((b * f64::from(RATE)) as usize).min(frames),
            );
            for (i, s) in v.iter_mut().enumerate().take(to).skip(from) {
                let t = i as f64 / f64::from(RATE);
                *s = ((std::f64::consts::TAU * hz * t).sin() * 12_000.0) as i16;
            }
        }
        let data_len = (frames * 4) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&RATE.to_le_bytes());
        b.extend_from_slice(&(RATE * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in v {
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn project_with(path: &std::path::Path) -> (Project, usize) {
        let mut p = Project::empty();
        p.tempo = 120.0;
        crate::import::import_audio(&mut p, path, &egui::Context::default()).unwrap();
        // The region at bar 1, so seconds and beats are easy: half a second a beat.
        let t = p.tracks.len() - 1;
        p.tracks[t].regions[0].start_bar = 1.0;
        (p, t)
    }

    /// Polls until nothing is running.
    fn settle(p: &mut Project, s: &mut UiState) {
        let ctx = egui::Context::default();
        let began = std::time::Instant::now();
        loop {
            poll(&ctx, p, s);
            if !s.flex.busy() {
                break;
            }
            assert!(began.elapsed().as_secs() < 60, "Flex never finished");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn gain_render_follows_warp_and_fades_only_inside_the_selected_span() {
        let file = AudioFile {
            path: "test.wav".into(),
            sample_rate: 1000,
            frames: 500,
            channels: 2,
        };
        let mut edit = FlexEdit::new(file, FlexMode::Monophonic);
        edit.markers = vec![
            WarpPoint { src: 0.1, dst: 0.2 },
            WarpPoint { src: 0.2, dst: 0.4 },
        ];
        let old_fp = edit.fingerprint();
        edit.gain = vec![GainShift {
            start: 0.1,
            end: 0.2,
            db: -6.0,
        }];
        assert_ne!(edit.fingerprint(), old_fp);
        let mut stereo: Vec<f32> = (0..700).flat_map(|_| [1.0, -0.5]).collect();
        render_note_gain(&mut stereo, 1000, &edit);
        let gain = 10.0f32.powf(-6.0 / 20.0);
        for (frame, pair) in stereo.as_chunks::<2>().0.iter().enumerate() {
            let expected = if (200..400).contains(&frame) {
                1.0 + (gain - 1.0) * ((frame - 200).min(399 - frame) as f32 / 5.0).min(1.0)
            } else {
                1.0
            };
            assert!((pair[0] - expected).abs() < 1e-6, "frame {frame}");
            assert!((pair[1] + expected * 0.5).abs() < 1e-6, "frame {frame}");
        }
        // Changing Flex Time afterwards retargets the gain without touching its source range.
        edit.markers = vec![
            WarpPoint { src: 0.1, dst: 0.3 },
            WarpPoint { src: 0.2, dst: 0.5 },
        ];
        let mut stereo = vec![1.0; 1400];
        render_note_gain(&mut stereo, 1000, &edit);
        assert_eq!(stereo[250 * 2], 1.0);
        assert!((stereo[400 * 2] - gain).abs() < 1e-6);
        assert_eq!(edit.gain[0].start, 0.1);
    }

    #[test]
    fn gain_span_replacement_preserves_unedited_audio_and_limits() {
        let old = [GainShift {
            start: 0.0,
            end: 2.0,
            db: 3.0,
        }];
        let next = replace_gain_span(&old, 0.5, 1.5, -12.0).unwrap();
        assert_eq!(
            next,
            vec![
                GainShift {
                    start: 0.0,
                    end: 0.5,
                    db: 3.0
                },
                GainShift {
                    start: 0.5,
                    end: 1.5,
                    db: -12.0
                },
                GainShift {
                    start: 1.5,
                    end: 2.0,
                    db: 3.0
                }
            ]
        );
        assert_eq!(
            replace_gain_span(&next, 0.5, 1.5, 0.0).unwrap(),
            vec![next[0], next[2]]
        );
        assert!(replace_gain_span(&old, 0.0, 1.0, f32::NAN).is_none());
        assert!(replace_gain_span(&old, 0.0, 1.0, 99.0).is_none());
        let many = vec![old[0]; prowave_engine::MAX_FLEX_POINTS];
        assert!(replace_gain_span(&many, 0.5, 1.5, 1.0).is_none());
    }

    #[test]
    fn actual_pitch_editor_note_gain_changes_rendered_level_preserves_pitch_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("vocal-gain.wav");
        write_notes(&wav, &[(0.0, 0.8, 64.0), (1.0, 1.8, 62.0)], 2.0);
        let original = std::fs::read(&wav).unwrap();
        let (mut p, t) = project_with(&wav);
        let mut s = UiState::new();
        // Previous non-uniform pitch adjustment on only a part of the selected first note.
        let partial_pitch = PitchShift {
            start: 0.20,
            end: 0.50,
            semitones: 0.20,
        };
        set_mode(&mut p, t, 0, FlexMode::Monophonic);
        p.tracks[t].regions[0]
            .audio
            .as_mut()
            .unwrap()
            .flex
            .as_mut()
            .unwrap()
            .pitch = vec![partial_pitch];
        settle(&mut p, &mut s);
        let old_sound = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .read_stereo()
            .unwrap();
        let mut history = crate::undo::History::new(&p);
        let rev = p.song_rev;
        start(&p, &mut s, t, 0, Command::PitchEditor);
        settle(&mut p, &mut s);
        let mut h = crate::ui_test::Harness::new(900.0, 650.0);
        h.settle(|ui| show_pitch_editor(ui.ctx(), &mut p, &mut s));
        assert_eq!(s.flex.pitch_editor.as_ref().unwrap().notes.len(), 2);
        let gain_rect = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("flex_pitch_test_gain")))
            .unwrap();
        let point = gain_rect.center();
        h.drag(
            &[
                point,
                point - egui::vec2(30.0, 0.0),
                point - egui::vec2(60.0, 0.0),
            ],
            egui::PointerButton::Primary,
            |ui| show_pitch_editor(ui.ctx(), &mut p, &mut s),
        );
        let e = s.flex.pitch_editor.as_ref().unwrap();
        assert!(
            e.draft_gain < -1.0 && e.gain_dirty && !e.pitch_dirty,
            "draft {}",
            e.draft_gain
        );
        let db = e.draft_gain;
        assert_eq!(p.song_rev, rev);
        let apply = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("flex_pitch_test_apply")))
            .unwrap();
        h.click(apply.center(), |ui| {
            show_pitch_editor(ui.ctx(), &mut p, &mut s)
        });
        assert_eq!(p.song_rev, rev + 1);
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = a.flex.as_ref().unwrap();
        assert_eq!(f.pitch, vec![partial_pitch]);
        assert_eq!(f.gain.len(), 1);
        assert_eq!(f.gain[0].db, db);
        let after_sound = a.file.read_stereo().unwrap();
        let rms = |samples: &[f32], start: f64, end: f64| {
            let start = (start * 44_100.0) as usize * 2;
            let end = (end * 44_100.0) as usize * 2;
            (samples[start..end].iter().map(|x| x * x).sum::<f32>() / (end - start) as f32).sqrt()
        };
        let ratio = rms(&after_sound, 0.30, 0.40) / rms(&old_sound, 0.30, 0.40);
        assert!(
            (ratio - 10.0f32.powf(db / 20.0)).abs() < 0.01,
            "ratio {ratio} for {db} dB"
        );
        assert_eq!(
            &after_sound[44_100 * 2..],
            &old_sound[44_100 * 2..],
            "the other note is unchanged"
        );
        assert_eq!(after_sound.len(), old_sound.len());
        assert_eq!(std::fs::read(&wav).unwrap(), original);
        let edits = f.gain.clone();
        let path = crate::project_io::save_project(&p, &dir.path().join("gain.prowave")).unwrap();
        let (mut reopened, warnings) =
            crate::project_io::open_project(&path, &egui::Context::default()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        settle(&mut reopened, &mut UiState::new());
        let a = reopened.tracks[t].regions[0].audio.as_ref().unwrap();
        assert_eq!(a.flex.as_ref().unwrap().gain, edits);
        assert_eq!(a.file.read_stereo().unwrap(), after_sound);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert!(p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap()
            .gain
            .is_empty());
        assert!(history.redo(&mut p));
        assert_eq!(
            p.tracks[t].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap()
                .gain,
            edits
        );
        // Removing the gain only preserves the existing pitch data and returns the pre-gain sound.
        let target = PitchTarget::of(&p, t, 0).unwrap();
        let note = s.flex.pitch_editor.as_ref().unwrap().notes[0];
        assert!(apply_note_edit(&mut p, &target, note, None, Some(0.0)).unwrap());
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        assert_eq!(a.flex.as_ref().unwrap().pitch, vec![partial_pitch]);
        assert_eq!(a.file.read_stereo().unwrap(), old_sound);
    }

    #[test]
    fn pitch_span_replacement_preserves_outside_ranges_and_rejects_overflow() {
        let old = [
            PitchShift {
                start: 0.1,
                end: 3.0,
                semitones: 2.0,
            },
            PitchShift {
                start: 4.0,
                end: 5.0,
                semitones: -1.0,
            },
        ];
        let replaced = replace_pitch_span(&old, 1.0, 2.0, -0.5).unwrap();
        assert_eq!(
            replaced,
            vec![
                PitchShift {
                    start: 0.1,
                    end: 1.0,
                    semitones: 2.0
                },
                PitchShift {
                    start: 2.0,
                    end: 3.0,
                    semitones: 2.0
                },
                old[1],
                PitchShift {
                    start: 1.0,
                    end: 2.0,
                    semitones: -0.5
                }
            ]
        );
        assert_eq!(
            replace_pitch_span(&replaced, 1.0, 2.0, 0.0).unwrap(),
            replaced[..3]
        );
        let many = vec![old[0]; prowave_engine::MAX_FLEX_POINTS];
        assert!(replace_pitch_span(&many, 1.0, 2.0, 1.0).is_none());
        assert!(replace_pitch_span(&old, f64::NAN, 1.0, 1.0).is_none());
    }

    #[test]
    fn actual_pitch_editor_applies_one_note_renders_and_roundtrips_with_undo() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("vocal-edit.wav");
        write_notes(&wav, &[(0.0, 0.8, 64.3), (1.0, 1.8, 61.0)], 2.0);
        let original_bytes = std::fs::read(&wav).unwrap();
        let (mut p, t) = project_with(&wav);
        p.key = "Cmaj";
        let mut s = UiState::new();
        set_mode(&mut p, t, 0, FlexMode::Monophonic);
        let old = PitchShift {
            start: 1.0,
            end: 1.8,
            semitones: 2.0,
        };
        let f = p.tracks[t].regions[0]
            .audio
            .as_mut()
            .unwrap()
            .flex
            .as_mut()
            .unwrap();
        f.pitch = vec![old];
        let markers = vec![WarpPoint { src: 1.0, dst: 1.0 }];
        f.markers = markers.clone();
        settle(&mut p, &mut s);
        let mut history = crate::undo::History::new(&p);
        let rev = p.song_rev;
        start(&p, &mut s, t, 0, Command::PitchEditor);
        settle(&mut p, &mut s);
        assert_eq!(p.song_rev, rev, "detection is not an edit");
        let e = s.flex.pitch_editor.as_ref().unwrap();
        assert!(e.error.is_none(), "{:?}", e.error);
        assert_eq!(e.notes.len(), 2);
        assert!((e.notes[0].pitch - 64.3).abs() < 0.1);
        let mut h = crate::ui_test::Harness::new(900.0, 650.0);
        h.settle(|ui| show_pitch_editor(ui.ctx(), &mut p, &mut s));
        let correct = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("flex_pitch_test_correct")))
            .unwrap();
        h.click(correct.center(), |ui| {
            show_pitch_editor(ui.ctx(), &mut p, &mut s)
        });
        assert!((s.flex.pitch_editor.as_ref().unwrap().draft + 0.3).abs() < 0.1);
        assert_eq!(p.song_rev, rev, "draft does not change the project");
        let apply = h
            .ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("flex_pitch_test_apply")))
            .unwrap();
        h.click(apply.center(), |ui| {
            show_pitch_editor(ui.ctx(), &mut p, &mut s)
        });
        assert_eq!(p.song_rev, rev + 1);
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = a.flex.as_ref().unwrap();
        assert_eq!(f.markers, markers);
        assert_eq!(f.pitch.len(), 2);
        assert_eq!(f.pitch[0], old);
        assert!((f.pitch[1].semitones + 0.3).abs() < 0.1);
        assert_eq!(a.file.frames, f.original.frames);
        let edited = f.pitch.clone();
        let stereo = a.file.read_stereo().unwrap();
        let mono: Vec<f32> = stereo
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0] + c[1]) * 0.5)
            .collect();
        let notes = prowave_engine::detect_notes(&mono, a.file.sample_rate, &[1.0]);
        assert!((notes[0].pitch - 64.0).abs() < 0.2, "{notes:?}");
        assert!((notes[1].pitch - 63.0).abs() < 0.2, "{notes:?}");
        assert_eq!(std::fs::read(&wav).unwrap(), original_bytes);
        let path = crate::project_io::save_project(&p, &dir.path().join("pitch.prowave")).unwrap();
        let (mut reopened, warnings) =
            crate::project_io::open_project(&path, &egui::Context::default()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut restored_ui = UiState::new();
        settle(&mut reopened, &mut restored_ui);
        let a = reopened.tracks[t].regions[0].audio.as_ref().unwrap();
        assert_eq!(a.flex.as_ref().unwrap().pitch, edited);
        assert_eq!(a.flex.as_ref().unwrap().markers, markers);
        assert!(history.record(&p));
        assert!(history.undo(&mut p));
        assert_eq!(
            p.tracks[t].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap()
                .pitch,
            vec![old]
        );
        assert!(history.redo(&mut p));
        assert_eq!(
            p.tracks[t].regions[0]
                .audio
                .as_ref()
                .unwrap()
                .flex
                .as_ref()
                .unwrap()
                .pitch,
            edited
        );
    }

    #[test]
    fn pitch_editor_refuses_stale_time_mapping_or_partial_source() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("stale.wav");
        write_notes(&wav, &[(0.0, 0.8, 60.0)], 1.0);
        let (mut p, t) = project_with(&wav);
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::PitchEditor);
        settle(&mut p, &mut s);
        let e = s.flex.pitch_editor.as_ref().unwrap();
        let note = e.notes[0];
        let target = e.target.clone();
        p.tracks[t].regions[0].start_bar = 2.0;
        assert!(apply_note_edit(&mut p, &target, note, Some(1.0), None).is_err());
        assert!(p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .is_none());
        p.tracks[t].regions[0].audio.as_mut().unwrap().start_frame = 10;
        assert!(PitchTarget::of(&p, t, 0).is_none());
    }

    #[test]
    fn old_sounds_are_cleaned_and_other_files_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "b.wav.part", "notes.txt"] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        clean_cache(dir.path(), 14);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3, "all new");
        // With a limit of zero days everything of ours is old.
        std::thread::sleep(std::time::Duration::from_millis(20));
        clean_cache(dir.path(), 0);
        let left: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["notes.txt"]);
        assert!(clean_cache_missing());
    }

    fn clean_cache_missing() -> bool {
        clean_cache(std::path::Path::new("/no/such/folder"), 1);
        true
    }

    #[test]
    fn a_replaced_recording_is_another_sound() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("r.wav");
        write_clicks(&wav, &[0.5], 2.0);
        let a = FlexEdit::new(AudioFile::open(&wav).unwrap(), FlexMode::Rhythmic);
        write_clicks(&wav, &[0.5], 3.0);
        let b = FlexEdit::new(AudioFile::open(&wav).unwrap(), FlexMode::Rhythmic);
        assert_ne!(a.fingerprint(), b.fingerprint());
    }

    #[test]
    fn markers_stay_in_order() {
        let m = markers_from([
            (1.0, 1.0),
            (0.5, 2.0),
            (2.0, 0.5),
            (3.0, 3.0),
            (f64::NAN, 4.0),
        ]);
        assert_eq!(
            m.iter().map(|m| (m.src, m.dst)).collect::<Vec<_>>(),
            [(1.0, 1.0), (3.0, 3.0)]
        );
        let edit = FlexEdit {
            markers: m,
            ..FlexEdit::new(
                AudioFile {
                    path: "x.wav".into(),
                    sample_rate: 44_100,
                    frames: 1,
                    channels: 2,
                },
                FlexMode::Rhythmic,
            )
        };
        assert_eq!(edit.place_of(0.5), 0.5);
        assert_eq!(edit.place_of(2.0), 2.0);
        assert_eq!(edit.place_of(4.0), 4.0);
        let mut other = edit.clone();
        other.mode = FlexMode::Slicing;
        assert_ne!(edit.fingerprint(), other.fingerprint());
    }

    #[test]
    fn flex_markers_are_found_dragged_added_and_removed() {
        let mut m = markers_from([(1.0, 1.0), (2.0, 2.0)]);
        // A press takes the marker nearest the pointer, within the tolerance.
        assert_eq!(marker_near(&m, 1.04, 0.05), Some(0));
        assert_eq!(marker_near(&m, 2.0, 0.05), Some(1));
        assert_eq!(marker_near(&m, 1.5, 0.05), None);

        // A dragged marker keeps its neighbours' order, and its moment in the recording.
        move_marker(&mut m, 0, 5.0);
        assert!(
            (m[0].dst - 1.998).abs() < 1e-9,
            "stopped before the next one"
        );
        assert_eq!(m[0].src, 1.0);
        move_marker(&mut m, 0, -1.0);
        assert_eq!(m[0].dst, 0.0, "not before the start");
        move_marker(&mut m, 1, f64::NAN);
        assert!((m[1].dst - 2.0).abs() < 1e-9, "a bad value changes nothing");

        // A marker added between two keeps the order; one on top of another is refused.
        let at = add_marker(&mut m, 1.5, 1.5).expect("between the two");
        assert_eq!(at, 1);
        assert!(add_marker(&mut m, 1.5, 1.5).is_none());
        assert!(add_marker(&mut m, f64::NAN, 1.0).is_none());
        assert!(remove_marker(&mut m, at));
        assert_eq!(m.len(), 2);
        assert!(!remove_marker(&mut m, 9));

        // source_at is place_of backwards.
        let edit = FlexEdit {
            markers: markers_from([(1.0, 0.5), (2.0, 2.5)]),
            ..FlexEdit::new(
                AudioFile {
                    path: "x.wav".into(),
                    sample_rate: 44_100,
                    frames: 1,
                    channels: 2,
                },
                FlexMode::Rhythmic,
            )
        };
        for src in [0.25, 0.9, 1.0, 1.4, 2.0, 3.0] {
            let dst = edit.place_of(src);
            assert!(
                (source_at(&edit.markers, dst) - src).abs() < 1e-9,
                "src {src} at {dst}"
            );
        }
    }

    #[test]
    fn the_result_is_as_long_as_the_markers_say() {
        let file = AudioFile {
            path: "x.wav".into(),
            sample_rate: 44_100,
            frames: 88_200,
            channels: 2,
        };
        let mut edit = FlexEdit::new(file, FlexMode::Rhythmic);
        assert_eq!(edit.length(), 2.0, "no markers: the recording's length");
        edit.markers = markers_from([(0.5, 1.0), (1.5, 3.0)]);
        // The last marker plays at 3.0 s; the half second of recording after it follows.
        assert!((edit.length() - 3.5).abs() < 1e-9, "{}", edit.length());
    }

    #[test]
    fn completed_render_cannot_discard_other_pending_flex_edits() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("two-loops.wav");
        write_clicks(&wav, &[0.5], 1.0);
        let (mut p, t) = project_with(&wav);
        let mut second = p.tracks[t].regions[0].clone();
        second.start_bar += 1.0;
        p.tracks[t].regions.push(second);
        set_mode(&mut p, t, 0, FlexMode::Polyphonic);
        set_mode(&mut p, t, 1, FlexMode::Rhythmic);
        let file = p.tracks[t].regions[0].audio.as_ref().unwrap().file.clone();
        let first = p.tracks[t].regions[0]
            .audio
            .as_mut()
            .unwrap()
            .flex
            .as_mut()
            .unwrap();
        first.markers.push(WarpPoint { src: 0.5, dst: 0.6 });
        let fp = first.fingerprint();
        let second = p.tracks[t].regions[1]
            .audio
            .as_mut()
            .unwrap()
            .flex
            .as_mut()
            .unwrap();
        second.markers.push(WarpPoint { src: 0.5, dst: 0.4 });
        let second_fp = second.fingerprint();
        let mut s = UiState::new();
        let (tx, result) = channel();
        tx.send(Ok(file)).unwrap();
        s.flex.renders.push(Render {
            fingerprint: fp,
            result,
        });
        poll_renders(&egui::Context::default(), &mut p, &mut s);
        let first = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        let second = p.tracks[t].regions[1]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .as_ref()
            .unwrap();
        assert_eq!(first.rendered, fp);
        assert_eq!(second.fingerprint(), second_fp);
        assert_eq!(second.rendered, 0);
    }

    #[test]
    fn the_key_decides_where_a_note_goes() {
        assert_eq!(nearest_in_key(60.3, 0), 60.0);
        assert_eq!(nearest_in_key(61.2, 0), 62.0, "C# is not in C major");
        assert_eq!(nearest_in_key(66.0, 1), 66.0, "F# is in G major");
        assert_eq!(nearest_in_key(65.8, 1), 66.0);
        assert_eq!(nearest_in_key(70.0, -1), 70.0, "Bb is in F major");
    }

    #[test]
    fn quantize_moves_the_hits_to_the_grid_and_the_region_plays_the_result() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("drums.wav");
        // At 120 BPM the beats are half a second apart: two hits are late, one early.
        write_clicks(&wav, &[0.5, 1.04, 1.47, 2.0, 2.53], 3.5);
        let (mut p, t) = project_with(&wav);
        let original = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .file
            .path
            .clone();
        let mut s = UiState::new();
        set_mode(&mut p, t, 0, FlexMode::Slicing);
        start(&p, &mut s, t, 0, Command::Quantize { grid: 1.0 });
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let f = a.flex.as_ref().unwrap();
        assert_eq!(f.mode, FlexMode::Slicing);
        assert!(f.markers.len() >= 4, "{:?}", f.markers);
        for m in &f.markers {
            assert!(
                ((m.dst * 2.0) - (m.dst * 2.0).round()).abs() < 0.01,
                "{m:?}"
            );
        }
        // The region now plays a new file; the recording is untouched.
        assert_ne!(a.file.path, original);
        assert_eq!(f.original.path, original);
        assert_eq!(f.rendered, f.fingerprint());
        let found = a.file.analyze().unwrap();
        for o in &found.onsets {
            let off = (o * 2.0 - (o * 2.0).round()).abs() / 2.0;
            assert!(off < 0.012, "a hit at {o}");
        }
        // Removing the edit plays the recording again.
        remove(&mut p, t, 0, &egui::Context::default());
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        assert!(a.flex.is_none());
        assert_eq!(a.file.path, original);
    }

    #[test]
    fn pitch_is_corrected_to_the_key_and_made_into_midi() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("vocal.wav");
        // A slightly sharp E (64.3), then a C# (61) that is not in C major.
        write_notes(&wav, &[(0.0, 0.8, 64.3), (1.0, 1.8, 61.0)], 2.0);
        let (mut p, t) = project_with(&wav);
        p.key = "Cmaj";
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::CorrectPitch);
        settle(&mut p, &mut s);
        let f = p.tracks[t].regions[0]
            .audio
            .as_ref()
            .unwrap()
            .flex
            .clone()
            .unwrap();
        assert_eq!(f.pitch.len(), 2, "{:?}", f.pitch);
        assert!((f.pitch[0].semitones + 0.3).abs() < 0.1, "{:?}", f.pitch);
        assert!(
            (f.pitch[1].semitones.abs() - 1.0).abs() < 0.1,
            "C# goes to C or D: {:?}",
            f.pitch
        );
        // The made sound has the new pitches.
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let stereo = a.file.read_stereo().unwrap();
        let mono: Vec<f32> = stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
        let notes = prowave_engine::detect_notes(&mono, 44_100, &[1.0]);
        assert!((notes[0].pitch - 64.0).abs() < 0.15, "{notes:?}");

        // Create MIDI: a new track under it with the two notes.
        let tracks = p.tracks.len();
        start(&p, &mut s, t, 0, Command::MidiFromPitch);
        settle(&mut p, &mut s);
        assert_eq!(p.tracks.len(), tracks + 1);
        let midi = &p.tracks[t + 1];
        assert_eq!(midi.kind, TrackKind::Instrument);
        let n = &midi.regions[0].notes;
        assert_eq!(n.len(), 2, "{n:?}");
        assert_eq!(n[0].pitch, 64);
        assert!(
            (n[1].start - 2.0).abs() < 0.1,
            "second note on beat 3: {n:?}"
        );
    }

    #[test]
    fn a_region_can_follow_the_project_tempo() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("loop.wav");
        // A loop at 100 BPM in a project at 120.
        let times: Vec<f64> = (0..16).map(|k| 0.3 + k as f64 * 0.6).collect();
        write_clicks(&wav, &times, 10.0);
        let (mut p, t) = project_with(&wav);
        let mut s = UiState::new();
        start(&p, &mut s, t, 0, Command::FollowProjectTempo);
        settle(&mut p, &mut s);
        let a = p.tracks[t].regions[0].audio.as_ref().unwrap();
        let found = a.file.analyze().unwrap();
        let tempo = found.tempo.unwrap();
        assert!((tempo.bpm - 120.0).abs() < 1.5, "{}", tempo.bpm);
        // The region got shorter with the faster tempo.
        assert!(
            p.tracks[t].regions[0].len_bars < 4.6,
            "{}",
            p.tracks[t].regions[0].len_bars
        );
    }

    #[test]
    fn a_region_without_audio_and_a_gone_region_change_nothing() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        start(&p, &mut s, 0, 0, Command::CorrectPitch);
        assert!(!s.flex.busy());
        assert_eq!(
            s.status.as_deref(),
            Some("Flex: this region has no recorded audio")
        );
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("x.wav");
        write_clicks(&wav, &[0.5, 1.0], 2.0);
        let (mut q, t) = project_with(&wav);
        start(&q, &mut s, t, 0, Command::Quantize { grid: 1.0 });
        q.tracks[t].regions.clear();
        settle(&mut q, &mut s);
        assert!(q.tracks[t].regions.is_empty());
        settle(&mut p, &mut s);
    }
}
