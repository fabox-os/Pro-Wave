//! The audio worklet's side: it keeps a copy of the project, translates it for the engine as
//! the desktop does ([`EngineSync`]) and makes the sound 128 frames at a time.
use super::link::{state, ToWorklet};
use crate::engine_sync::EngineSync;
use crate::model::Project;
use crate::waker::Waker;
use prowave_engine::{Command, Engine};
use std::collections::HashMap;
use std::path::PathBuf;

/// The frames of an AudioWorklet's block.
pub(crate) const BLOCK: usize = 128;
/// Blocks between two translations of the project when nothing arrives (about 16 ms).
const SYNC_EVERY: u32 = 6;

pub(crate) struct Player {
    sync: EngineSync,
    project: Project,
    /// What the media paths of a document are loaded from.
    waker: Waker,
    /// The interface's song revision of the last project taken.
    song: Option<u64>,
    ack: u32,
    blocks: u32,
    frames: u64,
    interleaved: [f32; BLOCK * 2],
    pub left: [f32; BLOCK],
    pub right: [f32; BLOCK],
    pub state: Vec<f64>,
}

impl Player {
    pub fn new(sample_rate: u32) -> Result<Self, String> {
        let engine = Engine::pulled(sample_rate).map_err(|e| e.to_string())?;
        let project = Project::empty();
        let sync = EngineSync::new(engine, &project);
        Ok(Self {
            sync,
            project,
            waker: Waker::default(),
            song: None,
            ack: 0,
            blocks: 0,
            frames: 0,
            interleaved: [0.0; BLOCK * 2],
            left: [0.0; BLOCK],
            right: [0.0; BLOCK],
            state: vec![0.0; state::LEN],
        })
    }

    /// Takes a message from the interface.
    pub fn handle(&mut self, message: &str) -> Result<(), String> {
        let message = serde_json::from_str(message).map_err(|e| e.to_string())?;
        match message {
            ToWorklet::Project { doc, media, rev } => {
                let paths: HashMap<String, PathBuf> = media.into_iter().collect();
                let resolve = |zip: &str| paths.get(zip).cloned().unwrap_or_default();
                let (mut next, _missing) =
                    crate::project_io::from_doc_by(&doc, &resolve, &self.waker);
                // `EngineSync` rebuilds the song when this changes: whenever the interface's
                // does, and for the first project.
                next.song_rev = self.project.song_rev;
                if self.song != Some(rev) {
                    self.song = Some(rev);
                    next.song_rev = next.song_rev.wrapping_add(1);
                }
                next.position_beats = self.project.position_beats;
                next.playing = self.project.playing;
                self.project = next;
            }
            ToWorklet::Seek { beat, id } => {
                if beat.is_finite() {
                    self.project.position_beats = beat.max(0.0);
                }
                self.ack = id;
            }
            ToWorklet::Play { playing, id } => {
                self.project.playing = playing;
                self.ack = id;
            }
            ToWorklet::NoteOn { pitch, vel, track } => {
                if usize::from(track) < prowave_engine::MAX_TRACKS {
                    self.sync.engine.send(Command::NoteOn { pitch, vel, track });
                }
            }
            ToWorklet::NoteOff { pitch } => {
                self.sync.engine.send(Command::NoteOff { pitch });
            }
            ToWorklet::Control {
                track,
                number,
                value,
            } => {
                if usize::from(track) < prowave_engine::MAX_TRACKS {
                    self.sync.engine.send(Command::LiveControl {
                        track,
                        number,
                        value,
                    });
                }
            }
        }
        // Translate at once, before the next block.
        self.blocks = SYNC_EVERY;
        Ok(())
    }

    /// Makes the next block into `left` and `right` and brings `state` up to date.
    pub fn render(&mut self) {
        let translate = self.blocks >= SYNC_EVERY || self.sync.needs_retry();
        if translate {
            self.blocks = 0;
            self.project.refresh_generated();
            self.sync.sync(&mut self.project);
            crate::automation::tick(&mut self.project);
        }
        self.blocks += 1;
        if self
            .sync
            .engine
            .render_offline(&mut self.interleaved)
            .is_err()
        {
            self.interleaved = [0.0; BLOCK * 2];
        }
        for (i, frame) in self.interleaved.as_chunks::<2>().0.iter().enumerate() {
            self.left[i] = frame[0];
            self.right[i] = frame[1];
        }
        self.frames += BLOCK as u64;
        if translate {
            self.report();
        }
    }

