//! Audio recording.
use super::Session;
use crate::waker::Waker;
use crate::{audio_rec, pdc, redraw};

impl Session {
    /// Audio inputs: opens the input while a track wants it and records the armed tracks.
    pub(super) fn record_audio(&mut self, waker: &Waker) {
        // What is played back is late by the output's delay and by delay compensation, so what
        // is played along with it is recorded that much later.
        let pdc_us = self.sync.as_ref().map_or(0, |sync| {
            let rate = sync.engine.sample_rate().max(1);
            let samples = pdc::total_latency(&self.project, rate as f32);
            (samples as u64 * 1_000_000 / u64::from(rate)).min(1_000_000) as u32
        });
        let latency_us = self
            .sync
            .as_mut()
            .map_or(0, |sync| sync.engine.state().output_latency_us)
            .saturating_add(pdc_us);
        let rate = self
            .sync
            .as_ref()
            .map_or(48_000, |s| s.engine.sample_rate());
        let latency_us = self.ui.recording_delay.compensation_us(latency_us, rate);
        let s = &mut self.ui;
        match s
            .audio_rec
            .update(&mut s.mixer.inputs, &mut self.project, latency_us, waker)
        {
            audio_rec::Outcome::Finished(kept, warning) => {
                if kept.is_some() {
                    s.tracks.set_primary(kept);
                }
                // A server that stopped cut the take: its message says more.
                if warning.is_some() && !s.audio_watch.server_is_away() {
                    s.status = warning;
                }
            }
            audio_rec::Outcome::Failed(message) => s.status = Some(message),
            audio_rec::Outcome::Nothing => {}
        }
        let recorder_feed = s.audio_rec.take_feed();
        self.feed_input(recorder_feed);
        let s = &self.ui;
        if s.audio_rec.active() {
            waker.wake_after(redraw::moving_interval());
        } else if s.audio_rec.listening() {
            waker.wake_after(std::time::Duration::from_millis(33));
        }
    }
}
