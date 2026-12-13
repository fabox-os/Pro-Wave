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

/// Drags vertically at the centre of the plug-in's own view window (where a knob would
/// be) and reports the view window's event mask and whether any parameter moved.
/// Returns (event_mask, moved_any_param).
/// Knob/control centres for MOI, as fractions of the view size (read off its screenshot).
const MOI_POINTS: [(f64, f64); 9] = [
    (0.08, 0.363),
    (0.21, 0.363),
    (0.35, 0.363),
    (0.488, 0.363),
    (0.627, 0.363),
    (0.765, 0.363),
    (0.914, 0.363),
    (0.493, 0.707),
    (0.253, 0.934),
];

fn drag_knob(
    title: &str,
    instance: &prowave_plugin_host::Instance,
    points: &[(f64, f64)],
) -> (i64, bool) {
    let before: Vec<f32> = instance
        .params()
        .iter()
        .enumerate()
        .map(|(i, _)| instance.param(i))
        .collect();
    // Drags each point vertically with real (XTest) pointer events. XWayland/Mutter does
    // not always land an absolute motion where asked, so each move is retried until
    // XQueryPointer verifies the pointer is over the target before pressing.
    let script = r#"
import ctypes, sys, time
x11 = ctypes.CDLL("libX11.so.6")
xtst = ctypes.CDLL("libXtst.so.6")
x11.XOpenDisplay.restype = ctypes.c_void_p
d = x11.XOpenDisplay(None)
ERRTAG = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)(lambda disp, ev: 0)
x11.XSetErrorHandler(ctypes.c_void_p(ctypes.cast(ERRTAG, ctypes.c_void_p).value))
assert d, "no display"
PTS = [tuple(map(float, p.split(","))) for p in sys.argv[2].split(";") if p]
def name_of(w):
    s = ctypes.c_char_p()
    x11.XFetchName(ctypes.c_void_p(d), ctypes.c_ulong(w), ctypes.byref(s))
    if s.value:
        v = s.value.decode(errors="replace"); x11.XFree(s); return v
    return ""
def children(w):
    root, parent, ch, n = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.POINTER(ctypes.c_ulong)(), ctypes.c_uint()
    out = []
    if x11.XQueryTree(ctypes.c_void_p(d), ctypes.c_ulong(w), ctypes.byref(root), ctypes.byref(parent), ctypes.byref(ch), ctypes.byref(n)):
        out = [ch[i] for i in range(n.value)]
        if ch: x11.XFree(ch)
    return out
def geom(w):
    root, x, y, ww, hh, bw, dep = (ctypes.c_ulong(), ctypes.c_int(), ctypes.c_int(), ctypes.c_uint(), ctypes.c_uint(), ctypes.c_uint(), ctypes.c_uint())
    x11.XGetGeometry(ctypes.c_void_p(d), ctypes.c_ulong(w), ctypes.byref(root), ctypes.byref(x), ctypes.byref(y), ctypes.byref(ww), ctypes.byref(hh), ctypes.byref(bw), ctypes.byref(dep))
    return x.value, y.value, ww.value, hh.value
def walk(w, depth, out):
    for c in children(w):
        out.append((c, depth))
        walk(c, depth+1, out)
root = x11.XDefaultRootWindow(ctypes.c_void_p(d))
wins = []
walk(root, 0, wins)
matches = [(w,dep) for (w,dep) in wins if name_of(w) == sys.argv[1]]
top = max(matches, key=lambda t: t[1])[0]
parent = None
for c in children(top):
    x,y,w,h = geom(c)
    if h > 40:
        parent = c; break
assert parent, "no content parent"
views = children(parent)
view = max(views, key=lambda w: geom(w)[2]*geom(w)[3]) if views else parent
buf = (ctypes.c_char * 256)()
r = x11.XGetWindowAttributes(ctypes.c_void_p(d), ctypes.c_ulong(view), buf)
mask = ctypes.cast(buf, ctypes.POINTER(ctypes.c_long))[12] if r else -1
print(f"VIEW {hex(view)} mask={mask:#x}")
x, y, w, h = geom(view)
rx, ry = ctypes.c_int(), ctypes.c_int()
x11.XTranslateCoordinates(ctypes.c_void_p(d), ctypes.c_ulong(view), ctypes.c_ulong(root), 0, 0, ctypes.byref(rx), ctypes.byref(ry), ctypes.byref(ctypes.c_ulong()))
time.sleep(1.5)  # some plug-ins start their event handling a moment after opening
for (fx, fy) in PTS:
    px_, py_ = int(w*fx), int(h*fy)
    cx, cy = rx.value + px_, ry.value + py_
    verified = False
    for attempt in range(25):
        xtst.XTestFakeMotionEvent(ctypes.c_void_p(d), 0, cx, cy, 0)
        x11.XFlush(ctypes.c_void_p(d))
        time.sleep(0.09)
        wx, wy = ctypes.c_int(), ctypes.c_int()
        x11.XQueryPointer(ctypes.c_void_p(d), ctypes.c_ulong(view), ctypes.byref(ctypes.c_ulong()), ctypes.byref(ctypes.c_ulong()), ctypes.byref(ctypes.c_int()), ctypes.byref(ctypes.c_int()), ctypes.byref(wx), ctypes.byref(wy), ctypes.byref(ctypes.c_uint()))
        if abs(wx.value - px_) <= 6 and abs(wy.value - py_) <= 6:
            verified = True
            break
    print(f"AT {fx},{fy}: verified={verified} win=({wx.value},{wy.value}) want=({px_},{py_})")
    if not verified:
        continue
    xtst.XTestFakeButtonEvent(ctypes.c_void_p(d), 1, True, 0)
    x11.XFlush(ctypes.c_void_p(d))
    time.sleep(0.15)
    for i in range(1, 13):
        xtst.XTestFakeMotionEvent(ctypes.c_void_p(d), 0, cx, cy - i*5, 0)
        x11.XFlush(ctypes.c_void_p(d))
        time.sleep(0.025)
    xtst.XTestFakeButtonEvent(ctypes.c_void_p(d), 1, False, 0)
    x11.XFlush(ctypes.c_void_p(d))
    time.sleep(0.3)
