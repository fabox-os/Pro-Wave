use super::*;

/// Whether track `i` is a pad of a closed stack, and so has no strip in the Mixer.
pub fn hidden(p: &Project, i: usize) -> bool {
    p.tracks.get(i).is_some_and(|t| t.pad.is_some()) && p.hidden_by_fold(i)
}
