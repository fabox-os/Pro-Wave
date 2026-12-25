
use super::*;

#[test]
fn every_entry_of_a_module_is_in_a_menu_and_runs_in_one_module_only() {
    let entries = crate::menus::all_entries();
    let mut seen: Vec<&str> = Vec::new();
    for f in FEATURES {
        for label in f.labels {
            assert!(entries.contains(label), "{label} is in no menu");
            assert!(!seen.contains(label), "{label} is run twice");
            seen.push(label);
        }
        for label in f.checkable {
            assert!(
                f.labels.contains(label),
                "{label} is not one of its entries"
            );
        }
    }
}
