//! Audio File Editor commands: selections, transport, anchor, backups and file edits.
use super::common::recording_transients;
use super::naming::ask;
use super::naming::What;
use super::Reg;
use crate::audio_editor::file_ops::anchor;
use crate::audio_editor::file_ops::apply;
use crate::audio_editor::file_ops::backup;
use crate::audio_editor::file_ops::beat_of;
use crate::audio_editor::file_ops::bounds;
use crate::audio_editor::file_ops::chosen;
use crate::audio_editor::file_ops::extent;
use crate::audio_editor::file_ops::new_region;
use crate::audio_editor::file_ops::play;
use crate::audio_editor::file_ops::revert;
use crate::audio_editor::file_ops::save_selection;
use crate::audio_editor::file_ops::search_peak;
use crate::audio_editor::file_ops::search_silence;
use crate::audio_editor::file_ops::select;
use crate::audio_editor::file_ops::step;
use crate::audio_editor::file_ops::trim_file;
use crate::audio_editor::file_ops::At;
use crate::audio_editor::file_ops::Edit;
use crate::flex_edit::audio_of;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Audio Editor";
const PLAIN: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };
const CTRL_ALT_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL_ALT
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    ctrl: true,
    alt: true,
    ..Modifiers::COMMAND
};
const ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::COMMAND
};
const SHIFT_CMD: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::AudioEditor);
    transport(&mut reg);
    selecting(&mut reg);
    editing(&mut reg);
}

/// Runs `f` on the region the editor shows.
fn on(p: &mut Project, s: &mut ViewState, f: impl FnOnce(&mut Project, &mut ViewState, At)) {
    if let Some(at) = crate::audio_editor::target(p, s) {
        f(p, s, at);
    }
}

fn transport(reg: &mut Reg) {
    reg.cmd("audio.play_all", "Play/Stop All", |p, s| {
        on(p, s, |p, s, at| {
            if let Some(a) = audio_of(p, at.0, at.1) {
                let path = a.file.path.clone();
                s.browser.preview.toggle_from_editor(&path);
            }
        });
    })
    .mac_key(CTRL_ALT_CMD, Key::Space);
    reg.cmd(
        "audio.play_to_anchor",
        "Play/Stop Region to Anchor",
        |p, s| {
            on(p, s, |p, _, at| {
                let part = extent(p, at).map_or((0.0, 0.0), |x| x.2);
                toggle(p, at, part.0, anchor(p, at));
            });
        },
    )
    .mac_key(CTRL_SHIFT, Key::ArrowLeft);
    reg.cmd(
        "audio.play_from_anchor",
        "Play/Stop Region from Anchor",
        |p, s| {
            on(p, s, |p, _, at| {
                let part = extent(p, at).map_or((0.0, 0.0), |x| x.2);
                toggle(p, at, anchor(p, at), part.1);
            });
        },
    )
    .mac_key(CTRL_SHIFT, Key::ArrowRight);
    reg.cmd("audio.go_anchor", "Go to Region Anchor", |p, s| {
        on(p, s, |p, _, at| {
            p.position_beats = beat_of(p, at, anchor(p, at)).max(0.0);
        });
    })
    .mac_key(CTRL_ALT, Key::ArrowDown);
    reg.cmd(
        "audio.lock_anchor",
        "Lock Position in Track when Moving Anchor",
        |_, s| s.audio_editor.lock_position = !s.audio_editor.lock_position,
    )
    .mac_key(CTRL, Key::A);
    reg.cmd("audio.search_peak", "Search Peak", |p, s| {
        on(p, s, search_peak);
    })
    .key(SHIFT, Key::P);
    reg.cmd("audio.search_silence", "Search Silence", |p, s| {
        on(p, s, search_silence);
    })
    .key(SHIFT, Key::S);
}

/// Stops the transport, or plays these seconds of the recording.
fn toggle(p: &mut Project, at: At, from: f64, to: f64) {
    if p.playing {
        p.playing = false;
    } else {
        play(p, at, from, to);
    }
}

/// Which end of the selection a transient command moves.
#[derive(Clone, Copy)]
enum End {
    Start,
    Finish,
    Both,
}

/// Moves the selection to the transient before or after.
fn to_transient(p: &mut Project, s: &mut ViewState, at: At, end: End, forward: bool) {
    let beats = recording_transients(p, s, at);
    let list = bounds(p, at, &beats);
    let Some((from, to)) = chosen(p, s, at) else {
        return;
    };
    let found = match end {
        End::Start => step(&list, from, forward)
            .filter(|&x| x < to)
            .map(|x| (x, to)),
        End::Finish => step(&list, to, forward)
            .filter(|&x| x > from)
            .map(|x| (from, x)),
        End::Both => step(&list, from, forward).and_then(|a| step(&list, a, true).map(|b| (a, b))),
    };
    if let Some((from, to)) = found {
        select(p, s, at, from, to);
    }
}

