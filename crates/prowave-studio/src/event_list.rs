//! Logic's List Editors (View > Show List Editors, D): the Event list on the right. It lists
//! the MIDI events of the selected region (or of the selected track) with their position,
//! note, velocity and length, and a line marks where the playhead is. While the song plays the
//! line moves down the list at the speed of the notes (fast passages go quickly, slow ones
//! slowly) and the list pages along with it.
//!
//! Click a row to select it, drag a value up or down to change it, press Del to delete it, and
//! the + adds a note at the playhead (see `event_edit`).
use crate::event_edit;
use crate::event_edit::At;
use crate::event_edit::Column;
use crate::event_edit::Filter;
use crate::event_edit::Source;
use crate::event_type::Typing;
use crate::i18n::tr;
pub use crate::model::Project;
pub use crate::model::TrackKind;
use crate::model::SYSEX_BYTE;
use crate::tempo_list::ChangeList;
use crate::ViewState;

/// Which list the List Editors show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListTab {
    #[default]
    Events,
    Markers,
    Tempo,
    Signature,
}

/// The list's own state.
pub struct ListView {
    /// Pixels the list is scrolled down.
    pub scroll: f32,
    /// Logic's Catch Playhead: the list follows the playhead while the song plays.
    pub follow: bool,
    pub tab: ListTab,
    /// The types switched off, as [`Filter::bit`]s.
    pub hidden: u8,
    /// The selected events.
    pub selected: Vec<At>,
    /// Events cut or copied here.
    pub clipboard: crate::event_ops::Copied,
    /// The grid of the Quantize box, a place in [`crate::note_edit::GRIDS`].
    pub quantize: usize,
    pub time_positions: bool,
    pub end_positions: bool,
    /// The value being typed.
    pub typing: Option<Typing>,
    /// The value being dragged and the pixels not yet turned into a step.
    pub drag: Option<(Column, f32)>,
    pub tempo: ChangeList,
    pub signature: ChangeList,
}

impl Default for ListView {
    fn default() -> Self {
        Self {
            scroll: 0.0,
            follow: true,
            tab: ListTab::Events,
            hidden: 0,
            selected: Vec::new(),
            clipboard: Vec::new(),
            quantize: 3,
            time_positions: false,
            end_positions: false,
            typing: None,
            drag: None,
            tempo: ChangeList::default(),
            signature: ChangeList::default(),
        }
    }
}

/// One note of the list.
pub struct Event {
    /// Where the event is: (track, region) and which note or control.
    pub at: ((usize, usize), Source),
    /// MPE member channel (0: the track's own).
    pub chan: u8,
    /// The note's Articulation ID (0: none).
    pub art: u8,
    /// Position in beats from the start of the song.
    pub beats: f64,
    /// Belongs to another region of the track: shown grey, as context.
    pub dim: bool,
    /// A controller event (the sustain pedal) rather than a note.
    pub control: bool,
    /// The note's pitch, or the controller's number.
    pub pitch: u8,
    /// The note's velocity.
    pub vel: u8,
    /// A controller's value in full (pitch bend is 14 bits); for a System Exclusive message its
    /// number of bytes.
    pub value: u16,
    /// A System Exclusive message as hex words; empty for the other events.
    pub text: String,
    pub len: f64,
}

