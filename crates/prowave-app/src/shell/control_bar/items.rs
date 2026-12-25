//! The buttons of the control bar: what each is called, how it looks, whether it is lit and
//! what pressing it does. The bar draws them and the overflow menu lists those it has no room
//! for, so a button does the same from either.

use gpui::{Context, Window};
use prowave_studio::control_bar as bar;
use prowave_studio::file_browser::Tab;
use prowave_studio::keys::actions;
use prowave_studio::session::Session;
use prowave_ui_kit::{Button, ButtonLook, Icon, Theme};

use super::super::choices::{bar_tip, say};
use super::super::{Look, Shell};

/// One button of the control bar. The master volume is not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarItem {
    Library,
    Inspector,
    QuickHelp,
    Toolbar,
    SmartControls,
    Mixer,
    Editors,
    Rewind,
    Forward,
    ToStart,
    Stop,
    Play,
    Record,
    Capture,
    Cycle,
    LowLatency,
    Tuner,
    Solo,
    CountIn,
    Metronome,
    Lists,
    NotePad,
    Loops,
    Browsers,
}

impl BarItem {
    /// The buttons, group by group, in the order of the bar.
    pub const VIEWS: [BarItem; 4] = [
        BarItem::Library,
        BarItem::Inspector,
        BarItem::QuickHelp,
        BarItem::Toolbar,
    ];
    pub const PANES: [BarItem; 3] = [BarItem::SmartControls, BarItem::Mixer, BarItem::Editors];
    pub const TRANSPORT: [BarItem; 8] = [
        BarItem::Rewind,
        BarItem::Forward,
        BarItem::ToStart,
        BarItem::Stop,
        BarItem::Play,
        BarItem::Record,
        BarItem::Capture,
        BarItem::Cycle,
    ];
    pub const MODES: [BarItem; 3] = [BarItem::LowLatency, BarItem::Tuner, BarItem::Solo];
    pub const CLICKS: [BarItem; 2] = [BarItem::CountIn, BarItem::Metronome];
    pub const LISTS: [BarItem; 4] = [
        BarItem::Lists,
        BarItem::NotePad,
        BarItem::Loops,
        BarItem::Browsers,
    ];

    pub fn all() -> impl Iterator<Item = BarItem> {
        Self::VIEWS
            .into_iter()
            .chain(Self::PANES)
            .chain(Self::TRANSPORT)
            .chain(Self::MODES)
            .chain(Self::CLICKS)
            .chain(Self::LISTS)
    }

