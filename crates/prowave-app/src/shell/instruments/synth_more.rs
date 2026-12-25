//! The windows of Alchemy (sources, morph pad, multi-stage envelope), Ultrabeat (voices and
//! steps) and the orchestra (articulation set).

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::synth_use::SynthUse;
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::inspector::number::note_name;
use prowave_studio::prowave_instruments::{alchemy, orchestra, ultrabeat, Kind};
use prowave_studio::synth_window::dials;
use prowave_ui_kit::dp;

use super::follow::State;
use super::pads;
use super::parts::{self, body, boxed, line, strong, weak};
use super::synth::{cell, control, id, number, sections, set, synth_of};
use crate::shell::{Look, Shell};

const AUDIO: [&str; 6] = ["wav", "aif", "aiff", "flac", "mp3", "ogg"];

pub(super) fn alchemy(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let name = s
        .sample
        .as_deref()
        .and_then(|f| std::path::Path::new(f).file_name())
        .map_or_else(
            || tr("Built-in").to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
    let load = parts::button(id(track, "load-sample"), tr("Load Sample…")).on_click(look.on_shell(
        move |shell: &mut Shell, window, cx| {
            let spec = FileDialogSpec::new(Picker::OpenFile).filter("Audio", &AUDIO);
            shell.pick_then(spec, window, cx, move |shell, path, _, _| {
                if let Some(synth) = synth_of(&mut shell.session, track) {
                    synth.sample = Some(path.to_string_lossy().into_owned());
                }
            });
        },
    ));
    let clear = s.sample.is_some().then(|| {
        parts::push(look, id(track, "clear-sample"), "×", move |session| {
            if let Some(synth) = synth_of(session, track) {
                synth.sample = None;
            }
        })
    });
    let source = line()
        .child(strong(tr("Source B Sample:")))
        .child(name)
        .child(load)
        .children(clear);
    body()
        .child(source)
        .child(sections(look, track, s, 0..alchemy::MSEG_FIRST, &|_| true))
        .child(
            line()
                .items_start()
                .child(morph(look, track, s))
                .child(mseg(look, track, s)),
        )
}

/// The morph pad and what each of its four corners holds.
fn morph(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let place = (s.get(alchemy::MORPH_X), s.get(alchemy::MORPH_Y));
    let corners = ["A", "B", "C", "D"].map(String::from);
    let pad = pads::xy(
        look,
        id(track, "morph"),
        140.0,
        corners,
        place,
        move |session, x, y| {
            if let Some(synth) = synth_of(session, track) {
                // Moving the pad turns morphing on.
                synth.set(alchemy::MORPH_ON, 1.0);
                synth.set(alchemy::MORPH_X, x);
                synth.set(alchemy::MORPH_Y, y);
            }
        },
    );
    let titles = ["", "A", "B", "C", "D"];
    let width = |i: usize| if i == 0 { 100.0 } else { 46.0 };
    let head = line().children(
        titles
            .iter()
            .enumerate()
            .map(|(i, t)| cell(width(i)).child(weak(look.theme, *t))),
    );
    let rows = [
        (tr("Source Mix"), 0.005),
        (tr("Cutoff"), 20.0),
        (tr("Resonance"), 0.005),
        (tr("Grain Position"), 0.005),
        (tr("Unison Detune"), 0.2),
    ];
    let rows = rows.into_iter().enumerate().map(|(field, (title, speed))| {
        let corners = (0..alchemy::CORNERS).map(|corner| {
            let at = alchemy::CORNER_FIRST + corner * alchemy::CORNER_FIELDS + field;
            cell(46.0).child(number(look, track, s, at, speed))
        });
        line().child(cell(100.0).child(title)).children(corners)
    });
    let table = div()
        .flex()
        .flex_col()
        .gap(dp(4.0))
        .child(head)
        .children(rows);
    boxed(look.theme, tr("Morph Pad")).child(line().items_start().child(pad).child(table))
}

/// The multi-stage envelope, drawn and dragged.
fn mseg(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let points: Vec<(f32, f32)> = (0..alchemy::MSEG_POINTS)
        .map(|i| {
            let at = alchemy::MSEG_FIRST + i * 2;
            (s.get(at), s.get(at + 1))
        })
        .collect();
    let sustain = s.get(alchemy::MSEG_SUSTAIN) as usize;
    let envelope = pads::envelope(
        look,
        id(track, "mseg"),
        (260.0, 120.0),
        points,
        sustain,
        move |session, i, time, level| {
            if let Some(synth) = synth_of(session, track) {
                let at = alchemy::MSEG_FIRST + i * 2;
                synth.set(at, time);
                synth.set(at + 1, level);
            }
        },
    );
    boxed(look.theme, "MSEG").child(envelope).child(weak(
        look.theme,
        tr("Drag a point to set its time and level."),
    ))
}

pub(super) fn ultrabeat(look: &Look, track: usize, s: &SynthUse, state: &State) -> gpui::Div {
    let voice = state.voice.min(ultrabeat::VOICE_COUNT - 1);
    let length = dials::pattern_length(s);
    let beat = look
        .project()
        .playing
        .then_some(look.project().position_beats);
    let playing = dials::playing_step(s, beat, length);
    let general = sections(look, track, s, 0..ultrabeat::voice_param(0, 0), &|_| true);
    body().child(general).child(
        line()
            .items_start()
            .child(step_grid(look, track, s, voice, length, playing))
            .child(voice_editor(look, track, s, voice, length)),
    )
}

/// Every voice and its steps.
fn step_grid(
    look: &Look,
    track: usize,
    s: &SynthUse,
    voice: usize,
    length: usize,
    playing: Option<usize>,
) -> gpui::Div {
    let rows = ultrabeat::KIT.iter().enumerate().map(|(v, drum)| {
        let name = format!("{:>2} {}", v + 1, drum.name);
        let shell = look.shell.clone();
        let select = parts::button(id(track, format!("voice{v}")), name)
            .look(prowave_ui_kit::ButtonLook::Plain)
            .width(100.0)
            .height(14.0)
            .on(v == voice)
            .on_click(move |_, cx| {
                shell.update(cx, |shell, cx| {
                    shell.instruments.voice = v;
                    cx.notify();
                });
            });
        let steps = (0..length).map(|step| {
            let at = ultrabeat::step_param(v, step);
            pads::step(
                id(track, format!("step{v}-{step}")),
                s.get(at),
                step % 4 == 0,
                playing == Some(step),
                look.on_shell(move |shell, window, cx| {
                    if let Some(synth) = synth_of(&mut shell.session, track) {
                        let on = synth.get(at) >= 1.0;
                        synth.set(at, if on { 0.0 } else { 100.0 });
                    }
                    // The voice of the step is the one edited.
                    shell.instruments.voice = v;
                    shell.acted(window, cx);
                }),
            )
        });
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(dp(1.0))
            .child(select)
            .children(steps)
    });
    let grid = div().flex().flex_col().gap(dp(1.0)).children(rows);
    boxed(look.theme, tr("Voices and Steps")).child(grid)
}

/// The sound of one voice and the velocity of each of its steps.
fn voice_editor(look: &Look, track: usize, s: &SynthUse, voice: usize, length: usize) -> gpui::Div {
    const PER_ROW: usize = 5;
    let title = trf("Voice {}: {}", &[&(voice + 1), &ultrabeat::KIT[voice].name]);
    let fields = (0..ultrabeat::FIELDS.div_ceil(PER_ROW)).map(|row| {
        let fields = row * PER_ROW..((row + 1) * PER_ROW).min(ultrabeat::FIELDS);
        line().items_start().children(
            fields.map(|field| control(look, track, s, ultrabeat::voice_param(voice, field))),
        )
    });
    let velocities = (0..length.div_ceil(8)).map(|row| {
        line().children((row * 8..((row + 1) * 8).min(length)).map(|step| {
            let at = ultrabeat::step_param(voice, step);
            let value = parts::whole(
                look,
                id(track, format!("velocity{voice}-{step}")),
                s.get(at),
                (0.0, 127.0),
                set(track, at),
            )
            .width(28.0);
            line()
                .gap(dp(2.0))
                .child(weak(look.theme, format!("{}", step + 1)))
                .child(value)
        }))
    });
    let clear = parts::push(
        look,
        id(track, "clear-pattern"),
        tr("Clear Pattern"),
        move |session| {
            if let Some(synth) = synth_of(session, track) {
                dials::clear_pattern(synth);
            }
        },
    );
    boxed(look.theme, title)
        .children(fields)
        .child(tr("Step Velocity:"))
        .children(velocities)
        .child(clear)
}

pub(super) fn orchestra(look: &Look, track: usize, s: &SynthUse) -> gpui::Div {
    let family = if s.kind == Kind::Horns {
        orchestra::Family::Horns
    } else {
        orchestra::Family::Strings
    };
    let titles = [
        ("ID", 28.0),
        (tr("Articulation"), 140.0),
        (tr("Key Switch"), 72.0),
        ("", 40.0),
        (tr("Channel"), 64.0),
        (tr("Velocity From"), 90.0),
    ];
    let head = line().children(titles.map(|(t, w)| cell(w).child(strong(t))));
    let current = s.get(orchestra::ARTICULATION) as usize;
    let rows = orchestra::articulations(family)
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let at = orchestra::TRIGGER_FIRST + i * orchestra::TRIGGER_FIELDS;
            let choose = set(track, orchestra::ARTICULATION);
            let pick = parts::tab(
                look,
                id(track, format!("articulation{i}")),
                tr(name),
                i == current,
                move |session| choose(session, i as f32),
            )
            .width(132.0)
            .height(18.0);
            line()
                .child(cell(28.0).child(format!("{}", i + 1)))
                .child(cell(140.0).child(pick))
                .child(cell(72.0).child(number(look, track, s, at, 0.1)))
                .child(cell(40.0).child(note_name(s.get(at) as u8)))
                .child(cell(64.0).child(number(look, track, s, at + 1, 0.1)))
                .child(cell(90.0).child(number(look, track, s, at + 2, 0.5)))
        });
    let help =
        tr("Key switches, MIDI channels or velocities choose the articulation, as Switching says.");
    body()
        .child(sections(
            look,
            track,
            s,
            0..orchestra::TRIGGER_FIRST,
            &|_| true,
        ))
        .child(
            boxed(look.theme, tr("Articulation Set"))
                .child(head)
                .children(rows)
                .child(weak(look.theme, help)),
        )
}
