//! Native asynchronous file picker broker. Exactly one native picker can own the app
//! at a time; the UI thread keeps rendering and never waits on the picker.
use crate::score_import::ImportCmd;
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    OpenTemplate,
    SaveTemplate,
    SaveProject(Option<crate::file_commands::FileCmd>),
    SaveCopy,
    ImportAudio,
    ImportMidi,
    ImportScore(ImportCmd),
    ImportOther,
    ExportMidi(Option<(usize, usize)>),
    ExportScore,
    ExportDawproject,
    ExportAllTracks,
    BounceProject,
    ExportTrack(usize),
    BrowserFolder(crate::file_browser::Tab),
    Vst3InstrumentPath,
    VstFolderConfig,
}

#[derive(Clone, Copy)]
pub enum Mode {
    File,
    Folder,
    Save,
}

type DialogFuture = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

enum Pending {
    Queued(Action, Mode, rfd::AsyncFileDialog),
    Active(Action, DialogFuture),
}

#[derive(Default)]
pub struct Picker {
    pending: Option<Pending>,
    // A native dialog may still be open even after the owner asks to cancel. Keep polling it,
    // suppress its result, and do not start a second dialog before it has really closed.
    abandoned: bool,
}

struct Repaint(egui::Context);
impl Wake for Repaint {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

impl Picker {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn blocking(&self) -> bool {
        self.busy() && !self.abandoned
    }

    fn abandon(&mut self) {
        if matches!(self.pending, Some(Pending::Queued(..))) {
            self.pending = None;
        } else if self.pending.is_some() {
            self.abandoned = true;
        }
    }

    /// The caller sets up filters but doesn't start the OS picker. We parent and start it
    /// on the next UI frame, where eframe has the current native window handles.
    pub fn request(&mut self, action: Action, mode: Mode, dialog: rfd::AsyncFileDialog) -> bool {
        if self.busy() {
            return false;
        }
        self.abandoned = false;
        self.pending = Some(Pending::Queued(action, mode, dialog));
        true
    }

    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) -> Option<(Action, Option<PathBuf>)> {
        if matches!(self.pending, Some(Pending::Queued(..))) {
            let Some(Pending::Queued(action, mode, dialog)) = self.pending.take() else {
                unreachable!()
            };
            // Parent the picker, even on macOS, where an async picker runs as a native sheet.
            // On supported Linux portals and Windows this also keeps the picker above the owner.
            let dialog = dialog.set_parent(frame);
            self.pending = Some(Pending::Active(
                action,
                Box::pin(async move {
                    let picked = match mode {
                        Mode::File => dialog.pick_file().await,
                        Mode::Folder => dialog.pick_folder().await,
                        Mode::Save => dialog.save_file().await,
                    };
                    picked.map(|file| file.path().to_owned())
                }),
            ));
        }
        self.poll_active(ctx)
    }

