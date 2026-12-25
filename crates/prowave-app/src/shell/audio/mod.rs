//! The Audio Track Editor (View > Show Audio Editor, Window > Audio Editor): the selected audio
//! region's waveform with its trim edges, gain and transient markers, Flex Time and Flex Pitch;
//! and the Flex Editor window's note grid. What the pointer does is `prowave-studio`'s.

mod controls;
mod pitch;
mod pitch_bar;
mod wave;

use gpui::{div, Div, InteractiveElement, ParentElement, Stateful, Styled};
use prowave_document::model::Project;
use prowave_studio::audio_editor::{self, View};
use prowave_studio::editor_pane::Pane;
use prowave_studio::{Bottom, ViewState};

pub(in crate::shell) use pitch::flex;

use super::editors::{self, Surface};
use super::{Look, Shell};

/// The region the Audio Track Editor of `surface` shows, or why it shows none; `None` when it
/// is not up.
pub(in crate::shell) fn shown(
    p: &Project,
    s: &ViewState,
    surface: Surface,
) -> Option<Result<(usize, usize), &'static str>> {
    let up = match surface {
        Surface::Dock => s.bottom == Bottom::Pane(Pane::AudioEditor),
        Surface::Window => s.editors.audio,
        Surface::Piano => false,
    };
    up.then(|| audio_editor::target(p, s).ok_or("Select an audio region to edit it."))
}

/// The id and debug selector of the control `name` of `surface`.
fn name_of(surface: Surface, name: &str) -> gpui::SharedString {
    gpui::SharedString::from(match surface {
        Surface::Window => format!("audio-window-{name}"),
        _ => format!("audio-{name}"),
    })
}

/// The editor of `surface`. It fills what holds it.
pub(in crate::shell) fn editor(look: &Look, surface: Surface) -> Stateful<Div> {
    let id = name_of(surface, "editor");
    let selector = id.clone();
    let pressed = look.shell.clone();
    let root = div()
        .id(id)
        .debug_selector(move || selector.to_string())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .bg(look.theme.toolbar)
        .capture_any_mouse_down(move |_, _, cx| {
            pressed.update(cx, |shell, _| {
                shell.editor_pressed(Pane::AudioEditor, surface);
            });
        });
    match shown(look.project(), look.view(), surface) {
        Some(Ok(at)) => {
            let root = root.child(controls::toolbar(look, surface, at));
            match look.view().audio_editor.view {
                View::Track => root
                    .child(controls::track(look, surface, at))
                    .child(wave::area(look, surface, at)),
                View::FlexTime => root
                    .children(controls::time(look, surface, at))
                    .child(wave::area(look, surface, at)),
                View::FlexPitch => root.child(pitch_bar::view(look, surface, at)),
            }
        }
        Some(Err(why)) => root.child(editors::message(look, why)),
        None => root,
    }
}

/// The bottom pane with the Audio Track Editor in it.
pub(in crate::shell) fn pane(look: &Look) -> Div {
    editors::pane(look, Pane::AudioEditor, editor(look, Surface::Dock))
}

impl Shell {
    /// Keeps the Audio Track Editor in step with the region it shows: the scale of the key,
    /// the view a region without Flex can show, and the notes Flex Pitch needs.
    pub(in crate::shell) fn follow_audio(&mut self) {
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let up = [Surface::Dock, Surface::Window]
            .into_iter()
            .find_map(|at| shown(p, s, at))
            .and_then(Result::ok);
        let Some((t, r)) = up else {
            return;
        };
        audio_editor::follow_key(p, s);
        match s.audio_editor.view {
            // Flex was removed since the view was chosen.
            View::FlexTime if audio_editor::mode_of(p, t, r).is_none() => {
                s.audio_editor.view = View::Track;
            }
            View::FlexPitch => prowave_studio::crest::request_notes(p, s, (t, r)),
            _ => {}
        }
    }
}
