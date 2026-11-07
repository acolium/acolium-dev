#![forbid(unsafe_code)]
//! Small, allocation-conscious primitives shared by engine crates.

use core::{fmt, num::NonZeroU32};

/// Maximum payload bytes for one fixed-size native text-input task.
pub const INLINE_TEXT_INPUT_CAPACITY_BYTES: usize = 128;
/// Maximum UTF-8 bytes retained for one committed text-input transaction.
pub const MAX_TEXT_INPUT_COMMIT_BYTES: usize = 8_000;
/// Maximum number of fixed-size chunks needed to carry one committed text input.
pub const MAX_TEXT_INPUT_COMMIT_CHUNKS: usize = 64;

/// Fixed-capacity UTF-8 value for text that crosses bounded input queues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineUtf8<const CAPACITY: usize> {
    bytes: [u8; CAPACITY],
    len: u16,
}

impl<const CAPACITY: usize> InlineUtf8<CAPACITY> {
    /// Copies a complete UTF-8 value when it fits; oversized strings are rejected.
    #[must_use]
    pub fn try_from_str(value: &str) -> Option<Self> {
        if value.len() > CAPACITY || value.len() > usize::from(u16::MAX) {
            return None;
        }
        let mut bytes = [0; CAPACITY];
        bytes[..value.len()].copy_from_slice(value.as_bytes());
        Some(Self {
            bytes,
            len: u16::try_from(value.len()).expect("the length was checked above"),
        })
    }

    /// Returns the UTF-8 contents copied into this fixed-capacity value.
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..usize::from(self.len)])
            .expect("InlineUtf8 only stores complete UTF-8 strings")
    }

    /// Returns the UTF-8 byte length.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    /// Returns whether the payload is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Predefined CSS cursor behavior supported by the style and interaction pipeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Auto,
    None,
    Default,
    ContextMenu,
    Help,
    Pointer,
    Progress,
    Wait,
    Cell,
    Crosshair,
    Text,
    VerticalText,
    Alias,
    Copy,
    Move,
    NoDrop,
    NotAllowed,
    Grab,
    Grabbing,
    EResize,
    NResize,
    NeResize,
    NwResize,
    SResize,
    SeResize,
    SwResize,
    WResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize,
    AllScroll,
    ZoomIn,
    ZoomOut,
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
    pub const fn from_index(index: usize) -> Option<Self> {
        if index >= u32::MAX as usize {
            return None;
        }
        match NonZeroU32::new((index + 1) as u32) {
            Some(encoded) => Some(Self(encoded)),
            None => None,
        }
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

    use super::{INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, NodeId};

    #[test]
    fn node_id_round_trips_index() {
        let id = NodeId::from_index(42).expect("small index fits");
        assert_eq!(id.index(), 42);
    }

    #[test]
    fn node_id_rejects_the_reserved_maximum_index() {
        assert!(NodeId::from_index(u32::MAX as usize - 1).is_some());
        assert!(NodeId::from_index(u32::MAX as usize).is_none());
    }

    #[test]
    fn optional_node_id_uses_non_zero_niche() {
        assert_eq!(size_of::<NodeId>(), 4);
        assert_eq!(size_of::<Option<NodeId>>(), 4);
    }

    #[test]
    fn inline_utf8_preserves_complete_multibyte_values() {
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("Acrolium 東京")
            .expect("text fits the bounded payload");

        assert_eq!(text.as_str(), "Acrolium 東京");
        assert_eq!(text.len(), "Acrolium 東京".len());
        assert!(!text.is_empty());
    }

    #[test]
    fn inline_utf8_rejects_oversized_values_without_truncation() {
        assert!(InlineUtf8::<3>::try_from_str("éé").is_none());
        assert_eq!(
            InlineUtf8::<3>::try_from_str("猫")
                .expect("one three-byte code point fits")
                .as_str(),
            "猫"
        );
    }
}
