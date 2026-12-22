//! Signalman: a command-line client for Semaphore, the Pro Wave control protocol
//! (`docs/SEMAPHORE.md`).
//!
//! It reads the port and the token the running app wrote to `semaphore.json` in its settings
//! folder, connects to `127.0.0.1`, sends `rpc.auth`, and then makes one request (or, for
//! `watch`, keeps listening for events). It is its own program: it talks the documented
//! protocol and shares no code with the app.
use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long to wait for the app to accept a connection.
const CONNECT_WITHIN: Duration = Duration::from_secs(2);
/// How long to wait for an answer (the app answers within 5 seconds, or says so).
const ANSWER_WITHIN: Duration = Duration::from_secs(8);

/// Where the running app is listening, and the token to prove who is asking.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub port: u16,
    pub token: String,
}

/// The app's settings folder: `%APPDATA%\prowave` on Windows, `~/Library/Application
/// Support/prowave` on macOS, `$XDG_CONFIG_HOME/prowave` or `~/.config/prowave` elsewhere.
/// `var` reads an environment variable (empty ones count as unset).
pub fn settings_dir(
    var: impl Fn(&str) -> Option<OsString>,
    windows: bool,
    macos: bool,
) -> Option<PathBuf> {
    let get = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if windows {
        get("APPDATA")?
    } else if macos {
        get("HOME")?.join("Library").join("Application Support")
    } else {
        get("XDG_CONFIG_HOME").or_else(|| get("HOME").map(|h| h.join(".config")))?
    };
    Some(base.join("prowave"))
}

/// `semaphore.json` in the settings folder of this computer.
pub fn default_info_path() -> Option<PathBuf> {
    settings_dir(
        |n| std::env::var_os(n),
        cfg!(windows),
        cfg!(target_os = "macos"),
    )
    .map(|d| d.join("semaphore.json"))
}

/// Reads the port and token from the file the app wrote.
pub fn read_info(path: &Path) -> Result<Info, String> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "cannot read {}: {e}. Is Pro Wave running with Help > Allow Control by Other Programs on?",
            path.display()
        )
    })?;
    let v: Value =
        serde_json::from_str(&text).map_err(|e| format!("{} is not JSON: {e}", path.display()))?;
    let port = v
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .ok_or_else(|| format!("{} has no port", path.display()))?;
    let token = v
        .get("token")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{} has no token", path.display()))?
        .to_string();
    Ok(Info { port, token })
}

/// An error answer from the app.
#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (code {})", self.message, self.code)
    }
}

/// Why a call did not give a result.
#[derive(Debug, PartialEq)]
pub enum CallError {
    /// The app answered with an error.
    Rpc(RpcError),
    /// The connection failed or the answer was not understood.
    Connection(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rpc(e) => write!(f, "{e}"),
            Self::Connection(e) => write!(f, "{e}"),
        }
    }
}

/// A connection that has authenticated.
pub struct Client {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next_id: u64,
}

