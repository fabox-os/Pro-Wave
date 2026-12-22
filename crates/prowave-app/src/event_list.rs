//! Logic's List Editors (View > Show List Editors, D): the Event list on the right. It lists
//! the MIDI events of the selected region (or of the selected track) with their position,
//! note, velocity and length, and a line marks where the playhead is. While the song plays the
//! line moves down the list at the speed of the notes (fast passages go quickly, slow ones
//! slowly) and the list pages along with it.
//!
//! Click a row to select it, drag a value up or down to change it, press Del to delete it, and
//! the + adds a note at the playhead (see `event_edit`).

use crate::event_edit::{self, At, Column, Filter, Source};
use crate::event_menus::{self, Command};
use crate::event_type::{self, Typing};
use crate::i18n::tr;
use crate::model::{
    Project, TrackKind, CHANNEL_PRESSURE, NOTE_CHANNEL, PITCH_BEND, POLY_PRESSURE, PROGRAM_CHANGE,
    SYSEX_BYTE,
};
use crate::tempo_list::{self, ChangeList, Kind};
use crate::widgets::{TEXT, TEXT_DIM};
use crate::UiState;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, Ui};

pub const WIDTH: f32 = 330.0;
pub(crate) const ROW_H: f32 = 17.5;
const TICKS_PER_BEAT: i64 = 960;
const TICKS_PER_DIVISION: i64 = 240;

const BG: Color32 = Color32::from_rgb(33, 33, 33);
const TAB_ON: Color32 = Color32::from_rgb(64, 64, 64);
const TAB_OFF: Color32 = Color32::from_rgb(47, 47, 47);
const FILTER_BG: Color32 = Color32::from_rgb(66, 66, 66);
const FILTER_BLUE: Color32 = Color32::from_rgb(29, 74, 134);
const FILTER_TEXT: Color32 = Color32::from_rgb(190, 214, 245);
const HEAD_BG: Color32 = Color32::from_rgb(45, 45, 45);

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
    hidden: u8,
    /// The selected events.
    pub selected: Vec<At>,
    /// Events cut or copied here.
    pub clipboard: crate::event_ops::Copied,
    /// The grid of the Quantize box, a place in [`crate::note_edit::GRIDS`].
    pub quantize: usize,
    pub time_positions: bool,
    pub end_positions: bool,
    /// The value being typed.
    typing: Option<Typing>,
    /// The value being dragged and the pixels not yet turned into a step.
    drag: Option<(Column, f32)>,
    tempo: ChangeList,
    signature: ChangeList,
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
struct Event {
    /// Where the event is: (track, region) and which note or control.
    at: ((usize, usize), Source),
    /// MPE member channel (0: the track's own).
    chan: u8,
    /// The note's Articulation ID (0: none).
    art: u8,
    /// Position in beats from the start of the song.
    beats: f64,
    /// Belongs to another region of the track: shown grey, as context.
    dim: bool,
    /// A controller event (the sustain pedal) rather than a note.
    control: bool,
    /// The note's pitch, or the controller's number.
    pitch: u8,
    /// The note's velocity.
    vel: u8,
    /// A controller's value in full (pitch bend is 14 bits); for a System Exclusive message its
    /// number of bytes.
    value: u16,
    /// A System Exclusive message as hex words; empty for the other events.
    text: String,
    len: f64,
}

