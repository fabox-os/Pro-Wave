//! `cargo xtask shots`: the named scenes of the GPUI interface photographed at the window sizes it
//! is designed for, with no display server (options: crates/prowave-gpui/examples/shots.rs). The
//! pictures go to `target/shots` unless a folder is given.
use std::path::{Path, PathBuf};
use std::process::Command;

/// Lavapipe's Vulkan driver file, when Mesa installed it where Linux distributions put it.
fn lavapipe(icd_dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(icd_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("lvp_icd"))
        })
}

/// Runs the screenshot tool through `cargo`. It renders in software when it can, so that a GPU
/// does not change the pictures; set `VK_DRIVER_FILES` to choose another driver.
pub fn shots(mut cargo: Command, args: &[String]) -> bool {
    if !cfg!(any(target_os = "linux", target_os = "freebsd")) {
        eprintln!("xtask shots: headless screenshots only run on Linux and FreeBSD");
        return false;
    }
    if std::env::var_os("VK_DRIVER_FILES").is_none() {
        if let Some(driver) = lavapipe(Path::new("/usr/share/vulkan/icd.d")) {
            cargo.env("VK_DRIVER_FILES", driver);
            cargo.env("LIBGL_ALWAYS_SOFTWARE", "1");
        }
    }
    cargo
        .args([
            "run",
            "--quiet",
            "-p",
            "prowave-gpui",
            "--example",
            "shots",
            "--",
        ])
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lavapipe_is_found_under_either_of_its_names() {
        let dir = std::env::temp_dir().join(format!("prowave-icd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("radeon_icd.json"), "").unwrap();
        assert_eq!(lavapipe(&dir), None);
        std::fs::write(dir.join("lvp_icd.x86_64.json"), "").unwrap();
        assert_eq!(lavapipe(&dir), Some(dir.join("lvp_icd.x86_64.json")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