    /// Its element id.
    pub fn id(self) -> &'static str {
        match self {
            BarItem::Library => "view-library",
            BarItem::Inspector => "view-inspector",
            BarItem::QuickHelp => "view-help",
            BarItem::Toolbar => "view-toolbar",
            BarItem::SmartControls => "pane-smart",
            BarItem::Mixer => "pane-mixer",
            BarItem::Editors => "pane-editors",
            BarItem::Rewind => "rewind",
            BarItem::Forward => "forward",
            BarItem::ToStart => "to-start",
            BarItem::Stop => "stop",
            BarItem::Play => "play",
            BarItem::Record => "record",
            BarItem::Capture => "capture",
            BarItem::Cycle => "cycle",
            BarItem::LowLatency => "low-latency",
            BarItem::Tuner => "tuner",
            BarItem::Solo => "solo",
            BarItem::CountIn => "count-in",
            BarItem::Metronome => "metronome",
            BarItem::Lists => "lists",
            BarItem::NotePad => "note-pad",
            BarItem::Loops => "loops",
            BarItem::Browsers => "browsers",
        }
    }

    /// Its name, for screen readers and the overflow menu.
    pub fn label(self) -> &'static str {
        match self {
            BarItem::Library => "Library",
            BarItem::Inspector => "Inspector",
            BarItem::QuickHelp => "Quick Help",
            BarItem::Toolbar => "Toolbar",
            BarItem::SmartControls => "Smart Controls",
            BarItem::Mixer => "Mixer",
            BarItem::Editors => "Editors",
            BarItem::Rewind => "Rewind",
            BarItem::Forward => "Forward",
            BarItem::ToStart => "Go to Beginning",
            BarItem::Stop => "Stop",
            BarItem::Play => "Play",
            BarItem::Record => "Record",
            BarItem::Capture => "Capture Recording",
            BarItem::Cycle => "Cycle",
            BarItem::LowLatency => "Low Latency Mode",
            BarItem::Tuner => "Tuner",
            BarItem::Solo => "Solo",
            BarItem::CountIn => "Count-in",
            BarItem::Metronome => "Metronome",
            BarItem::Lists => "List Editors",
            BarItem::NotePad => "Note Pad",
            BarItem::Loops => "Loop Browser",
            BarItem::Browsers => "Browsers",
        }
    }

    /// The egui app's name of the button, which its tooltip is kept under. Stop and Solo are
    /// not buttons there and have no tooltip.
    fn tip(self) -> Option<&'static str> {
        Some(match self {
            BarItem::Library => "view0",
            BarItem::Inspector => "view1",
            BarItem::QuickHelp => "view2",
            BarItem::Toolbar => "view3",
            BarItem::SmartControls => "panes0",
            BarItem::Mixer => "panes1",
            BarItem::Editors => "panes2",
            BarItem::Rewind => "rew",
            BarItem::Forward => "ffw",
            BarItem::ToStart => "start",
            BarItem::Play => "play",
            BarItem::Record => "rec",
            BarItem::Capture => "capture",
            BarItem::Cycle => "cycle",
            BarItem::LowLatency => "lowlat",
            BarItem::Tuner => "tuner",
            BarItem::CountIn => "countin",
            BarItem::Metronome => "metronome",
            BarItem::Lists => "right0",
            BarItem::NotePad => "right1",
            BarItem::Loops => "right2",
            BarItem::Browsers => "right3",
            BarItem::Stop | BarItem::Solo => return None,
        })
    }

    fn icon(self) -> Option<Icon> {
        Some(match self {
            BarItem::Library => Icon::Library,
            BarItem::Inspector => Icon::Inspector,
            BarItem::QuickHelp => Icon::QuickHelp,
            BarItem::Toolbar => Icon::Toolbar,
            BarItem::SmartControls => Icon::SmartControls,
            BarItem::Mixer => Icon::Mixer,
            BarItem::Editors => Icon::Editors,
            BarItem::Rewind => Icon::Rewind,
            BarItem::Forward => Icon::Forward,
            BarItem::ToStart => Icon::ToBeginning,
            BarItem::Stop => Icon::Stop,
            BarItem::Play => Icon::Play,
            BarItem::Record => Icon::Record,
            BarItem::Capture => Icon::Capture,
            BarItem::Cycle => Icon::Cycle,
            BarItem::LowLatency => Icon::LowLatency,
            BarItem::Tuner => Icon::Tuner,
            BarItem::Solo => Icon::Solo,
            BarItem::CountIn => return None,
            BarItem::Metronome => Icon::Metronome,
            BarItem::Lists => Icon::ListEditors,
            BarItem::NotePad => Icon::NotePad,
            BarItem::Loops => Icon::Loops,
            BarItem::Browsers => Icon::Browsers,
        })
    }

    /// Whether the button can be lit, and whether it is now.
    pub fn state(self, session: &Session) -> Option<bool> {
        let (p, s) = (&session.project, &session.ui);
        Some(match self {
            BarItem::Library => s.show_library,
            BarItem::Inspector => s.show_inspector,
            BarItem::QuickHelp => s.show_quick_help,
            BarItem::Toolbar => s.show_toolbar,
            BarItem::SmartControls => bar::smart_controls_on(s),
            BarItem::Mixer => bar::mixer_on(s),
            BarItem::Editors => bar::editors_on(s),
            BarItem::Play => p.playing,
            BarItem::Record => p.recording,
            BarItem::Cycle => p.cycle,
            BarItem::LowLatency => s.low_latency.on,
            BarItem::CountIn => p.count_in,
            BarItem::Metronome => p.metronome,
            BarItem::Lists => s.show_lists,
            BarItem::NotePad => s.show_notes,
            BarItem::Loops => s.browser.open == Some(Tab::Loops),
            BarItem::Browsers => s.browser.open == Some(Tab::Files),
            BarItem::Rewind
            | BarItem::Forward
            | BarItem::ToStart
            | BarItem::Stop
            | BarItem::Capture
            | BarItem::Tuner
            | BarItem::Solo => return None,
        })
    }

    /// The Tuner does nothing yet, as in the egui app.
    pub fn disabled(self) -> bool {
        self == BarItem::Tuner
    }

    /// What pressing the button does. `option` is the Option (Alt) key.
    pub fn press(self, shell: &mut Shell, option: bool, w: &mut Window, cx: &mut Context<Shell>) {
        let entry = match self {
            BarItem::Library => Some("Show Library"),
            BarItem::Inspector => Some("Show Inspector"),
            BarItem::QuickHelp => Some("Show Quick Help"),
            BarItem::Toolbar => Some("Show Toolbar"),
            BarItem::Lists => Some("Show List Editors"),
            BarItem::NotePad => Some("Show Project Notes"),
            _ => None,
        };
        if let Some(entry) = entry {
            return shell.pick(entry, w, cx);
        }
        let session = &mut shell.session;
        let (p, s) = (&mut session.project, &mut session.ui);
        match self {
            BarItem::SmartControls => bar::smart_controls_click(s, option),
            BarItem::Mixer => bar::toggle_mixer(s),
            BarItem::Editors => bar::toggle_editors(p, s),
            BarItem::Rewind => actions::rewind_bar(p, s),
            BarItem::Forward => actions::forward_bar(p, s),
            BarItem::ToStart => p.position_beats = 0.0,
            BarItem::Stop => actions::stop(p, s),
            BarItem::Play => p.playing = !p.playing,
            BarItem::Record => p.recording = !p.recording,
            BarItem::Capture => s.capture_cmd = true,
            BarItem::Cycle => p.cycle = !p.cycle,
            BarItem::LowLatency => bar::toggle_low_latency(s),
            BarItem::Solo => return shell.unavailable("Solo mode", w, cx),
            BarItem::CountIn => p.count_in = !p.count_in,
            BarItem::Metronome => p.metronome = !p.metronome,
            BarItem::Loops => s.browser.toggle(Tab::Loops),
            BarItem::Browsers => s.browser.toggle(Tab::Files),
            BarItem::Tuner
            | BarItem::Library
            | BarItem::Inspector
            | BarItem::QuickHelp
            | BarItem::Toolbar
            | BarItem::Lists
            | BarItem::NotePad => return,
        }
        shell.acted(w, cx);
    }

    /// The button, `width` points wide.
    pub(in crate::shell) fn button(self, look: &Look, width: f32) -> Button {
        let t: Theme = look.theme;
        let mut button = Button::new(self.id())
            .look(ButtonLook::Bar)
            .width(width)
            .label(say(self.label()))
            .disabled(self.disabled());
        button = match self.icon() {
            Some(icon) => button.icon(icon, 16.0),
            None => button.text("1234"),
        };
        if let Some(tip) = self.tip() {
            button = button.tooltip(bar_tip(tip));
        }
        if let Some(on) = self.state(look.session) {
            button = button.on(on);
        }
        // Logic lights the transport and the modes each in a colour of its own.
        button = match self {
            BarItem::Play => button.lit(t.play_on).lit_ink(t.text),
            BarItem::Record => button.ink(t.record).lit(t.record_on).lit_ink(t.text),
            BarItem::Capture => button.ink(t.record),
            BarItem::Cycle => button.lit(t.cycle_on).lit_ink(t.text),
            BarItem::LowLatency => button.lit(t.low_latency_on).lit_ink(t.text),
            BarItem::CountIn => button.lit(t.click_on).lit_ink(t.text),
            BarItem::Metronome => button.ink(t.click_on).lit(t.click_on).lit_ink(t.text),
            _ => button,
        };
        let shell = look.shell.clone();
        button.on_click(move |window, cx| {
            let option = window.modifiers().alt;
            shell.update(cx, |shell, cx| self.press(shell, option, window, cx));
        })
    }
}