/// The events to show: those of the selected MIDI region, with the other regions of its track
/// in grey around them (Logic shows them as context, and while a take is recorded the notes
/// of the earlier ones stay in view). With no region selected: all of the selected track's.
fn events(p: &Project, s: &UiState) -> Vec<Event> {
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
fn shown_events(p: &Project, s: &UiState) -> Vec<Event> {
    let hidden = s.lists.hidden;
    let mut out = events(p, s);
    out.retain(|e| {
        let num = e.control.then_some(e.pitch);
        hidden & Filter::of(num).bit() == 0
    });
    out
}

/// The events the commands work on: those shown that are not another region's.
pub(crate) fn rows(p: &Project, s: &UiState) -> Vec<At> {
    let shown = shown_events(p, s);
    shown.iter().filter(|e| !e.dim).map(|e| e.at).collect()
}

impl ListView {
    #[cfg(test)]
    pub(crate) fn hidden_bits(&self) -> u8 {
        self.hidden
    }

    /// Shows or hides the events of one type.
    pub(crate) fn toggle_filter(&mut self, filter: Filter) {
        self.hidden ^= filter.bit();
    }
}

/// A position as minutes, seconds and thousandths.
fn time_text(p: &Project, beats: f64) -> String {
    let ms = (p.tempo_map().seconds_at(beats) * 1000.0).round().max(0.0) as u64;
    format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Logic's position "bar beat division" and the ticks, from a position in beats.
fn position_parts(beats: f64, bpb: f64) -> ([i64; 3], i64) {
    let total = (beats * TICKS_PER_BEAT as f64).round().max(0.0) as i64;
    let per_bar = ((bpb * TICKS_PER_BEAT as f64).round() as i64).max(1);
    let rem = total % per_bar;
    let in_beat = rem % TICKS_PER_BEAT;
    (
        [
            total / per_bar + 1,
            rem / TICKS_PER_BEAT + 1,
            in_beat / TICKS_PER_DIVISION + 1,
        ],
        in_beat % TICKS_PER_DIVISION + 1,
    )
}

/// [`position_parts`] for a position in the song: bars have the length of their signature.
pub(crate) fn position_in(p: &Project, beats: f64) -> ([i64; 3], i64) {
    let bar0 = p.beats_to_bar(beats).floor();
    let (mut parts, tick) = position_parts(beats - p.bar_to_beats(bar0), p.bar_len(bar0 as u32));
    parts[0] += bar0 as i64;
    (parts, tick)
}

/// A length as Logic shows it: bars, beats, divisions and ticks, all counted from zero.
pub(crate) fn length_parts(len: f64, bpb: f64) -> [i64; 4] {
    let total = (len * TICKS_PER_BEAT as f64).round().max(0.0) as i64;
    let per_bar = ((bpb * TICKS_PER_BEAT as f64).round() as i64).max(1);
    let rem = total % per_bar;
    let in_beat = rem % TICKS_PER_BEAT;
    [
        total / per_bar,
        rem / TICKS_PER_BEAT,
        in_beat / TICKS_PER_DIVISION,
        in_beat % TICKS_PER_DIVISION,
    ]
}

/// Logic names the octaves so that pitch 60 is C3.
fn note_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[(pitch % 12) as usize],
        (pitch / 12) as i32 - 2
    )
}

/// What the Length/Info column says for a controller.
fn controller_name(num: u8) -> String {
    match num {
        crate::recorder::SUSTAIN => tr("Sustain").to_string(),
        n => format!("{} {n}", tr("Controller")),
    }
}

/// The type of a controller-kind event: a controller, pitch bend, channel pressure or SysEx.
fn control_type(num: u8) -> String {
    match num {
        PITCH_BEND => tr("Pitch Bend").to_string(),
        CHANNEL_PRESSURE => tr("Aftertouch").to_string(),
        NOTE_CHANNEL => tr("MIDI Channel").to_string(),
        POLY_PRESSURE => tr("Poly Aftertouch").to_string(),
        PROGRAM_CHANGE => tr("Progr. Change").to_string(),
        SYSEX_BYTE => tr("Syst. Exclusive").to_string(),
        _ => tr("Control").to_string(),
    }
}

/// Index of the first event the playhead has not reached yet: the line goes above it.
fn playhead_row(events: &[Event], position: f64) -> usize {
    events.partition_point(|e| e.beats <= position + 1e-9)
}

/// The scroll that follows the playhead: it stays where it is while the line is in view and
/// pages along (line near the top) when the line reaches the bottom or leaves at the top.
fn followed_scroll(scroll: f32, line_y: f32, view_h: f32, max_scroll: f32) -> f32 {
    let rel = line_y - scroll;
    let new = if rel > view_h * 0.85 || rel < 0.0 {
        line_y - view_h * 0.15
    } else {
        scroll
    };
    new.clamp(0.0, max_scroll.max(0.0))
}

