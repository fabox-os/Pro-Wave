#![allow(clippy::unwrap_used)]
use super::*;
use logic::{AudioRegion, MidiNote, MidiRegion, PluginFormat, PluginSlot, TrackKind as L};

/// The ticks per quarter note of the test projects: the reader's resolution.
const TPQ: u32 = 960;

/// The bytes of an Audio Unit class-info plist, to check they come back unchanged.
const STATE: &[u8] =
    b"<?xml version=\"1.0\"?><plist><dict><key>data</key><data>AQI=</data></dict></plist>";

fn strip(name: &str, kind: L) -> logic::Track {
    logic::Track {
        name: name.into(),
        kind,
        active: true,
        volume_db: None,
        fader_raw: None,
        pan: None,
        mute: None,
        solo: None,
        plugins: Vec::new(),
        midi_regions: Vec::new(),
        audio_regions: Vec::new(),
        instrument_files: Vec::new(),
    }
}

fn au(
    name: &str,
    kind: &[u8; 4],
    sub: &[u8; 4],
    manu: &[u8; 4],
    state: Option<&[u8]>,
) -> PluginSlot {
    PluginSlot {
        slot: 0,
        name: name.into(),
        vendor: None,
        format: PluginFormat::AudioUnit,
        au_type: Some(*kind),
        au_subtype: Some(*sub),
        au_manufacturer: Some(*manu),
        bypass: Some(false),
        state: state.map(<[u8]>::to_vec),
    }
}

fn stock(name: &str) -> PluginSlot {
    PluginSlot {
        slot: 0,
        name: name.into(),
        vendor: None,
        format: PluginFormat::Stock,
        au_type: None,
        au_subtype: None,
        au_manufacturer: None,
        bypass: None,
        state: None,
    }
}

fn midi_region(
    name: Option<&str>,
    start_tick: Option<u64>,
    length_ticks: Option<u64>,
    notes: Vec<MidiNote>,
) -> MidiRegion {
    MidiRegion {
        name: name.map(str::to_string),
        start_tick,
        length_ticks,
        notes,
    }
}

fn note(pitch: u8, velocity: u8, start_tick: u64, length_ticks: u64) -> MidiNote {
    MidiNote {
        pitch,
        velocity,
        start_tick,
        length_ticks,
    }
}

/// An audio record: `start` is its tick when the reader placed it, `frames` its length in
/// frames when the reader read it.
fn audio_record(
    name: &str,
    file: Option<&str>,
    start: Option<u64>,
    frames: Option<u32>,
) -> AudioRegion {
    AudioRegion {
        name: name.into(),
        file: file.map(str::to_string),
        start_tick: start,
        length_frames: frames,
        length_ticks: None,
    }
}

fn project(tracks: Vec<logic::Track>) -> logic::FullProject {
    logic::FullProject {
        info: logic::Project {
            name: "Song".into(),
            tempo: 120.0,
            key_signature: None,
            time_signature: Some("4/4".into()),
            sample_rate: None,
            channels: None,
            alternative: 0,
            logic_version: None,
            project_data_bytes: 0,
        },
        tracks,
        unassigned_plugins: Vec::new(),
        audio_regions: Vec::new(),
        audio_files: Vec::new(),
        ticks_per_quarter: TPQ,
    }
}

/// An empty project: no tracks, so the tempo and signature are taken.
fn empty() -> Project {
    let mut p = Project::empty();
    p.tracks.clear();
    p.selected_track = 0;
    p
}

const PRO_Q: (&[u8; 4], &[u8; 4], &[u8; 4]) = (b"aumf", b"FQ4p", b"FabF");
const PRO_Q_ID: &str = "61756d66:46513470:46616246";

fn nothing(_: Format, _: &str) -> Option<PluginInfo> {
    None
}

fn installed(format: Format, id: &str) -> Option<PluginInfo> {
    (format == Format::AudioUnit && id == PRO_Q_ID).then(|| PluginInfo {
        format,
        id: id.into(),
        name: "Pro-Q 4".into(),
        vendor: "FabFilter".into(),
        path: PathBuf::new(),
        instrument: false,
    })
}

/// Maps `full` onto `p` with no plug-ins installed and no media folder.
fn map(p: &mut Project, full: &logic::FullProject) -> Report {
    map_into(p, full, None, &Waker::default(), &nothing)
}

