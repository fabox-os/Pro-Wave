//! Optional local Model Context Protocol bridge. No model/provider or network service is needed.
//! The stdio client talks to the opted-in GUI on authenticated loopback; UI owns all edits.
use crate::{
    model::{Insert, Note, Project, TrackKind},
    undo::History,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

const LIMIT: usize = 256 * 1024;
const WAIT: Duration = Duration::from_secs(3);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    port: u16,
    token: String,
}

fn endpoint_path() -> io::Result<PathBuf> {
    crate::recent_files::config_dir()
        .map(|p| p.join("mcp").join("endpoint.json"))
        .ok_or_else(|| io::Error::other("No user configuration directory"))
}

fn read_endpoint(path: &Path) -> io::Result<Endpoint> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > 1024 {
        return Err(io::Error::other("Invalid MCP endpoint file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other("MCP endpoint is not private"));
        }
    }
    serde_json::from_slice(&fs::read(path)?).map_err(io::Error::other)
}

fn create_endpoint(path: &Path, ep: &Endpoint) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("Invalid directory"))?;
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent)?;
    }
    #[cfg(not(unix))]
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder
    };
    match builder.create(dir) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() {
        return Err(io::Error::other("Invalid MCP directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other("MCP directory is not private"));
        }
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    if let Err(e) = serde_json::to_writer(&mut file, ep)
        .map_err(io::Error::other)
        .and_then(|_| file.flush())
    {
        let _ = fs::remove_file(path);
        return Err(io::Error::other(e));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRequest {
    token: String,
    tool: String,
    arguments: Value,
}

struct Pending {
    request: WireRequest,
    expires: Instant,
    reply: mpsc::SyncSender<Result<Value, String>>,
}

pub struct Bridge {
    stop: Arc<AtomicBool>,
    requests: mpsc::Receiver<Pending>,
    path: PathBuf,
    token: String,
    last_read: Option<prowave_project::ProjectDoc>,
}

impl Bridge {
    pub fn start() -> io::Result<Self> {
        Self::at(endpoint_path()?)
    }

    fn at(path: PathBuf) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| io::Error::other("Cannot create MCP token"))?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let ep = Endpoint {
            port: listener.local_addr()?.port(),
            token: token.clone(),
        };
        create_endpoint(&path, &ep)?;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, requests) = mpsc::sync_channel(4);
        let worker_stop = stop.clone();
        let worker_token = token.clone();
        let bridge = Self {
            stop,
            requests,
            path,
            token,
            last_read: None,
        };
        std::thread::Builder::new()
            .name("prowave-mcp".into())
            .spawn(move || {
                while !worker_stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => serve_connection(stream, &worker_token, &tx),
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(20))
                        }
                        Err(_) => break,
                    }
                }
            })?;
        Ok(bridge)
    }

    /// Main thread only: record each completed remote edit as one undo step.
    pub fn poll(&mut self, p: &mut Project, h: &mut History, busy: bool) -> bool {
        let Ok(pending) = self.requests.try_recv() else {
            return false;
        };
        let request = pending.request;
        let editing = request.tool == "edit_project";
        let result = if Instant::now() >= pending.expires {
            Err("Request expired".into())
        } else if editing && (busy || p.recording || p.playing) {
            Err("Stop playback/recording and finish the current edit before MCP edits".into())
        } else if editing && self.last_read.as_ref() != Some(&crate::file_commands::content(p)) {
            Err("Project changed; call get_project again before editing".into())
        } else {
            if editing {
                h.record(p);
            }
            let result = execute(p, &request.tool, request.arguments);
            if result.is_ok() {
                if editing {
                    h.record(p);
                }
                self.last_read = Some(crate::file_commands::content(p));
            }
            result
        };
        let changed = editing && result.is_ok();
        let _ = pending.reply.try_send(result);
        changed
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if read_endpoint(&self.path).is_ok_and(|ep| ep.token == self.token) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Read exactly one bounded newline-delimited message; invalid/oversized connections are closed.
fn read_line(r: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    let used = r.take((LIMIT + 1) as u64).read_until(b'\n', &mut buf)?;
    if used == 0 {
        return Ok(None);
    }
    if used > LIMIT || !buf.ends_with(b"\n") {
        return Err(io::Error::other("MCP message too large or incomplete"));
    }
    Ok(Some(buf))
}

fn write_line(w: &mut impl Write, value: &Value) -> io::Result<()> {
    let buf = serde_json::to_vec(value).map_err(io::Error::other)?;
    if buf.len() >= LIMIT {
        return Err(io::Error::other("MCP response too large"));
    }
    w.write_all(&buf)?;
    w.write_all(b"\n")?;
    w.flush()
}

fn serve_connection(mut stream: TcpStream, token: &str, tx: &mpsc::SyncSender<Pending>) {
    if stream.set_read_timeout(Some(WAIT)).is_err() || stream.set_write_timeout(Some(WAIT)).is_err()
    {
        return;
    }
    let result = (|| -> Result<Value, String> {
        let bytes = read_line(&mut io::BufReader::new(&stream))
            .map_err(|_| "Invalid request")?
            .ok_or("Missing request")?;
        let request: WireRequest = serde_json::from_slice(&bytes).map_err(|_| "Invalid request")?;
        if request.token.len() != token.len()
            || request
                .token
                .bytes()
                .zip(token.bytes())
                .fold(0, |diff, (a, b)| diff | (a ^ b))
                != 0
        {
            return Err("Not authorized".into());
        }
        let (reply, rx) = mpsc::sync_channel(1);
        tx.try_send(Pending {
            request,
            expires: Instant::now() + WAIT,
            reply,
        })
        .map_err(|_| "ProWave is busy")?;
        rx.recv_timeout(WAIT)
            .map_err(|_| "ProWave did not respond; check the current project")?
    })();
    let _ = write_line(&mut stream, &json!(result));
}

fn remote_call(tool: &str, arguments: Value) -> Result<Value, String> {
    let unavailable = "Open a project in ProWave and enable Window > AI / MCP Control.";
    let ep = read_endpoint(&endpoint_path().map_err(|_| unavailable)?).map_err(|_| unavailable)?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut stream = TcpStream::connect_timeout(&address, WAIT).map_err(|_| unavailable)?;
    stream
        .set_read_timeout(Some(WAIT + Duration::from_secs(1)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(WAIT))
        .map_err(|e| e.to_string())?;
    write_line(
        &mut stream,
        &json!({"token":ep.token,"tool":tool,"arguments":arguments}),
    )
    .map_err(|e| e.to_string())?;
    let response = read_line(&mut io::BufReader::new(stream))
        .map_err(|e| e.to_string())?
        .ok_or("MCP bridge closed")?;
    serde_json::from_slice::<Result<Value, String>>(&response)
        .map_err(|_| "Invalid MCP bridge response".to_string())?
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MidiNote {
    pitch: u8,
    velocity: u8,
    start: f32,
    duration: f32,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    AddTrack {
        name: String,
        kind: String,
        patch: Option<String>,
    },
    AddMidiRegion {
        track: usize,
        name: String,
        start_bar: f32,
        length_bars: f32,
        notes: Vec<MidiNote>,
    },
    SetTempo {
        bpm: f32,
    },
    SetTrackMix {
        track: usize,
        volume_db: Option<f32>,
        pan: Option<f32>,
    },
    AddEffect {
        track: usize,
        effect: String,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    revision: u64,
    edits: Vec<Edit>,
}

fn checked(v: f32, min: f32, max: f32) -> bool {
    v.is_finite() && v >= min && v <= max
}
fn short(s: &str) -> String {
    s.chars().take(64).collect()
}
fn name_ok(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 120 && !name.chars().any(char::is_control)
}
fn execute(p: &mut Project, tool: &str, args: Value) -> Result<Value, String> {
    if tool == "get_project" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Page {
            offset: Option<usize>,
            limit: Option<usize>,
        }
        let page: Page = serde_json::from_value(args).map_err(|e| format!("Invalid page: {e}"))?;
        let offset = page.offset.unwrap_or(0);
        let limit = page.limit.unwrap_or(16);
        if !(1..=32).contains(&limit) {
            return Err("limit must be 1 to 32 tracks".into());
        }
        return Ok(json!({
            "name":short(&p.name),"revision":p.song_rev,"tempo_bpm":p.tempo,"signature":p.sig,
            "track_count":p.tracks.len(),
            "next_offset":(offset.saturating_add(limit)<p.tracks.len()).then_some(offset.saturating_add(limit)),
            "tracks":p.tracks.iter().enumerate().skip(offset).take(limit).map(|(i,t)|json!({
                "index":i,"name":short(&t.name),"kind":format!("{:?}",t.kind),"volume_db":t.volume_db,"pan":t.pan,
                "region_count":t.regions.len(),
                "regions":t.regions.iter().take(8).map(|r|json!({"name":short(&r.name),"start_bar":r.start_bar,"length_bars":r.len_bars,"notes":r.notes.len(),"audio":r.audio.is_some()})).collect::<Vec<_>>(),
                "effects":t.inserts.iter().map(|fx|short(&fx.label())).collect::<Vec<_>>()
            })).collect::<Vec<_>>(),
            "built_in_patches":crate::library::available_patch_names(),
            "built_in_effects":prowave_engine::FxKind::ALL.iter().filter(|k|**k!=prowave_engine::FxKind::Plugin).map(|k|k.name()).collect::<Vec<_>>()
        }));
    }
    if tool != "edit_project" {
        return Err("Unknown tool".into());
    }
    let batch: Batch = serde_json::from_value(args).map_err(|e| format!("Invalid edit: {e}"))?;
    if batch.revision != p.song_rev {
        return Err("Project changed; call get_project again before editing".into());
    }
    if batch.edits.is_empty() || batch.edits.len() > 32 {
        return Err("Provide 1 to 32 edits".into());
    }
    // Work on a private clone: validation errors leave the real project completely unchanged.
    let mut draft = p.clone();
    let mut results = Vec::new();
    let mut note_total = 0usize;
    let existing_notes = draft
        .tracks
        .iter()
        .flat_map(|t| t.regions.iter())
        .map(|r| r.notes.len())
        .sum::<usize>();
    for edit in batch.edits {
        let result = match edit {
            Edit::AddTrack { name, kind, patch } => {
                if !name_ok(&name) || draft.tracks.len() >= 128 {
                    return Err("Invalid track name or track limit reached".into());
                }
                let kind = match kind.as_str() {
                    "instrument" => TrackKind::Instrument,
                    "audio" => TrackKind::Audio,
                    "drummer" => TrackKind::Drummer,
                    _ => return Err("Unsupported track kind".into()),
                };
                let selected_patch = if let Some(patch) = patch.as_deref() {
                    if !matches!(kind, TrackKind::Instrument | TrackKind::Drummer) {
                        return Err("Patches require an instrument or drummer track".into());
                    }
                    if !crate::library::available_patch_names().contains(&patch) {
                        return Err("Unknown or unavailable built-in patch".into());
                    }
                    Some(patch)
                } else {
                    None
                };
                let idx = draft.add_track(kind);
                let track = &mut draft.tracks[idx];
                track.name = name;
                if let Some(patch) = selected_patch {
                    if !crate::library::apply_available_patch(&mut draft, patch) {
                        return Err("Unable to apply built-in patch".into());
                    }
                }
                json!({"track":idx})
            }
            Edit::AddMidiRegion {
                track,
                name,
                start_bar,
                length_bars,
                notes,
            } => {
                note_total += notes.len();
                if !name_ok(&name)
                    || !checked(start_bar, 1.0, 2048.0)
                    || !checked(length_bars, 0.0625, 128.0)
                    || start_bar + length_bars > 2049.0
                    || notes.len() > 512
                    || note_total > 2048
                    || existing_notes.saturating_add(note_total) > 100_000
                {
                    return Err("Invalid region dimensions, name or note limit".into());
                }
                let tr = draft.tracks.get(track).ok_or("No such track")?;
                if !matches!(tr.kind, TrackKind::Instrument | TrackKind::Drummer)
                    || tr.regions.len() >= 512
                {
                    return Err("Track cannot accept MIDI or region limit reached".into());
                }
                let duration = draft.bar_to_beats((start_bar - 1.0 + length_bars) as f64)
                    - draft.bar_to_beats((start_bar - 1.0) as f64);
                for n in &notes {
                    if n.pitch > 127
                        || !(1..=127).contains(&n.velocity)
                        || !checked(n.start, 0.0, duration as f32)
                        || !checked(n.duration, 0.001, duration as f32)
                        || n.start as f64 + n.duration as f64 > duration + 0.00001
                    {
                        return Err("Note pitch, velocity, start or duration outside region".into());
                    }
                }
                let idx = draft
                    .add_midi_region(track, start_bar, length_bars)
                    .ok_or("Cannot create region")?;
                let r = &mut draft.tracks[track].regions[idx];
                r.name = name;
                r.notes = notes
                    .into_iter()
                    .map(|n| Note {
                        pitch: n.pitch,
                        vel: n.velocity,
                        start: n.start,
                        len: n.duration,
                    })
                    .collect();
                json!({"track":track,"region":idx,"note_count":r.notes.len()})
            }
            Edit::SetTempo { bpm } => {
                if !checked(bpm, 20.0, 300.0) {
                    return Err("Tempo must be 20–300 BPM".into());
                }
                draft.tempo = bpm;
                json!({"tempo_bpm":bpm})
            }
            Edit::SetTrackMix {
                track,
                volume_db,
                pan,
            } => {
                if volume_db.is_none() && pan.is_none()
                    || volume_db.is_some_and(|v| !checked(v, -60.0, 6.0))
                    || pan.is_some_and(|v| !checked(v, -1.0, 1.0))
                {
                    return Err("Volume must be -60 to +6 dB, pan -1 to +1".into());
                }
                let tr = draft.tracks.get_mut(track).ok_or("No such track")?;
                if let Some(v) = volume_db {
                    tr.volume_db = v;
                }
                if let Some(v) = pan {
                    tr.pan = v;
                }
                json!({"track":track})
            }
            Edit::AddEffect { track, effect } => {
                let kind = prowave_engine::FxKind::from_name(&effect)
                    .filter(|k| *k != prowave_engine::FxKind::Plugin)
                    .ok_or("Unknown built-in effect")?;
                let tr = draft.tracks.get_mut(track).ok_or("No such track")?;
                if !matches!(
                    tr.kind,
                    TrackKind::Instrument
                        | TrackKind::Audio
                        | TrackKind::Drummer
                        | TrackKind::Aux
                        | TrackKind::Output
                        | TrackKind::Bus
                ) || tr.inserts.len() >= prowave_engine::MAX_INSERTS
                {
                    return Err("Track cannot accept effect or insert limit reached".into());
                }
                tr.inserts.push(Insert::new(kind));
                json!({"track":track,"insert":tr.inserts.len()-1})
            }
        };
        results.push(result);
    }
    draft.song_rev = p.song_rev.wrapping_add(1);
    *p = draft;
    Ok(json!({"revision":p.song_rev,"results":results}))
}

fn tools() -> Value {
    let track = json!({"type":"integer","minimum":0});
    let note = json!({"type":"object","additionalProperties":false,"required":["pitch","velocity","start","duration"],"properties":{
        "pitch":{"type":"integer","minimum":0,"maximum":127},"velocity":{"type":"integer","minimum":1,"maximum":127},
        "start":{"type":"number","minimum":0,"description":"Quarter-note beats from region start"}, "duration":{"type":"number","minimum":0.001,"description":"Quarter-note beats"}
    }});
    let variant = |action: &str, required: &[&str], props: Value| {
        let mut props = props.as_object().unwrap().clone();
        props.insert("action".into(), json!({"const":action,"type":"string"}));
        let mut required = required.to_vec();
        required.push("action");
        json!({"type":"object","additionalProperties":false,"required":required,"properties":props})
    };
    json!([
        {"name":"get_project","description":"Read the active project, indexed tracks, first eight region summaries per track, and available built-in effects/patches. Use next_offset to page more tracks.","inputSchema":{"type":"object","properties":{"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":32}},"additionalProperties":false}},
        {"name":"edit_project","description":"Apply up to 32 native edits atomically as one Undo step, to the active stopped project. Supply revision from get_project. New tracks append in order, and can be referenced by their new zero-based index. Use original music or exact notes supplied by user; never recreate protected music. No saving or arbitrary file access.","inputSchema":{
            "type":"object","additionalProperties":false,"required":["revision","edits"],"properties":{
                "revision":{"type":"integer","minimum":0},"edits":{"type":"array","minItems":1,"maxItems":32,"items":{"oneOf":[
                    variant("add_track",&["name","kind"],json!({"name":{"type":"string","maxLength":120},"kind":{"enum":["instrument","audio","drummer"]},"patch":{"type":"string","description":"Optional exact built-in patch name from get_project; replaces the supplied track name, as in the Library"}})),
                    variant("add_midi_region",&["track","name","start_bar","length_bars","notes"],json!({"track":track,"name":{"type":"string","maxLength":120},"start_bar":{"type":"number","minimum":1,"maximum":2048},"length_bars":{"type":"number","minimum":0.0625,"maximum":128},"notes":{"type":"array","maxItems":512,"items":note}})),
                    variant("set_tempo",&["bpm"],json!({"bpm":{"type":"number","minimum":20,"maximum":300}})),
                    variant("set_track_mix",&["track"],json!({"track":track,"volume_db":{"type":"number","minimum":-60,"maximum":6},"pan":{"type":"number","minimum":-1,"maximum":1}})),
                    variant("add_effect",&["track","effect"],json!({"track":track,"effect":{"type":"string"}}))
                ]}}
            }
        }}
    ])
}

fn rpc(req: Value, call: impl FnOnce(&str, Value) -> Result<Value, String>) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str);
    let params = req.get("params").cloned().unwrap_or(json!({}));
    if req.get("jsonrpc") != Some(&json!("2.0")) || method.is_none() {
        return Some(
            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32600,"message":"Invalid request"}}),
        );
    }
    let id = id?; // notifications must not receive responses
    let result = match method.unwrap() {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = match version {
                "2025-11-25" | "2025-06-18" | "2024-11-05" => version,
                _ => "2025-11-25",
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"prowave","version":env!("CARGO_PKG_VERSION")},"instructions":"Enable Window > AI / MCP Control in ProWave; edits are local, atomic and undoable."})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":tools()}),
        "tools/call" => {
            let result = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or("Missing tool name".into())
                .and_then(|name| call(name, params.get("arguments").cloned().unwrap_or(json!({}))));
            match result {
                Ok(value) => {
                    json!({"content":[{"type":"text","text":value.to_string()}],"isError":false})
                }
                Err(e) => json!({"content":[{"type":"text","text":e}],"isError":true}),
            }
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
            )
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

