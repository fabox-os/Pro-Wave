//! Smart Tempo Editor commands.
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::smart_tempo_editor::ops;
use crate::smart_tempo_editor::ops::Shown;
use crate::ViewState;

const GROUP: &str = "Smart Tempo";

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.cmd("tempo.tap", "Tap Tempo in Smart Tempo Editor", |p, s| {
        with(ops::shown(p, s), s, ops::tap);
    });
    reg.cmd("tempo.tap_downbeat", "Tap Downbeat", |p, s| {
        with(ops::shown(p, s), s, ops::tap_downbeat);
    });
    reg.cmd(
        "tempo.downbeat_here",
        "Set Downbeat to Playhead Position",
        |p, s| {
            with(ops::shown(p, s), s, ops::downbeat_here);
        },
    );
    reg.cmd(
        "tempo.scroll_left",
        "Scroll Smart Tempo Editor Left",
        |p, s| {
            with(ops::shown(p, s), s, |s, at| ops::scroll(s, at, false));
        },
    )
    .repeats();
    reg.cmd(
        "tempo.scroll_right",
        "Scroll Smart Tempo Editor Right",
        |p, s| {
            with(ops::shown(p, s), s, |s, at| ops::scroll(s, at, true));
        },
    )
    .repeats();
    reg.cmd(
        "tempo.center",
        "Center Smart Tempo Editor on Playhead",
        |p, s| {
            with(ops::shown(p, s), s, ops::center);
        },
    );
    reg.cmd(
        "tempo.zoom_all",
        "Zoom All in Smart Tempo Editor",
        |p, s| {
            with(ops::shown(p, s), s, |s, _| s.tracks.tempo_editor.zoom = 0.0);
        },
    );
    reg.cmd(
        "tempo.select_to_playhead",
        "Select from Start to Playhead",
        |p, s| {
            with(ops::shown(p, s), s, |s, at| {
                ops::select(s, 0.0, at.playhead)
            });
        },
    );
    reg.cmd(
        "tempo.select_from_playhead",
        "Select from Playhead to End",
        |p, s| {
            with(ops::shown(p, s), s, |s, at| {
                ops::select(s, at.playhead, at.secs)
            });
        },
    );
    reg.cmd("tempo.half", "Half Tempo", |p, s| {
        with(ops::shown(p, s), s, |s, _| {
            s.tracks.tempo_editor.beats_mut().halve()
        });
    });
    reg.cmd("tempo.double", "Double Tempo", |p, s| {
        with(ops::shown(p, s), s, |s, _| {
            s.tracks.tempo_editor.beats_mut().double()
        });
    });
    reg.cmd(
        "tempo.average",
        "Set Average Tempo for Selection",
        |p, s| {
            with(ops::shown(p, s), s, |s, _| ops::average(s));
        },
    );
    reg.cmd(
        "tempo.extend_first",
        "Extend First Tempo in Selection to Beginning",
        |p, s| with(ops::shown(p, s), s, |s, at| ops::extend(s, at, false)),
    );
    reg.cmd(
        "tempo.extend_last",
        "Extend Last Tempo in Selection to End",
        |p, s| with(ops::shown(p, s), s, |s, at| ops::extend(s, at, true)),
    );
}

fn with(shown: Option<Shown>, s: &mut ViewState, run: impl FnOnce(&mut ViewState, Shown)) {
    if let Some(at) = shown {
        run(s, at);
    }
}