#[test]
fn only_active_instrument_audio_and_aux_strips_become_tracks() {
    let mut inactive = strip("Inst 9", L::Instrument);
    inactive.active = false;
    let full = project(vec![
        strip("Master", L::Master),
        strip("Output 1-2", L::Output),
        strip("Input 1", L::Input),
        strip("Bus 1", L::Bus),
        strip("Bus 12", L::Unknown(3)),
        inactive,
        strip("Inst 1", L::Instrument),
        strip("Audio 1", L::Audio),
        strip("Aux 1", L::Aux),
    ]);
    let mut p = empty();
    let report = map(&mut p, &full);
    let names: Vec<(&str, TrackKind)> =
        p.tracks.iter().map(|t| (t.name.as_str(), t.kind)).collect();
    assert_eq!(
        names,
        [
            ("Inst 1", TrackKind::Instrument),
            ("Audio 1", TrackKind::Audio),
            ("Aux 1", TrackKind::Aux),
        ]
    );
    assert_eq!(report.tracks, 3);
    assert_eq!(p.selected_track, 2);
}

#[test]
fn pan_is_mapped_from_logics_scale_and_flags_are_taken_when_read() {
    let mut known = strip("Audio 1", L::Audio);
    known.volume_db = Some(-6.5);
    known.mute = Some(true);
    known.solo = Some(false);
    let mut left = strip("Audio 2", L::Audio);
    left.pan = Some(-64.0);
    let mut right = strip("Audio 3", L::Audio);
    right.pan = Some(63.0);
    let unknown = strip("Audio 4", L::Audio);
    let mut p = empty();
    map(&mut p, &project(vec![known, left, right, unknown]));
    assert_eq!(p.tracks[0].volume_db, -6.5);
    assert!(p.tracks[0].mute);
    assert!(!p.tracks[0].solo);
    assert_eq!(p.tracks[0].pan, 0.0, "no pan read: centre");
    assert_eq!(p.tracks[1].pan, -1.0, "-64 is hard left");
    assert_eq!(
        p.tracks[2].pan,
        63.0 / 64.0,
        "+63 is just short of hard right"
    );
    assert_eq!((p.tracks[3].volume_db, p.tracks[3].pan), (0.0, 0.0));
    assert!(!p.tracks[3].mute);
}

#[test]
fn what_the_reader_does_not_read_is_reported_once() {
    let mut inst = strip("Inst 1", L::Instrument);
    let mut slot = au("Pro-Q 4", PRO_Q.0, PRO_Q.1, PRO_Q.2, None);
    slot.bypass = None;
    inst.plugins.push(slot);
    let mut p = empty();
    let report = map(
        &mut p,
        &project(vec![
            inst,
            strip("Audio 1", L::Audio),
            strip("Aux 1", L::Aux),
        ]),
    );
    let count = |word: &str| report.notes.iter().filter(|n| n.contains(word)).count();
    assert_eq!(count("volumes"), 1, "{:?}", report.notes);
    assert_eq!(count("bypass"), 1, "{:?}", report.notes);
    assert_eq!(count("positions"), 0, "no region was made");
    assert_eq!(p.tracks[1].volume_db, 0.0, "the volume stays at 0 dB");
}

