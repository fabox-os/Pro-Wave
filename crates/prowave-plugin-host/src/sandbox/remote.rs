//! The side of a plug-in's process that runs inside Pro Wave: it starts the process, asks it
//! things, watches that it still answers, and starts it again when it ends.

use super::ipc::{names, Map, Wake};
use super::processor::AudioSide;
use super::{field, hex, unhex};
use crate::{Error, ParamInfo, PluginInfo, Revival};
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a plug-in may take to load in its process.
const START: Duration = Duration::from_secs(30);
/// How long a request on the pipes may take.
const ANSWER: Duration = Duration::from_secs(3);
/// How long one block may stay unanswered while playing before the plug-in is taken to have
/// hung for good and its process is ended.
const HUNG: Duration = Duration::from_secs(5);
/// The most restarts in [`RESTART_WINDOW`]; a plug-in that ends again is left off.
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);

/// What the thread that reads the process's output shares with [`Remote`].
pub(super) struct Mirror {
    pub(super) values: Mutex<Vec<f32>>,
    pub(super) latency: AtomicUsize,
    pub(super) editor_open: AtomicBool,
    pub(super) power_clicks: AtomicU32,
    /// The process now running (1 at first, one more at each restart), and the last one that
    /// ended: equal when the current one is gone. A number for each process means a late end of
    /// an old one is not taken for the new one's.
    generation: AtomicU32,
    ended: AtomicU32,
}

impl Mirror {
    fn crashed(&self) -> bool {
        self.ended.load(Ordering::Acquire) == self.generation.load(Ordering::Acquire)
    }
}

struct Pipes {
    child: Child,
    input: ChildStdin,
    answers: Receiver<String>,
}

impl Pipes {
    fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What a freshly started process says it loaded.
struct Hello {
    latency: usize,
    has_editor: bool,
    params: Vec<ParamInfo>,
    values: Vec<f32>,
}

/// A plug-in running in its own process, seen from Pro Wave.
pub(crate) struct Remote {
    info: PluginInfo,
    program: PathBuf,
    rate: f64,
    block: usize,
    map_name: String,
    wake_name: String,
    pub(super) params: Vec<ParamInfo>,
    has_editor: AtomicBool,
    pub(super) mirror: Arc<Mirror>,
    /// The plug-in's wording of each parameter, for the position it was asked at.
    texts: Mutex<HashMap<usize, (u32, String)>>,
    pipes: Mutex<Pipes>,
    pub(super) map: Map,
    pub(super) wake: Wake,
    pub(super) audio: UnsafeCell<AudioSide>,
    /// Set by the audio thread while it renders offline: slow blocks are then not a hang.
    pub(super) offline: AtomicBool,
    /// The block the watch last saw waiting, and since when.
    waiting: Mutex<Option<(u32, Instant)>>,
    reviving: AtomicBool,
    /// When the process was restarted lately.
    restarts: Mutex<Vec<Instant>>,
}

// SAFETY: `audio` is used only by the one `RemoteProcessor` being played (the engine plays one
// handle at a time, and its methods take `&mut self`); everything else is a `Mutex`, an atomic
// or immutable.
unsafe impl Send for Remote {}
// SAFETY: as above.
unsafe impl Sync for Remote {}

/// A number for this process's next plug-in, for the names of what it shares.
fn next_number() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn fail(why: &str) -> Error {
    Error::Process(why.to_string())
}

impl Remote {
    pub(crate) fn start(
        info: &PluginInfo,
        rate: f64,
        block: usize,
        program: &Path,
    ) -> Result<Arc<Remote>, Error> {
        let (map_name, wake_name) = names(next_number());
        let map = Map::open(&map_name, true).ok_or_else(|| fail("no shared memory"))?;
        let wake = Wake::open(&wake_name, true).ok_or_else(|| fail("no semaphore"))?;
        let mirror = Arc::new(Mirror {
            values: Mutex::new(Vec::new()),
            latency: AtomicUsize::new(0),
            editor_open: AtomicBool::new(false),
            power_clicks: AtomicU32::new(0),
            generation: AtomicU32::new(1),
            ended: AtomicU32::new(0),
        });
        let launch = Launch {
            info,
            program,
            rate,
            block,
            map_name: &map_name,
            wake_name: &wake_name,
        };
        let (pipes, hello) = launch.run(&mirror, 1)?;
        if let Ok(mut values) = mirror.values.lock() {
            *values = hello.values;
        }
        mirror.latency.store(hello.latency, Ordering::Relaxed);
        Ok(Arc::new(Remote {
            info: info.clone(),
            program: program.to_path_buf(),
            rate,
            block,
            map_name,
            wake_name,
            params: hello.params,
            has_editor: AtomicBool::new(hello.has_editor),
            mirror,
            texts: Mutex::default(),
            pipes: Mutex::new(pipes),
            map,
            wake,
            audio: UnsafeCell::new(AudioSide::default()),
            offline: AtomicBool::new(false),
            waiting: Mutex::new(None),
            reviving: AtomicBool::new(false),
            restarts: Mutex::default(),
        }))
    }

