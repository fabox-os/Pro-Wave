//! Score Editor commands for how notes are written, the signs over them and the page layout.
use super::naming::ask;
use super::naming::What;
use super::score::change;
use super::score::selected_note;
use super::Reg;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::Articulation;
use crate::model::Beaming;
use crate::model::Enharmonic;
use crate::model::Forced;
use crate::model::Note;
use crate::model::NoteScore;
pub use crate::model::Project;
use crate::model::ScoreSign;
use crate::model::SignKind;
use crate::score::page::ScoreSettings;
use crate::ViewState;

const GROUP: &str = "Score Editor";
const PLAIN: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_ALT: Modifiers = Modifiers { alt: true, ..CTRL };
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL
};
const CTRL_ALT_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..CTRL_ALT
};
const ALT_CMD: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::COMMAND
};
const CTRL_ALT_CMD: Modifiers = Modifiers {
    ctrl: true,
    ..ALT_CMD
};

/// How far a visual nudge moves a note, and how much longer a stem gets, in points.
const NUDGE: i8 = 2;

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Score);
    layout(&mut reg);
    writing(&mut reg);
    fingering(&mut reg);
    signs(&mut reg);
}

fn setting(p: &mut Project, flip: fn(&mut ScoreSettings) -> &mut bool) {
    let on = flip(&mut p.extras.score);
    *on = !*on;
}

fn layout(reg: &mut Reg) {
    reg.cmd("score.page_view", "Page View", |p, _| {
        setting(p, |s| &mut s.page_view);
    })
    .mac_key(CTRL, Key::P);
    reg.cmd("score.explode_folders", "Explode Folders", |p, _| {
        setting(p, |s| &mut s.explode_folders);
    })
    .mac_key(CTRL, Key::F);
    reg.cmd("score.explode_polyphony", "Explode Polyphony", |p, _| {
        setting(p, |s| &mut s.explode_polyphony);
    })
    .mac_key(CTRL, Key::X);
    reg.cmd(
        "score.instrument_names",
        "Hide/Show Instrument Names",
        |p, _| setting(p, |s| &mut s.instrument_names),
    )
    .mac_key(CTRL_SHIFT, Key::N);
    reg.cmd("score.page_rulers", "Hide/Show Page Rulers", |p, _| {
        setting(p, |s| &mut s.page_rulers);
    })
    .mac_key(CTRL_SHIFT, Key::R);
    reg.cmd("score.goto_page", "Go to Page", |_, s| {
        ask(s, What::ScorePage, "");
    })
    .mac_key(CTRL, Key::Slash);
    reg.cmd("score.next_staff", "Next Staff", |p, s| {
        other_staff(p, s, true);
    })
    .key(PLAIN, Key::ArrowDown);
    reg.cmd("score.previous_staff", "Previous Staff", |p, s| {
        other_staff(p, s, false);
    })
    .key(PLAIN, Key::ArrowUp);
}

/// Changes how the selected note is written.
fn write(p: &mut Project, s: &mut ViewState, f: impl FnOnce(&mut NoteScore)) {
    change(p, s, |note| f(&mut note.score));
}

