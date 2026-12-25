//! Versions, GitHub's list of releases and how this copy of Pro Wave was installed.
use super::{Kind, Target};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

/// The GitHub repository releases come from.
pub const REPO: &str = "RandazzoMaxime/Pro-Wave";
/// How long to wait between two automatic checks.
pub(crate) const CHECK_EVERY_SECS: u64 = 6 * 60 * 60;
/// The most a release file may weigh (a safety limit; the packages are about 6 to 12 MB).
pub(crate) const MAX_DOWNLOAD: u64 = 400 * 1024 * 1024;

/// A file of a release.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// The SHA-256 GitHub publishes for the file, in lower case hex.
    pub sha256: Option<String>,
}

/// A release newer than the running program.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// The file for this system that can be installed from the program, if there is one.
    pub asset: Option<Asset>,
}

// ------------------------------------------------------------------ versions and releases

/// `1.2.3`, `v1.2.3` or `1.2.3-beta` as numbers.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Whether `candidate` is a newer version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The `.app` folder a macOS program lives in.
pub(crate) fn app_bundle(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|a| a.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

/// How a copy of Pro Wave at `exe` can be updated, from the facts about it: the operating
/// system, the AppImage that is running (if any), whether it is a Flatpak and which package
/// manager owns the program (`Kind::Deb` or `Kind::Rpm`). `None` when it is not a layout this
/// knows.
pub fn detect(
    os: &str,
    exe: &Path,
    appimage: Option<&Path>,
    flatpak: bool,
    package: Option<Kind>,
) -> Option<Target> {
    match os {
        "windows" => Some(Target::new(Kind::Windows, exe)),
        "macos" => app_bundle(exe).map(|app| Target::new(Kind::Mac, app)),
        "linux" => {
            if flatpak {
                return Some(Target::new(Kind::Flatpak, exe));
            }
            if let Some(image) = appimage {
                return Some(Target::new(Kind::AppImage, image));
            }
            // The system's own folders belong to a package manager, if one owns the program.
            let system = ["/usr/", "/opt/", "/app/", "/snap/", "/bin/", "/sbin/"];
            if system.iter().any(|s| exe.starts_with(s)) {
                return match package {
                    Some(kind @ (Kind::Deb | Kind::Rpm)) => Some(Target::new(kind, exe)),
                    _ => None,
                };
            }
            exe.file_name()
                .is_some_and(|n| n == "prowave")
                .then(|| Target::new(Kind::Tarball, exe))
        }
        _ => None,
    }
}

/// Which package manager owns the program at `exe` (Linux): the one that knows the file.
pub(crate) fn owning_package(exe: &Path) -> Option<Kind> {
    let owns = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .arg(exe)
            .output()
            .is_ok_and(|o| {
                o.status.success() && String::from_utf8_lossy(&o.stdout).contains("prowave-studio")
            })
    };
    if owns("dpkg", &["-S"]) {
        Some(Kind::Deb)
    } else if owns("rpm", &["-qf", "--qf", "%{NAME}\n"]) {
        Some(Kind::Rpm)
    } else {
        None
    }
}

/// Whether files can be made next to `path`.
pub(crate) fn folder_is_writable(path: &Path) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let probe = dir.join(".prowave-write-test");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// What an update would replace here, if this copy can be updated by the program.
pub fn current_target() -> Option<Target> {
    static TARGET: OnceLock<Option<Target>> = OnceLock::new();
    TARGET
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let image = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .filter(|p| p.is_file());
            let package = (std::env::consts::OS == "linux")
                .then(|| owning_package(&exe))
                .flatten();
            let target = detect(
                std::env::consts::OS,
                &exe,
                image.as_deref(),
                std::env::var_os("FLATPAK_ID").is_some(),
                package,
            )?;
            // A package is installed by the package manager, which does not need the folder to
            // be writable; everything else is replaced by this program.
            (target.kind.is_package() || folder_is_writable(&target.path)).then_some(target)
        })
        .clone()
}

/// The newest release in GitHub's answer when it is newer than `current`.
pub fn parse_releases(
    json: &str,
    current: &str,
    kind: Option<Kind>,
) -> Result<Option<Release>, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let list = value
        .as_array()
        .ok_or_else(|| "unexpected answer from GitHub".to_string())?;
    // The list is newest first; drafts and prereleases are not offered.
    let newest = list
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter(|r| !r["prerelease"].as_bool().unwrap_or(false))
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            // Only plain `1.2.3` tags: a `-rc1` build is not the version it is a candidate for.
            if tag.contains('-') {
                return None;
            }
            parse_version(tag).map(|v| (v, r))
        })
        .max_by_key(|(v, _)| *v);
    let Some((_, release)) = newest else {
        return Ok(None);
    };
    let version = release["tag_name"]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches('v')
        .to_string();
    if !is_newer(&version, current) {
        return Ok(None);
    }
    let asset = release["assets"].as_array().and_then(|assets| {
        assets
            .iter()
            .find(|a| kind.is_some_and(|k| a["name"].as_str().is_some_and(|name| k.matches(name))))
            .and_then(|a| {
                Some(Asset {
                    name: a["name"].as_str()?.to_string(),
                    url: a["browser_download_url"].as_str()?.to_string(),
                    size: a["size"].as_u64().unwrap_or(0),
                    sha256: a["digest"]
                        .as_str()
                        .and_then(|d| d.strip_prefix("sha256:"))
                        .map(str::to_lowercase),
                })
            })
    });
    Ok(Some(Release {
        notes: release["body"].as_str().unwrap_or_default().to_string(),
        page: release["html_url"].as_str().map_or_else(
            || format!("https://github.com/{REPO}/releases"),
            str::to_string,
        ),
        version,
        asset,
    }))
}

// ------------------------------------------------------------------ network

/// The version of the running program, as the interface told [`Updater::new`](super::Updater).
static VERSION: OnceLock<&'static str> = OnceLock::new();

pub(crate) fn set_version(version: &'static str) {
    // The program tells one version for as long as it runs.
    let _ = VERSION.set(version);
}

fn user_agent() -> String {
    format!("ProWave/{}", VERSION.get().copied().unwrap_or("0"))
}

pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    // The system's own list of trusted certificate authorities, not a built-in one: antivirus
    // programs that scan HTTPS (Norton, Kaspersky, ESET...) install their own authority there,
    // and a built-in list would call every connection to GitHub untrusted.
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .user_agent(user_agent())
        .build()
        .into()
}

/// Asks GitHub for the newest release; `Some` when it is newer than the running program.
pub(crate) fn fetch_latest(current: &str, installs: bool) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=10");
    // A slow or flaky connection (or a slow first connection through a proxy or antivirus)
    // gets three tries of 30 seconds before the check gives up.
    let mut last = String::new();
    let mut text = None;
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let got = agent(Duration::from_secs(30))
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| e.to_string())
            .and_then(|mut r| r.body_mut().read_to_string().map_err(|e| e.to_string()));
        match got {
            Ok(t) => {
                text = Some(t);
                break;
            }
            Err(e) => last = e,
        }
    }
    let text = text.ok_or(last)?;
    let kind = current_target().filter(|_| installs).map(|t| t.kind);
    parse_releases(&text, current, kind)
}