pub fn show(ui: &mut Ui, p: &mut Project, s: &mut UiState) {
    crate::sysex::window(ui.ctx(), p, s);
    crate::keys::focus::clicked(ui, s, crate::keys::command::Scope::EventList);
    let area = ui.max_rect();
    let g = ui.painter_at(area);
    g.rect_filled(area, 0.0, BG);
    let events = shown_events(p, s);

    let mut y = area.top();
    let tabs = [
        (ListTab::Events, tr("Event")),
        (ListTab::Markers, tr("Marker")),
        (ListTab::Tempo, tr("Tempo")),
        (ListTab::Signature, tr("Signature")),
    ];
    let tab_w = area.width() / tabs.len() as f32;
    for (i, (tab, label)) in tabs.iter().enumerate() {
        let r = Rect::from_min_size(pos2(area.left() + i as f32 * tab_w, y), vec2(tab_w, 26.0));
        let resp = ui.interact(
            r,
            egui::Id::unique(("event_list", "tab", i)),
            Sense::click(),
        );
        if resp.clicked() {
            s.lists.tab = *tab;
        }
        let on = s.lists.tab == *tab;
        g.rect_filled(r, 0.0, if on { TAB_ON } else { TAB_OFF });
        g.text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(12.0),
            if on { TEXT } else { Color32::from_gray(0xb4) },
        );
    }
    y += 26.0;
    match s.lists.tab {
        ListTab::Markers => return crate::waymarks::show(ui, p, area, y),
        ListTab::Tempo => {
            return tempo_list::show(ui, p, &mut s.lists.tempo, Kind::Tempo, area, y);
        }
        ListTab::Signature => {
            let list = &mut s.lists.signature;
            return tempo_list::show(ui, p, list, Kind::Signature, area, y);
        }
        ListTab::Events => {}
    }

    // The rows of the selected region (or the whole track) that commands work on.
    let rows: Vec<At> = events.iter().filter(|e| !e.dim).map(|e| e.at).collect();
    event_menus::toolbar(ui, &g, area, y, p, s, &rows);
    y += 28.0;

    // Event type filters.
    let filters = [
        [
            tr("Notes"),
            tr("Progr. Change"),
            tr("Pitch Bend"),
            tr("Controller"),
        ],
        [
            tr("Aftertouch"),
            tr("Poly Aftertouch"),
            tr("Syst. Exclusive"),
            tr("Additional Info"),
        ],
    ];
    let block = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 52.0));
    g.rect_filled(block, 0.0, FILTER_BG);
    let bw = (area.width() - 10.0 - 3.0 * 4.0) / 4.0;
    for (row, labels) in filters.iter().enumerate() {
        for (col, label) in labels.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(
                    area.left() + 5.0 + col as f32 * (bw + 4.0),
                    y + 5.0 + row as f32 * 22.0,
                ),
                vec2(bw, 18.0),
            );
            let filter = Filter::ALL[row * 4 + col];
            let resp = ui.interact(
                r,
                egui::Id::unique(("event_list", "filter", row * 4 + col)),
                Sense::click(),
            );
            if resp.clicked() {
                s.lists.hidden ^= filter.bit();
            }
            let on = s.lists.hidden & filter.bit() == 0;
            let fill = if on {
                FILTER_BLUE
            } else {
                Color32::from_gray(0x35)
            };
            g.rect_filled(r, 3.0, fill);
            let font = FontId::proportional(10.5);
            let text = crate::mixer::elide(&g, label, &font, bw - 6.0);
            let ink = if on { FILTER_TEXT } else { TEXT_DIM };
            g.text(r.center(), Align2::CENTER_CENTER, text, font, ink);
        }
    }
    y += 52.0;

    // The list's own header: add, title and quantize.
    let head = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 26.0));
    g.rect_filled(head, 0.0, HEAD_BG);
    let plus = pos2(head.left() + 16.0, head.center().y);
    let add = ui
        .interact(
            Rect::from_center_size(plus, vec2(20.0, 20.0)),
            egui::Id::unique(("event_list", "add")),
            Sense::click(),
        )
        .on_hover_text(tr("Add a note at the playhead"));
    if add.clicked() {
        add_at_playhead(p, s);
    }
    let st = Stroke::new(1.4, Color32::from_gray(0xc8));
    g.line_segment([plus + vec2(-5.0, 0.0), plus + vec2(5.0, 0.0)], st);
    g.line_segment([plus + vec2(0.0, -5.0), plus + vec2(0.0, 5.0)], st);
    g.text(
        pos2(head.left() + 42.0, head.center().y),
        Align2::LEFT_CENTER,
        tr("Notes"),
        FontId::proportional(12.5),
        TEXT,
    );
    // Add a System Exclusive message at the playhead (see `sysex.rs`).
    let sysex_btn = Rect::from_center_size(
        pos2(head.right() - 190.0, head.center().y),
        vec2(64.0, 18.0),
    );
    let sysex_resp = ui.interact(
        sysex_btn,
        egui::Id::unique(("event_list", "sysex")),
        Sense::click(),
    );
    if sysex_resp.clicked() {
        s.sysex_entry.get_or_insert_with(String::new);
    }
    g.rect_filled(
        sysex_btn,
        3.0,
        if sysex_resp.hovered() {
            Color32::from_gray(0x4a)
        } else {
            Color32::from_gray(0x33)
        },
    );
    g.text(
        sysex_btn.center(),
        Align2::CENTER_CENTER,
        tr("SysEx…"),
        FontId::proportional(11.0),
        TEXT,
    );
    event_menus::quantize_box(ui, &g, head, p, s, &rows);
    y += 26.0;

    // Column titles.
    let cols = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 20.0));
    g.rect_filled(cols, 0.0, Color32::from_rgb(47, 47, 47));
    let f = FontId::proportional(10.5);
    let dim = Color32::from_gray(0xc0);
    let cx = |v: f32| area.left() + v;
    for (v, label) in [(6.0, "L"), (20.0, "ID")] {
        g.text(
            pos2(cx(v), cols.center().y),
            Align2::CENTER_CENTER,
            label,
            f.clone(),
            dim,
        );
    }
    for (v, label) in [
        (68.0, tr("Position")),
        (133.0, tr("Status")),
        (170.0, tr("Ch")),
        (200.0, tr("Num")),
        (232.0, tr("Val")),
        (290.0, tr("Length/Info")),
    ] {
        let t = crate::mixer::elide(&g, label, &f, 60.0);
        g.text(
            pos2(cx(v), cols.center().y),
            Align2::CENTER_CENTER,
            t,
            f.clone(),
            dim,
        );
    }
    y += 20.0;

    // The rows.
    let list = Rect::from_min_max(pos2(area.left(), y), area.max);
    let content_h = events.len() as f32 * ROW_H;
    let max_scroll = (content_h - list.height() + ROW_H).max(0.0);
    let resp = ui.interact(
        list,
        egui::Id::unique(("event_list", "rows")),
        Sense::click_and_drag(),
    );
    if resp.hovered() {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        s.lists.scroll = (s.lists.scroll - dy).clamp(0.0, max_scroll);
    }
    let line_row = playhead_row(&events, p.position_beats);
    let line_y = line_row as f32 * ROW_H;
    if s.lists.follow && p.playing {
        s.lists.scroll = followed_scroll(s.lists.scroll, line_y, list.height(), max_scroll);
    }
    s.lists.scroll = s.lists.scroll.clamp(0.0, max_scroll);

    let gl = ui.painter_at(list);
    let first = (s.lists.scroll / ROW_H).floor() as usize;
    let last = (((s.lists.scroll + list.height()) / ROW_H).ceil() as usize).min(events.len());
    // Menus may have changed or removed events since the rows were made.
    let events = shown_events(p, s);
    edit_rows(ui, p, s, &resp, &events, area.left(), list.top());
    let font = FontId::monospace(11.0);
    let ink = Color32::from_gray(0xde);
    for (i, e) in events.iter().enumerate().take(last).skip(first) {
        let cy = list.top() + i as f32 * ROW_H - s.lists.scroll + ROW_H / 2.0;
        let ([bar, beat, div], tick) = position_in(p, e.beats);
        let l = length_parts(e.len, p.bar_len_at(e.beats));
        let color = if e.dim { Color32::from_gray(0x76) } else { ink };
        if s.lists.selected.contains(&e.at) {
            let row = Rect::from_center_size(pos2(list.center().x, cy), vec2(list.width(), ROW_H));
            gl.rect_filled(row, 0.0, Color32::from_rgb(42, 66, 110));
        }
        let at = |x: f32, align: Align2, text: String| {
            gl.text(pos2(cx(x), cy), align, text, font.clone(), color);
        };
        if s.lists.time_positions {
            at(103.0, Align2::RIGHT_CENTER, time_text(p, e.beats));
        } else {
            at(80.0, Align2::RIGHT_CENTER, format!("{bar} {beat} {div}"));
            at(103.0, Align2::RIGHT_CENTER, format!("{tick}"));
        }
        at(173.0, Align2::RIGHT_CENTER, format!("{}", e.chan + 1));
        if e.art != 0 {
            at(20.0, Align2::CENTER_CENTER, format!("{}", e.art));
        }
        let value = match e.pitch {
            // Channels are counted from 1 on screen.
            NOTE_CHANNEL | PROGRAM_CHANGE if e.control => e.value + 1,
            POLY_PRESSURE if e.control => e.value & 0xff,
            _ if e.control => e.value,
            _ => u16::from(e.vel),
        };
        at(241.0, Align2::RIGHT_CENTER, format!("{value}"));
        if e.control {
            at(115.0, Align2::LEFT_CENTER, control_type(e.pitch));
            match e.pitch {
                SYSEX_BYTE => {
                    // The message's bytes, cut to what the Info column can show.
                    let shown: String = e.text.chars().take(40).collect();
                    at(250.0, Align2::LEFT_CENTER, shown);
                }
                PITCH_BEND | CHANNEL_PRESSURE | NOTE_CHANNEL | PROGRAM_CHANGE => {}
                POLY_PRESSURE => {
                    let key = note_name((e.value >> 8).min(127) as u8);
                    at(200.0, Align2::CENTER_CENTER, key);
                }
                num => {
                    at(200.0, Align2::CENTER_CENTER, format!("{num}"));
                    at(250.0, Align2::LEFT_CENTER, controller_name(num));
                }
            }
        } else {
            at(115.0, Align2::LEFT_CENTER, tr("Note").to_string());
            at(200.0, Align2::CENTER_CENTER, note_name(e.pitch));
            let info = if s.lists.end_positions {
                let ([bar, beat, div], tick) = position_in(p, e.beats + e.len);
                format!("{bar} {beat} {div} {tick}")
            } else {
                format!("{} {} {} {}", l[0], l[1], l[2], l[3])
            };
            at(323.0, Align2::RIGHT_CENTER, info);
        }
    }
    typing_field(ui, p, s, &events, list);
    // The playhead line, between the notes that have sounded and those still to come.
    let ly = list.top() + line_y - s.lists.scroll;
    if ly >= list.top() && ly <= list.bottom() && !events.is_empty() {
        gl.line_segment(
            [pos2(list.left(), ly), pos2(list.right(), ly)],
            Stroke::new(1.5, crate::tracks_area::playhead_colors(p.recording).0),
        );
    }
    // The edge towards the tracks.
    g.line_segment(
        [area.left_top(), area.left_bottom()],
        Stroke::new(1.5, Color32::from_rgb(70, 96, 140)),
    );
}

