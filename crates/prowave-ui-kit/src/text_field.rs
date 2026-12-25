//! A text field of one line or several, on GPUI's text input so that input methods work.
//!
//! Unlike the controls it is an entity: it holds the text being edited, the caret, the
//! composition and the undo history. Its owner keeps one, gives it the value with
//! [`TextField::set_text`] when that changes elsewhere, and subscribes to [`TextFieldEvent`].
//!
//! It ends an edit as the egui app's fields do. Return (in a single line), Tab, a press outside
//! and losing the keyboard focus commit; Escape cancels, and an owner that edits a value leaves
//! the old one. Return, Escape and a press outside give the focus back to where it was. A
//! window that merely stops being the active one ends nothing.
//!
//! While a field has the focus, the program's key commands must leave the characters to it:
//! see [`in_text_field`].

mod element;
mod ime;
pub(crate) mod keys;
mod layout;
pub(crate) mod model;
mod mono;
mod render;

use std::ops::Range;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Global, KeyContext,
    KeyDownEvent, Pixels, ScrollHandle, SharedString, Subscription, Task, WeakFocusHandle, Window,
};

use keys::{command_for, Command, Move};
use layout::Shaped;
use model::TextModel;

/// The key context a focused field adds.
pub const TEXT_CONTEXT: &str = "ProWaveText";
/// How long the caret stays visible, and then hidden.
const BLINK: Duration = Duration::from_millis(530);

/// Whether these key contexts are those of a text field: the test for a keystroke
/// interceptor, whose event carries them.
pub fn in_text_field(contexts: &[KeyContext]) -> bool {
    contexts
        .iter()
        .any(|context| context.contains(TEXT_CONTEXT))
}

/// Whether the keyboard focus of `window` is in a text field, so that single letters, Space,
/// Delete and the arrows are not commands now.
pub fn typing_in_field(window: &Window, cx: &App) -> bool {
    let (Some(focused), Some(fields)) = (window.focused(cx), cx.try_global::<Fields>()) else {
        return false;
    };
    fields.0.iter().any(|field| *field == focused)
}

/// The focus of every field there is.
#[derive(Default)]
struct Fields(Vec<WeakFocusHandle>);

impl Global for Fields {}

/// What ended an edit that stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitBy {
    Enter,
    Tab,
    /// A press outside, or the focus going elsewhere.
    Blur,
}

/// What a field tells its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum TextFieldEvent {
    /// The user changed the text, composing included.
    Changed(SharedString),
    /// The edit is over and this is the text.
    Commit { text: SharedString, by: CommitBy },
    /// Escape.
    Cancel,
}

/// What a drag selects by, and where it started.
struct Drag {
    /// 1 for characters, 2 for words, 3 for lines.
    clicks: usize,
    origin: Range<usize>,
}

