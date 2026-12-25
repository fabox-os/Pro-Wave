//! The Marker track (Logic Pro: Global Tracks > Marker): each marker is a named, coloured
//! section from its start to the next marker. What a pointer and a menu do with them.
use crate::model::Project;
use crate::rgb::Rgb;

/// The longest name a marker can be given.
pub const MAX_NAME: usize = 64;

/// What a menu or a double click asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Rename(usize),
    Color(usize, Rgb),
    Delete(usize),
}

/// Gives marker `i` the name typed, unless it is empty.
pub fn rename(p: &mut Project, i: usize, name: &str) {
    let name = name.trim();
    if let Some(marker) = p.markers.get_mut(i).filter(|_| !name.is_empty()) {
        marker.name = name.to_string();
    }
}

/// Carries out a choice about a marker. Renaming is the interface's: it puts up its field.
pub fn run(p: &mut Project, action: Action) {
    match action {
        Action::Color(i, color) => {
            if let Some(marker) = p.markers.get_mut(i) {
                marker.color = color;
            }
        }
        Action::Delete(i) => {
            if i < p.markers.len() {
                p.markers.remove(i);
            }
        }
        Action::Rename(_) => {}
    }
}

/// Moves marker `i` to `beat`, already snapped; the order is put right with
/// [`Project::tidy_markers`] when the drag ends.
pub fn move_to(p: &mut Project, i: usize, beat: f64) {
    if let Some(marker) = p.markers.get_mut(i) {
        marker.beat = beat.max(0.0);
    }
}
