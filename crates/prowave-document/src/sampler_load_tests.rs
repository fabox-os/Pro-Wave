use super::*;

fn wav(frames: usize, level: f32) -> Vec<u8> {
    let data = frames as u32 * 4;
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&48_000u32.to_le_bytes());
    v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for _ in 0..frames {
        v.extend_from_slice(&level.to_le_bytes());
    }
    v
}

#[test]
fn an_audio_file_becomes_one_zone_on_every_key_rooted_where_asked() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("pad.wav");
    std::fs::write(&file, wav(4_800, 0.5)).expect("write");
    let zones = build_zones(&SamplerSource::Audio {
        path: file.clone(),
        root: 48,
        looped: true,
    })
    .expect("zones");
    assert_eq!(zones.len(), 1);
    let z = &zones[0];
    assert_eq!(
        (z.key_low, z.key_high, z.vel_low, z.vel_high),
        (0, 127, 0, 127)
    );
    assert_eq!(z.root_key, 48);
    assert_eq!(z.loop_mode, LoopMode::Continuous);
    let plain = build_zones(&SamplerSource::Audio {
        path: file,
        root: 200,
        looped: false,
    })
    .expect("zones");
    assert_eq!(
        plain[0].root_key, 127,
        "a root past the keyboard is the top key"
    );
    assert_eq!(plain[0].loop_mode, LoopMode::NoLoop);
    // A file that is not audio is an error, remembered for the Inspector.
    let junk = dir.path().join("junk.wav");
    std::fs::write(&junk, b"no").expect("write");
    let src = SamplerSource::Audio {
        path: junk.clone(),
        root: 60,
        looped: false,
    };
    assert!(build_zones(&src).is_err());
    assert!(error(&junk).is_some());
}

#[test]
fn an_sfz_instrument_becomes_zones_with_its_ranges_loops_envelope_and_round_robin() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a.wav"), wav(4_800, 0.4)).expect("write");
    std::fs::write(dir.path().join("b.wav"), wav(2_400, 0.2)).expect("write");
    let sfz = "<group> ampeg_attack=0.1 ampeg_release=0.5 seq_length=2\n\
               <region> sample=a.wav lokey=36 hikey=47 pitch_keycenter=40 transpose=2 tune=10 \
               volume=-3 pan=-50 loop_mode=loop_sustain loop_start=100 loop_end=999 seq_position=1\n\
               <region> sample=a.wav lokey=36 hikey=47 pitch_keycenter=40 seq_position=2\n\
               <region> sample=b.wav key=60 lovel=80 loop_mode=one_shot group=3 off_by=4\n\
               <region> sample=*sine key=70\n\
               <region> sample=missing.wav key=71\n";
    let path = dir.path().join("kit.sfz");
    std::fs::write(&path, sfz).expect("write");
    let zones = build_zones(&SamplerSource::Sfz(path)).expect("zones");
    assert_eq!(
        zones.len(),
        3,
        "the generator and the missing sample are skipped"
    );
    let z = &zones[0];
    assert_eq!((z.key_low, z.key_high, z.root_key), (36, 47, 40));
    assert_eq!(
        z.tune_cents, 210.0,
        "transpose 2 semitones and tune 10 cents"
    );
    assert_eq!((z.volume_db, z.pan), (-3.0, -0.5));
    assert_eq!(z.loop_mode, LoopMode::Sustain);
    assert_eq!(
        (z.loop_start, z.loop_end),
        (100, 1000),
        "SFZ's loop_end is the last frame"
    );
    assert_eq!((z.attack, z.release), (0.1, 0.5));
    assert_eq!((z.seq_length, z.seq_position), (2, 1));
    assert_eq!(zones[1].seq_position, 2);
    assert!(
        std::sync::Arc::ptr_eq(&zones[0].sample, &zones[1].sample),
        "one decode for a sample used twice"
    );
    let drum = &zones[2];
    assert_eq!(
        (drum.vel_low, drum.loop_mode, drum.group, drum.off_by),
        (80, LoopMode::OneShot, 3, 4)
    );
    // Nothing loadable is an error that says why.
    let empty = dir.path().join("empty.sfz");
    std::fs::write(&empty, "<region> sample=nothing.wav key=60\n").expect("write");
    let e = build_zones(&SamplerSource::Sfz(empty)).unwrap_err();
    assert!(e.contains("none of its"), "{e}");
    // An instrument that leaves its folder is refused by the reader.
    let sneaky = dir.path().join("sneaky.sfz");
    std::fs::write(&sneaky, "<region> sample=../../etc/passwd key=60\n").expect("write");
    assert!(build_zones(&SamplerSource::Sfz(sneaky)).is_err());
    assert!(build_zones(&SamplerSource::Sfz(dir.path().join("none.sfz"))).is_err());
}

#[test]
fn a_missing_exs_is_an_error_and_names_come_from_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(build_zones(&SamplerSource::Exs(dir.path().join("none.exs"))).is_err());
    let junk = dir.path().join("junk.exs");
    std::fs::write(&junk, b"this is not an exs file at all").expect("write");
    assert!(build_zones(&SamplerSource::Exs(junk.clone())).is_err());
    let src = SamplerSource::Exs(junk);
    assert_eq!(src.name(), "junk.exs");
    assert_eq!(src.kind(), "exs");
    assert_eq!(SamplerSource::Sfz("/x/a.sfz".into()).kind(), "sfz");
}

#[test]
fn an_sfz_instrument_plays_end_to_end_through_the_sampler_at_the_right_pitch() {
    use prowave_engine::sampler::{defaults, Sampler};
    let dir = tempfile::tempdir().expect("temp dir");
    // A 440 Hz sine, 1 second at 48 kHz, as the sample of the instrument.
    let mut data = Vec::new();
    for i in 0..48_000 {
        let v = (std::f32::consts::TAU * 440.0 * i as f32 / 48_000.0).sin() * 0.8;
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut w = wav(0, 0.0);
    w.truncate(44);
    w[4..8].copy_from_slice(&(36 + data.len() as u32).to_le_bytes());
    w[40..44].copy_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend_from_slice(&data);
    std::fs::write(dir.path().join("tone.wav"), w).expect("write");
    let path = dir.path().join("tone.sfz");
    std::fs::write(
        &path,
        "<region> sample=tone.wav pitch_keycenter=69 lokey=0 hikey=127\n",
    )
    .expect("write");
    let zones = build_zones(&SamplerSource::Sfz(path)).expect("zones");
    let mut sampler = Sampler::new(zones, 48_000.0, defaults());
    sampler.note_on(81, 100); // an octave above the root
    let x: Vec<f32> = (0..24_000).map(|_| sampler.render().0).collect();
    // Count rising zero crossings: 880 Hz over 0.5 s is about 440 cycles.
    let cycles = x[2_000..]
        .windows(2)
        .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
        .count() as f32
        / (22_000.0 / 48_000.0);
    assert!((cycles - 880.0).abs() < 12.0, "{cycles} Hz");
}