#[test]
fn a_field_the_reader_gives_is_not_reported() {
    let mut audio = strip("Audio 1", L::Audio);
    audio.volume_db = Some(0.0);
    audio.mute = Some(false);
    audio.solo = Some(false);
    let mut inst = strip("Inst 1", L::Instrument);
    inst.volume_db = Some(-3.0);
    inst.mute = Some(false);
    inst.solo = Some(false);
    let mut slot = au("Pro-Q 4", PRO_Q.0, PRO_Q.1, PRO_Q.2, Some(STATE));
    slot.bypass = Some(false);
    inst.plugins.push(slot);
    let mut p = empty();
    let report = map(&mut p, &project(vec![audio, inst]));
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn an_installed_audio_unit_uses_its_catalog_entry_and_keeps_its_state() {
    let mut inst = strip("Inst 1", L::Instrument);
    let mut slot = au("Pro-Q 4", PRO_Q.0, PRO_Q.1, PRO_Q.2, Some(STATE));
    slot.bypass = Some(true);
    inst.plugins.push(slot);
    let mut p = empty();
    let report = map_into(
        &mut p,
        &project(vec![inst]),
        None,
        &Waker::default(),
        &installed,
    );
    let insert = p.tracks[0].inserts[0];
    assert_ne!(insert.hosted, 0);
    assert!(insert.bypass);
    assert_eq!(
        hosted_plugins::info(insert.hosted),
        installed(Format::AudioUnit, PRO_Q_ID)
    );
    assert_eq!(hosted_plugins::state(insert.hosted), Some(STATE.to_vec()));
    assert!(report.missing.is_empty());
    assert_eq!(report.with_settings, 1);
}

#[test]
fn a_bypass_the_reader_gives_is_kept_and_an_unread_one_is_off() {
    let mut inst = strip("Inst 1", L::Instrument);
    let mut on = au("Pro-Q 4", PRO_Q.0, PRO_Q.1, PRO_Q.2, None);
    on.bypass = Some(true);
    let mut unread = stock("Compressor");
    unread.bypass = None;
    inst.plugins = vec![on, unread];
    let mut p = empty();
    map(&mut p, &project(vec![inst]));
    let kinds: Vec<bool> = p.tracks[0].inserts.iter().map(|i| i.bypass).collect();
    assert_eq!(kinds, [true, false]);
}

#[test]
fn an_audio_unit_not_installed_keeps_its_slot_and_is_reported() {
    let mut inst = strip("Inst 1", L::Instrument);
    inst.plugins
        .push(au("Pro-Q 4", PRO_Q.0, PRO_Q.1, PRO_Q.2, Some(STATE)));
    let mut p = empty();
    let report = map_into(
        &mut p,
        &project(vec![inst]),
        None,
        &Waker::default(),
        &nothing,
    );
    let insert = p.tracks[0].inserts[0];
    let info = hosted_plugins::info(insert.hosted).unwrap();
    assert_eq!(info.format, Format::AudioUnit);
    assert_eq!(info.id, PRO_Q_ID);
    assert_eq!(info.name, "Pro-Q 4");
    assert_eq!(
        info.vendor, "FabF",
        "the manufacturer code, until the reader knows the vendor"
    );
    assert!(info.path.as_os_str().is_empty());
    assert_eq!(hosted_plugins::state(insert.hosted), Some(STATE.to_vec()));
    assert_eq!(
        report.missing,
        [("Pro-Q 4".to_string(), "FabF".to_string())]
    );
    assert_eq!(report.with_settings, 1);
}

#[test]
fn a_vendor_the_reader_knows_is_used_for_a_missing_plug_in() {
    let mut inst = strip("Inst 1", L::Instrument);
    let mut slot = au("Pro-Q 4", PRO_Q.0, PRO_Q.1, PRO_Q.2, None);
    slot.vendor = Some("FabFilter".into());
    inst.plugins.push(slot);
    let mut p = empty();
    let report = map(&mut p, &project(vec![inst]));
    assert_eq!(
        report.missing,
        [("Pro-Q 4".to_string(), "FabFilter".to_string())]
    );
    assert_eq!(report.with_settings, 0, "no state, no settings counted");
}

#[test]
fn stock_plug_ins_map_by_name_and_the_rest_are_listed() {
    let mut inst = strip("Inst 1", L::Instrument);
    inst.plugins = vec![
        stock("Sampler"),
        stock("SmpleDly"),
        stock("Compressor"),
        stock("Channel EQ"),
    ];
    let mut p = empty();
    let report = map(&mut p, &project(vec![inst]));
    let kinds: Vec<FxKind> = p.tracks[0].inserts.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [FxKind::Compressor, FxKind::ChannelEq]);
    assert_eq!(p.tracks[0].inserts[0].params, FxKind::Compressor.defaults());
    assert_eq!(
        report.stock,
        ["Sampler", "Sample Delay", "Compressor", "Channel EQ"]
    );
    assert_eq!(
        p.tracks[0].inserts.len(),
        2,
        "Sampler and Sample Delay have no effect here"
    );
    assert_eq!(report.missing.len(), 0);
}