    fn poll_active(&mut self, ctx: &egui::Context) -> Option<(Action, Option<PathBuf>)> {
        let Some(Pending::Active(action, future)) = self.pending.as_mut() else {
            return None;
        };
        let waker = Waker::from(Arc::new(Repaint(ctx.clone())));
        match future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(path) => {
                let action = *action;
                self.pending = None;
                if std::mem::take(&mut self.abandoned) {
                    None
                } else {
                    Some((action, path))
                }
            }
            Poll::Pending => {
                // In addition to the wake-up, keep the app responsive and display the spinner.
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                None
            }
        }
    }

    /// An owner window may be clicked when the native dialog is behind it on some Linux
    /// window managers. A visible, responsive modal explains how to continue and prevents
    /// interacting with the underlying project until the native dialog returns.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        if !self.blocking() {
            return false;
        }
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("native_file_picker")).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(crate::i18n::tr("Complete or cancel the open file dialog."));
            });
            if ui.button(crate::i18n::tr("Cancel")).clicked() {
                cancel = true;
            }
        });
        if cancel {
            self.abandon();
        } else if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future,
        sync::atomic::{AtomicBool, Ordering},
    };
    #[test]
    fn cancelled_open_leaves_dirty_project_and_does_not_prompt() {
        let ctx = egui::Context::default();
        let mut app = crate::file_commands::tests::app();
        app.project.tempo = 111.0;
        let before = crate::file_commands::content(&app.project);
        app.run_file_cmd(crate::file_commands::FileCmd::Open, &ctx);
        assert!(app.picker.busy());
        assert!(app.ui.ask_save.is_none());
        assert_eq!(crate::file_commands::content(&app.project), before);
        app.picker.pending = Some(Pending::Active(Action::Open, Box::pin(future::ready(None))));
        let (action, path) = app.picker.poll_active(&ctx).unwrap();
        app.ui.picker_busy = false;
        app.complete_picker(action, path, &ctx);
        assert!(app.ui.ask_save.is_none());
        assert_eq!(crate::file_commands::content(&app.project), before);
        // Selecting an actual path, in contrast, asks about the unsaved work before opening.
        app.complete_picker(Action::Open, Some(PathBuf::from("chosen.prowave")), &ctx);
        assert_eq!(
            app.ui.ask_save,
            Some(crate::file_commands::FileCmd::OpenRecent)
        );
        assert_eq!(crate::file_commands::content(&app.project), before);
    }

    #[test]
    fn selected_midi_is_imported_as_one_undo_step_and_cancel_does_nothing() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one-note.mid");
        let mut source = crate::Project::empty();
        let track = source.add_track(crate::model::TrackKind::Instrument);
        let region = source.add_midi_region(track, 1.0, 1.0).unwrap();
        source.tracks[track].regions[region]
            .notes
            .push(crate::model::Note {
                start: 0.0,
                len: 1.0,
                pitch: 60,
                vel: 80,
            });
        crate::midi_file::export_path(&source, Some((track, region)), &path).unwrap();
        let mut app = crate::file_commands::tests::app();
        let before = crate::file_commands::content(&app.project);
        app.complete_picker(Action::ImportMidi, None, &ctx);
        assert_eq!(app.history.depths(), (0, 0));
        assert_eq!(crate::file_commands::content(&app.project), before);
        app.complete_picker(Action::ImportMidi, Some(path), &ctx);
        assert_eq!(app.history.depths(), (1, 0));
        assert_ne!(crate::file_commands::content(&app.project), before);
        assert!(app.history.undo(&mut app.project));
        assert_eq!(crate::file_commands::content(&app.project), before);
    }

    #[test]
    fn all_tracks_menu_and_async_folder_picker_export_aligned_audio_without_overwrite() {
        use crate::model::{Note, TrackKind};
        let ctx = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let output = root.path().join("output");
        std::fs::create_dir(&output).unwrap();
        let sentinel = output.join("Existing.wav");
        std::fs::write(&sentinel, b"do not replace").unwrap();
        let mut app = crate::file_commands::tests::app();
        app.project = crate::model::Project::empty();
        app.project.name = "Export / Set".into();
        let mut sources = Vec::new();
        for (channel, frames) in [(0, 4_800), (1, 9_600)] {
            let path = root.path().join(format!("source-{channel}.wav"));
            let samples: Vec<f32> = (0..frames)
                .flat_map(|i| {
                    let mut stereo = [0.0, 0.0];
                    stereo[channel] = (i as f32 * 0.1).sin() * 0.25;
                    stereo
                })
                .collect();
            prowave_engine::write_wav(&path, &samples, crate::bounce::OFFLINE_RATE).unwrap();
            crate::import::import_audio(&mut app.project, &path, &ctx).unwrap();
            let index = app.project.tracks.len() - 1;
            app.project.tracks[index].name = "Same / Name".into();
            sources.push(index);
        }
        // Solo Safe would leak into the other stem unless the batch deliberately isolated it.
        app.project.tracks[sources[0]].solo_safe = true;
        app.project.tracks[sources[1]].solo = true;
        let external = app.project.add_track(TrackKind::ExternalMidi);
        let r = app.project.add_midi_region(external, 1.0, 1.0).unwrap();
        app.project.tracks[external].regions[r].notes.push(Note {
            start: 0.0,
            len: 1.0,
            pitch: 60,
            vel: 100,
        });
        app.ui.finishing.wav_depth = crate::bounce::WavDepth::Pcm24;
        app.ui.finishing.dither = true;
        let before = crate::file_commands::content(&app.project);
        assert!(crate::menus::enabled(
            "All Tracks as Audio Files…",
            &app.project,
            &app.ui
        ));
        crate::menus::apply("All Tracks as Audio Files…", &mut app.project, &mut app.ui);
        assert!(std::mem::take(&mut app.ui.export_all_tracks_cmd));
        app.request_all_track_export();
        assert!(app.picker.busy());
        // Native dialog cancel starts no worker and does not create any file.
        app.picker.pending = Some(Pending::Active(
            Action::ExportAllTracks,
            Box::pin(future::ready(None)),
        ));
        let (action, path) = app.picker.poll_active(&ctx).unwrap();
        app.ui.picker_busy = false;
        app.complete_picker(action, path, &ctx);
        assert!(app.bounce.is_none());
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 1);
        let finish_export = |app: &mut crate::App| {
            app.request_all_track_export();
            app.picker.pending = Some(Pending::Active(
                Action::ExportAllTracks,
                Box::pin(future::ready(Some(output.clone()))),
            ));
            let (action, path) = app.picker.poll_active(&ctx).unwrap();
            app.ui.picker_busy = false;
            app.complete_picker(action, path, &ctx);
            assert!(app.bounce.is_some(), "folder result starts the real worker");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while app.bounce.is_some() {
                app.run_bounce(&ctx);
                assert!(
                    std::time::Instant::now() < deadline,
                    "batch export did not end"
                );
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(
                app.ui
                    .status
                    .as_ref()
                    .is_some_and(|s| s.contains("Bounced to")),
                "{:?}",
                app.ui.status
            );
        };
        let directories = || {
            let mut paths: Vec<_> = std::fs::read_dir(&output)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.is_dir())
                .collect();
            paths.sort();
            paths
        };
        finish_export(&mut app);
        assert_eq!(crate::file_commands::content(&app.project), before);
        let folders = directories();
        assert_eq!(folders.len(), 1);
        let mut files: Vec<_> = std::fs::read_dir(&folders[0])
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        assert_eq!(
            files.len(),
            2,
            "external MIDI and empty tracks are not fake WAVs"
        );
        let mut expected_frames = None;
        for (channel, path) in files.iter().enumerate() {
            let header = std::fs::read(path).unwrap();
            assert_eq!(&header[34..36], &[24, 0]);
            let decoded = prowave_engine::AudioFile::open(path).unwrap();
            if let Some(frames) = expected_frames {
                assert_eq!(decoded.frames, frames);
            } else {
                expected_frames = Some(decoded.frames);
            }
            let audio = decoded.read_stereo().unwrap();
            let peak = |ch: usize| {
                audio
                    .iter()
                    .skip(ch)
                    .step_by(2)
                    .map(|v| v.abs())
                    .fold(0.0f32, f32::max)
            };
            assert!(
                peak(channel) > 0.01,
                "the chosen source must actually sound"
            );
            assert!(
                peak(1 - channel) < 1e-4,
                "the other source must not bleed through Solo Safe"
            );
        }
        let old_bytes = std::fs::read(&files[0]).unwrap();
        finish_export(&mut app);
        assert_eq!(
            directories().len(),
            2,
            "a second batch receives a distinct folder"
        );
        assert_eq!(std::fs::read(&files[0]).unwrap(), old_bytes);
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"do not replace");
        assert_eq!(crate::file_commands::content(&app.project), before);
    }

    #[test]
    fn native_save_and_copy_pickers_are_nonblocking_and_cancel_preserves_dirty_project() {
        use crate::file_commands::{content, FileCmd};
        let ctx = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::file_commands::tests::app();
        app.project.tempo = 111.0;
        let before = content(&app.project);
        app.path = None;
        app.run_file_cmd(FileCmd::Save, &ctx);
        assert!(matches!(
            app.picker.pending,
            Some(Pending::Queued(Action::SaveProject(None), Mode::Save, _))
        ));
        app.picker.pending = Some(Pending::Active(
            Action::SaveProject(None),
            Box::pin(future::ready(None)),
        ));
        let (action, selected) = app.picker.poll_active(&ctx).unwrap();
        app.ui.picker_busy = false;
        app.complete_picker(action, selected, &ctx);
        assert!(app.path.is_none());
        assert_eq!(content(&app.project), before);
        app.run_file_cmd(FileCmd::SaveAs, &ctx);
        assert!(app.picker.busy());
        let original = root.path().join("song.prowave");
        app.picker.pending = Some(Pending::Active(
            Action::SaveProject(None),
            Box::pin(future::ready(Some(original.clone()))),
        ));
        let (action, selected) = app.picker.poll_active(&ctx).unwrap();
        app.ui.picker_busy = false;
        app.complete_picker(action, selected, &ctx);
        assert_eq!(app.path.as_deref(), Some(original.as_path()));
        assert!(original.is_file());
        assert_eq!(app.saved, content(&app.project));
        app.project.tempo = 113.0;
        let dirty = content(&app.project);
        app.run_file_cmd(FileCmd::SaveCopy, &ctx);
        assert!(matches!(
            app.picker.pending,
            Some(Pending::Queued(Action::SaveCopy, Mode::Save, _))
        ));
        let copy = root.path().join("copy.prowave");
        app.picker.pending = Some(Pending::Active(
            Action::SaveCopy,
            Box::pin(future::ready(Some(copy.clone()))),
        ));
        let (action, selected) = app.picker.poll_active(&ctx).unwrap();
        app.ui.picker_busy = false;
        app.complete_picker(action, selected, &ctx);
        assert!(copy.is_file());
        assert_eq!(app.path.as_deref(), Some(original.as_path()));
        assert_eq!(content(&app.project), dirty);
        assert_ne!(app.saved, dirty);
    }

    #[test]
    fn async_project_and_track_bounce_cancel_and_render_real_wav() {
        use crate::model::{Note, TrackKind};
        let ctx = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::file_commands::tests::app();
        app.project = crate::Project::empty();
        let track = app.project.add_track(TrackKind::Instrument);
        let region = app.project.add_midi_region(track, 0.0, 1.0).unwrap();
        app.project.tracks[track].regions[region].notes.push(Note {
            start: 0.0,
            len: 0.8,
            pitch: 60,
            vel: 100,
        });
        app.project.selected_track = track;
        let before = crate::file_commands::content(&app.project);
        // Selecting an export queues a native dialog, never a worker or a UI-thread wait.
        app.start_bounce();
        assert!(app.picker.busy());
        assert!(app.bounce.is_none());
        assert!(matches!(
            app.picker.pending,
            Some(Pending::Queued(Action::BounceProject, Mode::Save, _))
        ));
        app.picker.pending = Some(Pending::Active(
            Action::BounceProject,
            Box::pin(future::ready(None)),
        ));
        let (action, path) = app.picker.poll_active(&ctx).unwrap();
        app.ui.picker_busy = false;
        app.complete_picker(action, path, &ctx);
        assert!(app.bounce.is_none());
        assert_eq!(crate::file_commands::content(&app.project), before);
        for (requested, output) in [
            (Action::BounceProject, "mix"),
            (Action::ExportTrack(track), "track"),
        ] {
            match requested {
                Action::BounceProject => app.start_bounce(),
                _ => app.export_track(),
            }
            assert!(
                matches!(app.picker.pending, Some(Pending::Queued(a, Mode::Save, _)) if a == requested)
            );
            let path = root.path().join(output);
            app.picker.pending = Some(Pending::Active(
                requested,
                Box::pin(future::ready(Some(path.clone()))),
            ));
            let (action, selected) = app.picker.poll_active(&ctx).unwrap();
            app.ui.picker_busy = false;
            app.complete_picker(action, selected, &ctx);
            assert!(app.bounce.is_some());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while app.bounce.is_some() {
                app.run_bounce(&ctx);
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let wav = prowave_engine::AudioFile::open(path.with_extension("wav")).unwrap();
            let samples = wav.read_stereo().unwrap();
            assert!(samples.iter().all(|v| v.is_finite()));
            assert!(samples.iter().any(|v| v.abs() > 0.001));
            assert_eq!(crate::file_commands::content(&app.project), before);
        }
        // A late or invalid track result cannot create a bogus file.
        app.complete_picker(
            Action::ExportTrack(usize::MAX),
            Some(root.path().join("bad.wav")),
            &ctx,
        );
        assert!(app.bounce.is_none());
        assert!(!root.path().join("bad.wav").exists());
    }

    #[test]
    fn one_picker_and_cancel_then_reopen() {
        let mut picker = Picker::default();
        assert!(picker.request(Action::ImportAudio, Mode::File, rfd::AsyncFileDialog::new()));
        assert!(picker.busy());
        assert!(!picker.request(Action::Open, Mode::File, rfd::AsyncFileDialog::new()));
        picker.pending = Some(Pending::Active(
            Action::ImportAudio,
            Box::pin(future::ready(None)),
        ));
        let ctx = egui::Context::default();
        assert_eq!(picker.poll_active(&ctx), Some((Action::ImportAudio, None)));
        assert!(!picker.busy());
        assert_eq!(picker.poll_active(&ctx), None);
        assert!(picker.request(Action::Open, Mode::File, rfd::AsyncFileDialog::new()));
    }
    #[test]
    fn abandon_hidden_native_picker_discards_late_result_and_keeps_single_picker() {
        let ready = Arc::new(AtomicBool::new(false));
        let flag = ready.clone();
        let mut picker = Picker {
            abandoned: false,
            pending: Some(Pending::Active(
                Action::Open,
                Box::pin(future::poll_fn(move |_| {
                    if flag.load(Ordering::Acquire) {
                        Poll::Ready(Some(PathBuf::from("late.prowave")))
                    } else {
                        Poll::Pending
                    }
                })),
            )),
        };
        assert!(picker.blocking());
        picker.abandon();
        assert!(!picker.blocking());
        assert!(picker.busy());
        assert!(!picker.request(Action::ImportAudio, Mode::File, rfd::AsyncFileDialog::new()));
        ready.store(true, Ordering::Release);
        let ctx = egui::Context::default();
        assert_eq!(picker.poll_active(&ctx), None);
        assert!(!picker.busy());
        assert!(picker.request(Action::ImportAudio, Mode::File, rfd::AsyncFileDialog::new()));
    }

    #[test]
    fn pending_result_is_delivered_once_without_waiting() {
        let ready = Arc::new(AtomicBool::new(false));
        let flag = ready.clone();
        let mut picker = Picker {
            abandoned: false,
            pending: Some(Pending::Active(
                Action::Open,
                Box::pin(future::poll_fn(move |_| {
                    if flag.load(Ordering::Acquire) {
                        Poll::Ready(Some(PathBuf::from("chosen.prowave")))
                    } else {
                        Poll::Pending
                    }
                })),
            )),
        };
        let ctx = egui::Context::default();
        assert_eq!(picker.poll_active(&ctx), None);
        assert!(picker.busy());
        ready.store(true, Ordering::Release);
        assert_eq!(
            picker.poll_active(&ctx),
            Some((Action::Open, Some(PathBuf::from("chosen.prowave"))))
        );
        assert!(!picker.busy());
        assert_eq!(picker.poll_active(&ctx), None);
    }
}
