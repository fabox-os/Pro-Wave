//! Screensets, hidden and alternative tracks, Project Audio, the score's layout and signs and
//! the Audio File Editor's backups to and from the project file. A file is untrusted: numbers
//! are clamped, lists cut short and only the project's own media paths followed.
use super::generated::{pattern_from_doc, pattern_to_doc};
use crate::model::{
    Articulation, AudioBackup, Beaming, Enharmonic, Forced, Layout, Note, NoteScore, ProjectExtras,
    Region, RegionExtra, ScoreSign, SignKind, TrackAlternative, TrackExtra, DYNAMICS,
    MAX_SCREENSET, MAX_TRACK_ALTERNATIVES,
};
use crate::project_audio::{PoolFile, MAX_FILES, MAX_GROUPS};
use crate::score::page::ScoreSettings;
use prowave_project::{
    media_path, AudioBackupDoc, MediaFile, NoteDoc, NoteScoreDoc, PoolFileDoc, ProjectExtrasDoc,
    RegionDoc, RegionExtraDoc, ScoreLayoutDoc, ScoreSignDoc, ScreensetDoc, TrackAlternativeDoc,
    TrackExtraDoc,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The most signs a region keeps.
const MAX_SIGNS: usize = 512;
/// The longest name or score text, in characters.
const MAX_TEXT: usize = 200;
/// The longest region or beat a file may ask for.
const MAX_BEATS: f32 = 1_000_000.0;

fn text(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

fn beats(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, MAX_BEATS)
    } else {
        0.0
    }
}

/// The path of `source` inside the archive, adding it to `media` the first time.
pub(super) fn media_of(
    source: &Path,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> String {
    by_source
        .entry(source.to_path_buf())
        .or_insert_with(|| {
            let zip_path = media_path(media.len(), source);
            media.push(MediaFile {
                zip_path: zip_path.clone(),
                source: source.to_path_buf(),
            });
            zip_path
        })
        .clone()
}

fn resolved(media: &str, resolve: &dyn Fn(&str) -> PathBuf) -> Option<PathBuf> {
    prowave_project::is_media_path(media).then(|| resolve(media))
}

// ------------------------------------------------------------------------------ notes

fn forced_code(f: Forced) -> u8 {
    match f {
        Forced::Auto => 0,
        Forced::Up => 1,
        Forced::Down => 2,
    }
}

fn forced(code: u8) -> Forced {
    match code {
        1 => Forced::Up,
        2 => Forced::Down,
        _ => Forced::Auto,
    }
}

fn score_to_doc(s: NoteScore) -> Option<NoteScoreDoc> {
    (!s.is_default()).then(|| NoteScoreDoc {
        stem: forced_code(s.stem),
        tie: forced_code(s.tie),
        beam: match s.beam {
            Beaming::Default => 0,
            Beaming::Beamed => 1,
            Beaming::Unbeamed => 2,
        },
        spelling: match s.spelling {
            Enharmonic::Default => 0,
            Enharmonic::Sharp => 1,
            Enharmonic::Flat => 2,
        },
        syncopation: forced_code(s.syncopation),
        interpretation: forced_code(s.interpretation),
        finger: s.finger,
        dx: s.dx,
        dy: s.dy,
        stem_len: s.stem_len,
    })
}

fn score_from_doc(d: &NoteScoreDoc) -> NoteScore {
    NoteScore {
        stem: forced(d.stem),
        tie: forced(d.tie),
        beam: match d.beam {
            1 => Beaming::Beamed,
            2 => Beaming::Unbeamed,
            _ => Beaming::Default,
        },
        spelling: match d.spelling {
            1 => Enharmonic::Sharp,
            2 => Enharmonic::Flat,
            _ => Enharmonic::Default,
        },
        syncopation: forced(d.syncopation),
        interpretation: forced(d.interpretation),
        finger: d.finger.min(5),
        dx: d.dx,
        dy: d.dy,
        stem_len: d.stem_len,
    }
}

pub(super) fn note_to_doc(n: &Note) -> NoteDoc {
    NoteDoc {
        start: n.start,
        len: n.len,
        pitch: n.pitch,
        vel: n.vel,
        art: n.art,
        chan: n.chan,
        score: score_to_doc(n.score),
    }
}

pub(super) fn note_from_doc(n: &NoteDoc) -> Note {
    let len = if n.len.is_finite() { n.len } else { 0.25 };
    Note {
        start: beats(n.start),
        len: len.clamp(1.0 / 960.0, MAX_BEATS),
        pitch: n.pitch.min(127),
        vel: n.vel.clamp(1, 127),
        art: n.art.min(prowave_midi::MAX_ARTICULATION),
        chan: n.chan.min(15),
        score: n
            .score
            .as_ref()
            .map_or_else(NoteScore::default, score_from_doc),
    }
}

// ----------------------------------------------------------------------------- region

fn sign_to_doc(s: &ScoreSign) -> ScoreSignDoc {
    let (kind, dynamic, words) = match &s.kind {
        SignKind::Slur => ("slur", None, ""),
        SignKind::Crescendo => ("crescendo", None, ""),
        SignKind::Decrescendo => ("decrescendo", None, ""),
        SignKind::Dynamic(d) => ("dynamic", Some(*d), ""),
        SignKind::Text(t) => ("text", None, t.as_str()),
        SignKind::Articulation(a) => (articulation_name(*a), None, ""),
    };
    ScoreSignDoc {
        kind: kind.to_string(),
        dynamic,
        text: words.to_string(),
        beat: s.beat,
        len: s.len,
    }
}

const ARTICULATIONS: [(Articulation, &str); 5] = [
    (Articulation::Staccato, "staccato"),
    (Articulation::Accent, "accent"),
    (Articulation::Tenuto, "tenuto"),
    (Articulation::Marcato, "marcato"),
    (Articulation::Fermata, "fermata"),
];

fn articulation_name(a: Articulation) -> &'static str {
    ARTICULATIONS
        .iter()
        .find(|(x, _)| *x == a)
        .map_or("accent", |(_, n)| n)
}

