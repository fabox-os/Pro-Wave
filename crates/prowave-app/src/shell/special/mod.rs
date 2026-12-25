//! The special tool windows: Lantern, Tidegauge, Capstone, Ripplegrid, the Spectrogram,
//! Inkwave's options, Mastering, the Stem Splitter, Undo History and the Web Remote. What they
//! do is the studio's, as in the egui app.

mod capstone;
mod inkwave;
mod lantern;
mod mastering;
mod ripplegrid;
mod small;
mod spectrogram;
mod stems;
mod tidegauge;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    div, App, Context, Div, InteractiveElement, ParentElement, RenderImage, SharedString, Styled,
    Window,
};
use prowave_document::i18n::tr;
use prowave_studio::native_popup::Item;
use prowave_studio::{capstone_ui, inkwave as ink, stem_splitter};
use prowave_studio::{lookout_ui, mastering_assistant, tidegauge_ui, ViewState};
use prowave_ui_kit::{
    dp, Anchoring, Button, ButtonLook, Edit, Icon, MenuButton, MenuSpec, Slider, Taper,
};

use super::choices::{self, say};
use super::panel_view::ShellPanel;
use super::{Look, Shell};

/// How often a thread at work is looked at, the levels are read and the MIDI list is.
const JOB: Duration = Duration::from_millis(100);
const METER: Duration = Duration::from_millis(50);
const LANTERN: Duration = Duration::from_millis(100);

/// Which special tool window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Lantern,
    Tidegauge,
    Capstone,
    Ripplegrid,
    Spectrogram,
    Inkwave,
    Mastering,
    StemSplitter,
    UndoHistory,
    WebRemote,
    /// The movie's window (`shell::movie`).
    Video,
}

impl Tool {
    pub const ALL: [Tool; 11] = [
        Tool::Lantern,
        Tool::Tidegauge,
        Tool::Capstone,
        Tool::Ripplegrid,
        Tool::Spectrogram,
        Tool::Inkwave,
        Tool::Mastering,
        Tool::StemSplitter,
        Tool::UndoHistory,
        Tool::WebRemote,
        Tool::Video,
    ];

    /// What the panel is known by.
    pub(super) fn id(self) -> &'static str {
        match self {
            Tool::Lantern => "lantern",
            Tool::Tidegauge => "tidegauge",
            Tool::Capstone => "capstone",
            Tool::Ripplegrid => "ripplegrid",
            Tool::Spectrogram => "spectrogram",
            Tool::Inkwave => "inkwave",
            Tool::Mastering => "mastering",
            Tool::StemSplitter => "stem-splitter",
            Tool::UndoHistory => "undo-history",
            Tool::WebRemote => "web-remote",
            Tool::Video => "video",
        }
    }

    /// The window's title while the view state asks for it.
    pub(super) fn wanted(self, s: &ViewState) -> Option<String> {
        let when = |open: bool, title: &str| open.then(|| tr(title).to_string());
        match self {
            Tool::Lantern => when(s.lantern.open, "Lantern"),
            Tool::Tidegauge => when(s.tidegauge.open, "Tidegauge"),
            Tool::Capstone => when(s.capstone.open, "Capstone"),
            Tool::Ripplegrid => s.ripple.open.then(|| "Ripplegrid".to_string()),
            Tool::Spectrogram => s.lookout.window.as_ref().map(|w| w.title.clone()),
            Tool::Inkwave => when(s.inkwave.dialog.is_some(), "Paint Image to Audio"),
            Tool::Mastering => when(s.mastering.open, "Mastering"),
            Tool::StemSplitter => when(s.stems.is_open(), "Stem Splitter"),
            Tool::UndoHistory => when(s.show_undo_history, "Undo History…"),
            Tool::WebRemote => when(s.remote.open, "Web Remote"),
            Tool::Video => when(s.movie.window, "Video"),
        }
    }

    /// The window was closed.
    pub(super) fn closed(self, s: &mut ViewState) {
        match self {
            Tool::Lantern => s.lantern.open = false,
            Tool::Tidegauge => s.tidegauge.open = false,
            Tool::Capstone => s.capstone.open = false,
            Tool::Ripplegrid => {
                s.ripple.open = false;
                s.ripple.paint = None;
            }
            Tool::Spectrogram => s.lookout.close(),
            Tool::Inkwave => s.inkwave.dialog = None,
            Tool::Mastering => mastering_assistant::close(&mut s.mastering),
            Tool::StemSplitter => stem_splitter::close(&mut s.stems),
            Tool::UndoHistory => s.show_undo_history = false,
            Tool::WebRemote => s.remote.open = false,
            Tool::Video => s.movie.window = false,
        }
    }

    /// The content size in points, and the least.
    pub(super) fn size(self) -> ((f32, f32), (f32, f32)) {
        match self {
            Tool::Lantern => ((680.0, 560.0), (520.0, 360.0)),
            Tool::Tidegauge => ((440.0, 370.0), (440.0, 370.0)),
            Tool::Capstone => ((540.0, 520.0), (460.0, 280.0)),
            Tool::Ripplegrid => ((600.0, 450.0), (360.0, 200.0)),
            Tool::Spectrogram => ((760.0, 420.0), (520.0, 260.0)),
            Tool::Inkwave => ((700.0, 420.0), (660.0, 360.0)),
            Tool::Mastering => ((440.0, 390.0), (420.0, 240.0)),
            Tool::StemSplitter => ((400.0, 210.0), (380.0, 190.0)),
            Tool::UndoHistory => ((240.0, 320.0), (200.0, 160.0)),
            Tool::WebRemote => ((360.0, 320.0), (340.0, 300.0)),
            Tool::Video => ((480.0, 340.0), (360.0, 260.0)),
        }
    }
}

