#![allow(clippy::unwrap_used)]
//! The server over real sockets on the loopback address.
use super::*;
use std::io::{BufRead, Read};

fn server() -> Server {
    Server::start("127.0.0.1".parse().unwrap(), 0, Arc::new(|| {})).unwrap()
}

fn connect(s: &Server) -> TcpStream {
    let stream = TcpStream::connect(s.addr()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

fn get(s: &Server, path: &str, host: &str, extra: &str) -> String {
    let mut c = connect(s);
    write!(c, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{extra}\r\n").unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    out
}

/// A WebSocket device: the handshake done, ready to send frames.
fn device(s: &Server) -> BufReader<TcpStream> {
    let mut c = connect(s);
    let host = s.addr();
    write!(
        c,
        "GET /ws HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Origin: http://{host}\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    )
    .unwrap();
    let mut r = BufReader::new(c);
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    assert!(line.starts_with("HTTP/1.1 101"), "{line}");
    while line != "\r\n" {
        line.clear();
        r.read_line(&mut line).unwrap();
    }
    r
}

fn send(r: &mut BufReader<TcpStream>, text: &str) {
    let mut frame = vec![0x81u8];
    if text.len() < 126 {
        frame.push(0x80 | text.len() as u8);
    } else {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(text.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(&[0, 0, 0, 0]);
    frame.extend_from_slice(text.as_bytes());
    r.get_mut().write_all(&frame).unwrap();
}

/// The next text message, or `None` when the server closes.
fn receive(r: &mut BufReader<TcpStream>) -> Option<Value> {
    let mut head = [0u8; 2];
    r.read_exact(&mut head).ok()?;
    let len = match head[1] {
        126 => {
            let mut b = [0u8; 2];
            r.read_exact(&mut b).ok()?;
            usize::from(u16::from_be_bytes(b))
        }
        n => usize::from(n),
    };
    let mut payload = vec![0; len];
    r.read_exact(&mut payload).ok()?;
    (head[0] & 0x0F == 1).then(|| serde_json::from_slice(&payload).unwrap())
}

fn paired(s: &Server) -> BufReader<TcpStream> {
    let mut d = device(s);
    send(&mut d, &json!({"pair": s.code()}).to_string());
    assert_eq!(receive(&mut d).unwrap()["type"], "paired");
    d
}

fn wait_request(s: &Server) -> Request {
    for _ in 0..500 {
        if let Some(r) = s.next_request() {
            return r;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no request");
}

#[test]
fn it_refuses_to_listen_outside_the_local_network() {
    for far in ["0.0.0.0", "8.8.8.8"] {
        let started = Server::start(far.parse().unwrap(), 0, Arc::new(|| {}));
        assert!(started.is_err(), "{far}");
    }
}

#[test]
fn it_serves_the_page_to_its_own_host_name_only() {
    let s = server();
    let host = s.addr().to_string();
    let page = get(&s, "/", &host, "");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("Content-Security-Policy: default-src 'none'"));
    assert!(page.contains("remote.js"));
    assert!(get(&s, "/remote.js", &host, "").starts_with("HTTP/1.1 200"));
    assert!(get(&s, "/remote.css", &host, "").starts_with("HTTP/1.1 200"));
    s.set_strings(r#"{"play":"Lecture"}"#.to_string());
    assert!(get(&s, "/strings.json", &host, "").ends_with(r#"{"play":"Lecture"}"#));
    let local = format!("localhost:{}", s.addr().port());
    assert!(get(&s, "/", &local, "").starts_with("HTTP/1.1 200"));
    assert!(get(&s, "/", "evil.example:80", "").starts_with("HTTP/1.1 403"));
    assert!(get(&s, "/../Cargo.toml", &host, "").starts_with("HTTP/1.1 404"));
    let other_origin =
        "Upgrade: websocket\r\nSec-WebSocket-Key: abc\r\nOrigin: http://evil.example\r\n";
    assert!(get(&s, "/ws", &host, other_origin).starts_with("HTTP/1.1 403"));
    assert!(get(&s, "/ws", &host, "").starts_with("HTTP/1.1 400"));
}

#[test]
fn nothing_is_read_from_a_device_before_the_code() {
    let s = server();
    let mut d = device(&s);
    send(&mut d, r#"{"id":1,"method":"transport.play"}"#);
    let refused = receive(&mut d).unwrap();
    assert_eq!(refused["type"], "refused");
    assert_eq!(refused["reason"], "code_needed");
    assert!(s.next_request().is_none());
    let mut d = device(&s);
    send(&mut d, r#"{"pair":"not the code"}"#);
    assert_eq!(receive(&mut d).unwrap()["reason"], "wrong_code");
    assert_eq!(s.clients(), 0);
}

#[test]
fn wrong_codes_close_pairing_and_change_the_code() {
    let s = server();
    let first = s.code();
    for _ in 0..MAX_FAILURES {
        let mut d = device(&s);
        send(&mut d, r#"{"pair":"x"}"#);
        assert_eq!(receive(&mut d).unwrap()["reason"], "wrong_code");
    }
    assert_ne!(s.code(), first);
    let mut d = device(&s);
    send(&mut d, &json!({"pair": s.code()}).to_string());
    assert_eq!(receive(&mut d).unwrap()["reason"], "locked");
}

#[test]
fn a_paired_device_calls_allowed_methods_and_gets_answers_and_news() {
    let s = server();
    let mut d = paired(&s);
    assert_eq!((s.clients(), s.joined()), (1, 1));
    send(
        &mut d,
        r#"{"id":7,"method":"track.set","params":{"track":1,"mute":true}}"#,
    );
    let request = wait_request(&s);
    assert_eq!(
        (request.method, request.params["mute"].as_bool()),
        ("track.set", Some(true))
    );
    s.reply(request.client, &request.id, Ok(json!({"done": true})));
    let reply = receive(&mut d).unwrap();
    assert_eq!(
        (reply["id"].as_u64(), reply["result"]["done"].as_bool()),
        (Some(7), Some(true))
    );
    // What the application does not offer to the network never reaches it.
    for method in ["menu.invoke", "rpc.auth", "file.open"] {
        send(&mut d, &json!({"id": 8, "method": method}).to_string());
        assert_eq!(receive(&mut d).unwrap()["error"], "no such method");
    }
    assert!(s.next_request().is_none());
    s.broadcast(r#"{"type":"state"}"#);
    assert_eq!(receive(&mut d).unwrap()["type"], "state");
    // Broken input ends the connection.
    send(&mut d, "not json");
    assert!(receive(&mut d).is_none());
}

#[test]
fn at_most_four_devices_and_dropping_the_server_closes_them() {
    let s = server();
    let mut devices: Vec<_> = (0..MAX_CLIENTS).map(|_| paired(&s)).collect();
    let mut more = device(&s);
    send(&mut more, &json!({"pair": s.code()}).to_string());
    assert_eq!(receive(&mut more).unwrap()["reason"], "full");
    let addr = s.addr();
    drop(s);
    for d in &mut devices {
        assert!(receive(d).is_none());
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err());
}
