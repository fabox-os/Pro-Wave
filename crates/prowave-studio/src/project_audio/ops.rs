use super::View;
use prowave_engine::AudioFile;
use std::path::Path;

use crate::flex_edit::recording_path;
use crate::i18n::tr;
use crate::i18n::trf;
use crate::model::AudioRegion;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::ViewState;
use std::collections::BTreeMap;
use std::path::PathBuf;
/// Writes frames `from..to` of `source` as a WAV file in `dir`.
pub fn write_part(source: &Path, dir: &Path, stem: &str, from: u64, to: u64) -> Option<AudioFile> {
    let file = AudioFile::open(source).ok()?;
    if file.duration_secs() > MAX_SECONDS {
        return None;
    }
    let pcm = file.read_stereo_up_to(MAX_SECONDS, |_, _| true).ok()??;
    let frames = pcm.len() / 2;
    let from = usize::try_from(from).unwrap_or(frames).min(frames);
    let to = usize::try_from(to).unwrap_or(frames).clamp(from, frames);
    let path = fresh_path(dir, stem).ok()?;
    prowave_engine::write_wav(&path, &pcm[from * 2..to * 2], file.sample_rate).ok()?;
    AudioFile::open(&path).ok()
}

/// The longest recording Optimize and Copy/Convert rewrite, in seconds.
const MAX_SECONDS: f64 = 3_600.0;

fn fresh_path(dir: &Path, stem: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stem: String = stem.chars().take(80).collect();
    for n in 0..10_000 {
        let name = if n == 0 {
            format!("{stem}.wav")
        } else {
            format!("{stem} {n}.wav")
        };
        let path = dir.join(name);
        if !path.exists() {
            return Ok(path);
        }
    }
    Err(std::io::Error::other("too many files of one name"))
}

/// Rename: the name of the first selected file in Project Audio.
pub fn rename(p: &mut Project, s: &mut ViewState, name: &str) {
    let Some(file) = selected(p, &s.browser.project_audio).into_iter().next() else {
        return;
    };
    let name: String = name.trim().chars().take(200).collect();
    if let Some(entry) = p.extras.audio_pool.entry(&file.path) {
        entry.name = name;
    }
}

/// The selected files that are still in the project.
pub fn selected(p: &Project, v: &View) -> Vec<FileRow> {
    let mut list = files(p);
    list.retain(|f| v.selected.contains(&f.path));
    list
}

/// One file of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRow {
    pub path: PathBuf,
    pub name: String,
    pub group: u16,
    /// The regions of the tracks that play it, as `(track, region)`.
    pub regions: Vec<(usize, usize)>,
    /// Takes of take folders that hold it.
    pub takes: usize,
}

impl FileRow {
    pub fn unused(&self) -> bool {
        self.regions.is_empty() && self.takes == 0
    }
}

/// Every file of the project: those regions and takes play and those added to Project Audio,
/// by group and then by name.
pub fn files(p: &Project) -> Vec<FileRow> {
    let mut rows = BTreeMap::new();
    for (t, track) in p.tracks.iter().enumerate() {
        for (r, region) in track.regions.iter().enumerate() {
            if let Some(a) = &region.audio {
                row(&mut rows, recording_path(a)).regions.push((t, r));
            }
            let takes = region.folder.iter().flat_map(|f| &f.takes);
            for a in takes.filter_map(|t| t.audio.as_ref()) {
                row(&mut rows, recording_path(a)).takes += 1;
            }
        }
    }
    let pool = &p.extras.audio_pool;
    for file in &pool.files {
        let found = row(&mut rows, &file.path);
        if !file.name.is_empty() {
            found.name.clone_from(&file.name);
        }
        found.group = if usize::from(file.group) <= pool.groups.len() {
            file.group
        } else {
            0
        };
    }
    let mut list: Vec<FileRow> = rows.into_values().collect();
    list.sort_by_key(|f| (f.group, f.name.to_lowercase()));
    list
}

fn row<'a>(rows: &'a mut BTreeMap<PathBuf, FileRow>, path: &Path) -> &'a mut FileRow {
    rows.entry(path.to_path_buf()).or_insert_with(|| FileRow {
        path: path.to_path_buf(),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        group: 0,
        regions: Vec::new(),
        takes: 0,
    })
}

/// Selects the file after or before the selected one.
pub fn select_step(p: &Project, v: &mut View, forward: bool) {
    let list = files(p);
    let now = list.iter().position(|f| v.selected.contains(&f.path));
    let next = match now {
        Some(i) if forward => (i + 1).min(list.len().saturating_sub(1)),
        Some(i) => i.saturating_sub(1),
        None if forward => 0,
        None => list.len().saturating_sub(1),
    };
    if let Some(found) = list.get(next) {
        v.selected = vec![found.path.clone()];
    }
}

pub fn select_unused(p: &Project, v: &mut View) {
    v.selected = files(p)
        .into_iter()
        .filter(FileRow::unused)
        .map(|f| f.path)
        .collect();
}

/// Places the first selected file at the playhead.
pub fn add_region(p: &mut Project, s: &mut ViewState) {
    let Some(file) = selected(p, &s.browser.project_audio).into_iter().next() else {
        s.status = Some(tr("Select a file in Project Audio first").into());
        return;
    };
    match AudioFile::open(&file.path) {
        Ok(audio) => {
            let t = audio_track(p);
            let bar = p.beats_to_bar(p.position_beats) as f32 + 1.0;
            let region =
                crate::import::region_at(p, audio, bar, file.name, &crate::waker::Waker::default());
            p.tracks[t].regions.push(region);
            s.tracks.select_only(t, p.tracks[t].regions.len() - 1);
            p.selected_track = t;
            p.song_rev += 1;
        }
        Err(e) => s.status = Some(e.to_string()),
    }
}