/// The pictures on screen, kept to free them when they are replaced.
#[derive(Default)]
pub(super) struct State {
    spectrogram: Option<Arc<RenderImage>>,
    inkwave: Option<Arc<RenderImage>>,
}

impl Shell {
    /// What the tool windows need after a tick, open or not: the threads they started are
    /// taken in, the files they ask for are asked, and what changes by itself is looked at
    /// again soon.
    pub(super) fn follow_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waker = self.waker();
        let session = &mut self.session;
        let before = (session.project.song_rev, session.project.tracks.len());
        let (p, s) = (&mut session.project, &mut session.ui);
        let mut again: Option<Duration> = None;
        let mut soon = |wait: Duration| again = Some(again.map_or(wait, |a| a.min(wait)));
        if capstone_ui::poll(&mut s.capstone, p, &waker) {
            soon(JOB);
        }
        // Inkwave asks the waker itself, and says how far it is in the status line.
        ink::poll(&waker, p, s);
        stem_splitter::collect(p, s, &waker);
        mastering_assistant::collect(&mut s.mastering);
        if s.stems.job.is_some() || s.mastering.job.is_some() {
            soon(JOB);
        }
        if s.lookout.window.as_mut().is_some_and(lookout_ui::collect) {
            soon(JOB);
        }
        tidegauge_ui::follow(&mut s.tidegauge, session.sync.as_mut());
        if s.tidegauge.open && session.sync.is_some() {
            soon(METER);
        }
        if s.lantern.open {
            prowave_studio::lantern::refresh_if_due(&mut s.lantern);
            soon(LANTERN);
        }
        // A track a thread added is one undo step.
        if (session.project.song_rev, session.project.tracks.len()) != before {
            cx.defer_in(window, |shell, window, cx| shell.acted(window, cx));
        }
        self.ask_for_files(window, cx);
        self.make_pictures(window, cx);
        if let Some(wait) = again {
            self.schedule(wait, window, cx);
        }
    }

    /// The files Inkwave and Capstone ask for, once no other dialog is up.
    fn ask_for_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        if std::mem::take(&mut self.session.ui.inkwave.pick) {
            self.pick_then(ink::dialog(), window, cx, |shell, path, _, _| {
                ink::picked(&mut shell.session.ui, &path);
            });
        } else if let Some(pick) = self.session.ui.capstone.pick.take() {
            let spec = capstone_ui::dialog(&self.session.ui.capstone, pick);
            self.pick_then(spec, window, cx, move |shell, path, _, _| {
                capstone_ui::picked(&mut shell.session.ui.capstone, pick, path);
            });
        }
    }

    /// Draws the pictures of the Spectrogram and of Inkwave's dialog when they are new, and
    /// frees those no longer shown.
    fn make_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut old = Vec::new();
        spectrogram::follow(&mut self.tools, &mut self.session.ui, &mut old);
        inkwave::follow(&mut self.tools, &mut self.session.ui, &mut old);
        for image in old {
            cx.drop_image(image, Some(window));
        }
    }
}

/// The content of the window of `tool`, `size` points.
pub(super) fn content(
    look: &Look,
    tool: Tool,
    panel: &ShellPanel,
    size: (f32, f32),
    cx: &App,
) -> Div {
    let body = match tool {
        Tool::Lantern => lantern::content(look, panel),
        Tool::Tidegauge => tidegauge::content(look),
        Tool::Capstone => capstone::content(look, cx),
        Tool::Ripplegrid => ripplegrid::content(look, size, cx),
        Tool::Spectrogram => spectrogram::content(look, size),
        Tool::Inkwave => inkwave::content(look),
        Tool::Mastering => mastering::content(look),
        Tool::StemSplitter => stems::content(look),
        Tool::UndoHistory => small::undo_history(look, panel),
        Tool::WebRemote => small::web_remote(look),
        Tool::Video => super::movie::window(look, size),
    };
    div()
        .flex()
        .flex_col()
        .w(dp(size.0))
        .h(dp(size.1))
        .overflow_hidden()
        .child(body.debug_selector(move || format!("tool-{}", tool.id())))
}

/// A column of a tool window's rows.
fn column() -> Div {
    div().flex().flex_col().gap(dp(8.0)).p(dp(12.0))
}

fn line() -> Div {
    div().flex().flex_shrink_0().items_center().gap(dp(8.0))
}

