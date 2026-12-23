//! What describes and edits a project, without a user interface.
// With `test-support`, what only the real program calls (reading the user's folder, scanning
// plug-ins) is compiled out of the callers. The normal build still reports dead code.
#![cfg_attr(feature = "test-support", allow(dead_code))]

pub mod apple_loops;
pub mod aria_voice;
pub mod fx_banks;
pub mod host;
pub mod hosted_plugins;
pub mod i18n;
pub mod ir_files;
pub mod plugins;
pub mod project_assets;
pub mod recent_files;
pub mod rgb;
pub mod scripter;
pub mod settings_store;
pub mod waker;
