//! Every key command does something: each is run in a few situations, and in at least one of
//! them it has to change the project or what the interface shows. A status message alone does
//! not count.
use super::command::{commands, Action, Command, Scope};
use super::memory::{Nudge, StepCursor};
use super::screensets::Layout;
use crate::arrangement::Section;
use crate::audio_editor::View;
use crate::automation_lanes::LaneKind;
use crate::event_edit::Source;
use crate::mixer::MixerMode;
use crate::model::{
    AutoMode, AutoPoint, Control, Marker, Note, Project, Take, TakeFolder, TrackKind,
};
use crate::model::{AutoTarget, Generator};
use crate::region_automation::RegionLane;
use crate::step_editor::EditMode;
use crate::tracks_area::{DragMode, Snap, TrackTool};
use crate::UiState;
use prowave_engine::NoteShape;

/// What a command can change.
fn fingerprint(p: &Project, s: &UiState) -> String {
    let doc = serde_json::to_string(&crate::project_io::to_doc(p).0).unwrap();
    let transport = format!(
        "{:?}",
        (
            p.position_beats,
            p.playing,
            p.recording,
            p.cycle,
            p.cycle_start,
            p.cycle_end,
            p.selected_track,
            p.groups_off,
            p.live.quantize,
            (s.live.rows.len(), s.live.ops.len()),
        )
    );
    let view = &s.tracks;
    let tracks = format!(
        "{:?}{:?}",
        (
            view.selection(),
            (view.bar_w, view.row_h, view.scroll_x, view.scroll_y),
        ),
        (
            view.snap,
            &view.mooring,
            view.drag_mode,
            view.tool,
            (
                view.catch,
                view.show_tempo,
                view.show_markers,
                view.show_signatures
            ),
        )
    );
    let windows = format!(
        "{:?}",
        (
            (s.show_mixer, s.show_library, s.show_inspector, s.show_lists),
            (s.show_toolbar, s.show_groups, s.bottom),
            (s.editors.score, s.editors.steps, s.editors.audio),
            (s.mixer_window.open, s.browser.open, s.transform.open),
            s.chords.shown,
        )
    );
    let lists = format!(
        "{:?}",
        (
            s.lists.tab,
            s.lists.follow,
            &s.lists.selected,
            s.lists.time_positions,
            s.lists.end_positions,
            s.lists.hidden_bits(),
        )
    );
    let editors = format!(
        "{:?}",
        (
            (
                s.piano.beat_px,
                s.piano.key_h,
                &s.piano.selected,
                s.piano.key_focus
            ),
            (
                s.piano.command,
                s.piano.clipboard.len(),
                s.piano.fits_next()
            ),
            (s.score.beat_px, s.score.selected),
            (
                s.audio_editor.view,
                s.audio_editor.zoom,
                s.audio_editor.edit_transients
            ),
            (s.audio_editor.selected_note, s.steps.mode),
            (s.flex.busy(), s.audition.len()),
        )
    );
    let strips = format!(
        "{:?}",
        p.tracks
            .iter()
            .map(|t| {
                let takes: Vec<bool> = t
                    .regions
                    .iter()
                    .filter_map(|r| r.folder.as_ref().map(|f| f.open))
                    .collect();
                let flex: Vec<u64> = t
                    .regions
                    .iter()
                    .filter_map(|r| r.audio.as_ref()?.flex.as_ref().map(|f| f.fingerprint()))
                    .collect();
                (
                    t.mute,
                    t.solo,
                    t.rec,
                    t.monitor,
                    t.folded,
                    t.group,
                    t.auto.shown,
                    takes,
                    flex,
                )
            })
            .collect::<Vec<_>>()
    );
    let mixer = format!(
        "{:?}",
        (
            (
                s.mixer.mode,
                s.mixer.filters,
                s.mixer.wide,
                s.mixer.signal_flow
            ),
            (
                s.mixer.sends_on_faders,
                s.mixer.copied.is_some(),
                s.mixer.fx_window
            ),
            (&s.tracks.track_extra, s.tracks.tools.wave_zoom),
            (s.auto_lanes.shown, s.auto_lanes.selection.range()),
            (s.midi_panic, s.new_track.open, s.lists.clipboard.len()),
            &s.live.rows,
            &s.live.ops,
            s.tracks.normalize_jobs.len(),
        )
    );
    format!(
        "{doc}\n{transport}\n{tracks}\n{windows}\n{lists}\n{editors}\n{strips}\n{mixer}\n{}",
        memory(s)
    )
}

fn memory(s: &UiState) -> String {
    let m = &s.key_commands.memory;
    let sets = &m.screensets;
    format!(
        "{:?}",
        (
            (&m.step_input, m.nudge, m.step, &m.row, m.random),
            (m.zooms, &m.naming, &m.solos),
            (sets.current, sets.locked, sets.slots.map(|x| x.is_some())),
            sets.copied.is_some(),
        )
    )
}

