#![allow(clippy::unwrap_used)]
use super::*;
use crate::test_support::write_wav;

#[test]
fn midi_outputs_are_saved_and_a_bad_file_is_repaired() {
    let mut p = Project::demo();
    p.midi_clock_out = Some("Clock Box".into());
    p.tracks[0].midi_program = Some(40);
    p.tracks[0].midi_bank = Some(3);
    let (doc, _) = to_doc(&p);
    assert_eq!(doc.midi_clock_out.as_deref(), Some("Clock Box"));
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.midi_clock_out.as_deref(), Some("Clock Box"));
    assert_eq!(
        (q.tracks[0].midi_program, q.tracks[0].midi_bank),
        (Some(40), Some(3))
    );
    // Out-of-range values in a hand-edited file are held in range.
    let mut bad = doc.clone();
    bad.tracks[0].midi_program = Some(200);
    bad.tracks[0].midi_bank = Some(60000);
    bad.midi_clock_out = Some(String::new());
    let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert_eq!(
        (r.tracks[0].midi_program, r.tracks[0].midi_bank),
        (Some(127), Some(16383))
    );
    assert_eq!(r.midi_clock_out, None, "an empty port name is no port");
    p.midi_clock_in = Some("Clock Source".into());
    let (doc2, _) = to_doc(&p);
    let (q2, _) = from_doc(&doc2, Path::new("."), &Waker::default());
    assert_eq!(q2.midi_clock_in.as_deref(), Some("Clock Source"));
}

#[test]
fn track_icons_the_master_strip_and_hidden_header_parts_are_saved() {
    use crate::model::HeaderPart;
    use crate::track_icons::IconKind;
    let mut p = Project::demo();
    p.tracks[0].icon = Some(IconKind::Guitar);
    p.show_master_track = true;
    p.header_hidden = vec![HeaderPart::Pan, HeaderPart::Volume];
    let (doc, _) = to_doc(&p);
    assert_eq!(doc.tracks[0].icon.as_deref(), Some("guitar"));
    assert_eq!(
        doc.header_hidden,
        vec!["pan".to_string(), "volume".to_string()]
    );
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].icon, Some(IconKind::Guitar));
    assert!(q.show_master_track);
    assert_eq!(q.header_hidden, vec![HeaderPart::Pan, HeaderPart::Volume]);
    assert_eq!(
        q.tracks[1].icon, None,
        "tracks without an icon stay automatic"
    );

    // A file from before these settings, or with names this version does not know.
    let mut odd = doc.clone();
    odd.tracks[0].icon = Some("spaceship".into());
    odd.header_hidden = vec!["volume".into(), "nonsense".into()];
    odd.show_master_track = false;
    let (r, _) = from_doc(&odd, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].icon, None);
    assert_eq!(r.header_hidden, vec![HeaderPart::Volume]);
    assert!(!r.show_master_track);
    let (old, _) = from_doc(&ProjectDoc::default(), Path::new("."), &Waker::default());
    assert!(!old.show_master_track && old.header_hidden.is_empty());
}

#[test]
fn the_effects_of_stereo_out_are_saved_and_an_old_file_has_none() {
    use prowave_engine::{sd, FxKind};
    let mut p = Project::empty();
    let mut glue = crate::model::Insert::new(FxKind::Reverb);
    glue.params[sd::WET] = -20.0;
    glue.params[sd::LO_SPREAD] = 60.0;
    let mut comp = crate::model::Insert::new(FxKind::Compressor);
    comp.bypass = true;
    p.master_inserts = vec![glue, comp];
    let (doc, _) = to_doc(&p);
    assert_eq!(doc.master_fx.len(), 2);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.master_inserts, p.master_inserts);
    // They count as a change to save.
    assert_ne!(content(&p), content(&Project::empty()));
    // A file from before has none.
    let (old, _) = from_doc(&ProjectDoc::default(), Path::new("."), &Waker::default());
    assert!(old.master_inserts.is_empty());
}

#[test]
fn project_settings_are_saved_and_a_hostile_file_is_held_in_range() {
    let mut p = Project::empty();
    p.click_volume_db = -20.0;
    p.click_accent = false;
    p.count_in_bars = 3;
    p.tuning_hz = 432.0;
    p.midi_in_port = Some("Keys".into());
    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.click_volume_db, -20.0);
    assert!(!q.click_accent);
    assert_eq!(q.count_in_bars, 3);
    assert_eq!(q.tuning_hz, 432.0);
    assert_eq!(q.midi_in_port.as_deref(), Some("Keys"));

    // A file from before these settings has the old behaviour.
    let (old, _) = from_doc(
        &ProjectDoc {
            count_in_bars: 0,
            ..ProjectDoc::default()
        },
        Path::new("."),
        &Waker::default(),
    );
    assert_eq!(old.click_volume_db, DEFAULT_CLICK_DB);
    assert!(old.click_accent);
    assert_eq!((old.count_in_bars, old.tuning_hz), (1, 440.0));

    // Hand-edited values are held in range; not-a-number falls back.
    let mut bad = doc.clone();
    bad.click_volume_db = Some(f32::NAN);
    bad.tuning_hz = Some(9000.0);
    bad.count_in_bars = 200;
    let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert_eq!(r.click_volume_db, DEFAULT_CLICK_DB);
    assert_eq!(r.tuning_hz, MAX_TUNING_HZ);
    assert_eq!(r.count_in_bars, MAX_COUNT_IN_BARS);
    bad.click_volume_db = Some(50.0);
    bad.tuning_hz = Some(f32::INFINITY);
    let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert_eq!((r.click_volume_db, r.tuning_hz), (0.0, 440.0));
}

#[test]
fn vca_assignments_are_saved_and_hand_edits_cannot_break_them() {
    let mut p = Project::empty();
    p.tracks.clear();
    p.tracks.push(Track::new("Inst", TrackKind::Instrument));
    p.tracks.push(Track::new("VCA 1", TrackKind::Vca));
    p.tracks.push(Track::new("Inst 2", TrackKind::Instrument));
    assert!(p.assign_vca(0, Some(1)));
    p.tracks[1].volume_db = -4.0;
    let (doc, media) = to_doc(&p);
    assert_eq!(doc.tracks[0].vca, Some(1));
    let _ = media;
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[1].kind, TrackKind::Vca);
    assert_eq!(q.tracks[0].vca, Some(1));
    assert_eq!(q.tracks[1].volume_db, -4.0);
    // Pointing at a track that is not a VCA, at itself, at nothing, or a VCA at a VCA.
    let mut bad = doc.clone();
    bad.tracks[0].vca = Some(2);
    bad.tracks[2].vca = Some(2);
    bad.tracks[1].vca = Some(1);
    let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert!(r.tracks.iter().all(|t| t.vca.is_none()));
    bad.tracks[0].vca = Some(99);
    let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].vca, None);
}

