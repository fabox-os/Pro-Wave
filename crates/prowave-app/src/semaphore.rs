//! Semaphore, the control interface: other programs (a hardware surface's software, a script)
//! read and drive the running app over a local socket. The protocol is open and documented in
//! `docs/SEMAPHORE.md`: lines of JSON over TCP on `127.0.0.1`, one request per line and one
//! answer per request, and events pushed to the clients that asked for them.
//!
//! - **Off until the user turns it on** (Help > Allow Control by Other Programs; the choice is
//!   kept for the next start; `PROWAVE_CONTROL=1` turns it on for a run, `PROWAVE_NO_CONTROL=1`
//!   always keeps it off).
//! - **Local only and a token:** it listens on the loopback address only, and a client's first
//!   request must give the token that the app wrote, for the user alone, to `semaphore.json` in
//!   the settings folder, together with the port.
//! - **The same thread as the menus:** every request is run on the thread that draws the window,
//!   one frame at a time, through the same functions the menus and the mixer use, so a call does
//!   what the click does (Undo works, the project is marked as changed, the engine follows on the
//!   next frame). Nothing here reaches the audio thread.
use crate::mixer::Meters;
use crate::model::Project;
use crate::UiState;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use web_time::Instant;

/// The version of the protocol: it changes when something that works stops working.
pub const PROTOCOL: u32 = 1;
/// The longest request line, in bytes.
const MAX_LINE: usize = 64 * 1024;
/// Clients at once.
const MAX_CLIENTS: usize = 8;
/// Requests run in one frame.
const MAX_CALLS_PER_FRAME: usize = 32;
/// The shortest time between two events of one topic (20 a second).
const EVENT_EVERY: Duration = Duration::from_millis(50);
/// How long a client waits for the answer to a request.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// How long a client has to give the token.
const AUTH_WITHIN: Duration = Duration::from_secs(5);

/// The events a client can ask for.
const TOPICS: [&str; 3] = ["transport", "tracks", "meters"];

/// Every method, for `rpc.methods`.
const METHODS: &[&str] = &[
    "rpc.ping",
    "rpc.hello",
    "rpc.methods",
    "state.get",
    "transport.play",
    "transport.stop",
    "transport.locate",
    "track.set",
    "menu.invoke",
    "events.subscribe",
    "events.unsubscribe",
];

/// A request waiting for the thread that draws the window.
struct Call {
    client: u64,
    id: Value,
    method: String,
    params: Value,
    /// Told, once the reply has been written to the client, whether it got there.
    reply: Sender<bool>,
}

/// A client that is connected: where its events go and which ones it asked for.
struct Client {
    stream: TcpStream,
    topics: Vec<String>,
}

type Clients = Arc<Mutex<HashMap<u64, Client>>>;

/// The window's context, to wake it when a request comes in while nothing else redraws it.
type Wake = Arc<OnceLock<egui::Context>>;

/// The running interface.
pub struct Server {
    addr: SocketAddr,
    /// The token, for the tests; a client reads it from the info file.
    #[cfg_attr(not(test), allow(dead_code))]
    token: String,
    info: Option<PathBuf>,
    calls: Receiver<Call>,
    clients: Clients,
    stop: Arc<AtomicBool>,
    wake: Wake,
    /// The last event of each topic, as it was sent: an event goes out when it differs, no more
    /// often than [`EVENT_EVERY`].
    last: HashMap<&'static str, (Instant, String)>,
}

