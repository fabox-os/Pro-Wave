//! The floating windows about sound files: Project Audio, the Skimmer, the Onyx Drum Vault and
//! the Sound Library Manager, and what keeps them going between ticks.

mod pool;
mod skimmer;
mod sounds;
mod vault;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use gpui::{div, Context, Div, ParentElement, Styled, Window};
use prowave_studio::project_audio::window::{self as project_audio, Request};
use prowave_studio::{shelf_ui, skimmer_ui};
use prowave_ui_kit::{dp, Button, ButtonLook, Icon};

use super::choices::say;
use super::{Look, Shell};

pub(super) use pool::content as pool;
pub(super) use skimmer::content as skimmer;
pub(super) use sounds::content as sounds;
pub(super) use vault::content as vault;

/// How often a folder being read is looked at.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// What these windows keep between frames.
#[derive(Default)]
pub(super) struct State {
    /// The lengths of the Drum Vault's samples, as a thread reads them.
    lengths: Option<Receiver<(PathBuf, Option<f64>)>>,
}

impl Shell {
    /// What the windows of sound files need after a tick, open or not.
    pub(super) fn follow_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A command of Project Audio that needs a file or folder.
        if !self.asking {
            if let Some(request) = self.session.ui.browser.project_audio.request.take() {
                self.project_audio_request(request, window, cx);
            }
        }
        // A cleaning that finished puts its file into the region.
        let before = self.session.project.song_rev;
        let waker = self.waker();
        let session = &mut self.session;
        skimmer_ui::finish(&waker, &mut session.project, &mut session.ui);
        if self.session.project.song_rev != before {
            cx.defer_in(window, |shell, window, cx| shell.acted(window, cx));
        }
        let shelf = &mut self.session.ui.shelf;
        let was_reading = shelf.reading.is_some();
        let mut again = shelf.poll();
        if was_reading && !again {
            self.media.lengths = Some(shelf_ui::measure(&shelf.listing));
        }
        if let Some(lengths) = &self.media.lengths {
            loop {
                match lengths.try_recv() {
                    Ok((path, length)) => {
                        shelf.lengths.insert(path, length);
                    }
                    Err(TryRecvError::Empty) => {
                        again = true;
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.media.lengths = None;
                        break;
                    }
                }
            }
        }
        if again {
            self.schedule(LOOK_AGAIN, window, cx);
        }
    }

    /// Does a command of Project Audio, asking for its file or folder first.
    fn project_audio_request(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = request.dialog() else {
            project_audio::open_selected(&mut self.session.ui, request);
            return;
        };
        self.pick_then(spec, window, cx, move |shell, path, _, _| {
            let session = &mut shell.session;
            project_audio::answer(&mut session.project, &mut session.ui, request, &path);
        });
    }
}

/// A box with its name beside it; `flip` is told the state asked for.
fn check(
    look: &Look,
    id: &'static str,
    text: &str,
    on: bool,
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
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(dp(8.0))
        .h(dp(20.0))
        .child(square)
        .child(say(text))
}
