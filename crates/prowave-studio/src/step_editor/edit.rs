//! What the Step Sequencer's controls and row names do with a Pattern region.
use super::is_drum_track;
use super::names::row_label;
use crate::model::{Generator, Project};
use crate::pattern::{drums, Direction, PatternParams, PatternRow, DEFAULT_VELOCITY, MAX_ROWS};
use crate::piano_roll::{Area, Audition};
use crate::ViewState;

/// Points a row's name is dragged for one semitone.
const PITCH_DRAG: f32 = 8.0;

/// The pattern of region `(ti, ri)`.
pub fn pattern_of(p: &Project, (ti, ri): (usize, usize)) -> Option<PatternParams> {
    let region = p.tracks.get(ti)?.regions.get(ri)?;
    match region.generated.as_ref().map(|g| &g.source) {
        Some(Generator::Pattern(pat)) => Some(pat.clone()),
        _ => None,
    }
}

/// Gives the region the pattern `pat` and makes its notes again.
pub fn commit(p: &mut Project, (ti, ri): (usize, usize), mut pat: PatternParams) {
    pat.tidy();
    let region = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri));
    if let Some(g) = region.and_then(|r| r.generated.as_mut()) {
        g.source = Generator::Pattern(pat);
    }
    p.regenerate(ti, ri);
}

/// The pitch a new row gets: the first drum a drum pattern does not have yet, or two
/// semitones below the lowest row.
pub fn next_row_pitch(pat: &PatternParams, drums: bool) -> u8 {
    use drums::*;
    let used = |p: u8| pat.rows.iter().any(|r| r.pitch == p);
    if drums {
        let order = [
            KICK,
            SNARE,
            CLAP,
            CLOSED_HAT,
            OPEN_HAT,
            TOM_LOW,
            CRASH,
            RIDE,
            ELECTRIC_SNARE,
            TOM_FLOOR_LOW,
            TOM_FLOOR,
            TOM_MID,
            TOM_MID_HIGH,
            TOM_HIGH,
            TAMBOURINE,
            COWBELL,
        ];
        if let Some(p) = order.into_iter().find(|p| !used(*p)) {
            return p;
        }
    }
    let lowest = pat.rows.iter().map(|r| r.pitch).min().unwrap_or(62);
    lowest.saturating_sub(2)
}

/// The velocity the height of the pointer in a step stands for.
pub fn velocity_at(y: f32, cell: Area) -> u8 {
    let t = ((cell.bottom() - y) / cell.h).clamp(0.1, 1.0);
    (t * 127.0).round().max(16.0) as u8
}

/// Add Row. Returns whether there was room.
pub fn add_row(pat: &mut PatternParams, drums: bool) -> bool {
    if pat.rows.len() >= MAX_ROWS {
        return false;
    }
    let pitch = next_row_pitch(pat, drums);
    pat.rows.push(PatternRow::new(pitch));
    true
}

/// Whether New Variation would change what plays: a step plays by chance, or the direction is
/// random.
pub fn can_vary(pat: &PatternParams) -> bool {
    pat.rows.iter().any(|r| r.chance.iter().any(|c| *c < 100))
        || matches!(
            pat.direction,
            Direction::Random | Direction::Shuffle | Direction::Wander
        )
}

/// The Mono button: one note at a time.
pub fn toggle_mono(pat: &mut PatternParams) {
    pat.mono = !pat.mono;
    pat.make_mono();
}

/// The text of row `r` of the pattern of track `ti`: its own name, or the drum's or note's.
pub fn row_text(p: &Project, ti: usize, row: &PatternRow) -> String {
    if !row.opts.name.is_empty() {
        return row.opts.name.clone();
    }
    let track = &p.tracks[ti];
    row_label(row.pitch, is_drum_track(track), track.drums.as_ref())
}

/// The marks beside a row's name: muted, solo and its own rate.
pub fn row_tags(row: &PatternRow) -> String {
    [
        row.opts.mute.then_some("M".to_string()),
        row.opts.solo.then_some("S".to_string()),
        row.opts.rate.map(|r| r.name().to_string()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// A press on a row's name: the step cursor goes to that row.
pub fn pick_row(s: &mut ViewState, r: usize) {
    s.key_commands.memory.step.row = r;
    s.key_commands.memory.step_anchor = None;
}

/// A row's name dragged by `dy` points since the last call: its pitch follows, a semitone for
/// every few points up. Returns whether the pitch changed.
pub fn drag_row(s: &mut ViewState, row: &mut PatternRow, dy: f32) -> bool {
    s.steps.pitch_drag -= dy;
    let by = (s.steps.pitch_drag / PITCH_DRAG).trunc();
    if by == 0.0 {
        return false;
    }
    s.steps.pitch_drag -= by * PITCH_DRAG;
    let pitch = (i32::from(row.pitch) + by as i32).clamp(0, 127);
    row.pitch = pitch as u8;
    true
}

/// Sounds `pitch` on track `ti` while a row's name is held (`None`: nothing is held), and lets
/// the last one go.
pub fn hold(s: &mut ViewState, ti: usize, pitch: Option<u8>) {
    if pitch == s.steps.held {
        return;
    }
    if let Some(old) = s.steps.held {
        s.audition.push(Audition::Off { pitch: old });
    }
    if let Some(pitch) = pitch {
        s.audition.push(Audition::On {
            pitch,
            vel: DEFAULT_VELOCITY,
            track: ti.min(usize::from(u16::MAX)) as u16,
        });
    }
    s.steps.held = pitch;
}
