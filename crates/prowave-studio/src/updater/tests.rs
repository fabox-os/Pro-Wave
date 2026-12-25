#![allow(clippy::unwrap_used)]
use super::flow::clean_notes;
use super::helper::*;
use super::install::*;
use super::release::*;
use super::*;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[test]
fn versions_compare_as_numbers() {
    assert_eq!(parse_version("v0.1.10"), Some((0, 1, 10)));
    assert_eq!(parse_version("0.2"), Some((0, 2, 0)));
    assert_eq!(parse_version("1.0.0-beta.1"), Some((1, 0, 0)));
    assert_eq!(parse_version("latest"), None);
    assert_eq!(parse_version("1.2.3.4"), None);
    assert!(is_newer("0.1.10", "0.1.9"), "10 is more than 9");
    assert!(is_newer("v0.2.0", "0.1.99"));
    assert!(!is_newer("0.1.7", "0.1.7"));
    assert!(!is_newer("0.1.6", "0.1.7"));
    assert!(!is_newer("nonsense", "0.1.7"));
}

const SAMPLE: &str = r###"[
  {"tag_name":"v0.1.9","draft":true,"body":"not public","html_url":"https://x/9","assets":[]},
  {"tag_name":"v0.1.8","draft":false,"body":"## 0.1.8\n**Fixed** things","html_url":"https://github.com/fabox-os/Pro-Wave/releases/tag/v0.1.8",
   "assets":[
     {"name":"prowave-windows-x86_64.zip","browser_download_url":"https://github.com/dl/win.zip","size":6420076,"digest":"sha256:ABCDEF0123"},
     {"name":"prowave-macos-universal.zip","browser_download_url":"https://github.com/dl/mac.zip","size":1,"digest":"sha256:00"},
     {"name":"Pro_Wave-0.1.8-x86_64.AppImage","browser_download_url":"https://github.com/dl/app.AppImage","size":2,"digest":"sha256:11"},
     {"name":"prowave-linux-x86_64.tar.gz","browser_download_url":"https://github.com/dl/linux.tar.gz","size":3,"digest":"sha256:22"},
     {"name":"prowave-studio_0.1.8_amd64.deb","browser_download_url":"https://github.com/dl/x.deb","size":4,"digest":"sha256:33"},
     {"name":"prowave-studio-0.1.8-1.x86_64.rpm","browser_download_url":"https://github.com/dl/x.rpm","size":5,"digest":"sha256:44"},
     {"name":"prowave-studio-0.1.8-x86_64.flatpak","browser_download_url":"https://github.com/dl/x.flatpak","size":6,"digest":"sha256:55"}]},
  {"tag_name":"v0.1.7","draft":false,"body":"old","html_url":"https://x/7","assets":[]}
]"###;

#[test]
fn release_candidates_are_not_offered() {
    let json = r#"[{"tag_name":"v0.2.0-rc1","draft":false,"body":"","html_url":"x","assets":[]},
                   {"tag_name":"v0.1.8","draft":false,"body":"","html_url":"y","assets":[]}]"#;
    let release = parse_releases(json, "0.1.7", None).unwrap().unwrap();
    assert_eq!(release.version, "0.1.8");
    let only_rc =
        r#"[{"tag_name":"v0.2.0-rc1","draft":false,"body":"","html_url":"x","assets":[]}]"#;
    assert_eq!(parse_releases(only_rc, "0.1.7", None).unwrap(), None);
}

#[test]
fn the_newest_public_release_is_offered_when_it_is_newer() {
    let release = parse_releases(SAMPLE, "0.1.7", None).unwrap().unwrap();
    assert_eq!(release.version, "0.1.8", "drafts are skipped");
    assert!(release.page.ends_with("/v0.1.8"));
    assert!(release.notes.contains("Fixed"));
    assert!(
        release.asset.is_none(),
        "this copy cannot install it itself"
    );
    assert_eq!(parse_releases(SAMPLE, "0.1.8", None).unwrap(), None);
    assert_eq!(parse_releases(SAMPLE, "0.2.0", None).unwrap(), None);
    assert_eq!(parse_releases("[]", "0.1.7", None).unwrap(), None);
    assert!(parse_releases("{}", "0.1.7", None).is_err());
    assert!(parse_releases("not json", "0.1.7", None).is_err());
}

