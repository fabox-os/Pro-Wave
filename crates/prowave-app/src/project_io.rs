//! Converts the app's project model to and from the `.prowave` document (`prowave-project`).
//!
//! Audio regions point at files on disk; saving copies each distinct file into the archive
//! (`media/…`) and loading extracts them into a per-project folder under the temp directory,
//! where the disk-streaming engine reads them.
use crate::arrangement::{Section, MAX_SECTIONS};
use crate::chords::{Chord, Quality, MAX_CHORDS};
use crate::import::audio_region;
use crate::library::CATEGORIES;
use crate::model::{
    CompSegment, Control, Generated, Generator, HeaderPart, Marker, Note, Project, Region,
    RegionParams, SendSlot, SigChange, Take, TakeFolder, TempoPoint, Track, TrackKind, TrackParams,
    DEFAULT_CLICK_DB, MAX_COUNT_IN_BARS, MAX_REGION_GAIN, MAX_TUNING_HZ, MIN_CLICK_DB,
    MIN_REGION_GAIN, MIN_TUNING_HZ,
};
use crate::pattern::{
    Direction, DrumStyle, DrummerParams, PatternParams, PatternRow, StepRate, MAX_ROWS, MAX_STEPS,
};
use egui::Color32;
use prowave_engine::InputSource;
use prowave_engine::{AudioFile, FadeCurve, SmpteRate};
use prowave_project::{
    media_path, ChordDoc, CompDoc, ControlDoc, DrummerDoc, MarkerDoc, MediaFile, MidiFxDoc,
    NoteDoc, PatternDoc, PatternRowDoc, ProjectDoc, RegionDoc, SectionDoc, SigChangeDoc, TakeDoc,
    TempoChangeDoc, TrackDoc, TrackKindDoc,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn kind_to_doc(k: TrackKind) -> TrackKindDoc {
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

fn kind_from_doc(k: TrackKindDoc) -> TrackKind {
    match k {
        TrackKindDoc::Instrument => TrackKind::Instrument,
        TrackKindDoc::Audio => TrackKind::Audio,
        TrackKindDoc::Drummer => TrackKind::Drummer,
        TrackKindDoc::Bus => TrackKind::Bus,
        TrackKindDoc::Output => TrackKind::Output,
        TrackKindDoc::Aux => TrackKind::Aux,
        TrackKindDoc::Folder => TrackKind::Folder,
        TrackKindDoc::Vca => TrackKind::Vca,
        TrackKindDoc::ExternalMidi => TrackKind::ExternalMidi,
        TrackKindDoc::Aria => TrackKind::Aria,
    }
}

/// Names the model keeps as `&'static str` (plug-ins, categories, keys). Known names map to
/// the built-in static strings; anything else (from a hand-edited file) is leaked once per
/// distinct name for the whole session, so reopening files never leaks more.
fn intern(s: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static OTHERS: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    if let Some(k) = builtin_name(s) {
        return k;
    }
    let mut others = match OTHERS.get_or_init(Default::default).lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(k) = others.get(s) {
        return k;
    }
    let k: &'static str = Box::leak(s.to_string().into_boxed_str());
    others.insert(k);
    k
}

pub(crate) fn builtin_name(s: &str) -> Option<&'static str> {
    if let Some((k, _)) = crate::score::KEYS.iter().find(|(k, _)| *k == s) {
        return Some(k);
    }
    const EXTRA: &[&str] = &[
        "E-Piano",
        "Sampler",
        "Alchemy",
        "Drum Kit",
        "Drum Machine",
        "Tape Delay",
        "Channel EQ",
        "Compressor",
        "Chorus",
        "Space D",
        "MultiMeter",
        "Cmaj",
        "Cmin",
        "Amin",
        "Gmaj",
        "Dmaj",
        "Fmaj",
        "Emin",
    ];
    if let Some(k) = EXTRA.iter().find(|k| **k == s) {
        return Some(k);
    }
    for c in CATEGORIES {
        if c.name == s {
            return Some(c.name);
        }
        if let Some(fx) = c.fx.iter().find(|f| **f == s) {
            return Some(fx);
        }
    }
    None
}

/// Logic's longest project: 9999 bars.
const MAX_BARS: f32 = 9999.0;
/// Longest note / latest note start inside a region, in beats.
const MAX_BEATS: f32 = MAX_BARS * 99.0 * 4.0;

/// Values read from a file are untrusted: keep them in the ranges the editors and the engine
/// assume (a zero-length region or a 0 signature divides by zero, a pitch above 127 overflows
/// note arithmetic, a reversed key limit panics in `clamp`).
fn finite_in(x: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        default
    }
}

fn ordered(range: (u8, u8), min: u8) -> (u8, u8) {
    let (a, b) = (range.0.clamp(min, 127), range.1.clamp(min, 127));
    (a.min(b), a.max(b))
}

fn signature(sig: (u8, u8)) -> (u8, u8) {
    let den = if matches!(sig.1, 1 | 2 | 4 | 8 | 16 | 32 | 64) {
        sig.1
    } else {
        4
    };
    (sig.0.clamp(1, 99), den)
}

/// The effects of a track in a file: the detailed list, else (older files) the names.
fn inserts_from_doc(t: &prowave_project::TrackDoc) -> Vec<crate::model::Insert> {
    if t.fx.is_empty() {
        let names: Vec<&str> = t.inserts.iter().map(String::as_str).collect();
        return crate::model::inserts_from_names(&names);
    }
    inserts_from_fx_docs(&t.fx)
}