/// No stdout logging: stdout is reserved for MCP JSON-RPC messages.
pub fn run_stdio() -> io::Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    while let Some(bytes) = read_line(&mut stdin)? {
        let response = match serde_json::from_slice(&bytes) {
            Ok(req) => rpc(req, remote_call),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(response) = response {
            write_line(&mut stdout, &response)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_song_edit_and_undo() {
        let mut p = Project::empty();
        let mut h = History::new(&p);
        let track = p.tracks.len();
        let rev = p.song_rev;
        let result=execute(&mut p,"edit_project",json!({"revision":rev,"edits":[
            {"action":"add_track","kind":"instrument","name":"Original study"},
            {"action":"add_midi_region","track":track,"name":"Phrase","start_bar":1,"length_bars":1,"notes":[{"pitch":60,"velocity":80,"start":0,"duration":0.5}]},
            {"action":"set_tempo","bpm":110},
            {"action":"set_track_mix","track":track,"pan":0.2,"volume_db":-6},
            {"action":"add_effect","track":track,"effect":"Chorus"}
        ]})).unwrap();
        assert_eq!(result["results"].as_array().unwrap().len(), 5);
        assert_eq!(p.tracks[track].regions[0].notes[0].pitch, 60);
        assert_eq!(p.tempo, 110.0);
        h.record(&p);
        assert!(h.undo(&mut p));
        assert_eq!(p.tracks.len(), track);
        assert!(h.redo(&mut p));
        assert_eq!(p.tracks[track].inserts.len(), 1);
    }
    #[test]
    fn invalid_or_stale_edits_do_not_mutate() {
        let mut p = Project::empty();
        let rev = p.song_rev;
        let tempo = p.tempo;
        let count = p.tracks.len();
        for edits in [
            json!([{"action":"set_tempo","bpm":130},{"action":"add_midi_region","track":999,"name":"x","start_bar":1,"length_bars":1,"notes":[]}]),
            json!([{"action":"set_tempo","bpm":999}]),
            json!([{"action":"add_track","name":"x","kind":"instrument","extra":true}]),
        ] {
            assert!(execute(
                &mut p,
                "edit_project",
                json!({"revision":rev,"edits":edits})
            )
            .is_err());
            assert_eq!(p.tempo, tempo);
            assert_eq!(p.song_rev, rev);
            assert_eq!(p.tracks.len(), count);
        }
        assert!(execute(
            &mut p,
            "edit_project",
            json!({"revision":rev+1,"edits":[{"action":"set_tempo","bpm":101}]})
        )
        .is_err());
    }
    #[test]
    fn protocol_initialization_tools_and_notifications() {
        let unused = |_: &str, _: Value| panic!("Unexpected tool call");
        let init=rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}),unused).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        assert!(rpc(
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            unused
        )
        .is_none());
        let list = rpc(
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            unused,
        )
        .unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 2);
        let error = rpc(
            json!({"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":"get_project"}}),
            |_, _| Err("disabled".into()),
        )
        .unwrap();
        assert_eq!(error["result"]["isError"], true);
        assert_eq!(error["id"], "a");
    }
    #[test]
    fn live_bridge_rejects_bad_token_and_applies_one_undoable_batch() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("mcp").join("endpoint.json");
        let mut bridge = Bridge::at(path.clone()).unwrap();
        let ep = read_endpoint(&path).unwrap();
        let exchange = |ep: &Endpoint, tok: &str, name: &str, args: Value| {
            let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, ep.port)).unwrap();
            socket
                .set_read_timeout(Some(WAIT + Duration::from_secs(1)))
                .unwrap();
            write_line(
                &mut socket,
                &json!({"token":tok,"tool":name,"arguments":args}),
            )
            .unwrap();
            let response = read_line(&mut io::BufReader::new(socket)).unwrap().unwrap();
            serde_json::from_slice::<Result<Value, String>>(&response).unwrap()
        };
        assert_eq!(
            exchange(&ep, "BAD", "get_project", json!({})),
            Err("Not authorized".into())
        );
        let mut p = Project::empty();
        let mut h = History::new(&p);
        assert!(bridge.requests.try_recv().is_err());
        let client = std::thread::spawn(move || {
            let read = exchange(&ep, &ep.token, "get_project", json!({})).unwrap();
            exchange(
                &ep,
                &ep.token,
                "edit_project",
                json!({"revision":read["revision"],"edits":[
                    {"action":"set_tempo","bpm":111},
                    {"action":"add_track","kind":"instrument","name":"Study"}
                ]}),
            )
            .unwrap()
        });
        let until = Instant::now() + WAIT;
        while !client.is_finished() && Instant::now() < until {
            bridge.poll(&mut p, &mut h, false);
            std::thread::sleep(Duration::from_millis(5));
        }
        let result = client.join().unwrap();
        assert_eq!(result["results"].as_array().unwrap().len(), 2);
        assert_eq!(p.tempo, 111.0);
        assert_eq!(h.depths(), (1, 0));
        assert!(h.undo(&mut p));
        assert_ne!(p.tempo, 111.0);
    }

    #[test]
    fn bounded_and_private_endpoint() {
        assert!(read_line(&mut io::Cursor::new(vec![b'x'; LIMIT + 1])).is_err());
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("mcp").join("endpoint.json");
        let bridge = Bridge::at(path.clone()).unwrap();
        assert!(read_endpoint(&path).is_ok());
        assert!(Bridge::at(path.clone()).is_err());
        drop(bridge);
        assert!(!path.exists());
    }
}
