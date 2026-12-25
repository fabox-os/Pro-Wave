//! The Quick Sampler window (Logic: Quick Sampler): one sound dragged, loaded or recorded in,
//! trimmed on its waveform and played Classic, One Shot or cut into Slices. The window of a
//! Drum Machine pad is the same one on the pad's Quick Sampler, with the pad's Tune.

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::SamplerUse;
use prowave_document::sampler_load::SamplerSource;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::inspector::instrument::AUDIO_TYPES;
use prowave_studio::inspector::number::note_name;
use prowave_studio::instruments::pad_quick::{keep, sampler_of};
use prowave_studio::instruments::quick::{QuickDef, QuickMode};
use prowave_studio::instruments::quick_slicing::{slice, to_pads};
use prowave_studio::instruments::quick_wave::{slice_key, trim_silence};
use prowave_studio::instruments::quick_window::{
    finish_recording, record, set_looped, Host, BEATS,
};
use prowave_studio::instruments::waveform::Wave;
use prowave_studio::instruments::{hold_key, stop_key};
use prowave_ui_kit::{dp, PadEvent};

use super::follow::State;
use super::pads::{self, gesture};
use super::parts::{self, body, error, line, weak};
use super::sampler::{choose, edit_sampler, key};
use super::sound;
use super::wave::{self, edit_quick};
use crate::shell::canvas::{Area, Canvas};
use crate::shell::Look;

/// The window of a track's Quick Sampler, or with `pad` of a Drum Machine pad's.
pub(super) fn content(look: &Look, state: &State, pad: bool) -> gpui::Div {
    let view = look.view();
    let p = look.project();
    if !pad {
        let Some(track) = view.instruments.quick else {
            return div();
        };
        let t = p.tracks.get(track);
        let Some(sampler) = t.and_then(|t| t.sampler.as_ref()) else {
            return div();
        };
        let host = Host::Track(track);
        return body().child(window(look, host, sampler, state, 0));
    }
    let Some((track, pad)) = view.instruments.pad_quick else {
        return div();
    };
    let Some(kit) = p.tracks.get(track).and_then(|t| t.drums.as_ref()) else {
        return div();
    };
    let Some(tune) = kit.pads.get(pad).map(|p| p.settings.tune) else {
        return div();
    };
    let sampler = sampler_of(kit, pad);
    let host = Host::Pad { track, pad };
    let tune = parts::slide(
        look,
        key(host, "tune"),
        tr("Tune"),
        tune,
        (-12.0, 12.0),
        " st",
        false,
        move |session, tune| {
            let p = &mut session.project;
            let Some(kit) = p.tracks.get(track).and_then(|t| t.drums.clone()) else {
                return;
            };
            let current = sampler_of(&kit, pad);
            keep(p, track, pad, &kit, &current, &current, tune);
        },
    );
    body()
        .child(tune)
        .child(window(look, host, &sampler, state, 1))
}

