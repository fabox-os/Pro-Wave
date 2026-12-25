//! The Remix FX pads: hold and drag on a pad for its effect; across is the first value of the
//! effect and up is the second.
use prowave_engine::live::{Pad, Remix};

/// The names of the pads, in the order of [`prowave_engine::live::Remix`].
pub const NAMES: [&str; 4] = ["Gater", "Filter", "Repeater", "Reverse"];

/// The pads of `remix`, in the order of [`NAMES`].
pub fn pads(remix: &mut Remix) -> [&mut Pad; 4] {
    [
        &mut remix.gate,
        &mut remix.filter,
        &mut remix.repeater,
        &mut remix.reverse,
    ]
}

/// The pad as it is now: `at` is where it is held (0 to 1 across and up), if it is.
pub fn next(pad: Pad, at: Option<(f32, f32)>, latch: bool) -> Pad {
    match at {
        Some((x, y)) => Pad { on: true, x, y },
        None => Pad {
            on: pad.on && latch,
            ..pad
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_is_on_while_held_and_latch_keeps_it() {
        let held = next(Pad::default(), Some((0.25, 0.75)), false);
        assert!(held.on && held.x == 0.25 && held.y == 0.75);
        assert!(!next(held, None, false).on);
        assert!(next(held, None, true).on);
        assert!(!next(Pad::default(), None, true).on, "never on by itself");
    }
}