#[test]
fn bus_and_no_inputs_survive_a_save_and_an_old_file_still_loads() {
    let mut p = Project::empty();
    p.tracks.clear();
    for input in [
        InputSource::None,
        InputSource::Bus(22),
        InputSource::Bus(256),
        InputSource::Stereo(4),
    ] {
        p.tracks.push(Track::new("Audio", TrackKind::Audio));
        p.tracks.last_mut().unwrap().input = input;
    }
    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let inputs: Vec<InputSource> = q.tracks.iter().map(|t| t.input).collect();
    assert_eq!(
        inputs,
        [
            InputSource::None,
            InputSource::Bus(22),
            InputSource::Bus(256),
            InputSource::Stereo(4)
        ]
    );
    // A file from before bus inputs has neither field: it still records Input 1.
    let old: TrackDoc = serde_json::from_str(r#"{"name":"Old","input":0}"#).unwrap();
    assert_eq!((old.input_bus, old.input_none), (0, false));
    assert_eq!(
        input_source(old.input, old.input_stereo, old.input_bus, old.input_none),
        InputSource::Mono(0)
    );
    // A hostile file: a bus past the last one, or bus 0, is no bus, and the device input
    // is used instead.
    for bus in [0u16, 257, u16::MAX] {
        let mut bad = doc.clone();
        bad.tracks[1].input_bus = bus;
        bad.tracks[1].input = 2;
        bad.tracks[1].input_stereo = false;
        let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
        assert_eq!(r.tracks[1].input, InputSource::Mono(2), "bus {bus}");
    }
}

#[test]
fn audio_tracks_keep_their_input() {
    let mut p = Project::empty();
    p.tracks.clear();
    p.tracks.push(Track::new("Vox", TrackKind::Audio));
    p.tracks.push(Track::new("Guitar", TrackKind::Audio));
    p.tracks[0].input = InputSource::Mono(3);
    p.tracks[1].input = InputSource::Stereo(2);
    let (mut doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].input, InputSource::Mono(3));
    assert_eq!(q.tracks[1].input, InputSource::Stereo(2));
    // A damaged or hand-edited file cannot ask for a channel that cannot exist.
    doc.tracks[1].input = u16::MAX;
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let top = prowave_engine::MAX_INPUT_CHANNELS as u16 - 2;
    assert_eq!(r.tracks[1].input, InputSource::Stereo(top));
}

#[test]
fn an_electric_piano_keeps_its_dials_and_hand_edited_ones_are_put_into_range() {
    use crate::model::EPianoUse;
    let mut p = Project::empty();
    let mut dials = prowave_engine::epiano::defaults();
    dials[prowave_engine::epiano::dial::BARK] = 0.9;
    dials[prowave_engine::epiano::dial::TREMOLO_DEPTH] = 0.4;
    p.tracks[0].epiano = Some(EPianoUse { params: dials });
    let (mut doc, _) = to_doc(&p);
    assert_eq!(
        doc.tracks[0].epiano.as_ref().map(Vec::len),
        Some(prowave_engine::epiano::PARAMS)
    );
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].epiano, Some(EPianoUse { params: dials }));
    // Too few numbers: the rest start at their defaults. Wild ones are clamped.
    doc.tracks[0].epiano = Some(vec![9.0, f32::NAN]);
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let e = r.tracks[0].epiano.expect("a piano");
    assert_eq!(e.params[0], 1.0);
    assert_eq!(e.params[1], prowave_engine::epiano::DIALS[1].default);
    assert_eq!(e.params[2], prowave_engine::epiano::DIALS[2].default);
    // A project without one has none.
    doc.tracks[0].epiano = None;
    let (n, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(n.tracks[0].epiano, None);
}

#[test]
fn a_space_designers_impulse_response_file_is_saved_and_only_a_space_designer_keeps_it() {
    use crate::model::Insert;
    let file = crate::ir_files::intern(Path::new("/irs/cathedral.wav"));
    let mut sd = Insert::new(prowave_engine::FxKind::Reverb);
    sd.params[prowave_engine::sd::IR_TYPE] = 2.0;
    sd.ir_file = Some(file);
    let mut p = Project::empty();
    p.tracks[0].inserts = vec![sd, Insert::new(prowave_engine::FxKind::Delay)];
    p.master_inserts = vec![sd];
    let (mut doc, _) = to_doc(&p);
    assert_eq!(
        doc.tracks[0].fx[0].ir_file.as_deref(),
        Some("/irs/cathedral.wav")
    );
    assert_eq!(doc.tracks[0].fx[1].ir_file, None);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].inserts[0].ir_file, Some(file));
    assert_eq!(
        q.master_inserts[0].ir_file,
        Some(file),
        "the Stereo Out keeps it too"
    );
    // A file named on another effect, or an empty path, is dropped.
    doc.tracks[0].fx[1].ir_file = Some("/irs/cathedral.wav".into());
    doc.tracks[0].fx[0].ir_file = Some("  ".into());
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].inserts[0].ir_file, None);
    assert_eq!(r.tracks[0].inserts[1].ir_file, None);
    // An old project has none.
    doc.tracks[0].fx[0].ir_file = None;
    let (o, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(o.tracks[0].inserts[0].ir_file, None);
}

#[test]
fn a_plumbline_is_saved_with_its_settings() {
    use crate::model::Insert;
    let mut tune = Insert::new(prowave_engine::FxKind::Plumbline);
    tune.params[0] = 10.0; // A
    tune.params[1] = 2.0; // minor
    tune.params[3] = 0.0; // retune at once
    let mut p = Project::empty();
    p.tracks[0].inserts = vec![tune];
    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].inserts, vec![tune]);
}

#[test]
fn an_aria_regions_words_and_voice_are_saved_and_its_sound_is_made_again() {
    use crate::aria_voice::{AriaPart, AriaVoice};
    use crate::model::{Note, Region, RegionParams};
    let mut p = Project::empty();
    let ti = p.add_track(TrackKind::Aria);
    p.tracks[ti].regions.push(Region {
        name: "Verse".into(),
        start_bar: 2.0,
        len_bars: 2.0,
        notes: vec![Note {
            start: 0.0,
            len: 1.0,
            pitch: 60,
            vel: 90,
            ..Default::default()
        }],
        controls: Vec::new(),
        folder: None,
        audio: None,
        auto: Default::default(),
        params: RegionParams::default(),
        generated: None,
        aria: Some(AriaPart {
            lyrics: "hello + world".into(),
            voice: AriaVoice {
                female: 40.0,
                ring: 70.0,
                ..AriaVoice::default()
            },
            // The sound was made; it is not saved, and made again.
            rendered: 77,
        }),
        extra: Default::default(),
    });
    let (doc, _) = to_doc(&p);
    assert_eq!(doc.tracks[ti].kind, prowave_project::TrackKindDoc::Aria);
    assert_eq!(
        doc.tracks[ti].regions[0].audio, None,
        "the sound is not saved"
    );
    let (q, warnings) = from_doc(&doc, Path::new("."), &Waker::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(q.tracks[ti].kind, TrackKind::Aria);
    let r = &q.tracks[ti].regions[0];
    let a = r.aria.as_ref().expect("the words and voice come back");
    assert_eq!(a.lyrics, "hello + world");
    assert_eq!((a.voice.female, a.voice.ring), (40.0, 70.0));
    assert_eq!(a.rendered, 0, "not made yet");
    assert!(r.audio.is_none());
    assert_eq!(r.notes.len(), 1);
    // A file with wild numbers and a huge text is tamed.
    let mut doc = doc;
    let d = doc.tracks[ti].regions[0].aria.as_mut().unwrap();
    d.female = f32::NAN;
    d.vibrato_rate = 1.0e9;
    d.lyrics = "la ".repeat(100_000);
    let (w, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let a = w.tracks[ti].regions[0].aria.as_ref().unwrap();
    assert_eq!(a.voice.female, 0.0);
    assert_eq!(a.voice.vibrato_rate, 9.0);
    assert_eq!(a.lyrics.chars().count(), crate::aria_voice::MAX_LYRIC_CHARS);
}

#[test]
fn a_ladspa_effect_is_saved_with_its_plugin_and_a_plugin_less_one_is_dropped() {
    use crate::model::Insert;
    let id = crate::plugins::intern(&crate::plugins::PluginRef {
        library: "/plugins/saved.so".into(),
        label: "saved".into(),
        unique_id: 9,
        name: "Saved One".into(),
    });
    let mut p = Project::empty();
    let mut ins = Insert::new_plugin(id);
    ins.params[0] = 0.75;
    p.tracks[0].inserts = vec![ins, Insert::new(prowave_engine::FxKind::Delay)];
    let (mut doc, _) = to_doc(&p);
    assert_eq!(
        doc.tracks[0].fx[0]
            .plugin
            .as_ref()
            .map(|d| d.label.as_str()),
        Some("saved")
    );
    assert!(doc.tracks[0].fx[1].plugin.is_none());
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].inserts[0].plugin, Some(id));
    assert_eq!(q.tracks[0].inserts[0].params[0], 0.75);
    assert_eq!(q.tracks[0].inserts[1].plugin, None);
    // A "Plug-in" with no plug-in named, or a plug-in named on another effect, is dropped.
    doc.tracks[0].fx[0].plugin = None;
    doc.tracks[0].fx[1].plugin = to_doc(&p).0.tracks[0].fx[0].plugin.clone();
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert!(r.tracks[0].inserts.is_empty());
}

