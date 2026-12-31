//! Window > Open Edisyn…: starts Edisyn (eclab/edisyn, Apache 2.0), the Java patch editor for
//! hardware synthesizers, as a program of its own. `cargo xtask edisyn` builds its JAR from a
//! pinned commit; a JAR from elsewhere can be chosen instead.

use crate::i18n::{tr, trf};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Where the chosen JAR's path is kept, in the config folder.
const CHOICE: &str = "edisyn.txt";

/// The JAR to run: `PROWAVE_EDISYN_JAR`, the one chosen before, or the one xtask built.
fn jar_in(config: Option<&Path>, named: Option<PathBuf>) -> Option<PathBuf> {
    let chosen = config.and_then(|d| std::fs::read_to_string(d.join(CHOICE)).ok());
    named
        .into_iter()
        .chain(chosen.map(|t| PathBuf::from(t.trim())))
        .chain(config.map(|d| d.join("edisyn").join("edisyn.jar")))
        .find(|p| p.is_file())
}

/// `java` from `JAVA_HOME` when that is set and has it, else from the `PATH`.
fn java(home: Option<PathBuf>) -> PathBuf {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    home.map(|h| h.join("bin").join(exe))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(exe))
}

fn command(java: &Path, jar: &Path) -> Command {
    let mut c = Command::new(java);
    c.arg("-jar").arg(jar).stdin(Stdio::null());
    c
}

/// The running Edisyn, so that it is not started twice.
#[derive(Default)]
pub(crate) struct Edisyn(Option<Child>);

impl Edisyn {
    /// Starts it, asking for the JAR when none is found. What went wrong goes to `status`.
    pub(crate) fn open(&mut self, status: &mut Option<String>) {
        if let Some(child) = &mut self.0 {
            if matches!(child.try_wait(), Ok(None)) {
                *status = Some(tr("Edisyn is already open.").into());
                return;
            }
        }
        let config = crate::recent_files::config_dir();
        let named = std::env::var_os("PROWAVE_EDISYN_JAR").map(PathBuf::from);
        let jar = jar_in(config.as_deref(), named).or_else(|| {
            let picked = rfd::FileDialog::new()
                .add_filter("edisyn.jar", &["jar"])
                .pick_file()?;
            if let (Some(dir), Some(path)) = (&config, picked.to_str()) {
                let _ = std::fs::create_dir_all(dir)
                    .and_then(|()| std::fs::write(dir.join(CHOICE), path));
            }
            Some(picked)
        });
        let Some(jar) = jar else { return };
        let java = java(std::env::var_os("JAVA_HOME").map(PathBuf::from));
        match command(&java, &jar).spawn() {
            Ok(child) => self.0 = Some(child),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                *status = Some(tr("Edisyn needs Java, which is not installed.").into());
            }
            Err(e) => *status = Some(trf("Edisyn cannot be opened: {}", &[&e])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jar_is_the_named_one_then_the_chosen_then_the_built() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path();
        assert_eq!(jar_in(Some(config), None), None);
        let built = config.join("edisyn").join("edisyn.jar");
        std::fs::create_dir_all(built.parent().unwrap()).unwrap();
        std::fs::write(&built, b"").unwrap();
        assert_eq!(jar_in(Some(config), None), Some(built.clone()));
        let chosen = config.join("mine.jar");
        std::fs::write(&chosen, b"").unwrap();
        std::fs::write(config.join(CHOICE), chosen.to_str().unwrap()).unwrap();
        assert_eq!(jar_in(Some(config), None), Some(chosen.clone()));
        assert_eq!(jar_in(Some(config), Some(built.clone())), Some(built));
        let gone = Some(config.join("gone.jar"));
        assert_eq!(jar_in(Some(config), gone), Some(chosen));
    }

    #[test]
    fn java_is_asked_to_run_the_jar() {
        let c = command(Path::new("java"), Path::new("/x/edisyn.jar"));
        let args: Vec<_> = c.get_args().collect();
        assert_eq!(args, ["-jar", "/x/edisyn.jar"]);
        let exe = if cfg!(windows) { "java.exe" } else { "java" };
        assert_eq!(java(Some(PathBuf::from("/no/such"))), PathBuf::from(exe));
    }
}
