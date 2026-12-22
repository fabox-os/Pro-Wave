//! The plug-in's process: it restricts itself, loads the plug-in and serves it until Pro Wave
//! closes the pipe.

use super::ipc::{take_stdout, Map, Wake};
use super::{field, hex, unhex, MAX_BLOCK};
use crate::{MidiEvent, PluginInfo, MAX_CHANGES, MAX_EVENTS};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the plug-in's process looks for parameters that moved, and runs its idle work.
const TICK: Duration = Duration::from_millis(33);

/// The platform a plug-in's own window would be drawn on.
#[derive(Clone, Copy, Debug)]
enum EditorOs {
    #[cfg(any(test, target_os = "linux"))]
    Linux,
    #[cfg(any(test, target_os = "macos"))]
    Macos,
    #[cfg(any(test, windows))]
    Windows,
}

fn editor_os() -> EditorOs {
    #[cfg(target_os = "linux")]
    {
        EditorOs::Linux
    }
    #[cfg(target_os = "macos")]
    {
        EditorOs::Macos
    }
    #[cfg(windows)]
    {
        EditorOs::Windows
    }
}

/// A plug-in can only show its own window where the host has a window system and the plug-in
/// actually made a view. A missing `DISPLAY` leaves Linux editors unavailable so the app shows
/// sliders instead.
// Only Linux looks at `display_available`; macOS and Windows always have a window system (or
// none to ask about).
#[cfg_attr(not(any(test, target_os = "linux")), allow(unused_variables))]
fn editor_capable(os: EditorOs, display_available: bool, has_view: bool) -> bool {
    if !has_view {
        return false;
    }
    match os {
        #[cfg(any(test, target_os = "linux"))]
        EditorOs::Linux => display_available,
        #[cfg(any(test, target_os = "macos"))]
        EditorOs::Macos => true,
        #[cfg(any(test, windows))]
        EditorOs::Windows => true,
    }
}

/// What the process writes to Pro Wave: its real output, kept apart from anything a plug-in
/// prints.
struct Out(Mutex<std::fs::File>);

impl Out {
    fn take() -> Out {
        Out(Mutex::new(take_stdout()))
    }

    fn line(&self, text: &str) {
        if let Ok(mut file) = self.0.lock() {
            let _ = writeln!(file, "{text}");
            let _ = file.flush();
        }
    }
}

