use std::sync::{Arc, Mutex, MutexGuard};

use acro_dom::{
    DEFAULT_MAX_DOCUMENT_ATTRIBUTES, DEFAULT_MAX_DOCUMENT_NODES, DEFAULT_MAX_DOCUMENT_STRING_BYTES,
    Document, DomMemoryStats,
};

use crate::NavigationGeneration;

/// Logical limits applied before a document is copied into a cross-thread snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentSnapshotLimits {
    max_nodes: usize,
    max_attributes: usize,
    max_string_payload_bytes: usize,
}

impl DocumentSnapshotLimits {
    /// Creates limits at or below the corresponding document limits.
    pub fn new(
        max_nodes: usize,
        max_attributes: usize,
        max_string_payload_bytes: usize,
    ) -> Result<Self, InvalidDocumentSnapshotLimits> {
        if !(1..=DEFAULT_MAX_DOCUMENT_NODES).contains(&max_nodes)
            || max_attributes > DEFAULT_MAX_DOCUMENT_ATTRIBUTES
            || max_string_payload_bytes > DEFAULT_MAX_DOCUMENT_STRING_BYTES
        {
            return Err(InvalidDocumentSnapshotLimits);
        }
        Ok(Self {
            max_nodes,
            max_attributes,
            max_string_payload_bytes,
        })
    }

    /// Returns the maximum number of DOM nodes admitted by these limits.
    #[must_use]
    pub const fn max_nodes(self) -> usize {
        self.max_nodes
    }

    /// Returns the maximum number of DOM attributes admitted by these limits.
    #[must_use]
    pub const fn max_attributes(self) -> usize {
        self.max_attributes
    }

    /// Returns the maximum string payload admitted by these limits.
    #[must_use]
    pub const fn max_string_payload_bytes(self) -> usize {
        self.max_string_payload_bytes
    }

    fn admits(self, stats: DomMemoryStats) -> bool {
        stats.node_count <= self.max_nodes
            && stats.attribute_count <= self.max_attributes
            && stats.string_payload_bytes <= self.max_string_payload_bytes
    }
}

impl Default for DocumentSnapshotLimits {
    fn default() -> Self {
        Self {
            max_nodes: DEFAULT_MAX_DOCUMENT_NODES,
            max_attributes: DEFAULT_MAX_DOCUMENT_ATTRIBUTES,
            max_string_payload_bytes: DEFAULT_MAX_DOCUMENT_STRING_BYTES,
        }
    }
}

/// Invalid logical document-snapshot limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidDocumentSnapshotLimits;

/// Immutable document data tagged with its page and DOM revision.
#[derive(Debug)]
pub struct DocumentSnapshot {
    generation: NavigationGeneration,
    revision: u64,
    document: Document,
}

impl DocumentSnapshot {
    /// Returns the navigation generation that owns this document.
    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    /// Returns the document mutation revision captured by this snapshot.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Borrows the captured document.
    #[must_use]
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// Consumes this snapshot and returns its captured document.
    #[must_use]
    pub fn into_document(self) -> Document {
        self.document
    }
}

#[derive(Debug)]
struct SnapshotState {
    generation: NavigationGeneration,
    limits: DocumentSnapshotLimits,
    latest_revision: Option<u64>,
    pending: Option<DocumentSnapshot>,
    capture_in_flight: bool,
    retired: bool,
}

/// Thread-safe, latest-only mailbox for one page's changed document snapshots.
///
/// DOM inspection and cloning happen before taking the mailbox lock. The lock only protects
/// revision metadata, one in-flight capture reservation and moving the pending snapshot into or
/// out of the slot.
#[derive(Clone, Debug)]
pub struct LatestDocumentSnapshot {
    state: Arc<Mutex<SnapshotState>>,
}