const ALL_KINDS: [Kind; 7] = [
    Kind::Windows,
    Kind::Mac,
    Kind::AppImage,
    Kind::Tarball,
    Kind::Deb,
    Kind::Rpm,
    Kind::Flatpak,
];

#[test]
fn each_install_gets_the_file_made_for_it_with_its_checksum() {
    let file = |kind| {
        parse_releases(SAMPLE, "0.1.7", Some(kind))
            .unwrap()
            .unwrap()
            .asset
            .unwrap()
    };
    let win = file(Kind::Windows);
    assert_eq!(win.name, "prowave-windows-x86_64.zip");
    assert_eq!(win.url, "https://github.com/dl/win.zip");
    assert_eq!(win.sha256.as_deref(), Some("abcdef0123"), "lower case");
    assert_eq!(file(Kind::Mac).name, "prowave-macos-universal.zip");
    assert_eq!(file(Kind::AppImage).name, "Pro_Wave-0.1.8-x86_64.AppImage");
    assert_eq!(file(Kind::Tarball).name, "prowave-linux-x86_64.tar.gz");
    assert_eq!(file(Kind::Deb).name, "prowave-studio_0.1.8_amd64.deb");
    assert_eq!(file(Kind::Rpm).name, "prowave-studio-0.1.8-1.x86_64.rpm");
    assert_eq!(
        file(Kind::Flatpak).name,
        "prowave-studio-0.1.8-x86_64.flatpak"
    );
    assert_eq!(file(Kind::Deb).sha256.as_deref(), Some("33"));
    // No file is taken for two kinds.
    for name in [
        "prowave-windows-x86_64.zip",
        "prowave-macos-universal.zip",
        "Pro_Wave-0.1.8-x86_64.AppImage",
        "prowave-linux-x86_64.tar.gz",
        "prowave-studio_0.1.8_amd64.deb",
        "prowave-studio-0.1.8-1.x86_64.rpm",
        "prowave-studio-0.1.8-x86_64.flatpak",
    ] {
        assert_eq!(
            ALL_KINDS.iter().filter(|k| k.matches(name)).count(),
            1,
            "{name}"
        );
    }
}

#[test]
fn the_way_pro_wave_was_installed_decides_what_an_update_replaces() {
    let p = Path::new;
    let t = |kind, path: &str| Some(Target::new(kind, path));
    assert_eq!(
        detect("windows", p("C:/Pro Wave/prowave.exe"), None, false, None),
        t(Kind::Windows, "C:/Pro Wave/prowave.exe")
    );
    assert_eq!(
        detect(
            "macos",
            p("/Applications/Pro Wave.app/Contents/MacOS/prowave"),
            None,
            false,
            None
        ),
        t(Kind::Mac, "/Applications/Pro Wave.app")
    );
    assert_eq!(detect("macos", p("/tmp/prowave"), None, false, None), None);
    let image = p("/home/me/Pro_Wave-0.1.7-x86_64.AppImage");
    assert_eq!(
        detect(
            "linux",
            p("/tmp/.mount_ProWav/usr/bin/prowave"),
            Some(image),
            false,
            None
        ),
        t(Kind::AppImage, "/home/me/Pro_Wave-0.1.7-x86_64.AppImage")
    );
    assert_eq!(
        detect(
            "linux",
            p("/home/me/prowave-linux-x86_64/prowave"),
            None,
            false,
            None
        ),
        t(Kind::Tarball, "/home/me/prowave-linux-x86_64/prowave")
    );
    // Installed by a package manager: that package is the update.
    assert_eq!(
        detect("linux", p("/usr/bin/prowave"), None, false, Some(Kind::Deb)),
        t(Kind::Deb, "/usr/bin/prowave")
    );
    assert_eq!(
        detect("linux", p("/usr/bin/prowave"), None, false, Some(Kind::Rpm)),
        t(Kind::Rpm, "/usr/bin/prowave")
    );
    // A Flatpak gets its bundle.
    assert_eq!(
        detect("linux", p("/app/bin/prowave"), None, true, None),
        t(Kind::Flatpak, "/app/bin/prowave")
    );
    // A program in a system folder that no package manager owns, or something else.
    assert_eq!(
        detect("linux", p("/usr/local/bin/prowave"), None, false, None),
        None
    );
    assert_eq!(
        detect("linux", p("/home/me/other-program"), None, false, None),
        None
    );
    assert_eq!(
        detect("freebsd", p("/home/me/prowave"), None, false, None),
        None
    );
}

