//! Region commands: quantize and parameters, trimming, splitting and joining, names and colours.
use super::common::locator_bars;
use super::common::recording_transients;
use super::common::select;
use super::common::selection;
use super::common::set_span;
use super::common::span;
use super::common::EPS;
use super::naming::ask;
use super::naming::What;
use super::region_stretch as stretch;
pub use super::region_stretch::Target;
use super::Reg;
use crate::arrangement_ripple::Piece;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
pub use crate::model::Project;
use crate::model::Region;
use crate::model::RegionParams;
use crate::region_edit::can_split_at_beat;
use crate::region_edit::join_selected;
use crate::region_edit::split_region;
use crate::ViewState;

const GROUP: &str = "Regions";
const ALT: Modifiers = Modifiers::ALT;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CMD: Modifiers = Modifiers::COMMAND;
const CTRL: Modifiers = Modifiers::CTRL;
const PLAIN: Modifiers = Modifiers::NONE;
const ALT_SHIFT: Modifiers = Modifiers { shift: true, ..ALT };
const ALT_CMD: Modifiers = Modifiers { alt: true, ..CMD };
const ALT_SHIFT_CMD: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ..CMD
};
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_CMD: Modifiers = Modifiers { ctrl: true, ..CMD };
const CTRL_ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ctrl: true,
    ..CMD
};

/// The grid Quantize gives a region that has none: a sixteenth note.
const GRID: f32 = 0.25;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Tracks);
    parameters(&mut reg);
    trimming(&mut reg);
    stretching(&mut reg);
    naming(&mut reg);
    let mut reg = Reg::new(out, "Global Sections", Scope::Global);
    sections(&mut reg);
}

fn stretching(reg: &mut Reg) {
    reg.cmd(
        "region.stretch_locators",
        "Time-Stretch Region to Locators",
        |p, s| stretch::run(p, &selection(p, s), Target::Locators),
    );
    reg.cmd(
        "region.stretch_bar",
        "Time-Stretch Region to Nearest Bar",
        |p, s| stretch::run(p, &selection(p, s), Target::NearestBar),
    );
    reg.cmd(
        "region.stretch_next",
        "Time-Stretch Region to Next Region",
        |p, s| stretch::run(p, &selection(p, s), Target::NextRegion),
    );
}

fn parameters(reg: &mut Reg) {
    reg.cmd("region.quantize", "Quantize Selected Regions", |p, s| {
        parameter(p, s, |r| r.quantize = Some(r.quantize.unwrap_or(GRID)));
    })
    .key(PLAIN, Key::Q);
    reg.cmd("region.dequantize", "Dequantize", |p, s| {
        parameter(p, s, |r| r.quantize = None);
    })
    .key(ALT_CMD, Key::Q);
    reg.cmd(
        "region.quantize_apply",
        "Apply Quantization Permanently",
        apply_quantization,
    )
    .mac_key(CTRL, Key::Q);
    reg.cmd(
        "region.apply_parameters",
        "Apply All Region Parameters Permanently",
        apply_parameters,
    )
    .mac_key(CTRL, Key::N);
    reg.cmd(
        "region.delete_duplicates",
        "Delete Duplicated MIDI Events",
        delete_duplicates,
    )
    .key(ALT, Key::D);
    reg.cmd("region.to_midi", "Convert to MIDI Region", |p, s| {
        for (t, r) in selection(p, s) {
            p.convert_to_midi_region(t, r);
        }
    })
    .mac_key(CTRL_ALT_CMD, Key::M);
    reg.cmd(
        "region.loops_to_regions",
        "Convert Loops to Regions",
        loops_to_regions,
    )
    .mac_key(CTRL_CMD, Key::L);
    reg.cmd(
        "region.to_sampler",
        "Convert Regions to New Sampler Track",
        |p, s| {
            if crate::to_sampler::convert(p, &mut s.tracks).is_none() {
                s.status = Some(crate::i18n::tr("Select audio regions first").into());
            }
        },
    )
    .mac_key(CTRL, Key::E);
    reg.cmd("region.crossfade", "Apply Default Crossfade", |p, s| {
        parameter(p, s, |r| r.crossfade = true);
    })
    .mac_key(CTRL_ALT, Key::X);
    reg.cmd("region.remove_fades", "Remove Region Fades", |p, s| {
        parameter(p, s, |r| {
            (r.fade_in, r.fade_out, r.crossfade) = (0.0, 0.0, false);
        });
    });
    reg.cmd("region.velocity_up", "Increase Region Velocity", |p, s| {
        parameter(p, s, |r| r.velocity = r.velocity.saturating_add(1).min(99));
    })
    .repeats();
    reg.cmd(
        "region.velocity_down",
        "Decrease Region Velocity",
        |p, s| {
            parameter(p, s, |r| r.velocity = r.velocity.saturating_sub(1).max(-99));
        },
    )
    .repeats();
    reg.cmd("region.gain_up", "Increase Region Gain", |p, s| {
        parameter(p, s, |r| {
            r.gain_db = (r.gain_db + 0.5).min(crate::model::MAX_REGION_GAIN);
        });
    })
    .repeats();
    reg.cmd("region.gain_down", "Decrease Region Gain", |p, s| {
        parameter(p, s, |r| {
            r.gain_db = (r.gain_db - 0.5).max(crate::model::MIN_REGION_GAIN);
        });
    })
    .repeats();
    reg.cmd(
        "region.reset_parameters",
        "Reset Region Parameters",
        |p, s| {
            parameter(p, s, |r| {
                *r = RegionParams {
                    mute: r.mute,
                    color: r.color,
                    ..RegionParams::default()
                };
            });
        },
    );
}