fn writing(reg: &mut Reg) {
    reg.cmd("score.force_syncopation", "Force Syncopation", |p, s| {
        write(p, s, |n| n.syncopation = Forced::Up);
    })
    .mac_key(CTRL_SHIFT, Key::Y);
    reg.cmd("score.defeat_syncopation", "Defeat Syncopation", |p, s| {
        write(p, s, |n| n.syncopation = Forced::Down);
    })
    .mac_key(CTRL, Key::Y);
    reg.cmd(
        "score.force_interpretation",
        "Force Interpretation",
        |p, s| write(p, s, |n| n.interpretation = Forced::Up),
    )
    .mac_key(CTRL_SHIFT, Key::I);
    reg.cmd(
        "score.defeat_interpretation",
        "Defeat Interpretation",
        |p, s| write(p, s, |n| n.interpretation = Forced::Down),
    )
    .mac_key(CTRL, Key::I);
    reg.cmd("score.stems_up", "Stems Up", |p, s| {
        write(p, s, |n| n.stem = Forced::Up);
    })
    .mac_key(CTRL_ALT, Key::ArrowUp);
    reg.cmd("score.stems_down", "Stems Down", |p, s| {
        write(p, s, |n| n.stem = Forced::Down);
    })
    .mac_key(CTRL_ALT, Key::ArrowDown);
    reg.cmd("score.stem_end_up", "Move Stem End Up", |p, s| {
        stem_end(p, s, true);
    })
    .key(ALT_CMD, Key::ArrowUp)
    .repeats();
    reg.cmd("score.stem_end_down", "Move Stem End Down", |p, s| {
        stem_end(p, s, false);
    })
    .key(ALT_CMD, Key::ArrowDown)
    .repeats();
    reg.cmd("score.ties_up", "Ties Up", |p, s| {
        write(p, s, |n| n.tie = Forced::Up);
    })
    .mac_key(CTRL_ALT_SHIFT, Key::ArrowUp);
    reg.cmd("score.ties_down", "Ties Down", |p, s| {
        write(p, s, |n| n.tie = Forced::Down);
    })
    .mac_key(CTRL_ALT_SHIFT, Key::ArrowDown);
    reg.cmd("score.beam", "Beam Selected Notes", |p, s| {
        write(p, s, |n| n.beam = Beaming::Beamed);
    })
    .mac_key(CTRL, Key::B);
    reg.cmd("score.unbeam", "Unbeam Selected Notes", |p, s| {
        write(p, s, |n| n.beam = Beaming::Unbeamed);
    })
    .mac_key(CTRL, Key::U);
    reg.cmd("score.default_beams", "Default Beams", |p, s| {
        write(p, s, |n| n.beam = Beaming::Default);
    })
    .mac_key(CTRL, Key::D);
    reg.cmd("score.enharmonic_sharp", "Enharmonic Shift: #", |p, s| {
        write(p, s, |n| n.spelling = Enharmonic::Sharp);
    })
    .key(SHIFT, Key::Num3);
    reg.cmd("score.enharmonic_flat", "Enharmonic Shift: b", |p, s| {
        write(p, s, |n| n.spelling = Enharmonic::Flat);
    })
    .key(SHIFT, Key::B);
    reg.cmd("score.reset_note", "Reset Note Attributes", |p, s| {
        write(p, s, |n| *n = NoteScore::default());
    })
    .mac_key(CTRL_SHIFT, Key::Delete);
    reg.cmd(
        "score.split_channels",
        "Assign MIDI Channels Based on Score Split",
        split_channels,
    )
    .mac_key(CTRL_SHIFT, Key::C);
    for (id, title, dx, dy, key) in [
        ("score.nudge_up", "Nudge Position Up", 0, 1, Key::ArrowUp),
        (
            "score.nudge_down",
            "Nudge Position Down",
            0,
            -1,
            Key::ArrowDown,
        ),
        (
            "score.nudge_left",
            "Nudge Position Left",
            -1,
            0,
            Key::ArrowLeft,
        ),
        (
            "score.nudge_right",
            "Nudge Position Right",
            1,
            0,
            Key::ArrowRight,
        ),
    ] {
        reg.arg(id, title, nudge, direction(dx, dy))
            .key(CTRL_ALT_CMD, key)
            .repeats();
    }
}

/// A visual nudge's direction as a command's argument.
fn direction(dx: i8, dy: i8) -> u16 {
    u16::from((dx + 1) as u8) << 8 | u16::from((dy + 1) as u8)
}

fn nudge(p: &mut Project, s: &mut ViewState, by: u16) {
    let (dx, dy) = ((by >> 8) as i8 - 1, (by & 0xff) as i8 - 1);
    write(p, s, |n| {
        n.dx = n.dx.saturating_add(dx * NUDGE);
        n.dy = n.dy.saturating_add(dy * NUDGE);
    });
}

fn stem_end(p: &mut Project, s: &mut ViewState, up: bool) {
    // Up lengthens a stem that points up and shortens one that points down.
    let pointing_up = selected_note(p, s).is_none_or(|n| {
        n.score.stem == Forced::Up || (n.score.stem == Forced::Auto && stem_points_up(n.pitch))
    });
    let by = if up == pointing_up { NUDGE } else { -NUDGE };
    write(p, s, |n| n.stem_len = n.stem_len.saturating_add(by));
}

