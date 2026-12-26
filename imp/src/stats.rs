//! # Counters
//!
//! Counts the arrays that the host and IMP create and free, and the updates that IMP makes, per
//! thread. A test can check that no array is left with `live()`. This module exists only under
//! `debug_assertions`, the condition under which IMP's own code counts, so a check cannot pass
//! because nothing was counted.
//!
//! ## Edge cases
//!
//! - `allocated` and `freed` include temporaries, so they depend on optimisations.
//! - A dry run, which finds the cell shape of an empty comprehension, counts its updates too.
//! - The index vector of a comprehension is not an array that was created, unless it can be the
//!   comprehension's result.
//! - An array does not leave its thread, so the counters of one thread are exact.

use std::cell::Cell;

use crate::rt::Counter;

/// The counters since the thread started, or since the last `reset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Arrays created, by the host or by IMP.
    pub allocated: usize,
    /// Arrays whose count reached 0.
    pub freed: usize,
    /// `@setVxAxS` that overwrote its array.
    pub updates_in_place: usize,
    /// `@setVxAxS` that copied its array first.
    pub updates_copied: usize,
}

thread_local! {
    static STATS: Cell<Stats> = const {
        Cell::new(Stats {
            allocated: 0,
            freed: 0,
            updates_in_place: 0,
            updates_copied: 0,
        })
    };
    static LIVE: Cell<usize> = const { Cell::new(0) };
    static LIVE_BUFFERS: Cell<usize> = const { Cell::new(0) };
}

/// This thread's counters.
pub fn get() -> Stats {
    STATS.get()
}

/// Sets this thread's counters to 0. `live()` does not change.
pub fn reset() {
    STATS.set(Stats::default());
}

/// The arrays that exist now on this thread.
pub fn live() -> usize {
    LIVE.get()
}

/// The buffers that IMP allocated and that exist now on this thread: data buffers, and
/// temporary ones that belong to no array. Descriptors and the buffers of a `Vec` do not count.
#[doc(hidden)]
pub fn live_buffers() -> usize {
    LIVE_BUFFERS.get()
}

/// Counts one event. Panics if more is freed than was allocated.
pub(crate) fn count(counter: Counter) {
    let mut stats = STATS.get();
    match counter {
        Counter::ArrayAllocated => {
            stats.allocated += 1;
            LIVE.set(LIVE.get() + 1);
        }
        Counter::ArrayFreed => {
            stats.freed += 1;
            LIVE.set(one_less(LIVE.get(), "array"));
        }
        Counter::BufferAllocated => LIVE_BUFFERS.set(LIVE_BUFFERS.get() + 1),
        Counter::BufferFreed => LIVE_BUFFERS.set(one_less(LIVE_BUFFERS.get(), "buffer")),
        Counter::UpdateInPlace => stats.updates_in_place += 1,
        Counter::UpdateCopied => stats.updates_copied += 1,
    }
    STATS.set(stats);
}

fn one_less(live: usize, what: &str) -> usize {
    live.checked_sub(1)
        .unwrap_or_else(|| panic!("invariant violated: a freed {what} was never allocated"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ImpArray;

    #[test]
    fn host_arrays_are_counted() {
        reset();
        let live_before = live();
        let a = ImpArray::vec(vec![1, 2]);
        let b = a.clone();
        assert_eq!((get().allocated, get().freed), (1, 0));
        assert_eq!(live(), live_before + 1);

        reset();
        assert_eq!(get(), Stats::default());
        assert_eq!(live(), live_before + 1);

        drop(a);
        assert_eq!(get().freed, 0);
        drop(b);
        assert_eq!(get().freed, 1);
        assert_eq!(live(), live_before);
    }
}
