//! The interface of [`prowave_studio::audio_editor::file_ops`].
pub(crate) use prowave_studio::audio_editor::file_ops::*;

#[cfg(test)]
use crate::model::Project;
#[cfg(test)]
use crate::UiState;

#[cfg(test)]
#[path = "file_ops_tests.rs"]
mod tests;
