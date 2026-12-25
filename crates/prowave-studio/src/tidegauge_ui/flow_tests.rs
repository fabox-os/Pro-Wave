
use super::*;

#[test]
fn a_k_bar_puts_its_zero_that_many_decibels_under_full_scale() {
    // K-20: a level of -20 dBFS sits at the zero, which is 40 of the 52 dB up the bar.
    let zero = k_fraction(-20.0, 20);
    assert!((zero - 40.0 / 52.0).abs() < 1e-6);
    assert!(k_fraction(-12.0, 12) - zero < 1e-6);
    assert_eq!(k_fraction(-200.0, 14), 0.0);
    assert_eq!(k_fraction(10.0, 14), 1.0);
    assert_eq!(k_zone(-21.0, 20), Zone::Under);
    assert_eq!(k_zone(-18.0, 20), Zone::Over);
    assert_eq!(k_zone(-10.0, 20), Zone::Hot);
}