#[test]
fn an_instrument_audio_unit_is_not_hosted() {
    let mut inst = strip("Inst 1", L::Instrument);
    inst.plugins
        .push(au("Alchemy", b"aumu", b"Alch", b"Appl", None));
    let mut p = empty();
    let report = map(&mut p, &project(vec![inst]));
    assert!(p.tracks[0].inserts.is_empty());
    assert!(report.missing.is_empty());
    let alchemy: Vec<&String> = report
        .notes
        .iter()
        .filter(|n| n.contains("Alchemy"))
        .collect();
    assert_eq!(alchemy.len(), 1, "{:?}", report.notes);
}

#[test]
fn a_plug_in_in_an_unknown_format_is_listed_not_guessed() {
    let mut inst = strip("Inst 1", L::Instrument);
    let mut slot = stock("Mystery");
    slot.format = PluginFormat::Unknown;
    inst.plugins.push(slot);
    let mut p = empty();
    let report = map(&mut p, &project(vec![inst]));
    assert!(p.tracks[0].inserts.is_empty());
    assert!(report.notes[0].contains("Mystery"));
}

#[test]
fn notes_are_beats_from_the_region_start_at_the_readers_resolution() {
    let mut inst = strip("Inst 1", L::Instrument);
    // The region starts at beat 4 (the start of bar 2 in 4/4) and lasts one bar.
    inst.midi_regions.push(midi_region(
        Some("Lead"),
        Some(4 * u64::from(TPQ)),
        Some(4 * u64::from(TPQ)),
        vec![note(64, 90, 480, 240), note(60, 100, 0, 0)],
    ));
    let mut p = empty();
    map(&mut p, &project(vec![inst]));
    let region = &p.tracks[0].regions[0];
    assert_eq!(region.name, "Lead");
    assert_eq!(
        region.start_bar, 2.0,
        "4 quarter notes is the start of bar 2 in 4/4"
    );
    assert_eq!(region.len_bars, 1.0, "4 quarter notes is one bar");
    // Notes come out sorted by their start, each one in beats from the region's start: a
    // note at 480 ticks is half a beat in, and 240 ticks is a quarter of a beat.
    assert_eq!(region.notes[0].start, 0.0);
    assert_eq!(region.notes[0].pitch, 60);
    assert!(region.notes[0].len > 0.0, "a zero-length note still shows");
    assert_eq!(region.notes[1].start, 0.5);
    assert_eq!(region.notes[1].len, 0.25);
    assert_eq!(region.notes[1].pitch, 64);
    assert_eq!(region.notes[1].vel, 90);
}

#[test]
fn a_region_whose_position_is_not_read_starts_at_bar_one_and_covers_its_notes() {
    let mut inst = strip("Inst 1", L::Instrument);
    // The notes end 12 beats after the region start, which is three bars.
    inst.midi_regions.push(midi_region(
        None,
        None,
        None,
        vec![
            note(59, 64, 960, 960),
            note(64, 64, 4 * u64::from(TPQ), 8 * u64::from(TPQ)),
        ],
    ));
    let mut p = empty();
    let report = map(&mut p, &project(vec![inst]));
    let region = &p.tracks[0].regions[0];
    assert_eq!(region.start_bar, 1.0);
    assert_eq!(region.len_bars, 3.0);
    assert_eq!(
        report
            .notes
            .iter()
            .filter(|n| n.contains("positions"))
            .count(),
        1,
        "{:?}",
        report.notes
    );
}

#[test]
fn a_region_is_placed_where_the_reader_says_or_at_bar_one() {
    let p = empty();
    // Four quarter notes in is bar 2 of 4/4, and a bar lasts four quarter notes.
    assert_eq!(region_bars(&p, 4.0, 4.0), (2.0, 1.0));
    assert_eq!(region_bars(&p, 0.0, 4.0), (1.0, 1.0));
    assert_eq!(region_bars(&p, 0.0, 0.0), (1.0, MIN_BARS as f32));
}

#[test]
fn a_project_with_no_tick_resolution_is_refused() {
    assert!(check_resolution(0).is_err());
    assert!(check_resolution(TPQ).is_ok());
}

