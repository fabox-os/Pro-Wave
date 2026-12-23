//! What Project Audio keeps in the project: files added that no region plays yet, and names
//! and groups given to files.
use std::path::{Path, PathBuf};

/// The most files and groups a project keeps.
pub const MAX_FILES: usize = 2_000;
pub const MAX_GROUPS: usize = 64;

/// What is known about one file beyond the file itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolFile {
    pub path: PathBuf,
    /// The name shown; "" is the file's name.
    pub name: String,
    /// The group, 1-based into [`Pool::groups`]; 0 is none.
    pub group: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pool {
    pub files: Vec<PoolFile>,
    pub groups: Vec<String>,
}

impl Pool {
    pub fn file(&self, path: &Path) -> Option<&PoolFile> {
        self.files.iter().find(|f| f.path == path)
    }

    /// The entry of `path`, made if there was none.
    pub fn entry(&mut self, path: &Path) -> Option<&mut PoolFile> {
        let at = match self.files.iter().position(|f| f.path == path) {
            Some(at) => at,
            None if self.files.len() < MAX_FILES => {
                self.files.push(PoolFile {
                    path: path.to_path_buf(),
                    ..PoolFile::default()
                });
                self.files.len() - 1
            }
            None => return None,
        };
        self.files.get_mut(at)
    }

    pub fn remove(&mut self, path: &Path) {
        self.files.retain(|f| f.path != path);
    }
}