fn run(c: &Command, p: &mut Project, s: &mut UiState) -> bool {
    match c.action {
        Action::Run(f) => f(p, s),
        Action::Arg(f, n) => f(p, s, n),
        Action::Menu | Action::Editor => return false,
    }
    true
}

/// A situation the commands are tried in.
type Situation = fn(&mut Project, &mut UiState);

const SITUATIONS: [Situation; 12] = [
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
fn arrangement(p: &mut Project, s: &mut UiState) {
    let r = p.add_midi_region(1, 3.0, 2.0).unwrap();
    let region = &mut p.tracks[1].regions[r];
    region.notes = vec![
        note(0.1, 1.0, 60, 90),
        note(0.6, 1.0, 60, 70),
        note(0.6, 1.0, 60, 70),
        note(1.0, 0.5, 64, 100),
        note(2.0, 0.25, 67, 40),
        note(5.3, 0.5, 72, 110),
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
            color: egui::Color32::GRAY,
        });
    }
    p.chords
        .push(crate::chords::Chord::parse("Am/E", 0.0, 4.0).unwrap());
    p.arrangement.push(Section {
        start_bar: 8,
        len_bars: 2,
        name: "Chorus".into(),
        color: egui::Color32::GRAY,
    });
    p.arrangement.push(Section {
        start_bar: 1,
        len_bars: 2,
        name: "Verse".into(),
        color: egui::Color32::GRAY,
    });
    p.selected_track = 1;
    let start = p.region_start_beats(&p.tracks[1].regions[r]);
    p.position_beats = start + 1.3;
    (p.cycle_start, p.cycle_end, p.cycle) = (start + 0.5, start + 3.5, false);
    s.tracks.select_only(1, r);
    s.tracks.bar_w = 37.0;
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
fn changed(p: &mut Project, s: &mut UiState) {
    arrangement(p, s);
    let layout = Layout::of(s);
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
    let sets = &mut s.key_commands.memory.screensets;
    sets.slots[0] = Some(layout);
    sets.copied = Some(layout);
    p.tracks[t].regions[r].params.color = Some(egui::Color32::RED);
    s.key_commands.memory.zooms = [Some((55.0, 66.0)); 3];
    s.key_commands.memory.solos = vec![2];
    s.key_commands.memory.nudge = Nudge::Bar;
}

/// A closed track stack, selected.
fn closed_stack(p: &mut Project, s: &mut UiState) {
    open_stack(p, s);
    p.tracks[p.selected_track].folded = true;
}

/// An open track stack, selected.
fn open_stack(p: &mut Project, s: &mut UiState) {
    arrangement(p, s);
    p.selected_track = p.create_track_stack(&[3, 4], false).unwrap();
}

/// A folder of two takes, selected, and a second track selected with it.
fn takes(p: &mut Project, s: &mut UiState) {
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
fn audio(p: &mut Project, s: &mut UiState) {
    crate::import::import_audio(p, wav(), &egui::Context::default()).unwrap();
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

/// The middle piece of an audio region, which can grow to the next transients.
fn piece(p: &mut Project, s: &mut UiState) {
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
fn pattern(p: &mut Project, s: &mut UiState) {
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
        s.key_commands.memory.row = Some(params.rows[0].clone());
    }
}

/// A note selected in the Score Editor.
fn score(p: &mut Project, s: &mut UiState) {
    arrangement(p, s);
    let at = s.tracks.selection()[0];
    s.score.selected = Some((at, 3));
    // Another track has the focus, so there is somewhere to move the region to.
    p.selected_track = 0;
    p.tracks[at.0].regions[at.1].notes[3].len = 0.7;
}

/// Track and region automation, with a stretch of one lane selected.
fn automation(p: &mut Project, s: &mut UiState) {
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
fn live(p: &mut Project, s: &mut UiState) {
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

fn demo() -> (Project, UiState) {
    let mut s = UiState::new();
    s.chooser = None;
    (Project::demo(), s)
}

#[test]
fn every_key_command_does_something() {
    let mut dead = Vec::new();
    for c in commands() {
        if matches!(c.action, Action::Menu | Action::Editor) {
            continue;
        }
        let works = SITUATIONS.iter().any(|arrange| {
            let (mut p, mut s) = demo();
            arrange(&mut p, &mut s);
            let before = fingerprint(&p, &s);
            run(c, &mut p, &mut s);
            before != fingerprint(&p, &s)
        });
        if !works {
            dead.push(c.id);
        }
    }
    assert!(dead.is_empty(), "{} do nothing: {dead:?}", dead.len());
}