#[test]
fn a_soundfont_instrument_keeps_its_file_and_preset() {
    use crate::model::SoundFontUse;
    let mut p = Project::empty();
    p.tracks.clear();
    let mut t = Track::new("Organ", TrackKind::Instrument);
    t.soundfont = Some(SoundFontUse {
        path: "/sf/GM.sf2".into(),
        bank: 0,
        program: 19,
    });
    p.tracks.push(t);
    p.tracks.push(Track::new("Drums", TrackKind::Instrument));
    let (mut doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(
        q.tracks[0].soundfont,
        Some(SoundFontUse {
            path: "/sf/GM.sf2".into(),
            bank: 0,
            program: 19
        })
    );
    assert_eq!(q.tracks[1].soundfont, None);
    // An empty path is no SoundFont, and a hand-edited program cannot leave the MIDI range.
    doc.tracks[0].soundfont = Some("  ".into());
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].soundfont, None);
    doc.tracks[0].soundfont = Some("/sf/GM.sf2".into());
    doc.tracks[0].soundfont_program = 200;
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].soundfont.as_ref().map(|s| s.program), Some(127));
}

#[test]
fn external_midi_tracks_keep_their_port_and_channel() {
    let mut p = Project::empty();
    p.tracks.clear();
    let mut t = Track::new("Synth", TrackKind::ExternalMidi);
    t.midi_port = Some("USB MIDI Interface".into());
    t.midi_channel = 10;
    p.tracks.push(t);
    p.tracks.push(Track::new("Piano", TrackKind::Instrument));
    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].kind, TrackKind::ExternalMidi);
    assert_eq!(q.tracks[0].midi_port.as_deref(), Some("USB MIDI Interface"));
    assert_eq!(q.tracks[0].midi_channel, 10);
    assert!(q.tracks[0].kind.has_regions());
    assert_eq!(
        (q.tracks[1].midi_port.clone(), q.tracks[1].midi_channel),
        (None, 1)
    );
    // A hand-edited file cannot give a channel the MIDI cable does not have.
    let mut bad = doc.clone();
    bad.tracks[0].midi_channel = 99;
    bad.tracks[1].midi_channel = 0;
    bad.tracks[0].midi_port = Some(String::new());
    let (r, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert_eq!(
        (r.tracks[0].midi_channel, r.tracks[1].midi_channel),
        (16, 1)
    );
    assert_eq!(r.tracks[0].midi_port, None);
}