print("DRAGGED")
"#;
    let points_arg = points
        .iter()
        .map(|(fx, fy)| format!("{fx},{fy}"))
        .collect::<Vec<_>>()
        .join(";");
    let out = std::process::Command::new("python3")
        .args(["-c", script, title, &points_arg])
        .output();
    let mut mask = -1i64;
    if let Ok(out) = &out {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            println!("{title}: {line}");
            if let Some(hex) = line.split("mask=").nth(1) {
                mask = i64::from_str_radix(
                    hex.split_whitespace()
                        .next()
                        .unwrap_or("0")
                        .trim_start_matches("0x"),
                    16,
                )
                .unwrap_or(-1);
            }
        }
        if !out.stderr.is_empty() {
            println!(
                "{title}: python stderr: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }
    std::thread::sleep(Duration::from_millis(700));
    let changed: Vec<String> = instance
        .params()
        .iter()
        .enumerate()
        .filter(|(i, _)| (instance.param(*i) - before[*i]).abs() > 0.01)
        .map(|(i, p)| {
            format!(
                "{}: {} {:.3}->{:.3}",
                i,
                p.name,
                before[i],
                instance.param(i)
            )
        })
        .collect();
    println!("{title}: changed params: {changed:?}");
    (mask, !changed.is_empty())
}

#[test]
#[ignore = "needs MOI installed on this machine, and a screen"]
fn moi_knob_drag_moves_a_parameter() {
    let path = Path::new("/home/david/.vst3/13x MOI.vst3");
    if !path.exists() {
        return;
    }
    let found = scan_file(Format::Vst3, path).expect("scan");
    let Some(info) = found.iter().find(|i| i.name.contains("MOI")) else {
        return;
    };
    let instance = load_sandboxed(info, 48_000.0, 64, program()).expect("loads sandboxed");
    assert!(instance.has_editor(), "MOI reports an editor");
    instance.open_editor("VST3 MOI", false);
    assert!(wait_open(&instance), "MOI editor opens");
    println!(
        "MOI params ({}): {}",
        instance.params().len(),
        instance
            .params()
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{i}:{}={:.3}", p.name, instance.param(i)))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let (mask, moved) = drag_knob("VST3 MOI", &instance, &MOI_POINTS);
    println!("MOI: view event mask={mask:#x} knob moved a parameter: {moved}");
    // ButtonPress (0x4) | ButtonRelease (0x8) | PointerMotion (0x40) must be selected by
    // the plug-in's view, or its knobs can never see the pointer.
    assert_eq!(mask & 0x4C, 0x4C, "the view selects button + motion events");
    assert!(moved, "dragging the centre knob changed no parameter");
    instance.close_editor();
}

#[test]
#[ignore = "needs LSP installed on this machine, and a screen"]
fn lsp_vst3_knob_drag_moves_a_parameter() {
    let path = Path::new("/home/david/.vst3/lsp-plugins.vst3");
    if !path.exists() {
        return;
    }
    let found = scan_file(Format::Vst3, path).expect("scan");
    let Some(info) = found
        .iter()
        .find(|i| i.name.contains("Profiler") && i.name.contains("Stereo"))
    else {
        return;
    };
    let instance = load_sandboxed(info, 48_000.0, 64, program()).expect("loads sandboxed");
    assert!(instance.has_editor(), "LSP Profiler reports an editor");
    instance.open_editor("VST3 LSP", false);
    assert!(wait_open(&instance), "LSP Profiler editor opens");
    // Profiler's knobs (Frequency, Amplitude, Offset, Max Latency) from its screenshot.
    let points = [(0.039, 0.82), (0.141, 0.82), (0.56, 0.626), (0.387, 0.82)];
    let (mask, moved) = drag_knob("VST3 LSP", &instance, &points);
    println!("LSP VST3: view event mask={mask:#x} knob moved a parameter: {moved}");
    assert!(
        moved,
        "dragging over the LSP Profiler UI changed no parameter"
    );
    instance.close_editor();
}

#[test]
#[ignore = "needs NeuralNote installed on this machine, and a screen"]
fn neuralnote_vst3_knob_drag_moves_a_parameter() {
    let path = Path::new("/home/david/.vst3/NeuralNote.vst3");
    if !path.exists() {
        return;
    }
    let found = scan_file(Format::Vst3, path).expect("scan");
    let Some(info) = found.iter().find(|i| i.name.contains("Neural")) else {
        return;
    };
    let instance = load_sandboxed(info, 48_000.0, 64, program()).expect("loads sandboxed");
    assert!(instance.has_editor(), "NeuralNote reports an editor");
    instance.open_editor("VST3 NN", false);
    assert!(wait_open(&instance), "NeuralNote editor opens");
    // The ORIG/MIDI blend and volume sliders in the top bar (see the saved screenshot).
    let points = [(0.675, 0.042), (0.80, 0.042)];
    let (mask, moved) = drag_knob("VST3 NN", &instance, &points);
    println!("NN VST3: view event mask={mask:#x} knob moved a parameter: {moved}");
    assert!(
        moved,
        "dragging over the NeuralNote UI changed no parameter"
    );
    instance.close_editor();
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
