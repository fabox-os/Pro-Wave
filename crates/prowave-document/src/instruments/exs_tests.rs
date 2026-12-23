use std::sync::Arc;

use prowave_engine::sample_file::SampleData;
use prowave_exs::params::id;
use prowave_exs::{ByteOrder, Instrument, LoopDirection, Parameters, Sample};

use super::*;

fn exs_zone(group: usize) -> prowave_exs::Zone {
    prowave_exs::Zone {
        key_low: 36,
        key_high: 72,
        vel_low: 1,
        vel_high: 127,
        root_key: 48,
        fine_tuning: 12,
        coarse_tuning: -2,
        pan: 25,
        volume_adjust: -6,
        one_shot: false,
        pitch_tracking: true,
        reverse: false,
        sample_start: 100,
        sample_end: 0,
        loop_start: 10,
        loop_end: 50,
        loop_enabled: true,
        loop_equal_power: false,
        loop_play_to_end_on_release: false,
        loop_direction: LoopDirection::Forward,
        group: Some(group),
        sample: Some(0),
    }
}

fn exs_group() -> prowave_exs::Group {
    prowave_exs::Group {
        vel_high: 127,
        end_note: 127,
        ..prowave_exs::Group::default()
    }
}

fn instrument(groups: Vec<prowave_exs::Group>, zones: Vec<prowave_exs::Zone>) -> Instrument {
    Instrument {
        name: "Test".into(),
        byte_order: ByteOrder::Little,
        zones,
        groups,
        samples: vec![Sample {
            name: "a".into(),
            length: 1000,
            sample_rate: 48_000,
            bit_depth: 24,
            channels: 1,
            file_type: "WAVE".into(),
            file_path: "/elsewhere".into(),
            file_name: "a.wav".into(),
        }],
        parameters: Parameters::default(),
    }
}

fn mapped(i: &Instrument) -> Mapping {
    mapping(i, Path::new("/nowhere"))
}

#[test]
fn an_exs_zone_maps_its_tuning_pan_loop_trim_and_exclusive_group() {
    let sample = Arc::new(SampleData::new(vec![[0.1, 0.1]; 1000], 48_000));
    let mut group = exs_group();
    group.exclusive = 5;
    let built = |z: &prowave_exs::Zone, g| {
        crate::sampler_load::zone_of(&zone(z, g, "a.wav".into()), &Group::new(""), sample.clone())
    };
    let z = built(&exs_zone(0), Some(&group));
    assert_eq!((z.key_low, z.key_high, z.root_key), (36, 72, 48));
    assert_eq!(z.tune_cents, -188.0, "-2 semitones and +12 cents");
    assert_eq!((z.volume_db, z.pan), (-6.0, 0.5));
    assert_eq!(
        (z.start, z.end),
        (100, 1000),
        "an end of 0 is the whole sample"
    );
    assert_eq!(z.loop_mode, LoopMode::Continuous);
    assert_eq!((z.loop_start, z.loop_end), (10, 51));
    assert_eq!((z.group, z.off_by), (5, 5));
    assert!(z.pitch_track);
    // One-shot and play-to-end-on-release; a bad trim falls back to the whole sample.
    let mut odd = exs_zone(0);
    odd.one_shot = true;
    odd.sample_start = 900;
    odd.sample_end = 20;
    let o = built(&odd, None);
    assert_eq!(o.loop_mode, LoopMode::OneShot);
    assert_eq!((o.start, o.end), (0, 1000));
    assert_eq!((o.group, o.off_by), (0, 0));
    let mut tail = exs_zone(0);
    tail.loop_play_to_end_on_release = true;
    assert_eq!(built(&tail, None).loop_mode, LoopMode::Sustain);
}

#[test]
fn groups_give_volume_pan_ranges_and_pedal_conditions() {
    let mut pedal_up = exs_group();
    pedal_up.name = "Up".into();
    pedal_up.volume = -16;
    pedal_up.pan = -25;
    (pedal_up.vel_low, pedal_up.vel_high) = (0, 63);
    pedal_up.enable = Enable::Control {
        number: 64,
        low: 0,
        high: 63,
    };
    let mut released = exs_group();
    released.release_trigger = true;
    let mut outside = exs_group();
    (outside.start_note, outside.end_note) = (100, 127);
    let i = instrument(
        vec![pedal_up, released, outside],
        vec![exs_zone(0), exs_zone(1), exs_zone(2)],
    );
    let m = mapped(&i);
    assert_eq!(
        m.zones.len(),
        2,
        "the zone outside its group's keys is left out"
    );
    assert_eq!(
        (
            m.groups[0].name.as_str(),
            m.groups[0].volume_db,
            m.groups[0].pan
        ),
        ("Up", -16.0, -0.5)
    );
    assert_eq!(m.groups[1].name, "Group 2");
    assert!(
        !m.groups[0].mute && m.groups[1].mute,
        "release triggers are not played"
    );
    let z = &m.zones[0];
    assert_eq!(
        (z.vel_low, z.vel_high),
        (1, 63),
        "cut to the group's velocities"
    );
    assert_eq!(
        z.cc,
        Some(CcRange {
            number: 64,
            low: 0,
            high: 63
        })
    );
    assert_eq!(z.pan, 0.5);
}

#[test]
fn round_robin_groups_take_turns_and_key_switches_keep_the_first() {
    let turn = |position| {
        let mut g = exs_group();
        g.enable = Enable::RoundRobin;
        g.round_robin_position = position;
        g
    };
    let switch = |note| {
        let mut g = exs_group();
        g.enable = Enable::Note(note);
        g
    };
    let i = instrument(
        vec![
            turn(None),
            turn(Some(0)),
            turn(Some(1)),
            switch(25),
            switch(24),
        ],
        (0..5).map(exs_zone).collect(),
    );
    let m = mapped(&i);
    let turns: Vec<_> = m.zones[..3]
        .iter()
        .map(|z| (z.seq_position, z.seq_length))
        .collect();
    assert_eq!(turns, [(1, 3), (2, 3), (3, 3)]);
    assert_eq!((m.zones[3].seq_position, m.zones[3].seq_length), (1, 1));
    assert!(
        m.groups[3].mute && !m.groups[4].mute,
        "the lowest key switch is heard"
    );
}

#[test]
fn the_volume_envelope_and_global_tuning_reach_every_zone() {
    let mut i = instrument(vec![exs_group()], vec![exs_zone(0)]);
    i.parameters = [
        (id::TRANSPOSE, 1),
        (id::COARSE_TUNE, -2),
        (id::FINE_TUNE, 3),
        (id::ENV_TYPE[0], 3),
        (id::ENV_ATTACK[0], 127),
        (id::ENV_HOLD[0], 94),
        (id::ENV_DECAY[0], 53),
        (id::ENV_SUSTAIN[0], 0),
        (id::ENV_RELEASE[0], 0),
    ]
    .into_iter()
    .collect();
    let z = &mapped(&i).zones[0];
    assert_eq!(z.tune_cents, -188.0 + 100.0 - 200.0 + 3.0);
    assert!((z.attack - 10.0).abs() < 1e-5);
    assert!((z.hold - 3.0).abs() < 0.05);
    assert!((z.decay - 0.3).abs() < 0.01);
    assert_eq!((z.sustain, z.release), (0.0, 0.001));
    // Attack and release only: it sustains at the top.
    i.parameters = [(id::ENV_TYPE[0], 1), (id::ENV_DECAY[0], 53)]
        .into_iter()
        .collect();
    let z = &mapped(&i).zones[0];
    assert_eq!((z.decay, z.sustain), (0.0, 1.0));
}
