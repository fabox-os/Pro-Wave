//! File > Export > Project as ADM BWF…: the Dolby Atmos master of the song, a 7.1.2 bed and
//! the objects with their positions, as `prowave_export::adm` writes it.
use crate::export_job::ExportJob;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::render_queue;

const LABELS: &[&str] = &["Project as ADM BWF…"];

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
}

impl Default for Options {
    fn default() -> Self {
        Self { rate: 48_000 }
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && render_queue::song_end(p) > 0.0,
    apply: |_, _, s| s.file_menu.adm.dialog = Some(Options::default()),
    window: Some(WindowId::AdmExport),
    ..Feature::NONE
};
