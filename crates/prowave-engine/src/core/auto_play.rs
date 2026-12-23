//! Automation playback, sample by sample.
//!
//! Every followed lane is read at the beat of the audio it is about to move (the playhead less
//! the strip's latency). Faders, pan and send knobs move at exactly that sample; a jump (a step
//! in the lane) is spread over a few samples so it does not click. Effect parameters are set at
//! a jump's sample, and every [`FX_STEP`] samples while they glide. A hosted plug-in takes a
//! move at its frame, or has its block played in parts (see [`crate::plugin`]); a hosted
//! instrument's parameters move as its notes are played.

use super::{EngineCore, AUTO_BLOCK, MAX_TRACKS};
use crate::routing::{AutoTarget, MAX_SENDS};

/// The most a gain or a send level moves in one sample: a jump takes 32 samples at unity.
const MAX_STEP: f32 = 1.0 / 32.0;
/// How often a gliding effect parameter is set.
const FX_STEP: u32 = 16;
/// An effect parameter that moves at least this much (of its range) is a jump: set it now.
const FX_JUMP: f32 = 0.01;
/// Lanes whose delay and last value are remembered; the ones past it are read at their strip's
/// fader and set every block.
pub(super) const MAX_REMEMBERED: usize = 4096;

#[derive(Clone, Copy)]
struct Remembered {
    /// The last value given to an effect parameter (NaN: none yet).
    value: f32,
    /// Samples since it was given.
    since: u32,
    /// The samples this lane is read behind the playhead.
    delay: u32,
}

const NOTHING: Remembered = Remembered {
    value: f32::NAN,
    since: 0,
    delay: 0,
};

/// What the automation player remembers from one sample to the next.
pub(super) struct AutoState {
    lanes: Vec<Remembered>,
    /// The fader and pan each strip's gains were last worked out from.
    key: Vec<[u32; 3]>,
    /// The gains each strip is moving to.
    aim: Vec<[f32; 4]>,
    /// The send levels being moved to.
    send_aim: Vec<[f32; MAX_SENDS]>,
    /// Effect parameters that move at this frame: (strip, slot, parameter, position).
    pub(super) moves: Vec<(u16, u8, u8, f32)>,
}

impl AutoState {
    pub(super) fn new() -> Self {
        Self {
            lanes: vec![NOTHING; MAX_REMEMBERED],
            key: vec![[u32::MAX; 3]; MAX_TRACKS],
            aim: vec![[1.0, 1.0, 0.0, 0.0]; MAX_TRACKS],
            send_aim: vec![[0.0; MAX_SENDS]; MAX_TRACKS],
            moves: Vec::with_capacity(MAX_REMEMBERED),
        }
    }

    /// Forgets what was given, as new lanes arrive. Allocation free.
    pub(super) fn reset(&mut self) {
        self.lanes.fill(NOTHING);
        self.key.fill([u32::MAX; 3]);
    }
}

fn toward(from: f32, to: f32) -> f32 {
    from + (to - from).clamp(-MAX_STEP, MAX_STEP)
}

impl EngineCore {
    /// How far behind the playhead each lane is read, worked out once a block.
    pub(super) fn measure_lanes(&mut self) {
        for k in 0..self.automation.len().min(MAX_REMEMBERED) {
            let lane = &self.automation[k];
            let t = lane.track as usize;
            if t >= MAX_TRACKS {
                continue;
            }
            self.auto_state.lanes[k].delay = match lane.target {
                AutoTarget::Fx { slot, .. } => self.delay_to_effect(t, usize::from(slot)),
                // An instrument plays its notes at the playhead, and its parameters with them.
                AutoTarget::Instrument { .. } => 0,
                _ => self.latency.fader[t],
            };
        }
    }

    /// The beat `delay` samples before the playhead, round the cycle if the playhead has been
    /// round it.
    fn delayed_beat(&self, delay: u32, beats_per_sample: f64) -> f64 {
        let mut beat = self.beat - f64::from(delay) * beats_per_sample;
        if let Some((start, end)) = self.cycle {
            if self.cycle_wrapped && beat < start && self.beat >= start && end > start {
                beat += end - start;
            }
        }
        beat
    }

    /// Whether lane `k`'s parameter has to be set to `v` now: at a jump's sample, every
    /// [`FX_STEP`] samples while it glides, and at the start of each block.
    fn parameter_due(&mut self, k: usize, v: f32, block: bool) -> bool {
        let Some(r) = self.auto_state.lanes.get_mut(k) else {
            return block;
        };
        r.since = r.since.saturating_add(1);
        let moved = (v - r.value).abs();
        let due =
            block || r.value.is_nan() || moved >= FX_JUMP || (moved > 0.0 && r.since >= FX_STEP);
        if due {
            r.value = v;
            r.since = 0;
        }
        due
    }

