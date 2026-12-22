//! A send's menu (Logic: the Send pop-up menu) and what the Mixer's controls do to a send.

use crate::i18n::tr;
use crate::mixer::{bus_label, bus_pages};
use crate::model::{SendSlot, Track, TrackKind, MAX_SENDS};
use crate::native_popup::Item;

/// The position of the strip's own send to `bus` when it has Independent Pan: what the pan
/// knob moves while the faders are sends (Logic: Sends on Faders).
pub(crate) fn own_pan(t: &mut Track, bus: Option<u16>) -> Option<&mut f32> {
    if matches!(t.kind, TrackKind::Aux | TrackKind::Vca) {
        return None;
    }
    let bus = bus?;
    t.sends
        .iter_mut()
        .find(|s| s.bus == Some(bus))?
        .tap
        .pan
        .as_mut()
}

/// What the user chose in a send's menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum SendAct {
    /// The line that names the send's bus: there to be read.
    Keep,
    /// The send gets its own pan, or follows the strip's again.
    IndependentPan,
    PostPan,
    PostFader,
    PreFader,
    NoSend,
    Bus(u16),
    OnFaders,
    /// Copy Fader to Send: the send gets the fader's level.
    CopyFader,
    /// Copy Pan to Send: the send's own pan gets the strip's.
    CopyPan,
}

/// Logic's send menu, the same for a filled slot and an empty one (`send` is `None`): the
/// send's bus and the Aux strip that listens to it, its pan and where it is taken, No Send,
/// the buses, Sends on Faders. `aux` names the buses and `on_faders` is the Mixer's Sends on
/// Faders bus.
pub(crate) fn send_menu_items(
    send: Option<SendSlot>,
    aux: &[(u16, String)],
    on_faders: Option<u16>,
) -> Vec<Item<SendAct>> {
    let bus = send.and_then(|s| s.bus);
    let filled = send.is_some();
    let mut items = Vec::new();
    if let Some(bus) = bus {
        items.push(Item::checked(bus_label(bus, aux), true, SendAct::Keep));
        items.push(Item::Separator);
    }
    let own_pan = send.is_some_and(|s| s.tap.pan.is_some());
    items.push(
        Item::checked(tr("Independent Pan"), own_pan, SendAct::IndependentPan).enabled(filled),
    );
    items.push(Item::Separator);
    let tap = send.map(|s| (s.pre, s.tap.before_pan));
    for (name, is, act) in [
        (tr("Post Pan"), (false, false), SendAct::PostPan),
        (tr("Post Fader"), (false, true), SendAct::PostFader),
    ] {
        items.push(Item::checked(name, tap == Some(is), act).enabled(filled));
    }
    let pre = send.is_some_and(|s| s.pre);
    items.push(Item::checked(tr("Pre Fader"), pre, SendAct::PreFader).enabled(filled));
    items.push(Item::Separator);
    items.push(Item::action(tr("No Send"), SendAct::NoSend).enabled(filled));
    items.push(Item::Separator);
    // Logic's Bus menu: the first 32 buses, then the rest in submenus of 32.
    let buses = bus_pages(|b| Item::checked(bus_label(b, aux), bus == Some(b), SendAct::Bus(b)));
    items.push(Item::sub(tr("Bus"), buses));
    items.push(Item::Separator);
    items.push(Item::action(tr("Copy Fader to Send"), SendAct::CopyFader).enabled(filled));
    items.push(Item::action(tr("Copy Pan to Send"), SendAct::CopyPan).enabled(own_pan));
    let sending = bus.is_some_and(|b| on_faders == Some(b));
    items.push(
        Item::checked(tr("Sends on Faders"), sending, SendAct::OnFaders).enabled(bus.is_some()),
    );
    items
}

