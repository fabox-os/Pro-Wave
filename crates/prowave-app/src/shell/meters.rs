//! What the meters show: the engine's peaks as they fall, one set for each strip.

use std::collections::HashMap;

use prowave_document::fader::lin_to_db;
use prowave_studio::session::Levels;
use prowave_ui_kit::MeterBallistics;

use super::StripKey;

#[derive(Default)]
pub(super) struct Meters {
    tracks: HashMap<usize, MeterBallistics>,
    /// The output, as the Stereo Out strip and the control bar show it.
    master: MeterBallistics,
    /// The same output on the Master strip, which holds its own peak.
    monitor: MeterBallistics,
    /// The gain reduction of each track, in dB.
    reduction: Vec<f32>,
    /// That of the Stereo Out strip.
    master_reduction: f32,
    /// The level going into each track's Space Designer, linear.
    input: Vec<f32>,
    master_input: f32,
    /// What each track's pitch corrector heard, made and aimed at.
    pitch: Vec<[f32; 3]>,
    silent: MeterBallistics,
}

fn db((left, right): (f32, f32)) -> [f32; 2] {
    [lin_to_db(left), lin_to_db(right)]
}

impl Meters {
    /// Takes the levels of a tick `dt` seconds after the last.
    pub fn update(&mut self, levels: &Levels, dt: f32) {
        let measured = &levels.meters.tracks;
        for (track, &peaks) in measured.iter().enumerate() {
            self.tracks.entry(track).or_default().update(db(peaks), dt);
        }
        // A track that is gone, or an engine that stopped, leaves nothing to fall from.
        self.tracks.retain(|&track, _| track < measured.len());
        self.master.update(db(levels.meters.master), dt);
        self.monitor.update(db(levels.meters.master), dt);
        self.reduction.clone_from(&levels.meters.reduction);
        self.master_reduction = levels.meters.master_reduction;
        self.input.clone_from(&levels.meters.fx_input);
        self.master_input = levels.meters.master_fx_input;
        self.pitch.clone_from(&levels.meters.pitch);
    }

    /// The level going into the Space Designer of track `track`, linear.
    pub fn input(&self, track: usize) -> f32 {
        self.input.get(track).copied().unwrap_or(0.0)
    }

    pub fn master_input(&self) -> f32 {
        self.master_input
    }

    /// The pitch reading of track `track`'s corrector, NaN when there is none.
    pub fn pitch(&self, track: usize) -> [f32; 3] {
        self.pitch.get(track).copied().unwrap_or([f32::NAN; 3])
    }

    /// How much the compressors of track `track` take off, in dB.
    pub fn reduction(&self, track: usize) -> f32 {
        self.reduction.get(track).copied().unwrap_or(0.0)
    }

    pub fn master_reduction(&self) -> f32 {
        self.master_reduction
    }

    pub fn strip(&self, key: StripKey) -> &MeterBallistics {
        match key {
            StripKey::Track(track) => self.tracks.get(&track).unwrap_or(&self.silent),
            StripKey::StereoOut => &self.master,
            StripKey::Master => &self.monitor,
        }
    }

    /// Forgets the highest level a strip has shown.
    pub fn reset_peak(&mut self, key: StripKey) {
        match key {
            StripKey::Track(track) => {
                if let Some(meter) = self.tracks.get_mut(&track) {
                    meter.reset_peak();
                }
            }
            StripKey::StereoOut => self.master.reset_peak(),
            StripKey::Master => self.monitor.reset_peak(),
        }
    }

    pub fn moving(&self) -> bool {
        self.master.moving() || self.tracks.values().any(MeterBallistics::moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_ui_kit::SILENCE_DB;

    fn levels(tracks: &[(f32, f32)], master: (f32, f32)) -> Levels {
        let mut levels = Levels::default();
        levels.meters.tracks = tracks.to_vec();
        levels.meters.master = master;
        levels
    }

    #[test]
    fn the_peaks_are_shown_in_db_and_held_until_they_are_reset() {
        let mut meters = Meters::default();
        meters.update(&levels(&[(1.0, 0.5)], (0.25, 0.25)), 0.033);
        let track = StripKey::Track(0);
        assert_eq!(meters.strip(track).peak(), 0.0);
        assert!(meters.strip(StripKey::StereoOut).levels()[0] < -11.0);
        assert!(meters.moving());
        for _ in 0..200 {
            meters.update(&levels(&[(0.0, 0.0)], (0.0, 0.0)), 0.033);
        }
        assert!(!meters.moving());
        assert_eq!(meters.strip(track).peak(), 0.0);
        meters.reset_peak(track);
        assert_eq!(meters.strip(track).peak(), SILENCE_DB);
        assert_eq!(meters.strip(StripKey::Track(9)).peak(), SILENCE_DB);
    }
}
