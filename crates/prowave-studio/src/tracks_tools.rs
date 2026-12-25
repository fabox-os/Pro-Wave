//! The Tracks area's tools that act on regions: Eraser, Text, Scissors, Glue, Mute, Zoom, Flex,
//! Gain, Slide and Rotate, as Logic Pro's tool menu names them. Pointer, Pencil, Solo, Fade and
//! Marquee are part of the Tracks area itself; the two automation tools work on the lanes
//! ([`crate::automation_lanes`]).
use crate::tracks_area::TrackTool;
use crate::tracks_content::ContentDrag;

/// What the tools remember between frames.
#[derive(Default)]
pub struct State {
    /// The tool that works while Command (Ctrl) is held.
    pub command_tool: Option<TrackTool>,
    /// The tool in hand since the button went down, when Command swapped it.
    pub swapped: Option<TrackTool>,
    /// The region being renamed and its new name so far.
    pub renaming: Option<(usize, usize, String)>,
    pub gain: Option<GainDrag>,
    pub content: Option<ContentDrag>,
    /// The tool of the last frame.
    pub last: Option<TrackTool>,
    /// Horizontal Auto Zoom: the view keeps fitting the whole song.
    pub auto_zoom: bool,
    /// Waveform Zoom: waveforms are drawn taller.
    pub wave_zoom: bool,
    /// Waveform Vertical Zoom In and Out: steps from the usual height.
    pub wave_level: i8,
    pub zoom_from: Option<[f32; 2]>,
    /// The views a Zoom tool drag left: bar width, row height and scroll.
    pub zoom_back: Vec<[f32; 4]>,
}

impl State {
    /// How much taller than usual waveforms are drawn, `zoomed` being Waveform Zoom's factor.
    pub fn wave_factor(&self, zoomed: f32) -> f32 {
        let zoom = if self.wave_zoom { zoomed } else { 1.0 };
        zoom * 2f32.powi(i32::from(self.wave_level))
    }

    /// Whether `tool` is an automation tool that has just been taken up: the Tracks area then
    /// shows the lanes it works on.
    pub fn takes_up_automation(&mut self, tool: TrackTool) -> bool {
        let new = self.last != Some(tool);
        self.last = Some(tool);
        new && matches!(
            tool,
            TrackTool::AutomationSelect | TrackTool::AutomationCurve
        )
    }

    pub fn step_wave(&mut self, up: bool) {
        let by = if up { 1 } else { -1 };
        self.wave_level = (self.wave_level + by).clamp(-3, 4);
    }
}

pub struct GainDrag {
    pub from_y: f32,
    /// (track, region, gain when the drag began).
    pub items: Vec<(usize, usize, f32)>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
