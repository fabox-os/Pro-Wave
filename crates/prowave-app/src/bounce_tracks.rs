//! The interface of [`prowave_studio::bounce_tracks`].
pub(crate) use prowave_studio::bounce_tracks::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
#[cfg(test)]
use crate::model::{Region, TrackKind};
use crate::output_ui::normalize_name;
#[cfg(test)]
use crate::waker::Waker;
use crate::UiState;
use prowave_export::Normalize;
#[cfg(test)]
use std::path::{Path, PathBuf};

fn progress(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(p, s, &ctx.waker());
    let Some((queue, _)) = s.file_menu.in_place.running.as_ref() else {
        return;
    };
    if crate::render_queue::window(queue, ctx, tr("Bouncing tracks in place")) {
        cancel(s);
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    progress(ctx, p, s);
    let Some(mut o) = s.file_menu.in_place.dialog.clone() else {
        return;
    };
    let count = selected(p, s).len();
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("bounce-in-place")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Bounce Tracks in Place"));
        ui.add_space(6.0);
        if count == 1 {
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut o.name);
            });
        } else {
            ui.label(trf("{} tracks will be bounced.", &[&count]));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Source"));
            ui.radio_value(&mut o.source, Source::Leave, tr("Leave"));
            ui.radio_value(&mut o.source, Source::Mute, tr("Mute"));
            ui.radio_value(&mut o.source, Source::Delete, tr("Delete"));
        });
        ui.checkbox(&mut o.bypass_effects, tr("Bypass effect plug-ins"));
        ui.checkbox(&mut o.automation, tr("Include volume/pan automation"));
        ui.checkbox(&mut o.tail, tr("Include audio tail"));
        ui.horizontal(|ui| {
            ui.label(tr("Normalize"));
            normalize_combo(ui, &mut o.normalize);
        });
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui
                .add_enabled(count > 0, egui::Button::new(tr("OK")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.in_place.dialog = Some(o.clone());
    if cancel || modal.should_close() {
        s.file_menu.in_place.dialog = None;
    } else if go {
        s.file_menu.in_place.dialog = None;
        start(p, s, o, &crate::project_io::bounces_dir());
    }
}

/// The Normalize pop-up menu of the in-place windows.
pub(crate) fn normalize_combo(ui: &mut egui::Ui, normalize: &mut Normalize) {
    egui::ComboBox::from_id_salt("in-place-normalize")
        .selected_text(normalize_name(*normalize))
        .show_ui(ui, |ui| {
            for one in [Normalize::Off, Normalize::OverloadProtection, Normalize::On] {
                ui.selectable_value(normalize, one, normalize_name(one));
            }
        });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::Note;

    fn song() -> Project {
        let mut p = Project::empty();
        let mut region = Region {
            name: "r".into(),
            start_bar: 2.0,
            len_bars: 1.0,
            notes: vec![Note {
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
        p.tracks[0].regions = vec![region.clone()];
        p.tracks[0].name = "Keys".into();
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].pan = 0.5;
        let t = p.add_track(TrackKind::Instrument);
        region.start_bar = 1.0;
        p.tracks[t].regions = vec![region];
        p.selected_track = 0;
        p
    }

    fn bounce(p: &mut Project, s: &mut UiState, options: Options, dir: &Path) {
        start(p, s, options, dir);
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        while s.file_menu.in_place.running() {
            h.frame(vec![], |ui| progress(&ui.ctx().clone(), p, s));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_new_audio_track_below_holds_the_bounce_and_the_source_is_muted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (song(), UiState::new());
        crate::menus::apply("Tracks in Place…", &mut p, &mut s);
        assert!(s.file_menu.in_place.is_open());
        let mut h = crate::ui_test::Harness::new(900.0, 600.0);
        h.settle(|ui| show(&ui.ctx().clone(), &mut p, &mut s));
        let mut options = options_for(&p, &[0]);
        assert_eq!(options.name, "Keys_bip");
        options.name = "Printed keys".into();
        bounce(&mut p, &mut s, options, dir.path());

        assert_eq!(p.tracks.len(), 3, "{:?}", s.status);
        let new = &p.tracks[1];
        assert_eq!(
            (new.name.as_str(), new.kind),
            ("Printed keys", TrackKind::Audio)
        );
        assert_eq!((new.volume_db, new.pan), (0.0, 0.0), "printed in the file");
        assert!(p.tracks[0].mute && p.selected_track == 1);
        let region = &new.regions[0];
        assert_eq!(region.start_bar, 2.0, "where the original region was");
        assert!(
            region.len_bars > 0.25 && region.len_bars < 2.0,
            "the region and its release: {}",
            region.len_bars
        );
        let audio = region.audio.as_ref().unwrap();
        assert!(audio.file.path.starts_with(dir.path()));
        let peak = audio
            .file
            .read_stereo()
            .unwrap()
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.001);
    }

    #[test]
    fn without_automation_the_fader_moves_to_the_new_track_and_the_source_can_go() {
        let dir = tempfile::tempdir().unwrap();
        let (mut p, mut s) = (song(), UiState::new());
        s.tracks.track_extra = vec![1];
        assert_eq!(selected(&p, &s), [0, 1]);
        let mut options = options_for(&p, &[0, 1]);
        options.source = Source::Delete;
        options.automation = false;
        options.tail = false;
        options.normalize = Normalize::On;
        bounce(&mut p, &mut s, options, dir.path());

        assert_eq!(p.tracks.len(), 2, "{:?}", s.status);
        assert!(p.tracks.iter().all(|t| t.kind == TrackKind::Audio));
        assert_eq!(p.tracks[0].name, "Keys_bip");
        assert_eq!((p.tracks[0].volume_db, p.tracks[0].pan), (-6.0, 0.5));
        assert_eq!(
            p.tracks[0].regions[0].len_bars, 1.0,
            "cut at the region's end"
        );
        let audio = p.tracks[0].regions[0].audio.as_ref().unwrap();
        let samples = audio.file.read_stereo().unwrap();
        let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 1e-3, "normalized: {peak}");
        assert_eq!(s.tracks.selected_tracks(&p), [0, 1]);
    }

    #[test]
    fn a_track_changed_meanwhile_is_left_alone() {
        let (mut p, s) = (song(), UiState::new());
        let plan = Plan {
            options: options_for(&p, &[0]),
            tracks: vec![Planned {
                index: 0,
                name: "Keys".into(),
                regions: Vec::new(),
                start_beat: 0.0,
            }],
        };
        assert_eq!(selected(&p, &s), [0]);
        let files = [PathBuf::from("/nowhere.wav")];
        assert!(place(&mut p, &plan, &files, &Waker::default()).is_err());
        assert_eq!(p.tracks.len(), 2);
    }
}
