//! VST3 (and CLAP) folders the user added themselves, kept in `vst_paths.txt`
//! next to the recent projects so they survive restarts. The built-in system
//! folders are always scanned; this list only adds to them.
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct VstPaths {
    pub folders: Vec<PathBuf>,
}

impl VstPaths {
    pub fn load() -> Self {
        let text = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    pub fn save(&self) {
        let Some(file) = file() else { return };
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&file, self.to_text());
    }

    pub fn parse(text: &str) -> Self {
        Self {
            folders: text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(PathBuf::from)
                .collect(),
        }
    }

    pub fn to_text(&self) -> String {
        self.folders
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn file() -> Option<PathBuf> {
    Some(crate::recent_files::config_dir()?.join("vst_paths.txt"))
}