/// Whether a lone note of `pitch` has its stem up: below the middle line of its staff.
fn stem_points_up(pitch: u8) -> bool {
    let staff = crate::score::staff_of(pitch);
    let step = crate::score::spell(pitch, 0).step;
    step < crate::score_engrave::bottom_step(staff) + 4
}

fn split_channels(p: &mut Project, s: &mut ViewState) {
    let Some(((t, r), _)) = s.score.selected.or_else(|| {
        let at = crate::editor_pane::region_for(p, s, |r| r.audio.is_none())?;
        Some((at, 0))
    }) else {
        return;
    };
    let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) else {
        return;
    };
    let mut changed = false;
    for note in &mut region.notes {
        let channel = u8::from(crate::score::staff_of(note.pitch) == crate::score::Staff::Bass);
        changed |= note.chan != channel;
        note.chan = channel;
    }
    if changed {
        p.song_rev += 1;
    }
}

/// A note on another staff: its lane and staff, how far in time, and where it is.
type Candidate = ((usize, usize), f32, ((usize, usize), usize));

/// Selects the note nearest in time on the other staff (or the next staff down or up, when
/// voices or tracks have staves of their own).
fn other_staff(p: &mut Project, s: &mut ViewState, down: bool) {
    let Some(((t, r), i)) = s.score.selected else {
        return;
    };
    let lanes = crate::score::lanes(p, t, r);
    let Some(note) = selected_note(p, s) else {
        return;
    };
    let staff_key = |lane: usize, n: &Note| (lane, crate::score::staff_of(n.pitch) as usize);
    let here = lanes
        .iter()
        .position(|l| l.ti == t && l.ri == r && crate::score::lane_notes(p, *l).1.contains(&i))
        .unwrap_or(0);
    let current = staff_key(here, &note);
    let mut best: Option<Candidate> = None;
    let origin = p.region_start_beats(&p.tracks[t].regions[r]) + f64::from(note.start);
    for (k, lane) in lanes.iter().enumerate() {
        let start = p.region_start_beats(&p.tracks[lane.ti].regions[lane.ri]);
        let (notes, index) = crate::score::lane_notes(p, *lane);
        for (n, at) in notes.iter().zip(index) {
            let staff = staff_key(k, n);
            let beyond = if down {
                staff > current
            } else {
                staff < current
            };
            if !beyond {
                continue;
            }
            let gap = (start + f64::from(n.start) - origin).abs() as f32;
            let nearer = best.is_none_or(|(b, g, _)| {
                let closer_staff = if down { staff < b } else { staff > b };
                closer_staff || (staff == b && gap < g)
            });
            if nearer {
                best = Some((staff, gap, ((lane.ti, lane.ri), at)));
            }
        }
    }
    if let Some((_, _, found)) = best {
        s.score.selected = Some(found);
    }
}

fn fingering(reg: &mut Reg) {
    reg.cmd("score.finger_clear", "Clear Fingering", |p, s| {
        write(p, s, |n| n.finger = 0);
    })
    .mac_key(CTRL_ALT_SHIFT, Key::Delete);
    for (id, title, finger, key) in [
        ("score.finger_1", "Set Finger 1", 1, Key::Num1),
        ("score.finger_2", "Set Finger 2", 2, Key::Num2),
        ("score.finger_3", "Set Finger 3", 3, Key::Num3),
        ("score.finger_4", "Set Finger 4", 4, Key::Num4),
        ("score.finger_5", "Set Finger 5", 5, Key::Num5),
    ] {
        reg.arg(id, title, set_finger, finger)
            .mac_key(CTRL_ALT_SHIFT, key);
    }
}

fn set_finger(p: &mut Project, s: &mut ViewState, finger: u16) {
    write(p, s, |n| n.finger = finger.min(5) as u8);
}

