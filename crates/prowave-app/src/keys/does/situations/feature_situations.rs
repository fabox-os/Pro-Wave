//! The situations of the commands of newer features (see [`super`]).
use super::audio;
use crate::model::{Project, TrackKind};
use crate::waterline::Range;
use crate::UiState;

/// A marquee across part of an audio region, with a track above and below.
pub(super) fn marquee(p: &mut Project, s: &mut UiState) {
    audio(p, s);
    let t = p.selected_track;
    // A recording without Flex, which can be cut.
    if let Some(a) = p.tracks[t].regions[0].audio.as_mut() {
        a.flex = None;
    }
    p.add_track(TrackKind::Instrument);
    s.tracks.clear_selection();
    s.tracks.marquee.range = Some(Range {
        start: 5.5,
        end: 8.0,
        first: t,
        last: t,
    });
}
