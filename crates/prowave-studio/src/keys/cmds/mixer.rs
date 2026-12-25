//! Mixer and channel strip commands.
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::mixer::CopiedStrip;
use crate::mixer::MixerMode;
pub use crate::model::Project;
use crate::model::Track;
pub use crate::model::TrackKind;
use crate::ViewState;

const GROUP: &str = "Mixer";
const SHIFT: Modifiers = Modifiers::SHIFT;
const PLAIN: Modifiers = Modifiers::NONE;
const ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::COMMAND
};
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::COMMAND
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..CTRL_CMD
};

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Mixer);
    selecting(&mut reg);
    filters(&mut reg);
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    strips(&mut reg);
    groups(&mut reg);
}

fn selecting(reg: &mut Reg) {
    reg.cmd("mixer.mode_cycle", "Cycle Through Mixer Modes", |_, s| {
        s.mixer.mode = match s.mixer.mode {
            MixerMode::Single => MixerMode::Tracks,
            MixerMode::Tracks => MixerMode::All,
            MixerMode::All => MixerMode::Single,
        };
    })
    .key(SHIFT, Key::X);
    reg.cmd("mixer.mode_single", "Mixer Mode: Single", |_, s| {
        s.mixer.mode = MixerMode::Single;
    });
    reg.cmd("mixer.mode_tracks", "Mixer Mode: Tracks", |_, s| {
        s.mixer.mode = MixerMode::Tracks;
    });
    reg.cmd("mixer.mode_all", "Mixer Mode: All", |_, s| {
        s.mixer.mode = MixerMode::All;
    });
    reg.cmd(
        "mixer.select_audio",
        "Select Audio Channel Strips",
        |p, s| {
            pick(p, s, |t| t.kind == TrackKind::Audio);
        },
    )
    .key(SHIFT, Key::A);
    reg.cmd(
        "mixer.select_instrument",
        "Select Instrument Channel Strips",
        |p, s| {
            pick(p, s, |t| {
                matches!(
                    t.kind,
                    TrackKind::Instrument | TrackKind::Drummer | TrackKind::Aria
                )
            });
        },
    )
    .key(SHIFT, Key::S);
    reg.cmd(
        "mixer.select_aux",
        "Select Auxiliary Channel Strips",
        |p, s| {
            pick(p, s, |t| t.kind == TrackKind::Aux);
        },
    )
    .key(SHIFT, Key::F);
    reg.cmd(
        "mixer.select_output",
        "Select Output Channel Strips",
        |p, s| {
            pick(p, s, |t| t.kind == TrackKind::Output);
        },
    )
    .key(SHIFT, Key::O);
    reg.cmd("mixer.select_midi", "Select MIDI Channel Strips", |p, s| {
        pick(p, s, |t| t.kind == TrackKind::ExternalMidi);
    })
    .key(SHIFT, Key::E);
    reg.cmd(
        "mixer.select_colored",
        "Select Same-Colored Channel Strips",
        |p, s| {
            if let Some(color) = p.tracks.get(p.selected_track).map(|t| t.color) {
                pick(p, s, |t| t.color == color);
            }
        },
    )
    .key(SHIFT, Key::C);
    reg.cmd(
        "mixer.select_muted",
        "Select Muted Channel Strips",
        |p, s| {
            pick(p, s, |t| t.mute);
        },
    )
    .key(SHIFT, Key::M);
    reg.cmd("mixer.select_all", "Select All Channel Strips", |p, s| {
        pick(p, s, |t| t.kind != TrackKind::Folder);
    });
    reg.cmd("mixer.previous", "Select Previous Channel Strip", |p, s| {
        step(p, s, false)
    })
    .key(PLAIN, Key::ArrowLeft)
    .repeats();
    reg.cmd(
        "mixer.new_aux",
        "Create New Auxiliary Channel Strip",
        |p, _| {
            p.add_track(TrackKind::Aux);
        },
    )
    .mac_key(CTRL, Key::N);
    reg.cmd("mixer.next", "Select Next Channel Strip", |p, s| {
        step(p, s, true);
    })
    .key(PLAIN, Key::ArrowRight)
    .repeats();
}

