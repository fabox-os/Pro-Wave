//! File > Bounce while it runs.
use super::Session;
use crate::bounce::Bounce;
use crate::waker::Waker;
use crate::{i18n, low_latency};

impl Session {
    /// Starts the bounce that is queued, unless loops are still being matched to a new tempo
    /// or key: the bounce waits for them.
    pub fn start_queued_bounce(&mut self) {
        let matched = !self.ui.browser.follow.busy();
        if matched && std::mem::take(&mut self.ui.bounce_cmd) {
            self.start_bounce();
        }
    }

    /// Starts the bounce the Bounce window asked for (File > Bounce, Export Track as Audio
    /// File).
    fn start_bounce(&mut self) {
        let Some(request) = self.ui.file_menu.bounce.take_request() else {
            return;
        };
        if self.bounce.is_some() {
            return;
        }
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        match Bounce::start_as(
            engine,
            &mut self.project,
            request.track,
            request.start_beat,
            request.end_beat,
            request.path,
            request.settings,
        ) {
            Ok(running) => self.begun_bounce(running),
            Err(e) => self.ui.status = Some(e),
        }
    }

    /// Keeps a bounce that has just started. A real-time bounce sends its seek and Play in this
    /// same tick, so the engine starts capturing exactly when playback starts (no silent lead-in
    /// in the file). An offline bounce has nothing to send: it works on a copy of the project.
    fn begun_bounce(&mut self, running: Bounce) {
        let realtime = running.is_realtime();
        self.bounce = Some(running);
        if realtime {
            low_latency::apply(&mut self.project, self.ui.low_latency, true);
            self.sync_engine();
        }
    }

    /// Runs a bounce once a tick: gathers the engine's frames and stops at the end beat (or
    /// when the transport stops, which cancels it, as `escape` does).
    pub(super) fn run_bounce(&mut self, waker: &Waker, escape: bool) {
        let Some(running) = self.bounce.as_mut() else {
            self.ui.bouncing = false;
            return;
        };
        self.ui.bouncing = true;
        if escape {
            running.cancel(&mut self.project);
        }
        if running.advance(&self.project) {
            let percent = (running.progress(&self.project) * 100.0).round();
            self.ui.status = Some(i18n::trf("Bouncing {}%", &[&format!("{percent:.0}")]));
            waker.wake();
            return;
        }
        let reached_end = self.project.playing && self.project.position_beats >= running.end_beat();
        let Some(running) = self.bounce.take() else {
            self.ui.bouncing = false;
            return;
        };
        self.ui.bouncing = false;
        let engine = self.sync.as_mut().map(|s| &mut s.engine);
        let result = running.finish(engine, &mut self.project, reached_end);
        match result {
            Ok(Some(done)) => {
                self.ui.status = Some(i18n::trf("Bounced to {}", &[&done.path.display()]));
            }
            Ok(None) => self.ui.status = Some(i18n::tr("Bounce cancelled").to_string()),
            Err(e) => self.ui.status = Some(e),
        }
    }
}
