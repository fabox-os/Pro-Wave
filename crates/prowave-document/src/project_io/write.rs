//! The project as the `.prowave` document keeps it.
use super::*;

pub(super) fn kind_to_doc(k: TrackKind) -> TrackKindDoc {
    match k {
        TrackKind::Instrument => TrackKindDoc::Instrument,
        TrackKind::Audio => TrackKindDoc::Audio,
        TrackKind::Drummer => TrackKindDoc::Drummer,
        TrackKind::Bus => TrackKindDoc::Bus,
        TrackKind::Output => TrackKindDoc::Output,
        TrackKind::Aux => TrackKindDoc::Aux,
        TrackKind::Folder => TrackKindDoc::Folder,
        TrackKind::Vca => TrackKindDoc::Vca,
        TrackKind::ExternalMidi => TrackKindDoc::ExternalMidi,
        TrackKind::Aria => TrackKindDoc::Aria,
    }
}

/// One effect as a file keeps it: Pro Wave's own with its settings, a LADSPA plug-in with its
/// library and settings, a hosted plug-in with what finds it again and its state.
pub fn insert_doc(s: &crate::model::Insert) -> prowave_project::InsertDoc {
    let hosted = crate::hosted_plugins::docs::doc(s.hosted);
    prowave_project::InsertDoc {
        kind: s.name().into(),
        bypass: s.bypass,
        params: s.params[..s.kind.params().len()].to_vec(),
        ir_file: s.ir_file.and_then(crate::ir_files::to_doc),
        bank: s
            .bank
            .map(|b| crate::fx_banks::get(b).to_vec())
            .unwrap_or_default(),
        plugin: hosted.or_else(|| s.plugin.and_then(crate::plugins::to_doc)),
        side_chain: s.side,
    }
}

/// Points as the file keeps them: [beat, value, curve].
pub fn points_to_doc(points: &[crate::model::AutoPoint]) -> Vec<prowave_project::PointDoc> {
    points
        .iter()
        .map(|p| {
            let mut doc = vec![p.beat, f64::from(p.value), f64::from(p.curve)];
            if let Some(h) = p.handles {
                doc.extend([h.x1, h.y1, h.x2, h.y2].map(f64::from));
            }
            doc
        })
        .collect()
}

