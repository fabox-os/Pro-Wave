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
    pub master_meter_h: f32,
    pub toolbar_h: f32,
    /// The Toolbar under the control bar (View > Show Toolbar).
    pub app_toolbar_h: f32,
    pub popup_h: f32,
    pub ruler_h: f32,
    pub marker_h: f32,
    pub header_w: f32,
    pub track_h: f32,
    /// The global tracks: Arrangement, Marker, Signature and Chord, the Movie track and the
    /// Tempo track, and the room left of their names.
    pub global_h: f32,
    pub global_movie_h: f32,
    pub global_tempo_h: f32,
    pub global_inset: f32,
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
    /// Height of the menu bar drawn in the window.
    pub menu_bar_h: f32,
    /// Height of a menu entry and of a heading.
    pub menu_row_h: f32,
    /// Height of the block of a separator, its 1 point line in the middle.
    pub menu_separator_h: f32,
    /// Room above the first and below the last entry.
    pub menu_pad: f32,
    pub menu_radius: f32,
    /// From the menu's edge to the highlight, and the highlight's corners.
    pub menu_hot_inset: f32,
    pub menu_hot_radius: f32,
    /// From the menu's edge to the text, the key command's right edge and a separator's ends.
    pub menu_inset: f32,
    /// The column of check marks, in menus that have any.
    pub menu_check_w: f32,
    /// The least room between a title and its key command or chevron.
    pub menu_key_gap: f32,
    pub menu_min_w: f32,
    pub menu_text: f32,
    /// The room a menu keeps to the window's edges.
    pub menu_margin: f32,
    /// Height of a one-line text field, and the room left and right of its text.
    pub field_h: f32,
    pub field_pad: f32,
    /// Width of a scrollbar's track, and the shortest its thumb gets.
    pub scrollbar_w: f32,
    pub thumb_min: f32,
    /// Height of a table's rows and of its header.
    pub row_h: f32,
    pub table_head_h: f32,
    /// The Piano Roll: its row of tabs, the inspector at its left, the keys, the ruler, the
    /// strip with the region's name, and the lane under the notes (a share of the editor's
    /// height, within its limits).
    pub piano_tab_h: f32,
    pub piano_inspector_w: f32,
    pub piano_keys_w: f32,
    pub piano_ruler_h: f32,
    pub piano_strip_h: f32,
    pub piano_lane_share: f32,
    pub piano_lane_min_h: f32,
    pub piano_lane_max_h: f32,
    /// A plug-in window's header: the height of each of its two rows, of the buttons in them,
    /// the widths of the View pop-up and the Link button, the room between buttons, and the
    /// foot with the plug-in's name.
    pub plugin_row_h: f32,
    pub plugin_button_h: f32,
    pub plugin_view_w: f32,
    pub plugin_link_w: f32,
    pub plugin_gap: f32,
    pub plugin_foot_h: f32,
    /// The Library pane at the left, and the browser at the right.
    pub library_w: f32,
    pub browser_w: f32,
    /// A row of the Library's lists, and of a browser's.
    pub library_row_h: f32,
    pub browser_row_h: f32,
    /// The search field of the Library and of the browsers.
    pub search_h: f32,
}

impl Metrics {
    pub const LOGIC: Metrics = Metrics {
        // Measured: 59, 26 to 28, 29, 42 and 19. The widths of the control bar's groups and of
        // the LCD's columns are in the shell's `control_bar::fit`.
        control_bar_h: 60.0,
        control_group_h: 26.0,
        control_button_w: 30.0,
        lcd_h: 42.0,
        master_meter_h: 19.0,
        // Measured: 31 to 33, 19, 17 and 16.
        toolbar_h: 32.0,
        // Estimated: no public picture of Logic's Toolbar was read.
        app_toolbar_h: 44.0,
        popup_h: 20.0,
        ruler_h: 18.0,
        marker_h: 16.0,
        // Measured: 168 (the picture's headers are narrow, Logic lets the user drag them) and 43.
        header_w: 172.0,
        track_h: 44.0,
        // Measured on the Global Tracks Configuration picture of Apple's Logic Pro User Guide
        // (support.apple.com, "Show and hide global tracks in Logic Pro for Mac", fetched
        // 2026-12-24; not in this repository), at about 1.8 pixels per point: rows 23 to 24,
        // names 17 from the edge. The picture's Tempo track is 86 high; Logic lets it be
        // dragged, and it keeps the egui app's 46 here. The movie track is the egui app's.
        global_h: 24.0,
        global_movie_h: 44.0,
        global_tempo_h: 46.0,
        global_inset: 17.0,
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
        // Estimated: macOS's menu bar on a screen without a notch.
        menu_bar_h: 24.0,
        // Measured on Apple's guideline pictures (see `theme.rs`): entries 24 apart, a
        // separator adds 11, 5 above the first entry, corners of about 8, text 16 from the edge
        // (35 with the check column), key commands end 15.5 from the right edge, 13 point text
        // (from its capital height).
        menu_row_h: 24.0,
        menu_separator_h: 11.0,
        menu_pad: 5.0,
        menu_radius: 8.0,
        menu_inset: 16.0,
        menu_check_w: 19.0,
        menu_text: 13.0,
        // Estimated: no picture shows a highlight; the gap, width and margin are chosen.
        menu_hot_inset: 5.0,
        menu_hot_radius: 4.0,
        menu_key_gap: 28.0,
        menu_min_w: 140.0,
        menu_margin: 5.0,
        // Estimated, all of them: macOS's small field, its scrollbar and a compact list.
        field_h: 20.0,
        field_pad: 5.0,
        scrollbar_w: 11.0,
        thumb_min: 24.0,
        row_h: 18.0,
        table_head_h: 20.0,
        // Measured on the Piano Roll pictures of Apple's Logic Pro User Guide
        // (support.apple.com, "Automation/MIDI area in the Piano Roll Editor", fetched
        // 2026-12-24; not in this repository), taken at about one pixel per point: tabs 30,
        // inspector 224, keys 33, ruler 20, region strip 19.
        piano_tab_h: 28.0,
        piano_inspector_w: 224.0,
        piano_keys_w: 34.0,
        piano_ruler_h: 20.0,
        piano_strip_h: 19.0,
        // Estimated: Logic lets the lane be dragged.
        piano_lane_share: 0.28,
        piano_lane_min_h: 72.0,
        piano_lane_max_h: 150.0,
        // Measured on the View pop-up and Link pictures of Apple's Logic Pro User Guide ("Work
        // in the plug-in window in Logic Pro for Mac", fetched 2026-12-24; not in this
        // repository), taken at about 1.7 pixels per point (from the text's size): the pop-up 77
        // by 22, the Link button 29 wide, 9 apart. The rows and the foot are estimated.
        plugin_row_h: 32.0,
        plugin_button_h: 22.0,
        plugin_view_w: 78.0,
        plugin_link_w: 29.0,
        plugin_gap: 9.0,
        plugin_foot_h: 24.0,
        // Measured on the pictures named at the theme's browser colours, taken at two pixels
        // per point: the Library's rows 20, the File Browser's 22.5, the search fields 22. The
        // Library is 327 wide and the browsers 408 in those pictures, which show them widened;
        // the widths here are the egui app's (290) and an estimate.
        library_w: 290.0,
        browser_w: 300.0,
        library_row_h: 20.0,
        browser_row_h: 22.0,
        search_h: 22.0,
    };
}

impl Global for Metrics {}