/// The column whose values are at `x` pixels from the list's left edge.
fn column_at(x: f32) -> Option<Column> {
    match x {
        x if (36.0..108.0).contains(&x) => Some(Column::Position),
        x if (160.0..182.0).contains(&x) => Some(Column::Channel),
        x if (184.0..216.0).contains(&x) => Some(Column::Num),
        x if (216.0..248.0).contains(&x) => Some(Column::Val),
        x if x >= 250.0 => Some(Column::Length),
        _ => None,
    }
}

/// Pixels of dragging that change a value by one step.
const DRAG_PX: f32 = 4.0;

/// The text of a cell, as typing into it starts.
fn cell_text(p: &Project, s: &UiState, e: &Event, column: Column) -> Option<String> {
    let position = |beats| {
        let ([bar, beat, div], tick) = position_in(p, beats);
        format!("{bar} {beat} {div} {tick}")
    };
    let ((t, r), source) = e.at;
    let region = p.tracks.get(t)?.regions.get(r)?;
    let value = event_edit::value(region, source, column);
    let number = || value.map(|v| format!("{v}"));
    match column {
        Column::Position => Some(position(e.beats)),
        Column::Channel => Some(format!("{}", e.chan + 1)),
        Column::Length if e.control => None,
        Column::Length if s.lists.end_positions => Some(position(e.beats + e.len)),
        Column::Length => {
            let l = length_parts(e.len, p.bar_len_at(e.beats));
            Some(format!("{} {} {} {}", l[0], l[1], l[2], l[3]))
        }
        Column::Num if !e.control || e.pitch == POLY_PRESSURE => value.map(|v| note_name(v as u8)),
        Column::Num => number(),
        Column::Val if matches!(e.pitch, NOTE_CHANNEL | PROGRAM_CHANGE) && e.control => {
            value.map(|v| format!("{}", v as i64 + 1))
        }
        Column::Val => number(),
    }
}

