//! The interface of [`prowave_studio::synth_window`].

mod hosted;
use crate::i18n::tr;
use crate::instrument_slot::{current, Instrument};
use crate::model::{EPianoUse, Project, Track};
use crate::UiState;
use egui::{Context, Id, Ui};
use prowave_instruments::ParamSpec;
pub(crate) use prowave_studio::synth_window::{close, follow, open, title};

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

/// Opens the windows the slots of a strip asked for.
pub(crate) fn open_asked(s: &mut UiState) {
    if let Some(ti) = s.mixer.instrument_asked.take() {
        open(s, ti);
    }
    if std::mem::take(&mut s.mixer.midi_fx_asked) {
        s.show_midi_fx = true;
    }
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
    follow(p, s);
    for ti in s.instruments.windows.clone() {
        let Some(t) = p.tracks.get_mut(ti) else {
            continue;
        };
        let now = current(t);
        let title = title(t);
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
            close(p, s, ti);
        }
        prowave_studio::plugin_outputs::make_audible(p, ti, &outputs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument_slot::{has_window, pick};
    use crate::model::TrackKind;
    use prowave_instruments::Kind;
    use prowave_studio::inspector::instrument::shown;

    #[test]
    fn a_window_opens_once_and_closes_when_the_track_loses_its_instrument() {
        let (mut p, mut s) = (Project::demo(), UiState::new());
        open(&mut s, 1);
        open(&mut s, 1);
        assert_eq!(s.instruments.windows, vec![1]);
        p.tracks[1] = Track::new("Keys", TrackKind::Instrument);
        pick(&mut p.tracks[1], Instrument::Plugin(Kind::Organ));
        assert_eq!(shown(&p.tracks[1]), "Vintage B3");
        pick(&mut p.tracks[1], Instrument::Synth);
        assert_eq!(shown(&p.tracks[1]), tr("None"));
        close(&p, &mut s, 1);
        assert!(s.instruments.windows.is_empty());
    }

    #[test]
    fn the_slot_of_a_quick_sampler_and_of_a_drum_pad_opens_the_window_they_have() {
        let ctx = Context::default();
        let (mut p, mut s) = (Project::demo(), UiState::new());
        p.tracks[1] = Track::new("Keys", TrackKind::Instrument);
        pick(&mut p.tracks[1], Instrument::QuickSampler);
        assert!(has_window(current(&p.tracks[1])));
        open(&mut s, 1);
        show(&ctx, &mut p, &mut s);
        assert_eq!(s.instruments.quick, Some(1));
        assert!(s.instruments.windows.is_empty());

        p.tracks[0] = Track::new("Beats", TrackKind::Instrument);
        pick(&mut p.tracks[0], Instrument::DrumMachine);
        p.sync_pad_tracks();
        let kick = p.pad_track(0, 0).expect("a pad track");
        open(&mut s, kick);
        show(&ctx, &mut p, &mut s);
        assert_eq!((s.show_drum_machine, s.drum_pad), (Some(0), 0));
        assert!(s.instruments.windows.is_empty());
    }
}
