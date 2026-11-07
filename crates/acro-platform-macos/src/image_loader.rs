use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use acro_browser::{
    ImageReferenceDiscovery, MAX_IMAGE_REFERENCE_COUNT, MAX_IMAGE_REFERENCE_URL_BYTES,
    NavigationGeneration, NavigationUrl,
};
use acro_engine::{
    ImageDecodeCompletion, NavigationGeneration as ImageOwnerGeneration, PageResourceOutcome,
    PageResourceOwner, PageResourceUpdate,
};
use acro_image::{ImageFormat, ImageResources, MAX_IMAGE_SOURCE_BYTES};

use crate::url_session::fetch_image_until;
use crate::{MainDocumentFetchError, MainDocumentRequestCancellation};

const IMAGE_BATCH_DEADLINE: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageLoadRequestError {
    TooManyReferences,
    SourceTooLarge,
    UrlBytesExceeded,
    CrossOriginReference,
}

/// One bounded set of image references belonging to an external document.
pub struct ImageLoadRequest {
    generation: NavigationGeneration,
    document_url: NavigationUrl,
    discovery: ImageReferenceDiscovery,
}

impl ImageLoadRequest {
    pub fn new(
        generation: NavigationGeneration,
        document_url: NavigationUrl,
        discovery: ImageReferenceDiscovery,
    ) -> Result<Self, ImageLoadRequestError> {
        let references = discovery.references();
        if references.len() > MAX_IMAGE_REFERENCE_COUNT {
            return Err(ImageLoadRequestError::TooManyReferences);
        }
        let mut url_bytes = 0usize;
        for reference in references {
            if reference.source.len() > MAX_IMAGE_SOURCE_BYTES {
                return Err(ImageLoadRequestError::SourceTooLarge);
            }
            if document_url.as_url().origin() != reference.url.as_url().origin() {
                return Err(ImageLoadRequestError::CrossOriginReference);
            }
            url_bytes = url_bytes
                .checked_add(reference.url.as_str().len())
                .ok_or(ImageLoadRequestError::UrlBytesExceeded)?;
            if url_bytes > MAX_IMAGE_REFERENCE_URL_BYTES {
                return Err(ImageLoadRequestError::UrlBytesExceeded);
            }
        }
        Ok(Self {
            generation,
            document_url,
            discovery,
        })
    }

    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    #[must_use]
    pub fn document_url(&self) -> &NavigationUrl {
        &self.document_url
    }

    #[must_use]
    pub fn references(&self) -> &ImageReferenceDiscovery {
        &self.discovery
    }
}

/// The latest immutable image snapshot produced for one external document.
pub struct ImageLoadCompletion {
    generation: NavigationGeneration,
    document_url: NavigationUrl,
    resources: Arc<ImageResources>,
}

impl ImageLoadCompletion {
    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    #[must_use]
    pub fn document_url(&self) -> &NavigationUrl {
        &self.document_url
    }

    #[must_use]
    pub fn resources(&self) -> &Arc<ImageResources> {
        &self.resources
    }

    pub fn into_parts(self) -> (NavigationGeneration, NavigationUrl, Arc<ImageResources>) {
        (self.generation, self.document_url, self.resources)
    }
}

struct ActiveRequest {
    id: u64,
    cancellation: MainDocumentRequestCancellation,
}

struct PendingRequest {
    id: u64,
    request: ImageLoadRequest,
    owner_generation: ImageOwnerGeneration,
}

struct LoaderState {
    pending: Option<PendingRequest>,
    active: Option<ActiveRequest>,
    completion: Option<ImageLoadCompletion>,
    next_request_id: u64,
    stopped: bool,
    resources: PageResourceOwner,
}

struct SharedLoader {
    state: Mutex<LoaderState>,
    changed: Condvar,
    event_loop_waker: Arc<dyn Fn() + Send + Sync>,
}

/// Owns a replaceable image batch and decodes its responses away from the page event loop.
pub struct ImageLoader {
    shared: Arc<SharedLoader>,
}

impl ImageLoader {
    pub fn spawn(event_loop_waker: Arc<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        Self::spawn_with_fetch(
            event_loop_waker,
            |generation, url, cancellation, deadline| {
                fetch_image_until(generation, url.clone(), cancellation, deadline)
                    .map(|response| response.into_parts())
            },
        )
    }

