
use super::*;

#[test]
fn the_setting_is_added_to_what_the_system_reports() {
    let mut delay = RecordingDelay::default();
    assert_eq!(delay.compensation_us(12_000, 48_000), 12_000);
    delay.samples = 96;
    assert_eq!(delay.compensation_us(12_000, 48_000), 14_000);
    delay.samples = -960;
    assert_eq!(delay.compensation_us(12_000, 48_000), 0, "never negative");
    assert_eq!((parse("-5"), parse("999999"), parse("x")), (-5, MOST, 0));
}

#[test]
fn a_measurement_is_shown_and_can_be_used() {
    // Measured with an input at twice the engine's rate (48 kHz).
    let measured = Measurement {
        sample_rate: 96_000,
        reported_frames: 1_000,
        offset_frames: 480,
        confidence: 0.9,
    };
    assert_eq!(found_text(&measured, 48_000).0, 240);
}
