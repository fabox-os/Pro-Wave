//! The situations the key commands are tried in (see the parent module).
use crate::arrangement::Section;
use crate::audio_editor::View;
use crate::automation_lanes::LaneKind;
use crate::event_edit::Source;
use crate::keys::command::Scope;
use crate::keys::memory::{Nudge, StepCursor};
use crate::keys::screensets;
use crate::mixer::MixerMode;
use crate::model::{
    AutoMode, AutoPoint, AutoTarget, Control, Generator, Marker, Note, Project, Take, TakeFolder,
    TrackKind,
};
use crate::pattern::Direction;
use crate::region_automation::RegionLane;
use crate::step_editor::EditMode;
use crate::tracks_area::{DragMode, Snap, TrackTool};
use crate::waker::Waker;
use crate::ViewState;
use prowave_engine::NoteShape;

mod feature_situations;

/// A situation the commands are tried in.
pub(super) type Situation = fn(&mut Project, &mut ViewState);

pub(super) const SITUATIONS: [Situation; 25] = [
    |_, _| {},
    arrangement,
    changed,
    takes,
    open_stack,
    closed_stack,
    audio,
    piece,
    pattern,
    score,
    automation,
    live,
    versions,
    engraved,
    selected_audio,
    drum_pads,
    smart_tempo,
    pattern_changed,
    feature_situations::marquee,
    feature_situations::sampler,
    feature_situations::sampler_first_zone,
    feature_situations::quick,
    feature_situations::quick_classic,
    feature_situations::drum_kit,
    feature_situations::hidden_row,
];

fn note(start: f32, len: f32, pitch: u8, vel: u8) -> Note {
    Note {
        start,
        len,
        pitch,
        vel,
        ..Note::default()
    }
}

/// A MIDI region with overlapping, doubled and off-grid notes on the second track, selected,
/// with the playhead and the locators inside it, and markers around.
fn arrangement(p: &mut Project, s: &mut ViewState) {
    let r = p.add_midi_region(1, 3.0, 2.0).unwrap();
    let region = &mut p.tracks[1].regions[r];
    region.notes = vec![
        note(0.1, 1.0, 60, 90),
        note(0.6, 1.0, 60, 70),
        note(0.6, 1.0, 60, 70),
        note(1.0, 0.5, 64, 100),
        note(2.0, 0.25, 67, 40),
        note(5.3, 0.5, 72, 110),
        // Ends at the playhead.
        note(0.8, 0.5, 55, 60),
    ];
    region.controls = vec![
        control(0.0, 7, 90),
        control(1.0, 7, 40),
        control(1.0, 7, 40),
        control(2.0, 10, 20),
    ];
    p.add_midi_region(1, 7.0, 2.0).unwrap();
    p.add_midi_region(1, 1.0, 1.0).unwrap();
    for i in 0..24 {
        p.markers.push(Marker {
            beat: p.bar_to_beats(f64::from(i)),
            name: format!("M{i}"),
            color: crate::rgb::Rgb(160, 160, 160),
        });
    }
    p.chords
        .push(crate::chords::Chord::parse("Am/E", 0.0, 4.0).unwrap());
    p.arrangement.push(Section {
        start_bar: 8,
        len_bars: 2,
        name: "Chorus".into(),
        color: crate::rgb::Rgb(160, 160, 160),
    });
    p.arrangement.push(Section {
        start_bar: 1,
        len_bars: 2,
        name: "Verse".into(),
        color: crate::rgb::Rgb(160, 160, 160),
    });
    p.selected_track = 1;
    let start = p.region_start_beats(&p.tracks[1].regions[r]);
    p.position_beats = start + 1.3;
    (p.cycle_start, p.cycle_end, p.cycle) = (start + 0.5, start + 3.5, false);
    s.tracks.select_only(1, r);
    s.tracks.bar_w = 37.0;
    (s.tracks.scroll_x, s.tracks.scroll_y) = (500.0, 120.0);
    s.key_commands.memory.snapshots = vec![[20.0, 60.0, 0.0, 0.0], [80.0, 60.0, 10.0, 0.0]];
    s.key_commands.memory.snapshot_at = Some(0);
    s.arrangement.selected = Some(1);
    p.tracks[1].regions[r].extra.recorded_bar = Some(9.0);
    s.piano.selected = vec![1, 3];
    s.lists.selected = vec![((1, r), Source::Note(1)), ((1, r), Source::Note(3))];
    s.piano.beat_px = 61.0;
}

fn control(start: f32, num: u8, val: u16) -> Control {
    Control {
        start,
        num,
        val,
        chan: 0,
    }
}