    /// Sends one line; with `answer`, waits for the process's answer to it.
    fn send(&self, line: &str, answer: bool) -> Option<String> {
        if self.crashed() {
            return None;
        }
        let mut pipes = self.pipes.lock().ok()?;
        // An answer that came too late for its request is not this one's.
        while pipes.answers.try_recv().is_ok() {}
        writeln!(pipes.input, "{line}").ok()?;
        pipes.input.flush().ok()?;
        if answer {
            pipes.answers.recv_timeout(ANSWER).ok()
        } else {
            None
        }
    }

    pub(crate) fn info(&self) -> &PluginInfo {
        &self.info
    }

    pub(crate) fn params(&self) -> &[ParamInfo] {
        &self.params
    }

    pub(crate) fn param(&self, index: usize) -> f32 {
        self.mirror
            .values
            .lock()
            .ok()
            .and_then(|v| v.get(index).copied())
            .unwrap_or(0.0)
    }

    pub(crate) fn set_param(&self, index: usize, norm: f32) {
        if index >= self.params.len() || !norm.is_finite() {
            return;
        }
        let norm = norm.clamp(0.0, 1.0);
        if let Ok(mut values) = self.mirror.values.lock() {
            if let Some(value) = values.get_mut(index) {
                *value = norm;
            }
        }
        self.send(&format!("set\t{index}\t{norm}"), false);
    }

    pub(crate) fn param_text(&self, index: usize) -> String {
        if index >= self.params.len() {
            return String::new();
        }
        let value = self.param(index);
        if let Ok(texts) = self.texts.lock() {
            if let Some((at, text)) = texts.get(&index) {
                if *at == value.to_bits() {
                    return text.clone();
                }
            }
        }
        let text = self
            .send(&format!("text\t{index}\t{value}"), true)
            .and_then(|answer| answer.strip_prefix("ok\t").map(str::to_string))
            .unwrap_or_default();
        if let Ok(mut texts) = self.texts.lock() {
            texts.insert(index, (value.to_bits(), text.clone()));
        }
        text
    }

    pub(crate) fn latency_samples(&self) -> usize {
        self.mirror.latency.load(Ordering::Relaxed)
    }

    pub(crate) fn save_state(&self) -> Option<Vec<u8>> {
        let answer = self.send("save", true)?;
        unhex(answer.strip_prefix("ok\t")?)
    }

    pub(crate) fn load_state(&self, state: &[u8]) -> bool {
        // The process reports the parameters the state moved, as it does any other move.
        self.send(&format!("load\t{}", hex(state)), true).as_deref() == Some("ok")
    }

    /// The watch on the audio side: a block unanswered for [`HUNG`] while playing means the
    /// plug-in is stuck for good, and its process is ended (which [`Remote::revive`] can then
    /// start again). The plug-in's main-thread work runs in its process.
    pub(crate) fn idle(&self) {
        let shared = self.map.get();
        let asked = shared.asked.load(Ordering::Acquire);
        let unanswered = shared.done.load(Ordering::Acquire) != asked;
        let Ok(mut waiting) = self.waiting.lock() else {
            return;
        };
        if !unanswered || self.crashed() || self.offline.load(Ordering::Relaxed) {
            *waiting = None;
            return;
        }
        match *waiting {
            Some((block, since)) if block == asked => {
                if since.elapsed() > HUNG {
                    if let Ok(mut pipes) = self.pipes.lock() {
                        pipes.end();
                    }
                    *waiting = None;
                }
            }
            _ => *waiting = Some((asked, Instant::now())),
        }
    }

    pub(crate) fn crashed(&self) -> bool {
        self.mirror.crashed()
    }

    pub(crate) fn has_editor(&self) -> bool {
        self.has_editor.load(Ordering::Relaxed) && !self.crashed()
    }

    pub(crate) fn open_editor(&self, title: &str, bypassed: bool) {
        let power = u8::from(!bypassed);
        self.send(&format!("editor\topen\t{power}\t{}", field(title)), false);
    }

    pub(crate) fn close_editor(&self) {
        self.send("editor\tclose", false);
    }

    pub(crate) fn editor_open(&self) -> bool {
        !self.crashed() && self.mirror.editor_open.load(Ordering::Relaxed)
    }

    pub(crate) fn take_power_click(&self) -> bool {
        self.mirror.power_clicks.swap(0, Ordering::Relaxed) % 2 == 1
    }