/// The events to show: those of the selected MIDI region, with the other regions of its track
/// in grey around them (Logic shows them as context, and while a take is recorded the notes
/// of the earlier ones stay in view). With no region selected: all of the selected track's.
pub fn events(p: &Project, s: &ViewState) -> Vec<Event> {
    let (track, selected) = match s.tracks.selected {
        Some((t, r))
            if p.tracks
                .get(t)
                .is_some_and(|tr| tr.kind != TrackKind::Audio && r < tr.regions.len()) =>
        {
            (t, Some(r))
        }
        _ => (p.selected_track, None),
    };
    let ti = track;
    let Some(track) = p.tracks.get(track).filter(|t| t.kind != TrackKind::Audio) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (ri, r) in track.regions.iter().enumerate() {
        let offset = p.region_start_beats(r);
        let dim = selected.is_some_and(|sr| sr != ri);
        // The bytes of a System Exclusive message are consecutive controls at one start: they are
        // one row.
        let mut i = 0;
        while i < r.controls.len() {
            let c = r.controls[i];
            if c.num == SYSEX_BYTE {
                let mut bytes = Vec::new();
                while i < r.controls.len()
                    && r.controls[i].num == SYSEX_BYTE
                    && r.controls[i].start == c.start
                {
                    bytes.push(r.controls[i].val.min(255) as u8);
                    i += 1;
                }
                out.push(Event {
                    at: ((ti, ri), Source::Control(i - bytes.len(), bytes.len())),
                    chan: c.chan,
                    art: 0,
                    beats: offset + c.start as f64,
                    dim,
                    control: true,
                    pitch: SYSEX_BYTE,
                    vel: 0,
                    value: bytes.len() as u16,
                    text: crate::sysex::text(&bytes),
                    len: 0.0,
                });
                continue;
            }
            out.push(Event {
                at: ((ti, ri), Source::Control(i, 1)),
                chan: c.chan,
                art: 0,
                beats: offset + c.start as f64,
                dim,
                control: true,
                pitch: c.num,
                vel: 0,
                value: c.val,
                text: String::new(),
                len: 0.0,
            });
            i += 1;
        }
        for (k, n) in r.notes.iter().enumerate() {
            out.push(Event {
                at: ((ti, ri), Source::Note(k)),
                chan: n.chan,
                art: n.art,
                beats: offset + n.start as f64,
                dim,
                control: false,
                pitch: n.pitch,
                vel: n.vel,
                value: 0,
                text: String::new(),
                len: n.len as f64,
            });
        }
    }
    // A controller at the same place as a note comes first, as in Logic.
    out.sort_by(|a, b| {
        a.beats
            .total_cmp(&b.beats)
            .then(b.control.cmp(&a.control))
            .then(a.pitch.cmp(&b.pitch))
    });
    out
}

/// [`events`] without the types the filter buttons switch off.
pub fn shown_events(p: &Project, s: &ViewState) -> Vec<Event> {
    let hidden = s.lists.hidden;
    let mut out = events(p, s);
    out.retain(|e| {
        let num = e.control.then_some(e.pitch);
        hidden & Filter::of(num).bit() == 0
    });
    out
}

/// The events the commands work on: those shown that are not another region's.
pub fn rows(p: &Project, s: &ViewState) -> Vec<At> {
    let shown = shown_events(p, s);
    shown.iter().filter(|e| !e.dim).map(|e| e.at).collect()
}

/// Index of the first event the playhead has not reached yet: the line goes above it.
pub fn playhead_row(events: &[Event], position: f64) -> usize {
    events.partition_point(|e| e.beats <= position + 1e-9)
}

/// The scroll that follows the playhead: it stays where it is while the line is in view and
/// pages along (line near the top) when the line reaches the bottom or leaves at the top.
pub fn followed_scroll(scroll: f32, line_y: f32, view_h: f32, max_scroll: f32) -> f32 {
    let rel = line_y - scroll;
    let new = if rel > view_h * 0.85 || rel < 0.0 {
        line_y - view_h * 0.15
    } else {
        scroll
    };
    new.clamp(0.0, max_scroll.max(0.0))
}

/// A drag of a value: `steps` up (or down, when negative) on every selected event. Returns
/// whether anything changed.
pub fn nudge_selected(p: &mut Project, s: &ViewState, column: Column, steps: i32) -> bool {
    let mut changed = false;
    for &((ti, ri), source) in &s.lists.selected {
        let region = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri));
        if region.is_some_and(|r| event_edit::nudge(r, source, column, steps)) {
            p.song_rev += 1;
            changed = true;
        }
    }
    changed
}

/// The + of the list: a note at the playhead, in the selected region or the track's region
/// under it.
pub fn add_at_playhead(p: &mut Project, s: &mut ViewState) {
    let Some((ti, ri)) = crate::sysex::target(p, s.tracks.selected) else {
        s.status = Some(tr("Select a MIDI region first").to_string());
        return;
    };
    let position = p.position_beats;
    let Some(region) = p.tracks.get(ti).and_then(|t| t.regions.get(ri)) else {
        return;
    };
    let at = (position - p.region_start_beats(region)).max(0.0) as f32;
    let source = event_edit::add_note(&mut p.tracks[ti].regions[ri], at);
    s.lists.selected = vec![((ti, ri), source)];
    p.song_rev += 1;
}

impl ListView {
    #[cfg(any(test, feature = "test-support"))]
    pub fn hidden_bits(&self) -> u8 {
        self.hidden
    }

    /// Shows or hides the events of one type.
    pub fn toggle_filter(&mut self, filter: Filter) {
        self.hidden ^= filter.bit();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
