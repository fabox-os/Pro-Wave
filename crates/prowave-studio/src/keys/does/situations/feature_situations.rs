//! The situations of the commands of newer features (see [`super`]).
use super::audio;
use crate::instruments::mapping::{Group, Mapping, ZoneDef};
use crate::instruments::quick::{QuickDef, QuickMode};
use crate::model::{Project, SamplerUse, TrackKind};
use crate::sampler_load::SamplerSource;
use crate::waterline::Range;
use crate::ViewState;
use prowave_engine::sampler::LoopMode;

/// A marquee across part of an audio region, with a track above and below.
pub(super) fn marquee(p: &mut Project, s: &mut ViewState) {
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

/// Half a second of silence, then two seconds of A3, then silence.
fn tone() -> &'static std::path::Path {
    static WAV: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    WAV.get_or_init(|| {
        let path = std::env::temp_dir().join(format!("prowave-keys-{}-A3.wav", std::process::id()));
        let stereo: Vec<f32> = (0..144_000u32)
            .flat_map(|i| {
                let v = if (24_000..120_000).contains(&i) {
                    0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin()
                } else {
                    0.0
                };
                [v, v]
            })
            .collect();
        prowave_engine::write_wav(&path, &stereo, 48_000).unwrap();
        path
    })
}

/// A Sampler with two groups and three zones, its window open on the middle one.
pub(super) fn sampler(p: &mut Project, s: &mut ViewState) {
    let t = p.add_track(TrackKind::Instrument);
    let zone = |group, low, root, high| ZoneDef {
        group,
        key_low: low,
        root_key: root,
        key_high: high,
        vel_low: 10,
        vel_high: 100,
        ..ZoneDef::new(tone())
    };
    let mut mapping = Mapping {
        groups: vec![Group::new("A"), Group::new("B")],
        zones: vec![
            zone(0, 40, 41, 50),
            zone(0, 51, 60, 62),
            zone(1, 63, 70, 80),
        ],
    };
    (mapping.zones[1].loop_mode, mapping.zones[1].release) = (LoopMode::Continuous, 2.0);
    let mut sampler = SamplerUse::new(SamplerSource::Custom("Keys".into()));
    sampler.edit = Some(std::sync::Arc::new(mapping));
    p.tracks[t].sampler = Some(sampler);
    p.selected_track = t;
    s.instruments.sampler = Some(t);
    s.instruments.editor.zone = Some(1);
    s.instruments.editor.tab = crate::instruments::SamplerTab::Sound;
    s.instruments.zone_clip = Some(ZoneDef {
        release: 3.0,
        reverse: true,
        ..ZoneDef::new(tone())
    });
}

/// The Sampler with its first zone picked, which does not loop.
pub(super) fn sampler_first_zone(p: &mut Project, s: &mut ViewState) {
    sampler(p, s);
    s.instruments.editor.zone = Some(0);
}

/// A looped, reversed, trimmed Quick Sampler in Slice mode with one cut, its window open.
pub(super) fn quick(p: &mut Project, s: &mut ViewState) {
    let t = p.add_track(TrackKind::Instrument);
    let mut q = QuickDef::new(tone());
    (q.mode, q.root, q.slices) = (QuickMode::Slice, 40, vec![50_000]);
    (q.start, q.end, q.slice_key) = (1_000, 100_000, 40);
    p.tracks[t].sampler = Some(SamplerUse::new(SamplerSource::Quick(Box::new(q))));
    p.selected_track = t;
    s.instruments.quick = Some(t);
}

/// The same Quick Sampler in Classic mode, playing the whole file without a loop.
pub(super) fn quick_classic(p: &mut Project, s: &mut ViewState) {
    quick(p, s);
    let t = p.selected_track;
    let mut q = QuickDef::new(tone());
    q.reverse = true;
    p.tracks[t].sampler = Some(SamplerUse::new(SamplerSource::Quick(Box::new(q))));
}

/// Drum Kit Designer open on a changed snare.
pub(super) fn drum_kit(p: &mut Project, s: &mut ViewState) {
    let t = p.add_track(TrackKind::Instrument);
    let mut kit = prowave_engine::drumkit::KitPreset::ALL[1].settings();
    kit.pieces[prowave_engine::drumkit::Piece::Snare.index()].level_db = -20.0;
    p.tracks[t].acoustic = Some(kit);
    p.selected_track = t;
    s.instruments.kit = Some(t);
    s.instruments.kit_view.piece = prowave_engine::drumkit::Piece::Snare;
}

/// A Mixer with one row hidden, so that showing them all changes something.
pub(super) fn hidden_row(_: &mut Project, s: &mut ViewState) {
    s.piano.extras.color = crate::piano_color::NoteColor::Pitch;
    s.mixer.hidden.toggle(crate::mixer::components::Part::Pan);
}