#[test]
fn hand_edited_signature_changes_are_sorted_and_cleaned() {
    let mut doc = to_doc(&Project::empty()).0;
    doc.sig_changes = [(9, 7, 8), (1, 5, 4), (3, 0, 3), (3, 6, 8), (100_000, 2, 4)]
        .into_iter()
        .map(|(bar, num, den)| SigChangeDoc { bar, num, den })
        .collect();
    let (p, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let got: Vec<(u32, u8, u8)> = p
        .sig_changes
        .iter()
        .map(|c| (c.bar, c.num, c.den))
        .collect();
    // Bar 1 and bars past the limit are dropped, a bad signature is repaired, and two
    // changes on one bar leave one.
    assert_eq!(got, vec![(3, 1, 4), (9, 7, 8)]);
}

#[test]
fn hand_edited_tempo_changes_are_sorted_and_cleaned() {
    let mut doc = to_doc(&Project::empty()).0;
    doc.tempo_changes = [(64.0, 90.0), (0.0, 50.0), (16.0, f32::NAN), (8.0, 2000.0)]
        .into_iter()
        .map(|(beat, bpm)| TempoChangeDoc {
            beat,
            bpm,
            ramp: true,
        })
        .collect();
    let (p, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let got: Vec<(f64, f32)> = p.tempo_changes.iter().map(|t| (t.beat, t.bpm)).collect();
    assert_eq!(got, vec![(8.0, 990.0), (64.0, 90.0)]);
    assert!(
        !p.tempo_changes.last().is_some_and(|t| t.ramp),
        "the last change has nothing to ramp to"
    );
}

#[test]
fn pattern_and_drummer_regions_are_saved_with_their_settings_and_notes() {
    use crate::model::Generator;
    use crate::pattern::{parts, DrumStyle, StepRate};
    let mut p = Project::empty();
    let drums = p.add_track(TrackKind::Drummer);
    let d = p.add_generated_region(drums, true, 2.0).unwrap();
    let q = p.add_generated_region(drums, false, 8.0).unwrap();
    if let Some(Generator::Drummer(params)) = p.tracks[drums].regions[d]
        .generated
        .as_mut()
        .map(|g| &mut g.source)
    {
        params.style = DrumStyle::Funk;
        params.complexity = 77;
        params.seed = 12345;
        params.parts = parts::ALL & !parts::TOMS;
    }
    p.regenerate(drums, d);
    if let Some(Generator::Pattern(pattern)) = p.tracks[drums].regions[q]
        .generated
        .as_mut()
        .map(|g| &mut g.source)
    {
        pattern.steps = 12;
        pattern.rate = StepRate::EighthTriplet;
        pattern.rows[0].steps[11] = 64;
        pattern.rows[0].chance[3] = 40;
        pattern.rows[0].tie[5] = true;
        pattern.rows[1].repeat[2] = 3;
        pattern.direction = crate::pattern::Direction::PingPong;
        pattern.seed = 99;
    }
    p.regenerate(drums, q);

    let (doc, _) = to_doc(&p);
    let r = &doc.tracks[drums].regions;
    assert_eq!(
        r[d].drummer.as_ref().map(|x| x.style.as_str()),
        Some("funk")
    );
    assert!(r[d].pattern.is_none() && r[q].drummer.is_none());
    assert_eq!(r[q].pattern.as_ref().map(|x| x.rate.as_str()), Some("1/8T"));
    let (back, _) = from_doc(&doc, Path::new("."), &Waker::default());
    for ri in [d, q] {
        let (a, b) = (
            &p.tracks[drums].regions[ri],
            &back.tracks[drums].regions[ri],
        );
        assert_eq!(
            a.generated.as_ref().map(|g| &g.source),
            b.generated.as_ref().map(|g| &g.source)
        );
        assert_eq!(a.notes, b.notes, "the notes are the ones that were saved");
    }
    // Opening does not remake the notes, and a different length does.
    let mut back = back;
    assert!(!back.refresh_generated());
    back.tracks[drums].regions[d].len_bars = 6.0;
    assert!(back.refresh_generated());
    // Hand-edited files: nothing breaks.
    let mut bad = doc.clone();
    bad.tracks[drums].regions[q].pattern = Some(prowave_project::PatternDoc {
        steps: 9999,
        rate: "weird".into(),
        swing: f32::NAN,
        gate: -4.0,
        direction: "sideways".into(),
        rows: (0..40)
            .map(|_| prowave_project::PatternRowDoc {
                pitch: 200,
                steps: vec![255; 500],
                chance: vec![255; 500],
                tie: vec![true; 500],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    bad.tracks[drums].regions[d].drummer = Some(prowave_project::DrummerDoc {
        style: "polka".into(),
        complexity: 255,
        parts: 255,
        ..Default::default()
    });
    let (fixed, _) = from_doc(&bad, Path::new("."), &Waker::default());
    match fixed.tracks[drums].regions[q]
        .generated
        .as_ref()
        .map(|g| &g.source)
    {
        Some(Generator::Pattern(x)) => {
            assert_eq!((x.steps, x.rows.len()), (64, 16));
            assert_eq!(x.rate, StepRate::Sixteenth);
            assert!(x.rows.iter().all(|r| r.pitch == 127 && r.steps.len() == 64));
            assert!(x
                .rows
                .iter()
                .all(|r| r.chance.iter().all(|c| *c == 100) && r.repeat.iter().all(|c| *c == 1)));
            assert_eq!(x.direction, crate::pattern::Direction::Forward);
        }
        other => panic!("{other:?}"),
    }
    match fixed.tracks[drums].regions[d]
        .generated
        .as_ref()
        .map(|g| &g.source)
    {
        Some(Generator::Drummer(x)) => {
            assert_eq!((x.complexity, x.parts), (100, 63));
            assert_eq!(x.style, DrumStyle::Rock);
        }
        other => panic!("{other:?}"),
    }
    // A file from before these regions has neither.
    assert!(RegionDoc::default().pattern.is_none() && RegionDoc::default().drummer.is_none());
}

#[test]
fn midi_fx_are_saved_in_order_and_unknown_ones_are_dropped() {
    use crate::midi_fx::{ArpPattern, FxSlot, MidiFx};
    let mut p = Project::demo();
    p.tracks[0].midi_fx = vec![
        FxSlot {
            fx: MidiFx::Arpeggiator {
                rate: crate::pattern::StepRate::Eighth,
                pattern: ArpPattern::UpDown,
                octaves: 2,
                gate: 60,
            },
            on: true,
        },
        FxSlot {
            fx: MidiFx::Transposer { semitones: -5 },
            on: false,
        },
    ];
    let (mut doc, _) = to_doc(&p);
    assert_eq!(doc.tracks[0].midi_fx[0].kind, "arpeggiator");
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].midi_fx, p.tracks[0].midi_fx);
    assert!(q.tracks[1].midi_fx.is_empty(), "older files have none");
    doc.tracks[0].midi_fx.insert(
        1,
        prowave_project::MidiFxDoc {
            kind: "from the future".into(),
            ..Default::default()
        },
    );
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].midi_fx, p.tracks[0].midi_fx);
}

#[test]
fn tempo_curves_and_smpte_settings_are_saved() {
    let mut p = Project::empty();
    p.tempo = 100.0;
    p.add_tempo_change(16.0, 140.0);
    p.add_tempo_change(32.0, 90.0);
    p.set_tempo_ramp(0, true);
    p.set_tempo_ramp(1, true);
    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert!(q.tempo_ramp && q.tempo_changes[0].ramp && !q.tempo_changes[1].ramp);
    assert_eq!(q.tempo_points(), p.tempo_points());
    assert_eq!(q.tempo_at(8.0), 120.0, "halfway up the first curve");
    // A file from before tempo curves has none.
    let old = ProjectDoc::default();
    assert!(!old.tempo_ramp);

    // SMPTE and MIDI Time Code settings.
    p.smpte_rate = SmpteRate::Fps29_97Drop;
    p.smpte_start = [10, 5, 3, 7];
    p.mtc_out = Some("Out Port".into());
    p.mtc_in = Some("In Port".into());
    let (doc, _) = to_doc(&p);
    assert_eq!(doc.smpte_rate, "29.97df");
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.smpte_rate, SmpteRate::Fps29_97Drop);
    assert_eq!(q.smpte_start, [10, 5, 3, 7]);
    assert_eq!(q.mtc_out.as_deref(), Some("Out Port"));
    assert_eq!(q.mtc_in.as_deref(), Some("In Port"));
    for rate in SmpteRate::ALL {
        assert_eq!(smpte_rate_from_name(smpte_rate_name(rate)), rate);
    }
    // Hand-edited values are repaired: a rate that does not exist, a start that does not
    // exist, a drop-frame label that is skipped.
    let mut bad = doc.clone();
    bad.smpte_rate = "48".into();
    bad.smpte_start = [99, 99, 99, 99];
    bad.mtc_out = Some(String::new());
    let (q, _) = from_doc(&bad, Path::new("."), &Waker::default());
    assert_eq!(q.smpte_rate, SmpteRate::Fps25);
    assert_eq!(q.smpte_start, [23, 59, 59, 24]);
    assert_eq!(q.mtc_out, None);
    assert_eq!(
        valid_smpte_start([0, 1, 0, 0], SmpteRate::Fps29_97Drop),
        [0, 1, 0, 2]
    );
    assert_eq!(
        valid_smpte_start([0, 10, 0, 0], SmpteRate::Fps29_97Drop),
        [0, 10, 0, 0]
    );
}

#[test]
fn flex_edits_and_the_groove_track_are_saved_and_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let waker = Waker::default();
    let mut p = Project::empty();
    let wav = dir.path().join("take.wav");
    write_wav(&wav);
    crate::import::import_audio(&mut p, &wav, &waker).unwrap();
    let t = p.tracks.len() - 1;
    crate::flex_edit::set_mode(&mut p, t, 0, prowave_engine::FlexMode::Slicing);
    {
        let f = p.tracks[t].regions[0]
            .audio
            .as_mut()
            .unwrap()
            .flex
            .as_mut()
            .unwrap();
        f.markers = crate::flex_edit::markers_from([(0.1, 0.15), (0.3, 0.32)]);
        f.keep_formants = true;
        f.pitch = vec![prowave_engine::PitchShift {
            start: 0.0,
            end: 0.2,
            semitones: -1.5,
        }];
        // The region plays a made file that is not the recording.
        f.rendered = 7;
    }
    p.tracks[t].regions[0].audio.as_mut().unwrap().file.path = dir.path().join("made.wav");
    crate::groove::set_groove_track(&mut p, Some(t));
    p.tracks[0].params.follow_groove = true;
    let path = save_project(&p, &dir.path().join("flex")).unwrap();
    let (q, warnings) = open_project(&path, &waker).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let a = q.tracks[t].regions[0].audio.as_ref().unwrap();
    let f = a.flex.as_ref().unwrap();
    assert_eq!(f.mode, prowave_engine::FlexMode::Slicing);
    assert_eq!(f.markers.len(), 2);
    assert_eq!((f.markers[1].src, f.markers[1].dst), (0.3, 0.32));
    assert_eq!(f.pitch.len(), 1);
    assert_eq!(f.pitch[0].semitones, -1.5);
    assert!(f.keep_formants, "Keep Formants is saved");
    // The recording was saved (not the made file), and the sound is made again.
    assert_eq!(a.file.path, f.original.path);
    assert_eq!(f.rendered, 0);
    assert!(q.tracks[t].params.groove);
    assert!(q.tracks[0].params.follow_groove);
}

