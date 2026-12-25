//! A channel strip's MIDI FX slot: what it reads, its menus and what they do. Both interfaces
//! draw the slot.
use crate::i18n::tr;
use crate::midi_fx::{FxSlot, MidiFx, MAX_FX};
use crate::model::Project;
use crate::native_popup::Item;

/// The name of a MIDI effect.
pub fn title(fx: &MidiFx) -> &'static str {
    match fx {
        MidiFx::Scripter { .. } => tr("Scripter"),
        MidiFx::Modulator { .. } => tr("Modulator"),
        MidiFx::Transposer { .. } => tr("Transposer"),
        MidiFx::Velocity { .. } => tr("Velocity Processor"),
        MidiFx::Scale { .. } => tr("Scale Quantizer"),
        MidiFx::Chord { .. } => tr("Chord Trigger"),
        MidiFx::Repeater { .. } => tr("Note Repeater"),
        MidiFx::Arpeggiator { .. } => tr("Arpeggiator"),
        MidiFx::Randomizer { .. } => tr("Randomizer"),
    }
}

/// A line of a slot's menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotAction {
    /// Adds the effect at this place in [`MidiFx::all_defaults`].
    Add(usize),
    Open,
    Bypass(usize),
    Remove(usize),
}

/// What the slot reads: the first effect's name and how many more there are.
pub fn label(chain: &[FxSlot]) -> Option<String> {
    let first = title(&chain.first()?.fx);
    Some(match chain.len() {
        1 => first.to_string(),
        n => format!("{first} +{}", n - 1),
    })
}

/// The menu of an empty slot: the effects to put in it.
pub fn add_items() -> Vec<Item<SlotAction>> {
    MidiFx::all_defaults()
        .iter()
        .enumerate()
        .map(|(i, fx)| Item::action(title(fx), SlotAction::Add(i)))
        .collect()
}

/// The right-click menu of a filled slot.
pub fn chain_items(chain: &[FxSlot]) -> Vec<Item<SlotAction>> {
    let mut items = vec![Item::action(tr("Open"), SlotAction::Open)];
    for (i, slot) in chain.iter().enumerate() {
        items.push(Item::sub(
            title(&slot.fx),
            vec![
                Item::checked(tr("Bypass"), !slot.on, SlotAction::Bypass(i)),
                Item::action(tr("Remove"), SlotAction::Remove(i)),
            ],
        ));
    }
    items.push(Item::Separator);
    items.push(Item::sub(tr("Add MIDI FX"), add_items()).enabled(chain.len() < MAX_FX));
    items
}

/// Does `action` to the chain. Returns true if the chain changed.
pub fn apply_to(chain: &mut Vec<FxSlot>, action: SlotAction) -> bool {
    match action {
        SlotAction::Add(kind) if chain.len() < MAX_FX => {
            let Some(fx) = MidiFx::all_defaults().into_iter().nth(kind) else {
                return false;
            };
            chain.push(FxSlot { fx, on: true });
            true
        }
        SlotAction::Bypass(i) => chain.get_mut(i).map(|s| s.on = !s.on).is_some(),
        SlotAction::Remove(i) if i < chain.len() => {
            chain.remove(i);
            true
        }
        _ => false,
    }
}

/// Carries out a choice on track `ti`. Returns true when the MIDI FX window is wanted: a new
/// effect shows its settings, as in Logic.
pub fn apply(p: &mut Project, ti: usize, action: SlotAction) -> bool {
    let Some(track) = p.tracks.get_mut(ti) else {
        return false;
    };
    let open = matches!(action, SlotAction::Add(_) | SlotAction::Open);
    if apply_to(&mut track.midi_fx, action) {
        p.song_rev += 1;
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_effect_bumps_the_song_and_asks_for_its_window() {
        let mut p = Project::empty();
        let before = p.song_rev;
        assert!(apply(&mut p, 0, SlotAction::Add(1)));
        assert_eq!(p.tracks[0].midi_fx.len(), 1);
        assert!(p.song_rev > before);
        assert!(!apply(&mut p, 0, SlotAction::Bypass(0)));
        assert!(!p.tracks[0].midi_fx[0].on);
        assert!(!apply(&mut p, 9, SlotAction::Add(1)), "no such track");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod flow_tests;