fn sign_from_doc(d: &ScoreSignDoc) -> Option<ScoreSign> {
    let kind = match d.kind.as_str() {
        "slur" => SignKind::Slur,
        "crescendo" => SignKind::Crescendo,
        "decrescendo" => SignKind::Decrescendo,
        "dynamic" => SignKind::Dynamic(d.dynamic.unwrap_or(4).min(DYNAMICS.len() as u8 - 1)),
        "text" => SignKind::Text(text(&d.text)),
        other => SignKind::Articulation(ARTICULATIONS.iter().find(|(_, n)| *n == other)?.0),
    };
    Some(ScoreSign {
        kind,
        beat: beats(d.beat),
        len: beats(d.len),
    })
}

pub(super) fn region_to_doc(
    e: &RegionExtra,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> Option<RegionExtraDoc> {
    (*e != RegionExtra::default()).then(|| RegionExtraDoc {
        signs: e.signs.iter().map(sign_to_doc).collect(),
        recorded_bar: e.recorded_bar,
        backup: e.backup.as_ref().map(|b| AudioBackupDoc {
            media: media_of(&b.path, media, by_source),
            start_frame: b.start_frame,
            len_frames: b.len_frames,
        }),
        anchor: e.anchor,
    })
}

pub(super) fn region_from_doc(
    d: Option<&RegionExtraDoc>,
    resolve: &dyn Fn(&str) -> PathBuf,
) -> RegionExtra {
    let Some(d) = d else {
        return RegionExtra::default();
    };
    RegionExtra {
        signs: d
            .signs
            .iter()
            .take(MAX_SIGNS)
            .filter_map(sign_from_doc)
            .collect(),
        recorded_bar: d
            .recorded_bar
            .filter(|b| b.is_finite())
            .map(|b| b.clamp(1.0, MAX_BEATS)),
        backup: d.backup.as_ref().and_then(|b| {
            Some(AudioBackup {
                path: resolved(&b.media, resolve)?,
                start_frame: b.start_frame,
                len_frames: b.len_frames,
            })
        }),
        anchor: d.anchor,
    }
}

// ------------------------------------------------------------------------------ track

pub(super) fn track_to_doc(
    e: &TrackExtra,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> Option<TrackExtraDoc> {
    let used = e.hidden
        || e.show_alternatives
        || !e.alternatives.is_empty()
        || !e.alternative_name.is_empty();
    used.then(|| TrackExtraDoc {
        hidden: e.hidden,
        alternatives: e
            .alternatives
            .iter()
            .map(|a| TrackAlternativeDoc {
                name: a.name.clone(),
                regions: a
                    .regions
                    .iter()
                    .map(|r| super::region_doc(r, media, by_source))
                    .collect(),
            })
            .collect(),
        alternative_name: e.alternative_name.clone(),
        show_alternatives: e.show_alternatives,
    })
}

pub(super) fn track_from_doc(
    d: Option<&TrackExtraDoc>,
    mut region: impl FnMut(&RegionDoc) -> Option<Region>,
) -> TrackExtra {
    let Some(d) = d else {
        return TrackExtra::default();
    };
    TrackExtra {
        hidden: d.hidden,
        alternatives: d
            .alternatives
            .iter()
            .take(MAX_TRACK_ALTERNATIVES)
            .map(|a| TrackAlternative {
                name: text(&a.name),
                regions: a.regions.iter().filter_map(&mut region).collect(),
            })
            .collect(),
        alternative_name: text(&d.alternative_name),
        show_alternatives: d.show_alternatives,
    }
}

// ---------------------------------------------------------------------------- project

pub(super) fn project_to_doc(
    p: &crate::model::Project,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> Option<ProjectExtrasDoc> {
    let e = &p.extras;
    if *e == ProjectExtras::default() {
        return None;
    }
    let sets = &e.screensets;
    let numbers: std::collections::BTreeSet<u8> =
        sets.slots.keys().chain(&sets.locked).copied().collect();
    Some(ProjectExtrasDoc {
        screensets: numbers
            .into_iter()
            .map(|n| {
                let layout = sets.slots.get(&n).copied();
                ScreensetDoc {
                    number: n,
                    open: layout.unwrap_or_default().open,
                    bottom: layout.unwrap_or_default().bottom,
                    locked: sets.locked.contains(&n),
                    used: layout.is_some(),
                }
            })
            .collect(),
        screenset: sets.current,
        hidden_groups: e.hidden_groups,
        hide_view: e.hide_view,
        pool: e
            .audio_pool
            .files
            .iter()
            .filter(|f| f.path.is_file())
            .map(|f| PoolFileDoc {
                media: media_of(&f.path, media, by_source),
                name: f.name.clone(),
                group: f.group,
            })
            .collect(),
        pool_groups: e.audio_pool.groups.clone(),
        score: ScoreLayoutDoc {
            page_view: e.score.page_view,
            hide_page_rulers: !e.score.page_rulers,
            hide_instrument_names: !e.score.instrument_names,
            explode_polyphony: e.score.explode_polyphony,
            explode_folders: e.score.explode_folders,
        },
        pattern_default: e.pattern_default.as_ref().map(pattern_to_doc),
    })
}

pub(super) fn project_from_doc(
    d: Option<&ProjectExtrasDoc>,
    resolve: &dyn Fn(&str) -> PathBuf,
) -> ProjectExtras {
    let mut e = ProjectExtras::default();
    let Some(d) = d else {
        return e;
    };
    for s in d.screensets.iter().take(MAX_SCREENSET as usize) {
        if s.used {
            let layout = Layout {
                open: s.open,
                bottom: s.bottom,
            };
            e.screensets.slots.insert(s.number, layout);
        }
        if s.locked {
            e.screensets.locked.insert(s.number);
        }
    }
    e.screensets.current = d.screenset;
    e.screensets.repair();
    e.hidden_groups = d.hidden_groups;
    e.hide_view = d.hide_view;
    e.audio_pool.groups = d
        .pool_groups
        .iter()
        .take(MAX_GROUPS)
        .map(|g| text(g))
        .collect();
    let groups = e.audio_pool.groups.len() as u16;
    e.audio_pool.files = d
        .pool
        .iter()
        .take(MAX_FILES)
        .filter_map(|f| {
            Some(PoolFile {
                path: resolved(&f.media, resolve)?,
                name: text(&f.name),
                group: if f.group <= groups { f.group } else { 0 },
            })
        })
        .collect();
    e.score = ScoreSettings {
        page_view: d.score.page_view,
        page_rulers: !d.score.hide_page_rulers,
        instrument_names: !d.score.hide_instrument_names,
        explode_polyphony: d.score.explode_polyphony,
        explode_folders: d.score.explode_folders,
    };
    e.pattern_default = d.pattern_default.as_ref().map(pattern_from_doc);
    e
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Project;
    use crate::waker::Waker;

    #[test]
    fn extras_come_back_from_the_project_file() {
        let mut p = Project::demo();
        let r = p.add_midi_region(1, 1.0, 1.0).unwrap();
        p.tracks[1].regions[r].notes = vec![Note {
            start: 0.0,
            len: 1.0,
            pitch: 61,
            vel: 80,
            score: NoteScore {
                stem: Forced::Down,
                beam: Beaming::Unbeamed,
                spelling: Enharmonic::Flat,
                finger: 3,
                dx: -4,
                ..NoteScore::default()
            },
            ..Note::default()
        }];
        p.tracks[1].regions[r].extra.signs = vec![
            ScoreSign {
                kind: SignKind::Dynamic(6),
                beat: 1.0,
                len: 0.0,
            },
            ScoreSign {
                kind: SignKind::Articulation(Articulation::Fermata),
                beat: 0.0,
                len: 0.0,
            },
            ScoreSign {
                kind: SignKind::Text("dolce".into()),
                beat: 2.0,
                len: 0.0,
            },
        ];
        p.tracks[1].regions[r].extra.recorded_bar = Some(7.0);
        p.extras
            .screensets
            .slots
            .insert(42, Layout { open: 5, bottom: 3 });
        p.extras.screensets.locked.insert(2);
        p.extras.screensets.current = 42;
        p.extras.hidden_groups = 0b101;
        p.extras.hide_view = true;
        p.extras.score.page_view = true;
        p.extras.score.instrument_names = false;
        p.tracks[2].extra = TrackExtra {
            hidden: true,
            alternative_name: "B".into(),
            alternatives: vec![TrackAlternative {
                name: "A".into(),
                regions: vec![p.tracks[1].regions[r].clone()],
            }],
            show_alternatives: true,
        };

        let (doc, _) = crate::project_io::to_doc(&p);
        let waker = Waker::default();
        let (back, warnings) =
            crate::project_io::from_doc(&doc, std::path::Path::new("/nonexistent"), &waker);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back.extras, p.extras);
        let region = &back.tracks[1].regions[r];
        assert_eq!(region.notes, p.tracks[1].regions[r].notes);
        assert_eq!(region.extra, p.tracks[1].regions[r].extra);
        let extra = &back.tracks[2].extra;
        assert!(extra.hidden && extra.show_alternatives);
        assert_eq!(extra.alternative_name, "B");
        assert_eq!(extra.alternatives[0].regions[0].notes, region.notes);

        // A project without any of it writes none of it.
        let (plain, _) = crate::project_io::to_doc(&Project::demo());
        let json = serde_json::to_string(&plain).unwrap();
        assert!(
            !json.contains("\"extra") && !json.contains("\"score\""),
            "{json}"
        );
    }
}
