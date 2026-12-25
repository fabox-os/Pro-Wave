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
use crate::ViewState;
use std::path::PathBuf;

pub use crate::model::Project;
use crate::waker::Waker;
use serde_json::json;
use serde_json::Map;
use serde_json::Value;
use std::collections::HashMap;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Duration;
use std::time::Instant;

mod control;
use control::*;
pub use control::{control, tracks_json};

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

/// The version of the protocol: it changes when something that works stops working.
pub const PROTOCOL: u32 = 1;

/// The longest request line, in bytes.
pub const MAX_LINE: usize = 64 * 1024;

/// Clients at once.
const MAX_CLIENTS: usize = 8;

/// Requests run in one frame.
const MAX_CALLS_PER_FRAME: usize = 32;

/// The shortest time between two events of one topic (20 a second).
pub const EVENT_EVERY: Duration = Duration::from_millis(50);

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
type Wake = Arc<OnceLock<Waker>>;

/// The running interface.
pub struct Server {
    pub addr: SocketAddr,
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
    /// The program's version, for `rpc.hello`.
    app_version: &'static str,
}

/// A token nobody can guess: 128 bits from the system's random keys.
fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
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
            app_version: "",
        })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Once per frame: runs the requests that came in, then sends the events that are due.
    pub fn pump(&mut self, p: &mut Project, s: &mut ViewState, meters: &Meters) {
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
                        if let Some(waker) = wake.get() {
                            waker.wake();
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

pub type Failure = (i64, String);

/// The settings folder's file that tells a client the port and the token.
pub fn info_path() -> Option<PathBuf> {
    crate::recent_files::config_dir().map(|d| d.join("semaphore.json"))
}

/// The interface as the app holds it: running or not, following `ViewState::control_on`.
pub struct Semaphore {
    server: Option<Server>,
    app_version: &'static str,
}

impl Semaphore {
    /// The interface of the program of this version, which `rpc.hello` answers with.
    pub fn new(app_version: &'static str) -> Self {
        Self {
            server: None,
            app_version,
        }
    }

    /// Once per frame: starts or stops the server to match what the user chose, and runs what came
    /// in.
    pub fn tick(&mut self, waker: &Waker, p: &mut Project, s: &mut ViewState, meters: &Meters) {
        match (s.control_on, self.server.is_some()) {
            (true, false) => match Server::start(0, info_path()) {
                Ok(mut server) => {
                    server.app_version = self.app_version;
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
            let _ = server.wake.set(waker.clone());
            server.pump(p, s, meters);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
