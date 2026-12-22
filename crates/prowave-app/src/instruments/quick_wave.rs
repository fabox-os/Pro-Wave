//! The Quick Sampler's waveform: the handles of its trim, loop and slices, and playing what is
//! pressed on it.

use egui::{Color32, Ui};

use super::common::hold_key;
use super::quick::{QuickDef, QuickMode, MAX_SLICES};
use super::quick_window::{View, WAVE_SIZE};
use super::waveform::{self, Wave};
use crate::UiState;

const TRIM: Color32 = Color32::from_rgb(0x70, 0xd0, 0x80);
const LOOP: Color32 = Color32::from_rgb(0xe8, 0xc8, 0x50);
const SLICE: Color32 = Color32::from_rgb(0xff, 0x9f, 0x40);
/// How close, in points, the pointer has to be to take hold of a handle.
const REACH: f32 = 7.0;

/// A handle on the waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    Start,
    End,
    LoopStart,
    LoopEnd,
    Slice(usize),
}

/// Which handle is within reach of `x`, the nearest one.
fn handle_at(q: &QuickDef, wave: &Wave, axis: &waveform::Axis, x: f32) -> Option<Handle> {
    handles(q, wave)
        .into_iter()
        .map(|(h, frame)| (h, (axis.x(frame) - x).abs()))
        .filter(|(_, d)| *d <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// The handles shown and where they are.
pub(super) fn handles(q: &QuickDef, wave: &Wave) -> Vec<(Handle, u32)> {
    let len = wave.frames();
    let end = if q.end == 0 { len } else { q.end.min(len) };
    let mut all = vec![(Handle::Start, q.start), (Handle::End, end)];
    if q.mode == QuickMode::Classic && q.looped {
        let loop_end = if q.loop_end == 0 { end } else { q.loop_end };
        all.push((Handle::LoopStart, q.loop_start.max(q.start)));
        all.push((Handle::LoopEnd, loop_end));
    }
    if q.mode == QuickMode::Slice {
        all.extend(
            q.slices
                .iter()
                .enumerate()
                .map(|(i, &f)| (Handle::Slice(i), f)),
        );
    }
    all
}

/// Moves a handle to `frame`, keeping the start before the end.
pub(super) fn move_handle(q: &mut QuickDef, wave: &Wave, handle: Handle, frame: u32) {
    let len = wave.frames();
    let end = if q.end == 0 { len } else { q.end.min(len) };
    match handle {
        Handle::Start => q.start = frame.min(end.saturating_sub(16)),
        Handle::End => {
            let at = frame.max(q.start.saturating_add(16)).min(len);
            q.end = if at == len { 0 } else { at };
        }
        Handle::LoopStart => q.loop_start = frame.clamp(q.start, end.saturating_sub(16)),
        Handle::LoopEnd => q.loop_end = frame.clamp(q.loop_start.saturating_add(16).min(end), end),
        Handle::Slice(i) => {
            if let Some(slice) = q.slices.get_mut(i) {
                *slice = frame.clamp(q.start, end);
            }
        }
    }
}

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
            view(s).drag = handle_at(q, wave, &axis, pos.x);
            if view(s).drag.is_none() {
                audition(s, play, q, axis.frame(pos.x));
            }
        }
        if response.dragged() {
            if let Some(h) = view(s).drag {
                move_handle(q, wave, h, axis.frame(pos.x));
            }
        }
        if q.mode == QuickMode::Slice {
            if response.double_clicked() && q.slices.len() < MAX_SLICES - 1 {
                q.slices.push(axis.frame(pos.x));
                q.slices.sort_unstable();
                q.slices.dedup();
            }
            if response.secondary_clicked() {
                if let Some(Handle::Slice(i)) = handle_at(q, wave, &axis, pos.x) {
                    q.slices.remove(i);
                }
            }
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        // Slices are kept in order once the drag is over.
        if view(s).drag.take().is_some() {
            q.slices.sort_unstable();
            q.slices.dedup();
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
    let key = match q.mode {
        QuickMode::Slice => {
            let at = q.slice_points().iter().rposition(|&p| p <= frame);
            let Some(at) = at else { return };
            (usize::from(q.slice_key) + at).min(127) as u8
        }
        _ => q.root,
    };
    hold_key(s, ti, key, 100);
}

/// Moves the trim to the first and last sound above -60 dB.
pub(super) fn trim_silence(q: &mut QuickDef, wave: &Wave) {
    let loud = |f: &[f32; 2]| f[0].abs().max(f[1].abs()) > 0.001;
    let frames = &wave.sample.frames;
    let Some(first) = frames.iter().position(loud) else {
        return;
    };
    let last = frames
        .iter()
        .rposition(loud)
        .map_or(frames.len(), |l| l + 1);
    q.start = first.min(u32::MAX as usize) as u32;
    q.end = if last >= frames.len() { 0 } else { last as u32 };
}

#[cfg(test)]
mod tests;
