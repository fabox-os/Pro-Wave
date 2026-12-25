//! File > Share > Song to File… and Song to Mobile Device…: the whole mix, from the start to the
//! end of the last region, as one audio file. For a mobile device the file goes into a folder of
//! the device (or of the folder that is synced to it), under a name that is not taken.
use crate::bounce_output::FileKind;
use crate::bounce_output::Output;
use crate::file_dialog::{FileDialogSpec, Picker};
use crate::i18n::{tr, trf};
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use crate::model::Project;
use crate::render_queue;
use crate::render_queue::{End, Job, RenderQueue};
use crate::ViewState;
use std::path::{Path, PathBuf};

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

/// The formats offered, those this build can write.
pub fn kinds() -> impl Iterator<Item = FileKind> {
    [FileKind::Wave, FileKind::Flac, FileKind::Mp3, FileKind::M4a]
        .into_iter()
        .filter(|k| k.offered())
}

impl Options {
    /// Why the format chosen cannot be written on this computer, if it cannot.
    pub fn blocked(&self) -> Option<&'static str> {
        crate::bounce_encode::blocked(&Output {
            kind: self.kind,
            ..Output::for_path(Path::new("song"))
        })
    }

    pub fn heading(&self) -> &'static str {
        if self.mobile {
            tr("Share Song to Mobile Device")
        } else {
            tr("Share Song to File")
        }
    }

    /// Asks where the file goes: a save dialog, or a folder on the device.
    pub fn destination(&self) -> FileDialogSpec {
        if self.mobile {
            FileDialogSpec::new(Picker::OpenFolder).title(tr("Choose a folder on the device"))
        } else {
            FileDialogSpec::new(Picker::SaveFile)
                .title(tr("Share Song to File"))
                .name(self.file_name())
                .filter(tr("Audio File"), self.kind.extensions())
        }
    }

    /// The file written, from what [`Options::destination`] answered.
    pub fn file_at(&self, chosen: PathBuf) -> PathBuf {
        if self.mobile {
            let stem = render_queue::file_stem(&self.title);
            render_queue::free_file(&chosen, &stem, self.kind.extension(), &[])
        } else {
            // The format is the one chosen here, whatever was typed.
            chosen.with_extension(self.kind.extension())
        }
    }
}

/// The song ends with the bar after its last region, so what rings on is in it.
fn job(p: &Project, path: PathBuf) -> Job {
    let end = render_queue::song_end(p);
    Job {
        project: p.clone(),
        start_beat: 0.0,
        end_beat: p.bar_to_beats((p.beats_to_bar(end) - 1e-6).ceil() + 1.0),
        tail: false,
        output: Output::for_path(&path),
        path,
    }
}

/// Starts writing the song to `path`.
pub fn start(p: &Project, s: &mut ViewState, path: PathBuf) {
    let rate = render_queue::sample_rate(s);
    s.file_menu.share.queue = Some(RenderQueue::new(vec![job(p, path)], rate));
}

/// Moves the render on, and says how it ended.
pub fn poll(s: &mut ViewState) {
    let Some(end) = s.file_menu.share.queue.as_mut().and_then(RenderQueue::poll) else {
        return;
    };
    s.file_menu.share.queue = None;
    s.status = Some(match end {
        End::Done(files) => files.first().map_or_else(String::new, |f| {
            trf("shared the song to {}", &[&f.display()])
        }),
        End::Cancelled => tr("Share cancelled.").into(),
        End::Failed(e) => trf("Share failed: {}", &[&e]),
    });
}

/// Cancel in the progress window: dropping the queue stops the render.
pub fn cancel(s: &mut ViewState) {
    if s.file_menu.share.queue.take().is_some() {
        s.status = Some(tr("Share cancelled.").into());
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