/// Result of attempting to capture the current document into a snapshot mailbox.
// Preserve the allocation-free, Copy diagnostic result while carrying bounded DOM statistics.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum DocumentSnapshotCaptureOutcome {
    /// A snapshot was placed in the empty mailbox.
    Published { revision: u64 },
    /// The pending snapshot was replaced by this newer revision.
    ReplacedPending {
        discarded_revision: u64,
        revision: u64,
    },
    /// This revision has already been captured.
    Unchanged { revision: u64 },
    /// Another call is already checking or cloning a document for this mailbox; retry afterward.
    CaptureInProgress,
    /// The supplied document revision predates a revision already captured.
    StaleRevision { latest_revision: u64, revision: u64 },
    /// The requested generation does not own this mailbox.
    StaleGeneration,
    /// The document exceeds one or more logical snapshot limits.
    OverLimit { stats: DomMemoryStats },
    /// The mailbox has been retired after a generation mismatch.
    Retired,
    /// The page runner has not finished the active task's microtask checkpoint.
    CheckpointPending,
    /// The page runner no longer has a document to capture.
    DocumentUnavailable,
}

struct SnapshotCaptureReservation<'a> {
    mailbox: &'a LatestDocumentSnapshot,
}

impl Drop for SnapshotCaptureReservation<'_> {
    fn drop(&mut self) {
        self.mailbox.lock_state().capture_in_flight = false;
    }
}

/// Result of taking a snapshot from the mailbox for the current page generation.
#[allow(
    clippy::large_enum_variant,
    reason = "moving snapshots by value avoids one allocation for each document update"
)]
#[must_use]
#[derive(Debug)]
pub enum DocumentSnapshotTakeOutcome {
    /// The latest pending snapshot was removed from the mailbox.
    Snapshot(DocumentSnapshot),
    /// No newer snapshot is waiting.
    Empty,
    /// The mailbox generation changed and the pending snapshot was discarded.
    StaleGeneration { discarded_pending: bool },
    /// A previous stale-generation take retired this mailbox.
    Retired,
}

impl LatestDocumentSnapshot {
    /// Creates a single-slot mailbox for one navigation generation.
    #[must_use]
    pub fn new(generation: NavigationGeneration, limits: DocumentSnapshotLimits) -> Self {
        Self::with_initial_revision(generation, limits, None)
    }