/// Everything switched away from its usual value, so that resets and "off" commands bite.
fn changed(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    let layout = screensets::layout_of(s);
    let empty = p.add_track(TrackKind::Instrument);
    p.tracks.swap(2, empty);
    p.tracks[1].output = 1;
    for kind in [TrackKind::Aux, TrackKind::Output, TrackKind::ExternalMidi] {
        p.add_track(kind);
    }
    let audio_tracks = p.tracks.iter_mut().filter(|t| t.kind == TrackKind::Audio);
    for (t, input) in audio_tracks.zip([3, 1]) {
        t.input = prowave_engine::InputSource::Mono(input);
    }
    p.add_midi_region(1, 4.0, 2.0).unwrap();
    p.selected_track = 1;
    s.mixer.mode = MixerMode::Single;
    (p.punch_start, p.punch_end) = (8.0, 12.0);
    s.tracks.tool = TrackTool::Pencil;
    s.tracks.snap = Snap::Bar;
    s.tracks.drag_mode = DragMode::ShuffleR;
    s.tracks.mooring.division = 4;
    s.piano.set_fit(false);
    let step = &mut s.key_commands.memory.step_input;
    (step.value, step.velocity) = (4, 30);
    for t in &mut p.tracks {
        (t.mute, t.solo, t.rec, t.monitor) = (true, true, true, true);
        (t.pan, t.volume_db, t.height) = (0.5, -7.0, 2.0);
    }
    p.tracks[0].name = "Zebra".into();
    p.tracks[0].midi_channel = 9;
    let (t, r) = s.tracks.selection()[0];
    p.tracks[t].regions[r].len_bars = 4.0;
    let params = &mut p.tracks[t].regions[r].params;
    (params.mute, params.quantize, params.transpose) = (true, Some(0.5), 3);
    (params.velocity, params.gain_db, params.loop_beats) = (5, 4.0, 8.0);
    (params.fade_in, params.fade_out, params.crossfade) = (1.0, 1.0, true);
    s.lists.selected.clear();
    s.piano.selected.clear();
    s.lists.clipboard = Default::default();
    s.editors.score = true;
    s.editors.audio = true;
    s.show_mixer = true;
    s.mixer_window.open = true;
    s.tracks.row_h = 91.0;
    s.tracks.scroll_x = 500.0;
    s.tracks.scroll_y = 50.0;
    s.live.press(p, 0, 0);
    s.live.release(p);
    p.live.quantize = crate::live::Quantize::Off;
    p.extras.screensets.slots.insert(1, layout);
    s.key_commands.memory.copied_screenset = Some(layout);
    p.tracks[t].regions[r].params.color = Some(crate::rgb::Rgb(255, 0, 0));
    s.key_commands.memory.zooms = [Some((55.0, 66.0)); 3];
    s.key_commands.memory.solos = vec![2];
    s.key_commands.memory.nudge = Nudge::Bar;
}

/// A closed track stack, selected.
fn closed_stack(p: &mut Project, s: &mut ViewState) {
    open_stack(p, s);
    p.tracks[p.selected_track].folded = true;
}

/// An open track stack, selected.
fn open_stack(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    p.selected_track = p.create_track_stack(&[3, 4], false).unwrap();
}

/// A folder of two takes, selected, and a second track selected with it.
fn takes(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    let r = p.add_midi_region(2, 2.0, 2.0).unwrap();
    let take = |pitch| Take {
        notes: vec![note(0.0, 1.0, pitch, 80)],
        ..Take::default()
    };
    let region = &mut p.tracks[2].regions[r];
    region.folder = Some(TakeFolder::new(vec![take(60), take(62)], 8.0));
    s.tracks.select_only(2, r);
    p.selected_track = 2;
}

fn wav() -> &'static std::path::Path {
    static WAV: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    WAV.get_or_init(|| {
        let path = std::env::temp_dir().join(format!("prowave-keys-{}.wav", std::process::id()));
        crate::flex_edit::tests::write_clicks(&path, &[0.53, 1.02, 1.47, 2.04, 2.5], 4.0);
        path
    })
}

/// An audio region selected, with the playhead inside.
fn audio(p: &mut Project, s: &mut ViewState) {
    crate::import::import_audio(p, wav(), &Waker::default()).unwrap();
    let t = p.tracks.len() - 1;
    p.tracks[t].regions[0].start_bar = 2.0;
    p.tracks[t].regions[0].params.gain_db = 2.0;
    p.selected_track = t;
    p.position_beats = 5.5;
    (p.cycle_start, p.cycle_end) = (4.5, 7.0);
    s.tracks.select_only(t, 0);
    s.audio_editor.zoom = 120.0;
    crate::flex_edit::set_mode(p, t, 0, prowave_engine::FlexMode::Monophonic);
    let region = p.tracks[t].regions[0].audio.as_mut().unwrap();
    region.flex.as_mut().unwrap().shapes.push(NoteShape {
        drift: 0.5,
        ..NoteShape::new(0.0, 0.5)
    });
    s.audio_editor.view = View::FlexPitch;
}