/// One effect as a file keeps it: Pro Wave's own with its settings, a LADSPA plug-in with its
/// library and settings, a hosted plug-in with what finds it again and its state.
pub(crate) fn insert_doc(s: &crate::model::Insert) -> prowave_project::InsertDoc {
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

/// Whether a plug-in in a file is a CLAP, VST3 or Audio Unit one (not a LADSPA one).
fn is_hosted_doc(d: &prowave_project::PluginDoc) -> bool {
    !d.format.eq_ignore_ascii_case("ladspa")
}

/// A hosted effect from a file (see [`crate::hosted_plugins::docs::from_doc`]).
fn hosted_from_doc(
    d: &prowave_project::PluginDoc,
    bypass: bool,
    side: u16,
) -> Option<crate::model::Insert> {
    let plugin = crate::hosted_plugins::docs::from_doc(d, false)?;
    let mut insert = crate::model::Insert::new_hosted(plugin);
    insert.side = side.min(prowave_engine::MAX_BUSES as u16);
    insert.bypass = bypass;
    Some(insert)
}

/// The effects of a detailed list in a file (a track's or the master bus's).
pub(crate) fn inserts_from_fx_docs(fx: &[prowave_project::InsertDoc]) -> Vec<crate::model::Insert> {
    fx.iter()
        .map(crate::fx_upgrade::insert)
        .filter_map(|d| {
            let d = &*d;
            if let Some(plugin) = d.plugin.as_ref().filter(|p| is_hosted_doc(p)) {
                return hosted_from_doc(plugin, d.bypass, d.side_chain);
            }
            let kind = prowave_engine::FxKind::from_name(&d.kind)?;
            // A plug-in effect with no plug-in named is no effect at all, and the other way round.
            let plugin = d.plugin.as_ref().and_then(crate::plugins::from_doc);
            if (kind == prowave_engine::FxKind::Plugin) != plugin.is_some() {
                return None;
            }
            let mut params = [0.0; prowave_engine::MAX_FX_PARAMS];
            for (slot, v) in params.iter_mut().zip(&d.params) {
                *slot = *v;
            }
            // Fewer numbers than the effect has: the rest are its defaults.
            for (k, slot) in params.iter_mut().enumerate().skip(d.params.len()) {
                *slot = kind.defaults()[k];
            }
            // Space D of earlier versions was a four-setting reverb (Size, Damping, Width, Mix):
            // it opens as Space Designer with the same balance of dry and reverb.
            if kind == prowave_engine::FxKind::Reverb && d.params.len() <= 4 {
                params = kind.defaults();
                let mix = d.params.get(3).copied().unwrap_or(0.3).clamp(0.0, 1.0);
                let db = |x: f32| 20.0 * x.max(1e-4).log10();
                params[prowave_engine::sd::DRY] = db(1.0 - mix);
                params[prowave_engine::sd::WET] = db(mix);
            }
            Some(crate::model::Insert {
                kind,
                bypass: d.bypass,
                params: kind.clamp_params(params),
                // Only a Space Designer plays an impulse-response file.
                ir_file: d
                    .ir_file
                    .as_deref()
                    .filter(|_| kind == prowave_engine::FxKind::Reverb)
                    .and_then(crate::ir_files::from_doc),
                plugin,
                hosted: 0,
                bank: crate::fx_banks::from_doc(kind, &d.bank),
                side: 0,
            })
        })
        .take(prowave_engine::MAX_INSERTS)
        .collect()
}

/// The sends of a track in a file: the list, else (older files) the single send.
fn sends_from_doc(t: &prowave_project::TrackDoc) -> Vec<SendSlot> {
    let valid = |bus: u16| {
        (1..=prowave_engine::MAX_BUSES as u16)
            .contains(&bus)
            .then_some(bus)
    };
    let mut sends: Vec<SendSlot> = t
        .sends
        .iter()
        .filter_map(|s| {
            Some(SendSlot {
                bus: Some(valid(s.bus)?),
                level: if s.level.is_finite() {
                    s.level.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                pre: s.pre,
                tap: prowave_engine::SendTap {
                    before_pan: s.post_fader,
                    pan: s.pan,
                }
                .sanitized(),
            })
        })
        .take(crate::model::MAX_SENDS)
        .collect();
    if sends.is_empty() {
        if let Some(bus) = t.send_bus.and_then(valid) {
            sends.push(SendSlot {
                bus: Some(bus),
                level: if t.send_level.is_finite() {
                    t.send_level.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                pre: t.send_pre,
                tap: Default::default(),
            });
        }
    }
    sends
}

/// The automation of a track in a file, with every point made safe.
fn automation_from_doc(t: &prowave_project::TrackDoc) -> crate::model::Automation {
    use crate::model::{AutoMode, AutoTarget, Automation};
    let mut a = Automation {
        trim: t.auto_trim,
        mode: AutoMode::ALL
            .into_iter()
            .find(|m| m.label() == t.auto_mode)
            .unwrap_or_default(),
        ..Automation::default()
    };
    a.volume = points_from_doc(AutoTarget::Volume, &t.auto_volume);
    a.pan = points_from_doc(AutoTarget::Pan, &t.auto_pan);
    for l in t.auto_fx.iter().take(MAX_FX_LANES) {
        // A hosted plug-in has more parameters than Pro Wave's own effects do.
        let hosted =
            t.fx.get(usize::from(l.slot))
                .is_some_and(|d| d.plugin.as_ref().is_some_and(is_hosted_doc));
        let known = usize::from(l.slot) < prowave_engine::MAX_INSERTS
            && (hosted || usize::from(l.param) < prowave_engine::MAX_FX_PARAMS);
        let target = AutoTarget::Fx {
            slot: l.slot,
            param: l.param,
        };
        if known && a.lane(target).is_empty() {
            let points = points_from_doc(target, &l.points);
            if !points.is_empty() {
                a.fx.push(crate::model::FxLane {
                    slot: l.slot,
                    param: l.param,
                    points,
                });
            }
        }
    }
    for l in t.auto_send.iter().take(crate::model::MAX_SENDS) {
        let target = AutoTarget::Send { slot: l.slot };
        if usize::from(l.slot) < crate::model::MAX_SENDS && a.lane(target).is_empty() {
            let points = points_from_doc(target, &l.points);
            if !points.is_empty() {
                a.sends.push(crate::model::SendLane {
                    slot: l.slot,
                    points,
                });
            }
        }
    }
    for l in t
        .auto_instrument
        .iter()
        .take(crate::instrument_automation::MAX_PARAMS)
    {
        let target = AutoTarget::Instrument { param: l.param };
        if t.instrument_plugin.is_some() && a.lane(target).is_empty() {
            let points = points_from_doc(target, &l.points);
            if !points.is_empty() {
                a.instrument.push(crate::model::InstrumentLane {
                    param: l.param,
                    points,
                });
            }
        }
    }
    a
}

/// Most effect lanes of one track a file may have (15 effects, 16 parameters each).
const MAX_FX_LANES: usize = prowave_engine::MAX_INSERTS * prowave_engine::MAX_FX_PARAMS;

/// Points as the file keeps them: [beat, value, curve].
pub(crate) fn points_to_doc(points: &[crate::model::AutoPoint]) -> Vec<prowave_project::PointDoc> {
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

/// The points of a lane from a file: only finite ones, values, bends and handles in range, in
/// order of beat, one at each beat, and no more than a lane keeps.
pub(crate) fn points_from_doc(
    target: crate::model::AutoTarget,
    doc: &[prowave_project::PointDoc],
) -> Vec<crate::model::AutoPoint> {
    let (lo, hi) = crate::model::Automation::range(target);
    let mut v: Vec<crate::model::AutoPoint> = doc
        .iter()
        .filter_map(|p| {
            let (&beat, &value) = (p.first()?, p.get(1)?);
            if !(beat.is_finite() && beat >= 0.0 && value.is_finite()) {
                return None;
            }
            let curve = p.get(2).copied().unwrap_or(0.0) as f32;
            let handles = match p.get(3..7) {
                Some(&[x1, y1, x2, y2]) => Some(
                    prowave_engine::Handles {
                        x1: x1 as f32,
                        y1: y1 as f32,
                        x2: x2 as f32,
                        y2: y2 as f32,
                    }
                    .sanitized(),
                ),
                _ => None,
            };
            Some(crate::model::AutoPoint {
                beat,
                value: (value as f32).clamp(lo, hi),
                curve: if curve.is_finite() {
                    curve.clamp(-1.0, 1.0)
                } else {
                    0.0
                },
                handles,
            })
        })
        .collect();
    v.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    v.dedup_by(|b, a| (a.beat - b.beat).abs() < 1e-9);
    v.truncate(crate::model::Automation::MAX_POINTS);
    v
}

fn smart_layout(doc: &prowave_project::SmartDoc) -> Box<crate::smart_layout::Layout> {
    Box::new(crate::smart_layout::Layout::from_doc(doc))
}

/// The document for `p` plus the media files to embed (each distinct audio file once).
pub fn to_doc(p: &Project) -> (ProjectDoc, Vec<MediaFile>) {
    let mut media: Vec<MediaFile> = Vec::new();
    let mut by_source: HashMap<PathBuf, String> = HashMap::new();
    let mut doc = doc_of(p, &mut media, &mut by_source);
    // The alternatives share the media files.
    doc.alternatives = p
        .alternatives
        .slots
        .iter()
        .map(|slot| prowave_project::AlternativeDoc {
            name: slot.name.clone(),
            doc: slot.stored.as_ref().map(|other| {
                let mut kept = doc_of(other, &mut media, &mut by_source);
                kept.name = p.name.clone();
                Box::new(kept)
            }),
        })
        .collect();
    crate::project_assets::embed(&mut doc, &mut media, &media_root());
    (doc, media)
}

/// One track's strip as a file keeps it (for a Library patch); audio regions are left out.
pub(crate) fn track_doc(t: &crate::model::Track) -> TrackDoc {
    let mut p = Project::empty();
    let mut strip = t.clone();
    strip.regions.clear();
    p.tracks = vec![strip];
    let doc = doc_of(&p, &mut Vec::new(), &mut HashMap::new());
    doc.tracks.into_iter().next().unwrap_or_default()
}

/// The document of one alternative, adding its audio files to `media`.
fn doc_of(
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
            color: [t.color.r(), t.color.g(), t.color.b()],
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
            drums: t.drums.as_ref().map(crate::instruments::docs::drums_doc),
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
        })
        .collect();
    ProjectDoc {
        page_setup: p.page.to_doc(),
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
                color: [m.color.r(), m.color.g(), m.color.b()],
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
                color: [s.color.r(), s.color.g(), s.color.b()],
            })
            .collect(),
        ..ProjectDoc::default()
    }
}

