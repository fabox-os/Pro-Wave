//! The Signature track (Logic Pro: Global Tracks > Signature): each block is a time signature
//! that holds until the next one. Bar 1 is the song's own, which cannot move or be deleted.
use crate::model::Project;

/// One block: the 1-based bar it starts at and its signature.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Block {
    pub bar: u32,
    pub num: u8,
    pub den: u8,
}

pub fn blocks(p: &Project) -> Vec<Block> {
    std::iter::once(Block {
        bar: 1,
        num: p.sig.0,
        den: p.sig.1,
    })
    .chain(p.sig_changes.iter().map(|c| Block {
        bar: c.bar,
        num: c.num,
        den: c.den,
    }))
    .collect()
}

/// The 1-based bar whose line is nearest to `beat`.
fn bar_line(p: &Project, beat: f64) -> u32 {
    let line = p.sigs().nearest_bar_line(beat);
    p.beats_to_bar(line).round() as u32 + 1
}

/// A new signature change at the bar line nearest to `beat`, with the signature that was in
/// force there. Returns its bar, `None` when the bar is the first or has a change already.
pub fn add_at(p: &mut Project, beat: f64) -> Option<u32> {
    let bar = bar_line(p, beat);
    if bar < 2 || p.sig_changes.iter().any(|c| c.bar == bar) {
        return None;
    }
    let sig = p.signature_of_bar(bar - 1);
    p.set_signature_from(bar, sig);
    Some(bar)
}

/// Moves the change at bar `from` to the bar at `beat`, unless one is there already. Returns
/// the bar the change is at now.
pub fn drag_to(p: &mut Project, from: u32, beat: f64) -> u32 {
    let to = p.beats_to_bar(beat).round() as u32 + 1;
    let taken = p.sig_changes.iter().any(|c| c.bar == to);
    if from < 2 || to < 2 || to == from || taken {
        return from;
    }
    let Some(change) = p.sig_changes.iter_mut().find(|c| c.bar == from) else {
        return from;
    };
    change.bar = to;
    p.sig_changes.sort_by_key(|c| c.bar);
    p.song_rev += 1;
    to
}

/// The signature in force in the block at `bar`.
pub fn at(p: &Project, bar: u32) -> (u8, u8) {
    p.signature_of_bar(bar.saturating_sub(1))
}

/// What the editor of the block at `bar` chose.
pub fn set(p: &mut Project, bar: u32, sig: (u8, u8)) {
    if sig != at(p, bar) {
        p.set_signature_from(bar, sig);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_added_moved_and_never_onto_another_or_the_first_bar() {
        let mut p = Project::empty();
        assert_eq!(add_at(&mut p, 0.5), None, "bar 1 is the song's own");
        assert_eq!(add_at(&mut p, 8.1), Some(3));
        assert_eq!(add_at(&mut p, 8.0), None);
        assert_eq!(add_at(&mut p, 16.0), Some(5));
        assert_eq!(drag_to(&mut p, 3, 16.0), 3, "taken");
        assert_eq!(drag_to(&mut p, 3, 0.0), 3, "not onto bar 1");
        assert_eq!(drag_to(&mut p, 3, 24.0), 7);
        let bars: Vec<u32> = blocks(&p).iter().map(|b| b.bar).collect();
        assert_eq!(bars, [1, 5, 7]);
        set(&mut p, 5, (3, 4));
        assert_eq!(at(&p, 5), (3, 4));
    }
}
