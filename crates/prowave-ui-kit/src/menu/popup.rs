//! An open menu: the pointer, the keys and its submenus. It takes the keyboard focus while it is
//! open and gives it back when it closes. `panel.rs` draws it.
//!
//! The keys are macOS's: the arrows move without going round, Right opens a submenu and Left
//! closes it, Return and Space choose, Escape closes one level, and typing goes to the title
//! that starts so.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Context, EventEmitter, FocusHandle, KeyDownEvent, Pixels, Point, ScrollHandle, SharedString,
    Task, Window,
};

use super::place::{content_height, row_height, row_top, Anchoring};
use super::{step, typed_match, MenuEntry};
use crate::Metrics;

/// How long the pointer rests on an entry before a submenu opens or closes (estimated).
pub(crate) const SUBMENU_DELAY: Duration = Duration::from_millis(150);
/// How long after a key what is typed starts again.
const TYPING: Duration = Duration::from_millis(1000);
/// How far the pointer must move for a release to choose, so that the click that opened a menu
/// under the pointer does not choose with it.
const MOVED: f32 = 4.0;

/// What an open menu tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEvent {
    /// This entry was chosen; the menu is closed.
    Picked(SharedString),
    /// Closed with nothing chosen.
    Closed,
    /// Left (-1) or Right (1) with no submenu that way: a menu bar opens its neighbour.
    Move(isize),
}

/// One menu of the stack: the first, or a submenu.
pub(crate) struct Level {
    pub entries: Rc<[MenuEntry]>,
    pub highlighted: Option<usize>,
    /// The pointer set the highlight, so it goes when the pointer leaves.
    by_pointer: bool,
    /// The row of the level above that opened it.
    pub from: usize,
    pub scroll: ScrollHandle,
    /// The height it was last drawn with.
    pub height: Cell<Pixels>,
}

impl Level {
    fn new(entries: Rc<[MenuEntry]>, from: usize) -> Self {
        Self {
            entries,
            highlighted: None,
            by_pointer: false,
            from,
            scroll: ScrollHandle::new(),
            height: Cell::new(Pixels::ZERO),
        }
    }
}

impl Level {
    /// Highlights an entry from the keyboard or the program.
    fn light(&mut self, index: Option<usize>) {
        self.highlighted = index;
        self.by_pointer = false;
    }
}

/// What to open.
#[derive(Clone, Debug)]
pub struct MenuSpec {
    pub entries: Vec<MenuEntry>,
    pub anchoring: Anchoring,
    /// Where the layer that catches the clicks outside starts: below a menu bar, so that its
    /// titles still work.
    pub backdrop_top: Pixels,
}

impl MenuSpec {
    pub fn new(entries: Vec<MenuEntry>, anchoring: Anchoring) -> Self {
        Self {
            entries,
            anchoring,
            backdrop_top: Pixels::ZERO,
        }
    }
}

/// An open menu. Draw it anywhere: it places itself in the window.
pub struct PopupMenu {
    pub(crate) levels: Vec<Level>,
    pub(crate) anchoring: Anchoring,
    pub(crate) backdrop_top: Pixels,
    pub(crate) focus: FocusHandle,
    /// Where the focus was, and goes back to.
    return_to: Option<FocusHandle>,
    /// The first entry is highlighted and scrolled to: set when a key opened it.
    pub(crate) scrolled: Cell<bool>,
    typed: String,
    forget: Option<Task<()>>,
    /// A submenu about to open or close.
    pending: Option<Task<()>>,
    /// Runs while the pointer rests on a scroll chevron.
    pub(crate) autoscrolling: Option<Task<()>>,
    opened_at: Point<Pixels>,
    armed: bool,
}

impl EventEmitter<MenuEvent> for PopupMenu {}

impl PopupMenu {
    /// Opens a menu and gives it the keyboard focus, which goes back to where it is now.
    pub fn open(spec: MenuSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let return_to = window.focused(cx);
        Self::open_returning(spec, return_to, window, cx)
    }

