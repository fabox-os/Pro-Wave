//! File > Project Management > Consolidate… (Logic's "Copy files to project"): copies the
//! instruments, samples and impulse responses the project points to into the project, so the
//! project file holds everything. The project's recordings and imported audio are always saved
//! inside it. The copying runs on a thread; the project then points at the copies and is saved.
use crate::file_commands::FileCmd;
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::{Project, SamplerUse};
use crate::project_assets::{self, AssetKind, ASSET_DIR};
use crate::sampler_load::SamplerSource;
use crate::UiState;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

const LABELS: &[&str] = &["Consolidate…"];

const KINDS: [AssetKind; 4] = [
    AssetKind::SoundFont,
    AssetKind::Sampler,
    AssetKind::DrumSample,
    AssetKind::ImpulseResponse,
];

#[derive(Default)]
pub(crate) struct State {
    /// The dialog: which kinds of `KINDS` to copy.
    choice: Option<[bool; 4]>,
    job: Option<Receiver<Outcome>>,
}

impl State {
    pub(crate) fn is_open(&self) -> bool {
        self.choice.is_some() || self.job.is_some()
    }
}

fn kind_name(kind: AssetKind) -> &'static str {
    match kind {
        AssetKind::SoundFont => tr("SoundFonts"),
        AssetKind::Sampler => tr("Sampler instruments and their samples"),
        AssetKind::DrumSample => tr("Drum Machine and Deepwater samples"),
        AssetKind::ImpulseResponse => tr("Space Designer impulse responses"),
    }
}