    pub(crate) fn with_initial_revision(
        generation: NavigationGeneration,
        limits: DocumentSnapshotLimits,
        initial_revision: Option<u64>,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(SnapshotState {
                generation,
                limits,
                latest_revision: initial_revision,
                pending: None,
                capture_in_flight: false,
                retired: false,
            })),
        }
    }

    /// Captures a changed document if it belongs to this mailbox and fits its limits.
    ///
    /// An unchanged revision is rejected before a document scan or clone. A clone is built
    /// outside the mutex, then atomically inserted; at most one pending snapshot is retained.
    pub fn capture(
        &self,
        generation: NavigationGeneration,
        document: &Document,
    ) -> DocumentSnapshotCaptureOutcome {
        let revision = document.mutation_revision();
        let limits = {
            let mut state = self.lock_state();
            if state.retired {
                return DocumentSnapshotCaptureOutcome::Retired;
            }
            if generation != state.generation {
                return DocumentSnapshotCaptureOutcome::StaleGeneration;
            }
            if let Some(latest_revision) = state.latest_revision {
                if revision == latest_revision {
                    return DocumentSnapshotCaptureOutcome::Unchanged { revision };
                }
                if revision < latest_revision {
                    return DocumentSnapshotCaptureOutcome::StaleRevision {
                        latest_revision,
                        revision,
                    };
                }
            }
            if state.capture_in_flight {
                return DocumentSnapshotCaptureOutcome::CaptureInProgress;
            }
            state.capture_in_flight = true;
            state.limits
        };
        let _reservation = SnapshotCaptureReservation { mailbox: self };

        let stats = document.memory_stats();
        if !limits.admits(stats) {
            return DocumentSnapshotCaptureOutcome::OverLimit { stats };
        }
        let snapshot = DocumentSnapshot {
            generation,
            revision,
            document: document.clone(),
        };

        let (outcome, discarded) = {
            let mut state = self.lock_state();
            if state.retired {
                return DocumentSnapshotCaptureOutcome::Retired;
            }
            if generation != state.generation {
                return DocumentSnapshotCaptureOutcome::StaleGeneration;
            }
            if let Some(latest_revision) = state.latest_revision {
                if revision == latest_revision {
                    return DocumentSnapshotCaptureOutcome::Unchanged { revision };
                }
                if revision < latest_revision {
                    return DocumentSnapshotCaptureOutcome::StaleRevision {
                        latest_revision,
                        revision,
                    };
                }
            }

            let discarded = state.pending.replace(snapshot);
            state.latest_revision = Some(revision);
            let outcome = match discarded.as_ref() {
                Some(previous) => DocumentSnapshotCaptureOutcome::ReplacedPending {
                    discarded_revision: previous.revision,
                    revision,
                },
                None => DocumentSnapshotCaptureOutcome::Published { revision },
            };
            (outcome, discarded)
        };
        drop(discarded);
        outcome
    }

    /// Takes the pending snapshot or retires and clears the mailbox on generation mismatch.
    pub fn take(&self, current_generation: NavigationGeneration) -> DocumentSnapshotTakeOutcome {
        let mut state = self.lock_state();
        if state.retired {
            return DocumentSnapshotTakeOutcome::Retired;
        }
        if current_generation != state.generation {
            let discarded = state.pending.take();
            state.retired = true;
            let discarded_pending = discarded.is_some();
            drop(state);
            drop(discarded);
            return DocumentSnapshotTakeOutcome::StaleGeneration { discarded_pending };
        }
        match state.pending.take() {
            Some(snapshot) => DocumentSnapshotTakeOutcome::Snapshot(snapshot),
            None => DocumentSnapshotTakeOutcome::Empty,
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, SnapshotState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use acro_dom::{Attribute, Document, DocumentLimits};
    use acro_foundation::NodeId;

    use crate::{
        DocumentSnapshotCaptureOutcome, DocumentSnapshotLimits, DocumentSnapshotTakeOutcome,
        LatestDocumentSnapshot, NavigationController,
    };

    fn generation() -> crate::NavigationGeneration {
        NavigationController::new("fixture://local/one.html").current_generation()
    }

    fn document() -> (Document, NodeId) {
        let mut document = Document::new();
        let element = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("fixture element fits");
        let text = document.create_text("Ready").expect("fixture text fits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        document
            .append_child(element, text)
            .expect("text is detached");
        (document, text)
    }

    #[test]
    fn captures_only_changed_revisions_and_coalesces_to_the_latest_pending_copy() {
        let generation = generation();
        let mailbox = LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
        let (mut document, text) = document();
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Published { revision: 4 }
        );
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Unchanged { revision: 4 }
        );

        document
            .set_text_node_data(text, "Working")
            .expect("text update fits");
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::ReplacedPending {
                discarded_revision: 4,
                revision: 5,
            }
        );

        let DocumentSnapshotTakeOutcome::Snapshot(snapshot) = mailbox.take(generation) else {
            panic!("latest snapshot should be ready");
        };
        assert_eq!(snapshot.generation(), generation);
        assert_eq!(snapshot.revision(), 5);
        assert_eq!(snapshot.document().mutation_revision(), 5);
        assert_eq!(
            snapshot.document().node(text).map(acro_dom::Node::kind),
            document.node(text).map(acro_dom::Node::kind)
        );
        assert!(matches!(
            mailbox.take(generation),
            DocumentSnapshotTakeOutcome::Empty
        ));
    }

    #[test]
    fn an_initial_revision_can_be_seeded_without_publishing_a_snapshot() {
        let generation = generation();
        let (mut document, text) = document();
        let mailbox = LatestDocumentSnapshot::with_initial_revision(
            generation,
            DocumentSnapshotLimits::default(),
            Some(document.mutation_revision()),
        );

        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Unchanged {
                revision: document.mutation_revision()
            }
        );
        assert!(matches!(
            mailbox.take(generation),
            DocumentSnapshotTakeOutcome::Empty
        ));

        document
            .set_text_node_data(text, "Working")
            .expect("text update fits");
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Published { revision: 5 }
        );
    }

    #[test]
    fn rejects_stale_revisions_and_snapshots_that_exceed_logical_limits() {
        let generation = generation();
        let mailbox = LatestDocumentSnapshot::new(
            generation,
            DocumentSnapshotLimits::new(2, 1, 16).expect("limits are valid"),
        );
        let (mut document, text) = document();
        assert!(matches!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::OverLimit { .. }
        ));
        assert!(matches!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::OverLimit { .. }
        ));

        let small_mailbox =
            LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
        document
            .set_text_node_data(text, "Work")
            .expect("text update fits");
        assert!(matches!(
            small_mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Published { revision: 5 }
        ));
        let stale_document = document.clone();
        document
            .set_text_node_data(text, "Done")
            .expect("text update fits");
        assert!(matches!(
            small_mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::ReplacedPending { revision: 6, .. }
        ));
        assert_eq!(
            small_mailbox.capture(generation, &stale_document),
            DocumentSnapshotCaptureOutcome::StaleRevision {
                latest_revision: 6,
                revision: 5,
            }
        );
    }

    #[test]
    fn stale_generation_retires_the_mailbox_and_discards_its_pending_copy() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let generation = navigation.current_generation();
        let mailbox = LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
        let (document, _) = document();
        assert!(matches!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Published { .. }
        ));

        let current_generation = navigation.navigate("fixture://local/two.html");
        assert!(matches!(
            mailbox.take(current_generation),
            DocumentSnapshotTakeOutcome::StaleGeneration {
                discarded_pending: true,
            }
        ));
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Retired
        );
        assert!(matches!(
            mailbox.take(generation),
            DocumentSnapshotTakeOutcome::Retired
        ));
    }

    #[test]
    fn snapshot_limits_reject_invalid_values_and_allow_lower_caps() {
        assert!(DocumentSnapshotLimits::new(0, 0, 0).is_err());
        assert!(DocumentSnapshotLimits::new(DEFAULT_MAX_NODES_PLUS_ONE, 0, 0).is_err());
        assert!(DocumentSnapshotLimits::new(1, 0, 0).is_ok());
        let lower_limits = DocumentSnapshotLimits::new(1, 0, 0).unwrap();
        assert_eq!(lower_limits.max_nodes(), 1);
        assert_eq!(lower_limits.max_attributes(), 0);
        assert_eq!(lower_limits.max_string_payload_bytes(), 0);
        assert!(
            Document::with_limits(DocumentLimits {
                max_nodes: 1,
                max_attributes: 0,
                max_string_payload_bytes: 0,
            })
            .is_ok()
        );
    }

    #[test]
    fn snapshots_can_be_published_and_taken_across_threads() {
        let generation = generation();
        let mailbox = LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
        let (document, _) = document();
        let producer_mailbox = mailbox.clone();
        let producer = std::thread::spawn(move || producer_mailbox.capture(generation, &document));
        assert_eq!(
            producer.join().expect("producer thread completes"),
            DocumentSnapshotCaptureOutcome::Published { revision: 4 }
        );

        let DocumentSnapshotTakeOutcome::Snapshot(snapshot) = mailbox.take(generation) else {
            panic!("published snapshot should be available");
        };
        assert_eq!(
            std::thread::spawn(move || snapshot.revision())
                .join()
                .expect("consumer thread completes"),
            4
        );
    }

    #[test]
    fn an_in_flight_capture_blocks_a_second_document_clone() {
        let generation = generation();
        let mailbox = LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
        let (document, _) = document();
        let reservation = {
            mailbox.lock_state().capture_in_flight = true;
            super::SnapshotCaptureReservation { mailbox: &mailbox }
        };

        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::CaptureInProgress
        );

        drop(reservation);
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Published { revision: 4 }
        );
        assert_eq!(
            mailbox.capture(generation, &document),
            DocumentSnapshotCaptureOutcome::Unchanged { revision: 4 }
        );
    }

    const DEFAULT_MAX_NODES_PLUS_ONE: usize = acro_dom::DEFAULT_MAX_DOCUMENT_NODES + 1;
}
