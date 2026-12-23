//! Keeping the acoustic drum kits (Drum Kit Designer) in step with the tracks: a kit is
//! synthesized on a background thread when it is new or a piece changes model; every other
//! setting moves while it plays.
use super::EngineSync;
use prowave_engine::drumkit::AcousticKit;
use prowave_engine::drumkit::KitSettings;
use prowave_engine::Command;
use prowave_engine::SfPlayer;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;

#[derive(Default)]
pub struct Kits {
    /// What each track's kit in the engine was last told.
    sent: HashMap<usize, KitSettings>,
    jobs: HashMap<usize, (KitSettings, Receiver<AcousticKit>)>,
}

impl Kits {
    /// Drops what is remembered of track `i`'s kit; whether the engine had one.
    pub fn forget(&mut self, i: usize) -> bool {
        self.jobs.remove(&i);
        self.sent.remove(&i).is_some()
    }
}

/// Whether two kits are made of the same drums, so that one can become the other while playing.
fn same_drums(a: &KitSettings, b: &KitSettings) -> bool {
    a.pieces
        .iter()
        .map(|p| p.model)
        .eq(b.pieces.iter().map(|p| p.model))
}

impl EngineSync {
    /// Returns false when the engine's queue was full.
    pub fn sync_kit(&mut self, i: usize, want: &KitSettings) -> bool {
        if let Some(sent) = self.kits.sent.get(&i).copied() {
            if same_drums(&sent, want) {
                self.kits.jobs.remove(&i);
                for (piece, (a, b)) in sent.pieces.iter().zip(&want.pieces).enumerate() {
                    if a != b {
                        let cmd = Command::SetKitPiece {
                            track: i as u16,
                            piece: piece as u8,
                            settings: *b,
                        };
                        if !self.send(cmd) {
                            return false;
                        }
                    }
                }
                if sent.mics != want.mics {
                    let cmd = Command::SetKitMics {
                        track: i as u16,
                        mics: want.mics,
                    };
                    if !self.send(cmd) {
                        return false;
                    }
                }
                self.kits.sent.insert(i, *want);
                return true;
            }
        }
        if !self.kits.jobs.contains_key(&i) {
            let (tx, rx) = std::sync::mpsc::channel();
            let settings = *want;
            let sr = self.engine.sample_rate() as f32;
            let spawned = crate::host::Builder::new()
                .name("drum-kit-synthesis".into())
                .spawn(move || {
                    let _ = tx.send(AcousticKit::new(&settings, sr));
                });
            if spawned.is_ok() {
                self.kits.jobs.insert(i, (settings, rx));
            }
        }
        let Some((_, rx)) = self.kits.jobs.get(&i) else {
            return true;
        };
        match rx.try_recv() {
            Ok(kit) => {
                let built = self.kits.jobs.remove(&i).map(|(s, _)| s);
                let Some(built) = built else {
                    return true;
                };
                let cmd = Command::SetTrackSoundFont {
                    track: i as u16,
                    player: Some(Box::new(SfPlayer::acoustic_kit(kit))),
                };
                if !self.send(cmd) {
                    return false;
                }
                // What moved while it was made is sent at the next frame.
                self.kits.sent.insert(i, built);
                if built != *want {
                    self.retry = true;
                }
                if self.soundfonts.len() <= i {
                    self.soundfonts.resize(i + 1, None);
                }
                self.soundfonts[i] = None;
            }
            Err(TryRecvError::Empty) => self.retry = true,
            Err(TryRecvError::Disconnected) => {
                self.kits.jobs.remove(&i);
            }
        }
        true
    }
}
