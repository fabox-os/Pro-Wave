//! What Space Designer's window does besides its presets: the response it plays and draws, the
//! laws of its faders, the handles of the envelopes in its display and the wording under its
//! controls.
use crate::i18n::{tr, trf};
use crate::ir_files::{self, IrFileId};
use crate::model::Insert;
use prowave_engine::{sd, ParamInfo, IR_NAMES, IR_PARAMS, MAX_FX_PARAMS};

use crate::fx_ui::Edit;

/// The audio files that can be loaded as an impulse response.
pub const IR_EXTENSIONS: [&str; 8] = ["wav", "aif", "aiff", "flac", "ogg", "mp3", "caf", "m4a"];

/// Which kind of response the settings choose: 0 a built-in one, 1 a synthesized one, 2 an
/// impulse-response file.
pub fn ir_kind(params: &[f32; MAX_FX_PARAMS]) -> i32 {
    (params[sd::IR_TYPE].round() as i32).clamp(0, 2)
}

/// The built-in response the settings choose.
pub fn ir_index(params: &[f32; MAX_FX_PARAMS]) -> usize {
    (params[sd::IR_INDEX].round().max(0.0) as usize).min(IR_NAMES.len() - 1)
}

/// The name of the response in the display mode bar.
pub fn response_name(insert: &Insert) -> String {
    match (ir_kind(&insert.params), insert.ir_file) {
        (1, _) => tr("Synthesized IR").to_string(),
        (2, Some(file)) => ir_files::label(file),
        _ => IR_NAMES[ir_index(&insert.params)].replace(' ', "_"),
    }
}

/// The text under a control, in its units.
pub fn readout_text(param: usize, v: f32) -> String {
    match param {
        sd::PREDELAY => format!("{v:.0} ms"),
        sd::LENGTH => format!("{v:.2} s"),
        sd::SIZE | sd::LO_SPREAD | sd::HI_SPREAD => format!("{v:.0} %"),
        sd::XOVER => format!("{v:.0} Hz"),
        sd::DRY | sd::WET | sd::INPUT => {
            if v <= -95.9 {
                "-∞ dB".to_string()
            } else {
                format!("{v:.1} dB")
            }
        }
        _ => format!("{v:.1}"),
    }
}

/// Where a dB value sits on a fader (0..1): the top quarter is -12 dB to the maximum, and the
/// bottom reaches minus infinity.
pub fn db_to_pos(db: f32, info: &ParamInfo) -> f32 {
    let db = db.clamp(info.min, info.max);
    if db <= -95.9 {
        return 0.0;
    }
    // -60 dB at the bottom (just above off), the maximum at the top, a gentle curve between.
    let t = ((db + 60.0) / (info.max + 60.0)).clamp(0.0, 1.0);
    0.04 + 0.96 * t.sqrt()
}

pub fn pos_to_db(pos: f32, info: &ParamInfo) -> f32 {
    if pos <= 0.02 {
        return info.min;
    }
    let t = ((pos - 0.04) / 0.96).clamp(0.0, 1.0);
    (t * t * (info.max + 60.0) - 60.0).clamp(-60.0, info.max)
}

/// The Space Designer plays the file at `path`: the file is read now (the menu was just used,
/// and it also tells how long the response is), the response is switched to it, and Length is
/// set to its length (up to the 10 seconds Length allows).
pub fn choose_ir_file(edited: &mut Insert, edits: &mut Vec<Edit>, path: &std::path::Path) {
    let id = ir_files::intern(path);
    // Read it again even if it was read before: the user may have replaced it.
    ir_files::forget(id);
    match ir_files::load(id) {
        Ok(file) => {
            edited.ir_file = Some(id);
            edited.params[sd::IR_TYPE] = 2.0;
            edited.params[sd::LENGTH] = file.seconds().clamp(0.1, 10.0);
            for p in [sd::IR_TYPE, sd::LENGTH] {
                edits.push(Edit {
                    param: p,
                    value: edited.params[p],
                    ended: true,
                });
            }
            ir_files::set_last_error(None);
        }
        Err(e) => {
            tracing::warn!("impulse response: {e}");
            ir_files::set_last_error(Some(e));
        }
    }
}

/// Why the last impulse-response file could not be used, or that the current one is missing.
pub fn ir_file_error(file: Option<IrFileId>) -> Option<String> {
    if let Some(e) = ir_files::last_error() {
        return Some(trf("Cannot use that file: {}", &[&e]));
    }
    match file.and_then(ir_files::peek) {
        Some(Err(_)) => Some(
            tr("The impulse response file cannot be read; a built-in response plays.").to_string(),
        ),
        _ => None,
    }
}

/// The response as the display draws it: its lowest and highest sample in each of `bins`
/// columns, and its length in seconds.
#[derive(Clone, Debug)]
pub struct Preview {
    key: Vec<u32>,
    pub peaks: std::sync::Arc<Vec<(f32, f32)>>,
    pub seconds: f32,
}

/// What the response of `insert` was made from.
fn key_of(insert: &Insert, bins: usize) -> Vec<u32> {
    let mut key: Vec<u32> = IR_PARAMS
        .iter()
        .map(|&i| insert.params[i].to_bits())
        .collect();
    key.push(insert.ir_file.map_or(u32::MAX, IrFileId::number));
    key.push(u32::try_from(bins).unwrap_or(u32::MAX));
    key
}