fn filters(reg: &mut Reg) {
    reg.cmd(
        "mixer.show_audio",
        "Show/Hide Audio Channel Strips",
        |_, s| {
            filter(s, 0);
        },
    );
    reg.cmd(
        "mixer.show_instrument",
        "Show/Hide Instrument Channel Strips",
        |_, s| filter(s, 1),
    );
    reg.cmd(
        "mixer.show_aux",
        "Show/Hide Auxiliary Channel Strips",
        |_, s| {
            filter(s, 2);
        },
    );
    reg.cmd("mixer.show_bus", "Show/Hide Bus Channel Strips", |_, s| {
        filter(s, 3);
    });
    reg.cmd(
        "mixer.show_input",
        "Show/Hide Input Channel Strips",
        |_, s| {
            filter(s, 4);
        },
    );
    reg.cmd(
        "mixer.show_output",
        "Show/Hide Output Channel Strips",
        |_, s| {
            filter(s, 5);
        },
    );
    reg.cmd(
        "mixer.show_master",
        "Show/Hide Master and VCA Channel Strips",
        |_, s| filter(s, 6),
    );
    reg.cmd(
        "mixer.show_midi",
        "Show/Hide MIDI Channel Strips",
        |_, s| {
            filter(s, 7);
        },
    );
    reg.cmd("mixer.wide", "Wide Channel Strips", |_, s| {
        s.mixer.wide = !s.mixer.wide;
    });
    reg.cmd(
        "mixer.signal_flow",
        "Show Signal Flow Channel Strips",
        |_, s| {
            s.mixer.signal_flow = !s.mixer.signal_flow;
        },
    );
}

fn strips(reg: &mut Reg) {
    reg.cmd(
        "mixer.sends_on_faders",
        "Sends on Faders: Cycle Through Sends",
        cycle_sends,
    )
    .mac_key(CTRL_ALT_CMD, Key::S);
    reg.cmd("mixer.copy_strip", "Copy Channel Strip Setting", |p, s| {
        if let Some(t) = p.tracks.get(p.selected_track) {
            s.mixer.copied = Some(CopiedStrip::of(t));
        }
    })
    .key(ALT_CMD, Key::C);
    reg.cmd(
        "mixer.paste_strip",
        "Paste Channel Strip Setting",
        |p, s| {
            if let Some(copied) = &s.mixer.copied {
                for i in s.tracks.selected_tracks(p) {
                    copied.paste(&mut p.tracks[i]);
                }
            }
        },
    )
    .key(ALT_CMD, Key::V);
    reg.cmd("mixer.reset_strip", "Reset Channel Strip", |p, s| {
        for i in s.tracks.selected_tracks(p) {
            let t = &mut p.tracks[i];
            t.inserts.clear();
            t.sends.clear();
            (t.volume_db, t.pan) = (0.0, 0.0);
        }
    });
    reg.cmd(
        "mixer.next_patch",
        "Next Patch, Plug-in Setting or Sampler Instrument",
        |p, s| crate::library::step_patch(p, s, true),
    )
    .key(PLAIN, Key::CloseBracket);
    reg.cmd(
        "mixer.previous_patch",
        "Previous Patch, Plug-in Setting or Sampler Instrument",
        |p, s| crate::library::step_patch(p, s, false),
    )
    .key(PLAIN, Key::OpenBracket);
    reg.cmd(
        "mixer.plugin_windows",
        "Show/Hide All Plug-in Windows",
        |p, s| {
            let m = &mut s.mixer;
            if m.plugin_windows.toggle_all(&mut m.fx_window) {
                return;
            }
            s.mixer.fx_window = match s.mixer.fx_window {
                Some(_) => None,
                None => p
                    .tracks
                    .get(p.selected_track)
                    .filter(|t| !t.inserts.is_empty())
                    .map(|_| (p.selected_track, 0)),
            };
        },
    )
    .key(PLAIN, Key::V);
    reg.cmd(
        "mixer.bypass_inserts",
        "Bypass All Insert Plug-ins of Selected Tracks",
        |p, s| {
            let tracks = s.tracks.selected_tracks(p);
            let any_on = tracks
                .iter()
                .any(|&i| p.tracks[i].inserts.iter().any(|x| !x.bypass));
            for i in tracks {
                p.tracks[i]
                    .inserts
                    .iter_mut()
                    .for_each(|x| x.bypass = any_on);
            }
        },
    );
    reg.cmd(
        "mixer.format",
        "Toggle Channel Strip Format (Mono/Stereo)",
        |p, s| {
            use prowave_engine::InputSource;
            for i in s.tracks.selected_tracks(p) {
                let t = &mut p.tracks[i];
                t.input = match t.input {
                    InputSource::Mono(c) => InputSource::Stereo(c - c % 2),
                    InputSource::Stereo(c) => InputSource::Mono(c),
                    other => other,
                };
            }
        },
    )
    .mac_key(CTRL_SHIFT, Key::S);
    reg.cmd(
        "mixer.volume_up",
        "Increase Channel Strip Volume",
        |p, s| {
            volume(p, s, 0.5);
        },
    )
    .repeats();
    reg.cmd(
        "mixer.volume_down",
        "Decrease Channel Strip Volume",
        |p, s| {
            volume(p, s, -0.5);
        },
    )
    .repeats();
    reg.cmd("mixer.pan_left", "Pan Channel Strip Left", |p, s| {
        pan(p, s, -0.05);
    })
    .repeats();
    reg.cmd("mixer.pan_right", "Pan Channel Strip Right", |p, s| {
        pan(p, s, 0.05);
    })
    .repeats();
}

