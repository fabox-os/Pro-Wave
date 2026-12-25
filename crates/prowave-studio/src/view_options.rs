//! What the View menu shows or hides in the Tracks area: the track headers, the ruler, the
//! grid, the markers in the ruler and the advanced tools.
use crate::global_tracks::Shown;
use crate::menu_features::Feature;
pub use crate::model::Project;
use crate::ViewState;

#[derive(Debug)]
pub struct ViewOptions {
    pub track_header: bool,
    pub ruler: bool,
    /// The bar and beat lines behind the regions.
    pub grid: bool,
    /// Marker flags in the ruler.
    pub markers: bool,
    /// The automation, Flex, second tool, drag mode and waveform zoom controls of the
    /// Tracks toolbar.
    pub advanced_tools: bool,
    /// The global tracks View > Show Global Tracks hid, to bring back.
    pub hidden_globals: Option<Shown>,
    /// The global tracks Show Single Global Track put away.
    pub single_global: Option<Shown>,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            track_header: true,
            ruler: true,
            grid: true,
            markers: true,
            advanced_tools: true,
            hidden_globals: None,
            single_global: None,
        }
    }
}

/// The entries run here.
pub const LABELS: &[&str] = &[
    "Show Track Header",
    "Show Ruler",
    "Show Grid",
    "Show Markers",
    "Show Advanced Tools",
];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked,
    apply,
    ..Feature::NONE
};

fn flag<'a>(o: &'a mut ViewOptions, label: &str) -> Option<&'a mut bool> {
    Some(match label {
        "Show Track Header" => &mut o.track_header,
        "Show Ruler" => &mut o.ruler,
        "Show Grid" => &mut o.grid,
        "Show Markers" => &mut o.markers,
        "Show Advanced Tools" => &mut o.advanced_tools,
        _ => return None,
    })
}

fn checked(label: &str, _: &Project, s: &ViewState) -> bool {
    let o = &s.view;
    match label {
        "Show Track Header" => o.track_header,
        "Show Ruler" => o.ruler,
        "Show Grid" => o.grid,
        "Show Markers" => o.markers,
        "Show Advanced Tools" => o.advanced_tools,
        _ => false,
    }
}

fn apply(label: &str, _: &mut Project, s: &mut ViewState) {
    if let Some(on) = flag(&mut s.view, label) {
        *on = !*on;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
