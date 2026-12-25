//! The right-click menus of the Tracks area (lanes, regions, track headers): what is in them and
//! what each entry does.
use super::{delete_selected, repeat_selected, set_locators_by_region, zoom_to_fit};
use crate::i18n::tr;
use crate::model::{Project, TrackKind};
use crate::native_popup::Item;
use crate::{Bottom, ViewState};

/// An entry picked in one of the Tracks area's right-click menus.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CtxAction {
    NewTrack(TrackKind),
    ZoomToFit,
    OpenPianoRoll,
    /// A Pattern or Drummer region becomes an ordinary MIDI region.
    ConvertToMidi(usize, usize),
    /// An empty MIDI region at `bar` on `track`, opened in the Piano Roll.
    CreateMidiRegion {
        track: usize,
        bar: f32,
    },
    /// A generated Pattern region at `bar`.
    CreatePatternRegion {
        track: usize,
        bar: f32,
    },
    /// A Drummer region at `bar`.
    CreateDrummerRegion {
        track: usize,
        bar: f32,
    },
    ToggleRegionMute(usize, usize),
    ToggleReverse(usize, usize),
    ToggleTakeFolder(usize, usize),
    FlattenTakeFolder(usize, usize),
    Normalize(usize, usize),
    /// Lookout: the region's spectrogram in a window.
    ShowSpectrogram(usize, usize),
    /// Inkwave: asks for a picture and paints it into a new audio track.
    PaintImage,
    /// Smart Tempo: say the region's tempo (false) or make it the project's (true).
    DetectTempo(usize, usize, bool),
    /// Smart Tempo of every audio region together (multitrack).
    AdaptTempoToAll,
    SmartTempoEditor(usize, usize),
    FlexMode(usize, usize, prowave_engine::FlexMode),
    Flex(usize, usize, crate::flex_edit::Command),
    FlexRemove(usize, usize),
    FlexKeepFormants(usize, usize),
    RepeatRegion,
    LocatorsByRegion,
    DeleteRegion,
    CreateStack(usize),
    ReleaseStack(usize),
    ToggleMute(usize),
    ToggleSolo(usize),
    ResetHeight(usize),
    DeleteTrack(usize),
    /// Makes the track the Groove Track, or (if it is) no track.
    ToggleGrooveTrack(usize),
    ToggleFollowGroove(usize),
}

impl CtxAction {
    /// The key command whose key the menu shows beside the entry.
    pub fn shortcut_id(self) -> Option<&'static str> {
        match self {
            CtxAction::RepeatRegion => Some("region.repeat"),
            CtxAction::DeleteRegion => Some("Delete"),
            _ => None,
        }
    }
}

fn line(text: &str, action: CtxAction) -> Item<CtxAction> {
    Item::action(text, action)
}

/// The entries that add a track.
fn new_tracks() -> Vec<Item<CtxAction>> {
    let mut items: Vec<Item<CtxAction>> = [
        (tr("New Software Instrument Track"), TrackKind::Instrument),
        (tr("New Audio Track"), TrackKind::Audio),
        (tr("New Aux Track"), TrackKind::Aux),
        (tr("New VCA Track"), TrackKind::Vca),
        (tr("New External MIDI Track"), TrackKind::ExternalMidi),
    ]
    .into_iter()
    .map(|(label, kind)| line(label, CtxAction::NewTrack(kind)))
    .collect();
    items.push(Item::Separator);
    items.push(line(tr("Paint Image to Audio…"), CtxAction::PaintImage));
    items
}

/// The menu of an empty stretch of a lane: `at` is the track and bar it was opened on.
pub fn lane_menu(p: &Project, at: Option<(usize, f32)>) -> Vec<Item<CtxAction>> {
    let mut items = Vec::new();
    if let Some((row, bar)) = at {
        if let Some(track) = p.tracks.get(row) {
            if track.kind.has_regions() && track.kind != TrackKind::Audio {
                items.push(Item::action(
                    tr("Create MIDI Region"),
                    CtxAction::CreateMidiRegion { track: row, bar },
                ));
                if track.kind == TrackKind::Instrument {
                    items.push(Item::action(
                        tr("Create Pattern Region"),
                        CtxAction::CreatePatternRegion { track: row, bar },
                    ));
                }
                if track.kind == TrackKind::Drummer {
                    items.push(Item::action(
                        tr("Create Drummer Region"),
                        CtxAction::CreateDrummerRegion { track: row, bar },
                    ));
                }
                items.push(Item::Separator);
            }
        }
    }
    items.extend(new_tracks());
    items.push(Item::Separator);
    items.push(line(tr("Zoom to Fit"), CtxAction::ZoomToFit));
    items
}

