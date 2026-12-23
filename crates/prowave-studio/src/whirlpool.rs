//! Whirlpool, the cycle area: the strip along the top of the ruler.
//!
//! - A click toggles Cycle mode.
//! - A drag on the middle of the cycle band moves it; a drag on its left or right edge moves that
//!   locator alone; a drag anywhere else in the strip draws a new cycle.
//! - Every position snaps as the Snap menu says (bars, beats, divisions or ticks), not always to
//!   bars.
//!
//! Navigate > Move Locators Forward / Backward by Cycle Length move the whole cycle by its own
//! length.
pub use crate::model::Project;

/// Navigate > Move Locators Forward / Backward by Cycle Length: the cycle moves by its own length
/// (not before the start of the song).
pub fn move_by_length(p: &mut Project, forward: bool) {
    let len = p.cycle_end - p.cycle_start;
    if len <= 0.0 {
        return;
    }
    let start = if forward {
        p.cycle_end
    } else {
        (p.cycle_start - len).max(0.0)
    };
    p.cycle_start = start;
    p.cycle_end = start + len;
}

/// Whether Move Locators Backward by Cycle Length can move the cycle (it is not at the start).
pub fn can_move_back(p: &Project) -> bool {
    p.cycle_start > 1e-9 && p.cycle_end > p.cycle_start
}
