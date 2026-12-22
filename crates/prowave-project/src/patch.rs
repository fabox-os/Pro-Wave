//! A Library patch in a file (`.pwpatch`, Logic's `.patch`): a whole channel strip (level,
//! sends, effects, MIDI FX and instrument) as JSON. It holds no regions.
//!
//! A patch file comes from anywhere, so reading is bounded and every number is checked again by
//! whoever builds a track from it.
use crate::{ProjectError, TrackDoc};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

pub const PATCH_EXTENSION: &str = "pwpatch";
const PATCH_FORMAT: &str = "prowave-patch";
const PATCH_VERSION: u32 = 1;
/// Plug-in states are inside, so a patch can be large, but not without limit.
pub const MAX_PATCH_BYTES: u64 = 16 << 20;

/// What a patch file holds: its name and the strip as a track without regions.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PatchDoc {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub track: TrackDoc,
}

impl PatchDoc {
    pub fn new(name: impl Into<String>, mut track: TrackDoc) -> Self {
        track.regions.clear();
        Self {
            format: PATCH_FORMAT.into(),
            version: PATCH_VERSION,
            name: name.into(),
            track,
        }
    }
}

/// Writes the patch beside the old file first, so a failed write leaves it as it was.
pub fn save_patch(path: &Path, patch: &PatchDoc) -> Result<(), ProjectError> {
    let json = serde_json::to_vec_pretty(patch).map_err(|e| ProjectError::Json(e.to_string()))?;
    let tmp = path.with_extension("pwpatch.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Reads a patch file.
pub fn load_patch(path: &Path) -> Result<PatchDoc, ProjectError> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_PATCH_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PATCH_BYTES {
        return Err(ProjectError::TooLarge(MAX_PATCH_BYTES));
    }
    let mut patch: PatchDoc =
        serde_json::from_slice(&bytes).map_err(|e| ProjectError::Json(e.to_string()))?;
    if patch.format != PATCH_FORMAT {
        return Err(ProjectError::NotAProject);
    }
    if patch.version > PATCH_VERSION {
        return Err(ProjectError::NewerVersion(patch.version));
    }
    patch.track.regions.clear();
    patch.name = patch.name.chars().take(100).collect();
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_reads_back_and_bad_files_are_refused() {
        let dir = std::env::temp_dir().join(format!("prowave-patch-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok();
        let file = dir.join("a.pwpatch");
        let track = TrackDoc {
            name: "Lead".into(),
            volume_db: -3.0,
            ..TrackDoc::default()
        };
        let patch = PatchDoc::new("Lead", track);
        assert!(save_patch(&file, &patch).is_ok());
        assert_eq!(load_patch(&file).ok(), Some(patch));
        std::fs::write(&file, b"{}").ok();
        assert!(load_patch(&file).is_err());
        std::fs::write(
            &file,
            br#"{"format":"other","version":1,"name":"x","track":{}}"#,
        )
        .ok();
        assert!(matches!(load_patch(&file), Err(ProjectError::NotAProject)));
        std::fs::write(
            &file,
            br#"{"format":"prowave-patch","version":9,"name":"x","track":{}}"#,
        )
        .ok();
        assert!(matches!(
            load_patch(&file),
            Err(ProjectError::NewerVersion(9))
        ));
        std::fs::remove_dir_all(&dir).ok();
    }
}
