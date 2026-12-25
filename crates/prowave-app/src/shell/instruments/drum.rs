//! The Drum Machine window (Logic: Drum Machine Designer): 48 pads in three banks of sixteen
//! on the keys 36 to 83, played by clicking them. Below them are the settings of the selected
//! pad (which drum it plays or a sample you load, Tune, Decay, Tone and Choke group); beside
//! them its Quick Sampler or drum voice and its track's channel strip (`pad_strip.rs`).

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_engine::drum_machine::{key_of, PadKind, BANK, MAX_CHOKE, PADS};
use prowave_studio::drum_kit::window::{
    bank_name, choke_of, load_sample, press, release, selected, set_kind, show_bank,
};
use prowave_studio::drum_kit::{DrumsUse, PadUse};
use prowave_studio::file_dialog::{FileDialogSpec, Picker};
use prowave_studio::inspector::number::note_name;
use prowave_studio::instruments::pad_quick;
use prowave_studio::session::Session;
use prowave_studio::ViewState;
use prowave_ui_kit::{dp, hex, PadEvent};

use super::pad_strip;
use super::pads::{self, centred, gesture};
use super::parts::{self, body, error, line};
use super::sampler::choose;
use crate::shell::canvas::{Area, Canvas};
use crate::shell::Look;

const PAD_W: f32 = 104.0;
const PAD_H: f32 = 58.0;
const SAMPLES: [&str; 8] = ["wav", "aif", "aiff", "flac", "ogg", "mp3", "caf", "m4a"];

/// Changes the kit of `track`; `pad` is the one selected.
pub(super) fn edit_kit(
    session: &mut Session,
    track: usize,
    change: impl FnOnce(&mut DrumsUse, usize, &mut ViewState),
) {
    let (p, s) = (&mut session.project, &mut session.ui);
    let Some(kit) = p.tracks.get(track).and_then(|t| t.drums.clone()) else {
        return;
    };
    let pad = selected(s);
    let mut edited = kit.clone();
    change(&mut edited, pad, s);
    if edited != kit {
        p.set_drums(track, edited);
    }
}

fn edit_pad(session: &mut Session, track: usize, change: impl FnOnce(&mut PadUse)) {
    edit_kit(session, track, |kit, pad, _| {
        if let Some(used) = kit.pads.get_mut(pad) {
            change(used);
        }
    });
}

pub(super) fn content(look: &Look) -> gpui::Div {
    let view = look.view();
    let Some(track) = view.show_drum_machine else {
        return div();
    };
    let t = look.project().tracks.get(track);
    let Some(kit) = t.and_then(|t| t.drums.as_ref()) else {
        return div();
    };
    let index = view.drum_pad.min(PADS - 1);
    let first = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(6.0))
        .w(dp(4.0 * PAD_W + 3.0 * 6.0))
        .child(banks(look))
        .child(grid(look, track, kit))
        .child(editor(look, track, kit, index));
    let kind = kit.pads[index].settings.kind;
    let voice = match kind {
        PadKind::Sample => Some(line().child(parts::push(
            look,
            "drum-quick-sampler",
            tr("Quick Sampler…"),
            move |session| pad_quick::open(&mut session.ui, track, index),
        ))),
        PadKind::Empty => None,
        _ => Some(pad_strip::voice(
            look,
            track,
            index,
            &kit.pads[index].settings,
        )),
    };
    let second = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(8.0))
        .w(dp(300.0))
        .children(voice)
        .child(pad_strip::strip(look, track, index));
    body().child(
        line()
            .items_start()
            .gap(dp(12.0))
            .child(first)
            .child(second),
    )
}

/// The three banks of sixteen pads.
fn banks(look: &Look) -> gpui::Div {
    let shown = look.view().drum_pad.min(PADS - 1) / BANK;
    line().children((0..PADS / BANK).map(|bank| {
        parts::tab(
            look,
            format!("drum-bank{bank}"),
            bank_name(bank),
            bank == shown,
            move |session| show_bank(&mut session.ui, bank),
        )
    }))
}

