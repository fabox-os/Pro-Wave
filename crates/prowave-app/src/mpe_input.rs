//! Record > MPE Input: record each note of an MPE controller with its own channel, so its
//! pitch bend, pressure and timbre stay with it. A controller that sends the MPE
//! Configuration Message turns it on by itself (Logic sets this per track as MIDI Mono Mode).
use crate::menu_features::Feature;

const LABELS: &[&str] = &["MPE Input"];

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: LABELS,
    checked: |_, _, s| s.rec.mpe(),
    apply: |_, _, s| {
        let on = !s.rec.mpe();
        s.rec.set_mpe(on);
    },
    ..Feature::NONE
};

#[cfg(test)]
mod tests {
    use crate::model::Project;
    use crate::UiState;

    #[test]
    fn the_entry_switches_mpe_input() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(!crate::menus::checked("MPE Input", &p, &s));
        crate::menus::apply("MPE Input", &mut p, &mut s);
        assert!(crate::menus::checked("MPE Input", &p, &s) && s.rec.mpe());
    }
}
