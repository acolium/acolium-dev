//! Bounded macOS HTTPS transport.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{error, fmt};

use acro_browser::{
    ImageResponseFailure, MAX_IMAGE_RESPONSE_BYTES, MAX_NAVIGATION_URL_BYTES,
    MAX_STYLESHEET_RESPONSE_BYTES, MainDocumentResponse, MainDocumentResponseBuilder,
    MainDocumentResponseError, MainDocumentResponseMetadata, NavigationGeneration, NavigationUrl,
    validate_image_response_body_bytes, validate_image_response_headers,
};
use acro_image::ImageFormat;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};
use objc2_foundation::{
    NSData, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSOperationQueue,
    NSRange, NSString, NSURL, NSURLRequestCachePolicy, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask,
    NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};

const REQUEST_DEADLINE: Duration = Duration::from_secs(30);
const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(25);
const CALLBACK_SCRATCH_BYTES: usize = 16 * 1024;
const MAX_RESPONSE_HEADER_VALUE_BYTES: usize = 4096;

#[derive(Clone, Debug, Default)]
pub struct MainDocumentRequestCancellation(Arc<AtomicBool>);

impl MainDocumentRequestCancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainDocumentFetchError {
    Cancelled,
    DeadlineExceeded,
    RedirectRejected,
    InvalidResponse,
    ResponseRejected(MainDocumentResponseError),
    ResponseBodyExceeded,
    UnsupportedContentEncoding,
    BufferAllocationFailed,
    NetworkFailure { code: isize },
}

impl fmt::Display for MainDocumentFetchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Cancelled => "HTTPS request was cancelled",
            Self::DeadlineExceeded => "HTTPS request exceeded its deadline",
            Self::RedirectRejected => "HTTPS redirects are unsupported",
            Self::InvalidResponse => "HTTPS response metadata is invalid",
            Self::ResponseRejected(error) => return error.fmt(formatter),
            Self::ResponseBodyExceeded => "HTTPS response exceeded its byte limit",
            Self::UnsupportedContentEncoding => "HTTPS response used unsupported content encoding",
            Self::BufferAllocationFailed => "unable to allocate bounded response storage",
            Self::NetworkFailure { code } => {
                return write!(formatter, "HTTPS request failed (system error {code})");
            }
        };
        formatter.write_str(message)
    }
}

impl error::Error for MainDocumentFetchError {}

fn response_error(error: MainDocumentResponseError) -> MainDocumentFetchError {
    match error {
        MainDocumentResponseError::BodyAllocationFailed => {
            MainDocumentFetchError::BufferAllocationFailed
        }
        error => MainDocumentFetchError::ResponseRejected(error),
    }
}

fn image_response_error(error: ImageResponseFailure) -> MainDocumentFetchError {
    match error {
        ImageResponseFailure::UnsupportedContentEncoding => {
            MainDocumentFetchError::UnsupportedContentEncoding
        }
        ImageResponseFailure::BodyTooLarge => MainDocumentFetchError::ResponseBodyExceeded,
        ImageResponseFailure::HttpStatus(_)
        | ImageResponseFailure::ResponseUrlMismatch
        | ImageResponseFailure::UnsupportedMediaType => MainDocumentFetchError::InvalidResponse,
    }
}

fn wait_error(now: Instant, deadline: Instant, cancelled: bool) -> Option<MainDocumentFetchError> {
    if cancelled {
        Some(MainDocumentFetchError::Cancelled)
    } else if now >= deadline {
        Some(MainDocumentFetchError::DeadlineExceeded)
    } else {
        None
    }
}

fn same_resource_url(left: &NavigationUrl, right: &NavigationUrl) -> bool {
    let mut left = left.as_url().clone();
    let mut right = right.as_url().clone();
    left.set_fragment(None);
    right.set_fragment(None);
    left == right
}

struct ResponseState {
    generation: NavigationGeneration,
    requested_url: NavigationUrl,
    body: ResponseBody,
    result: Option<Result<FetchedResponse, MainDocumentFetchError>>,
}

enum ResponseBody {
    Main(Option<MainDocumentResponseBuilder>),
    Stylesheet(Option<StylesheetResponseBuilder>),
    Image(Option<ImageResponseBuilder>),
}

