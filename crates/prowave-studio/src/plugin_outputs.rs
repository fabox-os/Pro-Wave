//! The outputs of a multi-output instrument in its window (Logic: the Aux channel strips
//! added for outputs 3-4, 5-6...): a bus for each pair. A bus gets its Aux strip, as a
//! send's does.
use crate::i18n::{tr, trf};
use crate::model::Project;

/// The wording of a choice.
pub fn bus_name(bus: u16) -> String {
    match bus {
        0 => tr("Off").to_string(),
        n => trf("Bus {}", &[&n]),
    }
}

/// The wording of pair `pair`, counted from the main one: "Output 3-4" for the first.
pub fn pair_name(pair: usize) -> String {
    let first = 2 * pair + 3;
    trf("Output {}", &[&format!("{first}-{}", first + 1)])
}

/// Sends pair `pair` of `outputs` to `bus`.
pub fn choose(outputs: &mut Vec<u16>, pair: usize, bus: u16) {
    if bus != outputs.get(pair).copied().unwrap_or(0) {
        outputs.resize(outputs.len().max(pair + 1), 0);
        outputs[pair] = bus;
    }
}

/// A bus an output newly plays into gets an Aux strip to play it, the selection unchanged.
pub fn make_audible(p: &mut Project, track: usize, before: &[u16]) {
    let Some(now) = p.tracks.get(track).map(|t| t.hosted_outputs.clone()) else {
        return;
    };
    for (pair, &bus) in now.iter().enumerate() {
        if bus != 0 && before.get(pair) != Some(&bus) {
            p.add_aux_for_bus(bus);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
