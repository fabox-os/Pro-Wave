//! The list of every command: the menu entries, and the commands that are only keys.
use super::actions;
use super::cmds;
use super::Key;
use super::Modifiers;
use crate::i18n::tr;
use crate::i18n::trf;
pub use crate::model::Project;
use crate::ViewState;
use std::sync::OnceLock;

/// Where a command's key works.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// Wherever the keyboard is not taken by a text field.
    Global,
    /// On the Tracks area's regions and tracks: not while the pointer is over the Piano Roll.
    Tracks,
    /// While the Piano Roll has key focus. It runs its own `Action::Editor` commands.
    PianoRoll,
    /// While the Score Editor has key focus.
    Score,
    /// While the Step Sequencer (the pattern editor) has key focus.
    Steps,
    /// While the Audio Track Editor has key focus.
    AudioEditor,
    /// While the Mixer has key focus.
    Mixer,
    /// While the List Editors have key focus.
    EventList,
    /// While the Step Input Keyboard is open.
    StepInput,
}

impl Scope {
    /// Whether one key cannot be two commands of these scopes. An editor's key takes over the
    /// same key elsewhere while the editor has key focus, which is not a conflict.
    pub fn overlaps(self, other: Self) -> bool {
        self == other
            || matches!(
                (self, other),
                (Scope::Global, Scope::Tracks) | (Scope::Tracks, Scope::Global)
            )
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    /// The menu entry of the same name.
    Menu,
    Run(fn(&mut Project, &mut ViewState)),
    /// The editor under the pointer does it.
    Editor,
    /// One of a numbered family of commands, with its number.
    Arg(fn(&mut Project, &mut ViewState, u16), u16),
}

/// A key a command starts with.
#[derive(Clone, Copy)]
pub struct DefaultKey {
    pub modifiers: Modifiers,
    pub key: Key,
    /// Logic's Control keys: only on a Mac, where Control is not the Command key.
    pub mac_only: bool,
}

pub struct Command {
    /// A stable name, kept in the user's settings: the menu entry's label, or `group.name`.
    pub id: &'static str,
    /// The text shown, translated with `tr`.
    pub title: &'static str,
    /// The section it is listed in, translated with `tr`.
    pub group: &'static str,
    /// The submenu a menu entry is in.
    pub submenu: Option<&'static str>,
    pub scope: Scope,
    pub action: Action,
    /// Holding the key down runs it again.
    pub repeats: bool,
    /// Runs even while a text field has the keyboard.
    pub in_text: bool,
    /// Runs while the Project Chooser or a dialog is open.
    pub in_dialogs: bool,
    /// The text that fills the `{}` of `title`: a number or a note name, not translated.
    pub arg: Option<&'static str>,
    pub keys: [Option<DefaultKey>; 2],
}

impl Command {
    /// The name the command is shown under.
    pub fn name(&self) -> String {
        match self.arg {
            Some(arg) => trf(self.title, &[&arg]),
            None => tr(self.title).to_string(),
        }
    }
}

const PIANO: &str = "Piano Roll";
const TRANSPORT: &str = "Transport";
const TRACKS: &str = "Tracks";
const REGIONS: &str = "Regions";
const TOOLS: &str = "Tools";

/// Menu entries that act on the selected regions, so their key belongs to the Tracks area.
const REGION_ENTRIES: &[&str] = &[
    "Cut",
    "Copy",
    "Paste",
    "Paste Replace",
    "Delete",
    "Select All",
    "Deselect All",
    "Select Similar Regions",
    "Select Equal Regions",
    "Select Same Colored Regions",
    "Split at Playhead",
    "Join",
    "Bounce and Join",
    "Shuffle Left within Selection",
    "Shuffle Right within Selection",
    "Delete Track",
    "Show Colors",
];

/// Menu entries whose key still works while a dialog is open (besides the File menu's).
const DIALOG_ENTRIES: &[&str] = &[
    "Undo",
    "Redo",
    "Chartroom",
    "Bigger Interface",
    "Smaller Interface",
    "Actual Interface Size",
];

const REPEATING: &[&str] = &[
    "Undo",
    "Redo",
    "Zoom In",
    "Zoom Out",
    "Bigger Interface",
    "Smaller Interface",
];

fn menu_commands() -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    let mut add = |menu: &'static str, submenu: Option<&'static str>, label: &'static str| {
        if label == "-" || label == "Open Recent" || out.iter().any(|c| c.id == label) {
            return;
        }
        let scope = if REGION_ENTRIES.contains(&label) {
            Scope::Tracks
        } else {
            Scope::Global
        };
        out.push(Command {
            id: label,
            title: label,
            group: menu,
            submenu,
            scope,
            action: Action::Menu,
            repeats: REPEATING.contains(&label),
            in_text: label == "Chartroom",
            in_dialogs: menu == "File" || DIALOG_ENTRIES.contains(&label),
            arg: None,
            keys: [None; 2],
        });
    };
    for (menu, items) in crate::menus::MENUS {
        for &item in items {
            match crate::menus::submenu(item) {
                // The list of languages is a choice, not a command.
                Some(_) if item == "Language" => {}
                Some(children) => {
                    for &child in children {
                        add(menu, Some(item), child);
                    }
                }
                None => add(menu, None, item),
            }
        }
    }
    out
}

