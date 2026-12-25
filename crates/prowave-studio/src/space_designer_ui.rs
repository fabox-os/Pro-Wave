//! The window of Space D, Logic Pro's Space Designer: a light grey plug-in window with a dark
//! top bar (power, preset, Compare, Copy, Paste, Undo, Redo, View), the Sampled IR and
//! Synthesized IR tabs, the impulse response drawn with its Volume Envelope and three handles
//! to drag, and the orange controls below (Input, Predelay, Length, Size, X-Over, Lo and Hi
//! Spread, Dry and Wet). Every control is an effect setting, so it is automatable.
pub use editor::{
    choose_ir_file, cutoff_at, cutoff_height, db_to_pos, ir_file_error, ir_index, ir_kind,
    mark_step, pos_to_db, readout_text, response_name, Handle, Preview, IR_EXTENSIONS,
};
pub use presets::{mastering_preset, preset_params, MASTERING_PRESETS};
use prowave_engine::sd;
use prowave_engine::FxKind;
use prowave_engine::IR_NAMES;
use prowave_engine::MAX_FX_PARAMS;

mod editor;
pub mod presets;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
