//! Installed plug-ins' own editors on the real X display: they must report an editor, open
//! it, close it both ways (the host's close message and the window manager's WM_DELETE —
//! the X button), and leave the plug-in alive. This is the path the app takes sandboxed;
//! in-process tests cannot reach it (a local instance has no editor by design).
//!
//! Run with DISPLAY set:
//! `cargo test -p prowave-plugin-host --test editor_window -- --ignored --nocapture`
#![cfg(unix)]

use prowave_plugin_host::{load_sandboxed, scan_file, Format, PluginInfo};
use std::path::Path;
use std::time::{Duration, Instant};

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_prowave-plugin-host"))
}

fn wait_open(instance: &prowave_plugin_host::Instance) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if instance.editor_open() {
            return true;
        }
        if instance.crashed() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn wait_closed(instance: &prowave_plugin_host::Instance) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if !instance.editor_open() {
            return true;
        }
        if instance.crashed() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Sends WM_DELETE_WINDOW (what the window's close button sends) to the client window
/// titled `label`, via a small python/libX11 script: the deepest tree window with that
/// title is the client, not the window manager's frame.
fn wm_delete(label: &str) -> bool {
    let script = r#"
import ctypes, sys
x11 = ctypes.CDLL("libX11.so.6")
x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XDefaultRootWindow.restype = ctypes.c_ulong
x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
d = x11.XOpenDisplay(None)
assert d, "no display"
class ClientMessageData(ctypes.Union):
    _fields_ = [("l", ctypes.c_long * 5)]
def name_of(w):
    s = ctypes.c_char_p()
    x11.XFetchName(ctypes.c_void_p(d), ctypes.c_ulong(w), ctypes.byref(s))
    if s.value:
        v = s.value.decode(errors="replace")
        x11.XFree(s)
        return v
    return ""
def walk(w, depth, out):
    root, parent, children, n = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.POINTER(ctypes.c_ulong)(), ctypes.c_uint()
    if x11.XQueryTree(ctypes.c_void_p(d), ctypes.c_ulong(w), ctypes.byref(root), ctypes.byref(parent), ctypes.byref(children), ctypes.byref(n)):
        for i in range(n.value):
            c = children[i]
            out.append((c, depth))
            walk(c, depth + 1, out)
        if children:
            x11.XFree(children)
wins = []
walk(x11.XDefaultRootWindow(d), 0, wins)
matches = [(w, dep) for (w, dep) in wins if name_of(w) == sys.argv[1]]
assert matches, "window not found"
target = max(matches, key=lambda t: t[1])[0]
atom = x11.XInternAtom(ctypes.c_void_p(d), b"WM_DELETE_WINDOW", 0)
# The ICCCM form: WM_PROTOCOLS message type, WM_DELETE_WINDOW in data[0].
protocols = x11.XInternAtom(ctypes.c_void_p(d), b"WM_PROTOCOLS", 0)
class ClientMessageEvent(ctypes.Structure):
    _fields_ = [
        ("type", ctypes.c_int), ("serial", ctypes.c_long), ("send_event", ctypes.c_int),
        ("display", ctypes.c_void_p), ("window", ctypes.c_ulong),
        ("message_type", ctypes.c_ulong), ("format", ctypes.c_int),
        ("data", ClientMessageData),
    ]
ev = ClientMessageEvent()
ev.type = 33
ev.send_event = 1
ev.display = d
ev.window = target
ev.message_type = protocols
ev.format = 32
ev.data.l[0] = atom
x11.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
x11.XSendEvent(ctypes.c_void_p(d), ctypes.c_ulong(target), 0, 0, ctypes.byref(ev))
x11.XFlush(ctypes.c_void_p(d))
"#;
    std::process::Command::new("python3")
        .args(["-c", script, label])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn check(label: &str, info: &PluginInfo, problems: &mut Vec<String>) {
    let fail = |problems: &mut Vec<String>, why: String| {
        println!("{label}: FAIL {why}");
        problems.push(format!("{label}: {why}"));
    };
    let Ok(instance) = load_sandboxed(info, 48_000.0, 64, program()) else {
        fail(problems, "did not load sandboxed".into());
        return;
    };
    if !instance.has_editor() {
        fail(problems, "reports no editor".into());
        return;
    }
    instance.open_editor(label, false);
    if !wait_open(&instance) {
        fail(
            problems,
            format!("editor did not open (crashed={})", instance.crashed()),
        );
        return;
    }
    // Close the way the X button does.
    if !wm_delete(label) {
        fail(problems, "could not send WM_DELETE_WINDOW".into());
    } else if !wait_closed(&instance) {
        fail(
            problems,
            format!(
                "WM_DELETE did not close it (crashed={})",
                instance.crashed()
            ),
        );
        return;
    }
    if instance.crashed() {
        fail(problems, "plug-in process died closing the editor".into());
        return;
    }
    // And the host's own close message, reopening first.
    instance.open_editor(label, false);
    if wait_open(&instance) {
        instance.close_editor();
        if !wait_closed(&instance) || instance.crashed() {
            fail(
                problems,
                format!("host close failed (crashed={})", instance.crashed()),
            );
            return;
        }
    }
    println!("{label}: editor opens, WM-closes, host-closes, survives");
}

#[test]
#[ignore = "needs plug-ins installed on this machine, and a screen"]
fn installed_editors_open_close_and_survive() {
    let mut problems = Vec::new();
    let mut checked = 0usize;
    let one = |format: Format,
               path: &str,
               needle: &str,
               label: &str,
               problems: &mut Vec<String>,
               checked: &mut usize| {
        let path = Path::new(path);
        if !path.exists() {
            return;
        }
        if let Ok(found) = scan_file(format, path) {
            for info in found.iter().filter(|i| i.name.contains(needle)) {
                *checked += 1;
                check(label, info, problems);
            }
        }
    };
    // LV2 with a GtkUI (Calf): its own GTK window.
    one(
        Format::Lv2,
        "/usr/lib/lv2/calf.lv2",
        "Crusher",
        "Calf Crusher",
        &mut problems,
        &mut checked,
    );
    // LV2 with an X11UI.
    one(
        Format::Lv2,
        "/usr/lib/lv2/Noise Repellent.lv2",
        "Noise Repellent",
        "LV2 Noise Repellent",
        &mut problems,
        &mut checked,
    );
    // Direct Linux VST3s (JUCE-based ones used to die on an X error when embedding).
    one(
        Format::Vst3,
        "/usr/lib/vst3/Noise Repellent.vst3",
        "Noise Repellent",
        "VST3 Noise Repellent",
        &mut problems,
        &mut checked,
    );
    one(
        Format::Vst3,
        "/home/david/.vst3/lsp-plugins.vst3",
        "Profiler Stereo",
        "VST3 Profiler Stereo",
        &mut problems,
        &mut checked,
    );
    one(
        Format::Vst3,
        "/home/david/.vst3/NeuralNote.vst3",
        "NeuralNote",
        "VST3 NeuralNote",
        &mut problems,
        &mut checked,
    );
    one(
        Format::Vst3,
        "/home/david/.vst3/13x MOI.vst3",
        "MOI",
        "VST3 MOI",
        &mut problems,
        &mut checked,
    );
    assert!(checked > 0, "no known plug-ins were found to check");
    assert!(
        problems.is_empty(),
        "{} editor problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
