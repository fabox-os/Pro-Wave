//! Where plug-ins are installed on this system.

use crate::Format;
use std::path::{Path, PathBuf};

/// The folders plug-ins of `format` are installed in on this system (existing or not).
pub fn folders(format: Format) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let under_home = |rest: &str| home.as_ref().map(|h| h.join(rest));
    let (dir, env) = match format {
        Format::Clap => ("CLAP", "CLAP_PATH"),
        Format::Vst3 => ("VST3", "VST3_PATH"),
        Format::AudioUnit => return Vec::new(),
        Format::Lv2 => {
            // LV2 bundles live in standard system paths; env LV2_PATH overrides.
            let mut out: Vec<PathBuf> = std::env::var_os("LV2_PATH")
                .map(|v| std::env::split_paths(&v).collect())
                .unwrap_or_default();
            out.push(PathBuf::from("/usr/lib/lv2"));
            out.push(PathBuf::from("/usr/local/lib/lv2"));
            if let Some(h) = home.as_ref() {
                out.push(h.join(".lv2"));
            }
            return out;
        }
    };
    let mut out: Vec<PathBuf> = std::env::var_os(env)
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        out.push(PathBuf::from(format!("/Library/Audio/Plug-Ins/{dir}")));
        out.extend(under_home(&format!("Library/Audio/Plug-Ins/{dir}")));
    } else if cfg!(windows) {
        for var in ["COMMONPROGRAMFILES", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                out.push(if var == "LOCALAPPDATA" {
                    base.join("Programs").join("Common").join(dir)
                } else {
                    base.join(dir)
                });
            }
        }
    } else {
        let lower = dir.to_ascii_lowercase();
        out.extend(under_home(&format!(".{lower}")));
        out.push(PathBuf::from(format!("/usr/lib/{lower}")));
        out.push(PathBuf::from(format!("/usr/local/lib/{lower}")));
    }
    out
}

/// The plug-in files and bundles of `format` under [`folders`] (two levels of sub-folders,
/// since vendors make their own), sorted.
pub fn installed(format: Format) -> Vec<PathBuf> {
    fn walk(dir: &Path, ext: &str, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some(ext) {
                out.push(path);
            } else if depth > 0 && path.is_dir() {
                walk(&path, ext, depth - 1, out);
            }
        }
    }
    let ext = match format {
        Format::Clap => "clap",
        Format::Vst3 => "vst3",
        Format::AudioUnit => return Vec::new(),
        Format::Lv2 => "lv2",
    };
    let mut out = Vec::new();
    for dir in folders(format) {
        walk(&dir, ext, 2, &mut out);
    }
    out.sort();
    out.dedup();
    out
}