#[test]
fn the_part_of_a_file_that_a_split_region_plays_is_saved_and_opened() {
    let dir = tempfile::tempdir().unwrap();
    let waker = Waker::default();
    let mut p = Project::empty();
    let wav = dir.path().join("take.wav");
    write_wav(&wav);
    crate::import::import_audio(&mut p, &wav, &waker).unwrap();
    let t = p.tracks.len() - 1;
    {
        let a = p.tracks[t].regions[0].audio.as_mut().unwrap();
        a.start_frame = 1_000;
        a.len_frames = Some(2_000);
    }
    let path = save_project(&p, &dir.path().join("split")).unwrap();
    let (q, warnings) = open_project(&path, &waker).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let a = q.tracks[t].regions[0].audio.as_ref().unwrap();
    assert_eq!((a.start_frame, a.len_frames), (1_000, Some(2_000)));
}

#[test]
fn effects_sends_and_automation_are_saved_and_damaged_ones_are_tamed() {
    use crate::model::{AutoMode, AutoTarget, Insert};
    use prowave_engine::FxKind;
    let dir = tempfile::tempdir().unwrap();
    let waker = Waker::default();
    let mut p = Project::demo();
    let mut eq = Insert::new(FxKind::ChannelEq);
    eq.params[14] = 7.5; // Peak 2 gain
    let mut taps = Insert::new(FxKind::DelayDesigner);
    taps.bank = Some(crate::fx_banks::intern(&[375.0; 8]));
    let mut delay = Insert::new(FxKind::Delay);
    delay.bypass = true;
    delay.params[0] = 250.0;
    let mut amp = Insert::new(FxKind::Amp);
    amp.params[0] = 3.0; // Plexi Lead
    amp.params[1] = 28.0;
    amp.params[7] = 1.0; // 4x12 British
    amp.params[8] = 0.8;
    p.tracks[1].inserts = vec![eq, delay, amp, taps];
    p.tracks[1].sends = vec![
        SendSlot {
            bus: Some(2),
            level: 0.6,
            pre: true,
            tap: Default::default(),
        },
        SendSlot {
            bus: Some(5),
            level: 0.2,
            pre: false,
            tap: Default::default(),
        },
    ];
    p.tracks[1].auto.mode = AutoMode::Touch;
    p.tracks[1].auto.trim = true;
    p.tracks[1].stereo_width = Some(-0.5);
    p.tracks[1].auto.set_point(AutoTarget::Volume, 4.0, -12.0);
    p.tracks[1].auto.set_point(AutoTarget::Volume, 1.0, -3.0);
    p.tracks[1].auto.set_point(AutoTarget::Pan, 2.0, 0.5);
    p.tracks[1].auto.volume[0].curve = -0.4;
    let delay_time = AutoTarget::Fx { slot: 1, param: 0 };
    p.tracks[1].auto.set_point(delay_time, 2.0, 0.25);
    p.tracks[1].auto.set_point(delay_time, 6.0, 0.75);
    p.tracks[1].auto.fx[0].points[1].curve = 0.5;
    let send_two = AutoTarget::Send { slot: 1 };
    p.tracks[1].auto.set_point(send_two, 3.0, 0.4);
    let g = p.add_group("Keys").unwrap();
    p.groups[g].pan = false;
    assert!(p.assign_group(1, Some(g)));
    assert!(p.assign_group(2, Some(g)));
    let path = save_project(&p, &dir.path().join("fx")).unwrap();
    let (q, warnings) = open_project(&path, &waker).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let t = &q.tracks[1];
    assert_eq!(t.inserts, p.tracks[1].inserts);
    assert_eq!(t.sends, p.tracks[1].sends);
    assert_eq!(t.auto.mode, AutoMode::Touch);
    assert!(t.auto.trim);
    assert_eq!(t.stereo_width, Some(-0.5));
    assert_eq!(t.auto.volume.len(), 2);
    assert_eq!(
        (
            t.auto.volume[0].beat,
            t.auto.volume[0].value,
            t.auto.volume[0].curve
        ),
        (1.0, -3.0, -0.4)
    );
    assert_eq!(t.auto.volume[1], crate::model::AutoPoint::new(4.0, -12.0));
    assert_eq!(t.auto.pan, [crate::model::AutoPoint::new(2.0, 0.5)]);
    assert_eq!(t.auto.fx, p.tracks[1].auto.fx);
    assert_eq!(t.auto.lane(delay_time)[1].curve, 0.5);
    assert_eq!(t.auto.sends, p.tracks[1].auto.sends);
    assert_eq!(
        t.auto.lane(send_two),
        [crate::model::AutoPoint::new(3.0, 0.4)]
    );
    assert_eq!(q.groups, p.groups);
    assert_eq!(
        (q.tracks[1].group, q.tracks[2].group, q.tracks[0].group),
        (Some(g), Some(g), None)
    );
    // Runtime state is not saved.
    assert_eq!(t.auto.held, None);

    // Files from before: names only and one send.
    let mut doc = to_doc(&p).0;
    doc.tracks[1].fx.clear();
    doc.tracks[1].sends.clear();
    doc.tracks[1].send_bus = Some(4);
    doc.tracks[1].send_level = 0.9;
    let old = from_doc(&doc, dir.path(), &waker).0;
    assert_eq!(
        old.tracks[1].inserts.len(),
        4,
        "{:?}",
        doc.tracks[1].inserts
    );
    assert_eq!(old.tracks[1].inserts[0], Insert::new(FxKind::ChannelEq));
    assert_eq!(old.tracks[1].inserts[2], Insert::new(FxKind::Amp));
    assert_eq!(old.tracks[1].sends.len(), 1);
    assert_eq!(old.tracks[1].sends[0].bus, Some(4));

    // A three-band Channel EQ of an earlier version, with a lane on its Mid gain.
    let mut doc = to_doc(&p).0;
    doc.tracks[1].fx = vec![prowave_project::InsertDoc {
        kind: "Channel EQ".into(),
        params: vec![3.0, -6.0, 640.0, 2.0, 4.5],
        ..Default::default()
    }];
    doc.tracks[1].auto_fx = vec![prowave_project::AutoFxDoc {
        slot: 0,
        param: 1,
        points: vec![vec![0.0, 0.5, 0.0]],
    }];
    let old = from_doc(&doc, dir.path(), &waker).0;
    let eq = old.tracks[1].inserts[0];
    assert_eq!(
        (eq.params[6], eq.params[14], eq.params[13]),
        (3.0, -6.0, 640.0)
    );
    assert_eq!((eq.params[15], eq.params[26]), (2.0, 4.5));
    // The middle of the old range (0 dB) is the middle of the new one.
    let lane = old.tracks[1]
        .auto
        .lane(AutoTarget::Fx { slot: 0, param: 14 });
    assert!((lane[0].value - 0.5).abs() < 1e-4, "{lane:?}");

    // Damaged: unknown effects, wild numbers, too many of everything.
    let mut doc = to_doc(&p).0;
    let wild = prowave_project::InsertDoc {
        plugin: None,
        kind: "Delay".into(),
        bypass: false,
        params: vec![f32::NAN, 1e30, -5.0],
        ..Default::default()
    };
    doc.tracks[1].fx = vec![
        prowave_project::InsertDoc {
            kind: "Mystery Plug-in".into(),
            ..Default::default()
        },
        wild,
    ];
    doc.tracks[1]
        .fx
        .extend((0..40).map(|_| prowave_project::InsertDoc {
            kind: "Chorus".into(),
            ..Default::default()
        }));
    doc.tracks[1].sends = (0..30)
        .map(|k| prowave_project::SendDoc {
            bus: k as u16,
            level: 9.0,
            pre: false,
            post_fader: false,
            pan: Some(9.0),
        })
        .collect();
    doc.tracks[1].auto_mode = "Nonsense".into();
    doc.tracks[1].auto_volume = vec![
        vec![f64::NAN, 1.0, 0.0],
        vec![1.0, 1e9, 9.0],
        vec![-4.0, 0.0, 0.0],
        vec![2.0, -1e9, f64::NAN],
        vec![2.0, 3.0, 0.0],
    ];
    doc.tracks[1].auto_fx = (0..300)
        .map(|k| prowave_project::AutoFxDoc {
            slot: (k % 40) as u8,
            param: (k % 90) as u8,
            points: vec![vec![1.0, 7.0, 0.0]],
        })
        .collect();
    doc.tracks[1].auto_send = (0..300)
        .map(|k| prowave_project::AutoSendDoc {
            slot: (k % 8) as u8,
            points: vec![vec![1.0, 7.0, 0.0]],
        })
        .collect();
    doc.groups = (0..100)
        .map(|k| prowave_project::GroupDoc {
            name: "g".repeat(200 + k),
            ..Default::default()
        })
        .collect();
    doc.tracks[1].group = Some(500);
    doc.tracks[2].group = Some(3);
    let q = from_doc(&doc, dir.path(), &waker).0;
    let t = &q.tracks[1];
    assert!(t.inserts.len() <= prowave_engine::MAX_INSERTS);
    assert_eq!(
        t.inserts[0].kind,
        FxKind::Delay,
        "the unknown one is left out"
    );
    for (v, info) in t.inserts[0].params.iter().zip(t.inserts[0].kind.params()) {
        assert!((info.min..=info.max).contains(v), "{v}");
    }
    assert!(t.sends.len() <= crate::model::MAX_SENDS);
    assert!(t
        .sends
        .iter()
        .all(|s| s.bus.is_some_and(|b| (1..=8).contains(&b))));
    assert!(t.sends.iter().all(|s| s.level <= 1.0));
    assert_eq!(t.auto.mode, AutoMode::default());
    assert_eq!(
        t.auto.volume,
        [
            crate::model::AutoPoint {
                beat: 1.0,
                value: 6.0,
                curve: 1.0,
                handles: None
            },
            crate::model::AutoPoint::new(2.0, -60.0)
        ]
    );
    assert!(t.auto.fx.len() <= 128);
    for l in &t.auto.fx {
        assert!(usize::from(l.slot) < prowave_engine::MAX_INSERTS);
        assert!(usize::from(l.param) < prowave_engine::MAX_FX_PARAMS);
        assert!(l.points.iter().all(|p| p.value == 1.0));
    }
    assert!(t.auto.sends.len() <= crate::model::MAX_SENDS);
    for l in &t.auto.sends {
        assert!(usize::from(l.slot) < crate::model::MAX_SENDS);
        assert!(l.points.iter().all(|p| (0.0..=1.0).contains(&p.value)));
    }
    assert_eq!(q.groups.len(), crate::model::MAX_GROUPS);
    assert!(q.groups.iter().all(|g| g.name.chars().count() <= 64));
    assert_eq!(q.tracks[1].group, None, "no such group");
    assert_eq!(q.tracks[2].group, Some(3));
}

