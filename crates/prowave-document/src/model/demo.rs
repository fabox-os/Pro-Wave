//! The empty project and the demo one.
use super::*;

/// Deterministic pseudo-random so demo content is stable across runs.
fn lcg(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed >> 8
}

fn demo_notes(seed: u32, bars: f32, lo: u8, hi: u8) -> Vec<Note> {
    let mut s = seed;
    let mut out = Vec::new();
    let mut t = 0.0;
    while t < bars * 4.0 {
        let len = [0.5, 0.75, 1.0, 1.5, 0.25][(lcg(&mut s) % 5) as usize];
        let pitch = lo + (lcg(&mut s) % (hi - lo) as u32) as u8;
        out.push(Note {
            start: t,
            len: len * 0.9,
            pitch,
            vel: 70 + (lcg(&mut s) % 50) as u8,
            ..Default::default()
        });
        t += [0.5, 1.0, 0.25, 0.75][(lcg(&mut s) % 4) as usize];
    }
    out
}

impl Project {
    /// A new, empty project with one software instrument track (File > New).
    pub fn empty() -> Self {
        let mut p = Self::demo();
        p.name = "Untitled".into();
        p.tracks = vec![Track {
            name: "Inst 1".into(),
            kind: TrackKind::Instrument,
            color: Rgb(0x4e, 0xb0, 0x4a),
            mute: false,
            solo: false,
            rec: false,
            monitor: false,
            input: prowave_engine::InputSource::Mono(0),
            output: 0,
            aux_bus: 0,
            volume_db: 0.0,
            pan: 0.0,
            inserts: vec![],
            instrument: None,
            no_instrument: false,
            regions: vec![],
            live: Vec::new(),
            params: TrackParams::default(),
            category: None,
            sends: Vec::new(),
            auto: Automation::default(),
            group: None,
            height: 1.0,
            indent: 0,
            folded: false,
            vca: None,
            midi_port: None,
            midi_in_port: None,
            soundfont: None,
            sampler: None,
            epiano: None,
            deepwater: None,
            synth: None,
            drums: None,
            pad: None,
            acoustic: None,
            hosted_instrument: 0,
            hosted_outputs: Vec::new(),
            icon: None,
            summing_stack: false,
            smart: None,
            midi_channel: 1,
            stereo_width: None,
            midi_program: None,
            midi_bank: None,
            midi_fx: Vec::new(),
            extra: Default::default(),
        }];
        p.position_beats = 0.0;
        p.cycle = false;
        p.selected_track = 0;
        p
    }

    pub fn demo() -> Self {
        let green = Rgb(0x4e, 0xb0, 0x4a);
        let blue = Rgb(0x3f, 0x5f, 0xc0);
        let yellow = Rgb(0xd9, 0xaa, 0x2a);
        let purple = Rgb(0x7a, 0x4f, 0xc0);
        let mk = |name: &str,
                  kind,
                  color,
                  inst: Option<&'static str>,
                  ins: Vec<&'static str>,
                  seed,
                  vol| Track {
            name: name.into(),
            kind,
            color,
            mute: false,
            solo: false,
            rec: false,
            monitor: false,
            input: prowave_engine::InputSource::Mono(0),
            output: 0,
            aux_bus: 0,
            volume_db: vol,
            pan: 0.0,
            inserts: inserts_from_names(&ins),
            instrument: inst,
            no_instrument: false,
            regions: vec![Region {
                name: name.into(),
                start_bar: 1.0,
                len_bars: 12.0,
                notes: if matches!(kind, TrackKind::Audio) {
                    vec![]
                } else {
                    demo_notes(seed, 12.0, 50, 76)
                },
                controls: Vec::new(),
                folder: None,
                generated: None,
                aria: None,
                auto: Default::default(),
                audio: None,
                params: RegionParams::default(),
                extra: Default::default(),
            }],
            live: Vec::new(),
            params: TrackParams::default(),
            category: None,
            sends: Vec::new(),
            auto: Automation::default(),
            group: None,
            height: 1.0,
            indent: 0,
            folded: false,
            vca: None,
            midi_port: None,
            midi_in_port: None,
            soundfont: None,
            sampler: None,
            epiano: None,
            deepwater: None,
            synth: None,
            drums: None,
            pad: None,
            acoustic: None,
            hosted_instrument: 0,
            hosted_outputs: Vec::new(),
            icon: None,
            summing_stack: false,
            smart: None,
            midi_channel: 1,
            stereo_width: None,
            midi_program: None,
            midi_bank: None,
            midi_fx: Vec::new(),
            extra: Default::default(),
        };
        let tracks = vec![
            mk(
                "Classic Electric Piano",
                TrackKind::Instrument,
                green,
                None,
                vec!["Tape Delay", "Channel EQ"],
                1,
                -3.2,
            ),
            mk(
                "Steinway Grand Piano",
                TrackKind::Instrument,
                green,
                None,
                vec!["Channel EQ", "Compressor"],
                2,
                -2.7,
            ),
            mk(
                "Analog Pad",
                TrackKind::Instrument,
                green,
                Some("Alchemy"),
                vec!["Chorus", "Space D"],
                3,
                -5.6,
            ),
            mk(
                "Drummer",
                TrackKind::Drummer,
                yellow,
                Some("Drum Kit"),
                vec!["Compressor"],
                4,
                -4.0,
            ),
            mk(
                "Electric Bass",
                TrackKind::Audio,
                blue,
                None,
                vec!["Channel EQ"],
                5,
                -8.2,
            ),
            mk(
                "Lead Vocal",
                TrackKind::Audio,
                purple,
                None,
                vec!["Channel EQ", "Compressor", "Space D"],
                6,
                -7.8,
            ),
        ];
        let mut tracks = tracks;
        for (t, bus) in tracks
            .iter_mut()
            .zip([Some(1u16), Some(3), Some(3), Some(3)])
        {
            t.sends = vec![SendSlot {
                bus,
                level: 0.0,
                pre: false,
                tap: Default::default(),
            }];
        }
        Self {
            name: "Untitled".into(),
            alternatives: Default::default(),
            page: Default::default(),
            live: Default::default(),
            tempo: 120.0,
            sig: (4, 4),
            key: "Cmaj",
            tracks,
            playing: false,
            recording: false,
            cycle: false,
            metronome: false,
            count_in: true,
            counting_in: false,
            notes: String::new(),
            cycle_start: 8.0,
            cycle_end: 88.0,
            autopunch: false,
            punch_start: 0.0,
            punch_end: 0.0,
            position_beats: 16.0,
            selected_track: 0,
            low_latency: Default::default(),
            master_vol: 0.8,
            master_inserts: Vec::new(),
            groups: Vec::new(),
            song_rev: 0,
            show_master_track: false,
            header_hidden: Vec::new(),
            groups_off: false,
            master_smart: None,
            movie: None,
            tempo_ramp: false,
            groove_onsets: Default::default(),
            groove_key: 0,
            groove_templates: Vec::new(),
            tempo_changes: Vec::new(),
            markers: Vec::new(),
            chords: Vec::new(),
            arrangement: Vec::new(),
            spotlight: None,
            sig_changes: Vec::new(),
            smpte_rate: prowave_engine::SmpteRate::Fps25,
            smpte_start: [1, 0, 0, 0],
            mtc_out: None,
            mtc_in: None,
            click_volume_db: DEFAULT_CLICK_DB,
            click_accent: true,
            count_in_bars: 1,
            tuning_hz: 440.0,
            atmos: Default::default(),
            midi_in_port: None,
            midi_clock_out: None,
            midi_clock_in: None,
            extras: Default::default(),
        }
    }
}
