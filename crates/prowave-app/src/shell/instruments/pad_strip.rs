//! The selected pad of the Drum Machine window: the envelope and filter of a synthesized drum
//! (a sample pad has its Quick Sampler for that) and the channel strip of the pad's track.

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::{tr, trf};
use prowave_document::model::Track;
use prowave_engine::drum_machine::PadSettings;
use prowave_engine::sampler::FilterMode;
use prowave_engine::{MAX_BUSES, MAX_INSERTS, MAX_SENDS};
use prowave_studio::drum_kit::window::send_to;
use prowave_studio::mixer::edit::pick_insert;
use prowave_studio::plugin_picker;
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, Button, ButtonLook, Icon};

use super::drum::{edit_kit, percent};
use super::parts::{self, line, strong, weak};
use crate::shell::Look;

/// The attack and filter of a synthesized drum.
pub(super) fn voice(look: &Look, track: usize, pad: usize, st: &PadSettings) -> gpui::Div {
    let set = move |change: fn(&mut PadSettings, f32)| {
        move |session: &mut Session, v: f32| {
            edit_kit(session, track, |kit, _, _| {
                if let Some(used) = kit.pads.get_mut(pad) {
                    change(&mut used.settings, v);
                }
            });
        }
    };
    let attack = parts::slide(
        look,
        "drum-attack",
        tr("Attack"),
        st.attack_ms,
        (0.0, 2000.0),
        " ms",
        false,
        set(|s, v| s.attack_ms = v),
    );
    let mut names = vec![tr("Off").to_string()];
    names.extend(FilterMode::ALL.iter().map(|f| tr(f.name()).to_string()));
    let at = st
        .filter
        .and_then(|f| FilterMode::ALL.iter().position(|&m| m == f))
        .map_or(0, |i| i + 1);
    let filter = parts::list(
        &look.shell,
        "drum-filter",
        names,
        at,
        120.0,
        move |session, i| {
            let mode = i
                .checked_sub(1)
                .and_then(|i| FilterMode::ALL.get(i).copied());
            edit_kit(session, track, |kit, _, _| {
                if let Some(used) = kit.pads.get_mut(pad) {
                    used.settings.filter = mode;
                }
            });
        },
    );
    let mut column = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .child(attack)
        .child(parts::row(tr("Filter"), 96.0, filter));
    if st.filter.is_some() {
        column = column
            .child(parts::slide(
                look,
                "drum-cutoff",
                tr("Cutoff"),
                st.cutoff_hz,
                (20.0, 20_000.0),
                " Hz",
                true,
                set(|s, v| s.cutoff_hz = v),
            ))
            .child(percent(
                look,
                "drum-resonance",
                tr("Resonance"),
                st.resonance,
                set(|s, v| s.resonance = v),
            ));
    }
    column
}

fn edit_track(session: &mut Session, track: usize, change: impl FnOnce(&mut Track)) {
    if let Some(t) = session.project.tracks.get_mut(track) {
        change(t);
    }
}

/// The channel strip of the track of pad `pad` of the Drum Machine on track `parent`: the same
/// strip the Mixer shows, so what is set here is set there.
pub(super) fn strip(look: &Look, parent: usize, pad: usize) -> gpui::Div {
    let column = div().flex().flex_col().flex_shrink_0().gap(dp(4.0));
    let p = look.project();
    let Some((track, t)) = p
        .pad_track(parent, pad)
        .and_then(|i| Some((i, p.tracks.get(i)?)))
    else {
        return column.child(weak(
            look.theme,
            tr("A pad with a sound has a channel strip"),
        ));
    };
    let mute = parts::tab(look, "strip-mute", tr("Mute"), t.mute, move |session| {
        edit_track(session, track, |t| t.mute ^= true)
    });
    let solo = parts::tab(look, "strip-solo", tr("Solo"), t.solo, move |session| {
        edit_track(session, track, |t| t.solo ^= true)
    });
    let level = parts::slide(
        look,
        "strip-level",
        tr("Level"),
        t.volume_db,
        (-60.0, 6.0),
        " dB",
        false,
        move |session, v| edit_track(session, track, |t| t.volume_db = v),
    );
    let pan_slider =
        prowave_ui_kit::Slider::new("strip-pan", t.pan, prowave_ui_kit::Taper::linear(-1.0, 1.0))
            .width(120.0)
            .default_value(0.0)
            .label(tr("Pan"))
            .on_edit(parts::held(&look.shell, move |session, v| {
                edit_track(session, track, |t| t.pan = v);
            }));
    let pan = parts::row(
        tr("Pan"),
        96.0,
        line()
            .child(pan_slider)
            .child(format!("{:+.0}", t.pan * 100.0)),
    );
    column
        .child(line().child(mute).child(solo))
        .child(level)
        .child(pan)
        .child(strong(tr("Audio FX")))
        .children(inserts(look, track, t))
        .child(strong(tr("Sends")))
        .children(sends(look, track, t))
}

