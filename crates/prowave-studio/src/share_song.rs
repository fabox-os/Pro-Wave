//! File > Share > Song to File… and Song to Mobile Device…: the whole mix, from the start to the
//! end of the last region, as one audio file. For a mobile device the file goes into a folder of
//! the device (or of the folder that is synced to it), under a name that is not taken.
use crate::bounce_output::FileKind;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::render_queue;
use crate::render_queue::RenderQueue;
use crate::ViewState;

const LABELS: &[&str] = &["Song to File…", "Song to Mobile Device…"];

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

#[derive(Clone)]
pub struct Options {
    pub mobile: bool,
    pub title: String,
    pub kind: FileKind,
}

impl Options {
    pub fn file_name(&self) -> String {
        format!(
            "{}.{}",
            render_queue::file_stem(&self.title),
            self.kind.extension()
        )
    }
}

fn open(p: &mut Project, s: &mut ViewState, mobile: bool) {
    s.file_menu.share.dialog = Some(Options {
        mobile,
        title: p.name.clone(),
        // Smaller on a device, without loss.
        kind: if mobile {
            FileKind::Flac
        } else {
            FileKind::Wave
        },
    });
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && render_queue::song_end(p) > 0.0,
    apply: |label, p, s| open(p, s, label == "Song to Mobile Device…"),
    window: Some(WindowId::ShareSong),
    ..Feature::NONE
};
