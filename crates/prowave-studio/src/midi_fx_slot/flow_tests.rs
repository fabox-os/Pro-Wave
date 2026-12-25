use super::{apply_to as apply_slot, chain_items, label as slot_label, title, SlotAction};
use crate::midi_fx::{ArpPattern, ChordKind, MidiFx, MAX_FX};
use crate::midi_fx_fields::{chord_name, pattern_name};

#[test]
fn the_slot_menu_adds_bypasses_and_removes() {
    let mut chain = Vec::new();
    assert_eq!(slot_label(&chain), None);
    assert!(apply_slot(&mut chain, SlotAction::Add(2)));
    let first = title(&chain[0].fx);
    assert_eq!(slot_label(&chain).as_deref(), Some(first));
    for _ in 0..MAX_FX {
        apply_slot(&mut chain, SlotAction::Add(0));
    }
    assert_eq!(chain.len(), MAX_FX);
    assert_eq!(slot_label(&chain), Some(format!("{first} +{}", MAX_FX - 1)));
    assert!(apply_slot(&mut chain, SlotAction::Bypass(0)) && !chain[0].on);
    assert!(apply_slot(&mut chain, SlotAction::Remove(0)));
    assert_eq!(chain.len(), MAX_FX - 1);
    assert!(!apply_slot(&mut chain, SlotAction::Remove(99)));
    assert!(!apply_slot(&mut chain, SlotAction::Add(99)));
    assert_eq!(chain_items(&chain).len(), chain.len() + 3);
}

#[test]
fn every_title_and_name_exists_in_english() {
    for fx in MidiFx::all_defaults() {
        assert!(!title(&fx).is_empty());
    }
    for k in ChordKind::ALL {
        assert!(!chord_name(k).is_empty());
    }
    for a in ArpPattern::ALL {
        assert!(!pattern_name(a).is_empty());
    }
}
