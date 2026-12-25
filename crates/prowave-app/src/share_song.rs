//! The interface of [`prowave_studio::share_song`].
pub(crate) use prowave_studio::share_song::*;

#[cfg(test)]
use crate::bounce_output::FileKind;
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use std::path::PathBuf;

/// Asks where the file goes.
fn destination(options: &Options) -> Option<PathBuf> {
    crate::file_commands::pick_spec(options.destination()).map(|path| options.file_at(path))
}

fn progress(ctx: &egui::Context, s: &mut UiState) {
    poll(s);
    let Some(queue) = s.file_menu.share.queue.as_ref() else {
        return;
    };
    if crate::render_queue::window(queue, ctx, tr("Sharing the song")) {
        cancel(s);
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    progress(ctx, s);
    let Some(mut o) = s.file_menu.share.dialog.clone() else {
        return;
    };
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("share-song")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(o.heading());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Title"));
            ui.text_edit_singleline(&mut o.title);
        });
        ui.horizontal(|ui| {
            ui.label(tr("Format"));
            for kind in kinds() {
                ui.radio_value(&mut o.kind, kind, kind.name());
            }
        });
        let blocked = o.blocked();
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
            h.frame(vec![], |ui| progress(&ui.ctx().clone(), &mut s));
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
                h.frame(vec![], |ui| progress(&ui.ctx().clone(), &mut s));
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
