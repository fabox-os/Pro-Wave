//! Turns Pro Wave's own types into egui's, where the interface is drawn.
use crate::rgb::Rgb;
use egui::Color32;

pub trait ToColor32 {
    fn color32(self) -> Color32;
}

impl ToColor32 for Rgb {
    fn color32(self) -> Color32 {
        Color32::from_rgb(self.0, self.1, self.2)
    }
}
