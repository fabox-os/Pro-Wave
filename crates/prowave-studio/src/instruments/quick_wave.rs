//! The Quick Sampler's waveform: the handles of its trim, loop and slices, and playing what is
//! pressed on it.
use super::quick::QuickDef;
use super::quick::QuickMode;
use super::quick::MAX_SLICES;
use super::waveform::{Span, Wave};

/// How close, in points, the pointer has to be to take hold of a handle.
pub const REACH: f32 = 7.0;

/// A handle on the waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    End,
    LoopStart,
    LoopEnd,
    Slice(usize),
}

#[cfg(test)]
mod tests;

/// The handles shown and where they are.
pub fn handles(q: &QuickDef, wave: &Wave) -> Vec<(Handle, u32)> {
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
pub fn move_handle(q: &mut QuickDef, wave: &Wave, handle: Handle, frame: u32) {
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

/// Moves the trim to the first and last sound above -60 dB.
pub fn trim_silence(q: &mut QuickDef, wave: &Wave) {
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

/// Which handle is within reach of `x`, the nearest one.
pub fn handle_at(q: &QuickDef, wave: &Wave, span: &Span, x: f32) -> Option<Handle> {
    handles(q, wave)
        .into_iter()
        .map(|(h, frame)| (h, (span.x(frame) - x).abs()))
        .filter(|(_, d)| *d <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// The key a press at `frame` plays: the slice there, or the sound on its root key. `None`
/// before the first slice.
pub fn key_at(q: &QuickDef, frame: u32) -> Option<u8> {
    match q.mode {
        QuickMode::Slice => {
            let at = q.slice_points().iter().rposition(|&p| p <= frame)?;
            Some((usize::from(q.slice_key) + at).min(127) as u8)
        }
        _ => Some(q.root),
    }
}

/// The key of slice `i`.
pub fn slice_key(q: &QuickDef, i: usize) -> u8 {
    (usize::from(q.slice_key) + i).min(127) as u8
}

/// A double click in Slice mode cuts at `frame`.
pub fn cut(q: &mut QuickDef, frame: u32) {
    if q.mode == QuickMode::Slice && q.slices.len() < MAX_SLICES - 1 {
        q.slices.push(frame);
        order_slices(q);
    }
}

/// A right click on a cut removes it.
pub fn remove_cut(q: &mut QuickDef, wave: &Wave, span: &Span, x: f32) {
    if q.mode != QuickMode::Slice {
        return;
    }
    if let Some(Handle::Slice(i)) = handle_at(q, wave, span, x) {
        q.slices.remove(i);
    }
}

/// Slices are kept in order once a drag is over.
pub fn order_slices(q: &mut QuickDef) {
    q.slices.sort_unstable();
    q.slices.dedup();
}
