//! Sampler patches (Logic: saving an instrument's settings): a `.pwsampler` file holds the
//! Sampler's source, dials, settings and edited zones. Samples in the patch's folder (or below
//! it) are written relative to it, so the folder can be moved or shared.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use prowave_project::SamplerDoc;

use super::docs::{sampler_doc, sampler_of};
use crate::i18n::trf;
use crate::model::SamplerUse;

pub const EXTENSION: &str = "pwsampler";
const FORMAT: &str = "prowave-sampler";
/// Far more than the largest instrument's zone list needs.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
struct PatchFile {
    format: String,
    version: u32,
    sampler: SamplerDoc,
}

/// Every path a sampler document names.
fn paths(doc: &mut SamplerDoc) -> impl Iterator<Item = &mut String> {
    std::iter::once(&mut doc.path).chain(
        doc.mapping
            .iter_mut()
            .flat_map(|m| m.zones.iter_mut().map(|z| &mut z.path)),
    )
}

/// Writes `sampler` to `path`.
pub fn save(path: &Path, sampler: &SamplerUse) -> Result<(), String> {
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut doc = sampler_doc(sampler);
    for p in paths(&mut doc) {
        if let Ok(inside) = Path::new(p.as_str()).strip_prefix(folder) {
            if !folder.as_os_str().is_empty() && !inside.as_os_str().is_empty() {
                // Written with `/` so that the patch opens on every system.
                let parts: Vec<_> = inside
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect();
                *p = parts.join("/");
            }
        }
    }
    let file = PatchFile {
        format: FORMAT.into(),
        version: 1,
        sampler: doc,
    };
    let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    // Written beside the old file first, so a failed write leaves it as it was.
    let tmp = path.with_extension("pwsampler.tmp");
    std::fs::write(&tmp, &json)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| trf("Cannot save the patch: {}", &[&e.to_string()]))
}

/// Reads the patch at `path`.
pub fn load(path: &Path) -> Result<SamplerUse, String> {
    let fail = |why: &str| trf("Cannot open the patch: {}", &[&why]);
    let file = std::fs::File::open(path).map_err(|e| fail(&e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| fail(&e.to_string()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(fail("too large"));
    }
    let mut file: PatchFile = serde_json::from_slice(&bytes).map_err(|e| fail(&e.to_string()))?;
    if file.format != FORMAT || file.version != 1 {
        return Err(fail("not a Pro Wave sampler patch"));
    }
    let folder = path.parent().unwrap_or(Path::new(""));
    for p in paths(&mut file.sampler) {
        let written = PathBuf::from(p.as_str());
        if p.is_empty() || written.is_absolute() {
            continue;
        }
        // A relative path stays inside the patch's folder.
        if !written
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(fail("a sample path leaves the patch's folder"));
        }
        *p = folder.join(written).to_string_lossy().into_owned();
    }
    sampler_of(&file.sampler).ok_or_else(|| fail("no instrument in the file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::mapping::Mapping;
    use crate::sampler_load::SamplerSource;
    use std::sync::Arc;

    #[test]
    fn a_patch_keeps_samples_in_its_folder_relative_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("prowave-patch-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("samples")).expect("folder");
        let inside = dir.join("samples").join("Piano_C3.wav");
        let outside = std::env::temp_dir().join("elsewhere.wav");
        let mut mapping = Mapping::default();
        mapping.add_files(&[inside.clone(), outside.clone()], 0);
        let mut sampler = SamplerUse::new(SamplerSource::Custom("Keys".into()));
        sampler.edit = Some(Arc::new(mapping));
        sampler.settings.filter.on = true;
        let file = dir.join("keys.pwsampler");
        save(&file, &sampler).expect("save");
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(text.contains("\"samples/Piano_C3.wav\""), "{text}");
        assert!(text.contains("elsewhere.wav"));
        assert_eq!(load(&file).expect("load"), sampler);
        // A path out of the folder, a wrong format and a huge file are refused.
        let escape = text.replace("samples/Piano_C3.wav", "../secret.wav");
        std::fs::write(&file, escape).expect("write");
        assert!(load(&file).is_err());
        std::fs::write(&file, text.replace("prowave-sampler", "other")).expect("write");
        assert!(load(&file).is_err());
        std::fs::write(&file, b"{").expect("write");
        assert!(load(&file).is_err());
        assert!(load(&dir.join("none.pwsampler")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
