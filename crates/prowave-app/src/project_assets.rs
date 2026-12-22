//! The files a project points to outside its own audio: SoundFonts, Sampler instruments, drum
//! samples and impulse responses. A project file normally holds only their paths. Project
//! Management > Consolidate… copies them into the run's media folder, under
//! `assets/<one folder each>/`, and those are saved inside the project file: `embed` puts them
//! there when saving and `resolve` finds them again after loading.
use prowave_project::{MediaFile, ProjectDoc, SamplerDoc, MEDIA_DIR};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// The folder that holds consolidated assets.
pub(crate) const ASSET_DIR: &str = "assets";
/// More files than this in one asset's folder are not saved.
const MAX_FILES: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AssetKind {
    SoundFont,
    Sampler,
    DrumSample,
    ImpulseResponse,
}

/// Calls `f` for every asset path of `doc` and of its alternatives.
pub(crate) fn for_each(doc: &mut ProjectDoc, f: &mut dyn FnMut(AssetKind, &mut String)) {
    let mut call = |kind, path: &mut String| {
        if !path.is_empty() {
            f(kind, path);
        }
    };
    visit(doc, &mut call);
    for other in &mut doc.alternatives {
        if let Some(d) = other.doc.as_deref_mut() {
            visit(d, &mut call);
        }
    }
}

fn visit(doc: &mut ProjectDoc, f: &mut dyn FnMut(AssetKind, &mut String)) {
    for t in &mut doc.tracks {
        if let Some(path) = &mut t.soundfont {
            f(AssetKind::SoundFont, path);
        }
        if let Some(sampler) = &mut t.sampler {
            visit_sampler(sampler, f);
        }
        if let Some(drums) = &mut t.drums {
            for pad in &mut drums.pads {
                if let Some(path) = &mut pad.sample {
                    f(AssetKind::DrumSample, path);
                }
                if let Some(sampler) = &mut pad.sampler {
                    visit_sampler(sampler, f);
                }
            }
        }
        if let Some(deepwater) = &mut t.deepwater {
            f(AssetKind::DrumSample, &mut deepwater.sample);
        }
        if let Some(synth) = &mut t.synth {
            f(AssetKind::DrumSample, &mut synth.sample);
        }
        for path in t.fx.iter_mut().filter_map(|i| i.ir_file.as_mut()) {
            f(AssetKind::ImpulseResponse, path);
        }
    }
    for path in doc.master_fx.iter_mut().filter_map(|i| i.ir_file.as_mut()) {
        f(AssetKind::ImpulseResponse, path);
    }
}

/// The files a Sampler or Quick Sampler of a document plays.
fn visit_sampler(sampler: &mut SamplerDoc, f: &mut dyn FnMut(AssetKind, &mut String)) {
    // A Quick Sampler's file is one sound, not an instrument with samples of its own.
    let kind = if sampler.kind == "quick" {
        AssetKind::DrumSample
    } else {
        AssetKind::Sampler
    };
    f(kind, &mut sampler.path);
    for zone in sampler.mapping.iter_mut().flat_map(|m| &mut m.zones) {
        f(AssetKind::DrumSample, &mut zone.path);
    }
}

/// Every asset path of `doc` and its alternatives.
pub(crate) fn paths(doc: &ProjectDoc) -> Vec<(AssetKind, PathBuf)> {
    let mut found = Vec::new();
    for_each(&mut doc.clone(), &mut |kind, path| {
        found.push((kind, PathBuf::from(path.as_str())));
    });
    found
}

/// The asset folder `path` is in, when it is a consolidated asset below `root`.
pub(crate) fn asset_folder(path: &Path, root: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(root).ok()?;
    let mut folder = root.to_path_buf();
    let mut parts = rest.components();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return None;
        };
        folder.push(name);
        if name == ASSET_DIR {
            folder.push(parts.next()?);
            // Something has to be left: the file itself.
            return parts.next().map(|_| folder);
        }
    }
    None
}

/// `path` relative to `base` as a project-file path: `/` between the parts.
fn zip_name(path: &Path, base: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path
        .strip_prefix(base)
        .ok()?
        .components()
        .map(|c| match c {
            Component::Normal(n) => n.to_str().filter(|n| !n.contains(['\\', ':'])),
            _ => None,
        })
        .collect();
    Some(parts?.join("/"))
}

