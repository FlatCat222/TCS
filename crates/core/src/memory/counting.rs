//! The counting global allocator (D-059). Developer builds only.
//!
//! Every block gets a small header in front of it holding the category it
//! was allocated in, so freeing it credits the right category no matter
//! which thread or scope frees it. Counted sizes are what the program asked
//! for; the header itself is not counted.
//!
//! # Safety
//!
//! This module is one of the few places that uses `unsafe` (D-009): a
//! `GlobalAlloc` implementation cannot be written without it. The argument:
//!
//! - **Header size.** For a request with alignment `align`, the header is
//!   `h = max(align, MIN_HEADER)` bytes. Alignments are powers of two, so
//!   `h` is a multiple of `align`.
//! - **Allocating.** We ask `System` for `size + h` bytes at alignment
//!   `align` (rejecting overflow), giving `base`. We return `base + h`,
//!   which is aligned (both terms are multiples of `align`) and has `size`
//!   usable bytes. The category byte lives at `base + h - 1`, inside the
//!   header, so the caller never touches it.
//! - **Freeing / reallocating.** The caller passes the same `layout` it
//!   allocated with (a `GlobalAlloc` contract), so we recompute the same
//!   `h` and recover `base = ptr - h` and the full layout we gave `System`.
//!   `System.realloc` keeps the bytes at the front, so the header (and its
//!   category byte) survives a reallocation.
//! - **No allocation inside the allocator.** Counters are atomics and the
//!   current category is a `const`-initialized thread-local `Cell` with no
//!   destructor, so neither allocates or re-enters the allocator.
//!
//! CI runs this module's test under Miri with **Tree Borrows**
//! (`-Zmiri-tree-borrows`). Reading the header goes just outside the range
//! of the pointer the caller hands back (a `Box` or `Vec` pointer is retagged
//! for its own bytes only). Stacked Borrows rejects that; Tree Borrows, the
//! newer aliasing model, allows it, like other `container_of`-style code.

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::{Category, CategoryStats, MemorySnapshot};

/// Smallest header, so the category byte always has room.
const MIN_HEADER: usize = 8;

/// Install with
/// `#[global_allocator] static ALLOC: CountingAllocator = CountingAllocator;`
/// in the game binary (developer builds only).
pub struct CountingAllocator;

struct Counters {
    current: AtomicU64,
    peak: AtomicU64,
    allocations: AtomicU64,
}

#[allow(clippy::declare_interior_mutable_const)] // Only used to fill COUNTERS.
const ZERO: Counters = Counters {
    current: AtomicU64::new(0),
    peak: AtomicU64::new(0),
    allocations: AtomicU64::new(0),
};

static COUNTERS: [Counters; Category::COUNT] = [ZERO; Category::COUNT];
static INSTALLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CURRENT: Cell<Category> = const { Cell::new(Category::Other) };
}

/// Sets this thread's category and returns the previous one.
pub(super) fn set_current(category: Category) -> Category {
    CURRENT
        .try_with(|c| c.replace(category))
        .unwrap_or(Category::Other)
}

fn current() -> Category {
    // During thread teardown the thread-local may be gone; count as Other.
    CURRENT.try_with(Cell::get).unwrap_or(Category::Other)
}

fn category_from(byte: u8) -> Category {
    Category::ALL
        .get(usize::from(byte))
        .copied()
        .unwrap_or(Category::Other)
}

pub(super) fn snapshot() -> Option<MemorySnapshot> {
    if !INSTALLED.load(Ordering::Relaxed) {
        return None;
    }
    let mut snapshot = MemorySnapshot::default();
    for (stats, counters) in snapshot.categories.iter_mut().zip(&COUNTERS) {
        *stats = CategoryStats {
            current: counters.current.load(Ordering::Relaxed),
            peak: counters.peak.load(Ordering::Relaxed),
            allocations: counters.allocations.load(Ordering::Relaxed),
        };
    }
    Some(snapshot)
}

fn header(align: usize) -> usize {
    align.max(MIN_HEADER)
}

/// The layout actually requested from `System` for a caller's `layout`.
fn outer(layout: Layout) -> Option<(Layout, usize)> {
    let h = header(layout.align());
    let size = layout.size().checked_add(h)?;
    Some((Layout::from_size_align(size, layout.align()).ok()?, h))
}

fn grow(category: Category, bytes: u64) {
    let c = &COUNTERS[category as usize];
    let now = c.current.fetch_add(bytes, Ordering::Relaxed) + bytes;
    c.peak.fetch_max(now, Ordering::Relaxed);
    c.allocations.fetch_add(1, Ordering::Relaxed);
}

fn shrink(category: Category, bytes: u64) {
    COUNTERS[category as usize]
        .current
        .fetch_sub(bytes, Ordering::Relaxed);
}

// SAFETY: see the module documentation.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some((outer, h)) = outer(layout) else {
            return std::ptr::null_mut();
        };
        // SAFETY: `outer` has a non-zero size (h >= 8).
        let base = unsafe { System.alloc(outer) };
        if base.is_null() {
            return base;
        }
        INSTALLED.store(true, Ordering::Relaxed);
        let category = current();
        // SAFETY: `base` points to `size + h` bytes; `h - 1 < h`.
        unsafe { base.add(h - 1).write(category as u8) };
        grow(category, layout.size() as u64);
        // SAFETY: `h <= size + h`, inside the block.
        unsafe { base.add(h) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let h = header(layout.align());
        // SAFETY: `ptr` came from `alloc`/`realloc` with this `layout`, so
        // `ptr - h` is the block's base and `ptr - 1` its category byte.
        let (base, category) = unsafe { (ptr.sub(h), category_from(ptr.sub(1).read())) };
        shrink(category, layout.size() as u64);
        // `outer` succeeded when this block was allocated with this layout.
        let outer = Layout::from_size_align(layout.size() + h, layout.align())
            .unwrap_or_else(|_| unreachable!("layout was valid when allocated"));
        // SAFETY: `base` was allocated by `System` with `outer`.
        unsafe { System.dealloc(base, outer) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let h = header(layout.align());
        let Some(new_outer) = new_size.checked_add(h) else {
            return std::ptr::null_mut();
        };
        if Layout::from_size_align(new_outer, layout.align()).is_err() {
            return std::ptr::null_mut();
        }
        // SAFETY: as in `dealloc`.
        let (base, category) = unsafe { (ptr.sub(h), category_from(ptr.sub(1).read())) };
        let old_outer = Layout::from_size_align(layout.size() + h, layout.align())
            .unwrap_or_else(|_| unreachable!("layout was valid when allocated"));
        // SAFETY: `base` was allocated by `System` with `old_outer`;
        // `new_outer` is non-zero and forms a valid layout (checked above).
        let new_base = unsafe { System.realloc(base, old_outer, new_outer) };
        if new_base.is_null() {
            return new_base;
        }
        // The header moved with the data; the category is unchanged.
        let (old, new) = (layout.size() as u64, new_size as u64);
        if new >= old {
            grow(category, new - old);
        } else {
            shrink(category, old - new);
            COUNTERS[category as usize]
                .allocations
                .fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: `h <= new_size + h`, inside the new block.
        unsafe { new_base.add(h) }
    }
}
