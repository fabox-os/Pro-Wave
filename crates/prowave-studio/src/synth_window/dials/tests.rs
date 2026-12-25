use super::{position, text, value_at};
use prowave_instruments::Kind;

#[test]
fn every_setting_goes_to_the_knob_and_back() {
    for kind in Kind::ALL {
        for spec in prowave_instruments::params(kind) {
            let v = value_at(spec, position(spec, spec.default));
            assert!(
                (v - spec.default).abs() <= (spec.max - spec.min) * 1e-4,
                "{} {}: {v} {}",
                kind.name(),
                spec.name,
                spec.default
            );
            assert_eq!(value_at(spec, 0.0), spec.min);
            assert!(!text(spec, spec.default).is_empty());
        }
    }
}
