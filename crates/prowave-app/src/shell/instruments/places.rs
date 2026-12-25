//! Where Musical Typing's keys are. The egui app reads the key's place on the keyboard; GPUI
//! 0.3 tells only what a key prints ([`gpui::Keystroke`] has no key code), and which layout is
//! in use ([`gpui::App::keyboard_layout`]). So the letters of the AZERTY and QWERTZ layouts are
//! put back in the places of a US keyboard here. Other layouts (Dvorak, BÉPO, Colemak, Neo)
//! keep playing by the letter.

use gpui::{Keystroke, PlatformKeyboardLayout};
use prowave_studio::keys::Key;
use prowave_studio::musical_typing::key_label;

/// The layouts told apart, by how their keys differ from a US keyboard's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::shell) enum Places {
    #[default]
    Qwerty,
    /// French PC keyboards: the digit row prints `&é"'(-è_`.
    AzertyFrench,
    /// Belgian and Apple's French keyboards: the digit row prints `&é"'(§è!`.
    Azerty,
    /// German, Austrian and Swiss: Y and Z change places, Ö and Ä are beside L.
    QwertzGerman,
    /// The other keyboards with Y and Z changed, of central Europe.
    Qwertz,
}

/// What a key stands for on a layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// What it prints.
    Printed,
    /// The key at this place of a US keyboard.
    At(Key),
    /// It is at a place that plays nothing, though its letter would on a US keyboard.
    Silent,
}

/// XKB's names (Linux) of the variants that are laid out in their own way.
const OWN_WAY: [&str; 10] = [
    "BEPO", "BÉPO", "Dvorak", "Colemak", "Neo", "Ergo", "Bone", "QWERTY", "(US", "Canad",
];

/// Windows's layout ids (`GetKeyboardLayoutNameW`).
const WINDOWS: [(&str, Places); 16] = [
    ("0000040c", Places::AzertyFrench),
    ("0001040c", Places::AzertyFrench),
    ("0000080c", Places::Azerty),
    ("00000813", Places::Azerty),
    ("0001080c", Places::Azerty),
    ("00000407", Places::QwertzGerman),
    ("00010407", Places::QwertzGerman),
    ("00000807", Places::QwertzGerman),
    ("0000100c", Places::QwertzGerman),
    ("00000405", Places::Qwertz),
    ("0000040e", Places::Qwertz),
    ("0000041b", Places::Qwertz),
    ("00000424", Places::Qwertz),
    ("0000041a", Places::Qwertz),
    ("0000041c", Places::Qwertz),
    ("0000046e", Places::QwertzGerman),
];

/// macOS's input source ids, after `com.apple.keylayout.`.
const MAC: [(&str, Places); 15] = [
    ("French", Places::Azerty),
    ("French-PC", Places::AzertyFrench),
    ("French-numerical", Places::Azerty),
    ("ABC-AZERTY", Places::Azerty),
    ("Belgian", Places::Azerty),
    ("German", Places::QwertzGerman),
    ("German-DIN-2137", Places::QwertzGerman),
    ("Austrian", Places::QwertzGerman),
    ("SwissGerman", Places::QwertzGerman),
    ("SwissFrench", Places::QwertzGerman),
    ("ABC-QWERTZ", Places::Qwertz),
    ("Czech", Places::Qwertz),
    ("Hungarian", Places::Qwertz),
    ("Slovak", Places::Qwertz),
    ("Croatian", Places::Qwertz),
];

impl Places {
    pub fn of(layout: &dyn PlatformKeyboardLayout) -> Self {
        Self::of_id(layout.id())
    }

    /// From a layout's id: XKB's name on Linux, a layout id on Windows, an input source id on
    /// macOS.
    fn of_id(id: &str) -> Self {
        let listed = |table: &[(&str, Places)], name: &str| {
            let found = table.iter().find(|(k, _)| k.eq_ignore_ascii_case(name));
            found.map(|(_, places)| *places)
        };
        if let Some(name) = id.strip_prefix("com.apple.keylayout.") {
            return listed(&MAC, name).unwrap_or_default();
        }
        if let Some(places) = listed(&WINDOWS, id) {
            return places;
        }
        if OWN_WAY.iter().any(|own| id.contains(own)) {
            return Self::Qwerty;
        }
        // A French or German keyboard of Switzerland is neither of France nor of Germany.
        if id.contains("Switzerland") || id.starts_with("Swiss") {
            return Self::QwertzGerman;
        }
        if id.starts_with("French (Macintosh") || id.starts_with("Belgian") {
            return Self::Azerty;
        }
        if id.starts_with("French") {
            return Self::AzertyFrench;
        }
        if id.starts_with("German") {
            return Self::QwertzGerman;
        }
        let others = [
            "Czech",
            "Hungarian",
            "Slovak",
            "Slovenian",
            "Croatian",
            "Albanian",
        ];
        if others.iter().any(|name| id.starts_with(name)) {
            return Self::Qwertz;
        }
        Self::Qwerty
    }

