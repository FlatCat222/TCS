//! Per-type asset storage.

use engine_core::{Handle, HandleAllocator};

/// Where an asset is in its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadState {
    /// The handle exists; the data is not ready yet.
    Loading,
    Loaded,
    /// Loading failed; the message says why.
    Failed(String),
    /// The handle is stale (removed, or never issued by this store).
    Unknown,
}

enum Slot<T> {
    Loading,
    Loaded(T),
    Failed(String),
}

/// Stores all assets of type `T`.
pub struct Assets<T> {
    handles: HandleAllocator<T>,
    slots: Vec<Option<Slot<T>>>,
}

impl<T> Default for Assets<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Assets<T> {
    pub const fn new() -> Self {
        Self {
            handles: HandleAllocator::new(),
            slots: Vec::new(),
        }
    }

    /// Adds a ready asset.
    pub fn insert(&mut self, asset: T) -> Handle<T> {
        let handle = self.reserve();
        self.fill(handle, asset);
        handle
    }

    /// Issues a handle whose data is not ready yet ([`LoadState::Loading`]).
    pub fn reserve(&mut self) -> Handle<T> {
        let handle = self.handles.allocate();
        let i = handle.index() as usize;
        if i >= self.slots.len() {
            self.slots.resize_with(i + 1, || None);
        }
        self.slots[i] = Some(Slot::Loading);
        handle
    }

    /// Supplies the data for a handle. Returns `false` if the handle is stale
    /// (for example it was removed while loading), in which case the asset is
    /// dropped.
    pub fn fill(&mut self, handle: Handle<T>, asset: T) -> bool {
        self.set(handle, Slot::Loaded(asset))
    }

    /// Records that loading a handle failed.
    pub fn fail(&mut self, handle: Handle<T>, reason: impl Into<String>) -> bool {
        self.set(handle, Slot::Failed(reason.into()))
    }

    pub fn state(&self, handle: Handle<T>) -> LoadState {
        match self.slot(handle) {
            Some(Slot::Loading) => LoadState::Loading,
            Some(Slot::Loaded(_)) => LoadState::Loaded,
            Some(Slot::Failed(reason)) => LoadState::Failed(reason.clone()),
            None => LoadState::Unknown,
        }
    }

    /// The asset, if it is loaded.
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        match self.slot(handle)? {
            Slot::Loaded(asset) => Some(asset),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        if !self.handles.is_alive(handle) {
            return None;
        }
        match self.slots[handle.index() as usize].as_mut()? {
            Slot::Loaded(asset) => Some(asset),
            _ => None,
        }
    }

    /// Unloads an asset and invalidates its handle. Returns the asset if it
    /// was loaded.
    pub fn remove(&mut self, handle: Handle<T>) -> Option<T> {
        if !self.handles.free(handle) {
            return None;
        }
        match self.slots[handle.index() as usize].take()? {
            Slot::Loaded(asset) => Some(asset),
            _ => None,
        }
    }

    /// Number of live handles (loaded, loading, or failed).
    pub fn len(&self) -> usize {
        self.handles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// All loaded assets with their handles.
    pub fn iter(&self) -> impl Iterator<Item = (Handle<T>, &T)> {
        self.handles
            .iter()
            .filter_map(|h| match self.slots[h.index() as usize].as_ref()? {
                Slot::Loaded(asset) => Some((h, asset)),
                _ => None,
            })
    }

    fn slot(&self, handle: Handle<T>) -> Option<&Slot<T>> {
        if !self.handles.is_alive(handle) {
            return None;
        }
        self.slots[handle.index() as usize].as_ref()
    }

    fn set(&mut self, handle: Handle<T>, slot: Slot<T>) -> bool {
        if !self.handles.is_alive(handle) {
            return false;
        }
        self.slots[handle.index() as usize] = Some(slot);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_get_remove() {
        let mut assets = Assets::new();
        let h = assets.insert("rope");
        assert_eq!(assets.get(h), Some(&"rope"));
        assert_eq!(assets.state(h), LoadState::Loaded);
        assert_eq!(assets.remove(h), Some("rope"));
        assert_eq!(assets.get(h), None);
        assert_eq!(assets.state(h), LoadState::Unknown);
        assert!(assets.is_empty());
    }

    #[test]
    fn reserved_handle_loads_later() {
        let mut assets = Assets::new();
        let h = assets.reserve();
        assert_eq!(assets.state(h), LoadState::Loading);
        assert_eq!(assets.get(h), None);
        assert!(assets.fill(h, 7));
        assert_eq!(assets.get(h), Some(&7));
    }

    #[test]
    fn failed_load_reports_reason() {
        let mut assets = Assets::<u32>::new();
        let h = assets.reserve();
        assets.fail(h, "file not found");
        assert_eq!(assets.state(h), LoadState::Failed("file not found".into()));
        assert_eq!(assets.get(h), None);
    }

    #[test]
    fn fill_after_remove_is_rejected() {
        let mut assets = Assets::new();
        let h = assets.reserve();
        assets.remove(h);
        assert!(!assets.fill(h, 1), "a removed handle must not come back");
        let reused = assets.insert(2);
        assert_eq!(reused.index(), h.index());
        assert_eq!(assets.get(h), None);
        assert_eq!(assets.get(reused), Some(&2));
    }

    #[test]
    fn iter_skips_unloaded() {
        let mut assets = Assets::new();
        let a = assets.insert(1);
        let _loading = assets.reserve();
        let b = assets.insert(2);
        let all: Vec<_> = assets.iter().map(|(h, v)| (h, *v)).collect();
        assert_eq!(all, vec![(a, 1), (b, 2)]);
    }
}
