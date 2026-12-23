//! Converts the app's project model to and from the `.prowave` document (`prowave-project`).
//!
//! Audio regions point at files on disk; saving copies each distinct file into the archive
//! (`media/…`) and loading extracts them into a per-project folder under the temp directory,
//! where the disk-streaming engine reads them.
mod automation_doc;
mod extras_io;
pub mod generated;
mod media;
mod read;
mod read_values;
mod write;

use crate::arrangement::{Section, MAX_SECTIONS};
use crate::chords::{Chord, Quality, MAX_CHORDS};
use crate::import::audio_region;
use crate::instruments::pad_docs;
use crate::library::CATEGORIES;
use crate::model::{
    CompSegment, Control, Generator, HeaderPart, Marker, Project, Region, RegionParams, SendSlot,
    SigChange, Take, TakeFolder, TempoPoint, Track, TrackKind, TrackParams, DEFAULT_CLICK_DB,
    MAX_COUNT_IN_BARS, MAX_REGION_GAIN, MAX_TUNING_HZ, MIN_CLICK_DB, MIN_REGION_GAIN,
    MIN_TUNING_HZ,
};
use crate::rgb::Rgb;
use crate::waker::Waker;
use automation_doc::automation_from_doc;
use generated::{drummer_to_doc, generated_from_doc, pattern_to_doc};
use prowave_engine::InputSource;
use prowave_engine::{AudioFile, FadeCurve, SmpteRate};
use prowave_project::{
    ChordDoc, CompDoc, ControlDoc, MarkerDoc, MediaFile, MidiFxDoc, ProjectDoc, RegionDoc,
    SectionDoc, SigChangeDoc, TakeDoc, TempoChangeDoc, TrackDoc, TrackKindDoc,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use media::*;
use read::*;
pub use read_values::*;
pub use write::*;

/// The longest note a project keeps, in characters.
pub const MAX_NOTES: usize = 100_000;

/// The document for `p` plus the media files to embed (each distinct audio file once).
pub fn to_doc(p: &Project) -> (ProjectDoc, Vec<MediaFile>) {
    let mut media: Vec<MediaFile> = Vec::new();
    let mut by_source: HashMap<PathBuf, String> = HashMap::new();
    let mut doc = doc_of(p, &mut media, &mut by_source);
    // The alternatives share the media files.
    doc.alternatives = p
        .alternatives
        .slots
        .iter()
        .map(|slot| prowave_project::AlternativeDoc {
            name: slot.name.clone(),
            doc: slot.stored.as_ref().map(|other| {
                let mut kept = doc_of(other, &mut media, &mut by_source);
                kept.name = p.name.clone();
                Box::new(kept)
            }),
        })
        .collect();
    crate::project_assets::embed(&mut doc, &mut media, &media_root());
    (doc, media)
}

/// One track's strip as a file keeps it (for a Library patch); audio regions are left out.
pub fn track_doc(t: &crate::model::Track) -> TrackDoc {
    let mut p = Project::empty();
    let mut strip = t.clone();
    strip.regions.clear();
    p.tracks = vec![strip];
    let doc = doc_of(&p, &mut Vec::new(), &mut HashMap::new());
    doc.tracks.into_iter().next().unwrap_or_default()
}

pub fn from_doc(doc: &ProjectDoc, media_dir: &Path, waker: &Waker) -> (Project, Vec<String>) {
    from_doc_by(doc, &|zip_path| media_dir.join(zip_path), waker)
}

/// [`from_doc`] with `resolve` telling where each of the document's media paths (`media/…`) is on
/// disk: the recovery copies keep their audio where it is instead of in a folder of its own.
pub fn from_doc_by(
    doc: &ProjectDoc,
    resolve: &dyn Fn(&str) -> PathBuf,
    waker: &Waker,
) -> (Project, Vec<String>) {
    // Consolidated assets are inside the project file.
    let doc = &crate::project_assets::resolve(doc, resolve);
    let (mut p, mut warnings) = project_of(doc, resolve, waker);
    crate::loops::shift_notes(&mut p);
    let slots = doc
        .alternatives
        .iter()
        .take(crate::alternatives::MAX_ALTERNATIVES)
        .map(|a| crate::alternatives::Slot {
            name: a.name.chars().take(100).collect(),
            stored: a.doc.as_ref().map(|d| {
                // An alternative's own list is ignored: there is one list.
                let (mut other, missing) = project_of(d, resolve, waker);
                crate::loops::shift_notes(&mut other);
                other.name.clone_from(&p.name);
                warnings.extend(missing);
                std::sync::Arc::new(other)
            }),
        })
        .collect();
    p.alternatives = crate::alternatives::Alternatives::from_slots(slots);
    let mut seen = std::collections::HashSet::new();
    warnings.retain(|w| seen.insert(w.clone()));
    (p, warnings)
}

/// Saves `p` to `path` (adds the `.prowave` extension if missing). Returns the final path.
pub fn save_project(p: &Project, path: &Path) -> Result<PathBuf, prowave_project::ProjectError> {
    let mut path = path.to_path_buf();
    if path.extension().and_then(|e| e.to_str()) != Some(prowave_project::EXTENSION) {
        path.set_extension(prowave_project::EXTENSION);
    }
    let (doc, media) = to_doc(p);
    prowave_project::save(&path, &doc, &media)?;
    Ok(path)
}

/// Opens a project file; returns the project and warnings about media that could not be read.
pub fn open_project(
    path: &Path,
    waker: &Waker,
) -> Result<(Project, Vec<String>), prowave_project::ProjectError> {
    let media_dir = media_dir_for(path);
    let doc = prowave_project::load(path, &media_dir)?;
    let (mut p, warnings) = from_doc(&doc, &media_dir, waker);
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        p.name = stem.to_string();
    }
    Ok((p, warnings))
}

/// What gets saved, minus state that changes on its own (playhead, selected track), so that
/// playing or clicking around does not count as an unsaved change.
pub fn content(p: &Project) -> ProjectDoc {
    content_with_media(p).0
}

/// [`content`] and the audio files the document names.
pub fn content_with_media(p: &Project) -> (ProjectDoc, Vec<prowave_project::MediaFile>) {
    let (mut doc, media) = to_doc(p);
    doc.position_beats = 0.0;
    doc.selected_track = 0;
    (doc, media)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "project_io/stack_tests.rs"]
mod stack_io_tests;
