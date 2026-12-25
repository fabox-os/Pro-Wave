//! The single values of a `.prowave` document, checked as they are read.
use super::*;

/// Logic's longest project: 9999 bars.
pub(super) const MAX_BARS: f32 = 9999.0;
/// Longest note / latest note start inside a region, in beats.
pub(super) const MAX_BEATS: f32 = MAX_BARS * 99.0 * 4.0;
/// Longest fade a file may ask for, in beats.
pub(super) const MAX_FADE: f32 = 4096.0;
/// The longest loop a region takes from a project file, in quarter notes (1024 bars of 4/4).
pub(super) const MAX_LOOP_BEATS: f32 = 4096.0;

pub(super) fn kind_from_doc(k: TrackKindDoc) -> TrackKind {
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
pub(super) fn intern(s: &str) -> &'static str {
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

pub fn builtin_name(s: &str) -> Option<&'static str> {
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

/// Values read from a file are untrusted: keep them in the ranges the editors and the engine
/// assume (a zero-length region or a 0 signature divides by zero, a pitch above 127 overflows
/// note arithmetic, a reversed key limit panics in `clamp`).
pub(super) fn finite_in(x: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        default
    }
}

pub(super) fn ordered(range: (u8, u8), min: u8) -> (u8, u8) {
    let (a, b) = (range.0.clamp(min, 127), range.1.clamp(min, 127));
    (a.min(b), a.max(b))
}

pub(super) fn signature(sig: (u8, u8)) -> (u8, u8) {
    let den = if matches!(sig.1, 1 | 2 | 4 | 8 | 16 | 32 | 64) {
        sig.1
    } else {
        4
    };
    (sig.0.clamp(1, 99), den)
}

/// The effects of a track in a file: the detailed list, else (older files) the names.
pub(super) fn inserts_from_doc(t: &prowave_project::TrackDoc) -> Vec<crate::model::Insert> {
    if t.fx.is_empty() {
        let names: Vec<&str> = t.inserts.iter().map(String::as_str).collect();
        return crate::model::inserts_from_names(&names);
    }
    inserts_from_fx_docs(&t.fx)
}

/// Whether a plug-in in a file is a CLAP, VST3 or Audio Unit one (not a LADSPA one).
pub(super) fn is_hosted_doc(d: &prowave_project::PluginDoc) -> bool {
    !d.format.eq_ignore_ascii_case("ladspa")
}

/// A hosted effect from a file (see [`crate::hosted_plugins::docs::from_doc`]).
pub(super) fn hosted_from_doc(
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
pub fn inserts_from_fx_docs(fx: &[prowave_project::InsertDoc]) -> Vec<crate::model::Insert> {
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
                id: crate::model::InsertId::new(),
            })
        })
        .take(prowave_engine::MAX_INSERTS)
        .collect()
}

/// The sends of a track in a file: the list, else (older files) the single send.
pub(super) fn sends_from_doc(t: &prowave_project::TrackDoc) -> Vec<SendSlot> {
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

/// The points of a lane from a file: only finite ones, values, bends and handles in range, in
/// order of beat, one at each beat, and no more than a lane keeps.
pub fn points_from_doc(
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

pub(super) fn smart_layout(doc: &prowave_project::SmartDoc) -> Box<crate::smart_layout::Layout> {
    Box::new(crate::smart_layout::Layout::from_doc(doc))
}

pub(super) fn curve_from_name(name: &str) -> FadeCurve {
    match name {
        "linear" => FadeCurve::Linear,
        "s_curve" => FadeCurve::SCurve,
        _ => FadeCurve::EqualPower,
    }
}

pub(super) fn smpte_rate_from_name(name: &str) -> SmpteRate {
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
pub(super) fn soundfont_of(t: &TrackDoc) -> Option<crate::model::SoundFontUse> {
    let path = t.soundfont.as_deref().filter(|p| !p.trim().is_empty())?;
    Some(crate::model::SoundFontUse {
        path: path.to_string(),
        bank: t.soundfont_bank.min(128),
        program: t.soundfont_program.min(127),
    })
}

/// The Electric Piano a saved track plays: its dials, put into range (missing ones start at
/// their defaults).
pub(super) fn epiano_of(t: &TrackDoc) -> Option<crate::model::EPianoUse> {
    let saved = t.epiano.as_ref()?;
    let mut params = prowave_engine::epiano::defaults();
    for (slot, v) in params.iter_mut().zip(saved) {
        *slot = *v;
    }
    Some(crate::model::EPianoUse {
        params: prowave_engine::epiano::clamp(params),
    })
}

pub(super) fn port_name(name: &Option<String>) -> Option<String> {
    name.as_ref()
        .map(|n| n.chars().take(128).collect::<String>())
        .filter(|n| !n.is_empty())
}

/// A track's input from a project file, which can hold any number. A bus outside the mix is no
/// bus, and then the device channel is used (as in a file from before bus inputs).
pub(super) fn input_source(channel: u16, stereo: bool, bus: u16, none: bool) -> InputSource {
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
