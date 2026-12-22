//! The filters each pedal needs for its knobs, set when a knob or the slot changes.
use super::slot::Slot;
use crate::dsp::{Biquad, Shape};

/// A tone knob (0..10) as a low-pass frequency, 700 Hz to 11 kHz.
pub fn tone_hz(k: f32) -> f32 {
    700.0 * 2f32.powf(k / 2.5)
}

/// A boost or cut knob (0..10, flat at 5) in dB, ±`range`.
fn tilt(k: f32, range: f32) -> f32 {
    (k - 5.0) / 5.0 * range
}

pub fn tune(slot: &mut Slot, sr: f32) {
    let k = slot.live;
    let none = (Shape::Peak, 1_000.0, 1.0, 0.0);
    let low = |hz: f32| (Shape::Low, hz, 0.707, 0.0);
    let high = |hz: f32| (Shape::High, hz, 0.707, 0.0);
    let peak = |hz: f32, q: f32, db: f32| (Shape::Peak, hz, q, db);
    let low_shelf = |hz: f32, db: f32| (Shape::LowShelf, hz, 0.7, db);
    let high_shelf = |hz: f32, db: f32| (Shape::HighShelf, hz, 0.7, db);
    let filters = match slot.id {
        1 => [
            high(20.0 + 40.0 * k[2]),
            high_shelf(3_000.0, tilt(k[1], 12.0)),
            none,
            none,
        ],
        2 => [
            high(200.0),
            high_shelf(800.0 + 320.0 * k[1], 2.0 * k[0]),
            none,
            none,
        ],
        3 => [
            high((400.0 - 35.0 * k[2]).max(50.0)),
            low(tone_hz(k[1])),
            none,
            none,
        ],
        4 => [
            high(150.0),
            peak(900.0, 0.8, 2.0 * (k[2] - 3.0)),
            low(tone_hz(k[1])),
            none,
        ],
        5 => [
            low_shelf(250.0, tilt(k[2], 9.0)),
            low(tone_hz(k[1])),
            none,
            none,
        ],
        6 => [
            high(90.0),
            peak(700.0, 0.7, tilt(k[2], 12.0)),
            low(tone_hz(k[1])),
            none,
        ],
        7 => [
            high(100.0),
            low_shelf(150.0, tilt(k[1], 12.0)),
            high_shelf(3_000.0, tilt(k[2], 12.0)),
            low(7_000.0),
        ],
        8 => [high(60.0), low(tone_hz(k[1])), none, none],
        9 => [high(150.0), low(tone_hz(k[2])), none, none],
        11 => [low(tone_hz(k[1])), none, none, none],
        15 => {
            let range = 0.6 + 0.08 * k[2];
            let hz = 350.0 * 2f32.powf(k[0] / 10.0 * 2.7 * range);
            [(Shape::Band, hz, 1.0 + 1.2 * k[1], 0.0), none, none, none]
        }
        18 => [
            peak(100.0, 0.9, tilt(k[0], 12.0)),
            peak(400.0, 0.9, tilt(k[1], 12.0)),
            peak(1_600.0, 0.9, tilt(k[2], 12.0)),
            peak(6_400.0, 0.9, tilt(k[3], 12.0)),
        ],
        19 => [
            low_shelf(200.0, tilt(k[0], 15.0)),
            high_shelf(3_000.0, tilt(k[1], 15.0)),
            none,
            none,
        ],
        // Rotary: the drum takes the bottom, the horn the top.
        26 => [low(800.0), high(800.0), none, none],
        29 => [
            low(200.0 + 180.0 * k[2]),
            low(200.0 + 180.0 * k[2]),
            none,
            none,
        ],
        30 | 31 => [low(tone_hz(k[2])), none, none, none],
        32 | 35 => [low(tone_hz(k[2])), high(120.0), none, none],
        34 => [low(4_000.0), high(150.0), none, none],
        36 => [low(tone_hz(k[1])), high(200.0), none, none],
        37 => [low(tone_hz(k[1])), high(100.0), none, none],
        _ => return,
    };
    for ch in slot.filters.iter_mut() {
        for (f, (shape, hz, q, db)) in ch.iter_mut().zip(filters) {
            *f = f.retuned(Biquad::make(shape, hz, q, db, sr));
        }
    }
}
