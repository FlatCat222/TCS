//! Game-owned memory, counted by category (handoff section 13).
//!
//! Code marks what it is allocating for with [`scope`]:
//!
//! ```
//! use engine_core::memory::{self, Category};
//!
//! let _memory = memory::scope(Category::Meshes);
//! let vertices: Vec<u8> = Vec::with_capacity(1024); // counted as Meshes
//! ```
//!
//! Allocations outside any scope count as [`Category::Other`]. A freed block
//! is credited back to the category it was allocated in, wherever it is
//! freed.
//!
//! Counting needs the [`CountingAllocator`] installed as the global
//! allocator, which only developer builds do (`alloc-stats` feature, D-059).
//! Without it, [`scope`] does nothing and [`snapshot`] returns `None`.

#[cfg(feature = "alloc-stats")]
mod counting;

#[cfg(feature = "alloc-stats")]
pub use counting::CountingAllocator;

const MIB: u64 = 1024 * 1024;

/// What memory is for. Matches the budget breakdown in handoff section 13,
/// plus `Tools` for developer tools, which don't count against the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Category {
    Meshes,
    Textures,
    Audio,
    /// Renderer, render targets, and CPU frame buffers (CPU side; GPU memory
    /// shows in the process working set).
    Render,
    /// Sim, ECS, scene, config.
    Sim,
    /// Everything not marked: startup, platform, libraries. Uses the slack.
    Other,
    /// The inspector and other developer tools. Not game-owned.
    Tools,
}

impl Category {
    pub const COUNT: usize = 7;

    pub const ALL: [Category; Self::COUNT] = [
        Category::Meshes,
        Category::Textures,
        Category::Audio,
        Category::Render,
        Category::Sim,
        Category::Other,
        Category::Tools,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Category::Meshes => "meshes",
            Category::Textures => "textures",
            Category::Audio => "audio",
            Category::Render => "render",
            Category::Sim => "sim",
            Category::Other => "other",
            Category::Tools => "tools",
        }
    }

    /// Whether it counts against the game's memory budget.
    pub fn is_game_owned(self) -> bool {
        self != Category::Tools
    }

    /// The TCS release budget for this category, in bytes (handoff
    /// section 13). `None` for tools.
    pub fn budget(self) -> Option<u64> {
        let mib = match self {
            Category::Meshes => 8,
            Category::Textures => 4,
            Category::Audio => 24,
            Category::Render => 8,
            Category::Sim => 4,
            Category::Other => 16,
            Category::Tools => return None,
        };
        Some(mib * MIB)
    }
}

/// The TCS release budget for all game-owned memory, in bytes.
pub const GAME_BUDGET: u64 = 64 * MIB;

/// One category's counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CategoryStats {
    /// Bytes allocated and not yet freed.
    pub current: u64,
    /// Highest `current` so far.
    pub peak: u64,
    /// Allocations and reallocations so far.
    pub allocations: u64,
}

/// All counters at one moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemorySnapshot {
    pub categories: [CategoryStats; Category::COUNT],
}

impl MemorySnapshot {
    pub fn get(&self, category: Category) -> CategoryStats {
        self.categories[category as usize]
    }

    /// Bytes currently held by the game (everything except tools).
    pub fn game_owned(&self) -> u64 {
        Category::ALL
            .iter()
            .filter(|c| c.is_game_owned())
            .map(|&c| self.get(c).current)
            .sum()
    }
}

/// Counts allocations on this thread as `category` until the returned guard
/// is dropped; then the previous category applies again. Scopes nest.
#[must_use = "the category applies only while the guard is alive"]
pub fn scope(category: Category) -> Scope {
    #[cfg(feature = "alloc-stats")]
    {
        Scope {
            previous: counting::set_current(category),
        }
    }
    #[cfg(not(feature = "alloc-stats"))]
    {
        let _ = category;
        Scope {}
    }
}

/// Restores the previous category when dropped. See [`scope`].
pub struct Scope {
    #[cfg(feature = "alloc-stats")]
    previous: Category,
}

impl Drop for Scope {
    fn drop(&mut self) {
        #[cfg(feature = "alloc-stats")]
        counting::set_current(self.previous);
    }
}

/// The counters right now, or `None` if the counting allocator isn't
/// installed. Doesn't allocate.
pub fn snapshot() -> Option<MemorySnapshot> {
    #[cfg(feature = "alloc-stats")]
    {
        counting::snapshot()
    }
    #[cfg(not(feature = "alloc-stats"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_add_up_to_the_game_budget() {
        let total: u64 = Category::ALL.iter().filter_map(|c| c.budget()).sum();
        assert_eq!(total, GAME_BUDGET);
    }

    #[test]
    fn categories_index_their_own_slot() {
        for (i, c) in Category::ALL.iter().enumerate() {
            assert_eq!(*c as usize, i);
        }
    }

    #[test]
    fn game_owned_excludes_tools() {
        let mut s = MemorySnapshot::default();
        s.categories[Category::Sim as usize].current = 10;
        s.categories[Category::Tools as usize].current = 1000;
        assert_eq!(s.game_owned(), 10);
    }
}
