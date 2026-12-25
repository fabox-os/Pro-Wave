//! Keys, modifiers and shortcuts, without knowing which toolkit reports them. A key's name is
//! what the key commands file holds, so no name may change.
/// Declares the keys: each with its name, then the other spellings that are read as it.
macro_rules! keys {
    ($($key:ident = $name:literal $(| $alias:literal)*,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Key {
            $($key,)*
        }

        impl Key {
            #[cfg(any(test, feature = "test-support"))]
            pub const ALL: &'static [Key] = &[$(Key::$key,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Key::$key => $name,)*
                }
            }

            pub fn from_name(text: &str) -> Option<Key> {
                match text {
                    $($name $(| $alias)* => Some(Key::$key),)*
                    _ => None,
                }
            }
        }
    };
}

keys! {
    ArrowDown = "Down" | "⏷" | "ArrowDown",
    ArrowLeft = "Left" | "⏴" | "ArrowLeft",
    ArrowRight = "Right" | "⏵" | "ArrowRight",
    ArrowUp = "Up" | "⏶" | "ArrowUp",
    Escape = "Escape" | "Esc",
    Tab = "Tab",
    Backspace = "Backspace",
    Enter = "Enter" | "Return" | "NumpadEnter",
    Insert = "Insert",
    Delete = "Delete",
    Home = "Home",
    End = "End",
    PageUp = "PageUp",
    PageDown = "PageDown",
    Copy = "Copy",
    Cut = "Cut",
    Paste = "Paste",
    Space = "Space" | " ",
    Colon = "Colon" | ":",
    Comma = "Comma" | "," | "NumpadComma",
    Minus = "Minus" | "-" | "−" | "NumpadSubtract",
    Period = "Period" | "." | "NumpadDecimal",
    Plus = "Plus" | "+" | "NumpadAdd",
    Equals = "Equals" | "=" | "Equal" | "NumpadEqual",
    Semicolon = "Semicolon" | ";",
    OpenBracket = "OpenBracket" | "[" | "BracketLeft",
    CloseBracket = "CloseBracket" | "]" | "BracketRight",
    OpenCurlyBracket = "OpenCurlyBracket" | "{",
    CloseCurlyBracket = "CloseCurlyBracket" | "}",
    Backtick = "Backtick" | "`" | "Backquote" | "Grave",
    Backslash = "Backslash" | "\\",
    Slash = "Slash" | "/" | "NumpadDivide",
    Pipe = "Pipe" | "|",
    Questionmark = "Questionmark" | "?",
    Exclamationmark = "Exclamationmark" | "!",
    Quote = "Quote" | "'",
    Num0 = "0" | "Digit0" | "Numpad0",
    Num1 = "1" | "Digit1" | "Numpad1",
    Num2 = "2" | "Digit2" | "Numpad2",
    Num3 = "3" | "Digit3" | "Numpad3",
    Num4 = "4" | "Digit4" | "Numpad4",
    Num5 = "5" | "Digit5" | "Numpad5",
    Num6 = "6" | "Digit6" | "Numpad6",
    Num7 = "7" | "Digit7" | "Numpad7",
    Num8 = "8" | "Digit8" | "Numpad8",
    Num9 = "9" | "Digit9" | "Numpad9",
    A = "A" | "a" | "KeyA",
    B = "B" | "b" | "KeyB",
    C = "C" | "c" | "KeyC",
    D = "D" | "d" | "KeyD",
    E = "E" | "e" | "KeyE",
    F = "F" | "f" | "KeyF",
    G = "G" | "g" | "KeyG",
    H = "H" | "h" | "KeyH",
    I = "I" | "i" | "KeyI",
    J = "J" | "j" | "KeyJ",
    K = "K" | "k" | "KeyK",
    L = "L" | "l" | "KeyL",
    M = "M" | "m" | "KeyM",
    N = "N" | "n" | "KeyN",
    O = "O" | "o" | "KeyO",
    P = "P" | "p" | "KeyP",
    Q = "Q" | "q" | "KeyQ",
    R = "R" | "r" | "KeyR",
    S = "S" | "s" | "KeyS",
    T = "T" | "t" | "KeyT",
    U = "U" | "u" | "KeyU",
    V = "V" | "v" | "KeyV",
    W = "W" | "w" | "KeyW",
    X = "X" | "x" | "KeyX",
    Y = "Y" | "y" | "KeyY",
    Z = "Z" | "z" | "KeyZ",
    F1 = "F1",
    F2 = "F2",
    F3 = "F3",
    F4 = "F4",
    F5 = "F5",
    F6 = "F6",
    F7 = "F7",
    F8 = "F8",
    F9 = "F9",
    F10 = "F10",
    F11 = "F11",
    F12 = "F12",
    F13 = "F13",
    F14 = "F14",
    F15 = "F15",
    F16 = "F16",
    F17 = "F17",
    F18 = "F18",
    F19 = "F19",
    F20 = "F20",
    F21 = "F21",
    F22 = "F22",
    F23 = "F23",
    F24 = "F24",
    F25 = "F25",
    F26 = "F26",
    F27 = "F27",
    F28 = "F28",
    F29 = "F29",
    F30 = "F30",
    F31 = "F31",
    F32 = "F32",
    F33 = "F33",
    F34 = "F34",
    F35 = "F35",
    BrowserBack = "BrowserBack",
    BrowserForward = "BrowserForward",
    BrowserRefresh = "BrowserRefresh",
    BrowserSearch = "BrowserSearch",
    BrowserHome = "BrowserHome",
    BrowserFavorites = "BrowserFavorites",
    BrowserStop = "BrowserStop",
    MediaPlayPause = "MediaPlayPause",
    MediaTrackNext = "MediaTrackNext",
    MediaTrackPrevious = "MediaTrackPrevious",
    MediaStop = "MediaStop",
    AudioVolumeMute = "AudioVolumeMute",
    AudioVolumeDown = "AudioVolumeDown",
    AudioVolumeUp = "AudioVolumeUp",
    LaunchMail = "LaunchMail",
    LaunchApp1 = "LaunchApp1",
    LaunchApp2 = "LaunchApp2",
    ShiftLeft = "ShiftLeft",
    ShiftRight = "ShiftRight",
    ControlLeft = "ControlLeft",
    ControlRight = "ControlRight",
    AltLeft = "AltLeft",
    AltRight = "AltRight",
    SuperLeft = "SuperLeft" | "MetaLeft" | "OSLeft",
    SuperRight = "SuperRight" | "MetaRight" | "OSRight",
    IntlBackslash = "IntlBackslash",
    CapsLock = "CapsLock",
    NumLock = "NumLock",
    ScrollLock = "ScrollLock",
    PrintScreen = "PrintScreen",
    Pause = "Pause",
    Menu = "Menu" | "ContextMenu" | "Apps",
    Fn = "Fn" | "FnLock" | "Globe",
    Eject = "Eject",
    Help = "Help",
    Power = "Power",
    Sleep = "Sleep" | "Standby",
    Clear = "Clear",
}

/// The modifier keys held. `command` is Command on a Mac and Control elsewhere; `mac_cmd` is
/// the Mac's Command key only.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub mac_cmd: bool,
    pub command: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        alt: false,
        ctrl: false,
        shift: false,
        mac_cmd: false,
        command: false,
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const COMMAND: Self = Self {
        command: true,
        ..Self::NONE
    };
}

impl std::ops::BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            alt: self.alt || other.alt,
            ctrl: self.ctrl || other.ctrl,
            shift: self.shift || other.shift,
            mac_cmd: self.mac_cmd || other.mac_cmd,
            command: self.command || other.command,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Shortcut {
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key }
    }
}