/// A line between two parts.
fn rule(look: &Look) -> Div {
    div().flex_shrink_0().h(dp(1.0)).bg(look.theme.split)
}

fn weak(look: &Look, text: impl Into<SharedString>) -> Div {
    div().text_color(look.theme.text_dim).child(text.into())
}

fn alarm(text: impl Into<SharedString>) -> Div {
    div().text_color(gpui::rgb(0xe87060)).child(text.into())
}

/// A button that does `run` with the shell, then records the step.
fn button(
    look: &Look,
    id: &'static str,
    text: &str,
    enabled: bool,
    run: impl Fn(&mut Shell) + 'static,
) -> Button {
    Button::new(id)
        .text(say(text))
        .min_width(72.0)
        .disabled(!enabled)
        .on_click(look.on_shell(move |shell, window, cx| {
            run(shell);
            shell.acted(window, cx);
        }))
}

/// One of a row of choices, lit when it is the one.
fn radio(
    look: &Look,
    id: impl Into<gpui::ElementId>,
    text: impl Into<SharedString>,
    on: bool,
    choose: impl Fn(&mut Shell) + 'static,
) -> Button {
    let shell = look.shell.clone();
    Button::new(id)
        .look(ButtonLook::Plain)
        .text(text)
        .min_width(36.0)
        .on(on)
        .on_click(move |window, cx| {
            shell.update(cx, |shell, cx| {
                choose(shell);
                shell.acted(window, cx);
            });
        })
}

/// A box with its name beside it; `flip` is told the state asked for.
fn check(
    look: &Look,
    id: impl Into<gpui::ElementId>,
    text: &str,
    (on, enabled): (bool, bool),
    flip: impl Fn(&mut Shell, bool) + 'static,
) -> Div {
    let shell = look.shell.clone();
    let square = Button::new(id)
        .look(ButtonLook::Field)
        .width(13.0)
        .height(13.0)
        .label(say(text))
        .lit(look.theme.button_on)
        .on(on)
        .disabled(!enabled)
        .on_toggle(move |on, window, cx| {
            shell.update(cx, |shell, cx| {
                flip(shell, on);
                shell.acted(window, cx);
            });
        });
    let square = if on {
        square.icon(Icon::Check, 10.0)
    } else {
        square
    };
    line().gap(dp(6.0)).child(square).child(say(text))
}

/// A slider with its figure; `set` is called while it is dragged.
fn slider(
    look: &Look,
    id: &'static str,
    text: &str,
    (value, low, high): (f32, f32, f32),
    figure: String,
    set: impl Fn(&mut Shell, f32, &mut Window, &mut Context<Shell>) + 'static,
) -> Div {
    let shell = look.shell.clone();
    let set = Rc::new(set);
    let slider = Slider::new(id, value, Taper::linear(low, high))
        .width(150.0)
        .label(say(text))
        .on_edit(move |edit, window, cx| {
            if let &Edit::Change(value) = edit {
                let set = set.clone();
                shell.update(cx, |shell, cx| {
                    set(shell, value, window, cx);
                    cx.notify();
                });
            }
        });
    line().child(slider).child(div().w(dp(72.0)).child(figure))
}

/// A pop-up list showing `names[chosen]`; `set` is told the one picked.
fn pop_up(
    look: &Look,
    id: &'static str,
    label: &str,
    names: Vec<String>,
    chosen: usize,
    width: f32,
    set: impl Fn(&mut Shell, usize) + 'static,
) -> MenuButton {
    let shell = look.shell.clone();
    let text = names.get(chosen).cloned().unwrap_or_default();
    let set = Rc::new(set);
    MenuButton::pop_up(id, text)
        .label(say(label))
        .width(width)
        .disabled(names.is_empty())
        .on_open(move |target, window, cx| {
            let items = names
                .iter()
                .enumerate()
                .map(|(i, name)| Item::action(name.clone(), i))
                .collect();
            let menu = choices::studio_menu(items);
            let spec = MenuSpec::new(menu.entries.clone(), Anchoring::Over(target, chosen));
            let set = set.clone();
            shell.update(cx, |shell, cx| {
                shell.show(
                    spec,
                    move |shell, id, window, cx| {
                        if let Some(i) = menu.action(id) {
                            set(shell, i);
                            shell.acted(window, cx);
                        }
                    },
                    window,
                    cx,
                );
            });
        })
}

/// A bar filled `fraction` of the way, with its text.
fn progress(look: &Look, fraction: f32, text: String) -> Div {
    let width = 200.0;
    div()
        .relative()
        .flex_shrink_0()
        .w(dp(width))
        .h(dp(16.0))
        .rounded(dp(3.0))
        .bg(look.theme.field)
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h(dp(16.0))
                .w(dp(width * fraction.clamp(0.0, 1.0)))
                .rounded(dp(3.0))
                .bg(look.theme.button_on),
        )
        .child(
            div()
                .absolute()
                .size_full()
                .flex()
                .justify_center()
                .items_center()
                .text_size(dp(10.5))
                .child(text),
        )
}
