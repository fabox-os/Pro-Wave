//! The channel strip's plug-ins: the installed Audio Units with their saved settings, and
//! what stands in for the stock ones.
use super::*;

/// The inserts of a strip, in slot order. Audio Units are hosted with their saved state; stock
/// plug-ins become the effect of the same name, with default settings, when Pro Wave has one.
/// Instruments are not hosted, so the track keeps Pro Wave's own instrument.
pub(super) fn inserts_of(
    strip: &logic::Track,
    report: &mut Report,
    lookup: Lookup<'_>,
    unread: &mut Unread,
) -> Vec<Insert> {
    let mut out = Vec::new();
    for slot in &strip.plugins {
        if slot.bypass.is_none() {
            unread.mute_solo_bypass = true;
        }
        match slot.format {
            logic::PluginFormat::AudioUnit => {
                let Some(id) = au_id(slot) else {
                    report.notes.push(trf(
                        "{}: the plug-in {} has no codes, so it is not carried over",
                        &[&strip.name, &slot.name],
                    ));
                    continue;
                };
                if slot.au_type.is_some_and(|t| AU_INSTRUMENT.contains(&t)) {
                    report.notes.push(trf(
                        "{}: the instrument {} is not hosted yet, so the track keeps Pro Wave's default instrument",
                        &[&strip.name, &slot.name],
                    ));
                    continue;
                }
                let found = lookup(Format::AudioUnit, &id);
                let vendor = slot.vendor.clone().unwrap_or_else(|| manufacturer(slot));
                if found.is_none() {
                    report.missing.push((slot.name.clone(), vendor.clone()));
                }
                let info = found.unwrap_or_else(|| PluginInfo {
                    format: Format::AudioUnit,
                    id,
                    name: slot.name.clone(),
                    vendor,
                    path: PathBuf::new(),
                    instrument: false,
                });
                if slot.state.as_ref().is_some_and(|s| !s.is_empty()) {
                    report.with_settings += 1;
                }
                // The state goes to the plug-in exactly as the project stores it.
                let mut insert = Insert::new_hosted(hosted_plugins::add(&info, slot.state.clone()));
                if let Some(bypass) = slot.bypass {
                    insert.bypass = bypass;
                }
                out.push(insert);
            }
            logic::PluginFormat::Stock => {
                if let Some(kind) = FxKind::from_name(&slot.name) {
                    let mut insert = Insert::new(kind);
                    if let Some(bypass) = slot.bypass {
                        insert.bypass = bypass;
                    }
                    out.push(insert);
                }
                report.stock.push(stock_label(&slot.name));
            }
            logic::PluginFormat::Unknown => report.notes.push(trf(
                "{}: the plug-in {} is in a format Pro Wave does not know, so it is not carried over",
                &[&strip.name, &slot.name],
            )),
        }
    }
    out.truncate(prowave_engine::MAX_INSERTS);
    out
}

/// The Audio Unit id of a slot: `type:subtype:manufacturer`, each code as eight lowercase hex
/// digits in reading order, as the scan writes it. `None` when the slot has no codes.
pub(super) fn au_id(slot: &logic::PluginSlot) -> Option<String> {
    Some(format!(
        "{}:{}:{}",
        hex(slot.au_type?),
        hex(slot.au_subtype?),
        hex(slot.au_manufacturer?)
    ))
}

/// The name a stock plug-in is listed by. The reader gives Sample Delay the eight-letter name
/// that Logic stores it under.
pub(super) fn stock_label(name: &str) -> String {
    match name {
        "SmpleDly" => "Sample Delay".to_string(),
        other => other.to_string(),
    }
}

pub(super) fn hex(code: [u8; 4]) -> String {
    code.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// The vendor to show for a plug-in whose vendor the reader does not know: its manufacturer code
/// as written in the project (for example `FabF`).
pub(super) fn manufacturer(slot: &logic::PluginSlot) -> String {
    slot.au_manufacturer
        .map(|code| String::from_utf8_lossy(&code).into_owned())
        .unwrap_or_default()
}
