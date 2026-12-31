//! Command-line tools for existing, read-only Logic bundle inspection and safe copy operations.
//! They reuse the importer crate; no second parser or writer is introduced.
use prowave_logicx_import::{copy, set_metadata, verify, Changes};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
enum Cmd {
    Verify(PathBuf),
    Copy(PathBuf, PathBuf),
    Set(PathBuf, PathBuf, Changes),
}

/// None means this is an ordinary GUI launch. Invalid tool usage never launches a window.
fn parse(args: &[OsString]) -> Option<Result<Cmd, String>> {
    let flag = args.first()?.to_str()?;
    match flag {
        "--logicx-verify" => Some(match args {
            [_, path] => Ok(Cmd::Verify(path.into())),
            _ => Err("Usage: prowave --logicx-verify <project.logicx>".into()),
        }),
        "--logicx-copy" => Some(match args {
            [_, src, dst] => Ok(Cmd::Copy(src.into(), dst.into())),
            _ => Err("Usage: prowave --logicx-copy <source.logicx> <new.logicx>".into()),
        }),
        "--logicx-set" => Some((|| {
            let [_, src, dst, options @ ..] = args else {
                return Err("Usage: prowave --logicx-set <source.logicx> <new.logicx> [--tempo BPM] [--meter N/D]".into());
            };
            let mut changes = Changes::default();
            let (pairs, remainder) = options.as_chunks::<2>();
            for pair in pairs {
                let key = pair[0].to_str().ok_or("invalid option")?;
                let value = pair[1].to_str().ok_or("invalid option value")?;
                match key {
                    "--tempo" if changes.tempo.is_none() => {
                        changes.tempo = Some(value.parse::<f64>().map_err(|_| "invalid tempo")?);
                    }
                    "--meter" if changes.numerator.is_none() => {
                        let (n, d) = value.split_once('/').ok_or("meter must be N/D")?;
                        changes.numerator =
                            Some(n.parse::<u32>().map_err(|_| "invalid numerator")?);
                        changes.denominator =
                            Some(d.parse::<u32>().map_err(|_| "invalid denominator")?);
                    }
                    _ => return Err(format!("unknown or repeated option: {key}")),
                }
            }
            if !remainder.is_empty() || (changes.tempo.is_none() && changes.numerator.is_none()) {
                return Err("provide a complete --tempo and/or --meter option".into());
            }
            Ok(Cmd::Set(src.into(), dst.into(), changes))
        })()),
        _ => None,
    }
}

fn describe(path: &Path) -> Result<(bool, String), String> {
    let report = verify(path).map_err(|e| e.to_string())?;
    let info = &report.info;
    let mut output = format!(
        "Logic project: {}\nTempo: {:.3} BPM; meter: {}; active alternative: {}\nFiles: {}; bytes: {}; plists: {}/{}\nActive strips: {}/{}, plugins: {}\nMIDI regions: {}; notes: {}; audio regions: {}\nAudio files present: {}/{}; referenced files: {}\n",
        info.name, info.tempo, info.time_signature.as_deref().unwrap_or("unknown"), info.alternative,
        report.files, report.bytes, report.plists_read, report.plists, report.active_strips,
        report.strips, report.plugins, report.midi_regions, report.midi_notes, report.audio_regions,
        report.audio_files_present, report.audio_files, report.referenced_files.len(),
    );
    for problem in &report.problems {
        output.push_str(&format!("Warning: {problem}\n"));
    }
    if report.ok() {
        output.push_str("No problems detected in the decoded bundle.\n");
    }
    Ok((report.ok(), output))
}

