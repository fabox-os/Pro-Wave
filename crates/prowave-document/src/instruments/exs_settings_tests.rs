use prowave_exs::{ByteOrder, Parameters};

use super::*;

fn instrument(values: &[(u16, i16)]) -> Instrument {
    Instrument {
        name: "Test".into(),
        byte_order: ByteOrder::Little,
        zones: Vec::new(),
        groups: Vec::new(),
        samples: Vec::new(),
        parameters: values.iter().copied().collect::<Parameters>(),
    }
}

/// The six numbers of matrix row `row` (0 to 9).
fn row(row: u16, dest: i16, source: i16, via: i16, low: i16, high: i16) -> Vec<(u16, i16)> {
    let base = id::MATRIX + 6 * row;
    vec![
        (base, dest),
        (base + 1, source),
        (base + 2, via),
        (base + 3, low),
        (base + 4, high),
    ]
}

fn wired(s: &SamplerSettings) -> Vec<(ModSource, ModSource, ModDest, f32)> {
    s.matrix
        .iter()
        .filter(|m| m.dest != ModDest::None)
        .map(|m| (m.source, m.via, m.dest, m.amount))
        .collect()
}

#[test]
fn an_instrument_without_parameters_has_no_settings() {
    assert_eq!(settings(&instrument(&[])), None);
}

#[test]
fn filter_voices_bend_and_the_second_envelope_are_read() {
    let s = settings(&instrument(&[
        (id::FILTER_ON, 1),
        (id::FILTER_TYPE, 4),
        (id::FILTER_CUTOFF, 500),
        (id::FILTER_RESONANCE, 250),
        (id::VOICES, 99),
        (id::PITCH_BEND_UP, 12),
        (id::ENV_ATTACK[1], 94),
        (id::ENV_SUSTAIN[1], 127),
    ]))
    .expect("settings");
    assert!(s.filter.on && !s.filter.four_pole);
    assert_eq!(s.filter.mode, FilterMode::HighPass);
    // Half way up is the middle octave of 20 Hz to 20 kHz.
    assert!(
        (s.filter.cutoff_hz - 632.45).abs() < 0.1,
        "{}",
        s.filter.cutoff_hz
    );
    assert_eq!(s.filter.resonance, 0.25);
    assert_eq!((s.voices, s.bend_range), (32, 12));
    assert!((s.env2.attack - 3.0).abs() < 0.05);
    assert_eq!(s.env2.sustain, 1.0);
    let lp24 = settings(&instrument(&[(id::FILTER_ON, 1), (id::FILTER_TYPE, 0)])).expect("lp");
    assert!(lp24.filter.four_pole && lp24.filter.mode == FilterMode::LowPass);
    assert_eq!(lp24.filter.cutoff_hz, 20_000.0, "open when not said");
}

#[test]
fn matrix_rows_become_slots_with_their_via() {
    let mut values = row(
        0,
        raw::DEST_CUTOFF,
        raw::SOURCE_VELOCITY,
        raw::SOURCE_OFF,
        600,
        600,
    );
    // LFO 1 to pitch, growing with the wheel from nothing to 100 cents.
    values.extend(row(
        1,
        raw::DEST_PITCH,
        raw::SOURCE_LFO1,
        raw::SOURCE_MOD_WHEEL,
        0,
        520,
    ));
    // A via at its lowest already gives some: two slots.
    values.extend(row(
        2,
        raw::DEST_VOLUME,
        raw::SOURCE_ENV2,
        raw::SOURCE_VELOCITY,
        250,
        750,
    ));
    // Key to cutoff is key tracking; unknown sources and destinations are left out.
    values.extend(row(
        3,
        raw::DEST_CUTOFF,
        raw::SOURCE_KEY,
        raw::SOURCE_OFF,
        1000,
        1000,
    ));
    values.extend(row(4, 2, raw::SOURCE_VELOCITY, raw::SOURCE_OFF, 100, 100));
    values.extend(row(5, raw::DEST_PAN, -7, raw::SOURCE_OFF, 100, 100));
    let s = settings(&instrument(&values)).expect("settings");
    assert_eq!(s.filter.key_track, 1.0);
    assert_eq!(
        wired(&s),
        [
            (ModSource::Velocity, ModSource::None, ModDest::Cutoff, 1.0),
            (
                ModSource::Lfo1,
                ModSource::ModWheel,
                ModDest::Pitch,
                100.0 / 2400.0
            ),
            (ModSource::Env2, ModSource::None, ModDest::Volume, 0.25),
            (ModSource::Env2, ModSource::Velocity, ModDest::Volume, 0.5),
        ]
    );
}

#[test]
fn lfos_the_matrix_uses_take_their_rate_wave_and_fade() {
    let mut values = row(
        0,
        raw::DEST_PAN,
        raw::SOURCE_LFO2,
        raw::SOURCE_OFF,
        500,
        500,
    );
    values.extend(row(
        1,
        raw::DEST_PITCH,
        raw::SOURCE_LFO3,
        raw::SOURCE_OFF,
        1000,
        1000,
    ));
    values.extend([
        (id::LFO_RATE[1], 12),
        (id::LFO_WAVE[1], 7),
        (id::LFO_FADE[1], 1500),
        // LFO 3 stands still ("DC"), so its row does nothing.
        (id::LFO_RATE[2], 34),
    ]);
    let s = settings(&instrument(&values)).expect("settings");
    let l = s.lfos[1];
    assert!((l.rate_hz - 2.0).abs() < 1e-3);
    assert_eq!((l.shape, l.fade, l.key_sync), (LfoShape::Sine, 1.5, false));
    assert_eq!(
        wired(&s),
        [(ModSource::Lfo2, ModSource::None, ModDest::Pan, 0.5)]
    );
}

#[test]
fn inversion_flips_lfos_and_is_left_out_for_unipolar_sources() {
    let mut values = row(
        0,
        raw::DEST_PAN,
        raw::SOURCE_LFO1,
        raw::SOURCE_OFF,
        500,
        500,
    );
    values.extend(row(
        1,
        raw::DEST_VOLUME,
        raw::SOURCE_VELOCITY,
        raw::SOURCE_OFF,
        500,
        500,
    ));
    // Source inversion switches of rows 1 and 2.
    values.extend([(0xe9, 1), (0xea, 1)]);
    let s = settings(&instrument(&values)).expect("settings");
    let got = wired(&s);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].3 < 0.0);
}
