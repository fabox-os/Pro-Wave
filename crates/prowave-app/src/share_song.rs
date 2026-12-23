//! File > Share > Song to File… and Song to Mobile Device…: the whole mix, from the start to the
//! end of the last region, as one audio file. For a mobile device the file goes into a folder of
//! the device (or of the folder that is synced to it), under a name that is not taken.
use crate::bounce_output::{FileKind, Output};
use crate::i18n::{tr, trf};
use crate::menu_features::{Feature, WindowId};
use crate::model::Project;
use crate::render_queue::{self, End, Job, RenderQueue};
use crate::UiState;
use std::path::PathBuf;

const LABELS: &[&str] = &["Song to File…", "Song to Mobile Device…"];

#[derive(Default)]
pub(crate) struct State {
    dialog: Option<Options>,
    queue: Option<RenderQueue>,
}

impl State {
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.dialog.is_some() || self.queue.is_some()
    }

    pub(crate) fn running(&self) -> bool {
        self.queue.is_some()
    }
}

#[derive(Clone)]
struct Options {
    mobile: bool,
    title: String,
    kind: FileKind,
}

impl Options {
    fn file_name(&self) -> String {
        format!(
            "{}.{}",
            render_queue::file_stem(&self.title),
            self.kind.extension()
        )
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

fn start(p: &Project, s: &mut UiState, path: PathBuf) {
    let rate = render_queue::sample_rate(s);
    s.file_menu.share.queue = Some(RenderQueue::new(vec![job(p, path)], rate));
}

/// Asks where the file goes: a save dialog, or a folder on the device.
fn destination(options: &Options) -> Option<PathBuf> {
    if options.mobile {
        let folder = rfd::FileDialog::new()
            .set_title(tr("Choose a folder on the device"))
            .pick_folder()?;
        let stem = render_queue::file_stem(&options.title);
        Some(render_queue::free_file(
            &folder,
            &stem,
            options.kind.extension(),
            &[],
        ))
    } else {
        let path = rfd::FileDialog::new()
            .set_title(tr("Share Song to File"))
            .set_file_name(options.file_name())
            .add_filter(tr("Audio File"), &[options.kind.extension()])
            .save_file()?;
        // The format is the one chosen here, whatever was typed.
        Some(path.with_extension(options.kind.extension()))
    }
}

fn poll(ctx: &egui::Context, s: &mut UiState) {
    let Some(queue) = s.file_menu.share.queue.as_mut() else {
        return;
    };
    let end = queue.poll();
    let cancel = end.is_none() && crate::render_queue::window(&queue, ctx, tr("Sharing the song"));
    if cancel {
        s.file_menu.share.queue = None;
        s.status = Some(tr("Share cancelled.").into());
        return;
    }
    if let Some(end) = end {
        s.file_menu.share.queue = None;
        s.status = Some(match end {
            End::Done(files) => files.first().map_or_else(String::new, |f| {
                trf("shared the song to {}", &[&f.display()])
            }),
            End::Cancelled => tr("Share cancelled.").into(),
            End::Failed(e) => trf("Share failed: {}", &[&e]),
        });
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(ctx, s);
    let Some(mut o) = s.file_menu.share.dialog.clone() else {
        return;
    };
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("share-song")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(if o.mobile {
            tr("Share Song to Mobile Device")
        } else {
            tr("Share Song to File")
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Title"));
            ui.text_edit_singleline(&mut o.title);
        });
        ui.horizontal(|ui| {
            ui.label(tr("Format"));
            let kinds = [FileKind::Wave, FileKind::Flac, FileKind::Mp3, FileKind::M4a];
            for kind in kinds.into_iter().filter(|k| k.offered()) {
                ui.radio_value(&mut o.kind, kind, kind.name());
            }
        });
        let blocked = crate::bounce_encode::blocked(&Output {
            kind: o.kind,
            ..Output::for_path(std::path::Path::new("song"))
        });
        if let Some(why) = blocked {
            let text = egui::RichText::new(why).color(ui.visuals().warn_fg_color);
            ui.add(egui::Label::new(text).wrap());
        }
        if o.mobile {
            ui.label(tr(
                "Connect the device, then choose its music folder in the next window.",
            ));
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui
                .add_enabled(blocked.is_none(), egui::Button::new(tr("Share…")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.share.dialog = Some(o.clone());
    if cancel || modal.should_close() {
        s.file_menu.share.dialog = None;
    } else if go {
        if let Some(path) = destination(&o) {
            s.file_menu.share.dialog = None;
            start(p, s, path);
        }
    }
}

fn open(p: &mut Project, s: &mut UiState, mobile: bool) {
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

pub(crate) const FEATURE: Feature = Feature {
    labels: LABELS,
    enabled: |_, p, s| !s.bouncing && !s.file_menu.rendering() && render_queue::song_end(p) > 0.0,
    apply: |label, p, s| open(p, s, label == "Song to Mobile Device…"),
    window: Some(WindowId::ShareSong),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn both_entries_open_their_dialog_and_render_the_whole_mix() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::empty();
        let mut region = crate::model::Region {
            name: "r".into(),
            start_bar: 2.0,
            len_bars: 1.0,
            notes: vec![crate::model::Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 100,
                ..Default::default()
            }],
            controls: Vec::new(),
            folder: None,
            audio: None,
            params: Default::default(),
            auto: Default::default(),
            generated: None,
            aria: None,
            extra: Default::default(),
        };
        p.tracks[0].regions.push(region.clone());
        region.start_bar = 1.0;
        let mut s = UiState::new();
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        for (label, mobile, kind) in [
            ("Song to File…", false, FileKind::Wave),
            ("Song to Mobile Device…", true, FileKind::Flac),
        ] {
            crate::menus::apply(label, &mut p, &mut s);
            let o = s.file_menu.share.dialog.clone().unwrap();
            assert_eq!((o.mobile, o.kind), (mobile, kind));
            h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
            s.file_menu.share.dialog = None;
        }
        let path = dir.path().join("Song.flac");
        start(&p, &mut s, path.clone());
        while s.file_menu.share.running() {
            h.frame(vec![], |ui| poll(&ui.ctx().clone(), &mut s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let file = prowave_engine::AudioFile::open(&path).unwrap();
        // Bars 1 to 3 (start to the bar after the last region) at 120 bpm: 6 s.
        assert_eq!(
            file.frames,
            6 * u64::from(file.sample_rate),
            "{:?}",
            s.status
        );
        assert_eq!(&std::fs::read(&path).unwrap()[..4], b"fLaC");
        // An MP3 goes through ffmpeg, where there is one.
        if crate::bounce_encode::encoder().is_some() {
            let path = dir.path().join("Song.mp3");
            start(&p, &mut s, path.clone());
            while s.file_menu.share.running() {
                h.frame(vec![], |ui| poll(&ui.ctx().clone(), &mut s));
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let file = prowave_engine::AudioFile::open(&path).unwrap();
            let seconds = file.frames as f64 / f64::from(file.sample_rate);
            assert!((5.9..6.2).contains(&seconds), "{seconds} {:?}", s.status);
        }
    }

    #[test]
    fn a_song_without_regions_cannot_be_shared() {
        let (p, s) = (Project::empty(), UiState::new());
        assert!(!crate::menus::enabled("Song to File…", &p, &s));
    }
}
