//! The Quick Sampler's waveform with its handles. Dragging a handle moves it; in Slice mode a
//! press on a slice plays it, a double click cuts there and a right click on a cut removes it.

use std::sync::Arc;

use prowave_document::model::Project;
use prowave_document::sampler_load::SamplerSource;
use prowave_studio::instruments::quick::QuickDef;
use prowave_studio::instruments::quick_wave::{
    cut, handle_at, handles, key_at, move_handle, order_slices, remove_cut, Handle,
};
use prowave_studio::instruments::quick_window::Host;
use prowave_studio::instruments::waveform::{Span, Wave};
use prowave_studio::instruments::{hold_key, stop_key};
use prowave_ui_kit::{hex, PadEvent};

use super::pads;
use super::sampler::{edit_sampler, key};
use crate::shell::canvas::{Area, Canvas};
use crate::shell::Look;

pub(super) const SIZE: (f32, f32) = (640.0, 150.0);

/// Changes the Quick Sampler of `host`.
pub(super) fn edit_quick(
    session: &mut prowave_studio::session::Session,
    host: Host,
    change: impl FnOnce(&mut QuickDef, &mut prowave_studio::ViewState),
) {
    edit_sampler(session, host, |sampler, s| {
        if let SamplerSource::Quick(q) = &mut sampler.source {
            change(q, s);
        }
    });
}

/// The track whose keys play what the window of `host` shows.
fn played(p: &Project, host: Host) -> usize {
    host.played_on(p)
}

pub(super) fn area(look: &Look, host: Host, q: &QuickDef, wave: &Arc<Wave>) -> gpui::Div {
    let (w, h) = SIZE;
    let span = Span {
        left: 0.0,
        width: w,
        frames: wave.frames(),
    };
    let (start, end) = (q.start, if q.end == 0 { wave.frames() } else { q.end });
    let drawn = wave.clone();
    let marks = handles(q, wave);
    let paint = move |c: &mut Canvas| {
        c.round(Area::new(0.0, 0.0, w, h), 4.0, hex(0x1c1f24));
        let middle = h / 2.0;
        let half = h * 0.48;
        let columns = w as usize;
        let (from, to) = (span.x(start), span.x(end));
        for column in 0..columns {
            let Some((lo, hi)) = drawn.column(column, columns) else {
                break;
            };
            let x = column as f32;
            let inside = x + 0.5 >= from && x + 0.5 <= to;
            let color = if inside { hex(0x6fc3df) } else { hex(0x555555) };
            let top = middle - hi.min(1.0) * half;
            let bottom = middle - lo.max(-1.0) * half + 1.0;
            c.rect(Area::new(x, top, 1.0, bottom - top), color);
        }
        for &(handle, frame) in &marks {
            let color = match handle {
                Handle::Start | Handle::End => hex(0x70d080),
                Handle::LoopStart | Handle::LoopEnd => hex(0xe8c850),
                Handle::Slice(_) => hex(0xff9f40),
            };
            let x = span.x(frame).min(w - 1.0);
            c.rect(Area::new(x - 0.75, 0.0, 1.5, h), color);
            c.round(Area::new(x - 4.0, 0.0, 8.0, 8.0), 2.0, color);
        }
    };
    let view = host.view();
    let wave = wave.clone();
    let shell = look.shell.clone();
    let on = move |event: &PadEvent, window: &mut gpui::Window, cx: &mut gpui::App| {
        shell.update(cx, |shell, cx| {
            let session = &mut shell.session;
            match *event {
                PadEvent::Down { at, clicks } => {
                    shell.driver.dragging = true;
                    let track = played(&session.project, host);
                    edit_quick(session, host, |q, s| {
                        let held = handle_at(q, &wave, &span, at.0);
                        view(s).drag = held;
                        if clicks >= 2 {
                            cut(q, span.frame(at.0));
                        } else if held.is_none() {
                            if let Some(key) = key_at(q, span.frame(at.0)) {
                                hold_key(s, track, key, 100);
                            }
                        }
                    });
                    shell.tick(window, cx);
                }
                PadEvent::Drag { at, .. } => {
                    edit_quick(session, host, |q, s| {
                        if let Some(handle) = view(s).drag {
                            move_handle(q, &wave, handle, span.frame(at.0));
                        }
                    });
                    shell.tick(window, cx);
                }
                PadEvent::Up { .. } => {
                    edit_quick(session, host, |q, s| {
                        // Slices are kept in order once the drag is over.
                        if view(s).drag.take().is_some() {
                            order_slices(q);
                        }
                    });
                    stop_key(&mut session.ui);
                    shell.driver.dragging = false;
                    shell.acted(window, cx);
                }
                PadEvent::Secondary { at } => {
                    edit_quick(session, host, |q, _| remove_cut(q, &wave, &span, at.0));
                    shell.acted(window, cx);
                }
            }
        });
    };
    pads::surface(key(host, "wave"), SIZE, paint, on)
}