fn trimming(reg: &mut Reg) {
    reg.cmd("region.remove_overlaps", "Remove Overlaps", |p, s| {
        trim_to_next(p, s, false);
    })
    .key(PLAIN, Key::Backslash);
    reg.cmd(
        "region.trim_to_next",
        "Trim Region End to Next Region",
        |p, s| trim_to_next(p, s, true),
    )
    .key(SHIFT, Key::Backslash);
    reg.cmd(
        "region.fill_locators",
        "Trim Regions to Fill within Locators",
        |p, s| {
            for at in selection(p, s) {
                set_span(p, at, p.cycle_start, p.cycle_end);
            }
        },
    )
    .key(ALT, Key::Backslash);
    reg.cmd(
        "region.crop_locators",
        "Crop Regions Outside Locators",
        crop_to_locators,
    )
    .key(CMD, Key::Backslash);
    reg.cmd(
        "region.split_locators",
        "Split Regions at Locators",
        |p, s| {
            for at in [p.cycle_start, p.cycle_end] {
                for (t, r) in selection(p, s) {
                    if can_split_at_beat(p, t, r, at) {
                        if let Some(right) = split_region(p, t, r, at) {
                            let mut picked = selection(p, s);
                            picked.push((t, right));
                            select(p, s, &picked);
                            p.song_rev += 1;
                        }
                    }
                }
            }
        },
    )
    .key(ALT_CMD, Key::T);
    reg.cmd("region.join_tracks", "Join Regions per Tracks", |p, s| {
        join_selected(p, &mut s.tracks);
    })
    .key(PLAIN, Key::J);
    reg.cmd(
        "region.optimal_length",
        "Set Optimal Region Lengths Rounded by Bar",
        optimal_lengths,
    )
    .mac_key(CTRL, Key::Backslash);
    reg.cmd(
        "region.start_previous_transient",
        "Trim Region Start to Previous Transient",
        |p, s| trim_to_transient(p, s, true, false),
    )
    .mac_key(CTRL_SHIFT, Key::OpenBracket);
    reg.cmd(
        "region.start_next_transient",
        "Trim Region Start to Next Transient",
        |p, s| trim_to_transient(p, s, true, true),
    )
    .mac_key(CTRL_SHIFT, Key::CloseBracket);
    reg.cmd(
        "region.end_previous_transient",
        "Trim Region End to Previous Transient",
        |p, s| trim_to_transient(p, s, false, false),
    )
    .mac_key(CTRL, Key::OpenBracket);
    reg.cmd(
        "region.end_next_transient",
        "Trim Region End to Next Transient",
        |p, s| trim_to_transient(p, s, false, true),
    )
    .mac_key(CTRL, Key::CloseBracket);
}

