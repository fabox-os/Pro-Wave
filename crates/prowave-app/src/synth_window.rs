//! The windows of the software instruments and the Electric Piano, one for each track (Logic
//! opens a plug-in window from the instrument slot). Which are open is kept in egui's memory,
//! so that the mixer and the Inspector can open one.
mod hosted;

pub(crate) use hosted::close_editor;

use crate::i18n::tr;
use crate::instrument_slot::{current, has_window, pick, Instrument};
use crate::menu_features::{Feature, WindowId};
use crate::model::{EPianoUse, Project, Track};
use crate::UiState;
use egui::{Context, Id, Ui};
use prowave_instruments::{Kind, ParamSpec};

pub(crate) const FEATURE: Feature = Feature {
    window: Some(WindowId::Synth),
    ..Feature::NONE
};

fn open_id() -> Id {
    Id::unique("instrument-windows")
}

/// The tracks whose window is open.
fn opened(ctx: &Context) -> Vec<usize> {
    ctx.data(|d| d.get_temp(open_id())).unwrap_or_default()
}

pub(crate) fn open(ctx: &Context, ti: usize) {
    let mut list = opened(ctx);
    if !list.contains(&ti) {
        list.push(ti);
        ctx.data_mut(|d| d.insert_temp(open_id(), list));
    }
}

fn close(ctx: &Context, ti: usize) {
    let mut list = opened(ctx);
    list.retain(|t| *t != ti);
    ctx.data_mut(|d| d.insert_temp(open_id(), list));
}

/// What the Inspector's instrument row says when the track has no file instrument.
pub(crate) fn shown(t: &Track) -> String {
    match current(t) {
        Instrument::Plugin(kind) => kind.name().to_string(),
        Instrument::Hosted(plugin) => crate::hosted_plugins::name(plugin).to_string(),
        Instrument::Pad => tr("Drum Pad").to_string(),
        _ => tr("None").to_string(),
    }
}

/// The Inspector's lines: choose a software instrument, or open the one the track has.
pub(crate) fn inspector_menu(ui: &mut Ui, t: &mut Track, ti: usize) {
    ui.menu_button(tr("Software Instrument"), |ui| {
        for kind in Kind::ALL {
            if ui.button(kind.name()).clicked() {
                pick(t, Instrument::Plugin(kind));
                open(ui.ctx(), ti);
                ui.close();
            }
        }
    });
    if has_window(current(t)) && ui.button(tr("Open Instrument Window")).clicked() {
        open(ui.ctx(), ti);
        ui.close();
    }
}

/// The Electric Piano's dials as knobs. The dials are the Inspector's.
pub(crate) fn electric_piano(ui: &mut Ui, piano: &mut EPianoUse) {
    let defaults = prowave_engine::epiano::defaults();
    crate::synth_views::panel(ui, tr("Electric Piano"), |ui| {
        ui.horizontal_top(|ui| {
            for (dial, name, per_unit, (low, high)) in crate::inspector::PIANO_ROWS {
                let spec = ParamSpec {
                    name: "",
                    section: "",
                    min: low as f32,
                    max: high as f32,
                    default: (defaults[dial] * per_unit).round(),
                    kind: prowave_instruments::ParamKind::Int(""),
                };
                let steps = (piano.params[dial] * per_unit).round();
                let label = tr(name).trim_end_matches([':', '：']);
                let text = crate::inspector::piano_text(dial, steps as i32);
                if let Some(v) = crate::synth_widgets::knob_with_text(ui, label, &spec, steps, text)
                {
                    let mut params = piano.params;
                    params[dial] = v / per_unit;
                    piano.params = prowave_engine::epiano::clamp(params);
                }
            }
        });
    });
}

/// The content of the window of `t`. `beat` is the playhead while the song plays.
pub(crate) fn content(ui: &mut Ui, t: &mut Track, beat: Option<f64>) {
    if let Instrument::Hosted(plugin) = current(t) {
        hosted::content(ui, t, plugin, beat);
    } else if let (Instrument::Plugin(_), Some(before)) = (current(t), t.synth.as_ref()) {
        let mut edited = before.clone();
        crate::synth_views::show(ui, &mut edited, beat);
        if t.synth.as_ref() != Some(&edited) {
            t.synth = Some(edited);
        }
    } else if let Some(mut piano) = t.epiano {
        electric_piano(ui, &mut piano);
        t.epiano = Some(piano);
    }
}

