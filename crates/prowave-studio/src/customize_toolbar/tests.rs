
use super::*;

#[test]
fn every_choice_is_a_menu_entry_and_the_defaults_are_choices() {
    let entries = crate::menus::all_entries();
    let choices: Vec<&str> = CHOICES.iter().copied().flatten().copied().collect();
    for label in &choices {
        assert!(entries.contains(label), "{label} is not a menu entry");
    }
    assert!(DEFAULT.iter().all(|l| choices.contains(l)));
}

#[test]
fn the_choice_is_read_back_in_the_order_of_the_groups() {
    let mut bar = Toolbar::default();
    bar.set("Undo", false);
    bar.set("Save", true);
    let back = Toolbar::from_text(&bar.to_text());
    let got: Vec<Vec<&str>> = back.groups().collect();
    assert_eq!(got[0], vec!["Redo"]);
    assert_eq!(got[2], vec!["Save"]);
    assert_eq!(
        Toolbar::from_text("Nonsense\nUndo\nUndo\n").items,
        vec!["Undo"]
    );
    assert_eq!(Toolbar::from_text("").groups().count(), 0);
}
