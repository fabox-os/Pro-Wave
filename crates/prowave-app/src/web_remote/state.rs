//! What a paired device is sent and what it may change: the transport with Record, every
//! track's strip with its sends and effects, and the Stereo Out fader.
use super::{plugins, sends};
use crate::mixer::{lin_to_db, Meters};
use crate::model::{Project, Track};
use crate::semaphore;
use prowave_remote::Request;
use serde_json::{json, Value};

/// The most tracks shown on a device.
pub(super) const MAX_TRACKS: usize = 256;
/// The range of the faders, in dB.
const FADER_DB: std::ops::RangeInclusive<f64> = -60.0..=6.0;

/// A strip's sends, as a device shows them.
fn strip_sends(p: &Project, t: &Track) -> Value {
    let name = |bus: u16| {
        (0..p.tracks.len())
            .find(|&i| p.tracks[i].kind == crate::model::TrackKind::Aux && p.aux_bus_of(i) == bus)
            .map(|i| p.tracks[i].name.clone())
    };
    t.sends
        .iter()
        .filter_map(|s| {
            let bus = s.bus?;
            Some(json!({
                "bus": bus,
                "name": name(bus),
                "level": s.level,
                "db": lin_to_db(prowave_engine::send_gain(s.level)).max(-60.0),
                "pre": s.pre,
            }))
        })
        .collect()
}

/// What a device shows of the project.
pub(super) fn state_message(p: &Project) -> Value {
    let (bar, beat, _) = p.bar_beat_tick();
    let mut tracks = semaphore::tracks_json(p);
    if let Value::Array(tracks) = &mut tracks {
        tracks.truncate(MAX_TRACKS);
        for (json, t) in tracks.iter_mut().zip(&p.tracks) {
            json["sends"] = strip_sends(p, t);
            json["sendable"] = json!(sends::sendable(t.kind));
            json["inserts"] = plugins::summary(&t.inserts);
            json["armable"] = json!(t.kind.has_regions());
            json["armed"] = json!(t.rec);
        }
    }
    json!({
        "type": "state",
        "name": p.name,
        "tempo": p.tempo_at(p.position_beats),
        "playing": p.playing,
        "recording": p.recording,
        "cycle": p.cycle,
        "position": {"bar": bar, "beat": beat},
        "master": {
            "volume_db": lin_to_db(p.master_vol).max(-60.0),
            "inserts": plugins::summary(&p.master_inserts),
        },
        "buses": sends::buses(p),
        "new_bus": sends::new_bus(p),
        "tracks": tracks,
    })
}

pub(super) fn meters_message(m: &Meters) -> Value {
    // Rounded so that silence and a held level are not sent again and again.
    let pair =
        |(l, r): (f32, f32)| json!([(l * 500.0).round() / 500.0, (r * 500.0).round() / 500.0]);
    json!({
        "type": "meters",
        "master": pair(m.master),
        "tracks": m.tracks.iter().take(MAX_TRACKS).map(|&t| pair(t)).collect::<Vec<_>>(),
    })
}

pub(super) fn flag(params: &Value, key: &str) -> Result<bool, String> {
    params
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{key} is true or false"))
}

pub(super) fn number(
    params: &Value,
    key: &str,
    range: &std::ops::RangeInclusive<f64>,
) -> Result<f32, String> {
    params
        .get(key)
        .and_then(Value::as_f64)
        .filter(|x| range.contains(x))
        .map(|x| x as f32)
        .ok_or_else(|| {
            format!(
                "{key} is a number from {} to {}",
                range.start(),
                range.end()
            )
        })
}

/// A whole number, zero or more.
pub(super) fn number_of(params: &Value, key: &str) -> Result<u64, String> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{key} is a whole number"))
}

/// The index of the track numbered `track` (from 1).
pub(super) fn track_of(p: &Project, params: &Value) -> Result<usize, String> {
    params
        .get("track")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok()?.checked_sub(1))
        .filter(|&i| i < p.tracks.len().min(MAX_TRACKS))
        .ok_or_else(|| "no such track".to_string())
}