#[test]
fn packages_are_installed_with_the_systems_package_manager() {
    let file = Path::new("/tmp/prowave.pkg");
    let args = |kind, have: &[&str]| -> Vec<String> {
        let have = have.to_vec();
        package_command(kind, file, &move |n| have.contains(&n))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(
        args(Kind::Deb, &[]),
        [
            "env",
            "DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "install",
            "-y",
            "/tmp/prowave.pkg"
        ]
    );
    assert_eq!(
        args(Kind::Rpm, &["dnf", "zypper"])[..3],
        ["dnf", "install", "-y"]
    );
    assert_eq!(args(Kind::Rpm, &["zypper"])[0], "zypper");
    assert_eq!(
        args(Kind::Rpm, &[]),
        ["rpm", "-U", "--nosignature", "/tmp/prowave.pkg"]
    );

    let none = |_: &str| false;
    assert_eq!(
        manual_command(Kind::Deb, file, &none),
        "sudo apt install \"/tmp/prowave.pkg\""
    );
    assert_eq!(
        manual_command(Kind::Rpm, file, &|n| n == "dnf"),
        "sudo dnf install -y \"/tmp/prowave.pkg\""
    );
    assert_eq!(
        manual_command(Kind::Flatpak, file, &none),
        "flatpak install --user --bundle \"/tmp/prowave.pkg\""
    );
}

#[test]
fn the_helper_is_told_what_to_do_on_its_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("Pro Wave.AppImage");
    let staged = with_suffix(&image, ".new");
    let words = |v: &[&str]| v.iter().map(OsString::from).collect::<Vec<_>>();
    let job = parse_helper_args(&[
        OsString::from("--apply-update"),
        OsString::from("1234"),
        OsString::from("appimage"),
        image.clone().into_os_string(),
        staged.clone().into_os_string(),
    ])
    .unwrap();
    assert_eq!(job.wait_for, 1234);
    assert_eq!(job.plan.target.kind, Kind::AppImage);
    assert_eq!(job.plan.target.path, image);
    assert_eq!(job.plan.staged, staged);
    for kind in ALL_KINDS {
        assert_eq!(Kind::from_word(kind.word()), Some(kind));
    }
    // Ordinary starts, and nonsense, are not the helper.
    assert_eq!(parse_helper_args(&[]), None);
    assert_eq!(parse_helper_args(&words(&["project.prowave"])), None);
    assert_eq!(
        parse_helper_args(&words(&["--apply-update", "x", "deb", "a", "b"])),
        None
    );
    assert_eq!(
        parse_helper_args(&words(&["--apply-update", "1", "nope", "a", "b"])),
        None
    );
}

#[test]
fn the_helper_swaps_the_new_version_in_and_keeps_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prowave");
    let new = with_suffix(&exe, ".new");
    std::fs::write(&exe, b"old").unwrap();
    std::fs::write(&new, b"new").unwrap();
    let plan = Plan {
        target: Target::new(Kind::Tarball, &exe),
        staged: new,
    };
    apply(&plan, &|_| false).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    assert_eq!(std::fs::read(with_suffix(&exe, ".old")).unwrap(), b"old");
    // Nothing staged any more: the swap fails and the program stays as it is.
    assert!(apply(&plan, &|_| false).is_err());
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
}

