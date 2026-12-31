//! `cargo xtask edisyn`: fetches Edisyn (eclab/edisyn, Apache 2.0) at a pinned commit, compiles
//! its Java and puts `edisyn.jar` where Pro Wave looks for it. The steps are those of the `jar`
//! target of Edisyn's own Makefile.

use std::path::{Path, PathBuf};
use std::process::Command;

const REPOSITORY: &str = "https://github.com/eclab/edisyn";
const COMMIT: &str = "d17e899";
const LIBRARY: &str = "libraries/coremidi4j-1.6.jar";
/// Files other than classes that Edisyn reads from its JAR.
const RESOURCES: &[&str] = &["init", "html", "png", "jpg", "gz", "txt", "out"];

fn run(program: &str, args: &[&std::ffi::OsStr], dir: &Path) -> Result<(), String> {
    match Command::new(program).args(args).current_dir(dir).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{program} failed ({s})")),
        Err(e) => Err(format!(
            "cannot run {program}: {e} (a JDK and git are needed)"
        )),
    }
}

/// Every file under `dir`.
fn files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// Pro Wave's config folder, as the app works it out.
fn config_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Application Support")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))?
    };
    Some(base.join("prowave"))
}

pub fn build(root: &Path) -> Result<PathBuf, String> {
    let io = |e: std::io::Error| e.to_string();
    let work = root.join("target").join("edisyn");
    let source = work.join("source");
    let classes = work.join("classes");
    std::fs::create_dir_all(&work).map_err(io)?;
    if !source.join(".git").is_dir() {
        run(
            "git",
            &["clone".as_ref(), REPOSITORY.as_ref(), source.as_os_str()],
            &work,
        )?;
    }
    run(
        "git",
        &["checkout".as_ref(), "--quiet".as_ref(), COMMIT.as_ref()],
        &source,
    )?;
    let _ = std::fs::remove_dir_all(&classes);
    std::fs::create_dir_all(&classes).map_err(io)?;

    let mut all = Vec::new();
    files(&source.join("edisyn"), &mut all).map_err(io)?;
    let library = source.join(LIBRARY);
    let mut javac: Vec<&std::ffi::OsStr> = vec![
        "-encoding".as_ref(),
        "UTF-8".as_ref(),
        "-d".as_ref(),
        classes.as_os_str(),
        "-cp".as_ref(),
        library.as_os_str(),
    ];
    javac.extend(
        all.iter()
            .filter(|p| p.extension().is_some_and(|e| e == "java"))
            .map(|p| p.as_os_str()),
    );
    run("javac", &javac, &source)?;

    for path in &all {
        let wanted = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| RESOURCES.contains(&e));
        if let (true, Ok(relative)) = (wanted, path.strip_prefix(&source)) {
            let to = classes.join(relative);
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(io)?;
            }
            std::fs::copy(path, to).map_err(io)?;
        }
    }
    // The MIDI library goes inside the JAR, so that the JAR stands alone.
    run("jar", &["xf".as_ref(), library.as_os_str()], &classes)?;

    let dir = config_dir()
        .ok_or("there is no home folder")?
        .join("edisyn");
    std::fs::create_dir_all(&dir).map_err(io)?;
    let jar = dir.join("edisyn.jar");
    run(
        "jar",
        &[
            "cfe".as_ref(),
            jar.as_os_str(),
            "edisyn.Edisyn".as_ref(),
            "-C".as_ref(),
            classes.as_os_str(),
            ".".as_ref(),
        ],
        &work,
    )?;
    Ok(jar)
}
