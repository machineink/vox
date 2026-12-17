//! The game's heap, counted (native only): a global allocator that wraps the system's and keeps how
//! many bytes are live and how many allocations and frees there have been. The journal's gauges
//! (`gauges`) and its `memory` records (`sysinfo`) read it, so a report can say whether the game's
//! own memory grew over a run and how hard it churns, beside the process's resident size, which
//! also holds the graphics driver's and the system's.
//!
//! The cost is three relaxed atomic adds per allocation. Peak is not tracked here (a compare per
//! allocation would cost more); the gauge thread keeps the highest value it saw each second.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The wrapping allocator; `lib.rs` installs it.
pub struct Counting;

static LIVE: AtomicU64 = AtomicU64::new(0);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static FREES: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call is forwarded unchanged to `System`, which meets the contract; the counters
// only observe sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            LIVE.fetch_add(layout.size() as u64, Relaxed);
            ALLOCS.fetch_add(1, Relaxed);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            LIVE.fetch_add(layout.size() as u64, Relaxed);
            ALLOCS.fetch_add(1, Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size() as u64, Relaxed);
        FREES.fetch_add(1, Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            // the old block's bytes leave and the new size's arrive; it counts as one allocation
            LIVE.fetch_sub(layout.size() as u64, Relaxed);
            LIVE.fetch_add(new_size as u64, Relaxed);
            ALLOCS.fetch_add(1, Relaxed);
            FREES.fetch_add(1, Relaxed);
        }
        p
    }
}

/// What the counters say now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heap {
    /// bytes in live allocations
    pub live: u64,
    /// allocations and frees since the process started
    pub allocs: u64,
    pub frees: u64,
}

pub fn now() -> Heap {
    Heap { live: LIVE.load(Relaxed), allocs: ALLOCS.load(Relaxed), frees: FREES.load(Relaxed) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counters move with an allocation when this crate's test binary runs with the counting
    /// allocator (the lib installs it), and never go backwards in `allocs`.
    #[test]
    fn counters_see_allocations() {
        let before = now();
        let v: Vec<u8> = Vec::with_capacity(1 << 20);
        let during = now();
        assert!(during.allocs > before.allocs);
        drop(v);
        assert!(now().frees > before.frees);
    }
}
