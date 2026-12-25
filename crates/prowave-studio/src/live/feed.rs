//! Keeps the engine's launcher in step with the grid: once a frame it sends the clicks, the
//! loops that changed and the pads.
use super::cell;
use super::clips;
use super::clips::AudioKey;
use super::control::Row;
use super::LiveCell;
use super::Mode;
use crate::i18n::trf;
pub use crate::model::Project;
use prowave_engine::live::Clip;
use prowave_engine::live::Content;
use prowave_engine::live::Remix;
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use super::control::Op;
use crate::ViewState;
use prowave_engine::live::Command as Live;
use prowave_engine::Command;
use prowave_engine::Engine;
type Frames = Arc<[[f32; 2]]>;

enum Audio {
    Reading(Receiver<Result<Frames, String>>),
    Ready(Frames),
    Failed,
}

/// What the engine has been sent, and the audio read for it.
#[derive(Default)]
pub struct Feed {
    audio: HashMap<AudioKey, Audio>,
    /// Per row, the signature of the loop sent to the engine.
    pub sent: HashMap<usize, u64>,
    pub remix: Remix,
}

/// A command for the engine that could be built; `Wait` asks to try again next frame.
pub enum Built {
    Clip(Box<Clip>, u64),
    Wait,
    Nothing,
}

impl Feed {
    /// The audio of `key`, starting to read it if it is new.
    pub fn audio(&mut self, key: &AudioKey, status: &mut Option<String>) -> Option<Option<Frames>> {
        let slot = self.audio.entry(key.clone()).or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let wanted = key.clone();
            let spawned = crate::host::Builder::new()
                .name("prowave-live".into())
                .spawn(move || {
                    let _ = tx.send(clips::read(&wanted));
                });
            match spawned {
                Ok(_) => Audio::Reading(rx),
                Err(_) => Audio::Failed,
            }
        });
        if let Audio::Reading(rx) = slot {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Ok(frames)) => *slot = Audio::Ready(frames),
                Ok(Err(e)) => {
                    *status = Some(trf("cannot play the loop: {}", &[&e]));
                    *slot = Audio::Failed;
                }
                Err(TryRecvError::Disconnected) => *slot = Audio::Failed,
            }
        }
        match slot {
            Audio::Ready(frames) => Some(Some(frames.clone())),
            _ => Some(None),
        }
    }

    pub fn clip(
        &mut self,
        p: &Project,
        row: usize,
        loop_cell: &LiveCell,
        status: &mut Option<String>,
    ) -> Built {
        let Some(track) = p.tracks.get(row) else {
            return Built::Nothing;
        };
        let notes = match clips::audio_key(loop_cell) {
            Some(_) => Vec::new(),
            None => clips::notes(track, loop_cell, &p.groove_templates),
        };
        let signature = clips::signature(loop_cell, &notes);
        let content = match clips::audio_key(loop_cell) {
            Some(key) => match self.audio(&key, status) {
                None => return Built::Wait,
                Some(None) => return Built::Nothing,
                Some(Some(frames)) => Content::Audio(frames),
            },
            None => Content::Midi(notes.into()),
        };
        let looping = loop_cell.mode != Mode::OneShot;
        Built::Clip(
            Box::new(Clip::new(content, loop_cell.beats, looping)),
            signature,
        )
    }
}

/// The signature of what `row` should be playing now.
pub fn wanted(p: &Project, row: usize, state: Row) -> Option<(u8, Option<u64>)> {
    let scene = match state.queued {
        Some(super::control::Queued::Start { scene, .. }) => scene,
        Some(super::control::Queued::Stop { .. }) | None => state.playing?.0,
    };
    let signature = cell(p, row, scene).map(|c| {
        let notes = match (clips::audio_key(c), p.tracks.get(row)) {
            (None, Some(track)) => clips::notes(track, c, &p.groove_templates),
            _ => Vec::new(),
        };
        clips::signature(c, &notes)
    });
    Some((scene, signature))
}

/// Once per frame.
pub fn drive(p: &mut Project, s: &mut ViewState, engine: Option<&mut Engine>) {
    let live = &mut s.live;
    live.advance(p);
    super::record::follow(p, live);
    let Some(engine) = engine else {
        live.ops.clear();
        return;
    };
    // Cells are read as soon as they are there, so that a click starts them on time.
    if live.open {
        let keys: Vec<AudioKey> = p
            .tracks
            .iter()
            .flat_map(|t| t.live.iter().flatten())
            .filter_map(|c| clips::audio_key(c))
            .collect();
        for key in keys {
            live.feed.audio(&key, &mut s.status);
        }
    }

    // The clicks, in order; a launch whose audio is still being read holds back the rest.
    while let Some(&op) = live.ops.first() {
        let command = match op {
            Op::Stop { row, at } => Live::Stop {
                row: row as u16,
                at,
            },
            Op::Release { row } => {
                live.feed.sent.remove(&row);
                Live::Release { row: row as u16 }
            }
            Op::Launch { row, scene, at } => {
                let Some(loop_cell) = cell(p, row, scene) else {
                    live.ops.remove(0);
                    continue;
                };
                match live.feed.clip(p, row, loop_cell, &mut s.status) {
                    Built::Wait => break,
                    Built::Nothing => {
                        live.ops.remove(0);
                        continue;
                    }
                    Built::Clip(clip, signature) => {
                        live.feed.sent.insert(row, signature);
                        Live::Launch {
                            row: row as u16,
                            at,
                            clip,
                        }
                    }
                }
            }
        };
        if !engine.send(Command::Live(command)) {
            break;
        }
        live.ops.remove(0);
    }

    // Loops edited, cleared or moved while they play.
    if live.ops.is_empty() {
        for row in 0..live.rows.len() {
            let state = live.rows[row];
            if !state.owned {
                continue;
            }
            let Some((scene, signature)) = wanted(p, row, state) else {
                continue;
            };
            let Some(signature) = signature else {
                // The cell is gone: the track goes back to its regions.
                if engine.send(Command::Live(Live::Release { row: row as u16 })) {
                    live.rows[row] = Row::default();
                    live.feed.sent.remove(&row);
                }
                continue;
            };
            if live
                .feed
                .sent
                .get(&row)
                .is_some_and(|sent| *sent != signature)
            {
                if let Some(loop_cell) = cell(p, row, scene) {
                    if let Built::Clip(clip, signature) =
                        live.feed.clip(p, row, loop_cell, &mut s.status)
                    {
                        let row_id = row as u16;
                        if engine.send(Command::Live(Live::Swap { row: row_id, clip })) {
                            live.feed.sent.insert(row, signature);
                        }
                    }
                }
            }
        }
    }

    if live.remix != live.feed.remix && engine.send(Command::Live(Live::Remix(live.remix))) {
        live.feed.remix = live.remix;
    }
}
