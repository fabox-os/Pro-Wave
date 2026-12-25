//! What the Plugin Manager lists: everything installed, whatever its format, and what the
//! project uses that is not.
use crate::hosted_plugins::{self, Scan};
use crate::i18n::tr;
use crate::model::Project;
use crate::plugins;
use crate::vamp;

/// One plug-in of the table.
#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub format: String,
    pub vendor: String,
    /// In samples, of a plug-in in use; empty otherwise.
    pub latency: String,
    /// A CLAP, VST3, LV2 or Audio Unit plug-in, which can be turned off.
    pub hosted: Option<hosted_plugins::PluginInfo>,
}

impl Entry {
    /// Whether the entry is one of `vendor`'s (`None`: everyone's) and its name or its
    /// manufacturer holds `search`.
    pub fn matches(&self, vendor: Option<&str>, search: &str) -> bool {
        let query = search.trim().to_lowercase();
        vendor.is_none_or(|v| v.eq_ignore_ascii_case(&self.vendor))
            && (query.is_empty()
                || self.name.to_lowercase().contains(&query)
                || self.vendor.to_lowercase().contains(&query))
    }
}

/// Everything installed: hosted plug-ins, LADSPA effects and Vamp analysers, by manufacturer.
pub fn entries(
    hosted: &[hosted_plugins::PluginInfo],
    ladspa: &plugins::Catalog,
    vamp_catalog: &vamp::Catalog,
) -> Vec<Entry> {
    let loaded = hosted_plugins::loaded();
    let mut all: Vec<Entry> = hosted
        .iter()
        .map(|info| Entry {
            latency: loaded
                .iter()
                .find(|(name, format, _)| name == &info.name && *format == info.format)
                .map_or(String::new(), |(_, _, samples)| samples.to_string()),
            name: info.name.clone(),
            format: if info.instrument {
                format!("{} · {}", info.format.name(), tr("Instrument"))
            } else {
                info.format.name().to_string()
            },
            vendor: info.vendor.clone(),
            hosted: Some(info.clone()),
        })
        .collect();
    all.extend(ladspa.effects().map(|info| Entry {
        name: info.name.clone(),
        format: "LADSPA".to_string(),
        vendor: info.maker.clone(),
        latency: String::new(),
        hosted: None,
    }));
    all.extend(vamp_catalog.plugins.iter().map(|info| Entry {
        name: info.name.clone(),
        format: "Vamp".to_string(),
        vendor: info.maker.clone(),
        latency: String::new(),
        hosted: None,
    }));
    all.sort_by_cached_key(|e| (e.vendor.to_lowercase(), e.name.to_lowercase()));
    all
}

/// The manufacturers of `entries`, which are sorted by manufacturer, each once.
pub fn vendors(entries: &[Entry]) -> Vec<&str> {
    let mut vendors: Vec<&str> = entries.iter().map(|i| i.vendor.as_str()).collect();
    vendors.sort_by_key(|v| v.to_lowercase());
    vendors.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    vendors
}

/// Whether a scan of any format is still running.
pub fn scanning() -> bool {
    matches!(hosted_plugins::scan_status(), Scan::Running(..))
        || plugins::catalog().scanning
        || vamp::catalog().scanning
}

/// Starts the scans that have not run yet and lists what is known so far.
pub fn installed() -> Vec<Entry> {
    hosted_plugins::scan(false);
    plugins::ensure_scanned();
    vamp::ensure_scanned();
    entries(
        &hosted_plugins::catalog(),
        &plugins::catalog(),
        &vamp::catalog(),
    )
}

/// The plug-ins the project uses that are not installed here, once each: name and format.
pub fn not_found(p: &Project) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let inserts = p
        .tracks
        .iter()
        .flat_map(|t| t.inserts.iter())
        .chain(p.master_inserts.iter());
    for insert in inserts {
        let used = if insert.hosted != 0 && hosted_plugins::missing(insert.hosted) {
            hosted_plugins::info(insert.hosted).map(|i| (i.name, i.format.name().to_string()))
        } else if let Some(id) = insert.plugin {
            plugins::lookup(id)
                .filter(|r| plugins::resolve_library(r).is_none())
                .map(|r| (r.name, "LADSPA".to_string()))
        } else {
            None
        };
        if let Some(used) = used {
            if !found.contains(&used) {
                found.push(used);
            }
        }
    }
    found
}

/// Why a file did not scan, as the Plug-in Manager says it.
pub fn why(failure: &hosted_plugins::Failure) -> String {
    let reason = match failure.reason {
        hosted_plugins::Reason::Failed => tr("Crashed or could not be read"),
        hosted_plugins::Reason::TimedOut => tr("Took too long"),
    };
    if failure.quarantined() {
        format!(
            "{reason}. {}",
            tr("Left alone after failing more than three times")
        )
    } else {
        reason.to_string()
    }
}

/// Whether a LADSPA or Vamp library was left alone, which Retry Failed Plug-ins tries again.
pub fn any_skipped() -> bool {
    !plugins::catalog().skipped.is_empty() || !vamp::catalog().skipped.is_empty()
}

/// Retry Failed Plug-ins.
pub fn retry_failed() {
    plugins::rescan(true);
    vamp::rescan(true);
}

/// Rescan: every format again.
pub fn rescan() {
    hosted_plugins::scan(true);
    plugins::rescan(false);
    vamp::rescan(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_include_vamp_analysers() {
        let mut vamp_catalog = vamp::Catalog::default();
        vamp_catalog.plugins.push(prowave_vamp::PluginInfo {
            api_version: 2,
            identifier: "vamp-example:rms".into(),
            name: "Test RMS".into(),
            description: "A test analyser".into(),
            maker: "Pro Wave".into(),
            plugin_version: 1,
            copyright: "CC0".into(),
            input_domain: prowave_vamp::InputDomain::Time,
            parameters: Vec::new(),
            programs: Vec::new(),
        });
        let found = entries(&[], &plugins::Catalog::default(), &vamp_catalog);
        assert!(
            found
                .iter()
                .any(|e| e.name == "Test RMS" && e.format == "Vamp"),
            "the analyser is in the catalog"
        );
        assert_eq!(vendors(&found), ["Pro Wave"]);
        assert!(found[0].matches(Some("pro wave"), " rms "));
        assert!(!found[0].matches(Some("other"), ""));
        assert!(!found[0].matches(None, "reverb"));
    }
}