#[test]
fn notes_lose_their_markdown_marks() {
    assert_eq!(clean_notes("## 0.1.8\n**Fixed** it"), "0.1.8\nFixed it");
}

fn zip_with(dir: &Path, entries: &[(&str, usize)]) -> PathBuf {
    let path = dir.join("update.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .unix_permissions(0o755);
    for (name, size) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(&vec![7u8; *size]).unwrap();
    }
    zip.finish().unwrap();
    path
}

#[test]
fn the_program_is_unpacked_from_the_zip() {
    let dir = tempfile::tempdir().unwrap();
    let zip = zip_with(
        dir.path(),
        &[
            ("prowave-windows-x86_64/README.txt", 10),
            ("prowave-windows-x86_64/prowave.exe", 1_500_000),
        ],
    );
    let out = dir.path().join("prowave.exe.new");
    unpack_exe(&zip, &out).unwrap();
    assert_eq!(std::fs::metadata(&out).unwrap().len(), 1_500_000);
}

#[test]
fn a_zip_without_the_program_or_with_a_tiny_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("new");
    let zip = zip_with(dir.path(), &[("readme.txt", 10)]);
    assert!(unpack_exe(&zip, &out).is_err());
    let zip = zip_with(dir.path(), &[("prowave.exe", 100)]);
    assert!(unpack_exe(&zip, &out).unwrap_err().contains("too small"));
    assert!(!out.exists(), "the tiny file is not left behind");
}

fn tarball_with(dir: &Path, entries: &[(&str, usize)]) -> PathBuf {
    let path = dir.join("update.tar.gz");
    let gz = flate2::write::GzEncoder::new(
        std::fs::File::create(&path).unwrap(),
        flate2::Compression::fast(),
    );
    let mut tar = tar::Builder::new(gz);
    for (name, size) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(*size as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, name, &vec![9u8; *size][..])
            .unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap();
    path
}

#[test]
fn the_linux_program_is_unpacked_from_the_tarball() {
    let dir = tempfile::tempdir().unwrap();
    let tgz = tarball_with(
        dir.path(),
        &[
            ("prowave-linux-x86_64/install.sh", 20),
            ("prowave-linux-x86_64/prowave", 1_200_000),
        ],
    );
    let out = dir.path().join("prowave.new");
    unpack_from_tarball(&tgz, &out).unwrap();
    assert_eq!(std::fs::metadata(&out).unwrap().len(), 1_200_000);

    let other = tarball_with(dir.path(), &[("somewhere/else/prowave", 1_200_000)]);
    assert!(unpack_from_tarball(&other, &dir.path().join("x")).is_err());
    let tiny = tarball_with(dir.path(), &[("prowave-linux-x86_64/prowave", 50)]);
    assert!(unpack_from_tarball(&tiny, &dir.path().join("y")).is_err());
}

#[test]
fn the_mac_app_is_unpacked_and_swapped_in_as_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let zip = zip_with(
        dir.path(),
        &[
            ("Pro Wave.app/Contents/Info.plist", 200),
            ("Pro Wave.app/Contents/MacOS/prowave", 1_500_000),
            ("__MACOSX/._Pro Wave.app", 10),
        ],
    );
    let app = dir.path().join("Pro Wave.app");
    let (new, old) = (with_suffix(&app, ".new"), with_suffix(&app, ".old"));
    // The app that is installed now.
    std::fs::create_dir_all(app.join("Contents")).unwrap();
    std::fs::write(app.join("Contents/Info.plist"), b"old app").unwrap();

    unpack_app(&zip, &new).unwrap();
    assert!(new.join("Contents/MacOS/prowave").is_file());
    assert!(
        !with_suffix(&new, ".stage").exists(),
        "the work folder is gone"
    );
    swap_in(&app, &new, &old).unwrap();
    assert_eq!(
        std::fs::metadata(app.join("Contents/MacOS/prowave"))
            .unwrap()
            .len(),
        1_500_000
    );
    assert_eq!(
        std::fs::read(old.join("Contents/Info.plist")).unwrap(),
        b"old app"
    );
    assert!(!new.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(app.join("Contents/MacOS/prowave"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "the program can still be run");
    }

    // A zip with no app, or with a program that is missing, is refused.
    let none = zip_with(dir.path(), &[("readme.txt", 10)]);
    assert!(unpack_app(&none, &dir.path().join("a.new")).is_err());
    let empty = zip_with(dir.path(), &[("Pro Wave.app/Contents/Info.plist", 10)]);
    assert!(unpack_app(&empty, &dir.path().join("b.new")).is_err());
    let no_plist = zip_with(
        dir.path(),
        &[("Pro Wave.app/Contents/MacOS/prowave", 1_500_000)],
    );
    assert!(unpack_app(&no_plist, &dir.path().join("c.new")).is_err());
}

