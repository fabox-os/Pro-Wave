//! The interface of [`prowave_studio::instruments::quick_wave`].
pub(crate) use prowave_studio::instruments::quick_wave::*;

use super::common::hold_key;
use super::quick::QuickDef;
use super::quick_window::{View, WAVE_SIZE};
use super::waveform::{self, Wave};
use crate::UiState;
use egui::{Color32, Ui};

const TRIM: Color32 = Color32::from_rgb(0x70, 0xd0, 0x80);
const LOOP: Color32 = Color32::from_rgb(0xe8, 0xc8, 0x50);
const SLICE: Color32 = Color32::from_rgb(0xff, 0x9f, 0x40);

/// The waveform with its handles. Dragging a handle moves it; in Slice mode a press on a slice
/// plays it, a double click cuts there and a right click on a cut removes it.
pub(super) fn waveform_area(
    ui: &mut Ui,
    s: &mut UiState,
    view: fn(&mut UiState) -> &mut View,
    play: usize,
    q: &mut QuickDef,
    wave: &Wave,
) {
    let (response, axis) = waveform::draw(ui, wave, WAVE_SIZE, q.start, q.end);
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if let Some(pos) = pointer {
        if pressed {
            view(s).drag = handle_at(q, wave, &axis.span(), pos.x);
            if view(s).drag.is_none() {
                audition(s, play, q, axis.frame(pos.x));
            }
        }
        if response.dragged() {
            if let Some(h) = view(s).drag {
                move_handle(q, wave, h, axis.frame(pos.x));
            }
        }
        if response.double_clicked() {
            cut(q, axis.frame(pos.x));
        }
        if response.secondary_clicked() {
            remove_cut(q, wave, &axis.span(), pos.x);
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        // Slices are kept in order once the drag is over.
        if view(s).drag.take().is_some() {
            order_slices(q);
        }
    }
    for (h, frame) in handles(q, wave) {
        let color = match h {
            Handle::Start | Handle::End => TRIM,
            Handle::LoopStart | Handle::LoopEnd => LOOP,
            Handle::Slice(_) => SLICE,
        };
        waveform::handle(ui, &axis, frame, color);
    }
}

/// Plays what was pressed: the slice at `frame`, or the sound on its root key.
fn audition(s: &mut UiState, ti: usize, q: &QuickDef, frame: u32) {
    if let Some(key) = key_at(q, frame) {
        hold_key(s, ti, key, 100);
    }
}
