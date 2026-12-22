//! The Web Remote's sends: the buses a device may send to, adding a send and taking one away.
use super::state::{number_of, track_of};
use crate::model::{Project, TrackKind, MAX_SENDS};
use crate::send_menu::{apply_send, SendAct};
use serde_json::{json, Value};

/// Whether a strip of `kind` has send slots (an Aux takes its signal from a bus, a VCA has none).
pub(super) fn sendable(kind: TrackKind) -> bool {
    !matches!(kind, TrackKind::Aux | TrackKind::Vca | TrackKind::Folder)
}

/// The buses with an Aux strip, with the strip's name.
pub(super) fn buses(p: &Project) -> Value {
    (0..p.tracks.len())
        .filter(|&i| p.tracks[i].kind == TrackKind::Aux && p.aux_bus_of(i) != 0)
        .map(|i| json!({"bus": p.aux_bus_of(i), "name": p.tracks[i].name}))
        .collect()
}

/// The lowest bus nothing listens to, plays into or sends to: what "New Bus" adds.
pub(super) fn new_bus(p: &Project) -> Option<u16> {
    (1..=prowave_engine::MAX_BUSES as u16).find(|&b| {
        !p.bus_has_aux(b)
            && p.tracks
                .iter()
                .all(|t| t.output != b && t.sends.iter().all(|s| s.bus != Some(b)))
    })
}

/// The bus of the request, a whole number from 1.
fn bus_of(params: &Value) -> Result<u16, String> {
    let bus = number_of(params, "bus")?;
    u16::try_from(bus)
        .ok()
        .filter(|&b| b != 0 && usize::from(b) <= prowave_engine::MAX_BUSES)
        .ok_or_else(|| "no such bus".to_string())
}

/// A new send of `track` to `bus`, as choosing the bus in an empty slot does in the Mixer: a
/// bus nothing listens to gets its Aux strip.
pub(super) fn add(p: &mut Project, params: &Value) -> Result<(), String> {
    let i = track_of(p, params)?;
    let bus = bus_of(params)?;
    let t = &mut p.tracks[i];
    if !sendable(t.kind) {
        return Err("this strip has no sends".into());
    }
    if t.sends.len() >= MAX_SENDS {
        return Err("every send slot is in use".into());
    }
    if t.sends.iter().any(|s| s.bus == Some(bus)) {
        return Err("this track already sends to that bus".into());
    }
    let mut send = None;
    apply_send(
        SendAct::Bus(bus),
        &mut send,
        &mut None,
        (t.volume_db, t.pan),
    );
    t.sends.extend(send);
    p.add_aux_for_bus(bus);
    Ok(())
}

/// Takes the send of `track` to `bus` away.
pub(super) fn remove(p: &mut Project, params: &Value) -> Result<(), String> {
    let i = track_of(p, params)?;
    let bus = bus_of(params)?;
    let sends = &mut p.tracks[i].sends;
    let at = sends
        .iter()
        .position(|s| s.bus == Some(bus))
        .ok_or("this track has no send to that bus")?;
    sends.remove(at);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::web_remote::state::{perform, state_message};
    use prowave_remote::Request;

    fn call(p: &mut Project, method: &'static str, params: Value) -> Result<Value, String> {
        perform(
            &Request {
                client: 1,
                id: json!(1),
                method,
                params,
            },
            p,
        )
    }

    #[test]
    fn a_device_adds_a_send_with_its_aux_strip_and_takes_it_away() {
        let mut p = Project::empty();
        let state = state_message(&p);
        assert_eq!(state["buses"], json!([]));
        assert_eq!(state["new_bus"], json!(1));
        assert_eq!(state["tracks"][0]["sendable"], json!(true));

        let strips = p.tracks.len();
        let state = call(&mut p, "send.add", json!({"track": 1, "bus": 1})).unwrap();
        assert_eq!(p.tracks.len(), strips + 1, "the bus got its Aux strip");
        assert_eq!(p.tracks[0].sends.len(), 1);
        assert_eq!(p.tracks[0].sends[0].bus, Some(1));
        assert_eq!(state["buses"][0]["bus"], json!(1));
        assert_eq!(state["new_bus"], json!(2));
        assert_eq!(state["tracks"][strips]["sendable"], json!(false));

        call(&mut p, "send.remove", json!({"track": 1, "bus": 1})).unwrap();
        assert!(p.tracks[0].sends.is_empty());
        assert_eq!(p.tracks.len(), strips + 1, "the Aux strip stays");
    }

    #[test]
    fn a_send_that_cannot_be_is_refused() {
        let mut p = Project::empty();
        for bus in 1..=MAX_SENDS {
            call(&mut p, "send.add", json!({"track": 1, "bus": bus})).unwrap();
        }
        let aux = p.tracks.len();
        for bad in [
            json!({"track": 1, "bus": MAX_SENDS + 1}),
            json!({"track": 2, "bus": 0}),
            json!({"track": 2, "bus": prowave_engine::MAX_BUSES + 1}),
            json!({"track": aux, "bus": 1}),
            json!({"track": 99, "bus": 1}),
            json!({"track": 1}),
        ] {
            assert!(call(&mut p, "send.add", bad.clone()).is_err(), "{bad}");
        }
        assert!(call(&mut p, "send.remove", json!({"track": 2, "bus": 1})).is_err());
        assert_eq!(p.tracks[0].sends.len(), MAX_SENDS);
    }
}
