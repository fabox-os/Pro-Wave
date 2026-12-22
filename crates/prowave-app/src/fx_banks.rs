//! The banks of the effects that keep more settings than the automatable parameters hold:
//! Delay Designer's taps, the Pedalboard's pedals and Match EQ's curves. An insert keeps a small
//! number that stands for its bank, so it stays a copyable value like every other insert.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// A bank: a number into this module's table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BankId(u32);

#[derive(Default)]
struct State {
    banks: Vec<Arc<Vec<f32>>>,
    /// The banks by their bits, so the same settings get the same number.
    ids: HashMap<Vec<u32>, u32>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    let m = STATE.get_or_init(|| Mutex::new(State::default()));
    // A panic while the lock was held leaves plain data behind: carry on with it.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The number for `bank`.
pub fn intern(bank: &[f32]) -> BankId {
    let bits: Vec<u32> = bank.iter().map(|x| x.to_bits()).collect();
    let mut s = state();
    if let Some(&id) = s.ids.get(&bits) {
        return BankId(id);
    }
    let id = s.banks.len() as u32;
    s.banks.push(Arc::new(bank.to_vec()));
    s.ids.insert(bits, id);
    BankId(id)
}

/// The settings `id` stands for.
pub fn get(id: BankId) -> Arc<Vec<f32>> {
    state()
        .banks
        .get(id.0 as usize)
        .cloned()
        .unwrap_or_default()
}

/// The bank an effect of `kind` plays with: `id`'s, else the one a new effect starts with.
/// Empty for an effect without a bank.
pub fn of(kind: prowave_engine::FxKind, id: Option<BankId>) -> Vec<f32> {
    match id {
        Some(id) => get(id).to_vec(),
        None => kind.ext().map(|k| k.default_bank()).unwrap_or_default(),
    }
}

/// A bank read from a file: at most as long as the effect's, without non-finite numbers.
/// `None` for an effect without a bank or an empty list.
pub fn from_doc(kind: prowave_engine::FxKind, doc: &[f32]) -> Option<BankId> {
    let len = kind.ext().map_or(0, |k| k.bank_len());
    if len == 0 || doc.is_empty() {
        return None;
    }
    let bank: Vec<f32> = doc
        .iter()
        .take(len)
        .map(|x| if x.is_finite() { *x } else { 0.0 })
        .collect();
    Some(intern(&bank))
}

#[cfg(test)]
mod tests {
    use super::*;
    use prowave_engine::FxKind;

    #[test]
    fn the_same_settings_get_the_same_number() {
        let a = intern(&[1.0, 2.0]);
        assert_eq!(a, intern(&[1.0, 2.0]));
        assert_ne!(a, intern(&[1.0, 3.0]));
        assert_eq!(*get(a), [1.0, 2.0]);
    }

    #[test]
    fn banks_from_a_file_are_capped_and_cleaned() {
        assert_eq!(from_doc(FxKind::Reverb, &[1.0]), None);
        assert_eq!(from_doc(FxKind::DelayDesigner, &[]), None);
        let id = from_doc(FxKind::DelayDesigner, &vec![f32::NAN; 100_000]).unwrap();
        let bank = get(id);
        assert_eq!(bank.len(), FxKind::DelayDesigner.ext().unwrap().bank_len());
        assert!(bank.iter().all(|x| *x == 0.0));
        assert!(!of(FxKind::Pedalboard, None).is_empty());
    }
}