/// Removes the selected files from the project, with the regions that play them. The files stay
/// on disk.
pub fn delete(p: &mut Project, s: &mut ViewState) {
    let doomed: Vec<PathBuf> = selected(p, &s.browser.project_audio)
        .into_iter()
        .filter(|f| f.takes == 0)
        .map(|f| f.path)
        .collect();
    if doomed.is_empty() {
        s.status = Some(tr("Select a file in Project Audio first").into());
        return;
    }
    for track in &mut p.tracks {
        track.regions.retain(|r| {
            r.audio
                .as_ref()
                .is_none_or(|a| !doomed.iter().any(|d| d == recording_path(a)))
        });
    }
    for path in &doomed {
        p.extras.audio_pool.remove(path);
    }
    s.browser.project_audio.selected.clear();
    s.tracks.clear_selection();
    s.status = Some(trf("Removed {} files from the project", &[&doomed.len()]));
    p.song_rev += 1;
}

/// Optimize Files: keeps of each selected file (all when none is) only what its regions play.
pub fn optimize(p: &mut Project, s: &mut ViewState) {
    let dir = crate::project_io::session_media_dir().join("optimized");
    let mut done = 0;
    for file in selected_or_all(p, &s.browser.project_audio) {
        let flexed = file.regions.iter().any(|&(t, r)| {
            p.tracks[t].regions[r]
                .audio
                .as_ref()
                .is_some_and(|a| a.flex.is_some())
        });
        if file.takes > 0 || flexed {
            continue;
        }
        let used = plain(p, &file).map(AudioRegion::part);
        let span = used.fold(None, |span: Option<(u64, u64, u64)>, (start, len)| {
            let total = span.map_or(0, |s| s.2);
            Some((
                span.map_or(start, |s| s.0.min(start)),
                span.map_or(start + len, |s| s.1.max(start + len)),
                total,
            ))
        });
        let Some((from, to, _)) = span else {
            continue;
        };
        let whole = AudioFile::open(&file.path).map_or(0, |f| f.frames);
        if from == 0 && to >= whole {
            continue;
        }
        if let Some(new) = write_part(&file.path, &dir, &stem_of(&file.name), from, to) {
            repoint(p, &file.path, &new, from);
            done += 1;
        }
    }
    s.browser.project_audio.selected.clear();
    s.status = Some(trf("Optimized {} files", &[&done]));
    p.song_rev += 1;
}

/// Create Group: a new group holding the selected files.
pub fn create_group(p: &mut Project, s: &mut ViewState) {
    let picked = selected(p, &s.browser.project_audio);
    let pool = &mut p.extras.audio_pool;
    if picked.is_empty() || pool.groups.len() >= super::MAX_GROUPS {
        s.status = Some(tr("Select a file in Project Audio first").into());
        return;
    }
    let number = pool.groups.len() + 1;
    pool.groups.push(trf("Group {}", &[&number]));
    for file in picked {
        if let Some(entry) = pool.entry(&file.path) {
            entry.group = number as u16;
        }
    }
}

/// The selected files, or every file when none is.
pub fn selected_or_all(p: &Project, v: &View) -> Vec<FileRow> {
    let picked = selected(p, v);
    if picked.is_empty() {
        files(p)
    } else {
        picked
    }
}

/// The selected audio track, or a new one.
pub fn audio_track(p: &mut Project) -> usize {
    let at = p.selected_track;
    if p.tracks.get(at).is_some_and(|t| t.kind == TrackKind::Audio) {
        at
    } else {
        p.add_track(TrackKind::Audio)
    }
}

/// The plain regions (no Flex) that play `path`.
fn plain<'a>(p: &'a Project, file: &'a FileRow) -> impl Iterator<Item = &'a AudioRegion> {
    file.regions
        .iter()
        .filter_map(|&(t, r)| p.tracks[t].regions[r].audio.as_ref())
        .filter(|a| a.flex.is_none())
}

/// Points every region that plays `old` at `new`, moving their start by `cut` frames.
pub fn repoint(p: &mut Project, old: &Path, new: &AudioFile, cut: u64) {
    let fresh = crate::import::audio_region(new.clone(), &crate::waker::Waker::default());
    for region in p.tracks.iter_mut().flat_map(|t| &mut t.regions) {
        let Some(a) = region.audio.as_mut() else {
            continue;
        };
        if a.flex.is_some() || a.file.path != old {
            continue;
        }
        let (start, len) = a.part();
        (a.file, a.peaks) = (fresh.file.clone(), fresh.peaks.clone());
        a.start_frame = start.saturating_sub(cut);
        a.len_frames = (a.start_frame + len < new.frames).then_some(len);
        a.follow = None;
        region.extra.anchor = None;
    }
    if let Some(entry) = p.extras.audio_pool.files.iter_mut().find(|f| f.path == old) {
        entry.path.clone_from(&new.path);
    }
}

pub fn stem_of(name: &str) -> String {
    let stem = Path::new(name).file_stem().and_then(|s| s.to_str());
    stem.unwrap_or("Audio").to_string()
}