/// The files below `dir` (links are not followed).
fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(read) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in read.flatten() {
            if found.len() >= MAX_FILES {
                return found;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(entry.path()),
                Ok(t) if t.is_file() => found.push(entry.path()),
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// Turns the paths of consolidated assets (those below `root`) into entries of the project file
/// and adds their files to `media`.
pub(crate) fn embed(doc: &mut ProjectDoc, media: &mut Vec<MediaFile>, root: &Path) {
    // The project-file folder of each asset folder.
    let mut folders: HashMap<PathBuf, String> = HashMap::new();
    for_each(doc, &mut |kind, path| {
        let source = PathBuf::from(path.as_str());
        let Some(folder) = asset_folder(&source, root).filter(|_| source.is_file()) else {
            return;
        };
        let Some(inside) = zip_name(&source, &folder) else {
            return;
        };
        let name = match folders.get(&folder) {
            Some(name) => name.clone(),
            None => {
                let wanted = folder
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("asset")
                    .replace(['\\', ':'], "_");
                let mut name = format!("{MEDIA_DIR}{ASSET_DIR}/{wanted}");
                let mut n = 1;
                while folders.values().any(|v| *v == name) {
                    n += 1;
                    name = format!("{MEDIA_DIR}{ASSET_DIR}/{wanted} {n}");
                }
                folders.insert(folder.clone(), name.clone());
                // An instrument brings its samples; other assets are one file each.
                if kind == AssetKind::Sampler {
                    for file in files_below(&folder) {
                        add(media, &file, &folder, &name);
                    }
                }
                name
            }
        };
        add(media, &source, &folder, &name);
        *path = format!("{name}/{inside}");
    });
}

fn add(media: &mut Vec<MediaFile>, file: &Path, folder: &Path, name: &str) {
    let Some(inside) = zip_name(file, folder) else {
        tracing::warn!("cannot keep {} in the project file", file.display());
        return;
    };
    let zip_path = format!("{name}/{inside}");
    if !media.iter().any(|m| m.zip_path == zip_path) {
        media.push(MediaFile {
            zip_path,
            source: file.to_path_buf(),
        });
    }
}

/// `doc` with the paths of embedded assets turned into the files `resolve` finds for them.
pub(crate) fn resolve(doc: &ProjectDoc, resolve: &dyn Fn(&str) -> PathBuf) -> ProjectDoc {
    let mut doc = doc.clone();
    for_each(&mut doc, &mut |_, path| {
        if path.starts_with(MEDIA_DIR) && prowave_project::is_media_path(path) {
            *path = resolve(path).to_string_lossy().into_owned();
        }
    });
    doc
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use prowave_project::{SamplerDoc, TrackDoc};

    fn sampler_track(path: &Path) -> TrackDoc {
        TrackDoc {
            sampler: Some(SamplerDoc {
                kind: "sfz".into(),
                path: path.to_string_lossy().into_owned(),
                ..SamplerDoc::default()
            }),
            ..TrackDoc::default()
        }
    }

    #[test]
    fn only_files_in_an_asset_folder_are_embedded() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media_root");
        let folder = root.join("7").join(ASSET_DIR).join("1-Piano");
        std::fs::create_dir_all(folder.join("s")).unwrap();
        std::fs::write(folder.join("piano.sfz"), "<region> sample=s/a.wav").unwrap();
        std::fs::write(folder.join("s/a.wav"), b"a").unwrap();
        let outside = dir.path().join("mine.sf2");
        std::fs::write(&outside, b"x").unwrap();

        let mut doc = ProjectDoc {
            tracks: vec![
                sampler_track(&folder.join("piano.sfz")),
                TrackDoc {
                    soundfont: Some(outside.to_string_lossy().into_owned()),
                    ..TrackDoc::default()
                },
            ],
            ..ProjectDoc::default()
        };
        let mut media = Vec::new();
        embed(&mut doc, &mut media, &root);
        assert_eq!(
            doc.tracks[0].sampler.as_ref().unwrap().path,
            "media/assets/1-Piano/piano.sfz"
        );
        assert_eq!(doc.tracks[1].soundfont.as_deref(), outside.to_str());
        let mut names: Vec<&str> = media.iter().map(|m| m.zip_path.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            [
                "media/assets/1-Piano/piano.sfz",
                "media/assets/1-Piano/s/a.wav"
            ]
        );
        assert!(media
            .iter()
            .all(|m| prowave_project::is_media_path(&m.zip_path)));

        let found = resolve(&doc, &|zip| dir.path().join("out").join(zip));
        assert_eq!(
            PathBuf::from(&found.tracks[0].sampler.as_ref().unwrap().path),
            dir.path().join("out/media/assets/1-Piano/piano.sfz")
        );
        assert_eq!(found.tracks[1].soundfont.as_deref(), outside.to_str());
    }

    #[test]
    fn a_path_that_climbs_out_is_not_an_asset() {
        let root = Path::new("/tmp/m");
        for bad in [
            "/tmp/m/1/assets/x/../../../etc/passwd",
            "/tmp/other/assets/x/f",
            "/tmp/m/1/assets/x",
            "/tmp/m/1/x.wav",
        ] {
            let folder = asset_folder(Path::new(bad), root);
            assert!(
                folder.is_none() || zip_name(Path::new(bad), &folder.unwrap()).is_none(),
                "{bad}"
            );
        }
        let doc = ProjectDoc {
            tracks: vec![sampler_track(Path::new("media/../../x.sfz"))],
            ..ProjectDoc::default()
        };
        let same = resolve(&doc, &|_| PathBuf::from("/resolved"));
        assert_eq!(same, doc);
    }
}
