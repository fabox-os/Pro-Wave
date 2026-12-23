//! Audio Editor commands.
use super::common::set_span;
use super::common::span;
use super::common::transient_beats;
use super::Reg;
use crate::audio_editor::View;
use crate::flex_edit;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::ViewState;

const GROUP: &str = "Audio Editor";
const ALT: Modifiers = Modifiers::ALT;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };

/// The audio region the editor shows.
type At = (usize, usize);

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::AudioEditor);
    show(&mut reg);
    moving(&mut reg);
    changing(&mut reg);
}

fn show(reg: &mut Reg) {
    reg.cmd("audio.view_track", "Audio Editor: Track View", |p, s| {
        view(p, s, View::Track);
    });
    reg.cmd("audio.view_time", "Audio Editor: Flex Time View", |p, s| {
        view(p, s, View::FlexTime);
    });
    reg.cmd(
        "audio.view_pitch",
        "Audio Editor: Flex Pitch View",
        |p, s| {
            view(p, s, View::FlexPitch);
        },
    );
    reg.cmd(
        "audio.transient_mode",
        "Toggle Transient Editing Mode",
        |_, s| {
            s.audio_editor.edit_transients = !s.audio_editor.edit_transients;
        },
    )
    .mac_key(CTRL, Key::T);
    reg.cmd("audio.zoom_in", "Audio Editor Zoom In", |_, s| zoom(s, 1.5))
        .repeats();
    reg.cmd("audio.zoom_out", "Audio Editor Zoom Out", |_, s| {
        zoom(s, 1.0 / 1.5);
    })
    .repeats();
    reg.cmd("audio.zoom_fit", "Audio Editor Zoom to Fit", |_, s| {
        s.audio_editor.zoom = 0.0;
    });
}

fn moving(reg: &mut Reg) {
    reg.cmd("audio.go_start", "Go to Region Start", |p, s| {
        if let Some(at) = region(p, s) {
            p.position_beats = span(p, at).0;
        }
    })
    .mac_key(CTRL_ALT, Key::ArrowLeft);
    reg.cmd("audio.go_end", "Go to Region End", |p, s| {
        if let Some(at) = region(p, s) {
            p.position_beats = span(p, at).1;
        }
    })
    .mac_key(CTRL_ALT, Key::ArrowRight);
    reg.cmd(
        "audio.previous_transient",
        "Go to Previous Transient",
        |p, s| {
            transient(p, s, false);
        },
    )
    .key(ALT, Key::ArrowLeft)
    .repeats();
    reg.cmd("audio.next_transient", "Go to Next Transient", |p, s| {
        transient(p, s, true);
    })
    .key(ALT, Key::ArrowRight)
    .repeats();
    reg.cmd("audio.play_region", "Play/Stop Region", |p, s| {
        let Some(at) = region(p, s) else {
            return;
        };
        if p.playing {
            p.playing = false;
        } else {
            let (start, end) = span(p, at);
            (p.cycle_start, p.cycle_end, p.cycle) = (start, end, true);
            (p.position_beats, p.playing) = (start, true);
        }
    })
    .mac_key(CTRL_SHIFT, Key::Space);
}

