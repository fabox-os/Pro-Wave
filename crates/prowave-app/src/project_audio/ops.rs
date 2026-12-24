//! What Project Audio does with the files.
pub(crate) use prowave_studio::project_audio::ops::*;

#[cfg(test)]
use crate::model::Project;
#[cfg(test)]
use crate::UiState;
#[cfg(test)]
use prowave_engine::AudioFile;
#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