/// The text field of the value being typed, over its cell.
fn typing_field(ui: &mut Ui, p: &mut Project, s: &mut UiState, events: &[Event], list: Rect) {
    let Some(mut typing) = s.lists.typing.take() else {
        return;
    };
    let Some(row) = events.iter().position(|e| e.at == typing.at) else {
        return;
    };
    let y = list.top() + row as f32 * ROW_H - s.lists.scroll;
    let (x, width) = match typing.column {
        Column::Position => (30.0, 92.0),
        Column::Channel => (158.0, 28.0),
        Column::Num => (182.0, 38.0),
        Column::Val => (214.0, 40.0),
        Column::Length => (238.0, 90.0),
    };
    let cell = Rect::from_min_size(pos2(list.left() + x, y), vec2(width, ROW_H));
    let (selected, ends) = (&s.lists.selected, s.lists.end_positions);
    if event_type::field(ui, p, &mut typing, cell, selected, ends) {
        s.lists.typing = Some(typing);
    }
}

/// Selects, types into, drags and deletes rows.
fn edit_rows(
    ui: &Ui,
    p: &mut Project,
    s: &mut UiState,
    resp: &egui::Response,
    events: &[Event],
    left: f32,
    top: f32,
) {
    let scroll = s.lists.scroll;
    let row_at = |y: f32| {
        let i = ((y - top + scroll) / ROW_H).floor();
        (i >= 0.0).then(|| events.get(i as usize)).flatten()
    };
    let pressed_at = || {
        ui.input(|i| i.pointer.press_origin())
            .or(resp.interact_pointer_pos())
    };
    if resp.clicked() || resp.drag_started() {
        if let Some(pt) = pressed_at() {
            let row = row_at(pt.y).map(|e| e.at);
            let (command, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
            let selected = &mut s.lists.selected;
            match row {
                // Command-click adds or takes away; Shift-click takes the rows between.
                Some(at) if command => match selected.iter().position(|a| *a == at) {
                    Some(i) => {
                        selected.remove(i);
                    }
                    None => selected.push(at),
                },
                Some(at) if shift && !selected.is_empty() => {
                    let index = |at: &At| events.iter().position(|e| e.at == *at);
                    if let (Some(from), Some(to)) = (index(&selected[0]), index(&at)) {
                        let first = selected[0];
                        *selected = events[from.min(to)..=from.max(to)]
                            .iter()
                            .map(|e| e.at)
                            .filter(|a| *a != first)
                            .collect();
                        selected.insert(0, first);
                    }
                }
                // Dragging one of several selected rows changes them all.
                Some(at) if resp.drag_started() && selected.contains(&at) => {}
                Some(at) => *selected = vec![at],
                None => selected.clear(),
            }
            s.lists.drag = column_at(pt.x - left).map(|c| (c, 0.0));
        }
    }
    if resp.double_clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            if let (Some(e), Some(column)) = (row_at(pt.y), column_at(pt.x - left)) {
                s.lists.typing =
                    cell_text(p, s, e, column).map(|text| Typing::new(e.at, column, text));
            }
        }
    }
    if let (true, Some((column, rest))) = (resp.dragged(), s.lists.drag.as_mut()) {
        *rest -= resp.drag_delta().y;
        let steps = (*rest / DRAG_PX).trunc();
        *rest -= steps * DRAG_PX;
        for &((ti, ri), source) in &s.lists.selected {
            let region = p.tracks.get_mut(ti).and_then(|t| t.regions.get_mut(ri));
            if region.is_some_and(|r| event_edit::nudge(r, source, *column, steps as i32)) {
                p.song_rev += 1;
            }
        }
        return;
    }
    if !resp.contains_pointer() || ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let rows: Vec<At> = events.iter().filter(|e| !e.dim).map(|e| e.at).collect();
    let command = ui.input_mut(|i| {
        if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
            return Some(Command::Delete);
        }
        if i.consume_key(egui::Modifiers::COMMAND, egui::Key::A) {
            return Some(Command::SelectAll);
        }
        let at = i.events.iter().position(|e| {
            matches!(
                e,
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
            )
        })?;
        Some(match i.events.remove(at) {
            egui::Event::Copy => Command::Copy,
            egui::Event::Cut => Command::Cut,
            _ => Command::Paste,
        })
    });
    if let Some(command) = command {
        // Paste only reaches the app when the system clipboard holds something.
        if matches!(command, Command::Copy | Command::Cut) {
            ui.ctx().copy_text("Pro Wave".into());
        }
        event_menus::run(p, s, command, &rows);
    }
}

/// Adds a note at the playhead to the selected region, or the track's region under it.
fn add_at_playhead(p: &mut Project, s: &mut UiState) {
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

#[cfg(test)]
#[path = "event_list_tests.rs"]
mod tests;
