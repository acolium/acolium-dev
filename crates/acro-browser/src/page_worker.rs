use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, OnceLock, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use acro_dom::Document;
use acro_foundation::NodeId;
use acro_script::{MAX_PENDING_FORM_SUBMISSIONS, ScriptFocusRequest, ScriptLimits, ScriptRuntime};

use crate::task_runner::PageDispatchDiagnosticsHandle;
use crate::{
    BROWSER_TASK_QUEUE_CAPACITY, BrowserTask, BrowserTaskPopOutcome, BrowserTaskPushOutcome,
    BrowserTaskQueue, DocumentSnapshotCaptureOutcome, DocumentSnapshotLimits,
    DocumentSnapshotTakeOutcome, LatestDocumentSnapshot, NavigationGeneration,
    PageDispatchDiagnostics, PageTaskDispatchOutcome, PageTaskEnqueueOutcome, PageTaskRunOutcome,
    PageTaskRunner, PageTaskRunnerInitError, TaskRuntimeRetirementReason,
};

/// Native stack reserved for the owner thread that constructs the trusted-fixture script runtime.
pub const PAGE_WORKER_STACK_SIZE_BYTES: usize = 2 * 1024 * 1024;
const _: [(); 2 * 1024 * 1024] = [(); PAGE_WORKER_STACK_SIZE_BYTES];

/// Maximum number of input tasks retained while one page worker is busy.
pub const PAGE_WORKER_QUEUE_CAPACITY: usize = BROWSER_TASK_QUEUE_CAPACITY;
/// Maximum dispatch results retained until the worker owner consumes them.
pub const PAGE_WORKER_DISPATCH_RESULT_CAPACITY: usize = BROWSER_TASK_QUEUE_CAPACITY;
/// Maximum form-submission defaults retained until the worker owner consumes them.
pub const PAGE_WORKER_FORM_SUBMISSION_CAPACITY: usize = MAX_PENDING_FORM_SUBMISSIONS;

/// A requested host dispatch result returned by a page worker.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageWorkerDispatchResult {
    /// The dispatched task, including its caller-supplied result identifier.
    pub task: BrowserTask,
    /// Script event results, with listener errors kept separate from cancellation.
    pub outcome: PageTaskDispatchOutcome,
    /// Latest script-requested focus change made during the task checkpoint, if any.
    pub focus_request: Option<ScriptFocusRequest>,
}

/// A form submission default requested by script during one page task checkpoint.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageWorkerFormSubmission {
    /// The task whose script checkpoint produced the submission.
    pub task: BrowserTask,
    /// The form that dispatched the trusted submit event.
    pub form: NodeId,
    /// The submitter exposed as `SubmitEvent.submitter`.
    pub submitter: NodeId,
}

#[derive(Clone, Copy)]
struct PendingFocusAcknowledgement {
    request: ScriptFocusRequest,
    focus_target: Option<NodeId>,
    focus_visible_target: Option<NodeId>,
    owner_focus_revision: u64,
}

struct PageWorkerIngress {
    state: Mutex<PageWorkerIngressState>,
    worker_thread: OnceLock<thread::Thread>,
    document_target: AtomicU32,
    document_focus_target: AtomicU32,
    document_focus_visible_target: AtomicU32,
    document_focus_owner_revision: AtomicU64,
    document_focus_state_version: AtomicU64,
    focus_state_writer: Mutex<()>,
    outstanding_focus_request: Mutex<Option<ScriptFocusRequest>>,
    focus_acknowledgement: Mutex<Option<PendingFocusAcknowledgement>>,
    document_hover_target: AtomicU32,
    document_active_target: AtomicU32,
    form_submission_defaults_enabled: AtomicBool,
    retry_requested: AtomicBool,
    retry_notification_pending: AtomicBool,
}

struct PageWorkerIngressState {
    queue: BrowserTaskQueue,
    pending_select_events: BrowserTaskQueue,
    stopped: bool,
}

impl PageWorkerIngress {
    fn new(generation: NavigationGeneration) -> Self {
        Self {
            state: Mutex::new(PageWorkerIngressState {
                queue: BrowserTaskQueue::new(generation),
                pending_select_events: BrowserTaskQueue::new(generation),
                stopped: false,
            }),
            worker_thread: OnceLock::new(),
            document_target: AtomicU32::new(0),
            document_focus_target: AtomicU32::new(0),
            document_focus_visible_target: AtomicU32::new(0),
            document_focus_owner_revision: AtomicU64::new(0),
            document_focus_state_version: AtomicU64::new(0),
            focus_state_writer: Mutex::new(()),
            outstanding_focus_request: Mutex::new(None),
            focus_acknowledgement: Mutex::new(None),
            document_hover_target: AtomicU32::new(0),
            document_active_target: AtomicU32::new(0),
            form_submission_defaults_enabled: AtomicBool::new(false),
            retry_requested: AtomicBool::new(false),
            retry_notification_pending: AtomicBool::new(false),
        }
    }

    fn wake_worker(&self) {
        if let Some(worker_thread) = self.worker_thread.get() {
            worker_thread.unpark();
        }
    }

    fn request_capacity_retry(&self) {
        self.retry_requested.store(true, Ordering::Release);
        self.wake_worker();
    }

    fn set_focus_target(&self, target: Option<NodeId>) {
        let _writer = self
            .focus_state_writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous_target =
            decode_document_target(self.document_focus_target.load(Ordering::Relaxed));
        let previous_revision = self.document_focus_owner_revision.load(Ordering::Relaxed);
        let owner_focus_revision = if previous_target != target {
            previous_revision.saturating_add(1)
        } else {
            previous_revision
        };
        self.publish_focus_state_locked(
            target,
            decode_document_target(self.document_focus_visible_target.load(Ordering::Relaxed)),
            owner_focus_revision,
        );
        if previous_target != target {
            self.wake_worker();
        }
    }

    fn set_focus_visible_target(&self, target: Option<NodeId>) {
        let _writer = self
            .focus_state_writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous_target =
            decode_document_target(self.document_focus_visible_target.load(Ordering::Relaxed));
        let previous_revision = self.document_focus_owner_revision.load(Ordering::Relaxed);
        let owner_focus_revision = if previous_target != target {
            previous_revision.saturating_add(1)
        } else {
            previous_revision
        };
        self.publish_focus_state_locked(
            decode_document_target(self.document_focus_target.load(Ordering::Relaxed)),
            target,
            owner_focus_revision,
        );
        if previous_target != target {
            self.wake_worker();
        }
    }

    fn set_focus_owner_state(
        &self,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) {
        let _writer = self
            .focus_state_writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous_revision = self.document_focus_owner_revision.load(Ordering::Relaxed);
        self.publish_focus_state_locked(focus_target, focus_visible_target, owner_focus_revision);
        if previous_revision != owner_focus_revision {
            self.wake_worker();
        }
    }

    fn publish_focus_state_locked(
        &self,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) {
        let previous_version = self
            .document_focus_state_version
            .fetch_add(1, Ordering::AcqRel);
        debug_assert_eq!(previous_version & 1, 0);
        self.document_focus_target
            .store(encode_document_target(focus_target), Ordering::Relaxed);
        self.document_focus_visible_target.store(
            encode_document_target(focus_visible_target),
            Ordering::Relaxed,
        );
        self.document_focus_owner_revision
            .store(owner_focus_revision, Ordering::Relaxed);
        let previous_version = self
            .document_focus_state_version
            .fetch_add(1, Ordering::Release);
        debug_assert_eq!(previous_version & 1, 1);
    }

    fn focus_owner_state(&self) -> (Option<NodeId>, Option<NodeId>, u64) {
        loop {
            let version = self.document_focus_state_version.load(Ordering::Acquire);
            if version & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            let focus_target =
                decode_document_target(self.document_focus_target.load(Ordering::Relaxed));
            let focus_visible_target =
                decode_document_target(self.document_focus_visible_target.load(Ordering::Relaxed));
            let owner_focus_revision = self.document_focus_owner_revision.load(Ordering::Relaxed);
            if self.document_focus_state_version.load(Ordering::Acquire) == version {
                return (focus_target, focus_visible_target, owner_focus_revision);
            }
        }
    }

    fn publish_focus_request(&self, request: ScriptFocusRequest) {
        *self
            .outstanding_focus_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(request);
    }

    fn clear_focus_request(&self, request: ScriptFocusRequest) {
        let mut outstanding = self
            .outstanding_focus_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *outstanding == Some(request) {
            *outstanding = None;
            let mut acknowledgement = self
                .focus_acknowledgement
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if acknowledgement.is_some_and(|ack| ack.request == request) {
                *acknowledgement = None;
            }
        }
    }

    fn acknowledge_focus_request(
        &self,
        request: ScriptFocusRequest,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> bool {
        let outstanding = self
            .outstanding_focus_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *outstanding != Some(request) {
            return false;
        }
        let mut acknowledgement = self
            .focus_acknowledgement
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if acknowledgement.is_some() {
            return false;
        }
        let _writer = self
            .focus_state_writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let current_revision = self.document_focus_owner_revision.load(Ordering::Relaxed);
        if owner_focus_revision < current_revision
            || owner_focus_revision < request.owner_focus_revision
        {
            return false;
        }
        self.publish_focus_state_locked(focus_target, focus_visible_target, owner_focus_revision);
        *acknowledgement = Some(PendingFocusAcknowledgement {
            request,
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        });
        self.wake_worker();
        true
    }

    fn take_focus_acknowledgement(
        &self,
        request: ScriptFocusRequest,
    ) -> Option<PendingFocusAcknowledgement> {
        let mut outstanding = self
            .outstanding_focus_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *outstanding != Some(request) {
            return None;
        }
        let mut acknowledgement = self
            .focus_acknowledgement
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let resolved = acknowledgement.take()?;
        if resolved.request != request {
            return None;
        }
        *outstanding = None;
        Some(resolved)
    }
}

fn promote_pending_select_events(
    state: &mut PageWorkerIngressState,
    generation: NavigationGeneration,
) {
    while let Some(task) = state.pending_select_events.front() {
        if !matches!(state.queue.push(task), BrowserTaskPushOutcome::Queued) {
            break;
        }
        match state.pending_select_events.pop(generation) {
            BrowserTaskPopOutcome::Task(promoted) => debug_assert_eq!(promoted, task),
            outcome => unreachable!("pending selection task cannot be stale: {outcome:?}"),
        }
    }
}

fn enqueue_select_event(state: &mut PageWorkerIngressState, task: BrowserTask) -> bool {
    promote_pending_select_events(state, task.generation());
    match state.queue.push(task) {
        BrowserTaskPushOutcome::Queued => true,
        BrowserTaskPushOutcome::QueueFull => matches!(
            state.pending_select_events.push(task),
            BrowserTaskPushOutcome::Queued
        ),
        _ => false,
    }
}

/// Result of attempting to submit a browser input task to its page worker.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageWorkerSubmitOutcome {
    /// The task entered the bounded worker queue.
    Queued,
    /// An adjacent tail pointer move was replaced with this newer position.
    CoalescedPointerMove,
    /// An adjacent tail text-input selection update was replaced with this newer focus offset.
    CoalescedTextInputSelection,
    /// An adjacent tail textarea wheel delta was combined with this newer delta.
    CoalescedTextareaScroll,
    /// The worker queue is full; configured update-wakeup consumers can retry when space returns.
    QueueFull,
    /// The pointer position was not finite.
    InvalidPointerPosition,
    /// The text-input task had no committed text.
    EmptyTextInput,
    /// The text-input chunk sequence metadata was invalid.
    InvalidTextInputChunk,
    /// The textarea wheel delta was not finite.
    InvalidTextareaScroll,
    /// Timer tasks are created internally when a page timeout becomes due.
    UnsupportedInternalTask,
    /// Another non-blocking submit or shutdown operation currently holds the admission gate.
    Contended,
    /// The task belongs to a different navigation generation.
    StaleGeneration,
    /// Shutdown was requested or the worker has exited.
    WorkerStopped,
}

/// Observable reason that a page worker stopped.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageWorkerExit {
    /// The owner requested shutdown or retired the page generation.
    Shutdown {
        discarded_queued_tasks: usize,
        discarded_active_task: bool,
    },
    /// The task runner retired the JavaScript runtime after a bounded execution failure.
    RuntimeRetired {
        task: BrowserTask,
        reason: TaskRuntimeRetirementReason,
        jobs_attempted: usize,
        discarded_queued_tasks: usize,
        document_preserved: bool,
        snapshot_capture: DocumentSnapshotCaptureOutcome,
    },
    /// A task could not be accepted by the page-local task runner.
    TaskRejected {
        task: BrowserTask,
        outcome: PageTaskEnqueueOutcome,
        discarded_queued_tasks: usize,
    },
    /// The bounded snapshot mailbox rejected a completed task's document revision.
    SnapshotRejected {
        task: BrowserTask,
        outcome: DocumentSnapshotCaptureOutcome,
        discarded_queued_tasks: usize,
    },
    /// The page task runner stopped unexpectedly while the worker was active.
    RunnerUnavailable {
        task: BrowserTask,
        discarded_queued_tasks: usize,
    },
    /// The page worker's ingress queue was retired before it could accept a task.
    QueueRetired { discarded_queued_tasks: usize },
    /// The worker loop panicked and its remaining queued tasks were discarded.
    WorkerPanicked { discarded_queued_tasks: usize },
}

/// Error while starting a dedicated page worker.
#[derive(Debug)]
pub enum PageWorkerSpawnError {
    /// The native page-worker thread could not be created.
    Thread(std::io::Error),
    /// The worker thread could not initialize its page runtime or bind its document.
    Runner(PageTaskRunnerInitError),
    /// The worker exited before it reported initialization status.
    StartupChannelClosed,
}

/// A worker thread panicked before it returned an observable exit reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageWorkerPanicked;

/// Result of waiting for the next changed document snapshot.
#[allow(
    clippy::large_enum_variant,
    reason = "moving snapshots by value avoids one allocation for each document update"
)]
#[must_use]
#[derive(Debug)]
pub enum PageWorkerSnapshotWaitOutcome {
    /// A newer immutable document snapshot is ready for the render owner.
    Snapshot(crate::DocumentSnapshot),
    /// No new snapshot arrived before the timeout elapsed.
    TimedOut,
    /// The supplied generation does not own this worker's mailbox.
    StaleGeneration { discarded_pending: bool },
    /// The mailbox was retired after a stale-generation take.
    Retired,
    /// The worker exited and no pending snapshot remains.
    WorkerStopped,
}

