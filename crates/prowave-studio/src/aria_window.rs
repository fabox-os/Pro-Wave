//! Window > Aria: the window of [`crate::aria_track`], which writes the words and shapes the
//! voice of the selected Aria region.
use crate::menu_features::Feature;

const LABELS: &[&str] = &["Aria"];

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| s.aria.open = true,
    ..Feature::NONE
};

#[cfg(test)]
mod tests {
    use crate::model::Project;
    use crate::ViewState;

    #[test]
    fn the_window_entry_opens_the_aria_window() {
        let mut p = Project::demo();
        let mut s = ViewState::new();
        assert!(crate::menus::enabled("Aria", &p, &s));
        crate::menus::apply("Aria", &mut p, &mut s);
        assert!(s.aria.open);
    }
}