/// A token nobody can guess: 128 bits from the system's random keys.
fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    (0..2)
        .map(|k| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(nanos);
            h.write_u32(crate::host::process_id());
            h.write_u32(k);
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// `{"id": …, "error": {"code": …, "message": …}}`.
fn error_line(id: &Value, code: i64, message: &str) -> String {
    json!({"id": id, "error": {"code": code, "message": message}}).to_string()
}

/// Reads one line of at most [`MAX_LINE`] bytes; `None` at the end of the stream or when the line
/// is longer.
fn read_line(reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<String>> {
    let mut line = String::new();
    let n = reader
        .by_ref()
        .take(MAX_LINE as u64 + 1)
        .read_line(&mut line)?;
    if n == 0 || (n > MAX_LINE && !line.ends_with('\n')) {
        return Ok(None);
    }
    Ok(Some(line))
}

impl Server {
    /// Starts listening on the loopback address (`port` 0: any free port) and, when `info` is
    /// given, writes the port and the token there for the user alone.
    pub fn start(port: u16, info: Option<PathBuf>) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let addr = listener.local_addr()?;
        let token = new_token();
        if let Some(path) = &info {
            write_info(path, addr.port(), &token)?;
        }
        let (tx, calls) = channel();
        let clients: Clients = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let ids = Arc::new(AtomicU64::new(1));
        let wake: Wake = Arc::default();
        {
            let (clients, stop, token, wake) =
                (clients.clone(), stop.clone(), token.clone(), wake.clone());
            std::thread::Builder::new()
                .name("semaphore-accept".into())
                .spawn(move || accept_loop(listener, tx, clients, stop, ids, token, wake))?;
        }
        Ok(Self {
            addr,
            token,
            info,
            calls,
            clients,
            stop,
            wake,
            last: HashMap::new(),
        })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    #[cfg(test)]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Once per frame: runs the requests that came in, then sends the events that are due.
    pub fn pump(&mut self, p: &mut Project, s: &mut UiState, meters: &Meters) {
        for _ in 0..MAX_CALLS_PER_FRAME {
            let Ok(call) = self.calls.try_recv() else {
                break;
            };
            let line = match execute(self, &call, p, s) {
                Ok(result) => json!({"id": call.id, "result": result}).to_string(),
                Err((code, message)) => error_line(&call.id, code, &message),
            };
            // The reply is written here, before any event is, so a client always reads the
            // answer to its request ahead of the events that follow from it (the connection's
            // own thread would write it later and could lose the race).
            let delivered = {
                let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
                clients
                    .get_mut(&call.client)
                    .is_some_and(|c| c.stream.write_all(format!("{line}\n").as_bytes()).is_ok())
            };
            let _ = call.reply.send(delivered);
        }
        self.push_events(p, meters);
    }

    /// Sends each topic's event to the clients that asked for it, when it changed.
    fn push_events(&mut self, p: &Project, meters: &Meters) {
        let wanted: Vec<&'static str> = {
            let clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            TOPICS
                .into_iter()
                .filter(|t| clients.values().any(|c| c.topics.iter().any(|x| x == t)))
                .collect()
        };
        for topic in wanted {
            let data = match topic {
                "transport" => transport_json(p),
                "tracks" => json!({"tracks": tracks_json(p)}),
                _ => meters_json(meters),
            };
            let text = data.to_string();
            let now = Instant::now();
            let due = match self.last.get(topic) {
                Some((at, last)) => *last != text && now.duration_since(*at) >= EVENT_EVERY,
                None => true,
            };
            if !due {
                continue;
            }
            self.last.insert(topic, (now, text));
            let line = format!("{}\n", json!({"event": topic, "data": data}));
            let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            clients.retain(|_, c| {
                if !c.topics.iter().any(|x| x == topic) {
                    return true;
                }
                c.stream.write_all(line.as_bytes()).is_ok()
            });
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wakes the accept loop so it sees the flag, and lets go of the clients.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Ok(mut clients) = self.clients.lock() {
            for c in clients.values() {
                let _ = c.stream.shutdown(std::net::Shutdown::Both);
            }
            clients.clear();
        }
        if let Some(path) = &self.info {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Writes the file a client reads to find the port and the token: for the user alone where the
/// system has such a mode.
fn write_info(path: &std::path::Path, port: u16, token: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = json!({"port": port, "token": token, "protocol": PROTOCOL}).to_string();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(text.as_bytes())
}

fn accept_loop(
    listener: TcpListener,
    tx: Sender<Call>,
    clients: Clients,
    stop: Arc<AtomicBool>,
    ids: Arc<AtomicU64>,
    token: String,
    wake: Wake,
) {
    for stream in listener.incoming() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(stream) = stream else {
            continue;
        };
        let full = clients.lock().map_or(true, |c| c.len() >= MAX_CLIENTS);
        if full {
            continue;
        }
        let (tx, clients, token, wake) = (tx.clone(), clients.clone(), token.clone(), wake.clone());
        let id = ids.fetch_add(1, Ordering::Relaxed);
        let _ = std::thread::Builder::new()
            .name("semaphore-client".into())
            .spawn(move || serve(stream, id, tx, clients, &token, &wake));
    }
}

/// One client: the token first, then requests one at a time.
fn serve(stream: TcpStream, id: u64, tx: Sender<Call>, clients: Clients, token: &str, wake: &Wake) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let mut writer = writer;
    let mut reader = BufReader::new(stream);
    let _ = reader.get_ref().set_read_timeout(Some(AUTH_WITHIN));
    // The first request must be `rpc.auth` with the token.
    let authed = match read_line(&mut reader) {
        Ok(Some(line)) => match serde_json::from_str::<Value>(&line) {
            Ok(v) => {
                let id = v.get("id").cloned().unwrap_or(Value::Null);
                let good = v.get("method").and_then(Value::as_str) == Some("rpc.auth")
                    && v.pointer("/params/token").and_then(Value::as_str) == Some(token);
                let answer = if good {
                    json!({"id": id, "result": {"authenticated": true}}).to_string()
                } else {
                    error_line(
                        &id,
                        401,
                        "the first request must be rpc.auth with the token",
                    )
                };
                let _ = writer.write_all(format!("{answer}\n").as_bytes());
                good
            }
            Err(_) => false,
        },
        _ => false,
    };
    if !authed {
        return;
    }
    let _ = reader.get_ref().set_read_timeout(None);
    if let Ok(sink) = writer.try_clone() {
        let mut map = clients.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            id,
            Client {
                stream: sink,
                topics: Vec::new(),
            },
        );
    }
    while let Ok(Some(line)) = read_line(&mut reader) {
        // `None`: the window already wrote the reply to the client.
        let answer = match serde_json::from_str::<Value>(&line) {
            Err(e) => Some(error_line(&Value::Null, -32700, &format!("not JSON: {e}"))),
            Ok(v) => {
                let call_id = v.get("id").cloned().unwrap_or(Value::Null);
                match v.get("method").and_then(Value::as_str) {
                    None => Some(error_line(&call_id, -32600, "a request has a method")),
                    Some(method) => {
                        let (reply, answer) = channel();
                        let call = Call {
                            client: id,
                            id: call_id.clone(),
                            method: method.to_string(),
                            params: v.get("params").cloned().unwrap_or(Value::Null),
                            reply,
                        };
                        if tx.send(call).is_err() {
                            break;
                        }
                        // The window may be idle: wake it to run the request.
                        if let Some(ctx) = wake.get() {
                            ctx.request_repaint();
                        }
                        match answer.recv_timeout(ANSWER_WITHIN) {
                            Ok(true) => None,
                            Ok(false) => break,
                            Err(_) => Some(error_line(&call_id, -32000, "no answer in time")),
                        }
                    }
                }
            }
        };
        let Some(answer) = answer else {
            continue;
        };
        let mut sink = clients
            .lock()
            .ok()
            .and_then(|m| m.get(&id).map(|c| c.stream.try_clone()));
        let wrote = match sink.as_mut() {
            Some(Ok(s)) => s.write_all(format!("{answer}\n").as_bytes()).is_ok(),
            _ => writer.write_all(format!("{answer}\n").as_bytes()).is_ok(),
        };
        if !wrote {
            break;
        }
    }
    if let Ok(mut map) = clients.lock() {
        map.remove(&id);
    }
}

pub(crate) type Failure = (i64, String);

fn bad(message: impl Into<String>) -> Failure {
    (-32602, message.into())
}

/// The requests about the song itself, shared with the Web Remote.
pub(crate) fn control(method: &str, params: &Value, p: &mut Project) -> Result<Value, Failure> {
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
fn execute(
    server: &mut Server,
    call: &Call,
    p: &mut Project,
    s: &mut UiState,
) -> Result<Value, Failure> {
    let params = &call.params;
    match call.method.as_str() {
        "rpc.ping" => Ok(json!({"pong": true})),
        "rpc.hello" => Ok(json!({
            "app": "Pro Wave",
            "version": env!("CARGO_PKG_VERSION"),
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
fn hex(c: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn transport_json(p: &Project) -> Value {
    json!({
        "playing": p.playing,
        "recording": p.recording,
        "position_beats": p.position_beats,
        "cycle": {"on": p.cycle, "start_beats": p.cycle_start, "end_beats": p.cycle_end},
    })
}

pub(crate) fn tracks_json(p: &Project) -> Value {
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

fn meters_json(m: &Meters) -> Value {
    json!({
        "master": [m.master.0, m.master.1],
        "tracks": m.tracks.iter().map(|t| json!([t.0, t.1])).collect::<Vec<_>>(),
    })
}

fn state_json(p: &Project) -> Value {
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
fn track_of(p: &Project, v: &Value) -> Result<usize, Failure> {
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
fn set_track(p: &mut Project, params: &Value) -> Result<Value, Failure> {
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

/// The settings folder's file that tells a client the port and the token.
pub fn info_path() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("semaphore.json"))
}

/// The file that keeps the choice "Allow Control by Other Programs" for the next start.
fn choice_path() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("semaphore-on"))
}

/// Whether the interface is to start with the app: the user's saved choice, or
/// `PROWAVE_CONTROL=1`; `PROWAVE_NO_CONTROL=1` always says no.
pub fn wanted_at_start() -> bool {
    if std::env::var_os("PROWAVE_NO_CONTROL").is_some_and(|v| v == "1") {
        return false;
    }
    std::env::var_os("PROWAVE_CONTROL").is_some_and(|v| v == "1")
        || choice_path().is_some_and(|p| p.is_file())
}

/// Keeps the user's choice for the next start.
pub fn remember(on: bool) {
    let Some(path) = choice_path() else {
        return;
    };
    if on {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, "1");
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// The interface as the app holds it: running or not, following `UiState::control_on`.
#[derive(Default)]
pub struct Semaphore {
    server: Option<Server>,
}

impl Semaphore {
    /// Once per frame: starts or stops the server to match what the user chose, and runs what came
    /// in.
    pub fn tick(&mut self, ctx: &egui::Context, p: &mut Project, s: &mut UiState, meters: &Meters) {
        match (s.control_on, self.server.is_some()) {
            (true, false) => match Server::start(0, info_path()) {
                Ok(server) => {
                    tracing::info!("control interface on port {}", server.port());
                    self.server = Some(server);
                }
                Err(e) => {
                    tracing::warn!("the control interface could not start: {e}");
                    s.control_on = false;
                }
            },
            (false, true) => self.server = None,
            _ => {}
        }
        if let Some(server) = self.server.as_mut() {
            // Lets the client threads wake the window when a request comes in.
            let _ = server.wake.set(ctx.clone());
            server.pump(p, s, meters);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::model::TrackKind;

    struct Rig {
        server: Server,
        p: Project,
        s: UiState,
        reader: BufReader<TcpStream>,
    }

    fn project() -> Project {
        let mut p = Project::empty();
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_track(TrackKind::Audio);
        p.tracks[0].name = "Keys".into();
        p.tracks[1].name = "Vox".into();
        p
    }

    fn connect(server: &Server) -> BufReader<TcpStream> {
        let stream = TcpStream::connect(server.addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        BufReader::new(stream)
    }

    /// Sends a request and runs the app's frames until the answer comes.
    fn ask(r: &mut Rig, request: Value) -> Value {
        r.reader
            .get_mut()
            .write_all(format!("{request}\n").as_bytes())
            .unwrap();
        wait(r)
    }

    /// The next line from the server, with the frames run meanwhile.
    fn wait(r: &mut Rig) -> Value {
        let meters = Meters::default();
        for _ in 0..300 {
            r.server.pump(&mut r.p, &mut r.s, &meters);
            let mut line = String::new();
            match r.reader.read_line(&mut line) {
                Ok(0) => return Value::Null,
                Ok(_) => return serde_json::from_str(&line).unwrap(),
                Err(_) => continue,
            }
        }
        panic!("no answer");
    }

    fn rig() -> Rig {
        let server = Server::start(0, None).unwrap();
        let reader = connect(&server);
        let mut r = Rig {
            server,
            p: project(),
            s: UiState::new(),
            reader,
        };
        let token = r.server.token().to_string();
        let answer = ask(
            &mut r,
            json!({"id": 1, "method": "rpc.auth", "params": {"token": token}}),
        );
        assert_eq!(answer["result"]["authenticated"], true);
        r
    }

    #[test]
    fn it_listens_on_the_loopback_address_only_and_the_token_is_long_and_different_each_time() {
        let server = Server::start(0, None).unwrap();
        assert!(server.addr.ip().is_loopback());
        assert_eq!(server.token().len(), 32);
        let other = Server::start(0, None).unwrap();
        assert_ne!(server.token(), other.token());
    }

    #[test]
    fn a_client_without_the_token_is_refused_and_let_go() {
        let server = Server::start(0, None).unwrap();
        let mut reader = connect(&server);
        reader
            .get_mut()
            .write_all(b"{\"id\":1,\"method\":\"state.get\"}\n")
            .unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["error"]["code"], 401);
        line.clear();
        assert_eq!(
            reader.read_line(&mut line).unwrap(),
            0,
            "the connection ends"
        );
        // A wrong token is the same.
        let mut again = connect(&server);
        again
            .get_mut()
            .write_all(b"{\"id\":2,\"method\":\"rpc.auth\",\"params\":{\"token\":\"nope\"}}\n")
            .unwrap();
        line.clear();
        again.read_line(&mut line).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&line).unwrap()["error"]["code"],
            401
        );
    }

    #[test]
    fn hello_methods_and_state_describe_the_app_and_the_project() {
        let mut r = rig();
        let hello = ask(&mut r, json!({"id": 2, "method": "rpc.hello"}));
        assert_eq!(hello["result"]["protocol"], PROTOCOL);
        let methods = ask(&mut r, json!({"id": 3, "method": "rpc.methods"}));
        assert!(methods["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m == "track.set"));
        let state = ask(&mut r, json!({"id": 4, "method": "state.get"}));
        let tracks = state["result"]["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0]["name"], "Keys");
        assert_eq!(tracks[1]["number"], 2);
        assert!(tracks[0]["color"].as_str().unwrap().starts_with('#'));
        assert_eq!(state["result"]["transport"]["playing"], false);
        assert_eq!(state["id"], 4, "the answer carries the request's id");
        let none = ask(&mut r, json!({"id": 5, "method": "no.such"}));
        assert_eq!(none["error"]["code"], -32601);
    }

    #[test]
    fn transport_and_tracks_are_driven_through_the_same_project_the_menus_use() {
        let mut r = rig();
        ask(&mut r, json!({"id": 2, "method": "transport.play"}));
        assert!(r.p.playing);
        let at = ask(
            &mut r,
            json!({"id": 3, "method": "transport.locate", "params": {"bar": 3}}),
        );
        assert_eq!(r.p.position_beats, 8.0);
        assert_eq!(at["result"]["position_beats"], 8.0);
        ask(&mut r, json!({"id": 4, "method": "transport.stop"}));
        assert!(!r.p.playing);
        let set = ask(
            &mut r,
            json!({"id": 5, "method": "track.set",
                   "params": {"track": "Vox", "volume_db": -6.5, "pan": 0.25, "mute": true}}),
        );
        assert_eq!(set["result"]["volume_db"], -6.5);
        assert_eq!(
            (
                r.p.tracks[1].volume_db,
                r.p.tracks[1].pan,
                r.p.tracks[1].mute
            ),
            (-6.5, 0.25, true)
        );
        assert_eq!(
            r.p.tracks[0].volume_db,
            Project::empty().tracks[0]
                .volume_db
                .min(r.p.tracks[0].volume_db)
        );
        // By number too; nothing changes when one value is wrong.
        let wrong = ask(
            &mut r,
            json!({"id": 6, "method": "track.set",
                   "params": {"track": 1, "volume_db": 3.0, "pan": 7.0}}),
        );
        assert_eq!(wrong["error"]["code"], -32602);
        assert_ne!(r.p.tracks[0].volume_db, 3.0);
        let missing = ask(
            &mut r,
            json!({"id": 7, "method": "track.set", "params": {"track": 9}}),
        );
        assert_eq!(missing["error"]["code"], -32602);
    }

    #[test]
    fn menu_invoke_runs_entries_that_need_nobody_and_refuses_windows_and_files() {
        let mut r = rig();
        let ok = ask(
            &mut r,
            json!({"id": 2, "method": "menu.invoke", "params": {"label": "Go to Beginning"}}),
        );
        assert_eq!(ok["result"]["invoked"], "Go to Beginning");
        let window = ask(
            &mut r,
            json!({"id": 3, "method": "menu.invoke", "params": {"label": "Go to Position…"}}),
        );
        assert_eq!(window["error"]["code"], -32001);
        let file = ask(
            &mut r,
            json!({"id": 4, "method": "menu.invoke", "params": {"label": "Save"}}),
        );
        assert_eq!(file["error"]["code"], -32001);
        let unknown = ask(
            &mut r,
            json!({"id": 5, "method": "menu.invoke", "params": {"label": "Nope"}}),
        );
        assert_eq!(unknown["error"]["code"], -32602);
    }

    #[test]
    fn a_subscribed_client_is_sent_events_when_things_change_and_only_those_it_asked_for() {
        let mut r = rig();
        let sub = ask(
            &mut r,
            json!({"id": 2, "method": "events.subscribe", "params": {"topics": ["transport"]}}),
        );
        assert_eq!(sub["result"]["topics"], json!(["transport"]));
        // The current transport comes at once.
        let first = wait(&mut r);
        assert_eq!(first["event"], "transport");
        assert_eq!(first["data"]["playing"], false);
        r.p.playing = true;
        std::thread::sleep(EVENT_EVERY + Duration::from_millis(10));
        let next = wait(&mut r);
        assert_eq!(next["event"], "transport");
        assert_eq!(next["data"]["playing"], true);
        // A track change is not sent: tracks were not asked for.
        r.p.tracks[0].mute = true;
        std::thread::sleep(EVENT_EVERY + Duration::from_millis(10));
        let meters = Meters::default();
        for _ in 0..5 {
            r.server.pump(&mut r.p, &mut r.s, &meters);
        }
        let mut line = String::new();
        assert!(
            r.reader.read_line(&mut line).is_err(),
            "nothing more: {line}"
        );
        let bad = ask(
            &mut r,
            json!({"id": 3, "method": "events.subscribe", "params": {"topics": ["nope"]}}),
        );
        assert_eq!(bad["error"]["code"], -32602);
        let gone = ask(
            &mut r,
            json!({"id": 4, "method": "events.unsubscribe", "params": {"topics": ["transport"]}}),
        );
        assert_eq!(gone["result"]["topics"], json!([]));
    }

    #[test]
    fn the_answer_to_a_subscribe_always_comes_before_the_first_event() {
        // The first event is due the moment a client subscribes. It must never overtake the
        // answer, however busy the machine is: keep it busy, and ask many times.
        let stop = Arc::new(AtomicBool::new(false));
        let busy: Vec<_> = (0..4)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        std::hint::spin_loop();
                    }
                })
            })
            .collect();
        for round in 0..40 {
            let mut r = rig();
            let sub = ask(
                &mut r,
                json!({"id": round, "method": "events.subscribe", "params": {"topics": ["transport"]}}),
            );
            assert_eq!(sub["id"], round, "round {round}: {sub}");
            assert_eq!(
                sub["result"]["topics"],
                json!(["transport"]),
                "round {round}"
            );
            let first = wait(&mut r);
            assert_eq!(first["event"], "transport", "round {round}: {first}");
        }
        stop.store(true, Ordering::Relaxed);
        for t in busy {
            let _ = t.join();
        }
    }

    #[test]
    fn a_line_that_is_too_long_ends_the_connection_and_junk_is_an_error() {
        let mut r = rig();
        let junk = ask(&mut r, json!("not a request"));
        assert_eq!(junk["error"]["code"], -32600);
        r.reader.get_mut().write_all(b"this is not json\n").unwrap();
        assert_eq!(wait(&mut r)["error"]["code"], -32700);
        let long = vec![b'a'; MAX_LINE + 10];
        let _ = r.reader.get_mut().write_all(&long);
        let _ = r.reader.get_mut().write_all(b"\n");
        assert_eq!(wait(&mut r), Value::Null, "the server let go");
    }

    #[test]
    fn the_info_file_holds_the_port_and_the_token_and_goes_when_the_server_does() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("semaphore.json");
        let server = Server::start(0, Some(path.clone())).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["port"], server.port());
        assert_eq!(v["token"], server.token());
        assert_eq!(v["protocol"], PROTOCOL);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "the user alone");
        }
        drop(server);
        assert!(!path.exists());
    }
}
