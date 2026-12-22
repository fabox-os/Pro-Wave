//! Listing what is installed. Listing a CLAP, VST3 or LV2 file runs its code, so the app does
//! it in a child process with a time limit ([`scan_in_child`]): a file that crashes, hangs or
//! refuses costs that file, not the session.

use crate::{clap, vst3, Error, Format, PluginInfo};
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The command-line flag of the scanning child process: `<program> --scan-plugin <format>
/// <path>`.
pub const SCAN_ARG: &str = "--scan-plugin";
/// The most a child's list is read (a file with thousands of plug-ins stays well under it).
const MAX_LIST: u64 = 1 << 20;

/// The plug-ins inside one CLAP, VST3 or LV2 file. This loads the file and runs its code.
pub fn scan_file(format: Format, path: &Path) -> Result<Vec<PluginInfo>, Error> {
    match format {
        Format::Clap => clap::scan(path),
        Format::Vst3 => vst3::scan(path),
        Format::AudioUnit => Err(Error::Unsupported),
        #[cfg(target_os = "linux")]
        Format::Lv2 => crate::lv2::scan(path),
        #[cfg(not(target_os = "linux"))]
        Format::Lv2 => Err(Error::Unsupported),
    }
}

/// The Audio Units the system knows (none off macOS). This runs no plug-in code.
pub fn scan_audio_units() -> Vec<PluginInfo> {
    #[cfg(target_os = "macos")]
    {
        crate::au::scan()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// What listing one file in a child process gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanOutcome {
    /// The child finished and listed these (possibly none).
    Listed(Vec<PluginInfo>),
    /// It was not done within the time limit and was ended.
    TimedOut,
    /// It ended without finishing: a crash, a refusal, or it could not be started.
    Failed,
}

/// Lists the file at `path` with `program` (the app itself, or any program that calls
/// [`serve_scan_if_requested`] first thing), giving it at most `timeout`.
pub fn scan_in_child(
    program: &Path,
    format: Format,
    path: &Path,
    timeout: Duration,
) -> ScanOutcome {
    let mut command = Command::new(program);
    command
        .arg(SCAN_ARG)
        .arg(format.name())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::sandbox::hide_console(&mut command);
    let Ok(mut child) = command.spawn() else {
        return ScanOutcome::Failed;
    };
    // The output is read on its own thread so a chatty plug-in cannot fill the pipe and stall.
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.take(MAX_LIST).read_to_end(&mut bytes);
            let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return ScanOutcome::TimedOut;
            }
        }
    }
    // A process the plug-in started could hold the pipe open: the text is not waited for long.
    let text = rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
    // Without the last line the child did not finish: what it listed is not trusted.
    if !text.lines().any(|line| line == "done") {
        return ScanOutcome::Failed;
    }
    ScanOutcome::Listed(
        text.lines()
            .filter_map(|line| parse_info_line(line, format, path))
            .collect(),
    )
}

/// One line of a child's list (and of a cache of it): tabs and line ends in a name become
/// spaces.
pub fn info_line(info: &PluginInfo) -> String {
    let field = |text: &str| text.replace(['\t', '\n', '\r'], " ");
    format!(
        "plugin\t{}\t{}\t{}\t{}",
        field(&info.id),
        field(&info.name),
        field(&info.vendor),
        u8::from(info.instrument)
    )
}

/// Reads a line written by [`info_line`] for the file at `path`.
pub fn parse_info_line(line: &str, format: Format, path: &Path) -> Option<PluginInfo> {
    let mut parts = line.split('\t');
    if parts.next() != Some("plugin") {
        return None;
    }
    Some(PluginInfo {
        format,
        id: parts.next()?.to_string(),
        name: parts.next()?.to_string(),
        vendor: parts.next().unwrap_or_default().to_string(),
        path: path.to_path_buf(),
        instrument: parts.next() == Some("1"),
    })
}

/// The scanning child process: when the arguments are `--scan-plugin <format> <path>`, lists
/// that file's plug-ins on standard output and returns true (the caller then exits). The child
/// is restricted the same way a plug-in's own process is (see [`restrict_this_process`]).
///
/// [`restrict_this_process`]: crate::restrict_this_process
pub fn serve_scan_if_requested(args: &[OsString]) -> bool {
    let Some(at) = args.iter().position(|a| a == SCAN_ARG) else {
        return false;
    };
    let format = args
        .get(at + 1)
        .and_then(|f| Format::from_name(&f.to_string_lossy()));
    if let (Some(format), Some(path)) = (format, args.get(at + 2)) {
        crate::sandbox::restrict_this_process();
        match scan_file(format, Path::new(path)) {
            Ok(found) => {
                for info in &found {
                    println!("{}", info_line(info));
                }
                println!("done");
            }
            Err(error) => eprintln!("{error}"),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_reads_back_what_was_written() {
        let info = PluginInfo {
            format: Format::Vst3,
            id: "00FF".into(),
            name: "A\tSynth".into(),
            vendor: "Maker".into(),
            path: "/plug-ins/a.vst3".into(),
            instrument: true,
        };
        let read = parse_info_line(&info_line(&info), Format::Vst3, &info.path);
        assert_eq!(read.as_ref().map(|i| i.name.as_str()), Some("A Synth"));
        assert_eq!(read.map(|i| i.instrument), Some(true));
        let old = parse_info_line("plugin\tid\tName\tVendor", Format::Clap, &info.path);
        assert_eq!(
            old.map(|i| i.instrument),
            Some(false),
            "a cache without the column"
        );
    }
}