fn naming(reg: &mut Reg) {
    reg.cmd("region.rename", "Rename Regions", |p, s| {
        let picked = selection(p, s);
        if let Some(&(t, r)) = picked.first() {
            let name = p.tracks[t].regions[r].name.clone();
            ask(s, What::Regions(picked), name);
        }
    })
    .key(SHIFT, Key::N);
    reg.cmd(
        "region.name_by_track",
        "Name Regions by Track Name",
        |p, s| {
            for (t, r) in selection(p, s) {
                let name = p.tracks[t].name.clone();
                p.tracks[t].regions[r].name = name;
            }
        },
    )
    .key(ALT_SHIFT, Key::N);
    reg.cmd(
        "region.name_tracks",
        "Name Tracks by Region Name",
        |p, s| {
            for (t, r) in selection(p, s) {
                let name = p.tracks[t].regions[r].name.clone();
                p.tracks[t].name = name;
            }
        },
    )
    .key(ALT_SHIFT_CMD, Key::N);
    reg.cmd(
        "region.color_by_track",
        "Color Regions by Track Color",
        |p, s| parameter(p, s, |r| r.color = None),
    )
    .key(ALT_SHIFT, Key::C);
    reg.cmd(
        "region.color_tracks",
        "Color Tracks by Region Color",
        |p, s| {
            for (t, r) in selection(p, s) {
                if let Some(color) = p.tracks[t].regions[r].params.color {
                    p.tracks[t].color = color;
                }
            }
        },
    )
    .key(ALT_SHIFT_CMD, Key::C);
}

fn sections(reg: &mut Reg) {
    reg.cmd("section.cut", "Cut Section Between Locators", |p, _| {
        let (a, b) = locator_bars(p);
        crate::arrangement_ripple::rearrange(p, &[Piece(0, a)], b);
    })
    .mac_key(CTRL_CMD, Key::X);
    reg.cmd(
        "section.silence",
        "Insert Silence Between Locators",
        |p, _| {
            let (a, b) = locator_bars(p);
            // Bars far beyond the song hold nothing.
            let empty = crate::arrangement::MAX_BAR;
            let pieces = [Piece(0, a), Piece(empty, empty + (b - a))];
            crate::arrangement_ripple::rearrange(p, &pieces, a);
        },
    )
    .mac_key(CTRL_CMD, Key::I);
    reg.cmd("section.insert", "Insert Section at Playhead", |p, _| {
        let (a, b) = locator_bars(p);
        let at = p.beats_to_bar(p.position_beats).round().max(0.0) as u32;
        let pieces = [Piece(0, at), Piece(a, b)];
        crate::arrangement_ripple::rearrange(p, &pieces, at);
    })
    .mac_key(CTRL_CMD, Key::V);
    reg.cmd(
        "section.repeat",
        "Repeat Section Between Locators",
        |p, _| {
            let (a, b) = locator_bars(p);
            crate::arrangement_ripple::rearrange(p, &[Piece(0, b), Piece(a, b)], b);
        },
    )
    .mac_key(CTRL_CMD, Key::R);
}

/// Changes the parameters of every selected region.
fn parameter(p: &mut Project, s: &ViewState, change: impl Fn(&mut RegionParams)) {
    super::common::each_region(p, s, |r| {
        change(&mut r.params);
        true
    });
}

/// Whether the region holds MIDI notes of its own.
pub fn plain_midi(r: &Region) -> bool {
    r.audio.is_none() && r.generated.is_none() && r.folder.is_none()
}

fn apply_quantization(p: &mut Project, s: &mut ViewState) {
    crate::region_edit::quantize_selected(p, &s.tracks);
    for (t, r) in selection(p, s) {
        if plain_midi(&p.tracks[t].regions[r]) {
            p.tracks[t].regions[r].params.quantize = None;
        }
    }
}

/// Writes the quantize, transpose, velocity and playback settings into the notes.
fn apply_parameters(p: &mut Project, s: &mut ViewState) {
    let grooves = p.groove_templates.clone();
    super::common::each_region(p, s, |r| {
        if !plain_midi(r) {
            return false;
        }
        let rp = r.params;
        let mut notes = rp.midi.play(&r.notes, rp.quantize, &grooves);
        for n in &mut notes {
            n.pitch = (i32::from(n.pitch) + i32::from(rp.transpose)).clamp(0, 127) as u8;
            n.vel = (i32::from(n.vel) + i32::from(rp.velocity)).clamp(1, 127) as u8;
        }
        r.notes = notes;
        r.params = RegionParams {
            midi: Default::default(),
            quantize: None,
            transpose: 0,
            velocity: 0,
            ..rp
        };
        true
    });
}

