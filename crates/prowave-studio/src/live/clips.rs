//! What a cell sounds like, made ready for the engine: its notes as the track plays them, or the
//! part of its audio file it plays (read off the UI thread).
use super::LiveCell;
use crate::model::Track;
use prowave_engine::live::Note;
use std::hash::Hash;
use std::hash::Hasher;
use std::path::PathBuf;
use std::sync::Arc;

/// What tells one loop's audio from another's.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AudioKey {
    path: PathBuf,
    start: u64,
    frames: u64,
    gain_bits: u32,
    reverse: bool,
}

/// The audio a cell plays; `None` for a cell of notes.
pub fn audio_key(cell: &LiveCell) -> Option<AudioKey> {
    let audio = cell.region.audio.as_ref()?;
    let (start, frames) = audio.part();
    Some(AudioKey {
        path: audio.file.path.clone(),
        start,
        frames,
        gain_bits: cell.region.params.gain_db.to_bits(),
        reverse: cell.region.params.reverse,
    })
}

/// Reads the frames of `key`. Call it off the UI thread.
pub fn read(key: &AudioKey) -> Result<Arc<[[f32; 2]]>, String> {
    let sample = prowave_engine::sample_file::read_sample(&key.path)?;
    let start = (key.start as usize).min(sample.frames.len());
    let len = (key.frames as usize).min(sample.frames.len() - start);
    let gain = 10f32.powf(f32::from_bits(key.gain_bits) / 20.0);
    let gain = if gain.is_finite() { gain } else { 1.0 };
    let mut frames: Vec<[f32; 2]> = sample.frames[start..start + len]
        .iter()
        .map(|f| [f[0] * gain, f[1] * gain])
        .collect();
    if key.reverse {
        frames.reverse();
    }
    Ok(frames.into())
}

/// The notes a cell of `track` plays, in beats from the start of the loop: the region's
/// settings and the track's MIDI FX applied, as in the Tracks area.
pub fn notes(track: &Track, cell: &LiveCell, grooves: &[crate::groove::Saved]) -> Vec<Note> {
    let mut events = crate::engine_sync::region_notes(track, &cell.region, 0.0, 0, grooves);
    if track.midi_fx.iter().any(|s| s.on) {
        events = crate::midi_fx::apply(&track.midi_fx, events);
    }
    if cell.region.params.mute {
        events.clear();
    }
    events
        .iter()
        .map(|e| Note {
            start: e.start_beat,
            len: e.end_beat - e.start_beat,
            pitch: e.pitch,
            vel: e.vel,
        })
        .collect()
}

/// A number that changes when what the engine must play does.
pub fn signature(cell: &LiveCell, notes: &[Note]) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    cell.beats.to_bits().hash(&mut hash);
    (cell.mode == super::Mode::OneShot).hash(&mut hash);
    audio_key(cell).hash(&mut hash);
    for n in notes {
        (n.start.to_bits(), n.len.to_bits(), n.pitch, n.vel).hash(&mut hash);
    }
    hash.finish()
}
