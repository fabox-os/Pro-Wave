//! What fits in a window of a given size. Logic reflows its panes instead of shrinking the whole
//! interface, so a narrow window drops the lesser items and a short one gives the bottom pane
//! less. All in points.

use prowave_ui_kit::Metrics;

/// Widths of the control bar's two sides, its transport included, without the LCD.
pub(crate) const LEFT_GROUPS_W: f32 = 120.0 + 14.0 + 90.0 + 14.0 + 136.0;
pub(crate) const RIGHT_GROUPS_W: f32 = 30.0 + 10.0 + 60.0 + 10.0 + 120.0;
/// Margins and the gaps either side of the LCD.
const BAR_MARGINS_W: f32 = 48.0;
const METER_GAP_W: f32 = 12.0;
/// The narrowest Tracks area beside which the inspector is still shown.
const MIN_MAIN_W: f32 = 700.0;
/// The lowest Tracks area.
const MIN_TRACKS_H: f32 = 200.0;
/// The least the divider leaves the editor pane and the Tracks area.
const DRAG_PANE_H: f32 = 160.0;
const DRAG_TRACKS_H: f32 = 120.0;

/// Which items the window has room for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub inspector: bool,
    pub master_meter: bool,
    pub lcd_w: f32,
    /// Height of the Mixer or editor pane.
    pub pane_h: f32,
    /// Width of the column right of the inspector.
    pub main_w: f32,
    /// The height of the window under its menu bar.
    pub height: f32,
}

impl Layout {
    /// The least and greatest height the editor pane can be dragged to in a window `height`
    /// points tall.
    pub fn editor_range(height: f32, m: &Metrics) -> (f32, f32) {
        let most = height - m.control_bar_h - DRAG_TRACKS_H;
        (DRAG_PANE_H, most.max(DRAG_PANE_H).floor())
    }

    pub fn new(width: f32, height: f32, m: &Metrics) -> Self {
        let meter_w = m.master_meter_w + METER_GAP_W;
        let room = width - LEFT_GROUPS_W - BAR_MARGINS_W;
        let master_meter = room - RIGHT_GROUPS_W - meter_w >= m.lcd_min_w;
        let right = RIGHT_GROUPS_W + if master_meter { meter_w } else { 0.0 };
        // The LCD sits in the middle of the window when both sides leave room for that.
        let centered = width - 2.0 * LEFT_GROUPS_W.max(right) - BAR_MARGINS_W;
        let free = if centered >= m.lcd_min_w {
            centered
        } else {
            room - right
        };
        let lcd_w = free.clamp(m.lcd_min_w, m.lcd_max_w).floor();
        let inspector = width - m.inspector_w >= MIN_MAIN_W;
        let pane_h = (height * m.pane_share)
            .clamp(m.pane_min_h, m.pane_max_h)
            .min(height - m.control_bar_h - MIN_TRACKS_H)
            .floor();
        let main_w = width - if inspector { m.inspector_w } else { 0.0 };
        Self {
            inspector,
            master_meter,
            lcd_w,
            pane_h,
            main_w,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(f32, f32); 4] = [
        (1920.0, 1080.0),
        (1470.0, 920.0),
        (1280.0, 800.0),
        (1024.0, 700.0),
    ];

    #[test]
    fn every_target_size_keeps_the_panes_and_fits_the_control_bar() {
        let m = Metrics::LOGIC;
        for (width, height) in SIZES {
            let l = Layout::new(width, height, &m);
            let meter = if l.master_meter {
                m.master_meter_w + METER_GAP_W
            } else {
                0.0
            };
            let bar = LEFT_GROUPS_W + l.lcd_w + RIGHT_GROUPS_W + meter + BAR_MARGINS_W;
            assert!(bar <= width, "{width}x{height}: control bar is {bar}");
            assert!(l.inspector);
            assert!(l.pane_h >= m.pane_min_h);
            assert!(height - m.control_bar_h - l.pane_h >= MIN_TRACKS_H);
        }
    }

    #[test]
    fn the_divider_leaves_both_panes_room() {
        let m = Metrics::LOGIC;
        let (least, most) = Layout::editor_range(800.0, &m);
        assert_eq!((least, most), (160.0, 800.0 - m.control_bar_h - 120.0));
        assert_eq!(Layout::editor_range(200.0, &m), (160.0, 160.0));
    }

    #[test]
    fn a_narrow_window_drops_the_master_meter_first() {
        let m = Metrics::LOGIC;
        assert!(Layout::new(1280.0, 800.0, &m).master_meter);
        assert!(!Layout::new(1024.0, 700.0, &m).master_meter);
        assert!(!Layout::new(860.0, 700.0, &m).inspector);
    }
}
