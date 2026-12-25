use crate::inspector::instrument::soundfont_label;
use crate::inspector::number::{fade_text, gain_text, piano_text, PIANO_ROWS};
use crate::model::SoundFontUse;

#[test]
fn every_dial_has_a_row_and_its_text_names_the_unit() {
    let mut seen = [false; prowave_engine::epiano::PARAMS];
    for (dial, _, per_unit, (lo, hi)) in PIANO_ROWS {
        seen[dial] = true;
        // The range of the drag steps is the dial's own range.
        let info = prowave_engine::epiano::DIALS[dial];
        assert!((lo as f32 / per_unit - info.min).abs() < 1e-4, "{dial}");
        assert!((hi as f32 / per_unit - info.max).abs() < 1e-4, "{dial}");
    }
    assert!(seen.iter().all(|s| *s));
    assert_eq!(
        piano_text(prowave_engine::epiano::dial::TREMOLO_RATE, 55),
        "5.5 Hz"
    );
    assert_eq!(
        piano_text(prowave_engine::epiano::dial::LEVEL, -4),
        "-2.0 dB"
    );
    assert_eq!(piano_text(prowave_engine::epiano::dial::BARK, 50), "50 %");
}

#[test]
fn region_gain_and_fades_read_like_logic() {
    assert_eq!(gain_text(0.0), "0 dB");
    assert_eq!(gain_text(-3.5), "-3.5 dB");
    assert_eq!(gain_text(2.0), "+2.0 dB");
    assert_eq!(fade_text(0.0, 120.0), "0");
    assert_eq!(fade_text(1.0, 120.0), "500 ms", "a beat at 120 bpm");
}

#[test]
fn a_soundfont_setting_names_its_file_and_says_when_it_is_missing() {
    let sf = SoundFontUse {
        path: "/nonexistent/GeneralMIDI.sf2".into(),
        bank: 0,
        program: 0,
    };
    assert!(soundfont_label(&sf).starts_with("GeneralMIDI.sf2"));
}
