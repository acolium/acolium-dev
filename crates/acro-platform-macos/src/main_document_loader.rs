use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;

use acro_browser::{
    MainDocumentResponse, MainDocumentResponseError, NavigationGeneration, NavigationUrl,
};

use crate::{MainDocumentFetchError, MainDocumentRequestCancellation, fetch_main_document};

struct LoadRequest {
    generation: NavigationGeneration,
    url: NavigationUrl,
}

struct ActiveRequest {
    generation: NavigationGeneration,
    url: NavigationUrl,
    cancellation: MainDocumentRequestCancellation,
}

struct LoaderState {
    pending: Option<LoadRequest>,
    active: Option<ActiveRequest>,
    completion: Option<MainDocumentLoadCompletion>,
    stopped: bool,
    terminated: bool,
}

struct SharedLoader {
    state: Mutex<LoaderState>,
    changed: Condvar,
    event_loop_waker: Arc<dyn Fn() + Send + Sync>,
}

/// Owns the result of one completed main-document request.
#[derive(Debug, PartialEq, Eq)]
pub struct MainDocumentLoadCompletion {
    generation: NavigationGeneration,
    url: NavigationUrl,
    result: Result<MainDocumentResponse, MainDocumentFetchError>,
}

impl MainDocumentLoadCompletion {
    /// Navigation generation captured when the request was submitted.
    #[must_use]
    pub const fn generation(&self) -> NavigationGeneration {
        self.generation
    }

    /// Requested URL captured when the request was submitted.
    #[must_use]
    pub fn url(&self) -> &NavigationUrl {
        &self.url
    }

    /// Takes the request identity and its response or failure.
    pub fn into_parts(
        self,
    ) -> (
        NavigationGeneration,
        NavigationUrl,
        Result<MainDocumentResponse, MainDocumentFetchError>,
    ) {
        (self.generation, self.url, self.result)
    }
}

/// Runs at most one HTTPS document fetch at a time and retains only the latest pending request.
///
/// Dropping the loader cancels active work and wakes its background thread without joining it.
pub struct MainDocumentLoader {
    shared: Arc<SharedLoader>,
}

impl MainDocumentLoader {
    /// Starts a dedicated worker that wakes the platform event loop when a current request ends.
    pub fn spawn(event_loop_waker: Arc<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        Self::spawn_with_fetch(event_loop_waker, |generation, url, cancellation| {
            fetch_main_document(generation, url.clone(), cancellation)
        })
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
            ) -> Result<MainDocumentResponse, MainDocumentFetchError>
            + Send
            + 'static,
    {
        let shared = Arc::new(SharedLoader {
            state: Mutex::new(LoaderState {
                pending: None,
                active: None,
                completion: None,
                stopped: false,
                terminated: false,
            }),
            changed: Condvar::new(),
            event_loop_waker,
        });
        let worker_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("acro-main-document-loader".into())
            .spawn(move || run_worker(worker_shared, fetch))?;
        Ok(Self { shared })
    }

    /// Queues the newest request and cancels any request currently in progress.
    ///
    /// Returns `false` after shutdown. Replacing a queued request does not grow the queue.
    pub fn submit(&self, generation: NavigationGeneration, url: NavigationUrl) -> bool {
        let mut state = lock_state(&self.shared);
        if state.stopped {
            return false;
        }
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
        state.completion = None;
        state.pending = Some(LoadRequest { generation, url });
        self.shared.changed.notify_one();
        true
    }

    /// Cancels active work and discards pending or completed results.
    pub fn cancel(&self) {
        let mut state = lock_state(&self.shared);
        state.pending = None;
        state.completion = None;
        if let Some(active) = &state.active {
            active.cancellation.cancel();
        }
    }

    /// Takes the latest completed request, if one is ready.
    pub fn take_completion(&self) -> Option<MainDocumentLoadCompletion> {
        lock_state(&self.shared).completion.take()
    }
}

