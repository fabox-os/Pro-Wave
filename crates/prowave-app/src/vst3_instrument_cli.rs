//! Child-process discovery and preflight for an explicitly selected VST3 instrument.
//! No plug-in runs in the UI process just to enumerate or validate its classes.
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct ConfigRequest {
    pub state_hex: String,
    pub changes: Vec<(u32, f32)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Parameter {
    pub index: u32,
    pub name: String,
    pub value: f32,
}
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ConfigResponse {
    pub state_hex: String,
    pub parameters: Vec<Parameter>,
}

/// Explicit local choice; never infer or load an executable from an unapproved project.
pub(crate) fn path_format(path: &Path) -> &'static str {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("clap"))
    {
        "clap"
    } else {
        "vst3"
    }
}

#[cfg(target_pointer_width = "64")]
fn scan_infos(path: &Path) -> Result<Vec<prowave_plugin_host::PluginInfo>, String> {
    use prowave_plugin_host::{ExperimentalInstrument, Format};
    let format = if path_format(path) == "clap" {
        Format::Clap
    } else {
        Format::Vst3
    };
    ExperimentalInstrument::scan(format, path).map_err(|e| e.to_string())
}

#[cfg(target_pointer_width = "64")]
fn scan(path: &Path) -> Result<(), String> {
    let entries = scan_infos(path)?;
    let format = path_format(path);
    let list:Vec<_>=entries.iter().map(|info|serde_json::json!({
        "format":format,"class_id":info.id,"name":info.name,"vendor":info.vendor,"path":info.path,
    })).collect();
    println!(
        "{}",
        serde_json::to_string(&list).map_err(|e| e.to_string())?
    );
    Ok(())
}

#[cfg(target_pointer_width = "64")]
fn validate(path: &Path, class: &str, request: ConfigRequest) -> Result<(), String> {
    use prowave_plugin_host::{ExperimentalInstrument, SongPosition};
    let entries = scan_infos(path)?;
    let info = entries
        .iter()
        .find(|info| info.id == class)
        .ok_or("Instrument class not found")?;
    let mut instrument =
        ExperimentalInstrument::load(info, 48000., 64).map_err(|e| e.to_string())?;
    if !prowave_project::Vst3InstrumentDoc::valid_state_hex(&request.state_hex) {
        return Err("invalid instrument state".into());
    }
    if !request.state_hex.is_empty() {
        let hex = &request.state_hex;
        let state = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if !instrument.load_state(&state) {
            return Err("Instrument state refused".into());
        }
    }
    if !request.changes.is_empty() && !instrument.configure(&request.changes) {
        return Err("Instrument parameters refused".into());
    }
    let mut l = [0.; 64];
    let mut r = [0.; 64];
    instrument
        .process_with_controls(&mut l, &mut r, &[], &[], &[], &SongPosition::default())
        .map_err(|e| format!("Instrument preflight: {e:?}"))?;
    let state = instrument
        .save_state()
        .filter(|s| s.len() <= prowave_project::Vst3InstrumentDoc::MAX_STATE_BYTES)
        .map(|s| s.iter().map(|b| format!("{b:02x}")).collect::<String>())
        .unwrap_or_default();
    if (!request.changes.is_empty() || !request.state_hex.is_empty()) && state.is_empty() {
        return Err("The instrument cannot serialize its state without losing settings".into());
    }
    let parameters = instrument
        .parameters()
        .into_iter()
        .take(128)
        .enumerate()
        .map(|(index, p)| Parameter {
            index: index as u32,
            name: p.name,
            value: instrument.parameter(index),
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string(&ConfigResponse {
            state_hex: state,
            parameters
        })
        .map_err(|e| e.to_string())?
    );
    Ok(())
}

#[cfg(not(target_pointer_width = "64"))]
fn scan(_path: &Path) -> Result<(), String> {
    Err("VST3 instrument beta requires a 64-bit build".into())
}
#[cfg(not(target_pointer_width = "64"))]
fn validate(_path: &Path, _class: &str, _request: ConfigRequest) -> Result<(), String> {
    Err("VST3 instrument beta requires a 64-bit build".into())
}

pub fn run(args: &[OsString]) -> Option<i32> {
    let cmd = args.first()?.to_str()?;
    let result = match cmd {
        "--scan-vst3-instruments" => match args {
            [_, path] => scan(Path::new(path)),
            _ => Err("expected one VST3 file or bundle".into()),
        },
        "--validate-vst3-instrument" => match args {
            [_, path, class] => class
                .to_str()
                .ok_or("invalid VST3 class id".into())
                .and_then(|id| validate(Path::new(path), id, ConfigRequest::default())),
            _ => Err("expected VST3 file or bundle and class id".into()),
        },
        "--configure-vst3-instrument" => match args {
            [_, path, class] => (|| {
                use std::io::Read;
                let mut bytes = Vec::new();
                std::io::stdin()
                    .take(1_048_577)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 1_048_576 {
                    return Err("configuration too large".into());
                }
                let request: ConfigRequest =
                    serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                validate(
                    Path::new(path),
                    class.to_str().ok_or("invalid class")?,
                    request,
                )
            })(),
            _ => Err("expected VST3 path and class".into()),
        },
        _ => return None,
    };
    Some(match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_commands_open_native_plugins() {
        assert_eq!(run(&["arbitrary.vst3".into()]), None);
        assert_eq!(run(&["--scan-vst3-instruments".into()]), Some(1));
        assert_eq!(
            run(&["--validate-vst3-instrument".into(), "fixture.vst3".into()]),
            Some(1)
        );
    }
}