/// The document of one region, adding its audio file to `media`.
pub(crate) fn region_doc(
    r: &Region,
    media: &mut Vec<MediaFile>,
    by_source: &mut HashMap<PathBuf, String>,
) -> RegionDoc {
    RegionDoc {
        name: r.name.clone(),
        start_bar: r.start_bar,
        len_bars: r.len_bars,
        notes: r
            .notes
            .iter()
            .map(|n| NoteDoc {
                start: n.start,
                len: n.len,
                pitch: n.pitch,
                vel: n.vel,
                art: n.art,
                chan: n.chan,
            })
            .collect(),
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
                    notes: t
                        .notes
                        .iter()
                        .map(|n| NoteDoc {
                            start: n.start,
                            len: n.len,
                            pitch: n.pitch,
                            vel: n.vel,
                            art: n.art,
                            chan: n.chan,
                        })
                        .collect(),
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
                    audio: t.audio.as_ref().map(|a| {
                        by_source
                            .entry(a.file.path.clone())
                            .or_insert_with(|| {
                                let zip_path = media_path(media.len(), &a.file.path);
                                media.push(MediaFile {
                                    zip_path: zip_path.clone(),
                                    source: a.file.path.clone(),
                                });
                                zip_path
                            })
                            .clone()
                    }),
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
            by_source
                .entry(file.path.clone())
                .or_insert_with(|| {
                    let zip_path = media_path(media.len(), &file.path);
                    media.push(MediaFile {
                        zip_path: zip_path.clone(),
                        source: file.path.clone(),
                    });
                    zip_path
                })
                .clone()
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

        color: r.params.color.map(|c| [c.r(), c.g(), c.b()]),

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
    }
}

