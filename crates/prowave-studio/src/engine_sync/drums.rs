//! Keeping the Drum Machines in step with the tracks: a track's machine is built off the UI
//! thread when its sounds change, pad settings move while it plays, and each pad is told the
//! track it plays into.
use super::EngineSync;
use crate::drum_kit::DrumsUse;
pub use crate::model::Project;
use prowave_engine::drum_machine::DrumMachine;
use prowave_engine::drum_machine::NO_CHANNEL;
use prowave_engine::drum_machine::PADS;
use prowave_engine::Command;
use prowave_engine::SfPlayer;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;

/// A Drum Machine being built on a background thread.
pub struct DrumJob {
    kit: DrumsUse,
    rx: Option<Receiver<DrumMachine>>,
}

impl EngineSync {
    /// Keeps track `i`'s Drum Machine in step with `want`: what moved (pad settings, a Quick
    /// Sampler's dials and settings) changes live; other sounds build the machine again in the
    /// background and swap it in when it is ready (the old one plays until then). Returns false
    /// when the engine's queue was full.
    pub fn sync_drums(&mut self, i: usize, want: &DrumsUse) -> bool {
        if self.drum_kits.len() <= i {
            self.drum_kits.resize(i + 1, None);
        }
        if let Some(sent) = self.drum_kits[i].as_ref() {
            if sent.same_machine(want) {
                self.drum_jobs.remove(&i);
                return self.move_drums(i, want);
            }
        }
        if !self.drum_jobs.get(&i).is_some_and(|j| j.kit == *want) {
            let (tx, rx) = std::sync::mpsc::channel();
            let kit = want.clone();
            let sr = self.engine.sample_rate() as f32;
            let spawned = crate::host::Builder::new()
                .name("drum-kit-load".into())
                .spawn(move || {
                    let _ = tx.send(crate::drum_kit::build_machine(&kit, sr));
                });
            self.drum_jobs.insert(
                i,
                DrumJob {
                    kit: want.clone(),
                    rx: spawned.is_ok().then_some(rx),
                },
            );
        }
        let Some(job) = self.drum_jobs.get_mut(&i) else {
            return true;
        };
        let machine = match job.rx.as_ref().map(Receiver::try_recv) {
            Some(Ok(machine)) => machine,
            Some(Err(TryRecvError::Empty)) => {
                self.retry = true;
                return true;
            }
            _ => return true,
        };
        let kit = job.kit.clone();
        self.drum_jobs.remove(&i);
        // A rejected command drops the built machine with it; the next frame builds it again.
        if !self.send(Command::SetTrackSoundFont {
            track: i as u16,
            player: Some(Box::new(SfPlayer::drum_machine(machine))),
        }) {
            return false;
        }
        self.drum_kits[i] = Some(kit);
        if self.soundfonts.len() <= i {
            self.soundfonts.resize(i + 1, None);
        }
        self.soundfonts[i] = None;
        true
    }

    /// Sends what differs between the machine track `i` plays and `want`, which is made of the
    /// same sounds.
    fn move_drums(&mut self, i: usize, want: &DrumsUse) -> bool {
        for (pad, b) in want.pads.iter().enumerate() {
            let Some(a) = self.drum_kits[i].as_ref().map(|k| &k.pads[pad]) else {
                return true;
            };
            let settings = a.settings != b.settings;
            let sampler = b.sampler.as_ref().filter(|s| {
                a.sampler
                    .as_ref()
                    .is_some_and(|a| a.params != s.params || a.settings != s.settings)
            });
            if !settings && sampler.is_none() {
                continue;
            }
            if settings
                && !self.send(Command::SetDrumPad {
                    track: i as u16,
                    pad: pad as u8,
                    settings: b.settings,
                })
            {
                return false;
            }
            if let Some(s) = sampler {
                if !self.send(Command::SetPadSampler {
                    track: i as u16,
                    pad: pad as u8,
                    params: s.params,
                    settings: s.settings,
                }) {
                    return false;
                }
            }
            if let Some(k) = self.drum_kits[i].as_mut() {
                k.pads[pad] = b.clone();
            }
        }
        true
    }

    /// Tells every Drum Machine which tracks its pads play into, when that changed.
    pub fn sync_drum_channels(&mut self, p: &Project) {
        let len = p.tracks.len().max(self.drum_channels.len());
        self.drum_channels.resize(len, [NO_CHANNEL; PADS]);
        for i in 0..len {
            let want = p.drum_channels(i);
            if self.drum_channels[i] == want {
                continue;
            }
            if !self.send(Command::SetDrumChannels {
                track: i as u16,
                channels: want,
            }) {
                self.retry = true;
                return;
            }
            self.drum_channels[i] = want;
        }
    }
}
