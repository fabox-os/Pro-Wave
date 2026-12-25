//! What the control bar has room for in a window of a given width. The LCD is the elastic part:
//! it takes what the buttons leave and drops its lesser columns. When that is not enough, the
//! master meter narrows and then buttons move, lesser ones first, to the menu at the right end.
//! All in points.

use prowave_studio::control_bar::LcdMode;
use prowave_ui_kit::Metrics;

use super::items::BarItem;

/// The width of the overflow button, and of the buttons of the transport: measured 32.
pub const BUTTON_W: f32 = 30.0;
pub const TRANSPORT_W: f32 = 32.0;
/// Room at each end of the bar.
pub const EDGE: f32 = 10.0;
/// The gaps between the groups, with room to spare and without. Measured 22 and 21.
const ROOMY: Gaps = Gaps {
    views: 20.0,
    side: 16.0,
    groups: 20.0,
};
const TIGHT: Gaps = Gaps {
    views: 8.0,
    side: 8.0,
    groups: 10.0,
};
/// Either side of the LCD.
pub const LCD_GAP: f32 = 11.0;
/// The master meter, widest (measured: 118 to 124) and narrowest.
pub const METER_MAX_W: f32 = 124.0;
pub const METER_MIN_W: f32 = 60.0;
/// The meter stays this wide while the LCD has columns to drop.
const METER_WELL_W: f32 = 80.0;

/// The columns of the Custom display, which drop out as it narrows.
pub const POSITION_W: f32 = 128.0;
pub const LOCATORS_W: f32 = 106.0;
pub const TEMPO_W: f32 = 86.0;
pub const SIGNATURE_W: f32 = 48.0;
pub const MIDI_W: f32 = 60.0;
pub const LOADS_W: f32 = 68.0;
pub const CHEVRON_W: f32 = 20.0;

/// The widest the LCD gets: Logic's Custom display on the reference picture.
pub const LCD_MAX_W: f32 = 604.0;

/// The room between the groups, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaps {
    /// Between the two capsules of view buttons.
    pub views: f32,
    /// The least between the view buttons and the transport.
    pub side: f32,
    /// Between the groups right of the LCD.
    pub groups: f32,
}

/// The order in which buttons give up their place once the gaps are tight. `None` is the master
/// meter.
const LEAVING: [Option<BarItem>; 20] = [
    Some(BarItem::ToStart),
    Some(BarItem::Capture),
    Some(BarItem::Tuner),
    Some(BarItem::Solo),
    None,
    Some(BarItem::QuickHelp),
    Some(BarItem::Toolbar),
    Some(BarItem::NotePad),
    Some(BarItem::Lists),
    Some(BarItem::Loops),
    Some(BarItem::Browsers),
    Some(BarItem::LowLatency),
    Some(BarItem::Rewind),
    Some(BarItem::Forward),
    Some(BarItem::Library),
    Some(BarItem::SmartControls),
    Some(BarItem::CountIn),
    Some(BarItem::Metronome),
    Some(BarItem::Inspector),
    Some(BarItem::Cycle),
];

/// The least the LCD is given before buttons leave, and the least it can be at all.
fn lcd_widths(mode: LcdMode) -> (f32, f32) {
    let fixed = |w: f32| (w, w);
    match mode {
        LcdMode::Custom => (
            POSITION_W + TEMPO_W + SIGNATURE_W + CHEVRON_W,
            POSITION_W + TEMPO_W + CHEVRON_W,
        ),
        // Logic's display of this mode on the reference picture is 230 wide.
        LcdMode::BeatsAndProject => fixed(236.0),
        LcdMode::Beats => fixed(204.0),
        LcdMode::BeatsAndTime => fixed(284.0),
        LcdMode::Time => fixed(232.0),
    }
}

/// How wide the LCD would like to be: all its columns.
fn lcd_full(mode: LcdMode) -> f32 {
    match mode {
        LcdMode::Custom => {
            POSITION_W + LOCATORS_W + TEMPO_W + SIGNATURE_W + MIDI_W + LOADS_W + CHEVRON_W
        }
        _ => lcd_widths(mode).0,
    }
}

/// What the bar shows in a window.
#[derive(Clone, Debug, PartialEq)]
pub struct BarFit {
    /// The width of a button outside the transport.
    button_w: f32,
    pub gaps: Gaps,
    pub lcd_w: f32,
    /// The master meter's width; `None` when it has no room.
    pub meter_w: Option<f32>,
    /// The buttons that are in the overflow menu.
    pub hidden: Vec<BarItem>,
}

impl BarFit {
    pub fn shows(&self, item: BarItem) -> bool {
        !self.hidden.contains(&item)
    }

    /// The buttons of `group` that the bar shows.
    pub fn shown<'a>(&'a self, group: &'a [BarItem]) -> impl Iterator<Item = BarItem> + 'a {
        group.iter().copied().filter(|&item| self.shows(item))
    }

