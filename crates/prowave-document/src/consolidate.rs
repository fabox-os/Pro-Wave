//! Which files a project points to outside itself, and how they are copied into it: what File >
//! Project Management > Consolidate… runs.
use crate::i18n::tr;
use crate::model::{Project, SamplerUse};
use crate::project_assets::{self, AssetKind};
use crate::sampler_load::SamplerSource;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The kinds of file that can be copied, in the order they are offered.
pub const KINDS: [AssetKind; 4] = [
    AssetKind::SoundFont,
    AssetKind::Sampler,
    AssetKind::DrumSample,
    AssetKind::ImpulseResponse,
];

/// What copying did: the new path of each asset copied, and what could not be.
pub struct Outcome {
    pub moved: HashMap<PathBuf, PathBuf>,
    pub files: usize,
    pub failed: Vec<String>,
}

/// Calls `f` with every asset path of the project and of its alternatives; a path `f` returns
/// takes its place.
pub fn for_each_asset(p: &mut Project, f: &mut dyn FnMut(AssetKind, &Path) -> Option<PathBuf>) {
    for slot in &mut p.alternatives.slots {
        if let Some(other) = slot.stored.as_mut() {
            // Alternatives hold no list of their own, so this goes one level down.
            for_each_asset(Arc::make_mut(other), f);
        }
    }
    let ir = |insert: &mut crate::model::Insert,
              f: &mut dyn FnMut(AssetKind, &Path) -> Option<PathBuf>| {
        let path = insert.ir_file.and_then(crate::ir_files::path);
        if let Some(new) = path.and_then(|p| f(AssetKind::ImpulseResponse, &p)) {
            insert.ir_file = Some(crate::ir_files::intern(&new));
        }
    };
    let string =
        |kind, path: &mut String, f: &mut dyn FnMut(AssetKind, &Path) -> Option<PathBuf>| {
            if path.is_empty() {
                return;
            }
            if let Some(new) = f(kind, Path::new(path.as_str())) {
                *path = new.to_string_lossy().into_owned();
            }
        };
    for t in &mut p.tracks {
        if let Some(sf) = &mut t.soundfont {
            string(AssetKind::SoundFont, &mut sf.path, f);
        }
        if let Some(sampler) = &mut t.sampler {
            sampler_assets(sampler, f);
        }
        if let Some(drums) = &mut t.drums {
            // Each sample pad's Quick Sampler.
            for sampler in drums
                .pads
                .iter_mut()
                .filter_map(|p| p.sampler.as_deref_mut())
            {
                sampler_assets(sampler, f);
            }
        }
        if let Some(path) = t.deepwater.as_mut().and_then(|d| d.sample.as_mut()) {
            string(AssetKind::DrumSample, path, f);
        }
        if let Some(path) = t.synth.as_mut().and_then(|s| s.sample.as_mut()) {
            string(AssetKind::DrumSample, path, f);
        }
        for insert in &mut t.inserts {
            ir(insert, f);
        }
    }
    for insert in &mut p.master_inserts {
        ir(insert, f);
    }
}

/// The files a Sampler or Quick Sampler plays.
fn sampler_assets(
    sampler: &mut SamplerUse,
    f: &mut dyn FnMut(AssetKind, &Path) -> Option<PathBuf>,
) {
    let source = match &mut sampler.source {
        SamplerSource::Sfz(path) | SamplerSource::Exs(path) | SamplerSource::Audio { path, .. } => {
            Some((AssetKind::Sampler, path))
        }
        // One audio file.
        SamplerSource::Quick(q) => Some((AssetKind::DrumSample, &mut q.path)),
        SamplerSource::Custom(_) => None,
    };
    if let Some((kind, path)) = source {
        if let Some(new) = f(kind, path) {
            *path = new;
        }
    }
    // The zones of an edited instrument name their own files.
    if let Some(edit) = &mut sampler.edit {
        for zone in &mut Arc::make_mut(edit).zones {
            if let Some(new) = f(AssetKind::DrumSample, &zone.path) {
                zone.path = new;
            }
        }
    }
}

