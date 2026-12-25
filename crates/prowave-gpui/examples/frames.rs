//! What a frame costs, of the Piano Roll and the Score Editor with a region of 5 000 notes, of
//! the Step Sequencer, audio, tempo and step editors with heavy songs, of long lists, and
//! of the Tracks area with many tracks of automation: a redraw of the whole window, and the
//! ticks of a playing transport.
//!
//! `cargo run --release -p prowave-gpui --example frames` (layout and paint on the processor,
//! no display server).

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod tool {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use anyhow::{Context as _, Result};
    use gpui::{px, size, AppContext, Entity};
    use prowave_gpui::scenes::{
        automated_song, editor_songs, face_songs, heavy_song, heavy_tracks, list_songs, long_score,
        loop_song, open_plugin, plugin_song, song_of, Root,
    };
    use prowave_gpui::shell::Shell;
    use prowave_studio::session::Session;
    use prowave_ui_kit::headless::Harness;

    const NOTES: usize = 5_000;
    const FRAMES: usize = 90;

    fn report(name: &str, mut times: Vec<Duration>) {
        times.sort_unstable();
        let at = |q: usize| times[(times.len() - 1) * q / 100].as_secs_f64() * 1000.0;
        println!(
            "{name}: median {:.1} ms, 95th {:.1} ms, most {:.1} ms",
            at(50),
            at(95),
            at(100)
        );
    }

    pub fn run() -> Result<()> {
        // The List Editors, each with more rows than are in view.
        for (name, song) in list_songs() {
            measure(name, song)?;
        }
        if std::env::args().any(|a| a == "lists") {
            return Ok(());
        }
        // The notes spread over a long region, part of them in view, and all of them in view.
        measure("5 000 notes over 64 bars", || heavy_song(NOTES))?;
        measure("5 000 notes over 16 bars, all in view", || {
            song_of(NOTES, 16.0, 24)
        })?;
        // The Score Editor: a long region, mostly out of view, a dense one, and page view.
        measure("Score: 5 000 notes over 250 bars", || {
            long_score(NOTES, 250.0, false)
        })?;
        measure("Score: 5 000 notes over 250 bars, page view", || {
            long_score(NOTES, 250.0, true)
        })?;
        measure("Score: 5 000 notes over 64 bars", || {
            long_score(NOTES, 64.0, false)
        })?;
        measure("Score: 200 notes over 64 bars", || {
            long_score(200, 64.0, false)
        })?;
        // The Step Sequencer, audio, tempo and step editors, each with more than is in view.
        for (name, song) in editor_songs() {
            measure(name, song)?;
        }
        if std::env::args().any(|a| a == "editors") {
            return Ok(());
        }
        measure("33 tracks, no automation shown", heavy_tracks)?;
        measure("33 tracks, 500 points on each lane", || {
            automated_song(500, false)
        })?;
        measure("33 tracks, 5 000 points on each lane", || {
            automated_song(5_000, false)
        })?;
        measure("the same with the global tracks", || {
            automated_song(5_000, true)
        })?;
        measure("the demo song with three effects, no window", || {
            plugin_song(0)
        })?;
        for windows in [1, 3] {
            let name = format!("the same with {windows} plug-in windows, the analyzer on");
            measure_with(&name, move || plugin_song(windows), windows)?;
        }
        for (face, song) in face_songs() {
            measure_with(&format!("the demo song with {face}'s window"), song, 1)?;
        }
        for loops in [100, 20_000] {
            let name = format!("the Loop Browser with {loops} loops");
            measure(&name, move || loop_song(loops))?;
            measure_typing(&name, loop_song(loops))?;
        }
        Ok(())
    }

    /// What a letter typed in the Loop Browser's search costs: the list worked out again and
    /// the window drawn.
    fn measure_typing(name: &str, song: Session) -> Result<()> {
        let mut harness = Harness::new()?;
        let cx = harness.context();
        let made: Rc<RefCell<Option<Entity<Shell>>>> = Rc::default();
        let slot = made.clone();
        let song = RefCell::new(Some(song));
        let window = cx.open_window(size(px(1470.0), px(920.0)), move |window, cx| {
            let session = song.borrow_mut().take().unwrap_or_else(|| loop_song(0));
            let shell = cx.new(|cx| Shell::new(session, cx));
            shell.update(cx, |shell, cx| shell.focus(window, cx));
            *slot.borrow_mut() = Some(shell.clone());
            cx.new(|_| Root(shell.into()))
        })?;
        let shell = made.borrow().clone().context("no shell")?;
        let window = window.into();
        cx.run_until_parked();
        let mut typed = Vec::new();
        for i in 0..FRAMES {
            let search = ["be", "bea", "ke", "swell", ""][i % 5];
            let start = Instant::now();
            cx.update_window(window, |_, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.change(|s| s.ui.browser.loops.search = search.into(), window, cx);
                });
            })?;
            cx.run_until_parked();
            typed.push(start.elapsed());
        }
        report(&format!("{name}: a letter typed in the search"), typed);
        Ok(())
    }

    fn measure(name: &str, song: impl Fn() -> Session + 'static) -> Result<()> {
        measure_with(name, song, 0)
    }

    /// The same with the windows of the first `windows` effects of the first track open.
    fn measure_with(
        name: &str,
        song: impl Fn() -> Session + 'static,
        windows: usize,
    ) -> Result<()> {
        println!("{name}");
        let mut harness = Harness::new()?;
        let cx = harness.context();
        let made: Rc<RefCell<Option<Entity<Shell>>>> = Rc::default();
        let slot = made.clone();
        let window = cx.open_window(size(px(1470.0), px(920.0)), move |window, cx| {
            let shell = cx.new(|cx| Shell::new(song(), cx));
            shell.update(cx, |shell, cx| {
                shell.focus(window, cx);
                shell.set_editor_height(440.0, cx);
                shell.change(|_| {}, window, cx);
            });
            *slot.borrow_mut() = Some(shell.clone());
            cx.new(|_| Root(shell.into()))
        })?;
        let shell = made.borrow().clone().context("no shell")?;
        let window = window.into();
        cx.simulate_window_scale_factor_change(window, 1.0);
        cx.run_until_parked();
        for slot in 1..windows {
            cx.update_window(window, |_, window, cx| {
                shell.update(cx, |shell, cx| {
                    shell.change(|s| open_plugin(s, slot), window, cx);
                });
            })?;
            cx.run_until_parked();
        }
        if windows > 0 {
            let open = cx.update(|cx| {
                let session = shell.read(cx).session();
                session.ui.mixer.plugin_windows.windows().len()
            });
            anyhow::ensure!(open == windows, "{open} windows open, not {windows}");
        }

        let mut whole = Vec::new();
        for _ in 0..FRAMES {
            let start = Instant::now();
            cx.update_window(window, |_, window, _| window.refresh())?;
            cx.run_until_parked();
            whole.push(start.elapsed());
        }
        report("idle, the whole window drawn again", whole);

        cx.update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.change(|s| s.project.playing = true, window, cx);
            });
        })?;
        cx.run_until_parked();
        let mut ticks = Vec::new();
        for _ in 0..FRAMES {
            let start = Instant::now();
            cx.advance_clock(Duration::from_millis(34));
            cx.run_until_parked();
            ticks.push(start.elapsed());
        }
        report("playing, one tick", ticks);
        let at = cx.update(|cx| shell.read(cx).session().project.position_beats);
        println!("the playhead reached beat {at:.1}");
        Ok(())
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn main() -> anyhow::Result<()> {
    tool::run()
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn main() {
    eprintln!("the headless harness renders on Linux only");
}
