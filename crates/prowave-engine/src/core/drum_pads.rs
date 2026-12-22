//! The tracks that play one pad of a Drum Machine (Logic: the subtracks of a Drum Machine
//! Designer track stack). Such a track has no instrument of its own: its notes go to the pad of
//! the Drum Machine on the parent track, and the pad's sound comes back into its strip.
//!
//! Everything here runs on the audio thread and allocates nothing.

use super::{finite_or_zero, Command, EngineCore, MAX_TRACKS};
use crate::drum_machine::{NO_CHANNEL, PADS};

const NONE: u32 = u32::MAX;

/// Which pad each track plays.
pub(super) struct PadRoutes(Box<[u32]>);

impl PadRoutes {
    pub(super) fn new() -> Self {
        Self(vec![NONE; MAX_TRACKS].into_boxed_slice())
    }

    /// `(parent track, pad)` of `track`.
    fn get(&self, track: usize) -> Option<(usize, usize)> {
        let v = *self.0.get(track).filter(|v| **v != NONE)?;
        Some(((v >> 8) as usize, (v & 0xff) as usize))
    }
}

impl EngineCore {
    /// The commands for a Drum Machine; any other is left alone.
    pub(super) fn drum_command(&mut self, command: Command) {
        match command {
            Command::SetDrumPad {
                track,
                pad,
                settings,
            } => {
                if let Some(Some(player)) = self.sf.get_mut(usize::from(track)) {
                    player.set_drum_pad(usize::from(pad), settings);
                }
            }
            Command::SetPadSampler {
                track,
                pad,
                params,
                settings,
            } => {
                if let Some(Some(player)) = self.sf.get_mut(usize::from(track)) {
                    player.set_pad_sampler(usize::from(pad), params, settings);
                }
            }
            Command::SetDrumChannels { track, channels } => {
                self.set_drum_channels(track, channels);
            }
            _ => {}
        }
    }

    /// The pad `track` plays, when it has no instrument of its own.
    pub(super) fn pad_target(&self, track: u16) -> Option<(usize, usize)> {
        let t = usize::from(track);
        let (parent, pad) = self.pad_routes.get(t)?;
        let own = self.sf.get(t).is_some_and(Option::is_some);
        (!own && self.sf.get(parent).is_some_and(Option::is_some)).then_some((parent, pad))
    }

    /// Whether the notes of `track` are played by an instrument (its own or a pad).
    pub(super) fn has_instrument(&self, track: u16) -> bool {
        self.sf.get(usize::from(track)).is_some_and(Option::is_some)
            || self.pad_target(track).is_some()
    }

    /// Gives the pads of the Drum Machine on `track` their strips ([`NO_CHANNEL`]: none). The
    /// notes sounding on the old strips are let go.
    pub(super) fn set_drum_channels(&mut self, track: u16, channels: [u16; PADS]) {
        let parent = usize::from(track);
        if parent >= MAX_TRACKS {
            return;
        }
        for i in 0..self.sf_notes.len() {
            let n = self.sf_notes[i];
            if n.active
                && self
                    .pad_routes
                    .get(usize::from(n.track))
                    .is_some_and(|r| r.0 == parent)
            {
                self.sf_notes[i].active = false;
                self.player_note_off(n.track, n.pitch, n.chan);
            }
        }
        for v in self.pad_routes.0.iter_mut() {
            if *v != NONE && (*v >> 8) as usize == parent {
                *v = NONE;
            }
        }
        for (pad, &channel) in channels.iter().enumerate() {
            let c = usize::from(channel);
            if channel != NO_CHANNEL && c != parent {
                if let Some(slot) = self.pad_routes.0.get_mut(c) {
                    *slot = ((parent as u32) << 8) | pad as u32;
                }
            }
        }
        if let Some(Some(player)) = self.sf.get_mut(parent) {
            player.set_drum_channels(channels);
        }
    }

    /// Gives a new player on `track` the pad strips the track already has.
    pub(super) fn restore_drum_channels(&mut self, track: u16) {
        let parent = usize::from(track);
        let mut channels = [NO_CHANNEL; PADS];
        for t in 0..MAX_TRACKS {
            if let Some((p, pad)) = self.pad_routes.get(t) {
                if let Some(c) = channels.get_mut(pad).filter(|_| p == parent) {
                    *c = t as u16;
                }
            }
        }
        if let Some(Some(player)) = self.sf.get_mut(parent) {
            player.set_drum_channels(channels);
        }
    }

    /// Starts a note of `track` on its instrument or its pad.
    pub(super) fn player_note_on(&mut self, track: u16, pitch: u8, vel: u8, chan: u8) {
        if let Some((parent, pad)) = self.pad_target(track) {
            if let Some(Some(player)) = self.sf.get_mut(parent) {
                player.pad_note_on(pad, pitch, vel);
            }
        } else if let Some(Some(player)) = self.sf.get_mut(usize::from(track)) {
            if chan == 0 {
                player.note_on(pitch, vel);
            } else {
                player.note_on_member(pitch, vel, chan, self.expression.of(track, chan));
            }
        }
    }

    /// Ends a note of `track` on its instrument or its pad.
    pub(super) fn player_note_off(&mut self, track: u16, pitch: u8, chan: u8) {
        if let Some((parent, pad)) = self.pad_target(track) {
            if let Some(Some(player)) = self.sf.get_mut(parent) {
                player.pad_note_off(pad, pitch);
            }
        } else if let Some(Some(player)) = self.sf.get_mut(usize::from(track)) {
            player.note_off_member(pitch, chan);
        }
    }

    /// Adds the frame each pad of the player on `track` made to the pad's strip.
    pub(super) fn add_pad_frames(&mut self, track: usize) {
        let Some(Some(player)) = self.sf.get(track) else {
            return;
        };
        for (channel, l, r) in player.channel_frames() {
            let c = usize::from(channel);
            if c < MAX_TRACKS && self.track_audible[c] {
                self.in_l[c] += f64::from(finite_or_zero(l));
                self.in_r[c] += f64::from(finite_or_zero(r));
                if !self.touched[c] {
                    self.touched[c] = true;
                    self.dirty.push(channel);
                }
            }
        }
    }
}