/// The document of one alternative, adding its audio files to `media`.
pub(super) fn doc_of(
    p: &Project,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> ProjectDoc {
    let tracks = p
        .tracks
        .iter()
        .map(|t| TrackDoc {
            name: t.name.clone(),
            kind: kind_to_doc(t.kind),
            color: t.color.to_array(),
            mute: t.mute,
            solo: t.solo,
            volume_db: t.volume_db,
            pan: t.pan,
            inserts: t.inserts.iter().map(|s| s.name().to_string()).collect(),
            fx: t.inserts.iter().map(insert_doc).collect(),
            sends: t
                .sends
                .iter()
                .filter_map(|s| {
                    Some(prowave_project::SendDoc {
                        bus: s.bus?,
                        level: s.level,
                        pre: s.pre,
                        post_fader: s.tap.before_pan,
                        pan: s.tap.pan,
                    })
                })
                .collect(),
            auto_mode: t.auto.mode.label().into(),
            auto_trim: t.auto.trim,
            auto_volume: points_to_doc(&t.auto.volume),
            auto_pan: points_to_doc(&t.auto.pan),
            auto_fx: t
                .auto
                .fx
                .iter()
                .map(|l| prowave_project::AutoFxDoc {
                    slot: l.slot,
                    param: l.param,
                    points: points_to_doc(&l.points),
                })
                .collect(),
            auto_send: t
                .auto
                .sends
                .iter()
                .map(|l| prowave_project::AutoSendDoc {
                    slot: l.slot,
                    points: points_to_doc(&l.points),
                })
                .collect(),
            auto_instrument: t
                .auto
                .instrument
                .iter()
                .map(|l| prowave_project::AutoInstrumentDoc {
                    param: l.param,
                    points: points_to_doc(&l.points),
                })
                .collect(),
            group: t.group,
            instrument: t.instrument.map(str::to_string),
            no_instrument: t.no_instrument,
            instrument_plugin: crate::hosted_plugins::docs::doc(t.hosted_instrument),
            hosted_outputs: t.hosted_outputs.clone(),
            category: t.category.map(str::to_string),
            transpose: t.params.transpose,
            velocity: t.params.velocity,
            key_limit: t.params.key_limit,
            vel_limit: t.params.vel_limit,
            send_bus: t.sends.first().and_then(|s| s.bus),
            send_level: t.sends.first().map_or(0.0, |s| s.level),
            send_pre: t.sends.first().is_some_and(|s| s.pre),
            height: t.height,
            indent: t.indent,
            folded: t.folded,
            summing_stack: t.summing_stack,
            pad: t.pad,
            smart: t.smart.as_ref().map(|l| l.to_doc()),
            vca: t.vca,
            midi_port: t.midi_port.clone(),
            midi_in_port: t.midi_in_port.clone(),
            midi_in_channel: t.params.midi_in_channel,
            delay_ms: t.params.delay_ms,
            flex_mode: t.params.flex_mode.map(|m| m.name().to_string()),
            midi_channel: t.midi_channel,
            stereo_width: t.stereo_width,
            midi_program: t.midi_program,
            midi_bank: t.midi_bank,
            soundfont: t.soundfont.as_ref().map(|s| s.path.clone()),
            soundfont_bank: t.soundfont.as_ref().map_or(0, |s| s.bank),
            soundfont_program: t.soundfont.as_ref().map_or(0, |s| s.program),
            sampler: t
                .sampler
                .as_ref()
                .map(crate::instruments::docs::sampler_doc),
            epiano: t.epiano.map(|e| e.params.to_vec()),
            drums: t.drums.as_ref().map(pad_docs::drums_doc),
            acoustic: t.acoustic.as_ref().map(crate::instruments::docs::kit_doc),
            deepwater: t.deepwater.as_ref().map(|d| prowave_project::DeepwaterDoc {
                sample: d.sample.clone().unwrap_or_default(),
                params: d.params.to_vec(),
            }),
            synth: t.synth.as_ref().map(crate::synth_use::SynthUse::to_doc),
            icon: t.icon.map(|k| k.name().to_string()),
            input: match t.input {
                InputSource::Mono(c) | InputSource::Stereo(c) => c,
                InputSource::None | InputSource::Bus(_) => 0,
            },
            input_stereo: matches!(t.input, InputSource::Stereo(_)),
            input_bus: match t.input {
                InputSource::Bus(bus) => bus,
                _ => 0,
            },
            input_none: t.input == InputSource::None,
            output: t.output,
            aux_bus: t.aux_bus,
            groove: t.params.groove,
            follow_groove: t.params.follow_groove,
            midi_fx: t
                .midi_fx
                .iter()
                .map(|s| MidiFxDoc {
                    kind: s.fx.name().into(),
                    on: s.on,
                    settings: s.fx.numbers(),
                    script: match &s.fx {
                        crate::midi_fx::MidiFx::Scripter { source } => source.clone(),
                        _ => String::new(),
                    },
                })
                .collect(),
            regions: t
                .regions
                .iter()
                .map(|r| region_doc(r, media, by_source))
                .collect(),
            live: crate::live::doc::cells_to_doc(&t.live, media, by_source),
            extra: extras_io::track_to_doc(&t.extra, media, by_source),
        })
        .collect();
    ProjectDoc {
        page_setup: p.page.to_doc(),
        extras: extras_io::project_to_doc(p, media, by_source),
        name: p.name.clone(),
        tempo: p.tempo,
        sig: p.sig,
        key: p.key.to_string(),
        position_beats: p.position_beats,
        cycle: p.cycle,
        cycle_start: p.cycle_start,
        cycle_end: p.cycle_end,
        autopunch: p.autopunch,
        punch_start: p.punch_start,
        punch_end: p.punch_end,
        metronome: p.metronome,
        count_in: p.count_in,
        notes: p.notes.clone(),
        master_vol: p.master_vol,
        master_fx: p.master_inserts.iter().map(insert_doc).collect(),
        selected_track: p.selected_track,
        tracks,
        groups: p
            .groups
            .iter()
            .map(|g| prowave_project::GroupDoc {
                name: g.name.clone(),
                volume: g.volume,
                pan: g.pan,
                mute: g.mute,
                solo: g.solo,
            })
            .collect(),
        tempo_changes: p
            .tempo_changes
            .iter()
            .map(|t| TempoChangeDoc {
                beat: t.beat,
                bpm: t.bpm,
                ramp: t.ramp,
            })
            .collect(),
        tempo_ramp: p.tempo_ramp,
        smpte_rate: smpte_rate_name(p.smpte_rate).into(),
        smpte_start: p.smpte_start,
        mtc_out: p.mtc_out.clone(),
        mtc_in: p.mtc_in.clone(),
        click_volume_db: Some(p.click_volume_db),
        click_accent: Some(p.click_accent),
        count_in_bars: p.count_in_bars,
        tuning_hz: Some(p.tuning_hz),
        midi_in_port: p.midi_in_port.clone(),
        midi_clock_out: p.midi_clock_out.clone(),
        midi_clock_in: p.midi_clock_in.clone(),
        atmos: crate::atmos::to_doc(p),
        show_master_track: p.show_master_track,
        master_smart: p.master_smart.as_ref().map(|l| l.to_doc()),
        movie: p.movie.as_ref().map(crate::movie::MovieRef::to_doc),
        live: crate::live::doc::settings_to_doc(&p.live),
        groove_templates: crate::flex_doc::grooves_to_doc(&p.groove_templates),
        header_hidden: p
            .header_hidden
            .iter()
            .map(|h| h.name().to_string())
            .collect(),
        sig_changes: p
            .sig_changes
            .iter()
            .map(|c| SigChangeDoc {
                bar: c.bar,
                num: c.num,
                den: c.den,
            })
            .collect(),
        markers: p
            .markers
            .iter()
            .map(|m| MarkerDoc {
                beat: m.beat,
                name: m.name.clone(),
                color: m.color.to_array(),
            })
            .collect(),
        chords: p
            .chords
            .iter()
            .map(|c| ChordDoc {
                beat: c.beat,
                len: c.len,
                root: c.root,
                quality: c.quality.suffix().into(),
                bass: c.bass,
            })
            .collect(),
        arrangement: p
            .arrangement
            .iter()
            .map(|s| SectionDoc {
                start_bar: s.start_bar,
                len_bars: s.len_bars,
                name: s.name.clone(),
                color: s.color.to_array(),
            })
            .collect(),
        ..ProjectDoc::default()
    }
}

/// The document of one region, adding its audio file to `media`.
pub fn region_doc(
    r: &Region,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> RegionDoc {
    RegionDoc {
        name: r.name.clone(),
        start_bar: r.start_bar,
        len_bars: r.len_bars,
        notes: r.notes.iter().map(extras_io::note_to_doc).collect(),
        controls: r
            .controls
            .iter()
            .map(|c| ControlDoc {
                start: c.start,
                num: c.num,
                val: c.val,
                chan: c.chan,
            })
            .collect(),
        takes: r.folder.as_ref().map_or_else(Vec::new, |f| {
            f.takes
                .iter()
                .map(|t| TakeDoc {
                    notes: t.notes.iter().map(extras_io::note_to_doc).collect(),
                    controls: t
                        .controls
                        .iter()
                        .map(|c| ControlDoc {
                            start: c.start,
                            num: c.num,
                            val: c.val,
                            chan: c.chan,
                        })
                        .collect(),
                    audio: t
                        .audio
                        .as_ref()
                        .map(|a| extras_io::media_of(&a.file.path, media, by_source)),
                })
                .collect()
        }),
        comp: r.folder.as_ref().map_or_else(Vec::new, |f| {
            f.comp
                .iter()
                .map(|s| CompDoc {
                    start: s.start,
                    end: s.end,
                    take: s.take as u32,
                })
                .collect()
        }),
        // A Flex edit is saved as the recording plus the edit, never the sound
        // made from it.
        // An Aria region's sound is made from its notes and words, so only those
        // are saved.
        audio: r.audio.as_ref().filter(|_| r.aria.is_none()).map(|a| {
            // A loop that follows the project is saved as the loop itself.
            let file = a
                .flex
                .as_ref()
                .map_or(crate::loops::link::saved(a).0, |f| &f.original);
            extras_io::media_of(&file.path, media, by_source)
        }),
        flex: r
            .audio
            .as_ref()
            .and_then(|a| a.flex.as_ref())
            .map(crate::flex_doc::to_doc),
        aria: r.aria.as_ref().map(aria_to_doc),
        automation: r.auto.to_doc(),
        audio_start: r
            .audio
            .as_ref()
            .map_or(0, |a| crate::loops::link::saved(a).1),
        audio_frames: r
            .audio
            .as_ref()
            .and_then(|a| crate::loops::link::saved(a).2),
        apple_loop: crate::loops::doc::to_doc(r),
        mute: r.params.mute,
        quantize: r.params.quantize,
        transpose: r.params.transpose,
        velocity: r.params.velocity,
        gain_db: r.params.gain_db,
        fade_in: r.params.fade_in,
        fade_out: r.params.fade_out,
        fade_curve: curve_name(r.params.fade_curve).into(),
        reverse: r.params.reverse,
        crossfade: r.params.crossfade,

        color: r.params.color.map(Rgb::to_array),

        loop_beats: r.params.loop_beats,
        midi_params: r.params.midi.to_doc(),

        pattern: match r.generated.as_ref().map(|g| &g.source) {
            Some(Generator::Pattern(p)) => Some(pattern_to_doc(p)),
            _ => None,
        },
        drummer: match r.generated.as_ref().map(|g| &g.source) {
            Some(Generator::Drummer(d)) => Some(drummer_to_doc(d)),
            _ => None,
        },
        extra: extras_io::region_to_doc(&r.extra, media, by_source),
    }
}

pub(super) fn aria_to_doc(a: &crate::aria_voice::AriaPart) -> prowave_project::AriaDoc {
    prowave_project::AriaDoc {
        lyrics: a.lyrics.clone(),
        female: a.voice.female,
        child: a.voice.child,
        vibrato_depth: a.voice.vibrato_depth,
        vibrato_rate: a.voice.vibrato_rate,
        breathiness: a.voice.breathiness,
        brightness: a.voice.brightness,
        ring: a.voice.ring,
    }
}

pub(super) fn curve_name(c: FadeCurve) -> &'static str {
    match c {
        FadeCurve::Linear => "linear",
        FadeCurve::EqualPower => "equal_power",
        FadeCurve::SCurve => "s_curve",
    }
}

/// How a SMPTE frame rate is written in the project file.
pub fn smpte_rate_name(r: SmpteRate) -> &'static str {
    match r {
        SmpteRate::Fps24 => "24",
        SmpteRate::Fps25 => "25",
        SmpteRate::Fps29_97NonDrop => "29.97",
        SmpteRate::Fps29_97Drop => "29.97df",
        SmpteRate::Fps30 => "30",
    }
}
