//! Pro Wave's own icons, never Apple's artwork: 16 x 16 SVG masks that GPUI tints.

use gpui::{svg, Rgba, Styled, Svg};

use crate::dp;

macro_rules! icons {
    ($($name:ident => $file:literal),+ $(,)?) => {
        /// One of the icons.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name),+ }

        impl Icon {
            pub const ALL: &'static [Icon] = &[$(Icon::$name),+];

            /// Its path in [`crate::Assets`].
            pub fn path(self) -> &'static str {
                match self { $(Icon::$name => concat!("icons/", $file, ".svg")),+ }
            }

            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Icon::$name => include_bytes!(concat!("../assets/icons/", $file, ".svg"))),+
                }
            }
        }
    };
}

icons! {
    AudioTrack => "audio-track",
    Automation => "automation",
    BackUp => "back-up",
    Browsers => "browsers",
    Catch => "catch",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronLeft => "chevron-left",
    ChevronRight => "chevron-right",
    ChevronUp => "chevron-up",
    ChevronUpDown => "chevron-up-down",
    Close => "close",
    Crosshair => "crosshair",
    Cycle => "cycle",
    DuplicateTrack => "duplicate-track",
    Editors => "editors",
    Flex => "flex",
    Forward => "forward",
    HideTracks => "hide-tracks",
    Inspector => "inspector",
    Keyboard => "keyboard",
    Library => "library",
    Link => "link",
    ListEditors => "list-editors",
    LiveLoops => "live-loops",
    Loops => "loops",
    Metronome => "metronome",
    Mixer => "mixer",
    Mono => "mono",
    NotePad => "note-pad",
    Output => "output",
    Pencil => "pencil",
    Play => "play",
    Plus => "plus",
    Pointer => "pointer",
    Power => "power",
    QuickHelp => "quick-help",
    Record => "record",
    Rewind => "rewind",
    SmartControls => "smart-controls",
    Solo => "solo",
    Stop => "stop",
    ToBeginning => "to-beginning",
    Toolbar => "toolbar",
    TracksView => "tracks-view",
    Waveform => "waveform",
    AutoZoom => "auto-zoom",
    AutomationCurve => "automation-curve",
    AutomationSelect => "automation-select",
    Eraser => "eraser",
    Folder => "folder",
    File => "file",
    Computer => "computer",
    Home => "home",
    Search => "search",
    Speaker => "speaker",
    SpeakerLoud => "speaker-loud",
    Note => "note",
    UpFolder => "up-folder",
    Fade => "fade",
    Gain => "gain",
    Glue => "glue",
    Marquee => "marquee",
    Mute => "mute",
    Rotate => "rotate",
    Scissors => "scissors",
    Slide => "slide",
    TextCursor => "text-cursor",
    Zoom => "zoom",
    ZoomHorizontal => "zoom-horizontal",
    ZoomVertical => "zoom-vertical",
    Eye => "eye",
    Stereo => "stereo",
    StripsNarrow => "strips-narrow",
    StripsWide => "strips-wide",
    Brush => "brush",
    Velocity => "velocity",
    Capture => "capture",
    LowLatency => "low-latency",
    Tuner => "tuner",
    Overflow => "overflow",
    Undo => "undo",
    Redo => "redo",
    History => "history",
    NewFile => "new-file",
    Rename => "rename",
    DeleteTrack => "delete-track",
    Marker => "marker",
    Cut => "cut",
    Copy => "copy",
    Paste => "paste",
    Split => "split",
    Join => "join",
    Trash => "trash",
    GoToPosition => "go-to-position",
    Save => "save",
    AudioFile => "audio-file",
    ZoomIn => "zoom-in",
    ZoomOut => "zoom-out",
    ZoomFit => "zoom-fit",
    GlobalTracks => "global-tracks",
    Colors => "colors",
}

pub(crate) fn svg_bytes(path: &str) -> Option<&'static [u8]> {
    Icon::ALL
        .iter()
        .find(|icon| icon.path() == path)
        .map(|icon| icon.bytes())
}

/// An icon `size` points square, in `color`.
pub fn icon(icon: Icon, size: f32, color: Rgba) -> Svg {
    svg()
        .path(icon.path())
        .size(dp(size))
        .flex_shrink_0()
        .text_color(color)
}
