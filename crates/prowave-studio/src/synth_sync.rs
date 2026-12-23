//! Keeps the engine's software instruments (`prowave_instruments`) in step with the tracks: an
//! instrument is made when the track's choice or sample changes (the sample is read on a
//! background thread first), and single settings move while it plays.
use crate::synth_use::SynthUse;
use prowave_engine::sample_file::read_sample;
use prowave_engine::Command;
use prowave_engine::Engine;
use prowave_engine::SfPlayer;
use prowave_instruments::Sample;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;

/// A sample being read for a track's instrument.
pub struct Job {
    pub path: String,
    pub rx: Option<Receiver<Option<Sample>>>,
    /// What was read (`Some(None)`: the file could not be read).
    ready: Option<Option<Sample>>,
}

/// What the engine was last given, by track.
#[derive(Default)]
pub struct SynthSync {
    sent: Vec<Option<SynthUse>>,
    jobs: HashMap<usize, Job>,
}

/// The file as one channel. The instruments' own default sample plays when it cannot be read.
pub fn load(path: &str) -> Option<Sample> {
    match read_sample(std::path::Path::new(path)) {
        Ok(s) => {
            let mono = s.frames.iter().map(|[l, r]| (l + r) * 0.5).collect();
            Sample::new(mono, s.sample_rate as f32, 60)
        }
        Err(e) => {
            tracing::warn!("instrument sample: {e}");
            None
        }
    }
}

impl Job {
    fn start(path: String) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let file = path.clone();
        let spawned = crate::host::Builder::new()
            .name("instrument-sample".into())
            .spawn(move || {
                let _ = tx.send(load(&file));
            });
        Self {
            path,
            ready: spawned.is_err().then_some(None),
            rx: spawned.is_ok().then_some(rx),
        }
    }

    /// What was read, once it is.
    fn poll(&mut self) -> Option<Option<Sample>> {
        if self.ready.is_none() {
            match self.rx.as_ref().map(Receiver::try_recv) {
                Some(Ok(sample)) => self.ready = Some(sample),
                Some(Err(TryRecvError::Empty)) => {}
                _ => self.ready = Some(None),
            }
        }
        self.ready.clone()
    }
}

impl SynthSync {
    /// Drops what is remembered of track `i` (something else plays there now). Returns whether
    /// it had an instrument, or one on the way.
    pub fn forget(&mut self, i: usize) -> bool {
        let waiting = self.jobs.remove(&i).is_some();
        let had = self.sent.get_mut(i).is_some_and(|s| s.take().is_some());
        had || waiting
    }

    /// Makes track `i` play `want`. `waiting` is set while something is still to be done in a
    /// later frame. Returns false when the engine's queue was full.
    pub fn sync(
        &mut self,
        engine: &mut Engine,
        i: usize,
        want: &SynthUse,
        waiting: &mut bool,
    ) -> bool {
        if self.sent.len() <= i {
            self.sent.resize(i + 1, None);
        }
        let track = i as u16;
        if let Some(sent) = self.sent[i].as_mut() {
            if sent.kind == want.kind && sent.sample == want.sample {
                self.jobs.remove(&i);
                for (k, (a, b)) in sent.params.iter_mut().zip(&want.params).enumerate() {
                    if a.to_bits() == b.to_bits() {
                        continue;
                    }
                    let index = k as u16;
                    let value = *b;
                    if !engine.send(Command::SetInstrumentParam {
                        track,
                        index,
                        value,
                    }) {
                        *waiting = true;
                        return false;
                    }
                    *a = value;
                }
                return true;
            }
        }
        let sample = match &want.sample {
            None => None,
            Some(path) => {
                if self.jobs.get(&i).is_none_or(|j| j.path != *path) {
                    self.jobs.insert(i, Job::start(path.clone()));
                }
                match self.jobs.get_mut(&i).and_then(Job::poll) {
                    Some(sample) => sample,
                    None => {
                        *waiting = true;
                        return true;
                    }
                }
            }
        };
        let rate = engine.sample_rate() as f32;
        let instrument = prowave_instruments::create(want.kind, &want.params, sample, rate);
        let player = Some(Box::new(SfPlayer::instrument(instrument)));
        if !engine.send(Command::SetTrackSoundFont { track, player }) {
            *waiting = true;
            return false;
        }
        self.sent[i] = Some(want.clone());
        self.jobs.remove(&i);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_instruments::Kind;

    fn settle(sync: &mut SynthSync, engine: &mut Engine, want: &SynthUse) {
        let mut block = [0.0f32; 512];
        for _ in 0..2_000 {
            let mut waiting = false;
            assert!(sync.sync(engine, 0, want, &mut waiting));
            assert!(engine.render_offline(&mut block).is_ok());
            if !waiting {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the instrument never arrived");
    }

    #[test]
    fn an_instrument_is_sent_once_and_then_only_its_changes() {
        let Ok(mut engine) = Engine::offline(48_000) else {
            panic!("no offline engine");
        };
        let mut sync = SynthSync::default();
        let mut want = SynthUse::new(Kind::Organ);
        settle(&mut sync, &mut engine, &want);
        want.set(0, 3.0);
        settle(&mut sync, &mut engine, &want);
        assert_eq!(sync.sent[0], Some(want.clone()));
        assert!(sync.forget(0));
        assert!(!sync.forget(0));
    }

    #[test]
    fn a_missing_sample_file_still_gives_the_instrument() {
        let Ok(mut engine) = Engine::offline(48_000) else {
            panic!("no offline engine");
        };
        let mut sync = SynthSync::default();
        let mut want = SynthUse::new(Kind::Alchemy);
        want.sample = Some("/nonexistent/prowave.wav".into());
        settle(&mut sync, &mut engine, &want);
        assert_eq!(sync.sent[0], Some(want));
    }
}
