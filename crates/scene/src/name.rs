//! Human-readable entity names, for the inspector and logs.

use bevy_reflect::Reflect;

/// A label for an entity. Not unique and not used for lookups; it only makes
/// the scene tree readable.
#[derive(Debug, Clone, Default, PartialEq, Eq, Reflect)]
pub struct Name(pub String);

impl Name {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