#[test]
fn the_tempo_and_signature_are_taken_by_an_empty_project_only() {
    let mut full = project(vec![strip("Inst 1", L::Instrument)]);
    full.info.tempo = 96.5;
    full.info.time_signature = Some("3/4".into());
    let mut p = empty();
    let report = map(&mut p, &full);
    assert_eq!(p.tempo, 96.5);
    assert_eq!(p.sig, (3, 4));
    assert!(
        report.notes.iter().all(|n| !n.contains("tempo")),
        "{:?}",
        report.notes
    );

    let mut busy = Project::demo();
    let before = (busy.tempo, busy.sig);
    let report = map(&mut busy, &full);
    assert_eq!((busy.tempo, busy.sig), before);
    assert!(report.notes.iter().any(|n| n.contains("tempo")));
}

#[test]
fn signatures_must_be_ones_pro_wave_has() {
    assert_eq!(parse_signature("7/8"), Some((7, 8)));
    assert_eq!(parse_signature(" 4 / 4 "), Some((4, 4)));
    assert_eq!(parse_signature("4/5"), None);
    assert_eq!(parse_signature("0/4"), None);
    assert_eq!(parse_signature("four"), None);
}

#[test]
fn audio_regions_go_on_their_owner_track_and_unowned_files_on_one_track_each() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("Media");
    std::fs::create_dir_all(media.join("Audio Files")).unwrap();
    crate::test_support::write_wav(&media.join("Audio Files").join("Take 1.wav"));
    crate::test_support::write_wav(&media.join("Audio Files").join("Take 2.wav"));
    std::fs::write(dir.path().join("secret.wav"), b"not audio").unwrap();
    let t = u64::from(TPQ);
    // The wav holds 22 050 frames at 44 100 Hz: half a second, one beat at 120 BPM.
    let frames = Some(22_050);

    let mut audio_3 = strip("Audio 3", L::Audio);
    audio_3.audio_regions = vec![
        // Placed on bar 2 (four beats in), on its own track.
        audio_record(
            "Take 1_bip",
            Some("Audio Files/Take 1.wav"),
            Some(4 * t),
            frames,
        ),
        audio_record(
            "Missing_bip",
            Some("Audio Files/Missing.wav"),
            Some(0),
            frames,
        ),
        audio_record("Escape_bip", Some("../secret.wav"), Some(0), frames),
    ];
    let mut audio_4 = strip("Audio 4", L::Audio);
    // Not placed by the reader: it goes to the start of the project.
    audio_4.audio_regions = vec![audio_record(
        "Take 1_bip.2",
        Some("Audio Files/Take 1.wav"),
        None,
        frames,
    )];
    let mut full = project(vec![strip("Inst 1", L::Instrument), audio_3, audio_4]);
    full.audio_regions = vec![
        audio_record(
            "Take 1_bip",
            Some("Audio Files/Take 1.wav"),
            Some(4 * t),
            frames,
        ),
        audio_record("Take 1_bip.2", Some("Audio Files/Take 1.wav"), None, frames),
        audio_record(
            "Missing_bip",
            Some("Audio Files/Missing.wav"),
            Some(0),
            frames,
        ),
        audio_record("Escape_bip", Some("../secret.wav"), Some(0), frames),
        audio_record("Nameless_bip", None, Some(0), frames),
        // A file that no imported track plays gets a track of its own, once.
        audio_record(
            "Take 2_bip",
            Some("Audio Files/Take 2.wav"),
            Some(0),
            frames,
        ),
        audio_record(
            "Take 2_bip.1",
            Some("Audio Files/Take 2.wav"),
            Some(t),
            frames,
        ),
        // Not placed and not on a track: left out.
        audio_record("Take 2_bip.2", Some("Audio Files/Take 2.wav"), None, frames),
    ];
    let mut p = empty();
    let report = map_into(&mut p, &full, Some(&media), &Waker::default(), &nothing);
    let placed: Vec<(&str, &str, f32)> = p
        .tracks
        .iter()
        .flat_map(|track| {
            track
                .regions
                .iter()
                .map(move |r| (track.name.as_str(), r.name.as_str(), r.start_bar))
        })
        .collect();
    assert_eq!(
        placed,
        [
            ("Audio 3", "Take 1_bip", 2.0),
            ("Audio 4", "Take 1_bip.2", 1.0),
            ("Take 2", "Take 2_bip", 1.0),
        ],
        "{:?}",
        report.notes
    );
    assert_eq!(report.tracks, 4);
    let audio_3_region = &p.tracks[1].regions[0];
    assert!(
        (audio_3_region.len_bars - 0.25).abs() < 1e-3,
        "{}",
        audio_3_region.len_bars
    );
    let count = |word: &str| report.notes.iter().filter(|n| n.contains(word)).count();
    assert_eq!(count("not in Media"), 2, "{:?}", report.notes);
    assert_eq!(count("names no file"), 1, "{:?}", report.notes);
    assert_eq!(count("is not placed"), 1, "{:?}", report.notes);
    assert_eq!(count("plays on no track"), 1, "{:?}", report.notes);
    assert_eq!(
        count("positions"),
        1,
        "only the unplaced Audio 4 region: {:?}",
        report.notes
    );
}

