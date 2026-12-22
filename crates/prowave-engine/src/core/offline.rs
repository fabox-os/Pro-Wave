//! The switches of a core that renders without a sound card, for bounces.

use super::EngineCore;

impl EngineCore {
    /// Whether this core renders offline, waiting for late audio files.
    pub(crate) fn waits_for_disk(&self) -> bool {
        self.offline
    }

    /// Takes the queued commands without rendering.
    pub(crate) fn take_commands(&mut self) {
        self.drain_commands();
    }

    /// Offline rendering: the core is driven faster than real time, not by a sound card. A
    /// streamed region then waits for its disk thread instead of playing silence, and a plug-in
    /// in its own process waits for every block instead of letting a late one pass dry. Set it
    /// before the first block; chains installed later get it too.
    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
        if let Some(chain) = self.master_chain.as_mut() {
            chain.set_offline(offline);
        }
        for chain in self.chains.iter_mut().flatten() {
            chain.set_offline(offline);
        }
        for player in self.sf.iter_mut().flatten() {
            player.set_offline(offline);
        }
    }

    /// The output is no longer clipped at full scale. For a bounce that sets the level itself.
    pub fn keep_overs(&mut self) {
        self.ceiling = f32::MAX;
    }
}
