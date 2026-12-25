use super::{from_doc, to_doc};
use crate::model::{Project, Track, TrackKind};
use crate::waker::Waker;
use prowave_project::{ProjectDoc, TrackDoc, TrackKindDoc};
use std::path::Path;

fn four() -> Project {
    let mut p = Project::empty();
    p.tracks = ["a", "b", "c", "d"]
        .iter()
        .map(|n| Track::new(*n, TrackKind::Instrument))
        .collect();
    p
}

/// Name, kind, nesting, summing flag, bus listened to and output, per track.
fn shape(p: &Project) -> Vec<(String, TrackKind, u8, bool, u16, u16)> {
    p.tracks
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                t.kind,
                t.indent,
                t.summing_stack,
                t.aux_bus,
                t.output,
            )
        })
        .collect()
}

#[test]
fn folder_and_summing_stacks_and_their_routing_survive_a_save() {
    let mut p = four();
    p.create_track_stack(&[0, 2], false);
    p.create_track_stack(&[3, 4], true);
    p.tracks[0].volume_db = -4.5;
    let (doc, _) = to_doc(&p);
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert_eq!(shape(&q), shape(&p));
    assert_eq!(q.tracks[0].volume_db, -4.5, "a folder's level is kept");
    let sub = q
        .tracks
        .iter()
        .find(|t| t.summing_stack)
        .expect("the summing stack is back");
    assert_eq!(sub.name, "Sub 1");
    assert_eq!(
        q.aux_bus_of(q.tracks.iter().position(|t| t.summing_stack).unwrap()),
        sub.aux_bus
    );
}

#[test]
fn a_file_without_stacks_loads_with_none() {
    let doc = ProjectDoc {
        tracks: vec![TrackDoc {
            name: "Old".into(),
            kind: TrackKindDoc::Aux,
            ..TrackDoc::default()
        }],
        ..ProjectDoc::default()
    };
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    assert!(
        !q.tracks[0].summing_stack,
        "no bus of its own, so not a Summing Stack"
    );
}

#[test]
fn hostile_stack_fields_are_repaired_without_a_panic() {
    let track = |name: &str, kind, indent: u8| TrackDoc {
        name: name.into(),
        kind,
        indent,
        ..TrackDoc::default()
    };
    let mut doc = ProjectDoc {
        tracks: vec![
            track("A", TrackKindDoc::Instrument, 200),
            // An Aux flagged as a summing stack with no bus is not one.
            TrackDoc {
                summing_stack: true,
                ..track("B", TrackKindDoc::Aux, 9)
            },
            // A summing flag on an instrument, and an output to a bus that does not exist.
            TrackDoc {
                summing_stack: true,
                output: 999,
                ..track("C", TrackKindDoc::Instrument, 1)
            },
            // A real summing stack on bus 7.
            TrackDoc {
                summing_stack: true,
                aux_bus: 7,
                ..track("Sub", TrackKindDoc::Aux, 0)
            },
            TrackDoc {
                output: 300,
                ..track("D", TrackKindDoc::Instrument, 3)
            },
        ],
        ..ProjectDoc::default()
    };
    // A bus beyond the 256 there are is refused as an Aux bus too.
    doc.tracks.push(TrackDoc {
        summing_stack: true,
        aux_bus: 300,
        ..track("E", TrackKindDoc::Aux, 0)
    });
    let (q, _) = from_doc(&doc, Path::new("."), &Waker::default());
    let got: Vec<(String, u8, bool, u16, u16)> = q
        .tracks
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                t.indent,
                t.summing_stack,
                t.aux_bus,
                t.output,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("A".to_string(), 0, false, 0, 0),
            ("B".to_string(), 0, false, 0, 0),
            ("C".to_string(), 0, false, 0, 0),
            ("Sub".to_string(), 0, true, 7, 0),
            ("D".to_string(), 1, false, 0, 0),
            ("E".to_string(), 0, false, 0, 0),
        ]
    );
}

#[test]
fn every_kind_of_region_event_comes_back_from_the_project_file() {
    use crate::model::{Control, CHANNEL_PRESSURE, NOTE_CHANNEL, PITCH_BEND, SYSEX_BYTE};
    let mut p = Project::demo();
    let events: Vec<Control> = [
        (1u8, 127u16),
        (PITCH_BEND, 16_000),
        (CHANNEL_PRESSURE, 90),
        (SYSEX_BYTE, 0xf7),
        (NOTE_CHANNEL, 15),
    ]
    .into_iter()
    .map(|(num, val)| Control {
        start: 0.5,
        num,
        val,
        chan: 0,
    })
    .collect();
    p.tracks[0].regions[0].controls = events.clone();
    let (mut doc, _) = to_doc(&p);
    // A kind from the future and a wild value are dropped and repaired.
    for (num, val) in [(250u8, 1u16), (7, 9_999)] {
        doc.tracks[0].regions[0]
            .controls
            .push(prowave_project::ControlDoc {
                start: 0.5,
                num,
                val,
                chan: 0,
            });
    }
    let dir = tempfile::tempdir().unwrap();
    let (q, _) = from_doc(&doc, dir.path(), &Waker::default());
    let got = &q.tracks[0].regions[0].controls;
    assert_eq!(got[..events.len()], events[..]);
    assert_eq!(got.len(), events.len() + 1);
    assert_eq!(got.last().map(|c| (c.num, c.val)), Some((7, 127)));
}