/// The 4 x 4 grid of the selected pad's bank: the bottom row is its first four pads, as on a
/// drum machine. Pressing a pad selects it and plays it; letting go ends its note.
fn grid(look: &Look, track: usize, kit: &DrumsUse) -> gpui::Div {
    let view = look.view();
    let base = view.drum_pad.min(PADS - 1) / BANK * BANK;
    let rows = (0..4).rev().map(|row| {
        line().children((0..4).map(|col| {
            let pad = base + row * 4 + col;
            let selected = view.drum_pad == pad;
            let down = view.drum_held == Some(pad);
            let label = kit.pad_label(pad);
            let key = note_name(key_of(pad));
            let choke = kit.pads[pad].settings.choke;
            let paint = move |c: &mut Canvas| {
                let area = Area::new(0.0, 0.0, PAD_W, PAD_H);
                c.round(area, 6.0, if down { hex(0x5b8dd9) } else { hex(0x3a3d44) });
                let (width, edge) = if selected {
                    (2.0, hex(0xff9f40))
                } else {
                    (1.0, hex(0x222222))
                };
                c.outline(area, 6.0, width, edge);
                centred(
                    c,
                    PAD_W / 2.0,
                    PAD_H / 2.0 - 6.0,
                    12.0,
                    hex(0xffffff),
                    &label,
                );
                c.text(8.0, PAD_H - 8.0, 10.0, hex(0xb0b0b0), &key);
                if choke > 0 {
                    let text = format!("C{choke}");
                    c.text_right(PAD_W - 8.0, PAD_H - 8.0, 10.0, hex(0xe0b060), &text);
                }
            };
            let on = gesture(&look.shell, move |session, event| match event {
                PadEvent::Down { .. } => press(&mut session.ui, track, pad),
                PadEvent::Up { .. } => release(&mut session.ui),
                _ => {}
            });
            pads::surface(format!("drum-pad{pad}").into(), (PAD_W, PAD_H), paint, on)
        }))
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(6.0))
        .children(rows)
}

/// The settings of the selected pad.
fn editor(look: &Look, track: usize, kit: &DrumsUse, pad: usize) -> gpui::Div {
    const NAME: f32 = 96.0;
    let used = &kit.pads[pad];
    let st = used.settings;
    let kinds = PadKind::ALL
        .iter()
        .map(|k| tr(k.name()).to_string())
        .collect();
    let at = PadKind::ALL.iter().position(|&k| k == st.kind).unwrap_or(0);
    let drum = parts::list(
        &look.shell,
        "drum-kind",
        kinds,
        at,
        150.0,
        move |session, i| {
            if let Some(&kind) = PadKind::ALL.get(i) {
                edit_pad(session, track, |used| set_kind(used, kind));
            }
        },
    );
    let title = format!("{} · {}", note_name(key_of(pad)), kit.pad_label(pad));
    let mut column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .child(title)
        .child(parts::row(tr("Drum"), NAME, drum));
    if st.kind == PadKind::Sample {
        let load = choose(
            look,
            "drum-load".into(),
            tr("Load Sample…"),
            || FileDialogSpec::new(Picker::OpenFile).filter("Audio", &SAMPLES),
            move |shell, path| {
                edit_kit(&mut shell.session, track, |kit, pad, s| {
                    load_sample(s, &mut kit.pads[pad], pad, &path);
                });
            },
        );
        let name = used.sample().map(|path| {
            let missing = prowave_studio::drum_kit::error(path).is_some();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.unwrap_or_default();
            let text = if missing {
                format!("{name} · {}", tr("missing"))
            } else {
                name
            };
            div().w(dp(200.0)).child(div().truncate().child(text))
        });
        column = column.child(parts::row(
            tr("Sample"),
            NAME,
            line().child(load).children(name),
        ));
    }
    column = column.child(parts::slide(
        look,
        "drum-tune",
        tr("Tune"),
        st.tune,
        (-12.0, 12.0),
        " st",
        false,
        move |session, v| edit_pad(session, track, |used| used.settings.tune = v),
    ));
    // A sample's length and colour are its Quick Sampler's.
    if st.kind != PadKind::Sample {
        column = column
            .child(parts::slide(
                look,
                "drum-decay",
                tr("Decay"),
                st.decay,
                (0.2, 4.0),
                " x",
                true,
                move |session, v| edit_pad(session, track, |used| used.settings.decay = v),
            ))
            .child(percent(
                look,
                "drum-tone",
                tr("Tone"),
                st.tone,
                move |session, v| {
                    edit_pad(session, track, |used| used.settings.tone = v);
                },
            ));
    }
    let choke = parts::number(
        look,
        "drum-choke",
        f32::from(st.choke),
        (0.0, f32::from(MAX_CHOKE)),
        0.1,
        56.0,
        |v| {
            if v < 0.5 {
                tr("None").to_string()
            } else {
                format!("{v:.0}")
            }
        },
        move |session, v| edit_pad(session, track, |used| used.settings.choke = choke_of(v)),
    )
    .step(1.0);
    column = column.child(parts::row(tr("Choke Group"), NAME, choke));
    let failed = look
        .view()
        .drum_error
        .as_ref()
        .map(|e| error(look.theme, trf("Cannot use that sample: {}", &[e])));
    let reset = parts::push(look, "drum-reset", tr("Reset Kit"), move |session| {
        edit_kit(session, track, |kit, _, _| *kit = DrumsUse::new());
    });
    column.children(failed).child(line().child(reset))
}

/// A slider from 0 to 1 shown as a percentage.
pub(super) fn percent(
    look: &Look,
    id: &'static str,
    name: &str,
    value: f32,
    change: impl Fn(&mut Session, f32) + 'static,
) -> gpui::Div {
    let slider = prowave_ui_kit::Slider::new(id, value, prowave_ui_kit::Taper::linear(0.0, 1.0))
        .width(120.0)
        .label(name.to_string())
        .on_edit(parts::held(&look.shell, change));
    let shown = format!("{:.0} %", value * 100.0);
    parts::row(
        name.to_string(),
        96.0,
        line().child(slider).child(div().w(dp(72.0)).child(shown)),
    )
}
