//! Keeping the hosted instrument plug-ins in step with the tracks. A plug-in is loaded when
//! the engine first needs it (`crate::hosted_plugins`), and its player is made again when the
//! track takes another one, or when one that was missing or blocked can be used again.

use std::collections::HashMap;

use prowave_engine::Command;

use super::EngineSync;

#[derive(Default)]
pub(super) struct HostedInstruments {
    /// The plug-in each track's player was made for, and the rack's revision then.
    sent: HashMap<usize, (u32, u64)>,
}

impl HostedInstruments {
    /// Drops what is remembered of track `i`'s plug-in; whether the engine had one.
    pub(super) fn forget(&mut self, i: usize) -> bool {
        self.sent.remove(&i).is_some()
    }
}

impl EngineSync {
    /// Returns false when the engine's queue was full.
    /// `outputs` are the buses of its further outputs, which the player follows as they are.
    pub(super) fn sync_hosted(&mut self, i: usize, plugin: u32, outputs: &[u16]) -> bool {
        crate::hosted_plugins::set_outputs(plugin, outputs);
        let want = (plugin, crate::hosted_plugins::revision());
        if self.hosted.sent.get(&i) == Some(&want) {
            return true;
        }
        let rate = self.engine.sample_rate() as f32;
        let player = Box::new(crate::hosted_plugins::instrument(plugin, rate));
        // A rejected command drops the player; the plug-in stays loaded for the next try.
        if !self.send(Command::SetTrackSoundFont {
            track: i as u16,
            player: Some(player),
        }) {
            return false;
        }
        self.hosted.sent.insert(i, want);
        true
    }
}