    /// The width of everything left and right of the LCD, the gaps included.
    pub fn sides(&self) -> (f32, f32) {
        let width = |group: &[BarItem], each: f32| self.shown(group).count() as f32 * each;
        let joined = |widths: &[f32], gap: f32| {
            let shown = widths.iter().filter(|&&w| w > 0.0);
            let n = shown.clone().count();
            shown.sum::<f32>() + gap * n.saturating_sub(1) as f32
        };
        let views = joined(
            &[
                width(&BarItem::VIEWS, self.button_w),
                width(&BarItem::PANES, self.button_w),
            ],
            self.gaps.views,
        );
        let transport = width(&BarItem::TRANSPORT, TRANSPORT_W);
        let left = EDGE + views + self.gaps.side + transport + LCD_GAP;
        let overflow = if self.hidden.is_empty() {
            0.0
        } else {
            BUTTON_W
        };
        let right = joined(
            &[
                width(&BarItem::MODES, self.button_w),
                width(&BarItem::CLICKS, self.button_w),
                self.meter_w.unwrap_or(0.0),
                width(&BarItem::LISTS, self.button_w),
                overflow,
            ],
            self.gaps.groups,
        );
        (left, LCD_GAP + right + EDGE)
    }

    /// The bar of a window `width` points wide with the LCD in `mode`.
    pub fn new(width: f32, mode: LcdMode, m: &Metrics) -> Self {
        let (least, floor) = lcd_widths(mode);
        let mut fit = BarFit {
            button_w: m.control_button_w,
            gaps: ROOMY,
            lcd_w: least,
            meter_w: Some(METER_MIN_W),
            hidden: Vec::new(),
        };
        let need = |fit: &BarFit, lcd: f32| {
            let (left, right) = fit.sides();
            left + lcd + right
        };
        if need(&fit, least) > width {
            fit.gaps = TIGHT;
        }
        for leaving in LEAVING {
            if need(&fit, least) <= width {
                break;
            }
            match leaving {
                Some(item) => fit.hidden.push(item),
                None => fit.meter_w = None,
            }
        }
        // What is left goes to the meter, up to a point, and to the LCD.
        if fit.meter_w.is_some() {
            fit.meter_w = Some(METER_MIN_W);
            let free = width - need(&fit, 0.0) + METER_MIN_W;
            let mut meter = (free - lcd_full(mode)).clamp(METER_WELL_W, METER_MAX_W);
            if free - meter < least {
                meter = (free - least).clamp(METER_MIN_W, METER_WELL_W);
            }
            fit.meter_w = Some(meter);
        }
        let free = width - need(&fit, 0.0);
        let most = if mode == LcdMode::Custom {
            LCD_MAX_W
        } else {
            least
        };
        fit.lcd_w = free.min(most).max(floor).floor();
        fit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(width: f32, mode: LcdMode) -> BarFit {
        BarFit::new(width, mode, &Metrics::LOGIC)
    }

    fn need(fit: &BarFit) -> f32 {
        let (left, right) = fit.sides();
        left + fit.lcd_w + right
    }

    #[test]
    fn every_mode_fits_every_width_from_the_smallest_window_up() {
        for mode in LcdMode::ALL {
            for width in (640..2600).step_by(2) {
                let width = width as f32;
                let fit = bar(width, mode);
                assert!(
                    need(&fit) <= width,
                    "{mode:?} {width}: {} {fit:?}",
                    need(&fit)
                );
                for item in [BarItem::Play, BarItem::Stop, BarItem::Record] {
                    assert!(fit.shows(item), "{mode:?} {width}: {item:?}");
                }
            }
        }
    }

    #[test]
    fn a_wide_bar_shows_everything_and_a_wider_one_no_more() {
        let wide = bar(1920.0, LcdMode::Custom);
        assert!(wide.hidden.is_empty());
        assert_eq!((wide.lcd_w, wide.meter_w), (LCD_MAX_W, Some(METER_MAX_W)));
        assert_eq!(bar(2560.0, LcdMode::Custom), wide);
        // The usual window has every column of the display.
        let usual = bar(1470.0, LcdMode::Custom);
        assert!(usual.hidden.is_empty());
        assert!(usual.lcd_w >= lcd_full(LcdMode::Custom), "{usual:?}");
    }

    #[test]
    fn narrowing_takes_columns_first_then_buttons_in_order_and_never_gives_back() {
        let medium = bar(1280.0, LcdMode::Custom);
        assert!(medium.hidden.is_empty(), "{medium:?}");
        assert!(medium.lcd_w < lcd_full(LcdMode::Custom));
        let small = bar(1024.0, LcdMode::Custom);
        assert_eq!(
            small.hidden,
            [
                BarItem::ToStart,
                BarItem::Capture,
                BarItem::Tuner,
                BarItem::Solo,
            ]
        );
        assert_eq!(small.meter_w, None);
        let mut hidden = 0;
        for width in (640..1400).rev() {
            let now = bar(width as f32, LcdMode::Custom).hidden.len();
            assert!(now >= hidden, "{width}");
            hidden = now;
        }
    }
}