/// One trusted-fixture page runtime isolated to a bounded, dedicated owner thread.
///
/// Input submission is non-blocking. A worker finishes the bounded microtask checkpoint for one
/// task before starting another, then publishes the latest changed DOM revision. Slow consumers
/// may skip intermediate snapshots because the mailbox coalesces to one pending revision.
pub struct PageWorker {
    generation: NavigationGeneration,
    ingress: Arc<PageWorkerIngress>,
    snapshots: LatestDocumentSnapshot,
    snapshot_notifications: Receiver<()>,
    dispatch_results: Receiver<PageWorkerDispatchResult>,
    form_submissions: Receiver<PageWorkerFormSubmission>,
    dispatch_diagnostics: PageDispatchDiagnosticsHandle,
    stop_requested: Arc<AtomicBool>,
    exit_state: Arc<Mutex<Option<PageWorkerExit>>>,
    join: Option<JoinHandle<PageWorkerExit>>,
}

struct PageWorkerCallbacks<Dispatch, Wake> {
    dispatch: Dispatch,
    update_ready: Wake,
    notify_diagnostics: bool,
    notify_dispatch_results: bool,
    notify_capacity: bool,
}

struct PageWorkerWakePolicy {
    diagnostics: bool,
    dispatch_results: bool,
    capacity: bool,
}

struct PageWorkerChannels {
    notifications: SyncSender<()>,
    dispatch_results: SyncSender<PageWorkerDispatchResult>,
    form_submissions: SyncSender<PageWorkerFormSubmission>,
}

impl PageWorker {
    /// Creates a page runtime on a dedicated thread with the required native stack.
    ///
    /// `dispatch` is a trusted host callback for fixture behavior. It must return promptly and
    /// must not perform network or UI-thread round trips; JavaScript itself remains subject to
    /// `ScriptLimits` and the bounded microtask checkpoint. Return `()` to preserve legacy
    /// uncanceled behavior, or return a [`PageTaskDispatchOutcome`] to propagate script dispatch
    /// results such as click/keydown cancellation or interruption.
    pub fn spawn<DispatchOutcome>(
        generation: NavigationGeneration,
        document: Document,
        script_limits: ScriptLimits,
        snapshot_limits: DocumentSnapshotLimits,
        dispatch: impl FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome + Send + 'static,
    ) -> Result<Self, PageWorkerSpawnError>
    where
        DispatchOutcome: Into<PageTaskDispatchOutcome> + Send + 'static,
    {
        Self::spawn_with_update_wakeup(
            generation,
            document,
            script_limits,
            snapshot_limits,
            dispatch,
            || {},
        )
    }

    /// Creates a page runtime and calls `on_update_ready` when a changed snapshot, dispatch
    /// diagnostic or requested dispatch result first occupies the bounded notification slot, or
    /// when capacity becomes available for a task whose prior submission was rejected by queue
    /// pressure or lock contention.
    ///
    /// The callback runs on the worker thread, must return promptly, and should only signal the
    /// worker-owning thread. Snapshot and diagnostic notifications coalesce in the one-slot
    /// mailbox. Capacity retry wakes coalesce separately until a consumer calls
    /// [`Self::take_updates`], or drains both update channels with [`Self::take_snapshot`] and
    /// [`Self::take_dispatch_results`]. Dispatch diagnostics remain available through
    /// [`Self::dispatch_diagnostics`]. A
    /// capacity-only wake has no snapshot and does not satisfy [`Self::wait_for_snapshot`]. A
    /// panic retires the worker like a panic in `dispatch`.
    pub fn spawn_with_update_wakeup<DispatchOutcome>(
        generation: NavigationGeneration,
        document: Document,
        script_limits: ScriptLimits,
        snapshot_limits: DocumentSnapshotLimits,
        dispatch: impl FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome + Send + 'static,
        on_update_ready: impl FnMut() + Send + 'static,
    ) -> Result<Self, PageWorkerSpawnError>
    where
        DispatchOutcome: Into<PageTaskDispatchOutcome> + Send + 'static,
    {
        Self::spawn_with_wakeup(
            generation,
            document,
            script_limits,
            snapshot_limits,
            dispatch,
            PageWorkerWakePolicy {
                diagnostics: true,
                dispatch_results: true,
                capacity: true,
            },
            on_update_ready,
        )
    }

    /// Publishes the navigation owner's resolved fragment target for the next page task.
    ///
    /// The worker validates the element against its active document immediately before running
    /// each task. An invalid or disconnected target is treated as no target. Passing `None`
    /// clears the current target.
    pub fn set_document_target(&self, target: Option<NodeId>) {
        self.ingress
            .document_target
            .store(encode_document_target(target), Ordering::Release);
    }

    /// Returns the latest fragment target published by the navigation owner.
    ///
    /// The worker applies this value at its next task boundary.
    #[must_use]
    pub fn requested_document_target(&self) -> Option<NodeId> {
        decode_document_target(self.ingress.document_target.load(Ordering::Acquire))
    }

    /// Publishes the latest owner-resolved focused element for the worker's document.
    ///
    /// A changed target advances the owner focus revision and wakes a worker waiting on a script
    /// focus request.
    pub fn set_document_focus_target(&self, focus_target: Option<NodeId>) {
        self.ingress.set_focus_target(focus_target);
    }

    /// Returns the latest focused element requested by the document owner.
    #[must_use]
    pub fn requested_document_focus_target(&self) -> Option<NodeId> {
        self.ingress.focus_owner_state().0
    }

    /// Publishes the latest owner-resolved focused element eligible for visible focus indication.
    ///
    /// A changed target advances the owner focus revision and wakes a worker waiting on a script
    /// focus request.
    pub fn set_document_focus_visible_target(&self, focus_visible_target: Option<NodeId>) {
        self.ingress.set_focus_visible_target(focus_visible_target);
    }

    /// Returns the latest visible focus element requested by the document owner.
    #[must_use]
    pub fn requested_document_focus_visible_target(&self) -> Option<NodeId> {
        self.ingress.focus_owner_state().1
    }

    /// Publishes owner-resolved focus with the revision that supersedes provisional script focus.
    pub fn set_document_focus_owner_state(
        &self,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) {
        self.ingress.set_focus_owner_state(
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        );
    }

    /// Acknowledges the latest script focus request with the owner-accepted focus state.
    ///
    /// Returns `false` when the request is stale, its owner revision is outdated, or another
    /// acknowledgement is already pending.
    pub fn acknowledge_focus_request(
        &self,
        request: ScriptFocusRequest,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> bool {
        self.ingress.acknowledge_focus_request(
            request,
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        )
    }

    /// Publishes the latest owner-resolved hovered element for the worker's document.
    pub fn set_document_hover_target(&self, hover_target: Option<NodeId>) {
        self.ingress
            .document_hover_target
            .store(encode_document_target(hover_target), Ordering::Release);
    }

    /// Returns the latest hovered element requested by the document owner.
    #[must_use]
    pub fn requested_document_hover_target(&self) -> Option<NodeId> {
        decode_document_target(self.ingress.document_hover_target.load(Ordering::Acquire))
    }

    /// Publishes the latest owner-resolved active element for the worker's document.
    pub fn set_document_active_target(&self, active_target: Option<NodeId>) {
        self.ingress
            .document_active_target
            .store(encode_document_target(active_target), Ordering::Release);
    }

    /// Returns the latest active element requested by the document owner.
    #[must_use]
    pub fn requested_document_active_target(&self) -> Option<NodeId> {
        decode_document_target(self.ingress.document_active_target.load(Ordering::Acquire))
    }

    /// Enables trusted-fixture pointer and keyboard form-submit defaults for this page.
    pub fn set_form_submission_defaults_enabled(&self, enabled: bool) {
        self.ingress
            .form_submission_defaults_enabled
            .store(enabled, Ordering::Release);
    }

    fn spawn_with_wakeup<DispatchOutcome>(
        generation: NavigationGeneration,
        document: Document,
        script_limits: ScriptLimits,
        snapshot_limits: DocumentSnapshotLimits,
        dispatch: impl FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome + Send + 'static,
        wake_policy: PageWorkerWakePolicy,
        on_update_ready: impl FnMut() + Send + 'static,
    ) -> Result<Self, PageWorkerSpawnError>
    where
        DispatchOutcome: Into<PageTaskDispatchOutcome> + Send + 'static,
    {
        let (startup_sender, startup_receiver) = mpsc::sync_channel(1);
        let (notification_sender, snapshot_notifications) = mpsc::sync_channel(1);
        let (dispatch_result_sender, dispatch_results) =
            mpsc::sync_channel(PAGE_WORKER_DISPATCH_RESULT_CAPACITY);
        let (form_submission_sender, form_submissions) =
            mpsc::sync_channel(PAGE_WORKER_FORM_SUBMISSION_CAPACITY);
        let ingress = Arc::new(PageWorkerIngress::new(generation));
        let worker_ingress = Arc::clone(&ingress);
        let snapshots = LatestDocumentSnapshot::with_initial_revision(
            generation,
            snapshot_limits,
            Some(document.mutation_revision()),
        );
        let worker_snapshots = snapshots.clone();
        let dispatch_diagnostics = PageDispatchDiagnosticsHandle::default();
        let worker_dispatch_diagnostics = dispatch_diagnostics.clone();
        let stop_requested = Arc::new(AtomicBool::new(false));
        let worker_stop_requested = Arc::clone(&stop_requested);
        let exit_state = Arc::new(Mutex::new(None));
        let worker_exit_state = Arc::clone(&exit_state);

        let join = thread::Builder::new()
            .name("acro-page-worker".into())
            .stack_size(PAGE_WORKER_STACK_SIZE_BYTES)
            .spawn(move || {
                worker_ingress.worker_thread.get_or_init(thread::current);
                let mut runner = match PageTaskRunner::new_with_dispatch_diagnostics(
                    generation,
                    document,
                    script_limits,
                    worker_dispatch_diagnostics,
                ) {
                    Ok(runner) => runner,
                    Err(error) => {
                        let _ = startup_sender.send(Err(error));
                        return PageWorkerExit::Shutdown {
                            discarded_queued_tasks: 0,
                            discarded_active_task: false,
                        };
                    }
                };
                let select_event_ingress = Arc::clone(&worker_ingress);
                runner.set_select_event_sink(move |task| {
                    let mut state = select_event_ingress
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    !state.stopped && enqueue_select_event(&mut state, task)
                });
                if startup_sender.send(Ok(())).is_err() {
                    return PageWorkerExit::Shutdown {
                        discarded_queued_tasks: 0,
                        discarded_active_task: false,
                    };
                }

                let exit = run_worker(
                    runner,
                    generation,
                    worker_ingress,
                    worker_snapshots,
                    PageWorkerChannels {
                        notifications: notification_sender,
                        dispatch_results: dispatch_result_sender,
                        form_submissions: form_submission_sender,
                    },
                    worker_stop_requested,
                    PageWorkerCallbacks {
                        dispatch,
                        update_ready: on_update_ready,
                        notify_diagnostics: wake_policy.diagnostics,
                        notify_dispatch_results: wake_policy.dispatch_results,
                        notify_capacity: wake_policy.capacity,
                    },
                );
                *worker_exit_state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(exit);
                exit
            })
            .map_err(PageWorkerSpawnError::Thread)?;

        match startup_receiver.recv() {
            Ok(Ok(())) => Ok(Self {
                generation,
                ingress,
                snapshots,
                snapshot_notifications,
                dispatch_results,
                form_submissions,
                dispatch_diagnostics,
                stop_requested,
                exit_state,
                join: Some(join),
            }),
            Ok(Err(error)) => {
                let _ = join.join();
                Err(PageWorkerSpawnError::Runner(error))
            }
            Err(_) => {
                let _ = join.join();
                Err(PageWorkerSpawnError::StartupChannelClosed)
            }
        }
    }

    /// Creates a page runtime and calls `on_snapshot_ready` only when a changed snapshot first
    /// occupies the bounded notification slot. Dispatch diagnostics and requested dispatch
    /// results remain available through their take methods but do not invoke this callback.
    pub fn spawn_with_snapshot_wakeup<DispatchOutcome>(
        generation: NavigationGeneration,
        document: Document,
        script_limits: ScriptLimits,
        snapshot_limits: DocumentSnapshotLimits,
        dispatch: impl FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome + Send + 'static,
        on_snapshot_ready: impl FnMut() + Send + 'static,
    ) -> Result<Self, PageWorkerSpawnError>
    where
        DispatchOutcome: Into<PageTaskDispatchOutcome> + Send + 'static,
    {
        Self::spawn_with_wakeup(
            generation,
            document,
            script_limits,
            snapshot_limits,
            dispatch,
            PageWorkerWakePolicy {
                diagnostics: false,
                dispatch_results: false,
                capacity: false,
            },
            on_snapshot_ready,
        )
    }

    /// Returns fixed-size, saturating counts of script dispatch errors for this page generation.
    #[must_use]
    pub fn dispatch_diagnostics(&self) -> PageDispatchDiagnostics {
        self.dispatch_diagnostics.snapshot()
    }

    /// Attempts to enqueue one task without blocking the caller.
    ///
    /// With [`Self::spawn_with_update_wakeup`], queue-full and lock-contention failures request a
    /// coalesced owner wake once ingress capacity is available. [`Self::spawn`] uses a no-op wake
    /// callback, and [`Self::spawn_with_snapshot_wakeup`] remains snapshot-only; their owners must
    /// arrange another retry path for retained tasks.
    pub fn submit(&self, task: BrowserTask) -> PageWorkerSubmitOutcome {
        if task.event().is_internal() {
            return PageWorkerSubmitOutcome::UnsupportedInternalTask;
        }
        if task.generation() != self.generation {
            return PageWorkerSubmitOutcome::StaleGeneration;
        }
        let mut state = match self.ingress.state.try_lock() {
            Ok(state) => state,
            Err(TryLockError::WouldBlock) => {
                self.ingress.request_capacity_retry();
                return PageWorkerSubmitOutcome::Contended;
            }
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
        };
        if state.stopped || self.stop_requested.load(Ordering::Acquire) {
            return PageWorkerSubmitOutcome::WorkerStopped;
        }
        promote_pending_select_events(&mut state, self.generation);
        let outcome = state.queue.push(task);
        drop(state);
        match outcome {
            BrowserTaskPushOutcome::Queued => {
                self.ingress.wake_worker();
                PageWorkerSubmitOutcome::Queued
            }
            BrowserTaskPushOutcome::CoalescedPointerMove => {
                self.ingress.wake_worker();
                PageWorkerSubmitOutcome::CoalescedPointerMove
            }
            BrowserTaskPushOutcome::CoalescedTextInputSelection => {
                self.ingress.wake_worker();
                PageWorkerSubmitOutcome::CoalescedTextInputSelection
            }
            BrowserTaskPushOutcome::CoalescedTextareaScroll => {
                self.ingress.wake_worker();
                PageWorkerSubmitOutcome::CoalescedTextareaScroll
            }
            BrowserTaskPushOutcome::QueueFull => {
                self.ingress.request_capacity_retry();
                PageWorkerSubmitOutcome::QueueFull
            }
            BrowserTaskPushOutcome::StaleGeneration => PageWorkerSubmitOutcome::StaleGeneration,
            BrowserTaskPushOutcome::InvalidPointerPosition => {
                PageWorkerSubmitOutcome::InvalidPointerPosition
            }
            BrowserTaskPushOutcome::EmptyTextInput => PageWorkerSubmitOutcome::EmptyTextInput,
            BrowserTaskPushOutcome::InvalidTextInputChunk => {
                PageWorkerSubmitOutcome::InvalidTextInputChunk
            }
            BrowserTaskPushOutcome::TextInputValueTooLarge => {
                PageWorkerSubmitOutcome::InvalidTextInputChunk
            }
            BrowserTaskPushOutcome::InvalidTextareaScroll => {
                PageWorkerSubmitOutcome::InvalidTextareaScroll
            }
        }
    }

    /// Removes a ready snapshot without waiting.
    ///
    /// This also drains the shared worker-update notification and acknowledges one capacity-only
    /// retry wake. Because the notification covers both snapshots and dispatch results, call
    /// [`Self::take_dispatch_results`] after each update wake as well. Prefer [`Self::take_updates`]
    /// to drain both channels together. A diagnostic-only or capacity-only update returns
    /// [`DocumentSnapshotTakeOutcome::Empty`]; read [`Self::dispatch_diagnostics`] to observe a
    /// diagnostic-only update.
    pub fn take_snapshot(
        &self,
        current_generation: NavigationGeneration,
    ) -> DocumentSnapshotTakeOutcome {
        self.acknowledge_update_notification();
        self.snapshots.take(current_generation)
    }

    /// Drains the data covered by one coalesced worker update wake.
    ///
    /// The snapshot mailbox retains only its newest revision, while the callback receives every
    /// currently queued dispatch result. Draining results wakes a worker waiting for result
    /// capacity. Use this after the update callback when the worker can publish both kinds of
    /// data, so acknowledging the shared notification cannot strand either mailbox.
    pub fn take_updates(
        &self,
        current_generation: NavigationGeneration,
        on_result: impl FnMut(PageWorkerDispatchResult),
    ) -> DocumentSnapshotTakeOutcome {
        self.acknowledge_update_notification();
        self.drain_dispatch_results(on_result);
        self.snapshots.take(current_generation)
    }

    /// Delivers every currently queued task dispatch result to `on_result` without blocking.
    ///
    /// Call this from the owner thread after the update wake callback. Results use bounded
    /// storage, and the worker applies backpressure if that storage fills. Draining results wakes
    /// a worker waiting for capacity. This acknowledges the shared update notification, so also
    /// call [`Self::take_snapshot`] after each update wake. Prefer [`Self::take_updates`] to drain
    /// both channels together.
    pub fn take_dispatch_results(&self, mut on_result: impl FnMut(PageWorkerDispatchResult)) {
        self.acknowledge_update_notification();
        self.drain_dispatch_results(&mut on_result);
    }

    /// Delivers every currently queued form submission default without blocking.
    ///
    /// Call this after [`Self::take_updates`] on each worker update wake. The worker applies
    /// backpressure while this bounded result channel is full.
    pub fn take_form_submissions(&self, mut on_submission: impl FnMut(PageWorkerFormSubmission)) {
        while let Ok(submission) = self.form_submissions.try_recv() {
            self.ingress.wake_worker();
            on_submission(submission);
        }
    }

    fn acknowledge_update_notification(&self) {
        let _ = self.snapshot_notifications.try_recv();
        self.ingress
            .retry_notification_pending
            .store(false, Ordering::Release);
    }

    fn drain_dispatch_results(&self, mut on_result: impl FnMut(PageWorkerDispatchResult)) {
        while let Ok(result) = self.dispatch_results.try_recv() {
            self.ingress.wake_worker();
            on_result(result);
        }
    }

    /// Waits up to `timeout` for a snapshot and returns the latest pending revision.
    ///
    /// Diagnostic-only updates and dispatch-result-only updates do not satisfy this snapshot
    /// wait. Owners that request dispatch results should drain both channels with
    /// [`Self::take_updates`] from their update callback.
    pub fn wait_for_snapshot(
        &self,
        current_generation: NavigationGeneration,
        timeout: Duration,
    ) -> PageWorkerSnapshotWaitOutcome {
        let started = Instant::now();
        loop {
            match self.take_snapshot(current_generation) {
                DocumentSnapshotTakeOutcome::Snapshot(snapshot) => {
                    return PageWorkerSnapshotWaitOutcome::Snapshot(snapshot);
                }
                DocumentSnapshotTakeOutcome::StaleGeneration { discarded_pending } => {
                    return PageWorkerSnapshotWaitOutcome::StaleGeneration { discarded_pending };
                }
                DocumentSnapshotTakeOutcome::Retired => {
                    return PageWorkerSnapshotWaitOutcome::Retired;
                }
                DocumentSnapshotTakeOutcome::Empty => {}
            }

            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return PageWorkerSnapshotWaitOutcome::TimedOut;
            }
            match self.snapshot_notifications.recv_timeout(remaining) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => {
                    return PageWorkerSnapshotWaitOutcome::TimedOut;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return match self.take_snapshot(current_generation) {
                        DocumentSnapshotTakeOutcome::Snapshot(snapshot) => {
                            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot)
                        }
                        DocumentSnapshotTakeOutcome::StaleGeneration { discarded_pending } => {
                            PageWorkerSnapshotWaitOutcome::StaleGeneration { discarded_pending }
                        }
                        DocumentSnapshotTakeOutcome::Retired => {
                            PageWorkerSnapshotWaitOutcome::Retired
                        }
                        DocumentSnapshotTakeOutcome::Empty => {
                            PageWorkerSnapshotWaitOutcome::WorkerStopped
                        }
                    };
                }
            }
        }
    }

    /// Requests worker shutdown without waiting for the current host callback or job slice.
    pub fn request_shutdown(&self) {
        let mut state = self
            .ingress
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.stopped = true;
        self.stop_requested.store(true, Ordering::Release);
        self.ingress.wake_worker();
    }

    /// Requests shutdown when a navigation begins using a different page generation.
    pub fn retire_for_generation(&self, current_generation: NavigationGeneration) -> bool {
        if current_generation == self.generation {
            return false;
        }
        self.request_shutdown();
        true
    }

    /// Returns the worker's exit reason after it has stopped, if available.
    #[must_use]
    pub fn exit_reason(&self) -> Option<PageWorkerExit> {
        *self
            .exit_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Requests shutdown and blocks until the dedicated runtime thread exits.
    pub fn shutdown(mut self) -> Result<PageWorkerExit, PageWorkerPanicked> {
        self.request_shutdown();
        self.join_worker()
    }

    fn join_worker(&mut self) -> Result<PageWorkerExit, PageWorkerPanicked> {
        let Some(join) = self.join.take() else {
            return self.exit_reason().ok_or(PageWorkerPanicked);
        };
        join.join().map_err(|_| PageWorkerPanicked)
    }
}

