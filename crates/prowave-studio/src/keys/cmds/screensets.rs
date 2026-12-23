//! Logic's screensets: window layouts kept under numbers 1 to 99, saved with the project.
//! Numbers 1 to 9 are a key each; the "Recall Screenset 1x" to "9x" commands take the next
//! number key as the second digit.
use super::Reg;
use crate::editor_pane::Pane;
use crate::i18n::tr;
use crate::i18n::trf;
use crate::keys::command::Command;
use crate::keys::command::Scope;
use crate::keys::Key;
use crate::keys::Modifiers;
use crate::model::Layout;
pub use crate::model::Project;
pub use crate::Bottom;
use crate::ViewState;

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

/// The panes of the bottom panel, numbered for the project file (new ones go at the end).
const BOTTOMS: [Bottom; 10] = [
    Bottom::Mixer,
    Bottom::PianoRoll,
    Bottom::Pane(Pane::SmartControls),
    Bottom::Pane(Pane::Score),
    Bottom::Pane(Pane::Steps),
    Bottom::Pane(Pane::Session),
    Bottom::Pane(Pane::Performers),
    Bottom::Pane(Pane::SmartTempo),
    Bottom::Pane(Pane::Movie),
    Bottom::Pane(Pane::AudioEditor),
];

/// The windows and panes a layout holds, one bit each in the order of [`flags`].
const FLAGS: usize = 10;

/// The "shown" switches of the interface that a screenset keeps.
fn flags(s: &mut ViewState) -> [&mut bool; FLAGS] {
    [
        &mut s.show_mixer,
        &mut s.show_library,
        &mut s.show_inspector,
        &mut s.show_lists,
        &mut s.show_toolbar,
        &mut s.editors.score,
        &mut s.editors.steps,
        &mut s.editors.audio,
        &mut s.mixer_window.open,
        &mut s.key_commands.memory.step_input.open,
    ]
}

/// The layout on show.
pub fn layout_of(s: &mut ViewState) -> Layout {
    let bottom = BOTTOMS.iter().position(|b| *b == s.bottom).unwrap_or(0) as u8;
    let open = flags(s)
        .iter()
        .enumerate()
        .fold(0, |open, (i, on)| open | u32::from(**on) << i);
    Layout { open, bottom }
}

pub fn apply(layout: Layout, s: &mut ViewState) {
    for (i, on) in flags(s).into_iter().enumerate() {
        *on = layout.open & (1 << i) != 0;
    }
    if let Some(bottom) = BOTTOMS.get(usize::from(layout.bottom)) {
        s.bottom = *bottom;
    }
}

/// Shows the current screenset of a project just opened.
pub fn opened(p: &Project, s: &mut ViewState) {
    let sets = &p.extras.screensets;
    if let Some(layout) = sets.slots.get(&sets.current) {
        apply(*layout, s);
    }
}

/// Leaves the current screenset as it is shown (unless it is locked) and shows screenset `n`.
/// A number used for the first time takes over the layout on show.
pub fn recall(p: &mut Project, s: &mut ViewState, n: u8) {
    let layout = layout_of(s);
    let sets = &mut p.extras.screensets;
    if !sets.locked.contains(&sets.current) {
        sets.slots.insert(sets.current, layout);
    }
    sets.current = n;
    let next = *sets.slots.entry(n).or_insert(layout);
    apply(next, s);
    s.status = Some(trf("Screenset {}", &[&n]));
}

/// A number key: the second digit after a "1x" to "9x" command, else screenset `n`.
fn digit(p: &mut Project, s: &mut ViewState, n: u8) {
    let n = match s.key_commands.memory.screenset_tens.take() {
        Some(tens) => tens * 10 + n,
        None => n,
    };
    recall(p, s, n);
}

pub fn add(out: &mut Vec<Command>) {
    let mut reg = Reg::new(out, GROUP, Scope::Global);
    reg.numbered(
        "screenset.recall_",
        "Recall Screenset {}",
        1..=9,
        |n| n.to_string(),
        |p, s, n| digit(p, s, n as u8),
    )
    .keys_for_last(&NUMBERS.map(|k| (Modifiers::NONE, k)));
    reg.numbered(
        "screenset.tens_",
        "Recall Screenset {}x",
        1..=9,
        |n| n.to_string(),
        |_, s, n| {
            s.key_commands.memory.screenset_tens = Some(n as u8);
            s.status = Some(trf("Screenset {}: press a number key", &[&n]));
        },
    );
    reg.cmd("screenset.lock", "Lock Screenset", |p, s| {
        let layout = layout_of(s);
        let sets = &mut p.extras.screensets;
        let now = sets.current;
        if sets.locked.remove(&now) {
            s.status = Some(trf("Screenset {} is unlocked", &[&now]));
        } else {
            sets.locked.insert(now);
            sets.slots.insert(now, layout);
            s.status = Some(trf("Screenset {} is locked", &[&now]));
        }
    });
    reg.cmd("screenset.revert", "Revert Screenset", |p, s| {
        opened(p, s);
    });
    reg.cmd("screenset.copy", "Copy Screenset", |_, s| {
        let layout = layout_of(s);
        s.key_commands.memory.copied_screenset = Some(layout);
    });
    reg.cmd("screenset.paste", "Paste Screenset", |p, s| {
        let sets = &mut p.extras.screensets;
        let Some(layout) = s.key_commands.memory.copied_screenset else {
            return;
        };
        if sets.locked.contains(&sets.current) {
            s.status = Some(tr("This screenset is locked").into());
            return;
        }
        sets.slots.insert(sets.current, layout);
        apply(layout, s);
    });
    reg.cmd("screenset.delete", "Delete Screenset", |p, _| {
        let sets = &mut p.extras.screensets;
        sets.slots.remove(&sets.current);
        sets.locked.remove(&sets.current);
    });
}