impl Drop for MainDocumentLoader {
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

fn run_worker<F>(shared: Arc<SharedLoader>, fetch: F)
where
    F: Fn(
            NavigationGeneration,
            &NavigationUrl,
            MainDocumentRequestCancellation,
        ) -> Result<MainDocumentResponse, MainDocumentFetchError>
        + Send
        + 'static,
{
    loop {
        let (request, cancellation) = {
            let mut state = lock_state(&shared);
            loop {
                if state.stopped {
                    state.terminated = true;
                    shared.changed.notify_all();
                    return;
                }
                if let Some(request) = state.pending.take() {
                    let cancellation = MainDocumentRequestCancellation::default();
                    state.active = Some(ActiveRequest {
                        generation: request.generation,
                        url: request.url.clone(),
                        cancellation: cancellation.clone(),
                    });
                    break (request, cancellation);
                }
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };

        let fetched = catch_unwind(AssertUnwindSafe(|| {
            fetch(request.generation, &request.url, cancellation.clone())
        }))
        .unwrap_or(Err(MainDocumentFetchError::NetworkFailure { code: -1 }));
        let result = fetched.and_then(|response| {
            if response.generation() != request.generation {
                Err(MainDocumentFetchError::ResponseRejected(
                    MainDocumentResponseError::StaleGeneration,
                ))
            } else if response.url() != &request.url {
                Err(MainDocumentFetchError::ResponseRejected(
                    MainDocumentResponseError::ResponseUrlMismatch,
                ))
            } else {
                Ok(response)
            }
        });
        let should_wake = {
            let mut state = lock_state(&shared);
            let active_matches = state.active.as_ref().is_some_and(|active| {
                active.generation == request.generation && active.url == request.url
            });
            if active_matches {
                state.active = None;
            }
            let publish = !state.stopped
                && state.pending.is_none()
                && active_matches
                && !cancellation.is_cancelled();
            if publish {
                state.completion = Some(MainDocumentLoadCompletion {
                    generation: request.generation,
                    url: request.url,
                    result,
                });
            }
            publish
        };
        if should_wake {
            (shared.event_loop_waker)();
        }
    }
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
    use std::sync::mpsc::{self, SyncSender};
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::{Duration, Instant};

    use acro_browser::{
        MainDocumentResponse, MainDocumentResponseError, MainDocumentResponseMetadata,
        NavigationController, NavigationUrl,
    };

    use super::{MainDocumentLoader, SharedLoader, lock_state};
    use crate::MainDocumentFetchError;

    fn request(input: &str) -> (acro_browser::NavigationGeneration, NavigationUrl) {
        let url = NavigationUrl::parse(input).expect("test URL is valid");
        let generation = NavigationController::new(url.clone()).current_generation();
        (generation, url)
    }

    fn response(
        generation: acro_browser::NavigationGeneration,
        url: &NavigationUrl,
    ) -> Result<MainDocumentResponse, MainDocumentFetchError> {
        MainDocumentResponse::from_parts(
            generation,
            url.clone(),
            MainDocumentResponseMetadata {
                generation,
                url: url.clone(),
                status: 200,
                content_type: Some("text/html; charset=utf-8"),
                content_encoding: Some("identity"),
            },
            b"<p>loaded</p>".to_vec(),
        )
        .map_err(MainDocumentFetchError::ResponseRejected)
    }

    fn waker(sender: SyncSender<()>) -> Arc<dyn Fn() + Send + Sync> {
        Arc::new(move || {
            let _ = sender.try_send(());
        })
    }

    fn wait_for_termination(shared: &SharedLoader, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = lock_state(shared);
        while !state.terminated {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let (next, result) = shared
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state = next;
            if result.timed_out() && !state.terminated {
                return false;
            }
        }
        true
    }

    #[test]
    fn submission_replaces_pending_load_and_discards_stale_success() {
        assert_latest_request_discards_stale_result(false);
    }

    #[test]
    fn submission_replaces_pending_load_and_discards_stale_failure() {
        assert_latest_request_discards_stale_result(true);
    }

    fn assert_latest_request_discards_stale_result(stale_failure: bool) {
        let (first_generation, first_url) = request("https://example.test/first");
        let (replaced_generation, replaced_url) = request("https://example.test/replaced");
        let (latest_generation, latest_url) = request("https://example.test/latest");
        let (started_tx, started_rx) = mpsc::sync_channel(4);
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let gate = std::sync::Arc::new(Barrier::new(2));
        let active = std::sync::Arc::new(AtomicUsize::new(0));
        let maximum_active = std::sync::Arc::new(AtomicUsize::new(0));
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let fetch_gate = std::sync::Arc::clone(&gate);
        let fetch_active = std::sync::Arc::clone(&active);
        let fetch_maximum = std::sync::Arc::clone(&maximum_active);
        let fetch_calls = std::sync::Arc::clone(&calls);
        let loader = MainDocumentLoader::spawn_with_fetch(
            waker(wake_tx),
            move |generation, url, cancellation| {
                let call = fetch_calls.fetch_add(1, Ordering::Relaxed);
                let now_active = fetch_active.fetch_add(1, Ordering::Relaxed) + 1;
                fetch_maximum.fetch_max(now_active, Ordering::Relaxed);
                let _ = started_tx.send((call, generation, url.clone(), cancellation));
                fetch_gate.wait();
                fetch_active.fetch_sub(1, Ordering::Relaxed);
                if call == 0 && stale_failure {
                    Err(MainDocumentFetchError::NetworkFailure { code: -999 })
                } else {
                    response(generation, url)
                }
            },
        )
        .expect("worker thread starts");

        assert!(loader.submit(first_generation, first_url));
        let (first_call, seen_generation, seen_url, first_cancellation) = started_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("first fetch starts off-thread");
        assert_eq!(first_call, 0);
        assert_eq!(seen_generation, first_generation);
        assert_eq!(seen_url.as_str(), "https://example.test/first");
        assert!(loader.submit(replaced_generation, replaced_url));
        assert!(loader.submit(latest_generation, latest_url.clone()));
        assert!(first_cancellation.is_cancelled());
        assert!(loader.take_completion().is_none());

        gate.wait();
        let (latest_call, seen_generation, seen_url, _) = started_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("latest pending request starts after cancelled fetch returns");
        assert_eq!(latest_call, 1);
        assert_eq!(seen_generation, latest_generation);
        assert_eq!(seen_url.as_str(), "https://example.test/latest");
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(maximum_active.load(Ordering::Relaxed), 1);
        assert!(
            loader.take_completion().is_none(),
            "stale result is discarded"
        );

        gate.wait();
        wake_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("latest completion wakes the event loop");
        let completion = loader
            .take_completion()
            .expect("latest completion is ready");
        let (generation, url, result) = completion.into_parts();
        assert_eq!(generation, latest_generation);
        assert_eq!(url, latest_url);
        assert_eq!(result.expect("latest fetch succeeds").url(), &latest_url);

        let shared = std::sync::Arc::clone(&loader.shared);
        drop(loader);
        assert!(wait_for_termination(&shared, Duration::from_secs(1)));
    }

    #[test]
    fn cancellation_and_drop_stop_active_work_without_publishing() {
        let (generation, url) = request("https://example.test/cancel");
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let (cancelled_tx, cancelled_rx) = mpsc::sync_channel(1);
        let loader = MainDocumentLoader::spawn_with_fetch(
            waker(wake_tx),
            move |generation, url, cancellation| {
                let _ = started_tx.send(());
                while !cancellation.is_cancelled() {
                    thread::yield_now();
                }
                let _ = cancelled_tx.send(());
                response(generation, url)
            },
        )
        .expect("worker thread starts");

        assert!(loader.submit(generation, url));
        started_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("fetch starts");
        loader.cancel();
        cancelled_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("active fetch observes cancellation");
        let shared = std::sync::Arc::clone(&loader.shared);
        drop(loader);
        assert!(wait_for_termination(&shared, Duration::from_secs(1)));
        assert!(lock_state(&shared).completion.is_none());
        assert!(wake_rx.try_recv().is_err());
    }

    #[test]
    fn dropping_active_loader_cancels_transport_and_terminates_worker() {
        let (generation, url) = request("https://example.test/drop-active");
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let (cancelled_tx, cancelled_rx) = mpsc::sync_channel(1);
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let loader =
            MainDocumentLoader::spawn_with_fetch(waker(wake_tx), move |_, _, cancellation| {
                let _ = started_tx.send(());
                while !cancellation.is_cancelled() {
                    thread::yield_now();
                }
                let _ = cancelled_tx.send(());
                Err(MainDocumentFetchError::Cancelled)
            })
            .expect("worker thread starts");

        assert!(loader.submit(generation, url));
        started_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("fetch starts");
        let shared = std::sync::Arc::clone(&loader.shared);
        drop(loader);
        cancelled_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("drop cancels active fetch");
        assert!(wait_for_termination(&shared, Duration::from_secs(1)));
        assert!(lock_state(&shared).completion.is_none());
        assert!(wake_rx.try_recv().is_err());
    }

    #[test]
    fn mismatched_response_identity_is_rejected_before_publication() {
        let (generation, url) = request("https://example.test/requested");
        let (_, other_url) = request("https://example.test/other");
        let (wake_tx, wake_rx) = mpsc::sync_channel(1);
        let loader = MainDocumentLoader::spawn_with_fetch(waker(wake_tx), move |_, _, _| {
            response(generation, &other_url)
        })
        .expect("worker thread starts");

        assert!(loader.submit(generation, url.clone()));
        wake_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("rejected response wakes the event loop");
        let completion = loader
            .take_completion()
            .expect("request completion is ready");
        let (completed_generation, completed_url, result) = completion.into_parts();
        assert_eq!(completed_generation, generation);
        assert_eq!(completed_url, url);
        assert_eq!(
            result,
            Err(MainDocumentFetchError::ResponseRejected(
                MainDocumentResponseError::ResponseUrlMismatch
            ))
        );
    }

    #[test]
    fn panicking_fetch_reports_failure_and_preserves_worker_for_next_request() {
        let (first_generation, first_url) = request("https://example.test/panic");
        let (next_generation, next_url) = request("https://example.test/after-panic");
        let (wake_tx, wake_rx) = mpsc::sync_channel(2);
        let loader = MainDocumentLoader::spawn_with_fetch(waker(wake_tx), |generation, url, _| {
            if url.as_str().ends_with("/panic") {
                panic!("simulate a failing transport callback");
            }
            response(generation, url)
        })
        .expect("worker thread starts");

        assert!(loader.submit(first_generation, first_url.clone()));
        wake_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("a panicking request reports its failure");
        let completion = loader
            .take_completion()
            .expect("failed request has a completion");
        let (generation, url, result) = completion.into_parts();
        assert_eq!(generation, first_generation);
        assert_eq!(url, first_url);
        assert_eq!(
            result,
            Err(MainDocumentFetchError::NetworkFailure { code: -1 })
        );

        assert!(loader.submit(next_generation, next_url.clone()));
        wake_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("the worker handles the next request");
        let completion = loader
            .take_completion()
            .expect("next request has a completion");
        let (generation, url, result) = completion.into_parts();
        assert_eq!(generation, next_generation);
        assert_eq!(url, next_url);
        assert_eq!(result.expect("next fetch succeeds").url(), &next_url);

        let shared = Arc::clone(&loader.shared);
        drop(loader);
        assert!(wait_for_termination(&shared, Duration::from_secs(1)));
    }

    #[test]
    fn dropping_idle_loader_wakes_and_terminates_its_worker() {
        let (wake_tx, _wake_rx) = mpsc::sync_channel(1);
        let loader = MainDocumentLoader::spawn_with_fetch(waker(wake_tx), |_, _, _| {
            panic!("idle loader must not call its fetch operation")
        })
        .expect("worker thread starts");
        let shared = std::sync::Arc::clone(&loader.shared);
        drop(loader);
        assert!(wait_for_termination(&shared, Duration::from_secs(1)));
    }
}
