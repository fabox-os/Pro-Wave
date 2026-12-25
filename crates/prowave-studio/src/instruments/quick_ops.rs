//! What the Quick Sampler's and Drum Kit Designer's key commands do to the open instrument.
use super::quick::slice_at_beats;
use super::quick::slice_at_transients;
use super::quick::QuickDef;
use super::quick::QuickMode;
use super::quick_slicing;
use super::quick_window::Host;
use super::sample_scan;
pub use crate::model::Project;
use crate::sampler_load::SamplerSource;
use crate::ViewState;
use prowave_engine::drumkit::model_names;
use prowave_engine::drumkit::KitPreset;
use prowave_engine::drumkit::KitSettings;
use prowave_engine::drumkit::Piece;
use prowave_engine::drumkit::PIECES;

/// A change to the Quick Sampler whose window is open.
#[derive(Clone, Copy)]
pub enum QuickOp {
    Mode(QuickMode),
    Reverse,
    Loop,
    TrimSilence,
    WholeFile,
    Root(i8),
    DetectRoot,
    SliceTransients,
    /// A slice every so many quarter notes.
    SliceBeats(f64),
    ClearSlices,
    SliceKey(i8),
    SlicesToPads,
}

/// Every Quick Sampler command: its id, its name and what it does.
pub const QUICK: [(&str, &str, QuickOp); 17] = [
    (
        "quick.classic",
        "Quick Sampler: Classic Mode",
        QuickOp::Mode(QuickMode::Classic),
    ),
    (
        "quick.one_shot",
        "Quick Sampler: One Shot Mode",
        QuickOp::Mode(QuickMode::OneShot),
    ),
    (
        "quick.slice",
        "Quick Sampler: Slice Mode",
        QuickOp::Mode(QuickMode::Slice),
    ),
    (
        "quick.reverse",
        "Quick Sampler: Reverse On/Off",
        QuickOp::Reverse,
    ),
    ("quick.loop", "Quick Sampler: Loop On/Off", QuickOp::Loop),
    (
        "quick.trim",
        "Quick Sampler: Trim Silence",
        QuickOp::TrimSilence,
    ),
    (
        "quick.whole",
        "Quick Sampler: Play Whole File",
        QuickOp::WholeFile,
    ),
    (
        "quick.root_up",
        "Quick Sampler: Raise Root Key",
        QuickOp::Root(1),
    ),
    (
        "quick.root_down",
        "Quick Sampler: Lower Root Key",
        QuickOp::Root(-1),
    ),
    (
        "quick.detect_root",
        "Quick Sampler: Detect Root Key",
        QuickOp::DetectRoot,
    ),
    (
        "quick.slice_transients",
        "Quick Sampler: Slice at Transients",
        QuickOp::SliceTransients,
    ),
    (
        "quick.slice_quarters",
        "Quick Sampler: Slice at Quarter Notes",
        QuickOp::SliceBeats(1.0),
    ),
    (
        "quick.slice_eighths",
        "Quick Sampler: Slice at Eighth Notes",
        QuickOp::SliceBeats(0.5),
    ),
    (
        "quick.clear_slices",
        "Quick Sampler: Clear Slices",
        QuickOp::ClearSlices,
    ),
    (
        "quick.first_key_up",
        "Quick Sampler: Raise First Slice Key",
        QuickOp::SliceKey(1),
    ),
    (
        "quick.first_key_down",
        "Quick Sampler: Lower First Slice Key",
        QuickOp::SliceKey(-1),
    ),
    (
        "quick.to_pads",
        "Quick Sampler: Copy Slices to Drum Pads",
        QuickOp::SlicesToPads,
    ),
];

fn nudge(key: u8, by: i8) -> u8 {
    (i16::from(key) + i16::from(by)).clamp(0, 127) as u8
}

