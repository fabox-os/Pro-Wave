//! Importing a Logic Pro project (`.logicx`): its channel strips become tracks, its Audio Units
//! become hosted plug-ins with the settings the project saved, its MIDI notes are placed as the
//! piano roll showed them, and its audio files come in on tracks of their own.
//!
//! File > Import > Other Projects… adds the project's tracks to the open project, and File >
//! Open or a dropped bundle makes a new project from it. The reading is done by
//! `prowave-logicx-import`; this module only maps what the reader gives onto the app's model.
//! Whatever the reader cannot decode yet is an empty field, so it is left out here and picked up
//! as soon as the reader fills it in. The report lists what was not read.
//!
//! Plug-ins are found by their format and id, as `hosted_plugins::find` does for a project file. One
//! that is not installed keeps its slot and its saved state, and passes the sound through until
//! it is installed (see `plugins::missing`). Stock Logic plug-ins are not hosted: a name Pro Wave
//! has an effect for gives that effect with its default settings, and the rest are listed in the
//! report. The report window says what was carried over and what was not.

mod audio;
mod inserts;

use crate::hosted_plugins::{self, find as find_plugin, Format, PluginInfo};
use crate::i18n::{tr, trf};
use crate::model::{
    Insert, Note, Project, Region, RegionParams, Track, TrackKind, MAX_BPM, MIN_BPM,
};
use crate::waker::Waker;
use prowave_engine::{AudioFile, FxKind};
use prowave_logicx_import as logic;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use audio::*;
use inserts::*;

/// The shortest region, in bars.
const MIN_BARS: f64 = 1.0 / 16.0;

/// The Audio Unit types that are instruments or MIDI processors. Pro Wave hosts effects only, so
/// these are not carried over.
const AU_INSTRUMENT: [[u8; 4]; 2] = [*b"aumu", *b"aumi"];

/// What an import did, for the Logic Pro Import window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The tracks made.
    pub tracks: usize,
    /// The Audio Units imported with the settings the project saved.
    pub with_settings: usize,
    /// The Audio Units that are not installed on this computer, as (name, vendor).
    pub missing: Vec<(String, String)>,
    /// The stock Logic plug-ins whose settings are not carried over, by name. A plug-in Pro Wave
    /// has an effect for is listed too: it comes with that effect's default settings.
    pub stock: Vec<String>,
    /// Other things left out or changed, one sentence each.
    pub notes: Vec<String>,
}

/// What the reader did not give, so that the report says so once. Each flag is set from the
/// reader's own fields, so its note goes as soon as the reader fills the field in.
#[derive(Default)]
struct Unread {
    volumes: bool,
    mute_solo_bypass: bool,
    positions: bool,
}

/// Whether `path` is a Logic Pro project bundle, by its extension.
pub fn is_bundle(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("logicx"))
}

/// Adds the tracks of the Logic Pro project at `path` to `p` and returns what was done. The
/// project's tempo and time signature are taken when `p` has no regions yet, as a Standard MIDI
/// File import does; otherwise they stay, and the report says so. Errors when the project does
/// not read or has no track Pro Wave can use, and then `p` is not changed.
pub fn import_into(p: &mut Project, path: &Path, waker: &Waker) -> Result<Report, String> {
    let full = read(path)?;
    let media = media_dir(path);
    let mut report = map_into(p, &full, media.as_deref(), waker, &hosted_plugins::find);
    // A plug-in is looked up in the catalog as it is at this moment: while the scan runs, one
    // that is installed may not be in it yet.
    if hosted_plugins::scan_status() != hosted_plugins::Scan::Done && !report.missing.is_empty() {
        report.notes.push(
            tr("The plug-in scan has not finished, so a plug-in shown as not found may still be found.")
                .to_string(),
        );
    }
    Ok(report)
}

/// A new project made from the Logic Pro project at `path`. It has no file yet, so Save asks
/// where to put it: the bundle itself is never written.
pub fn new_project(path: &Path, waker: &Waker) -> Result<(Project, Report), String> {
    let full = read(path)?;
    let mut p = Project::empty();
    p.tracks.clear();
    p.selected_track = 0;
    p.name = full.info.name.clone();
    let media = media_dir(path);
    let report = map_into(&mut p, &full, media.as_deref(), waker, &find_plugin);
    Ok((p, report))
}

/// Reads the bundle, and refuses it before anything is changed when it holds no track to import.
fn read(path: &Path) -> Result<logic::FullProject, String> {
    let full = logic::read_full(path).map_err(|e| e.to_string())?;
    check_resolution(full.ticks_per_quarter)?;
    if !full.tracks.iter().any(importable) {
        return Err(tr("the Logic Pro project has no track Pro Wave can import").to_string());
    }
    Ok(full)
}

/// Refuses a project whose note times have no resolution: every position is a tick count
/// divided by the ticks per quarter note, which must not be zero.
fn check_resolution(ticks_per_quarter: u32) -> Result<(), String> {
    if ticks_per_quarter == 0 {
        return Err(tr(
            "the Logic Pro project's note times have no resolution, so its notes cannot be placed",
        )
        .to_string());
    }
    Ok(())
}