fn encode_document_target(target: Option<NodeId>) -> u32 {
    target.map_or(0, |target| {
        u32::try_from(target.index() + 1).expect("NodeId encoding fits in u32")
    })
}

fn decode_document_target(encoded: u32) -> Option<NodeId> {
    let index = usize::try_from(encoded.checked_sub(1)?).ok()?;
    NodeId::from_index(index)
}

impl Drop for PageWorker {
    fn drop(&mut self) {
        self.request_shutdown();
        // Dropping a page on the UI owner must not block while the worker finishes a task.
        self.join.take();
    }
}

fn run_worker<Dispatch, DispatchOutcome, Wake>(
    mut runner: PageTaskRunner,
    generation: NavigationGeneration,
    ingress: Arc<PageWorkerIngress>,
    snapshots: LatestDocumentSnapshot,
    channels: PageWorkerChannels,
    stop_requested: Arc<AtomicBool>,
    mut callbacks: PageWorkerCallbacks<Dispatch, Wake>,
) -> PageWorkerExit
where
    Dispatch: FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome,
    DispatchOutcome: Into<PageTaskDispatchOutcome>,
    Wake: FnMut(),
{
    let exit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_worker_loop(
            &mut runner,
            generation,
            &ingress,
            snapshots,
            &channels,
            &stop_requested,
            &mut callbacks,
        )
    }))
    .unwrap_or(PageWorkerExit::WorkerPanicked {
        discarded_queued_tasks: 0,
    });
    finish_worker(&ingress, exit)
}

fn run_worker_loop<Dispatch, DispatchOutcome, Wake>(
    runner: &mut PageTaskRunner,
    generation: NavigationGeneration,
    ingress: &PageWorkerIngress,
    snapshots: LatestDocumentSnapshot,
    channels: &PageWorkerChannels,
    stop_requested: &AtomicBool,
    callbacks: &mut PageWorkerCallbacks<Dispatch, Wake>,
) -> PageWorkerExit
where
    Dispatch: FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome,
    DispatchOutcome: Into<PageTaskDispatchOutcome>,
    Wake: FnMut(),
{
    loop {
        let task = loop {
            let mut state = ingress
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.stopped || stop_requested.load(Ordering::Acquire) {
                return PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: false,
                };
            }
            match state.queue.pop(generation) {
                BrowserTaskPopOutcome::Task(task) => {
                    promote_pending_select_events(&mut state, generation);
                    drop(state);
                    notify_capacity_available(ingress, callbacks);
                    break task;
                }
                BrowserTaskPopOutcome::Empty => {
                    drop(state);
                    notify_capacity_available(ingress, callbacks);
                    if stop_requested.load(Ordering::Acquire) {
                        continue;
                    }
                    if let Some(task) = runner.due_timeout_task() {
                        break task;
                    }
                    match runner.next_timeout_delay() {
                        Some(delay) if delay.is_zero() => continue,
                        Some(delay) => thread::park_timeout(delay),
                        None => thread::park(),
                    }
                }
                BrowserTaskPopOutcome::StaleGeneration { .. } => {
                    return PageWorkerExit::QueueRetired {
                        discarded_queued_tasks: 0,
                    };
                }
            }
        };

        if stop_requested.load(Ordering::Acquire) {
            return PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: true,
            };
        }

        let enqueue_outcome = runner.enqueue(task);
        if !matches!(enqueue_outcome, PageTaskEnqueueOutcome::Queued(_)) {
            return PageWorkerExit::TaskRejected {
                task,
                outcome: enqueue_outcome,
                discarded_queued_tasks: 0,
            };
        }

        runner.set_document_target(decode_document_target(
            ingress.document_target.load(Ordering::Acquire),
        ));
        let (focus_target, focus_visible_target, owner_focus_revision) =
            ingress.focus_owner_state();
        runner.set_document_focus_owner_state(
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        );
        runner.set_document_hover_target(decode_document_target(
            ingress.document_hover_target.load(Ordering::Acquire),
        ));
        runner.set_document_active_target(decode_document_target(
            ingress.document_active_target.load(Ordering::Acquire),
        ));
        runner.set_form_submission_defaults_enabled(
            ingress
                .form_submission_defaults_enabled
                .load(Ordering::Acquire),
        );

        let mut dispatch_task = true;
        let mut dispatched_outcome = None;
        loop {
            if stop_requested.load(Ordering::Acquire) {
                return PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: true,
                };
            }

            let outcome = if dispatch_task {
                dispatch_task = false;
                runner.run_next(generation, |task, runtime| {
                    let outcome = (callbacks.dispatch)(task, runtime).into();
                    dispatched_outcome = Some(outcome);
                    outcome
                })
            } else {
                runner.run_next(generation, |_, _| -> DispatchOutcome {
                    unreachable!("checkpoint resumed without dispatch")
                })
            };
            if !publish_pending_form_submissions(
                runner,
                task,
                &channels.form_submissions,
                &channels.notifications,
                stop_requested,
                &mut callbacks.update_ready,
            ) {
                return PageWorkerExit::Shutdown {
                    discarded_queued_tasks: 0,
                    discarded_active_task: true,
                };
            }
            let diagnostics_changed =
                runner.take_dispatch_diagnostics_dirty() && callbacks.notify_diagnostics;

            match outcome {
                PageTaskRunOutcome::MicrotasksPending { .. } => {
                    notify_update(
                        &channels.notifications,
                        &mut callbacks.update_ready,
                        diagnostics_changed,
                    );
                    continue;
                }
                PageTaskRunOutcome::CheckpointComplete { .. } => {
                    if stop_requested.load(Ordering::Acquire) {
                        return PageWorkerExit::Shutdown {
                            discarded_queued_tasks: 0,
                            discarded_active_task: true,
                        };
                    }
                    let focus_request = runner.take_focus_request();
                    let focus_request = if callbacks.notify_dispatch_results {
                        focus_request
                    } else {
                        if let Some(request) = focus_request {
                            let (focus_target, focus_visible_target, owner_focus_revision) =
                                ingress.focus_owner_state();
                            runner.acknowledge_focus_request(
                                request,
                                focus_target,
                                focus_visible_target,
                                owner_focus_revision,
                            );
                        }
                        None
                    };
                    let dispatch_outcome = dispatched_outcome.unwrap_or_default();
                    if focus_request.is_none()
                        && !publish_dispatch_result(
                            PageWorkerDispatchResult {
                                task,
                                outcome: dispatch_outcome,
                                focus_request: None,
                            },
                            &channels.dispatch_results,
                            &channels.notifications,
                            stop_requested,
                            callbacks.notify_dispatch_results,
                            &mut callbacks.update_ready,
                        )
                    {
                        return PageWorkerExit::Shutdown {
                            discarded_queued_tasks: 0,
                            discarded_active_task: true,
                        };
                    }
                    let mut update_ready = diagnostics_changed;
                    let capture = runner.capture_document_snapshot(&snapshots);
                    match capture {
                        DocumentSnapshotCaptureOutcome::Published { .. }
                        | DocumentSnapshotCaptureOutcome::ReplacedPending { .. } => {
                            update_ready = true;
                        }
                        DocumentSnapshotCaptureOutcome::Unchanged { .. } => {}
                        outcome => {
                            if focus_request.is_some()
                                && !publish_dispatch_result(
                                    PageWorkerDispatchResult {
                                        task,
                                        outcome: dispatch_outcome,
                                        focus_request: None,
                                    },
                                    &channels.dispatch_results,
                                    &channels.notifications,
                                    stop_requested,
                                    callbacks.notify_dispatch_results,
                                    &mut callbacks.update_ready,
                                )
                            {
                                return PageWorkerExit::Shutdown {
                                    discarded_queued_tasks: 0,
                                    discarded_active_task: true,
                                };
                            }
                            notify_update(
                                &channels.notifications,
                                &mut callbacks.update_ready,
                                update_ready,
                            );
                            return PageWorkerExit::SnapshotRejected {
                                task,
                                outcome,
                                discarded_queued_tasks: 0,
                            };
                        }
                    }
                    if let Some(request) = focus_request {
                        ingress.publish_focus_request(request);
                        if !publish_dispatch_result(
                            PageWorkerDispatchResult {
                                task,
                                outcome: dispatch_outcome,
                                focus_request: Some(request),
                            },
                            &channels.dispatch_results,
                            &channels.notifications,
                            stop_requested,
                            false,
                            &mut callbacks.update_ready,
                        ) {
                            ingress.clear_focus_request(request);
                            return PageWorkerExit::Shutdown {
                                discarded_queued_tasks: 0,
                                discarded_active_task: true,
                            };
                        }
                        update_ready = true;
                    }
                    notify_update(
                        &channels.notifications,
                        &mut callbacks.update_ready,
                        update_ready,
                    );
                    if let Some(request) = focus_request {
                        if !wait_for_focus_resolution(runner, ingress, request, stop_requested) {
                            return PageWorkerExit::Shutdown {
                                discarded_queued_tasks: 0,
                                discarded_active_task: true,
                            };
                        }
                    }
                    break;
                }
                PageTaskRunOutcome::RuntimeRetired {
                    task,
                    reason,
                    jobs_attempted,
                    discarded_tasks,
                    document_preserved,
                } => {
                    let focus_request = runner.take_focus_request();
                    let focus_request = if callbacks.notify_dispatch_results {
                        focus_request
                    } else {
                        if let Some(request) = focus_request {
                            let (focus_target, focus_visible_target, owner_focus_revision) =
                                ingress.focus_owner_state();
                            runner.acknowledge_focus_request(
                                request,
                                focus_target,
                                focus_visible_target,
                                owner_focus_revision,
                            );
                        }
                        None
                    };
                    let dispatch_outcome = dispatched_outcome.unwrap_or_default();
                    let mut update_ready = diagnostics_changed;
                    let snapshot_capture = runner.capture_document_snapshot(&snapshots);
                    if matches!(
                        snapshot_capture,
                        DocumentSnapshotCaptureOutcome::Published { .. }
                            | DocumentSnapshotCaptureOutcome::ReplacedPending { .. }
                    ) {
                        update_ready = true;
                    }
                    if !publish_dispatch_result(
                        PageWorkerDispatchResult {
                            task,
                            outcome: dispatch_outcome,
                            focus_request,
                        },
                        &channels.dispatch_results,
                        &channels.notifications,
                        stop_requested,
                        callbacks.notify_dispatch_results || focus_request.is_some(),
                        &mut callbacks.update_ready,
                    ) {
                        return PageWorkerExit::Shutdown {
                            discarded_queued_tasks: 0,
                            discarded_active_task: true,
                        };
                    }
                    update_ready |= focus_request.is_some();
                    notify_update(
                        &channels.notifications,
                        &mut callbacks.update_ready,
                        update_ready,
                    );
                    return PageWorkerExit::RuntimeRetired {
                        task,
                        reason,
                        jobs_attempted,
                        discarded_queued_tasks: discarded_tasks,
                        document_preserved,
                        snapshot_capture,
                    };
                }
                PageTaskRunOutcome::StaleGeneration {
                    discarded_tasks, ..
                } => {
                    notify_update(
                        &channels.notifications,
                        &mut callbacks.update_ready,
                        diagnostics_changed,
                    );
                    return PageWorkerExit::RunnerUnavailable {
                        task,
                        discarded_queued_tasks: discarded_tasks,
                    };
                }
                PageTaskRunOutcome::Idle | PageTaskRunOutcome::Retired => {
                    notify_update(
                        &channels.notifications,
                        &mut callbacks.update_ready,
                        diagnostics_changed,
                    );
                    return PageWorkerExit::RunnerUnavailable {
                        task,
                        discarded_queued_tasks: 0,
                    };
                }
            }
        }
    }
}

