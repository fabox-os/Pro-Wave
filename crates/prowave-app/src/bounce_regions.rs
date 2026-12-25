//! The interface of [`prowave_studio::bounce_regions`].
pub(crate) use prowave_studio::bounce_regions::*;

use crate::bounce_tracks::{self, Source};
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
use crate::model::Project;
#[cfg(test)]
use crate::model::Region;
use crate::UiState;

fn progress(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    poll(p, s, &ctx.waker());
    let Some((queue, _)) = s.file_menu.in_regions.running.as_ref() else {
        return;
    };
    if crate::render_queue::window(queue, ctx, tr("Bouncing regions in place")) {
        cancel(s);
    }
}

fn window(ctx: &egui::Context, p: &Project, s: &mut UiState) {
    let Some(mut o) = s.file_menu.in_regions.dialog.clone() else {
        return;
    };
    let regions = targets(p, &s.tracks);
    let same_track = all_audio(p, &regions);
    if !same_track {
        o.destination = Destination::NewTrack;
    }
    let (mut go, mut cancel) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("bounce-regions")).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.heading(tr("Bounce Regions in Place"));
        ui.add_space(6.0);
        if regions.len() == 1 {
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut o.name);
            });
        } else {
            ui.label(trf("{} regions will be bounced.", &[&regions.len()]));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Destination"));
            ui.radio_value(&mut o.destination, Destination::NewTrack, tr("New Track"));
            ui.add_enabled_ui(same_track, |ui| {
                ui.radio_value(&mut o.destination, Destination::SameTrack, tr("Same Track"));
            });
        });
        ui.add_enabled_ui(o.destination == Destination::NewTrack, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Source"));
                ui.radio_value(&mut o.source, Source::Leave, tr("Leave"));
                ui.radio_value(&mut o.source, Source::Mute, tr("Mute"));
                ui.radio_value(&mut o.source, Source::Delete, tr("Delete"));
            });
            ui.checkbox(&mut o.bypass_effects, tr("Bypass effect plug-ins"));
            ui.checkbox(&mut o.automation, tr("Include volume/pan automation"));
        });
        ui.checkbox(&mut o.tail, tr("Include audio tail"));
        ui.horizontal(|ui| {
            ui.label(tr("Normalize"));
            bounce_tracks::normalize_combo(ui, &mut o.normalize);
        });
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui
                .add_enabled(!regions.is_empty(), egui::Button::new(tr("OK")))
                .clicked();
            cancel = ui.button(tr("Cancel")).clicked();
        });
    });
    s.file_menu.in_regions.dialog = Some(o.clone());
    if cancel || modal.should_close() {
        s.file_menu.in_regions.dialog = None;
    } else if go {
        s.file_menu.in_regions.dialog = None;
        start(p, s, o, &crate::project_io::bounces_dir());
    }
}

pub(crate) fn show(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    progress(ctx, p, s);
    if std::mem::take(&mut s.file_menu.in_regions.asked) {
        open(p, s);
    }
    window(ctx, p, s);
}

#[cfg(test)]
#[path = "bounce_regions_tests.rs"]
mod tests;