/// Builds a project from `doc`; audio regions open their files from `media_dir`. Regions whose
/// file is missing or unreadable are dropped and reported in the returned warnings.
/// The take folder of a region document, if it has a sensible one: two or more takes and a
/// comp of ordered stretches that point at them.
fn folder_from_doc(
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
            notes: t
                .notes
                .iter()
                .map(|n| Note {
                    start: finite_in(n.start, 0.0, MAX_BEATS, 0.0),
                    len: finite_in(n.len, 1.0 / 960.0, MAX_BEATS, 0.25),
                    pitch: n.pitch.min(127),
                    vel: n.vel.clamp(1, 127),
                    art: n.art.min(prowave_midi::MAX_ARTICULATION),
                    chan: n.chan.min(15),
                })
                .collect(),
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

fn aria_to_doc(a: &crate::aria_voice::AriaPart) -> prowave_project::AriaDoc {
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

/// An Aria region from its file: the words cut to a sane length, the voice put into range, and
/// its sound not made yet (it is made when the project opens).
fn aria_from_doc(d: &prowave_project::AriaDoc) -> crate::aria_voice::AriaPart {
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

pub fn from_doc(doc: &ProjectDoc, media_dir: &Path, ctx: &egui::Context) -> (Project, Vec<String>) {
    from_doc_by(doc, &|zip_path| media_dir.join(zip_path), ctx)
}

/// [`from_doc`] with `resolve` telling where each of the document's media paths (`media/…`) is on
/// disk: the recovery copies keep their audio where it is instead of in a folder of its own.
pub fn from_doc_by(
    doc: &ProjectDoc,
    resolve: &dyn Fn(&str) -> PathBuf,
    ctx: &egui::Context,
) -> (Project, Vec<String>) {
    // Consolidated assets are inside the project file.
    let doc = &crate::project_assets::resolve(doc, resolve);
    let (mut p, mut warnings) = project_of(doc, resolve, ctx);
    crate::loops::shift_notes(&mut p);
    let slots = doc
        .alternatives
        .iter()
        .take(crate::alternatives::MAX_ALTERNATIVES)
        .map(|a| crate::alternatives::Slot {
            name: a.name.chars().take(100).collect(),
            stored: a.doc.as_ref().map(|d| {
                // An alternative's own list is ignored: there is one list.
                let (mut other, missing) = project_of(d, resolve, ctx);
                crate::loops::shift_notes(&mut other);
                other.name.clone_from(&p.name);
                warnings.extend(missing);
                std::sync::Arc::new(other)
            }),
        })
        .collect();
    p.alternatives = crate::alternatives::Alternatives::from_slots(slots);
    let mut seen = std::collections::HashSet::new();
    warnings.retain(|w| seen.insert(w.clone()));
    (p, warnings)
}

/// The region a document describes; `None` (with a warning) when its audio cannot be opened.
fn region_of(
    r: &RegionDoc,
    resolve: &dyn Fn(&str) -> PathBuf,
    ctx: &egui::Context,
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
            let mut a = audio_region(f.clone(), ctx);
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
            Ok(f) => Some(audio_region(f, ctx)),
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
        notes: r
            .notes
            .iter()
            .map(|n| Note {
                start: finite_in(n.start, 0.0, MAX_BEATS, 0.0),
                len: finite_in(n.len, 1.0 / 960.0, MAX_BEATS, 0.25),
                pitch: n.pitch.min(127),
                vel: n.vel.clamp(1, 127),
                art: n.art.min(prowave_midi::MAX_ARTICULATION),
                chan: n.chan.min(15),
            })
            .collect(),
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

            color: r
                .color
                .map(|[red, green, blue]| Color32::from_rgb(red, green, blue)),

            loop_beats: finite_in(r.loop_beats, 0.0, MAX_LOOP_BEATS, 0.0),
            midi: crate::region_midi::MidiParams::from_doc(r.midi_params.as_ref()),
            ..RegionParams::default()
        },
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
fn project_of(
    doc: &ProjectDoc,
    resolve: &dyn Fn(&str) -> PathBuf,
    ctx: &egui::Context,
) -> (Project, Vec<String>) {
    let mut warnings = Vec::new();
    let mut opened: HashMap<String, Option<AudioFile>> = HashMap::new();
    let mut tracks = Vec::new();
    for t in &doc.tracks {
        let t = &*crate::fx_upgrade::track(t);
        let mut regions = Vec::new();
        for r in &t.regions {
            if let Some(region) = region_of(r, resolve, ctx, &mut opened, &mut warnings) {
                regions.push(region);
            }
        }
        let live = crate::live::doc::cells_of(&t.live, |r| {
            region_of(r, resolve, ctx, &mut opened, &mut warnings)
        });
        tracks.push(Track {
            name: t.name.clone(),
            kind: kind_from_doc(t.kind),
            color: Color32::from_rgb(t.color[0], t.color[1], t.color[2]),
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
            drums: t.drums.as_ref().map(crate::instruments::docs::drums_of),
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
            // Only an Aux strip with a bus of its own can be the parent of a Summing Stack.
            summing_stack: t.summing_stack
                && t.kind == TrackKindDoc::Aux
                && (1..=prowave_engine::MAX_BUSES).contains(&usize::from(t.aux_bus)),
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
            color: Color32::from_rgb(m.color[0], m.color[1], m.color[2]),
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
            color: Color32::from_rgb(s.color[0], s.color[1], s.color[2]),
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
    p.notes = doc
        .notes
        .chars()
        .take(crate::side_panes::MAX_NOTES)
        .collect();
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
    p.tracks = tracks;
    // A hand-edited file cannot nest tracks deeper than the folders above them allow.
    p.normalize_nesting();
    p.playing = false;
    p.recording = false;
    // The notes of Pattern and Drummer regions are the ones the file holds.
    p.stamp_generated();
    (p, warnings)
}

/// Longest fade a file may ask for, in beats.
const MAX_FADE: f32 = 4096.0;

fn curve_name(c: FadeCurve) -> &'static str {
    match c {
        FadeCurve::Linear => "linear",
        FadeCurve::EqualPower => "equal_power",
        FadeCurve::SCurve => "s_curve",
    }
}

fn curve_from_name(name: &str) -> FadeCurve {
    match name {
        "linear" => FadeCurve::Linear,
        "s_curve" => FadeCurve::SCurve,
        _ => FadeCurve::EqualPower,
    }
}

fn pattern_to_doc(p: &PatternParams) -> PatternDoc {
    PatternDoc {
        steps: p.steps,
        rate: p.rate.name().into(),
        swing: p.swing,
        gate: p.gate,
        rows: p
            .rows
            .iter()
            .map(|r| PatternRowDoc {
                pitch: r.pitch,
                // Trailing steps that are as a new step is are not written.
                steps: trimmed(&r.steps, 0),
                chance: trimmed(&r.chance, 100),
                tie: trimmed(&r.tie, false),
                repeat: trimmed(&r.repeat, 1),
            })
            .collect(),
        direction: p.direction.name().into(),
        seed: p.seed,
    }
}

/// `list` without the values at its end that are `default`.
fn trimmed<T: PartialEq + Copy>(list: &[T], default: T) -> Vec<T> {
    let end = list
        .iter()
        .rposition(|v| *v != default)
        .map_or(0, |i| i + 1);
    list[..end].to_vec()
}

fn drummer_to_doc(d: &DrummerParams) -> DrummerDoc {
    DrummerDoc {
        style: d.style.name().into(),
        complexity: d.complexity,
        loudness: d.loudness,
        swing: d.swing,
        fills: d.fills,
        parts: d.parts,
        seed: d.seed,
        drummer: d.drummer,
        follow: d.follow.clone(),
    }
}

/// The settings a region document holds for a Pattern or Drummer region, repaired. The key of
/// the notes is set once the whole project is built (`Project::stamp_generated`).
fn generated_from_doc(r: &RegionDoc) -> Option<Generated> {
    if let Some(d) = &r.pattern {
        let mut p = PatternParams {
            steps: d.steps,
            rate: StepRate::from_name(&d.rate),
            swing: d.swing,
            gate: d.gate,
            rows: d
                .rows
                .iter()
                .take(MAX_ROWS)
                .map(|row| PatternRow {
                    pitch: row.pitch,
                    steps: row.steps.iter().copied().take(MAX_STEPS).collect(),
                    chance: row.chance.iter().copied().take(MAX_STEPS).collect(),
                    tie: row.tie.iter().copied().take(MAX_STEPS).collect(),
                    repeat: row.repeat.iter().copied().take(MAX_STEPS).collect(),
                })
                .collect(),
            direction: Direction::from_name(&d.direction),
            seed: d.seed,
        };
        p.tidy();
        return Some(Generated::new(Generator::Pattern(p)));
    }
    r.drummer.as_ref().map(|d| {
        let mut p = DrummerParams {
            style: DrumStyle::from_name(&d.style),
            complexity: d.complexity,
            loudness: d.loudness,
            swing: d.swing,
            fills: d.fills,
            parts: d.parts,
            seed: d.seed,
            drummer: d.drummer,
            follow: d.follow.clone(),
        };
        p.tidy();
        Generated::new(Generator::Drummer(p))
    })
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

fn smpte_rate_from_name(name: &str) -> SmpteRate {
    SmpteRate::ALL
        .into_iter()
        .find(|r| smpte_rate_name(*r) == name)
        .unwrap_or(SmpteRate::Fps25)
}

/// A start time that exists at `rate`: hours under 24, minutes and seconds under 60, frames
/// under the rate's count, and no frame label that drop frame skips.
pub fn valid_smpte_start(start: [u8; 4], rate: SmpteRate) -> [u8; 4] {
    let [h, m, s, f] = start;
    let (h, m, s) = (h.min(23), m.min(59), s.min(59));
    let mut f = f.min(rate.nominal_fps() as u8 - 1);
    if rate.is_drop_frame() && s == 0 && m % 10 != 0 && f < 2 {
        f = 2;
    }
    [h, m, s, f]
}

/// A MIDI port name as stored: not too long, and not empty.
/// The SoundFont a saved track plays: its file path (empty means none) and the preset.
fn soundfont_of(t: &TrackDoc) -> Option<crate::model::SoundFontUse> {
    let path = t.soundfont.as_deref().filter(|p| !p.trim().is_empty())?;
    Some(crate::model::SoundFontUse {
        path: path.to_string(),
        bank: t.soundfont_bank.min(128),
        program: t.soundfont_program.min(127),
    })
}

/// The Electric Piano a saved track plays: its dials, put into range (missing ones start at
/// their defaults).
/// The longest loop a region takes from a project file, in quarter notes (1024 bars of 4/4).
const MAX_LOOP_BEATS: f32 = 4096.0;

fn epiano_of(t: &TrackDoc) -> Option<crate::model::EPianoUse> {
    let saved = t.epiano.as_ref()?;
    let mut params = prowave_engine::epiano::defaults();
    for (slot, v) in params.iter_mut().zip(saved) {
        *slot = *v;
    }
    Some(crate::model::EPianoUse {
        params: prowave_engine::epiano::clamp(params),
    })
}

fn port_name(name: &Option<String>) -> Option<String> {
    name.as_ref()
        .map(|n| n.chars().take(128).collect::<String>())
        .filter(|n| !n.is_empty())
}

/// Root of all extracted project media.
pub fn media_root() -> PathBuf {
    crate::host::temp_dir().join("prowave-media")
}

/// Where this session's audio recordings go until the project is saved.
pub fn recordings_dir() -> PathBuf {
    session_media_dir().join("recordings")
}

/// Where File > Bounce > Regions in Place… writes its audio until the project is saved.
pub fn bounces_dir() -> PathBuf {
    session_media_dir().join("bounces")
}

/// A track's input from a project file, which can hold any number. A bus outside the mix is no
/// bus, and then the device channel is used (as in a file from before bus inputs).
fn input_source(channel: u16, stereo: bool, bus: u16, none: bool) -> InputSource {
    if (1..=prowave_engine::MAX_BUSES as u16).contains(&bus) {
        return InputSource::Bus(bus);
    }
    if none {
        return InputSource::None;
    }
    let channel = channel.min(prowave_engine::MAX_INPUT_CHANNELS as u16 - 2);
    if stereo {
        InputSource::Stereo(channel)
    } else {
        InputSource::Mono(channel)
    }
}

/// This process's media folder (`<temp>/prowave-media/<pid>`), removed on exit.
pub fn session_media_dir() -> PathBuf {
    media_root().join(crate::host::process_id().to_string())
}

/// Folder the media of an opened project is extracted to (unique per open).
pub fn media_dir_for(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    session_media_dir().join(format!("{stem}-{n}"))
}

/// On exit (after the engine has closed its files): delete the media this session extracted.
pub fn remove_session_media() {
    let dir = session_media_dir();
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            tracing::warn!("cannot remove {}: {e}", dir.display());
        }
    }
}

/// On launch: delete media left by sessions that crashed more than `max_age` ago, except the
/// folders in `keep` (the audio of recovery copies, see `tidemark`).
pub fn remove_stale_media(max_age: std::time::Duration, keep: &[PathBuf]) {
    let Ok(entries) = std::fs::read_dir(media_root()) else {
        return;
    };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > max_age);
        if old && e.path() != session_media_dir() && !keep.contains(&e.path()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Saves `p` to `path` (adds the `.prowave` extension if missing). Returns the final path.
pub fn save_project(p: &Project, path: &Path) -> Result<PathBuf, prowave_project::ProjectError> {
    let mut path = path.to_path_buf();
    if path.extension().and_then(|e| e.to_str()) != Some(prowave_project::EXTENSION) {
        path.set_extension(prowave_project::EXTENSION);
    }
    let (doc, media) = to_doc(p);
    prowave_project::save(&path, &doc, &media)?;
    Ok(path)
}

/// Opens a project file; returns the project and warnings about media that could not be read.
pub fn open_project(
    path: &Path,
    ctx: &egui::Context,
) -> Result<(Project, Vec<String>), prowave_project::ProjectError> {
    let media_dir = media_dir_for(path);
    let doc = prowave_project::load(path, &media_dir)?;
    let (mut p, warnings) = from_doc(&doc, &media_dir, ctx);
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        p.name = stem.to_string();
    }
    Ok((p, warnings))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// 0.5 s, mono, 16-bit, 44.1 kHz silence.
    pub(crate) fn write_wav(path: &Path) {
        let n = 22_050u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&88_200u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        b.resize(b.len() + (n * 2) as usize, 0);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn midi_outputs_are_saved_and_a_bad_file_is_repaired() {
        let mut p = Project::demo();
        p.midi_clock_out = Some("Clock Box".into());
        p.tracks[0].midi_program = Some(40);
        p.tracks[0].midi_bank = Some(3);
        let (doc, _) = to_doc(&p);
        assert_eq!(doc.midi_clock_out.as_deref(), Some("Clock Box"));
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
        assert_eq!(
            (r.tracks[0].midi_program, r.tracks[0].midi_bank),
            (Some(127), Some(16383))
        );
        assert_eq!(r.midi_clock_out, None, "an empty port name is no port");
        p.midi_clock_in = Some("Clock Source".into());
        let (doc2, _) = to_doc(&p);
        let (q2, _) = from_doc(&doc2, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (r, _) = from_doc(&odd, Path::new("."), &egui::Context::default());
        assert_eq!(r.tracks[0].icon, None);
        assert_eq!(r.header_hidden, vec![HeaderPart::Volume]);
        assert!(!r.show_master_track);
        let (old, _) = from_doc(
            &ProjectDoc::default(),
            Path::new("."),
            &egui::Context::default(),
        );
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.master_inserts, p.master_inserts);
        // They count as a change to save.
        assert_ne!(
            crate::file_commands::content(&p),
            crate::file_commands::content(&Project::empty())
        );
        // A file from before has none.
        let (old, _) = from_doc(
            &ProjectDoc::default(),
            Path::new("."),
            &egui::Context::default(),
        );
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
            &egui::Context::default(),
        );
        assert_eq!(old.click_volume_db, DEFAULT_CLICK_DB);
        assert!(old.click_accent);
        assert_eq!((old.count_in_bars, old.tuning_hz), (1, 440.0));

        // Hand-edited values are held in range; not-a-number falls back.
        let mut bad = doc.clone();
        bad.click_volume_db = Some(f32::NAN);
        bad.tuning_hz = Some(9000.0);
        bad.count_in_bars = 200;
        let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
        assert_eq!(r.click_volume_db, DEFAULT_CLICK_DB);
        assert_eq!(r.tuning_hz, MAX_TUNING_HZ);
        assert_eq!(r.count_in_bars, MAX_COUNT_IN_BARS);
        bad.click_volume_db = Some(50.0);
        bad.tuning_hz = Some(f32::INFINITY);
        let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[1].kind, TrackKind::Vca);
        assert_eq!(q.tracks[0].vca, Some(1));
        assert_eq!(q.tracks[1].volume_db, -4.0);
        // Pointing at a track that is not a VCA, at itself, at nothing, or a VCA at a VCA.
        let mut bad = doc.clone();
        bad.tracks[0].vca = Some(2);
        bad.tracks[2].vca = Some(2);
        bad.tracks[1].vca = Some(1);
        let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
        assert!(r.tracks.iter().all(|t| t.vca.is_none()));
        bad.tracks[0].vca = Some(99);
        let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
            let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[0].input, InputSource::Mono(3));
        assert_eq!(q.tracks[1].input, InputSource::Stereo(2));
        // A damaged or hand-edited file cannot ask for a channel that cannot exist.
        doc.tracks[1].input = u16::MAX;
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[0].epiano, Some(EPianoUse { params: dials }));
        // Too few numbers: the rest start at their defaults. Wild ones are clamped.
        doc.tracks[0].epiano = Some(vec![9.0, f32::NAN]);
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        let e = r.tracks[0].epiano.expect("a piano");
        assert_eq!(e.params[0], 1.0);
        assert_eq!(e.params[1], prowave_engine::epiano::DIALS[1].default);
        assert_eq!(e.params[2], prowave_engine::epiano::DIALS[2].default);
        // A project without one has none.
        doc.tracks[0].epiano = None;
        let (n, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[0].inserts[0].ir_file, Some(file));
        assert_eq!(
            q.master_inserts[0].ir_file,
            Some(file),
            "the Stereo Out keeps it too"
        );
        // A file named on another effect, or an empty path, is dropped.
        doc.tracks[0].fx[1].ir_file = Some("/irs/cathedral.wav".into());
        doc.tracks[0].fx[0].ir_file = Some("  ".into());
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(r.tracks[0].inserts[0].ir_file, None);
        assert_eq!(r.tracks[0].inserts[1].ir_file, None);
        // An old project has none.
        doc.tracks[0].fx[0].ir_file = None;
        let (o, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
                art: 0,
                chan: 0,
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
        });
        let (doc, _) = to_doc(&p);
        assert_eq!(doc.tracks[ti].kind, prowave_project::TrackKindDoc::Aria);
        assert_eq!(
            doc.tracks[ti].regions[0].audio, None,
            "the sound is not saved"
        );
        let (q, warnings) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (w, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[0].inserts[0].plugin, Some(id));
        assert_eq!(q.tracks[0].inserts[0].params[0], 0.75);
        assert_eq!(q.tracks[0].inserts[1].plugin, None);
        // A "Plug-in" with no plug-in named, or a plug-in named on another effect, is dropped.
        doc.tracks[0].fx[0].plugin = None;
        doc.tracks[0].fx[1].plugin = to_doc(&p).0.tracks[0].fx[0].plugin.clone();
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(r.tracks[0].soundfont, None);
        doc.tracks[0].soundfont = Some("/sf/GM.sf2".into());
        doc.tracks[0].soundfont_program = 200;
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (r, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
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
        let (p, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (p, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (back, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
            seed: 3,
            rows: (0..40)
                .map(|_| prowave_project::PatternRowDoc {
                    pitch: 200,
                    steps: vec![255; 500],
                    chance: vec![255; 500],
                    tie: vec![true; 500],
                    repeat: vec![0; 500],
                })
                .collect(),
        });
        bad.tracks[drums].regions[d].drummer = Some(prowave_project::DrummerDoc {
            style: "polka".into(),
            complexity: 255,
            parts: 255,
            ..Default::default()
        });
        let (fixed, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
        match fixed.tracks[drums].regions[q]
            .generated
            .as_ref()
            .map(|g| &g.source)
        {
            Some(Generator::Pattern(x)) => {
                assert_eq!((x.steps, x.rows.len()), (64, 16));
                assert_eq!(x.rate, StepRate::Sixteenth);
                assert!(x.rows.iter().all(|r| r.pitch == 127 && r.steps.len() == 64));
                assert!(x.rows.iter().all(
                    |r| r.chance.iter().all(|c| *c == 100) && r.repeat.iter().all(|c| *c == 1)
                ));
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.tracks[0].midi_fx, p.tracks[0].midi_fx);
        assert!(q.tracks[1].midi_fx.is_empty(), "older files have none");
        doc.tracks[0].midi_fx.insert(
            1,
            prowave_project::MidiFxDoc {
                kind: "from the future".into(),
                ..Default::default()
            },
        );
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&bad, Path::new("."), &egui::Context::default());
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
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        let wav = dir.path().join("take.wav");
        write_wav(&wav);
        crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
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
        let (q, warnings) = open_project(&path, &ctx).unwrap();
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
        let ctx = egui::Context::default();
        let mut p = Project::empty();
        let wav = dir.path().join("take.wav");
        write_wav(&wav);
        crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
        let t = p.tracks.len() - 1;
        {
            let a = p.tracks[t].regions[0].audio.as_mut().unwrap();
            a.start_frame = 1_000;
            a.len_frames = Some(2_000);
        }
        let path = save_project(&p, &dir.path().join("split")).unwrap();
        let (q, warnings) = open_project(&path, &ctx).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let a = q.tracks[t].regions[0].audio.as_ref().unwrap();
        assert_eq!((a.start_frame, a.len_frames), (1_000, Some(2_000)));
    }

    #[test]
    fn effects_sends_and_automation_are_saved_and_damaged_ones_are_tamed() {
        use crate::model::{AutoMode, AutoTarget, Insert};
        use prowave_engine::FxKind;
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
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
        let (q, warnings) = open_project(&path, &ctx).unwrap();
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
        let old = from_doc(&doc, dir.path(), &ctx).0;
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
        let old = from_doc(&doc, dir.path(), &ctx).0;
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
        let q = from_doc(&doc, dir.path(), &ctx).0;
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
        let ctx = egui::Context::default();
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
        crate::import::import_audio(&mut p, &wav, &ctx).unwrap();
        // The same file used twice is embedded once.
        let dup = p.tracks.last().unwrap().regions[0].clone();
        p.tracks.last_mut().unwrap().regions.push(Region {
            start_bar: 9.0,
            ..dup
        });

        let file = save_project(&p, &dir.path().join("song")).unwrap();
        assert_eq!(file.extension().unwrap(), "prowave");
        assert_eq!(to_doc(&p).1.len(), 1);

        let (q, warnings) = open_project(&file, &ctx).unwrap();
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
        for ((kind, (indent, folded)), name) in
            kinds.into_iter().zip(extra).zip(["Stack", "In", "Rev"])
        {
            let mut t = Track::new(name, kind);
            (t.indent, t.folded) = (indent, folded);
            p.tracks.push(t);
        }
        let first_new = p.tracks.len() - 3;
        let (doc, _) = to_doc(&p);
        let (back, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (p, warnings) = from_doc(&doc, dir.path(), &egui::Context::default());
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
                        notes: vec![NoteDoc {
                            start: -4.0,
                            len: 0.0,
                            pitch: 255,
                            vel: 0,
                            art: 0,
                            chan: 0,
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
        let (p, warnings) = from_doc(&doc, &media, &egui::Context::default());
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
        let note = |start: f32, pitch: u8| Note {
            start,
            len: 0.5,
            pitch,
            vel: 90,
            art: 0,
            chan: 0,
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(q.notes, p.notes);
        assert_eq!(q.tracks[0].output, 2);
        doc.tracks[0].output = 2000;
        doc.notes = "x".repeat(crate::side_panes::MAX_NOTES + 10);
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(r.tracks[0].output, 0, "no such bus");
        assert_eq!(r.notes.len(), crate::side_panes::MAX_NOTES);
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
            let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
            let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
            assert_eq!(r.tracks[0].sampler, None, "{bad:?}");
        }
        doc.tracks[0].sampler = None;
        let (n, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        assert_eq!(n.tracks[0].sampler, None);
    }

    #[test]
    fn a_drum_machine_is_saved_pad_by_pad_and_odd_saves_are_put_right() {
        use crate::drum_kit::DrumsUse;
        use prowave_engine::drum_machine::PadKind;
        let mut kit = DrumsUse::new();
        kit.pads[1].settings = PadKind::Sample.settings();
        kit.pads[1].settings.tune = -3.0;
        kit.pads[1].sample = Some("/kits/snap.wav".into());
        kit.pads[6].settings.choke = 4;
        kit.pads[0].settings.level_db = -4.5;
        let mut p = Project::empty();
        p.tracks[0].drums = Some(kit.clone());
        let (mut doc, _) = to_doc(&p);
        let saved = doc.tracks[0].drums.clone().expect("saved");
        assert_eq!(saved.pads.len(), 48);
        assert_eq!(
            (saved.pads[1].kind.as_str(), saved.pads[1].sample.as_deref()),
            ("Sample", Some("/kits/snap.wav"))
        );
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
                    level_db: 1e9,
                    pan: 5.0,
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
        let (r, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
        let k = r.tracks[0].drums.clone().expect("a kit");
        let s0 = k.pads[0].settings;
        assert_eq!(
            (s0.kind, s0.tune, s0.decay, s0.tone, s0.level_db, s0.pan),
            (PadKind::Tom, 12.0, 1.0, 0.0, 6.0, 1.0)
        );
        assert_eq!(s0.choke, prowave_engine::drum_machine::MAX_CHOKE);
        assert_eq!(k.pads[0].sample, None, "only a sample pad has a file");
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
        let (n, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let here = (Path::new("."), egui::Context::default());
        let mut p = Project::demo();
        let mut hosted =
            crate::model::Insert::new_hosted(plugins::add(&info, Some(vec![0, 1, 254])));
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
}

#[cfg(test)]
mod stack_io_tests {
    use super::{from_doc, to_doc};
    use crate::model::{Project, Track, TrackKind};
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, Path::new("."), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, dir.path(), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, dir.path(), &egui::Context::default());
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
        let (q, _) = from_doc(&doc, dir.path(), &egui::Context::default());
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
        let (r, _) = from_doc(&odd, dir.path(), &egui::Context::default());
        let d = r.tracks[0].deepwater.as_ref().unwrap();
        assert_eq!(d.sample, None);
        assert_eq!(d.params[0], dw::DEEPWATER_PARAMS[0].hi);
        assert_eq!(d.params[1], dw::defaults()[1]);
        assert_eq!(d.params[2], dw::defaults()[2]);

        odd.tracks[0].deepwater = None;
        let (n, _) = from_doc(&odd, dir.path(), &egui::Context::default());
        assert!(n.tracks[0].deepwater.is_none());
    }

    #[test]
    fn the_engine_sends_the_children_of_a_summing_stack_to_its_bus() {
        let mut p = four();
        let at = p.create_track_stack(&[1, 2], true).expect("a bus is free");
        let bus = p.tracks[at].aux_bus;
        let child = crate::engine_sync::route_of(&p, 2);
        assert_eq!(child.output, bus);
        let parent = crate::engine_sync::route_of(&p, at);
        assert_eq!(
            parent.bus_in, bus,
            "the Aux strip plays the bus its children fill"
        );
        assert_eq!(parent.output, 0, "and it plays to Stereo Out");
        assert_eq!(crate::engine_sync::route_of(&p, 0).output, 0);
    }
}