    fn report(&mut self) {
        let tracks = self.project.tracks.len().min(state::MAX_TRACKS);
        let master = self.sync.master_peaks();
        let peaks = self.sync.track_meters(tracks);
        let underruns = self.sync.underruns();
        let s = &mut self.state;
        s[state::ACK] = f64::from(self.ack);
        s[state::PLAYING] = f64::from(u8::from(self.project.playing));
        s[state::POSITION_BEATS] = self.project.position_beats;
        s[state::MASTER_L] = f64::from(master.0);
        s[state::MASTER_R] = f64::from(master.1);
        s[state::TRACKS] = tracks as f64;
        s[state::FRAMES] = self.frames as f64;
        s[state::UNDERRUNS] = underruns as f64;
        for (i, (l, r)) in peaks.into_iter().enumerate() {
            s[state::PEAKS + 2 * i] = f64::from(l);
            s[state::PEAKS + 2 * i + 1] = f64::from(r);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::link::{Link, Out};
    use super::*;

    /// An interface and a worklet in one test: what one says, the other hears.
    struct Pair {
        link: Link,
        player: Player,
        project: Project,
        now: f64,
    }

    impl Pair {
        fn new(project: Project) -> Self {
            Self {
                link: Link::default(),
                player: Player::new(48_000).unwrap(),
                project,
                now: 0.0,
            }
        }

        /// One frame of the interface, then `blocks` of audio. Returns the left channel.
        fn run(&mut self, blocks: usize) -> Vec<f32> {
            self.now += 0.05;
            for out in self
                .link
                .outgoing(&self.project, self.now, prowave_engine::memfs::get)
            {
                match out {
                    Out::Media(path, bytes) => prowave_engine::memfs::insert(path, bytes),
                    Out::Message(json) => self.player.handle(&json).unwrap(),
                }
            }
            let mut left = Vec::new();
            for _ in 0..blocks {
                self.player.render();
                left.extend_from_slice(&self.player.left);
            }
            self.link.incoming(&mut self.project, &self.player.state);
            left
        }
    }

    /// Lets the instruments arrive: on the desktop they are made on threads of their own
    /// (in a browser, at once).
    fn settle(pair: &mut Pair) {
        for _ in 0..200 {
            pair.run(6);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn the_demo_project_sent_to_the_worklet_plays_and_reports_its_position() {
        let mut pair = Pair::new(Project::demo());
        settle(&mut pair);
        assert!(peak(&pair.run(8)) < 0.001, "nothing plays before Play");
        let start = pair.project.position_beats;
        pair.project.playing = true;
        let heard = pair.run(750);
        assert!(peak(&heard) > 0.05, "peak {}", peak(&heard));
        // 750 blocks are 2 s; the playhead follows at the project's tempo (up to 16 ms late).
        let expected = start + 2.0 * f64::from(pair.project.tempo) / 60.0;
        let position = pair.project.position_beats;
        assert!(
            (position - expected).abs() < 0.1,
            "{position} vs {expected}"
        );
        let (tracks, master) = Link::meters(&pair.player.state, pair.project.tracks.len());
        assert!(master.0 > 0.0 && tracks.iter().any(|t| t.0 > 0.0));

        // A seek is taken, and playing goes on from there.
        pair.project.position_beats = 32.0;
        pair.run(75);
        let position = pair.project.position_beats;
        assert!((32.0..33.0).contains(&position), "{position}");

        pair.project.playing = false;
        pair.run(400);
        let stopped = pair.project.position_beats;
        assert!(peak(&pair.run(8)) < 0.01);
        assert_eq!(pair.project.position_beats, stopped);
    }

    #[test]
    fn mixer_changes_reach_the_sound() {
        let mut pair = Pair::new(Project::demo());
        settle(&mut pair);
        pair.project.playing = true;
        assert!(peak(&pair.run(750)) > 0.05);
        for t in &mut pair.project.tracks {
            t.mute = true;
        }
        pair.run(400);
        assert!(peak(&pair.run(100)) < 0.001, "all tracks are muted");
    }

    #[test]
    fn audio_dropped_into_the_page_is_heard_in_the_worklet() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("tone.wav");
        let samples: Vec<f32> = (0..96_000)
            .flat_map(|n| {
                let s = 0.5 * (std::f32::consts::TAU * 440.0 * n as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        prowave_engine::write_wav(&wav, &samples, 48_000).unwrap();
        let held = PathBuf::from("/web/imports/player-test/tone.wav");
        prowave_engine::memfs::insert(held.clone(), std::fs::read(&wav).unwrap());
        let mut project = Project::empty();
        crate::import::import_audio(&mut project, &held, &Waker::default()).unwrap();
        let mut pair = Pair::new(project);
        pair.run(32);
        pair.project.playing = true;
        pair.run(16);
        let heard = pair.run(375);
        // One second of 440 Hz.
        let rising = heard
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!((rising as i64 - 440).abs() <= 1, "{rising} Hz");
        assert!(peak(&heard) > 0.2);
        prowave_engine::memfs::remove(&held);
    }

    #[test]
    fn a_note_played_in_the_page_is_heard() {
        let mut pair = Pair::new(Project::empty());
        settle(&mut pair);
        assert!(peak(&pair.run(8)) < 0.001);
        let on = crate::piano_roll::Audition::On {
            pitch: 60,
            vel: 100,
            track: 0,
        };
        let json = serde_json::to_string(&ToWorklet::audition(&on)).unwrap();
        pair.player.handle(&json).unwrap();
        assert!(peak(&pair.run(150)) > 0.01);
    }

    #[test]
    fn junk_from_the_page_is_an_error_not_a_crash() {
        let mut player = Player::new(44_100).unwrap();
        assert!(player.handle("{").is_err());
        assert!(player.handle(r#"{"type":"launch"}"#).is_err());
        assert!(player
            .handle(r#"{"type":"note_on","pitch":200,"vel":200,"track":60000}"#)
            .is_ok());
        player.render();
    }
}