fn selecting(reg: &mut Reg) {
    reg.cmd(
        "audio.region_to_selection",
        "Region -> Selection",
        |p, s| {
            on(p, s, |p, s, at| {
                if let Some((_, _, part)) = extent(p, at) {
                    select(p, s, at, part.0, part.1);
                }
            });
        },
    )
    .key(PLAIN, Key::PageUp);
    reg.cmd(
        "audio.selection_to_region",
        "Selection -> Region",
        |p, s| {
            on(p, s, |p, s, at| {
                if let Some((from, to)) = chosen(p, s, at) {
                    crate::audio_editor_wave::trim(p, at, from, to);
                }
            });
        },
    )
    .key(PLAIN, Key::PageDown);
    reg.cmd(
        "audio.start_previous",
        "Set Selection Start to Previous Transient",
        |p, s| on(p, s, |p, s, at| to_transient(p, s, at, End::Start, false)),
    )
    .mac_key(SHIFT, Key::ArrowLeft);
    reg.cmd(
        "audio.start_next",
        "Set Selection Start to Next Transient",
        |p, s| on(p, s, |p, s, at| to_transient(p, s, at, End::Start, true)),
    )
    .mac_key(SHIFT, Key::ArrowRight);
    reg.cmd(
        "audio.end_previous",
        "Set Selection End to Previous Transient",
        |p, s| on(p, s, |p, s, at| to_transient(p, s, at, End::Finish, false)),
    )
    .mac_key(PLAIN, Key::ArrowLeft);
    reg.cmd(
        "audio.end_next",
        "Set Selection End to Next Transient",
        |p, s| on(p, s, |p, s, at| to_transient(p, s, at, End::Finish, true)),
    )
    .mac_key(PLAIN, Key::ArrowRight);
    reg.cmd(
        "audio.both_previous",
        "Selection Start and End to Previous Transient",
        |p, s| on(p, s, |p, s, at| to_transient(p, s, at, End::Both, false)),
    )
    .mac_key(SHIFT_CMD, Key::ArrowLeft);
    reg.cmd(
        "audio.both_next",
        "Selection Start and End to Next Transient",
        |p, s| on(p, s, |p, s, at| to_transient(p, s, at, End::Both, true)),
    )
    .mac_key(SHIFT_CMD, Key::ArrowRight);
    reg.cmd(
        "audio.both_previous_play",
        "Selection Start and End to Previous Transient and Play",
        |p, s| on(p, s, |p, s, at| select_and_play(p, s, at, false)),
    )
    .mac_key(ALT_CMD, Key::ArrowLeft);
    reg.cmd(
        "audio.both_next_play",
        "Selection Start and End to Next Transient and Play",
        |p, s| on(p, s, |p, s, at| select_and_play(p, s, at, true)),
    )
    .mac_key(ALT_CMD, Key::ArrowRight);
    reg.cmd(
        "audio.select_previous",
        "Select All Previous Samples",
        |p, s| {
            on(p, s, |p, s, at| {
                if let Some((_, to)) = chosen(p, s, at) {
                    select(p, s, at, 0.0, to);
                }
            });
        },
    )
    .mac_key(CTRL_ALT_SHIFT, Key::ArrowLeft);
    reg.cmd(
        "audio.select_following",
        "Select All Following Samples",
        |p, s| {
            on(p, s, |p, s, at| {
                if let (Some((from, _)), Some((_, total, _))) = (chosen(p, s, at), extent(p, at)) {
                    select(p, s, at, from, total);
                }
            });
        },
    )
    .mac_key(CTRL_ALT_SHIFT, Key::ArrowRight);
}

fn select_and_play(p: &mut Project, s: &mut ViewState, at: At, forward: bool) {
    to_transient(p, s, at, End::Both, forward);
    if let Some((from, to)) = chosen(p, s, at) {
        play(p, at, from, to);
    }
}

fn editing(reg: &mut Reg) {
    reg.cmd("audio.new_region", "Create New Region", |p, s| {
        on(p, s, new_region);
    })
    .mac_key(CTRL, Key::R);
    reg.cmd("audio.backup", "Create Backup", |p, s| on(p, s, backup))
        .mac_key(CTRL, Key::B);
    reg.cmd("audio.revert", "Revert to Backup", |p, s| on(p, s, revert))
        .mac_key(CTRL_ALT_CMD, Key::B);
    reg.cmd("audio.save_selection", "Save Selection As", |p, s| {
        on(p, s, save_selection);
    })
    .mac_key(ALT_CMD, Key::S);
    reg.cmd("audio.file_normalize", "Normalize Selection", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::Normalize));
    });
    reg.cmd("audio.change_gain", "Change Gain of Selection", |p, s| {
        on(p, s, |_, s, _| ask(s, What::AudioGain, "0"));
    })
    .mac_key(CTRL, Key::G);
    reg.cmd("audio.file_fade_in", "Fade In Selection", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::FadeIn));
    });
    reg.cmd("audio.file_fade_out", "Fade Out Selection", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::FadeOut));
    });
    reg.cmd("audio.silence", "Silence Selection", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::Silence));
    })
    .mac_key(CTRL, Key::Delete);
    reg.cmd("audio.invert", "Invert Selection Phase", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::Invert));
    })
    .mac_key(CTRL_SHIFT, Key::I);
    reg.cmd("audio.file_reverse", "Reverse Selection", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::Reverse));
    });
    reg.cmd("audio.file_trim", "Trim File to Selection", |p, s| {
        on(p, s, trim_file);
    });
    reg.cmd("audio.remove_dc", "Remove DC Offset", |p, s| {
        on(p, s, |p, s, at| apply(p, s, at, Edit::RemoveDc));
    })
    .mac_key(CTRL, Key::D);
}

/// The value typed in the window Change Gain opens.
pub fn change_gain(p: &mut Project, s: &mut ViewState, db: f32) {
    if db.is_finite() {
        on(p, s, |p, s, at| {
            apply(p, s, at, Edit::Gain(db.clamp(-96.0, 24.0)));
        });
    }
}