/// The plug-in's audio thread: a block each time Pro Wave raises the semaphore.
fn serve_audio(map: &Map, wake: &Wake, mut processor: crate::local::LocalProcessor, block: usize) {
    // SAFETY: a plain request to the scheduler about the calling thread.
    #[cfg(target_os = "macos")]
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
    let shared = map.get();
    let mut left = vec![0.0f32; block];
    let mut right = vec![0.0f32; block];
    let mut side = [vec![0.0f32; block], vec![0.0f32; block]];
    let mut pair = [vec![0.0f32; block], vec![0.0f32; block]];
    loop {
        wake.wait();
        if shared.quit.load(Ordering::Acquire) != 0 {
            return;
        }
        let asked = shared.asked.load(Ordering::Acquire);
        if asked == shared.done.load(Ordering::Relaxed) {
            continue;
        }
        if shared.reset.swap(0, Ordering::AcqRel) != 0 {
            processor.reset();
        }
        let changes = (shared.change_count.load(Ordering::Relaxed) as usize).min(MAX_CHANGES);
        for slot in &shared.changes[..changes] {
            processor.set_param_at(
                slot[2].load(Ordering::Relaxed),
                slot[0].load(Ordering::Relaxed) as usize,
                f32::from_bits(slot[1].load(Ordering::Relaxed)),
            );
        }
        let mut words = [0u64; crate::song_position::WORDS];
        for (word, slot) in words.iter_mut().zip(&shared.position) {
            *word = slot.load(Ordering::Relaxed);
        }
        processor.set_position(&crate::SongPosition::from_words(words));
        let frames = (shared.frames.load(Ordering::Relaxed) as usize).min(block);
        let events = (shared.event_count.load(Ordering::Relaxed) as usize).min(MAX_EVENTS);
        for slot in &shared.events[..events] {
            processor.send_midi(MidiEvent::from_word(slot.load(Ordering::Relaxed)));
        }
        for i in 0..frames {
            left[i] = f32::from_bits(shared.audio[0][i].load(Ordering::Relaxed));
            right[i] = f32::from_bits(shared.audio[1][i].load(Ordering::Relaxed));
        }
        let given = (shared.side_frames.load(Ordering::Relaxed) as usize).min(frames);
        if given > 0 {
            for (channel, slots) in side.iter_mut().zip(&shared.side) {
                for (sample, slot) in channel.iter_mut().zip(slots).take(given) {
                    *sample = f32::from_bits(slot.load(Ordering::Relaxed));
                }
            }
            processor.set_side_chain(&side[0][..given], &side[1][..given]);
        }
        processor.process(&mut left[..frames], &mut right[..frames]);
        for (n, channels) in shared
            .extra
            .iter()
            .enumerate()
            .take(processor.extra_outputs())
        {
            let [l, r] = &mut pair;
            processor.extra_output(n, &mut l[..frames], &mut r[..frames]);
            for (samples, slots) in pair.iter().zip(channels) {
                for (slot, sample) in slots.iter().zip(&samples[..frames]) {
                    slot.store(sample.to_bits(), Ordering::Relaxed);
                }
            }
        }
        for i in 0..frames {
            shared.audio[0][i].store(left[i].to_bits(), Ordering::Relaxed);
            shared.audio[1][i].store(right[i].to_bits(), Ordering::Relaxed);
        }
        shared.done.store(asked, Ordering::Release);
    }
}

#[cfg(target_os = "macos")]
type EditorWindow = crate::mac::Window;
#[cfg(target_os = "linux")]
type EditorWindow = crate::x11::Window;
#[cfg(windows)]
type EditorWindow = crate::win32::Window;

/// The plug-in's main thread, called again and again: Pro Wave's requests, then what changed.
struct Server {
    instance: crate::Instance,
    out: Arc<Out>,
    requests: Receiver<String>,
    name: String,
    latency: usize,
    /// Parameters Pro Wave just set: the plug-in may still report the old position for a
    /// moment, which must not travel back as a move.
    quiet: HashMap<usize, Instant>,
    last_tick: Instant,
    window: Option<EditorWindow>,
    /// The shared memory, for the heartbeat.
    pulse: Map,
}

impl Server {
    fn local(&self) -> Option<&crate::local::LocalInstance> {
        self.instance.local()
    }

    fn answer(&self, text: &str) {
        self.out.line(&format!("r\t{text}"));
    }

    fn request(&mut self, line: &str) {
        let mut parts = line.splitn(4, '\t');
        let (verb, a, b, c) = (parts.next(), parts.next(), parts.next(), parts.next());
        match verb {
            Some("set") => {
                let index = a.and_then(|n| n.parse::<usize>().ok());
                let norm = b.and_then(|n| n.parse::<f32>().ok());
                if let (Some(index), Some(norm)) = (index, norm) {
                    self.instance.set_param(index, norm);
                    self.quiet
                        .insert(index, Instant::now() + Duration::from_millis(250));
                }
            }
            Some("text") => {
                let index = a.and_then(|n| n.parse::<usize>().ok());
                let norm = b.and_then(|n| n.parse::<f32>().ok());
                let text = match (index, norm, self.local()) {
                    (Some(index), Some(norm), Some(local)) => {
                        field(&local.backend().main_text(index, norm))
                    }
                    _ => String::new(),
                };
                self.answer(&format!("ok\t{text}"));
            }
            Some("save") => match self.instance.save_state() {
                Some(state) => self.answer(&format!("ok\t{}", hex(&state))),
                None => self.answer("no"),
            },
            Some("load") => {
                let ok = a
                    .and_then(unhex)
                    .is_some_and(|state| self.instance.load_state(&state));
                // The state's positions are news to Pro Wave: forget what it was told.
                self.report_all();
                self.answer(if ok { "ok" } else { "no" });
            }
            Some("editor") => self.editor(a == Some("open"), b == Some("1"), c.unwrap_or("")),
            Some("quit") => std::process::exit(0),
            _ => {}
        }
    }

