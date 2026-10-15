#![forbid(unsafe_code)]
//! Small, allocation-conscious primitives shared by engine crates.

use core::fmt;

/// Stable identity of a DOM node inside one document arena.
///
/// `u32` is intentional: it halves identity storage versus `usize` on 64-bit
/// hosts while still allowing documents far larger than practical browser
/// memory budgets. Creation fails rather than silently truncating.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    /// Builds an ID from an arena index.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        u32::try_from(index).ok().map(Self)
    }

    /// Returns the arena index represented by this ID.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeId({})", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::NodeId;

    #[test]
    fn node_id_round_trips_index() {
        let id = NodeId::from_index(42).expect("small index fits");
        assert_eq!(id.index(), 42);
    }
}
