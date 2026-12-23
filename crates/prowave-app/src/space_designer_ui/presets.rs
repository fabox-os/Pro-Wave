//! The Space Designer's presets, the mastering ones included.

use super::*;

/// The settings a preset of the Sampled IR tab sets: the response and its natural length. The
/// mix, the stereo and the output EQ stay as they are.
pub(crate) fn preset_params(base: &[f32; MAX_FX_PARAMS], index: usize) -> [f32; MAX_FX_PARAMS] {
    let mut p = *base;
    let defaults = FxKind::Reverb.defaults();
    let index = index.min(IR_NAMES.len() - 1);
    let secs = prowave_engine::ir_seconds(index);
    p[sd::IR_TYPE] = 0.0;
    p[sd::IR_INDEX] = index as f32;
    // Length only cuts: it is left above the response, so the whole room is heard.
    p[sd::LENGTH] = secs.max(defaults[sd::LENGTH]);
    p[sd::DECAY] = secs;
    p[sd::SIZE] = defaults[sd::SIZE];
    p[sd::INIT_LEVEL] = defaults[sd::INIT_LEVEL];
    p[sd::ATTACK] = defaults[sd::ATTACK].min(secs * 1000.0 * 0.05);
    p[sd::END_LEVEL] = defaults[sd::END_LEVEL];
    p[sd::IR_OFFSET] = 0.0;
    p[sd::REVERSE] = 0.0;
    p
}

/// The mastering presets: a little reverb on the master bus that glues and widens the mix.
pub(crate) const MASTERING_PRESETS: [&str; 3] = [
    "Mastering Glue - Small Room",
    "Mastering Plate - Vocal Sheen",
    "Mastering Wide Hall",
];

/// The settings of mastering preset `index`: a small wet level, the dry sound at 0 dB, a short
/// exponential decay that ends near silence, and the Predelay that keeps transients clear.
pub(crate) fn mastering_preset(index: usize) -> [f32; MAX_FX_PARAMS] {
    let mut p = FxKind::Reverb.defaults();
    p[sd::IR_TYPE] = 0.0;
    p[sd::QUALITY] = 1.0;
    p[sd::DRY] = 0.0;
    p[sd::VOLUME_ENV] = 1.0;
    p[sd::INIT_LEVEL] = 100.0;
    p[sd::ATTACK] = 10.0;
    p[sd::CURVE] = 1.0;
    p[sd::END_LEVEL] = 5.0;
    p[sd::OUTPUT_EQ] = 1.0;
    match index {
        0 => {
            // Small Room, 0.5 s: tight and clean, the bass nearly mono and the air widened.
            p[sd::IR_INDEX] = 2.0;
            p[sd::PREDELAY] = 15.0;
            p[sd::LENGTH] = 0.8;
            p[sd::SIZE] = 100.0;
            p[sd::XOVER] = 700.0;
            p[sd::LO_SPREAD] = 60.0;
            p[sd::HI_SPREAD] = 110.0;
            p[sd::WET] = -20.0;
            p[sd::DECAY] = 0.8;
            p[sd::FILTER_ENV] = 1.0;
            p[sd::FILTER_START] = 20_000.0;
            p[sd::FILTER_END] = 8_000.0;
            p[sd::OUT_LO] = -2.0;
            p[sd::OUT_HI] = -1.0;
        }
        1 => {
            // Plate: a sheen on the vocal, with the top of the reverb taken down 1 dB.
            p[sd::IR_INDEX] = 3.0;
            p[sd::PREDELAY] = 20.0;
            p[sd::LENGTH] = 1.2;
            p[sd::SIZE] = 110.0;
            p[sd::WET] = -18.0;
            p[sd::DECAY] = 1.2;
            p[sd::OUT_LO] = 0.0;
            p[sd::OUT_HI] = -1.0;
        }
        _ => {
            // Hall, 2.0 s cut to 1.5 s: wide and very quiet.
            p[sd::IR_INDEX] = 5.0;
            p[sd::PREDELAY] = 15.0;
            p[sd::LENGTH] = 1.5;
            p[sd::SIZE] = 100.0;
            p[sd::LO_SPREAD] = 70.0;
            p[sd::HI_SPREAD] = 120.0;
            p[sd::WET] = -25.0;
            p[sd::DECAY] = 1.5;
            p[sd::FILTER_ENV] = 1.0;
            p[sd::FILTER_START] = 20_000.0;
            p[sd::FILTER_END] = 8_000.0;
            p[sd::OUT_LO] = -2.0;
            p[sd::OUT_HI] = -1.0;
        }
    }
    FxKind::Reverb.clamp_params(p)
}
