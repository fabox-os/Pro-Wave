//! What the Chorus's window shows in any interface, on the 2000 x 1230 grid of its design: the
//! three knobs and the two voices its slow sweep pulls apart and together.

/// The knobs: the parameter, the small label above, the name below, the centre, and whether the
/// ring is gold.
pub const KNOBS: [(usize, &str, &str, f32, bool); 3] = [
    (0, "Rate", "Speed", 227.0, true),
    (1, "Depth", "Depth", 563.0, false),
    (2, "Mix", "Blend", 895.0, true),
];
pub const KNOB_Y: f32 = 980.0;

/// The line the voices part from.
pub const SWEEP_X0: f32 = 107.0;
pub const SWEEP_X1: f32 = 1908.0;
pub const SWEEP_Y: f32 = 556.0;
/// The seconds the picture of the sweep spans.
const WINDOW_SECONDS: f32 = 1.5;
/// The widest the two voices part, at the deepest setting.
const SPREAD: f32 = 130.0;

/// The two voices: from the one point they start at, they part and meet again as far as the
/// depth lets them, as often as the rate says.
pub fn voices(rate: f32, depth: f32) -> [Vec<(f32, f32)>; 2] {
    let amp = SPREAD * depth / 8.0;
    let n = 240;
    [-1.0f32, 1.0].map(|sign| {
        (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                let phase = std::f32::consts::TAU * rate * WINDOW_SECONDS * u;
                (
                    SWEEP_X0 + (SWEEP_X1 - SWEEP_X0) * u,
                    SWEEP_Y + sign * amp * phase.sin(),
                )
            })
            .collect()
    })
}

/// The figures under the voices.
pub fn readout(rate: f32, depth: f32) -> String {
    format!("{rate:.2} Hz · depth {depth:.1} ms")
}
