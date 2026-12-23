//! The project a `.prowave` document describes. A document comes from a file anyone could
//! have made, so what is out of range is brought into it.
use super::*;

/// Builds a project from `doc`; audio regions open their files from `media_dir`. Regions whose
/// file is missing or unreadable are dropped and reported in the returned warnings.
/// The take folder of a region document, if it has a sensible one: two or more takes and a
/// comp of ordered stretches that point at them.
pub(super) fn folder_from_doc(
    r: &RegionDoc,
    take_audio: &mut dyn FnMut(&str) -> Option<crate::model::AudioRegion>,
) -> Option<TakeFolder> {
    if r.takes.len() < 2 || r.comp.is_empty() {
        return None;
    }
    let takes: Vec<Take> = r
        .takes
        .iter()
        .map(|t| Take {
            notes: t.notes.iter().map(extras_io::note_from_doc).collect(),
            controls: t
                .controls
                .iter()
                .filter_map(|c| {
                    let start = finite_in(c.start, 0.0, MAX_BEATS, 0.0);
                    Control {
                        start,
                        num: c.num,
                        val: c.val,
                        chan: c.chan,
                    }
                    .repaired()
                })
                .collect(),
            audio: t.audio.as_deref().and_then(&mut *take_audio),
        })
        .collect();
    let mut comp: Vec<CompSegment> = Vec::new();
    for s in &r.comp {
        let (start, end) = (
            finite_in(s.start, 0.0, MAX_BEATS, 0.0),
            finite_in(s.end, 0.0, MAX_BEATS, 0.0),
        );
        if end > start && (s.take as usize) < takes.len() {
            comp.push(CompSegment {
                start,
                end,
                take: s.take as usize,
            });
        }
    }
    let len = comp.last()?.end;
    Some(TakeFolder {
        takes,
        comp,
        len,
        open: false,
    })
}

/// An Aria region from its file: the words cut to a sane length, the voice put into range, and
/// its sound not made yet (it is made when the project opens).
pub(super) fn aria_from_doc(d: &prowave_project::AriaDoc) -> crate::aria_voice::AriaPart {
    crate::aria_voice::AriaPart {
        lyrics: d
            .lyrics
            .chars()
            .take(crate::aria_voice::MAX_LYRIC_CHARS)
            .collect(),
        voice: crate::aria_voice::AriaVoice {
            female: d.female,
            child: d.child,
            vibrato_depth: d.vibrato_depth,
            vibrato_rate: d.vibrato_rate,
            breathiness: d.breathiness,
            brightness: d.brightness,
            ring: d.ring,
        }
        .clamped(),
        rendered: 0,
    }
}