pub(crate) fn show(ctx: &Context, p: &mut Project, s: &mut UiState) {
    let beat = p.playing.then_some(p.position_beats);
    for ti in opened(ctx) {
        let Some(t) = p.tracks.get_mut(ti) else {
            close(ctx, ti);
            continue;
        };
        let now = current(t);
        if now == Instrument::Pad {
            // A pad's instrument window is its drum's, in the Drum Machine above.
            crate::drum_machine_ui::open_pad(p, s, ti);
            close(ctx, ti);
            continue;
        }
        if now == Instrument::QuickSampler {
            crate::instruments::open_quick(p, s, ti);
            close(ctx, ti);
            continue;
        }
        if !has_window(now) {
            close(ctx, ti);
            continue;
        }
        let name = crate::instrument_slot::label(t).unwrap_or_default();
        let title = format!("{name} · {}", t.name);
        let mut open = true;
        let most = ctx.content_rect().size() - egui::vec2(40.0, 90.0);
        let sliders = matches!(now, Instrument::Hosted(_));
        // A plug-in's sliders need less room than a panel of knobs.
        let size = if sliders {
            egui::vec2(520.0, 420.0)
        } else {
            egui::vec2(1_040.0, 720.0)
        };
        let outputs = t.hosted_outputs.clone();
        egui::Window::new(title)
            .id(Id::unique(("instrument_window", ti, sliders)))
            .open(&mut open)
            .default_size(most.min(size))
            .default_pos(egui::pos2(200.0, 60.0))
            .show(ctx, |ui| {
                // A plug-in's sliders scroll on their own.
                if sliders {
                    content(ui, t, beat);
                } else {
                    egui::ScrollArea::both().show(ui, |ui| content(ui, t, beat));
                }
            });
        if !open {
            close(ctx, ti);
            hosted::close_editor(t.hosted_instrument);
        }
        crate::plugin_outputs_ui::make_audible(p, ti, &outputs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    #[test]
    fn a_window_opens_once_and_closes_when_the_track_loses_its_instrument() {
        let ctx = Context::default();
        open(&ctx, 1);
        open(&ctx, 1);
        assert_eq!(opened(&ctx), vec![1]);
        let mut p = Project::demo();
        p.tracks[1] = Track::new("Keys", TrackKind::Instrument);
        pick(&mut p.tracks[1], Instrument::Plugin(Kind::Organ));
        assert_eq!(shown(&p.tracks[1]), "Vintage B3");
        pick(&mut p.tracks[1], Instrument::Synth);
        assert_eq!(shown(&p.tracks[1]), tr("None"));
        close(&ctx, 1);
        assert!(opened(&ctx).is_empty());
    }

    #[test]
    fn the_slot_of_a_quick_sampler_and_of_a_drum_pad_opens_the_window_they_have() {
        let ctx = Context::default();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        p.tracks[1] = Track::new("Keys", TrackKind::Instrument);
        pick(&mut p.tracks[1], Instrument::QuickSampler);
        assert!(has_window(current(&p.tracks[1])));
        open(&ctx, 1);
        show(&ctx, &mut p, &mut s);
        assert_eq!(s.instruments.quick, Some(1));
        assert!(opened(&ctx).is_empty());

        p.tracks[0] = Track::new("Beats", TrackKind::Instrument);
        pick(&mut p.tracks[0], Instrument::DrumMachine);
        p.sync_pad_tracks();
        let kick = p.pad_track(0, 0).expect("a pad track");
        open(&ctx, kick);
        show(&ctx, &mut p, &mut s);
        assert_eq!((s.show_drum_machine, s.drum_pad), (Some(0), 0));
        assert!(opened(&ctx).is_empty());
    }
}
