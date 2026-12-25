//! A hosted plug-in in a project file: what finds it again, and its state.
use super::PluginInfo;
use prowave_project::PluginDoc;

/// The largest plug-in state read back from a project file, in bytes.
const MAX_STATE: usize = 64 * 1024 * 1024;

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// The bytes of `text` written by [`hex`]; `None` for anything else or a state too large.
pub(super) fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) || text.len() / 2 > MAX_STATE {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// Plug-in `plugin` as a file keeps it; `None` for a number the rack does not have.
pub fn doc(plugin: u32) -> Option<PluginDoc> {
    let info = super::info(plugin)?;
    Some(PluginDoc {
        format: info.format.name().into(),
        id: info.id,
        name: info.name,
        vendor: info.vendor,
        path: info.path.to_string_lossy().into_owned(),
        state: super::state(plugin)
            .map(|state| hex(&state))
            .unwrap_or_default(),
        ..Default::default()
    })
}

/// A plug-in from a file, put in the session's rack with its state; its number. The plug-in is
/// found by its format and id among the installed ones when the scan knows it, else at the
/// path the file names; one that is not installed keeps its slot (and its state, for the next
/// save). A format this version does not know gives `None`.
pub fn from_doc(d: &PluginDoc, instrument: bool) -> Option<u32> {
    let format = super::Format::from_name(&d.format)?;
    let info = super::find(format, &d.id).unwrap_or_else(|| PluginInfo {
        format,
        id: d.id.clone(),
        name: d.name.clone(),
        vendor: d.vendor.clone(),
        path: std::path::PathBuf::from(&d.path),
        instrument,
    });
    let state = unhex(&d.state).filter(|state| !state.is_empty());
    Some(super::add(&info, state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_written_and_read_in_hexadecimal() {
        assert_eq!(hex(&[0, 171, 255]), "00abff");
        assert_eq!(unhex("00abFF"), Some(vec![0, 171, 255]));
        assert_eq!(unhex("0"), None);
        assert_eq!(unhex("zz"), None);
        assert_eq!(unhex("éé"), None);
    }

    #[test]
    fn a_plug_in_that_is_not_here_keeps_what_the_file_said_of_it() {
        let saved = PluginDoc {
            format: "CLAP".into(),
            id: "org.test.elsewhere".into(),
            name: "Elsewhere".into(),
            vendor: "Somebody".into(),
            path: "/nonexistent/elsewhere.clap".into(),
            state: "010203".into(),
            ..Default::default()
        };
        let plugin = from_doc(&saved, true).expect("a known format");
        assert_eq!(doc(plugin), Some(saved.clone()));
        assert!(crate::hosted_plugins::info(plugin).is_some_and(|i| i.instrument));
        let unknown = PluginDoc {
            format: "Rack Extension".into(),
            ..saved
        };
        assert_eq!(from_doc(&unknown, false), None);
    }
}
