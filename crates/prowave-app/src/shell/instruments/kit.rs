//! Drum Kit Designer: the synthesized acoustic kit seen from above. A press on a piece plays
//! and picks it; below are its model, level, pan, tuning and damping, and the levels of the
//! four microphones.

use gpui::{div, ParentElement, Styled};
use prowave_document::i18n::tr;
use prowave_engine::drumkit::{model_names, KitPreset, KitSettings, Piece, PIECES};
use prowave_studio::instruments::kit_window::{drawing_order, piece_under, place, VIEW};
use prowave_studio::instruments::sound_rows::{MICS, PIECE, ROOM};
use prowave_studio::instruments::{hold_key, stop_key};
use prowave_studio::session::Session;
use prowave_ui_kit::{dp, hex, Fader, PadEvent, Taper};

use super::pads::{self, centred, disc, gesture};
use super::parts::{self, body, line, strong};
use crate::shell::canvas::{alpha, Area, Canvas};
use crate::shell::Look;

/// Changes the acoustic kit of `track`.
fn edit_kit(session: &mut Session, track: usize, change: impl FnOnce(&mut KitSettings)) {
    let t = session.project.tracks.get_mut(track);
    if let Some(kit) = t.and_then(|t| t.acoustic.as_mut()) {
        let mut edited = *kit;
        change(&mut edited);
        if edited != *kit {
            *kit = edited.clamped();
        }
    }
}

pub(super) fn content(look: &Look) -> gpui::Div {
    let view = look.view();
    let Some(track) = view.instruments.kit else {
        return div();
    };
    let t = look.project().tracks.get(track);
    let Some(kit) = t.and_then(|t| t.acoustic) else {
        return div();
    };
    let presets = KitPreset::ALL.into_iter().enumerate().map(|(i, preset)| {
        parts::tab(
            look,
            format!("kit-preset{i}"),
            tr(preset.name()),
            preset.settings() == kit,
            move |session| edit_kit(session, track, |k| *k = preset.settings()),
        )
    });
    let picked = view.instruments.kit_view.piece;
    body()
        .child(line().children(presets))
        .child(picture(look, track, &kit, picked))
        .child(
            line()
                .items_start()
                .gap(dp(16.0))
                .child(piece_settings(look, track, &kit, picked))
                .child(mics(look, track, &kit)),
        )
}

/// The kit seen from above.
fn picture(look: &Look, track: usize, kit: &KitSettings, picked: Piece) -> gpui::Div {
    let held = look.view().instruments.held;
    let pieces: Vec<(Piece, bool, bool, bool, &'static str)> = drawing_order()
        .into_iter()
        .map(|piece| {
            (
                piece,
                picked == piece,
                held == Some(piece.key()),
                kit.pieces[piece.index()].mute,
                tr(piece.name()),
            )
        })
        .collect();
    let paint = move |c: &mut Canvas| {
        c.round(Area::new(0.0, 0.0, VIEW.0, VIEW.1), 8.0, hex(0x242120));
        for &(piece, picked, down, muted, name) in &pieces {
            let ((x, y), r, cymbal) = place(piece);
            let edge = if picked { hex(0xff9f40) } else { hex(0x909090) };
            if cymbal {
                let brass = if muted {
                    hex(0x555555)
                } else if down {
                    hex(0xf2d27a)
                } else {
                    hex(0xb89545)
                };
                disc(c, x, y, r, brass);
                for ring in [0.75, 0.5, 0.18] {
                    c.ellipse(
                        (x, y),
                        (r * ring, r * ring),
                        0.0,
                        Some(1.0),
                        alpha(hex(0), 0.27),
                    );
                }
            } else {
                let head = if muted {
                    hex(0x555555)
                } else if down {
                    hex(0x8cb8f0)
                } else {
                    hex(0xd8d4cc)
                };
                disc(c, x, y, r, hex(0x7a2f2a));
                disc(c, x, y, r - 6.0, head);
                // The tension rods.
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    let (dx, dy) = (a.cos() * (r - 3.0), a.sin() * (r - 3.0));
                    disc(c, x + dx, y + dy, 2.0, hex(0xc0c0c0));
                }
            }
            let width = if picked { 2.5 } else { 1.0 };
            c.ellipse((x, y), (r, r), 0.0, Some(width), edge);
            centred(c, x, y, 11.0, hex(0x181818), name);
        }
    };
    let on = gesture(&look.shell, move |session, event| match *event {
        PadEvent::Down { at, .. } => {
            if let Some(piece) = piece_under(at) {
                session.ui.instruments.kit_view.piece = piece;
                hold_key(&mut session.ui, track, piece.key(), 100);
            }
        }
        PadEvent::Up { .. } => stop_key(&mut session.ui),
        _ => {}
    });
    pads::surface("kit-picture".into(), VIEW, paint, on)
}

/// The settings of the picked piece.
fn piece_settings(look: &Look, track: usize, kit: &KitSettings, piece: Piece) -> gpui::Div {
    let at = piece.index().min(PIECES - 1);
    let p = kit.pieces[at];
    let names = model_names(piece);
    let chosen = usize::from(p.model).min(names.len() - 1);
    let model = parts::list(
        &look.shell,
        format!("kit-model{at}"),
        names.iter().map(|n| tr(n).to_string()).collect(),
        chosen,
        120.0,
        move |session, i| {
            edit_kit(session, track, |k| k.pieces[at].model = i as u8);
        },
    );
    let rows = PIECE.iter().enumerate().map(|(i, row)| {
        let id = format!("kit-piece{at}-{i}");
        parts::setting(look, id, row, &p, move |session, change| {
            edit_kit(session, track, |k| change(&mut k.pieces[at]));
        })
    });
    let mute = parts::check(
        look,
        format!("kit-mute{at}"),
        tr("Mute"),
        p.mute,
        move |session, on| edit_kit(session, track, |k| k.pieces[at].mute = on),
    );
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(3.0))
        .child(strong(tr(piece.name())))
        .child(parts::row(tr("Model"), 96.0, model))
        .children(rows)
        .child(mute)
}

/// The four microphones and the room.
fn mics(look: &Look, track: usize, kit: &KitSettings) -> gpui::Div {
    let m = kit.mics;
    let faders = MICS.iter().enumerate().map(|(i, row)| {
        let (value, at) = (row.get(&m), row.at);
        let fader = Fader::new(
            format!("kit-mic{i}"),
            value,
            Taper::linear(row.min, row.max),
        )
        .label(tr(row.name))
        .on_edit(parts::held(&look.shell, move |session, v| {
            edit_kit(session, track, |k| *at(&mut k.mics) = v);
        }));
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .w(dp(60.0))
            .child(div().w(dp(30.0)).h(dp(100.0)).child(fader))
            .child(div().text_size(dp(10.0)).child(tr(row.name)))
            .child(div().text_size(dp(10.0)).child(format!("{value:.0} dB")))
    });
    let room = ROOM.iter().enumerate().map(|(i, row)| {
        parts::setting(
            look,
            format!("kit-room{i}"),
            row,
            &m,
            move |session, change| {
                edit_kit(session, track, |k| change(&mut k.mics));
            },
        )
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(dp(4.0))
        .child(strong(tr("Microphones")))
        .child(line().items_start().children(faders))
        .children(room)
}
