use std::collections::VecDeque;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use acro_browser::{
    MAX_STYLESHEET_LINK_REFERENCES, MAX_STYLESHEET_REFERENCE_URL_BYTES, NavigationGeneration,
    NavigationUrl, StylesheetDiscovery, StylesheetReference, StylesheetResponseSet,
};

use crate::url_session::fetch_stylesheet_until;
use crate::{MainDocumentFetchError, MainDocumentRequestCancellation};

const MAX_ACTIVE_STYLESHEET_REQUESTS: usize = 4;
const STYLESHEET_BATCH_DEADLINE: Duration = Duration::from_secs(30);
const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylesheetLoadRequestError {
    TooManyReferences,
    UrlBytesExceeded,
    InvalidResponseSet,
}

/// One document-scoped set of stylesheet candidates.
pub struct StylesheetLoadRequest {
    generation: NavigationGeneration,
    document_url: NavigationUrl,
    discovery: StylesheetDiscovery,
    response_set: StylesheetResponseSet,
}

impl StylesheetLoadRequest {
    pub fn new(
        generation: NavigationGeneration,
        document_url: NavigationUrl,
        discovery: StylesheetDiscovery,
    ) -> Result<Self, StylesheetLoadRequestError> {
        if discovery.references().len() > MAX_STYLESHEET_LINK_REFERENCES {
            return Err(StylesheetLoadRequestError::TooManyReferences);
        }
        let url_bytes = discovery
            .references()
            .iter()
            .try_fold(0usize, |total, reference| {
                total.checked_add(reference.url.as_str().len())
            });
        if url_bytes.is_none_or(|bytes| bytes > MAX_STYLESHEET_REFERENCE_URL_BYTES) {
            return Err(StylesheetLoadRequestError::UrlBytesExceeded);
        }
        let response_set = StylesheetResponseSet::new(generation, &discovery)
            .map_err(|_| StylesheetLoadRequestError::InvalidResponseSet)?;
        Ok(Self {
            generation,
            document_url,
            discovery,
            response_set,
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
    pub fn references(&self) -> &[StylesheetReference] {
        self.discovery.references()
    }
}

struct ActiveRequest {
    id: u64,
    cancellation: MainDocumentRequestCancellation,
}

struct LoaderState {
    pending: Option<(u64, StylesheetLoadRequest)>,
    active: Option<ActiveRequest>,
    completion: Option<StylesheetLoadCompletion>,
    next_request_id: u64,
    stopped: bool,
}

struct SharedLoader {
    state: Mutex<LoaderState>,
    changed: Condvar,
    event_loop_waker: Arc<dyn Fn() + Send + Sync>,
}

/// Completed responses, retained in link-document order for one external document.
pub struct StylesheetLoadCompletion {
    generation: NavigationGeneration,
    document_url: NavigationUrl,
    response_set: StylesheetResponseSet,
}

impl StylesheetLoadCompletion {
    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    #[must_use]
    pub fn document_url(&self) -> &NavigationUrl {
        &self.document_url
    }

    pub fn into_parts(self) -> (NavigationGeneration, NavigationUrl, StylesheetResponseSet) {
        (self.generation, self.document_url, self.response_set)
    }
}

/// Owns one replaceable background batch and cancels work when a document is superseded.
pub struct StylesheetLoader {
    shared: Arc<SharedLoader>,
}

impl StylesheetLoader {
    pub fn spawn(event_loop_waker: Arc<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        Self::spawn_with_fetch(
            event_loop_waker,
            |generation, url, cancellation, deadline| {
                fetch_stylesheet_until(generation, url.clone(), cancellation, deadline)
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
            ) -> Result<(u16, Option<String>, Vec<u8>), MainDocumentFetchError>
            + Send
            + Sync
            + 'static,
    {
        let shared = Arc::new(SharedLoader {
            state: Mutex::new(LoaderState {
                pending: None,
                active: None,
                completion: None,
                next_request_id: 0,
                stopped: false,
            }),
            changed: Condvar::new(),
            event_loop_waker,
        });
        let worker_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("acro-stylesheet-loader".into())
            .spawn(move || run_worker(worker_shared, fetch))?;
        Ok(Self { shared })
    }

    /// Queues the latest batch and cancels any batch currently in progress.
    pub fn submit(&self, request: StylesheetLoadRequest) -> bool {
        let mut state = lock_state(&self.shared);
        if state.stopped {
            return false;
        }
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        let id = state.next_request_id;
        state.next_request_id = state.next_request_id.wrapping_add(1);
        state.completion = None;
        state.pending = Some((id, request));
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
    }

    pub fn take_completion(&self) -> Option<StylesheetLoadCompletion> {
        lock_state(&self.shared).completion.take()
    }
}

impl Drop for StylesheetLoader {
    fn drop(&mut self) {
        let mut state = lock_state(&self.shared);
        state.stopped = true;
        state.pending = None;
        state.completion = None;
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        self.shared.changed.notify_one();
    }
}

type Fetch = dyn Fn(
        NavigationGeneration,
        &NavigationUrl,
        MainDocumentRequestCancellation,
        Instant,
    ) -> Result<(u16, Option<String>, Vec<u8>), MainDocumentFetchError>
    + Send
    + Sync;

fn run_worker<F>(shared: Arc<SharedLoader>, fetch: F)
where
    F: Fn(
            NavigationGeneration,
            &NavigationUrl,
            MainDocumentRequestCancellation,
            Instant,
        ) -> Result<(u16, Option<String>, Vec<u8>), MainDocumentFetchError>
        + Send
        + Sync
        + 'static,
{
    let fetch: Arc<Fetch> = Arc::new(fetch);
    loop {
        let (request_id, request, cancellation) = {
            let mut state = lock_state(&shared);
            loop {
                if state.stopped {
                    return;
                }
                if let Some((request_id, request)) = state.pending.take() {
                    let cancellation = MainDocumentRequestCancellation::default();
                    state.active = Some(ActiveRequest {
                        id: request_id,
                        cancellation: cancellation.clone(),
                    });
                    break (request_id, request, cancellation);
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };

        let completion = fetch_batch(request, cancellation.clone(), Arc::clone(&fetch));
        let should_wake = {
            let mut state = lock_state(&shared);
            let active_matches = state
                .active
                .as_ref()
                .is_some_and(|active| active.id == request_id);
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
    request: StylesheetLoadRequest,
    cancellation: MainDocumentRequestCancellation,
    fetch: Arc<Fetch>,
) -> Option<StylesheetLoadCompletion> {
    let generation = request.generation;
    let document_url = request.document_url;
    let references = request.discovery.references().to_vec();
    let mut response_set = request.response_set;
    if references.is_empty() {
        return Some(StylesheetLoadCompletion {
            generation,
            document_url,
            response_set,
        });
    }

    let Some(deadline) = Instant::now().checked_add(STYLESHEET_BATCH_DEADLINE) else {
        for reference in &references {
            response_set
                .fail_transport(generation, reference.link_node)
                .ok();
        }
        return Some(StylesheetLoadCompletion {
            generation,
            document_url,
            response_set,
        });
    };
    let mut pending: VecDeque<_> = references.into_iter().collect();
    let mut active_count = 0;
    let (sender, receiver) = mpsc::channel();

    thread::scope(|scope| {
        loop {
            while active_count < MAX_ACTIVE_STYLESHEET_REQUESTS
                && !pending.is_empty()
                && !cancellation.is_cancelled()
                && Instant::now() < deadline
            {
                let reference = pending.pop_front().expect("pending reference exists");
                if !same_origin(&document_url, &reference.url) {
                    response_set
                        .fail_transport(generation, reference.link_node)
                        .ok();
                    continue;
                }

                let sender = sender.clone();
                let cancellation = cancellation.clone();
                let fetch = Arc::clone(&fetch);
                let link_node = reference.link_node;
                let request_url = reference.url;
                match thread::Builder::new()
                    .name("acro-stylesheet-fetch".into())
                    .spawn_scoped(scope, move || {
                        let result = catch_unwind(AssertUnwindSafe(|| {
                            fetch(generation, &request_url, cancellation, deadline)
                        }))
                        .unwrap_or(Err(MainDocumentFetchError::NetworkFailure { code: -1 }));
                        let _ = sender.send((link_node, result));
                    }) {
                    Ok(_) => active_count += 1,
                    Err(_) => {
                        response_set.fail_transport(generation, link_node).ok();
                    }
                }
            }

            if cancellation.is_cancelled() {
                break;
            }
            if pending.is_empty() && active_count == 0 {
                break;
            }
            if Instant::now() >= deadline {
                for reference in pending.drain(..) {
                    response_set
                        .fail_transport(generation, reference.link_node)
                        .ok();
                }
                if active_count == 0 {
                    break;
                }
            }

            let wait = response_wait_interval(deadline, Instant::now());
            match receiver.recv_timeout(wait) {
                Ok((link_node, Ok((status, content_type, body)))) => {
                    active_count = active_count.saturating_sub(1);
                    response_set
                        .complete_response(
                            generation,
                            link_node,
                            status,
                            content_type.as_deref(),
                            body,
                        )
                        .ok();
                }
                Ok((link_node, Err(_))) => {
                    active_count = active_count.saturating_sub(1);
                    response_set.fail_transport(generation, link_node).ok();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    for reference in pending.drain(..) {
                        response_set
                            .fail_transport(generation, reference.link_node)
                            .ok();
                    }
                    break;
                }
            }
        }
    });

    if cancellation.is_cancelled() {
        return None;
    }
    Some(StylesheetLoadCompletion {
        generation,
        document_url,
        response_set,
    })
}

/// Keep waiting without spinning while scoped fetch threads wind down after the deadline.
fn response_wait_interval(deadline: Instant, now: Instant) -> Duration {
    let remaining = deadline.saturating_duration_since(now);
    if remaining.is_zero() {
        WAIT_POLL_INTERVAL
    } else {
        remaining.min(WAIT_POLL_INTERVAL)
    }
}

fn same_origin(left: &NavigationUrl, right: &NavigationUrl) -> bool {
    left.as_url().origin() == right.as_url().origin()
}

fn lock_state(shared: &SharedLoader) -> MutexGuard<'_, LoaderState> {
    shared
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_ACTIVE_STYLESHEET_REQUESTS, StylesheetLoadRequest, StylesheetLoader,
        WAIT_POLL_INTERVAL, response_wait_interval,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier, mpsc};
    use std::thread;
    use std::time::Duration;

    use acro_browser::{
        LoadState, NavigationController, NavigationUrl, StylesheetResponseState,
        discover_stylesheet_references,
    };

    use crate::MainDocumentFetchError;

    #[test]
    fn response_wait_interval_stays_positive_after_the_batch_deadline() {
        let now = std::time::Instant::now();
        let deadline = now + Duration::from_secs(1);
        assert_eq!(
            response_wait_interval(deadline, deadline),
            WAIT_POLL_INTERVAL
        );
        assert_eq!(
            response_wait_interval(deadline, deadline + Duration::from_secs(1)),
            WAIT_POLL_INTERVAL
        );
        assert_eq!(
            response_wait_interval(deadline, deadline - Duration::from_millis(5)),
            Duration::from_millis(5)
        );
        assert_eq!(response_wait_interval(deadline, now), WAIT_POLL_INTERVAL);
    }

    fn request(source: &str) -> StylesheetLoadRequest {
        let mut navigation = NavigationController::new(
            NavigationUrl::parse("https://example.test/page.html")
                .unwrap()
                .as_str()
                .to_owned(),
        );
        let generation = navigation.navigate("https://example.test/page.html".to_owned());
        assert_eq!(navigation.load_state(), LoadState::Loading);
        let document = acro_html::parse(source).unwrap();
        let document_url = NavigationUrl::parse("https://example.test/page.html").unwrap();
        let discovery = discover_stylesheet_references(&document_url, &document);
        StylesheetLoadRequest::new(generation, document_url, discovery).unwrap()
    }

    fn completion(
        loader: &StylesheetLoader,
        receiver: &mpsc::Receiver<()>,
    ) -> super::StylesheetLoadCompletion {
        receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("stylesheet loader should wake after completing the batch");
        loader
            .take_completion()
            .expect("completion should be published")
    }

    #[test]
    fn applies_out_of_order_fetch_completions_in_document_order() {
        let (wake_sender, wake_receiver) = mpsc::channel();
        let loader = StylesheetLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            |_, url, _, _| {
                if url.as_str().ends_with("first.css") {
                    thread::sleep(Duration::from_millis(40));
                    Ok((200, Some("text/css".into()), b"p { color: red }".to_vec()))
                } else {
                    thread::sleep(Duration::from_millis(1));
                    Ok((200, Some("text/css".into()), b"p { color: blue }".to_vec()))
                }
            },
        )
        .unwrap();
        let request = request(
            "<html><head><link rel='stylesheet' href='first.css'><link rel='stylesheet' href='second.css'></head><body></body></html>",
        );
        let expected_nodes: Vec<_> = request
            .references()
            .iter()
            .map(|reference| reference.link_node)
            .collect();
        assert!(loader.submit(request));
        let (_, _, response_set) = completion(&loader, &wake_receiver).into_parts();
        let sources: Vec<_> = response_set.loaded_sources().collect();
        assert_eq!(
            sources
                .iter()
                .map(|source| source.link_node)
                .collect::<Vec<_>>(),
            expected_nodes
        );
        assert_eq!(sources[0].source, "p { color: red }");
        assert_eq!(sources[1].source, "p { color: blue }");
    }

    #[test]
    fn cross_origin_stylesheet_is_failed_without_a_network_call() {
        let calls = Arc::new(AtomicUsize::new(0));
        let fetch_calls = Arc::clone(&calls);
        let (wake_sender, wake_receiver) = mpsc::channel();
        let loader = StylesheetLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, _, _, _| {
                fetch_calls.fetch_add(1, Ordering::SeqCst);
                Ok((200, Some("text/css".into()), b"p { color: red }".to_vec()))
            },
        )
        .unwrap();
        let request = request(
            "<html><head><link rel='stylesheet' href='https://other.test/foreign.css'><link rel='stylesheet' href='local.css'></head><body></body></html>",
        );
        let link_nodes: Vec<_> = request
            .references()
            .iter()
            .map(|reference| reference.link_node)
            .collect();
        assert!(loader.submit(request));
        let (_, _, response_set) = completion(&loader, &wake_receiver).into_parts();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(response_set.stats().failed_count, 1);
        assert_eq!(response_set.stats().loaded_count, 1);
        assert_eq!(
            response_set.state(link_nodes[0]),
            Some(StylesheetResponseState::Failed(
                acro_browser::StylesheetResponseFailure::TransportFailure
            ))
        );
    }

    #[test]
    fn unsupported_type_hint_is_not_sent_to_the_fetcher() {
        let calls = Arc::new(AtomicUsize::new(0));
        let fetch_calls = Arc::clone(&calls);
        let (wake_sender, wake_receiver) = mpsc::channel();
        let loader = StylesheetLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, _, _, _| {
                fetch_calls.fetch_add(1, Ordering::SeqCst);
                Ok((200, Some("text/css".into()), b"p { color: red }".to_vec()))
            },
        )
        .unwrap();
        let request = request(
            "<html><head><link rel='stylesheet' type='text/plain' href='plain.css'><link rel='stylesheet' type='' href='empty.css'></head><body></body></html>",
        );
        assert!(request.references().is_empty());
        assert!(loader.submit(request));

        let (_, _, response_set) = completion(&loader, &wake_receiver).into_parts();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(response_set.stats().loaded_count, 0);
    }

    #[test]
    fn concurrent_fetches_stay_within_the_fixed_active_limit() {
        let active = Arc::new(AtomicUsize::new(0));
        let maximum = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(MAX_ACTIVE_STYLESHEET_REQUESTS));
        let fetch_active = Arc::clone(&active);
        let fetch_maximum = Arc::clone(&maximum);
        let fetch_barrier = Arc::clone(&barrier);
        let (wake_sender, wake_receiver) = mpsc::channel();
        let loader = StylesheetLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, _, _, _| {
                let current = fetch_active.fetch_add(1, Ordering::SeqCst) + 1;
                fetch_maximum.fetch_max(current, Ordering::SeqCst);
                fetch_barrier.wait();
                fetch_active.fetch_sub(1, Ordering::SeqCst);
                Ok((200, Some("text/css".into()), b"p { color: red }".to_vec()))
            },
        )
        .unwrap();
        let mut html = String::from("<html><head>");
        for index in 0..MAX_ACTIVE_STYLESHEET_REQUESTS * 2 {
            html.push_str(&format!("<link rel='stylesheet' href='sheet-{index}.css'>"));
        }
        html.push_str("</head><body></body></html>");

        assert!(loader.submit(request(&html)));
        let (_, _, response_set) = completion(&loader, &wake_receiver).into_parts();
        assert_eq!(
            maximum.load(Ordering::SeqCst),
            MAX_ACTIVE_STYLESHEET_REQUESTS
        );
        assert_eq!(
            response_set.stats().loaded_count,
            MAX_ACTIVE_STYLESHEET_REQUESTS * 2
        );
    }

    #[test]
    fn cancellation_discards_an_in_progress_batch() {
        let (started_sender, started_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::channel();
        let loader = StylesheetLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, _, cancellation, _| {
                let _ = started_sender.send(());
                while !cancellation.is_cancelled() {
                    thread::sleep(Duration::from_millis(1));
                }
                Err(MainDocumentFetchError::Cancelled)
            },
        )
        .unwrap();
        assert!(loader.submit(request(
            "<html><head><link rel='stylesheet' href='slow.css'></head><body></body></html>",
        )));
        started_receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("fetch should start");
        loader.cancel();
        assert!(
            wake_receiver
                .recv_timeout(Duration::from_millis(100))
                .is_err()
        );
        assert!(loader.take_completion().is_none());
    }

    #[test]
    fn replacement_cancels_the_active_batch_and_publishes_only_the_latest() {
        let (started_sender, started_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::channel();
        let loader = StylesheetLoader::spawn_with_fetch(
            Arc::new(move || {
                let _ = wake_sender.send(());
            }),
            move |_, url, cancellation, _| {
                if url.as_str().ends_with("slow.css") {
                    let _ = started_sender.send(());
                    while !cancellation.is_cancelled() {
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(MainDocumentFetchError::Cancelled)
                } else {
                    Ok((200, Some("text/css".into()), b"p { color: green }".to_vec()))
                }
            },
        )
        .unwrap();
        assert!(loader.submit(request(
            "<html><head><link rel='stylesheet' href='slow.css'></head><body></body></html>",
        )));
        started_receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("first request should start");
        assert!(loader.submit(request(
            "<html><head><link rel='stylesheet' href='latest.css'></head><body></body></html>",
        )));

        let (_, document_url, response_set) = completion(&loader, &wake_receiver).into_parts();
        assert_eq!(document_url.as_str(), "https://example.test/page.html");
        let sources: Vec<_> = response_set.loaded_sources().collect();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].source, "p { color: green }");
    }
}