#[test]
fn the_swap_keeps_the_old_program_and_undoes_itself_when_it_fails() {
    let dir = tempfile::tempdir().unwrap();
    let (exe, new, old) = (
        dir.path().join("prowave.exe"),
        dir.path().join("prowave.exe.new"),
        dir.path().join("prowave.exe.old"),
    );
    std::fs::write(&exe, b"old program").unwrap();
    std::fs::write(&new, b"new program").unwrap();
    std::fs::write(&old, b"leftover").unwrap();
    swap_in(&exe, &new, &old).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"new program");
    assert_eq!(std::fs::read(&old).unwrap(), b"old program");
    assert!(!new.exists());

    // The new file is missing: the swap fails and the program is where it was.
    let err = swap_in(&exe, &new, &old);
    assert!(err.is_err());
    assert_eq!(std::fs::read(&exe).unwrap(), b"new program");
}

#[cfg(unix)]
#[test]
fn a_downloaded_program_can_be_run() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("prowave");
    std::fs::write(&file, b"x").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    make_executable(&file).unwrap();
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o755
    );
}

#[test]
fn prereleases_are_not_offered() {
    let json = r#"[
      {"tag_name":"v0.2.0","draft":false,"prerelease":true,"body":"beta","html_url":"x","assets":[]},
      {"tag_name":"v0.1.9","draft":false,"prerelease":false,"body":"stable","html_url":"y","assets":[]}
    ]"#;
    let release = parse_releases(json, "0.1.8", None).unwrap().unwrap();
    assert_eq!(release.version, "0.1.9", "the beta is skipped");
    let only_beta = r#"[{"tag_name":"v0.2.0","draft":false,"prerelease":true,"body":"","html_url":"x","assets":[]}]"#;
    assert_eq!(parse_releases(only_beta, "0.1.8", None).unwrap(), None);
}

#[test]
fn an_asset_bigger_than_the_limit_is_refused_before_downloading() {
    let release = Release {
        version: "9.9.9".into(),
        notes: String::new(),
        page: String::new(),
        asset: Some(Asset {
            name: "prowave-windows-x86_64.zip".into(),
            url: "https://example.invalid/update.zip".into(),
            size: MAX_DOWNLOAD + 1,
            sha256: None,
        }),
    };
    let dir = tempfile::tempdir().unwrap();
    let target = Target::new(Kind::Windows, dir.path().join("prowave.exe"));
    let err = stage_for(&release, &Progress::default(), &target, &|_| false).unwrap_err();
    assert!(err.contains("too big"), "{err}");
    assert!(!with_suffix(&target.path, ".new").exists());
}