/// Carries out a device's request. The parameters come from the network: they are checked.
pub(super) fn perform(request: &Request, p: &mut Project) -> Result<Value, String> {
    let params = &request.params;
    match request.method {
        "state.get" => Ok(state_message(p)),
        "transport.cycle" => {
            p.cycle = flag(params, "on")?;
            Ok(state_message(p))
        }
        // As Logic Remote's Record button: it starts playing and recording at once; pressed
        // again it stops recording and the song plays on. What is recorded is what the app's
        // own Record button would record (the armed tracks, else the selected one).
        "transport.record" => {
            let on = flag(params, "on")?;
            p.recording = on;
            p.playing |= on;
            Ok(state_message(p))
        }
        "track.arm" => {
            let on = flag(params, "on")?;
            let i = track_of(p, params)?;
            let t = &mut p.tracks[i];
            if !t.kind.has_regions() {
                return Err("this track cannot record".into());
            }
            t.rec = on;
            Ok(state_message(p))
        }
        "send.set" => {
            let i = track_of(p, params)?;
            let level = number(params, "level", &(0.0..=1.0))?;
            let bus = params.get("bus").and_then(Value::as_u64);
            let send = p.tracks[i]
                .sends
                .iter_mut()
                .find(|s| s.bus.is_some() && s.bus.map(u64::from) == bus)
                .ok_or("this track has no send to that bus")?;
            send.level = level;
            Ok(state_message(p))
        }
        "send.add" => {
            sends::add(p, params)?;
            Ok(state_message(p))
        }
        "send.remove" => {
            sends::remove(p, params)?;
            Ok(state_message(p))
        }
        "plugins.get" => plugins::view(p, params),
        "plugin.bypass" => plugins::bypass(p, params),
        "plugin.set" => plugins::set(p, params),
        "master.set" => {
            let db = number(params, "volume_db", &FADER_DB)?;
            // The Mixer's Stereo Out fader.
            p.master_vol = 10f32.powf(db / 20.0).min(2.0);
            Ok(state_message(p))
        }
        method => semaphore::control(method, params, p).map_err(|(_, message)| message),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::{SendSlot, TrackKind};

    fn request(method: &'static str, params: Value) -> Request {
        Request {
            client: 1,
            id: json!(1),
            method,
            params,
        }
    }

    fn call(p: &mut Project, method: &'static str, params: Value) -> Result<Value, String> {
        perform(&request(method, params), p)
    }

    #[test]
    fn requests_drive_the_transport_and_the_mixer_within_their_ranges() {
        let mut p = Project::demo();
        call(&mut p, "transport.play", Value::Null).unwrap();
        assert!(p.playing);
        call(&mut p, "transport.stop", Value::Null).unwrap();
        assert!(!p.playing);
        call(&mut p, "transport.locate", json!({"bar": 3})).unwrap();
        assert_eq!(p.position_beats, 8.0);
        call(&mut p, "transport.cycle", json!({"on": true})).unwrap();
        assert!(p.cycle);
        let set = json!({"track": 2, "volume_db": -12.5, "pan": 0.5, "mute": true});
        call(&mut p, "track.set", set).unwrap();
        let t = &p.tracks[1];
        assert_eq!((t.volume_db, t.pan, t.mute), (-12.5, 0.5, true));
        // Out of range or of the wrong kind: refused, and nothing changes.
        for bad in [
            json!({"track": 2, "volume_db": 100}),
            json!({"track": 2, "pan": "left"}),
            json!({"track": 0, "mute": false}),
            json!({"track": 999, "mute": false}),
            json!(null),
        ] {
            assert!(call(&mut p, "track.set", bad).is_err());
        }
        assert!(call(&mut p, "transport.cycle", json!({"on": 1})).is_err());
        assert!(call(&mut p, "transport.locate", json!({})).is_err());
        assert_eq!(p.tracks[1].volume_db, -12.5);
    }

    #[test]
    fn record_starts_the_transport_and_stops_recording_only() {
        let mut p = Project::demo();
        let state = call(&mut p, "transport.record", json!({"on": true})).unwrap();
        assert!(p.playing && p.recording);
        assert_eq!(state["recording"], json!(true));
        call(&mut p, "transport.record", json!({"on": false})).unwrap();
        assert!(p.playing && !p.recording);
        assert!(call(&mut p, "transport.record", json!({})).is_err());

        call(&mut p, "track.arm", json!({"track": 1, "on": true})).unwrap();
        assert!(p.tracks[0].rec);
        let aux = p.add_track(TrackKind::Aux) + 1;
        assert!(call(&mut p, "track.arm", json!({"track": aux, "on": true})).is_err());
        assert!(call(&mut p, "track.arm", json!({"track": 0, "on": true})).is_err());
    }

    #[test]
    fn sends_and_the_stereo_out_fader_are_read_and_set() {
        let mut p = Project::empty();
        let aux = p.add_track(TrackKind::Aux);
        p.tracks[aux].name = "Reverb".into();
        let bus = p.aux_bus_of(aux);
        p.tracks[0].sends = vec![
            SendSlot {
                bus: Some(bus),
                level: 0.5,
                ..SendSlot::default()
            },
            SendSlot {
                bus: Some(bus + 7),
                pre: true,
                ..SendSlot::default()
            },
        ];
        let state = state_message(&p);
        let sent = &state["tracks"][0]["sends"];
        assert_eq!(
            (sent[0]["bus"].clone(), sent[0]["name"].clone()),
            (json!(bus), json!("Reverb"))
        );
        assert_eq!(
            (sent[1]["name"].clone(), sent[1]["pre"].clone()),
            (json!(null), json!(true))
        );
        // Knob at the middle is half of unity gain.
        assert!((sent[0]["db"].as_f64().unwrap() + 6.02).abs() < 0.01);

        call(
            &mut p,
            "send.set",
            json!({"track": 1, "bus": bus, "level": 0.25}),
        )
        .unwrap();
        assert_eq!(p.tracks[0].sends[0].level, 0.25);
        for bad in [
            json!({"track": 1, "bus": bus, "level": 1.5}),
            json!({"track": 1, "bus": 99, "level": 0.1}),
            json!({"track": 1, "level": 0.1}),
            json!({"track": 2, "bus": bus, "level": 0.1}),
        ] {
            assert!(call(&mut p, "send.set", bad.clone()).is_err(), "{bad}");
        }
        assert_eq!(p.tracks[0].sends[0].level, 0.25);

        let state = call(&mut p, "master.set", json!({"volume_db": -12.0})).unwrap();
        assert!((p.master_vol - 0.2512).abs() < 1e-3);
        assert!((state["master"]["volume_db"].as_f64().unwrap() + 12.0).abs() < 1e-3);
        assert!(call(&mut p, "master.set", json!({"volume_db": 7})).is_err());
        assert!(call(&mut p, "master.set", json!({"volume_db": "0"})).is_err());
    }

    #[test]
    fn a_device_is_sent_the_transport_and_every_strip() {
        let mut p = Project::demo();
        p.position_beats = 9.0;
        let state = state_message(&p);
        assert_eq!(state["position"], json!({"bar": 3, "beat": 2}));
        assert_eq!(state["tracks"].as_array().unwrap().len(), p.tracks.len());
        assert_eq!(state["tracks"][0]["name"], json!(p.tracks[0].name));
        let meters = Meters {
            master: (0.25, 0.50001),
            tracks: vec![(0.1, 0.1)],
            ..Meters::default()
        };
        assert_eq!(meters_message(&meters)["master"], json!([0.25, 0.5]));
    }
}