/// The region and beat a new sign goes to, with the length of a slur or hairpin: from the
/// selected note to the next one, or a bar from the playhead.
fn sign_place(p: &Project, s: &ViewState) -> Option<((usize, usize), f32, f32)> {
    if let Some(((t, r), i)) = s.score.selected {
        let notes = &p.tracks.get(t)?.regions.get(r)?.notes;
        let note = notes.get(i)?;
        let next = notes
            .iter()
            .map(|n| n.start)
            .filter(|&at| at > note.start + 0.01)
            .fold(f32::INFINITY, f32::min);
        let len = if next.is_finite() {
            next - note.start
        } else {
            note.len
        };
        return Some(((t, r), note.start, len.max(0.25)));
    }
    let at = crate::editor_pane::region_for(p, s, |r| r.audio.is_none() && r.folder.is_none())?;
    let region = &p.tracks[at.0].regions[at.1];
    let beat = (p.position_beats - p.region_start_beats(region)) as f32;
    let inside = beat >= 0.0 && f64::from(beat) < p.region_len_beats(region);
    let bar = p.bar_len_at(p.position_beats) as f32;
    inside.then_some((at, beat, bar))
}

/// Writes a sign; one of the same kind at the same place is replaced.
fn insert(p: &mut Project, s: &mut ViewState, kind: SignKind) {
    let Some(((t, r), beat, len)) = sign_place(p, s) else {
        s.status = Some(crate::i18n::tr("Select a note in the Score first").into());
        return;
    };
    let signs = &mut p.tracks[t].regions[r].extra.signs;
    let group = std::mem::discriminant(&kind);
    signs.retain(|x| {
        (x.beat - beat).abs() > 0.01 || std::mem::discriminant(&x.kind) != group
            || matches!((&x.kind, &kind), (SignKind::Articulation(a), SignKind::Articulation(b)) if a != b)
    });
    if signs.len() < 1000 {
        signs.push(ScoreSign { kind, beat, len });
    }
}

fn signs(reg: &mut Reg) {
    reg.cmd("score.crescendo", "Insert Crescendo", |p, s| {
        insert(p, s, SignKind::Crescendo);
    })
    .mac_key(CTRL_SHIFT, Key::Comma);
    reg.cmd("score.decrescendo", "Insert Decrescendo", |p, s| {
        insert(p, s, SignKind::Decrescendo);
    })
    .mac_key(CTRL_SHIFT, Key::Period);
    reg.cmd("score.slur", "Insert Slur", |p, s| {
        insert(p, s, SignKind::Slur);
    });
    for (id, title, mark) in [
        ("score.dynamic_ppp", "Insert Dynamic ppp", 0),
        ("score.dynamic_pp", "Insert Dynamic pp", 1),
        ("score.dynamic_p", "Insert Dynamic p", 2),
        ("score.dynamic_mp", "Insert Dynamic mp", 3),
        ("score.dynamic_mf", "Insert Dynamic mf", 4),
        ("score.dynamic_f", "Insert Dynamic f", 5),
        ("score.dynamic_ff", "Insert Dynamic ff", 6),
        ("score.dynamic_fff", "Insert Dynamic fff", 7),
    ] {
        reg.arg(
            id,
            title,
            |p, s, d| insert(p, s, SignKind::Dynamic(d as u8)),
            mark,
        );
    }
    reg.cmd("score.staccato", "Insert Staccato", |p, s| {
        insert(p, s, SignKind::Articulation(Articulation::Staccato));
    });
    reg.cmd("score.accent", "Insert Accent", |p, s| {
        insert(p, s, SignKind::Articulation(Articulation::Accent));
    });
    reg.cmd("score.tenuto", "Insert Tenuto", |p, s| {
        insert(p, s, SignKind::Articulation(Articulation::Tenuto));
    });
    reg.cmd("score.marcato", "Insert Marcato", |p, s| {
        insert(p, s, SignKind::Articulation(Articulation::Marcato));
    });
    reg.cmd("score.fermata", "Insert Fermata", |p, s| {
        insert(p, s, SignKind::Articulation(Articulation::Fermata));
    });
    reg.cmd("score.text", "Insert Score Text", |p, s| {
        if sign_place(p, s).is_some() {
            ask(s, What::ScoreText, "");
        }
    });
}

/// The text typed in the window Insert Score Text opens.
pub fn insert_text(p: &mut Project, s: &mut ViewState, text: String) {
    insert(p, s, SignKind::Text(text));
}

/// Go to Page: shows the pages and scrolls to page `n` (from 1).
pub fn goto_page(p: &mut Project, s: &mut ViewState, n: usize) {
    p.extras.score.page_view = true;
    let page = n.clamp(1, 10_000) - 1;
    s.score.scroll_y = page as f32 * (crate::score::PAGE_H + crate::score::PAGE_GAP);
}
