//! Logic's screensets: the window layouts kept under the number keys. They last as long as the
//! app runs.
use super::Reg;
use crate::i18n::{tr, trf};
use crate::keys::command::{Command, Scope};
use crate::{Bottom, UiState};
use egui::{Key, Modifiers};

const GROUP: &str = "Screensets";
const NUMBERS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// Which windows and panes are open.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    mixer: bool,
    library: bool,
    inspector: bool,
    lists: bool,
    toolbar: bool,
    bottom: Bottom,
    score: bool,
    steps: bool,
    audio: bool,
    mixer_window: bool,
    step_input: bool,
}

/// The screensets and which one is on show.
#[derive(Default)]
pub(crate) struct Screensets {
    /// As last recalled from or saved to each number.
    pub slots: [Option<Layout>; 9],
    pub current: usize,
    /// A locked screenset keeps its layout however the windows are moved.
    pub locked: [bool; 9],
    pub copied: Option<Layout>,
}

impl Layout {
    pub(crate) fn of(s: &UiState) -> Self {
        Self {
            mixer: s.show_mixer,
            library: s.show_library,
            inspector: s.show_inspector,
            lists: s.show_lists,
            toolbar: s.show_toolbar,
            bottom: s.bottom,
            score: s.editors.score,
            steps: s.editors.steps,
            audio: s.editors.audio,
            mixer_window: s.mixer_window.open,
            step_input: s.key_commands.memory.step_input.open,
        }
    }

    fn apply(self, s: &mut UiState) {
        s.show_mixer = self.mixer;
        s.show_library = self.library;
        s.show_inspector = self.inspector;
        s.show_lists = self.lists;
        s.show_toolbar = self.toolbar;
        s.bottom = self.bottom;
        s.editors.score = self.score;
        s.editors.steps = self.steps;
        s.editors.audio = self.audio;
        s.mixer_window.open = self.mixer_window;
        s.key_commands.memory.step_input.open = self.step_input;
    }
}

pub(super) fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.numbered(
        "screenset.recall_",
        "Recall Screenset {}",
        1..=9,
        |n| n.to_string(),
        |_, s, n| recall(s, usize::from(n) - 1),
    )
    .keys_for_last(&NUMBERS.map(|k| (Modifiers::NONE, k)));
    reg.cmd("screenset.lock", "Lock Screenset", |_, s| {
        let sets = &mut s.key_commands.memory.screensets;
        let now = sets.current;
        sets.locked[now] = !sets.locked[now];
        let locked = sets.locked[now];
        let layout = Layout::of(s);
        let sets = &mut s.key_commands.memory.screensets;
        if locked {
            sets.slots[now] = Some(layout);
        }
        s.status = Some(if locked {
            trf("Screenset {} is locked", &[&(now + 1)])
        } else {
            trf("Screenset {} is unlocked", &[&(now + 1)])
        });
    });
    reg.cmd("screenset.revert", "Revert Screenset", |_, s| {
        let sets = &s.key_commands.memory.screensets;
        if let Some(saved) = sets.slots[sets.current] {
            saved.apply(s);
        }
    });
    reg.cmd("screenset.copy", "Copy Screenset", |_, s| {
        let layout = Layout::of(s);
        s.key_commands.memory.screensets.copied = Some(layout);
    });
    reg.cmd("screenset.paste", "Paste Screenset", |_, s| {
        let sets = &mut s.key_commands.memory.screensets;
        let now = sets.current;
        let Some(layout) = sets.copied else {
            return;
        };
        if sets.locked[now] {
            s.status = Some(tr("This screenset is locked").into());
            return;
        }
        sets.slots[now] = Some(layout);
        layout.apply(s);
    });
    reg.cmd("screenset.delete", "Delete Screenset", |_, s| {
        let sets = &mut s.key_commands.memory.screensets;
        let now = sets.current;
        sets.slots[now] = None;
        sets.locked[now] = false;
    });
}

/// Leaves the current screenset as it is shown (unless it is locked) and shows screenset `n`.
/// A number used for the first time takes over the layout on show.
fn recall(s: &mut UiState, n: usize) {
    let layout = Layout::of(s);
    let sets = &mut s.key_commands.memory.screensets;
    if !sets.locked[sets.current] {
        sets.slots[sets.current] = Some(layout);
    }
    sets.current = n;
    let next = *sets.slots[n].get_or_insert(layout);
    next.apply(s);
    s.status = Some(trf("Screenset {}", &[&(n + 1)]));
}
