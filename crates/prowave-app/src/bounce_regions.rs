//! The interface of [`prowave_studio::bounce_regions`].
pub(crate) use prowave_studio::bounce_regions::*;

use crate::bounce_tracks::{self, Source};
use crate::egui_edge::ContextWaker;
use crate::i18n::{tr, trf};
#[cfg(test)]
use crate::model::Region;
use crate::model::{Project, TrackKind};
use crate::render_queue::End;
use crate::UiState;
use std::path::Path;

#[path = "bounce_regions_place.rs"]
mod place;

fn all_audio(p: &Project, regions: &[(usize, usize)]) -> bool {
    regions.iter().all(|&(t, r)| {
        p.tracks
            .get(t)
            .is_some_and(|t| t.kind == TrackKind::Audio && t.regions.get(r).is_some())
    })
}

fn start(p: &Project, s: &mut UiState, options: Options, folder: &Path) {
    let regions = targets(p, &s.tracks);
    let typed = options.name.trim().to_string();
    let planned: Vec<Planned> = regions
        .iter()
        .filter_map(|&(t, r)| {
            let name = if regions.len() == 1 && !typed.is_empty() {
                typed.clone()
            } else {
                format!("{}_bip", p.tracks[t].regions[r].name)
            };
            planned(p, t, &[r], name)
        })
        .collect();
    let mut options = options;
    if !all_audio(p, &regions) {
        options.destination = Destination::NewTrack;
    }
    let mut taken = Vec::new();
    let (kept, normalize, tail) = (Kept::of(&options), options.normalize, options.tail);
    let jobs = planned
        .iter()
        .map(|one| job(p, one, kept, normalize, tail, folder, &mut taken))
        .collect();
    let plan = Plan::InPlace {
        options,
        regions: planned,
    };
    run(s, jobs, plan, folder);
}

/// How many bars `file` lasts when it starts at `start_beat`.
pub(crate) fn bars_of(p: &Project, start_beat: f64, file: &prowave_engine::AudioFile) -> f32 {
    let tempo = p.tempo_map();
    let seconds = file.frames as f64 / f64::from(file.sample_rate.max(1));
    let end_beat = tempo.beat_at(tempo.seconds_at(start_beat) + seconds);
    (p.beats_to_bar(end_beat) - p.beats_to_bar(start_beat)).max(1.0 / 64.0) as f32
}

fn poll(ctx: &egui::Context, p: &mut Project, s: &mut UiState) {
    let Some((queue, _)) = s.file_menu.in_regions.running.as_mut() else {
        return;
    };
    let end = queue.poll();
    let cancel =
        end.is_none() && crate::render_queue::window(queue, ctx, tr("Bouncing regions in place"));
    if cancel {
        s.file_menu.in_regions.running = None;
        s.status = Some(tr("Bounce cancelled.").into());
        return;
    }
    let Some(end) = end else {
        return;
    };
    let Some((_, plan)) = s.file_menu.in_regions.running.take() else {
        return;
    };
    s.status = Some(match end {
        End::Done(files) => match place::place(p, &plan, &files, &ctx.waker()) {
            Ok(added) => {
                s.tracks.clear_selection();
                s.tracks.selected = added.first().copied();
                s.tracks.extra = added.iter().skip(1).copied().collect();
                if let Some(&(t, _)) = added.first() {
                    p.selected_track = t;
                }
                s.piano.selected.clear();
                match &plan {
                    Plan::Join(one) => trf("Bounced {} in place", &[&one.name]),
                    Plan::InPlace { regions, .. } => match regions.as_slice() {
                        [one] => trf("Bounced {} in place", &[&one.name]),
                        _ => trf("bounced {} regions in place", &[&regions.len()]),
                    },
                }
            }
            Err(e) => trf("Bounce failed: {}", &[&e]),
        },
        End::Cancelled => tr("Bounce cancelled.").into(),
        End::Failed(e) => trf("Bounce failed: {}", &[&e]),
    });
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
    poll(ctx, p, s);
    if std::mem::take(&mut s.file_menu.in_regions.asked) {
        open(p, s);
    }
    window(ctx, p, s);
}

#[cfg(test)]
#[path = "bounce_regions_tests.rs"]
mod tests;
