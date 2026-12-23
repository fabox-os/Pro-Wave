//! The windows of the software instruments and the Electric Piano, one for each track (Logic
//! opens a plug-in window from the instrument slot). Which are open is kept in egui's memory,
//! so that the mixer and the Inspector can open one.
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
pub use hosted::close_editor;

pub const FEATURE: Feature = Feature {
    window: Some(WindowId::Synth),
    ..Feature::NONE
};

pub mod hosted;
