
use super::*;

#[test]
fn learning_both_sounds_makes_the_curve() {
    let mut bank = prowave_fx::match_eq::default_bank();
    let mut bright = [-30.0; BANDS];
    bright[24] = -20.0;
    learned(&mut bank, Learning::Reference, &bright, 0.0);
    assert!(bank[CURVE..].iter().all(|v| *v == 0.0), "one is not enough");
    learned(&mut bank, Learning::Current, &[-30.0; BANDS], 0.0);
    assert!(bank[CURVE + 24] > 8.0, "{}", bank[CURVE + 24]);
    assert!(!recompute(&mut bank, 0.0), "nothing new");
    assert!(recompute(&mut bank, 100.0), "smoothing changes it");
}
