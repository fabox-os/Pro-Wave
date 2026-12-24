//! What fits in a window of a given size. Logic reflows its panes instead of shrinking the whole
//! interface, so a narrow window drops the lesser items and a short one gives the bottom pane
//! less. All in points. The control bar has its own reflow (`control_bar::fit`).

use prowave_ui_kit::Metrics;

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
    /// The width of the window.
    pub width: f32,
    /// Height of the Mixer or editor pane.
    pub pane_h: f32,
    /// Width of the column right of the inspector.
    pub main_w: f32,
    /// The height of the window under its menu bar and its Toolbar.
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
        let inspector = width - m.inspector_w >= MIN_MAIN_W;
        let pane_h = (height * m.pane_share)
            .clamp(m.pane_min_h, m.pane_max_h)
            .min(height - m.control_bar_h - MIN_TRACKS_H)
            .floor();
        let main_w = width - if inspector { m.inspector_w } else { 0.0 };
        Self {
            inspector,
            width,
            pane_h,
            main_w,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::control_bar::fit::BarFit;
    use prowave_studio::control_bar::LcdMode;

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
            for mode in LcdMode::ALL {
                let fit = BarFit::new(l.width, mode, &m);
                let (left, right) = fit.sides();
                let bar = left + fit.lcd_w + right;
                assert!(bar <= width, "{width}x{height}: control bar is {bar}");
            }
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
        let meter = |width| BarFit::new(width, LcdMode::Custom, &m).meter_w;
        assert!(meter(1280.0).is_some());
        assert!(meter(1024.0).is_none());
        assert!(!Layout::new(860.0, 700.0, &m).inspector);
    }
}
