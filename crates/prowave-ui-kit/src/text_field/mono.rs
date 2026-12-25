//! The fixed-width font of a code editor. The program bundles none: the first of these the
//! system has is used, and the interface's own font where there is none.

use gpui::{App, Global, SharedString};

use crate::FONT_FAMILY;

/// The fixed-width fonts of macOS, Windows and the common Linux systems, the preferred first.
const FAMILIES: [&str; 7] = [
    "Menlo",
    "SF Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
    "Hack",
];

struct Mono(SharedString);

impl Global for Mono {}

/// The family to draw code in. The system's fonts are listed once.
pub(super) fn family(cx: &mut App) -> SharedString {
    if let Some(mono) = cx.try_global::<Mono>() {
        return mono.0.clone();
    }
    let names = cx.text_system().all_font_names();
    let found = FAMILIES
        .iter()
        .find(|family| names.iter().any(|name| name == *family))
        .copied()
        .unwrap_or(FONT_FAMILY);
    let family = SharedString::from(found);
    cx.set_global(Mono(family.clone()));
    family
}