/// The files outside the project that `wanted` asks to copy, without repeats.
pub fn outside_assets(
    p: &mut Project,
    wanted: [bool; 4],
    media_root: &Path,
) -> Vec<(AssetKind, PathBuf)> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for_each_asset(p, &mut |kind, path| {
        let asked = KINDS.iter().zip(wanted).any(|(k, on)| *k == kind && on);
        if asked
            && project_assets::asset_folder(path, media_root).is_none()
            && seen.insert(path.to_path_buf())
        {
            found.push((kind, path.to_path_buf()));
        }
        None
    });
    found
}

/// The files an asset is made of: an instrument brings the samples it names.
fn files_of(kind: AssetKind, path: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut files = vec![path.to_path_buf()];
    let samples: Vec<PathBuf> = match (kind, extension.as_str()) {
        (AssetKind::Sampler, "sfz") => prowave_sfz::load(path)
            .map_err(|e| e.to_string())?
            .regions
            .iter()
            .filter(|r| !r.sample.starts_with('*'))
            .map(|r| dir.join(&r.sample))
            .collect(),
        (AssetKind::Sampler, "exs") => {
            let instrument = prowave_exs::load(path).map_err(|e| e.to_string())?;
            instrument
                .samples
                .iter()
                .filter(|s| s.file_name_is_safe())
                .filter_map(|s| {
                    [
                        dir.join(&s.file_name),
                        dir.join("Samples").join(&s.file_name),
                    ]
                    .into_iter()
                    .find(|p| p.is_file())
                })
                .collect()
        }
        _ => Vec::new(),
    };
    let mut seen = HashSet::new();
    // Only audio files, and only from the instrument's own folder.
    files.extend(samples.into_iter().filter(|s| {
        crate::import::is_audio_path(s) && s.starts_with(dir) && seen.insert(s.clone())
    }));
    Ok(files)
}

/// A folder of `dir` that does not exist yet, named after `source`.
fn new_folder(dir: &Path, source: &Path) -> std::io::Result<PathBuf> {
    let stem: String = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset")
        .chars()
        .map(|c| if "/\\:".contains(c) { '_' } else { c })
        .take(60)
        .collect();
    std::fs::create_dir_all(dir)?;
    for n in 1.. {
        let folder = dir.join(format!("{n}-{stem}"));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free folder name"))
}

/// Copies one asset into a folder of its own under `dir`; returns its new path and the number
/// of files copied.
fn copy_asset(kind: AssetKind, source: &Path, dir: &Path) -> Result<(PathBuf, usize), String> {
    let name = source
        .file_name()
        .filter(|n| !n.to_string_lossy().contains(['\\', ':']))
        .ok_or_else(|| tr("its name cannot be kept in a project").to_string())?;
    if !source.is_file() {
        return Err(tr("the file is missing").to_string());
    }
    let files = files_of(kind, source)?;
    let base = source.parent().unwrap_or(Path::new("."));
    let folder = new_folder(dir, source).map_err(|e| e.to_string())?;
    let mut copied = 0;
    for file in &files {
        let Ok(inside) = file.strip_prefix(base) else {
            continue;
        };
        let to = folder.join(inside);
        if !file.is_file() {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(file, &to).map_err(|e| e.to_string())?;
        copied += 1;
    }
    Ok((folder.join(name), copied))
}

pub fn copy_all(assets: &[(AssetKind, PathBuf)], dir: &Path) -> Outcome {
    let mut out = Outcome {
        moved: HashMap::new(),
        files: 0,
        failed: Vec::new(),
    };
    for (kind, source) in assets {
        match copy_asset(*kind, source, dir) {
            Ok((new, files)) => {
                out.moved.insert(source.clone(), new);
                out.files += files;
            }
            Err(e) => out.failed.push(format!("{}: {e}", source.display())),
        }
    }
    out
}
