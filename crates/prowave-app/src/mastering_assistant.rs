//! The interface of [`prowave_studio::mastering_assistant`].
pub(crate) use prowave_studio::mastering_assistant::*;

use crate::i18n::tr;
#[cfg(test)]
use crate::model::Insert;
use crate::model::Project;
use crate::UiState;
use prowave_engine::mastering::Mastered;
#[cfg(test)]
use prowave_engine::mastering::{MasterSettings, DEFAULT_TARGET_LUFS};
#[cfg(test)]
use prowave_engine::FxKind;

fn report(ui: &mut egui::Ui, done: &Mastered) {
    egui::Grid::new("mastering_report")
        .num_columns(3)
        .spacing([18.0, 3.0])
        .show(ui, |ui| {
            ui.label("");
            ui.strong(tr("Before"));
            ui.strong(tr("After"));
            ui.end_row();
            for (name, before, after) in report_rows(done) {
                ui.label(name);
                ui.monospace(before);
                ui.monospace(after);
                ui.end_row();
            }
        });
    ui.label(summary(&done.settings));
}

fn window(ui: &mut egui::Ui, p: &mut Project, m: &mut Mastering) {
    ui.add(
        egui::Slider::new(&mut m.target, -20.0..=-8.0)
            .step_by(0.5)
            .suffix(" LUFS")
            .text(tr("Target loudness")),
    );
    let mut percent = m.eq_amount * 100.0;
    ui.add(
        egui::Slider::new(&mut percent, 0.0..=100.0)
            .step_by(5.0)
            .suffix(" %")
            .text(tr("Auto EQ")),
    );
    m.eq_amount = percent / 100.0;
    if let Some(job) = &m.job {
        ui.add(egui::ProgressBar::new(job.progress()).show_percentage());
        if ui.button(tr("Cancel")).clicked() {
            m.job = None;
        }
        ui.ctx().request_repaint();
    } else if ui.button(tr("Analyze")).clicked() {
        analyze(p, m);
    }
    match &m.result {
        Some(Ok(done)) => {
            ui.separator();
            report(ui, done);
            ui.label(tr(
                "Apply replaces the Channel EQ, Compressor and Limiter of the Stereo Out and sets its fader.",
            ));
            if ui.button(tr("Apply")).clicked() {
                put_on_master(p, &done.settings);
            }
        }
        Some(Err(e)) => {
            ui.colored_label(egui::Color32::LIGHT_RED, e);
        }
        None => {}
    }
    if has_chain(p) {
        let mut bypass = bypassed(p);
        if ui.checkbox(&mut bypass, tr("Bypass mastering")).changed() {
            set_bypass(p, bypass);
        }
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let m = &mut s.mastering;
    if !m.open {
        return;
    }
    collect(m);
    let mut open = true;
    egui::Window::new(tr("Mastering"))
        .id(egui::Id::unique("mastering_window"))
        .open(&mut open)
        .resizable(false)
        .default_width(420.0)
        .default_pos([440.0, 110.0])
        .show(ctx, |ui| window(ui, p, m));
    if !open {
        close(m);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn create_mastering_track_shows_the_master_with_a_neutral_chain_once() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        assert!(enabled("Create Mastering Track", &p, &s));
        apply("Create Mastering Track", &mut p, &mut s);
        assert!(p.show_master_track && has_chain(&p));
        assert_eq!(p.master_inserts.len(), 3);
        assert_eq!(p.master_inserts[2].params[0], 0.0, "no limiter gain yet");
        assert!(!enabled("Create Mastering Track", &p, &s));
    }

    #[test]
    fn the_assistant_analyzes_the_song_and_apply_puts_it_on_the_stereo_out() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        p.master_inserts = vec![Insert::new(FxKind::Delay), Insert::new(FxKind::Limiter)];
        apply("Mastering", &mut p, &mut s);
        let m = &mut s.mastering;
        assert!(m.open);
        p.cycle = true;
        p.cycle_start = 0.0;
        p.cycle_end = 8.0;
        m.job = Some(start(&p, m).unwrap());
        let until = Instant::now() + Duration::from_secs(120);
        while m.job.is_some() && Instant::now() < until {
            collect(m);
            std::thread::sleep(Duration::from_millis(20));
        }
        let done = m.result.clone().unwrap().unwrap();
        let after = done.after.lufs.unwrap();
        assert!((after - DEFAULT_TARGET_LUFS).abs() < 1.5, "{after}");
        put_on_master(&mut p, &done.settings);
        let kinds: Vec<FxKind> = p.master_inserts.iter().map(|i| i.kind).collect();
        assert_eq!(
            kinds,
            [
                FxKind::Delay,
                FxKind::ChannelEq,
                FxKind::Compressor,
                FxKind::Limiter
            ]
        );
        assert_eq!(p.master_vol, done.settings.fader);
    }

    #[test]
    fn an_empty_song_is_not_mastered() {
        let p = Project::empty();
        let m = Mastering::default();
        assert!(start(&p, &m).is_err());
    }

    #[test]
    fn the_window_draws_with_and_without_a_result() {
        let mut p = Project::demo();
        let mut s = UiState::new();
        create_track(&mut p);
        s.mastering.open = true;
        let mut h = crate::ui_test::Harness::new(800.0, 600.0);
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        let measure = prowave_engine::mastering::measure(&vec![0.1; 96_000], RATE);
        let settings = MasterSettings {
            eq: FxKind::ChannelEq.defaults(),
            comp: FxKind::Compressor.defaults(),
            limiter: FxKind::Limiter.defaults(),
            fader: 1.0,
        };
        s.mastering.result = Some(Ok(Mastered {
            settings,
            before: measure,
            after: measure,
        }));
        h.settle(|ui| show(ui.ctx(), &mut p, &mut s));
        assert!(s.mastering.open);
    }
}
