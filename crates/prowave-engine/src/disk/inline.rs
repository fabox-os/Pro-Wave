//! Streaming without a thread, for a host that has only one (a browser's AudioWorklet).
use super::{service_messages, DiskThread, Msg, Progress};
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
}
