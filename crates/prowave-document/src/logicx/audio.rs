//! The audio files of a Logic project and the regions that play them.
use super::*;

/// Opens the audio file `rel` (relative to the bundle's `Media` folder). A file that is missing,
/// outside `Media` or unreadable is left out, with a note.
pub(super) fn open_audio(
    rel: &str,
    media: Option<&Path>,
    report: &mut Report,
) -> Option<AudioFile> {
    let Some(file) = media.and_then(|dir| safe_media_file(dir, rel)) else {
        report.notes.push(trf(
            "The audio file {} is not in Media, so it is skipped",
            &[&rel],
        ));
        return None;
    };
    match AudioFile::open(&file) {
        Ok(audio) => Some(audio),
        Err(e) => {
            report.notes.push(trf("cannot read {}: {}", &[&rel, &e]));
            None
        }
    }
}

/// The audio region of `record` on the track that owns it. Its start is the reader's start, or
/// bar 1 when the reader did not place it. Its length is the reader's length in ticks, or the
/// length in frames of the record at the file's sample rate, or the whole file.
pub(super) fn audio_region_of(
    p: &Project,
    record: &logic::AudioRegion,
    audio: AudioFile,
    tpq: u32,
    waker: &Waker,
    unread: &mut Unread,
) -> Region {
    if record.start_tick.is_none() {
        unread.positions = true;
    }
    let start = record.start_tick.map_or(0.0, |t| beats_of(t, tpq));
    let length = match record.length_ticks {
        Some(ticks) => beats_of(ticks, tpq),
        None => {
            let seconds = record.length_frames.map_or_else(
                || audio.duration_secs(),
                |frames| f64::from(frames) / f64::from(audio.sample_rate.max(1)),
            );
            p.tempo_map().advance(start, seconds) - start
        }
    };
    let (start_bar, len_bars) = region_bars(p, start, length);
    Region {
        name: record.name.clone(),
        start_bar,
        len_bars,
        notes: Vec::new(),
        controls: Vec::new(),
        folder: None,
        audio: Some(crate::import::audio_region(audio, waker)),
        params: RegionParams::default(),
        generated: None,
        aria: None,
        ..Default::default()
    }
}

/// The track for an audio file that no imported track plays: a new audio track named after the
/// file, with the region the reader placed. The report says why it is on a track of its own.
pub(super) fn audio_track(
    p: &Project,
    record: &logic::AudioRegion,
    file: &str,
    tpq: u32,
    media: Option<&Path>,
    waker: &Waker,
    report: &mut Report,
) -> Option<Track> {
    let audio = open_audio(file, media, report)?;
    report.notes.push(trf(
        "The audio file {} plays on no track that is imported, so it is on a track of its own",
        &[&file],
    ));
    let name = file_stem(file);
    let mut track = Track::new(name, TrackKind::Audio);
    // Only a record the reader placed gets here (see `map_into`), so no position is unread.
    let mut placed = Unread::default();
    track.regions = vec![audio_region_of(p, record, audio, tpq, waker, &mut placed)];
    Some(track)
}

/// The name of an audio file without its folder and extension (`Audio Files/Inst 1_bip.wav`
/// is `Inst 1_bip`).
pub(super) fn file_stem(rel: &str) -> String {
    Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(rel)
        .to_string()
}

/// The file `rel` names inside `dir`, when it is a plain relative path that stays inside `dir`
/// (a project from elsewhere must not point the import at other files).
pub(super) fn safe_media_file(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let root = std::fs::canonicalize(dir).ok()?;
    let target = std::fs::canonicalize(dir.join(rel)).ok()?;
    target.starts_with(&root).then_some(target)
}