    fn spawn_with_fetch<F>(
        event_loop_waker: Arc<dyn Fn() + Send + Sync>,
        fetch: F,
    ) -> io::Result<Self>
    where
        F: Fn(
                NavigationGeneration,
                &NavigationUrl,
                MainDocumentRequestCancellation,
                Instant,
            ) -> Result<(ImageFormat, Vec<u8>), MainDocumentFetchError>
            + Send
            + Sync
            + 'static,
    {
        let resources = PageResourceOwner::new()
            .map_err(|_| io::Error::other("unable to create page image resource owner"))?;
        let shared = Arc::new(SharedLoader {
            state: Mutex::new(LoaderState {
                pending: None,
                active: None,
                completion: None,
                next_request_id: 0,
                stopped: false,
                resources,
            }),
            changed: Condvar::new(),
            event_loop_waker,
        });
        let worker_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("acro-image-loader".into())
            .spawn(move || run_worker(worker_shared, fetch))?;
        Ok(Self { shared })
    }

    /// Replaces the pending batch, cancelling network and decode work for the previous one.
    pub fn submit(&self, request: ImageLoadRequest) -> bool {
        let mut state = lock_state(&self.shared);
        if state.stopped {
            return false;
        }
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        let Ok(owner_generation) = state.resources.begin_navigation() else {
            return false;
        };
        let id = state.next_request_id;
        state.next_request_id = state.next_request_id.wrapping_add(1);
        state.completion = None;
        state.pending = Some(PendingRequest {
            id,
            request,
            owner_generation,
        });
        self.shared.changed.notify_one();
        true
    }

    pub fn cancel(&self) {
        let mut state = lock_state(&self.shared);
        state.pending = None;
        state.completion = None;
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        let _ = state.resources.begin_navigation();
    }

    pub fn take_completion(&self) -> Option<ImageLoadCompletion> {
        lock_state(&self.shared).completion.take()
    }
}

impl Drop for ImageLoader {
    fn drop(&mut self) {
        let mut state = lock_state(&self.shared);
        state.stopped = true;
        state.pending = None;
        state.completion = None;
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        let _ = state.resources.begin_navigation();
        self.shared.changed.notify_one();
    }
}

type Fetch = dyn Fn(
        NavigationGeneration,
        &NavigationUrl,
        MainDocumentRequestCancellation,
        Instant,
    ) -> Result<(ImageFormat, Vec<u8>), MainDocumentFetchError>
    + Send
    + Sync;

fn run_worker<F>(shared: Arc<SharedLoader>, fetch: F)
where
    F: Fn(
            NavigationGeneration,
            &NavigationUrl,
            MainDocumentRequestCancellation,
            Instant,
        ) -> Result<(ImageFormat, Vec<u8>), MainDocumentFetchError>
        + Send
        + Sync
        + 'static,
{
    let fetch: Arc<Fetch> = Arc::new(fetch);
    loop {
        let (pending, cancellation) = {
            let mut state = lock_state(&shared);
            loop {
                if state.stopped {
                    return;
                }
                if let Some(pending) = state.pending.take() {
                    let cancellation = MainDocumentRequestCancellation::default();
                    state.active = Some(ActiveRequest {
                        id: pending.id,
                        cancellation: cancellation.clone(),
                    });
                    break (pending, cancellation);
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };

        let completion = fetch_batch(&shared, &pending, cancellation.clone(), Arc::clone(&fetch));
        let should_wake = {
            let mut state = lock_state(&shared);
            let active_matches = state
                .active
                .as_ref()
                .is_some_and(|active| active.id == pending.id);
            if active_matches {
                state.active = None;
            }
            let publish = !state.stopped
                && state.pending.is_none()
                && active_matches
                && !cancellation.is_cancelled();
            if publish {
                state.completion = completion;
            }
            publish
        };
        if should_wake {
            (shared.event_loop_waker)();
        }
    }
}

fn fetch_batch(
    shared: &SharedLoader,
    pending: &PendingRequest,
    cancellation: MainDocumentRequestCancellation,
    fetch: Arc<Fetch>,
) -> Option<ImageLoadCompletion> {
    let request = &pending.request;
    let Some(deadline) = Instant::now().checked_add(IMAGE_BATCH_DEADLINE) else {
        return current_completion(shared, pending);
    };

    for reference in request.references().references() {
        if !is_current(shared, pending, &cancellation) || Instant::now() >= deadline {
            break;
        }
        if request.document_url.as_url().origin() != reference.url.as_url().origin() {
            continue;
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            fetch(
                request.generation,
                &reference.url,
                cancellation.clone(),
                deadline,
            )
        }))
        .unwrap_or(Err(MainDocumentFetchError::NetworkFailure { code: -1 }));
        let Ok((format, bytes)) = result else {
            continue;
        };
        if cancellation.is_cancelled() {
            break;
        }

        let job = {
            let mut state = lock_state(shared);
            if !is_current_state(&state, pending, &cancellation) {
                return None;
            }
            if state
                .resources
                .enqueue_encoded(pending.owner_generation, &reference.source, format, bytes)
                .is_err()
            {
                None
            } else {
                state.resources.take_decode_job()
            }
        };
        let Some(job) = job else {
            continue;
        };
        let Ok(decode_completion) = catch_unwind(AssertUnwindSafe(|| job.decode())) else {
            continue;
        };
        publish_decode(shared, pending, &cancellation, decode_completion);
    }

    current_completion(shared, pending)
}