    fn report_all(&self) {
        for i in 0..self.instance.params().len() {
            self.out
                .line(&format!("e\tparam\t{i}\t{}", self.instance.param(i)));
        }
    }

    fn editor(&mut self, open: bool, power: bool, title: &str) {
        let Some(local) = self.instance.local().cloned() else {
            return;
        };
        if open {
            if self.window.is_none() {
                // The macOS window cannot fail to open; the X11 one can (no display).
                #[cfg(target_os = "macos")]
                let window = crate::mac::Window::new(&self.name);
                #[cfg(not(target_os = "macos"))]
                let Some(window) = EditorWindow::new(&self.name) else {
                    return;
                };
                let parent = {
                    #[cfg(target_os = "macos")]
                    {
                        crate::EditorParent::Cocoa(window.parent())
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        window.editor_parent()
                    }
                };
                match local.backend().main_editor_open(parent) {
                    Some((width, height)) => {
                        window.set_plugin_size(width, height);
                        self.window = Some(window);
                    }
                    None => return,
                }
            }
            if let Some(window) = &self.window {
                window.set_title(title);
                #[cfg(not(target_os = "linux"))]
                window.set_power(power);
                #[cfg(target_os = "linux")]
                let _ = power;
                window.show();
                self.out.line("e\teditor\t1");
            }
        } else if self.window.is_some() {
            // X11 and Win32 windows are dropped on close (detach the view first), so a later
            // open gets a fresh one. AppKit keeps its window hidden.
            #[cfg(not(target_os = "macos"))]
            local.backend().main_editor_close();
            if let Some(window) = &self.window {
                window.hide();
            }
            #[cfg(not(target_os = "macos"))]
            {
                self.window = None;
            }
            self.out.line("e\teditor\t0");
        }
    }

    fn tick(&mut self) {
        self.pulse.get().beats.fetch_add(1, Ordering::Relaxed);
        loop {
            match self.requests.try_recv() {
                Ok(line) => self.request(&line),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                // Pro Wave closed the pipe: it is gone, and so is this process.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => std::process::exit(0),
            }
        }
        if self.last_tick.elapsed() < TICK {
            return;
        }
        self.last_tick = Instant::now();
        // Each backend's `main_idle` runs here: on Linux VST3 that pumps the plug-in's run loop
        // alongside the X11 pump below.
        self.instance.idle();
        let now = Instant::now();
        self.quiet.retain(|_, until| *until > now);
        if let Some(local) = self.local() {
            for (index, value) in local.refresh(|index| self.quiet.contains_key(&index)) {
                self.out.line(&format!("e\tparam\t{index}\t{value}"));
            }
        }
        let latency = self.instance.latency_samples();
        if latency != self.latency {
            self.latency = latency;
            self.out.line(&format!("e\tlatency\t{latency}"));
        }
        {
            #[cfg(not(target_os = "macos"))]
            if let Some(window) = &self.window {
                window.pump();
            }
            let (mut closed, mut power_click) = (false, false);
            if let Some(window) = &self.window {
                if let Some(local) = self.instance.local() {
                    if let Some((width, height)) = local.backend().main_editor_resized() {
                        window.set_plugin_size(width, height);
                    }
                }
                closed = window.take_closed();
                power_click = window.take_power_click();
            }
            if closed {
                self.editor(false, false, "");
            }
            if power_click {
                self.out.line("e\tpower");
            }
        }
    }
}

