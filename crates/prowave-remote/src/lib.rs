//! The Web Remote's server: it gives a phone or tablet on the local network a page with the
//! transport and the mixer, and talks to it over a WebSocket.
//!
//! What it promises:
//! - Nothing listens until [`Server::start`] is called (the app calls it only when the user
//!   turns the remote on), and dropping the [`Server`] closes every connection.
//! - It binds one address of the local network (or the loopback address) and answers only
//!   peers of a local network ([`is_local`]).
//! - A device must give the six-digit pairing code ([`Server::code`]) before anything else is
//!   read from it; wrong codes change the code and close pairing for a while.
//! - Every byte from the network is untrusted: heads and messages are bounded, only the
//!   methods of [`METHODS`] reach the application, and the application checks their values.
//!
//! There is no encryption: someone who can read the local network's traffic can read the code.
//! Use it on a network you trust.
//!
//! The application takes [`Request`]s with [`Server::next_request`] and answers with
//! [`Server::reply`]; none of these calls blocks.
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod http;
mod net;
mod pairing;
mod sha1;
mod ws;

pub use net::{is_local, lan_address};
pub use pairing::{LOCKOUT, MAX_FAILURES};

use pairing::{Attempt, Pairing};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufReader, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The methods a paired device may call.
pub const METHODS: [&str; 15] = [
    "state.get",
    "transport.play",
    "transport.stop",
    "transport.record",
    "transport.locate",
    "transport.cycle",
    "track.set",
    "track.arm",
    "send.set",
    "send.add",
    "send.remove",
    "plugins.get",
    "plugin.bypass",
    "plugin.set",
    "master.set",
];

const PAGE: &[u8] = include_bytes!("../page/remote.html");
const SCRIPT: &[u8] = include_bytes!("../page/remote.js");
const STYLE: &[u8] = include_bytes!("../page/remote.css");

/// Connections at once (pages being loaded and devices waiting to pair included).
const MAX_CONNECTIONS: usize = 16;
/// Paired devices at once.
pub const MAX_CLIENTS: usize = 4;
/// Messages a device may send in one second.
const MESSAGES_PER_SECOND: u32 = 200;
/// Messages waiting for a device that reads slowly, before it is let go.
const OUTBOX: usize = 64;
/// Requests waiting for the application.
const INBOX: usize = 256;
/// How long a page load or a handshake may take.
const HEAD_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a person has to type the code.
const PAIR_TIMEOUT: Duration = Duration::from_secs(120);
/// A paired device that sends nothing for this long is gone (the page pings every 20 s).
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// A paired device's request.
#[derive(Debug)]
pub struct Request {
    pub client: u64,
    pub id: Value,
    /// One of [`METHODS`].
    pub method: &'static str,
    pub params: Value,
}

/// Called (from a connection's thread) when a request waits or a device joins or leaves.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

struct Client {
    outbox: SyncSender<(u8, Vec<u8>)>,
    stream: TcpStream,
}