    /// Moves everything the followed lanes move to where it is at this sample. `block` is true
    /// on the first sample of each block of [`AUTO_BLOCK`] samples. Allocation free.
    pub(super) fn play_automation(&mut self, block: bool) {
        let beats_per_sample = if self.playing {
            f64::from(self.tempo_map.tempo_at(self.beat)) / 60.0 / f64::from(self.sr)
        } else {
            0.0
        };
        for k in 0..self.automation.len() {
            let (target, t, delay) = {
                let lane = &self.automation[k];
                let t = lane.track as usize;
                if !lane.follow || t >= MAX_TRACKS {
                    continue;
                }
                let delay = self
                    .auto_state
                    .lanes
                    .get(k)
                    .map_or(self.latency.fader[t], |r| r.delay);
                (lane.target, t, delay)
            };
            let beat = self.delayed_beat(delay, beats_per_sample);
            let lane = &self.automation[k];
            let Some(v) = lane.value_at(beat) else {
                continue;
            };
            let v = v + lane.offset;
            match target {
                AutoTarget::Volume => self.auto_vol[t] = Some(v.clamp(-96.0, 6.0)),
                AutoTarget::Pan => self.auto_pan[t] = Some(v.clamp(-1.0, 1.0)),
                AutoTarget::Send { slot } => {
                    let slot = usize::from(slot);
                    if slot < MAX_SENDS {
                        self.auto_state.send_aim[t][slot] = v.clamp(0.0, 1.0);
                        let aim = self.auto_state.send_aim[t][slot];
                        // A lane that was not playing starts where it is.
                        self.auto_send[t][slot] =
                            Some(self.auto_send[t][slot].map_or(aim, |now| toward(now, aim)));
                    }
                }
                AutoTarget::Fx { slot, param } => {
                    let v = v.clamp(0.0, 1.0);
                    if self.parameter_due(k, v, block) {
                        // Kept until the frames before this one are mixed. With more lanes
                        // than the list holds, segments are one frame long: set it now.
                        let moves = &mut self.auto_state.moves;
                        if moves.len() < moves.capacity() {
                            moves.push((t as u16, slot, param, v));
                        } else if let Some(chain) = self.chains[t].as_mut() {
                            chain.set_param_norm(usize::from(slot), usize::from(param), v);
                        }
                    }
                }
                AutoTarget::Position { axis } => self.spatial.move_to(t, axis, v),
                AutoTarget::Instrument { param } => {
                    let v = v.clamp(0.0, 1.0);
                    if self.parameter_due(k, v, block) {
                        if let Some(Some(player)) = self.sf.get_mut(t) {
                            player.set_hosted_param(usize::from(param), v);
                        }
                    }
                }
            }
        }
        for k in 0..self.auto_tracks.len() {
            let t = usize::from(self.auto_tracks[k]);
            let own = self.song.tracks.get(t).copied().unwrap_or_default();
            let gain_db = self.auto_vol[t].unwrap_or(own.gain_db);
            let pan = self.auto_pan[t].unwrap_or(own.pan);
            let width = self.pan_width[t];
            let key = [
                gain_db.to_bits(),
                pan.to_bits(),
                width.map_or(u32::MAX - 1, f32::to_bits),
            ];
            if self.auto_state.key[t] != key {
                self.auto_state.key[t] = key;
                let gain = 10f32.powf(gain_db / 20.0);
                self.auto_state.aim[t] = self.strip_law(t, gain, pan);
            }
            let aim = self.auto_state.aim[t];
            self.track_gain_l[t] = toward(self.track_gain_l[t], aim[0]);
            self.track_gain_r[t] = toward(self.track_gain_r[t], aim[1]);
            self.track_gain_lr[t] = toward(self.track_gain_lr[t], aim[2]);
            self.track_gain_rl[t] = toward(self.track_gain_rl[t], aim[3]);
        }
    }

    /// Gives the effects the parameters that moved at this frame.
    pub(super) fn apply_moves(&mut self) {
        for &(t, slot, param, v) in &self.auto_state.moves {
            if let Some(chain) = self.chains[usize::from(t)].as_mut() {
                chain.set_param_norm(usize::from(slot), usize::from(param), v);
            }
        }
        self.auto_state.moves.clear();
    }

    /// One sample of automation, keeping count of the blocks.
    #[inline]
    pub(super) fn automation_tick(&mut self) {
        let block = self.auto_left == 0;
        if block {
            self.auto_left = AUTO_BLOCK;
        }
        self.auto_left -= 1;
        self.play_automation(block);
    }
}
