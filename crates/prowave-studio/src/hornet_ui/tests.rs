use super::*;
use prowave_engine::FxKind;

#[test]
fn shift_makes_the_fine_setting() {
    for t in [Turn::Smooth, Turn::Steps, Turn::Switch] {
        assert!(sensitivity(t, true) < sensitivity(t, false) * 0.3);
    }
}

#[test]
fn dials_settle_on_their_own_values() {
    let ratio = &FxKind::FetComp.params()[idx::RATIO];
    assert_eq!(settle(Turn::Steps, ratio, 2.4), 2.0);
    assert_eq!(settle(Turn::Steps, ratio, 9.0), 4.0);
    let link = &FxKind::FetComp.params()[idx::LINK];
    assert_eq!(settle(Turn::Switch, link, 0.49), 0.0);
    assert_eq!(settle(Turn::Switch, link, 0.5), 1.0);
    let input = &FxKind::FetComp.params()[idx::INPUT];
    assert_eq!(settle(Turn::Smooth, input, 3.3), 3.3);
}
