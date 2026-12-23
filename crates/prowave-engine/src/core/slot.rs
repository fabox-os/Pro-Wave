//! A mailbox of one boxed value between threads, handed over through an atomic pointer: the
//! only `unsafe` of the mixing threads. Neither end takes a lock, allocates or frees.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Empty, or the owner of one `Box<T>` until a thread takes it.
pub(super) struct Slot<T: Send>(AtomicPtr<T>);

impl<T: Send> Slot<T> {
    pub fn new() -> Self {
        Self(AtomicPtr::new(null_mut()))
    }

    /// Leaves `value` here for any thread to take. Gives it back if the slot is in use.
    pub fn put(&self, value: Box<T>) -> Option<Box<T>> {
        let p = Box::into_raw(value);
        let stored = self
            .0
            .compare_exchange(null_mut(), p, Ordering::Release, Ordering::Relaxed);
        // SAFETY: the exchange failed, so `p`, which `Box::into_raw` just made, never left
        // this call.
        stored.err().map(|_| unsafe { Box::from_raw(p) })
    }

    /// The value, if one is here. Of two threads that ask, one gets it.
    pub fn take(&self) -> Option<Box<T>> {
        // A look first: swapping an empty slot would still take its cache line away from the
        // other threads.
        if self.0.load(Ordering::Relaxed).is_null() {
            return None;
        }
        let p = self.0.swap(null_mut(), Ordering::Acquire);
        // SAFETY: a pointer in the slot comes from `Box::into_raw` in `put`, and the swap
        // gave it to this call alone. `Acquire` pairs with the `Release` there, so what was
        // written to the value before is seen.
        (!p.is_null()).then(|| unsafe { Box::from_raw(p) })
    }
}

impl<T: Send> Drop for Slot<T> {
    fn drop(&mut self) {
        drop(self.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn a_slot_holds_one_value_and_gives_it_once() {
        let slot = Slot::new();
        assert!(slot.take().is_none());
        assert!(slot.put(Box::new(1)).is_none());
        assert_eq!(slot.put(Box::new(2)).as_deref(), Some(&2));
        assert_eq!(slot.take().as_deref(), Some(&1));
        assert!(slot.take().is_none());
        // What is still there goes with the slot (Miri reports it if it leaks).
        assert!(slot.put(Box::new(3)).is_none());
    }

    #[test]
    fn every_value_reaches_exactly_one_thread() {
        const VALUES: usize = if cfg!(miri) { 20 } else { 2_000 };
        let slot = Slot::new();
        let (sum, taken) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    while taken.load(Ordering::Relaxed) < VALUES {
                        match slot.take() {
                            Some(v) => {
                                sum.fetch_add(*v, Ordering::Relaxed);
                                taken.fetch_add(1, Ordering::Relaxed);
                            }
                            None => std::thread::yield_now(),
                        }
                    }
                });
            }
            for v in 1..=VALUES {
                let mut value = Box::new(v);
                while let Some(back) = slot.put(value) {
                    value = back;
                    std::thread::yield_now();
                }
            }
        });
        assert_eq!(sum.load(Ordering::Relaxed), VALUES * (VALUES + 1) / 2);
    }
}
