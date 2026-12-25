//! Projects and files that the tests of this crate and of the ones built on it start from.
use crate::model::{EPianoUse, Insert, Project, SendSlot, TrackKind};
use crate::smart_targets::Scope;
use prowave_engine::FxKind;

/// A project with an Electric Piano track that has effects and a send.
pub fn piano() -> (Project, Scope) {
    let mut p = Project::demo();
    let t = p.add_track(TrackKind::Instrument);
    p.tracks[t].epiano = Some(EPianoUse::default());
    p.tracks[t].inserts = vec![Insert::new(FxKind::Compressor), Insert::new(FxKind::Reverb)];
    p.tracks[t].sends = vec![SendSlot {
        bus: Some(1),
        level: 0.5,
        pre: false,
        tap: Default::default(),
    }];
    (p, Scope::Track(t))
}

/// 0.5 s, mono, 16-bit, 44.1 kHz silence.
pub fn write_wav(path: &std::path::Path) {
    let n = 22_050u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n * 2).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&44_100u32.to_le_bytes());
    b.extend_from_slice(&88_200u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(n * 2).to_le_bytes());
    b.resize(b.len() + (n * 2) as usize, 0);
    std::fs::write(path, b).unwrap_or_else(|e| panic!("{e}"));
}
