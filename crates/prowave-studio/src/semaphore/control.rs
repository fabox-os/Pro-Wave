//! What a request does to the project, and what a client is told about it.
use super::*;

pub(super) fn bad(message: impl Into<String>) -> Failure {
    (-32602, message.into())
}

/// The requests about the song itself, shared with the Web Remote.
pub fn control(method: &str, params: &Value, p: &mut Project) -> Result<Value, Failure> {
    match method {
        "state.get" => Ok(state_json(p)),
        "transport.play" => {
            p.playing = true;
            Ok(transport_json(p))
        }
        "transport.stop" => {
            p.playing = false;
            Ok(transport_json(p))
        }
        "transport.locate" => {
            let beat = params
                .get("beat")
                .and_then(Value::as_f64)
                .or_else(|| {
                    params
                        .get("bar")
                        .and_then(Value::as_f64)
                        .map(|bar| p.bar_to_beats(bar - 1.0))
                })
                .filter(|b| b.is_finite())
                .ok_or_else(|| bad("give a beat (quarter notes from 0) or a bar (from 1)"))?;
            p.position_beats = beat.max(0.0);
            Ok(transport_json(p))
        }
        "track.set" => set_track(p, params),
        other => Err((-32601, format!("no method {other}"))),
    }
}

/// Runs one request on the thread that draws the window.
pub(super) fn execute(
    server: &mut Server,
    call: &Call,
    p: &mut Project,
    s: &mut ViewState,
) -> Result<Value, Failure> {
    let params = &call.params;
    match call.method.as_str() {
        "rpc.ping" => Ok(json!({"pong": true})),
        "rpc.hello" => Ok(json!({
            "app": "Pro Wave",
            "version": server.app_version,
            "protocol": PROTOCOL,
            "methods": METHODS.len(),
            "topics": TOPICS,
        })),
        "rpc.methods" => Ok(json!(METHODS)),
        "state.get" | "transport.play" | "transport.stop" | "transport.locate" | "track.set" => {
            control(&call.method, params, p)
        }
        "menu.invoke" => {
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("give the menu entry's label"))?;
            // An entry that opens a dialog (it ends in …) or runs a file command would wait for
            // someone at the window: not from here.
            let label = crate::menus::all_entries()
                .into_iter()
                .find(|l| *l == label)
                .ok_or_else(|| bad("no such menu entry"))?;
            if label.ends_with('…') || crate::file_commands::FileCmd::from_menu(label).is_some() {
                return Err((
                    -32001,
                    "that entry opens a window and needs a person".into(),
                ));
            }
            if !crate::menus::enabled(label, p, s) {
                return Err((-32002, "that entry cannot be chosen now".into()));
            }
            crate::menus::apply(label, p, s);
            Ok(json!({"invoked": label}))
        }
        "events.subscribe" | "events.unsubscribe" => {
            let topics: Vec<String> = params
                .get("topics")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("give topics, a list of names"))?
                .iter()
                .filter_map(|t| t.as_str().map(str::to_string))
                .collect();
            if let Some(unknown) = topics.iter().find(|t| !TOPICS.contains(&t.as_str())) {
                return Err(bad(format!("no topic {unknown}")));
            }
            let subscribe = call.method == "events.subscribe";
            let mut clients = server.clients.lock().unwrap_or_else(|e| e.into_inner());
            let client = clients
                .get_mut(&call.client)
                .ok_or_else(|| (-32000, "the client is gone".to_string()))?;
            for t in topics {
                client.topics.retain(|x| *x != t);
                if subscribe {
                    client.topics.push(t.clone());
                    // A client that has just asked gets the current event at once.
                    server
                        .last
                        .remove(TOPICS.iter().find(|x| **x == t).copied().unwrap_or(""));
                }
            }
            Ok(json!({"topics": client.topics}))
        }
        other => Err((-32601, format!("no method {other}"))),
    }
}

/// `"#rrggbb"`.
pub(super) fn hex(c: crate::rgb::Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

pub(super) fn transport_json(p: &Project) -> Value {
    json!({
        "playing": p.playing,
        "recording": p.recording,
        "position_beats": p.position_beats,
        "cycle": {"on": p.cycle, "start_beats": p.cycle_start, "end_beats": p.cycle_end},
    })
}

pub fn tracks_json(p: &Project) -> Value {
    Value::Array(
        p.tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                json!({
                    "number": i + 1,
                    "name": t.name,
                    "kind": format!("{:?}", t.kind).to_lowercase(),
                    "color": hex(t.color),
                    "volume_db": t.volume_db,
                    "pan": t.pan,
                    "mute": t.mute,
                    "solo": t.solo,
                })
            })
            .collect(),
    )
}

pub(super) fn meters_json(m: &Meters) -> Value {
    json!({
        "master": [m.master.0, m.master.1],
        "tracks": m.tracks.iter().map(|t| json!([t.0, t.1])).collect::<Vec<_>>(),
    })
}

pub(super) fn state_json(p: &Project) -> Value {
    json!({
        "name": p.name,
        "tempo": p.tempo,
        "transport": transport_json(p),
        "selected_track": p.selected_track + 1,
        "tracks": tracks_json(p),
        "markers": p.markers.iter().map(|m| json!({"beat": m.beat, "name": m.name})).collect::<Vec<_>>(),
    })
}

/// The track a request names: its number from 1, or its exact name.
pub(super) fn track_of(p: &Project, v: &Value) -> Result<usize, Failure> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| (1..=p.tracks.len()).contains(n))
            .map(|n| n - 1)
            .ok_or_else(|| bad("no such track number")),
        Value::String(name) => {
            let found: Vec<usize> = (0..p.tracks.len())
                .filter(|&i| p.tracks[i].name == *name)
                .collect();
            match found.as_slice() {
                [one] => Ok(*one),
                [] => Err(bad("no track has that name")),
                _ => Err(bad("more than one track has that name; use its number")),
            }
        }
        _ => Err(bad("name a track by its number or its name")),
    }
}

/// `track.set`: the level, pan, mute and solo of a track, whichever are given.
pub(super) fn set_track(p: &mut Project, params: &Value) -> Result<Value, Failure> {
    let obj: &Map<String, Value> = params
        .as_object()
        .ok_or_else(|| bad("parameters are an object"))?;
    let i = track_of(p, obj.get("track").unwrap_or(&Value::Null))?;
    let number = |key: &str, lo: f64, hi: f64| -> Result<Option<f32>, Failure> {
        match obj.get(key) {
            None => Ok(None),
            Some(v) => v
                .as_f64()
                .filter(|x| x.is_finite() && (lo..=hi).contains(x))
                .map(|x| Some(x as f32))
                .ok_or_else(|| bad(format!("{key} is a number from {lo} to {hi}"))),
        }
    };
    let flag = |key: &str| -> Result<Option<bool>, Failure> {
        match obj.get(key) {
            None => Ok(None),
            Some(v) => v
                .as_bool()
                .map(Some)
                .ok_or_else(|| bad(format!("{key} is true or false"))),
        }
    };
    // Everything is checked before anything is changed.
    let (volume, pan) = (number("volume_db", -60.0, 6.0)?, number("pan", -1.0, 1.0)?);
    let (mute, solo) = (flag("mute")?, flag("solo")?);
    let t = &mut p.tracks[i];
    if let Some(v) = volume {
        t.volume_db = v;
    }
    if let Some(v) = pan {
        t.pan = v;
    }
    if let Some(v) = mute {
        t.mute = v;
    }
    if let Some(v) = solo {
        t.solo = v;
    }
    Ok(tracks_json(p)[i].clone())
}