fn changing(reg: &mut Reg) {
    reg.cmd(
        "audio.more_transients",
        "Increase Number of Transients",
        |p, s| sensitivity(p, s, 0.1),
    )
    .mac_key(CTRL, Key::Equals);
    reg.cmd(
        "audio.fewer_transients",
        "Decrease Number of Transients",
        |p, s| sensitivity(p, s, -0.1),
    )
    .mac_key(CTRL, Key::Minus);
    reg.cmd(
        "audio.flex_marker",
        "Create Flex Marker at Playhead",
        flex_marker,
    );
    reg.cmd("audio.normalize", "Normalize Audio Region", |p, s| {
        if let Some((t, r)) = region(p, s) {
            crate::tracks_area::start_normalize(p, s, t, r);
        }
    })
    .mac_key(CTRL, Key::N);
    reg.cmd("audio.reverse", "Reverse Audio Region", |p, s| {
        change(p, s, |_, r| r.reverse = !r.reverse);
    })
    .mac_key(CTRL_SHIFT, Key::R);
    reg.cmd("audio.gain_up", "Increase Audio Region Gain", |p, s| {
        change(p, s, |_, r| {
            r.gain_db = (r.gain_db + 1.0).min(crate::model::MAX_REGION_GAIN);
        });
    })
    .repeats();
    reg.cmd("audio.gain_down", "Decrease Audio Region Gain", |p, s| {
        change(p, s, |_, r| {
            r.gain_db = (r.gain_db - 1.0).max(crate::model::MIN_REGION_GAIN);
        });
    })
    .repeats();
    reg.cmd("audio.fade_in", "Fade In to Playhead", |p, s| {
        let at = p.position_beats;
        change(p, s, |(start, end), r| {
            r.fade_in = (at - start).clamp(0.0, end - start) as f32;
        });
    })
    .mac_key(CTRL, Key::I);
    reg.cmd("audio.fade_out", "Fade Out from Playhead", |p, s| {
        let at = p.position_beats;
        change(p, s, |(start, end), r| {
            r.fade_out = (end - at).clamp(0.0, end - start) as f32;
        });
    })
    .mac_key(CTRL, Key::O);
    reg.cmd("audio.trim", "Trim Region to Locators", |p, s| {
        if let Some(at) = region(p, s) {
            let (start, end) = span(p, at);
            let (from, to) = (start.max(p.cycle_start), end.min(p.cycle_end));
            if from < to {
                set_span(p, at, from, to);
            }
        }
    })
    .mac_key(CTRL_SHIFT, Key::T);
    reg.cmd("audio.scale_pitch", "Correct Pitch to Scale", |p, s| {
        if let Some((t, r)) = region(p, s) {
            let command = flex_edit::Command::ScalePitch {
                root: s.audio_editor.root,
                scale: s.audio_editor.scale,
                amount: s.audio_editor.amount,
            };
            flex_edit::start(p, s, t, r, command);
        }
    });
    reg.cmd("audio.formants", "Keep Formants On/Off", |p, s| {
        if let Some((t, r)) = region(p, s) {
            flex_edit::toggle_keep_formants(p, t, r);
            p.song_rev += 1;
        }
    });
    reg.cmd("audio.reset_notes", "Reset All Flex Pitch Notes", |p, s| {
        if let Some((t, r)) = region(p, s) {
            let flex = p.tracks[t].regions[r]
                .audio
                .as_mut()
                .and_then(|a| a.flex.as_mut());
            if let Some(f) = flex {
                f.pitch.clear();
                f.shapes.clear();
                p.song_rev += 1;
            }
        }
    });
}

fn region(p: &Project, s: &ViewState) -> Option<At> {
    crate::audio_editor::target(p, s)
}

/// Changes the parameters of the region on show; `change` gets its start and end in beats.
fn change(
    p: &mut Project,
    s: &mut ViewState,
    edit: impl FnOnce((f64, f64), &mut crate::model::RegionParams),
) {
    if let Some(at) = region(p, s) {
        let ends = span(p, at);
        edit(ends, &mut p.tracks[at.0].regions[at.1].params);
        p.song_rev += 1;
    }
}

fn view(p: &mut Project, s: &mut ViewState, view: View) {
    if let Some(at) = region(p, s) {
        crate::audio_editor::set_view(p, s, at, view);
    }
}

fn zoom(s: &mut ViewState, by: f32) {
    // A zoom of 0 fits the whole recording.
    let now = if s.audio_editor.zoom > 0.0 {
        s.audio_editor.zoom
    } else {
        100.0
    };
    s.audio_editor.zoom = (now * by).clamp(10.0, 4000.0);
}

fn transient(p: &mut Project, s: &mut ViewState, forward: bool) {
    let Some(at) = region(p, s) else {
        return;
    };
    let found = transient_beats(p, s, at);
    let from = p.position_beats;
    let next = if forward {
        found.into_iter().find(|&x| x > from + 1e-4)
    } else {
        found.into_iter().rev().find(|&x| x < from - 1e-4)
    };
    if let Some(next) = next {
        p.position_beats = next;
    }
}

fn sensitivity(p: &mut Project, s: &mut ViewState, by: f32) {
    let Some(at) = region(p, s) else {
        return;
    };
    let now = flex_edit::audio_of(p, at.0, at.1)
        .and_then(|a| a.flex.as_ref())
        .map_or(0.5, |f| f.sensitivity);
    crate::audio_editor::set_sensitivity(p, at, now + by);
}

/// A Flex marker where the playhead is, which the Flex views then drag.
fn flex_marker(p: &mut Project, s: &mut ViewState) {
    let Some(at) = region(p, s) else {
        return;
    };
    let map = p.tempo_map();
    let origin = map.seconds_at(flex_edit::file_origin(p, at.0, at.1));
    let here = map.seconds_at(p.position_beats) - origin;
    if here > 0.0 {
        crate::audio_editor_wave::add_marker(p, at, here, 0.0, &[], false);
    }
}
