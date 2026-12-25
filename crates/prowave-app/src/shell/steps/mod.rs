//! The Step Sequencer (the grid of a Pattern region) and the Drummer Editor (the settings of a
//! Drummer region): docked (View > Show Step Sequencer and Show Session Player), in the Piano
//! Roll's pane for such a region, or in a window of its own (Window > Step Sequencer). What a
//! press does to a region is `prowave-studio`'s; this draws them and hands it the pointer.

mod bar;
mod browser;
mod drummer;
mod grid;
mod pointer;

use gpui::{
    div, Div, HoverListenerMode, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled,
};
use prowave_document::model::{Generator, Project, Region};
use prowave_studio::editor_pane::{region_for, Pane};
use prowave_studio::piano_roll::content::{self, Shown};
use prowave_studio::step_editor::{pattern_region, StepView};
use prowave_studio::{Bottom, ViewState};

use super::editors::{self, Surface};
use super::{Look, Shell};

/// The height of a pattern row and the width of its name, as in the egui app.
pub const ROW_H: f32 = 24.0;
pub const LABEL_W: f32 = 124.0;

/// What a Step Sequencer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Content {
    Pattern(usize, usize),
    Drummer(usize, usize),
    /// Nothing to show: why, and the menu entry that makes it.
    Empty(&'static str, &'static str),
}

fn is_drummer(r: &Region) -> bool {
    matches!(
        r.generated.as_ref().map(|g| &g.source),
        Some(Generator::Drummer(_))
    )
}

/// What the Step Sequencer of `surface` shows; `None` when it is not up.
pub(in crate::shell) fn shown(p: &Project, s: &ViewState, surface: Surface) -> Option<Content> {
    let pattern = || match pattern_region(p, s) {
        Some((t, r)) => Content::Pattern(t, r),
        None => Content::Empty(
            "Select a Pattern region to edit its steps.",
            "New Pattern Region",
        ),
    };
    // A Pattern or Drummer region takes the place of the notes in a Piano Roll.
    let piano = || match content::shown(p, s) {
        Shown::Steps {
            at: (t, r),
            drummer: false,
        } => Some(Content::Pattern(t, r)),
        Shown::Steps {
            at: (t, r),
            drummer: true,
        } => Some(Content::Drummer(t, r)),
        _ => None,
    };
    match surface {
        Surface::Window => s.editors.steps.then(pattern),
        Surface::Piano => s.editors.piano.then(piano).flatten(),
        Surface::Dock => match s.bottom {
            Bottom::Pane(Pane::Steps) => Some(pattern()),
            Bottom::Pane(Pane::Session) => Some(match region_for(p, s, is_drummer) {
                Some((t, r)) => Content::Drummer(t, r),
                None => Content::Empty(
                    "Select a Session Player region to shape how it plays.",
                    "New Drummer Region",
                ),
            }),
            Bottom::PianoRoll => piano(),
            _ => None,
        },
    }
}

/// Puts the floating window's view in the docked one's place, or takes it out again. Learn
/// and Live Record stay where they are: they are one for both, and the docked view's are the
/// ones that listen.
pub(in crate::shell) fn swap_window(s: &mut ViewState) {
    std::mem::swap(&mut s.steps, &mut s.editors.step_view);
    std::mem::swap(&mut s.steps.learn, &mut s.editors.step_view.learn);
    std::mem::swap(&mut s.steps.live, &mut s.editors.step_view.live);
}

/// Runs `run` with the view of the Step Sequencer of `surface` as `ViewState::steps`.
pub(in crate::shell) fn on_surface<R>(
    s: &mut ViewState,
    surface: Surface,
    run: impl FnOnce(&mut ViewState) -> R,
) -> R {
    if surface == Surface::Window {
        swap_window(s);
    }
    let out = run(s);
    if surface == Surface::Window {
        swap_window(s);
    }
    out
}

/// The id and debug selector of the control `name` of `surface`.
pub(in crate::shell) fn name_of(surface: Surface, name: &str) -> SharedString {
    SharedString::from(match surface {
        Surface::Dock => format!("step-{name}"),
        Surface::Window => format!("step-window-{name}"),
        Surface::Piano => format!("step-piano-{name}"),
    })
}

/// The view of the Step Sequencer of `surface`, to read.
pub(in crate::shell) fn view_of(s: &ViewState, surface: Surface) -> &StepView {
    match surface {
        Surface::Dock | Surface::Piano => &s.steps,
        Surface::Window => &s.editors.step_view,
    }
}

/// The editor of `surface`. It fills what holds it.
pub(in crate::shell) fn editor(look: &Look, surface: Surface) -> Stateful<Div> {
    let id = match surface {
        Surface::Dock => "steps-editor",
        Surface::Window => "steps-window",
        Surface::Piano => "steps-piano",
    };
    let (hovered, pressed) = (look.shell.clone(), look.shell.clone());
    let root = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .bg(look.theme.step_bg)
        // GPUI takes the pointer for gone after a key press; the keys stay with what it is on.
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_hover(move |over, _, cx| {
            let over = *over;
            hovered.update(cx, |shell, cx| shell.editor_hover(surface, over, cx));
        })
        .capture_any_mouse_down(move |_, _, cx| {
            pressed.update(cx, |shell, _| shell.editor_pressed(Pane::Steps, surface));
        });
    match shown(look.project(), look.view(), surface) {
        Some(Content::Pattern(t, r)) => root
            .child(bar::bar(look, surface, (t, r)))
            .child(body(look, surface)),
        Some(Content::Drummer(t, r)) => root.child(drummer::view(look, surface, (t, r))),
        Some(Content::Empty(why, entry)) => root.child(editors::empty(look, why, entry)),
        None => root,
    }
}

/// The Pattern Browser, while it is open, and the grid.
fn body(look: &Look, surface: Surface) -> Div {
    let open = view_of(look.view(), surface).browser;
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .children(open.then(|| browser::list(look, surface)))
        .child(grid::area(look, surface))
}

impl Shell {
    /// Reads the pattern library for the browsers that are open.
    pub(in crate::shell) fn load_pattern_libraries(&mut self) {
        let s = &mut self.session.ui;
        for view in [&mut s.steps, &mut s.editors.step_view] {
            if view.browser {
                view.library.entries();
            }
        }
    }
}
