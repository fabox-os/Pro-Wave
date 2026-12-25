//! Mix > Dolby Atmos…: the room on or off, what the monitoring plays of it, and how each
//! track goes into it (Logic: Project Settings > Spatial Audio and the Atmos plug-in).

use super::placeable;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
/// Which of the two windows are open.
#[derive(Default)]
pub struct State {
    pub settings: bool,
    /// The track the 3D Object Panner shows.
    pub panner: Option<usize>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.settings || self.panner.is_some()
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    checkable: &[],
    enabled: |label, p, _| {
        label == LABELS[0] || p.tracks.get(p.selected_track).is_some_and(placeable)
    },
    apply: |label, p, s| {
        if label == LABELS[0] {
            s.file_menu.atmos.settings = true;
        } else {
            s.file_menu.atmos.panner = Some(p.selected_track);
        }
    },
    window: Some(WindowId::Atmos),
    ..Feature::NONE
};

const LABELS: &[&str] = &["Dolby Atmos…", "3D Object Panner…"];