pub struct TextField {
    name: SharedString,
    model: TextModel,
    focus: FocusHandle,
    /// Where the focus goes back to when nothing else is known.
    home: Option<FocusHandle>,
    /// Where the focus was before the field took it.
    return_to: Option<FocusHandle>,
    /// The last thing other than a field seen with the focus, for when nothing else says.
    elsewhere: Option<FocusHandle>,
    /// An edit is under way: its end is still to be told.
    editing: bool,
    placeholder: SharedString,
    disabled: bool,
    bare: bool,
    /// A code editor: a fixed-width font, and Tab indents instead of leaving.
    code: bool,
    /// How far a single line is scrolled.
    scroll_x: Pixels,
    /// The scroll of several lines.
    scroll: ScrollHandle,
    /// Bring the caret into view at the next frame.
    reveal: bool,
    /// The text as it was last painted.
    layout: Option<Shaped>,
    drag: Option<Drag>,
    blink: Option<Task<()>>,
    caret_on: bool,
    /// The column that moves up and down keep.
    goal_x: Option<Pixels>,
    _focus_events: [Subscription; 2],
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextField {
    /// An empty one-line field. `name` is its identity for tests and screen readers.
    pub fn new(name: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let fields = cx.default_global::<Fields>();
        fields.0.retain(|field| field.upgrade().is_some());
        fields.0.push(focus.downgrade());
        let focused = cx.on_focus(&focus, window, |field, _, cx| {
            field.editing = true;
            field.show_caret(cx);
        });
        let blurred = cx.on_blur(&focus, window, Self::blurred);
        Self {
            name: name.into(),
            model: TextModel::default(),
            focus,
            home: None,
            return_to: None,
            elsewhere: None,
            editing: false,
            placeholder: SharedString::default(),
            disabled: false,
            bare: false,
            code: false,
            scroll_x: Pixels::ZERO,
            scroll: ScrollHandle::new(),
            reveal: false,
            layout: None,
            drag: None,
            blink: None,
            caret_on: true,
            goal_x: None,
            _focus_events: [focused, blurred],
        }
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Several lines, wrapped and scrolled, filling the height of its parent. Return then
    /// types a line break.
    pub fn multiline(mut self) -> Self {
        self.model.set_multiline(true);
        self
    }

    /// A code editor: several lines in a fixed-width font, where Tab types a tab and Shift-Tab
    /// takes a level of indentation from the line. Escape leaves it.
    pub fn code(mut self) -> Self {
        self.code = true;
        self.model.set_multiline(true);
        self
    }

    /// The most characters it takes.
    pub fn limit(mut self, characters: usize) -> Self {
        self.model.set_limit(characters);
        self
    }

    /// No box round the text, for a field over a cell or a name.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Where the focus goes when an edit ends and the field did not take it itself, as after
    /// Tab. Without one, it goes to what else last had it.
    pub fn home(mut self, focus: FocusHandle) -> Self {
        self.home = Some(focus);
        self
    }

    pub fn text(&self) -> &str {
        self.model.text()
    }

    /// The selected bytes of [`TextField::text`]; empty at the caret.
    pub fn selection(&self) -> Range<usize> {
        self.model.selection()
    }

    /// The bytes the input method is composing.
    pub fn marked(&self) -> Option<Range<usize>> {
        self.model.marked()
    }

    pub fn is_editing(&self) -> bool {
        self.editing
    }

    /// Takes a value from the owner: no event, the caret at the end, the history forgotten.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.set(text);
        self.reveal = true;
        cx.notify();
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.model.select_all();
        self.touched(cx);
    }

    /// Gives the field the keyboard focus, which it gives back when the edit ends.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        if !self.focus.is_focused(window) {
            self.return_to = window.focused(cx);
            window.focus(&self.focus, cx);
        }
        self.editing = true;
        self.reveal = true;
        self.show_caret(cx);
    }

    /// Shows the caret now and starts its blinking again.
    fn show_caret(&mut self, cx: &mut Context<Self>) {
        self.caret_on = true;
        self.blink = Some(cx.spawn(async move |field, cx| loop {
            cx.background_executor().timer(BLINK).await;
            let alive = field.update(cx, |field, cx| {
                field.caret_on = !field.caret_on;
                cx.notify();
            });
            if alive.is_err() {
                break;
            }
        }));
        cx.notify();
    }

    /// Something moved: the caret shows and is brought into view.
    fn touched(&mut self, cx: &mut Context<Self>) {
        self.reveal = true;
        self.show_caret(cx);
    }

    /// After the user acted: tells of a changed text and shows the caret.
    fn after_edit(&mut self, before: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = true;
        if before != self.model.text() {
            let text = SharedString::from(self.model.text().to_string());
            cx.emit(TextFieldEvent::Changed(text));
            window.notify_text_input_changed(&self.focus);
        } else {
            window.notify_text_selection_changed(&self.focus);
        }
        self.touched(cx);
    }

    /// Ends the edit, once, and tells the owner.
    fn finish(&mut self, event: Option<CommitBy>, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.editing) {
            return;
        }
        let before = self.model.text().to_string();
        self.model.unmark();
        if before != self.model.text() {
            let text = SharedString::from(self.model.text().to_string());
            cx.emit(TextFieldEvent::Changed(text));
        }
        self.drag = None;
        self.blink = None;
        cx.emit(match event {
            Some(by) => TextFieldEvent::Commit {
                text: self.model.text().to_string().into(),
                by,
            },
            None => TextFieldEvent::Cancel,
        });
        cx.notify();
    }

    fn give_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        let back = self.return_to.take().or_else(|| self.home.clone());
        match back.or_else(|| self.elsewhere.clone()) {
            Some(back) => window.focus(&back, cx),
            None => window.blur(cx),
        }
    }

    fn blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // GPUI also reports a blur when the window stops being active; the focus stays then.
        if self.focus.is_focused(window) && !window.is_window_active() {
            return;
        }
        self.finish(Some(CommitBy::Blur), cx);
        self.blink = None;
        // Still focused: the field is no longer drawn, and the keys would go nowhere.
        self.give_back(window, cx);
    }

    /// Where the caret goes for `to`, from where it is.
    fn destination(&mut self, to: Move) -> usize {
        let head = self.model.head();
        let end = self.model.text().len();
        let shaped = self
            .layout
            .as_ref()
            .filter(|shaped| shaped.text.as_ref() == self.model.text());
        let vertical = |rows: isize, goal: &mut Option<Pixels>| {
            let shaped = shaped?;
            let at = shaped.position(head);
            let x = *goal.get_or_insert(at.x);
            Some(shaped.index_rows_away(head, rows, x))
        };
        let page = shaped.map_or(1, Shaped::page_rows) as isize;
        let goal = &mut self.goal_x;
        let up_down = match to {
            Move::Up => Some(-1),
            Move::Down => Some(1),
            Move::PageUp => Some(-page),
            Move::PageDown => Some(page),
            _ => None,
        };
        if let Some(rows) = up_down {
            // Past the first and last rows, the ends of the text, as on a Mac.
            return vertical(rows, goal).unwrap_or(if rows < 0 { 0 } else { end });
        }
        *goal = None;
        match to {
            Move::PrevChar => self.model.prev_grapheme(head),
            Move::NextChar => self.model.next_grapheme(head),
            Move::PrevWord => self.model.prev_word(head),
            Move::NextWord => self.model.next_word(head),
            Move::LineStart => {
                shaped.map_or_else(|| self.model.line_start(head), |s| s.row_of(head).start)
            }
            Move::LineEnd => shaped.map_or_else(
                || self.model.line_end(head),
                |s| s.row_end(head, self.model.text()),
            ),
            Move::Start => 0,
            _ => end,
        }
    }

    fn move_caret(&mut self, to: Move, extend: bool) {
        let selection = self.model.selection();
        // With a selection, a step goes to its end that way.
        let target = match to {
            Move::PrevChar if !extend && !selection.is_empty() => selection.start,
            Move::NextChar if !extend && !selection.is_empty() => selection.end,
            _ => self.destination(to),
        };
        self.model.move_to(target, extend);
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.model.selection().is_empty() {
            let text = self.model.selected_text().to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.model.text().to_string();
        if !matches!(
            command,
            Command::Move(Move::Up | Move::Down | Move::PageUp | Move::PageDown, _)
        ) {
            self.goal_x = None;
        }
        match command {
            Command::Move(to, extend) => self.move_caret(to, extend),
            Command::Delete(to) => {
                let target = self.destination(to);
                self.model.delete_to(target);
            }
            Command::SelectAll => self.model.select_all(),
            Command::Copy => self.copy(cx),
            Command::Cut => {
                self.copy(cx);
                self.model.delete_to(self.model.head());
            }
            Command::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.model.replace(None, &text);
                }
            }
            Command::Undo => {
                self.model.undo();
            }
            Command::Redo => {
                self.model.redo();
            }
            Command::Enter if self.model.multiline() => {
                self.model.replace(None, "\n");
            }
            Command::Enter => {
                self.finish(Some(CommitBy::Enter), cx);
                self.give_back(window, cx);
                return;
            }
            Command::Escape => {
                self.finish(None, cx);
                self.give_back(window, cx);
                return;
            }
            Command::Tab(back) if self.code => {
                if back {
                    self.model.outdent();
                } else {
                    self.model.replace(None, "\t");
                }
            }
            Command::Tab(back) => {
                self.finish(Some(CommitBy::Tab), cx);
                if back {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                self.give_back(window, cx);
                return;
            }
        }
        self.after_edit(&before, window, cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let mac = cx.platform_info().is_mac();
        let Some(command) = command_for(&keystroke.key, keystroke.modifiers, mac) else {
            return;
        };
        if self.disabled {
            return;
        }
        cx.stop_propagation();
        // While composing, these keys are the input method's. Characters still pass, as a
        // dead key's result arrives as one.
        if self.model.marked().is_some() {
            if command == Command::Escape {
                let before = self.model.text().to_string();
                self.model.compose(None, "", None);
                self.after_edit(&before, window, cx);
            }
            return;
        }
        self.run(command, window, cx);
    }
}