#[derive(Debug, PartialEq, Eq)]
enum FetchedResponse {
    MainDocument(MainDocumentResponse),
    Stylesheet(StylesheetFetchResponse),
    Image(ImageFetchResponse),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StylesheetFetchResponse {
    status: u16,
    content_type: Option<String>,
    body: Vec<u8>,
}

impl StylesheetFetchResponse {
    pub(crate) fn into_parts(self) -> (u16, Option<String>, Vec<u8>) {
        (self.status, self.content_type, self.body)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ImageFetchResponse {
    format: ImageFormat,
    body: Vec<u8>,
}

impl ImageFetchResponse {
    pub(crate) fn into_parts(self) -> (ImageFormat, Vec<u8>) {
        (self.format, self.body)
    }
}

struct StylesheetResponseBuilder {
    status: u16,
    content_type: Option<String>,
    body: Vec<u8>,
}

struct ImageResponseBuilder {
    format: ImageFormat,
    body: Vec<u8>,
}

impl ResponseState {
    fn new(generation: NavigationGeneration, requested_url: NavigationUrl) -> Self {
        Self {
            generation,
            requested_url,
            body: ResponseBody::Main(None),
            result: None,
        }
    }

    fn new_stylesheet(generation: NavigationGeneration, requested_url: NavigationUrl) -> Self {
        Self {
            generation,
            requested_url,
            body: ResponseBody::Stylesheet(None),
            result: None,
        }
    }

    fn new_image(generation: NavigationGeneration, requested_url: NavigationUrl) -> Self {
        Self {
            generation,
            requested_url,
            body: ResponseBody::Image(None),
            result: None,
        }
    }

    fn receive_response(
        &mut self,
        response_url: &str,
        status: u16,
        content_type: Option<&str>,
        content_encoding: Option<&str>,
    ) -> Result<(), MainDocumentFetchError> {
        let already_started = match &self.body {
            ResponseBody::Main(builder) => builder.is_some(),
            ResponseBody::Stylesheet(builder) => builder.is_some(),
            ResponseBody::Image(builder) => builder.is_some(),
        };
        if self.result.is_some() || already_started {
            return self.fail(MainDocumentFetchError::InvalidResponse);
        }
        match &self.body {
            ResponseBody::Main(_) => {
                let builder = (|| {
                    let response_url = NavigationUrl::parse(response_url)
                        .map_err(|_| MainDocumentFetchError::InvalidResponse)?;
                    let metadata = MainDocumentResponseMetadata {
                        generation: self.generation,
                        url: response_url,
                        status,
                        content_type,
                        content_encoding,
                    };
                    MainDocumentResponseBuilder::new(
                        self.generation,
                        self.requested_url.clone(),
                        metadata,
                    )
                    .map_err(response_error)
                })();
                match builder {
                    Ok(builder) => {
                        self.body = ResponseBody::Main(Some(builder));
                        Ok(())
                    }
                    Err(error) => self.fail(error),
                }
            }
            ResponseBody::Stylesheet(_) => {
                let builder = (|| {
                    let response_url = NavigationUrl::parse(response_url)
                        .map_err(|_| MainDocumentFetchError::InvalidResponse)?;
                    if !same_resource_url(&response_url, &self.requested_url) {
                        return Err(MainDocumentFetchError::InvalidResponse);
                    }
                    if content_encoding.is_some_and(|encoding| {
                        !encoding
                            .trim_matches(|character| matches!(character, ' ' | '\t'))
                            .eq_ignore_ascii_case("identity")
                    }) {
                        return Err(MainDocumentFetchError::UnsupportedContentEncoding);
                    }
                    Ok(StylesheetResponseBuilder {
                        status,
                        content_type: content_type.map(str::to_owned),
                        body: Vec::new(),
                    })
                })();
                match builder {
                    Ok(builder) => {
                        self.body = ResponseBody::Stylesheet(Some(builder));
                        Ok(())
                    }
                    Err(error) => self.fail(error),
                }
            }
            ResponseBody::Image(_) => {
                let builder = (|| {
                    let response_url = NavigationUrl::parse(response_url)
                        .map_err(|_| MainDocumentFetchError::InvalidResponse)?;
                    let format = validate_image_response_headers(
                        &self.requested_url,
                        &response_url,
                        status,
                        content_type,
                        content_encoding,
                    )
                    .map_err(image_response_error)?;
                    Ok(ImageResponseBuilder {
                        format,
                        body: Vec::new(),
                    })
                })();
                match builder {
                    Ok(builder) => {
                        self.body = ResponseBody::Image(Some(builder));
                        Ok(())
                    }
                    Err(error) => self.fail(error),
                }
            }
        }
    }

    fn receive_chunk(&mut self, chunk: &[u8]) -> Result<(), MainDocumentFetchError> {
        let result = match &mut self.body {
            ResponseBody::Main(Some(builder)) => {
                builder.push_body_chunk(chunk).map_err(response_error)
            }
            ResponseBody::Stylesheet(Some(builder)) => {
                match builder.body.len().checked_add(chunk.len()) {
                    None => Err(MainDocumentFetchError::ResponseBodyExceeded),
                    Some(length) if length > MAX_STYLESHEET_RESPONSE_BYTES => {
                        Err(MainDocumentFetchError::ResponseBodyExceeded)
                    }
                    Some(length) if length > builder.body.capacity() => {
                        let growth = builder.body.capacity().max(1024);
                        let target_capacity = length
                            .max(builder.body.capacity().saturating_add(growth))
                            .min(MAX_STYLESHEET_RESPONSE_BYTES);
                        if builder
                            .body
                            .try_reserve_exact(target_capacity.saturating_sub(builder.body.len()))
                            .is_err()
                        {
                            Err(MainDocumentFetchError::BufferAllocationFailed)
                        } else {
                            builder.body.extend_from_slice(chunk);
                            Ok(())
                        }
                    }
                    Some(_) => {
                        builder.body.extend_from_slice(chunk);
                        Ok(())
                    }
                }
            }
            ResponseBody::Image(Some(builder)) => {
                match builder.body.len().checked_add(chunk.len()) {
                    None => Err(MainDocumentFetchError::ResponseBodyExceeded),
                    Some(length) if validate_image_response_body_bytes(length).is_err() => {
                        Err(MainDocumentFetchError::ResponseBodyExceeded)
                    }
                    Some(length) if length > builder.body.capacity() => {
                        let growth = builder.body.capacity().max(1024);
                        let target_capacity = length
                            .max(builder.body.capacity().saturating_add(growth))
                            .min(MAX_IMAGE_RESPONSE_BYTES);
                        if builder
                            .body
                            .try_reserve_exact(target_capacity.saturating_sub(builder.body.len()))
                            .is_err()
                        {
                            Err(MainDocumentFetchError::BufferAllocationFailed)
                        } else {
                            builder.body.extend_from_slice(chunk);
                            Ok(())
                        }
                    }
                    Some(_) => {
                        builder.body.extend_from_slice(chunk);
                        Ok(())
                    }
                }
            }
            ResponseBody::Main(None) | ResponseBody::Stylesheet(None) => {
                Err(MainDocumentFetchError::InvalidResponse)
            }
            ResponseBody::Image(None) => Err(MainDocumentFetchError::InvalidResponse),
        };
        if let Err(error) = result {
            return self.fail(error);
        }
        Ok(())
    }

    #[cfg(test)]
    fn finish(&mut self) {
        if self.result.is_some() {
            return;
        }
        self.result = Some(self.finish_response());
    }

    fn finish_response(&mut self) -> Result<FetchedResponse, MainDocumentFetchError> {
        match &mut self.body {
            ResponseBody::Main(builder) => builder
                .take()
                .ok_or(MainDocumentFetchError::InvalidResponse)
                .and_then(|builder| builder.finish().map_err(response_error))
                .map(FetchedResponse::MainDocument),
            ResponseBody::Stylesheet(builder) => builder
                .take()
                .map(|builder| {
                    FetchedResponse::Stylesheet(StylesheetFetchResponse {
                        status: builder.status,
                        content_type: builder.content_type,
                        body: builder.body,
                    })
                })
                .ok_or(MainDocumentFetchError::InvalidResponse),
            ResponseBody::Image(builder) => builder
                .take()
                .map(|builder| {
                    FetchedResponse::Image(ImageFetchResponse {
                        format: builder.format,
                        body: builder.body,
                    })
                })
                .ok_or(MainDocumentFetchError::InvalidResponse),
        }
    }

    fn fail(&mut self, error: MainDocumentFetchError) -> Result<(), MainDocumentFetchError> {
        if self.result.is_none() {
            match &mut self.body {
                ResponseBody::Main(builder) => *builder = None,
                ResponseBody::Stylesheet(builder) => *builder = None,
                ResponseBody::Image(builder) => *builder = None,
            }
            self.result = Some(Err(error));
        }
        Err(error)
    }
}

struct SharedResponseState {
    state: Mutex<ResponseState>,
    ready: Condvar,
    cancellation: MainDocumentRequestCancellation,
    deadline: Instant,
}

impl SharedResponseState {
    fn lock(&self) -> MutexGuard<'_, ResponseState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn receive_response(
        &self,
        response_url: &str,
        status: u16,
        content_type: Option<&str>,
        content_encoding: Option<&str>,
    ) -> Result<(), MainDocumentFetchError> {
        if let Some(error) = self.wait_error() {
            self.fail(error);
            return Err(error);
        }
        let result =
            self.lock()
                .receive_response(response_url, status, content_type, content_encoding);
        if result.is_err() {
            self.ready.notify_all();
        }
        result
    }

    fn receive_chunk(&self, chunk: &[u8]) -> Result<(), MainDocumentFetchError> {
        if let Some(error) = self.wait_error() {
            self.fail(error);
            return Err(error);
        }
        let result = self.lock().receive_chunk(chunk);
        if result.is_err() {
            self.ready.notify_all();
        }
        result
    }

    fn fail(&self, error: MainDocumentFetchError) {
        self.lock().fail(error).ok();
        self.ready.notify_all();
    }

    fn wait_error(&self) -> Option<MainDocumentFetchError> {
        wait_error(
            Instant::now(),
            self.deadline,
            self.cancellation.is_cancelled(),
        )
    }

    fn complete(&self, error_code: Option<isize>) {
        let mut state = self.lock();
        if state.result.is_none() {
            if let Some(error) = wait_error(
                Instant::now(),
                self.deadline,
                self.cancellation.is_cancelled(),
            ) {
                state.fail(error).ok();
            } else {
                match error_code {
                    Some(code) => {
                        state
                            .fail(MainDocumentFetchError::NetworkFailure { code })
                            .ok();
                    }
                    None => {
                        let result = state.finish_response();
                        if let Some(error) = wait_error(
                            Instant::now(),
                            self.deadline,
                            self.cancellation.is_cancelled(),
                        ) {
                            state.fail(error).ok();
                        } else {
                            state.result = Some(result);
                        }
                    }
                }
            }
        }
        drop(state);
        self.ready.notify_all();
    }
}

struct DelegateIvars {
    shared: Arc<SharedResponseState>,
}

declare_class!(
    struct MainDocumentDelegate;

    // SAFETY: NSObject has no subclassing requirements. The ivars are Arc-owned,
    // thread-safe Rust state, and callbacks serialize access through its mutex.
    unsafe impl ClassType for MainDocumentDelegate {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = concat!(
            "dev.acrolium.platform_macos.MainDocumentDelegate.",
            env!("CARGO_PKG_VERSION")
        );
    }

    impl DeclaredClass for MainDocumentDelegate {
        type Ivars = DelegateIvars;
    }

    unsafe impl NSObjectProtocol for MainDocumentDelegate {}
    unsafe impl NSURLSessionDelegate for MainDocumentDelegate {}
    unsafe impl NSURLSessionTaskDelegate for MainDocumentDelegate {
        #[method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:)]
        fn reject_redirect(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            _request: &objc2_foundation::NSURLRequest,
            completion_handler: &block2::Block<dyn Fn(*mut objc2_foundation::NSURLRequest)>,
        ) {
            self.ivars()
                .shared
                .fail(MainDocumentFetchError::RedirectRejected);
            completion_handler.call((std::ptr::null_mut(),));
            // SAFETY: The task is supplied by URLSession for this callback.
            unsafe { task.cancel() };
        }

        #[method(URLSession:task:didCompleteWithError:)]
        fn task_completed(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&objc2_foundation::NSError>,
        ) {
            self.ivars()
                .shared
                .complete(error.map(objc2_foundation::NSError::code));
        }
    }

    // SAFETY: Each selector and parameter ABI below matches the pinned Foundation
    // protocol declarations. All borrowed Foundation data is copied before return.
    unsafe impl NSURLSessionDataDelegate for MainDocumentDelegate {
        #[method(URLSession:dataTask:didReceiveResponse:completionHandler:)]
        fn receive_response(
            &self,
            _session: &NSURLSession,
            data_task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            completion_handler: &block2::Block<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            if let Some(error) = self.ivars().shared.wait_error() {
                self.ivars().shared.fail(error);
                completion_handler.call((NSURLSessionResponseDisposition::NSURLSessionResponseCancel,));
                // SAFETY: The data task is supplied by URLSession for this callback.
                unsafe { data_task.cancel() };
                return;
            }
            let result = http_response_fields(response).and_then(
                |(response_url, status, content_type, content_encoding)| {
                    self.ivars().shared.receive_response(
                        &response_url,
                        status,
                        content_type.as_deref(),
                        content_encoding.as_deref(),
                    )
                },
            );
            let disposition = match result {
                Ok(()) => NSURLSessionResponseDisposition::NSURLSessionResponseAllow,
                Err(error) => {
                    self.ivars().shared.fail(error);
                    // SAFETY: The data task is supplied by URLSession for this callback.
                    unsafe { data_task.cancel() };
                    NSURLSessionResponseDisposition::NSURLSessionResponseCancel
                }
            };
            completion_handler.call((disposition,));
        }

        #[method(URLSession:dataTask:didReceiveData:)]
        fn receive_data(
            &self,
            _session: &NSURLSession,
            data_task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            if let Some(error) = self.ivars().shared.wait_error() {
                self.ivars().shared.fail(error);
                // SAFETY: The data task is supplied by URLSession for this callback.
                unsafe { data_task.cancel() };
                return;
            }

            let length = data.length();
            let mut offset = 0;
            let mut scratch = [0; CALLBACK_SCRATCH_BYTES];
            while offset < length {
                let chunk_length = (length - offset).min(scratch.len());
                // SAFETY: `scratch` is writable for `chunk_length` bytes, and the
                // range is bounded by `NSData::length`; it is copied synchronously.
                unsafe {
                    data.getBytes_range(
                        std::ptr::NonNull::new_unchecked(scratch.as_mut_ptr().cast()),
                        NSRange::new(offset, chunk_length),
                    );
                }
                if self
                    .ivars()
                    .shared
                    .receive_chunk(&scratch[..chunk_length])
                    .is_err()
                {
                    // SAFETY: The data task is supplied by URLSession for this callback.
                    unsafe { data_task.cancel() };
                    return;
                }
                offset += chunk_length;
            }
        }
    }
);

/// Fetches one bounded HTTPS HTML response.
///
/// This blocks until completion, cancellation or the absolute request deadline.
/// Call it from a worker and limit concurrent calls at the owning browser layer.
pub fn fetch_main_document(
    generation: NavigationGeneration,
    requested_url: NavigationUrl,
    cancellation: MainDocumentRequestCancellation,
) -> Result<MainDocumentResponse, MainDocumentFetchError> {
    let deadline = Instant::now()
        .checked_add(REQUEST_DEADLINE)
        .ok_or(MainDocumentFetchError::DeadlineExceeded)?;
    match fetch_response_until(
        generation,
        requested_url,
        cancellation,
        deadline,
        ResponseKind::MainDocument,
    )? {
        FetchedResponse::MainDocument(response) => Ok(response),
        FetchedResponse::Stylesheet(_) | FetchedResponse::Image(_) => {
            Err(MainDocumentFetchError::InvalidResponse)
        }
    }
}

/// Fetches one bounded HTTPS PNG or JPEG response.
///
/// This blocks until completion, cancellation or the absolute request deadline. Call it from a
/// worker and limit concurrent calls at the owning browser layer.
pub fn fetch_image(
    generation: NavigationGeneration,
    requested_url: NavigationUrl,
    cancellation: MainDocumentRequestCancellation,
) -> Result<(ImageFormat, Vec<u8>), MainDocumentFetchError> {
    let deadline = Instant::now()
        .checked_add(REQUEST_DEADLINE)
        .ok_or(MainDocumentFetchError::DeadlineExceeded)?;
    fetch_image_until(generation, requested_url, cancellation, deadline)
        .map(ImageFetchResponse::into_parts)
}

pub(crate) fn fetch_stylesheet_until(
    generation: NavigationGeneration,
    requested_url: NavigationUrl,
    cancellation: MainDocumentRequestCancellation,
    deadline: Instant,
) -> Result<StylesheetFetchResponse, MainDocumentFetchError> {
    match fetch_response_until(
        generation,
        requested_url,
        cancellation,
        deadline,
        ResponseKind::Stylesheet,
    )? {
        FetchedResponse::Stylesheet(response) => Ok(response),
        FetchedResponse::MainDocument(_) | FetchedResponse::Image(_) => {
            Err(MainDocumentFetchError::InvalidResponse)
        }
    }
}

pub(crate) fn fetch_image_until(
    generation: NavigationGeneration,
    requested_url: NavigationUrl,
    cancellation: MainDocumentRequestCancellation,
    deadline: Instant,
) -> Result<ImageFetchResponse, MainDocumentFetchError> {
    match fetch_response_until(
        generation,
        requested_url,
        cancellation,
        deadline,
        ResponseKind::Image,
    )? {
        FetchedResponse::Image(response) => Ok(response),
        FetchedResponse::MainDocument(_) | FetchedResponse::Stylesheet(_) => {
            Err(MainDocumentFetchError::InvalidResponse)
        }
    }
}

enum ResponseKind {
    MainDocument,
    Stylesheet,
    Image,
}

fn fetch_response_until(
    generation: NavigationGeneration,
    requested_url: NavigationUrl,
    cancellation: MainDocumentRequestCancellation,
    deadline: Instant,
    kind: ResponseKind,
) -> Result<FetchedResponse, MainDocumentFetchError> {
    if let Some(error) = wait_error(Instant::now(), deadline, cancellation.is_cancelled()) {
        return Err(error);
    }
    let response_state = match kind {
        ResponseKind::MainDocument => ResponseState::new(generation, requested_url.clone()),
        ResponseKind::Stylesheet => {
            ResponseState::new_stylesheet(generation, requested_url.clone())
        }
        ResponseKind::Image => ResponseState::new_image(generation, requested_url.clone()),
    };
    let shared = Arc::new(SharedResponseState {
        state: Mutex::new(response_state),
        ready: Condvar::new(),
        cancellation: cancellation.clone(),
        deadline,
    });
    let delegate = MainDocumentDelegate::new(Arc::clone(&shared));
    let configuration = make_configuration();
    let request = make_request(&requested_url)?;
    let session = make_session(&configuration, &delegate);
    // SAFETY: The request is a validated HTTPS URL and session retains the data task.
    let task = unsafe { session.dataTaskWithRequest(&request) };
    // SAFETY: The task belongs to this session and has not been resumed before.
    unsafe { task.resume() };

    loop {
        let mut state = shared.lock();
        if let Some(result) = state.result.take() {
            drop(state);
            // SAFETY: The transfer has completed; this invalidates only this session.
            unsafe { session.finishTasksAndInvalidate() };
            return result;
        }
        let now = Instant::now();
        if let Some(error) = wait_error(now, deadline, cancellation.is_cancelled()) {
            state.fail(error).ok();
            drop(state);
            // SAFETY: Cancellation or deadline expiration affects this request session only.
            unsafe { session.invalidateAndCancel() };
            return Err(error);
        }
        let wait = deadline
            .saturating_duration_since(now)
            .min(WAIT_POLL_INTERVAL);
        let (next_state, _) = shared
            .ready
            .wait_timeout(state, wait)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        drop(next_state);
    }
}

impl MainDocumentDelegate {
    fn new(shared: Arc<SharedResponseState>) -> Retained<Self> {
        let allocated = Self::alloc().set_ivars(DelegateIvars { shared });
        // SAFETY: `set_ivars` initialized all custom state before NSObject init.
        unsafe { msg_send_id![super(allocated), init] }
    }
}

fn make_configuration() -> Retained<NSURLSessionConfiguration> {
    // SAFETY: All setters operate on the freshly-created ephemeral configuration.
    unsafe {
        let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
        configuration.setTimeoutIntervalForRequest(REQUEST_DEADLINE.as_secs_f64());
        configuration.setTimeoutIntervalForResource(REQUEST_DEADLINE.as_secs_f64());
        configuration.setHTTPShouldSetCookies(false);
        configuration.setHTTPCookieStorage(None);
        configuration.setURLCredentialStorage(None);
        configuration.setURLCache(None);
        configuration
    }
}

fn make_request(
    url: &NavigationUrl,
) -> Result<Retained<NSMutableURLRequest>, MainDocumentFetchError> {
    let ns_url = unsafe { NSURL::URLWithString(&NSString::from_str(url.as_str())) }
        .ok_or(MainDocumentFetchError::InvalidResponse)?;
    // SAFETY: URL is a validated HTTPS URL; request timeout is finite and cache bypassed.
    let mut request = unsafe {
        NSMutableURLRequest::requestWithURL_cachePolicy_timeoutInterval(
            &ns_url,
            NSURLRequestCachePolicy::NSURLRequestReloadIgnoringLocalCacheData,
            REQUEST_DEADLINE.as_secs_f64(),
        )
    };
    let method = NSString::from_str("GET");
    let encoding = NSString::from_str("identity");
    let field = NSString::from_str("Accept-Encoding");
    // SAFETY: The values are fixed valid HTTP method/header strings.
    unsafe {
        request.setHTTPMethod(&method);
        request.setValue_forHTTPHeaderField(Some(&encoding), &field);
    }
    Ok(request)
}

fn make_session(
    configuration: &NSURLSessionConfiguration,
    delegate: &Retained<MainDocumentDelegate>,
) -> Retained<NSURLSession> {
    // SAFETY: The delegate implements NSURLSessionDataDelegate and is retained by the session.
    unsafe {
        let delegate: &ProtocolObject<dyn NSURLSessionDelegate> =
            ProtocolObject::from_ref(&**delegate);
        NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
            configuration,
            Some(delegate),
            Option::<&NSOperationQueue>::None,
        )
    }
}

fn http_response_fields(
    response: &NSURLResponse,
) -> Result<(String, u16, Option<String>, Option<String>), MainDocumentFetchError> {
    if !response.is_kind_of::<NSHTTPURLResponse>() {
        return Err(MainDocumentFetchError::InvalidResponse);
    }
    // SAFETY: `is_kind_of` established that the dynamic object is an HTTP response.
    let response = unsafe { &*(response as *const NSURLResponse).cast::<NSHTTPURLResponse>() };
    // SAFETY: These accessors are valid for an initialized NSHTTPURLResponse.
    let status = u16::try_from(unsafe { response.statusCode() })
        .map_err(|_| MainDocumentFetchError::InvalidResponse)?;
    // SAFETY: URL returns an owned optional NSURL for this HTTP response.
    let url = unsafe { response.URL() }.ok_or(MainDocumentFetchError::InvalidResponse)?;
    // SAFETY: absoluteString returns an owned optional NSString.
    let url = unsafe { url.absoluteString() }.ok_or(MainDocumentFetchError::InvalidResponse)?;
    if url.len() > MAX_NAVIGATION_URL_BYTES {
        return Err(MainDocumentFetchError::InvalidResponse);
    }
    let url = url.to_string();
    let content_type = response_header(response, "Content-Type")?;
    let content_encoding = response_header(response, "Content-Encoding")?;
    Ok((url, status, content_type, content_encoding))
}

fn response_header(
    response: &NSHTTPURLResponse,
    name: &str,
) -> Result<Option<String>, MainDocumentFetchError> {
    let name = NSString::from_str(name);
    // SAFETY: Header lookup is valid for an initialized NSHTTPURLResponse.
    let value = unsafe { response.valueForHTTPHeaderField(&name) };
    value
        .map(|value| {
            if value.len() > MAX_RESPONSE_HEADER_VALUE_BYTES {
                return Err(MainDocumentFetchError::InvalidResponse);
            }
            Ok(value.to_string())
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use acro_browser::NavigationController;

    fn request() -> (NavigationGeneration, NavigationUrl) {
        let url = NavigationUrl::parse("https://example.test/page").unwrap();
        let navigation = NavigationController::new(url.clone());
        (navigation.current_generation(), url)
    }

    fn state() -> ResponseState {
        let (generation, url) = request();
        ResponseState::new(generation, url)
    }

    fn stylesheet_state() -> ResponseState {
        let (generation, url) = request();
        ResponseState::new_stylesheet(generation, url)
    }

    fn image_state() -> ResponseState {
        let (generation, url) = request();
        ResponseState::new_image(generation, url)
    }

    fn shared_state(
        deadline: Instant,
        cancellation: MainDocumentRequestCancellation,
    ) -> SharedResponseState {
        let (generation, url) = request();
        SharedResponseState {
            state: Mutex::new(ResponseState::new(generation, url)),
            ready: Condvar::new(),
            cancellation,
            deadline,
        }
    }

    #[test]
    fn accepts_matching_identity_html_stream() {
        let mut state = state();
        state
            .receive_response(
                "https://example.test/page",
                200,
                Some("text/html; charset=utf-8"),
                None,
            )
            .unwrap();
        state.receive_chunk(b"<p>").unwrap();
        state.receive_chunk(b"ready</p>").unwrap();
        state.finish();
        let Some(Ok(FetchedResponse::MainDocument(response))) = state.result else {
            panic!("expected a completed main document response");
        };
        assert_eq!(response.html(), "<p>ready</p>");
    }

    #[test]
    fn rejects_redirects_and_discards_partial_body() {
        let mut state = state();
        state
            .receive_response("https://example.test/page", 200, Some("text/html"), None)
            .unwrap();
        state.receive_chunk(b"partial").unwrap();
        state.fail(MainDocumentFetchError::RedirectRejected).ok();
        state.finish();
        assert_eq!(
            state.result,
            Some(Err(MainDocumentFetchError::RedirectRejected))
        );
    }

    #[test]
    fn response_errors_are_terminal_before_body_publication() {
        let mut state = state();
        assert!(matches!(
            state.receive_response("https://example.test/page", 206, Some("text/html"), None,),
            Err(MainDocumentFetchError::ResponseRejected(
                MainDocumentResponseError::UnsupportedStatus(206)
            ))
        ));
        state.finish();
        assert!(matches!(
            state.result,
            Some(Err(MainDocumentFetchError::ResponseRejected(
                MainDocumentResponseError::UnsupportedStatus(206)
            )))
        ));
    }

    #[test]
    fn cancellation_token_is_shared_and_monotonic() {
        let cancellation = MainDocumentRequestCancellation::default();
        let clone = cancellation.clone();
        assert!(!cancellation.is_cancelled());
        clone.cancel();
        assert!(cancellation.is_cancelled());
    }

    #[test]
    fn absolute_deadline_and_cancellation_are_terminal() {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(1);
        assert_eq!(wait_error(now, deadline, false), None);
        assert_eq!(
            wait_error(deadline, deadline, false),
            Some(MainDocumentFetchError::DeadlineExceeded)
        );
        assert_eq!(
            wait_error(now, deadline, true),
            Some(MainDocumentFetchError::Cancelled)
        );
    }

    #[test]
    fn late_success_completion_is_rejected_after_the_deadline() {
        let shared = shared_state(
            Instant::now() - Duration::from_millis(1),
            MainDocumentRequestCancellation::default(),
        );
        {
            let mut state = shared.lock();
            state
                .receive_response("https://example.test/page", 200, Some("text/html"), None)
                .unwrap();
            state.receive_chunk(b"<p>late</p>").unwrap();
        }

        shared.complete(None);

        assert_eq!(
            shared.lock().result,
            Some(Err(MainDocumentFetchError::DeadlineExceeded))
        );
    }

    #[test]
    fn late_network_error_completion_reports_the_deadline() {
        let shared = shared_state(
            Instant::now() - Duration::from_millis(1),
            MainDocumentRequestCancellation::default(),
        );

        shared.complete(Some(-1001));

        assert_eq!(
            shared.lock().result,
            Some(Err(MainDocumentFetchError::DeadlineExceeded))
        );
    }

    #[test]
    fn cancellation_before_completion_wins_over_the_network_result() {
        let cancellation = MainDocumentRequestCancellation::default();
        let shared = shared_state(
            Instant::now() + Duration::from_secs(1),
            cancellation.clone(),
        );
        cancellation.cancel();

        shared.complete(Some(-999));

        assert_eq!(
            shared.lock().result,
            Some(Err(MainDocumentFetchError::Cancelled))
        );
    }

    #[test]
    fn streamed_limit_is_enforced_before_response_publication() {
        let mut state = state();
        state
            .receive_response("https://example.test/page", 200, Some("text/html"), None)
            .unwrap();
        let at_limit = vec![b'a'; acro_browser::MAX_MAIN_DOCUMENT_RESPONSE_BYTES];
        state.receive_chunk(&at_limit).unwrap();
        assert_eq!(
            state.receive_chunk(b"x"),
            Err(MainDocumentFetchError::ResponseRejected(
                MainDocumentResponseError::BodyTooLarge
            ))
        );
        state.finish();
        assert_eq!(
            state.result,
            Some(Err(MainDocumentFetchError::ResponseRejected(
                MainDocumentResponseError::BodyTooLarge
            )))
        );
    }

    #[test]
    fn accepts_bounded_stylesheet_stream_and_preserves_headers() {
        let mut state = stylesheet_state();
        state
            .receive_response(
                "https://example.test/page#ignored",
                200,
                Some("text/css; charset=utf-8"),
                Some(" identity "),
            )
            .unwrap();
        state.receive_chunk(b"body { color: red }").unwrap();
        state.finish();

        let Some(Ok(FetchedResponse::Stylesheet(response))) = state.result else {
            panic!("expected a completed stylesheet response");
        };
        assert_eq!(
            response.into_parts(),
            (
                200,
                Some("text/css; charset=utf-8".to_owned()),
                b"body { color: red }".to_vec()
            )
        );
    }

    #[test]
    fn stylesheet_response_must_match_the_requested_resource() {
        let mut state = stylesheet_state();
        assert_eq!(
            state.receive_response("https://other.test/page", 200, Some("text/css"), None),
            Err(MainDocumentFetchError::InvalidResponse)
        );
        state.finish();
        assert_eq!(
            state.result,
            Some(Err(MainDocumentFetchError::InvalidResponse))
        );
    }

    #[test]
    fn stylesheet_response_rejects_non_identity_encoding() {
        let mut state = stylesheet_state();
        assert_eq!(
            state.receive_response(
                "https://example.test/page",
                200,
                Some("text/css"),
                Some("gzip")
            ),
            Err(MainDocumentFetchError::UnsupportedContentEncoding)
        );
        state.finish();
        assert_eq!(
            state.result,
            Some(Err(MainDocumentFetchError::UnsupportedContentEncoding))
        );
    }

    #[test]
    fn stylesheet_stream_enforces_the_exact_byte_limit() {
        let mut state = stylesheet_state();
        state
            .receive_response("https://example.test/page", 200, Some("text/css"), None)
            .unwrap();
        let at_limit = vec![b'a'; MAX_STYLESHEET_RESPONSE_BYTES];
        state.receive_chunk(&at_limit).unwrap();
        state.finish();
        let Some(Ok(FetchedResponse::Stylesheet(response))) = state.result else {
            panic!("expected stylesheet at the byte limit to be accepted");
        };
        assert_eq!(response.into_parts().2.len(), MAX_STYLESHEET_RESPONSE_BYTES);

        let mut state = stylesheet_state();
        state
            .receive_response("https://example.test/page", 200, Some("text/css"), None)
            .unwrap();
        state.receive_chunk(&at_limit).unwrap();
        assert_eq!(
            state.receive_chunk(b"x"),
            Err(MainDocumentFetchError::ResponseBodyExceeded)
        );
        state.finish();
        assert_eq!(
            state.result,
            Some(Err(MainDocumentFetchError::ResponseBodyExceeded))
        );
    }

    #[test]
    fn accepts_bounded_image_stream_and_preserves_validated_format() {
        let mut state = image_state();
        state
            .receive_response(
                "https://example.test/page#ignored",
                200,
                Some("image/jpeg"),
                Some("identity"),
            )
            .unwrap();
        state.receive_chunk(b"encoded image bytes").unwrap();
        state.finish();

        let Some(Ok(FetchedResponse::Image(response))) = state.result else {
            panic!("expected a completed image response");
        };
        assert_eq!(
            response.into_parts(),
            (ImageFormat::Jpeg, b"encoded image bytes".to_vec())
        );
    }

    #[test]
    fn image_response_metadata_is_rejected_before_body_retention() {
        for (response_url, status, content_type, content_encoding, expected) in [
            (
                "https://example.test/page",
                206,
                Some("image/png"),
                None,
                MainDocumentFetchError::InvalidResponse,
            ),
            (
                "https://other.test/page",
                200,
                Some("image/png"),
                None,
                MainDocumentFetchError::InvalidResponse,
            ),
            (
                "https://example.test/page",
                200,
                Some("image/gif"),
                None,
                MainDocumentFetchError::InvalidResponse,
            ),
            (
                "https://example.test/page",
                200,
                Some("image/png"),
                Some("gzip"),
                MainDocumentFetchError::UnsupportedContentEncoding,
            ),
        ] {
            let mut state = image_state();
            assert_eq!(
                state.receive_response(response_url, status, content_type, content_encoding,),
                Err(expected)
            );
            state.finish();
            assert_eq!(state.result, Some(Err(expected)));
        }
    }

    #[test]
    fn image_stream_enforces_the_exact_byte_limit() {
        let at_limit = vec![b'a'; MAX_IMAGE_RESPONSE_BYTES];
        {
            let mut state = image_state();
            state
                .receive_response("https://example.test/page", 200, Some("image/png"), None)
                .unwrap();
            state.receive_chunk(&at_limit).unwrap();
            state.finish();
            let Some(Ok(FetchedResponse::Image(response))) = state.result else {
                panic!("expected an image body at the exact byte limit");
            };
            assert_eq!(response.into_parts().1.len(), MAX_IMAGE_RESPONSE_BYTES);
        }

        let mut state = image_state();
        state
            .receive_response("https://example.test/page", 200, Some("image/png"), None)
            .unwrap();
        state.receive_chunk(&at_limit).unwrap();
        assert_eq!(
            state.receive_chunk(b"x"),
            Err(MainDocumentFetchError::ResponseBodyExceeded)
        );
        state.finish();
        assert_eq!(
            state.result,
            Some(Err(MainDocumentFetchError::ResponseBodyExceeded))
        );
    }

    #[test]
    fn stylesheet_resource_comparison_ignores_only_fragments() {
        let requested = NavigationUrl::parse("https://example.test/page#first").unwrap();
        let same_resource = NavigationUrl::parse("https://example.test/page#second").unwrap();
        let different_query = NavigationUrl::parse("https://example.test/page?x=1").unwrap();
        assert!(same_resource_url(&requested, &same_resource));
        assert!(!same_resource_url(&requested, &different_query));
    }

    #[test]
    #[ignore = "requires live HTTPS access to example.com"]
    fn live_https_acceptance_uses_platform_default_trust() {
        let url = NavigationUrl::parse("https://example.com/").unwrap();
        let navigation = NavigationController::new(url.clone());
        let response = fetch_main_document(
            navigation.current_generation(),
            url,
            MainDocumentRequestCancellation::default(),
        )
        .unwrap();
        assert!(response.html().contains("<html"));
    }
}