fn execute(cmd: Cmd) -> Result<(bool, String), String> {
    match cmd {
        Cmd::Verify(path) => describe(&path),
        Cmd::Copy(src, dst) => {
            let report = copy(&src, &dst).map_err(|e| e.to_string())?;
            Ok((true,format!("Copied and verified {} files ({} bytes) to {}. {} links skipped.\nOriginal remains unchanged.\n",report.files,report.bytes,dst.display(),report.links_skipped.len())))
        }
        Cmd::Set(src, dst, changes) => {
            let report = set_metadata(&src, &dst, &changes).map_err(|e| e.to_string())?;
            Ok((true,format!("Created {}. Metadata: {:.3} BPM; meter: {}; alternative {}.\nOnly the copied metadata was edited; arrangement bytes and original remain unchanged.\n",dst.display(),report.info.tempo,report.info.time_signature.as_deref().unwrap_or("unknown"),report.alternative)))
        }
    }
}

pub(crate) fn run(args: &[OsString]) -> Option<i32> {
    let cmd = parse(args)?;
    Some(match cmd.and_then(execute) {
        Ok((ok, output)) => {
            print!("{output}");
            if ok {
                0
            } else {
                1
            }
        }
        Err(error) => {
            eprintln!("{error}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn tools_parse_paths_with_spaces_and_leave_normal_launch_alone() {
        assert!(parse(&args(&["Song.prowave"])).is_none());
        assert_eq!(
            parse(&args(&[
                "--logicx-copy",
                "My Song.logicx",
                "New Song.logicx"
            ]))
            .unwrap()
            .unwrap(),
            Cmd::Copy("My Song.logicx".into(), "New Song.logicx".into())
        );
        let parsed = parse(&args(&[
            "--logicx-set",
            "A",
            "B",
            "--tempo",
            "98.5",
            "--meter",
            "3/4",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(
            parsed,
            Cmd::Set(
                "A".into(),
                "B".into(),
                Changes {
                    tempo: Some(98.5),
                    numerator: Some(3),
                    denominator: Some(4)
                }
            )
        );
    }

    #[test]
    fn malformed_or_duplicated_options_refuse_to_launch_or_write() {
        for words in [
            vec!["--logicx-copy", "A"],
            vec!["--logicx-set", "A", "B"],
            vec!["--logicx-set", "A", "B", "--meter", "3"],
            vec!["--logicx-set", "A", "B", "--tempo", "90", "--tempo", "120"],
            vec!["--logicx-set", "A", "B", "--unexpected", "1"],
        ] {
            assert!(parse(&args(&words)).unwrap().is_err());
        }
    }

    #[test]
    fn verify_copy_and_set_reuse_bundle_reader_without_touching_source() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Source.logicx");
        let alt = source.join("Alternatives/000");
        std::fs::create_dir_all(&alt).unwrap();
        let metadata = br#"<?xml version="1.0"?><plist version="1.0"><dict><key>tempo</key><real>96</real><key>timeSignature</key><string>4/4</string></dict></plist>"#;
        std::fs::write(alt.join("MetaData.plist"), metadata).unwrap();
        let mut data = vec![0u8; 24];
        data[..4].copy_from_slice(&[0x23, 0x47, 0xc0, 0xab]);
        std::fs::write(alt.join("ProjectData"), &data).unwrap();
        let (_, msg) = execute(Cmd::Verify(source.clone())).unwrap();
        assert!(msg.contains("96.000 BPM"));
        let copied = temp.path().join("Copy.logicx");
        assert!(
            execute(Cmd::Copy(source.clone(), copied.clone()))
                .unwrap()
                .0
        );
        assert!(execute(Cmd::Copy(source.clone(), copied)).is_err());
        let edited = temp.path().join("Edited.logicx");
        let (_, msg) = execute(Cmd::Set(
            source.clone(),
            edited.clone(),
            Changes {
                tempo: Some(110.0),
                numerator: Some(3),
                denominator: Some(4),
            },
        ))
        .unwrap();
        assert!(msg.contains("110.000 BPM"));
        assert_eq!(std::fs::read(alt.join("MetaData.plist")).unwrap(), metadata);
        assert_eq!(
            std::fs::read(edited.join("Alternatives/000/ProjectData")).unwrap(),
            data
        );
    }
}
