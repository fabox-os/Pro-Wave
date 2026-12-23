//! The files built into the program: two weights of Inter (OFL, see `assets/fonts/OFL.txt`) and
//! the icons.

use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};

/// The family name of the embedded fonts.
pub const FONT_FAMILY: &str = "Inter";

const FONTS: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/Inter-Regular.otf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.otf"),
];

/// Adds the embedded fonts to the text system.
///
/// # Panics
/// If the built-in font files cannot be read, which is a broken build.
pub fn load_fonts(cx: &App) {
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    cx.text_system()
        .add_fonts(fonts)
        .expect("the embedded fonts load");
}

/// Serves the icons to GPUI's SVG elements.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(crate::icon::svg_bytes(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(crate::Icon::ALL
            .iter()
            .map(|icon| icon.path())
            .filter(|p| p.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}
