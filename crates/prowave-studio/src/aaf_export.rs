//! File > Export > Project as AAF File…: the audio tracks as clips on a timeline, with the audio
//! inside the file, for another program to open as a session (Logic exports audio tracks only,
//! too). Each region becomes a clip with what the region itself does to its sound (gain, fades,
//! loops) printed into it. Volume and pan go into the file as settings of its tracks; sends and
//! plug-ins are left to the other program.
use crate::export_job::ExportJob;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::TrackKind;
use prowave_export::Resolution;

pub const LABELS: &[&str] = &["Project as AAF File…"];

#[derive(Default)]
pub struct State {
    pub dialog: Option<Options>,
    pub job: Option<ExportJob>,
}

impl State {
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_open(&self) -> bool {
        self.dialog.is_some() || self.job.is_some()
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }
}

#[derive(Clone, Copy)]
pub struct Options {
    pub rate: u32,
    pub resolution: Resolution,
    /// State the tracks' volume and pan in the file.
    pub mix: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            rate: 48_000,
            resolution: Resolution::Int24,
            mix: true,
        }
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| {
        !s.bouncing
            && !s.file_menu.rendering()
            && p.tracks.iter().any(|t| {
                t.kind == TrackKind::Audio && !t.mute && t.regions.iter().any(|r| r.audio.is_some())
            })
    },
    apply: |_, _, s| s.file_menu.aaf.dialog = Some(Options::default()),
    window: Some(WindowId::AafExport),
    ..Feature::NONE
};