struct Shared {
    stop: AtomicBool,
    pairing: Mutex<Pairing>,
    clients: Mutex<HashMap<u64, Client>>,
    /// The page's texts in the app's language (served as `strings.json`).
    strings: Mutex<String>,
    connections: AtomicUsize,
    ids: AtomicU64,
    /// Devices paired since the start, so the application can tell that one is new.
    joined: AtomicU64,
    wake: Wake,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The running server.
pub struct Server {
    addr: SocketAddr,
    shared: Arc<Shared>,
    requests: Receiver<Request>,
}

impl Server {
    /// Listens on `bind` (a local-network or loopback address) and `port`, or any free port if
    /// that one is taken.
    pub fn start(bind: IpAddr, port: u16, wake: Wake) -> io::Result<Self> {
        if !is_local(bind) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the remote listens on the local network only",
            ));
        }
        let listener = TcpListener::bind((bind, port)).or_else(|_| TcpListener::bind((bind, 0)))?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            pairing: Mutex::new(Pairing::new()?),
            clients: Mutex::new(HashMap::new()),
            strings: Mutex::new("{}".to_string()),
            connections: AtomicUsize::new(0),
            ids: AtomicU64::new(1),
            joined: AtomicU64::new(0),
            wake,
        });
        let (tx, requests) = sync_channel(INBOX);
        let accept = shared.clone();
        std::thread::Builder::new()
            .name("remote-accept".into())
            .spawn(move || accept_loop(&listener, addr, &accept, &tx))?;
        Ok(Self {
            addr,
            shared,
            requests,
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// What to type in the device's browser.
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// The code a device must give now.
    pub fn code(&self) -> String {
        lock(&self.shared.pairing).code().to_string()
    }

    /// Sets the page's texts: a JSON object from the page's text keys to their translations.
    /// Missing ones show in English.
    pub fn set_strings(&self, json: String) {
        *lock(&self.shared.strings) = json;
    }

    /// Paired devices connected now.
    pub fn clients(&self) -> usize {
        lock(&self.shared.clients).len()
    }

    /// Devices paired since the start: it grows when one joins.
    pub fn joined(&self) -> u64 {
        self.shared.joined.load(Ordering::Acquire)
    }

    pub fn next_request(&self) -> Option<Request> {
        self.requests.try_recv().ok()
    }

    /// Answers a request. A device that no longer reads is let go.
    pub fn reply(&self, client: u64, id: &Value, result: Result<Value, String>) {
        let message = match result {
            Ok(result) => json!({"type": "reply", "id": id, "result": result}),
            Err(error) => json!({"type": "reply", "id": id, "error": error}),
        };
        let mut clients = lock(&self.shared.clients);
        if let Some(c) = clients.get(&client) {
            if !push(c, &message.to_string()) {
                clients.remove(&client);
            }
        }
    }

    /// Sends a message to every paired device.
    pub fn broadcast(&self, message: &str) {
        lock(&self.shared.clients).retain(|_, c| push(c, message));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        // Wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        let mut clients = lock(&self.shared.clients);
        for c in clients.values() {
            let _ = c.stream.shutdown(Shutdown::Both);
        }
        clients.clear();
    }
}

/// Queues a text for a device without waiting; `false` means it is not keeping up.
fn push(c: &Client, message: &str) -> bool {
    let sent = c.outbox.try_send((1, message.as_bytes().to_vec()));
    if matches!(sent, Err(TrySendError::Full(_))) {
        let _ = c.stream.shutdown(Shutdown::Both);
    }
    sent.is_ok()
}

fn accept_loop(
    listener: &TcpListener,
    addr: SocketAddr,
    shared: &Arc<Shared>,
    requests: &SyncSender<Request>,
) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let Ok(stream) = stream else {
            // Out of file handles, most likely: do not spin.
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if !stream.peer_addr().is_ok_and(|p| is_local(p.ip())) {
            continue;
        }
        if shared.connections.load(Ordering::Acquire) >= MAX_CONNECTIONS {
            continue;
        }
        shared.connections.fetch_add(1, Ordering::AcqRel);
        let (worker, requests) = (shared.clone(), requests.clone());
        let spawned = std::thread::Builder::new()
            .name("remote-client".into())
            .spawn(move || {
                let _ = serve(stream, addr, &worker, &requests);
                worker.connections.fetch_sub(1, Ordering::AcqRel);
                (worker.wake)();
            });
        if spawned.is_err() {
            shared.connections.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// Whether the `Host` of a request names this server: a page of another site that was made to
/// resolve to this address (DNS rebinding) names that site.
fn host_is_ours(host: &str, addr: SocketAddr) -> bool {
    host == addr.to_string()
        || (addr.ip().is_loopback() && host == format!("localhost:{}", addr.port()))
}

fn serve(
    stream: TcpStream,
    addr: SocketAddr,
    shared: &Arc<Shared>,
    requests: &SyncSender<Request>,
) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(HEAD_TIMEOUT))?;
    stream.set_write_timeout(Some(HEAD_TIMEOUT))?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let head = http::read_request(&mut reader)?;
    let plain = "text/plain; charset=utf-8";
    let host = head.header("host").unwrap_or_default().to_string();
    if !host_is_ours(&host, addr) {
        return http::respond(&mut writer, "403 Forbidden", plain, b"unknown host");
    }
    match head.path.as_str() {
        "/" | "/index.html" => {
            http::respond(&mut writer, "200 OK", "text/html; charset=utf-8", PAGE)
        }
        "/remote.js" => http::respond(
            &mut writer,
            "200 OK",
            "text/javascript; charset=utf-8",
            SCRIPT,
        ),
        "/remote.css" => http::respond(&mut writer, "200 OK", "text/css; charset=utf-8", STYLE),
        "/ws" => {
            let upgrade = head
                .header("upgrade")
                .is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
            let origin_ok = head
                .header("origin")
                .is_none_or(|o| o == format!("http://{host}"));
            let Some(key) = head.header("sec-websocket-key").filter(|_| upgrade) else {
                return http::respond(&mut writer, "400 Bad Request", plain, b"not a websocket");
            };
            if !origin_ok {
                return http::respond(&mut writer, "403 Forbidden", plain, b"unknown origin");
            }
            write!(
                writer,
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Accept: {}\r\n\r\n",
                ws::accept_key(key)
            )?;
            session(reader, writer, shared, requests)
        }
        "/strings.json" => {
            let strings = lock(&shared.strings).clone();
            http::respond(
                &mut writer,
                "200 OK",
                "application/json",
                strings.as_bytes(),
            )
        }
        _ => http::respond(&mut writer, "404 Not Found", plain, b"not found"),
    }
}

/// Says why a device is turned away, and closes.
fn refuse(writer: &mut TcpStream, reason: &str) -> io::Result<()> {
    let message = json!({"type": "refused", "reason": reason}).to_string();
    ws::write_frame(writer, 0x1, message.as_bytes())?;
    ws::write_frame(writer, 0x8, &[])
}

/// One device over its WebSocket: the code first, then requests.
fn session(
    mut reader: BufReader<TcpStream>,
    mut writer: TcpStream,
    shared: &Arc<Shared>,
    requests: &SyncSender<Request>,
) -> io::Result<()> {
    reader.get_ref().set_read_timeout(Some(PAIR_TIMEOUT))?;
    let ws::Frame::Text(first) = ws::read_frame(&mut reader)? else {
        return Ok(());
    };
    let typed = serde_json::from_str::<Value>(&first)
        .ok()
        .and_then(|v| v.get("pair").and_then(Value::as_str).map(str::to_string));
    let Some(typed) = typed else {
        return refuse(&mut writer, "code_needed");
    };
    let attempt = lock(&shared.pairing).attempt(&typed, Instant::now());
    match attempt {
        Attempt::Paired => {}
        Attempt::Wrong => {
            (shared.wake)();
            std::thread::sleep(Duration::from_millis(500));
            return refuse(&mut writer, "wrong_code");
        }
        Attempt::LockedOut => return refuse(&mut writer, "locked"),
    }
    let id = shared.ids.fetch_add(1, Ordering::Relaxed);
    let (outbox, out) = sync_channel::<(u8, Vec<u8>)>(OUTBOX);
    {
        let mut clients = lock(&shared.clients);
        if clients.len() >= MAX_CLIENTS || shared.stop.load(Ordering::Acquire) {
            drop(clients);
            return refuse(&mut writer, "full");
        }
        clients.insert(
            id,
            Client {
                outbox: outbox.clone(),
                stream: writer.try_clone()?,
            },
        );
    }
    let _ = outbox.try_send((0x1, json!({"type": "paired"}).to_string().into_bytes()));
    let mut sink = writer.try_clone()?;
    // Everything the device receives goes through this one thread, so frames never mix.
    let sending = std::thread::Builder::new()
        .name("remote-send".into())
        .spawn(move || {
            while let Ok((opcode, payload)) = out.recv() {
                if ws::write_frame(&mut sink, opcode, &payload).is_err() {
                    break;
                }
            }
            let _ = sink.shutdown(Shutdown::Both);
        });
    shared.joined.fetch_add(1, Ordering::AcqRel);
    (shared.wake)();
    let result = if sending.is_ok() {
        listen(&mut reader, id, &outbox, shared, requests)
    } else {
        Ok(())
    };
    lock(&shared.clients).remove(&id);
    let _ = writer.shutdown(Shutdown::Both);
    result
}

fn listen(
    reader: &mut BufReader<TcpStream>,
    id: u64,
    outbox: &SyncSender<(u8, Vec<u8>)>,
    shared: &Arc<Shared>,
    requests: &SyncSender<Request>,
) -> io::Result<()> {
    reader.get_ref().set_read_timeout(Some(IDLE_TIMEOUT))?;
    let (mut second, mut count) = (Instant::now(), 0u32);
    loop {
        let frame = ws::read_frame(reader)?;
        if second.elapsed() >= Duration::from_secs(1) {
            (second, count) = (Instant::now(), 0);
        }
        count += 1;
        if count > MESSAGES_PER_SECOND {
            return Ok(());
        }
        let text = match frame {
            ws::Frame::Text(text) => text,
            ws::Frame::Ping(payload) => {
                let _ = outbox.try_send((0xA, payload));
                continue;
            }
            ws::Frame::Pong => continue,
            ws::Frame::Close => return Ok(()),
        };
        let Ok(message) = serde_json::from_str::<Value>(&text) else {
            return Ok(());
        };
        let name = message.get("method").and_then(Value::as_str);
        if name == Some("ping") {
            continue;
        }
        let call = message.get("id").cloned().unwrap_or(Value::Null);
        // The id is sent back: a number or nothing, never a blob to echo.
        let call = if call.is_u64() { call } else { Value::Null };
        let error = match METHODS.iter().copied().find(|m| Some(*m) == name) {
            None => Some("no such method"),
            Some(method) => {
                let request = Request {
                    client: id,
                    id: call.clone(),
                    method,
                    params: message.get("params").cloned().unwrap_or(Value::Null),
                };
                match requests.try_send(request) {
                    Ok(()) => {
                        (shared.wake)();
                        None
                    }
                    Err(_) => Some("busy"),
                }
            }
        };
        if let Some(error) = error {
            let reply = json!({"type": "reply", "id": call, "error": error}).to_string();
            let _ = outbox.try_send((0x1, reply.into_bytes()));
        }
    }
}

#[cfg(test)]
mod tests;