fn wait_for_focus_resolution(
    runner: &mut PageTaskRunner,
    ingress: &PageWorkerIngress,
    request: ScriptFocusRequest,
    stop_requested: &AtomicBool,
) -> bool {
    loop {
        if stop_requested.load(Ordering::Acquire) {
            ingress.clear_focus_request(request);
            return false;
        }
        let (focus_target, focus_visible_target, owner_focus_revision) =
            ingress.focus_owner_state();
        runner.set_document_focus_owner_state(
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        );
        if let Some(acknowledgement) = ingress.take_focus_acknowledgement(request) {
            if runner.acknowledge_focus_request(
                acknowledgement.request,
                acknowledgement.focus_target,
                acknowledgement.focus_visible_target,
                acknowledgement.owner_focus_revision,
            ) {
                let (focus_target, focus_visible_target, owner_focus_revision) =
                    ingress.focus_owner_state();
                runner.set_document_focus_owner_state(
                    focus_target,
                    focus_visible_target,
                    owner_focus_revision,
                );
                return true;
            }
        }
        if owner_focus_revision != request.owner_focus_revision {
            ingress.clear_focus_request(request);
            return true;
        }
        thread::park();
    }
}

fn publish_dispatch_result<Wake: FnMut()>(
    result: PageWorkerDispatchResult,
    dispatch_results: &SyncSender<PageWorkerDispatchResult>,
    notifications: &SyncSender<()>,
    stop_requested: &AtomicBool,
    notify_result: bool,
    on_update_ready: &mut Wake,
) -> bool {
    if result.task.dispatch_result_id().is_none() && result.focus_request.is_none() {
        return true;
    }
    loop {
        match dispatch_results.try_send(result) {
            Ok(()) => {
                if notify_result {
                    notify_update(notifications, on_update_ready, true);
                }
                return true;
            }
            Err(mpsc::TrySendError::Full(_)) if !stop_requested.load(Ordering::Acquire) => {
                thread::park();
            }
            Err(mpsc::TrySendError::Full(_) | mpsc::TrySendError::Disconnected(_)) => {
                return false;
            }
        }
    }
}

fn publish_pending_form_submissions<Wake: FnMut()>(
    runner: &mut PageTaskRunner,
    task: BrowserTask,
    form_submissions: &SyncSender<PageWorkerFormSubmission>,
    notifications: &SyncSender<()>,
    stop_requested: &AtomicBool,
    on_update_ready: &mut Wake,
) -> bool {
    let mut publish_failed = false;
    runner.drain_pending_form_submissions(|request| {
        let submission = PageWorkerFormSubmission {
            task,
            form: request.form,
            submitter: request.submitter,
        };
        loop {
            match form_submissions.try_send(submission) {
                Ok(()) => {
                    notify_update(notifications, on_update_ready, true);
                    return true;
                }
                Err(mpsc::TrySendError::Full(_)) if !stop_requested.load(Ordering::Acquire) => {
                    thread::park();
                }
                Err(mpsc::TrySendError::Full(_) | mpsc::TrySendError::Disconnected(_)) => {
                    publish_failed = true;
                    return false;
                }
            }
        }
    });
    !publish_failed
}

fn notify_update<Wake: FnMut()>(
    notifications: &SyncSender<()>,
    on_update_ready: &mut Wake,
    update_ready: bool,
) {
    if update_ready && notifications.try_send(()).is_ok() {
        on_update_ready();
    }
}

fn notify_capacity_available<Dispatch, Wake: FnMut()>(
    ingress: &PageWorkerIngress,
    callbacks: &mut PageWorkerCallbacks<Dispatch, Wake>,
) {
    if !callbacks.notify_capacity
        || !ingress.retry_requested.swap(false, Ordering::AcqRel)
        || ingress
            .retry_notification_pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return;
    }
    (callbacks.update_ready)();
}

fn finish_worker(ingress: &PageWorkerIngress, mut exit: PageWorkerExit) -> PageWorkerExit {
    let mut state = ingress
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.stopped = true;
    let discarded_queued_tasks = state.queue.retire() + state.pending_select_events.retire();
    match &mut exit {
        PageWorkerExit::Shutdown {
            discarded_queued_tasks: discarded,
            ..
        }
        | PageWorkerExit::RuntimeRetired {
            discarded_queued_tasks: discarded,
            ..
        }
        | PageWorkerExit::TaskRejected {
            discarded_queued_tasks: discarded,
            ..
        }
        | PageWorkerExit::SnapshotRejected {
            discarded_queued_tasks: discarded,
            ..
        }
        | PageWorkerExit::RunnerUnavailable {
            discarded_queued_tasks: discarded,
            ..
        }
        | PageWorkerExit::QueueRetired {
            discarded_queued_tasks: discarded,
        }
        | PageWorkerExit::WorkerPanicked {
            discarded_queued_tasks: discarded,
        } => *discarded += discarded_queued_tasks,
    }
    exit
}

