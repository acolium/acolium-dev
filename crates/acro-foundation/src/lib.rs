#![forbid(unsafe_code)]
//! Small, allocation-conscious primitives shared by engine crates.

use core::{fmt, num::NonZeroU32};

/// CSS cursor behavior supported by the style and interaction pipeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Auto,
    Default,
    Pointer,
    Text,
}

/// Stable identity of a DOM node inside one document arena.
///
/// The stored value is `index + 1`, allowing Rust to represent
/// `Option<NodeId>` in the same four bytes as `NodeId`. DOM nodes carry several
/// optional links, so this niche materially reduces per-node memory on 64-bit
/// hosts compared with an arbitrary `u32` wrapper or `usize`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(NonZeroU32);

impl NodeId {
    /// Builds an ID from an arena index. The highest `u32` index is reserved by
    /// the non-zero encoding and therefore rejected.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        let encoded = index
            .checked_add(1)
            .and_then(|value| u32::try_from(value).ok())?;
        NonZeroU32::new(encoded).map(Self)
    }

    /// Returns the arena index represented by this ID.
    #[must_use]
    pub const fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }
}

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeId({})", self.index())
    }
}

#[cfg(test)]
mod tests {
    use core::mem::size_of;

    use super::NodeId;

    #[test]
    fn node_id_round_trips_index() {
        let id = NodeId::from_index(42).expect("small index fits");
        assert_eq!(id.index(), 42);
    }

    #[test]
    fn optional_node_id_uses_non_zero_niche() {
        assert_eq!(size_of::<NodeId>(), 4);
        assert_eq!(size_of::<Option<NodeId>>(), 4);
    }
}