#[test]
fn the_helper_ignores_a_staged_file_that_is_not_the_expected_one() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("Pro Wave").join("prowave.exe");
    let staged = with_suffix(&exe, ".new");
    let parse = |kind: &str, target: &Path, staged: &Path| {
        parse_helper_args(&[
            OsString::from("--apply-update"),
            OsString::from("1"),
            OsString::from(kind),
            target.as_os_str().to_owned(),
            staged.as_os_str().to_owned(),
        ])
    };
    let job = parse("windows", &exe, &staged).expect("the expected staged file");
    assert_eq!(job.wait_for, 1);
    assert_eq!(job.plan.target.kind, Kind::Windows);
    assert_eq!(job.plan.target.path, exe);
    assert_eq!(job.plan.staged, staged);
    // A path this program would not have staged is not a job.
    assert_eq!(parse("windows", &exe, &dir.path().join("passwd")), None);
    assert_eq!(
        parse(
            "windows",
            Path::new("prowave.exe"),
            Path::new("prowave.exe.new")
        ),
        None,
        "relative paths are not accepted"
    );
    // A package lives in a temporary folder, so only its path being absolute counts.
    assert!(parse(
        "deb",
        &dir.path().join("usr/bin/prowave"),
        &dir.path().join("prowave-studio_1_amd64.deb")
    )
    .is_some());
}

#[test]
fn a_failed_package_install_keeps_the_downloaded_file() {
    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join("prowave-studio_1.2.3_amd64.deb");
    std::fs::write(&staged, b"package").unwrap();
    let plan = Plan {
        target: Target::new(Kind::Deb, dir.path().join("usr/bin/prowave")),
        staged: staged.clone(),
    };
    let err = apply_with(&plan, &|_| false, &|_| {
        Err("the installation was not allowed".to_string())
    })
    .unwrap_err();
    assert!(staged.exists(), "the file is kept for a manual install");
    assert!(err.contains("the installation was not allowed"));
    assert!(err.contains("sudo apt install"), "{err}");
}

#[test]
fn a_failed_package_install_keeps_the_file_and_says_how_to_retry() {
    let file = Path::new("/tmp/prowave-studio_1.2.3_amd64.deb");
    let none = |_: &str| false;
    let message = package_error(Kind::Deb, file, &none, "the installation was not allowed");
    assert!(message.contains("the installation was not allowed"));
    assert!(message.contains("/tmp/prowave-studio_1.2.3_amd64.deb"));
    assert!(message.contains("sudo apt install"));
}

#[test]
fn the_first_run_after_an_update_keeps_the_old_version_and_drops_stale_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prowave");
    std::fs::write(&exe, b"new").unwrap();
    for suffix in [".old", ".new", ".new.stage", ".stage"] {
        std::fs::write(with_suffix(&exe, suffix), suffix.as_bytes()).unwrap();
    }
    let target = Target::new(Kind::Tarball, &exe);
    clean_up(&target, true);
    assert!(with_suffix(&exe, ".old").exists(), "kept for one run");
    assert!(!with_suffix(&exe, ".new").exists());
    assert!(
        !with_suffix(&with_suffix(&exe, ".new"), ".stage").exists(),
        "the folder an unpacked macOS update works in"
    );
    assert!(!with_suffix(&exe, ".stage").exists());
    clean_up(&target, false);
    assert!(
        !with_suffix(&exe, ".old").exists(),
        "gone after the first run"
    );
}

#[test]
fn a_half_finished_swap_is_undone_before_the_old_version_opens() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("prowave");
    let old = with_suffix(&exe, ".old");
    std::fs::write(&old, b"old").unwrap();
    let target = Target::new(Kind::Tarball, &exe);
    ensure_program(&target).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"old");
    assert!(!old.exists(), "the old version moved back into place");
    // With a program in place nothing changes.
    std::fs::write(&exe, b"new").unwrap();
    ensure_program(&target).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
}