/// The plug-in's process: loads the plug-in named by `args` (what `Remote` passes, see
/// `remote.rs`) and serves it until Pro Wave closes the pipe. Never returns.
pub(crate) fn serve(args: &[OsString]) -> ! {
    let out = Arc::new(Out::take());
    let text = |i: usize| {
        args.get(i)
            .map(|a| a.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let fail = |why: &str| -> ! {
        out.line(&format!("r\tfail\t{}", field(why)));
        std::process::exit(1)
    };
    let Some(format) = crate::Format::from_name(&text(0)) else {
        fail("an unknown plug-in format")
    };
    let rate = text(2).parse::<f64>().unwrap_or(48_000.0);
    let block = text(3).parse::<usize>().unwrap_or(64).clamp(1, MAX_BLOCK);
    let info = PluginInfo {
        format,
        id: text(1),
        name: text(6),
        vendor: String::new(),
        path: args
            .get(7)
            .map(std::path::PathBuf::from)
            .unwrap_or_default(),
        instrument: text(8) == "1",
    };
    let (Some(map), Some(pulse), Some(wake)) = (
        Map::open(&text(4), false),
        Map::open(&text(4), false),
        Wake::open(&text(5), false),
    ) else {
        fail("the shared memory is not there")
    };
    // Before the plug-in's file is loaded, so that its own start runs restricted too.
    super::restrict_this_process();
    let instance = match crate::load(&info, rate, block) {
        Ok(instance) => instance,
        Err(error) => fail(&error.to_string()),
    };
    let Some(local) = instance.local().cloned() else {
        fail("the plug-in is not in this process")
    };
    #[cfg(target_os = "linux")]
    let display = std::env::var_os("DISPLAY");
    #[cfg(target_os = "linux")]
    let display_available = crate::x11::available_from_env(display.as_deref());
    #[cfg(not(target_os = "linux"))]
    let display_available = true;
    let has_editor = editor_capable(
        editor_os(),
        display_available,
        local.backend().main_has_editor(),
    );
    let latency = instance.latency_samples();
    let has_side = local.backend().main_has_side_chain();
    let extra_outputs = local.backend().main_extra_outputs();
    out.line(&format!(
        "r\tready\t{latency}\t{}\t{}\t{extra_outputs}",
        u8::from(has_editor),
        u8::from(has_side)
    ));
    for (i, param) in instance.params().iter().enumerate() {
        out.line(&format!(
            "r\tparam\t{}\t{}\t{}",
            param.default,
            instance.param(i),
            field(&param.name)
        ));
    }
    out.line("r\tend");

    let processor = local.processor();
    std::thread::spawn(move || serve_audio(&map, &wake, processor, block));
    let (tx, requests) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else {
                break;
            };
            if tx.send(line).is_err() {
                break;
            }
        }
        // Dropping `tx` tells the main thread the pipe closed.
    });
    let mut server = Server {
        instance,
        out,
        requests,
        name: info.name.clone(),
        latency,
        quiet: HashMap::new(),
        last_tick: Instant::now(),
        window: None,
        pulse,
    };
    #[cfg(target_os = "macos")]
    crate::mac::run(Box::new(move || server.tick()));
    #[cfg(not(target_os = "macos"))]
    loop {
        server.tick();
        std::thread::sleep(Duration::from_millis(4));
    }
}

#[cfg(test)]
mod tests {
    use super::{editor_capable, EditorOs};

    #[test]
    fn editors_require_a_supported_os_and_a_view() {
        assert!(editor_capable(EditorOs::Linux, true, true));
        assert!(!editor_capable(EditorOs::Linux, false, true));
        assert!(!editor_capable(EditorOs::Linux, true, false));
        assert!(editor_capable(EditorOs::Macos, true, true));
        assert!(editor_capable(EditorOs::Windows, false, true));
    }
}
