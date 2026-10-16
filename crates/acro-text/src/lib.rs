#![forbid(unsafe_code)]
//! Backend-neutral, retained text resources.

use core::num::NonZeroU32;
use std::sync::Arc;

/// A source string slot scoped to one immutable `TextResources` collection.
/// Renderers that cache derived resources across scene replacements must also
/// key those caches by the owning scene generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextResourceId(NonZeroU32);

impl TextResourceId {
    fn from_index(index: usize) -> Option<Self> {
        let encoded = index
            .checked_add(1)
            .and_then(|value| u32::try_from(value).ok())?;
        NonZeroU32::new(encoded).map(Self)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextResources(Arc<[String]>);

impl TextResources {
    #[must_use]
    pub fn source(&self, id: TextResourceId) -> Option<&str> {
        self.0.get(id.index()).map(String::as_str)
    }

    #[must_use]
    pub fn stats(&self) -> TextResourceStats {
        TextResourceStats {
            resource_count: self.0.len(),
            source_bytes: self.0.iter().map(String::len).sum(),
            source_capacity_bytes: self.0.iter().map(String::capacity).sum(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextResourceStats {
    pub resource_count: usize,
    pub source_bytes: usize,
    pub source_capacity_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextResourceError;

#[derive(Debug, Default)]
pub struct TextResourcesBuilder {
    sources: Vec<String>,
}

impl TextResourcesBuilder {
    pub fn push(&mut self, source: &str) -> Result<TextResourceId, TextResourceError> {
        let id = TextResourceId::from_index(self.sources.len()).ok_or(TextResourceError)?;
        self.sources.push(source.to_owned());
        Ok(id)
    }

    #[must_use]
    pub fn finish(self) -> TextResources {
        TextResources(self.sources.into())
    }
}

#[cfg(test)]
mod tests {
    use super::TextResourcesBuilder;

    #[test]
    fn source_ids_resolve_and_resource_storage_is_observable() {
        let mut builder = TextResourcesBuilder::default();
        let first = builder.push("hello").unwrap();
        let second = builder.push("世界").unwrap();
        let resources = builder.finish();

        assert_eq!(resources.source(first), Some("hello"));
        assert_eq!(resources.source(second), Some("世界"));
        let stats = resources.stats();
        assert_eq!(stats.resource_count, 2);
        assert_eq!(stats.source_bytes, "hello".len() + "世界".len());
        assert!(stats.source_capacity_bytes >= stats.source_bytes);
    }
}
