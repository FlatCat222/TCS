//! What the operating system says this process uses, including memory the
//! game doesn't control (GPU drivers, runtime). Compare with the game-owned
//! numbers from `engine_core::memory` (handoff section 13).

/// Process memory as the OS reports it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProcessMemory {
    /// Resident memory (the Windows "working set"), in bytes.
    pub working_set: u64,
    /// Committed virtual memory, in bytes.
    pub committed: u64,
}

/// The current numbers, or `None` where the OS doesn't provide them. Cheap
/// (one system call); fine once a second.
pub fn process_memory() -> Option<ProcessMemory> {
    let stats = memory_stats::memory_stats()?;
    Some(ProcessMemory {
        working_set: stats.physical_mem as u64,
        committed: stats.virtual_mem as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_memory_is_reported_on_desktop_platforms() {
        let m = process_memory().expect("Windows, Linux, and macOS report memory");
        assert!(m.working_set > 1024 * 1024, "{m:?}");
    }
}