/// Carries out a choice of the send menu on the slot's send (`None`: an empty slot, or the
/// send taken away). A bus picked in an empty slot makes a new send (level 0.5, post-fader).
pub(crate) fn apply_send(
    act: SendAct,
    send: &mut Option<SendSlot>,
    on_faders: &mut Option<u16>,
    (fader_db, pan): (f32, f32),
) {
    let bus = send.and_then(|s| s.bus);
    match act {
        SendAct::Keep => {}
        SendAct::CopyFader => {
            if let Some(s) = send {
                // The inverse of `prowave_engine::send_gain`.
                s.level = (10f32.powf(fader_db / 20.0) / 2.0).sqrt().clamp(0.0, 1.0);
            }
        }
        SendAct::PostPan | SendAct::PostFader | SendAct::PreFader => {
            if let Some(s) = send {
                s.pre = act == SendAct::PreFader;
                s.tap.before_pan = act == SendAct::PostFader;
            }
        }
        SendAct::IndependentPan => {
            if let Some(s) = send {
                s.tap.pan = match s.tap.pan {
                    Some(_) => None,
                    None => Some(0.0),
                };
            }
        }
        SendAct::CopyPan => {
            if let Some(own) = send.as_mut().and_then(|s| s.tap.pan.as_mut()) {
                *own = pan.clamp(-1.0, 1.0);
            }
        }
        SendAct::NoSend => {
            // A send that is taken away stops being the Sends on Faders bus too.
            if bus.is_some() && *on_faders == bus {
                *on_faders = None;
            }
            *send = None;
        }
        SendAct::Bus(bus) => match send {
            Some(s) => s.bus = Some(bus),
            None => {
                *send = Some(SendSlot {
                    bus: Some(bus),
                    level: 0.5,
                    pre: false,
                    tap: Default::default(),
                })
            }
        },
        SendAct::OnFaders => {
            if let Some(bus) = bus {
                *on_faders = if *on_faders == Some(bus) {
                    None
                } else {
                    Some(bus)
                };
            }
        }
    }
}

/// Sets the send to `bus` from a fader position in dB (a new send is made when needed, and
/// one turned right down is taken away).
pub(crate) fn set_send_level(sends: &mut Vec<SendSlot>, bus: u16, db: f32) {
    let level = if db <= -59.5 {
        0.0
    } else {
        (10f32.powf(db / 20.0) / 2.0).sqrt().clamp(0.0, 1.0)
    };
    match sends.iter().position(|s| s.bus == Some(bus)) {
        Some(k) => sends[k].level = level,
        None if level > 0.0 && sends.len() < MAX_SENDS => sends.push(SendSlot {
            bus: Some(bus),
            level,
            pre: false,
            tap: Default::default(),
        }),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(bus: u16) -> SendSlot {
        SendSlot {
            bus: Some(bus),
            level: 0.5,
            pre: false,
            tap: Default::default(),
        }
    }

    fn choose(s: &mut Option<SendSlot>, act: SendAct) -> SendSlot {
        apply_send(act, s, &mut None, (-6.0, -0.5));
        s.expect("the send is still there")
    }

    #[test]
    fn copy_fader_to_send_gives_the_send_the_faders_gain() {
        let mut slot = Some(send(1));
        let level = choose(&mut slot, SendAct::CopyFader).level;
        let gain = prowave_engine::send_gain(level);
        assert!((20.0 * gain.log10() + 6.0).abs() < 0.01, "{gain}");
    }

    #[test]
    fn a_send_is_post_pan_post_fader_or_pre_fader() {
        let mut slot = Some(send(1));
        let s = choose(&mut slot, SendAct::PostFader);
        assert_eq!((s.pre, s.tap.before_pan), (false, true));
        let s = choose(&mut slot, SendAct::PreFader);
        assert_eq!((s.pre, s.tap.before_pan), (true, false));
        let s = choose(&mut slot, SendAct::PostPan);
        assert_eq!((s.pre, s.tap.before_pan), (false, false));
    }

    #[test]
    fn independent_pan_gives_a_send_its_own_position() {
        let mut slot = Some(send(1));
        assert_eq!(choose(&mut slot, SendAct::CopyPan).tap.pan, None);
        let s = choose(&mut slot, SendAct::IndependentPan);
        assert_eq!(s.tap.pan, Some(0.0));
        assert_eq!(choose(&mut slot, SendAct::CopyPan).tap.pan, Some(-0.5));

        let mut t = Track::new("Keys", TrackKind::Audio);
        t.sends = vec![send(2), slot.expect("kept")];
        assert_eq!(own_pan(&mut t, None), None);
        assert_eq!(
            own_pan(&mut t, Some(2)),
            None,
            "that send follows the strip"
        );
        if let Some(pan) = own_pan(&mut t, Some(1)) {
            *pan = 0.25;
        }
        assert_eq!(t.sends[1].tap.pan, Some(0.25));
        assert_eq!(t.pan, 0.0, "the strip's pan is left alone");
        assert_eq!(
            choose(&mut Some(t.sends[1]), SendAct::IndependentPan)
                .tap
                .pan,
            None
        );
    }

    #[test]
    fn a_fader_position_makes_moves_and_takes_away_a_send() {
        let mut list = vec![];
        set_send_level(&mut list, 3, 0.0);
        assert!((prowave_engine::send_gain(list[0].level) - 1.0).abs() < 0.01);
        set_send_level(&mut list, 3, -60.0);
        assert_eq!(list[0].level, 0.0);
        set_send_level(&mut list, 4, -60.0);
        assert_eq!(list.len(), 1, "nothing to add for a silent send");
    }
}
