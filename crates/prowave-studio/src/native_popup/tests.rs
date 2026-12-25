
use super::*;

#[test]
fn the_builders_say_what_a_line_is() {
    assert_eq!(
        Item::action("Open", 1),
        Item::Action {
            text: "Open".into(),
            enabled: true,
            checked: false,
            action: 1
        }
    );
    assert!(matches!(
        Item::checked("Pre Fader", true, 2),
        Item::Action { checked: true, .. }
    ));
    assert!(matches!(
        Item::action("Post Pan", 3).enabled(false),
        Item::Action { enabled: false, .. }
    ));
    assert!(matches!(
        Item::action("No Send", 4).enabled(false),
        Item::Action { enabled: false, .. }
    ));
    assert!(matches!(
        Item::sub("Bus", vec![Item::action("Bus 1", 5)]).enabled(false),
        Item::Sub { enabled: false, .. }
    ));
}
