//! Sizes as data, in points at 100 % (scaled by [`crate::dp`]). *Measured* means read on the same
//! picture as the theme, at about 1.08 pixels per point: the picture is a 14-inch MacBook Pro
//! screen, so that scale is itself an estimate and each size is good to 1 or 2 points.

use gpui::Global;

/// The sizes of the interface. Each value below says what was read on the picture before it.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub control_bar_h: f32,
    pub control_group_h: f32,
    pub control_button_w: f32,
    pub lcd_h: f32,
    pub lcd_max_w: f32,
    pub lcd_min_w: f32,
    pub master_meter_w: f32,
    pub toolbar_h: f32,
    pub popup_h: f32,
    pub ruler_h: f32,
    pub marker_h: f32,
    pub header_w: f32,
    pub track_h: f32,
    pub mixer_label_w: f32,
    pub strip_w: f32,
    pub slot_h: f32,
    pub slot_pitch: f32,
    pub name_block_h: f32,
    pub fader_cap_w: f32,
    pub fader_cap_h: f32,
    pub inspector_w: f32,
    /// The bottom pane's share of the window's height, and its limits.
    pub pane_share: f32,
    pub pane_min_h: f32,
    pub pane_max_h: f32,
    pub radius: f32,
    pub text: f32,
}

impl Metrics {
    pub const LOGIC: Metrics = Metrics {
        // Measured: 61, 25, 29 and 42.
        control_bar_h: 60.0,
        control_group_h: 26.0,
        control_button_w: 30.0,
        lcd_h: 42.0,
        // Estimated: Logic's custom LCD on the picture is 600 wide, with more figures than ours.
        lcd_max_w: 440.0,
        lcd_min_w: 250.0,
        // Measured: 124, 31 to 33, 19, 17 and 16.
        master_meter_w: 124.0,
        toolbar_h: 32.0,
        popup_h: 20.0,
        ruler_h: 18.0,
        marker_h: 16.0,
        // Measured: 168 (the picture's headers are narrow, Logic lets the user drag them) and 43.
        header_w: 172.0,
        track_h: 44.0,
        // Measured: 51, 69, 14, 15, 41, 15 and 30.
        mixer_label_w: 51.0,
        strip_w: 69.0,
        slot_h: 14.0,
        slot_pitch: 15.0,
        name_block_h: 41.0,
        fader_cap_w: 15.0,
        fader_cap_h: 30.0,
        // Estimated: the current app's inspector width.
        inspector_w: 180.0,
        // Estimated, all of them.
        pane_share: 0.45,
        pane_min_h: 360.0,
        pane_max_h: 480.0,
        radius: 4.0,
        text: 11.5,
    };
}

impl Global for Metrics {}
