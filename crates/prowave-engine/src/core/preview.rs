//! Prelisten (Logic: the Loop Browser's preview): one stereo sound played straight into the
//! output, past the tracks and the master effects, and not into a bounce. A loop repeats, and
//! while the song plays it is held to the song's beats, so that it sounds in time with it. The
//! sound is made and dropped off the audio thread.
use super::EngineCore;

/// The longest fade-in, in seconds, so that a sound that starts loud does not click.
const FADE_IN: f32 = 0.004;

/// A sound to prelisten.
pub struct Preview {
    /// Interleaved stereo.
    pcm: Vec<f32>,
    rate: f32,
    /// A loop's length in quarter notes; `None` plays once.
    beats: Option<f64>,
    gain: f32,
    /// The next frame to play, in the sound's own frames.
    pos: f64,
    /// Frames of output played so far, for the fade-in.
    age: u32,
}

impl Preview {
    /// A preview of the interleaved stereo `pcm` at `rate` frames a second. With `beats` it is
    /// a loop of that many quarter notes, which repeats.
    pub fn new(pcm: Vec<f32>, rate: u32, beats: Option<f64>, gain: f32) -> Self {
        Self {
            pcm,
            rate: rate.max(1) as f32,
            beats: beats.filter(|b| b.is_finite() && *b > 0.0),
            gain: finite_gain(gain),
            pos: 0.0,
            age: 0,
        }
    }

    pub(super) fn set_gain(&mut self, gain: f32) {
        self.gain = finite_gain(gain);
    }

    /// The next frame at the output rate `sr`. `song_beat` is where the song is, when it plays.
    pub(super) fn tick(&mut self, sr: f32, song_beat: Option<f64>) -> (f32, f32) {
        let frames = self.pcm.len() / 2;
        if frames == 0 {
            return (0.0, 0.0);
        }
        if let (Some(beats), Some(at)) = (self.beats, song_beat) {
            self.pos = (at / beats).rem_euclid(1.0) * frames as f64;
        }
        if self.beats.is_some() {
            self.pos = self.pos.rem_euclid(frames as f64);
        } else if self.pos >= frames as f64 {
            return (0.0, 0.0);
        }
        let i = (self.pos as usize).min(frames - 1);
        let next = if i + 1 < frames {
            i + 1
        } else if self.beats.is_some() {
            0
        } else {
            i
        };
        let f = (self.pos - i as f64) as f32;
        let lerp = |c: usize| {
            let (a, b) = (self.pcm[2 * i + c], self.pcm[2 * next + c]);
            a + (b - a) * f
        };
        let fade = (self.age as f32 / (FADE_IN * sr).max(1.0)).min(1.0);
        let out = (lerp(0) * self.gain * fade, lerp(1) * self.gain * fade);
        self.age = self.age.saturating_add(1);
        self.pos += f64::from(self.rate / sr);
        out
    }
}

fn finite_gain(gain: f32) -> f32 {
    if gain.is_finite() {
        gain.clamp(0.0, 2.0)
    } else {
        0.0
    }
}

impl EngineCore {
    /// The preview's frame added to the mix. Silent while a bounce is being captured.
    pub(super) fn preview_mix(&mut self, l: f64, r: f64) -> (f64, f64) {
        let beat = self.playing.then_some(self.beat);
        let sr = self.sr;
        match self.preview.as_mut() {
            Some(preview) if self.capture.is_none() => {
                let (x, y) = preview.tick(sr, beat);
                if x.is_finite() && y.is_finite() {
                    (l + f64::from(x), r + f64::from(y))
                } else {
                    (l, r)
                }
            }
            _ => (l, r),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::{Command, EngineCore, Preview};
    use rtrb::RingBuffer;

    const SR: u32 = 48_000;

    fn engine() -> (rtrb::Producer<Command>, EngineCore) {
        let (mut tx, rx) = RingBuffer::new(32);
        let (gtx, garbage) = RingBuffer::new(32);
        // The queue is never collected in a short test; keep its consumer alive.
        std::mem::forget(garbage);
        let core = EngineCore::new(SR, rx, gtx, std::sync::Arc::new(crate::Shared::new()));
        // The preview goes through the Stereo Out fader.
        assert!(tx.push(Command::SetMasterGain { linear: 1.0 }).is_ok());
        (tx, core)
    }

    fn run(core: &mut EngineCore, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        assert_no_alloc::assert_no_alloc(|| core.process(&mut out));
        out.iter().step_by(2).copied().collect()
    }

    /// A loop of one beat (half a second at 120 BPM) whose level says where in it we are.
    fn ramp() -> Vec<f32> {
        (0..SR / 2)
            .flat_map(|n| {
                let v = n as f32 / (SR / 2) as f32 * 0.5;
                [v, v]
            })
            .collect()
    }

    #[test]
    fn a_stopped_song_loops_the_preview_and_a_new_one_replaces_it_without_allocating() {
        let (mut tx, mut core) = engine();
        let loop_of =
            |gain| Command::Preview(Some(Box::new(Preview::new(ramp(), SR, Some(1.0), gain))));
        assert!(tx.push(loop_of(1.0)).is_ok());
        let out = run(&mut core, SR as usize);
        let half = SR as usize / 2;
        assert!((out[half / 2] - 0.25).abs() < 0.01, "{}", out[half / 2]);
        // It starts again at the loop's end.
        assert!((out[half + half / 2] - 0.25).abs() < 0.01);
        assert!(tx.push(Command::PreviewGain { gain: 0.5 }).is_ok());
        let out = run(&mut core, half);
        assert!((out[half / 2] - 0.125).abs() < 0.01, "{}", out[half / 2]);
        // Replaced and stopped: the old sound goes back to be dropped elsewhere.
        assert!(tx.push(loop_of(1.0)).is_ok());
        assert!(tx.push(Command::Preview(None)).is_ok());
        assert!(run(&mut core, 256).iter().all(|&s| s == 0.0));
    }

    #[test]
    fn a_playing_song_holds_the_loop_to_its_beats_and_a_one_shot_plays_once() {
        let (mut tx, mut core) = engine();
        assert!(tx.push(Command::Play).is_ok());
        // Run a quarter of a beat, then start the preview: it joins at the same place.
        let quarter = SR as usize / 8;
        run(&mut core, quarter);
        let preview = Preview::new(ramp(), SR, Some(1.0), 1.0);
        assert!(tx.push(Command::Preview(Some(Box::new(preview)))).is_ok());
        let out = run(&mut core, quarter);
        // At the end of this block the song is half a beat in: the ramp reads 0.25.
        assert!(
            (out[quarter - 1] - 0.25).abs() < 0.01,
            "{}",
            out[quarter - 1]
        );

        let (mut tx, mut core) = engine();
        let one_shot = Preview::new(vec![0.25; 2 * 1000], SR, None, 1.0);
        assert!(tx.push(Command::Preview(Some(Box::new(one_shot)))).is_ok());
        let out = run(&mut core, 2000);
        assert!((out[900] - 0.25).abs() < 1e-4);
        assert!(out[1100..].iter().all(|&s| s == 0.0));
    }
}