fn groups(reg: &mut Reg) {
    reg.cmd(
        "mixer.group_selected",
        "Create Group for Selected Channel Strips/Tracks",
        group_selected,
    )
    .mac_key(CTRL_CMD, Key::G);
    reg.cmd(
        "mixer.ungroup",
        "Remove Selected Tracks from Their Group",
        |p, s| {
            for i in s.tracks.selected_tracks(p) {
                p.assign_group(i, None);
            }
        },
    );
    reg.cmd("mixer.groups_toggle", "Enable/Disable Groups", |p, s| {
        p.groups_off = !p.groups_off;
        s.status = Some(
            crate::i18n::tr(if p.groups_off {
                "Groups are off"
            } else {
                "Groups are on"
            })
            .into(),
        );
    })
    .key(SHIFT, Key::G);
    reg.cmd("mixer.groups_window", "Show/Hide Groups Window", |_, s| {
        s.show_groups = !s.show_groups;
    })
    .key(
        Modifiers {
            shift: true,
            ..Modifiers::ALT
        },
        Key::G,
    );
}

/// Selects the channel strips `wanted` takes: the first one and the rest with it.
fn pick(p: &mut Project, s: &mut ViewState, wanted: impl Fn(&Track) -> bool) {
    let mut found = (0..p.tracks.len()).filter(|&i| wanted(&p.tracks[i]));
    if let Some(first) = found.next() {
        p.selected_track = first;
        s.tracks.track_extra = found.collect();
    }
}

/// The strip after (or before) the selected one that the filters show.
fn step(p: &mut Project, s: &mut ViewState, forward: bool) {
    let shown = |i: &usize| crate::mixer::strip_visible(p.tracks[*i].kind, &s.mixer.filters);
    let from = p.selected_track;
    let next = if forward {
        (from + 1..p.tracks.len()).find(shown)
    } else {
        (0..from.min(p.tracks.len())).rev().find(shown)
    };
    if let Some(next) = next {
        p.selected_track = next;
        s.tracks.track_extra.clear();
    }
}

fn filter(s: &mut ViewState, i: usize) {
    s.mixer.filters[i] = !s.mixer.filters[i];
}

/// Off, then each bus a send goes to, then off again.
fn cycle_sends(p: &mut Project, s: &mut ViewState) {
    let mut buses: Vec<u16> = p
        .tracks
        .iter()
        .flat_map(|t| t.sends.iter().filter_map(|x| x.bus))
        .collect();
    buses.sort_unstable();
    buses.dedup();
    s.mixer.sends_on_faders = match s.mixer.sends_on_faders {
        None => buses.first().copied(),
        Some(now) => buses.into_iter().find(|&b| b > now),
    };
}

fn volume(p: &mut Project, s: &mut ViewState, by: f32) {
    for i in s.tracks.selected_tracks(p) {
        let t = &mut p.tracks[i];
        t.volume_db = (t.volume_db + by).clamp(-60.0, 6.0);
    }
}

fn pan(p: &mut Project, s: &mut ViewState, by: f32) {
    for i in s.tracks.selected_tracks(p) {
        let t = &mut p.tracks[i];
        t.pan = (t.pan + by).clamp(-1.0, 1.0);
    }
}

/// A new mix group of the selected tracks.
fn group_selected(p: &mut Project, s: &mut ViewState) {
    let tracks = s.tracks.selected_tracks(p);
    if tracks.len() < 2 {
        s.status = Some(crate::i18n::tr("Select two or more tracks to group").into());
        return;
    }
    let number = p.groups.len() + 1;
    let Some(group) = p.add_group(&crate::i18n::trf("Group {}", &[&number])) else {
        return;
    };
    for i in tracks {
        p.assign_group(i, Some(group));
    }
}
