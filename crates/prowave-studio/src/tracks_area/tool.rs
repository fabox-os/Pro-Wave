//! The tools of the Tracks area.

/// The tool the pointer has in the Tracks area (Logic's left-click tool). The variants are the
/// tools of Logic's tool menu, in its order. Only the Pointer and the Fade tool do something
/// yet; the others are shown greyed out in the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrackTool {
    Pointer,
    /// Click or drag on an empty stretch of a MIDI track to draw an empty MIDI region.
    Pencil,
    Eraser,
    Text,
    Scissors,
    Glue,
    /// Hold the button on a region to hear it alone, from where it was pressed (Spotlight).
    Solo,
    Mute,
    Zoom,
    /// Drag on an audio region to set its fade in (left half) or fade out (right half).
    Fade,
    AutomationSelect,
    AutomationCurve,
    /// Drag in the lanes to select a stretch of time on some tracks (Waterline).
    Marquee,
    Flex,
    Gain,
    Slide,
    Rotate,
}

impl TrackTool {
    /// Every tool, in the order of Logic's tool menu.
    pub const MENU: [TrackTool; 17] = [
        TrackTool::Pointer,
        TrackTool::Pencil,
        TrackTool::Eraser,
        TrackTool::Text,
        TrackTool::Scissors,
        TrackTool::Glue,
        TrackTool::Solo,
        TrackTool::Mute,
        TrackTool::Zoom,
        TrackTool::Fade,
        TrackTool::AutomationSelect,
        TrackTool::AutomationCurve,
        TrackTool::Marquee,
        TrackTool::Flex,
        TrackTool::Gain,
        TrackTool::Slide,
        TrackTool::Rotate,
    ];

    /// The name the menu shows. It is also the text to translate.
    pub fn name(self) -> &'static str {
        match self {
            TrackTool::Pointer => "Pointer Tool",
            TrackTool::Pencil => "Pencil Tool",
            TrackTool::Eraser => "Eraser Tool",
            TrackTool::Text => "Text Tool",
            TrackTool::Scissors => "Scissors Tool",
            TrackTool::Glue => "Glue Tool",
            TrackTool::Solo => "Solo Tool",
            TrackTool::Mute => "Mute Tool",
            TrackTool::Zoom => "Zoom Tool",
            TrackTool::Fade => "Fade Tool",
            TrackTool::AutomationSelect => "Automation Select Tool",
            TrackTool::AutomationCurve => "Automation Curve Tool",
            TrackTool::Marquee => "Marquee Tool",
            TrackTool::Flex => "Flex Tool",
            TrackTool::Gain => "Gain Tool",
            TrackTool::Slide => "Slide Tool",
            TrackTool::Rotate => "Rotate Tool",
        }
    }
}
