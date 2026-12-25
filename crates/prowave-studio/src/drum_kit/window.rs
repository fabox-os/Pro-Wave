//! What the Drum Machine window does with its pads: pressing and letting go of them, choosing
//! what they play, their channel strips' sends, and which window plays a pad's track.
use super::{check_sample, DrumsUse, PadUse};
use crate::model::{Project, SendSlot};
use crate::piano_roll::Audition;
use crate::ViewState;
use prowave_engine::drum_machine::{key_of, PadKind, BANK, MAX_CHOKE, PADS};
use std::path::Path;

/// The selected pad.
pub fn selected(s: &ViewState) -> usize {
    s.drum_pad.min(PADS - 1)
}

/// What the button of bank `bank` says: its keys.
pub fn bank_name(bank: usize) -> String {
    use crate::inspector::number::note_name;
    format!(
        "{}–{}",
        note_name(key_of(bank * BANK)),
        note_name(key_of(bank * BANK + BANK - 1))
    )
}

/// Shows bank `bank`, keeping the selected pad's place in it.
pub fn show_bank(s: &mut ViewState, bank: usize) {
    if bank != selected(s) / BANK {
        release(s);
        s.drum_pad = bank * BANK + s.drum_pad % BANK;
    }
}

/// Selects pad `pad` of the Drum Machine on track `ti` and plays it until [`release`].
pub fn press(s: &mut ViewState, ti: usize, pad: usize) {
    if s.drum_held == Some(pad) {
        return;
    }
    release(s);
    s.drum_pad = pad;
    s.drum_held = Some(pad);
    s.audition.push(Audition::On {
        pitch: key_of(pad),
        vel: 110,
        track: ti.min(usize::from(u16::MAX)) as u16,
    });
}

/// Lets go of the pad being held, if any (its note off).
pub fn release(s: &mut ViewState) {
    if let Some(pad) = s.drum_held.take() {
        s.audition.push(Audition::Off { pitch: key_of(pad) });
    }
}

/// Opens what plays the pad whose track is `ti`: its Quick Sampler, or for a synthesized drum
/// the Drum Machine window on it.
pub fn open_pad(p: &Project, s: &mut ViewState, ti: usize) {
    let Some(parent) = p.drum_parent_of(ti) else {
        return;
    };
    let pad = p.tracks[ti].pad.map_or(0, usize::from).min(PADS - 1);
    let sample = p.tracks[parent]
        .drums
        .as_ref()
        .is_some_and(|k| k.pads[pad].settings.kind == PadKind::Sample);
    s.drum_pad = pad;
    if sample {
        crate::instruments::pad_quick::open(s, parent, pad);
    } else {
        s.show_drum_machine = Some(parent);
    }
}

/// Gives pad `pad` the sound at `path`, or says why it cannot be used.
pub fn load_sample(s: &mut ViewState, used: &mut PadUse, pad: usize, path: &Path) {
    match check_sample(path) {
        Ok(()) => {
            used.set_sound(pad, path);
            s.instruments.waves.forget(path);
            s.drum_error = None;
        }
        Err(e) => s.drum_error = Some(e),
    }
}

/// A sound file dropped while the window is open goes onto the selected pad.
pub fn drop_sample(p: &mut Project, s: &mut ViewState, ti: usize, path: &Path) -> bool {
    let pad = selected(s);
    let Some(kit) = p.tracks.get(ti).and_then(|t| t.drums.as_ref()) else {
        return false;
    };
    let mut edited: DrumsUse = kit.clone();
    load_sample(s, &mut edited.pads[pad], pad, path);
    p.set_drums(ti, edited);
    true
}

/// The drum a pad plays. The pad's channel strip is its track's: it stays.
pub fn set_kind(used: &mut PadUse, kind: PadKind) {
    if kind != used.settings.kind {
        used.settings = kind.settings();
        used.sampler = None;
    }
}

/// The Choke Group of a slider's value, 0 for none.
pub fn choke_of(value: f32) -> u8 {
    value.round().clamp(0.0, f32::from(MAX_CHOKE)) as u8
}

/// Makes row `row` of a pad strip's sends go to `bus` (0: nowhere), adding the row when it is
/// the empty one after the last. Returns the bus newly sent to, which needs an Aux strip.
pub fn send_to(sends: &mut Vec<SendSlot>, row: usize, bus: u16) -> Option<u16> {
    let now = sends.get(row).and_then(|s| s.bus).unwrap_or(0);
    if bus == now || row > sends.len() {
        return None;
    }
    if row == sends.len() {
        sends.push(SendSlot {
            bus: None,
            level: 0.5,
            pre: false,
            tap: Default::default(),
        });
    }
    sends[row].bus = (bus > 0).then_some(bus);
    sends[row].bus
}