fn publish_decode(
    shared: &SharedLoader,
    pending: &PendingRequest,
    cancellation: &MainDocumentRequestCancellation,
    completion: ImageDecodeCompletion,
) {
    let should_wake = {
        let mut state = lock_state(shared);
        let update = state.resources.publish(completion);
        if !matches!(
            update,
            PageResourceUpdate::Applied {
                outcome: PageResourceOutcome::Decoded(_),
                ..
            }
        ) || !is_current_state(&state, pending, cancellation)
        {
            false
        } else {
            state.completion = Some(ImageLoadCompletion {
                generation: pending.request.generation,
                document_url: pending.request.document_url.clone(),
                resources: state.resources.image_resources(),
            });
            true
        }
    };
    if should_wake {
        (shared.event_loop_waker)();
    }
}

fn current_completion(
    shared: &SharedLoader,
    pending: &PendingRequest,
) -> Option<ImageLoadCompletion> {
    let mut state = lock_state(shared);
    if state.stopped || state.pending.is_some() || !active_matches(&state, pending.id) {
        return None;
    }
    Some(ImageLoadCompletion {
        generation: pending.request.generation,
        document_url: pending.request.document_url.clone(),
        resources: state.resources.image_resources(),
    })
}

fn is_current(
    shared: &SharedLoader,
    pending: &PendingRequest,
    cancellation: &MainDocumentRequestCancellation,
) -> bool {
    if cancellation.is_cancelled() {
        return false;
    }
    is_current_state(&lock_state(shared), pending, cancellation)
}

fn is_current_state(
    state: &LoaderState,
    pending: &PendingRequest,
    cancellation: &MainDocumentRequestCancellation,
) -> bool {
    !state.stopped
        && state.pending.is_none()
        && active_matches(state, pending.id)
        && !cancellation.is_cancelled()
}

fn active_matches(state: &LoaderState, id: u64) -> bool {
    state.active.as_ref().is_some_and(|active| active.id == id)
}

