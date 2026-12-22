//! What a player does when it is a Drum Machine: its pads' settings, the mixer strips they play
//! into and the notes of a pad's own track. Every method does nothing for any other player and is
//! allocation free.

use super::SfPlayer;
use crate::drum_machine::{PadSettings, NO_CHANNEL, PADS};
use crate::sampler::{SamplerSettings, PARAMS};

impl SfPlayer {
    /// New settings for one pad while it plays.
    pub fn set_drum_pad(&mut self, pad: usize, settings: PadSettings) {
        if let Some(d) = self.drums.as_mut() {
            d.set_pad(pad, settings);
        }
    }

    /// New dials and settings for a sample pad's Quick Sampler while it plays.
    pub fn set_pad_sampler(
        &mut self,
        pad: usize,
        params: [f32; PARAMS],
        settings: SamplerSettings,
    ) {
        if let Some(d) = self.drums.as_mut() {
            d.set_pad_sampler(pad, params, settings);
        }
    }

    /// The mixer strip each pad plays into.
    pub fn set_drum_channels(&mut self, channels: [u16; PADS]) {
        if let Some(d) = self.drums.as_mut() {
            d.set_channels(channels);
        }
    }

    /// The mixer strip each pad of a Drum Machine plays into.
    pub fn drum_channels(&self) -> Option<[u16; PADS]> {
        self.drums.as_ref().map(|d| *d.channels())
    }

    /// What the pads with a strip of their own made in the last frame: `(strip, left, right)`.
    pub fn channel_frames(&self) -> impl Iterator<Item = (u16, f32, f32)> + '_ {
        self.drums.iter().flat_map(|d| d.channel_frames())
    }

    /// Takes the pads' strips away.
    pub fn clear_drum_channels(&mut self) {
        self.set_drum_channels([NO_CHANNEL; PADS]);
    }

    /// A note on pad `pad`'s own track.
    pub fn pad_note_on(&mut self, pad: usize, key: u8, velocity: u8) {
        if let Some(d) = self.drums.as_mut() {
            d.pad_note_on(pad, key, velocity);
        }
    }

    /// The key of a note on pad `pad`'s own track coming up.
    pub fn pad_note_off(&mut self, pad: usize, key: u8) {
        if let Some(d) = self.drums.as_mut() {
            d.pad_note_off(pad, key);
        }
    }

    /// A controller of pad `pad`'s own track, from a region (`song`) or played live.
    pub(crate) fn pad_control(&mut self, pad: usize, number: u8, value: u16, song: bool) {
        if song && number == 64 && value >= 64 {
            self.song_pedal = true;
        }
        if let Some(d) = self.drums.as_mut() {
            d.pad_controller(pad, number, value);
        }
    }
}