/// Calls `f` with every asset path of the project and of its alternatives; a path `f` returns
/// takes its place.
fn for_each_asset(p: &mut Project, f: &mut dyn FnMut(AssetKind, &Path) -> Option<PathBuf>) {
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
fn outside_assets(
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

/// What copying did: the new path of each asset copied, and what could not be.
struct Outcome {
    moved: HashMap<PathBuf, PathBuf>,
    files: usize,
    failed: Vec<String>,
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

fn copy_all(assets: &[(AssetKind, PathBuf)], dir: &Path) -> Outcome {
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

/// Points the project at the copies, then saves it.
fn finish(p: &mut Project, s: &mut UiState, outcome: Outcome) {
    for_each_asset(p, &mut |_, path| outcome.moved.get(path).cloned());
    p.song_rev = p.song_rev.wrapping_add(1);
    s.status = Some(if outcome.failed.is_empty() {
        trf("consolidated {} files into the project", &[&outcome.files])
    } else {
        trf("could not copy: {}", &[&outcome.failed.join(", ")])
    });
    s.file_cmd = Some(FileCmd::Save);
}

fn start(p: &mut Project, s: &mut UiState, wanted: [bool; 4]) {
    let assets = outside_assets(p, wanted, &crate::project_io::media_root());
    let dir = crate::project_io::session_media_dir().join(ASSET_DIR);
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("prowave-consolidate".into())
        .spawn(move || {
            // The receiver is gone when the project was closed meanwhile.
            let _ = tx.send(copy_all(&assets, &dir));
        });
    match spawned {
        Ok(_) => s.file_menu.consolidate.job = Some(rx),
        Err(e) => s.status = Some(trf("could not copy: {}", &[&e])),
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, p, s);
    let Some(mut wanted) = s.file_menu.consolidate.choice else {
        return;
    };
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("consolidate")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Consolidate"));
        ui.add_space(6.0);
        ui.label(tr("Copy these files into the project:"));
        ui.add_enabled(false, egui::Checkbox::new(&mut true, tr("Audio files")));
        for (kind, on) in KINDS.into_iter().zip(wanted.iter_mut()) {
            ui.checkbox(on, kind_name(kind));
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui.button(tr("Consolidate")).clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.consolidate.choice = Some(wanted);
    if cancel || modal.should_close() {
        s.file_menu.consolidate.choice = None;
    } else if go {
        s.file_menu.consolidate.choice = None;
        start(p, s, wanted);
    }
}

fn poll(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some(job) = &s.file_menu.consolidate.job else {
        return;
    };
    match job.try_recv() {
        Ok(outcome) => {
            s.file_menu.consolidate.job = None;
            finish(p, s, outcome);
        }
        Err(TryRecvError::Empty) => {
            egui::Modal::new(egui::Id::unique("consolidating")).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Copying files into the project…"));
                });
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        Err(TryRecvError::Disconnected) => s.file_menu.consolidate.job = None,
    }
}

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    // The copies only last in a saved project.
    enabled: |_, _, s| s.has_path && !s.file_menu.consolidate.is_open(),
    apply: |_, _, s| s.file_menu.consolidate.choice = Some([true; 4]),
    window: Some(WindowId::Consolidate),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{SamplerUse, SoundFontUse};
    use crate::waker::Waker;

    fn instrument(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("samples")).unwrap();
        prowave_document::test_support::write_wav(&dir.join("samples/a.wav"));
        let sfz = dir.join("Keys.sfz");
        std::fs::write(&sfz, "<region> sample=samples/a.wav\n").unwrap();
        sfz
    }

    #[test]
    fn the_entry_needs_a_saved_project() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        assert!(!crate::menus::enabled("Consolidate…", &p, &s));
        s.has_path = true;
        assert!(crate::menus::enabled("Consolidate…", &p, &s));
        crate::menus::apply("Consolidate…", &mut p, &mut s);
        assert!(s.file_menu.consolidate.is_open());
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        assert!(s.file_menu.consolidate.is_open());
    }

    #[test]
    fn a_consolidated_project_opens_after_the_originals_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("library");
        let sfz = instrument(&outside);
        let soundfont = outside.join("Strings.sf2");
        std::fs::write(&soundfont, b"not really a soundfont").unwrap();
        let mut p = Project::demo();
        p.tracks[0].sampler = Some(SamplerUse::new(SamplerSource::Sfz(sfz.clone())));
        assert!(crate::alternatives::create(&mut p, "B"));
        p.tracks[1].soundfont = Some(SoundFontUse {
            path: soundfont.to_string_lossy().into_owned(),
            bank: 0,
            program: 0,
        });

        let root = crate::project_io::media_root();
        let mut s = UiState::new();
        let assets = outside_assets(&mut p, [true; 4], &root);
        assert_eq!(assets.len(), 2, "{assets:?}");
        let copies = dir.path().join("copies");
        // In the run's media folder, as `start` does it.
        let copies_in_media = crate::project_io::session_media_dir()
            .join(ASSET_DIR)
            .join(format!("test-{}", copies.as_os_str().len()));
        let outcome = copy_all(&assets, &copies_in_media);
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(outcome.files, 3);
        finish(&mut p, &mut s, outcome);
        assert_eq!(s.file_cmd, Some(FileCmd::Save));
        assert!(outside_assets(&mut p, [true; 4], &root).is_empty());

        let saved = crate::project_io::save_project(&p, &dir.path().join("Song")).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
        std::fs::remove_dir_all(&copies_in_media).unwrap();
        let waker = Waker::default();
        let (back, warnings) = crate::project_io::open_project(&saved, &waker).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let sampler = back.tracks[0].sampler.as_ref().unwrap();
        assert!(sampler.source.path().is_file());
        let zones = crate::sampler_load::build_zones(&sampler.source).unwrap();
        assert_eq!(zones.len(), 1, "the sample came along");
        let sf = &back.tracks[1].soundfont.as_ref().unwrap().path;
        assert_eq!(std::fs::read(sf).unwrap(), b"not really a soundfont");
    }

    #[test]
    fn unchecked_kinds_and_missing_files_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::demo();
        p.tracks[0].soundfont = Some(SoundFontUse {
            path: dir.path().join("gone.sf2").to_string_lossy().into_owned(),
            bank: 0,
            program: 0,
        });
        let root = crate::project_io::media_root();
        assert!(outside_assets(&mut p, [false, true, true, true], &root).is_empty());
        let assets = outside_assets(&mut p, [true; 4], &root);
        let outcome = copy_all(&assets, &dir.path().join("to"));
        assert_eq!((outcome.files, outcome.failed.len()), (0, 1));
    }
}
