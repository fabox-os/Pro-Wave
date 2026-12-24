//! The plug-in windows, over the Mixer they were opened from.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::Insert;
use prowave_engine::FxKind;
use prowave_studio::plugin_ui_prefs::PluginUiMode;
use prowave_studio::plugin_windows::LinkMode;
use prowave_studio::session::Session;

use super::console::song;
use crate::shell::Shell;

/// The Channel EQ with bands set so that there is a curve to see.
fn equalized() -> Insert {
    use prowave_fx::channel_eq::{index, FREQ, GAIN, ON, Q};
    let mut insert = Insert::new(FxKind::ChannelEq);
    for (band, field, value) in [
        (0, ON, 1.0),
        (0, FREQ, 60.0),
        (2, GAIN, 4.5),
        (2, FREQ, 220.0),
        (3, GAIN, -6.0),
        (3, FREQ, 900.0),
        (3, Q, 2.5),
        (5, GAIN, 3.0),
        (5, FREQ, 4_500.0),
        (6, GAIN, -3.0),
    ] {
        insert.params[index(band, field)] = value;
    }
    insert
}

/// The demo song with `inserts` on its first track, and the window of the first open.
fn session(inserts: Vec<Insert>) -> Session {
    let mut session = song(0);
    session.project.tracks[0].inserts = inserts;
    session.project.selected_track = 0;
    session.ui.mixer.fx_window = Some((0, 0));
    session
}

/// A shell on `session` whose windows open once it is in its window, then changed by
/// `after` one step at a time.
fn view(
    session: Session,
    after: Vec<fn(&mut Session)>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    let opened = shell.clone();
    window.defer(cx, move |window, cx| {
        opened.update(cx, |shell, cx| {
            shell.change(|_| {}, window, cx);
            for step in after {
                shell.change(step, window, cx);
            }
        });
    });
    shell.into()
}

fn one(insert: Insert, window: &mut Window, cx: &mut App) -> AnyView {
    view(session(vec![insert]), Vec::new(), window, cx)
}

/// See [`super::plugin_song`].
pub(super) fn several(windows: usize) -> Session {
    let mut session = session(vec![
        equalized(),
        Insert::new(FxKind::Compressor),
        Insert::new(FxKind::ChromaVerb),
    ]);
    session.ui.mixer.plugin_windows.link = LinkMode::Off;
    let analyzer = prowave_studio::fx_curves::Analyzer::Post;
    session.ui.mixer.eq_analyzers.insert((0, 0), analyzer);
    if windows == 0 {
        session.ui.mixer.fx_window = None;
    }
    session
}

pub(super) fn channel_eq(window: &mut Window, cx: &mut App) -> AnyView {
    one(equalized(), window, cx)
}

pub(super) fn compressor(window: &mut Window, cx: &mut App) -> AnyView {
    let mut insert = Insert::new(FxKind::Compressor);
    insert.params[0] = -24.0;
    insert.params[1] = 4.0;
    insert.params[4] = 6.0;
    one(insert, window, cx)
}

pub(super) fn amp(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::Amp), window, cx)
}

pub(super) fn grouped(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::ChromaVerb), window, cx)
}

pub(super) fn rack(window: &mut Window, cx: &mut App) -> AnyView {
    one(Insert::new(FxKind::MultiComp), window, cx)
}

pub(super) fn controls(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = session(vec![Insert::new(FxKind::Delay)]);
    let windows = &mut session.ui.mixer.plugin_windows;
    windows.ask(Some(PluginUiMode::Sliders));
    view(session, Vec::new(), window, cx)
}

/// Link off: a window for each.
pub(super) fn two(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = session(vec![
        Insert::new(FxKind::Compressor),
        Insert::new(FxKind::Overdrive),
    ]);
    session.ui.mixer.plugin_windows.link = LinkMode::Off;
    let second: fn(&mut Session) = |s| s.ui.mixer.fx_window = Some((0, 1));
    view(session, vec![second], window, cx)
}