/// The region a document describes; `None` (with a warning) when its audio cannot be opened.
pub(super) fn region_of(
    r: &RegionDoc,
    resolve: &dyn Fn(&str) -> PathBuf,
    waker: &Waker,
    opened: &mut HashMap<String, Option<AudioFile>>,
    warnings: &mut Vec<String>,
) -> Option<Region> {
    let audio = match &r.audio {
        None => None,
        Some(zip_path) if !prowave_project::is_media_path(zip_path) => {
            // Never follow a path out of the project's media (e.g. `C:\…`, `../…`).
            warnings.push(format!("{zip_path}: not a media path in the project"));
            return None;
        }
        Some(zip_path) => {
            let file = opened.entry(zip_path.clone()).or_insert_with(|| {
                match AudioFile::open(resolve(zip_path)) {
                    Ok(f) => Some(f),
                    Err(e) => {
                        warnings.push(format!("{}: {e}", zip_path));
                        None
                    }
                }
            });
            let f = file.as_ref()?;
            let mut a = audio_region(f.clone(), waker);
            a.flex = r
                .flex
                .as_ref()
                .map(|d| crate::flex_doc::from_doc(d, f.clone()));
            // A region cut from its file plays the part it was saved with.
            a.start_frame = r.audio_start;
            a.len_frames = r.audio_frames;
            Some(a)
        }
    };
    let folder = folder_from_doc(r, &mut |zip_path| {
        if !prowave_project::is_media_path(zip_path) {
            warnings.push(format!("{zip_path}: not a media path in the project"));
            return None;
        }
        match AudioFile::open(resolve(zip_path)) {
            Ok(f) => Some(audio_region(f, waker)),
            Err(e) => {
                warnings.push(format!("{zip_path}: {e}"));
                None
            }
        }
    });
    let mut region = Region {
        name: r.name.clone(),
        start_bar: finite_in(r.start_bar, 1.0, MAX_BARS, 1.0),
        len_bars: finite_in(r.len_bars, 1.0 / 64.0, MAX_BARS, 1.0),
        notes: r.notes.iter().map(extras_io::note_from_doc).collect(),
        controls: r
            .controls
            .iter()
            .filter_map(|c| {
                let start = finite_in(c.start, 0.0, MAX_BEATS, 0.0);
                Control {
                    start,
                    num: c.num,
                    val: c.val,
                    chan: c.chan,
                }
                .repaired()
            })
            .collect(),
        folder: None,
        generated: generated_from_doc(r),
        aria: r.aria.as_ref().map(aria_from_doc),
        auto: crate::region_automation::RegionAuto::from_doc(&r.automation),
        audio,
        params: RegionParams {
            mute: r.mute,
            quantize: r.quantize.filter(|q| q.is_finite() && *q > 0.0),
            transpose: r.transpose,
            velocity: r.velocity,
            gain_db: finite_in(r.gain_db, MIN_REGION_GAIN, MAX_REGION_GAIN, 0.0),
            fade_in: finite_in(r.fade_in, 0.0, MAX_FADE, 0.0),
            fade_out: finite_in(r.fade_out, 0.0, MAX_FADE, 0.0),
            fade_curve: curve_from_name(&r.fade_curve),
            reverse: r.reverse,
            crossfade: r.crossfade,

            color: r.color.map(Rgb::from),

            loop_beats: finite_in(r.loop_beats, 0.0, MAX_LOOP_BEATS, 0.0),
            midi: crate::region_midi::MidiParams::from_doc(r.midi_params.as_ref()),
            ..RegionParams::default()
        },
        extra: extras_io::region_from_doc(r.extra.as_ref(), resolve),
    };
    if let Some(d) = &r.apple_loop {
        crate::loops::doc::from_doc(d, region.audio.as_mut(), &mut region.params);
    }
    // A take folder's notes are what its comp plays.
    if let Some(folder) = folder {
        folder.apply(&mut region.notes, &mut region.controls);
        region.folder = Some(folder);
    }
    Some(region)
}

