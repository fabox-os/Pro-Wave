//! What the Tape Delay's window shows in any interface, on the 2000 x 1058 grid of its design:
//! the five knobs, the line of the dry sound and where each repeat falls on it.

/// The knobs: the parameter, its label and its centre.
pub const KNOBS: [(usize, &str, f32); 5] = [
    (0, "Time", 220.0),
    (1, "Feedback", 510.0),
    (2, "Tone", 800.0),
    (3, "Ping-Pong", 1090.0),
    (4, "Mix", 1380.0),
];
pub const KNOB_Y: f32 = 846.0;

/// The line's ends.
pub const LINE_X0: f32 = 130.0;
pub const LINE_X1: f32 = 1662.0;
pub const LINE_Y: f32 = 486.0;
/// The line starts at 0 ms at `LINE_ZERO`; a millisecond is `PX_PER_MS` design units.
const LINE_ZERO: f32 = 161.0;
const PX_PER_MS: f32 = 0.9787;

/// One repeat on the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeat {
    /// Where it falls on the line.
    pub x: f32,
    pub ms: f32,
    /// How strongly it is drawn, 0.35 to 1.
    pub level: f32,
}

/// The repeats of a delay of `time` ms that fall on the line: the first is as loud as the
/// feedback lets it be, each next one fainter.
pub fn repeats(time: f32, feedback: f32) -> Vec<Repeat> {
    (1..=64)
        .map(|k| {
            let ms = time * k as f32;
            let strength = feedback.powi(k - 1).clamp(0.0, 1.0);
            Repeat {
                x: LINE_ZERO + ms * PX_PER_MS,
                ms,
                level: 0.35 + 0.65 * strength,
            }
        })
        .take_while(|r| r.x <= LINE_X1 + 4.0)
        .collect()
}

/// The figures at the line's end.
pub fn readout(time: f32, feedback: f32) -> String {
    format!("{time:.0} ms · fb {:.0}%", feedback * 100.0)
}