/// A recording without Flex with a stretch selected, an anchor in it and a backup of a part.
fn selected_audio(p: &mut Project, s: &mut ViewState) {
    audio(p, s);
    let t = p.selected_track;
    let region = &mut p.tracks[t].regions[0];
    region.extra.anchor = Some(52_920);
    let a = region.audio.as_mut().unwrap();
    a.flex = None;
    region.extra.backup = Some(crate::model::AudioBackup {
        path: a.file.path.clone(),
        start_frame: 4_410,
        len_frames: Some(44_100),
    });
    let path = a.file.path.clone();
    s.audio_editor.selection = Some((path.clone(), 0.6, 1.9));
    s.audio_editor.view = View::Track;
    // The file is selected in Project Audio, its regions on show, and played only in part.
    s.browser.project_audio.selected = vec![path.clone()];
    s.browser.project_audio.expanded = [path].into();
    let a = p.tracks[t].regions[0].audio.as_mut().unwrap();
    (a.start_frame, a.len_frames) = (4_410, Some(88_200));
}

/// The middle piece of an audio region, which can grow to the next transients.
fn piece(p: &mut Project, s: &mut ViewState) {
    audio(p, s);
    let t = p.selected_track;
    let region = &mut p.tracks[t].regions[0];
    region.len_bars = 0.5;
    let audio = region.audio.as_mut().unwrap();
    audio.flex = None;
    audio.start_frame = 39_690;
    audio.len_frames = Some(44_100);
}

/// A pattern region selected in the Step Sequencer, with a row copied.
fn pattern(p: &mut Project, s: &mut ViewState) {
    let t = p.add_track(TrackKind::Instrument);
    let r = p.add_generated_region(t, false, 1.0).unwrap();
    p.selected_track = t;
    s.tracks.select_only(t, r);
    s.key_commands.memory.focus = Some(Scope::Steps);
    s.steps.mode = EditMode::Tie;
    s.key_commands.memory.step = StepCursor { row: 1, step: 2 };
    if let Some(Generator::Pattern(params)) = p.tracks[t].regions[r]
        .generated
        .as_mut()
        .map(|g| &mut g.source)
    {
        for (i, row) in params.rows.iter_mut().enumerate() {
            for (j, step) in row.steps.iter_mut().enumerate() {
                *step = if (i + j) % 3 == 0 { 90 } else { 0 };
            }
        }
        params.rows[1].steps[2] = 70;
        let row = &mut params.rows[1].opts;
        (row.loop_start, row.loop_end, row.subrows) = (1, 8, true);
        s.key_commands.memory.row = Some(params.rows[0].clone());
    }
    // The notes the steps make, so that writing them again is no change of its own.
    p.regenerate(t, r);
}

/// The pattern again with its settings away from their defaults: swung, played backwards, the
/// cursor's row with its subrows closed, tied steps and a row without any.
fn pattern_changed(p: &mut Project, s: &mut ViewState) {
    pattern(p, s);
    let (t, r) = s.tracks.selection()[0];
    if let Some(Generator::Pattern(params)) = p.tracks[t].regions[r]
        .generated
        .as_mut()
        .map(|g| &mut g.source)
    {
        params.swing = 0.5;
        params.direction = Direction::Backward;
        let row = &mut params.rows[1];
        row.opts.subrows = false;
        (row.tie[2], row.tie[5]) = (true, true);
        params.rows[2].steps.fill(0);
    }
    p.regenerate(t, r);
}

/// A note selected in the Score Editor.
fn score(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    let at = s.tracks.selection()[0];
    s.score.selected = Some((at, 3));
    // The Step Editor shows the region, with a lane copied and another one selected.
    crate::step_lanes::ops::copy_lane(p, s);
    s.step_lanes.selected = 1;
    // Another track has the focus, so there is somewhere to move the region to.
    p.selected_track = 0;
    p.tracks[at.0].regions[at.1].notes[3].len = 0.7;
    // A low note, for the other staff.
    p.tracks[at.0].regions[at.1]
        .notes
        .push(note(3.0, 1.0, 40, 80));
}

