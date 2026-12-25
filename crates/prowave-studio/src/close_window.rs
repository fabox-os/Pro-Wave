//! File > Close (Logic: ⌘W): closes the window opened last; with no window open, the project,
//! after the "save changes?" question, as File > Close Project does.
use crate::file_commands::FileCmd;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::keys::Shortcut;
use crate::menu_features::Feature;
use crate::menu_features::WindowId;
use crate::ViewState;

macro_rules! flag {
    ($($field:ident).+) => {
        Closable {
            open: |s| s.$($field).+,
            close: |s| s.$($field).+ = false,
        }
    };
}

macro_rules! option {
    ($($field:ident).+) => {
        Closable {
            open: |s| s.$($field).+.is_some(),
            close: |s| s.$($field).+ = None,
        }
    };
}

const LABELS: &[&str] = &["Close"];

struct Closable {
    open: fn(&ViewState) -> bool,
    close: fn(&mut ViewState),
}

/// The windows that can be closed.
const WINDOWS: &[Closable] = &[
    option!(mixer.fx_window),
    option!(mixer.auto_editor.track),
    flag!(show_plugin_manager),
    flag!(key_commands.open),
    flag!(show_midi_fx),
    option!(settings_tab),
    flag!(show_colors),
    flag!(show_groups),
    flag!(show_undo_history),
    option!(show_drum_machine),
    option!(show_deepwater),
    option!(instruments.sampler),
    option!(instruments.quick),
    option!(instruments.kit),
    flag!(lantern.open),
    flag!(tidegauge.open),
    flag!(chartroom.open),
    flag!(skimmer.open),
    flag!(shelf.open),
    flag!(capstone.open),
    flag!(crest.open),
    flag!(typing.open),
    flag!(ripple.open),
    flag!(transform.open),
    option!(sysex_entry),
    option!(logicx_report),
    flag!(show_quick_help),
    flag!(aria.open),
    Closable {
        open: |s| s.file_menu.alternatives.list_open(),
        close: |s| s.file_menu.alternatives.close_list(),
    },
    Closable {
        open: |s| s.lookout.is_open(),
        close: |s| s.lookout.close(),
    },
    Closable {
        open: |s| s.file_menu.library.is_open(),
        close: |s| s.file_menu.library.close(),
    },
];

/// Which windows are open, in the order they were opened.
#[derive(Default)]
pub struct State {
    opened: Vec<usize>,
}

/// Brings the order up to date with what is open.
pub fn track(s: &mut ViewState) {
    let mut opened = std::mem::take(&mut s.file_menu.close.opened);
    opened.retain(|&i| WINDOWS.get(i).is_some_and(|w| (w.open)(s)));
    for (i, w) in WINDOWS.iter().enumerate() {
        if (w.open)(s) && !opened.contains(&i) {
            opened.push(i);
        }
    }
    s.file_menu.close.opened = opened;
}

pub fn close(s: &mut ViewState) {
    track(s);
    match s.file_menu.close.opened.pop().and_then(|i| WINDOWS.get(i)) {
        Some(w) => (w.close)(s),
        None => s.file_cmd = Some(FileCmd::Close),
    }
}

pub const FEATURE: Feature = Feature {
    labels: LABELS,
    apply: |_, _, s| close(s),
    shortcut: |_| Some(Shortcut::new(Modifiers::COMMAND, Key::W)),
    window: Some(WindowId::CloseWindow),
    ..Feature::NONE
};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
