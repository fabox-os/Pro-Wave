//! What a loop that follows the project is: the key and tempo it was made in and how it is
//! brought to the project's. Making the copies is the app's `loops`.
pub mod adapt;
pub mod doc;
pub mod link;

pub use adapt::LoopKey;

use crate::model::Project;

/// Transposes the software-instrument loops to the project key. Says whether one moved.
pub fn shift_notes(p: &mut Project) -> bool {
    let key = p.key;
    let mut moved = false;
    for region in p.tracks.iter_mut().flat_map(|t| &mut t.regions) {
        let shift = region.params.loop_key.map_or(0, |k| k.shift_to(key) as i8);
        if region.params.loop_shift != shift {
            region.params.loop_shift = shift;
            moved = true;
        }
    }
    moved
}
