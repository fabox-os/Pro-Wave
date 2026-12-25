
use super::*;

#[test]
fn every_settings_entry_of_the_menus_opens_its_tab() {
    let mut seen = Vec::new();
    for label in crate::menus::all_entries() {
        if let Some(tab) = SettingsTab::from_menu(label) {
            seen.push(tab);
        }
    }
    for tab in SettingsTab::ALL {
        assert!(seen.contains(&tab), "{tab:?} has a menu entry");
    }
}