/// The strip's effects: each with its power switch, its name (which opens its window) and a
/// remove button, and a button that opens the plug-in menu to add one.
fn inserts(look: &Look, track: usize, t: &Track) -> Vec<gpui::Div> {
    let mut rows: Vec<gpui::Div> = t
        .inserts
        .iter()
        .enumerate()
        .map(|(slot, insert)| {
            let power = Button::new(format!("strip-fx-on{slot}"))
                .look(ButtonLook::Field)
                .width(13.0)
                .height(13.0)
                .label(insert.label())
                .lit(look.theme.button_on);
            let power = if insert.bypass {
                power
            } else {
                power.icon(Icon::Check, 10.0)
            };
            let power = look.toggle(power, !insert.bypass, move |session, on| {
                edit_track(session, track, |t| {
                    if let Some(i) = t.inserts.get_mut(slot) {
                        i.bypass = !on;
                    }
                });
            });
            let open = parts::push(
                look,
                format!("strip-fx-open{slot}"),
                insert.label(),
                move |session| session.ui.mixer.fx_window = Some((track, slot)),
            );
            let remove = parts::push(look, format!("strip-fx-remove{slot}"), "✕", {
                move |session: &mut Session| {
                    edit_track(session, track, |t| {
                        if slot < t.inserts.len() {
                            t.inserts.remove(slot);
                        }
                    });
                    let window = &mut session.ui.mixer.fx_window;
                    if window.is_some_and(|(t, _)| t == track) {
                        *window = None;
                    }
                }
            });
            line().child(power).child(open).child(remove)
        })
        .collect();
    if t.inserts.len() < MAX_INSERTS {
        let add = parts::combo(
            &look.shell,
            "strip-fx-add",
            tr("Add Effect"),
            150.0,
            |session| plugin_picker::items(&session.ui.mixer.recent_picks, false),
            move |session, choice| {
                let plugin_picker::Choice::Pick(pick) = choice else {
                    return;
                };
                plugin_picker::remember(&mut session.ui.mixer.recent_picks, pick.clone());
                let insert = pick_insert(pick);
                edit_track(session, track, |t| t.inserts.push(insert));
                let count = session.project.tracks.get(track).map(|t| t.inserts.len());
                if let Some(slot) = count.and_then(|n| n.checked_sub(1)) {
                    session.ui.mixer.fx_window = Some((track, slot));
                }
            },
        );
        rows.push(line().child(add));
    }
    rows
}

/// The strip's sends and an empty one to add another.
fn sends(look: &Look, track: usize, t: &Track) -> Vec<gpui::Div> {
    let rows = (t.sends.len() + 1).min(MAX_SENDS);
    (0..rows)
        .map(|row| {
            let now = t.sends.get(row).and_then(|s| s.bus).unwrap_or(0);
            let bus = parts::number(
                look,
                format!("strip-send-bus{row}"),
                f32::from(now),
                (0.0, MAX_BUSES as f32),
                0.1,
                64.0,
                |v| {
                    if v < 0.5 {
                        tr("None").to_string()
                    } else {
                        trf("Bus {}", &[&format!("{v:.0}")])
                    }
                },
                move |session, v| {
                    let p = &mut session.project;
                    let t = p.tracks.get_mut(track);
                    let picked = t.and_then(|t| send_to(&mut t.sends, row, v.round() as u16));
                    // A bus a pad newly sends to gets an Aux strip to play it.
                    if let Some(bus) = picked {
                        p.add_aux_for_bus(bus);
                    }
                },
            )
            .step(1.0);
            let level = t.sends.get(row).filter(|s| s.bus.is_some()).map(|send| {
                let slider = prowave_ui_kit::Slider::new(
                    format!("strip-send-level{row}"),
                    send.level,
                    prowave_ui_kit::Taper::linear(0.0, 1.0),
                )
                .width(100.0)
                .label(tr("Sends"))
                .on_edit(parts::held(&look.shell, move |session, v| {
                    edit_track(session, track, |t| {
                        if let Some(send) = t.sends.get_mut(row) {
                            send.level = v;
                        }
                    });
                }));
                line()
                    .child(slider)
                    .child(format!("{:.0} %", send.level * 100.0))
            });
            line().child(bus).children(level)
        })
        .collect()
}
