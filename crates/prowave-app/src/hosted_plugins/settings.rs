//! A hosted plug-in's saved settings (Logic: the Settings menu of a plug-in window): the
//! plug-in's state, under a name, in a folder for that plug-in in the user's config folder.
//!
//! A settings file is untrusted input: its size is capped, and it is only given to the
//! plug-in it was saved from.

use super::PluginInfo;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

const EXTENSION: &str = "pwsetting";
/// The largest plug-in state saved or read, in bytes.
const MAX_STATE: usize = 16 * 1024 * 1024;
/// The largest settings file read: the state in hexadecimal and the few lines around it.
const MAX_FILE: u64 = (MAX_STATE as u64) * 2 + 64 * 1024;
/// The most settings listed for one plug-in.
const MAX_LISTED: usize = 1000;
/// The most characters of a name.
const MAX_NAME: usize = 64;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    id: String,
    state: String,
}

/// `text` as the name of a file on any system, or `None` when nothing is left of it.
pub(crate) fn file_name(text: &str) -> Option<String> {
    let kept: String = text
        .chars()
        .filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c))
        .collect();
    let mut name: String = kept
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(MAX_NAME)
        .collect();
    name.truncate(name.trim_end_matches(['.', ' ']).len());
    // Names Windows keeps for devices.
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT") {
        name.insert(0, '_');
    }
    (!name.is_empty()).then_some(name)
}

/// The folder for `info`'s settings under `config` (Pro Wave's config folder).
pub(crate) fn folder(config: &Path, info: &PluginInfo) -> PathBuf {
    let id = file_name(&info.id).unwrap_or_else(|| "plugin".into());
    config
        .join("plugin-settings")
        .join(info.format.name())
        .join(id)
}

fn path_of(folder: &Path, name: &str) -> Option<PathBuf> {
    Some(folder.join(format!("{}.{EXTENSION}", file_name(name)?)))
}

/// The names of the settings in `folder`, in order.
pub(crate) fn list(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            (path.extension()? == EXTENSION)
                .then(|| path.file_stem()?.to_str().map(String::from))?
        })
        .take(MAX_LISTED)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Keeps `state` as the setting `name` of `info`, in place of one of the same name. The name
/// it is listed under is returned.
pub(crate) fn save(
    folder: &Path,
    name: &str,
    info: &PluginInfo,
    state: &[u8],
) -> std::io::Result<String> {
    let invalid = |why| std::io::Error::new(std::io::ErrorKind::InvalidInput, why);
    let name = file_name(name).ok_or_else(|| invalid("no name"))?;
    if state.len() > MAX_STATE {
        return Err(invalid("too large"));
    }
    let file = File {
        format: info.format.name().into(),
        id: info.id.clone(),
        state: super::docs::hex(state),
    };
    let text = serde_json::to_vec(&file).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(folder)?;
    let path = path_of(folder, &name).ok_or_else(|| invalid("no name"))?;
    // Written whole before it takes the name, so that a full disk keeps the old one.
    let partial = path.with_extension("partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, &path)?;
    Ok(name)
}

/// The state saved as `name`, for the plug-in `info`; `None` for a file that is missing, too
/// large, not a settings file or another plug-in's.
pub(crate) fn load(folder: &Path, name: &str, info: &PluginInfo) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path_of(folder, name)?).ok()?;
    let mut text = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut text).ok()?;
    if text.len() as u64 > MAX_FILE {
        return None;
    }
    let file: File = serde_json::from_slice(&text).ok()?;
    if file.format != info.format.name() || file.id != info.id {
        return None;
    }
    super::docs::unhex(&file.state).filter(|state| state.len() <= MAX_STATE)
}

pub(crate) fn delete(folder: &Path, name: &str) -> std::io::Result<()> {
    match path_of(folder, name) {
        Some(path) => std::fs::remove_file(path),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosted_plugins::Format;

    fn info(id: &str) -> PluginInfo {
        PluginInfo {
            format: Format::Clap,
            id: id.into(),
            name: "A Plug-in".into(),
            vendor: "Somebody".into(),
            path: "/nowhere".into(),
            instrument: false,
        }
    }

    #[test]
    fn names_are_made_safe_for_files() {
        assert_eq!(file_name("  Warm Pad  ").as_deref(), Some("Warm Pad"));
        assert_eq!(file_name("../../etc/passwd").as_deref(), Some("etcpasswd"));
        assert_eq!(file_name("a\\b:c*d?").as_deref(), Some("abcd"));
        assert_eq!(file_name("con").as_deref(), Some("_con"));
        assert_eq!(file_name("COM3.old").as_deref(), Some("_COM3.old"));
        assert_eq!(file_name(" . "), None);
        assert_eq!(file_name("//"), None);
        assert_eq!(file_name(&"x".repeat(500)).map(|n| n.len()), Some(MAX_NAME));
    }

    #[test]
    fn a_setting_is_saved_listed_read_and_deleted() {
        let config = tempfile::tempdir().expect("a folder");
        let info = info("org.test/../gain");
        let folder = folder(config.path(), &info);
        assert!(folder.starts_with(config.path().join("plugin-settings/CLAP")));
        assert_eq!(list(&folder), Vec::<String>::new());
        assert_eq!(load(&folder, "Loud", &info), None);

        assert_eq!(
            save(&folder, "quiet", &info, &[1]).ok().as_deref(),
            Some("quiet")
        );
        save(&folder, "Loud", &info, &[2, 3]).expect("saved");
        save(&folder, "Loud", &info, &[4]).expect("replaced");
        assert_eq!(list(&folder), ["Loud", "quiet"]);
        assert_eq!(load(&folder, "Loud", &info), Some(vec![4]));
        // Another plug-in's file is not given to this one, nor is nonsense.
        let other = self::info("org.test.other");
        assert_eq!(load(&folder, "Loud", &other), None);
        std::fs::write(folder.join(format!("bad.{EXTENSION}")), "{\"format\":3}").expect("write");
        assert_eq!(load(&folder, "bad", &info), None);

        delete(&folder, "Loud").expect("deleted");
        delete(&folder, "bad").expect("deleted");
        assert_eq!(list(&folder), ["quiet"]);
    }
}
