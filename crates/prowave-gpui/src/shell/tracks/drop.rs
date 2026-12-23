//! Files dragged from outside onto the lanes: audio lands on the audio track under the pointer
//! at its bar, or on a new track; anything else is opened.

use gpui::{Context, ExternalPaths, Pixels, Point, Window};
use prowave_studio::loops::place::{self, Target};

use crate::shell::Shell;

impl Shell {
    pub(super) fn file_dropped_at(
        &mut self,
        paths: &ExternalPaths,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (beat, track) = self.landing(at, window);
        self.tracks.overlay.drop = None;
        let (p, s) = (&mut self.session.project, &mut self.session.ui);
        let bar = p.beats_to_bar(beat).floor() as f32 + 1.0;
        for (k, path) in paths.paths().iter().enumerate() {
            // The first goes where the pointer is; the others would cover it, so each of them
            // gets a track of its own.
            let track = track.filter(|_| k == 0);
            place::drop_file(p, s, path, Target { track, bar });
        }
        self.acted(window, cx);
    }
}
