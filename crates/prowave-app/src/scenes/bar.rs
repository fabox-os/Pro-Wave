//! The control bar and its windows: the Toolbar with every button lit and the transport
//! recording, a large display mode, Go to Position and Customize Toolbar.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::TrackKind;
use prowave_studio::control_bar::LcdMode;
use prowave_studio::session::Session;

use super::session;
use crate::shell::Shell;

/// The shell on `session` once it has been changed by `set_up`.
fn shell(
    window: &mut Window,
    cx: &mut App,
    session: Session,
    set_up: impl FnOnce(&mut Session),
) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    shell.update(cx, |shell, cx| {
        shell.focus(window, cx);
        shell.change(set_up, window, cx);
    });
    shell.into()
}

pub(super) fn lit(window: &mut Window, cx: &mut App) -> AnyView {
    shell(window, cx, session::session(), |s| {
        let (p, ui) = (&mut s.project, &mut s.ui);
        // An instrument track records without an audio input.
        p.selected_track = p.add_track(TrackKind::Instrument);
        (p.playing, p.recording, p.cycle) = (true, true, true);
        (p.metronome, p.count_in) = (true, true);
        p.position_beats = 49.25;
        (ui.low_latency.on, ui.show_toolbar) = (true, true);
        (ui.cpu_load, ui.hd_load) = (0.55, 0.95);
    })
}

pub(super) fn beats(window: &mut Window, cx: &mut App) -> AnyView {
    shell(window, cx, session::session(), |s| {
        s.ui.lcd_mode = LcdMode::BeatsAndProject;
        s.project.position_beats = 200.0;
    })
}

pub(super) fn goto(window: &mut Window, cx: &mut App) -> AnyView {
    shell(window, cx, session::session(), |s| {
        let ui = &mut s.ui;
        prowave_studio::menus::apply("Go to Position…", &mut s.project, ui);
    })
}

pub(super) fn customize(window: &mut Window, cx: &mut App) -> AnyView {
    shell(window, cx, session::session(), |s| {
        let ui = &mut s.ui;
        prowave_studio::menus::apply("Customize Toolbar…", &mut s.project, ui);
    })
}
