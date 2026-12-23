//! File > Export > All Tracks as Audio Files… (also in the Mix menu): one audio file per track,
//! each the track alone with its channel strip and sends, all from the start of the song to the
//! end of its last region so they line up in another program. The master channel strip is left
//! out, as in Logic. Muted tracks are not exported.
use crate::bounce_output::FileKind;
use crate::bounce_output::Output;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::render_queue::RenderQueue;
use prowave_export::Dither;
use prowave_export::Normalize;
use prowave_export::Resolution;

const LABELS: &[&str] = &["All Tracks as Audio Files…"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Options>,
    pub queue: Option<RenderQueue>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.queue.is_some()
    }

    pub fn running(&self) -> bool {
        self.queue.is_some()
    }
}

#[derive(Clone, Copy)]
pub struct Options {
    /// The file type, resolution, dither and Normalize of every file.
    pub output: Output,
    pub bypass_effects: bool,
    pub automation: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            output: Output {
                kind: FileKind::Wave,
                resolution: Resolution::Int24,
                dither: Dither::Tpdf,
                normalize: Normalize::Off,
                split: false,
                bit_rate: 256,
                lossless: false,
            },
            bypass_effects: false,
            automation: true,
        }
    }
}

/// The tracks that have something to export.
pub fn tracks(p: &Project) -> Vec<usize> {
    let strip_only = |kind| {
        matches!(
            kind,
            TrackKind::Vca
                | TrackKind::Folder
                | TrackKind::Aux
                | TrackKind::Bus
                | TrackKind::Output
                | TrackKind::ExternalMidi
        )
    };
    p.tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| !strip_only(t.kind) && !t.mute && !t.regions.is_empty())
        .map(|(i, _)| i)
        .collect()
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && !tracks(p).is_empty(),
    apply: |_, _, s| s.file_menu.export.dialog = Some(Options::default()),
    window: Some(WindowId::ExportTracks),
    ..Feature::NONE
};

/// The copy of the project that plays track `track` alone, as the options ask.
pub fn alone(p: &Project, track: usize, options: Options) -> Project {
    let mut copy = p.clone();
    crate::bounce::solo_only(&mut copy.tracks, track);
    copy.master_inserts.clear();
    copy.master_vol = 1.0;
    for t in &mut copy.tracks {
        if options.bypass_effects {
            for insert in &mut t.inserts {
                insert.bypass = true;
            }
        }
        if !options.automation {
            t.auto.volume.clear();
            t.auto.pan.clear();
        }
    }
    copy
}

/// The song the export tests of this crate and of the interface start from.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use crate::model::{Note, Project, Region, RegionParams, TrackKind};

    /// Two instrument tracks with a note each, on an empty song.
    pub fn two_tracks() -> Project {
        let mut p = Project::empty();
        let region = |pitch| Region {
            name: "r".into(),
            start_bar: 1.0,
            len_bars: 1.0,
            notes: vec![Note {
                start: 0.0,
                len: 1.0,
                pitch,
                vel: 100,
                ..Default::default()
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: RegionParams::default(),
            auto: Default::default(),
            generated: None,
            aria: None,
            extra: Default::default(),
        };
        p.tracks[0].regions = vec![region(60)];
        let t = p.add_track(TrackKind::Instrument);
        p.tracks[t].regions = vec![region(72)];
        p.tracks[t].name = "Lead/2".into();
        p
    }
}