fn window(look: &Look, host: Host, sampler: &SamplerUse, state: &State, which: usize) -> gpui::Div {
    let column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(6.0))
        .child(toolbar(look, host, state.meters[which]));
    let message = look
        .view()
        .instruments
        .error
        .clone()
        .map(|e| error(look.theme, e));
    let column = column.children(message);
    let SamplerSource::Quick(q) = &sampler.source else {
        return column.child(tr("Load an audio file to start."));
    };
    let modes = QuickMode::ALL.into_iter().enumerate().map(|(i, mode)| {
        parts::tab(
            look,
            key(host, format!("mode{i}")),
            tr(mode.name()),
            q.mode == mode,
            move |session| edit_quick(session, host, |q, _| q.mode = mode),
        )
    });
    let reverse = parts::check(
        look,
        key(host, "reverse"),
        tr("Reverse"),
        q.reverse,
        move |session, on| edit_quick(session, host, |q, _| q.reverse = on),
    );
    let column = column.child(line().children(modes).child(reverse));
    let empty = |text: String| {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(dp(wave::SIZE.0))
            .h(dp(wave::SIZE.1))
            .child(text)
    };
    if q.path.as_os_str().is_empty() {
        return column.child(empty(
            tr("Drop an audio file here, load one or record.").to_string(),
        ));
    }
    let wave = match &state.waves[which] {
        None => return column.child(empty(tr("Loading…").to_string())),
        Some(Err(e)) => return column.child(error(look.theme, trf("Cannot load: {}", &[e]))),
        Some(Ok(wave)) => wave,
    };
    let name = q.path.file_name().map(|n| n.to_string_lossy().into_owned());
    let seconds = f64::from(wave.frames()) / f64::from(wave.sample.sample_rate);
    let trim = {
        let wave = wave.clone();
        parts::push(
            look,
            key(host, "trim"),
            tr("Trim Silence"),
            move |session| {
                edit_quick(session, host, |q, _| trim_silence(q, &wave));
            },
        )
    };
    let whole = parts::push(look, key(host, "whole"), tr("Whole File"), move |session| {
        edit_quick(session, host, |q, _| (q.start, q.end) = (0, 0));
    });
    let column = column
        .child(wave::area(look, host, q, wave))
        .child(format!("{} · {seconds:.2} s", name.unwrap_or_default()))
        .child(line().child(trim).child(whole));
    let column = column.child(match q.mode {
        QuickMode::Classic => classic(look, host, q, wave.clone()),
        QuickMode::Slice => slicing(look, host, q, wave.clone()),
        QuickMode::OneShot => root_key(look, host, q),
    });
    let open = state.modulation_open;
    let fold = parts::button(
        key(host, "modulation"),
        format!("{} {}", if open { "▾" } else { "▸" }, tr("Modulation")),
    )
    .on_click(look.on_shell(|shell, _, cx| {
        shell.instruments.modulation_open ^= true;
        cx.notify();
    }));
    let column = column
        .child(sound::dials(look, host, sampler.params))
        .child(sound::filter(look, host, sampler))
        .child(line().child(fold));
    if !open {
        return column;
    }
    column
        .child(sound::generators(look, host, sampler))
        .child(sound::matrix(look, host, sampler))
}

/// Load Sample…, Record and Stop with the level of what is being recorded.
fn toolbar(look: &Look, host: Host, meter: Option<(f32, f32)>) -> gpui::Div {
    let load = choose(
        look,
        key(host, "load"),
        tr("Load Sample…"),
        || FileDialogSpec::new(Picker::OpenFile).filter("Audio", AUDIO_TYPES),
        move |shell, path| {
            let session = &mut shell.session;
            host.load(&mut session.project, &mut session.ui, &path);
        },
    );
    let row = line().child(load);
    let Some((seconds, level)) = meter else {
        let text = format!("⏺ {}", tr("Record"));
        return row.child(parts::push(
            look,
            key(host, "record"),
            text,
            move |session| {
                record(&mut session.ui, host);
            },
        ));
    };
    let stop = parts::push(
        look,
        key(host, "stop"),
        format!("⏹ {}", tr("Stop")),
        move |session| finish_recording(&mut session.project, &mut session.ui, host),
    );
    let bar = div()
        .relative()
        .w(dp(120.0))
        .h(dp(14.0))
        .rounded(dp(3.0))
        .bg(look.theme.plugin_well)
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(dp(120.0 * level.min(1.0)))
                .rounded(dp(3.0))
                .bg(look.theme.meter_green),
        );
    row.child(stop)
        .child(bar)
        .child(weak(look.theme, format!("{seconds:.1} s")))
}

fn root_key(look: &Look, host: Host, q: &QuickDef) -> gpui::Div {
    let value = parts::number(
        look,
        key(host, "root"),
        f32::from(q.root),
        (0.0, 127.0),
        0.25,
        56.0,
        |v| note_name(v as u8),
        move |session, v| edit_quick(session, host, |q, _| q.root = v.round() as u8),
    )
    .step(1.0);
    line().child(tr("Root Key")).child(value)
}

fn classic(look: &Look, host: Host, q: &QuickDef, wave: std::sync::Arc<Wave>) -> gpui::Div {
    let looped = parts::check(
        look,
        key(host, "loop"),
        tr("Loop"),
        q.looped,
        move |session, on| edit_quick(session, host, |q, _| set_looped(q, on, &wave)),
    );
    div()
        .flex()
        .flex_col()
        .gap(dp(4.0))
        .child(root_key(look, host, q))
        .child(looped)
}