#[test]
fn a_software_instrument_is_saved_in_the_project_file_and_old_files_have_none() {
    use crate::synth_use::SynthUse;
    use prowave_instruments::{ultrabeat, Kind};
    let mut p = Project::demo();
    let mut beat = SynthUse::new(Kind::Ultrabeat);
    beat.set(ultrabeat::SEQ_ON, 1.0);
    beat.set(ultrabeat::step_param(3, 7), 99.0);
    p.tracks[0].synth = Some(beat.clone());
    let mut alchemy = SynthUse::new(Kind::Alchemy);
    alchemy.sample = Some("choir.wav".into());
    p.tracks[1].synth = Some(alchemy.clone());
    let (doc, _) = to_doc(&p);
    let dir = tempfile::tempdir().unwrap();
    let (q, _) = from_doc(&doc, dir.path(), &Waker::default());
    assert_eq!(q.tracks[0].synth, Some(beat));
    assert_eq!(q.tracks[1].synth, Some(alchemy));

    // Through the JSON of the file, and a file written before there were instruments.
    let json = serde_json::to_string(&doc).unwrap();
    let back: prowave_project::ProjectDoc = serde_json::from_str(&json).unwrap();
    assert_eq!(back.tracks[0].synth, doc.tracks[0].synth);
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    for t in old["tracks"].as_array_mut().unwrap() {
        t.as_object_mut().unwrap().remove("synth");
    }
    let old: prowave_project::ProjectDoc = serde_json::from_value(old).unwrap();
    assert!(old.tracks.iter().all(|t| t.synth.is_none()));
}

#[test]
fn a_deepwater_track_is_saved_with_its_dials_and_odd_saves_are_put_right() {
    use crate::model::DeepwaterUse;
    use prowave_engine::deepwater as dw;
    let mut p = Project::demo();
    let mut params = dw::defaults();
    params[dw::DEEPWATER_DECAY] = 3.5;
    params[dw::DEEPWATER_DRIVE] = 0.8;
    p.tracks[0].deepwater = Some(DeepwaterUse {
        sample: Some("kick.wav".into()),
        params,
    });
    let (doc, _) = to_doc(&p);
    let saved = doc.tracks[0].deepwater.as_ref().expect("saved");
    assert_eq!(saved.sample, "kick.wav");
    assert_eq!(saved.params.len(), dw::PARAMS);
    let dir = tempfile::tempdir().unwrap();
    let (q, _) = from_doc(&doc, dir.path(), &Waker::default());
    assert_eq!(q.tracks[0].deepwater.as_ref().unwrap().params, params);
    assert_eq!(
        q.tracks[0].deepwater.as_ref().unwrap().sample.as_deref(),
        Some("kick.wav")
    );

    // A short list, a value out of range and a NaN: kept in range, the rest at their start.
    let mut odd = doc.clone();
    odd.tracks[0].deepwater = Some(prowave_project::DeepwaterDoc {
        sample: String::new(),
        params: vec![9999.0, f32::NAN],
    });
    let (r, _) = from_doc(&odd, dir.path(), &Waker::default());
    let d = r.tracks[0].deepwater.as_ref().unwrap();
    assert_eq!(d.sample, None);
    assert_eq!(d.params[0], dw::DEEPWATER_PARAMS[0].hi);
    assert_eq!(d.params[1], dw::defaults()[1]);
    assert_eq!(d.params[2], dw::defaults()[2]);

    odd.tracks[0].deepwater = None;
    let (n, _) = from_doc(&odd, dir.path(), &Waker::default());
    assert!(n.tracks[0].deepwater.is_none());
}

#[test]
fn the_engine_sends_the_children_of_a_summing_stack_to_its_bus() {
    let mut p = four();
    let at = p.create_track_stack(&[1, 2], true).expect("a bus is free");
    let bus = p.tracks[at].aux_bus;
    let child = crate::playback::route_of(&p, 2);
    assert_eq!(child.output, bus);
    let parent = crate::playback::route_of(&p, at);
    assert_eq!(
        parent.bus_in, bus,
        "the Aux strip plays the bus its children fill"
    );
    assert_eq!(parent.output, 0, "and it plays to Stereo Out");
    assert_eq!(crate::playback::route_of(&p, 0).output, 0);
}
