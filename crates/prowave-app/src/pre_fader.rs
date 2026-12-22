//! Mix > Pre-Fader Metering (Logic Pro): the level meters show the signal after the effects of a
//! strip but before its fader and pan, so lowering a fader does not move its meter.
use crate::engine_sync::EngineSync;
use crate::menu_features::Feature;
use crate::mixer::Meters;
use crate::model::Project;
use crate::UiState;

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.pre_fader_metering,
    apply,
    ..Feature::NONE
};

const LABELS: &[&str] = &["Pre-Fader Metering"];

fn apply(_label: &str, _p: &mut Project, s: &mut UiState) {
    s.pre_fader_metering = !s.pre_fader_metering;
}

/// Puts the pre-fader levels on the meters when Pre-Fader Metering is on.
pub(crate) fn fill(meters: &mut Meters, sync: &mut EngineSync, s: &UiState) {
    if s.pre_fader_metering {
        (meters.tracks, meters.master) = sync.pre_fader_meters(meters.tracks.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_entry_turns_pre_fader_metering_on_and_off() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(!(FEATURE.checked)("Pre-Fader Metering", &p, &s));
        apply("Pre-Fader Metering", &mut p, &mut s);
        assert!((FEATURE.checked)("Pre-Fader Metering", &p, &s));
        apply("Pre-Fader Metering", &mut p, &mut s);
        assert!(!s.pre_fader_metering);
    }
}