impl Client {
    /// Connects to the app on the loopback address and sends the token.
    pub fn connect(info: &Info) -> Result<Self, CallError> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, info.port));
        let stream = TcpStream::connect_timeout(&addr, CONNECT_WITHIN).map_err(|e| {
            CallError::Connection(format!(
                "cannot connect to Pro Wave on port {}: {e} (the app is not running, or semaphore.json is old)",
                info.port
            ))
        })?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(ANSWER_WITHIN));
        let writer = stream
            .try_clone()
            .map_err(|e| CallError::Connection(e.to_string()))?;
        let mut client = Self {
            reader: BufReader::new(stream),
            writer,
            next_id: 1,
        };
        client.call("rpc.auth", json!({"token": info.token}))?;
        Ok(client)
    }

    /// Makes one request and waits for its answer; events that arrive meanwhile are skipped.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, CallError> {
        let id = self.next_id;
        self.next_id += 1;
        let line = json!({"id": id, "method": method, "params": params});
        self.writer
            .write_all(format!("{line}\n").as_bytes())
            .map_err(|e| CallError::Connection(format!("cannot send: {e}")))?;
        loop {
            let v = self.read_value()?;
            if v.get("event").is_some() && v.get("id").is_none() {
                continue;
            }
            if v.get("id") != Some(&json!(id)) {
                continue;
            }
            return match (v.get("result"), v.get("error")) {
                (Some(result), _) => Ok(result.clone()),
                (None, Some(e)) => Err(CallError::Rpc(RpcError {
                    code: e.get("code").and_then(Value::as_i64).unwrap_or(0),
                    message: e
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("no message")
                        .to_string(),
                })),
                _ => Err(CallError::Connection(format!("not an answer: {v}"))),
            };
        }
    }

    /// The next line from the app, as JSON.
    fn read_value(&mut self) -> Result<Value, CallError> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => Err(CallError::Connection(
                "Pro Wave closed the connection".into(),
            )),
            Ok(_) => serde_json::from_str(&line)
                .map_err(|e| CallError::Connection(format!("cannot read the answer: {e}"))),
            Err(e) => Err(CallError::Connection(format!("no answer: {e}"))),
        }
    }

    /// Waits for the next pushed event with no time limit (for `watch`): its topic and data.
    pub fn next_event(&mut self) -> Result<(String, Value), CallError> {
        let _ = self.reader.get_ref().set_read_timeout(None);
        loop {
            let v = self.read_value()?;
            if let Some(topic) = v.get("event").and_then(Value::as_str) {
                return Ok((
                    topic.to_string(),
                    v.get("data").cloned().unwrap_or(Value::Null),
                ));
            }
        }
    }
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub enum Command {
    /// One request.
    Call {
        method: String,
        params: Value,
    },
    /// Subscribe to these topics and print events until stopped.
    Watch(Vec<String>),
    Help,
}

/// What came before the command: where to connect and how to print.
#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub info: Option<PathBuf>,
    pub port: Option<u16>,
    pub token: Option<String>,
    pub compact: bool,
}

pub const USAGE: &str = "\
signalman: control a running Pro Wave from the command line (Semaphore, docs/SEMAPHORE.md)

Usage: signalman [options] <command>

Commands:
  ping                       check the connection
  hello                      the app, its version, the protocol and the event topics
  methods                    the methods the app understands
  state                      the project: tempo, transport, tracks, markers
  play | stop                start or stop the transport
  locate --beat N | --bar N  move the playhead (beats from 0, or bars from 1)
  track <number|name> [--volume dB] [--pan -1..1] [--mute|--unmute] [--solo|--unsolo]
  menu <label>               choose a menu entry that needs nobody at the window
  watch [topic ...]          print events until stopped (transport, tracks, meters;
                             all of them when none is given)
  call <method> [json]       any method, with its parameters as a JSON object

