//! Several plug-in windows at once, for an interface that shows them (the simplest shows one,
//! the insert `MixerView::fx_window` names). `fx_window` stays what the rest of the program
//! asks with and names the window used last; [`PluginWindows::sync`] opens, moves and closes
//! windows to match it and the project.
//!
//! Logic's link modes: with Single (its Link button, on to start with) one window shows
//! whatever was opened last; with Off each plug-in gets a window; with Multi each window stays
//! on its slot's row and shows the selected track's plug-in there.

use crate::fx_ui::{forget_editor, EditorWindow};
use crate::mixer::edit::strip_inserts;
use crate::mixer::MASTER_STRIP;
use crate::model::{InsertId, Project};
use crate::plugin_history::SettingsHistory;
use crate::plugin_ui_prefs::PluginUiMode;

/// How plug-in windows follow what is opened and selected. One mode for the whole program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkMode {
    Off,
    #[default]
    Single,
    Multi,
}

impl LinkMode {
    pub const ALL: [LinkMode; 3] = [LinkMode::Off, LinkMode::Single, LinkMode::Multi];

    pub fn name(self) -> &'static str {
        match self {
            LinkMode::Off => "Off",
            LinkMode::Single => "Single",
            LinkMode::Multi => "Multi",
        }
    }
}

/// One open window.
#[derive(Clone, Debug)]
pub struct PluginWindow {
    /// What the window is known by while it is open, whatever it shows.
    pub key: u32,
    /// The strip and slot of its insert.
    pub strip: usize,
    pub slot: usize,
    pub id: InsertId,
    /// Controls or Editor, when chosen for this window.
    pub view: Option<PluginUiMode>,
    /// The header's Compare, Undo and Redo.
    pub history: SettingsHistory,
    /// A hosted plug-in's own window, when it was asked for.
    pub editor: Option<EditorWindow>,
    /// The text in the parameter search field of its Controls.
    pub search: String,
}

impl PluginWindow {
    fn new(key: u32, strip: usize, slot: usize, id: InsertId) -> Self {
        Self {
            key,
            strip,
            slot,
            id,
            view: None,
            history: SettingsHistory::default(),
            editor: None,
            search: String::new(),
        }
    }

    /// Shows the insert `id` at `strip` and `slot`: another insert starts the window afresh.
    fn retarget(&mut self, strip: usize, slot: usize, id: InsertId) {
        if !self.id.same(id) {
            self.drop_editor();
            *self = Self::new(self.key, strip, slot, id);
        }
        (self.strip, self.slot) = (strip, slot);
    }

    /// Closes the plug-in's own window, if this one had it up.
    fn drop_editor(&mut self) {
        forget_editor(&mut self.editor, None);
    }
}

#[derive(Default, Debug)]
pub struct PluginWindows {
    pub link: LinkMode,
    /// The open windows, the one used last at the end.
    open: Vec<PluginWindow>,
    /// The window `fx_window` names.
    current: Option<u32>,
    /// What `fx_window` was after the last [`PluginWindows::sync`].
    seen: Option<(usize, usize)>,
    /// A slot's menu asked for a window, with the view it asked for.
    asked: Option<Option<PluginUiMode>>,
    /// The window to bring to the front.
    raise: Option<u32>,
    /// The windows Show/Hide All Plug-in Windows put away.
    hidden: Vec<PluginWindow>,
    /// The selected track at the last sync, for Multi.
    selected: usize,
    keys: u32,
}

/// The identity of the insert in `slot` of `strip`.
fn id_at(p: &Project, (strip, slot): (usize, usize)) -> Option<InsertId> {
    if strip != MASTER_STRIP && strip >= p.tracks.len() {
        return None;
    }
    strip_inserts(p, strip).get(slot).map(|i| i.id)
}

/// Where the insert `id` is now, looking at `at` first: it may have moved in its strip or to
/// another, and its track may have moved.
fn find(p: &Project, id: InsertId, at: (usize, usize)) -> Option<(usize, usize)> {
    if id_at(p, at).is_some_and(|found| found.same(id)) {
        return Some(at);
    }
    let strips = (0..p.tracks.len()).chain([MASTER_STRIP]);
    strips
        .flat_map(|strip| {
            let slots = strip_inserts(p, strip).len();
            (0..slots).map(move |slot| (strip, slot))
        })
        .find(|&place| id_at(p, place).is_some_and(|found| found.same(id)))
}

impl PluginWindows {
    pub fn windows(&self) -> &[PluginWindow] {
        &self.open
    }

    pub fn get(&self, key: u32) -> Option<&PluginWindow> {
        self.open.iter().find(|w| w.key == key)
    }

    /// The window used last.
    pub fn current(&self) -> Option<u32> {
        self.current
    }

    /// A slot's menu asks for the window of what `fx_window` will name, showing `view`.
    pub fn ask(&mut self, view: Option<PluginUiMode>) {
        self.asked = Some(view);
    }