/// Changes what needs the recording itself. `Ok(())` without a change when it cannot.
fn with_sample(q: &mut QuickDef, op: QuickOp, bpm: f64, sensitivity: f32) -> Result<(), String> {
    let load = || crate::sampler_load::load_sample(&q.path, false);
    match op {
        QuickOp::TrimSilence => (q.start, q.end) = sample_scan::bounds(&q.path)?,
        QuickOp::DetectRoot => q.root = sample_scan::root_key(&q.path)?,
        QuickOp::SliceTransients => {
            let s = load()?;
            q.slices = slice_at_transients(&s.frames, s.sample_rate, q.start, q.end, sensitivity);
        }
        QuickOp::SliceBeats(beats) => {
            let s = load()?;
            let len = u32::try_from(s.frames.len()).unwrap_or(u32::MAX);
            let end = if q.end == 0 { len } else { q.end };
            q.slices = slice_at_beats(s.sample_rate, q.start, end, bpm, beats);
        }
        QuickOp::Loop => {
            q.looped = !q.looped;
            if q.looped && q.loop_end == 0 {
                // A new loop covers the second half of what plays.
                let end = if q.end == 0 {
                    u32::try_from(load()?.frames.len()).unwrap_or(u32::MAX)
                } else {
                    q.end
                };
                q.loop_start = q.start + end.saturating_sub(q.start) / 2;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn quick(p: &mut Project, s: &mut ViewState, op: QuickOp) {
    let Some(ti) = s.instruments.quick else {
        return;
    };
    let Some(mut sampler) = p.tracks.get(ti).and_then(|t| t.sampler.clone()) else {
        return;
    };
    let bpm = f64::from(p.tempo_at(p.position_beats));
    let sensitivity = s.instruments.quick_view.sensitivity;
    let SamplerSource::Quick(q) = &mut sampler.source else {
        return;
    };
    if q.path.as_os_str().is_empty() {
        return;
    }
    let mut pads = false;
    match op {
        QuickOp::Mode(mode) => q.mode = mode,
        QuickOp::Reverse => q.reverse = !q.reverse,
        QuickOp::WholeFile => (q.start, q.end) = (0, 0),
        QuickOp::Root(by) => q.root = nudge(q.root, by),
        QuickOp::ClearSlices => q.slices.clear(),
        QuickOp::SliceKey(by) => q.slice_key = nudge(q.slice_key, by),
        QuickOp::SlicesToPads => pads = q.mode == QuickMode::Slice,
        _ => {
            if let Err(e) = with_sample(q, op, bpm, sensitivity) {
                s.instruments.error = Some(e);
            }
        }
    }
    if pads {
        match crate::sampler_load::load_sample(&q.path, false) {
            Ok(sample) => {
                let len = u32::try_from(sample.frames.len()).unwrap_or(u32::MAX);
                quick_slicing::to_pads(p, s, Host::Track(ti), &sampler, len);
            }
            Err(e) => s.instruments.error = Some(e),
        }
        return;
    }
    if let Some(t) = p.tracks.get_mut(ti) {
        if t.sampler.as_ref() != Some(&sampler) {
            t.sampler = Some(sampler);
        }
    }
}

/// A change to the kit of the open Drum Kit Designer, or to which piece it shows.
#[derive(Clone, Copy)]
pub enum KitOp {
    Piece(bool),
    Preset(bool),
    Model(bool),
    Mute,
    Reset,
}

pub const KIT: [(&str, &str, KitOp); 8] = [
    (
        "kit.next_piece",
        "Drum Kit: Select Next Piece",
        KitOp::Piece(true),
    ),
    (
        "kit.previous_piece",
        "Drum Kit: Select Previous Piece",
        KitOp::Piece(false),
    ),
    ("kit.next_preset", "Drum Kit: Next Kit", KitOp::Preset(true)),
    (
        "kit.previous_preset",
        "Drum Kit: Previous Kit",
        KitOp::Preset(false),
    ),
    (
        "kit.next_model",
        "Drum Kit: Next Piece Model",
        KitOp::Model(true),
    ),
    (
        "kit.previous_model",
        "Drum Kit: Previous Piece Model",
        KitOp::Model(false),
    ),
    ("kit.mute", "Drum Kit: Mute Piece On/Off", KitOp::Mute),
    ("kit.reset", "Drum Kit: Reset Piece", KitOp::Reset),
];

fn cycle(at: usize, count: usize, forward: bool) -> usize {
    let count = count.max(1);
    if forward {
        (at + 1) % count
    } else {
        (at + count - 1) % count
    }
}

/// The kit preset `kit` is, or else the first one.
fn preset_of(kit: &KitSettings) -> Option<usize> {
    KitPreset::ALL
        .into_iter()
        .position(|k| k.settings() == *kit)
}

pub fn kit(p: &mut Project, s: &mut ViewState, op: KitOp) {
    let Some(ti) = s.instruments.kit else { return };
    let Some(t) = p.tracks.get_mut(ti) else {
        return;
    };
    let Some(kit) = &mut t.acoustic else { return };
    let piece = s.instruments.kit_view.piece;
    let at = piece.index().min(PIECES - 1);
    match op {
        KitOp::Piece(forward) => {
            let next = Piece::ALL[cycle(at, Piece::ALL.len(), forward)];
            s.instruments.kit_view.piece = next;
        }
        KitOp::Preset(forward) => {
            let count = KitPreset::ALL.len();
            let next = match preset_of(kit) {
                Some(i) => cycle(i, count, forward),
                None => 0,
            };
            *kit = KitPreset::ALL[next].settings();
        }
        KitOp::Model(forward) => {
            let count = model_names(piece).len();
            let model = cycle(usize::from(kit.pieces[at].model), count, forward);
            kit.pieces[at].model = model as u8;
        }
        KitOp::Mute => kit.pieces[at].mute = !kit.pieces[at].mute,
        KitOp::Reset => {
            let fresh =
                preset_of(kit).map_or_else(KitSettings::default, |i| KitPreset::ALL[i].settings());
            kit.pieces[at] = fresh.pieces[at];
        }
    }
}
