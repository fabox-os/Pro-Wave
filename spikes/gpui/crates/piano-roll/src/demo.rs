//! A four-bar Am F C G loop: block chords, an arpeggio on top and a bass line.

use crate::model::*;

pub fn demo_roll() -> Roll {
    let mut r = Roll::new(PPQ / 4, BAR_TICKS * 4);
    let chords: [[u8; 3]; 4] = [[57, 60, 64], [53, 57, 60], [55, 60, 64], [55, 59, 62]];
    let bass: [u8; 4] = [45, 41, 48, 43];
    let mut seed = 7u32;
    let mut vel = |base: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (base + (seed >> 24) % 24) as u8
    };
    for (bar, chord) in chords.iter().enumerate() {
        let t0 = bar as u32 * BAR_TICKS;
        for p in chord {
            r.insert(*p, t0, PPQ * 2 - 30, vel(70));
            r.insert(*p, t0 + PPQ * 2, PPQ * 2 - 30, vel(60));
        }
        r.insert(bass[bar], t0, PPQ, vel(95));
        r.insert(bass[bar], t0 + PPQ * 2, PPQ, vel(88));
        for (k, p) in chord.iter().cycle().take(8).enumerate() {
            r.insert(p + 12, t0 + k as u32 * PPQ / 2, PPQ / 2, vel(80));
        }
    }
    r
}
