//! Per-navigation bounded image work and immutable publication.

use acro_image::{
    DecodedImage, ImageError, ImageFormat, ImageInfo, ImageResources, ImageResourcesBuilder,
    MAX_ENCODED_IMAGE_BYTES, MAX_IMAGE_SOURCE_BYTES, MAX_IMAGES_PER_COLLECTION,
    decode_image_with_format,
};
use std::collections::{HashMap, VecDeque};
use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

pub const MAX_CONCURRENT_IMAGE_DECODES: usize = 2;
pub const MAX_PAGE_ENCODED_IMAGE_BYTES: usize = 32 * 1024 * 1024;

static NEXT_PAGE_OWNER_ID: AtomicU64 = AtomicU64::new(1);

/// Identifies one navigation within one page-resource owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NavigationGeneration {
    owner: NonZeroU64,
    sequence: NonZeroU64,
}

impl NavigationGeneration {
    #[must_use]
    pub const fn owner_id(self) -> NonZeroU64 {
        self.owner
    }

    #[must_use]
    pub const fn sequence(self) -> NonZeroU64 {
        self.sequence
    }
}

/// Identifies an image request within a page-resource owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageRequestId(NonZeroU64);

impl ImageRequestId {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceOwnerError {
    OwnerIdExhausted,
    NavigationGenerationExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageEnqueueError {
    StaleGeneration,
    SourceTooLarge,
    EncodedImageTooLarge,
    RequestLimit,
    Backpressure,
    RequestIdExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageResourceStats {
    pub generation: NavigationGeneration,
    pub accepted_request_count: usize,
    pub queued_request_count: usize,
    pub active_decode_count: usize,
    pub encoded_bytes_reserved: usize,
    pub decoded_resource_count: usize,
    pub decoded_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageResourceOutcome {
    Decoded(ImageInfo),
    Failed(ImageError),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageResourceUpdate {
    Applied {
        generation: NavigationGeneration,
        request_id: ImageRequestId,
        source: Box<str>,
        outcome: PageResourceOutcome,
        layout_invalidated: bool,
        paint_invalidated: bool,
    },
    IgnoredStale {
        generation: NavigationGeneration,
        request_id: ImageRequestId,
    },
}

struct PendingDecode {
    generation: NavigationGeneration,
    request_id: ImageRequestId,
    source: Box<str>,
    format: ImageFormat,
    bytes: Vec<u8>,
    encoded_reservation: EncodedReservation,
}

struct EncodedReservation {
    counter: Arc<AtomicUsize>,
    bytes: usize,
}

impl EncodedReservation {
    fn reserve(counter: Arc<AtomicUsize>, bytes: usize) -> Option<Self> {
        counter
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                let next = current.checked_add(bytes)?;
                (next <= MAX_PAGE_ENCODED_IMAGE_BYTES).then_some(next)
            })
            .ok()
            .map(|_| Self { counter, bytes })
    }
}

impl Drop for EncodedReservation {
    fn drop(&mut self) {
        self.counter.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

struct DecodePermit {
    active_count: Arc<AtomicUsize>,
    _encoded_reservation: EncodedReservation,
}

impl Drop for DecodePermit {
    fn drop(&mut self) {
        self.active_count.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A bounded lease that an external worker may run away from the page event loop.
#[must_use = "run the job on a bounded worker and publish its completion"]
pub struct ImageDecodeJob {
    generation: NavigationGeneration,
    request_id: ImageRequestId,
    source: Box<str>,
    format: ImageFormat,
    bytes: Vec<u8>,
    cancelled: Arc<AtomicBool>,
    permit: DecodePermit,
}

impl ImageDecodeJob {
    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    #[must_use]
    pub const fn request_id(&self) -> ImageRequestId {
        self.request_id
    }

    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Runs the bounded decoder. A cancelled job avoids entering the decoder when possible.
    #[must_use = "publish the completion to its page-resource owner"]
    pub fn decode(self) -> ImageDecodeCompletion {
        let Self {
            generation,
            request_id,
            source,
            format,
            bytes,
            cancelled,
            permit,
        } = self;
        let outcome = if cancelled.load(Ordering::Acquire) {
            DecodeOutcome::Cancelled
        } else {
            match decode_image_with_format(&bytes, format) {
                Ok(image) => DecodeOutcome::Decoded(image),
                Err(error) => DecodeOutcome::Failed(error),
            }
        };
        ImageDecodeCompletion {
            generation,
            request_id,
            source,
            outcome,
            cancelled,
            _permit: permit,
        }
    }
}

enum DecodeOutcome {
    Decoded(DecodedImage),
    Failed(ImageError),
    Cancelled,
}

/// An immutable decode result that still holds its concurrency and byte-budget lease.
#[must_use = "publish or drop this completion to release its resource lease"]
pub struct ImageDecodeCompletion {
    generation: NavigationGeneration,
    request_id: ImageRequestId,
    source: Box<str>,
    outcome: DecodeOutcome,
    cancelled: Arc<AtomicBool>,
    _permit: DecodePermit,
}

/// Owns bounded image requests for one page navigation and publishes immutable snapshots.
pub struct PageResourceOwner {
    owner_id: NonZeroU64,
    generation: NavigationGeneration,
    next_request_id: Option<NonZeroU64>,
    accepted_request_count: usize,
    pending: VecDeque<PendingDecode>,
    requests_by_source: HashMap<Box<str>, ImageRequestId>,
    active_decodes: HashMap<ImageRequestId, Weak<AtomicBool>>,
    encoded_bytes: Arc<AtomicUsize>,
    active_decode_count: Arc<AtomicUsize>,
    images: ImageResourcesBuilder,
    decoded_resource_count: usize,
    decoded_bytes: usize,
    snapshot: Option<Arc<ImageResources>>,
}

impl PageResourceOwner {
    pub fn new() -> Result<Self, ResourceOwnerError> {
        let owner_id = NEXT_PAGE_OWNER_ID
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                (current < u64::MAX).then_some(current + 1)
            })
            .ok()
            .and_then(NonZeroU64::new)
            .ok_or(ResourceOwnerError::OwnerIdExhausted)?;
        let generation = NavigationGeneration {
            owner: owner_id,
            sequence: NonZeroU64::MIN,
        };
        Ok(Self {
            owner_id,
            generation,
            next_request_id: NonZeroU64::MIN.into(),
            accepted_request_count: 0,
            pending: VecDeque::new(),
            requests_by_source: HashMap::new(),
            active_decodes: HashMap::new(),
            encoded_bytes: Arc::new(AtomicUsize::new(0)),
            active_decode_count: Arc::new(AtomicUsize::new(0)),
            images: ImageResourcesBuilder::default(),
            decoded_resource_count: 0,
            decoded_bytes: 0,
            snapshot: None,
        })
    }

    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    /// Invalidates the previous navigation and releases queued encoded bytes.
    pub fn begin_navigation(&mut self) -> Result<NavigationGeneration, ResourceOwnerError> {
        let sequence = self
            .generation
            .sequence
            .get()
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(ResourceOwnerError::NavigationGenerationExhausted)?;
        for cancelled in self.active_decodes.values().filter_map(Weak::upgrade) {
            cancelled.store(true, Ordering::Release);
        }
        self.generation = NavigationGeneration {
            owner: self.owner_id,
            sequence,
        };
        self.pending.clear();
        self.requests_by_source.clear();
        self.accepted_request_count = 0;
        self.images = ImageResourcesBuilder::default();
        self.decoded_resource_count = 0;
        self.decoded_bytes = 0;
        self.snapshot = None;
        Ok(self.generation)
    }

    /// Queues already-fetched bytes. Queue growth and in-flight bytes share one page budget.
    pub fn enqueue_encoded(
        &mut self,
        generation: NavigationGeneration,
        source: &str,
        format: ImageFormat,
        bytes: Vec<u8>,
    ) -> Result<ImageRequestId, ImageEnqueueError> {
        if generation != self.generation {
            return Err(ImageEnqueueError::StaleGeneration);
        }
        self.prune_abandoned_decodes();
        if source.len() > MAX_IMAGE_SOURCE_BYTES {
            return Err(ImageEnqueueError::SourceTooLarge);
        }
        if bytes.len() > MAX_ENCODED_IMAGE_BYTES {
            return Err(ImageEnqueueError::EncodedImageTooLarge);
        }
        if let Some(request_id) = self.requests_by_source.get(source) {
            return Ok(*request_id);
        }
        if self.accepted_request_count >= MAX_IMAGES_PER_COLLECTION {
            return Err(ImageEnqueueError::RequestLimit);
        }
        let encoded_reservation =
            EncodedReservation::reserve(Arc::clone(&self.encoded_bytes), bytes.len())
                .ok_or(ImageEnqueueError::Backpressure)?;
        let request_id = self
            .next_request_id
            .take()
            .map(ImageRequestId)
            .ok_or(ImageEnqueueError::RequestIdExhausted)?;
        self.next_request_id = request_id.0.get().checked_add(1).and_then(NonZeroU64::new);
        self.accepted_request_count += 1;
        self.requests_by_source.insert(source.into(), request_id);
        self.pending.push_back(PendingDecode {
            generation,
            request_id,
            source: source.into(),
            format,
            bytes,
            encoded_reservation,
        });
        Ok(request_id)
    }

    /// Returns the next job while fewer than two decode leases are active.
    pub fn take_decode_job(&mut self) -> Option<ImageDecodeJob> {
        self.prune_abandoned_decodes();
        if self.active_decode_count.load(Ordering::Acquire) >= MAX_CONCURRENT_IMAGE_DECODES {
            return None;
        }
        let PendingDecode {
            generation,
            request_id,
            source,
            format,
            bytes,
            encoded_reservation,
        } = self.pending.pop_front()?;
        self.active_decode_count.fetch_add(1, Ordering::AcqRel);
        let cancelled = Arc::new(AtomicBool::new(false));
        self.active_decodes
            .insert(request_id, Arc::downgrade(&cancelled));
        Some(ImageDecodeJob {
            generation,
            request_id,
            source,
            format,
            bytes,
            cancelled,
            permit: DecodePermit {
                active_count: Arc::clone(&self.active_decode_count),
                _encoded_reservation: encoded_reservation,
            },
        })
    }

    /// Publishes only current-generation completions. Old-navigation results are discarded.
    pub fn publish(&mut self, completion: ImageDecodeCompletion) -> PageResourceUpdate {
        let ImageDecodeCompletion {
            generation,
            request_id,
            source,
            outcome,
            cancelled,
            _permit,
        } = completion;
        if generation.owner == self.owner_id {
            self.active_decodes.remove(&request_id);
        }
        if generation != self.generation {
            drop(_permit);
            return PageResourceUpdate::IgnoredStale {
                generation,
                request_id,
            };
        }
        if cancelled.load(Ordering::Acquire) {
            drop(_permit);
            return PageResourceUpdate::Applied {
                generation,
                request_id,
                source,
                outcome: PageResourceOutcome::Cancelled,
                layout_invalidated: false,
                paint_invalidated: false,
            };
        }
        let (outcome, layout_invalidated, paint_invalidated) = match outcome {
            DecodeOutcome::Decoded(image) => {
                let width = image.width();
                let height = image.height();
                let decoded_bytes = image.decoded_bytes();
                match self.images.push_decoded(&source, image) {
                    Ok(id) => {
                        self.decoded_resource_count += 1;
                        self.decoded_bytes += decoded_bytes;
                        self.snapshot = None;
                        (
                            PageResourceOutcome::Decoded(ImageInfo { id, width, height }),
                            true,
                            true,
                        )
                    }
                    Err(error) => (PageResourceOutcome::Failed(error), false, true),
                }
            }
            DecodeOutcome::Failed(error) => (PageResourceOutcome::Failed(error), false, true),
            DecodeOutcome::Cancelled => (PageResourceOutcome::Cancelled, false, false),
        };
        drop(_permit);
        PageResourceUpdate::Applied {
            generation,
            request_id,
            source,
            outcome,
            layout_invalidated,
            paint_invalidated,
        }
    }

    /// Returns the latest immutable image set; older snapshots remain valid after later results.
    pub fn image_resources(&mut self) -> Arc<ImageResources> {
        if self.snapshot.is_none() {
            self.snapshot = Some(Arc::new(self.images.snapshot()));
        }
        Arc::clone(self.snapshot.as_ref().expect("snapshot was initialized"))
    }

    #[must_use]
    pub fn stats(&self) -> PageResourceStats {
        PageResourceStats {
            generation: self.generation,
            accepted_request_count: self.accepted_request_count,
            queued_request_count: self.pending.len(),
            active_decode_count: self.active_decode_count.load(Ordering::Acquire),
            encoded_bytes_reserved: self.encoded_bytes.load(Ordering::Acquire),
            decoded_resource_count: self.decoded_resource_count,
            decoded_bytes: self.decoded_bytes,
        }
    }

    fn prune_abandoned_decodes(&mut self) {
        let abandoned = self
            .active_decodes
            .iter()
            .filter_map(|(request_id, cancellation)| {
                (cancellation.strong_count() == 0).then_some(*request_id)
            })
            .collect::<Vec<_>>();
        if abandoned.is_empty() {
            return;
        }
        for request_id in &abandoned {
            self.active_decodes.remove(request_id);
        }
        self.requests_by_source
            .retain(|_, active_request| !abandoned.contains(active_request));
    }
}

impl Drop for PageResourceOwner {
    fn drop(&mut self) {
        for cancelled in self.active_decodes.values().filter_map(Weak::upgrade) {
            cancelled.store(true, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ImageEnqueueError, MAX_CONCURRENT_IMAGE_DECODES, MAX_PAGE_ENCODED_IMAGE_BYTES,
        NavigationGeneration, PageResourceOutcome, PageResourceOwner, PageResourceUpdate,
    };
    use acro_image::{ImageError, ImageFormat};

    const JPEG: &[u8] = include_bytes!("../../../tests/fixtures/intrinsic.jpg");

    fn owner() -> PageResourceOwner {
        PageResourceOwner::new().unwrap()
    }

    fn enqueue_jpeg(
        owner: &mut PageResourceOwner,
        generation: NavigationGeneration,
        source: &str,
    ) -> super::ImageRequestId {
        owner
            .enqueue_encoded(generation, source, ImageFormat::Jpeg, JPEG.to_vec())
            .unwrap()
    }

    #[test]
    fn dispatch_is_limited_and_dropped_jobs_release_their_leases() {
        let mut owner = owner();
        let generation = owner.generation();
        enqueue_jpeg(&mut owner, generation, "memory:first");
        enqueue_jpeg(&mut owner, generation, "memory:second");
        enqueue_jpeg(&mut owner, generation, "memory:third");

        let first = owner.take_decode_job().unwrap();
        let second = owner.take_decode_job().unwrap();
        assert!(owner.take_decode_job().is_none());
        assert_eq!(
            owner.stats().active_decode_count,
            MAX_CONCURRENT_IMAGE_DECODES
        );
        drop(first);

        let third = owner.take_decode_job().unwrap();
        assert_eq!(owner.stats().active_decode_count, 2);
        drop((second, third));
        assert_eq!(owner.stats().active_decode_count, 0);
        assert_eq!(owner.stats().encoded_bytes_reserved, 0);
    }

    #[test]
    fn dropped_job_can_be_requeued_for_the_same_source() {
        let mut owner = owner();
        let generation = owner.generation();
        let original = enqueue_jpeg(&mut owner, generation, "memory:retry");
        let job = owner.take_decode_job().unwrap();
        drop(job);
        let retried = enqueue_jpeg(&mut owner, generation, "memory:retry");

        assert_ne!(original, retried);
        assert_eq!(owner.stats().queued_request_count, 1);
        assert_eq!(owner.stats().encoded_bytes_reserved, JPEG.len());
    }

    #[test]
    fn encoded_queue_applies_backpressure_and_navigation_cancels_queued_and_active_work() {
        let mut owner = owner();
        let old_generation = owner.generation();
        let max_input = vec![0; acro_image::MAX_ENCODED_IMAGE_BYTES];
        owner
            .enqueue_encoded(
                old_generation,
                "memory:first",
                ImageFormat::Png,
                max_input.clone(),
            )
            .unwrap();
        owner
            .enqueue_encoded(old_generation, "memory:second", ImageFormat::Png, max_input)
            .unwrap();
        assert_eq!(
            owner.stats().encoded_bytes_reserved,
            MAX_PAGE_ENCODED_IMAGE_BYTES
        );
        assert_eq!(
            owner.enqueue_encoded(old_generation, "memory:third", ImageFormat::Png, vec![0]),
            Err(ImageEnqueueError::Backpressure)
        );

        let active = owner.take_decode_job().unwrap();
        let next_generation = owner.begin_navigation().unwrap();
        assert_ne!(old_generation, next_generation);
        assert!(active.is_cancelled());
        assert_eq!(owner.stats().queued_request_count, 0);
        assert_eq!(
            owner.enqueue_encoded(
                old_generation,
                "memory:stale",
                ImageFormat::Jpeg,
                JPEG.to_vec()
            ),
            Err(ImageEnqueueError::StaleGeneration)
        );
        let stale_completion = active.decode();
        assert!(matches!(
            owner.publish(stale_completion),
            PageResourceUpdate::IgnoredStale { generation, .. } if generation == old_generation
        ));
        assert_eq!(owner.stats().encoded_bytes_reserved, 0);
        assert_eq!(owner.stats().active_decode_count, 0);
    }

    #[test]
    fn published_snapshots_are_immutable_and_success_invalidates_layout_and_paint() {
        let mut owner = owner();
        let generation = owner.generation();
        let first_id = enqueue_jpeg(&mut owner, generation, "memory:first");
        let first_completion = owner.take_decode_job().unwrap().decode();
        let first_update = owner.publish(first_completion);
        let first_image = match first_update {
            PageResourceUpdate::Applied {
                generation: updated_generation,
                request_id,
                outcome: PageResourceOutcome::Decoded(info),
                layout_invalidated,
                paint_invalidated,
                ..
            } => {
                assert_eq!(updated_generation, generation);
                assert_eq!(request_id, first_id);
                assert!(layout_invalidated);
                assert!(paint_invalidated);
                assert_eq!((info.width, info.height), (32, 16));
                info
            }
            other => panic!("unexpected publication: {other:?}"),
        };
        let first_snapshot = owner.image_resources();
        assert_eq!(
            first_snapshot.resolve("memory:first").unwrap().id,
            first_image.id
        );

        enqueue_jpeg(&mut owner, generation, "memory:second");
        let second_completion = owner.take_decode_job().unwrap().decode();
        owner.publish(second_completion);
        let second_snapshot = owner.image_resources();

        assert_eq!(first_snapshot.stats().resource_count, 1);
        assert_eq!(second_snapshot.stats().resource_count, 2);
        assert_eq!(
            second_snapshot.resolve("memory:first").unwrap().id,
            first_image.id
        );
        assert_eq!(owner.stats().decoded_bytes, 2 * 32 * 16 * 4);
    }

    #[test]
    fn rejected_decode_invalidates_paint_but_not_layout() {
        let mut owner = owner();
        let generation = owner.generation();
        owner
            .enqueue_encoded(
                generation,
                "memory:wrong-format.png",
                ImageFormat::Png,
                JPEG.to_vec(),
            )
            .unwrap();
        let completion = owner.take_decode_job().unwrap().decode();
        assert!(matches!(
            owner.publish(completion),
            PageResourceUpdate::Applied {
                outcome: PageResourceOutcome::Failed(ImageError::FormatMismatch),
                layout_invalidated: false,
                paint_invalidated: true,
                ..
            }
        ));
        assert_eq!(owner.stats().decoded_resource_count, 0);
        assert_eq!(owner.stats().decoded_bytes, 0);
    }

    #[test]
    fn dropping_the_owner_cancels_outstanding_jobs() {
        let mut owner = owner();
        let generation = owner.generation();
        enqueue_jpeg(&mut owner, generation, "memory:pending");
        let job = owner.take_decode_job().unwrap();
        drop(owner);
        assert!(job.is_cancelled());
    }

    #[test]
    fn foreign_owner_completions_cannot_remove_local_cancellation_handles() {
        let mut foreign_owner = owner();
        let foreign_generation = foreign_owner.generation();
        enqueue_jpeg(&mut foreign_owner, foreign_generation, "memory:foreign");
        let foreign_completion = foreign_owner.take_decode_job().unwrap().decode();

        let mut local_owner = owner();
        let local_generation = local_owner.generation();
        enqueue_jpeg(&mut local_owner, local_generation, "memory:local");
        let local_job = local_owner.take_decode_job().unwrap();
        assert!(matches!(
            local_owner.publish(foreign_completion),
            PageResourceUpdate::IgnoredStale { .. }
        ));
        let next_generation = local_owner.begin_navigation().unwrap();
        assert_ne!(local_generation, next_generation);
        assert!(local_job.is_cancelled());
    }
}
