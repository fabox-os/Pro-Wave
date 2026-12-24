//! The interface of [`prowave_studio::skimmer_ui`].
pub(crate) use prowave_studio::skimmer_ui::*;

use crate::egui_edge::ContextWaker;
use crate::i18n::tr;
use crate::model::Project;
use crate::UiState;
use egui::{RichText, Slider};

pub fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    finish(&ctx.waker(), p, s);
    if !s.skimmer.open {
        return;
    }
    let pick = target(p, s);
    let name = pick.and_then(|(t, r)| p.tracks.get(t)?.regions.get(r).map(|r| r.name.clone()));
    let busy = s.skimmer.job.is_some();
    let mut settings = s.skimmer.settings.unwrap_or_default();
    let mut go = false;
    let mut open = true;
    egui::Window::new(tr("Skimmer"))
        .open(&mut open)
        .default_pos([440.0, 110.0])
        .default_width(340.0)
        .resizable(false)
        .show(ctx, |ui| {
            match &name {
                Some(n) => ui.label(RichText::new(n).strong()),
                None => ui.label(RichText::new(tr("Select an audio region to clean up.")).weak()),
            };
            ui.add_space(6.0);
            ui.checkbox(&mut settings.dc, tr("Remove DC Offset"));
            ui.checkbox(&mut settings.clicks, tr("Remove Clicks"));
            ui.add_enabled(
                settings.clicks,
                Slider::new(&mut settings.click_sensitivity, 1.0..=10.0)
                    .text(tr("Sensitivity"))
                    .fixed_decimals(1),
            );
            ui.checkbox(&mut settings.noise, tr("Reduce Noise"));
            ui.add_enabled_ui(settings.noise, |ui| {
                ui.add(
                    Slider::new(&mut settings.reduction_db, 0.0..=30.0)
                        .text(tr("Reduction"))
                        .suffix(" dB")
                        .fixed_decimals(0),
                );
                ui.add(
                    Slider::new(&mut settings.noise_sensitivity, 1.0..=10.0)
                        .text(tr("Sensitivity"))
                        .fixed_decimals(1),
                );
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let nothing = !(settings.dc || settings.clicks || settings.noise);
                let can = pick.is_some() && !busy && !nothing;
                let label = if busy {
                    tr("Cleaning…")
                } else {
                    tr("Clean Up")
                };
                if ui.add_enabled(can, egui::Button::new(label)).clicked() {
                    go = true;
                }
                if busy {
                    ui.spinner();
                }
            });
        });
    s.skimmer.settings = Some(settings);
    s.skimmer.open = open;
    if go {
        if let Some((t, r)) = pick {
            start(p, s, t, r);
        }
    }
}
