//! The check boxes and pop-up menus of the inspector: their entries, what they read and what
//! picking one does.
use crate::i18n::tr;
use crate::model::{Project, RegionParams};
use crate::native_popup::Item;
use crate::waker::Waker;
use prowave_engine::{FadeCurve, FlexMode};

pub const FADE_CURVES: [(&str, FadeCurve); 3] = [
    ("Equal Power", FadeCurve::EqualPower),
    ("Linear", FadeCurve::Linear),
    ("S-Curve", FadeCurve::SCurve),
];

pub const QUANTIZE: [(&str, Option<f32>); 7] = [
    ("Off", None),
    ("1/4 Note", Some(1.0)),
    ("1/8 Note", Some(0.5)),
    ("1/16 Note", Some(0.25)),
    ("1/32 Note", Some(0.125)),
    ("1/8 Triplet", Some(1.0 / 3.0)),
    ("1/16 Triplet", Some(1.0 / 6.0)),
];

/// A box of the Region Inspector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegionFlag {
    Mute,
    /// The region repeats up to the next one on its track, or the end of the song.
    Loop,
    Reverse,
    /// Crossfades with the audio region this one overlaps.
    Crossfade,
    ClipLength,
    Score,
}

impl RegionFlag {
    pub fn get(self, params: &RegionParams) -> bool {
        match self {
            Self::Mute => params.mute,
            Self::Loop => params.loop_beats > 0.0,
            Self::Reverse => params.reverse,
            Self::Crossfade => params.crossfade,
            Self::ClipLength => params.midi.clip_length,
            Self::Score => params.midi.score,
        }
    }

    /// Ticks or unticks the box of the region `sel`.
    pub fn toggle(self, params: &mut RegionParams, p: &Project, sel: Option<(usize, usize)>) {
        match self {
            Self::Mute => params.mute = !params.mute,
            Self::Loop => {
                params.loop_beats = if params.loop_beats > 0.0 {
                    0.0
                } else {
                    sel.map_or(0.0, |(t, r)| crate::region_edit::loop_room(p, t, r))
                };
            }
            Self::Reverse => params.reverse = !params.reverse,
            Self::Crossfade => params.crossfade = !params.crossfade,
            Self::ClipLength => params.midi.clip_length = !params.midi.clip_length,
            Self::Score => params.midi.score = !params.midi.score,
        }
    }
}

/// What the Quantize menu picks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum QuantizePick {
    Grid(Option<f32>),
    Groove(u16),
    /// Make Groove Template from the selected region.
    Make,
}

/// What the Quantize button reads.
pub fn quantize_label<'a>(p: &'a Project, params: &RegionParams) -> &'a str {
    let grid = QUANTIZE.iter().find(|(_, q)| *q == params.quantize);
    prowave_document::groove_quantize::chosen(&p.groove_templates, params.midi.groove)
        .unwrap_or_else(|| grid.map_or(tr("Off"), |(t, _)| tr(t)))
}

/// The Quantize menu: the grids, the groove templates and Make Groove Template.
pub fn quantize_items(p: &Project, params: &RegionParams) -> Vec<Item<QuantizePick>> {
    let mut items: Vec<Item<QuantizePick>> = QUANTIZE
        .iter()
        .map(|&(name, q)| {
            let on = params.midi.groove.is_none() && params.quantize == q;
            Item::checked(tr(name), on, QuantizePick::Grid(q))
        })
        .collect();
    items.push(Item::Separator);
    for (i, saved) in (0u16..).zip(&p.groove_templates) {
        let on = params.midi.groove == Some(i);
        items.push(Item::checked(&saved.name, on, QuantizePick::Groove(i)));
    }
    items.push(Item::action(tr("Make Groove Template"), QuantizePick::Make));
    items
}

/// Applies a grid or a groove of the Quantize menu to `params`. [`QuantizePick::Make`] changes
/// the project instead: see [`make_groove`].
pub fn apply_quantize(params: &mut RegionParams, pick: QuantizePick) {
    match pick {
        QuantizePick::Grid(q) => (params.quantize, params.midi.groove) = (q, None),
        QuantizePick::Groove(i) => (params.quantize, params.midi.groove) = (None, Some(i)),
        QuantizePick::Make => {}
    }
}

