//! Help > About Pro Wave: the version, the licence and the credits.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;

/// Where the program's source is.
pub const HOME: &str = "https://github.com/fabox-os/Pro-Wave";

/// The entries run here.
const LABELS: &[&str] = &["About Pro Wave"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.show_about = true,
    window: Some(WindowId::About),
    ..Feature::NONE
};