fn extra(
    group: &'static str,
    scope: Scope,
    id: &'static str,
    title: &'static str,
    action: Action,
) -> Command {
    Command {
        id,
        title,
        group,
        submenu: None,
        scope,
        action,
        repeats: false,
        in_text: false,
        in_dialogs: false,
        arg: None,
        keys: [None; 2],
    }
}

fn extra_commands() -> Vec<Command> {
    use actions as a;
    use Action::{Editor, Run};
    use Scope::{Global, PianoRoll, Tracks};
    let t = |id, title, f: fn(&mut Project, &mut ViewState)| {
        extra(TRANSPORT, Global, id, title, Run(f))
    };
    let trk =
        |id, title, f: fn(&mut Project, &mut ViewState)| extra(TRACKS, Tracks, id, title, Run(f));
    let rg =
        |id, title, f: fn(&mut Project, &mut ViewState)| extra(REGIONS, Tracks, id, title, Run(f));
    let tool =
        |id, title, f: fn(&mut Project, &mut ViewState)| extra(TOOLS, Tracks, id, title, Run(f));
    let piano = |id, title| extra(PIANO, PianoRoll, id, title, Editor);
    let repeating = |mut c: Command| {
        c.repeats = true;
        c
    };
    vec![
        t("transport.play_stop", "Play or Stop", a::play_stop),
        t("transport.play", "Play", a::play),
        t("transport.stop", "Stop", a::stop),
        t(
            "transport.play_from_start",
            "Play from Beginning",
            a::play_from_start,
        ),
        repeating(t("transport.rewind_bar", "Rewind One Bar", a::rewind_bar)),
        repeating(t(
            "transport.forward_bar",
            "Forward One Bar",
            a::forward_bar,
        )),
        repeating(t(
            "transport.rewind_beat",
            "Rewind One Beat",
            a::rewind_beat,
        )),
        repeating(t(
            "transport.forward_beat",
            "Forward One Beat",
            a::forward_beat,
        )),
        repeating(t("transport.fast_rewind", "Fast Rewind", a::fast_rewind)),
        repeating(t("transport.fast_forward", "Fast Forward", a::fast_forward)),
        t("transport.cycle", "Cycle On/Off", a::cycle),
        t("transport.metronome", "Metronome On/Off", a::metronome),
        t("transport.count_in", "Count-in On/Off", a::count_in),
        t(
            "transport.left_locator",
            "Set Left Locator to Playhead",
            a::left_locator,
        ),
        t(
            "transport.right_locator",
            "Set Right Locator to Playhead",
            a::right_locator,
        ),
        t(
            "transport.locators_by_selection",
            "Set Locators by Region",
            a::locators_by_region,
        ),
        t("transport.panic", "All Notes Off (Panic)", a::panic),
        trk("track.mute", "Mute Track On/Off", a::mute_track),
        trk("track.solo", "Solo Track On/Off", a::solo_track),
        trk(
            "track.input_monitor",
            "Input Monitoring On/Off",
            a::input_monitor,
        ),
        repeating(trk("track.next", "Select Next Track", a::next_track)),
        repeating(trk(
            "track.previous",
            "Select Previous Track",
            a::previous_track,
        )),
        repeating(trk(
            "track.taller",
            "Increase Track Height",
            a::taller_track,
        )),
        repeating(trk(
            "track.shorter",
            "Decrease Track Height",
            a::shorter_track,
        )),
        trk(
            "track.reset_height",
            "Reset Track Height",
            a::reset_track_height,
        ),
        trk(
            "track.reset_volume",
            "Set Track Volume to 0 dB",
            a::reset_volume,
        ),
        trk("track.center_pan", "Center Track Pan", a::center_pan),
        rg("region.repeat", "Repeat Region", a::repeat_region),
        rg("region.mute", "Mute Region On/Off", a::mute_region),
        rg("region.loop", "Loop Region On/Off", a::loop_region),
        rg("region.reverse", "Reverse Region", a::reverse_region),
        rg(
            "region.normalize",
            "Normalize Region Gain",
            a::normalize_region,
        ),
        repeating(rg(
            "region.transpose_up",
            "Transpose Region Up",
            a::transpose_up,
        )),
        repeating(rg(
            "region.transpose_down",
            "Transpose Region Down",
            a::transpose_down,
        )),
        repeating(rg(
            "region.octave_up",
            "Transpose Region Up an Octave",
            a::octave_up,
        )),
        repeating(rg(
            "region.octave_down",
            "Transpose Region Down an Octave",
            a::octave_down,
        )),
        repeating(rg(
            "region.nudge_left",
            "Nudge Region Position Left by Nudge Value",
            a::nudge_left,
        )),
        repeating(rg(
            "region.nudge_right",
            "Nudge Region Position Right by Nudge Value",
            a::nudge_right,
        )),
        repeating(rg("region.next", "Select Next Region", a::next_region)),
        repeating(rg(
            "region.previous",
            "Select Previous Region",
            a::previous_region,
        )),
        tool("tool.pointer", "Pointer Tool", a::pointer_tool),
        tool("tool.pencil", "Pencil Tool", a::pencil_tool),
        tool("tool.solo", "Solo Tool", a::solo_tool),
        tool("tool.fade", "Fade Tool", a::fade_tool),
        tool("tool.marquee", "Marquee Tool", a::marquee_tool),
        extra(TOOLS, Tracks, "view.snap", "Snap to Grid", Run(a::snap)),
        repeating(extra(
            TOOLS,
            Global,
            "view.taller",
            "Zoom Tracks Vertically In",
            Run(a::zoom_tracks_in),
        )),
        repeating(extra(
            TOOLS,
            Global,
            "view.shorter",
            "Zoom Tracks Vertically Out",
            Run(a::zoom_tracks_out),
        )),
        piano("piano.select_all", "Select All Notes"),
        piano("piano.delete", "Delete Notes"),
        piano("piano.quantize", "Quantize Notes"),
        repeating(piano("piano.up", "Transpose Notes Up")),
        repeating(piano("piano.down", "Transpose Notes Down")),
        repeating(piano("piano.octave_up", "Transpose Notes Up an Octave")),
        repeating(piano("piano.octave_down", "Transpose Notes Down an Octave")),
        repeating(piano("piano.left", "Move Notes Left")),
        repeating(piano("piano.right", "Move Notes Right")),
        piano("piano.pointer", "Pointer Tool"),
        piano("piano.pencil", "Pencil Tool"),
        piano("piano.brush", "Brush Tool"),
        piano("piano.velocity", "Velocity Tool"),
    ]
}

/// Every command, menu entries first.
pub fn commands() -> &'static [Command] {
    static COMMANDS: OnceLock<Vec<Command>> = OnceLock::new();
    COMMANDS.get_or_init(|| {
        let mut all = menu_commands();
        all.extend(extra_commands());
        cmds::all(&mut all);
        all
    })
}

pub fn find(id: &str) -> Option<&'static Command> {
    commands().iter().find(|c| c.id == id)
}
