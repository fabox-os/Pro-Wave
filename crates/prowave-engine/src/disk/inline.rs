//! Streaming without a thread, for a host that has only one (a browser's AudioWorklet).
use super::{handle, service_messages, DiskThread, Msg, Progress};
use std::sync::{mpsc, Arc};

impl DiskThread {
    /// No thread is started: the caller reads ahead with [`DiskThread::service`] between audio
    /// blocks.
    pub fn inline() -> Self {
        let (tx, rx) = mpsc::channel::<Msg>();
        Self {
            tx,
            handle: None,
            load: Arc::default(),
            inline: Some((rx, Vec::new())),
        }
    }

    /// Reads ahead for every clip of a [`DiskThread::inline`]; does nothing for a threaded one.
    pub fn service(&mut self) {
        let Some((rx, streams)) = self.inline.as_mut() else {
            return;
        };
        service_messages(rx, streams);
        streams.retain_mut(|s| !matches!(s.service(), Progress::Gone));
    }

    pub(crate) fn is_inline(&self) -> bool {
        self.inline.is_some()
    }

    /// Fills every clip's buffer of a [`DiskThread::inline`] as far as it goes: an offline
    /// render must not play silence where a thread would have been waited for.
    pub(crate) fn read_all_ahead(&mut self) {
        let Some((rx, streams)) = self.inline.as_mut() else {
            return;
        };
        while let Ok(msg) = rx.try_recv() {
            handle(msg, streams);
        }
        let mut worked = true;
        while worked {
            worked = false;
            streams.retain_mut(|s| match s.service() {
                Progress::Gone => false,
                Progress::Worked => {
                    worked = true;
                    true
                }
                Progress::Idle => true,
            });
        }
    }
}