/// One alternative of a document, without the list of the others.
pub(super) fn project_of(
    doc: &ProjectDoc,
    resolve: &dyn Fn(&str) -> PathBuf,
    waker: &Waker,
) -> (Project, Vec<String>) {
    let mut warnings = Vec::new();
    let mut opened: HashMap<String, Option<AudioFile>> = HashMap::new();
    let mut tracks = Vec::new();
    for t in &doc.tracks {
        let t = &*crate::fx_upgrade::track(t);
        let mut regions = Vec::new();
        for r in &t.regions {
            if let Some(region) = region_of(r, resolve, waker, &mut opened, &mut warnings) {
                regions.push(region);
            }
        }
        let live = crate::live::doc::cells_of(&t.live, |r| {
            region_of(r, resolve, waker, &mut opened, &mut warnings)
        });
        tracks.push(Track {
            name: t.name.clone(),
            kind: kind_from_doc(t.kind),
            color: t.color.into(),
            mute: t.mute,
            solo: t.solo,
            rec: false,
            monitor: false,
            volume_db: t.volume_db.clamp(-60.0, 6.0),
            pan: t.pan.clamp(-1.0, 1.0),
            inserts: inserts_from_doc(t),
            instrument: t.instrument.as_deref().map(intern),
            no_instrument: t.no_instrument,
            hosted_instrument: t
                .instrument_plugin
                .as_ref()
                .and_then(|d| crate::hosted_plugins::docs::from_doc(d, true))
                .unwrap_or(0),
            hosted_outputs: crate::hosted_plugins::outputs_from_doc(&t.hosted_outputs),
            regions,
            live,
            params: TrackParams {
                transpose: t.transpose,
                velocity: t.velocity,
                key_limit: ordered(t.key_limit, 0),
                vel_limit: ordered(t.vel_limit, 1),
                groove: t.groove,
                follow_groove: t.follow_groove && !t.groove,
                midi_in_channel: if t.midi_in_channel <= 16 {
                    t.midi_in_channel
                } else {
                    0
                },
                delay_ms: t
                    .delay_ms
                    .clamp(-crate::track_delay::MAX_MS, crate::track_delay::MAX_MS),
                flex_mode: prowave_engine::FlexMode::ALL
                    .into_iter()
                    .find(|m| Some(m.name()) == t.flex_mode.as_deref()),
                spatial: Default::default(),
            },
            sends: sends_from_doc(t),
            auto: automation_from_doc(t),
            group: t.group,
            category: t.category.as_deref().map(intern),
            height: finite_in(t.height, Track::MIN_HEIGHT, Track::MAX_HEIGHT, 1.0),
            indent: t.indent,
            folded: t.folded,
            vca: t.vca,
            midi_port: port_name(&t.midi_port),
            midi_in_port: port_name(&t.midi_in_port),
            midi_channel: t.midi_channel.clamp(1, 16),
            stereo_width: t
                .stereo_width
                .filter(|w| w.is_finite())
                .map(|w| w.clamp(-1.0, 1.0)),
            midi_program: t.midi_program.map(|p| p.min(127)),
            midi_bank: t.midi_bank.map(|b| b.min(16383)),
            soundfont: soundfont_of(t),
            sampler: t
                .sampler
                .as_ref()
                .and_then(crate::instruments::docs::sampler_of),
            epiano: epiano_of(t),
            drums: t.drums.as_ref().map(pad_docs::drums_of),
            acoustic: t.acoustic.as_ref().map(crate::instruments::docs::kit_of),
            deepwater: t.deepwater.as_ref().map(|d| crate::model::DeepwaterUse {
                sample: Some(d.sample.clone()).filter(|s| !s.is_empty()),
                params: prowave_engine::deepwater::clamp(&d.params),
            }),
            synth: t
                .synth
                .as_ref()
                .and_then(crate::synth_use::SynthUse::from_doc),
            icon: t
                .icon
                .as_deref()
                .and_then(crate::track_icons::IconKind::from_name),
            input: input_source(t.input, t.input_stereo, t.input_bus, t.input_none),
            output: if usize::from(t.output) <= prowave_engine::MAX_BUSES {
                t.output
            } else {
                0
            },
            aux_bus: if usize::from(t.aux_bus) <= prowave_engine::MAX_BUSES {
                t.aux_bus
            } else {
                0
            },
            // Only an Aux strip or a Drum Machine with a bus of its own can head a stack.
            summing_stack: t.summing_stack
                && (t.kind == TrackKindDoc::Aux || t.drums.is_some())
                && (1..=prowave_engine::MAX_BUSES).contains(&usize::from(t.aux_bus)),
            pad: t.pad,
            smart: t.smart.as_ref().map(smart_layout),
            midi_fx: t
                .midi_fx
                .iter()
                .take(crate::midi_fx::MAX_FX)
                .filter_map(|d| {
                    Some(crate::midi_fx::FxSlot {
                        fx: crate::midi_fx::MidiFx::from_parts(&d.kind, &d.settings, &d.script)?,
                        on: d.on,
                    })
                })
                .collect(),
            extra: extras_io::track_from_doc(t.extra.as_ref(), |r| {
                region_of(r, resolve, waker, &mut opened, &mut warnings)
            }),
        });
    }
    let mut p = Project::empty();
    p.name = doc.name.clone();
    p.tempo = doc.tempo.clamp(5.0, 990.0);
    p.tempo_changes = doc
        .tempo_changes
        .iter()
        .map(|t| TempoPoint {
            beat: t.beat,
            bpm: t.bpm,
            ramp: t.ramp,
        })
        .collect();
    p.tempo_ramp = doc.tempo_ramp;
    p.tidy_tempo();
    p.groove_templates = crate::flex_doc::grooves_from_doc(&doc.groove_templates);
    p.smpte_rate = smpte_rate_from_name(&doc.smpte_rate);
    p.smpte_start = valid_smpte_start(doc.smpte_start, p.smpte_rate);
    p.mtc_out = port_name(&doc.mtc_out);
    p.mtc_in = port_name(&doc.mtc_in);
    p.midi_in_port = port_name(&doc.midi_in_port);
    p.midi_clock_out = port_name(&doc.midi_clock_out);
    p.midi_clock_in = port_name(&doc.midi_clock_in);
    p.show_master_track = doc.show_master_track;
    p.master_smart = doc.master_smart.as_ref().map(smart_layout);
    p.movie = doc
        .movie
        .as_ref()
        .and_then(crate::movie::MovieRef::from_doc);
    p.header_hidden = doc
        .header_hidden
        .iter()
        .filter_map(|n| HeaderPart::from_name(n))
        .collect();
    // A file is not trusted: out-of-range or non-finite values fall back or are held in range.
    p.click_volume_db = match doc.click_volume_db {
        Some(db) if db.is_finite() => db.clamp(MIN_CLICK_DB, 0.0),
        _ => DEFAULT_CLICK_DB,
    };
    p.click_accent = doc.click_accent.unwrap_or(true);
    p.count_in_bars = doc.count_in_bars.clamp(1, MAX_COUNT_IN_BARS);
    p.tuning_hz = match doc.tuning_hz {
        Some(hz) if hz.is_finite() => hz.clamp(MIN_TUNING_HZ, MAX_TUNING_HZ),
        _ => 440.0,
    };
    p.markers = doc
        .markers
        .iter()
        .map(|m| Marker {
            beat: m.beat,
            name: m.name.chars().take(64).collect(),
            color: m.color.into(),
        })
        .collect();
    p.tidy_markers();
    p.chords = doc
        .chords
        .iter()
        .take(MAX_CHORDS)
        .map(|c| Chord {
            beat: c.beat.min(f64::from(MAX_BEATS)),
            len: c.len.min(f64::from(MAX_BEATS)),
            root: c.root % 12,
            quality: Quality::from_suffix(&c.quality).unwrap_or(Quality::Major),
            bass: c.bass.map(|b| b % 12),
        })
        .collect();
    p.tidy_chords();
    p.arrangement = doc
        .arrangement
        .iter()
        .take(MAX_SECTIONS)
        .map(|s| Section {
            start_bar: s.start_bar,
            len_bars: s.len_bars,
            name: s.name.chars().take(64).collect(),
            color: s.color.into(),
        })
        .collect();
    p.tidy_arrangement();
    p.sig = signature(doc.sig);
    p.sig_changes = doc
        .sig_changes
        .iter()
        .map(|c| SigChange {
            bar: c.bar,
            num: c.num,
            den: c.den,
        })
        .collect();
    p.tidy_signatures();
    p.key = intern(&doc.key);
    p.position_beats = doc.position_beats.max(0.0);
    p.cycle = doc.cycle;
    p.cycle_start = doc.cycle_start.max(0.0);
    p.cycle_end = doc.cycle_end.max(p.cycle_start);
    p.autopunch = doc.autopunch;
    p.punch_start = doc.punch_start.max(0.0);
    p.punch_end = doc.punch_end.max(p.punch_start);
    p.metronome = doc.metronome;
    p.count_in = doc.count_in;
    p.notes = doc.notes.chars().take(MAX_NOTES).collect();
    p.page = crate::page_setup::PageSetup::from_doc(doc.page_setup.as_ref());
    p.live = crate::live::doc::settings_of(doc.live.as_ref());
    p.master_vol = doc.master_vol.clamp(0.0, 2.0);
    p.master_inserts = inserts_from_fx_docs(&doc.master_fx);
    p.groups = doc
        .groups
        .iter()
        .take(crate::model::MAX_GROUPS)
        .map(|g| crate::model::MixGroup {
            name: g.name.chars().take(64).collect(),
            volume: g.volume,
            pan: g.pan,
            mute: g.mute,
            solo: g.solo,
        })
        .collect();
    // A group number has to name a group, and a folder or VCA track has none.
    for t in tracks.iter_mut() {
        if t.group.is_some_and(|g| g >= p.groups.len())
            || matches!(t.kind, TrackKind::Folder | TrackKind::Vca)
        {
            t.group = None;
        }
    }
    p.selected_track = doc.selected_track.min(tracks.len().saturating_sub(1));
    // A VCA assignment has to point at a VCA track (never at the track itself), and a VCA
    // track cannot be assigned to another.
    let kinds: Vec<TrackKind> = tracks.iter().map(|t| t.kind).collect();
    for (i, t) in tracks.iter_mut().enumerate() {
        t.vca = t.vca.filter(|&v| {
            kinds.get(v) == Some(&TrackKind::Vca) && v != i && t.kind != TrackKind::Vca
        });
    }
    p.extras = extras_io::project_from_doc(doc.extras.as_ref(), resolve);
    p.tracks = tracks;
    crate::atmos::apply_doc(&mut p, doc.atmos.as_ref());
    pad_docs::build_tracks(&mut p, doc);
    p.playing = false;
    p.recording = false;
    // The notes of Pattern and Drummer regions are the ones the file holds.
    p.stamp_generated();
    (p, warnings)
}