#[cfg(test)]
#[allow(clippy::unused_unit)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    use acro_dom::{Attribute, Document, NodeKind};
    use acro_foundation::NodeId;
    use acro_geometry::Point;
    use acro_script::{ScriptError, ScriptKey, ScriptLimits, ScriptRuntime, ScriptValue};

    use crate::{
        BrowserKey, BrowserTask, BrowserTaskEvent, DocumentSnapshotCaptureOutcome,
        DocumentSnapshotLimits, NavigationController, PageDispatchDiagnostics,
        PageTaskDispatchOutcome,
    };

    use super::{
        PAGE_WORKER_DISPATCH_RESULT_CAPACITY, PAGE_WORKER_QUEUE_CAPACITY, PageWorker,
        PageWorkerExit, PageWorkerSnapshotWaitOutcome, PageWorkerSubmitOutcome,
        PageWorkerWakePolicy,
    };

    fn generation() -> crate::NavigationGeneration {
        NavigationController::new("fixture://worker/one").current_generation()
    }

    fn click(generation: crate::NavigationGeneration, index: usize) -> BrowserTask {
        BrowserTask::new(
            generation,
            BrowserTaskEvent::Click {
                target: NodeId::from_index(index).expect("test node ID fits"),
            },
        )
    }

    fn status_document() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let status = document
            .create_element("p", vec![Attribute::new("id", "status")])
            .expect("status element fits the document");
        let text = document
            .create_text("Ready")
            .expect("status text fits the document");
        document
            .append_child(document.root(), status)
            .expect("status is detached");
        document
            .append_child(status, text)
            .expect("status text is detached");
        (document, status, text)
    }

    fn pointer_move(generation: crate::NavigationGeneration, x: f32, y: f32) -> BrowserTask {
        BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerMove {
                target: NodeId::from_index(2).expect("test node ID fits"),
                client_position: Point::new(x, y),
                primary_button_pressed: false,
            },
        )
    }

    fn submit_click_after_transient_contention(
        worker: &PageWorker,
        generation: crate::NavigationGeneration,
    ) -> PageWorkerSubmitOutcome {
        submit_after_transient_contention(worker, click(generation, 1))
    }

    fn submit_after_transient_contention(
        worker: &PageWorker,
        task: BrowserTask,
    ) -> PageWorkerSubmitOutcome {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let outcome = worker.submit(task);
            if outcome != PageWorkerSubmitOutcome::Contended
                || std::time::Instant::now() >= deadline
            {
                return outcome;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn wait_for_diagnostic_update_without_snapshot(
        worker: &PageWorker,
        generation: crate::NavigationGeneration,
        wake_receiver: &mpsc::Receiver<()>,
        expected: PageDispatchDiagnostics,
    ) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "the worker publishes diagnostics");
            wake_receiver
                .recv_timeout(remaining)
                .expect("a diagnostic update wakes the owner");
            assert!(matches!(
                worker.take_snapshot(generation),
                crate::DocumentSnapshotTakeOutcome::Empty
            ));
            if worker.dispatch_diagnostics() == expected {
                break;
            }
        }
    }

    fn wait_for_requested_dispatch_result(
        worker: &PageWorker,
        wake_receiver: &mpsc::Receiver<()>,
        expected_id: u64,
    ) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(
                !remaining.is_zero(),
                "the worker publishes the requested dispatch result"
            );
            wake_receiver
                .recv_timeout(remaining)
                .expect("the requested dispatch result wakes the owner");
            let mut received = false;
            worker.take_dispatch_results(|result| {
                assert_eq!(result.task.dispatch_result_id(), Some(expected_id));
                received = true;
            });
            if received {
                return;
            }
        }
    }

    #[test]
    fn worker_publishes_form_submission_with_task_and_generation_bound_nodes() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><form id='form'><input name='q' value='ready'><button id='submit' type='submit'>Go</button></form></body></html>",
        )
        .expect("trusted fixture parses");
        let find_by_id = |wanted: &str| {
            document.node_ids().find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == wanted))
            })
        };
        let form = find_by_id("form").expect("form has a stable node ID");
        let submitter = find_by_id("submit").expect("submitter has a stable node ID");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('form').addEventListener('submit', event => { if (!event.isTrusted || event.submitter !== document.getElementById('submit')) throw new Error('bad submit event'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click_with_outcome(match task.event() {
                    BrowserTaskEvent::Click { target } => target,
                    _ => panic!("the test submits one click task"),
                })
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");
        worker.set_form_submission_defaults_enabled(true);
        let task = click(generation, submitter.index()).with_dispatch_result_id(1);
        assert_eq!(
            submit_after_transient_contention(&worker, task),
            PageWorkerSubmitOutcome::Queued
        );

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut received = Vec::new();
        let mut task_completed = false;
        // The submission is published before the task's checkpoint completes. Wait for the
        // dispatch result too, so the shutdown below cannot discard the active task.
        while received.is_empty() || !task_completed {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "the form submission and dispatch result are published"
            );
            wake_receiver
                .recv_timeout(remaining)
                .expect("each published result wakes the page owner");
            let _ = worker.take_updates(generation, |result| {
                assert_eq!(result.task, task);
                assert!(result.focus_request.is_none());
                assert!(!task_completed, "the task has one dispatch result");
                task_completed = true;
            });
            worker.take_form_submissions(|submission| received.push(submission));
        }

        assert_eq!(received.len(), 1);
        assert_eq!(received[0].task.generation(), generation);
        assert_eq!(
            received[0].task.event(),
            BrowserTaskEvent::Click { target: submitter }
        );
        assert_eq!(received[0].form, form);
        assert_eq!(received[0].submitter, submitter);
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn form_submission_wakes_the_owner_without_a_requested_dispatch_result() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><form><button type='submit'>Go</button></form></body></html>",
        )
        .expect("trusted fixture parses");
        let submitter = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "type"))
            })
            .expect("submitter has a stable node ID");
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let (release_sender, release_receiver) = mpsc::sync_channel(1);
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                let _ = started_sender.send(());
                let _ = release_receiver.recv();
                runtime.dispatch_click_with_outcome(submitter)
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");
        worker.set_form_submission_defaults_enabled(true);

        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, submitter.index())),
            PageWorkerSubmitOutcome::Queued
        );
        started_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("the submitter click reaches the worker");
        // A contended submission may already have requested a capacity wake, which the worker
        // sends before dispatch. Discard it so that only the form submission can wake the owner.
        let _ = worker.take_updates(generation, |_| {});
        while wake_receiver.try_recv().is_ok() {}

        release_sender.send(()).expect("worker remains active");
        wake_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("the form submission alone wakes the page owner");
        let mut received = 0;
        worker.take_form_submissions(|submission| {
            assert_eq!(submission.submitter, submitter);
            received += 1;
        });
        assert_eq!(received, 1);
        // The submission is published before the task completes, so shutdown may discard the task.
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown { .. })
        ));
    }

    #[test]
    fn worker_applies_owner_resolved_target_before_each_task() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><p id='first'>First</p><p id='second'>Second</p></body></html>",
        )
        .expect("trusted fixture parses");
        let first = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "first"))
                })
            })
            .expect("first target exists");
        let second = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "second"))
                })
            })
            .expect("second target exists");
        let (observed_sender, observed_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                let target = runtime.evaluate(
                    "var target = document.querySelector(':target'); target === null ? null : target.getAttribute('id')",
                );
                observed_sender
                    .send(target)
                    .expect("the test observes each dispatched task");
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        for (index, (target, expected)) in [
            (Some(first), ScriptValue::String("first".into())),
            (Some(second), ScriptValue::String("second".into())),
            (None, ScriptValue::Null),
            (
                Some(NodeId::from_index(65_535).expect("invalid document target ID fits")),
                ScriptValue::Null,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let dispatch_result_id = u64::try_from(index + 1).expect("test result ID fits");
            worker.set_document_target(target);
            let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: first })
                .with_dispatch_result_id(dispatch_result_id);
            assert_eq!(
                submit_after_transient_contention(&worker, task),
                PageWorkerSubmitOutcome::Queued
            );
            assert_eq!(
                observed_receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("task observes the latest target"),
                Ok(expected)
            );
            wait_for_requested_dispatch_result(&worker, &wake_receiver, dispatch_result_id);
        }

        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_applies_owner_resolved_focus_before_each_task() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='first'>First</button><button id='second'>Second</button></body></html>",
        )
        .expect("trusted fixture parses");
        let first = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "first"))
                })
            })
            .expect("first focus target exists");
        let second = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "second"))
                })
            })
            .expect("second focus target exists");
        let document_root = document.root();
        let (observed_sender, observed_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                let focused = runtime.evaluate(
                    "var focused = document.querySelector(':focus'); focused === null ? null : focused.getAttribute('id')",
                );
                let focused_within = runtime.evaluate(
                    "document.querySelector('body').matches(':focus-within')",
                );
                let focused_visible = runtime.evaluate(
                    "var visible = document.querySelector(':focus-visible'); visible === null ? null : visible.getAttribute('id')",
                );
                observed_sender
                    .send((focused, focused_within, focused_visible))
                    .expect("the test observes each dispatched task");
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        for (index, (focus_target, visible_target, expected, expected_within, expected_visible)) in
            [
                (
                    Some(first),
                    Some(first),
                    ScriptValue::String("first".into()),
                    true,
                    ScriptValue::String("first".into()),
                ),
                (
                    Some(second),
                    Some(second),
                    ScriptValue::String("second".into()),
                    true,
                    ScriptValue::String("second".into()),
                ),
                (
                    Some(first),
                    Some(second),
                    ScriptValue::String("first".into()),
                    true,
                    ScriptValue::Null,
                ),
                (
                    Some(second),
                    None,
                    ScriptValue::String("second".into()),
                    true,
                    ScriptValue::Null,
                ),
                (None, None, ScriptValue::Null, false, ScriptValue::Null),
                (
                    Some(document_root),
                    Some(document_root),
                    ScriptValue::Null,
                    false,
                    ScriptValue::Null,
                ),
                (
                    Some(NodeId::from_index(65_535).expect("invalid focus ID fits")),
                    Some(NodeId::from_index(65_535).expect("invalid visible focus ID fits")),
                    ScriptValue::Null,
                    false,
                    ScriptValue::Null,
                ),
            ]
            .into_iter()
            .enumerate()
        {
            let dispatch_result_id = u64::try_from(index + 1).expect("test result ID fits");
            worker.set_document_focus_target(focus_target);
            worker.set_document_focus_visible_target(visible_target);
            assert_eq!(worker.requested_document_focus_target(), focus_target);
            assert_eq!(
                worker.requested_document_focus_visible_target(),
                visible_target
            );
            let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: first })
                .with_dispatch_result_id(dispatch_result_id);
            assert_eq!(
                submit_after_transient_contention(&worker, task),
                PageWorkerSubmitOutcome::Queued
            );
            assert_eq!(
                observed_receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("task observes the latest focus target"),
                (
                    Ok(expected),
                    Ok(ScriptValue::Boolean(expected_within)),
                    Ok(expected_visible)
                )
            );
            wait_for_requested_dispatch_result(&worker, &wake_receiver, dispatch_result_id);
        }

        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_applies_owner_resolved_hover_before_each_task() {
        let generation = generation();
        let mut document = acro_html::parse(
            "<!doctype html><html><body><main><section><button id='first'>First</button></section><button id='second'>Second</button></main></body></html>",
        )
        .expect("trusted fixture parses");
        let first = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "first"))
                })
            })
            .expect("first hover target exists");
        let second = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "second"))
                })
            })
            .expect("second hover target exists");
        let detached = document
            .create_element("aside", Vec::new())
            .expect("detached element fits the fixture");
        let document_root = document.root();
        let (observed_sender, observed_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                let hovered = runtime.evaluate(
                    "var button = document.querySelector('button:hover'); document.querySelectorAll(':hover').length + ':' + (button === null ? 'none' : button.getAttribute('id'))",
                );
                observed_sender
                    .send(hovered)
                    .expect("the test observes each dispatched task");
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        for (index, (hover_target, expected)) in [
            (Some(first), ScriptValue::String("5:first".into())),
            (Some(second), ScriptValue::String("4:second".into())),
            (None, ScriptValue::String("0:none".into())),
            (Some(document_root), ScriptValue::String("0:none".into())),
            (Some(detached), ScriptValue::String("0:none".into())),
            (
                Some(NodeId::from_index(65_535).expect("invalid hover ID fits")),
                ScriptValue::String("0:none".into()),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let dispatch_result_id = u64::try_from(index + 1).expect("test result ID fits");
            worker.set_document_hover_target(hover_target);
            let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: first })
                .with_dispatch_result_id(dispatch_result_id);
            assert_eq!(
                submit_after_transient_contention(&worker, task),
                PageWorkerSubmitOutcome::Queued
            );
            assert_eq!(
                observed_receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("task observes the latest hover target"),
                Ok(expected)
            );
            wait_for_requested_dispatch_result(&worker, &wake_receiver, dispatch_result_id);
        }

        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_applies_owner_resolved_active_before_each_task() {
        let generation = generation();
        let mut document = acro_html::parse(
            "<!doctype html><html><body><main><section><button id='first'>First</button></section><button id='second'>Second</button></main></body></html>",
        )
        .expect("trusted fixture parses");
        let first = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "first"))
                })
            })
            .expect("first active target exists");
        let second = document
            .node_ids()
            .find(|&node_id| {
                document.node(node_id).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "second"))
                })
            })
            .expect("second active target exists");
        let detached = document
            .create_element("aside", Vec::new())
            .expect("detached element fits the fixture");
        let document_root = document.root();
        let (observed_sender, observed_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                let active = runtime.evaluate(
                    "var button = document.querySelector('button:active'); document.querySelectorAll(':active').length + ':' + (button === null ? 'none' : button.getAttribute('id'))",
                );
                observed_sender
                    .send(active)
                    .expect("the test observes each dispatched task");
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        for (index, (active_target, expected)) in [
            (Some(first), ScriptValue::String("5:first".into())),
            (Some(second), ScriptValue::String("4:second".into())),
            (None, ScriptValue::String("0:none".into())),
            (Some(document_root), ScriptValue::String("0:none".into())),
            (Some(detached), ScriptValue::String("0:none".into())),
            (
                Some(NodeId::from_index(65_535).expect("invalid active ID fits")),
                ScriptValue::String("0:none".into()),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let dispatch_result_id = u64::try_from(index + 1).expect("test result ID fits");
            worker.set_document_active_target(active_target);
            let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: first })
                .with_dispatch_result_id(dispatch_result_id);
            assert_eq!(
                submit_after_transient_contention(&worker, task),
                PageWorkerSubmitOutcome::Queued
            );
            assert_eq!(
                observed_receiver
                    .recv_timeout(Duration::from_secs(5))
                    .expect("task observes the latest active target"),
                Ok(expected)
            );
            wait_for_requested_dispatch_result(&worker, &wake_receiver, dispatch_result_id);
        }

        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_publishes_the_final_dom_revision_after_its_microtask_checkpoint() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='run'>Run</button><p id='status'>Ready</p></body></html>",
        )
        .expect("trusted fixture parses");
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('status').firstChild.data = 'Working'; globalThis.count = 0; const tick = () => { count++; if (count < 300) Promise.resolve().then(tick); else document.getElementById('status').firstChild.data = 'Done'; }; Promise.resolve().then(tick); void 0;"
                    ),
                    Ok(ScriptValue::Undefined)
                );
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        let snapshot = match worker.wait_for_snapshot(generation, std::time::Duration::from_secs(5))
        {
            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected a completed document snapshot, got {outcome:?}"),
        };
        assert!(snapshot.revision() > 0);
        assert!(snapshot.document().node_ids().any(|node_id| {
            matches!(
                snapshot.document().node(node_id).map(acro_dom::Node::kind),
                Some(NodeKind::Text(text)) if text.as_ref() == "Done"
            )
        }));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_dispatches_keyup_on_its_owner_thread_and_publishes_the_result() {
        let generation = generation();
        let mut document = Document::new();
        let target = document
            .create_element("button", vec![Attribute::new("id", "action")])
            .expect("button fits");
        let status = document
            .create_element("p", vec![Attribute::new("id", "status")])
            .expect("status fits");
        let status_text = document.create_text("Ready").expect("text fits");
        document
            .append_child(document.root(), target)
            .expect("button is detached");
        document
            .append_child(document.root(), status)
            .expect("status is detached");
        document
            .append_child(status, status_text)
            .expect("text is detached");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyUp {
                target,
                key: crate::BrowserKey::Enter,
                shift: true,
            },
        );
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                let BrowserTaskEvent::KeyUp {
                    target: task_target,
                    key,
                    shift,
                } = task.event()
                else {
                    panic!("worker receives the queued keyup event");
                };
                assert_eq!(task_target, target);
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('action').addEventListener('keyup', event => { document.getElementById('status').firstChild.data = event.type + ':' + event.key + ':' + event.shiftKey; })"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                assert_eq!(
                    runtime.dispatch_key_up(task_target, key.script_key(), shift),
                    Ok(true)
                );
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, task),
            PageWorkerSubmitOutcome::Queued
        );
        let snapshot = match worker.wait_for_snapshot(generation, std::time::Duration::from_secs(5))
        {
            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected a keyup document snapshot, got {outcome:?}"),
        };
        assert!(snapshot.document().node_ids().any(|node_id| {
            matches!(
                snapshot.document().node(node_id).map(acro_dom::Node::kind),
                Some(NodeKind::Text(text)) if text.as_ref() == "keyup:Enter:true"
            )
        }));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn requested_keydown_result_and_snapshot_share_one_owner_update() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><a id='link' href='#next'>Next</a><p id='status'>Ready</p></body></html>",
        )
        .expect("trusted fixture parses");
        let initial_revision = document.mutation_revision();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "link"))
            })
            .expect("link has a stable node ID");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let mut listener_registered = false;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                if !listener_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "document.getElementById('link').addEventListener('keydown', event => { event.preventDefault(); document.getElementById('status').firstChild.data = 'Handled'; })"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listener_registered = true;
                }
                let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                    panic!("worker receives the requested keydown event");
                };
                PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                    target,
                    key.script_key(),
                    shift,
                ))
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::Enter,
                shift: false,
            },
        )
        .with_dispatch_result_id(42);

        assert_eq!(
            submit_after_transient_contention(&worker, task),
            PageWorkerSubmitOutcome::Queued
        );
        let mut received = None;
        let mut received_snapshot = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while received.is_none() || received_snapshot.is_none() {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(
                !remaining.is_zero(),
                "the worker publishes both update values"
            );
            wake_receiver
                .recv_timeout(remaining)
                .expect("a worker update wakes the owner");
            match worker.take_updates(generation, |result| received = Some(result)) {
                crate::DocumentSnapshotTakeOutcome::Snapshot(snapshot) => {
                    received_snapshot = Some(snapshot);
                }
                crate::DocumentSnapshotTakeOutcome::Empty => {}
                outcome => panic!("the worker update remains current: {outcome:?}"),
            }
        }
        let result = received.expect("the requested result is returned");
        let snapshot = received_snapshot.expect("the changed document snapshot is returned");
        assert_eq!(result.task, task);
        assert_eq!(result.task.dispatch_result_id(), Some(42));
        assert_eq!(
            result.outcome.keydown,
            Some(acro_script::ScriptKeyDownDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: false,
            })
        );
        assert!(snapshot.revision() > initial_revision);
        assert!(snapshot.document().node_ids().any(|node_id| matches!(
            snapshot.document().node(node_id).map(acro_dom::Node::kind),
            Some(NodeKind::Text(text)) if text.as_ref() == "Handled"
        )));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_preserves_host_task_order_before_queued_select() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><input id='input' value='abcd'><button id='run'>Run</button><p id='status'>Ready</p></body></html>",
        )
        .expect("trusted fixture parses");
        let find_by_id = |wanted: &str| {
            document.node_ids().find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == wanted))
            })
        };
        let input = find_by_id("input").expect("input has a stable node ID");
        let button = find_by_id("run").expect("button has a stable node ID");
        let (first_dispatch_started_sender, first_dispatch_started_receiver) = mpsc::channel();
        let (resume_first_dispatch_sender, resume_first_dispatch_receiver) = mpsc::channel();
        let (before_select_sender, before_select_receiver) = mpsc::channel();
        let (after_select_sender, after_select_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let mut click_count = 0;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                let BrowserTaskEvent::Click { target } = task.event() else {
                    panic!("only host click tasks reach the callback");
                };
                click_count += 1;
                if click_count == 1 {
                    assert_eq!(
                        runtime.evaluate(
                            "document.getElementById('input').addEventListener('select', () => { document.getElementById('status').firstChild.data = 'selected'; })"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    first_dispatch_started_sender
                        .send(())
                        .expect("test owner is waiting for the first dispatch");
                    resume_first_dispatch_receiver
                        .recv()
                        .expect("test owner releases the first dispatch");
                } else if click_count == 2 {
                    let observed = runtime.evaluate(
                        "document.getElementById('status').firstChild.data",
                    );
                    let _ = before_select_sender.send(observed);
                } else {
                    let observed = runtime.evaluate(
                        "document.getElementById('status').firstChild.data",
                    );
                    let _ = after_select_sender.send(observed);
                }
                PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(
                &worker,
                BrowserTask::new(generation, BrowserTaskEvent::Click { target: button })
            ),
            PageWorkerSubmitOutcome::Queued
        );
        first_dispatch_started_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("first host task pauses before the selection task is submitted");
        for task in [
            BrowserTask::new(
                generation,
                BrowserTaskEvent::SetTextInputSelection {
                    target: input,
                    anchor: 1,
                    focus: 3,
                },
            ),
            BrowserTask::new(generation, BrowserTaskEvent::Click { target: button })
                .with_dispatch_result_id(55),
        ] {
            assert_eq!(
                submit_after_transient_contention(&worker, task),
                PageWorkerSubmitOutcome::Queued
            );
        }
        resume_first_dispatch_sender
            .send(())
            .expect("worker is waiting for the first host task to finish");
        assert_eq!(
            before_select_receiver.recv_timeout(Duration::from_secs(5)),
            Ok(Ok(ScriptValue::String("Ready".to_owned()))),
            "a host task already in ingress stays ahead of the generated select task"
        );
        assert_eq!(
            submit_after_transient_contention(
                &worker,
                BrowserTask::new(generation, BrowserTaskEvent::Click { target: button })
                    .with_dispatch_result_id(56),
            ),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            after_select_receiver.recv_timeout(Duration::from_secs(5)),
            Ok(Ok(ScriptValue::String("selected".to_owned()))),
            "the generated select task still runs before a later host task"
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut observed_final_results = [false; 2];
        while !observed_final_results.iter().all(|observed| *observed) {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "the ordered host tasks complete");
            wake_receiver
                .recv_timeout(remaining)
                .expect("worker completion wakes the owner");
            let _ = worker.take_updates(generation, |result| {
                match result.task.dispatch_result_id() {
                    Some(55) => observed_final_results[0] = true,
                    Some(56) => observed_final_results[1] = true,
                    _ => {}
                }
            });
        }
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_retains_select_when_ingress_is_full() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><input id='input' value='abcd'><button id='run'>Run</button><p id='status'>Ready</p></body></html>",
        )
        .expect("trusted fixture parses");
        let find_by_id = |wanted: &str| {
            document.node_ids().find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == wanted))
            })
        };
        let button = find_by_id("run").expect("button has a stable node ID");
        let (first_dispatch_started_sender, first_dispatch_started_receiver) = mpsc::channel();
        let (resume_first_dispatch_sender, resume_first_dispatch_receiver) = mpsc::channel();
        let (observed_status_sender, observed_status_receiver) = mpsc::channel();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let mut click_count = 0;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                let BrowserTaskEvent::Click { target } = task.event() else {
                    panic!("only host click tasks reach the callback");
                };
                click_count += 1;
                if click_count == 1 {
                    assert_eq!(
                        runtime.evaluate(
                            "globalThis.hostClickCount = 1; const input = document.getElementById('input'); input.addEventListener('select', () => { document.getElementById('status').firstChild.data = String(hostClickCount); }); input.setSelectionRange(1, 3)"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    first_dispatch_started_sender
                        .send(())
                        .expect("test owner is waiting for the first dispatch");
                    resume_first_dispatch_receiver
                        .recv()
                        .expect("test owner releases the first dispatch");
                } else if click_count <= PAGE_WORKER_QUEUE_CAPACITY + 1 {
                    assert_eq!(
                        runtime.evaluate("globalThis.hostClickCount++"),
                        Ok(ScriptValue::Number((click_count - 1) as f64))
                    );
                } else {
                    let status = runtime.evaluate(
                        "document.getElementById('status').firstChild.data",
                    );
                    let _ = observed_status_sender.send(status);
                }
                PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(
                &worker,
                BrowserTask::new(generation, BrowserTaskEvent::Click { target: button })
            ),
            PageWorkerSubmitOutcome::Queued
        );
        first_dispatch_started_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("first host task pauses after changing selection");
        for index in 0..PAGE_WORKER_QUEUE_CAPACITY {
            let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: button });
            let task = if index + 1 == PAGE_WORKER_QUEUE_CAPACITY {
                task.with_dispatch_result_id(77)
            } else {
                task
            };
            assert_eq!(
                submit_after_transient_contention(&worker, task),
                PageWorkerSubmitOutcome::Queued
            );
        }
        resume_first_dispatch_sender
            .send(())
            .expect("worker is waiting for the first host task to finish");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut observed_final_results = [false; 2];
        while !observed_final_results[0] {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "the queued host tasks complete");
            wake_receiver
                .recv_timeout(remaining)
                .expect("worker completion wakes the owner");
            let _ = worker.take_updates(generation, |result| {
                if result.task.dispatch_result_id() == Some(77) {
                    observed_final_results[0] = true;
                }
            });
        }
        assert_eq!(
            submit_after_transient_contention(
                &worker,
                BrowserTask::new(generation, BrowserTaskEvent::Click { target: button })
                    .with_dispatch_result_id(78),
            ),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            observed_status_receiver.recv_timeout(Duration::from_secs(5)),
            Ok(Ok(ScriptValue::String(
                (PAGE_WORKER_QUEUE_CAPACITY + 1).to_string()
            ))),
            "the retained select event runs after accepted host tasks and before a later submission"
        );

        while !observed_final_results.iter().all(|observed| *observed) {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "the ordered host tasks complete");
            wake_receiver
                .recv_timeout(remaining)
                .expect("worker completion wakes the owner");
            let _ = worker.take_updates(generation, |result| {
                match result.task.dispatch_result_id() {
                    Some(77) => observed_final_results[0] = true,
                    Some(78) => observed_final_results[1] = true,
                    _ => {}
                }
            });
        }
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn shutdown_releases_worker_parked_by_full_dispatch_result_queue() {
        let generation = generation();
        let document = Document::new();
        let target = NodeId::from_index(0).expect("document root node ID fits");
        let (dispatch_sender, dispatch_receiver) = mpsc::channel();
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, _| {
                dispatch_sender
                    .send(task.dispatch_result_id())
                    .expect("test observes each dispatched task");
                PageTaskDispatchOutcome::default()
            },
        )
        .expect("worker runtime starts");

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        for id in 0..=PAGE_WORKER_DISPATCH_RESULT_CAPACITY as u64 {
            let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target })
                .with_dispatch_result_id(id);
            loop {
                let outcome = worker.submit(task);
                if outcome == PageWorkerSubmitOutcome::Queued {
                    break;
                }
                assert!(
                    matches!(
                        outcome,
                        PageWorkerSubmitOutcome::QueueFull | PageWorkerSubmitOutcome::Contended
                    ) && std::time::Instant::now() < deadline,
                    "bounded task admission eventually accepts the task, got {outcome:?}"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        for id in 0..=PAGE_WORKER_DISPATCH_RESULT_CAPACITY as u64 {
            assert_eq!(
                dispatch_receiver.recv_timeout(Duration::from_secs(5)),
                Ok(Some(id)),
                "the worker reaches the next result after the result queue fills"
            );
        }

        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown { .. })
        ));
    }

    #[test]
    fn dispatch_error_diagnostics_wake_without_a_document_snapshot() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='run'>Run</button></body></html>",
        )
        .expect("trusted fixture parses");
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "run"))
            })
            .expect("button has a stable node ID");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(2);
        let mut listeners_registered = false;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const button = document.getElementById('run'); button.addEventListener('click', () => { throw new Error('click'); }); button.addEventListener('keydown', () => { throw new Error('keydown'); });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                match task.event() {
                    BrowserTaskEvent::Click { target }
                    | BrowserTaskEvent::ClickWithTextInputCaret { target, .. }
                    | BrowserTaskEvent::ClickWithPosition { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                    | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
                    | BrowserTaskEvent::KeyboardActivate { target, .. } => {
                        let detail = task
                            .event()
                            .click_detail()
                            .expect("click dispatch tasks carry click detail");
                        let outcome = match task.event().client_position() {
                            Some(position) => runtime
                                .dispatch_click_with_detail_and_coordinates_outcome(
                                    target,
                                    detail,
                                    position.x,
                                    position.y,
                                ),
                            None => runtime.dispatch_click_with_detail_outcome(target, detail),
                        };
                        PageTaskDispatchOutcome::from(outcome)
                    }
                    BrowserTaskEvent::KeyDown { target, .. } => PageTaskDispatchOutcome::from(
                        runtime.dispatch_key_down(target, ScriptKey::Enter, false),
                    ),
                    BrowserTaskEvent::PointerMove { .. }
                    | BrowserTaskEvent::PointerDown { .. }
                    | BrowserTaskEvent::PointerUp { .. } => PageTaskDispatchOutcome {
                        script_error: Some(ScriptError::EvaluationFailed),
                        ..PageTaskDispatchOutcome::default()
                    },
                    BrowserTaskEvent::KeyUp { .. } => PageTaskDispatchOutcome::default(),
                    BrowserTaskEvent::TextInput { .. }
                    | BrowserTaskEvent::SetTextInputValue { .. }
                    | BrowserTaskEvent::PasteText { .. }
                    | BrowserTaskEvent::Paste { .. }
                    | BrowserTaskEvent::SelectTypeahead { .. }
                    | BrowserTaskEvent::TextareaScroll { .. } => {
                        PageTaskDispatchOutcome::default()
                    }
                    BrowserTaskEvent::SetTextInputCaret { .. } => {
                        PageTaskDispatchOutcome::default()
                    }
                    BrowserTaskEvent::SetTextInputSelection { .. } => {
                        PageTaskDispatchOutcome::default()
                    }
                    BrowserTaskEvent::Select { .. }
                    | BrowserTaskEvent::FocusTransition { .. }
                    | BrowserTaskEvent::Timer { .. } => {
                        PageTaskDispatchOutcome::default()
                    }
                }
            },
            move || {
                let _ = wake_sender.send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            worker.dispatch_diagnostics(),
            PageDispatchDiagnostics::default(),
            "each page worker starts with fresh diagnostics"
        );
        assert_eq!(
            submit_after_transient_contention(
                &worker,
                BrowserTask::new(generation, BrowserTaskEvent::Click { target },)
            ),
            PageWorkerSubmitOutcome::Queued
        );
        wait_for_diagnostic_update_without_snapshot(
            &worker,
            generation,
            &wake_receiver,
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            },
        );
        assert_eq!(
            worker.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            }
        );

        assert_eq!(
            submit_after_transient_contention(
                &worker,
                BrowserTask::new(
                    generation,
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Enter,
                        shift: false,
                    },
                )
            ),
            PageWorkerSubmitOutcome::Queued
        );
        wait_for_diagnostic_update_without_snapshot(
            &worker,
            generation,
            &wake_receiver,
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                keyboard_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            },
        );
        assert_eq!(
            worker.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                keyboard_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            }
        );

        assert_eq!(
            submit_after_transient_contention(&worker, pointer_move(generation, 4.0, 8.0)),
            PageWorkerSubmitOutcome::Queued
        );
        wait_for_diagnostic_update_without_snapshot(
            &worker,
            generation,
            &wake_receiver,
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                keyboard_dispatch_errors: 1,
                other_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            },
        );
        assert_eq!(
            worker.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                keyboard_dispatch_errors: 1,
                other_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            }
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn snapshot_wakeup_does_not_signal_diagnostic_only_updates() {
        let generation = generation();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let (dispatch_sender, dispatch_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_snapshot_wakeup(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, _| {
                let _ = dispatch_sender.send(());
                PageTaskDispatchOutcome {
                    script_error: Some(ScriptError::Interrupted),
                    ..PageTaskDispatchOutcome::default()
                }
            },
            move || {
                let _ = wake_sender.send(());
            },
        )
        .expect("worker runtime starts");

        let task = pointer_move(generation, 4.0, 8.0).with_dispatch_result_id(7);
        assert_eq!(
            submit_after_transient_contention(&worker, task),
            PageWorkerSubmitOutcome::Queued
        );
        dispatch_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the worker starts the diagnostic-only dispatch");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while worker.dispatch_diagnostics().other_dispatch_errors == 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "the worker records the diagnostic before its terminal exit"
            );
            std::thread::yield_now();
        }
        assert_eq!(
            worker.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                other_dispatch_errors: 1,
                interrupted_dispatches: 1,
                ..PageDispatchDiagnostics::default()
            },
            "diagnostics remain observable without a snapshot wake"
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while worker.exit_reason().is_none() {
            assert!(
                std::time::Instant::now() < deadline,
                "the worker publishes the dispatch result before retiring"
            );
            std::thread::yield_now();
        }
        let mut result = None;
        worker.take_dispatch_results(|value| result = Some(value));
        assert_eq!(
            result.map(|value| (value.task, value.outcome.script_error)),
            Some((task, Some(ScriptError::Interrupted)))
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::RuntimeRetired {
                reason: crate::TaskRuntimeRetirementReason::Interrupted,
                snapshot_capture: DocumentSnapshotCaptureOutcome::Unchanged { .. },
                ..
            })
        ));
        assert!(wake_receiver.try_recv().is_err());
    }

    #[test]
    fn interrupted_dispatch_is_counted_and_a_new_generation_starts_clean() {
        let mut navigation = NavigationController::new("fixture://worker/one.html");
        let generation = navigation.current_generation();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_wakeup(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, _| PageTaskDispatchOutcome {
                script_error: Some(ScriptError::Interrupted),
                ..PageTaskDispatchOutcome::default()
            },
            PageWorkerWakePolicy {
                diagnostics: true,
                dispatch_results: false,
                capacity: false,
            },
            move || {
                let _ = wake_sender.send(());
            },
        )
        .expect("worker runtime starts");
        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        wait_for_diagnostic_update_without_snapshot(
            &worker,
            generation,
            &wake_receiver,
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                interrupted_dispatches: 1,
                ..PageDispatchDiagnostics::default()
            },
        );
        assert_eq!(
            worker.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                click_dispatch_errors: 1,
                interrupted_dispatches: 1,
                ..PageDispatchDiagnostics::default()
            }
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::RuntimeRetired {
                reason: crate::TaskRuntimeRetirementReason::Interrupted,
                ..
            })
        ));

        let next_generation = navigation.navigate("fixture://worker/two.html");
        let next_worker = PageWorker::spawn(
            next_generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, _| (),
        )
        .expect("new page worker starts");
        assert_eq!(
            next_worker.dispatch_diagnostics(),
            PageDispatchDiagnostics::default(),
            "diagnostics are isolated to one worker generation"
        );
        assert!(matches!(
            next_worker.shutdown(),
            Ok(PageWorkerExit::Shutdown { .. })
        ));
    }

    #[test]
    fn checkbox_click_pre_activation_is_visible_to_listeners_and_snapshots() {
        let generation = generation();
        let document =
            acro_html::parse("<input id='checkbox' type='checkbox'><p id='status'>Ready</p>")
                .expect("trusted checkbox fixture parses");
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "checkbox"))
            })
            .expect("checkbox has a stable node ID");
        let mut listeners_registered = false;
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                assert_eq!(task.event(), BrowserTaskEvent::Click { target });
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "globalThis.eventTrace = []; globalThis.clickCount = 0; globalThis.checkboxElement = document.getElementById('checkbox'); globalThis.statusElement = document.getElementById('status'); checkboxElement.addEventListener('click', function(event) { clickCount++; eventTrace.push('click:' + event.target.checked + ':' + event.cancelable); if (clickCount === 1) { event.target.checked = false; event.preventDefault(); } else { throw new Error('listener failure'); } }); checkboxElement.addEventListener('click', function(event) { eventTrace.push('later-click:' + event.target.checked); Promise.resolve().then(function() { eventTrace.push('microtask:' + event.target.checked); statusElement.firstChild.data = eventTrace.join('>'); }); }); checkboxElement.addEventListener('input', function(event) { eventTrace.push('input:' + event.target.checked + ':' + event.composed); statusElement.firstChild.data = eventTrace.join('>'); }); checkboxElement.addEventListener('change', function(event) { eventTrace.push('change:' + event.target.checked + ':' + event.composed); statusElement.firstChild.data = eventTrace.join('>'); });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                assert_eq!(
                    runtime.with_document(|document| document.input_checkedness(target)),
                    Ok(Some(true)),
                    "checkbox pre-activation runs before each click listener"
                );
                PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(target))
            },
        )
        .expect("worker runtime starts");

        let canceled_task = click(generation, target.index());
        assert_eq!(
            submit_after_transient_contention(&worker, canceled_task),
            PageWorkerSubmitOutcome::Queued
        );
        let canceled_snapshot =
            match worker.wait_for_snapshot(generation, std::time::Duration::from_secs(5)) {
                PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
                outcome => panic!("expected the canceled-click snapshot, got {outcome:?}"),
            };
        assert_eq!(
            canceled_snapshot.document().input_checkedness(target),
            Some(false),
            "canceled activation restores pre-activation checkedness"
        );
        assert!(
            canceled_snapshot.document().node_ids().any(|node_id| {
                matches!(
                    canceled_snapshot.document().node(node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Text(text))
                        if text.as_ref() == "click:true:true>later-click:false>microtask:false"
                )
            }),
            "canceled activation skips input/change but completes the microtask checkpoint"
        );
        assert!(matches!(
            canceled_snapshot.document().node(target).map(acro_dom::Node::kind),
            Some(NodeKind::Element(element))
                if !element.attributes.iter().any(|attribute| attribute.name.as_ref() == "checked")
        ));
        assert!(canceled_snapshot.revision() > 0);

        let allowed_task = click(generation, target.index());
        assert_eq!(
            submit_after_transient_contention(&worker, allowed_task),
            PageWorkerSubmitOutcome::Queued
        );
        let allowed_snapshot =
            match worker.wait_for_snapshot(generation, std::time::Duration::from_secs(5)) {
                PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
                outcome => panic!("expected the uncanceled-click snapshot, got {outcome:?}"),
            };
        assert_eq!(
            allowed_snapshot.document().input_checkedness(target),
            Some(true),
            "a click listener exception does not cancel checkbox activation"
        );
        assert!(
            allowed_snapshot.document().node_ids().any(|node_id| {
                matches!(
                    allowed_snapshot.document().node(node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Text(text))
                        if text.as_ref() == "click:true:true>later-click:false>microtask:false>click:true:true>later-click:true>input:true:true>change:true:false>microtask:true"
                )
            }),
            "listener errors do not suppress later click listeners, input/change or the checkpoint"
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn snapshot_wakeups_coalesce_until_the_latest_snapshot_is_taken() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='run'>Run</button><p id='status'>Ready</p></body></html>",
        )
        .expect("trusted fixture parses");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(4);
        let (stage_sender, stage_receiver) = mpsc::sync_channel(2);
        let (release_sender, release_receiver) = mpsc::channel();
        let dispatch = {
            let mut invocation = 0;
            move |_, runtime: &mut ScriptRuntime| {
                invocation += 1;
                let script = match invocation {
                    1 => "document.getElementById('status').firstChild.data = 'First'; void 0;",
                    2 | 3 => {
                        let _ = stage_sender.send(invocation);
                        release_receiver.recv().expect("test releases worker task");
                        if invocation == 2 {
                            "document.getElementById('status').firstChild.data = 'Second'; void 0;"
                        } else {
                            "document.getElementById('status').firstChild.data = 'Third'; void 0;"
                        }
                    }
                    _ => panic!("unexpected worker task"),
                };
                assert_eq!(runtime.evaluate(script), Ok(ScriptValue::Undefined));
            }
        };
        let worker = PageWorker::spawn_with_snapshot_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            dispatch,
            move || {
                let _ = wake_sender.send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        wake_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("first changed snapshot wakes its owner");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            stage_receiver
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("second task reaches its dispatch callback"),
            2
        );
        release_sender.send(()).expect("worker remains active");
        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            stage_receiver
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("third task starts after the second snapshot publishes"),
            3
        );
        assert!(matches!(
            wake_receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));

        let second = match worker.take_snapshot(generation) {
            crate::DocumentSnapshotTakeOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected coalesced latest snapshot, got {outcome:?}"),
        };
        assert!(second.document().node_ids().any(|node_id| {
            matches!(
                second.document().node(node_id).map(acro_dom::Node::kind),
                Some(NodeKind::Text(text)) if text.as_ref() == "Second"
            )
        }));

        release_sender.send(()).expect("worker remains active");
        wake_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("taking the coalesced snapshot rearms the next wakeup");
        let third = match worker.take_snapshot(generation) {
            crate::DocumentSnapshotTakeOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected snapshot after the rearmed wakeup, got {outcome:?}"),
        };
        assert!(third.document().node_ids().any(|node_id| {
            matches!(
                third.document().node(node_id).map(acro_dom::Node::kind),
                Some(NodeKind::Text(text)) if text.as_ref() == "Third"
            )
        }));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_publishes_the_preserved_document_when_its_runtime_retires() {
        let generation = generation();
        let document =
            acro_html::parse("<!doctype html><html><body><p id='status'>Ready</p></body></html>")
                .expect("trusted fixture parses");
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('status').firstChild.data = 'Working'; const tick = () => Promise.resolve().then(tick); Promise.resolve().then(tick); void 0;"
                    ),
                    Ok(ScriptValue::Undefined)
                );
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        let snapshot = match worker.wait_for_snapshot(generation, std::time::Duration::from_secs(5))
        {
            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected the preserved document snapshot, got {outcome:?}"),
        };
        assert!(snapshot.document().node_ids().any(|node_id| {
            matches!(
                snapshot.document().node(node_id).map(acro_dom::Node::kind),
                Some(NodeKind::Text(text)) if text.as_ref() == "Working"
            )
        }));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::RuntimeRetired {
                reason: crate::TaskRuntimeRetirementReason::CheckpointLimit,
                document_preserved: true,
                snapshot_capture: DocumentSnapshotCaptureOutcome::Published { .. },
                ..
            })
        ));
    }

    #[test]
    fn worker_dispatch_result_carries_prevention_from_a_labeled_submitter_click() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><form><label id='label' for='submit'>Send</label><input id='submit' type='submit'></form></body></html>",
        )
        .expect("form fixture parses");
        let label = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "label"))
            })
            .expect("label has a stable node ID");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let mut listener_registered = false;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                if !listener_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "document.getElementById('submit').addEventListener('click', event => event.preventDefault())"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listener_registered = true;
                }
                let BrowserTaskEvent::Click { target } = task.event() else {
                    panic!("a label and its associated submitter dispatch clicks");
                };
                PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(target))
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");
        let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: label })
            .with_dispatch_result_id(43);
        assert_eq!(
            submit_after_transient_contention(&worker, task),
            PageWorkerSubmitOutcome::Queued
        );

        let mut received = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while received.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "the worker publishes the click result"
            );
            wake_receiver
                .recv_timeout(remaining)
                .expect("the worker result wakes the owner");
            worker.take_dispatch_results(|result| received = Some(result));
        }
        let result = received.expect("the label task result is returned");
        assert_eq!(result.task, task);
        assert_eq!(result.task.dispatch_result_id(), Some(43));
        assert_eq!(
            result.outcome.click,
            Some(acro_script::ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: false,
            }),
            "the correlated result includes the forwarded submitter click cancellation"
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_publishes_script_focus_and_applies_owner_ack_before_the_next_task() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='target'>Focus target</button></body></html>",
        )
        .expect("focus fixture parses");
        let target = document
            .node_ids()
            .find(|&node_id| {
                matches!(document.node(node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .expect("focus target exists");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let (observed_sender, observed_receiver) = mpsc::channel();
        let mut first_task = true;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                if first_task {
                    first_task = false;
                    assert_eq!(
                        runtime.evaluate("document.getElementById('target').focus()"),
                        Ok(ScriptValue::Undefined)
                    );
                } else {
                    observed_sender
                        .send(runtime.evaluate(
                            "document.activeElement === document.getElementById('target') && document.querySelector(':focus') === document.getElementById('target')",
                        ))
                        .expect("the test observes owner-acknowledged focus");
                }
                PageTaskDispatchOutcome::default()
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, target.index())),
            PageWorkerSubmitOutcome::Queued
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut received = None;
        while received.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "the focus request is published");
            wake_receiver
                .recv_timeout(remaining)
                .expect("the focus request wakes the owner");
            let _ = worker.take_updates(generation, |result| {
                if result.focus_request.is_some() {
                    received = Some(result);
                }
            });
        }
        let result = received.expect("the focus result is returned");
        let request = result
            .focus_request
            .expect("script requested a focus change");
        assert_eq!(result.task.dispatch_result_id(), None);
        assert_eq!(request.target, Some(target));
        assert_eq!(request.previous_target, None);
        assert!(worker.acknowledge_focus_request(request, Some(target), None, 0));
        assert!(!worker.acknowledge_focus_request(request, None, None, 0));
        assert_eq!(worker.requested_document_focus_target(), Some(target));

        let next_task = click(generation, target.index()).with_dispatch_result_id(99);
        assert_eq!(
            submit_after_transient_contention(&worker, next_task),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            observed_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the next task observes the acknowledgement"),
            Ok(ScriptValue::Boolean(true))
        );
        wait_for_requested_dispatch_result(&worker, &wake_receiver, 99);
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn shutdown_unparks_a_worker_waiting_for_script_focus_ack() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='target'>Focus target</button></body></html>",
        )
        .expect("focus fixture parses");
        let target = document
            .node_ids()
            .find(|&node_id| {
                matches!(document.node(node_id).map(acro_dom::Node::kind),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == "target"))
            })
            .expect("focus target exists");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let dispatch_count = Arc::new(AtomicUsize::new(0));
        let worker_dispatch_count = Arc::clone(&dispatch_count);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                if worker_dispatch_count.fetch_add(1, Ordering::Relaxed) == 0 {
                    assert_eq!(
                        runtime.evaluate("document.getElementById('target').focus()"),
                        Ok(ScriptValue::Undefined)
                    );
                }
                PageTaskDispatchOutcome::default()
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, target.index())),
            PageWorkerSubmitOutcome::Queued
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut received = None;
        while received.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "the focus request is published");
            wake_receiver
                .recv_timeout(remaining)
                .expect("the focus request wakes the owner");
            let _ = worker.take_updates(generation, |result| {
                if result.focus_request.is_some() {
                    received = Some(result);
                }
            });
        }
        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, target.index())),
            PageWorkerSubmitOutcome::Queued
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 1,
                discarded_active_task: true,
            })
        ));
        assert_eq!(dispatch_count.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn newer_owner_focus_revision_unparks_and_supersedes_script_focus() {
        let generation = generation();
        let document = acro_html::parse(
            "<!doctype html><html><body><button id='script'>Script target</button><button id='native'>Native target</button></body></html>",
        )
        .expect("focus fixture parses");
        let target = |id: &str| {
            document
                .node_ids()
                .find(|&node_id| {
                    matches!(document.node(node_id).map(acro_dom::Node::kind),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "id" && attribute.value.as_ref() == id))
                })
                .expect("focus target exists")
        };
        let script_target = target("script");
        let native_target = target("native");
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let (observed_sender, observed_receiver) = mpsc::channel();
        let mut first_task = true;
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, runtime| {
                if first_task {
                    first_task = false;
                    assert_eq!(
                        runtime.evaluate("document.getElementById('script').focus()"),
                        Ok(ScriptValue::Undefined)
                    );
                } else {
                    observed_sender
                        .send(runtime.evaluate(
                            "document.activeElement === document.getElementById('native')",
                        ))
                        .expect("the next task observes the native owner target");
                }
                PageTaskDispatchOutcome::default()
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, script_target.index())),
            PageWorkerSubmitOutcome::Queued
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut request = None;
        while request.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "the focus request is published");
            wake_receiver
                .recv_timeout(remaining)
                .expect("the focus request wakes the owner");
            let _ = worker.take_updates(generation, |result| {
                request = result.focus_request.or(request);
            });
        }
        let request = request.expect("the script focus request is returned");
        worker.set_document_focus_target(Some(native_target));
        assert_eq!(
            worker.requested_document_focus_target(),
            Some(native_target)
        );
        assert!(!worker.acknowledge_focus_request(
            request,
            Some(script_target),
            None,
            request.owner_focus_revision,
        ));
        assert_eq!(
            worker.requested_document_focus_target(),
            Some(native_target)
        );
        let next_task = click(generation, native_target.index()).with_dispatch_result_id(101);
        assert_eq!(
            submit_after_transient_contention(&worker, next_task),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            observed_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the next task runs after revision supersession"),
            Ok(ScriptValue::Boolean(true))
        );
        wait_for_requested_dispatch_result(&worker, &wake_receiver, 101);
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn worker_task_ingress_is_bounded_nonblocking_and_shutdown_discards_queued_work() {
        let generation = generation();
        let document = Document::new();
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let worker_gate = Arc::clone(&gate);
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, _| -> () {
                let _ = started_sender.send(());
                let (released, changed) = &*worker_gate;
                let mut released = released.lock().expect("test gate lock");
                while !*released {
                    released = changed.wait(released).expect("test gate wait");
                }
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        started_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("first task reaches the worker");
        for _ in 0..PAGE_WORKER_QUEUE_CAPACITY {
            assert_eq!(
                worker.submit(click(generation, 1)),
                PageWorkerSubmitOutcome::Queued
            );
        }
        assert_eq!(
            worker.submit(click(generation, 1)),
            PageWorkerSubmitOutcome::QueueFull
        );

        worker.request_shutdown();
        assert_eq!(
            worker.submit(click(generation, 1)),
            PageWorkerSubmitOutcome::WorkerStopped
        );
        let (released, changed) = &*gate;
        *released.lock().expect("test gate lock") = true;
        changed.notify_one();
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: PAGE_WORKER_QUEUE_CAPACITY,
                discarded_active_task: true,
            })
        ));
    }

    #[test]
    fn queue_full_submission_wakes_the_owner_after_ingress_capacity_returns() {
        let generation = generation();
        let first_task = click(generation, 1);
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let (release_sender, release_receiver) = mpsc::sync_channel(1);
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, _| {
                if task == first_task {
                    let _ = started_sender.send(());
                    let _ = release_receiver.recv();
                }
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, first_task),
            PageWorkerSubmitOutcome::Queued
        );
        started_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("first task reaches the worker");
        // The initial non-blocking submission may have encountered transient lock contention,
        // which legitimately requests a capacity wake before this saturation scenario begins.
        let _ = worker.take_updates(generation, |_| {});
        while wake_receiver.try_recv().is_ok() {}
        for index in 0..PAGE_WORKER_QUEUE_CAPACITY {
            assert_eq!(
                worker.submit(click(generation, index + 2)),
                PageWorkerSubmitOutcome::Queued
            );
        }
        assert_eq!(
            worker.submit(click(generation, PAGE_WORKER_QUEUE_CAPACITY + 2)),
            PageWorkerSubmitOutcome::QueueFull
        );
        assert!(wake_receiver.try_recv().is_err());

        release_sender.send(()).expect("worker remains active");
        wake_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("capacity recovery wakes the owning thread");
        assert!(matches!(
            worker.take_snapshot(generation),
            crate::DocumentSnapshotTakeOutcome::Empty
        ));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown { .. })
        ));
    }

    #[test]
    fn contended_submission_wakes_the_owner_when_the_worker_queue_is_empty() {
        let generation = generation();
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_update_wakeup(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, _| (),
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        let state = worker
            .ingress
            .state
            .lock()
            .expect("ingress lock is available");
        assert_eq!(
            worker.submit(click(generation, 1)),
            PageWorkerSubmitOutcome::Contended
        );
        drop(state);
        wake_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("a missed non-blocking admission wakes the owner for retry");
        assert!(matches!(
            worker.take_snapshot(generation),
            crate::DocumentSnapshotTakeOutcome::Empty
        ));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown { .. })
        ));
    }

    #[test]
    fn snapshot_only_wakeup_does_not_signal_capacity_retry() {
        let generation = generation();
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let (release_sender, release_receiver) = mpsc::sync_channel(1);
        let (capacity_sender, capacity_receiver) = mpsc::sync_channel(1);
        let (wake_sender, wake_receiver) = mpsc::sync_channel(1);
        let worker = PageWorker::spawn_with_snapshot_wakeup(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, _| {
                if task == click(generation, 1) {
                    let _ = started_sender.send(());
                    let _ = release_receiver.recv();
                } else if task == click(generation, 2) {
                    let _ = capacity_sender.send(());
                }
            },
            move || {
                let _ = wake_sender.try_send(());
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        started_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("first task reaches the worker");
        // A contended first submission also requests a capacity retry. Snapshot-only wakeups must
        // ignore that request too, so do not drain `wake_receiver` before the final assertion.
        for index in 0..PAGE_WORKER_QUEUE_CAPACITY {
            assert_eq!(
                worker.submit(click(generation, index + 2)),
                PageWorkerSubmitOutcome::Queued
            );
        }
        assert_eq!(
            worker.submit(click(generation, PAGE_WORKER_QUEUE_CAPACITY + 2)),
            PageWorkerSubmitOutcome::QueueFull
        );

        release_sender.send(()).expect("worker remains active");
        // Popping the second task frees capacity, and any capacity wake precedes its dispatch.
        capacity_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("second task reaches the worker after capacity returns");
        assert!(matches!(
            wake_receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown { .. })
        ));
    }

    #[test]
    fn worker_ingress_coalesces_only_adjacent_pointer_moves() {
        let generation = generation();
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let worker_gate = Arc::clone(&gate);
        let worker = PageWorker::spawn(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, _| {
                let _ = started_sender.send(());
                let (released, changed) = &*worker_gate;
                let mut released = released.lock().expect("test gate lock");
                while !*released {
                    released = changed.wait(released).expect("test gate wait");
                }
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        started_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("first task reaches the worker");
        assert_eq!(
            worker.submit(pointer_move(generation, 1.0, 2.0)),
            PageWorkerSubmitOutcome::Queued
        );
        assert_eq!(
            worker.submit(pointer_move(generation, 3.0, 4.0)),
            PageWorkerSubmitOutcome::CoalescedPointerMove
        );

        worker.request_shutdown();
        let (released, changed) = &*gate;
        *released.lock().expect("test gate lock") = true;
        changed.notify_one();
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 1,
                discarded_active_task: true,
            })
        ));
    }

    #[test]
    fn callback_panic_retires_ingress_and_reports_discarded_tasks() {
        let generation = generation();
        let (started_sender, started_receiver) = mpsc::sync_channel(1);
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let worker_gate = Arc::clone(&gate);
        let worker = PageWorker::spawn(
            generation,
            Document::new(),
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |_, _| -> () {
                let _ = started_sender.send(());
                let (released, changed) = &*worker_gate;
                let mut released = released.lock().expect("test gate lock");
                while !*released {
                    released = changed.wait(released).expect("test gate wait");
                }
                panic!("trusted fixture callback panic");
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::Queued
        );
        started_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("first task reaches the callback");
        assert_eq!(
            worker.submit(click(generation, 1)),
            PageWorkerSubmitOutcome::Queued
        );

        let (released, changed) = &*gate;
        *released.lock().expect("test gate lock") = true;
        changed.notify_one();
        assert!(matches!(
            worker.wait_for_snapshot(generation, std::time::Duration::from_secs(5)),
            super::PageWorkerSnapshotWaitOutcome::WorkerStopped
        ));
        assert_eq!(
            worker.submit(click(generation, 1)),
            PageWorkerSubmitOutcome::WorkerStopped
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::WorkerPanicked {
                discarded_queued_tasks: 1
            })
        ));
    }

    #[test]
    fn generation_retirement_rejects_late_tasks_and_stale_snapshot_reads() {
        let mut navigation = NavigationController::new("fixture://worker/one");
        let generation = navigation.current_generation();
        let document = Document::new();
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, _| {},
        )
        .expect("worker runtime starts");
        let next_generation = navigation.navigate("fixture://worker/two");

        assert!(worker.retire_for_generation(next_generation));
        assert_eq!(
            submit_click_after_transient_contention(&worker, generation),
            PageWorkerSubmitOutcome::WorkerStopped
        );
        assert_eq!(
            worker.submit(click(next_generation, 1)),
            PageWorkerSubmitOutcome::StaleGeneration
        );
        assert!(matches!(
            worker.take_snapshot(next_generation),
            crate::DocumentSnapshotTakeOutcome::StaleGeneration {
                discarded_pending: false
            }
        ));
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn timeout_callback_publishes_after_microtasks_without_host_dispatch() {
        let generation = generation();
        let (document, status, status_text) = status_document();
        let dispatch_count = Arc::new(AtomicUsize::new(0));
        let worker_dispatch_count = Arc::clone(&dispatch_count);
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                worker_dispatch_count.fetch_add(1, Ordering::Relaxed);
                assert_eq!(task.event(), BrowserTaskEvent::Click { target: status });
                assert_eq!(
                    runtime.evaluate(
                        "const status = document.getElementById('status'); setTimeout(() => { status.firstChild.data = 'timer callback'; Promise.resolve().then(() => status.firstChild.data += ' after microtask'); }, 0)"
                    ),
                    Ok(ScriptValue::Number(1.0))
                );
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, status.index())),
            PageWorkerSubmitOutcome::Queued
        );
        let snapshot = match worker.wait_for_snapshot(generation, Duration::from_secs(5)) {
            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected timer snapshot, got {outcome:?}"),
        };
        assert!(matches!(
            snapshot.document().node(status_text).map(acro_dom::Node::kind),
            Some(NodeKind::Text(text)) if text.as_ref() == "timer callback after microtask"
        ));
        assert_eq!(dispatch_count.load(Ordering::Relaxed), 1);
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }

    #[test]
    fn queued_input_and_shutdown_wake_a_worker_waiting_for_a_timeout() {
        let generation = generation();
        let (document, status, status_text) = status_document();
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            move |task, runtime| {
                assert_eq!(task.event(), BrowserTaskEvent::Click { target: status });
                let source = if runtime
                    .evaluate("globalThis.inputCount = (globalThis.inputCount || 0) + 1; inputCount")
                    == Ok(ScriptValue::Number(1.0))
                {
                    "const status = document.getElementById('status'); setTimeout(() => { status.firstChild.data = 'timer'; }, 60000); status.firstChild.data = 'scheduled'; void 0"
                } else {
                    "document.getElementById('status').firstChild.data = 'input handled'; void 0"
                };
                assert_eq!(runtime.evaluate(source), Ok(ScriptValue::Undefined));
            },
        )
        .expect("worker runtime starts");

        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, status.index())),
            PageWorkerSubmitOutcome::Queued
        );
        let scheduled = match worker.wait_for_snapshot(generation, Duration::from_secs(5)) {
            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("expected scheduled snapshot, got {outcome:?}"),
        };
        assert!(matches!(
            scheduled.document().node(status_text).map(acro_dom::Node::kind),
            Some(NodeKind::Text(text)) if text.as_ref() == "scheduled"
        ));

        let submitted_at = Instant::now();
        assert_eq!(
            submit_after_transient_contention(&worker, click(generation, status.index())),
            PageWorkerSubmitOutcome::Queued
        );
        let handled = match worker.wait_for_snapshot(generation, Duration::from_millis(500)) {
            PageWorkerSnapshotWaitOutcome::Snapshot(snapshot) => snapshot,
            outcome => panic!("input did not wake the timeout wait: {outcome:?}"),
        };
        assert!(submitted_at.elapsed() < Duration::from_secs(5));
        assert!(matches!(
            handled.document().node(status_text).map(acro_dom::Node::kind),
            Some(NodeKind::Text(text)) if text.as_ref() == "input handled"
        ));

        let shutdown_at = Instant::now();
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
        assert!(shutdown_at.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn worker_rejects_internally_generated_timeout_tasks_from_submitters() {
        let generation = generation();
        let (document, _, _) = status_document();
        let worker = PageWorker::spawn(
            generation,
            document,
            ScriptLimits::default(),
            DocumentSnapshotLimits::default(),
            |_, _| {},
        )
        .expect("worker runtime starts");

        let (timer_document, _, _) = status_document();
        let mut timer_runtime =
            ScriptRuntime::new(ScriptLimits::default()).expect("test timer runtime starts");
        timer_runtime
            .bind_document(timer_document)
            .expect("test timer document binds");
        assert_eq!(
            timer_runtime.evaluate("setTimeout(() => {}, 0)"),
            Ok(ScriptValue::Number(1.0))
        );
        let timer = timer_runtime
            .due_timeout()
            .expect("zero-delay timeout is due");
        let submitted = BrowserTask::new(generation, BrowserTaskEvent::Timer { timer });
        assert_eq!(
            worker.submit(submitted),
            PageWorkerSubmitOutcome::UnsupportedInternalTask
        );
        assert!(matches!(
            worker.shutdown(),
            Ok(PageWorkerExit::Shutdown {
                discarded_queued_tasks: 0,
                discarded_active_task: false,
            })
        ));
    }
}