/// The menu of region `ri` of track `ti`.
pub fn region_menu(p: &Project, ti: usize, ri: usize) -> Vec<Item<CtxAction>> {
    let Some(track) = p.tracks.get(ti) else {
        return Vec::new();
    };
    let Some(region) = track.regions.get(ri) else {
        return Vec::new();
    };
    let is_audio = track.kind == TrackKind::Audio;
    let generated = region.generated.is_some();
    let mut items = Vec::new();
    if !is_audio {
        let open = if generated {
            tr("Open Editor")
        } else {
            tr("Open in Piano Roll")
        };
        items.push(line(open, CtxAction::OpenPianoRoll));
        if generated {
            items.push(line(
                tr("Convert to MIDI Region"),
                CtxAction::ConvertToMidi(ti, ri),
            ));
        }
        items.push(Item::Separator);
    }
    if let Some(folder) = &region.folder {
        let toggle = if folder.open {
            tr("Close Take Folder")
        } else {
            tr("Open Take Folder")
        };
        items.push(line(toggle, CtxAction::ToggleTakeFolder(ti, ri)));
        items.push(line(
            tr("Flatten Take Folder"),
            CtxAction::FlattenTakeFolder(ti, ri),
        ));
        items.push(Item::Separator);
    }
    let mute = if region.params.mute {
        tr("Unmute Region")
    } else {
        tr("Mute Region")
    };
    items.push(line(mute, CtxAction::ToggleRegionMute(ti, ri)));
    if is_audio {
        let keep_formants = region
            .audio
            .as_ref()
            .and_then(|a| a.flex.as_ref())
            .map(|f| f.keep_formants);
        items.extend(audio_items(ti, ri, keep_formants));
    }
    items.push(line(tr("Repeat Region"), CtxAction::RepeatRegion));
    items.push(line(
        tr("Set Locators by Region"),
        CtxAction::LocatorsByRegion,
    ));
    items.push(Item::Separator);
    items.push(line(tr("Delete"), CtxAction::DeleteRegion));
    items
}

/// What the menu of an audio region adds. `keep_formants` is set for a region with a Flex
/// edit, the only kind with pitch moves to keep the formants of.
fn audio_items(ti: usize, ri: usize, keep_formants: Option<bool>) -> Vec<Item<CtxAction>> {
    use crate::flex_edit::Command;
    let flex = |text: &str, command| line(text, CtxAction::Flex(ti, ri, command));
    let smart_tempo = vec![
        line(
            tr("Smart Tempo Editor…"),
            CtxAction::SmartTempoEditor(ti, ri),
        ),
        line(tr("Detect Tempo"), CtxAction::DetectTempo(ti, ri, false)),
        line(
            tr("Adapt Project Tempo to Region"),
            CtxAction::DetectTempo(ti, ri, true),
        ),
        line(
            tr("Adapt Project Tempo to All Audio Regions"),
            CtxAction::AdaptTempoToAll,
        ),
        flex(
            tr("Region Follows Project Tempo"),
            Command::FollowProjectTempo,
        ),
    ];
    let modes = prowave_engine::FlexMode::ALL
        .into_iter()
        .map(|mode| {
            Item::action(
                crate::flex_edit::mode_label(mode),
                CtxAction::FlexMode(ti, ri, mode),
            )
        })
        .collect();
    let flex_time = vec![
        Item::sub(tr("Flex Mode"), modes),
        flex(
            tr("Quantize Audio to 1/16"),
            Command::Quantize { grid: 0.25 },
        ),
        flex(tr("Quantize Audio to 1/8"), Command::Quantize { grid: 0.5 }),
        flex(
            tr("Quantize Audio to Groove Track"),
            Command::QuantizeGroove(None),
        ),
        flex(tr("Make Groove Template"), Command::MakeGroove),
        line(tr("Remove Flex Edits"), CtxAction::FlexRemove(ti, ri)),
    ];
    let mut pitch = vec![
        flex(tr("Correct Pitch to Key"), Command::CorrectPitch),
        flex(
            tr("Create MIDI Track from Flex Pitch"),
            Command::MidiFromPitch,
        ),
    ];
    if let Some(keep) = keep_formants {
        pitch.push(Item::Separator);
        let label = if keep {
            tr("Let Formants Follow Pitch")
        } else {
            tr("Keep Formants")
        };
        pitch.push(line(label, CtxAction::FlexKeepFormants(ti, ri)));
    }
    vec![
        line(tr("Normalize Region Gain"), CtxAction::Normalize(ti, ri)),
        line(tr("Show Spectrogram"), CtxAction::ShowSpectrogram(ti, ri)),
        Item::sub(tr("Smart Tempo"), smart_tempo),
        Item::sub(tr("Flex Time"), flex_time),
        Item::sub(tr("Flex Pitch"), pitch),
        line(tr("Reverse Region"), CtxAction::ToggleReverse(ti, ri)),
    ]
}

