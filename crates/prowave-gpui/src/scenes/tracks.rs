//! A song with everything the Tracks area draws: notes and waveforms, fades, gain, a loop, a
//! muted region, a take folder, a track stack, track alternatives, markers and a cycle.

use std::sync::{Arc, OnceLock};

use gpui::{AnyView, App, AppContext, Window};
use prowave_document::model::{
    AudioRegion, CompSegment, Note, Place, Project, Region, Take, TakeFolder, TrackAlternative,
    TrackKind,
};
use prowave_engine::AudioFile;
use prowave_studio::session::Session;

use crate::shell::Shell;

/// A made-up recording of `seconds`: an overview that swells and falls like a phrase. There is
/// no file behind it.
fn recording(seconds: u64, seed: u32) -> AudioRegion {
    const RATE: u32 = 48_000;
    let frames = seconds * u64::from(RATE);
    let peaks: Vec<(f32, f32)> = (0..seconds as usize * 400)
        .map(|i| {
            let t = i as f32 / 400.0;
            let phrase = (t * 1.7 + seed as f32).sin().abs();
            let grain = ((i as u32).wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0;
            let a = 0.55 * phrase * (0.35 + 0.65 * grain);
            (-a, a * 0.9)
        })
        .collect();
    let file = AudioFile {
        path: format!("take-{seed}.wav").into(),
        sample_rate: RATE,
        frames,
        channels: 1,
    };
    let overview = Arc::new(OnceLock::from(peaks));
    AudioRegion::whole(file, overview)
}

fn audio(name: &str, start_bar: f32, len_bars: f32, seed: u32) -> Region {
    // Bars are two seconds at the demo's 120 beats a minute.
    let sound = recording((len_bars * 2.0).ceil() as u64, seed);
    Region::from_audio(name, start_bar, len_bars, sound)
}

fn region(name: &str, start_bar: f32, len_bars: f32) -> Region {
    Region {
        name: name.to_string(),
        start_bar,
        len_bars,
        ..Region::default()
    }
}

fn phrase(from: u32, step: u32) -> Vec<Note> {
    (0..24)
        .map(|i| Note {
            start: i as f32,
            len: 0.8,
            pitch: (from + (i * step) % 12) as u8,
            vel: 90,
            ..Note::default()
        })
        .collect()
}

pub(super) fn project() -> Project {
    let mut p = Project::demo();
    for t in &mut p.tracks {
        for r in &mut t.regions {
            r.len_bars = 8.0;
            r.notes.retain(|n| n.start < 32.0);
        }
    }
    // Vocals: two recordings with fades, the second crossfading into the first.
    let vocals = p.tracks.len() - 1;
    let mut first = audio("Verse", 2.0, 5.0, 3);
    first.params.fade_in = 2.0;
    first.params.fade_out = 3.0;
    let mut second = audio("Chorus", 8.0, 6.0, 11);
    second.params.gain_db = 3.0;
    second.params.fade_in = 1.0;
    p.tracks[vocals].regions = vec![first, second];
    // The drums loop, and the bass has a muted region after its first.
    p.tracks[3].regions[0].len_bars = 4.0;
    p.tracks[3].regions[0].params.loop_beats = 32.0;
    let mut muted = p.tracks[4].regions[0].clone();
    muted.name = "Bass Fill".into();
    muted.start_bar = 10.0;
    muted.len_bars = 3.0;
    muted.params.mute = true;
    p.tracks[4].regions.push(muted);
    // The synth keeps an older version listed under it.
    let old = p.tracks[2].regions[0].clone();
    p.tracks[2].extra.alternatives = vec![TrackAlternative {
        name: "B".into(),
        regions: vec![old],
    }];
    p.tracks[2].extra.show_alternatives = true;
    // A guitar recorded in three passes, its folder open.
    let guitar = p.add_track(TrackKind::Audio);
    p.tracks[guitar].name = "Guitar".into();
    let takes = (0..3)
        .map(|k| Take {
            notes: Vec::new(),
            controls: Vec::new(),
            audio: Some(recording(16, 20 + k)),
        })
        .collect();
    let mut folder = region("Guitar Takes", 3.0, 8.0);
    folder.folder = Some(TakeFolder {
        takes,
        comp: vec![
            CompSegment {
                start: 0.0,
                end: 12.0,
                take: 0,
            },
            CompSegment {
                start: 12.0,
                end: 24.0,
                take: 2,
            },
            CompSegment {
                start: 24.0,
                end: 32.0,
                take: 1,
            },
        ],
        len: 32.0,
        open: true,
    });
    p.tracks[guitar].regions.push(folder);
    // Two keyboards in a folder stack.
    let keys = p.add_track(TrackKind::Instrument);
    p.tracks[keys].name = "Organ".into();
    let pad = p.add_track(TrackKind::Instrument);
    p.tracks[pad].name = "Strings".into();
    for (t, start, from) in [(keys, 1.0, 55), (pad, 9.0, 67)] {
        let mut made = region(&p.tracks[t].name, start, 6.0);
        made.notes = phrase(from, 5);
        p.tracks[t].regions.push(made);
    }
    p.create_track_stack(&[keys, pad], false);
    for (bar, name) in [(0.0, "Intro"), (8.0, "Verse"), (16.0, "Chorus")] {
        let at = p.add_marker(p.bar_to_beats(bar));
        p.markers[at].name = name.to_string();
    }
    p.cycle = true;
    (p.cycle_start, p.cycle_end) = (p.bar_to_beats(4.0), p.bar_to_beats(8.0));
    p.position_beats = p.bar_to_beats(2.0) + 1.5;
    p.selected_track = vocals;
    p
}

/// The song in the Tracks area, with nothing under it and one region selected.
pub(super) fn session() -> Session {
    let mut session = super::session::over(project());
    session.ui.show_mixer = false;
    let vocals = session.project.selected_track;
    session.ui.tracks.selected = Some((vocals, 1));
    session.ui.tracks.row_h = 56.0;
    session
}

pub(super) fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Shell::new(session(), cx)).into()
}

/// What the lanes are measured with: 32 tracks of 12 regions each, half of them recordings, and
/// one recording of ten minutes, zoomed out so that many show at once.
pub(super) fn heavy() -> Session {
    let mut p = Project::empty();
    p.tracks.clear();
    for i in 0..32 {
        let audio_track = i % 2 == 1;
        let kind = if audio_track {
            TrackKind::Audio
        } else {
            TrackKind::Instrument
        };
        let t = p.add_track(kind);
        for k in 0..12 {
            let start = 1.0 + 4.0 * k as f32;
            let made = if audio_track {
                audio("Take", start, 4.0, (i * 31 + k) as u32)
            } else {
                let mut made = region("Phrase", start, 4.0);
                made.notes = phrase(48 + i as u32 % 24, 5);
                made
            };
            p.tracks[t].regions.push(made);
        }
    }
    let long = p.add_track(TrackKind::Audio);
    p.tracks[long].regions = vec![audio("Ten minutes", 1.0, 300.0, 7)];
    p.move_track(long, Place::Before(0));
    let mut session = super::session::over(p);
    session.ui.show_mixer = false;
    session.ui.tracks.row_h = 36.0;
    session.ui.tracks.bar_w = 28.0;
    session
}

pub(super) fn build_heavy(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Shell::new(heavy(), cx)).into()
}