#[test]
fn a_rename_that_keeps_failing_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let dest = dir.path().join("dest");
    assert!(rename_with_retry(&missing, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn suffixes_are_added_to_the_whole_name() {
    let p = with_suffix(Path::new("C:/x/prowave.exe"), ".new");
    assert!(p.to_string_lossy().ends_with("prowave.exe.new"));
}

#[test]
fn hashes_are_lower_case_hex() {
    let mut h = Sha256::new();
    h.update(b"abc");
    assert_eq!(
        hex(&h.finalize()),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// Talks to GitHub: `cargo test -p prowave-studio live -- --ignored`.
#[test]
#[ignore]
fn live_check_against_github() {
    let text = {
        let mut r = agent(Duration::from_secs(15))
            .get(&format!(
                "https://api.github.com/repos/{REPO}/releases?per_page=10"
            ))
            .call()
            .unwrap();
        r.body_mut().read_to_string().unwrap()
    };
    // Every kind of file the program installs is in the real release, with its checksum.
    for kind in ALL_KINDS {
        let release = parse_releases(&text, "0.0.1", Some(kind))
            .unwrap()
            .expect("a newer release");
        assert!(parse_version(&release.version).is_some());
        assert!(release.page.starts_with("https://github.com/"));
        let asset = release.asset.expect("the file of this kind");
        assert!(kind.matches(&asset.name), "{}", asset.name);
        assert!(asset.sha256.is_some(), "GitHub publishes the checksum");
    }
    let get = |kind| parse_releases(&text, "0.0.1", Some(kind)).unwrap().unwrap();
    let dir = tempfile::tempdir().unwrap();

    // Windows: the whole path, over a stand-in for the running program.
    let release = get(Kind::Windows);
    let asset = release.asset.clone().unwrap();
    let zip = dir.path().join("update.zip");
    let got = download(&asset, &zip, &Progress::default()).unwrap();
    assert_eq!(Some(got), asset.sha256);
    unpack_exe(&zip, &dir.path().join("prowave.exe.new")).unwrap();
    let exe = dir.path().join("prowave.exe");
    std::fs::write(&exe, b"the running program").unwrap();
    let target = Target::new(Kind::Windows, &exe);
    let staged = stage_for(&release, &Progress::default(), &target, &|_| false).unwrap();
    let Staged::Ready(plan) = staged else {
        panic!("the Windows update is ready to apply");
    };
    assert_eq!(plan.staged, with_suffix(&exe, ".new"));
    apply(&plan, &|_| false).unwrap();
    assert!(std::fs::metadata(&exe).unwrap().len() > 1_000_000);
    assert_eq!(
        std::fs::read(with_suffix(&exe, ".old")).unwrap(),
        b"the running program"
    );

    // macOS and Linux: the real files unpack the way the installer expects.
    let mac = get(Kind::Mac).asset.unwrap();
    let mac_zip = dir.path().join("mac.zip");
    assert_eq!(
        Some(download(&mac, &mac_zip, &Progress::default()).unwrap()),
        mac.sha256
    );
    let app = dir.path().join("Pro Wave.app.new");
    unpack_app(&mac_zip, &app).unwrap();
    assert!(app.join("Contents/MacOS/prowave").is_file());
    let linux = get(Kind::Tarball).asset.unwrap();
    let tgz = dir.path().join("linux.tar.gz");
    assert_eq!(
        Some(download(&linux, &tgz, &Progress::default()).unwrap()),
        linux.sha256
    );
    let program = dir.path().join("prowave.new");
    unpack_from_tarball(&tgz, &program).unwrap();
    assert!(std::fs::metadata(&program).unwrap().len() > 1_000_000);

    // A package is downloaded whole and checked, ready for the package manager.
    let deb_release = get(Kind::Deb);
    let deb_target = Target::new(Kind::Deb, "/usr/bin/prowave");
    let staged = stage_for(&deb_release, &Progress::default(), &deb_target, &|n| {
        n == "pkexec"
    })
    .unwrap();
    let Staged::Ready(plan) = staged else {
        panic!("a .deb is ready for pkexec");
    };
    let deb_asset = deb_release.asset.unwrap();
    assert!(plan.staged.to_string_lossy().ends_with(&deb_asset.name));
    let bytes = std::fs::read(&plan.staged).unwrap();
    assert_eq!(bytes.len() as u64, deb_asset.size);
    assert_eq!(&bytes[..7], b"!<arch>", "a real .deb");
    std::fs::remove_file(&plan.staged).unwrap();
}
