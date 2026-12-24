//! A folder of the test's own with sound files and Apple Loops in it, a session that keeps its
//! settings there, and what the browser tests do beyond a click.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, Task, VisualTestContext};
use prowave_document::apple_loops::LOOP_UUID;
use prowave_gpui::shell::{PickFile, Shell};
use prowave_studio::session::Session;

use super::{center, pass};

/// A tenth of a second of silence, 48 kHz mono.
pub fn write_wav(path: &Path) {
    let samples = 4_800_u32;
    let data = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&96_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    bytes.resize(bytes.len() + data as usize, 0);
    std::fs::write(path, bytes).expect("a wav file");
}

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = kind.to_vec();
    v.extend_from_slice(&(body.len() as i64).to_be_bytes());
    v.extend_from_slice(body);
    v
}

/// An Apple Loop of four beats in two seconds, with `tags`; a green one holds a note as MIDI.
pub fn write_loop(path: &Path, category: &str, genre: &str, green: bool) {
    let mut desc = 44_100.0_f64.to_be_bytes().to_vec();
    desc.extend_from_slice(b"lpcm");
    // Big-endian integers, packed: 4 bytes a frame of 16-bit stereo.
    for field in [0_u32, 4, 1, 2, 16] {
        desc.extend_from_slice(&field.to_be_bytes());
    }
    let mut meta = LOOP_UUID.to_vec();
    let pairs = [
        ("category", category),
        ("genre", genre),
        ("beat count", "4"),
        ("key signature", "A"),
        ("key type", "minor"),
    ];
    meta.extend_from_slice(&(pairs.len() as u32).to_be_bytes());
    for (key, value) in pairs {
        for text in [key, value] {
            meta.extend_from_slice(text.as_bytes());
            meta.push(0);
        }
    }
    let mut audio = vec![0_u8; 4];
    audio.extend(vec![0_u8; 4 * 88_200]);
    let mut bytes = b"caff\0\x01\0\0".to_vec();
    bytes.extend(chunk(b"desc", &desc));
    bytes.extend(chunk(b"data", &audio));
    bytes.extend(chunk(b"uuid", &meta));
    if green {
        // One C4 of one beat at 480 ticks a beat.
        let events: &[u8] = &[0, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0, 0xFF, 0x2F, 0];
        let mut midi = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
        midi.extend_from_slice(&(events.len() as u32).to_be_bytes());
        midi.extend_from_slice(events);
        bytes.extend(chunk(b"midi", &midi));
    }
    std::fs::write(path, bytes).expect("a loop");
}

/// A session whose patches, sounds and remembered loop folder are in `dir`, which holds the
/// loops to browse.
pub fn session(dir: &Path) -> Session {
    let mut session = prowave_gpui::scenes::session();
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).expect("a folder");
    let remembered = settings.join("loop-folder");
    std::fs::write(&remembered, dir.display().to_string()).expect("written");
    session.ui.browser.loops.folder_file = Some(remembered);
    session.ui.library.patch_dir = Some(settings.join("patches"));
    session.ui.library.sound_dir = Some(settings.join("sounds"));
    session
}

/// Lets the window's ticks run until `done`, while a thread reads a folder.
pub fn wait(
    cx: &mut VisualTestContext,
    what: &str,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        pass(cx, 50);
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "waited for {what}");
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// Drags the pointer from what is drawn as `from` to `to`, with the left button.
pub fn drag_to(cx: &mut VisualTestContext, from: &str, to: Point<Pixels>) {
    let at = center(cx, from);
    let none = Modifiers::none();
    cx.simulate_mouse_move(at, None, none);
    cx.simulate_mouse_down(at, MouseButton::Left, none);
    for part in 1..=4 {
        let part = part as f32 / 4.0;
        let step = gpui::point(at.x + (to.x - at.x) * part, at.y + (to.y - at.y) * part);
        cx.simulate_mouse_move(step, MouseButton::Left, none);
        cx.run_until_parked();
    }
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
}

/// A double-click on what is drawn as `name`.
pub fn double_click(cx: &mut VisualTestContext, name: &str) {
    let at = center(cx, name);
    let none = Modifiers::none();
    cx.simulate_mouse_move(at, None, none);
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            modifiers: none,
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position: at,
            button: MouseButton::Left,
            modifiers: none,
            click_count,
        });
    }
    cx.run_until_parked();
}

/// What the file dialogs answer next, one after another; with none left they are cancelled.
#[derive(Default)]
pub struct Dialogs {
    pub asked: usize,
    pub answers: Vec<PathBuf>,
}

pub fn dialogs(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Rc<RefCell<Dialogs>> {
    let dialogs = Rc::new(RefCell::new(Dialogs::default()));
    let seen = dialogs.clone();
    let pick: PickFile = Rc::new(move |_, _, _| {
        let mut dialogs = seen.borrow_mut();
        dialogs.asked += 1;
        let answer = (!dialogs.answers.is_empty()).then(|| dialogs.answers.remove(0));
        Task::ready(answer)
    });
    shell.update(cx, |shell, _| shell.set_file_dialogs(pick));
    dialogs
}