Options (before the command):
  --info FILE    the semaphore.json to read (default: the one in Pro Wave's settings folder)
  --port N --token T   connect without the file
  --compact      print JSON on one line

Exit status: 0 done, 1 Pro Wave refused the request, 2 anything else (usage, no connection).
Pro Wave must be running with Help > Allow Control by Other Programs turned on.";

/// Splits the arguments into options and a command.
pub fn parse(args: &[String]) -> Result<(Options, Command), String> {
    let mut options = Options::default();
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.peek() {
        match arg.as_str() {
            "--compact" => {
                options.compact = true;
                rest.next();
            }
            "--info" | "--port" | "--token" => {
                let name = rest.next().map(String::as_str).unwrap_or_default();
                let value = rest.next().ok_or_else(|| format!("{name} needs a value"))?;
                match name {
                    "--info" => options.info = Some(PathBuf::from(value)),
                    "--port" => {
                        options.port = Some(
                            value
                                .parse()
                                .map_err(|_| format!("{value} is not a port"))?,
                        )
                    }
                    _ => options.token = Some(value.clone()),
                }
            }
            "-h" | "--help" | "help" => return Ok((options, Command::Help)),
            _ => break,
        }
    }
    let words: Vec<&str> = rest.map(String::as_str).collect();
    let command = command(&words)?;
    Ok((options, command))
}

fn call(method: &str, params: Value) -> Command {
    Command::Call {
        method: method.to_string(),
        params,
    }
}

fn number(name: &str, text: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{name} needs a number, not {text}"))
}

fn command(words: &[&str]) -> Result<Command, String> {
    let Some((&name, args)) = words.split_first() else {
        return Ok(Command::Help);
    };
    let none = |c: Command| {
        if args.is_empty() {
            Ok(c)
        } else {
            Err(format!("{name} takes no arguments"))
        }
    };
    match name {
        "ping" => none(call("rpc.ping", json!({}))),
        "hello" => none(call("rpc.hello", json!({}))),
        "methods" => none(call("rpc.methods", json!({}))),
        "state" => none(call("state.get", json!({}))),
        "play" => none(call("transport.play", json!({}))),
        "stop" => none(call("transport.stop", json!({}))),
        "locate" => match args {
            ["--beat", v] => Ok(call(
                "transport.locate",
                json!({"beat": number("--beat", v)?}),
            )),
            ["--bar", v] => Ok(call(
                "transport.locate",
                json!({"bar": number("--bar", v)?}),
            )),
            _ => Err("locate needs --beat N or --bar N".into()),
        },
        "track" => {
            let (target, flags) = args.split_first().ok_or("track needs a number or a name")?;
            let mut params = Map::new();
            // A number is the track's number; anything else is its name.
            let track = target
                .parse::<u64>()
                .map_or_else(|_| json!(target), |n| json!(n));
            params.insert("track".into(), track);
            let mut flags = flags.iter();
            while let Some(&flag) = flags.next() {
                match flag {
                    "--volume" | "--pan" => {
                        let value = flags
                            .next()
                            .ok_or_else(|| format!("{flag} needs a number"))?;
                        let key = if flag == "--volume" {
                            "volume_db"
                        } else {
                            "pan"
                        };
                        params.insert(key.into(), json!(number(flag, value)?));
                    }
                    "--mute" => drop(params.insert("mute".into(), json!(true))),
                    "--unmute" => drop(params.insert("mute".into(), json!(false))),
                    "--solo" => drop(params.insert("solo".into(), json!(true))),
                    "--unsolo" => drop(params.insert("solo".into(), json!(false))),
                    other => return Err(format!("track does not know {other}")),
                }
            }
            if params.len() < 2 {
                return Err(
                    "track needs something to change: --volume, --pan, --mute, --solo".into(),
                );
            }
            Ok(call("track.set", Value::Object(params)))
        }
        "menu" => match args {
            [label] => Ok(call("menu.invoke", json!({"label": label}))),
            _ => Err("menu needs one entry, in quotes: signalman menu \"Go to Beginning\"".into()),
        },
        "watch" => Ok(Command::Watch(args.iter().map(|t| t.to_string()).collect())),
        "call" => {
            let (method, rest) = args.split_first().ok_or("call needs a method name")?;
            let params = match rest {
                [] => json!({}),
                [text] => serde_json::from_str::<Value>(text)
                    .ok()
                    .filter(Value::is_object)
                    .ok_or("the parameters must be a JSON object")?,
                _ => return Err("call takes a method and one JSON object".into()),
            };
            Ok(call(method, params))
        }
        other => Err(format!("no command {other}; try signalman help")),
    }
}

/// The connection details to use: the options, else the file.
pub fn resolve(options: &Options) -> Result<Info, String> {
    if let (Some(port), Some(token)) = (options.port, options.token.clone()) {
        return Ok(Info { port, token });
    }
    if options.port.is_some() || options.token.is_some() {
        return Err("give --port and --token together, or neither".into());
    }
    let path = options
        .info
        .clone()
        .or_else(default_info_path)
        .ok_or("cannot find Pro Wave's settings folder; use --info FILE")?;
    read_info(&path)
}

/// Runs a command; returns what to print (one text per line) or the error.
pub fn run_call(info: &Info, method: &str, params: Value) -> Result<Value, CallError> {
    Client::connect(info)?.call(method, params)
}

/// The topics a `watch` asks for: the ones given, or all of them.
pub fn watch_topics(given: &[String]) -> Vec<String> {
    if given.is_empty() {
        ["transport", "tracks", "meters"].map(String::from).to_vec()
    } else {
        given.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn the_settings_folder_follows_the_platform() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |n: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == n)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        assert_eq!(
            settings_dir(
                env(&[("APPDATA", "C:\\Users\\a\\AppData\\Roaming")]),
                true,
                false
            ),
            Some(PathBuf::from("C:\\Users\\a\\AppData\\Roaming").join("prowave"))
        );
        assert_eq!(
            settings_dir(env(&[("HOME", "/Users/a")]), false, true),
            Some(PathBuf::from(
                "/Users/a/Library/Application Support/prowave"
            ))
        );
        assert_eq!(
            settings_dir(
                env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")]),
                false,
                false
            ),
            Some(PathBuf::from("/x/prowave"))
        );
        assert_eq!(
            settings_dir(env(&[("HOME", "/h")]), false, false),
            Some(PathBuf::from("/h/.config/prowave"))
        );
        assert_eq!(
            settings_dir(env(&[("XDG_CONFIG_HOME", "")]), false, false),
            None
        );
    }

    #[test]
    fn the_info_file_gives_the_port_and_token_or_says_what_is_wrong() {
        let dir = std::env::temp_dir().join(format!("signalman-info-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("semaphore.json");
        std::fs::write(&file, r#"{"port": 51234, "token": "abc", "protocol": 1}"#).unwrap();
        assert_eq!(
            read_info(&file),
            Ok(Info {
                port: 51234,
                token: "abc".into()
            })
        );
        std::fs::write(&file, r#"{"token": "abc"}"#).unwrap();
        assert!(read_info(&file).unwrap_err().contains("no port"));
        std::fs::write(&file, "nope").unwrap();
        assert!(read_info(&file).unwrap_err().contains("not JSON"));
        let missing = read_info(&dir.join("gone.json")).unwrap_err();
        assert!(
            missing.contains("Allow Control by Other Programs"),
            "{missing}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn commands_become_the_requests_the_protocol_defines() {
        let one = |text: &str| parse(&args(text)).map(|(_, c)| c);
        assert_eq!(one("ping"), Ok(call("rpc.ping", json!({}))));
        assert_eq!(one("state"), Ok(call("state.get", json!({}))));
        assert_eq!(one("play"), Ok(call("transport.play", json!({}))));
        assert_eq!(
            one("locate --bar 3"),
            Ok(call("transport.locate", json!({"bar": 3.0})))
        );
        assert_eq!(
            one("locate --beat 8.5"),
            Ok(call("transport.locate", json!({"beat": 8.5})))
        );
        assert_eq!(
            one("track 2 --volume -6.5 --pan 0.25 --mute"),
            Ok(call(
                "track.set",
                json!({"track": 2, "volume_db": -6.5, "pan": 0.25, "mute": true})
            ))
        );
        assert_eq!(
            one("track Vox --unsolo"),
            Ok(call("track.set", json!({"track": "Vox", "solo": false})))
        );
        assert_eq!(
            parse(&["menu".into(), "Go to Beginning".into()]).map(|(_, c)| c),
            Ok(call("menu.invoke", json!({"label": "Go to Beginning"})))
        );
        assert_eq!(
            parse(&[
                "call".into(),
                "track.set".into(),
                r#"{"track":1,"pan":0}"#.into()
            ])
            .map(|(_, c)| c),
            Ok(call("track.set", json!({"track": 1, "pan": 0})))
        );
        assert_eq!(
            one("watch transport meters"),
            Ok(Command::Watch(vec!["transport".into(), "meters".into()]))
        );
        assert_eq!(one(""), Ok(Command::Help));
        assert_eq!(one("help"), Ok(Command::Help));
    }

    #[test]
    fn a_wrong_command_line_is_refused_in_words_before_anything_is_sent() {
        for (text, wanted) in [
            ("dance", "no command dance"),
            ("ping now", "takes no arguments"),
            ("locate", "--beat N or --bar N"),
            ("locate --beat x", "needs a number"),
            ("track", "number or a name"),
            ("track 1", "something to change"),
            ("track 1 --volume", "needs a number"),
            ("track 1 --loud", "does not know --loud"),
            ("menu", "needs one entry"),
            ("call", "needs a method"),
            ("call m [1]", "JSON object"),
            ("--port", "needs a value"),
            ("--port x ping", "not a port"),
        ] {
            let err = parse(&args(text)).unwrap_err();
            assert!(err.contains(wanted), "{text}: {err}");
        }
        let (options, _) = parse(&args("--compact --info f.json --port 5 --token t ping")).unwrap();
        assert_eq!(
            options,
            Options {
                info: Some("f.json".into()),
                port: Some(5),
                token: Some("t".into()),
                compact: true
            }
        );
    }

    #[test]
    fn connection_details_come_from_the_options_or_the_file() {
        let given = Options {
            port: Some(9),
            token: Some("t".into()),
            ..Options::default()
        };
        assert_eq!(
            resolve(&given),
            Ok(Info {
                port: 9,
                token: "t".into()
            })
        );
        let half = Options {
            port: Some(9),
            ..Options::default()
        };
        assert!(resolve(&half).unwrap_err().contains("together"));
        let nowhere = Options {
            info: Some("/no/such/semaphore.json".into()),
            ..Options::default()
        };
        assert!(resolve(&nowhere).is_err());
        assert_eq!(watch_topics(&[]), ["transport", "tracks", "meters"]);
        assert_eq!(watch_topics(&["meters".into()]), ["meters"]);
    }

    /// A stand-in for the app: answers `rpc.auth` for the right token, then replies to what comes,
    /// sending an event ahead of every answer.
    fn fake_app(token: &'static str) -> Info {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                // One thread for each connection, as the app does.
                std::thread::spawn(move || {
                    let mut writer = stream.try_clone().unwrap();
                    let reader = BufReader::new(stream);
                    for line in reader.lines() {
                        let Ok(line) = line else { break };
                        let v: Value = serde_json::from_str(&line).unwrap();
                        let id = v["id"].clone();
                        let reply = match v["method"].as_str().unwrap_or("") {
                            "rpc.auth" if v["params"]["token"] == token => {
                                json!({"id": id, "result": {"authenticated": true}})
                            }
                            "rpc.auth" => {
                                json!({"id": id, "error": {"code": 401, "message": "wrong token"}})
                            }
                            "rpc.ping" => json!({"id": id, "result": {"pong": true}}),
                            "state.get" => {
                                json!({"id": id, "result": {"tracks": [{"name": "Vox"}]}})
                            }
                            _ => {
                                json!({"id": id, "error": {"code": -32601, "message": "no such method"}})
                            }
                        };
                        let event = json!({"event": "transport", "data": {"playing": false}});
                        let _ = writer.write_all(format!("{event}\n{reply}\n").as_bytes());
                    }
                });
            }
        });
        Info {
            port,
            token: token.into(),
        }
    }

    #[test]
    fn a_call_gets_its_answer_past_events_and_errors_are_told_apart() {
        let info = fake_app("secret");
        let mut client = Client::connect(&info).unwrap();
        assert_eq!(
            client.call("rpc.ping", json!({})),
            Ok(json!({"pong": true}))
        );
        assert_eq!(
            client.call("state.get", json!({})).unwrap()["tracks"][0]["name"],
            "Vox"
        );
        match client.call("nope", json!({})) {
            Err(CallError::Rpc(e)) => {
                assert_eq!((e.code, e.message.as_str()), (-32601, "no such method"))
            }
            other => panic!("{other:?}"),
        }
        // The wrong token is refused as an error from the app, not a broken connection.
        let wrong = Info {
            token: "wrong".into(),
            ..info.clone()
        };
        match Client::connect(&wrong) {
            Err(CallError::Rpc(e)) => assert_eq!(e.code, 401),
            Err(other) => panic!("{other}"),
            Ok(_) => panic!("the wrong token was accepted"),
        }
        assert_eq!(
            run_call(&info, "rpc.ping", json!({})),
            Ok(json!({"pong": true}))
        );
    }

    #[test]
    fn events_are_read_with_their_topic_and_a_closed_connection_is_reported() {
        let info = fake_app("tok");
        let mut client = Client::connect(&info).unwrap();
        // The fake app pushes an event ahead of each answer; ask for one and read it back.
        client
            .writer
            .write_all(
                format!(
                    "{}\n",
                    json!({"id": 99, "method": "rpc.ping", "params": {}})
                )
                .as_bytes(),
            )
            .unwrap();
        let (topic, data) = client.next_event().unwrap();
        assert_eq!(
            (topic.as_str(), data["playing"].clone()),
            ("transport", json!(false))
        );
        let gone = Info {
            port: 1,
            token: "x".into(),
        };
        match Client::connect(&gone) {
            Err(CallError::Connection(e)) => assert!(e.contains("cannot connect"), "{e}"),
            other => panic!("{:?}", other.err()),
        }
    }
}