#[test]
fn wild_flex_data_in_a_file_is_tamed() {
    let original = AudioFile {
        path: "x.wav".into(),
        sample_rate: 44_100,
        frames: 1,
        channels: 2,
    };
    let doc = prowave_project::FlexDoc {
        mode: "Nonsense".into(),
        markers: vec![
            [f64::NAN, 1.0],
            [1.0, 1e300],
            [2.0, 1.0],
            [1.0, 2.0],
            [-1.0, 3.0],
        ],
        pitch: vec![
            prowave_project::FlexPitchDoc {
                start: 0.0,
                end: 1.0,
                semitones: 500.0,
            },
            prowave_project::FlexPitchDoc {
                start: 2.0,
                end: 1.0,
                semitones: 1.0,
            },
        ],
        keep_formants: false,
        ..Default::default()
    };
    let f = crate::flex_doc::from_doc(&doc, original);
    assert_eq!(f.mode, prowave_engine::FlexMode::default());
    assert_eq!(f.markers.len(), 1);
    assert_eq!(f.pitch.len(), 1);
    assert_eq!(f.pitch[0].semitones, 24.0);
}

#[test]
fn save_and_open_round_trip_the_demo_with_edits() {
    let dir = tempfile::tempdir().unwrap();
    let waker = Waker::default();
    let mut p = Project::demo();
    p.tempo = 101.0;
    p.add_tempo_change(32.0, 140.0);
    let m = p.add_marker(16.0);
    p.markers[m].name = "Chorus".into();
    p.set_signature_from(9, (3, 4));
    p.set_signature_from(17, (7, 8));
    p.cycle = true;
    p.tracks[0].regions[0].params.transpose = 5;
    p.tracks[4].regions[0].params.gain_db = -3.5;
    p.tracks[4].regions[0].params.fade_in = 2.0;
    p.tracks[4].regions[0].params.fade_curve = FadeCurve::SCurve;
    p.tracks[4].regions[0].params.reverse = true;
    p.tracks[4].regions[0].params.crossfade = true;
    p.tracks[0].params.key_limit = (40, 90);
    p.tracks[1].category = Some("Piano");
    p.tracks[2].sends[0].pre = true;
    p.tracks[3].height = 2.5;
    let wav = dir.path().join("loop.wav");
    write_wav(&wav);
    crate::import::import_audio(&mut p, &wav, &waker).unwrap();
    // The same file used twice is embedded once.
    let dup = p.tracks.last().unwrap().regions[0].clone();
    p.tracks.last_mut().unwrap().regions.push(Region {
        start_bar: 9.0,
        ..dup
    });

    let file = save_project(&p, &dir.path().join("song")).unwrap();
    assert_eq!(file.extension().unwrap(), "prowave");
    assert_eq!(to_doc(&p).1.len(), 1);

    let (q, warnings) = open_project(&file, &waker).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(q.name, "song");
    assert_eq!((q.tempo, q.cycle), (101.0, true));
    assert_eq!(q.tempo_changes, p.tempo_changes, "the Tempo track is saved");
    assert_eq!(q.markers, p.markers, "and the Marker track");
    assert_eq!(
        (q.sig, q.sig_changes.clone()),
        (p.sig, p.sig_changes.clone()),
        "and the Signature track"
    );
    assert_eq!(q.tracks.len(), p.tracks.len());
    assert_eq!(
        q.tracks[0].regions[0].notes.len(),
        p.tracks[0].regions[0].notes.len()
    );
    assert_eq!(q.tracks[0].regions[0].params.transpose, 5);
    assert!(
        q.tracks[4].regions[0].params == p.tracks[4].regions[0].params,
        "region gain, fade and reverse are saved"
    );
    assert_eq!(q.tracks[0].params.key_limit, (40, 90));
    assert_eq!(q.tracks[1].category, Some("Piano"));
    assert!(q.tracks[2].sends[0].pre);
    assert_eq!(q.tracks[3].height, 2.5);
    assert_eq!(q.tracks[0].inserts, p.tracks[0].inserts);
    let audio = q.tracks.last().unwrap();
    assert_eq!(audio.regions.len(), 2);
    assert!(audio.regions.iter().all(|r| r.audio.is_some()));
    assert_eq!(audio.regions[1].start_bar, 9.0);
}

