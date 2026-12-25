//! What every Pro Wave view is drawn with: colours and sizes as data, lengths that scale with the
//! interface, the embedded fonts, our own icons, the controls, the menus and tooltips, text
//! fields, scrolling, lists and tables, panel windows, the window controls where the system has
//! none, and screenshots with no display server.

mod assets;
mod chrome;
mod control;
mod icon;
mod list;
mod menu;
mod metrics;
mod panel;
mod scale;
mod scroll;
mod table;
mod text_field;
mod theme;
mod tooltip;
mod words;

#[cfg(all(feature = "headless", any(target_os = "linux", target_os = "freebsd")))]
pub mod headless;

pub use assets::{load_fonts, Assets, FONT_FAMILY};
pub use chrome::{panel_inset, resize_edges, set_window_chrome, ChromeLabels, WindowChrome};
pub use control::button::{Button, ButtonLook};
pub use control::drag_value::DragValue;
pub use control::fader::{Fader, Slider, SliderLook};
pub use control::knob::Knob;
pub use control::meter::{Meter, MeterBallistics, PeakReadout, HOLD_FALL_DB_PER_S, SILENCE_DB};
pub use control::node::{Node, NodeEdit};
pub use control::pad::{Pad, PadEvent, DRAG_AFTER};
pub use control::slot::{Slot, SlotEvent, SlotState, SlotTone};
pub use control::splitter::Splitter;
pub use control::{Edit, Grow, Preview, Taper};
pub use icon::{icon, Icon};
pub use list::{list_scroll, virtual_list};
pub use menu::bar::{MenuBar, MenuBarEvent};
pub use menu::button::MenuButton;
pub use menu::host::MenuHost;
pub use menu::native::{bind_menu_keys, system_menus, MenuCommand, MenuUnavailable};
pub use menu::place::{Anchoring, Target};
pub use menu::popup::{MenuEvent, MenuSpec, PopupMenu};
pub use menu::system::use_system_popups;
pub use menu::{MenuEntry, MenuItem, Submenu};
pub use metrics::Metrics;
pub use panel::{window_app_id, PanelEvent, PanelMode, PanelSpec, Panels};
pub use scale::{dp, set_ui_scale, DpStyled, Painter};
pub use scroll::{scroll_area, scrollbar, scrollbar_at, ScrollAxes, ScrollAxis, Scrollbar};
pub use table::{Column, Selection, Table, TableEvent, DRAG_STEP};
pub use text_field::{
    in_text_field, typing_in_field, CommitBy, TextField, TextFieldEvent, TEXT_CONTEXT,
};
pub use theme::{hex, Theme};
pub use tooltip::tooltip;
pub use words::set_translator;

use gpui::App;

/// Loads the fonts and installs the theme and metrics. Call it once, before the first window;
/// the application must also have been given [`Assets`] so that the icons are found.
pub fn init(cx: &mut App) {
    load_fonts(cx);
    cx.set_global(Theme::LOGIC);
    cx.set_global(Metrics::LOGIC);
}
