//! The Mixer and the inspector on a song that uses them: effects, sends and their aux strips, a
//! group, a VCA, automation, and a selected region with both inspector boxes open.

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::{AutoMode, Insert, Project, SendSlot, TrackKind};
use prowave_engine::spatial::Role;
use prowave_engine::{FxKind, SendTap};
use prowave_studio::editor_pane::Pane;
use prowave_studio::mixer::slot_menus;
use prowave_studio::session::Session;
use prowave_studio::Bottom;

use super::session::over;
use crate::shell::Shell;

/// The demo song, set up so that every row of a strip has something in it.
pub(super) fn song(more: usize) -> Session {
    let mut p = Project::demo();
    for _ in 0..more {
        p.add_track(TrackKind::Audio);
    }
    let effects = |kinds: &[FxKind]| kinds.iter().map(|&k| Insert::new(k)).collect::<Vec<_>>();
    let count = p.tracks.len();
    for (i, t) in p.tracks.iter_mut().enumerate() {
        t.inserts = match i % 3 {
            0 => effects(&[FxKind::ChannelEq, FxKind::Compressor]),
            1 => effects(&[FxKind::ChannelEq]),
            _ => Vec::new(),
        };
    }
    for i in 0..count.min(3) {
        let before = slot_menus::send_buses(&p, i);
        p.tracks[i].sends.push(SendSlot {
            bus: Some(1 + (i as u16 % 2)),
            level: 0.6,
            pre: i == 1,
            tap: SendTap::default(),
        });
        slot_menus::add_auxes_for_new_sends(&mut p, i, &before);
    }
    if let Some(group) = p.add_group("Drums") {
        p.assign_group(0, Some(group));
        p.assign_group(1, Some(group));
    }
    p.add_track(TrackKind::Vca);
    p.master_inserts = effects(&[FxKind::Compressor]);
    p.tracks[0].stereo_width = Some(0.6);
    p.tracks[1].auto.mode = AutoMode::Touch;
    p.tracks[1].volume_db = -4.5;
    p.tracks[2].mute = true;
    let played = p.tracks.iter().position(|t| !t.regions.is_empty());
    let mut session = over(p);
    if let Some(track) = played {
        session.project.selected_track = track;
        session.ui.tracks.selected = Some((track, 0));
    }
    session
}

fn view(session: Session, cx: &mut App) -> AnyView {
    cx.new(|cx| Shell::new(session, cx)).into()
}

/// The Mixer and the inspector with its boxes open.
pub(super) fn mixer(_: &mut Window, cx: &mut App) -> AnyView {
    let mut session = song(0);
    session.ui.inspector.track_open = true;
    session.ui.inspector.more_open = true;
    view(session, cx)
}

/// Sixty-four tracks in the Mixer.
pub(super) fn heavy(_: &mut Window, cx: &mut App) -> AnyView {
    view(song(60), cx)
}

/// A shell on `session` with its floating windows open, as a change to it opens them.
fn with_windows(session: Session, window: &mut Window, cx: &mut App) -> AnyView {
    let shell = cx.new(|cx| Shell::new(session, cx));
    let opened = shell.clone();
    window.defer(cx, move |window, cx| {
        opened.update(cx, |shell, cx| shell.change(|_| {}, window, cx));
    });
    shell.into()
}

/// The Mixer in a window of its own.
pub(super) fn floating(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = song(0);
    session.ui.mixer_window.open = true;
    with_windows(session, window, cx)
}

/// Smart Controls with its mapping view.
pub(super) fn smart(_: &mut Window, cx: &mut App) -> AnyView {
    let mut session = song(0);
    session.ui.bottom = Bottom::Pane(Pane::SmartControls);
    session.ui.smart.mapping = true;
    view(session, cx)
}

/// The room of Dolby Atmos: its window and the panner of the selected track.
pub(super) fn atmos(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = song(0);
    let p = &mut session.project;
    p.atmos.on = true;
    let track = p.selected_track;
    p.tracks[track].params.spatial.role = Role::Surround;
    p.tracks[track].params.spatial.position = [-0.4, 0.5, 0.3];
    session.ui.file_menu.atmos.settings = true;
    session.ui.file_menu.atmos.panner = Some(track);
    with_windows(session, window, cx)
}

/// Mix > Edit Groups.
pub(super) fn groups(window: &mut Window, cx: &mut App) -> AnyView {
    let mut session = song(0);
    session.ui.show_groups = true;
    with_windows(session, window, cx)
}