/// The score again, with a low note selected that was written by hand: nudged, unbeamed and
/// fingered.
fn engraved(p: &mut Project, s: &mut ViewState) {
    score(p, s);
    let ((t, r), _) = s.score.selected.unwrap();
    let notes = &mut p.tracks[t].regions[r].notes;
    let low = notes.len() - 1;
    notes[low].score.dy = 1;
    notes[low].score.beam = crate::model::Beaming::Unbeamed;
    notes[low].score.finger = 2;
    s.score.selected = Some(((t, r), low));
}

/// Track and region automation, with a stretch of one lane selected.
fn automation(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    let points = |values: &[(f64, f32)]| -> Vec<AutoPoint> {
        values.iter().map(|&(b, v)| AutoPoint::new(b, v)).collect()
    };
    let auto = &mut p.tracks[1].auto;
    auto.mode = AutoMode::Latch;
    auto.volume = points(&[
        (0.0, -6.0),
        (1.0, -6.0),
        (2.0, -6.0),
        (9.0, 0.0),
        (30.0, -3.0),
    ]);
    auto.pan = points(&[(8.0, 0.2), (10.0, -0.2)]);
    let (t, r) = s.tracks.selection()[0];
    p.tracks[t].regions[r].auto.lanes.push(RegionLane {
        target: AutoTarget::Volume,
        points: points(&[(0.0, -1.0), (1.0, -2.0)]),
    });
    p.tracks[1].auto.volume.push(AutoPoint::new(500.0, -3.0));
    s.auto_lanes
        .selection
        .set_range(Some(((1, None), 0.0, 12.0)));
    s.auto_lanes.shown = Some(LaneKind::Track);
}

/// Cells on the first tracks, one playing, and a group of two tracks.
fn live(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    let region = p.tracks[1].regions[0].clone();
    for track in p.tracks.iter_mut().take(3) {
        let cell = crate::live::LiveCell {
            region: region.clone(),
            mode: crate::live::Mode::StartStop,
            beats: 4.0,
        };
        track.live = vec![Some(Box::new(cell)); 8];
    }
    p.live.quantize = crate::live::Quantize::Quarter;
    s.live.press(p, 1, 0);
    s.live.release(p);
    s.live.rows[1].playing = Some((0, 0.0));
    s.live.focus = 2;
    if let Some(cell) = &mut p.tracks[1].live[2] {
        cell.region.name = "Another loop".into();
    }
    s.tracks.select_many(&[(0, 0), (1, 0)]);
    s.mixer.copied = Some(crate::mixer::CopiedStrip::of(&p.tracks[2]));
    s.library.loaded = Some((1, 0));
    s.library.sound_dir = Some(std::env::temp_dir().join("prowave-keys-sounds"));
    p.tracks[1].name = "A track".into();
    p.selected_track = 1;
    s.tracks.select_many(&[(1, 1), (1, 2)]);
    s.tracks.track_extra = vec![0];
    let group = p.add_group("Keys").unwrap();
    p.assign_group(0, Some(group));
}

/// Track versions, a hidden track and nine groups.
fn versions(p: &mut Project, s: &mut ViewState) {
    arrangement(p, s);
    p.new_alternative(1, true);
    p.new_alternative(1, true);
    p.tracks[3].extra.hidden = true;
    for i in 0..9 {
        let group = p.add_group(&format!("G{i}")).unwrap();
        let t = p.add_track(TrackKind::Instrument);
        p.assign_group(t, Some(group));
    }
    p.selected_track = 1;
}

/// A Drum Machine track is selected, on a pad that is in an exclusive group.
fn drum_pads(p: &mut Project, s: &mut ViewState) {
    let t = p.add_track(TrackKind::Instrument);
    let mut kit = crate::drum_kit::DrumsUse::new();
    kit.pads[1].settings.choke = 3;
    p.set_drums(t, kit);
    p.sync_pad_tracks();
    p.selected_track = t;
    s.drum_pad = 1;
}

/// An audio region is in the Smart Tempo Editor, zoomed in, with beats found and some selected.
fn smart_tempo(p: &mut Project, s: &mut ViewState) {
    audio(p, s);
    let (t, r) = (p.selected_track, 0);
    let region = &p.tracks[t].regions[r];
    let path = region.audio.as_ref().unwrap().file.path.clone();
    p.position_beats = p.region_start_beats(region) + 3.0;
    let e = &mut s.tracks.tempo_editor;
    e.target = Some((t, r, path));
    e.found = crate::smart_tempo_beats::Beats::new(vec![0.53, 1.02, 1.6, 2.04, 2.5, 3.1]);
    e.found.downbeat = 1;
    e.zoom = 400.0;
    e.view.left = 0.5;
    e.view.selection = Some((0.9, 2.6));
}