/// The `Media` folder of the bundle `path` names (the bundle itself, or the one bundle inside a
/// folder). The reader names audio files relative to it, as `Audio Files/Take 1.wav`. `None` when
/// there is no bundle to look in.
fn media_dir(path: &Path) -> Option<PathBuf> {
    let bundle = if path.join("Alternatives").is_dir() {
        path.to_path_buf()
    } else {
        std::fs::read_dir(path)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| is_bundle(candidate) && candidate.join("Alternatives").is_dir())?
    };
    Some(bundle.join("Media"))
}

/// Whether a channel strip becomes a track: an active instrument, audio or aux strip. Masters,
/// outputs, inputs, busses and the unused default strips do not.
fn importable(track: &logic::Track) -> bool {
    track.active
        && matches!(
            track.kind,
            logic::TrackKind::Instrument | logic::TrackKind::Audio | logic::TrackKind::Aux
        )
}

/// The app's track kind for a strip of the project, if it becomes a track.
fn track_kind(kind: logic::TrackKind) -> Option<TrackKind> {
    match kind {
        logic::TrackKind::Instrument => Some(TrackKind::Instrument),
        logic::TrackKind::Audio => Some(TrackKind::Audio),
        logic::TrackKind::Aux => Some(TrackKind::Aux),
        _ => None,
    }
}

/// Looks up an installed plug-in by format and id (`hosted_plugins::find` in the app, a fake catalog
/// in the tests).
type Lookup<'a> = &'a dyn Fn(Format, &str) -> Option<PluginInfo>;

/// The mapping itself: the tempo and signature, then every importable strip as a track with its
/// plug-ins and regions, appended to `p`. An audio region goes on the track that owns it. An
/// audio file that no imported track plays gets a track of its own, once per file.
fn map_into(
    p: &mut Project,
    full: &logic::FullProject,
    media: Option<&Path>,
    waker: &Waker,
    lookup: Lookup<'_>,
) -> Report {
    let mut report = Report::default();
    if p.tracks.iter().any(|t| !t.regions.is_empty()) {
        report.notes.push(
            tr("The project keeps its tempo and time signature, as it already has regions.")
                .to_string(),
        );
    } else {
        apply_timing(p, &full.info);
    }
    let tpq = full.ticks_per_quarter;
    let mut unread = Unread::default();
    let mut regions_made = false;
    for record in full.audio_regions.iter().filter(|r| r.file.is_none()) {
        report.notes.push(trf(
            "The audio region {} names no file in the project, so it is skipped",
            &[&record.name],
        ));
    }
    // The audio regions that an imported track owns, and the files those tracks play.
    let mut owned: Vec<&logic::AudioRegion> = Vec::new();
    let mut played: Vec<String> = Vec::new();
    for strip in full.tracks.iter().filter(|t| importable(t)) {
        let Some(kind) = track_kind(strip.kind) else {
            continue;
        };
        if p.tracks.len() >= prowave_engine::MAX_TRACKS {
            report.notes.push(trf(
                "Only {} tracks fit in a Pro Wave project: the others are not imported",
                &[&prowave_engine::MAX_TRACKS],
            ));
            break;
        }
        let mut track = Track::new(strip.name.clone(), kind);
        match strip.volume_db.filter(|v| v.is_finite()) {
            Some(db) => track.volume_db = db.clamp(-60.0, 6.0),
            None => unread.volumes = true,
        }
        if let Some(pan) = strip.pan.filter(|v| v.is_finite()) {
            // Logic's pan runs from -64 (hard left) to +63 (hard right), Pro Wave's from -1 to 1.
            track.pan = (pan / 64.0).clamp(-1.0, 1.0);
        }
        match strip.mute {
            Some(mute) => track.mute = mute,
            None => unread.mute_solo_bypass = true,
        }
        match strip.solo {
            Some(solo) => track.solo = solo,
            None => unread.mute_solo_bypass = true,
        }
        track.inserts = inserts_of(strip, &mut report, lookup, &mut unread);
        if !strip.instrument_files.is_empty() {
            report.notes.push(trf(
                "{}: the sampler's instrument files ({}) are not carried over",
                &[&strip.name, &strip.instrument_files.join(", ")],
            ));
        }
        if kind == TrackKind::Instrument {
            track.regions = midi_regions(p, strip, tpq, &mut unread);
        }
        for record in &strip.audio_regions {
            owned.push(record);
            let Some(rel) = record.file.as_deref() else {
                continue;
            };
            let Some(audio) = open_audio(rel, media, &mut report) else {
                continue;
            };
            track
                .regions
                .push(audio_region_of(p, record, audio, tpq, waker, &mut unread));
            played.push(rel.to_string());
        }
        regions_made |= !track.regions.is_empty();
        p.tracks.push(track);
        report.tracks += 1;
    }
    // The audio regions whose owner is not an imported track: placed ones get a track per file,
    // and an unplaced one is left out, because the project does not play it.
    for record in full.audio_regions.iter().filter(|r| r.file.is_some()) {
        if owned.contains(&record) {
            continue;
        }
        let Some(file) = record.file.as_deref() else {
            continue;
        };
        if record.start_tick.is_none() {
            report.notes.push(trf(
                "The audio region {} is not placed in the project, so it is skipped",
                &[&record.name],
            ));
            continue;
        }
        if played.iter().any(|f| f == file) {
            continue;
        }
        if p.tracks.len() >= prowave_engine::MAX_TRACKS {
            break;
        }
        if let Some(track) = audio_track(p, record, file, tpq, media, waker, &mut report) {
            played.push(file.to_string());
            regions_made = true;
            p.tracks.push(track);
            report.tracks += 1;
        }
    }
    if unread.volumes {
        report.notes.push(
            tr("The volumes were not read from the Logic Pro project, so the tracks stay at 0 dB")
                .to_string(),
        );
    }
    if unread.mute_solo_bypass {
        report.notes.push(
            tr("Mute, solo and plug-in bypass were not read from the Logic Pro project, so they are all off")
                .to_string(),
        );
    }
    if regions_made && unread.positions {
        report.notes.push(
            tr("The positions of the regions were not read from the Logic Pro project, so each one starts at bar 1")
                .to_string(),
        );
    }
    if report.tracks > 0 {
        p.selected_track = p.tracks.len() - 1;
        p.song_rev += 1;
    }
    report
}

