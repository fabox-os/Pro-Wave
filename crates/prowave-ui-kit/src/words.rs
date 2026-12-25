//! The words the kit draws itself: its controls' screen reader names, and the column titles and
//! placeholders it keeps, which follow a change of language. The kit knows no language; the
//! application says how they read.

use std::sync::OnceLock;

use gpui::SharedString;

static TRANSLATE: OnceLock<fn(&str) -> SharedString> = OnceLock::new();

/// Sets how the kit's words read in the interface's language. The first call stays.
pub fn set_translator(translate: fn(&str) -> SharedString) {
    TRANSLATE.get_or_init(|| translate);
}

pub(crate) fn word(text: &str) -> SharedString {
    TRANSLATE
        .get()
        .map_or_else(|| text.to_string().into(), |t| t(text))
}
