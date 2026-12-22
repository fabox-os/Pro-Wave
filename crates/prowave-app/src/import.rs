//! Import audio files as new audio tracks (Logic Pro: File > Import > Audio File, or drag-and-drop).
use crate::model::{AudioRegion, Project, Region, RegionParams, Track, TrackKind, TrackParams};
use prowave_engine::{AudioError, AudioFile};
use std::path::Path;
use std::sync::{Arc, OnceLock};

const PEAK_BINS: usize = 4096;

pub fn is_audio_path(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "wav"
                | "wave"
                | "aif"
                | "aiff"
                | "aifc"
                | "flac"
                | "mp3"
                | "caf"
                | "ogg"
                | "oga"
                | "m4a"
                | "mp4"
        )
    })
}

/// Wraps an audio file as a region source and computes its waveform overview on a
/// background thread (the region shows a flat line until it is ready).
pub fn audio_region(file: AudioFile, ctx: &egui::Context) -> AudioRegion {
    let peaks = Arc::new(OnceLock::new());
    {
        let (file, peaks, ctx) = (file.clone(), peaks.clone(), ctx.clone());
        crate::host::overview(move || match file.peaks(PEAK_BINS) {
            Ok(v) => {
                let _ = peaks.set(v);
                ctx.request_repaint();
            }
            Err(e) => tracing::warn!("waveform overview failed for {}: {e}", file.path.display()),
        });
    }
    AudioRegion::whole(file, peaks)
}

/// A region that plays all of `file` from `start_bar`; its length follows the Tempo track.
pub fn region_at(
    p: &Project,
    file: AudioFile,
    start_bar: f32,
    name: String,
    ctx: &egui::Context,
) -> Region {
    let from = f64::from(start_bar - 1.0);
    let end = p
        .tempo_map()
        .advance(p.bar_to_beats(from), file.duration_secs());
    Region {
        name,
        start_bar,
        len_bars: (p.beats_to_bar(end) - from) as f32,
        notes: vec![],
        controls: Vec::new(),
        folder: None,
        generated: None,
        aria: None,
        auto: Default::default(),
        audio: Some(audio_region(file, ctx)),
        params: RegionParams::default(),
        extra: Default::default(),
    }
}

/// Adds a new audio track with one region starting at the bar under the playhead.
pub fn import_audio(p: &mut Project, path: &Path, ctx: &egui::Context) -> Result<(), AudioError> {
    let file = AudioFile::open(path)?;
    let start_bar = p.beats_to_bar(p.position_beats).floor() as f32 + 1.0;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Audio")
        .to_string();

    p.tracks.push(Track {
        name: name.clone(),
        kind: TrackKind::Audio,
        color: egui::Color32::from_rgb(0x3f, 0x5f, 0xc0),
        mute: false,
        solo: false,
        rec: false,
        monitor: false,
        input: prowave_engine::InputSource::Mono(0),
        output: 0,
        aux_bus: 0,
        volume_db: 0.0,
        pan: 0.0,
        inserts: vec![],
        instrument: None,
        no_instrument: false,
        regions: vec![region_at(p, file, start_bar, name, ctx)],
        live: Vec::new(),
        params: TrackParams::default(),
        category: None,
        sends: Vec::new(),
        auto: crate::model::Automation::default(),
        group: None,
        height: 1.0,
        indent: 0,
        folded: false,
        vca: None,
        midi_port: None,
        midi_in_port: None,
        soundfont: None,
        sampler: None,
        epiano: None,
        deepwater: None,
        synth: None,
        drums: None,
        acoustic: None,
        hosted_instrument: 0,
        hosted_outputs: Vec::new(),
        icon: None,
        midi_channel: 1,
        stereo_width: None,
        midi_program: None,
        midi_bank: None,
        midi_fx: Vec::new(),
        summing_stack: false,
        pad: None,
        smart: None,
        extra: Default::default(),
    });
    p.selected_track = p.tracks.len() - 1;
    p.song_rev += 1;
    Ok(())
}
