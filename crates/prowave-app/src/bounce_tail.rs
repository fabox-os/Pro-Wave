//! A bounce's Include Audio Tail: nothing starts after the end of the range, and the render goes
//! on until what still sounds (releases, delays, reverb) has died away.
use crate::model::Project;

/// Below this peak the tail counts as silence (-90 dBFS).
const SILENCE: f32 = 3.16e-5;
/// How long it must stay silent for the render to stop, in seconds.
const QUIET_SECONDS: f64 = 0.5;
/// The longest tail, in seconds (an effect fed back into itself may never die away).
const MAX_SECONDS: f64 = 30.0;

/// Removes from a bounce's copy of the project everything that would start at `end_beat` or
/// later, so that only the tail of what came before is heard after it.
pub(crate) fn cut_after(project: &mut Project, end_beat: f64) {
    const EPS: f64 = 1e-6;
    let timing = project.clone();
    let tempo = timing.tempo_map();
    for track in &mut project.tracks {
        track
            .regions
            .retain(|r| timing.region_start_beats(r) < end_beat - EPS);
        for region in &mut track.regions {
            let start = timing.region_start_beats(region);
            let end = timing.region_end_beats(region);
            if end <= end_beat + EPS {
                let kept = (end_beat - end).max(0.0) as f32;
                region.params.loop_beats = region.params.loop_beats.min(kept);
                continue;
            }
            region.params.loop_beats = 0.0;
            region.params.fade_out = 0.0;
            region.len_bars = (timing.beats_to_bar(end_beat) - f64::from(region.start_bar - 1.0)
                + 1.0) as f32
                - 1.0;
            let length = (end_beat - start) as f32;
            region.notes.retain(|n| n.start < length);
            if let Some(audio) = region.audio.as_mut() {
                let seconds = tempo.seconds_at(end_beat) - tempo.seconds_at(start);
                let frames = (seconds.max(0.0) * f64::from(audio.file.sample_rate)).round() as u64;
                audio.len_frames = Some(audio.len_frames.map_or(frames, |l| l.min(frames)));
            }
        }
    }
}

/// Watches the tail's blocks and says when to stop.
pub(crate) struct Tail {
    quiet: u64,
    frames: u64,
    rate: u32,
}

impl Tail {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            quiet: 0,
            frames: 0,
            rate,
        }
    }

    /// Takes the next interleaved stereo block; `false` once the tail is over.
    pub(crate) fn goes_on(&mut self, block: &[f32]) -> bool {
        let rate = f64::from(self.rate);
        for frame in block.chunks(2) {
            self.frames += 1;
            if frame.iter().any(|s| s.abs() > SILENCE) {
                self.quiet = 0;
            } else {
                self.quiet += 1;
            }
        }
        (self.quiet as f64) < QUIET_SECONDS * rate && (self.frames as f64) < MAX_SECONDS * rate
    }

    /// The frames of the tail worth keeping: the silence at its end is left out.
    pub(crate) fn kept_frames(&self) -> u64 {
        self.frames - self.quiet
    }
}
