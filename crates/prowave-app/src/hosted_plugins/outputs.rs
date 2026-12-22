//! Where the further outputs of a multi-output instrument go (Logic: the Aux channel strips
//! of a multi-output instrument): a bus for each pair, told to the engine's players without
//! a lock.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

pub use prowave_plugin_host::MAX_EXTRA_OUTPUTS;

/// The bus of each pair, or 0.
#[derive(Default)]
pub(crate) struct Routing([AtomicU16; MAX_EXTRA_OUTPUTS]);

impl Routing {
    /// The bus of pair `pair`, or 0. Lock free.
    pub(crate) fn bus(&self, pair: usize) -> u16 {
        self.0
            .get(pair)
            .map_or(0, |bus| bus.load(Ordering::Relaxed))
    }
}

/// The routing of plug-in `plugin`, shared by its players.
pub(super) fn routing(plugin: u32) -> Arc<Routing> {
    static ALL: Mutex<Option<HashMap<u32, Arc<Routing>>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    all.get_or_insert_default()
        .entry(plugin)
        .or_default()
        .clone()
}

/// Sends the further outputs of plug-in `plugin` to `buses`, pair by pair (0 or absent: not
/// heard).
pub fn set_outputs(plugin: u32, buses: &[u16]) {
    let routing = routing(plugin);
    for (pair, slot) in routing.0.iter().enumerate() {
        let bus = buses.get(pair).copied().unwrap_or(0);
        let known = usize::from(bus) <= prowave_engine::MAX_BUSES;
        slot.store(if known { bus } else { 0 }, Ordering::Relaxed);
    }
}

/// The routing a file asks for, kept to what there is.
pub fn outputs_from_doc(buses: &[u16]) -> Vec<u16> {
    let known = |&bus: &u16| {
        if usize::from(bus) <= prowave_engine::MAX_BUSES {
            bus
        } else {
            0
        }
    };
    buses.iter().take(MAX_EXTRA_OUTPUTS).map(known).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_of_one_plug_in_see_its_routing() {
        let player = routing(u32::MAX);
        set_outputs(u32::MAX, &[0, 5, u16::MAX]);
        assert_eq!((player.bus(0), player.bus(1), player.bus(2)), (0, 5, 0));
        assert_eq!(player.bus(MAX_EXTRA_OUTPUTS), 0);
        assert_eq!(outputs_from_doc(&[3, u16::MAX]), [3, 0]);
        assert_eq!(outputs_from_doc(&[1; 40]).len(), MAX_EXTRA_OUTPUTS);
        set_outputs(u32::MAX, &[]);
        assert_eq!(player.bus(1), 0);
    }
}