    /// The same, the focus going back to `return_to`: a menu bar going from menu to menu.
    pub(crate) fn open_returning(
        spec: MenuSpec,
        return_to: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_activation(window, |menu, window, cx| {
            if !window.is_window_active() {
                menu.close(window, cx);
            }
        })
        .detach();
        let mut first = Level::new(spec.entries.into(), 0);
        // A pop-up opens with what is chosen lit, as on macOS.
        if let Anchoring::Over(_, chosen) = spec.anchoring {
            let lit = first.entries.get(chosen).is_some_and(MenuEntry::selectable);
            first.light(lit.then_some(chosen));
        }
        Self {
            levels: vec![first],
            anchoring: spec.anchoring,
            backdrop_top: spec.backdrop_top,
            focus,
            return_to,
            scrolled: Cell::new(false),
            typed: String::new(),
            forget: None,
            pending: None,
            autoscrolling: None,
            opened_at: window.mouse_position(),
            armed: false,
        }
    }

    pub(crate) fn return_to(&self) -> Option<FocusHandle> {
        self.return_to.clone()
    }

    /// The titles of the highlighted entries, from the first menu down.
    pub fn highlighted(&self) -> Vec<SharedString> {
        self.levels
            .iter()
            .filter_map(|l| l.entries[l.highlighted?].title().cloned())
            .collect()
    }

    /// How many menus are open: one, plus the submenus.
    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    /// How far down the menu at `depth` is scrolled, in pixels.
    pub fn scrolled_by(&self, depth: usize) -> Pixels {
        self.levels
            .get(depth)
            .map_or(Pixels::ZERO, |l| -l.scroll.offset().y)
    }

    /// Highlights the first entry, as when a key opened the menu.
    pub fn highlight_first(&mut self, cx: &mut Context<Self>) {
        if let Some(level) = self.levels.first_mut() {
            level.light(step(&level.entries, None, 1));
            cx.notify();
        }
    }

    /// Highlights the entries with these titles, opening each submenu on the way. Stops at a
    /// title that is not there.
    pub fn expand(&mut self, titles: &[&str], cx: &mut Context<Self>) {
        for (depth, &title) in titles.iter().enumerate() {
            let Some(level) = self.levels.get_mut(depth) else {
                return;
            };
            let named = |e: &MenuEntry| e.title().is_some_and(|t| t.as_ref() == title);
            // On the way down, a submenu wins over an item of the same name.
            let below = (depth + 1 < titles.len())
                .then(|| {
                    level
                        .entries
                        .iter()
                        .position(|e| named(e) && matches!(e, MenuEntry::Submenu(_)))
                })
                .flatten();
            let found = below.or_else(|| level.entries.iter().position(named));
            let Some(index) = found else {
                return;
            };
            level.light(Some(index));
            self.open_submenu(depth, index);
        }
        cx.notify();
    }