/// The menu of track `i`'s header.
pub fn track_menu(p: &Project, v: &super::TracksView, i: usize) -> Vec<Item<CtxAction>> {
    let Some(t) = p.tracks.get(i) else {
        return Vec::new();
    };
    // Two or more tracks are selected, so they can be made into a track stack.
    let stackable = v.selected_tracks(p).len() >= 2;
    let last = p.tracks.len() == 1;
    let follow = crate::groove::groove_track(p)
        .filter(|g| *g != i)
        .map(|_| t.params.follow_groove);
    let mut items = new_tracks();
    items.push(Item::Separator);
    items.push(line(tr("Create Track Stack"), CtxAction::CreateStack(i)).enabled(stackable));
    if t.is_stack_parent() {
        items.push(line(tr("Release Track Stack"), CtxAction::ReleaseStack(i)));
    }
    items.push(Item::Separator);
    let mute = if t.mute {
        tr("Unmute Track")
    } else {
        tr("Mute Track")
    };
    items.push(line(mute, CtxAction::ToggleMute(i)));
    let solo = if t.solo {
        tr("Unsolo Track")
    } else {
        tr("Solo Track")
    };
    items.push(line(solo, CtxAction::ToggleSolo(i)));
    if t.height != 1.0 {
        items.push(line(tr("Reset Track Height"), CtxAction::ResetHeight(i)));
    }
    items.push(Item::Separator);
    let groove = if t.params.groove {
        tr("Clear Groove Track")
    } else {
        tr("Set as Groove Track")
    };
    items.push(line(groove, CtxAction::ToggleGrooveTrack(i)));
    if let Some(follows) = follow {
        let label = if follows {
            tr("Stop Following Groove Track")
        } else {
            tr("Follow Groove Track")
        };
        items.push(line(label, CtxAction::ToggleFollowGroove(i)));
    }
    items.push(Item::Separator);
    items.push(line(tr("Delete Track"), CtxAction::DeleteTrack(i)).enabled(!last));
    items
}

/// Track numbers shifted, so a remembered region or note selection may point at another track.
pub fn forget_track_indexes(s: &mut ViewState) {
    s.tracks.clear_selection();
    s.tracks.track_extra.clear();
    s.piano.selected.clear();
}