fn delete_duplicates(p: &mut Project, s: &mut ViewState) {
    for at in selection(p, s) {
        crate::event_ops::delete_duplicates(p, at);
    }
}

/// Each looped region becomes itself and one region for each repeat.
fn loops_to_regions(p: &mut Project, s: &mut ViewState) {
    for (t, r) in selection(p, s) {
        let region = p.tracks[t].regions[r].clone();
        if region.params.loop_beats <= 0.0 {
            continue;
        }
        let whole = p.region_len_beats(&region);
        let repeats = p.loop_repeats(&region);
        p.tracks[t].regions[r].params.loop_beats = 0.0;
        for (at, len) in repeats {
            let mut copy = region.clone();
            copy.params.loop_beats = 0.0;
            let bar = p.beats_to_bar(at);
            copy.start_bar = bar as f32 + 1.0;
            copy.len_bars = (p.beats_to_bar(at + whole) - bar) as f32;
            p.tracks[t].regions.push(copy);
            if len < whole - EPS {
                let last = p.tracks[t].regions.len() - 1;
                set_span(p, (t, last), at, at + len);
            }
        }
        p.song_rev += 1;
    }
}

/// Ends each selected region where the next one on its track starts: only where they overlap,
/// or, with `fill`, wherever the next one is.
fn trim_to_next(p: &mut Project, s: &mut ViewState, fill: bool) {
    for (t, r) in selection(p, s) {
        let (start, end) = span(p, (t, r));
        let next = p.tracks[t]
            .regions
            .iter()
            .map(|x| p.region_start_beats(x))
            .filter(|&x| x > start + EPS)
            .fold(f64::INFINITY, f64::min);
        if next.is_finite() && (fill || next < end) {
            set_span(p, (t, r), start, next);
        }
    }
}

/// Cuts away what lies outside the locators; a region wholly outside them is deleted.
fn crop_to_locators(p: &mut Project, s: &mut ViewState) {
    let (from, to) = (p.cycle_start, p.cycle_end);
    let mut picked = selection(p, s);
    // Highest first, so that deleting one does not move those still to do.
    picked.sort_unstable();
    for &(t, r) in picked.iter().rev() {
        let (start, end) = span(p, (t, r));
        if end <= from + EPS || start >= to - EPS {
            p.tracks[t].regions.remove(r);
            p.song_rev += 1;
        } else {
            set_span(p, (t, r), start.max(from), end.min(to));
        }
    }
    s.tracks.clear_selection();
}

fn optimal_lengths(p: &mut Project, s: &mut ViewState) {
    for (t, r) in selection(p, s) {
        let region = &p.tracks[t].regions[r];
        if !plain_midi(region) {
            continue;
        }
        let last = region
            .notes
            .iter()
            .map(|n| n.start + n.len)
            .fold(0.0, f32::max);
        if last > 0.0 {
            let start = p.region_start_beats(region);
            let end = p.next_bar_start(start + f64::from(last) - 1e-3);
            set_span(p, (t, r), start, end);
        }
    }
}

/// Moves one end of each selected region to the transient beside where it is now.
fn trim_to_transient(p: &mut Project, s: &mut ViewState, start_end: bool, forward: bool) {
    for at in selection(p, s) {
        let (start, end) = span(p, at);
        let from = if start_end { start } else { end };
        let mut found = recording_transients(p, s, at);
        // Notes are what starts in a MIDI region.
        let region = &p.tracks[at.0].regions[at.1];
        found.extend(region.notes.iter().map(|n| start + f64::from(n.start)));
        found.sort_by(f64::total_cmp);
        let next = if forward {
            found.into_iter().find(|&x| x > from + EPS)
        } else {
            found.into_iter().rev().find(|&x| x < from - EPS)
        };
        if let Some(to) = next {
            if start_end && to < end {
                set_span(p, at, to, end);
            } else if !start_end && to > start {
                set_span(p, at, start, to);
            }
        }
    }
}
