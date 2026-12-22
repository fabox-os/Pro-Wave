//! Starting a plug-in's process: its arguments and pipes, what it says it loaded, and the
//! thread that reads what it writes afterwards.

use super::ipc::{Map, Wake};
use super::remote::Mirror;
use super::spawn::{spawn, Process, Spawn};
use crate::{Error, ParamInfo, PluginInfo};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a plug-in may take to load in its process.
const START: Duration = Duration::from_secs(30);

pub(super) fn fail(why: &str) -> Error {
    Error::Process(why.to_string())
}

pub(super) struct Pipes {
    pub(super) child: Process,
    pub(super) input: Box<dyn Write + Send>,
    pub(super) answers: Receiver<String>,
}

impl Pipes {
    pub(super) fn end(&mut self) {
        self.child.end();
    }
}

/// What a freshly started process says it loaded.
pub(super) struct Hello {
    pub(super) latency: usize,
    pub(super) has_editor: bool,
    pub(super) has_side_chain: bool,
    pub(super) extra_outputs: usize,
    /// Whether the process restricted itself.
    pub(super) restricted: bool,
    pub(super) params: Vec<ParamInfo>,
    pub(super) values: Vec<f32>,
}

/// What starting (or starting again) a plug-in's process needs.
pub(super) struct Launch<'a> {
    pub(super) info: &'a PluginInfo,
    pub(super) program: &'a Path,
    pub(super) rate: f64,
    pub(super) block: usize,
    pub(super) map_name: &'a str,
    pub(super) wake_name: &'a str,
    pub(super) map: &'a Map,
    pub(super) wake: &'a Wake,
}

impl Launch<'_> {
    /// Starts the process and reads what it loaded. `generation` marks its reader thread.
    pub(super) fn run(
        &self,
        mirror: &Arc<Mirror>,
        generation: u32,
    ) -> Result<(Pipes, Hello), Error> {
        let info = self.info;
        let args: Vec<OsString> = [
            OsString::from(crate::HOST_ARG),
            info.format.name().into(),
            info.id.clone().into(),
            self.rate.to_string().into(),
            self.block.to_string().into(),
            self.map_name.into(),
            self.wake_name.into(),
            info.name.clone().into(),
            info.path.clone().into(),
            u8::from(info.instrument).to_string().into(),
        ]
        .into();
        #[cfg(windows)]
        let shared = [(5, self.map.raw()), (6, self.wake.raw())];
        #[cfg(not(windows))]
        let shared: [(usize, isize); 0] = {
            let _ = (self.map, self.wake);
            []
        };
        let started = spawn(Spawn {
            program: self.program,
            args,
            plugin: &info.path,
            shared: &shared,
        })
        .map_err(|e| fail(&e.to_string()))?;
        let output = started.output;
        let (tx, answers) = std::sync::mpsc::channel();
        let for_reader = Arc::clone(mirror);
        std::thread::spawn(move || read_output(output, &for_reader, generation, &tx));
        let mut pipes = Pipes {
            child: started.process,
            input: started.input,
            answers,
        };
        match hello(&pipes.answers) {
            Ok(hello) => Ok((pipes, hello)),
            Err(Error::Process(why)) => {
                // A process that ended says how: a missing library, a refused start.
                std::thread::sleep(Duration::from_millis(100));
                let status = pipes.child.status();
                pipes.end();
                Err(fail(&format!("{why} (the process: {status})")))
            }
            Err(error) => {
                pipes.end();
                Err(error)
            }
        }
    }
}

/// The process says what it loaded: `ready`, its parameters, `end`; or `fail`.
fn hello(answers: &Receiver<String>) -> Result<Hello, Error> {
    let deadline = Instant::now() + START;
    let next = || {
        let left = deadline.saturating_duration_since(Instant::now());
        answers.recv_timeout(left).ok()
    };
    let Some(first) = next() else {
        return Err(fail("the plug-in did not load in time"));
    };
    let mut parts = first.split('\t');
    match parts.next() {
        Some("ready") => {}
        Some("fail") => {
            let why = parts.next().unwrap_or("it did not say why").to_string();
            return Err(Error::Process(why));
        }
        _ => return Err(fail("an answer that makes no sense")),
    }
    let latency = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let has_editor = parts.next() == Some("1");
    let has_side_chain = parts.next() == Some("1");
    let extra_outputs: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let extra_outputs = extra_outputs.min(crate::MAX_EXTRA_OUTPUTS);
    let restricted = parts.next() == Some("1");
    let mut params = Vec::new();
    let mut values = Vec::new();
    loop {
        let Some(line) = next() else {
            return Err(fail("the parameters did not come"));
        };
        let mut parts = line.split('\t');
        match parts.next() {
            Some("end") => break,
            Some("param") if params.len() < crate::MAX_PARAMS => {
                let mut number = || parts.next().and_then(|n| n.parse::<f32>().ok());
                let (default, value) = (number().unwrap_or(0.0), number().unwrap_or(0.0));
                params.push(ParamInfo {
                    name: parts.next().unwrap_or_default().to_string(),
                    default,
                });
                values.push(value);
            }
            _ => {}
        }
    }
    Ok(Hello {
        latency,
        has_editor,
        has_side_chain,
        extra_outputs,
        restricted,
        params,
        values,
    })
}

/// Reads what the process writes until it ends: answers go to the request waiting for one,
/// the rest is kept in `mirror`.
fn read_output(
    output: Box<dyn Read + Send>,
    mirror: &Mirror,
    generation: u32,
    answers: &Sender<String>,
) {
    for line in BufReader::new(output).lines() {
        let Ok(line) = line else {
            break;
        };
        if let Some(answer) = line.strip_prefix("r\t") {
            let _ = answers.send(answer.to_string());
            continue;
        }
        let Some(event) = line.strip_prefix("e\t") else {
            continue;
        };
        let mut parts = event.split('\t');
        let kind = parts.next();
        let mut number = || parts.next().and_then(|n| n.parse::<f32>().ok());
        match kind {
            Some("param") => {
                if let (Some(index), Some(value), Ok(mut values)) =
                    (number(), number(), mirror.values.lock())
                {
                    if let Some(slot) = values.get_mut(index as usize) {
                        *slot = value.clamp(0.0, 1.0);
                    }
                }
            }
            Some("latency") => {
                if let Some(samples) = number() {
                    mirror.latency.store(samples as usize, Ordering::Relaxed);
                }
            }
            Some("editor") => {
                let open = number() == Some(1.0);
                mirror.editor_open.store(open, Ordering::Relaxed);
            }
            Some("power") => {
                mirror.power_clicks.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }
    mirror.editor_open.store(false, Ordering::Relaxed);
    mirror.ended.store(generation, Ordering::Release);
}