impl Preview {
    /// Brings `kept` up to the response of `insert`, made again when a setting that shapes it
    /// changed. Returns whether a file is still being made ready in the background: ask again
    /// soon, until then the built-in response it falls back to is shown.
    pub fn follow(kept: &mut Option<Preview>, insert: &Insert, bins: usize) -> bool {
        let bins = bins.clamp(8, 4_096);
        let key = key_of(insert, bins);
        if kept.as_ref().is_some_and(|p| p.key == key) {
            return false;
        }
        // A response from a file is drawn once its resampled copy exists.
        let file = insert
            .ir_file
            .filter(|_| ir_kind(&insert.params) == 2)
            .and_then(|id| ir_files::resampled_in_background(id, 48_000));
        let (peaks, seconds) = prowave_engine::ir_preview_with(
            &insert.params,
            48_000.0,
            bins,
            file.as_ref().map(|f| f.as_slice()),
        );
        let waiting = ir_kind(&insert.params) == 2
            && insert.ir_file.is_some()
            && file.is_none()
            && !matches!(insert.ir_file.and_then(ir_files::peek), Some(Err(_)));
        // The stand-in is kept under no key, so that it is made again.
        *kept = Some(Preview {
            key: if waiting { Vec::new() } else { key },
            peaks: std::sync::Arc::new(peaks),
            seconds: seconds.max(0.05),
        });
        waiting
    }
}

/// The seconds between the marks of the time axis of a response `seconds` long.
pub fn mark_step(seconds: f32) -> f32 {
    if seconds > 6.0 {
        2.0
    } else if seconds > 2.5 {
        1.0
    } else if seconds > 1.0 {
        0.5
    } else {
        0.1
    }
}

/// A handle of the display.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    /// The Volume Envelope's start level, its attack time and where its decay ends.
    InitLevel,
    Attack,
    EndLevel,
    /// The Filter Envelope's cut-off at the start and at the end.
    FilterStart,
    FilterEnd,
}

/// The cut-off as a height in the display, 0 at 100 Hz and 1 at 20 kHz, on a log scale.
pub fn cutoff_height(hz: f32) -> f32 {
    ((hz / 100.0).ln() / 200f32.ln()).clamp(0.0, 1.0)
}

/// The cut-off of a height in the display.
pub fn cutoff_at(height: f32) -> f32 {
    100.0 * 200f32.powf(height.clamp(0.0, 1.0))
}

impl Handle {
    pub const VOLUME: [Handle; 3] = [Handle::InitLevel, Handle::Attack, Handle::EndLevel];
    pub const FILTER: [Handle; 2] = [Handle::FilterStart, Handle::FilterEnd];

    /// The settings it moves.
    pub fn params(self) -> &'static [usize] {
        match self {
            Handle::InitLevel => &[sd::INIT_LEVEL],
            Handle::Attack => &[sd::ATTACK],
            Handle::EndLevel => &[sd::END_LEVEL, sd::DECAY],
            Handle::FilterStart => &[sd::FILTER_START],
            Handle::FilterEnd => &[sd::FILTER_END],
        }
    }

    /// Where it is, as fractions of the plot from its left and top, for a response `seconds`
    /// long.
    pub fn place(self, params: &[f32; MAX_FX_PARAMS], seconds: f32) -> (f32, f32) {
        let secs = seconds.max(0.05);
        let attack = params[sd::ATTACK] / 1000.0;
        let across = |t: f32| (t / secs).clamp(0.0, 1.0);
        let down = |level: f32| 1.0 - level.clamp(0.0, 1.0);
        match self {
            Handle::InitLevel => (0.0, down(params[sd::INIT_LEVEL] / 100.0)),
            Handle::Attack => (across(attack), 1.0),
            Handle::EndLevel => (
                across(attack + params[sd::DECAY]),
                down(params[sd::END_LEVEL] / 100.0),
            ),
            Handle::FilterStart => (0.0, down(cutoff_height(params[sd::FILTER_START]))),
            Handle::FilterEnd => (1.0, down(cutoff_height(params[sd::FILTER_END]))),
        }
    }

    /// What it sets when dragged to `(x, y)`, fractions of the plot.
    pub fn drag(
        self,
        params: &[f32; MAX_FX_PARAMS],
        seconds: f32,
        (x, y): (f32, f32),
    ) -> Vec<(usize, f32)> {
        let secs = seconds.max(0.05);
        let time = x.clamp(0.0, 1.0) * secs;
        let level = (1.0 - y).clamp(0.0, 1.0);
        let attack = params[sd::ATTACK] / 1000.0;
        match self {
            Handle::InitLevel => vec![(sd::INIT_LEVEL, level * 100.0)],
            Handle::Attack => vec![(sd::ATTACK, (time * 1000.0).min(secs * 1000.0 * 0.9))],
            Handle::EndLevel => vec![
                (sd::END_LEVEL, level * 100.0),
                (sd::DECAY, (time - attack).max(0.01)),
            ],
            Handle::FilterStart => vec![(sd::FILTER_START, cutoff_at(level))],
            Handle::FilterEnd => vec![(sd::FILTER_END, cutoff_at(level))],
        }
    }
}
