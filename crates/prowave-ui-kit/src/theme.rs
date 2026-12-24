//! Colours as data. Each one says where it comes from: *measured* on Apple's public Logic Pro 11
//! screenshot of the Mixer and Tracks area (apple.com/logic-pro, "mixing" picture, fetched
//! 2026-12-23; the image is not in this repository), or *estimated* (not visible there; from the
//! current egui theme or chosen to match).

use gpui::{Global, Rgba};

/// An opaque colour from `0xRRGGBB`.
pub const fn hex(rgb: u32) -> Rgba {
    Rgba {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

macro_rules! theme {
    ($($(#[$doc:meta])* $name:ident: $rgb:literal,)+) => {
        /// The colours of the interface.
        #[derive(Clone, Copy, Debug)]
        pub struct Theme {
            $($(#[$doc])* pub $name: Rgba,)+
        }

        impl Theme {
            /// The Logic Pro 11 look.
            pub const LOGIC: Theme = Theme { $($name: hex($rgb)),+ };

            /// Every colour with its name, for the gallery.
            pub fn swatches(&self) -> Vec<(&'static str, Rgba)> {
                vec![$((stringify!($name), self.$name)),+]
            }
        }
    };
}

theme! {
    // Control bar (measured).
    control_bar: 0x9b9b9b,
    control_group: 0x929292,
    control_selected: 0x5c5c5c,
    control_icon: 0x333333,
    control_icon_selected: 0xf0f0f0,
    control_line: 0x6e6e6e,
    play_on: 0x178127,
    record: 0xcc291a,
    lcd_bg: 0x21222a,
    lcd_text: 0xdde6f7,
    /// The small captions under the LCD's figures (estimated).
    lcd_label: 0x8a93a6,
    lcd_dim: 0x3a3d46,
    /// The line between two columns of the LCD (estimated).
    lcd_line: 0x33353e,
    /// The LCD while recording, red as in the egui app.
    lcd_rec_bg: 0x130a0a,
    lcd_rec_text: 0xf46256,
    lcd_rec_label: 0xaa3e36,
    lcd_rec_dim: 0x541e1c,
    /// A CPU or disk meter at nine tenths and above (the egui app's).
    load_high: 0xe04030,
    /// The Record button while recording, and Cycle and Low Latency Mode when on (the egui
    /// app's colours; none is lit on a public picture).
    record_on: 0xa51a16,
    cycle_on: 0xe8a62a,
    low_latency_on: 0xd88020,
    /// Count-in and the metronome when on. Measured on the main window picture of Apple's Logic
    /// Pro User Guide ("Main window interface", fetched 2026-12-24; not in this repository).
    click_on: 0x7e31a6,

    // Tracks area (measured, except the grid lines).
    toolbar: 0x3f3f3f,
    button: 0x4f4f4f,
    button_line: 0x333333,
    button_on: 0x2365b1,
    ruler: 0x2d2d2d,
    ruler_text: 0xc8c8c8,
    ruler_tick: 0x6a6a6a,
    marker_lane: 0x2d3e52,
    header: 0x4d4d4d,
    header_line: 0x333333,
    header_button: 0x5c5c5c,
    grid: 0x282a2c,
    /// Estimated.
    grid_line: 0x3b3f42,
    /// Estimated.
    grid_beat: 0x323537,
    playhead: 0xa8b0c8,
    /// The lane of a selected track (estimated).
    lane_selected: 0x303234,
    /// The band over a track stack's tracks in its parent's lane (estimated).
    stack_band: 0x5d526e,
    /// The ruler over the selected region (estimated; Logic turns it gold).
    ruler_selection: 0xa97e19,
    focus_line: 0x74acf4,

    // Global tracks and automation (from the egui theme, except as said).
    /// A time signature's block, and its left edge (estimated).
    signature_block: 0x5a6a8c,
    signature_edge: 0x9aaacc,
    /// A chord's block, and a selected one.
    chord_block: 0x2e7d7a,
    chord_block_selected: 0x46a8a4,
    /// The tempo line and its points.
    tempo_line: 0x5fc86a,
    /// An automation curve of a track, of a region, and of a lane without points.
    automation_curve: 0xf0c040,
    automation_region: 0x60d0f0,
    automation_idle: 0x909090,
    /// The curves of the Automation editor: volume, pan, other parameters and the place in
    /// the room.
    editor_volume: 0x6cd05a,
    editor_pan: 0x5aa8f0,
    editor_param: 0xe69a2e,
    editor_position: 0x50d2c8,
    editor_bg: 0x242424,

    // Mixer (measured).
    mixer_bg: 0x4d4d4d,
    strip_line: 0x3f3f3f,
    label: 0xb0b0b0,
    slot_empty: 0x474747,
    slot_input: 0x555555,
    slot_output: 0x5b5b5b,
    insert: 0x2066ac,
    field: 0x323232,
    group_text: 0xaa9443,
    meter_bg: 0x2f2f2f,
    meter_green: 0x3ed157,
    peak_green: 0x58a068,
    pan_dot: 0x4fd766,
    fader_track: 0x303030,
    fader_cap: 0xb0b4b3,
    fader_cap_dark: 0x6f7272,
    strip_audio: 0x315bd1,
    strip_output: 0x1197bf,
    strip_master: 0x8a3fc8,
    armed_green: 0x41d859,

    // Controls. The lit states are not visible on the public pictures: they come from the egui
    // theme (estimated).
    mute_on: 0x3b8ce6,
    solo_on: 0xe6c22e,
    solo_ink: 0x000000,
    arm_on: 0xe03a30,
    monitor_on: 0xe88a2c,
    /// Measured on the narrow Mixer picture of the same page.
    knob_body: 0x868686,
    /// Measured: the light falling on the top of a knob.
    knob_light: 0xa2a2a2,
    /// Measured.
    knob_ring: 0x313131,
    knob_mark: 0x1c1c1c,
    /// Meter segments above -6 dB and above 0 dB (estimated).
    meter_yellow: 0xd8d03a,
    meter_red: 0xe83a2c,
    meter_off: 0x707070,
    /// Measured.
    slot_instrument: 0x267933,
    /// Measured: a bypassed effect's slot.
    slot_bypassed: 0x5f5f5f,
    /// A plug-in that is not installed (estimated).
    slot_missing: 0xe08a1c,
    /// A compressor's gain reduction at the top of a strip (estimated).
    gain_reduction: 0xe6a02a,
    /// The curve of the EQ thumbnail (estimated).
    eq_curve: 0x8ab8f0,
    /// The automation modes of a strip, as the egui app colours them (estimated).
    auto_read: 0x6cd05a,
    auto_touch: 0xe69a2e,
    auto_touch_held: 0xffa83c,
    auto_write: 0xff5a4a,
    auto_output: 0xa89cf2,
    auto_output_line: 0x6a5ac0,
    /// The puck of the 3D panner (estimated).
    atmos_puck: 0x50d2c8,
    /// The width ring when the two sides are swapped (estimated).
    width_swapped: 0xf09028,
    fader_edge: 0x262626,
    fader_shine: 0xd4d6d6,
    thumb: 0x8a8a8a,
    /// The floating value shown while a control is dragged (estimated).
    drag_label: 0x161616,

    // Text fields, scrollbars and tables (estimated, all of them).
    /// The blue behind selected text, as macOS tints it in a dark window.
    text_selection: 0x3f638b,
    caret: 0xf4f4f4,
    /// A scrollbar's thumb.
    scroll_thumb: 0x8c8c8c,
    /// Every other row of a table.
    row_alt: 0x2b2b2d,
    row: 0x252527,
    row_selected: 0x2a5599,

    // Plug-in windows. *Measured* on the pictures of the plug-in window of Apple's Logic Pro
    // User Guide ("Work in the plug-in window in Logic Pro for Mac", fetched 2026-12-24; not in
    // this repository) unless it says estimated.
    /// The header, the buttons of its first row and the darker ones, and the title bar.
    plugin_header: 0x1f1f1f,
    plugin_button: 0x434444,
    plugin_button_dim: 0x303030,
    /// The body under the header (estimated).
    plugin_body: 0x2a2a2c,
    /// A dark field or well in the body (estimated).
    plugin_well: 0x151618,
    /// The fine line round a well and the grid in it (estimated).
    plugin_line: 0x35363a,
    plugin_grid: 0x26282d,
    /// The Link button when linked to one window, and by rows (the guide says purple and
    /// yellow; the shades are estimated).
    link_single: 0x7a5bd0,
    link_multi: 0xc9a227,
    /// The Channel EQ's display: its top and bottom, and the curve.
    eq_display_top: 0x0a1118,
    eq_display_bottom: 0x1d3249,
    eq_display_curve: 0x7190b4,
    /// The accents of the effect families (the egui app's).
    family_eq: 0x6fb2ff,
    family_dynamics: 0xe8b45a,
    family_space: 0xa98bf5,
    family_time: 0x8f9cff,
    family_drive: 0xe07a5f,
    family_filter: 0x5fd1c5,
    family_pitch: 0x7cd97a,
    /// The pointer of the Compressor's knobs, and its gold (the egui app's).
    knob_pointer: 0x3a9cff,
    compressor_gold: 0xf0b84a,

    // The Library and the browsers. *Measured* on the pictures of the Library, the Loop
    // Browser, the File Browser and the Project Audio Browser of Apple's Logic Pro User Guide
    // for version 11 (support.apple.com, fetched 2026-12-24; not in this repository), unless it
    // says estimated.
    /// The Library's header, and its lists.
    browser_head: 0x313131,
    browser_list: 0x3d3d3d,
    /// A chosen row of the Library.
    browser_picked: 0x535353,
    /// A row under the pointer (estimated).
    browser_hover: 0x474747,
    /// The header of a list's columns, and the browsers' footer.
    browser_bar: 0x474747,
    /// The chosen row of the Loop Browser, and its lit tab.
    browser_selected: 0x2d6199,
    browser_tab: 0x276eb8,
    /// A keyword button of the Loop Browser.
    browser_keyword: 0x4e4e4e,
    browser_search: 0x3b3b3b,
    /// The squares of software instrument loops and of audio loops.
    loop_green: 0x43954f,
    loop_blue: 0x3a6698,
    // The Drum Vault, from the egui app's window (not Logic's).
    vault_bg: 0x0c121b,
    vault_chip: 0x101823,
    vault_line: 0x243344,
    vault_accent: 0x2cc4e0,
    vault_faint: 0x5d6a78,
    /// The Project Chooser, in the egui app's colors.
    chooser_bg: 0x262628,
    chooser_side: 0x2f2f32,
    chooser_tile: 0x3a3a3d,
    chooser_accent: 0x2f6fd8,

    // Shared.
    text: 0xf0f0f0,
    text_dim: 0x9a9a9a,
    /// The inspector (estimated; Logic draws it like the track headers).
    inspector: 0x4a4a4a,
    inspector_head: 0x575757,
    // The Piano Roll. *Measured* on the pictures of Apple's Logic Pro User Guide
    // (support.apple.com, "Automation/MIDI area in the Piano Roll Editor", fetched 2026-12-24;
    // not in this repository) unless it says estimated.
    /// The row of a white key, and of a black one.
    roll_white: 0x232323,
    roll_black: 0x0f0f0f,
    /// The line under each B, between the octaves (estimated).
    roll_octave: 0x3a3a3a,
    /// The grid lines between the beats' divisions, on the beats and on the bars (the last
    /// two estimated).
    roll_sub: 0x1b1b1b,
    roll_beat: 0x2a2a2a,
    roll_bar: 0x4a4a4a,
    roll_ruler: 0x303030,
    key_white: 0xd9d9db,
    key_black: 0x232323,
    /// The line between two white keys (estimated).
    key_line: 0x8a8a8c,
    /// A key that sounds.
    key_held: 0x6496d2,
    /// A selected note.
    note_selected: 0xfeffc3,
    /// The Time Handles (estimated: the egui app's).
    note_handle: 0xf09620,
    /// The lane's line and dots (estimated: the egui app's).
    lane_line: 0x73c571,
    lane_dot: 0x60e751,
    /// The line between two panes.
    split: 0x161616,

    // The Score Editor. *Measured* on the two Score Editor pictures of Apple's Logic Pro User
    // Guide (support.apple.com, "Logic Pro Score Editor interface" and "Overview of the Score
    // Editor", version 11, fetched 2026-12-24; not in this repository) unless it says
    // estimated.
    /// The paper the region's bars and the pages are on, and the ground round it.
    score_paper: 0xfffff2,
    score_ground: 0xbfbfb7,
    score_ink: 0x000000,
    score_staff: 0x333333,
    /// Bar numbers and the hint (estimated).
    score_dim: 0x55554f,
    /// The names of the Chord track (estimated).
    score_chord: 0x14605c,
    score_playhead: 0x76f68d,
    /// A selected note head, and its duration bar (estimated).
    score_selected: 0x1f6fe0,
    score_duration: 0x2f9e48,
    /// The ruler of a page in page view (estimated).
    score_ruler: 0xd9d9d0,

    // The Step Sequencer and Drummer Editor. *Measured* on the Step Sequencer pictures of
    // Apple's Logic Pro User Guide ("Step Sequencer in Logic Pro for Mac" and the edit mode and
    // subrow pages, version 11, fetched 2026-12-24; not in this repository) unless it says
    // estimated.
    step_bg: 0x262626,
    /// The name of the row the step cursor is on.
    step_selected: 0x404040,
    /// The name of another row (estimated).
    step_name: 0x333333,
    /// A step that is on and one that is off, for the kick, the snare, the hi-hats and the toms.
    step_kick: 0xdb00a9,
    step_kick_off: 0x34102b,
    step_snare: 0xd67700,
    step_snare_off: 0x32240f,
    step_hat: 0x00cdcb,
    step_hat_off: 0x023130,
    step_tom: 0x00cd00,
    step_tom_off: 0x023114,
    /// The rows of an instrument that is no drum kit (estimated).
    step_note: 0x0a8ee0,
    step_note_off: 0x0a2236,
    /// A figure of a step that is not its velocity, such as its gate (the egui app's).
    step_value: 0x3ca8d8,

    // The Audio Track Editor. *Measured* on the Audio Track Editor and Flex Pitch pictures of
    // Apple's Logic Pro User Guide (version 11, fetched 2026-12-24; not in this repository).
    audio_bg: 0x274160,
    audio_wave: 0xcce5fe,
    audio_grid: 0x26405e,
    audio_ruler: 0x303030,
    /// The rows of the pitch grid, for the white and the black keys.
    pitch_row: 0x212429,
    pitch_row_black: 0x0f1215,
    pitch_note: 0x304d6c,
    pitch_note_selected: 0x5eacff,

    // The Smart Tempo Editor. *Measured* on the Smart Tempo editor picture of Apple's Logic
    // Pro User Guide (version 11, fetched 2026-12-24; not in this repository).
    tempo_ground: 0x162330,
    tempo_wave: 0x3d6794,
    tempo_ruler: 0x141414,
    tempo_downbeat: 0xf09330,
    /// The tempo curve (the egui app's).
    tempo_curve: 0x6cd87a,

    // The Step Editor. *Measured* on the Step Editor picture of Apple's Logic Pro User Guide
    // (version 11, fetched 2026-12-24; not in this repository).
    lanes_bg: 0x1d1d1d,
    lanes_bar: 0x1a9a2d,
    lanes_name_selected: 0x1e812a,

    // Menus. *Measured* on Apple's Human Interface Guidelines menu pictures (developer.apple.com,
    // "menus-groups-visual-treatment" and "menus-toggled-item", dark, fetched 2026-12-23; not in
    // this repository). They show a later macOS than Logic Pro 11 runs on.
    /// Measured.
    menu: 0x2d2d2d,
    /// Measured: the fine edge round a menu.
    menu_line: 0x585858,
    /// Measured.
    menu_separator: 0x414141,
    /// Measured.
    menu_text: 0xffffff,
    /// Measured: key commands and submenu chevrons.
    menu_dim: 0x7a7a7a,
    /// An entry that cannot be chosen (estimated).
    menu_disabled: 0x6b6b6b,
    /// The highlighted entry (estimated: the egui app's).
    menu_hot: 0x2f6fd8,
    /// The text of the highlighted entry.
    menu_hot_text: 0xffffff,
    /// The menu bar drawn in the window where there is no system one (estimated).
    menu_bar: 0x282828,
    /// The title under the pointer or whose menu is open (estimated).
    menu_bar_hot: 0x55555a,
    /// An error or a note after the menus (the egui app's warning orange).
    status: 0xffb040,
    /// Estimated.
    tooltip: 0x3a3a3c,
    /// Estimated.
    tooltip_line: 0x58585a,
}

impl Theme {
    /// The same with macOS's light menus and menu bar, which Option-click on Smart Controls
    /// asks for (the egui app's colours).
    pub fn with_light_menus(self) -> Theme {
        Theme {
            menu: hex(0xececec),
            menu_line: hex(0xc8c8ca),
            menu_separator: hex(0xd2d2d4),
            menu_text: hex(0x1d1d1f),
            menu_dim: hex(0x8a8a8e),
            menu_disabled: hex(0xa8a8aa),
            menu_hot: hex(0x2f7bf6),
            menu_bar: hex(0xf5f5f5),
            menu_bar_hot: hex(0xd8d8da),
            ..self
        }
    }
}

impl Global for Theme {}