    /// The window to bring to the front, if one was asked for again.
    pub fn take_raise(&mut self) -> Option<u32> {
        self.raise.take()
    }

    pub fn get_mut(&mut self, key: u32) -> Option<&mut PluginWindow> {
        self.open.iter_mut().find(|w| w.key == key)
    }

    /// Follows the project and `fx_window`.
    pub fn sync(&mut self, p: &Project, fx_window: &mut Option<(usize, usize)>) {
        self.open.retain_mut(|w| {
            let place = find(p, w.id, (w.strip, w.slot));
            match place {
                Some((strip, slot)) => (w.strip, w.slot) = (strip, slot),
                None => w.drop_editor(),
            }
            place.is_some()
        });
        let asked = self.asked.take();
        if *fx_window != self.seen || asked.is_some() {
            match *fx_window {
                Some(at) => {
                    if let Some(id) = id_at(p, at) {
                        self.show(at, id, asked.flatten());
                    }
                }
                // A command closed the window used last.
                None => {
                    if let Some(key) = self.current.filter(|_| self.seen.is_some()) {
                        self.remove(key);
                    }
                }
            }
        }
        self.follow_selection(p);
        self.point_at_current(fx_window);
    }

    /// Opens a window on the insert `id` at `at`, or gives an open one that job.
    fn show(&mut self, at: (usize, usize), id: InsertId, view: Option<PluginUiMode>) {
        let shown = self.open.iter().position(|w| w.id.same(id));
        let reused = match shown {
            Some(found) => Some(found),
            None if self.link == LinkMode::Single => {
                let current = self.current;
                self.open
                    .iter()
                    .position(|w| Some(w.key) == current)
                    .or_else(|| self.open.len().checked_sub(1))
            }
            None => None,
        };
        let mut window = match reused {
            Some(found) => self.open.remove(found),
            None => {
                self.keys += 1;
                PluginWindow::new(self.keys, at.0, at.1, id)
            }
        };
        window.retarget(at.0, at.1, id);
        window.view = view.or(window.view);
        self.current = Some(window.key);
        self.raise = Some(window.key);
        self.open.push(window);
    }

    /// Multi: each window shows the selected track's plug-in of its own row.
    fn follow_selection(&mut self, p: &Project) {
        let selected = p.selected_track;
        let changed = std::mem::replace(&mut self.selected, selected) != selected;
        if !changed || self.link != LinkMode::Multi {
            return;
        }
        for w in &mut self.open {
            let slot = w.slot;
            if let Some(id) = id_at(p, (selected, slot)) {
                w.retarget(selected, slot, id);
            }
        }
        // Two windows of one row come to show the same plug-in: one is enough.
        let mut seen: Vec<InsertId> = Vec::new();
        self.open.retain_mut(|w| {
            let new = !seen.iter().any(|id| id.same(w.id));
            seen.push(w.id);
            if !new {
                w.drop_editor();
            }
            new
        });
    }

    fn remove(&mut self, key: u32) {
        self.open.retain_mut(|w| {
            if w.key == key {
                w.drop_editor();
            }
            w.key != key
        });
    }

    fn point_at_current(&mut self, fx_window: &mut Option<(usize, usize)>) {
        let current = self.current.and_then(|key| self.get(key));
        let current = current.or_else(|| self.open.last());
        let place = current.map(|w| (w.key, (w.strip, w.slot)));
        self.current = place.map(|(key, _)| key);
        *fx_window = place.map(|(_, at)| at);
        self.seen = *fx_window;
    }

    /// The window `key` was used: it is the one the commands act on.
    pub fn focus(&mut self, key: u32, fx_window: &mut Option<(usize, usize)>) {
        if self.current == Some(key) {
            return;
        }
        if let Some(at) = self.open.iter().position(|w| w.key == key) {
            let window = self.open.remove(at);
            self.open.push(window);
            self.current = Some(key);
            self.point_at_current(fx_window);
        }
    }

    /// The window `key` was closed.
    pub fn close(&mut self, key: u32, fx_window: &mut Option<(usize, usize)>) {
        self.remove(key);
        if self.current == Some(key) {
            self.current = None;
        }
        self.point_at_current(fx_window);
    }

    /// Show/Hide All Plug-in Windows, when there are several: they are put away and brought
    /// back as they were. Returns false when there is at most the one `fx_window` names, which
    /// the command handles itself.
    pub fn toggle_all(&mut self, fx_window: &mut Option<(usize, usize)>) -> bool {
        if self.open.len() > 1 {
            self.open.iter_mut().for_each(PluginWindow::drop_editor);
            self.hidden = std::mem::take(&mut self.open);
            self.current = None;
        } else if self.open.is_empty() && fx_window.is_none() && !self.hidden.is_empty() {
            self.open = std::mem::take(&mut self.hidden);
            self.current = None;
        } else {
            return false;
        }
        self.point_at_current(fx_window);
        true
    }
}

#[cfg(test)]
mod tests;
