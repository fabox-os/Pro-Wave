//! The inspector in a test window: the egui app's tests of it, under their names.

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use prowave_document::model::{EPianoUse, Project, SamplerUse, SoundFontUse, Track, TrackKind};
use prowave_document::sampler_load::SamplerSource;
use prowave_gpui::shell::Shell;
use support::*;

fn project<T>(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    look: impl Fn(&Project) -> T,
) -> T {
    read(shell, cx, |s| look(&s.project))
}

/// A window on a project of one Instrument track, the Track section open.
fn one_track(cx: &mut TestAppContext, track: Track) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        s.project.tracks.clear();
        s.project.tracks.push(track);
        s.project.selected_track = 0;
        s.ui.inspector.track_open = true;
    });
    (shell, cx)
}

#[gpui::test]
fn a_soundfont_track_draws_and_keeps_its_setting(cx: &mut TestAppContext) {
    let mut track = Track::new("Organ", TrackKind::Instrument);
    track.soundfont = Some(SoundFontUse {
        path: "/nonexistent/GeneralMIDI.sf2".into(),
        bank: 0,
        program: 19,
    });
    let (shell, cx) = one_track(cx, track);
    assert!(drawn(cx, "soundfont"));
    let program = project(&shell, cx, |p| {
        p.tracks[0].soundfont.as_ref().map(|s| s.program)
    });
    assert_eq!(program, Some(19), "drawing the row changes nothing");
}

#[gpui::test]
fn an_electric_piano_track_draws_its_dials_and_keeps_them(cx: &mut TestAppContext) {
    let mut track = Track::new("Wurli", TrackKind::Instrument);
    let mut dials = prowave_engine::epiano::defaults();
    dials[prowave_engine::epiano::dial::BARK] = 0.8;
    track.epiano = Some(EPianoUse { params: dials });
    let (shell, cx) = one_track(cx, track);
    let bark = format!("piano{}", prowave_engine::epiano::dial::BARK);
    assert!(drawn(cx, &bark));
    assert_eq!(
        project(&shell, cx, |p| p.tracks[0].epiano),
        Some(EPianoUse { params: dials }),
        "drawing the dials changes nothing"
    );
    let before = undo_steps(&shell, cx);
    drag_up(cx, &bark, -40.0);
    let turned = project(&shell, cx, |p| {
        p.tracks[0]
            .epiano
            .map(|e| e.params[prowave_engine::epiano::dial::BARK])
    });
    assert!(turned < Some(0.8), "{turned:?}");
    assert_eq!(undo_steps(&shell, cx), before + 1);
}

#[gpui::test]
fn a_sampler_track_draws_its_rows_and_keeps_its_setting(cx: &mut TestAppContext) {
    let sources = [
        SamplerSource::Audio {
            path: "/s/pad.wav".into(),
            root: 60,
            looped: false,
        },
        SamplerSource::Sfz("/s/kit.sfz".into()),
    ];
    for source in sources {
        let audio = matches!(source, SamplerSource::Audio { .. });
        let mut track = Track::new("Samples", TrackKind::Instrument);
        track.sampler = Some(SamplerUse::new(source));
        let before = track.sampler.clone();
        let (shell, cx) = one_track(cx, track);
        let level = format!("sampler{}", prowave_engine::sampler::dial::LEVEL);
        assert!(drawn(cx, &level));
        assert_eq!(drawn(cx, "sampler_root"), audio);
        assert_eq!(drawn(cx, "sampler_loop"), audio);
        assert_eq!(project(&shell, cx, |p| p.tracks[0].sampler.clone()), before);
    }
}

#[gpui::test]
fn a_region_plays_them_and_the_inspector_edits_them(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        let p = &mut s.project;
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        p.add_midi_region(0, 3.0, 1.0).unwrap();
        p.selected_track = 0;
        s.ui.tracks.select_only(0, 0);
        s.ui.inspector.more_open = true;
    });
    let before = undo_steps(&shell, cx);
    // The Loop box fills up to the next region, and More edits Score.
    click(cx, "region_loop");
    click(cx, "region_score");
    let params = project(&shell, cx, |p| p.tracks[0].regions[0].params);
    assert_eq!(params.loop_beats, 4.0);
    assert!(!params.midi.score);
    assert_eq!(undo_steps(&shell, cx), before + 2);
}

#[gpui::test]
fn a_region_value_is_dragged_and_one_undo_takes_it_back(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    change(&shell, cx, |s| {
        let p = &mut s.project;
        p.tracks.clear();
        p.add_track(TrackKind::Instrument);
        p.add_midi_region(0, 1.0, 1.0).unwrap();
        p.selected_track = 0;
        s.ui.tracks.select_only(0, 0);
    });
    let transpose = |shell: &Entity<Shell>, cx: &mut VisualTestContext| {
        project(shell, cx, |p| p.tracks[0].regions[0].params.transpose)
    };
    drag_up(cx, "region_transpose", 40.0);
    assert!(transpose(&shell, cx) > 0);
    key(cx, UNDO);
    assert_eq!(transpose(&shell, cx), 0);
}

#[gpui::test]
fn the_sections_open_and_close(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert!(!drawn(cx, "channel"));
    click(cx, "track-head");
    assert!(read(&shell, cx, |s| s.ui.inspector.track_open));
    assert!(drawn(cx, "channel"));
    click(cx, "track-head");
    assert!(!drawn(cx, "channel"));
}