    /// What the key of `keystroke` stands for.
    pub(super) fn place(self, keystroke: &Keystroke) -> Place {
        let Some(printed) = printed(keystroke) else {
            return Place::Printed;
        };
        let at = match self {
            Self::Qwerty => return Place::Printed,
            Self::AzertyFrench | Self::Azerty => {
                let french = self == Self::AzertyFrench;
                match printed {
                    'q' => Key::A,
                    'z' => Key::W,
                    'w' => Key::Z,
                    'm' => Key::Semicolon,
                    'ù' => Key::Quote,
                    '&' => Key::Num1,
                    'é' => Key::Num2,
                    '"' => Key::Num3,
                    '\'' => Key::Num4,
                    '(' => Key::Num5,
                    '-' if french => Key::Num6,
                    '§' if !french => Key::Num6,
                    'è' => Key::Num7,
                    '_' if french => Key::Num8,
                    '!' if !french => Key::Num8,
                    // Each would play as the US keyboard's shifted digit, or as A.
                    'a' | ';' | ':' | '!' | '$' | '^' | '*' => return Place::Silent,
                    _ => return Place::Printed,
                }
            }
            Self::QwertzGerman | Self::Qwertz => match printed {
                'y' => Key::Z,
                'z' => Key::Y,
                'ö' | 'é' | 'č' | 'ô' | 'ů' => Key::Semicolon,
                'ä' | 'á' | 'ć' | 'à' => Key::Quote,
                // Each would play as the US keyboard's shifted digit.
                '#' | '$' | '^' => return Place::Silent,
                _ => return Place::Printed,
            },
        };
        Place::At(at)
    }

    /// The letter on the key at this place, for the window to show.
    pub(super) fn label(self, key: Key) -> &'static str {
        match (self, key) {
            (Self::AzertyFrench | Self::Azerty, Key::A) => "Q",
            (Self::AzertyFrench | Self::Azerty, Key::W) => "Z",
            (Self::AzertyFrench | Self::Azerty, Key::Z) => "W",
            (Self::AzertyFrench | Self::Azerty, Key::Semicolon) => "M",
            (Self::AzertyFrench | Self::Azerty, Key::Quote) => "Ù",
            (Self::QwertzGerman | Self::Qwertz, Key::Y) => "Z",
            (Self::QwertzGerman | Self::Qwertz, Key::Z) => "Y",
            (Self::QwertzGerman, Key::Semicolon) => "Ö",
            (Self::QwertzGerman, Key::Quote) => "Ä",
            _ => key_label(key),
        }
    }
}

/// The character the key prints, in lower case.
fn printed(keystroke: &Keystroke) -> Option<char> {
    let one = |text: &str| {
        let mut chars = text.chars();
        let first = chars.next()?;
        chars.next().is_none().then_some(first)
    };
    // `key_char` first: Linux names a letter that is not ASCII after a key of a US keyboard or
    // after its keysym. Windows gives none when a key comes up.
    let printed =
        keystroke
            .key_char
            .as_deref()
            .and_then(one)
            .or_else(|| match keystroke.key.as_str() {
                "eacute" => Some('é'),
                "egrave" => Some('è'),
                key => one(key),
            })?;
    printed.to_lowercase().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str, key_char: Option<&str>) -> Keystroke {
        Keystroke {
            key: key.into(),
            key_char: key_char.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn each_system_names_its_layouts() {
        for (id, places) in [
            ("French", Places::AzertyFrench),
            ("French (AZERTY)", Places::AzertyFrench),
            ("French (BEPO)", Places::Qwerty),
            ("French (Canada)", Places::Qwerty),
            ("French (Switzerland)", Places::QwertzGerman),
            ("Belgian", Places::Azerty),
            ("German", Places::QwertzGerman),
            ("German (Neo 2)", Places::Qwerty),
            ("Czech (QWERTY)", Places::Qwerty),
            ("Hungarian", Places::Qwertz),
            ("English (US)", Places::Qwerty),
            ("0000040C", Places::AzertyFrench),
            ("0002040c", Places::Qwerty),
            ("00000409", Places::Qwerty),
            ("com.apple.keylayout.French", Places::Azerty),
            ("com.apple.keylayout.German", Places::QwertzGerman),
            ("com.apple.keylayout.US", Places::Qwerty),
        ] {
            assert_eq!(Places::of_id(id), places, "{id}");
        }
    }

    #[test]
    fn azerty_keys_play_where_they_are() {
        let french = Places::AzertyFrench;
        assert_eq!(french.place(&key("q", Some("q"))), Place::At(Key::A));
        assert_eq!(french.place(&key("q", Some("Q"))), Place::At(Key::A));
        assert_eq!(french.place(&key("a", Some("a"))), Place::Silent);
        assert_eq!(french.place(&key("s", Some("s"))), Place::Printed);
        assert_eq!(french.place(&key("$", Some("$"))), Place::Silent);
        // As Linux sends them: the key beside M, and the second of the digit row.
        assert_eq!(french.place(&key("'", Some("ù"))), Place::At(Key::Quote));
        assert_eq!(french.place(&key("'", Some("'"))), Place::At(Key::Num4));
        assert_eq!(
            french.place(&key("eacute", Some("é"))),
            Place::At(Key::Num2)
        );
        // A key coming up on Windows has no character.
        assert_eq!(french.place(&key("m", None)), Place::At(Key::Semicolon));
        assert_eq!(french.label(Key::A), "Q");
    }

    #[test]
    fn qwertz_changes_y_and_z_only_for_the_letters() {
        let german = Places::QwertzGerman;
        assert_eq!(german.place(&key("y", Some("y"))), Place::At(Key::Z));
        assert_eq!(
            german.place(&key(";", Some("ö"))),
            Place::At(Key::Semicolon)
        );
        assert_eq!(german.place(&key("a", Some("a"))), Place::Printed);
        assert_eq!(Places::Qwerty.place(&key("q", None)), Place::Printed);
    }
}