/// The controls of Slice mode.
fn slicing(look: &Look, host: Host, q: &QuickDef, wave: std::sync::Arc<Wave>) -> gpui::Div {
    let view = match host {
        Host::Track(_) => &look.view().instruments.quick_view,
        Host::Pad { .. } => &look.view().instruments.pad_quick_view,
    };
    let at = host.view();
    let by = |id: &str, text: &str, by_beat: bool| {
        parts::tab(
            look,
            key(host, id),
            tr(text),
            view.by_beat == by_beat,
            move |session| {
                at(&mut session.ui).by_beat = by_beat;
            },
        )
    };
    let mut choose_by = line()
        .child(by("by-transient", "Transient", false))
        .child(by("by-beat", "Beat", true));
    if view.by_beat {
        for (i, (beats, name)) in BEATS.into_iter().enumerate() {
            choose_by = choose_by.child(parts::tab(
                look,
                key(host, format!("beats{i}")),
                name,
                view.beats == beats,
                move |session| at(&mut session.ui).beats = beats,
            ));
        }
    } else {
        let sensitivity = prowave_ui_kit::Slider::new(
            key(host, "sensitivity"),
            view.sensitivity,
            prowave_ui_kit::Taper::linear(0.0, 1.0),
        )
        .width(110.0)
        .label(tr("Sensitivity"))
        .on_edit(parts::held(&look.shell, move |session, v| {
            at(&mut session.ui).sensitivity = v;
        }));
        choose_by = choose_by.child(tr("Sensitivity")).child(sensitivity);
    }
    let cut = {
        let wave = wave.clone();
        parts::push(look, key(host, "slice"), tr("Slice"), move |session| {
            let p = session.project.clone();
            edit_quick(session, host, |q, s| slice(&p, q, &wave, at(s)));
        })
    };
    let choose_by = choose_by.child(cut);
    let count = q.slice_points().len();
    let clear = parts::push(
        look,
        key(host, "clear"),
        tr("Clear Slices"),
        move |session| {
            edit_quick(session, host, |q, _| q.slices.clear());
        },
    );
    let first = parts::number(
        look,
        key(host, "first-key"),
        f32::from(q.slice_key),
        (0.0, 127.0),
        0.25,
        56.0,
        |v| note_name(v as u8),
        move |session, v| edit_quick(session, host, |q, _| q.slice_key = v.round() as u8),
    )
    .step(1.0);
    let counts = line()
        .child(trf("Slices: {}", &[&count.to_string()]))
        .child(clear)
        .child(tr("First Key"))
        .child(first);
    let play = host.played_on(look.project());
    let keys = (0..count).map(|i| {
        let pitch = slice_key(q, i);
        let paint = {
            let (face, ink, text) = (look.theme.button, look.theme.text, note_name(pitch));
            move |c: &mut Canvas| {
                c.round(Area::new(0.0, 0.0, 36.0, 24.0), 4.0, face);
                pads::centred(c, 18.0, 12.0, 11.0, ink, &text);
            }
        };
        let on = gesture(&look.shell, move |session, event| match event {
            PadEvent::Down { .. } => hold_key(&mut session.ui, play, pitch, 100),
            PadEvent::Up { .. } => stop_key(&mut session.ui),
            _ => {}
        });
        pads::surface(key(host, format!("slice-key{i}")), (36.0, 24.0), paint, on)
    });
    let keys = div()
        .flex()
        .flex_wrap()
        .flex_shrink_0()
        .gap(dp(4.0))
        .w(dp(wave::SIZE.0))
        .children(keys);
    let text = match host {
        Host::Track(_) => tr("Copy Slices to Drum Pads"),
        Host::Pad { .. } => tr("Slice to Pads"),
    };
    let tip = match host {
        Host::Track(_) => None,
        Host::Pad { .. } => Some(tr("The slices go onto this pad and the ones after it.")),
    };
    let frames = wave.frames();
    let spread = parts::push(look, key(host, "to-pads"), text, move |session| {
        let mut sampler = None;
        edit_sampler(session, host, |current, _| sampler = Some(current.clone()));
        if let Some(sampler) = sampler {
            to_pads(
                &mut session.project,
                &mut session.ui,
                host,
                &sampler,
                frames,
            );
        }
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .child(choose_by)
        .child(counts)
        .child(keys)
        .child(line().child(match tip {
            Some(tip) => spread.tooltip(tip),
            None => spread,
        }))
}