fn lock_state(shared: &SharedLoader) -> MutexGuard<'_, LoaderState> {
    shared
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    use acro_browser::{NavigationController, NavigationUrl, discover_image_references};
    use acro_image::{ImageFormat, ImageResources};

    use super::{ImageLoadCompletion, ImageLoadRequest, ImageLoader};
    use crate::MainDocumentFetchError;

    const JPEG: &[u8] = include_bytes!("../../../tests/fixtures/intrinsic.jpg");

    fn request(source: &str, generation: acro_browser::NavigationGeneration) -> ImageLoadRequest {
        let document_url = NavigationUrl::parse("https://example.test/page.html").unwrap();
        let document = acro_html::parse(source).unwrap();
        let discovery = discover_image_references(&document_url, &document);
        ImageLoadRequest::new(generation, document_url, discovery).unwrap()
    }

    fn completion(loader: &ImageLoader, receiver: &mpsc::Receiver<()>) -> ImageLoadCompletion {
        receiver
            .recv_timeout(Duration::from_secs(3))
            .expect("image loader should wake after publishing a snapshot");
        loader
            .take_completion()
            .expect("completion should be available after a wakeup")
    }

    fn image_resources(completion: ImageLoadCompletion) -> Arc<ImageResources> {
        completion.into_parts().2
    }

    fn navigation_generations() -> (
        acro_browser::NavigationGeneration,
        acro_browser::NavigationGeneration,
    ) {
        let url = NavigationUrl::parse("https://example.test/page.html").unwrap();
        let mut navigation = NavigationController::new(url.as_str().to_owned());
        let first = navigation.current_generation();
        let second = navigation.reload();
        (first, second)
    }

    #[test]
    fn fetches_and_decodes_images_sequentially_into_the_latest_snapshot() {
        let (wake_sender, wake_receiver) = mpsc::channel();
        let active = Arc::new(AtomicUsize::new(0));
        let maximum_active = Arc::new(AtomicUsize::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let fetch_active = Arc::clone(&active);
        let fetch_maximum = Arc::clone(&maximum_active);
        let fetch_calls = Arc::clone(&calls);
        let loader = ImageLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, _, _, _| {
                fetch_calls.fetch_add(1, Ordering::SeqCst);
                let active_count = fetch_active.fetch_add(1, Ordering::SeqCst) + 1;
                fetch_maximum.fetch_max(active_count, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(5));
                fetch_active.fetch_sub(1, Ordering::SeqCst);
                Ok((ImageFormat::Jpeg, JPEG.to_vec()))
            },
        )
        .unwrap();
        let (generation, _) = navigation_generations();
        let request = request(
            "<html><body><img src='/first.jpg'><img src='/second.jpg'></body></html>",
            generation,
        );
        assert!(loader.submit(request));

        let mut latest = None;
        for _ in 0..4 {
            let next = completion(&loader, &wake_receiver);
            let resources = image_resources(next);
            let complete = resources.resolve("/first.jpg").is_some()
                && resources.resolve("/second.jpg").is_some();
            latest = Some(resources);
            if complete {
                break;
            }
        }
        let resources = latest.expect("at least one image snapshot should be published");
        assert!(resources.resolve("/first.jpg").is_some());
        assert!(resources.resolve("/second.jpg").is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(maximum_active.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_replacement_cancels_and_discards_the_previous_document_batch() {
        let (wake_sender, wake_receiver) = mpsc::channel();
        let (started_sender, started_receiver) = mpsc::channel();
        let loader = ImageLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, url, cancellation, _| {
                if url.as_str().ends_with("slow.jpg") {
                    let _ = started_sender.send(());
                    while !cancellation.is_cancelled() {
                        thread::sleep(Duration::from_millis(1));
                    }
                    return Err(MainDocumentFetchError::Cancelled);
                }
                Ok((ImageFormat::Jpeg, JPEG.to_vec()))
            },
        )
        .unwrap();
        let (old_generation, new_generation) = navigation_generations();
        let old_request = request(
            "<html><body><img src='/slow.jpg'></body></html>",
            old_generation,
        );
        let new_request = request(
            "<html><body><img src='/fast.jpg'></body></html>",
            new_generation,
        );
        assert!(loader.submit(old_request));
        started_receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("the first batch should enter its fetch");
        assert!(loader.submit(new_request));

        let completion = completion(&loader, &wake_receiver);
        assert_eq!(completion.generation(), new_generation);
        assert!(completion.resources().resolve("/fast.jpg").is_some());
        assert!(completion.resources().resolve("/slow.jpg").is_none());
    }

    #[test]
    fn empty_or_cross_origin_discovery_never_calls_the_fetcher() {
        let (wake_sender, wake_receiver) = mpsc::channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let fetch_calls = Arc::clone(&calls);
        let loader = ImageLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, _, _, _| {
                fetch_calls.fetch_add(1, Ordering::SeqCst);
                Ok((ImageFormat::Jpeg, JPEG.to_vec()))
            },
        )
        .unwrap();
        let (generation, _) = navigation_generations();
        let request = request(
            "<html><body><img src='https://other.test/image.jpg'></body></html>",
            generation,
        );
        assert!(request.references().references().is_empty());
        assert!(loader.submit(request));
        let completion = completion(&loader, &wake_receiver);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(completion.resources().stats().resource_count, 0);
    }
}