/// Make Groove Template from region `sel`; returns what the status line says.
pub fn make_groove(p: &mut Project, (t, r): (usize, usize)) -> String {
    match prowave_document::groove_quantize::make_from_region(p, t, r) {
        Some(name) => crate::i18n::trf("Groove template saved: {}", &[&name]),
        None => tr("no hits found to quantize").into(),
    }
}

/// The Fade Curve menu.
pub fn curve_items(current: FadeCurve) -> Vec<Item<FadeCurve>> {
    FADE_CURVES
        .iter()
        .map(|&(name, c)| Item::checked(tr(name), current == c, c))
        .collect()
}

pub fn curve_label(current: FadeCurve) -> &'static str {
    FADE_CURVES
        .iter()
        .find(|(_, c)| *c == current)
        .map_or(tr("Equal Power"), |(t, _)| tr(t))
}

/// A menu of `all` with `current` checked: Dynamics and Gate Time.
pub fn value_items<T: Copy + PartialEq>(
    all: &[T],
    current: T,
    text: impl Fn(T) -> String,
) -> Vec<Item<T>> {
    all.iter()
        .map(|&v| Item::checked(text(v), current == v, v))
        .collect()
}

/// The MIDI In Port menu: All, then the input ports.
pub fn midi_in_items(current: Option<&str>, ports: &[String]) -> Vec<Item<Option<String>>> {
    let mut items = vec![Item::checked(tr("All"), current.is_none(), None)];
    items.extend(
        ports
            .iter()
            .map(|name| Item::checked(name, current == Some(name), Some(name.clone()))),
    );
    items
}

/// The MIDI In Channel menu: All (0), then 1 to 16.
pub fn midi_channel_items(current: u8) -> Vec<Item<u8>> {
    (0..=16u8)
        .map(|n| Item::checked(channel_text(n), current == n, n))
        .collect()
}

/// What an input channel reads: 0 is every channel.
pub fn channel_text(channel: u8) -> String {
    if channel == 0 {
        tr("All").to_string()
    } else {
        channel.to_string()
    }
}

/// The MIDI Out Port menu of an External MIDI track: No Port, then the output ports.
pub fn midi_out_items(current: Option<&str>, ports: &[String]) -> Vec<Item<Option<String>>> {
    let mut items = vec![Item::checked(tr("No Port"), current.is_none(), None)];
    items.extend(
        ports
            .iter()
            .map(|name| Item::checked(name, current == Some(name), Some(name.clone()))),
    );
    items
}

/// The Flex Mode menu of an audio track.
pub fn flex_items(current: Option<FlexMode>) -> Vec<Item<Option<FlexMode>>> {
    let mut items = vec![Item::checked(tr("Off"), current.is_none(), None)];
    items.extend(FlexMode::ALL.map(|mode| {
        let text = crate::flex_edit::mode_label(mode);
        Item::checked(text, current == Some(mode), Some(mode))
    }));
    items
}

/// Sets audio track `ti`'s Flex mode. A mode turns Flex on for its regions with that
/// algorithm. Off turns it off where nothing was edited; regions with Flex edits keep them.
pub fn set_flex_mode(p: &mut Project, ti: usize, mode: Option<FlexMode>, waker: &Waker) {
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    t.params.flex_mode = mode;
    for r in 0..t.regions.len() {
        if let Some(mode) = mode {
            crate::flex_edit::set_mode(p, ti, r, mode);
            continue;
        }
        let Some(a) = p.tracks[ti].regions[r].audio.as_ref() else {
            continue;
        };
        let unedited = a
            .flex
            .as_ref()
            .is_some_and(|f| f.markers.is_empty() && f.pitch.is_empty() && f.shapes.is_empty());
        if !unedited {
            continue;
        }
        // `remove` goes back to the whole recording: keep the part the region plays.
        let part = (a.start_frame, a.len_frames);
        crate::flex_edit::remove(p, ti, r, waker);
        if let Some(a) = p.tracks[ti].regions[r].audio.as_mut() {
            (a.start_frame, a.len_frames) = part;
        }
    }
    p.song_rev += 1;
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