    pub(crate) fn revive(self: &Arc<Self>, state: Option<Vec<u8>>) -> Revival {
        if !self.crashed() {
            return Revival::NotNeeded;
        }
        if self.reviving.swap(true, Ordering::AcqRel) {
            return Revival::Starting;
        }
        let Ok(mut restarts) = self.restarts.lock() else {
            return Revival::GaveUp;
        };
        restarts.retain(|at| at.elapsed() < RESTART_WINDOW);
        if restarts.len() >= MAX_RESTARTS {
            self.reviving.store(false, Ordering::Release);
            return Revival::GaveUp;
        }
        restarts.push(Instant::now());
        drop(restarts);
        let remote = Arc::clone(self);
        std::thread::spawn(move || {
            remote.restart(state);
            remote.reviving.store(false, Ordering::Release);
        });
        Revival::Starting
    }

    /// Starts a new process in place of the dead one, on the same shared memory, so that the
    /// audio thread's handle goes on playing it.
    fn restart(&self, state: Option<Vec<u8>>) {
        if let Ok(mut pipes) = self.pipes.lock() {
            pipes.end();
        }
        let generation = self
            .mirror
            .generation
            .load(Ordering::Acquire)
            .wrapping_add(1);
        // The dead process's last block will never be answered; the audio thread sends nothing
        // while the plug-in is down, so this is the only writer.
        let shared = self.map.get();
        shared
            .done
            .store(shared.asked.load(Ordering::Acquire), Ordering::Release);
        shared.quit.store(0, Ordering::Release);
        let last_known = self
            .mirror
            .values
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default();
        let launch = Launch {
            info: &self.info,
            program: &self.program,
            rate: self.rate,
            block: self.block,
            map_name: &self.map_name,
            wake_name: &self.wake_name,
        };
        let Ok((fresh, hello)) = launch.run(&self.mirror, generation) else {
            return;
        };
        let Ok(mut pipes) = self.pipes.lock() else {
            return;
        };
        *pipes = fresh;
        drop(pipes);
        if let Ok(mut values) = self.mirror.values.lock() {
            *values = hello.values;
        }
        if let Ok(mut texts) = self.texts.lock() {
            texts.clear();
        }
        self.mirror.latency.store(hello.latency, Ordering::Relaxed);
        self.mirror.editor_open.store(false, Ordering::Relaxed);
        self.has_editor.store(hello.has_editor, Ordering::Relaxed);
        // From here on the plug-in is alive again (and may crash again: the flag goes first, so
        // that a call to `revive` then starts another process).
        self.reviving.store(false, Ordering::Release);
        self.mirror.generation.store(generation, Ordering::Release);
        match state {
            Some(state) => {
                self.load_state(&state);
            }
            // A plug-in without a state of its own gets back the positions it had.
            None => {
                for (index, value) in last_known.into_iter().enumerate() {
                    self.set_param(index, value);
                }
            }
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.map.get().quit.store(1, Ordering::Release);
        self.wake.post();
        if let Ok(pipes) = self.pipes.get_mut() {
            let _ = writeln!(pipes.input, "quit");
            let _ = pipes.input.flush();
            // A plug-in may take its time to close, or never do: it gets a moment, not more.
            let until = Instant::now() + Duration::from_millis(500);
            while Instant::now() < until && matches!(pipes.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(5));
            }
            pipes.end();
        }
    }
}

/// What starting (or starting again) a plug-in's process needs.
struct Launch<'a> {
    info: &'a PluginInfo,
    program: &'a Path,
    rate: f64,
    block: usize,
    map_name: &'a str,
    wake_name: &'a str,
}

impl Launch<'_> {
    /// Starts the process and reads what it loaded. `generation` marks its reader thread.
    fn run(&self, mirror: &Arc<Mirror>, generation: u32) -> Result<(Pipes, Hello), Error> {
        let info = self.info;
        let mut command = Command::new(self.program);
        command
            .arg(crate::HOST_ARG)
            .arg(info.format.name())
            .arg(&info.id)
            .arg(self.rate.to_string())
            .arg(self.block.to_string())
            .arg(self.map_name)
            .arg(self.wake_name)
            .arg(&info.name)
            .arg(&info.path)
            .arg(u8::from(info.instrument).to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        super::hide_console(&mut command);
        let mut child = command.spawn().map_err(|e| fail(&e.to_string()))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(fail("no pipes"));
        };
        let (tx, answers) = std::sync::mpsc::channel();
        let for_reader = Arc::clone(mirror);
        std::thread::spawn(move || read_output(output, &for_reader, generation, &tx));
        let mut pipes = Pipes {
            child,
            input,
            answers,
        };
        match hello(&pipes.answers) {
            Ok(hello) => Ok((pipes, hello)),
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
        params,
        values,
    })
}

/// Reads what the process writes until it ends: answers go to the request waiting for one,
/// the rest is kept in `mirror`.
fn read_output(
    output: std::process::ChildStdout,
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
