//! File > Bounce > Tracks in Place… (Logic's Bounce Track in Place, also in the Mix menu):
//! renders each selected track to audio on a new audio track below it, and leaves, mutes or
//! deletes the original. The render is offline; nothing changes unless every file was written.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::render_queue::RenderQueue;
use crate::ViewState;
use prowave_export::Normalize;

const LABELS: &[&str] = &["Tracks in Place…"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Options>,
    pub running: Option<(RenderQueue, Plan)>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.running.is_some()
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }
}

/// What happens to the track that was bounced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Leave,
    Mute,
    Delete,
}

#[derive(Clone)]
pub struct Options {
    /// The new track's name; used when one track is bounced.
    pub name: String,
    pub source: Source,
    pub bypass_effects: bool,
    pub automation: bool,
    /// Render on until what rings after the last region has died away.
    pub tail: bool,
    pub normalize: Normalize,
}

pub struct Plan {
    pub options: Options,
    pub tracks: Vec<Planned>,
}

pub struct Planned {
    pub index: usize,
    pub name: String,
    /// What the track held, to see at the end that it still does.
    pub regions: Vec<crate::bounce::RegionContent>,
    pub start_beat: f64,
}

/// The selected tracks that can be rendered.
pub fn selected(p: &Project, s: &ViewState) -> Vec<usize> {
    s.tracks
        .selected_tracks(p)
        .into_iter()
        .filter(|&i| {
            p.tracks.get(i).is_some_and(|t| {
                !t.regions.is_empty()
                    && !matches!(
                        t.kind,
                        TrackKind::Vca
                            | TrackKind::Folder
                            | TrackKind::Aux
                            | TrackKind::ExternalMidi
                    )
            })
        })
        .collect()
}

pub fn options_for(p: &Project, tracks: &[usize]) -> Options {
    let name = match tracks {
        [one] => format!("{}_bip", p.tracks[*one].name),
        _ => String::new(),
    };
    Options {
        name,
        source: Source::Mute,
        bypass_effects: false,
        automation: true,
        tail: true,
        normalize: Normalize::Off,
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && !selected(p, s).is_empty(),
    apply: |_, p, s| s.file_menu.in_place.dialog = Some(options_for(p, &selected(p, s))),
    window: Some(WindowId::BounceTracks),
    ..Feature::NONE
};