    fn give_back_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        // Something else took the focus meanwhile: it keeps it.
        if window.focused(cx).is_some_and(|f| f != self.focus) {
            return;
        }
        match &self.return_to {
            Some(handle) => window.focus(handle, cx),
            None => window.blur(cx),
        }
    }

    /// Closes it and everything open from it.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending = None;
        self.give_back_focus(window, cx);
        cx.emit(MenuEvent::Closed);
    }

    fn pick(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.pending = None;
        self.give_back_focus(window, cx);
        cx.emit(MenuEvent::Picked(id));
    }

    /// Opens the submenu of the entry `index` of level `depth`, closing what is below. Whether
    /// that entry has one that can be opened.
    fn open_submenu(&mut self, depth: usize, index: usize) -> bool {
        self.levels.truncate(depth + 1);
        let entry = self.levels.get(depth).and_then(|l| l.entries.get(index));
        let Some(MenuEntry::Submenu(menu)) = entry else {
            return false;
        };
        if !menu.enabled || menu.entries.is_empty() {
            return false;
        }
        let level = Level::new(menu.entries.clone(), index);
        self.levels.push(level);
        true
    }

    /// Chooses the highlighted entry of level `depth`: runs it, or opens its submenu with its
    /// first entry highlighted.
    fn activate(&mut self, depth: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(level) = self.levels.get(depth) else {
            return;
        };
        let Some(index) = level.highlighted else {
            return;
        };
        match &level.entries[index] {
            MenuEntry::Item(item) if item.enabled => {
                let id = item.id.clone();
                self.pick(id, window, cx);
            }
            MenuEntry::Submenu(_) => self.enter_submenu(depth, index),
            _ => {}
        }
    }

    fn enter_submenu(&mut self, depth: usize, index: usize) {
        self.pending = None;
        if self.open_submenu(depth, index) {
            let level = &mut self.levels[depth + 1];
            level.light(step(&level.entries, None, 1));
        }
    }

    /// Scrolls the menu at `depth` so that its highlighted entry shows.
    fn reveal(&self, depth: usize, window: &Window, cx: &Context<Self>) {
        let m = *cx.global::<Metrics>();
        let point = crate::control::point_of(window);
        let level = &self.levels[depth];
        let Some(index) = level.highlighted else {
            return;
        };
        let height = level.height.get();
        if height <= Pixels::ZERO {
            return;
        }
        let top = gpui::px((row_top(&level.entries, index, &m) - super::place::BORDER) * point);
        let bottom = top + gpui::px(row_height(&level.entries[index], &m) * point);
        let view = height - gpui::px(2.0 * super::place::BORDER * point);
        let pad = gpui::px(m.menu_pad * point);
        let most = gpui::px((content_height(&level.entries, &m)) * point) - height;
        let mut offset = level.scroll.offset();
        if top + offset.y < pad {
            offset.y = pad - top;
        } else if bottom + offset.y > view - pad {
            offset.y = view - pad - bottom;
        }
        offset.y = offset.y.min(Pixels::ZERO).max(-most.max(Pixels::ZERO));
        level.scroll.set_offset(offset);
    }

    /// Moves the highlight of the deepest menu.
    fn walk(&mut self, by: isize, window: &Window, cx: &Context<Self>) {
        let depth = self.levels.len() - 1;
        let level = &mut self.levels[depth];
        level.light(step(&level.entries, level.highlighted, by));
        self.reveal(depth, window, cx);
    }

    /// To the first entry of the deepest menu (1) or its last (-1).
    fn jump(&mut self, end: isize, window: &Window, cx: &Context<Self>) {
        let depth = self.levels.len() - 1;
        let level = &mut self.levels[depth];
        level.light(step(&level.entries, None, end));
        self.reveal(depth, window, cx);
    }

    fn type_ahead(&mut self, text: &str, window: &Window, cx: &mut Context<Self>) {
        self.typed.push_str(text);
        let depth = self.levels.len() - 1;
        let level = &mut self.levels[depth];
        if let Some(i) = typed_match(&level.entries, level.highlighted, &self.typed) {
            level.light(Some(i));
            self.reveal(depth, window, cx);
        }
        self.forget = Some(cx.spawn(async move |menu, cx| {
            cx.background_executor().timer(TYPING).await;
            menu.update(cx, |menu, _| menu.typed.clear()).ok();
        }));
    }

    pub(crate) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        // Every key stops here: the program's own must not run under an open menu.
        cx.stop_propagation();
        window.prevent_default();
        let depth = self.levels.len() - 1;
        match key.key.as_str() {
            "escape" if depth > 0 => {
                self.pending = None;
                self.levels.truncate(depth);
            }
            "escape" => self.close(window, cx),
            "up" => self.walk(-1, window, cx),
            "down" => self.walk(1, window, cx),
            "home" | "pageup" => self.jump(1, window, cx),
            "end" | "pagedown" => self.jump(-1, window, cx),
            "right" => {
                let level = &mut self.levels[depth];
                match level.highlighted {
                    Some(i) if matches!(level.entries[i], MenuEntry::Submenu(_)) => {
                        self.enter_submenu(depth, i);
                    }
                    // A submenu the pointer opened: the keys go into it.
                    None if depth > 0 => level.light(step(&level.entries, None, 1)),
                    _ => cx.emit(MenuEvent::Move(1)),
                }
            }
            "left" if depth > 0 => {
                self.pending = None;
                self.levels.truncate(depth);
            }
            "left" => cx.emit(MenuEvent::Move(-1)),
            "enter" => self.activate(depth, window, cx),
            "space" if self.typed.is_empty() => self.activate(depth, window, cx),
            "space" => self.type_ahead(" ", window, cx),
            _ => {
                let mods = key.modifiers;
                if let Some(text) = &key.key_char {
                    if !mods.control && !mods.platform && !mods.function {
                        self.type_ahead(&text.clone(), window, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    /// A button went down on the menu: the release will choose.
    pub(crate) fn press(&mut self) {
        self.armed = true;
    }

    /// The pointer moved over the entry `index` of level `depth`.
    pub(crate) fn hover(
        &mut self,
        depth: usize,
        index: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (dx, dy) = (at.x - self.opened_at.x, at.y - self.opened_at.y);
        if f32::from(dx).hypot(f32::from(dy)) > MOVED {
            self.armed = true;
        }
        if depth >= self.levels.len() {
            return;
        }
        // Being in a submenu keeps the way to it highlighted, whatever was crossed to get there.
        for above in 0..depth {
            self.levels[above].highlighted = Some(self.levels[above + 1].from);
        }
        let level = &mut self.levels[depth];
        let highlighted = level.entries[index].selectable().then_some(index);
        let same = level.highlighted == highlighted;
        level.highlighted = highlighted;
        level.by_pointer = true;
        let open_below = self.levels.get(depth + 1).map(|l| l.from);
        if open_below == Some(index) {
            self.pending = None;
        } else if !same || self.pending.is_none() {
            let opens = matches!(self.levels[depth].entries[index], MenuEntry::Submenu(_));
            if opens || open_below.is_some() {
                self.settle_later(depth, index, window, cx);
            } else {
                self.pending = None;
            }
        }
        cx.notify();
    }

    fn settle_later(
        &mut self,
        depth: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending = Some(cx.spawn_in(window, async move |menu, cx| {
            cx.background_executor().timer(SUBMENU_DELAY).await;
            menu.update(cx, |menu, cx| {
                menu.pending = None;
                if depth < menu.levels.len() {
                    menu.open_submenu(depth, index);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The pointer left the menu at `depth`.
    pub(crate) fn leave(&mut self, depth: usize, cx: &mut Context<Self>) {
        // Only the deepest menu forgets its highlight: above it, the highlight is the way down.
        let deepest = depth + 1 == self.levels.len();
        if deepest && self.levels[depth].by_pointer && self.levels[depth].highlighted.is_some() {
            self.pending = None;
            self.levels[depth].highlighted = None;
            cx.notify();
        }
    }

    /// The pointer's button was let go over the entry `index` of level `depth`.
    pub(crate) fn release(
        &mut self,
        depth: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.armed || depth >= self.levels.len() {
            return;
        }
        let level = &mut self.levels[depth];
        if !level.entries[index].selectable() {
            return;
        }
        level.highlighted = Some(index);
        match &level.entries[index] {
            MenuEntry::Item(item) => {
                let id = item.id.clone();
                self.pick(id, window, cx);
            }
            MenuEntry::Submenu(_) => {
                self.pending = None;
                if self.levels.get(depth + 1).map(|l| l.from) != Some(index) {
                    self.open_submenu(depth, index);
                }
                cx.notify();
            }
            _ => {}
        }
    }
}