/// Takes the tempo and time signature of the project, as Logic saved them. The tempo changes of
/// the project are not read yet, so the tempo is the one at its start.
fn apply_timing(p: &mut Project, info: &logic::Project) {
    if info.tempo.is_finite() {
        p.tempo = (info.tempo as f32).clamp(MIN_BPM, MAX_BPM);
    }
    p.tempo_changes.clear();
    p.tempo_ramp = false;
    p.sig_changes.clear();
    if let Some(sig) = info.time_signature.as_deref().and_then(parse_signature) {
        p.sig = sig;
    }
}

/// A signature such as `3/4`, when its numerator and denominator are ones Pro Wave has.
fn parse_signature(text: &str) -> Option<(u8, u8)> {
    let (num, den) = text.trim().split_once('/')?;
    let num: u8 = num.trim().parse().ok()?;
    let den: u8 = den.trim().parse().ok()?;
    ((1..=99).contains(&num) && matches!(den, 1 | 2 | 4 | 8 | 16 | 32)).then_some((num, den))
}

/// The MIDI regions of a strip as Pro Wave regions. A note's start is in ticks from the start of
/// its region, as the reader gives it, so it lands where the piano roll showed it. A region the
/// reader did not place starts at bar 1 and covers its notes, whole bars.
fn midi_regions(p: &Project, strip: &logic::Track, tpq: u32, unread: &mut Unread) -> Vec<Region> {
    strip
        .midi_regions
        .iter()
        .map(|region| {
            if region.start_tick.is_none() {
                unread.positions = true;
            }
            let mut notes: Vec<Note> = region
                .notes
                .iter()
                .map(|n| Note {
                    start: beats_of(n.start_tick, tpq) as f32,
                    // A zero-length note is one tick long, so that it still shows.
                    len: beats_of(n.length_ticks, tpq).max(1.0 / f64::from(tpq)) as f32,
                    pitch: n.pitch.min(127),
                    vel: n.velocity.clamp(1, 127),
                    ..Default::default()
                })
                .collect();
            notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
            let notes_end = region
                .notes
                .iter()
                .map(|n| beats_of(n.start_tick + n.length_ticks, tpq))
                .fold(0.0, f64::max);
            let bars = p.beats_to_bar(notes_end).ceil().max(1.0);
            let start = region.start_tick.map_or(0.0, |t| beats_of(t, tpq));
            let length = region
                .length_ticks
                .map_or(p.bar_to_beats(bars), |t| beats_of(t, tpq));
            let (start_bar, len_bars) = region_bars(p, start, length);
            Region {
                name: region
                    .name
                    .clone()
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| strip.name.clone()),
                start_bar,
                len_bars,
                notes,
                controls: Vec::new(),
                folder: None,
                audio: None,
                params: RegionParams::default(),
                generated: None,
                aria: None,
                ..Default::default()
            }
        })
        .collect()
}

/// Quarter notes for a time in ticks, at the reader's ticks per quarter note.
fn beats_of(ticks: u64, ticks_per_quarter: u32) -> f64 {
    ticks as f64 / f64::from(ticks_per_quarter)
}

/// The bar (from 1) and length in bars of a region that starts `start` quarter notes into the
/// project and lasts `length` quarter notes. A region is at least one sixteenth of a bar long.
fn region_bars(p: &Project, start: f64, length: f64) -> (f32, f32) {
    let first = p.beats_to_bar(start);
    let last = p.beats_to_bar(start + length);
    ((first + 1.0) as f32, (last - first).max(MIN_BARS) as f32)
}

#[cfg(test)]
mod tests;
