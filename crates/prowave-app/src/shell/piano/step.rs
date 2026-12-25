//! The Step Input Keyboard's window: a note a press, the value, and how notes are written.

use gpui::{div, Div, InteractiveElement, ParentElement, Styled};
use prowave_document::i18n::trf;
use prowave_studio::keys::cmds::step_input::{self, NOTES, VALUES};
use prowave_ui_kit::{dp, Button, DragValue};

use super::super::choices::say;
use super::super::controls::Param;
use super::super::Look;

/// The ids of the twelve note buttons, C first.
const IDS: [&str; 12] = [
    "step-c", "step-c#", "step-d", "step-d#", "step-e", "step-f", "step-f#", "step-g", "step-g#",
    "step-a", "step-a#", "step-b",
];
const VALUE_IDS: [&str; 8] = [
    "step-1", "step-2", "step-4", "step-8", "step-16", "step-32", "step-64", "step-128",
];

pub(in crate::shell) fn content(look: &Look) -> Div {
    let p = look.project();
    let st = &look.view().key_commands.memory.step_input;
    let line = || div().flex().flex_wrap().items_center().gap(dp(4.0));
    let notes = line().children(NOTES.iter().zip(IDS).enumerate().map(
        |(i, ((_, title, _), id))| {
            let name = title.trim_start_matches("Note ");
            Button::new(id)
                .text(name)
                .width(36.0)
                .on_click(look.act(move |s| step_input::note(&mut s.project, &mut s.ui, i as i32)))
        },
    ));
    let values = line().children(VALUES.into_iter().zip(VALUE_IDS).map(|(value, id)| {
        Button::new(id)
            .text(format!("1/{value}"))
            .width(46.0)
            .on(st.value == value)
            .on_click(look.act(move |s| step_input::settings_of(&mut s.ui).value = value))
    }));
    let toggle = |id: &'static str,
                  (text, width): (&'static str, f32),
                  on: bool,
                  flip: fn(&mut step_input::StepInput)| {
        Button::new(id)
            .text(say(text))
            .width(width)
            .on(on)
            .on_click(look.act(move |s| flip(step_input::settings_of(&mut s.ui))))
    };
    let number = |id: &'static str, label: &'static str, value: f32, range: (f32, f32), param| {
        div()
            .flex()
            .items_center()
            .gap(dp(4.0))
            .child(say(label))
            .child(
                DragValue::new(id, value, range.0, range.1, 1.0)
                    .step(1.0)
                    .width(40.0)
                    .label(say(label))
                    .format(|v| format!("{}", v.round() as i32))
                    .on_edit(look.edit(param)),
            )
    };
    let settings = line()
        .child(toggle("step-triplet", ("Triplet", 60.0), st.triplet, |s| {
            s.triplet = !s.triplet;
        }))
        .child(toggle("step-dotted", ("Dotted", 60.0), st.dotted, |s| {
            s.dotted = !s.dotted;
        }))
        .child(toggle("step-chord", ("Chord Mode", 92.0), st.chord, |s| {
            s.chord = !s.chord;
        }))
        .child(toggle(
            "step-quantize",
            ("Quantize", 72.0),
            st.quantize,
            |s| {
                s.quantize = !s.quantize;
            },
        ))
        .child(number(
            "step-velocity",
            "Velocity",
            f32::from(st.velocity),
            (1.0, 127.0),
            Param::StepVelocity,
        ))
        .child(number(
            "step-octave",
            "Octave",
            f32::from(st.octave),
            (-2.0, 8.0),
            Param::StepOctave,
        ));
    let (bar, beat, division, tick) = p.bbdt(p.position_beats);
    let at = format!("{bar} {beat} {division} {tick}");
    div()
        .debug_selector(|| "step-input".to_string())
        .flex()
        .flex_col()
        .gap(dp(8.0))
        .p(dp(10.0))
        .child(notes)
        .child(values)
        .child(settings)
        .child(trf("Next note at {}", &[&at]))
}
