#![forbid(unsafe_code)]
//! Browser application state above the document and platform layers.

mod document_snapshot;
mod image_reference;
mod image_response;
mod main_document_response;
mod navigation;
mod navigation_url;
mod page_worker;
mod stylesheet;
mod stylesheet_response;
mod task_queue;
mod task_runner;

pub use document_snapshot::{
    DocumentSnapshot, DocumentSnapshotCaptureOutcome, DocumentSnapshotLimits,
    DocumentSnapshotTakeOutcome, InvalidDocumentSnapshotLimits, LatestDocumentSnapshot,
};
pub use image_reference::{
    ImageReference, ImageReferenceDiscovery, ImageReferenceDiscoveryLimit,
    MAX_IMAGE_REFERENCE_COUNT, MAX_IMAGE_REFERENCE_URL_BYTES, discover_image_references,
};
pub use image_response::{
    ImageResponseFailure, MAX_IMAGE_RESPONSE_BYTES, validate_image_response_body_bytes,
    validate_image_response_headers,
};
pub use main_document_response::{
    MAX_MAIN_DOCUMENT_RESPONSE_BYTES, MainDocumentResponse, MainDocumentResponseBuilder,
    MainDocumentResponseError, MainDocumentResponseMetadata,
};
pub use navigation::{
    InvalidHistoryLimit, LoadState, MAX_HISTORY_ENTRIES, NavigationController, NavigationGeneration,
};
pub use navigation_url::{MAX_NAVIGATION_URL_BYTES, NavigationUrl, NavigationUrlError};
pub use page_worker::{
    PAGE_WORKER_DISPATCH_RESULT_CAPACITY, PAGE_WORKER_FORM_SUBMISSION_CAPACITY,
    PAGE_WORKER_QUEUE_CAPACITY, PAGE_WORKER_STACK_SIZE_BYTES, PageWorker, PageWorkerDispatchResult,
    PageWorkerExit, PageWorkerFormSubmission, PageWorkerPanicked, PageWorkerSnapshotWaitOutcome,
    PageWorkerSpawnError, PageWorkerSubmitOutcome,
};
pub use stylesheet::{
    MAX_STYLESHEET_HEAD_CHILDREN, MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN,
    MAX_STYLESHEET_LINK_REFERENCES, MAX_STYLESHEET_REFERENCE_URL_BYTES, StylesheetDiscovery,
    StylesheetDiscoveryLimit, StylesheetReference, discover_stylesheet_references,
};
pub use stylesheet_response::{
    LoadedStylesheetSource, MAX_STYLESHEET_RESPONSE_BYTES, StylesheetResponseError,
    StylesheetResponseFailure, StylesheetResponseSet, StylesheetResponseState,
    StylesheetResponseStats,
};
pub use task_queue::{
    BROWSER_TASK_QUEUE_CAPACITY, BrowserKey, BrowserTask, BrowserTaskEvent, BrowserTaskPopOutcome,
    BrowserTaskPushOutcome, BrowserTaskQueue, KeyboardActivationKey, TextareaVisualCaretTarget,
};
pub use task_runner::{
    MAX_MICROTASKS_PER_CHECKPOINT, PageDispatchDiagnostics, PageTaskDispatchOutcome,
    PageTaskEnqueueOutcome, PageTaskRunOutcome, PageTaskRunner, PageTaskRunnerInitError,
    TaskRuntimeRetirementReason,
};