#[test]
fn a_relative_path_inside_the_media_folder_is_the_only_one_taken() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.wav"), b"x").unwrap();
    assert!(safe_media_file(dir.path(), "a.wav").is_some());
    assert!(safe_media_file(dir.path(), "../a.wav").is_none());
    assert!(safe_media_file(dir.path(), "/etc/hosts").is_none());
    assert!(safe_media_file(dir.path(), "").is_none());
    assert!(safe_media_file(dir.path(), "nope.wav").is_none());
}

#[test]
fn a_project_of_masters_and_busses_has_nothing_to_import() {
    let full = project(vec![strip("Master", L::Master), strip("Bus 1", L::Bus)]);
    assert!(!full.tracks.iter().any(importable));
}

#[test]
fn only_a_logicx_extension_takes_the_logic_pro_route() {
    assert!(!is_bundle(Path::new("Song.band")));
    assert!(is_bundle(Path::new("/Music/Song.LOGICX")));
}

#[test]
#[ignore = "needs the project at /Users/maximerandazzo/Downloads/Projet.logicx"]
fn the_real_project_keeps_its_notes_audio_plug_in_and_settings() {
    let path = Path::new("/Users/maximerandazzo/Downloads/Projet.logicx");
    let waker = Waker::default();
    let (p, report) = new_project(path, &waker).unwrap_or_else(|e| panic!("{e}"));
    // Checks the imported tracks and returns the plug-in settings of Inst 1.
    let check = |p: &Project| -> Vec<u8> {
        let inst = p
            .tracks
            .iter()
            .find(|t| t.name == "Inst 1")
            .unwrap_or_else(|| panic!("Inst 1 is imported: {report:?}"));
        assert_eq!(inst.regions.len(), 1, "one MIDI region");
        assert_eq!(inst.regions[0].start_bar, 1.0, "the region starts at bar 1");
        let notes: Vec<(u8, u8, f32, f32)> = inst.regions[0]
            .notes
            .iter()
            .map(|n| (n.pitch, n.vel, n.start, n.len))
            .collect();
        assert_eq!(
            notes,
            [
                (59, 80, 0.25, 0.25),
                (62, 80, 0.5, 0.25),
                (64, 63, 1.0, 2.0),
            ],
            "(pitch, velocity, start and length in beats)"
        );
        let hosted = inst
            .inserts
            .iter()
            .find(|i| i.hosted != 0)
            .unwrap_or_else(|| panic!("a hosted plug-in on Inst 1: {report:?}"));
        assert_eq!(hosted_plugins::name(hosted.hosted), "Pro-Q 4");
        let state = hosted_plugins::state(hosted.hosted).unwrap_or_default();
        assert!(!state.is_empty(), "the saved settings");
        let audio_3 = p
            .tracks
            .iter()
            .find(|t| t.name == "Audio 3")
            .unwrap_or_else(|| panic!("Audio 3 is imported: {report:?}"));
        let placed: Vec<(&str, f32)> = audio_3
            .regions
            .iter()
            .map(|r| (r.name.as_str(), r.start_bar))
            .collect();
        assert_eq!(placed, [("Inst 1_bip", 2.0)], "the bounce, one bar in");
        state
    };
    let state = check(&p);

    let dir = tempfile::tempdir().unwrap();
    let saved = crate::project_io::save_project(&p, &dir.path().join("Projet.prowave"))
        .unwrap_or_else(|e| panic!("{e}"));
    let (again, _) =
        crate::project_io::open_project(&saved, &waker).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&again), state, "the same after saving and reloading");
}
