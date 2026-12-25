//! Tests of the control server: the protocol, who it lets in, and what it drives.

use super::*;
use crate::model::TrackKind;

struct Rig {
    server: Server,
    p: Project,
    s: ViewState,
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

/// A client read without running the app's frames: the server's own threads answer it, however
/// long a busy machine takes.
fn patient(server: &Server) -> BufReader<TcpStream> {
    let reader = connect(server);
    reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    reader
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
        s: ViewState::new(),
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
    let mut reader = patient(&server);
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
    let mut again = patient(&server);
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