/// Runs a right-click menu entry. `lanes_w` is the width of the lanes, for Zoom to Fit. An entry
/// that opens a window the interface draws itself is given back.
pub fn apply_ctx(
    action: CtxAction,
    p: &mut Project,
    s: &mut ViewState,
    lanes_w: f32,
) -> Option<CtxAction> {
    let v = &mut s.tracks;
    match action {
        CtxAction::NewTrack(kind) => {
            p.add_track(kind);
        }
        CtxAction::ZoomToFit => zoom_to_fit(p, v, lanes_w),
        CtxAction::OpenPianoRoll => s.bottom = Bottom::PianoRoll,
        CtxAction::ConvertToMidi(t, r) => p.convert_to_midi_region(t, r),
        CtxAction::CreateMidiRegion { track, bar } => {
            if let Some(ri) = p.add_empty_region(track, bar) {
                p.selected_track = track;
                v.select_only(track, ri);
                s.bottom = Bottom::PianoRoll;
            }
        }
        CtxAction::CreatePatternRegion { track, bar } => {
            if let Some(ri) = p.add_generated_region(track, false, bar) {
                p.selected_track = track;
                v.select_only(track, ri);
                s.bottom = Bottom::PianoRoll;
            }
        }
        CtxAction::CreateDrummerRegion { track, bar } => {
            if let Some(ri) = p.add_generated_region(track, true, bar) {
                p.selected_track = track;
                v.select_only(track, ri);
            }
        }
        CtxAction::ToggleRegionMute(t, r) => {
            if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                region.params.mute = !region.params.mute;
                p.song_rev += 1;
            }
        }
        CtxAction::ToggleTakeFolder(t, r) => {
            if let Some(f) = p
                .tracks
                .get_mut(t)
                .and_then(|t| t.regions.get_mut(r))
                .and_then(|r| r.folder.as_mut())
            {
                f.open = !f.open;
            }
        }
        // The comp as it is becomes an ordinary region: the other takes are let go.
        CtxAction::FlattenTakeFolder(t, r) => {
            if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                region.folder = None;
            }
        }
        CtxAction::ToggleReverse(t, r) => {
            if let Some(region) = p.tracks.get_mut(t).and_then(|t| t.regions.get_mut(r)) {
                region.params.reverse = !region.params.reverse;
                // The engine plays a clip's edits only after the song is rebuilt.
                p.song_rev += 1;
            }
        }
        CtxAction::Normalize(t, r) => super::start_normalize(p, s, t, r),
        CtxAction::ShowSpectrogram(..) => return Some(action),
        CtxAction::PaintImage => s.inkwave.pick = true,
        CtxAction::DetectTempo(t, r, adapt) => crate::smart_tempo::start(p, s, t, r, adapt),
        CtxAction::AdaptTempoToAll => crate::smart_tempo::start_all(p, s),
        CtxAction::ToggleGrooveTrack(i) => {
            let was = p.tracks.get(i).is_some_and(|t| t.params.groove);
            crate::groove::set_groove_track(p, (!was).then_some(i));
        }
        CtxAction::ToggleFollowGroove(i) => {
            if let Some(t) = p.tracks.get_mut(i) {
                t.params.follow_groove = !t.params.follow_groove;
                p.song_rev += 1;
            }
        }
        CtxAction::SmartTempoEditor(t, r) => crate::smart_tempo::open_editor(p, s, t, r),
        CtxAction::FlexMode(t, r, mode) => {
            crate::flex_edit::set_mode(p, t, r, mode);
            p.song_rev += 1;
        }
        CtxAction::Flex(t, r, command) => crate::flex_edit::start(p, s, t, r, command),
        CtxAction::FlexRemove(t, r) => s.flex.remove_later(t, r),
        CtxAction::FlexKeepFormants(t, r) => {
            crate::flex_edit::toggle_keep_formants(p, t, r);
            p.song_rev += 1;
        }
        CtxAction::RepeatRegion => repeat_selected(p, v),
        CtxAction::LocatorsByRegion => set_locators_by_region(p, v),
        CtxAction::DeleteRegion => delete_selected(p, v),
        CtxAction::CreateStack(_) => s.stack_dialog.open(),
        CtxAction::ReleaseStack(i) => {
            if p.release_track_stack(i) {
                forget_track_indexes(s);
            }
        }
        CtxAction::ToggleMute(i) => {
            if let Some(mute) = p.tracks.get(i).map(|t| !t.mute) {
                p.set_folder_flags(i, Some(mute), None);
            }
        }
        CtxAction::ToggleSolo(i) => {
            if let Some(solo) = p.tracks.get(i).map(|t| !t.solo) {
                p.set_folder_flags(i, None, Some(solo));
            }
        }
        CtxAction::ResetHeight(i) => {
            if let Some(t) = p.tracks.get_mut(i) {
                t.height = 1.0;
            }
        }
        CtxAction::DeleteTrack(i) => {
            if p.delete_track(i) {
                forget_track_indexes(s);
            }
        }
    }
    None
}