#[test]
fn aux_and_folder_tracks_and_their_nesting_survive_a_save() {
    let mut p = Project::demo();
    let (kinds, extra): (Vec<_>, Vec<_>) = (
        vec![TrackKind::Folder, TrackKind::Instrument, TrackKind::Aux],
        vec![(0u8, true), (1, false), (0, false)],
    );
    for ((kind, (indent, folded)), name) in kinds.into_iter().zip(extra).zip(["Stack", "In", "Rev"])
    {
        let mut t = Track::new(name, kind);
        (t.indent, t.folded) = (indent, folded);
        p.tracks.push(t);
    }
    let first_new = p.tracks.len() - 3;
    let (doc, _) = to_doc(&p);
    let (back, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let got: Vec<_> = back.tracks[first_new..]
        .iter()
        .map(|t| (t.name.as_str(), t.kind, t.indent, t.folded))
        .collect();
    assert_eq!(
        got,
        [
            ("Stack", TrackKind::Folder, 0, true),
            ("In", TrackKind::Instrument, 1, false),
            ("Rev", TrackKind::Aux, 0, false),
        ]
    );
}

#[test]
fn missing_media_drops_the_region_and_warns() {
    let dir = tempfile::tempdir().unwrap();
    let doc = ProjectDoc {
        tracks: vec![TrackDoc {
            name: "Vox".into(),
            kind: TrackKindDoc::Audio,
            regions: vec![RegionDoc {
                name: "gone".into(),
                audio: Some("media/0_gone.wav".into()),
                ..RegionDoc::default()
            }],
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let (p, warnings) = from_doc(&doc, dir.path(), &Waker::default());
    assert_eq!(p.tracks.len(), 1);
    assert!(p.tracks[0].regions.is_empty());
    assert_eq!(warnings.len(), 1);
}

#[test]
fn hostile_values_are_brought_into_range() {
    let dir = tempfile::tempdir().unwrap();
    // A real audio file outside the media folder that a crafted project points at.
    let outside = dir.path().join("private.wav");
    write_wav(&outside);
    let doc = ProjectDoc {
        sig: (0, 3),
        cycle_start: -8.0,
        cycle_end: -16.0,
        tracks: vec![TrackDoc {
            key_limit: (200, 10),
            vel_limit: (0, 0),
            height: 1000.0,
            regions: vec![
                RegionDoc {
                    start_bar: f32::INFINITY,
                    len_bars: 0.0,
                    quantize: Some(0.0),
                    notes: vec![prowave_project::NoteDoc {
                        start: -4.0,
                        len: 0.0,
                        pitch: 255,
                        vel: 0,
                        ..Default::default()
                    }],
                    ..RegionDoc::default()
                },
                RegionDoc {
                    audio: Some(outside.to_string_lossy().into_owned()),
                    ..RegionDoc::default()
                },
                RegionDoc {
                    audio: Some("media/../../private.wav".into()),
                    ..RegionDoc::default()
                },
            ],
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let media = dir.path().join("media_root");
    let (p, warnings) = from_doc(&doc, &media, &Waker::default());
    assert_eq!(p.sig, (1, 4));
    assert_eq!((p.cycle_start, p.cycle_end), (0.0, 0.0));
    let t = &p.tracks[0];
    assert_eq!(t.height, Track::MAX_HEIGHT);
    assert_eq!(
        (t.params.key_limit, t.params.vel_limit),
        ((10, 127), (1, 1))
    );
    assert_eq!(t.regions.len(), 1, "both escaping audio paths are dropped");
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    let r = &t.regions[0];
    assert_eq!(
        (r.start_bar, r.len_bars, r.params.quantize),
        (1.0, 1.0 / 64.0, None)
    );
    let n = &r.notes[0];
    assert_eq!((n.start, n.pitch, n.vel), (0.0, 127, 1));
    assert!(n.len > 0.0);
}

#[test]
fn unknown_names_are_leaked_once_per_session() {
    let a = intern("Hostile Plug-in Name");
    let b = intern(&String::from("Hostile Plug-in Name"));
    assert!(std::ptr::eq(a, b));
}

#[test]
fn known_names_intern_to_static_strings() {
    assert!(std::ptr::eq(
        intern("Piano"),
        CATEGORIES.iter().find(|c| c.name == "Piano").unwrap().name
    ));
    assert_eq!(
        intern("Some Third-Party Plug-in"),
        "Some Third-Party Plug-in"
    );
}

#[test]
fn a_take_folder_and_its_sustain_events_survive_saving() {
    use crate::model::{Control, Take, TakeFolder};
    let mut p = Project::demo();
    let note = |start: f32, pitch: u8| crate::model::Note {
        start,
        len: 0.5,
        pitch,
        vel: 90,
        ..Default::default()
    };
    let pedal = |val: u8| Control {
        start: 0.0,
        num: 64,
        val: u16::from(val),
        chan: 0,
    };
    let takes = vec![
        Take {
            notes: vec![note(0.0, 60), note(2.0, 62)],
            controls: vec![pedal(127)],
            audio: None,
        },
        Take {
            notes: vec![note(1.0, 64)],
            controls: vec![pedal(0)],
            audio: None,
        },
    ];
    let mut folder = TakeFolder::new(takes, 8.0);
    folder.swipe(0, 0.0, 1.5);
    let r = &mut p.tracks[0].regions[0];
    folder.apply(&mut r.notes, &mut r.controls);
    r.folder = Some(folder.clone());

    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let got = &q.tracks[0].regions[0];
    let f = got.folder.as_ref().expect("the folder is back");
    assert_eq!(f.takes, folder.takes);
    assert_eq!(f.comp, folder.comp);
    assert_eq!(f.len, 8.0);
    assert!(!f.open, "opened or closed is not saved");
    assert_eq!(got.notes, p.tracks[0].regions[0].notes);
    assert_eq!(got.controls, p.tracks[0].regions[0].controls);
    // An ordinary region stays ordinary.
    assert!(q.tracks[1].regions[0].folder.is_none());
}

#[test]
fn notes_and_outputs_are_saved() {
    let mut p = Project::empty();
    p.notes = "Second verse: double the vocal".into();
    p.tracks[0].output = 2;
    let (mut doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.notes, p.notes);
    assert_eq!(q.tracks[0].output, 2);
    doc.tracks[0].output = 2000;
    doc.notes = "x".repeat(MAX_NOTES + 10);
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(r.tracks[0].output, 0, "no such bus");
    assert_eq!(r.notes.len(), MAX_NOTES);
}

#[test]
fn a_sampler_is_saved_with_its_source_and_dials_and_odd_saves_are_handled() {
    use crate::model::SamplerUse;
    use crate::sampler_load::SamplerSource;
    let mut p = Project::empty();
    let mut dials = prowave_engine::sampler::defaults();
    dials[prowave_engine::sampler::dial::ATTACK] = 250.0;
    p.tracks[0].sampler = Some(SamplerUse {
        params: dials,
        ..SamplerUse::new(SamplerSource::Audio {
            path: "/s/pad.wav".into(),
            root: 48,
            looped: true,
        })
    });
    let (mut doc, _) = to_doc(&p);
    let saved = doc.tracks[0].sampler.clone().expect("saved");
    assert_eq!(
        (
            saved.kind.as_str(),
            saved.path.as_str(),
            saved.root_key,
            saved.looped
        ),
        ("audio", "/s/pad.wav", 48, true)
    );
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(q.tracks[0].sampler, p.tracks[0].sampler);
    for (kind, source) in [
        ("sfz", SamplerSource::Sfz("/s/kit.sfz".into())),
        ("exs", SamplerSource::Exs("/s/kit.exs".into())),
    ] {
        doc.tracks[0].sampler = Some(prowave_project::SamplerDoc {
            kind: kind.into(),
            path: "/s/kit.".to_string() + kind,
            params: vec![99.0, 1e9],
            ..Default::default()
        });
        let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
        let s = r.tracks[0].sampler.clone().expect("a sampler");
        assert_eq!(s.source, source);
        // Wild dials are clamped and missing ones start at their defaults.
        assert_eq!(s.params[0], 12.0);
        assert_eq!(s.params[1], 2000.0);
        assert_eq!(s.params[2], prowave_engine::sampler::DIALS[2].default);
    }
    // An unknown kind, an empty path, or no sampler: none.
    for bad in ["wavetable", ""] {
        doc.tracks[0].sampler = Some(prowave_project::SamplerDoc {
            kind: if bad.is_empty() {
                "sfz".into()
            } else {
                bad.into()
            },
            path: if bad.is_empty() {
                "  ".into()
            } else {
                "/s/x".into()
            },
            ..Default::default()
        });
        let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
        assert_eq!(r.tracks[0].sampler, None, "{bad:?}");
    }
    doc.tracks[0].sampler = None;
    let (n, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(n.tracks[0].sampler, None);
}

#[test]
fn a_drum_machine_is_saved_pad_by_pad_and_odd_saves_are_put_right() {
    use crate::drum_kit::DrumsUse;
    use prowave_engine::drum_machine::PadKind;
    let mut kit = DrumsUse::new();
    kit.pads[1].set_sound(1, Path::new("/kits/snap.wav"));
    kit.pads[1].settings.tune = -3.0;
    kit.pads[6].settings.choke = 4;
    let mut p = Project::empty();
    p.tracks[0].drums = Some(kit.clone());
    let (mut doc, _) = to_doc(&p);
    let saved = doc.tracks[0].drums.clone().expect("saved");
    assert_eq!(saved.pads.len(), 48);
    assert_eq!(
        (saved.pads[1].kind.as_str(), saved.pads[1].sample.as_deref()),
        ("Sample", Some("/kits/snap.wav"))
    );
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(
        q.tracks[0].drums,
        Some(kit),
        "the kit comes back as it was saved"
    );
    // A short list keeps the rest of the starting kit; an unknown drum is the starting
    // kit's pad; wild numbers are put into range; a sample path on a synthesized pad is
    // dropped.
    doc.tracks[0].drums = Some(prowave_project::DrumsDoc {
        pads: vec![
            prowave_project::PadDoc {
                kind: "Tom".into(),
                tune: 99.0,
                decay: f32::NAN,
                tone: -1.0,
                choke: 200,
                sample: Some("/x.wav".into()),
                ..Default::default()
            },
            prowave_project::PadDoc {
                kind: "Tuba".into(),
                tune: 5.0,
                ..Default::default()
            },
        ],
    });
    let (r, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let k = r.tracks[0].drums.clone().expect("a kit");
    let s0 = k.pads[0].settings;
    assert_eq!(
        (s0.kind, s0.tune, s0.decay, s0.tone),
        (PadKind::Tom, 12.0, 1.0, 0.0)
    );
    assert_eq!(s0.choke, prowave_engine::drum_machine::MAX_CHOKE);
    assert_eq!(k.pads[0].sample(), None, "only a sample pad has a file");
    assert_eq!(
        k.pads[1],
        DrumsUse::new().pads[1],
        "an unknown drum is the starting pad"
    );
    assert_eq!(
        k.pads[2],
        DrumsUse::new().pads[2],
        "a missing pad is the starting pad"
    );
    doc.tracks[0].drums = None;
    let (n, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(n.tracks[0].drums, None);
}

#[test]
fn a_hosted_plug_in_is_saved_with_what_finds_it_and_its_state() {
    use crate::hosted_plugins::{self as plugins, Format, PluginInfo};
    // Not installed here: the slot, the names and the state still survive a save.
    let info = PluginInfo {
        format: Format::Vst3,
        id: "00112233445566778899aabbccddeeff".into(),
        name: "Far Away EQ".into(),
        vendor: "Somebody".into(),
        path: std::path::PathBuf::from("/nonexistent/Far Away EQ.vst3"),
        instrument: false,
    };
    use prowave_engine::FxKind;
    let here = (Path::new("."), Waker::default());
    let mut p = Project::demo();
    let mut hosted = crate::model::Insert::new_hosted(plugins::add(&info, Some(vec![0, 1, 254])));
    hosted.bypass = true;
    p.tracks[0].inserts = vec![crate::model::Insert::new(FxKind::Gate), hosted];
    p.master_inserts = vec![crate::model::Insert::new_hosted(plugins::add(&info, None))];

    let (doc, _) = to_doc(&p);
    let saved = doc.tracks[0].fx[1]
        .plugin
        .clone()
        .expect("the plug-in is in the file");
    assert_eq!(doc.tracks[0].fx[1].kind, "Far Away EQ");
    assert_eq!(
        (saved.format.as_str(), saved.state.as_str()),
        ("VST3", "0001fe")
    );
    assert_eq!(saved.id, info.id);
    assert!(doc.tracks[0].fx[0].plugin.is_none());

    let (q, _) = from_doc(&doc, here.0, &here.1);
    let back = q.tracks[0].inserts[1];
    assert_eq!(q.tracks[0].inserts[0].kind, FxKind::Gate);
    assert_eq!((back.kind, back.bypass), (FxKind::Plugin, true));
    assert_ne!(back.hosted, 0);
    assert_eq!(back.name(), "Far Away EQ");
    assert_eq!(plugins::info(back.hosted), Some(info));
    assert_eq!(plugins::state(back.hosted), Some(vec![0, 1, 254]));
    // Saved again while still not installed, the slot keeps its file entry and its state.
    let (again, _) = to_doc(&q);
    let kept = again.tracks[0].fx[1]
        .plugin
        .as_ref()
        .expect("the plug-in is still in the file");
    assert_eq!(
        (kept.id.as_str(), kept.state.as_str()),
        (saved.id.as_str(), "0001fe")
    );
    assert_eq!(q.master_inserts.len(), 1);
    assert_eq!(plugins::state(q.master_inserts[0].hosted), None);

    // A format a later version adds, or a damaged state, never stops a project opening.
    let mut odd = doc.clone();
    odd.tracks[0].fx[1].plugin.as_mut().unwrap().format = "Future Format".into();
    odd.master_fx[0].plugin.as_mut().unwrap().state = "not hexadecimal".into();
    let (r, _) = from_doc(&odd, here.0, &here.1);
    assert_eq!(
        r.tracks[0].inserts.len(),
        1,
        "the unknown format is left out"
    );
    assert_eq!(plugins::state(r.master_inserts[0].hosted), None);
}
