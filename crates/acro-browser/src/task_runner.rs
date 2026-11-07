use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use acro_dom::{Document, NodeKind, TextInputCaretMove};
use acro_foundation::{MAX_TEXT_INPUT_COMMIT_BYTES, NodeId};
use acro_script::{
    DocumentBindingError, JobPumpStopReason, MAX_JOBS_PER_PUMP, MAX_PENDING_FORM_SUBMISSIONS,
    ScriptBeforeInputDispatchOutcome, ScriptClickDispatchOutcome, ScriptError, ScriptFocusRequest,
    ScriptFocusTransitionDispatchOutcome, ScriptFormSubmissionRequest, ScriptInputType,
    ScriptKeyDownDispatchOutcome, ScriptLimits, ScriptPasteDispatchOutcome, ScriptRuntime,
};

use crate::{
    BrowserKey, BrowserTask, BrowserTaskEvent, BrowserTaskPopOutcome, BrowserTaskPushOutcome,
    BrowserTaskQueue, DocumentSnapshotCaptureOutcome, KeyboardActivationKey,
    LatestDocumentSnapshot, NavigationGeneration,
};

/// Maximum microtasks allowed in one browser-task checkpoint.
pub const MAX_MICROTASKS_PER_CHECKPOINT: usize = 4_096;
/// Caps pending commit payloads at 64,000 logical text bytes per page runner.
const MAX_PENDING_TEXT_COMMITS: usize = 8;

/// Fixed-size page-task dispatch and selection-event queue diagnostics.
///
/// Click and keyboard counts classify the task that dispatched the failing listener. The
/// interruption count is a subset of those errors. Counts saturate instead of wrapping, and no
/// exception text or stack is retained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageDispatchDiagnostics {
    /// Click or double-click dispatch operations that reported a listener or runtime error.
    pub click_dispatch_errors: u64,
    /// Key-down or key-up dispatch operations that reported a listener or runtime error.
    pub keyboard_dispatch_errors: u64,
    /// Other dispatch operations that reported a listener or runtime error.
    pub other_dispatch_errors: u64,
    /// Dispatch operations interrupted by the runtime budget.
    pub interrupted_dispatches: u64,
    /// Selection events dropped after a fixed-capacity queue filled.
    pub select_event_queue_overflows: u64,
    /// Form submission requests dropped after a fixed-capacity queue filled.
    pub form_submission_queue_overflows: u64,
}

impl PageDispatchDiagnostics {
    /// Returns the saturating sum of all error categories.
    #[must_use]
    pub const fn dispatch_error_count(self) -> u64 {
        self.click_dispatch_errors
            .saturating_add(self.keyboard_dispatch_errors)
            .saturating_add(self.other_dispatch_errors)
    }
}

#[derive(Clone, Default)]
pub(crate) struct PageDispatchDiagnosticsHandle {
    state: Arc<PageDispatchDiagnosticState>,
}

#[derive(Default)]
struct PageDispatchDiagnosticState {
    counters: Mutex<PageDispatchDiagnostics>,
    dirty: AtomicBool,
}

impl PageDispatchDiagnosticsHandle {
    pub(crate) fn snapshot(&self) -> PageDispatchDiagnostics {
        *self
            .state
            .counters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn take_dirty(&self) -> bool {
        self.state.dirty.swap(false, Ordering::AcqRel)
    }

    fn record_error(&self, event: BrowserTaskEvent, interrupted: bool) {
        let mut counters = self
            .state
            .counters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let category = match event {
            BrowserTaskEvent::Click { .. }
            | BrowserTaskEvent::ClickWithTextInputCaret { .. }
            | BrowserTaskEvent::ClickWithPosition { .. }
            | BrowserTaskEvent::ClickAndDoubleClick { .. }
            | BrowserTaskEvent::ClickAndDoubleClickWithPosition { .. } => {
                &mut counters.click_dispatch_errors
            }
            BrowserTaskEvent::KeyboardActivate { .. } => &mut counters.click_dispatch_errors,
            BrowserTaskEvent::KeyDown { .. }
            | BrowserTaskEvent::KeyUp { .. }
            | BrowserTaskEvent::TextInput { .. }
            | BrowserTaskEvent::SetTextInputValue { .. }
            | BrowserTaskEvent::PasteText { .. }
            | BrowserTaskEvent::Paste { .. }
            | BrowserTaskEvent::SelectTypeahead { .. } => &mut counters.keyboard_dispatch_errors,
            BrowserTaskEvent::PointerMove { .. }
            | BrowserTaskEvent::PointerDown { .. }
            | BrowserTaskEvent::PointerUp { .. }
            | BrowserTaskEvent::SetTextInputCaret { .. }
            | BrowserTaskEvent::SetTextInputSelection { .. }
            | BrowserTaskEvent::TextareaScroll { .. }
            | BrowserTaskEvent::Select { .. }
            | BrowserTaskEvent::FocusTransition { .. }
            | BrowserTaskEvent::Timer { .. } => &mut counters.other_dispatch_errors,
        };
        let category_changed = increment_saturating(category);
        let interruption_changed =
            interrupted && increment_saturating(&mut counters.interrupted_dispatches);
        let changed = category_changed || interruption_changed;
        if changed {
            self.state.dirty.store(true, Ordering::Release);
        }
    }

    fn record_select_event_queue_overflows(&self, count: u64) {
        if count == 0 {
            return;
        }
        let mut counters = self
            .state
            .counters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next = counters.select_event_queue_overflows.saturating_add(count);
        let changed = next != counters.select_event_queue_overflows;
        counters.select_event_queue_overflows = next;
        if changed {
            self.state.dirty.store(true, Ordering::Release);
        }
    }

    fn record_form_submission_queue_overflows(&self, count: u64) {
        if count == 0 {
            return;
        }
        let mut counters = self
            .state
            .counters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next = counters
            .form_submission_queue_overflows
            .saturating_add(count);
        let changed = next != counters.form_submission_queue_overflows;
        counters.form_submission_queue_overflows = next;
        if changed {
            self.state.dirty.store(true, Ordering::Release);
        }
    }
}

fn increment_saturating(counter: &mut u64) -> bool {
    let next = counter.saturating_add(1);
    let changed = next != *counter;
    *counter = next;
    changed
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TaskCheckpoint {
    task: BrowserTask,
    jobs_attempted: usize,
}

/// Failure while creating the trusted-fixture runtime for a page task runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageTaskRunnerInitError {
    /// The bounded JavaScript runtime could not be created.
    Runtime(ScriptError),
    /// The initial document could not be bound to the runtime.
    Document(DocumentBindingError),
}

/// Result of adding a task to a page runner.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageTaskEnqueueOutcome {
    /// The queue accepted or coalesced the task.
    Queued(BrowserTaskPushOutcome),
    /// The script runtime has retired and cannot receive more page work.
    RuntimeRetired,
}

/// Why a page's script runtime was retired after a task checkpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskRuntimeRetirementReason {
    /// A pending JavaScript job threw an exception.
    JobException,
    /// A pending JavaScript job exhausted its interrupt-check budget.
    Interrupted,
    /// Pending microtasks remained after the checkpoint reached 4,096 jobs.
    CheckpointLimit,
    /// The bounded script job pump rejected its request.
    PumpError(ScriptError),
}

/// Observable result of advancing one page task or its microtask checkpoint.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageTaskRunOutcome {
    /// No task was available and no checkpoint is active.
    Idle,
    /// The current task's checkpoint still has jobs and must resume before another task.
    MicrotasksPending {
        task: BrowserTask,
        /// Total jobs attempted for this task across all slices.
        jobs_attempted: usize,
    },
    /// The current task and its microtask checkpoint have completed.
    CheckpointComplete {
        task: BrowserTask,
        /// Total jobs attempted for this task across all slices.
        jobs_attempted: usize,
    },
    /// Script execution stopped and queued page work was discarded.
    RuntimeRetired {
        task: BrowserTask,
        reason: TaskRuntimeRetirementReason,
        /// Total jobs attempted for this task across all slices.
        jobs_attempted: usize,
        discarded_tasks: usize,
        document_preserved: bool,
    },
    /// The page generation changed; queued and in-flight work was discarded.
    StaleGeneration {
        discarded_tasks: usize,
        document_preserved: bool,
    },
    /// The runtime was retired by an earlier turn and no longer accepts tasks.
    Retired,
}

/// Information returned by a host event-dispatch callback to the page task runner.
#[must_use]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageTaskDispatchOutcome {
    /// Detailed click result when the callback dispatched a cancelable click.
    pub click: Option<ScriptClickDispatchOutcome>,
    /// Detailed keydown result when the callback dispatched a cancelable keydown.
    pub keydown: Option<ScriptKeyDownDispatchOutcome>,
    /// Result when the runner dispatched an owner focus transition.
    pub focus_transition: Option<ScriptFocusTransitionDispatchOutcome>,
    /// Script dispatch error, separate from detailed click/keydown listener-error bits;
    /// interruption retires the task, while other errors do not imply cancellation.
    pub script_error: Option<ScriptError>,
}

#[derive(Default)]
struct PendingTextCommit {
    commit_id: u64,
    target: Option<NodeId>,
    kind: Option<PendingTextCommitKind>,
    chunk_count: u8,
    next_chunk_index: u8,
    text: String,
    active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingTextCommitKind {
    TextInput,
    SetTextInputValue,
    PasteText,
    SelectTypeahead,
}

struct TextCommitChunk<'a> {
    target: NodeId,
    text: &'a str,
    commit_id: u64,
    chunk_index: u8,
    chunk_count: u8,
    kind: PendingTextCommitKind,
    allow_new_commit: bool,
}

impl PendingTextCommit {
    fn reset(&mut self) {
        self.target = None;
        self.kind = None;
        self.chunk_count = 0;
        self.next_chunk_index = 0;
        self.text.clear();
        self.active = false;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TextInputCommitOutcome {
    paste_event: Option<ScriptPasteDispatchOutcome>,
    before_input: Option<ScriptBeforeInputDispatchOutcome>,
    script_error: Option<ScriptError>,
    input_script_error: Option<ScriptError>,
}

struct PendingFormSubmissionRequests {
    entries: [Option<ScriptFormSubmissionRequest>; MAX_PENDING_FORM_SUBMISSIONS],
    head: usize,
    len: usize,
}

impl PendingFormSubmissionRequests {
    const fn new() -> Self {
        Self {
            entries: [None; MAX_PENDING_FORM_SUBMISSIONS],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, request: ScriptFormSubmissionRequest) -> bool {
        if self.len == MAX_PENDING_FORM_SUBMISSIONS {
            return false;
        }
        let tail = (self.head + self.len) % MAX_PENDING_FORM_SUBMISSIONS;
        self.entries[tail] = Some(request);
        self.len += 1;
        true
    }

    fn drain(&mut self, mut enqueue: impl FnMut(ScriptFormSubmissionRequest) -> bool) -> u64 {
        let mut rejected = 0u64;
        while self.len > 0 {
            let request = self.entries[self.head]
                .take()
                .expect("every pending form submission slot contains a request");
            self.head = (self.head + 1) % MAX_PENDING_FORM_SUBMISSIONS;
            self.len -= 1;
            if !enqueue(request) {
                rejected = rejected.saturating_add(1);
            }
        }
        self.head = 0;
        rejected
    }
}

fn is_editable_supported_text_input_target(runtime: &ScriptRuntime, target: NodeId) -> bool {
    matches!(
        runtime.with_document(|document| {
            document.text_input_caret_offset(target).is_some()
                && document.text_control_is_read_only(target) == Some(false)
                && document.supported_form_control_is_disabled(target) == Some(false)
        }),
        Ok(true)
    )
}

fn is_textarea_target(runtime: &ScriptRuntime, target: NodeId) -> bool {
    matches!(
        runtime.with_document(|document| {
            matches!(
                document.node(target).map(|node| node.kind()),
                Some(NodeKind::Element(element))
                    if element.tag_name.eq_ignore_ascii_case("textarea")
            )
        }),
        Ok(true)
    )
}

fn set_click_caret(runtime: &mut ScriptRuntime, target: NodeId, offset: u32) {
    let changed = matches!(
        runtime.with_document_mut(|document| {
            document.set_text_input_caret_offset(target, offset as usize)
        }),
        Ok(Ok(true))
    );
    if changed {
        runtime.queue_select_event(target);
    }
}

fn is_label_element(document: &Document, target: NodeId) -> bool {
    matches!(
        document.node(target).map(|node| node.kind()),
        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("label")
    )
}

fn disclosure_summary_activation_owner(document: &Document, target: NodeId) -> Option<NodeId> {
    let mut current = Some(target);
    while let Some(node_id) = current {
        let node = document.node(node_id)?;
        if let NodeKind::Element(element) = node.kind() {
            if element.tag_name.eq_ignore_ascii_case("summary") {
                return document.summary_details_owner(node_id);
            }
            let has_href = element
                .attributes
                .iter()
                .any(|attribute| attribute.name.eq_ignore_ascii_case("href"));
            if (element.tag_name.eq_ignore_ascii_case("a") && has_href)
                || ["button", "input", "label", "select", "textarea"]
                    .iter()
                    .any(|tag| element.tag_name.eq_ignore_ascii_case(tag))
            {
                return None;
            }
        }
        current = node.parent();
    }
    None
}

fn clicked_select_option(document: &Document, target: NodeId) -> Option<(NodeId, i32)> {
    let option = document.node(target)?;
    let NodeKind::Element(element) = option.kind() else {
        return None;
    };
    if !element.tag_name.eq_ignore_ascii_case("option") {
        return None;
    }
    let parent_id = option.parent()?;
    let parent = document.node(parent_id)?;
    let NodeKind::Element(parent_element) = parent.kind() else {
        return None;
    };
    let select = if parent_element.tag_name.eq_ignore_ascii_case("select") {
        parent_id
    } else if parent_element.tag_name.eq_ignore_ascii_case("optgroup") {
        parent.parent()?
    } else {
        return None;
    };
    if document.select_is_listbox(select) != Some(true)
        && document.select_is_display_size_one(select) != Some(true)
    {
        return None;
    }
    if document.option_is_disabled(target)? {
        return None;
    }
    let index = document
        .single_select_options(select)?
        .position(|option_id| option_id == target)?;
    Some((select, i32::try_from(index).ok()?))
}

fn select_option_key_index(document: &Document, select: NodeId, option: NodeId) -> Option<i32> {
    if document.select_is_display_size_one(select) != Some(true)
        || document.is_within_disabled_supported_form_control(select)
    {
        return None;
    }
    let (option_select, index) = clicked_select_option(document, option)?;
    (option_select == select).then_some(index)
}

fn select_key_option_index(document: &Document, select: NodeId, key: BrowserKey) -> Option<i32> {
    if document.select_is_listbox(select) != Some(true)
        && document.select_is_display_size_one(select) != Some(true)
    {
        return None;
    }
    let selected_index = document.select_selected_index(select)?;
    match key {
        BrowserKey::ArrowDown | BrowserKey::ArrowUp | BrowserKey::Home | BrowserKey::End => {}
        _ => return None,
    }
    let mut first_enabled = None;
    let mut previous_enabled = None;
    let mut next_enabled = None;
    let mut last_enabled = None;
    for (index, option_id) in document.single_select_options(select)?.enumerate() {
        if document.option_is_disabled(option_id)? {
            continue;
        }
        let index = i32::try_from(index).ok()?;
        first_enabled.get_or_insert(index);
        last_enabled = Some(index);
        if index < selected_index {
            previous_enabled = Some(index);
        } else if index > selected_index && next_enabled.is_none() {
            next_enabled = Some(index);
        }
    }
    match key {
        BrowserKey::Home => first_enabled,
        BrowserKey::End => last_enabled,
        BrowserKey::ArrowDown if selected_index < 0 => first_enabled,
        BrowserKey::ArrowDown => next_enabled,
        BrowserKey::ArrowUp if selected_index < 0 => last_enabled,
        BrowserKey::ArrowUp => previous_enabled,
        _ => None,
    }
}

fn select_typeahead_option_index(document: &Document, select: NodeId, prefix: &str) -> Option<i32> {
    if prefix.is_empty()
        || (document.select_is_listbox(select) != Some(true)
            && document.select_is_display_size_one(select) != Some(true))
    {
        return None;
    }
    let selected_index = document.select_selected_index(select)?;
    let pass_count = if selected_index < 0 { 1 } else { 2 };
    for pass in 0..pass_count {
        for (index, option_id) in document.single_select_options(select)?.enumerate() {
            let index = i32::try_from(index).ok()?;
            let in_search_range = if selected_index < 0 {
                true
            } else if pass == 0 {
                index > selected_index
            } else {
                index <= selected_index
            };
            if !in_search_range {
                continue;
            }
            if document.option_is_disabled(option_id)? {
                continue;
            }
            if document.option_label_starts_with(option_id, prefix) == Some(true) {
                return Some(index);
            }
        }
    }
    None
}

fn set_select_selection_if_changed(
    runtime: &mut ScriptRuntime,
    select: NodeId,
    selected_index: i32,
) -> Option<NodeId> {
    matches!(
        runtime.with_document_mut(|document| {
            if document.select_selected_index(select) == Some(selected_index) {
                return Ok(false);
            }
            document.set_select_selected_index(select, selected_index)
        }),
        Ok(Ok(true))
    )
    .then_some(select)
}

fn insert_complete_text(
    runtime: &mut ScriptRuntime,
    target: NodeId,
    text: &str,
) -> TextInputCommitOutcome {
    insert_complete_text_with_input_type(runtime, target, text, ScriptInputType::InsertText)
}

fn insert_complete_text_with_input_type(
    runtime: &mut ScriptRuntime,
    target: NodeId,
    text: &str,
    input_type: ScriptInputType,
) -> TextInputCommitOutcome {
    if !is_editable_supported_text_input_target(runtime, target) {
        return TextInputCommitOutcome::default();
    }
    let paste_event = if input_type == ScriptInputType::InsertFromPaste {
        match runtime.dispatch_paste_event(target) {
            Ok(outcome) if outcome.default_prevented => {
                return TextInputCommitOutcome {
                    paste_event: Some(outcome),
                    ..TextInputCommitOutcome::default()
                };
            }
            Ok(outcome) => Some(outcome),
            Err(script_error) => {
                return TextInputCommitOutcome {
                    paste_event: Some(ScriptPasteDispatchOutcome::default()),
                    script_error: Some(script_error),
                    ..TextInputCommitOutcome::default()
                };
            }
        }
    } else {
        None
    };
    let event_data = match input_type {
        ScriptInputType::InsertLineBreak => None,
        _ => Some(text),
    };
    let before_input = match runtime.dispatch_before_input(target, event_data, input_type) {
        Ok(before_input) => before_input,
        Err(script_error) => {
            return TextInputCommitOutcome {
                paste_event,
                script_error: Some(script_error),
                ..TextInputCommitOutcome::default()
            };
        }
    };
    if before_input.default_prevented || !is_editable_supported_text_input_target(runtime, target) {
        return TextInputCommitOutcome {
            paste_event,
            before_input: Some(before_input),
            ..TextInputCommitOutcome::default()
        };
    }
    let changed = matches!(
        runtime.with_document_mut(|document| {
            document.insert_text_input_value_at_caret(target, text)
        }),
        Ok(Ok(true))
    );
    let input_script_error = if changed {
        runtime
            .dispatch_input_for_text_edit(target, event_data, input_type)
            .err()
    } else {
        None
    };
    TextInputCommitOutcome {
        paste_event,
        before_input: Some(before_input),
        script_error: None,
        input_script_error,
    }
}

fn replace_complete_text_input_value(
    runtime: &mut ScriptRuntime,
    target: NodeId,
    text: &str,
) -> TextInputCommitOutcome {
    if !is_editable_supported_text_input_target(runtime, target) {
        return TextInputCommitOutcome::default();
    }
    if runtime
        .with_document(|document| document.text_input_value_cow(target).as_deref() == Some(text))
        .unwrap_or(false)
    {
        return TextInputCommitOutcome::default();
    }
    let before_input = match runtime.dispatch_before_input(
        target,
        Some(text),
        ScriptInputType::InsertReplacementText,
    ) {
        Ok(before_input) => before_input,
        Err(script_error) => {
            return TextInputCommitOutcome {
                script_error: Some(script_error),
                ..TextInputCommitOutcome::default()
            };
        }
    };
    if before_input.default_prevented || !is_editable_supported_text_input_target(runtime, target) {
        return TextInputCommitOutcome {
            before_input: Some(before_input),
            ..TextInputCommitOutcome::default()
        };
    }
    let changed = matches!(
        runtime.with_document_mut(|document| {
            if document.text_input_value_cow(target).as_deref() == Some(text) {
                return Ok(false);
            }
            document.set_text_input_value(target, text)
        }),
        Ok(Ok(true))
    );
    let input_script_error = if changed {
        runtime
            .dispatch_input_for_text_edit(
                target,
                Some(text),
                ScriptInputType::InsertReplacementText,
            )
            .err()
    } else {
        None
    };
    TextInputCommitOutcome {
        before_input: Some(before_input),
        input_script_error,
        ..TextInputCommitOutcome::default()
    }
}

#[derive(Default)]
struct PendingTextCommits {
    commits: [PendingTextCommit; MAX_PENDING_TEXT_COMMITS],
}

impl PendingTextCommits {
    fn insert_chunk<T>(
        &mut self,
        chunk: TextCommitChunk<'_>,
        apply: impl FnOnce(NodeId, &str) -> T,
    ) -> Option<T> {
        let matching_slot = self
            .commits
            .iter()
            .position(|pending| pending.active && pending.commit_id == chunk.commit_id);
        if chunk.chunk_count == 1 {
            self.remove(chunk.commit_id);
            return chunk
                .allow_new_commit
                .then(|| apply(chunk.target, chunk.text));
        }

        if chunk.chunk_index == 0 {
            if !chunk.allow_new_commit || chunk.text.len() > MAX_TEXT_INPUT_COMMIT_BYTES {
                if let Some(slot) = matching_slot {
                    self.commits[slot].reset();
                }
                return None;
            }
            let slot = matching_slot
                .or_else(|| self.commits.iter().position(|pending| !pending.active))?;
            let pending = &mut self.commits[slot];
            pending.reset();
            if pending.text.capacity() < MAX_TEXT_INPUT_COMMIT_BYTES
                && pending
                    .text
                    .try_reserve_exact(MAX_TEXT_INPUT_COMMIT_BYTES)
                    .is_err()
            {
                return None;
            }
            pending.commit_id = chunk.commit_id;
            pending.target = Some(chunk.target);
            pending.kind = Some(chunk.kind);
            pending.chunk_count = chunk.chunk_count;
            pending.next_chunk_index = 1;
            pending.text.push_str(chunk.text);
            pending.active = true;
            return None;
        }

        let slot = matching_slot?;
        let pending = &mut self.commits[slot];
        if pending.kind != Some(chunk.kind)
            || pending.target != Some(chunk.target)
            || pending.chunk_count != chunk.chunk_count
            || pending.next_chunk_index != chunk.chunk_index
            || pending.text.len().saturating_add(chunk.text.len()) > MAX_TEXT_INPUT_COMMIT_BYTES
        {
            pending.reset();
            return None;
        }
        pending.text.push_str(chunk.text);
        pending.next_chunk_index += 1;

        if pending.next_chunk_index != pending.chunk_count {
            return None;
        }
        let result = apply(chunk.target, pending.text.as_str());
        pending.reset();
        Some(result)
    }

    fn clear(&mut self) {
        for commit in &mut self.commits {
            commit.reset();
        }
    }

    fn remove(&mut self, commit_id: u64) {
        if let Some(pending) = self
            .commits
            .iter_mut()
            .find(|pending| pending.active && pending.commit_id == commit_id)
        {
            pending.reset();
        }
    }
}

impl From<()> for PageTaskDispatchOutcome {
    fn from((): ()) -> Self {
        Self::default()
    }
}

impl From<Result<ScriptClickDispatchOutcome, ScriptError>> for PageTaskDispatchOutcome {
    fn from(result: Result<ScriptClickDispatchOutcome, ScriptError>) -> Self {
        match result {
            Ok(click) => Self {
                click: Some(click),
                keydown: None,
                focus_transition: None,
                script_error: None,
            },
            Err(script_error) => Self {
                click: None,
                keydown: None,
                focus_transition: None,
                script_error: Some(script_error),
            },
        }
    }
}

impl From<Result<ScriptKeyDownDispatchOutcome, ScriptError>> for PageTaskDispatchOutcome {
    fn from(result: Result<ScriptKeyDownDispatchOutcome, ScriptError>) -> Self {
        match result {
            Ok(keydown) => Self {
                click: None,
                keydown: Some(keydown),
                focus_transition: None,
                script_error: None,
            },
            Err(script_error) => Self {
                click: None,
                keydown: None,
                focus_transition: None,
                script_error: Some(script_error),
            },
        }
    }
}

impl From<Result<bool, ScriptError>> for PageTaskDispatchOutcome {
    fn from(result: Result<bool, ScriptError>) -> Self {
        Self {
            click: None,
            keydown: None,
            focus_transition: None,
            script_error: result.err(),
        }
    }
}

impl From<Result<ScriptFocusTransitionDispatchOutcome, ScriptError>> for PageTaskDispatchOutcome {
    fn from(result: Result<ScriptFocusTransitionDispatchOutcome, ScriptError>) -> Self {
        match result {
            Ok(focus_transition) => Self {
                focus_transition: Some(focus_transition),
                ..Self::default()
            },
            Err(script_error) => Self {
                script_error: Some(script_error),
                ..Self::default()
            },
        }
    }
}

/// Owner-thread runner that completes each task's bounded microtask checkpoint before advancing.
///
/// The caller must keep this runner on a dedicated thread with at least a 2 MiB native stack.
/// This type is a scheduler primitive; it does not create a worker, connect native input, or
/// install page event listeners.
pub struct PageTaskRunner {
    generation: NavigationGeneration,
    queue: BrowserTaskQueue,
    select_event_sink: Option<Box<dyn FnMut(BrowserTask) -> bool + Send>>,
    runtime: Option<ScriptRuntime>,
    retired_document: Option<Document>,
    checkpoint: Option<TaskCheckpoint>,
    pending_text_commits: PendingTextCommits,
    pending_form_submissions: PendingFormSubmissionRequests,
    form_submission_defaults_enabled: bool,
    pending_select_typeahead: Option<NodeId>,
    prevented_keyboard_activation: Option<(NodeId, KeyboardActivationKey)>,
    dispatch_diagnostics: PageDispatchDiagnosticsHandle,
}

impl PageTaskRunner {
    /// Creates a page-scoped runner and binds its initial document to a trusted-fixture runtime.
    pub fn new(
        generation: NavigationGeneration,
        document: Document,
        limits: ScriptLimits,
    ) -> Result<Self, PageTaskRunnerInitError> {
        Self::new_with_dispatch_diagnostics(
            generation,
            document,
            limits,
            PageDispatchDiagnosticsHandle::default(),
        )
    }

    pub(crate) fn new_with_dispatch_diagnostics(
        generation: NavigationGeneration,
        document: Document,
        limits: ScriptLimits,
        dispatch_diagnostics: PageDispatchDiagnosticsHandle,
    ) -> Result<Self, PageTaskRunnerInitError> {
        let mut runtime = ScriptRuntime::new(limits).map_err(PageTaskRunnerInitError::Runtime)?;
        runtime
            .bind_document(document)
            .map_err(PageTaskRunnerInitError::Document)?;
        Ok(Self {
            generation,
            queue: BrowserTaskQueue::new(generation),
            select_event_sink: None,
            runtime: Some(runtime),
            retired_document: None,
            checkpoint: None,
            pending_text_commits: PendingTextCommits::default(),
            pending_form_submissions: PendingFormSubmissionRequests::new(),
            form_submission_defaults_enabled: false,
            pending_select_typeahead: None,
            prevented_keyboard_activation: None,
            dispatch_diagnostics,
        })
    }

    /// Returns bounded counts of errors reported by event-listener dispatch.
    #[must_use]
    pub fn dispatch_diagnostics(&self) -> PageDispatchDiagnostics {
        self.dispatch_diagnostics.snapshot()
    }

    pub(crate) fn take_dispatch_diagnostics_dirty(&self) -> bool {
        self.dispatch_diagnostics.take_dirty()
    }

    /// Drains form defaults retained while completing bounded script checkpoints.
    pub fn drain_pending_form_submissions(
        &mut self,
        enqueue: impl FnMut(ScriptFormSubmissionRequest) -> bool,
    ) -> u64 {
        let overflow_count = self.pending_form_submissions.drain(enqueue);
        self.dispatch_diagnostics
            .record_form_submission_queue_overflows(overflow_count);
        overflow_count
    }

    /// Enables trusted-fixture pointer and keyboard submit defaults for this page generation.
    pub fn set_form_submission_defaults_enabled(&mut self, enabled: bool) {
        self.form_submission_defaults_enabled = enabled;
    }

    /// Enqueues one input task for this page generation.
    pub fn enqueue(&mut self, task: BrowserTask) -> PageTaskEnqueueOutcome {
        if self.runtime.is_none() {
            return PageTaskEnqueueOutcome::RuntimeRetired;
        }
        PageTaskEnqueueOutcome::Queued(self.queue.push(task))
    }

    pub(crate) fn set_select_event_sink(
        &mut self,
        sink: impl FnMut(BrowserTask) -> bool + Send + 'static,
    ) {
        self.select_event_sink = Some(Box::new(sink));
    }

    /// Advances one synchronous task or one bounded slice of its microtask checkpoint.
    ///
    /// `dispatch` runs once for each dequeued task except user tasks targeting disabled supported
    /// controls or their descendants, prevented keyboard-activation clicks, text-input and select
    /// type-ahead tasks, text-input position tasks and internally dispatched selection tasks.
    /// Complete text-input commits dispatch `beforeinput` through the runtime, then apply the edit
    /// and dispatch `input` when the value changes. Both events remain on the runner thread; the host
    /// callback does not receive text-input or select type-ahead tasks. While a checkpoint
    /// remains pending, later calls pump that checkpoint without dequeuing or dispatching another
    /// task. Its return value may be `()` for legacy dispatch or a
    /// [`PageTaskDispatchOutcome`] for script event results.
    pub fn run_next<DispatchOutcome>(
        &mut self,
        current_generation: NavigationGeneration,
        mut dispatch: impl FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome,
    ) -> PageTaskRunOutcome
    where
        DispatchOutcome: Into<PageTaskDispatchOutcome>,
    {
        if current_generation != self.generation {
            let active_task = self.checkpoint.take().is_some();
            let discarded_tasks = self.queue.retire() + usize::from(active_task);
            self.prevented_keyboard_activation = None;
            let document_preserved = self.retire_runtime();
            return PageTaskRunOutcome::StaleGeneration {
                discarded_tasks,
                document_preserved,
            };
        }

        if self.runtime.is_none() {
            return PageTaskRunOutcome::Retired;
        }

        if self.checkpoint.is_none() {
            let task = match self.queue.pop(current_generation) {
                BrowserTaskPopOutcome::Task(task) => task,
                BrowserTaskPopOutcome::Empty => return PageTaskRunOutcome::Idle,
                BrowserTaskPopOutcome::StaleGeneration { discarded_tasks } => {
                    let document_preserved = self.retire_runtime();
                    return PageTaskRunOutcome::StaleGeneration {
                        discarded_tasks,
                        document_preserved,
                    };
                }
            };
            let suppress_keyboard_activation = self.prepare_keyboard_activation(task.event());
            let select_typeahead_target = match task.event() {
                BrowserTaskEvent::SelectTypeahead { target, .. } => self
                    .pending_select_typeahead
                    .take()
                    .filter(|pending_target| *pending_target == target)
                    .map(|_| target),
                _ => {
                    self.pending_select_typeahead = None;
                    None
                }
            };
            if !matches!(
                task.event(),
                BrowserTaskEvent::TextInput { .. }
                    | BrowserTaskEvent::SetTextInputValue { .. }
                    | BrowserTaskEvent::PasteText { .. }
                    | BrowserTaskEvent::Paste { .. }
                    | BrowserTaskEvent::SelectTypeahead { .. }
            ) {
                self.pending_text_commits.clear();
            }
            let click_target = match task.event() {
                BrowserTaskEvent::Click { target }
                | BrowserTaskEvent::ClickWithTextInputCaret { target, .. }
                | BrowserTaskEvent::ClickWithPosition { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. } => Some(target),
                BrowserTaskEvent::KeyboardActivate { target, .. }
                    if !suppress_keyboard_activation =>
                {
                    Some(target)
                }
                _ => None,
            };
            let label_click_target = match task.event() {
                BrowserTaskEvent::Click { target }
                | BrowserTaskEvent::ClickWithPosition { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
                    if self
                        .runtime
                        .as_ref()
                        .expect("an active runner owns a script runtime")
                        .with_document(|document| is_label_element(document, target))
                        .unwrap_or(false) =>
                {
                    Some(target)
                }
                _ => None,
            };
            let form_control_target = match task.event() {
                BrowserTaskEvent::Click { target }
                | BrowserTaskEvent::ClickWithTextInputCaret { target, .. }
                | BrowserTaskEvent::ClickWithPosition { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
                | BrowserTaskEvent::KeyboardActivate { target, .. }
                | BrowserTaskEvent::KeyDown { target, .. }
                | BrowserTaskEvent::KeyUp { target, .. }
                | BrowserTaskEvent::PointerMove { target, .. }
                | BrowserTaskEvent::PointerDown { target, .. }
                | BrowserTaskEvent::PointerUp { target, .. }
                | BrowserTaskEvent::SetTextInputCaret { target, .. }
                | BrowserTaskEvent::SetTextInputSelection { target, .. }
                | BrowserTaskEvent::TextareaScroll { target, .. }
                | BrowserTaskEvent::TextInput { target, .. }
                | BrowserTaskEvent::SetTextInputValue { target, .. }
                | BrowserTaskEvent::PasteText { target, .. }
                | BrowserTaskEvent::Paste { target }
                | BrowserTaskEvent::SelectTypeahead { target, .. } => Some(target),
                BrowserTaskEvent::Select { .. }
                | BrowserTaskEvent::FocusTransition { .. }
                | BrowserTaskEvent::Timer { .. } => None,
            };
            let disabled_form_control_task = form_control_target.is_some_and(|target| {
                matches!(
                    self.runtime
                        .as_ref()
                        .expect("an active runner owns a script runtime")
                        .with_document(|document| {
                            document.is_within_disabled_supported_form_control(target)
                        }),
                    Ok(true)
                )
            });
            let non_editable_text_input_task = match task.event() {
                BrowserTaskEvent::TextInput { target, .. }
                | BrowserTaskEvent::SetTextInputValue { target, .. }
                | BrowserTaskEvent::PasteText { target, .. }
                | BrowserTaskEvent::Paste { target } => !is_editable_supported_text_input_target(
                    self.runtime
                        .as_ref()
                        .expect("an active runner owns a script runtime"),
                    target,
                ),
                _ => false,
            };
            if disabled_form_control_task || non_editable_text_input_task {
                if let BrowserTaskEvent::TextInput { commit_id, .. }
                | BrowserTaskEvent::SetTextInputValue { commit_id, .. }
                | BrowserTaskEvent::PasteText { commit_id, .. }
                | BrowserTaskEvent::SelectTypeahead { commit_id, .. } = task.event()
                {
                    self.pending_text_commits.remove(commit_id);
                }
                self.checkpoint = Some(TaskCheckpoint {
                    task,
                    jobs_attempted: 0,
                });
                return self.pump_checkpoint_slice();
            }
            let runtime = self
                .runtime
                .as_mut()
                .expect("an active runner owns a script runtime");
            if let BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines,
                maximum_top_visual_line,
            } = task.event()
            {
                let _ = runtime.with_document_mut(|document| {
                    document.scroll_textarea_visual_lines_by(
                        target,
                        delta_visual_lines,
                        maximum_top_visual_line as usize,
                    )
                });
            }
            let mut activation_target =
                click_target.filter(|target| label_click_target != Some(*target));
            let mut checkbox_activation = if let Some(target) = activation_target {
                match runtime.with_document_mut(|document| document.pre_activate_checkbox(target)) {
                    Ok(Ok(activation)) => activation,
                    _ => None,
                }
            } else {
                None
            };
            let mut radio_activation = if let Some(target) = activation_target {
                match runtime.with_document_mut(|document| document.pre_activate_radio(target)) {
                    Ok(Ok(activation)) => activation,
                    _ => None,
                }
            } else {
                None
            };
            let mut activated_checkable =
                checkbox_activation.is_some() || radio_activation.is_some();
            let text_input_commit = match task.event() {
                BrowserTaskEvent::TextInput {
                    target,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                } => self
                    .pending_text_commits
                    .insert_chunk(
                        TextCommitChunk {
                            target,
                            text: text.as_str(),
                            commit_id,
                            chunk_index,
                            chunk_count,
                            kind: PendingTextCommitKind::TextInput,
                            allow_new_commit: true,
                        },
                        |target, text| insert_complete_text(runtime, target, text),
                    )
                    .unwrap_or_default(),
                BrowserTaskEvent::SetTextInputValue {
                    target,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                } => self
                    .pending_text_commits
                    .insert_chunk(
                        TextCommitChunk {
                            target,
                            text: text.as_str(),
                            commit_id,
                            chunk_index,
                            chunk_count,
                            kind: PendingTextCommitKind::SetTextInputValue,
                            allow_new_commit: true,
                        },
                        |target, text| replace_complete_text_input_value(runtime, target, text),
                    )
                    .unwrap_or_default(),
                BrowserTaskEvent::PasteText {
                    target,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                } => self
                    .pending_text_commits
                    .insert_chunk(
                        TextCommitChunk {
                            target,
                            text: text.as_str(),
                            commit_id,
                            chunk_index,
                            chunk_count,
                            kind: PendingTextCommitKind::PasteText,
                            allow_new_commit: true,
                        },
                        |target, text| {
                            insert_complete_text_with_input_type(
                                runtime,
                                target,
                                text,
                                ScriptInputType::InsertFromPaste,
                            )
                        },
                    )
                    .unwrap_or_default(),
                BrowserTaskEvent::Paste { target } => match runtime.dispatch_paste_event(target) {
                    Ok(outcome) => TextInputCommitOutcome {
                        paste_event: Some(outcome),
                        ..TextInputCommitOutcome::default()
                    },
                    Err(script_error) => TextInputCommitOutcome {
                        paste_event: Some(ScriptPasteDispatchOutcome::default()),
                        script_error: Some(script_error),
                        ..TextInputCommitOutcome::default()
                    },
                },
                _ => TextInputCommitOutcome::default(),
            };
            let is_text_input_task = matches!(
                task.event(),
                BrowserTaskEvent::TextInput { .. }
                    | BrowserTaskEvent::SetTextInputValue { .. }
                    | BrowserTaskEvent::PasteText { .. }
                    | BrowserTaskEvent::Paste { .. }
            );
            let is_select_typeahead_task =
                matches!(task.event(), BrowserTaskEvent::SelectTypeahead { .. });
            let select_typeahead_change = if let BrowserTaskEvent::SelectTypeahead {
                target,
                text,
                commit_id,
                chunk_index,
                chunk_count,
            } = task.event()
            {
                self.pending_text_commits
                    .insert_chunk(
                        TextCommitChunk {
                            target,
                            text: text.as_str(),
                            commit_id,
                            chunk_index,
                            chunk_count,
                            kind: PendingTextCommitKind::SelectTypeahead,
                            allow_new_commit: select_typeahead_target == Some(target),
                        },
                        |target, prefix| {
                            runtime
                                .with_document(|document| {
                                    select_typeahead_option_index(document, target, prefix)
                                        .map(|index| (target, index))
                                })
                                .ok()
                                .flatten()
                        },
                    )
                    .flatten()
            } else {
                None
            };
            let text_input_listener_error = text_input_commit
                .paste_event
                .is_some_and(|outcome| outcome.listener_error)
                || text_input_commit
                    .before_input
                    .is_some_and(|outcome| outcome.listener_error);
            if text_input_commit.script_error.is_some() || text_input_listener_error {
                let interrupted = text_input_commit.script_error == Some(ScriptError::Interrupted);
                self.dispatch_diagnostics
                    .record_error(task.event(), interrupted);
                if interrupted {
                    return self.retire_for_task_failure(
                        task,
                        0,
                        TaskRuntimeRetirementReason::Interrupted,
                    );
                }
            }
            if let Some(error) = text_input_commit.input_script_error {
                let interrupted = error == ScriptError::Interrupted;
                self.dispatch_diagnostics
                    .record_error(task.event(), interrupted);
                if interrupted {
                    return self.retire_for_task_failure(
                        task,
                        0,
                        TaskRuntimeRetirementReason::Interrupted,
                    );
                }
            }
            let is_text_input_position_task = matches!(
                task.event(),
                BrowserTaskEvent::SetTextInputCaret { .. }
                    | BrowserTaskEvent::SetTextInputSelection { .. }
            );
            let double_click_target = match task.event() {
                BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. } => Some(target),
                _ => None,
            };
            let dispatch_task = match task.event() {
                BrowserTaskEvent::ClickWithTextInputCaret { target, offset } => {
                    set_click_caret(runtime, target, offset);
                    BrowserTask::new(task.generation(), BrowserTaskEvent::Click { target })
                }
                BrowserTaskEvent::ClickAndDoubleClick {
                    target,
                    caret_offset,
                } => {
                    if let Some(offset) = caret_offset {
                        set_click_caret(runtime, target, offset);
                    }
                    task
                }
                BrowserTaskEvent::ClickWithPosition {
                    target,
                    caret_offset,
                    ..
                }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition {
                    target,
                    caret_offset,
                    ..
                } => {
                    if let Some(offset) = caret_offset {
                        set_click_caret(runtime, target, offset);
                    }
                    task
                }
                _ => task,
            };
            let dispatch_outcome = match task.event() {
                BrowserTaskEvent::Timer { timer } => runtime
                    .dispatch_timeout(timer)
                    .map(|_| PageTaskDispatchOutcome::default())
                    .unwrap_or_else(|error| PageTaskDispatchOutcome {
                        script_error: Some(error),
                        ..PageTaskDispatchOutcome::default()
                    }),
                BrowserTaskEvent::Select { target } => runtime
                    .dispatch_select_event(target)
                    .map(|_| PageTaskDispatchOutcome::default())
                    .unwrap_or_else(|error| PageTaskDispatchOutcome {
                        script_error: Some(error),
                        ..PageTaskDispatchOutcome::default()
                    }),
                BrowserTaskEvent::FocusTransition {
                    owner_focus_revision,
                    ..
                } if !runtime.is_document_focus_owner_revision_current(owner_focus_revision) => {
                    PageTaskDispatchOutcome::default()
                }
                _ if suppress_keyboard_activation
                    || is_text_input_task
                    || is_select_typeahead_task
                    || is_text_input_position_task =>
                {
                    PageTaskDispatchOutcome::default()
                }
                _ => dispatch(dispatch_task, runtime).into(),
            };
            let click_listener_error = dispatch_outcome
                .click
                .is_some_and(|click| click.listener_error);
            let keydown_listener_error = dispatch_outcome
                .keydown
                .is_some_and(|keydown| keydown.listener_error);
            let focus_listener_error = dispatch_outcome
                .focus_transition
                .is_some_and(|transition| transition.listener_error);
            if dispatch_outcome.script_error.is_some()
                || click_listener_error
                || keydown_listener_error
                || focus_listener_error
            {
                self.dispatch_diagnostics.record_error(
                    task.event(),
                    dispatch_outcome.script_error == Some(ScriptError::Interrupted),
                );
            }
            if dispatch_outcome.script_error == Some(ScriptError::Interrupted) {
                if let Some(activation) = checkbox_activation.take() {
                    let _ = runtime.with_document_mut(|document| {
                        document.cancel_checkbox_activation(activation)
                    });
                }
                if let Some(activation) = radio_activation.take() {
                    let _ = runtime
                        .with_document_mut(|document| document.cancel_radio_activation(activation));
                }
                return self.retire_for_task_failure(
                    task,
                    0,
                    TaskRuntimeRetirementReason::Interrupted,
                );
            }
            let mut activation_click_canceled = dispatch_outcome
                .click
                .is_some_and(|click| click.default_prevented);
            if dispatch_outcome.click.is_some() && !activation_click_canceled {
                if let Some(target) = click_target {
                    let details = runtime
                        .with_document(|document| {
                            disclosure_summary_activation_owner(document, target)
                        })
                        .ok()
                        .flatten();
                    if let Some(details) = details {
                        let _ = runtime
                            .with_document_mut(|document| document.toggle_details_open(details));
                    }
                }
            }
            if let Some(label) = label_click_target.filter(|_| !activation_click_canceled) {
                let associated_control = runtime
                    .with_document(|document| {
                        let control = document.explicit_supported_label_control(label)?;
                        (!document.is_within_disabled_supported_form_control(control))
                            .then_some(control)
                    })
                    .ok()
                    .flatten();
                if let Some(control) = associated_control {
                    activation_target = Some(control);
                    checkbox_activation = match runtime
                        .with_document_mut(|document| document.pre_activate_checkbox(control))
                    {
                        Ok(Ok(activation)) => activation,
                        _ => None,
                    };
                    radio_activation = match runtime
                        .with_document_mut(|document| document.pre_activate_radio(control))
                    {
                        Ok(Ok(activation)) => activation,
                        _ => None,
                    };
                    activated_checkable =
                        checkbox_activation.is_some() || radio_activation.is_some();
                    let control_event = match task.event() {
                        BrowserTaskEvent::ClickAndDoubleClick { .. } => {
                            BrowserTaskEvent::ClickAndDoubleClick {
                                target: control,
                                caret_offset: None,
                            }
                        }
                        BrowserTaskEvent::ClickWithPosition {
                            client_position, ..
                        } => BrowserTaskEvent::ClickWithPosition {
                            target: control,
                            client_position,
                            caret_offset: None,
                        },
                        BrowserTaskEvent::ClickAndDoubleClickWithPosition {
                            client_position,
                            ..
                        } => BrowserTaskEvent::ClickAndDoubleClickWithPosition {
                            target: control,
                            client_position,
                            caret_offset: None,
                        },
                        _ => BrowserTaskEvent::Click { target: control },
                    };
                    let control_outcome =
                        dispatch(BrowserTask::new(task.generation(), control_event), runtime)
                            .into();
                    let control_click_listener_error = control_outcome
                        .click
                        .is_some_and(|click| click.listener_error);
                    if control_outcome.script_error.is_some() || control_click_listener_error {
                        self.dispatch_diagnostics.record_error(
                            task.event(),
                            control_outcome.script_error == Some(ScriptError::Interrupted),
                        );
                    }
                    if control_outcome.script_error == Some(ScriptError::Interrupted) {
                        if let Some(activation) = checkbox_activation.take() {
                            let _ = runtime.with_document_mut(|document| {
                                document.cancel_checkbox_activation(activation)
                            });
                        }
                        if let Some(activation) = radio_activation.take() {
                            let _ = runtime.with_document_mut(|document| {
                                document.cancel_radio_activation(activation)
                            });
                        }
                        return self.retire_for_task_failure(
                            task,
                            0,
                            TaskRuntimeRetirementReason::Interrupted,
                        );
                    }
                    activation_click_canceled = control_outcome
                        .click
                        .is_some_and(|click| click.default_prevented);
                }
            }
            if let BrowserTaskEvent::SetTextInputCaret { target, offset } = task.event() {
                let changed = matches!(
                    runtime.with_document_mut(|document| {
                        document.set_text_input_caret_offset(target, offset as usize)
                    }),
                    Ok(Ok(true))
                );
                if changed {
                    runtime.queue_select_event(target);
                }
            }
            if let BrowserTaskEvent::SetTextInputSelection {
                target,
                anchor,
                focus,
            } = task.event()
            {
                let changed = matches!(
                    runtime.with_document_mut(|document| {
                        document.set_text_input_selection_offsets(
                            target,
                            anchor as usize,
                            focus as usize,
                        )
                    }),
                    Ok(Ok(true))
                );
                if changed {
                    runtime.queue_select_event(target);
                }
            }
            let keydown_default_allowed = !dispatch_outcome
                .keydown
                .is_some_and(|keydown| keydown.default_prevented);
            self.pending_select_typeahead = match task.event() {
                BrowserTaskEvent::KeyDown {
                    target,
                    key: BrowserKey::Other,
                    ..
                } if dispatch_outcome
                    .keydown
                    .is_some_and(|keydown| !keydown.default_prevented)
                    && runtime
                        .with_document(|document| {
                            document.select_is_listbox(target) == Some(true)
                                || document.select_is_display_size_one(target) == Some(true)
                        })
                        .unwrap_or(false) =>
                {
                    Some(target)
                }
                _ => None,
            };
            self.prevented_keyboard_activation = match (task.event(), dispatch_outcome.keydown) {
                (
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Enter,
                        ..
                    },
                    Some(keydown),
                ) if keydown.default_prevented => Some((target, KeyboardActivationKey::Enter)),
                (
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Space,
                        ..
                    },
                    Some(keydown),
                ) if keydown.default_prevented => Some((target, KeyboardActivationKey::Space)),
                _ => self.prevented_keyboard_activation,
            };
            let text_input_caret_move = if keydown_default_allowed {
                match task.event() {
                    BrowserTaskEvent::KeyDown { target, key, shift } => {
                        let movement = match key {
                            BrowserKey::ArrowLeft => Some(TextInputCaretMove::Left),
                            BrowserKey::ArrowRight => Some(TextInputCaretMove::Right),
                            BrowserKey::ArrowUp => Some(TextInputCaretMove::Up),
                            BrowserKey::ArrowDown => Some(TextInputCaretMove::Down),
                            BrowserKey::Home => Some(TextInputCaretMove::Home),
                            BrowserKey::End => Some(TextInputCaretMove::End),
                            _ => None,
                        };
                        movement.map(|movement| {
                            let extend_selection = shift;
                            (target, movement, extend_selection)
                        })
                    }
                    _ => None,
                }
            } else {
                None
            };
            if let Some((target, movement, extend_selection)) = text_input_caret_move {
                let changed = matches!(
                    runtime.with_document_mut(|document| {
                        let visual_target = task
                            .textarea_visual_caret_target()
                            .filter(|_| {
                                matches!(
                                    movement,
                                    TextInputCaretMove::Up | TextInputCaretMove::Down
                                )
                            })
                            .filter(|candidate| {
                                document.mutation_revision()
                                    == candidate.expected_document_revision()
                            });
                        if let Some(candidate) = visual_target {
                            document.set_textarea_visual_caret_with_scroll_and_selection(
                                target,
                                candidate.focus_offset() as usize,
                                extend_selection,
                                candidate.preferred_x(),
                                Some(candidate.scroll_top_visual_line() as usize),
                            )
                        } else {
                            document.move_text_input_caret_with_selection(
                                target,
                                movement,
                                extend_selection,
                            )
                        }
                    }),
                    Ok(Ok(true))
                );
                if changed {
                    runtime.queue_select_event(target);
                }
            }
            let text_input_select_all = if keydown_default_allowed {
                match task.event() {
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::SelectAll,
                        ..
                    } => Some(target),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(target) = text_input_select_all {
                let changed = matches!(
                    runtime.with_document_mut(|document| {
                        document.select_all_text_input_value(target)
                    }),
                    Ok(Ok(true))
                );
                if changed {
                    runtime.queue_select_event(target);
                }
            }
            let text_input_deletion = if keydown_default_allowed {
                match task.event() {
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Backspace,
                        ..
                    } => Some((target, false)),
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Delete,
                        ..
                    } => Some((target, true)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some((target, forward)) = text_input_deletion {
                let input_type = if forward {
                    ScriptInputType::DeleteContentForward
                } else {
                    ScriptInputType::DeleteContentBackward
                };
                let before_input = is_editable_supported_text_input_target(runtime, target)
                    .then(|| runtime.dispatch_before_input(target, None, input_type));
                let default_allowed = match before_input {
                    Some(Ok(outcome)) => {
                        if outcome.listener_error {
                            self.dispatch_diagnostics.record_error(task.event(), false);
                        }
                        !outcome.default_prevented
                            && is_editable_supported_text_input_target(runtime, target)
                    }
                    Some(Err(error)) => {
                        let interrupted = error == ScriptError::Interrupted;
                        self.dispatch_diagnostics
                            .record_error(task.event(), interrupted);
                        if interrupted {
                            return self.retire_for_task_failure(
                                task,
                                0,
                                TaskRuntimeRetirementReason::Interrupted,
                            );
                        }
                        false
                    }
                    None => false,
                };
                let text_input_changed = default_allowed
                    && matches!(
                        runtime.with_document_mut(|document| {
                            if forward {
                                document.delete_text_input_grapheme_forward(target)
                            } else {
                                document.delete_text_input_grapheme_backward(target)
                            }
                        }),
                        Ok(Ok(true))
                    );
                if text_input_changed {
                    if let Err(error) =
                        runtime.dispatch_input_for_text_edit(target, None, input_type)
                    {
                        let interrupted = error == ScriptError::Interrupted;
                        self.dispatch_diagnostics
                            .record_error(task.event(), interrupted);
                        if interrupted {
                            return self.retire_for_task_failure(
                                task,
                                0,
                                TaskRuntimeRetirementReason::Interrupted,
                            );
                        }
                    }
                }
            }
            let textarea_line_break_target = if keydown_default_allowed {
                match task.event() {
                    BrowserTaskEvent::KeyDown {
                        target,
                        key: BrowserKey::Enter,
                        ..
                    } if is_textarea_target(runtime, target) => Some(target),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(target) = textarea_line_break_target {
                let line_break = insert_complete_text_with_input_type(
                    runtime,
                    target,
                    "\n",
                    ScriptInputType::InsertLineBreak,
                );
                if line_break.script_error.is_some()
                    || line_break
                        .before_input
                        .is_some_and(|event| event.listener_error)
                {
                    let interrupted = line_break.script_error == Some(ScriptError::Interrupted);
                    self.dispatch_diagnostics
                        .record_error(task.event(), interrupted);
                    if interrupted {
                        return self.retire_for_task_failure(
                            task,
                            0,
                            TaskRuntimeRetirementReason::Interrupted,
                        );
                    }
                }
                if let Some(error) = line_break.input_script_error {
                    let interrupted = error == ScriptError::Interrupted;
                    self.dispatch_diagnostics
                        .record_error(task.event(), interrupted);
                    if interrupted {
                        return self.retire_for_task_failure(
                            task,
                            0,
                            TaskRuntimeRetirementReason::Interrupted,
                        );
                    }
                }
            }
            if activation_click_canceled {
                if let Some(activation) = checkbox_activation.take() {
                    let _ = runtime.with_document_mut(|document| {
                        document.cancel_checkbox_activation(activation)
                    });
                }
                if let Some(activation) = radio_activation.take() {
                    let _ = runtime
                        .with_document_mut(|document| document.cancel_radio_activation(activation));
                }
            } else if activated_checkable {
                let target = activation_target.expect("only click tasks activate checkable inputs");
                if let Err(error) = runtime.dispatch_input(target) {
                    self.dispatch_diagnostics
                        .record_error(task.event(), error == ScriptError::Interrupted);
                    if error == ScriptError::Interrupted {
                        return self.retire_for_task_failure(
                            task,
                            0,
                            TaskRuntimeRetirementReason::Interrupted,
                        );
                    }
                }
                if let Err(error) = runtime.dispatch_change(target) {
                    self.dispatch_diagnostics
                        .record_error(task.event(), error == ScriptError::Interrupted);
                    if error == ScriptError::Interrupted {
                        return self.retire_for_task_failure(
                            task,
                            0,
                            TaskRuntimeRetirementReason::Interrupted,
                        );
                    }
                }
            }
            let select_change = if !activation_click_canceled {
                if let Some(target) = click_target {
                    runtime
                        .with_document(|document| clicked_select_option(document, target))
                        .ok()
                        .flatten()
                } else if keydown_default_allowed {
                    match task.event() {
                        BrowserTaskEvent::KeyDown { target, key, .. } => {
                            if let Some(option) = task.select_option_key_default() {
                                if matches!(key, BrowserKey::Enter | BrowserKey::Space) {
                                    runtime
                                        .with_document(|document| {
                                            select_option_key_index(document, target, option)
                                                .map(|index| (target, index))
                                        })
                                        .ok()
                                        .flatten()
                                } else {
                                    None
                                }
                            } else if task.suppresses_select_key_default() {
                                None
                            } else {
                                runtime
                                    .with_document(|document| {
                                        select_key_option_index(document, target, key)
                                            .map(|index| (target, index))
                                    })
                                    .ok()
                                    .flatten()
                            }
                        }
                        BrowserTaskEvent::SelectTypeahead { .. } => select_typeahead_change,
                        _ => None,
                    }
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(select) = select_change
                .and_then(|(select, index)| set_select_selection_if_changed(runtime, select, index))
            {
                for is_input in [true, false] {
                    let result = if is_input {
                        runtime.dispatch_input(select)
                    } else {
                        runtime.dispatch_change(select)
                    };
                    if let Err(error) = result {
                        let interrupted = error == ScriptError::Interrupted;
                        self.dispatch_diagnostics
                            .record_error(task.event(), interrupted);
                        if interrupted {
                            return self.retire_for_task_failure(
                                task,
                                0,
                                TaskRuntimeRetirementReason::Interrupted,
                            );
                        }
                    }
                }
            }
            if !activation_click_canceled {
                let reset_activation_target = activation_target.or(click_target);
                let reset_form = reset_activation_target.and_then(|target| {
                    runtime
                        .with_document(|document| {
                            document.reset_control_form_owner_for_activation(target)
                        })
                        .ok()
                        .flatten()
                });
                if let Some(form) = reset_form {
                    match runtime.dispatch_form_reset_with_outcome(form) {
                        Ok(outcome) if outcome.listener_error => {
                            self.dispatch_diagnostics.record_error(task.event(), false);
                        }
                        Ok(_) => {}
                        Err(error) => {
                            let interrupted = error == ScriptError::Interrupted;
                            self.dispatch_diagnostics
                                .record_error(task.event(), interrupted);
                            if interrupted {
                                return self.retire_for_task_failure(
                                    task,
                                    0,
                                    TaskRuntimeRetirementReason::Interrupted,
                                );
                            }
                        }
                    }
                } else if self.form_submission_defaults_enabled {
                    if let Some(submitter) = reset_activation_target.and_then(|target| {
                        runtime
                            .with_document(|document| {
                                document.form_submitter_for_activation(target)
                            })
                            .ok()
                            .flatten()
                    }) {
                        match runtime.dispatch_form_submit_for_activation(submitter) {
                            Ok(outcome) if outcome.listener_error => {
                                self.dispatch_diagnostics.record_error(task.event(), false);
                            }
                            Ok(_) => {}
                            Err(error) => {
                                let interrupted = error == ScriptError::Interrupted;
                                self.dispatch_diagnostics
                                    .record_error(task.event(), interrupted);
                                if interrupted {
                                    return self.retire_for_task_failure(
                                        task,
                                        0,
                                        TaskRuntimeRetirementReason::Interrupted,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            if let Some(target) = double_click_target {
                let double_click = if let Some(position) = task.event().client_position() {
                    runtime
                        .dispatch_double_click_with_position_outcome(target, position.x, position.y)
                } else {
                    runtime.dispatch_double_click_with_outcome(target)
                };
                let (listener_error, dispatch_error, interrupted) = match double_click {
                    Ok(double_click) => (double_click.listener_error, false, false),
                    Err(error) => (false, true, error == ScriptError::Interrupted),
                };
                if listener_error || dispatch_error {
                    self.dispatch_diagnostics
                        .record_error(task.event(), interrupted);
                    if interrupted {
                        return self.retire_for_task_failure(
                            task,
                            0,
                            TaskRuntimeRetirementReason::Interrupted,
                        );
                    }
                }
            }
            self.flush_pending_select_events();
            self.checkpoint = Some(TaskCheckpoint {
                task,
                jobs_attempted: 0,
            });
        }

        self.pump_checkpoint_slice()
    }

    /// Runs a read while the active or preserved page document stays on this owner thread.
    pub fn with_document<R>(
        &self,
        operation: impl FnOnce(&Document) -> R,
    ) -> Result<R, DocumentBindingError> {
        if let Some(document) = self.retired_document.as_ref() {
            Ok(operation(document))
        } else if let Some(runtime) = self.runtime.as_ref() {
            runtime.with_document(operation)
        } else {
            Err(DocumentBindingError::NoDocument)
        }
    }

    /// Runs a mutation while the active or preserved page document stays on this owner thread.
    pub fn with_document_mut<R>(
        &mut self,
        operation: impl FnOnce(&mut Document) -> R,
    ) -> Result<R, DocumentBindingError> {
        if let Some(document) = self.retired_document.as_mut() {
            Ok(operation(document))
        } else if let Some(runtime) = self.runtime.as_mut() {
            runtime.with_document_mut(operation)
        } else {
            Err(DocumentBindingError::NoDocument)
        }
    }

    /// Captures the current document after its active task checkpoint has completed.
    pub fn capture_document_snapshot(
        &self,
        mailbox: &LatestDocumentSnapshot,
    ) -> DocumentSnapshotCaptureOutcome {
        if self.checkpoint.is_some() {
            return DocumentSnapshotCaptureOutcome::CheckpointPending;
        }
        self.with_document(|document| mailbox.capture(self.generation, document))
            .unwrap_or(DocumentSnapshotCaptureOutcome::DocumentUnavailable)
    }

    pub(crate) fn next_timeout_delay(&self) -> Option<Duration> {
        self.runtime
            .as_ref()
            .and_then(ScriptRuntime::next_timeout_delay)
    }

    pub(crate) fn due_timeout_task(&self) -> Option<BrowserTask> {
        self.runtime
            .as_ref()?
            .due_timeout()
            .map(|timer| BrowserTask::timer(self.generation, timer))
    }

    /// Returns whether this runner still owns an active JavaScript runtime.
    #[must_use]
    pub const fn runtime_is_active(&self) -> bool {
        self.runtime.is_some()
    }

    pub(crate) fn set_document_target(&mut self, target: Option<NodeId>) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        if runtime.set_document_target(target).is_err() {
            let _ = runtime.set_document_target(None);
        }
    }

    pub(crate) fn set_document_focus_owner_state(
        &mut self,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        if runtime
            .set_document_focus_owner_state(
                focus_target,
                focus_visible_target,
                owner_focus_revision,
            )
            .is_err()
        {
            let _ = runtime.set_document_focus_owner_state(None, None, owner_focus_revision);
        }
    }

    pub(crate) fn take_focus_request(&mut self) -> Option<ScriptFocusRequest> {
        self.runtime.as_mut()?.take_focus_request()
    }

    pub(crate) fn acknowledge_focus_request(
        &mut self,
        request: ScriptFocusRequest,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> bool {
        self.runtime
            .as_mut()
            .and_then(|runtime| {
                runtime
                    .acknowledge_focus_request(
                        request.generation,
                        request.sequence,
                        focus_target,
                        focus_visible_target,
                        owner_focus_revision,
                    )
                    .ok()
            })
            .unwrap_or(false)
    }

    pub(crate) fn set_document_hover_target(&mut self, hover_target: Option<NodeId>) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        if runtime.set_document_hover_target(hover_target).is_err() {
            let _ = runtime.set_document_hover_target(None);
        }
    }

    pub(crate) fn set_document_active_target(&mut self, active_target: Option<NodeId>) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        if runtime.set_document_active_target(active_target).is_err() {
            let _ = runtime.set_document_active_target(None);
        }
    }

    fn pump_checkpoint_slice(&mut self) -> PageTaskRunOutcome {
        self.collect_pending_form_submissions();
        let checkpoint = self
            .checkpoint
            .expect("a checkpoint exists before its jobs are pumped");
        let remaining = MAX_MICROTASKS_PER_CHECKPOINT - checkpoint.jobs_attempted;
        let slice_limit = remaining.min(MAX_JOBS_PER_PUMP);
        let pump_result = self
            .runtime
            .as_mut()
            .expect("an active checkpoint owns a script runtime")
            .pump_jobs(slice_limit);
        self.collect_pending_form_submissions();

        let result = match pump_result {
            Ok(result) => result,
            Err(error) => {
                return self.retire_for_task_failure(
                    checkpoint.task,
                    checkpoint.jobs_attempted,
                    TaskRuntimeRetirementReason::PumpError(error),
                );
            }
        };

        if matches!(
            result.stop_reason,
            JobPumpStopReason::QueueEmpty | JobPumpStopReason::BatchLimit
        ) {
            self.flush_pending_select_events();
        }

        let jobs_attempted = checkpoint.jobs_attempted + result.jobs_attempted;
        match result.stop_reason {
            JobPumpStopReason::QueueEmpty => {
                if matches!(checkpoint.task.event(), BrowserTaskEvent::Timer { .. }) {
                    self.runtime
                        .as_mut()
                        .expect("an active checkpoint owns a script runtime")
                        .finish_timeout_task();
                }
                self.checkpoint = None;
                PageTaskRunOutcome::CheckpointComplete {
                    task: checkpoint.task,
                    jobs_attempted,
                }
            }
            JobPumpStopReason::BatchLimit if result.has_pending_jobs => {
                if jobs_attempted >= MAX_MICROTASKS_PER_CHECKPOINT {
                    self.retire_for_task_failure(
                        checkpoint.task,
                        jobs_attempted,
                        TaskRuntimeRetirementReason::CheckpointLimit,
                    )
                } else {
                    self.checkpoint = Some(TaskCheckpoint {
                        task: checkpoint.task,
                        jobs_attempted,
                    });
                    PageTaskRunOutcome::MicrotasksPending {
                        task: checkpoint.task,
                        jobs_attempted,
                    }
                }
            }
            JobPumpStopReason::JobException => self.retire_for_task_failure(
                checkpoint.task,
                jobs_attempted,
                TaskRuntimeRetirementReason::JobException,
            ),
            JobPumpStopReason::Interrupted => self.retire_for_task_failure(
                checkpoint.task,
                jobs_attempted,
                TaskRuntimeRetirementReason::Interrupted,
            ),
            JobPumpStopReason::BatchLimit => {
                if matches!(checkpoint.task.event(), BrowserTaskEvent::Timer { .. }) {
                    self.runtime
                        .as_mut()
                        .expect("an active checkpoint owns a script runtime")
                        .finish_timeout_task();
                }
                self.checkpoint = None;
                PageTaskRunOutcome::CheckpointComplete {
                    task: checkpoint.task,
                    jobs_attempted,
                }
            }
        }
    }

    fn collect_pending_form_submissions(&mut self) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        let pending = &mut self.pending_form_submissions;
        let overflow_count =
            runtime.drain_pending_form_submissions(|request| pending.push(request));
        self.dispatch_diagnostics
            .record_form_submission_queue_overflows(overflow_count);
    }

    fn flush_pending_select_events(&mut self) {
        let generation = self.generation;
        let queue = &mut self.queue;
        let sink = &mut self.select_event_sink;
        let queued_overflow_count = self
            .runtime
            .as_mut()
            .map(|runtime| {
                runtime.drain_pending_select_events(|target| {
                    let task = BrowserTask::new(generation, BrowserTaskEvent::Select { target });
                    if let Some(sink) = sink.as_mut() {
                        sink(task)
                    } else {
                        matches!(queue.push(task), BrowserTaskPushOutcome::Queued)
                    }
                })
            })
            .unwrap_or(0);
        self.dispatch_diagnostics
            .record_select_event_queue_overflows(queued_overflow_count);
    }

    fn retire_for_task_failure(
        &mut self,
        task: BrowserTask,
        jobs_attempted: usize,
        reason: TaskRuntimeRetirementReason,
    ) -> PageTaskRunOutcome {
        self.checkpoint = None;
        let discarded_tasks = self.queue.retire();
        let document_preserved = self.retire_runtime();
        PageTaskRunOutcome::RuntimeRetired {
            task,
            reason,
            jobs_attempted,
            discarded_tasks,
            document_preserved,
        }
    }

    fn retire_runtime(&mut self) -> bool {
        self.prevented_keyboard_activation = None;
        self.pending_select_typeahead = None;
        self.pending_text_commits.clear();
        let Some(mut runtime) = self.runtime.take() else {
            return self.retired_document.is_some();
        };
        match runtime.take_document() {
            Ok(document) => {
                self.retired_document = Some(document);
                true
            }
            Err(_) => false,
        }
    }

    fn prepare_keyboard_activation(&mut self, event: BrowserTaskEvent) -> bool {
        match event {
            BrowserTaskEvent::KeyboardActivate { target, key } => {
                let prevented = self.prevented_keyboard_activation == Some((target, key));
                self.prevented_keyboard_activation = None;
                prevented
            }
            BrowserTaskEvent::KeyUp {
                target,
                key: BrowserKey::Space,
                ..
            } if self.prevented_keyboard_activation
                == Some((target, KeyboardActivationKey::Space)) =>
            {
                false
            }
            _ => {
                self.prevented_keyboard_activation = None;
                false
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unused_unit)]
mod tests {
    use super::MAX_PENDING_TEXT_COMMITS;
    use acro_dom::{
        Attribute, Document, DocumentLimits, NodeKind, TextInputCaretMove,
        TextInputSelectionDirection,
    };
    use acro_foundation::{
        INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, MAX_TEXT_INPUT_COMMIT_BYTES, NodeId,
    };
    use acro_script::{
        MAX_PENDING_FORM_SUBMISSIONS, MAX_PENDING_SELECT_EVENTS, ScriptKey, ScriptLimits,
        ScriptRuntime, ScriptValue,
    };

    use crate::{
        BrowserKey, BrowserTask, BrowserTaskEvent, BrowserTaskPopOutcome, BrowserTaskQueue,
        DocumentSnapshotCaptureOutcome, DocumentSnapshotLimits, DocumentSnapshotTakeOutcome,
        KeyboardActivationKey, LatestDocumentSnapshot, NavigationController,
        PageDispatchDiagnostics, PageTaskDispatchOutcome, PageTaskEnqueueOutcome,
        PageTaskRunOutcome, PageTaskRunner, TaskRuntimeRetirementReason, TextareaVisualCaretTarget,
    };

    fn generation() -> crate::NavigationGeneration {
        NavigationController::new("fixture://local/one.html").current_generation()
    }

    fn click(generation: crate::NavigationGeneration, index: usize) -> BrowserTask {
        BrowserTask::new(
            generation,
            BrowserTaskEvent::Click {
                target: NodeId::from_index(index).expect("test node ID fits"),
            },
        )
    }

    fn dispatch_click_task(
        event: BrowserTaskEvent,
        target: NodeId,
        runtime: &mut ScriptRuntime,
    ) -> PageTaskDispatchOutcome {
        let detail = event
            .click_detail()
            .expect("click dispatch tasks carry click detail");
        let outcome = match event.client_position() {
            Some(position) => runtime.dispatch_click_with_detail_and_coordinates_outcome(
                target, detail, position.x, position.y,
            ),
            None => runtime.dispatch_click_with_detail_outcome(target, detail),
        };
        PageTaskDispatchOutcome::from(outcome)
    }

    fn document() -> Document {
        Document::new()
    }

    fn document_with_status(text: &str) -> (Document, NodeId) {
        let mut document = Document::new();
        let element = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("fixture element fits");
        let text_node = document.create_text(text).expect("fixture text fits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        document
            .append_child(element, text_node)
            .expect("text is detached");
        (document, text_node)
    }

    fn document_with_keyboard_button() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let button = document
            .create_element("button", vec![Attribute::new("id", "button")])
            .expect("button fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), button).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        (document, button, status_text)
    }

    fn keyboard_task_dispatcher<'a>(
        control_id: &'static str,
        prevent_keydown_key: Option<&'static str>,
        listeners_registered: &'a mut bool,
        click_dispatches: &'a mut usize,
    ) -> impl FnMut(BrowserTask, &mut ScriptRuntime) -> PageTaskDispatchOutcome + 'a {
        move |task, runtime| {
            if !*listeners_registered {
                let keydown_listener = prevent_keydown_key.map_or_else(
                    || "control.addEventListener('keydown', () => {});".to_owned(),
                    |key| {
                        format!("control.addEventListener('keydown', event => {{ if (event.key === '{key}') event.preventDefault(); }});")
                    },
                );
                let source = format!(
                    "const control = document.getElementById('{control_id}'); const status = document.getElementById('status').firstChild; {keydown_listener} control.addEventListener('click', event => {{ status.data += 'c' + event.detail; }});"
                );
                assert_eq!(runtime.evaluate(&source), Ok(ScriptValue::Undefined));
                *listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                BrowserTaskEvent::KeyUp { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_up(target, key.script_key(), shift),
                ),
                BrowserTaskEvent::Click { target }
                | BrowserTaskEvent::ClickWithPosition { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
                | BrowserTaskEvent::KeyboardActivate { target, .. } => {
                    *click_dispatches += 1;
                    dispatch_click_task(task.event(), target, runtime)
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        }
    }

    fn document_with_checkbox_and_status() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document
            .append_child(document.root(), checkbox)
            .expect("checkbox is detached");
        document
            .append_child(document.root(), status)
            .expect("status is detached");
        document
            .append_child(status, status_text)
            .expect("status text is detached");
        (document, checkbox, status_text)
    }

    fn document_with_label_checkbox_and_status(
        disabled: bool,
    ) -> (Document, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let label = document
            .create_element(
                "label",
                vec![
                    Attribute::new("id", "label"),
                    Attribute::new("for", "checkbox"),
                ],
            )
            .expect("label fits default document limits");
        let checkbox_attributes = if disabled {
            vec![
                Attribute::new("id", "checkbox"),
                Attribute::new("type", "checkbox"),
                Attribute::new("disabled", ""),
            ]
        } else {
            vec![
                Attribute::new("id", "checkbox"),
                Attribute::new("type", "checkbox"),
            ]
        };
        let checkbox = document
            .create_element("input", checkbox_attributes)
            .expect("checkbox fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), label).unwrap();
        document.append_child(document.root(), checkbox).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        (document, label, checkbox, status_text)
    }

    fn document_with_reset_button() -> (Document, NodeId, NodeId, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .expect("owner form fits default document limits");
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "field"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "seed"),
                ],
            )
            .expect("text input fits default document limits");
        let ancestor = document
            .create_element("form", vec![Attribute::new("id", "ancestor")])
            .expect("ancestor form fits default document limits");
        let button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "reset"),
                    Attribute::new("type", "button"),
                ],
            )
            .expect("button fits default document limits");
        let child = document
            .create_element("span", vec![Attribute::new("id", "child")])
            .expect("button content fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), owner).unwrap();
        document.append_child(owner, input).unwrap();
        document.append_child(document.root(), ancestor).unwrap();
        document.append_child(ancestor, button).unwrap();
        document.append_child(button, child).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        (document, owner, input, button, child, status_text)
    }

    fn document_with_submit_button() -> (Document, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .expect("owner form fits default document limits");
        let button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "submit"),
                    Attribute::new("type", "submit"),
                ],
            )
            .expect("submit button fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("")
            .expect("status text fits default document limits");
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, button).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        (document, form, button, status_text)
    }

    fn document_with_reset_input() -> (Document, NodeId, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .expect("owner form fits default document limits");
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "field"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "seed"),
                ],
            )
            .expect("text input fits default document limits");
        let reset = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "reset"),
                    Attribute::new("type", "reset"),
                    Attribute::new("form", "owner"),
                ],
            )
            .expect("reset input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), owner).unwrap();
        document.append_child(owner, input).unwrap();
        document.append_child(document.root(), reset).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        (document, input, reset, status_text, owner)
    }

    fn dispatch_page_click(
        task: BrowserTask,
        runtime: &mut ScriptRuntime,
    ) -> PageTaskDispatchOutcome {
        let target = match task.event() {
            BrowserTaskEvent::Click { target }
            | BrowserTaskEvent::ClickWithPosition { target, .. }
            | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
            | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. }
            | BrowserTaskEvent::KeyboardActivate { target, .. } => target,
            _ => return PageTaskDispatchOutcome::default(),
        };
        dispatch_click_task(task.event(), target, runtime)
    }

    fn document_with_radio_group_and_status() -> (Document, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "first"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .expect("first radio fits default document limits");
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "second"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .expect("second radio fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        for target in [first, second, status] {
            document
                .append_child(document.root(), target)
                .expect("fixture element is detached");
        }
        document
            .append_child(status, status_text)
            .expect("status text is detached");
        (document, first, second, status_text)
    }

    fn document_with_listbox_and_status() -> (Document, NodeId, NodeId, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let select = document
            .create_element(
                "select",
                vec![Attribute::new("id", "choices"), Attribute::new("size", "2")],
            )
            .expect("listbox fits default document limits");
        let first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "first"),
                    Attribute::new("selected", ""),
                ],
            )
            .expect("first option fits default document limits");
        let disabled = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "disabled"),
                    Attribute::new("disabled", ""),
                ],
            )
            .expect("disabled option fits default document limits");
        let third = document
            .create_element("option", vec![Attribute::new("id", "third")])
            .expect("third option fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), select).unwrap();
        document.append_child(document.root(), status).unwrap();
        for option in [first, disabled, third] {
            document.append_child(select, option).unwrap();
        }
        document.append_child(status, status_text).unwrap();
        (document, select, first, disabled, third, status_text)
    }

    fn document_with_grouped_listbox_and_status()
    -> (Document, NodeId, NodeId, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let select = document
            .create_element(
                "select",
                vec![Attribute::new("id", "choices"), Attribute::new("size", "2")],
            )
            .expect("listbox fits default document limits");
        let first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "first"),
                    Attribute::new("label", "Morning"),
                    Attribute::new("selected", ""),
                ],
            )
            .expect("first option fits default document limits");
        let disabled_group = document
            .create_element(
                "optgroup",
                vec![
                    Attribute::new("disabled", ""),
                    Attribute::new("label", "Closed"),
                ],
            )
            .expect("disabled optgroup fits default document limits");
        let disabled_option = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "disabled"),
                    Attribute::new("label", "Closed"),
                ],
            )
            .expect("disabled group option fits default document limits");
        let enabled_group = document
            .create_element("optgroup", vec![Attribute::new("label", "Open")])
            .expect("enabled optgroup fits default document limits");
        let grouped = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "third"),
                    Attribute::new("label", "Evening"),
                ],
            )
            .expect("grouped option fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), select).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(select, first).unwrap();
        document.append_child(select, disabled_group).unwrap();
        document
            .append_child(disabled_group, disabled_option)
            .unwrap();
        document.append_child(select, enabled_group).unwrap();
        document.append_child(enabled_group, grouped).unwrap();
        document.append_child(status, status_text).unwrap();
        (
            document,
            select,
            first,
            disabled_option,
            grouped,
            status_text,
        )
    }

    fn document_with_text_input_and_status() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "seed"),
                ],
            )
            .expect("text input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document
            .append_child(document.root(), input)
            .expect("input is detached");
        document
            .append_child(document.root(), status)
            .expect("status is detached");
        document
            .append_child(status, status_text)
            .expect("status text is detached");
        (document, input, status_text)
    }

    fn runner(generation: crate::NavigationGeneration) -> PageTaskRunner {
        PageTaskRunner::new(generation, document(), ScriptLimits::default())
            .expect("page task runner starts")
    }

    #[test]
    fn owner_focus_transition_tasks_dispatch_only_for_the_current_revision() {
        let generation = generation();
        let mut document = Document::new();
        let html = document.create_element("html", Vec::new()).unwrap();
        let body = document.create_element("body", Vec::new()).unwrap();
        let old = document
            .create_element("button", vec![Attribute::new("id", "old")])
            .unwrap();
        let next = document
            .create_element("input", vec![Attribute::new("id", "next")])
            .unwrap();
        document.append_child(document.root(), html).unwrap();
        document.append_child(html, body).unwrap();
        document.append_child(body, old).unwrap();
        document.append_child(body, next).unwrap();

        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        runner.set_document_focus_owner_state(Some(old), Some(old), 1);
        runner.set_document_focus_owner_state(Some(next), Some(next), 2);
        let current = BrowserTask::new(
            generation,
            BrowserTaskEvent::FocusTransition {
                previous_target: Some(old),
                next_target: Some(next),
                focus_visible: true,
                owner_focus_revision: 2,
            },
        );
        enqueue(&mut runner, current);
        let mut listeners_registered = false;
        let mut focus_callback_count = 0;
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                focus_callback_count += 1;
                assert_eq!(task, current);
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            r#"(() => {
                              const old = document.getElementById('old');
                              const next = document.getElementById('next');
                              const name = target => target === old ? 'old' :
                                target === next ? 'next' : '-';
                              const events = [];
                              for (const target of [old, next]) {
                                for (const type of ['blur', 'focusout', 'focus', 'focusin']) {
                                  target.addEventListener(type, event => events.push(
                                    event.type + ':' + name(event.target) + ':' +
                                    (event.relatedTarget === null ? '-' : name(event.relatedTarget))
                                  ));
                                }
                              }
                              next.addEventListener('focus', () => { throw new Error('focus'); });
                              globalThis.ownerFocusEvents = events;
                              return document.activeElement === next;
                            })()"#
                        ),
                        Ok(ScriptValue::Boolean(true))
                    );
                    listeners_registered = true;
                }
                let BrowserTaskEvent::FocusTransition {
                    previous_target,
                    next_target,
                    focus_visible,
                    owner_focus_revision,
                } = task.event()
                else {
                    panic!("the callback only handles the queued focus transition")
                };
                PageTaskDispatchOutcome::from(runtime.dispatch_owner_focus_transition(
                    previous_target,
                    next_target,
                    focus_visible,
                    owner_focus_revision,
                ))
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: current,
                jobs_attempted: 0,
            }
        );
        assert_eq!(focus_callback_count, 1);

        let stale = BrowserTask::new(
            generation,
            BrowserTaskEvent::FocusTransition {
                previous_target: Some(next),
                next_target: Some(old),
                focus_visible: true,
                owner_focus_revision: 1,
            },
        );
        enqueue(&mut runner, stale);
        assert_eq!(
            runner.run_next(generation, |_, _| -> PageTaskDispatchOutcome {
                panic!("stale focus transitions must be discarded before callback setup")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: stale,
                jobs_attempted: 0,
            }
        );

        let inspect_task = click(generation, old.index());
        enqueue(&mut runner, inspect_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate("ownerFocusEvents.join(',')"),
                    Ok(ScriptValue::String(
                        "blur:old:next,focusout:old:next,focus:next:old,focusin:next:old".into()
                    ))
                );
                PageTaskDispatchOutcome::default()
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: inspect_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                other_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            }
        );
    }

    #[test]
    fn disabled_checkbox_click_is_dropped_before_script_dispatch() {
        let generation = generation();
        for inherited_disabled in [false, true] {
            let mut document = Document::new();
            let attributes = if inherited_disabled {
                vec![Attribute::new("type", "checkbox")]
            } else {
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("disabled", ""),
                ]
            };
            let checkbox = document
                .create_element("input", attributes)
                .expect("checkbox fits default document limits");
            if inherited_disabled {
                let fieldset = document
                    .create_element("fieldset", vec![Attribute::new("disabled", "")])
                    .expect("fieldset fits default document limits");
                document
                    .append_child(document.root(), fieldset)
                    .expect("fieldset is detached");
                document
                    .append_child(fieldset, checkbox)
                    .expect("checkbox is detached");
            } else {
                document
                    .append_child(document.root(), checkbox)
                    .expect("checkbox is detached");
            }
            let initial_revision = document.mutation_revision();
            let task = click(generation, checkbox.index());
            let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
                .expect("page task runner starts");
            enqueue(&mut runner, task);

            assert_eq!(
                runner.run_next(generation, |_, _| -> () {
                    panic!("disabled checkbox click must not dispatch script events")
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.input_checkedness(checkbox),
                    document.mutation_revision()
                )),
                Ok((Some(false), initial_revision)),
                "disabled checkbox click must not pre-activate checkedness"
            );
        }

        let mut document = Document::new();
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .expect("fieldset fits default document limits");
        let legend = document
            .create_element("legend", Vec::new())
            .expect("legend fits default document limits");
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .expect("checkbox fits default document limits");
        document
            .append_child(document.root(), fieldset)
            .expect("fieldset is detached");
        document
            .append_child(fieldset, legend)
            .expect("legend is detached");
        document
            .append_child(legend, checkbox)
            .expect("checkbox is detached");
        let task = click(generation, checkbox.index());
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        enqueue(&mut runner, task);
        let mut dispatched = false;
        assert_eq!(
            runner.run_next(generation, |dispatched_task, _| {
                assert_eq!(dispatched_task, task);
                dispatched = true;
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert!(dispatched, "first-legend exemption permits click dispatch");
        assert_eq!(
            runner.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(true))
        );
    }

    #[test]
    fn disabled_supported_controls_drop_click_keyboard_and_text_input_tasks() {
        let generation = generation();
        let mut document = Document::new();
        let button = document
            .create_element("button", vec![Attribute::new("disabled", "")])
            .expect("button fits default document limits");
        let button_child = document
            .create_element("span", vec![])
            .expect("button child fits default document limits");
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("disabled", ""),
                    Attribute::new("value", "x"),
                ],
            )
            .expect("text input fits default document limits");
        document.append_child(document.root(), button).unwrap();
        document.append_child(button, button_child).unwrap();
        document.append_child(document.root(), input).unwrap();
        document.set_text_input_caret_offset(input, 0).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("y")
            .expect("text commit fits the bounded task payload");
        let tasks = [
            BrowserTask::new(generation, BrowserTaskEvent::Click { target: button }),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::Click {
                    target: button_child,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::ClickWithTextInputCaret {
                    target: input,
                    offset: 1,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: button,
                    key: BrowserKey::Enter,
                    shift: false,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyUp {
                    target: button,
                    key: BrowserKey::Escape,
                    shift: false,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::PointerDown {
                    target: button,
                    client_position: acro_geometry::Point::new(1.0, 2.0),
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::PointerMove {
                    target: button,
                    client_position: acro_geometry::Point::new(2.0, 3.0),
                    primary_button_pressed: false,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::PointerUp {
                    target: input,
                    client_position: acro_geometry::Point::new(3.0, 4.0),
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyboardActivate {
                    target: button,
                    key: KeyboardActivationKey::Enter,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: input,
                    key: BrowserKey::ArrowRight,
                    shift: false,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::SetTextInputCaret {
                    target: input,
                    offset: 1,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::SetTextInputSelection {
                    target: input,
                    anchor: 0,
                    focus: 1,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::TextInput {
                    target: input,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            ),
        ];
        for task in tasks {
            enqueue(&mut runner, task);
        }

        for task in tasks {
            assert_eq!(
                runner.run_next(generation, |_, _| -> () {
                    panic!("disabled supported controls must not dispatch user tasks")
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.text_input_selection_range(input),
            )),
            Ok((Some("x".to_owned()), Some(0), None))
        );
    }

    #[test]
    fn readonly_text_inputs_keep_keyboard_selection_and_scripted_value_writes() {
        fn dispatch_keydown(
            task: BrowserTask,
            runtime: &mut ScriptRuntime,
        ) -> PageTaskDispatchOutcome {
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        }

        let generation = generation();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "readonly-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("readonly", "false"),
                    Attribute::new("value", "ab"),
                ],
            )
            .expect("read-only input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document.append_child(document.root(), input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        document.set_text_input_caret_offset(input, 1).unwrap();

        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |dispatched_task, runtime| {
                assert_eq!(dispatched_task, setup_task);
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('readonly-input'); const status = document.getElementById('status').firstChild; input.addEventListener('keydown', event => { status.data += '|key:' + event.key; }); input.addEventListener('beforeinput', event => { status.data += '|beforeinput:' + event.inputType; }); input.addEventListener('input', event => { status.data += '|input:' + event.inputType; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let backspace = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Backspace,
                shift: false,
            },
        );
        enqueue(&mut runner, backspace);
        assert_eq!(
            runner.run_next(generation, dispatch_keydown),
            PageTaskRunOutcome::CheckpointComplete {
                task: backspace,
                jobs_attempted: 0,
            }
        );

        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("z")
            .expect("text commit fits the bounded task payload");
        let text_input = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, text_input);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("read-only text commits must not dispatch user tasks")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: text_input,
                jobs_attempted: 0,
            }
        );

        let arrow_right = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::ArrowRight,
                shift: false,
            },
        );
        enqueue(&mut runner, arrow_right);
        assert_eq!(
            runner.run_next(generation, dispatch_keydown),
            PageTaskRunOutcome::CheckpointComplete {
                task: arrow_right,
                jobs_attempted: 0,
            }
        );
        let select_all = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::SelectAll,
                shift: false,
            },
        );
        enqueue(&mut runner, select_all);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, dispatch_keydown),
            PageTaskRunOutcome::CheckpointComplete {
                task: select_all,
                jobs_attempted: 0,
            }
        );
        let delete = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Delete,
                shift: false,
            },
        );
        enqueue(&mut runner, delete);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, dispatch_keydown),
            PageTaskRunOutcome::CheckpointComplete {
                task: delete,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.text_input_selection_range(input),
            )),
            Ok((Some("ab".to_owned()), Some(2), Some((0, 2))))
        );

        let read_only_replacement = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputValue {
                target: input,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("blocked")
                    .expect("replacement fits the bounded task payload"),
                commit_id: 14,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, read_only_replacement);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("read-only accessibility replacement is not dispatched")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: read_only_replacement,
                jobs_attempted: 0,
            }
        );

        let script_write = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, script_write);
        assert_eq!(
            runner.run_next(generation, |dispatched_task, runtime| {
                assert_eq!(dispatched_task, script_write);
                assert_eq!(
                    runtime
                        .evaluate("document.getElementById('readonly-input').value = 'scripted';"),
                    Ok(ScriptValue::String("scripted".to_owned()))
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: script_write,
                jobs_attempted: 0,
            }
        );

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("scripted".to_owned()),
                Some("Ready|key:Backspace|key:ArrowRight|key:a|key:Delete".to_owned()),
            ))
        );
    }

    #[test]
    fn beforeinput_state_changes_suppress_text_mutation_defaults() {
        fn dispatch_keydown(
            task: BrowserTask,
            runtime: &mut ScriptRuntime,
        ) -> PageTaskDispatchOutcome {
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        }

        let generation = generation();
        let mut document = Document::new();
        let changing_readonly = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "changing-readonly"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "ab"),
                ],
            )
            .unwrap();
        let changing_disabled = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "changing-disabled"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "xy"),
                ],
            )
            .unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("Ready").unwrap();
        document
            .append_child(document.root(), changing_readonly)
            .unwrap();
        document
            .append_child(document.root(), changing_disabled)
            .unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        document
            .set_text_input_caret_offset(changing_disabled, 1)
            .unwrap();

        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::Click {
                target: changing_readonly,
            },
        );
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const status = document.getElementById('status').firstChild; const readonlyInput = document.getElementById('changing-readonly'); readonlyInput.addEventListener('beforeinput', () => { status.data += '|readonly-beforeinput'; readonlyInput.readOnly = true; }); readonlyInput.addEventListener('input', () => { status.data += '|readonly-input'; }); const disabledInput = document.getElementById('changing-disabled'); disabledInput.addEventListener('beforeinput', () => { status.data += '|disabled-beforeinput'; disabledInput.setAttribute('disabled', ''); }); disabledInput.addEventListener('input', () => { status.data += '|disabled-input'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(changing_readonly)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("z").unwrap();
        let text_input = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: changing_readonly,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, text_input);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text commits are handled by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: text_input,
                jobs_attempted: 0,
            }
        );

        let backspace = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: changing_disabled,
                key: BrowserKey::Backspace,
                shift: false,
            },
        );
        enqueue(&mut runner, backspace);
        assert_eq!(
            runner.run_next(generation, dispatch_keydown),
            PageTaskRunOutcome::CheckpointComplete {
                task: backspace,
                jobs_attempted: 0,
            }
        );

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(changing_readonly),
                document.text_input_value(changing_disabled),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("ab".to_owned()),
                Some("xy".to_owned()),
                Some("Ready|readonly-beforeinput|disabled-beforeinput".to_owned()),
            ))
        );
    }

    #[test]
    fn text_input_task_dispatches_beforeinput_then_typed_input_around_the_value_change() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(" 東京")
            .expect("text commit fits the bounded task payload");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |dispatched_task, runtime| {
                assert_eq!(dispatched_task, setup_task);
                assert_eq!(
                    runtime.evaluate(
                        "var input = document.getElementById('text-input'); var status = document.getElementById('status').firstChild; input.addEventListener('beforeinput', function(event) { status.data = ['before', event instanceof InputEvent, Object.prototype.toString.call(event), event.isTrusted, Object.isFrozen(event), event.detail, event.view === null, event.data, event.inputType, event.isComposing, event.cancelable, event.bubbles, event.composed, event.target === input, event.currentTarget === input, input.value].join(':'); }); input.addEventListener('input', function(event) { status.data += '|' + ['input', event instanceof InputEvent, Object.prototype.toString.call(event), event.isTrusted, Object.isFrozen(event), event.detail, event.view === null, event.data, event.inputType, event.isComposing, event.cancelable, event.bubbles, event.composed, event.target === input, event.currentTarget === input, input.value].join(':'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::End)
            }),
            Ok(Ok(true))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text editing events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => "not text".to_owned(),
                }),
            )),
            Ok((
                Some("seed 東京".to_owned()),
                Some("before:true:[object InputEvent]:true:true:0:true: 東京:insertText:false:true:true:true:true:true:seed|input:true:[object InputEvent]:true:true:0:true: 東京:insertText:false:false:true:true:true:true:seed 東京".to_owned()),
            ))
        );
    }

    #[test]
    fn text_input_input_event_listener_errors_are_reported_after_mutation() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('input', event => { status.data = [event instanceof InputEvent, event.isTrusted, Object.isFrozen(event), event.cancelable, event.bubbles, event.composed, input.value].join(':'); throw new Error('input listener failure'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::End)
            }),
            Ok(Ok(true))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
                    .expect("text commit fits the bounded task payload"),
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text editing events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seedx".to_owned()),
                Some("true:true:true:false:true:true:seedx".to_owned()),
            ))
        );
        assert_eq!(runner.dispatch_diagnostics().keyboard_dispatch_errors, 1);
        assert!(matches!(
            runner
                .runtime
                .as_mut()
                .map(|runtime| runtime.evaluate("1 + 1")),
            Some(Ok(ScriptValue::Number(2.0)))
        ));
    }

    #[test]
    fn accessibility_value_replacement_dispatches_cancelable_input_events() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; status.data = ''; input.addEventListener('beforeinput', event => { status.data += 'before:' + event.inputType + ':' + event.data + ':' + input.value + ';'; if (event.data === 'blocked') event.preventDefault(); }); input.addEventListener('input', event => { status.data += 'input:' + event.inputType + ':' + event.data + ':' + input.value + ';'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let replacement = "replacement";
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputValue {
                target: input,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(replacement)
                    .expect("replacement fits the inline task payload"),
                commit_id: 81,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text replacement events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(replacement.to_owned()),
                Some("before:insertReplacementText:replacement:seed;input:insertReplacementText:replacement:replacement;".to_owned()),
            ))
        );

        let blocked = "blocked";
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputValue {
                target: input,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(blocked)
                    .expect("replacement fits the inline task payload"),
                commit_id: 82,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text replacement events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        let after_cancellation = "before:insertReplacementText:replacement:seed;input:insertReplacementText:replacement:replacement;before:insertReplacementText:blocked:replacement;";
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(replacement.to_owned()),
                Some(after_cancellation.to_owned()),
            ))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputValue {
                target: input,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(replacement)
                    .expect("replacement fits the inline task payload"),
                commit_id: 83,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("unchanged text replacement does not dispatch events")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some(after_cancellation.to_owned()))
        );
    }

    #[test]
    fn accessibility_value_commit_waits_for_every_ordered_chunk() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; status.data = ''; input.addEventListener('beforeinput', event => { status.data += 'before:' + event.inputType + ':' + event.data.length + ':' + input.value + '|'; }); input.addEventListener('input', event => { status.data += 'input:' + event.inputType + ':' + event.data.length + ':' + input.value; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let value = "x".repeat(INLINE_TEXT_INPUT_CAPACITY_BYTES + 2);
        let mut chunks = BrowserTaskQueue::new(generation);
        assert_eq!(
            chunks.push_text_input_value(input, &value, 91),
            crate::BrowserTaskPushOutcome::Queued
        );
        assert_eq!(chunks.len(), 2);
        for chunk_index in 0..2 {
            let BrowserTaskPopOutcome::Task(task) = chunks.pop(generation) else {
                panic!("both replacement chunks were queued");
            };
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, |_, _| -> () {
                    panic!("accessibility value chunks are handled by the runner")
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            let expected = if chunk_index == 0 {
                Some("seed".to_owned())
            } else {
                Some(value.clone())
            };
            assert_eq!(
                runner.with_document(|document| (
                    document.text_input_value(input),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((
                    expected,
                    Some(if chunk_index == 0 {
                        String::new()
                    } else {
                        "before:insertReplacementText:130:seed|input:insertReplacementText:130:"
                            .to_owned()
                            + &value
                    }),
                ))
            );
        }
    }

    #[test]
    fn paste_task_dispatches_paste_then_input_events_around_selection_replacement() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.setSelectionRange(1, 4, 'backward'); input.addEventListener('paste', event => { status.data = ['paste', event instanceof InputEvent, event.isTrusted, event.cancelable, event.bubbles, event.composed, event.clipboardData === null, input.value].join(':'); }); input.addEventListener('beforeinput', event => { status.data += '|before:' + [event instanceof InputEvent, event.isTrusted, Object.isFrozen(event), event.inputType, event.data, input.value].join(':'); }); input.addEventListener('input', event => { status.data += '|input:' + [event instanceof InputEvent, event.isTrusted, Object.isFrozen(event), event.inputType, event.data, input.value].join(':'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let first_text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("X")
            .expect("paste chunk fits the fixed task payload");
        let first_chunk = BrowserTask::new(
            generation,
            BrowserTaskEvent::PasteText {
                target: input,
                text: first_text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 2,
            },
        );
        enqueue(&mut runner, first_chunk);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, |_, _| -> () {
                panic!("paste and text-edit events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: first_chunk,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some("seed".to_owned()), Some("Ready".to_owned())))
        );
        let last_text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("Y")
            .expect("paste chunk fits the fixed task payload");
        let last_chunk = BrowserTask::new(
            generation,
            BrowserTaskEvent::PasteText {
                target: input,
                text: last_text,
                commit_id: 1,
                chunk_index: 1,
                chunk_count: 2,
            },
        );
        enqueue(&mut runner, last_chunk);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, |_, _| -> () {
                panic!("paste and text-edit events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: last_chunk,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => "not text".to_owned(),
                }),
            )),
            Ok((
                Some("sXY".to_owned()),
                Some("paste:false:true:true:true:true:true:seed|before:true:true:true:insertFromPaste:XY:seed|input:true:true:true:insertFromPaste:XY:sXY".to_owned()),
            ))
        );
    }

    #[test]
    fn empty_clipboard_paste_dispatches_paste_without_beforeinput_or_mutation() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('paste', event => { status.data = ['paste', event.isTrusted, event.cancelable, event.bubbles, event.composed, event.clipboardData === null, input.value].join(':'); }); input.addEventListener('beforeinput', event => { status.data += '|before:' + event.inputType; }); input.addEventListener('input', () => { status.data += '|input'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let paste_task = BrowserTask::new(generation, BrowserTaskEvent::Paste { target: input });
        enqueue(&mut runner, paste_task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, |_, _| -> () {
                panic!("paste events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: paste_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seed".to_owned()),
                Some("paste:true:true:true:true:true:seed".to_owned()),
            ))
        );
    }

    #[test]
    fn paste_and_beforeinput_cancellation_suppress_their_insertion_defaults() {
        for (cancel_paste, expected) in [(true, "Ready|paste"), (false, "Ready|paste|before")] {
            let generation = generation();
            let (document, input, status_text) = document_with_text_input_and_status();
            let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
                .expect("page task runner starts");
            let setup_task =
                BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
            enqueue(&mut runner, setup_task);
            let source = format!(
                "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('paste', event => {{ status.data += '|paste'; {} }}); input.addEventListener('beforeinput', event => {{ status.data += '|before'; event.preventDefault(); }}); input.addEventListener('input', () => {{ status.data += '|input'; }});",
                if cancel_paste {
                    "event.preventDefault();"
                } else {
                    ""
                }
            );
            assert_eq!(
                runner.run_next(generation, |_, runtime| {
                    assert_eq!(runtime.evaluate(&source), Ok(ScriptValue::Undefined));
                    runtime.dispatch_click(input)
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task: setup_task,
                    jobs_attempted: 0,
                }
            );
            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("z")
                .expect("paste text fits the fixed task payload");
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::PasteText {
                    target: input,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                run_next_skipping_select_events(&mut runner, generation, |_, _| -> () {
                    panic!("paste and text-edit events are dispatched by the page task runner")
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.text_input_value(input),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((Some("seed".to_owned()), Some(expected.to_owned())))
            );
        }
    }

    #[test]
    fn interleaved_chunked_text_commits_preserve_order_and_dispatch_once_each() {
        let generation = generation();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "\u{301}S"),
                ],
            )
            .expect("text input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('beforeinput', event => { status.data += '|before:' + event.data + ':' + event.inputType + ':' + input.value; }); input.addEventListener('input', event => { status.data += '|input:' + event.data + ':' + event.inputType + ':' + input.value; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::Home)
            }),
            Ok(Ok(false))
        );
        let revision = runner
            .with_document(|document| document.mutation_revision())
            .unwrap();
        for (commit_id, chunk_index, chunk) in [(1, 0, "a"), (2, 0, "X"), (1, 1, "b"), (2, 1, "Y")]
        {
            let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(chunk)
                .expect("test chunk fits the fixed task payload");
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::TextInput {
                    target: input,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count: 2,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, |_, _| -> () {
                    panic!("text editing events are dispatched by the page task runner")
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );

            if chunk_index == 0 {
                assert_eq!(
                    runner.with_document(|document| (
                        document.text_input_value(input),
                        document.mutation_revision(),
                        document.node(status_text).map(|node| match node.kind() {
                            NodeKind::Text(text) => text.to_string(),
                            _ => String::new(),
                        }),
                    )),
                    Ok((
                        Some("\u{301}S".to_owned()),
                        revision,
                        Some("Ready".to_owned())
                    ))
                );
            }
        }

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("ab\u{301}XYS".to_owned()),
                Some("ab\u{301}XY".len()),
                Some("Ready|before:ab:insertText:\u{301}S|input:ab:insertText:ab\u{301}S|before:XY:insertText:ab\u{301}S|input:XY:insertText:ab\u{301}XYS".to_owned()),
            ))
        );
    }

    #[test]
    fn pending_text_input_commits_stay_within_the_fixed_transaction_limit() {
        let generation = generation();
        let (document, input, _) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let make_task = |commit_id, chunk_index, value| {
            BrowserTask::new(
                generation,
                BrowserTaskEvent::TextInput {
                    target: input,
                    text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str(value)
                        .expect("test chunk fits the fixed task payload"),
                    commit_id,
                    chunk_index,
                    chunk_count: 2,
                },
            )
        };
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::End)
            }),
            Ok(Ok(true))
        );
        let mut dispatches = 0;

        for commit_id in 1..=MAX_PENDING_TEXT_COMMITS as u64 + 1 {
            let task = make_task(commit_id, 0, "a");
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, |_, runtime| {
                    PageTaskDispatchOutcome::from(runtime.dispatch_input(input))
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }

        for commit_id in 1..=MAX_PENDING_TEXT_COMMITS as u64 + 1 {
            let task = make_task(commit_id, 1, "b");
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, |_, runtime| {
                    dispatches += 1;
                    PageTaskDispatchOutcome::from(runtime.dispatch_input(input))
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }

        assert_eq!(dispatches, 0);
        assert_eq!(
            runner.with_document(|document| document.text_input_value(input)),
            Ok(Some(format!(
                "seed{}",
                "ab".repeat(MAX_PENDING_TEXT_COMMITS)
            )))
        );
    }

    #[test]
    fn focused_text_input_keyboard_defaults_edit_at_grapheme_caret() {
        let generation = generation();
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦B";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .expect("text input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::End)
            }),
            Ok(Ok(true))
        );
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('keydown', event => { status.data = 'keydown:' + event.key + ':' + input.value + ':' + event.bubbles; }); input.addEventListener('input', event => { status.data += '|input:' + input.value + ':' + event.bubbles + ':' + event.composed; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down(target, key.script_key(), shift),
                ),
                BrowserTaskEvent::TextInput { .. } => PageTaskDispatchOutcome::default(),
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        for (key, expected_offset, key_name) in [
            (BrowserKey::End, value.len(), "End"),
            (BrowserKey::Home, 0, "Home"),
            (BrowserKey::ArrowRight, "A".len(), "ArrowRight"),
            (BrowserKey::ArrowRight, "A👨‍👩‍👧‍👦".len(), "ArrowRight"),
            (BrowserKey::ArrowLeft, "A".len(), "ArrowLeft"),
            (BrowserKey::ArrowRight, "A👨‍👩‍👧‍👦".len(), "ArrowRight"),
        ] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: input,
                    key,
                    shift: false,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.text_input_caret_offset(input),
                    document.text_input_value(input),
                )),
                Ok((Some(expected_offset), Some(value.to_owned())))
            );
            assert_eq!(
                runner.with_document(|document| document.node(status_text).map(|node| {
                    match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }
                })),
                Ok(Some(format!("keydown:{key_name}:{value}:true")))
            );
        }

        let after_family = "A👨‍👩‍👧‍👦";
        let inserted = format!("{after_family}xB");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
            .expect("text commit fits the bounded task payload");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_caret_offset(input),
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(inserted.len() - 1),
                Some(inserted.clone()),
                Some(format!(
                    "keydown:ArrowRight:{value}:true|input:{inserted}:true:true"
                )),
            ))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Backspace,
                shift: false,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(value.to_owned()),
                Some(format!(
                    "keydown:Backspace:{inserted}:true|input:{value}:true:true"
                )),
            ))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Delete,
                shift: false,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("A👨‍👩‍👧‍👦".to_owned()),
                Some(format!("keydown:Delete:{value}:true|input:A👨‍👩‍👧‍👦:true:true")),
            ))
        );
    }

    #[test]
    fn textarea_scroll_task_accumulates_rows_and_publishes_visible_changes() {
        let generation = generation();
        let mut document = Document::new();
        let textarea = document
            .create_element(
                "textarea",
                vec![Attribute::new("value", "first\nsecond\nthird\nfourth")],
            )
            .expect("textarea fits default document limits");
        document
            .append_child(document.root(), textarea)
            .expect("textarea is detached");
        let initial_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");

        for (delta_visual_lines, expected_visible_row, expected_revision) in
            [(0.4, 0, initial_revision), (0.7, 1, initial_revision + 1)]
        {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::TextareaScroll {
                    target: textarea,
                    delta_visual_lines,
                    maximum_top_visual_line: 3,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, |_, _| PageTaskDispatchOutcome::default()),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.textarea_scroll_top_visual_line(textarea),
                    document.mutation_revision(),
                )),
                Ok((Some(expected_visible_row), expected_revision))
            );
        }
        assert!(
            runner
                .with_document(|document| document.textarea_scroll_top_visual_line_offset(textarea))
                .unwrap()
                .is_some_and(|offset| (offset - 1.1).abs() < f32::EPSILON)
        );
    }

    #[test]
    fn textarea_keyboard_defaults_navigate_hard_lines_insert_line_breaks_and_honor_readonly() {
        let generation = generation();
        let mut document = Document::new();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("id", "textarea")])
            .expect("textarea fits default document limits");
        let value = "first\nA👨‍👩‍👧‍👦B\nxyz";
        let value_text = document.create_text(value).unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, value_text).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        let second_line_start = "first\n".len();
        let after_family = second_line_start + "A👨‍👩‍👧‍👦".len();
        document
            .set_text_input_caret_offset(textarea, after_family)
            .unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        r#"const area = document.getElementById('textarea'); const status = document.getElementById('status').firstChild; area.addEventListener('keydown', event => { status.data += '|key:' + event.key; if (event.key === 'End') event.preventDefault(); }); area.addEventListener('beforeinput', event => { status.data += '|before:' + event.inputType + ':' + (event.data === null); if (event.inputType === 'insertLineBreak' && status.data.includes('|cancel-next')) event.preventDefault(); }); area.addEventListener('input', event => { status.data += '|input:' + event.inputType + ':' + (event.data === null); }); document.getElementById('status').addEventListener('click', () => { status.data += '|cancel-next'; });"#
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                BrowserTaskEvent::Click { target } => {
                    PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        };
        let run_key = |key, runner: &mut PageTaskRunner, dispatch: &mut _| {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: textarea,
                    key,
                    shift: false,
                },
            );
            enqueue(runner, task);
            assert_eq!(
                run_next_skipping_select_events(runner, generation, dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        };

        for (key, expected_caret) in [
            (BrowserKey::ArrowUp, 2),
            (BrowserKey::ArrowDown, after_family),
            (BrowserKey::Home, second_line_start),
            (BrowserKey::End, second_line_start),
        ] {
            run_key(key, &mut runner, &mut dispatch);
            assert_eq!(
                runner.with_document(|document| document.text_input_caret_offset(textarea)),
                Ok(Some(expected_caret))
            );
        }
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some(
                "|key:ArrowUp|key:ArrowDown|key:Home|key:End".to_owned()
            ))
        );

        run_key(BrowserKey::Enter, &mut runner, &mut dispatch);
        let inserted_value = "first\n\nA👨‍👩‍👧‍👦B\nxyz";
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(textarea),
                document.text_input_caret_offset(textarea),
            )),
            Ok((Some(inserted_value.to_owned()), Some(second_line_start + 1)))
        );
        run_key(BrowserKey::Backspace, &mut runner, &mut dispatch);
        assert_eq!(
            runner.with_document(|document| document.text_input_value(textarea)),
            Ok(Some(value.to_owned()))
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| match node.kind() {
                NodeKind::Text(text) => text.to_string(),
                _ => String::new(),
            })),
            Ok(Some(
                "|key:ArrowUp|key:ArrowDown|key:Home|key:End|key:Enter|before:insertLineBreak:true|input:insertLineBreak:true|key:Backspace|before:deleteContentBackward:true|input:deleteContentBackward:true".to_owned()
            ))
        );

        let cancel_next = BrowserTask::new(generation, BrowserTaskEvent::Click { target: status });
        enqueue(&mut runner, cancel_next);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: cancel_next,
                jobs_attempted: 0,
            }
        );
        let caret_before_canceled_break = second_line_start;
        run_key(BrowserKey::Enter, &mut runner, &mut dispatch);
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(textarea),
                document.text_input_caret_offset(textarea),
            )),
            Ok((Some(value.to_owned()), Some(caret_before_canceled_break)))
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| match node.kind() {
                NodeKind::Text(text) => text.to_string(),
                _ => String::new(),
            })),
            Ok(Some(
                "|key:ArrowUp|key:ArrowDown|key:Home|key:End|key:Enter|before:insertLineBreak:true|input:insertLineBreak:true|key:Backspace|before:deleteContentBackward:true|input:deleteContentBackward:true|cancel-next|key:Enter|before:insertLineBreak:true".to_owned()
            ))
        );

        let readonly = runner
            .with_document_mut(|document| {
                document.create_element(
                    "textarea",
                    vec![
                        Attribute::new("id", "readonly-textarea"),
                        Attribute::new("readonly", "false"),
                    ],
                )
            })
            .unwrap()
            .unwrap();
        runner
            .with_document_mut(|document| {
                let text = document.create_text("locked")?;
                document.append_child(document.root(), readonly)?;
                document.append_child(readonly, text)?;
                document.set_text_input_caret_offset(readonly, "locked".len())
            })
            .unwrap()
            .unwrap();
        let readonly_enter = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: readonly,
                key: BrowserKey::Enter,
                shift: false,
            },
        );
        enqueue(&mut runner, readonly_enter);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                match task.event() {
                    BrowserTaskEvent::KeyDown { target, key, shift } => {
                        PageTaskDispatchOutcome::from(runtime.dispatch_key_down(
                            target,
                            key.script_key(),
                            shift,
                        ))
                    }
                    _ => PageTaskDispatchOutcome::default(),
                }
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: readonly_enter,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(readonly),
                document.text_input_caret_offset(readonly),
            )),
            Ok((Some("locked".to_owned()), Some("locked".len())))
        );
    }

    #[test]
    fn textarea_visual_default_precedes_keydown_microtasks() {
        let generation = generation();
        let mut document = Document::new();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("id", "textarea")])
            .unwrap();
        let text = document.create_text("first\nsecond\nthird").unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        document.set_text_input_caret_offset(textarea, 5).unwrap();
        let expected_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listener_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listener_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const area = document.getElementById('textarea'); const status = document.getElementById('status').firstChild; area.addEventListener('keydown', () => { Promise.resolve().then(() => { status.data = String(area.selectionStart); }); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listener_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };
        let task =
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: textarea,
                    key: BrowserKey::ArrowDown,
                    shift: false,
                },
            )
            .with_textarea_visual_caret_target(
                TextareaVisualCaretTarget::new_with_scroll_top(expected_revision, 8, 22.5, 1),
            );
        enqueue(&mut runner, task);

        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 1,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_caret_offset(textarea),
                document.text_input_preferred_vertical_x(textarea),
                document.textarea_scroll_top_visual_line(textarea),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(8), Some(22.5), Some(1), Some("8".to_owned())))
        );
    }

    #[test]
    fn stale_textarea_visual_default_falls_back_to_hard_line_navigation() {
        let generation = generation();
        let mut document = Document::new();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("id", "textarea")])
            .unwrap();
        let text = document.create_text("abc\nxy\n1234").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();
        document.set_text_input_caret_offset(textarea, 1).unwrap();
        let stale_revision = document.mutation_revision().saturating_sub(1);
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: textarea,
                key: BrowserKey::ArrowDown,
                shift: false,
            },
        )
        .with_textarea_visual_caret_target(TextareaVisualCaretTarget::new(
            stale_revision,
            9,
            40.0,
        ));
        enqueue(&mut runner, task);

        assert_eq!(
            run_next_skipping_select_events(
                &mut runner,
                generation,
                &mut |task: BrowserTask, runtime: &mut ScriptRuntime| {
                    match task.event() {
                        BrowserTaskEvent::KeyDown { target, key, shift } => {
                            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                                target,
                                key.script_key(),
                                shift,
                            ))
                        }
                        _ => PageTaskDispatchOutcome::default(),
                    }
                }
            ),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_caret_offset(textarea),
                document.text_input_preferred_vertical_x(textarea),
            )),
            Ok((Some(5), None))
        );
    }

    #[test]
    fn keydown_document_mutation_invalidates_textarea_visual_default() {
        let generation = generation();
        let mut document = Document::new();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("id", "textarea")])
            .unwrap();
        let text = document.create_text("abc\nxy\n1234").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();
        document.set_text_input_caret_offset(textarea, 1).unwrap();
        let expected_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listener_registered = false;
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: textarea,
                key: BrowserKey::ArrowDown,
                shift: false,
            },
        )
        .with_textarea_visual_caret_target(TextareaVisualCaretTarget::new(
            expected_revision,
            9,
            40.0,
        ));
        enqueue(&mut runner, task);

        assert_eq!(
            run_next_skipping_select_events(
                &mut runner,
                generation,
                &mut |task: BrowserTask, runtime: &mut ScriptRuntime| {
                    if !listener_registered {
                        assert_eq!(
                        runtime.evaluate(
                            "const area = document.getElementById('textarea'); area.addEventListener('keydown', () => { area.setSelectionRange(0, 0); });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                        listener_registered = true;
                    }
                    match task.event() {
                        BrowserTaskEvent::KeyDown { target, key, shift } => {
                            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                                target,
                                key.script_key(),
                                shift,
                            ))
                        }
                        _ => PageTaskDispatchOutcome::default(),
                    }
                }
            ),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_caret_offset(textarea),
                document.text_input_preferred_vertical_x(textarea),
            )),
            Ok((Some(4), None))
        );
    }

    #[test]
    fn prevented_keydown_skips_text_input_caret_and_deletion_defaults() {
        let generation = generation();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abc"),
                ],
            )
            .expect("text input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        document
            .set_text_input_caret_offset(input, 1)
            .expect("caret offset is inside the value");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('keydown', event => { status.data = event.key + ':' + event.cancelable; event.preventDefault(); status.data += ':' + event.defaultPrevented; }); input.addEventListener('input', () => { status.data += ':input'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        for (key, key_name, shift) in [
            (BrowserKey::ArrowRight, "ArrowRight", false),
            (BrowserKey::Backspace, "Backspace", false),
            (BrowserKey::Delete, "Delete", false),
            (BrowserKey::SelectAll, "a", false),
            (BrowserKey::SelectAll, "A", true),
            (BrowserKey::Home, "Home", true),
            (BrowserKey::End, "End", true),
        ] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: input,
                    key,
                    shift,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.text_input_value(input),
                    document.text_input_caret_offset(input),
                    document.text_input_selection_range(input),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((
                    Some("abc".to_owned()),
                    Some(1),
                    None,
                    Some(format!("{key_name}:true:true")),
                ))
            );
        }
    }

    #[test]
    fn select_all_keydown_selects_the_entire_text_input_value() {
        let generation = generation();
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦B";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .expect("text input fits default document limits");
        document.append_child(document.root(), input).unwrap();
        document
            .set_text_input_caret_offset(input, "A".len())
            .expect("caret offset is a grapheme boundary");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::SelectAll,
                shift: false,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => {
                    PageTaskDispatchOutcome::from(runtime.dispatch_key_down(
                        target,
                        key.script_key(),
                        shift,
                    ))
                }
                _ => PageTaskDispatchOutcome::default(),
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_selection_range(input),
            )),
            Ok((Some(value.to_owned()), Some((0, value.len()))))
        );
    }

    #[test]
    fn script_select_method_selection_is_replaced_by_a_later_text_commit() {
        let generation = generation();
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦B";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .expect("text input fits default document limits");
        document.append_child(document.root(), input).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");

        let select_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, select_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(task, select_task);
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); input.addEventListener('click', () => input.select());"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: select_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.text_input_selection_range(input)),
            Ok(Some((0, value.len()))),
            "the script method updates the worker-owned selection state"
        );

        let replacement =
            InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("replacement")
                .expect("replacement fits the bounded task payload");
        let edit_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text: replacement,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, edit_task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, |_, _| -> () {
                panic!("text editing events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: edit_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.text_input_selection_range(input),
            )),
            Ok((
                Some("replacement".to_owned()),
                Some("replacement".len()),
                None
            )),
            "the next user text commit replaces the range selected by script"
        );
    }

    #[test]
    fn script_set_selection_range_in_click_listener_is_replaced_by_text_commit() {
        let generation = generation();
        let mut document = Document::new();
        let value = "A🙂B";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .expect("text input fits default document limits");
        document.append_child(document.root(), input).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");

        let click_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, click_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(task, click_task);
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); \
                         input.addEventListener('click', () => \
                           input.setSelectionRange(1, 3, 'backward'));"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_selection_range(input),
                document.text_input_selection_is_backward(input),
            )),
            Ok((Some((1, "A🙂".len())), Some(true)))
        );

        let replacement = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("X")
            .expect("replacement fits the bounded task payload");
        let edit_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text: replacement,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, edit_task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, |_, _| -> () {
                panic!("text editing events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: edit_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.text_input_selection_range(input),
            )),
            Ok((Some("AXB".to_owned()), Some(2), None))
        );
    }

    #[test]
    fn prevented_enter_suppresses_only_its_keyboard_activation_click() {
        let generation = generation();
        let (document, button, status_text) = document_with_keyboard_button();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let keydown = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: button,
                key: BrowserKey::Enter,
                shift: false,
            },
        );
        let activation = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: button,
                key: KeyboardActivationKey::Enter,
            },
        );
        enqueue(&mut runner, keydown);
        enqueue(&mut runner, activation);
        let mut listeners_registered = false;
        let mut click_dispatches = 0;
        let mut dispatch = keyboard_task_dispatcher(
            "button",
            Some("Enter"),
            &mut listeners_registered,
            &mut click_dispatches,
        );

        assert!(matches!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == keydown
        ));
        assert!(matches!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == activation
        ));
        drop(dispatch);

        assert_eq!(click_dispatches, 0);
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("ready".to_owned()))
        );
    }

    #[test]
    fn prevented_space_survives_its_matching_keyup_before_activation() {
        let generation = generation();
        let (document, checkbox, status_text) = document_with_checkbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let keydown = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: checkbox,
                key: BrowserKey::Space,
                shift: false,
            },
        );
        let keyup = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyUp {
                target: checkbox,
                key: BrowserKey::Space,
                shift: false,
            },
        );
        let activation = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: checkbox,
                key: KeyboardActivationKey::Space,
            },
        );
        enqueue(&mut runner, keydown);
        enqueue(&mut runner, keyup);
        enqueue(&mut runner, activation);
        let mut listeners_registered = false;
        let mut click_dispatches = 0;
        let mut dispatch = keyboard_task_dispatcher(
            "checkbox",
            Some(" "),
            &mut listeners_registered,
            &mut click_dispatches,
        );

        for expected in [keydown, keyup, activation] {
            assert!(matches!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete { task, .. } if task == expected
            ));
        }
        drop(dispatch);

        assert_eq!(click_dispatches, 0);
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(false), Some("Ready".to_owned())))
        );
    }

    #[test]
    fn allowed_keyboard_activation_dispatches_click_and_pointer_click_clears_stale_prevention() {
        let generation = generation();
        let (document, button, status_text) = document_with_keyboard_button();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let allowed_keydown = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: button,
                key: BrowserKey::Enter,
                shift: false,
            },
        );
        let allowed_activation = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: button,
                key: KeyboardActivationKey::Enter,
            },
        );
        let prevented_keydown = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: button,
                key: BrowserKey::Space,
                shift: false,
            },
        );
        let pointer_click = click(generation, button.index());
        let later_activation = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: button,
                key: KeyboardActivationKey::Space,
            },
        );
        for task in [
            allowed_keydown,
            allowed_activation,
            prevented_keydown,
            pointer_click,
            later_activation,
        ] {
            enqueue(&mut runner, task);
        }
        let mut listeners_registered = false;
        let mut click_dispatches = 0;
        let mut dispatch = keyboard_task_dispatcher(
            "button",
            Some(" "),
            &mut listeners_registered,
            &mut click_dispatches,
        );

        for expected in [
            allowed_keydown,
            allowed_activation,
            prevented_keydown,
            pointer_click,
            later_activation,
        ] {
            assert!(matches!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete { task, .. } if task == expected
            ));
        }
        drop(dispatch);

        assert_eq!(click_dispatches, 3);
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("readyc0c1c0".to_owned()))
        );
    }

    #[test]
    fn shifted_text_input_selection_replaces_and_deletes_after_keydown() {
        let generation = generation();
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦B";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::End)
            }),
            Ok(Ok(true))
        );
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('keydown', event => { status.data = 'keydown:' + event.key + ':' + input.value; }); input.addEventListener('input', event => { status.data += '|input:' + input.value + ':' + event.composed; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down(target, key.script_key(), shift),
                ),
                BrowserTaskEvent::TextInput { .. } => PageTaskDispatchOutcome::default(),
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::ArrowLeft,
                shift: true,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_selection_range(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(("A👨‍👩‍👧‍👦".len(), value.len())),
                Some(format!("keydown:ArrowLeft:{value}")),
            ))
        );

        let replacement = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("中")
            .expect("test commit fits the fixed task payload");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text: replacement,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        let replaced = "A👨‍👩‍👧‍👦中";
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_selection_range(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(replaced.to_owned()),
                None,
                Some(format!("keydown:ArrowLeft:{value}|input:{replaced}:true")),
            ))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::ArrowLeft,
                shift: true,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.text_input_selection_range(input)),
            Ok(Some(("A👨‍👩‍👧‍👦".len(), replaced.len())))
        );

        let identical = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("中")
            .expect("test commit fits the fixed task payload");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text: identical,
                commit_id: 2,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.text_input_selection_range(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(replaced.to_owned()),
                Some(replaced.len()),
                None,
                Some(format!("keydown:ArrowLeft:{replaced}")),
            ))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::ArrowLeft,
                shift: true,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.text_input_selection_range(input)),
            Ok(Some(("A👨‍👩‍👧‍👦".len(), replaced.len())))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Delete,
                shift: false,
            },
        );
        enqueue(&mut runner, task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_selection_range(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("A👨‍👩‍👧‍👦".to_owned()),
                None,
                Some(format!("keydown:Delete:{replaced}|input:A👨‍👩‍👧‍👦:true")),
            ))
        );
    }

    #[test]
    fn shifted_home_and_end_extend_text_input_selection_without_edit_events() {
        let generation = generation();
        let value = "A👨‍👩‍👧‍👦B";
        let anchor = "A👨‍👩‍👧‍👦".len();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .expect("text input fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        document
            .set_text_input_caret_offset(input, anchor)
            .expect("caret offset follows the family emoji grapheme");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('keydown', event => { status.data += '|' + event.key + ':' + event.shiftKey; }); input.addEventListener('beforeinput', () => { status.data += '|beforeinput'; }); input.addEventListener('input', () => { status.data += '|input'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        let mut expected_status = String::from("Ready");
        for (key, key_name, shift, expected_caret, expected_selection, expected_direction) in [
            (
                BrowserKey::Home,
                "Home",
                true,
                0,
                Some((0, anchor)),
                TextInputSelectionDirection::Backward,
            ),
            (
                BrowserKey::End,
                "End",
                true,
                value.len(),
                Some((anchor, value.len())),
                TextInputSelectionDirection::Forward,
            ),
            (
                BrowserKey::Home,
                "Home",
                false,
                0,
                None,
                TextInputSelectionDirection::None,
            ),
            (
                BrowserKey::End,
                "End",
                false,
                value.len(),
                None,
                TextInputSelectionDirection::None,
            ),
        ] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: input,
                    key,
                    shift,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                run_next_skipping_select_events(&mut runner, generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            expected_status.push_str(&format!("|{key_name}:{shift}"));
            assert_eq!(
                runner.with_document(|document| (
                    document.text_input_caret_offset(input),
                    document.text_input_selection_range(input),
                    document.text_input_selection_direction(input),
                    document.text_input_value(input),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((
                    Some(expected_caret),
                    expected_selection,
                    Some(expected_direction),
                    Some(value.to_owned()),
                    Some(expected_status.clone()),
                ))
            );
        }
    }

    #[test]
    fn pointer_caret_task_updates_dom_without_script_dispatch_or_input_mutation() {
        let generation = generation();
        let (mut document, input, status_text) = document_with_text_input_and_status();
        document
            .set_text_input_value(input, "e\u{301}x")
            .expect("fixture value fits the document budget");
        let initial_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut dispatches = 0;

        for (offset, expected_caret, expected_revision) in [
            (3, Some(3), initial_revision + 1),
            (3, Some(3), initial_revision + 1),
            (2, Some(3), initial_revision + 1),
        ] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SetTextInputCaret {
                    target: input,
                    offset,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                run_next_skipping_select_events(&mut runner, generation, |_, _| {
                    dispatches += 1;
                    PageTaskDispatchOutcome::default()
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.text_input_caret_offset(input),
                    document.mutation_revision(),
                    document.text_input_value(input),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((
                    expected_caret,
                    expected_revision,
                    Some("e\u{301}x".to_owned()),
                    Some("Ready".to_owned()),
                ))
            );
        }
        assert_eq!(dispatches, 0);
    }

    #[test]
    fn pointer_selection_task_updates_range_without_script_dispatch_or_input_mutation() {
        let generation = generation();
        let (mut document, input, status_text) = document_with_text_input_and_status();
        let value = "A👨‍👩‍👧‍👦e\u{301}Z";
        document
            .set_text_input_value(input, value)
            .expect("fixture value fits the document budget");
        let family_start = "A".len();
        let family_end = family_start + "👨‍👩‍👧‍👦".len();
        let initial_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target: input,
                anchor: family_start as u32,
                focus: family_end as u32,
            },
        );
        enqueue(&mut runner, task);
        let mut dispatches = 0;

        assert_eq!(
            runner.run_next(generation, |_, _| {
                dispatches += 1;
                PageTaskDispatchOutcome::default()
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(dispatches, 0);
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.text_input_caret_offset(input),
                document.text_input_selection_range(input),
                document.mutation_revision(),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(value.to_owned()),
                Some(family_end),
                Some((family_start, family_end)),
                initial_revision + 1,
                Some("Ready".to_owned()),
            ))
        );

        let invalid_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target: input,
                anchor: family_start as u32,
                focus: (family_start + 4) as u32,
            },
        );
        enqueue(&mut runner, invalid_task);
        assert_eq!(
            run_next_skipping_select_events(&mut runner, generation, |_, _| {
                dispatches += 1;
                PageTaskDispatchOutcome::default()
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: invalid_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(dispatches, 0);
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_selection_range(input),
                document.mutation_revision(),
            )),
            Ok((Some((family_start, family_end)), initial_revision + 1))
        );
    }

    #[test]
    fn select_event_runs_after_task_and_microtask_checkpoint_and_bubbles() {
        let generation = generation();
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .unwrap();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abcd"),
                ],
            )
            .unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, input).unwrap();
        document.append_child(parent, status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatches = 0;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            dispatches += 1;
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const parent = document.getElementById('parent'); const status = document.getElementById('status').firstChild; input.addEventListener('click', () => { input.setSelectionRange(1, 3, 'forward'); status.data = 'task'; Promise.resolve().then(() => { status.data += '|task-microtask'; }); }); input.addEventListener('select', event => { event.preventDefault(); status.data += '|input:' + (event.target === input) + ':' + (event.currentTarget === input) + ':' + event.bubbles + ':' + event.cancelable + ':' + event.composed + ':' + event.defaultPrevented; Promise.resolve().then(() => { status.data += '|select-microtask'; }); }); parent.addEventListener('select', event => { status.data += '|parent:' + (event.target === input) + ':' + (event.currentTarget === parent); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::Click { target } => {
                    PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        let click_task = click(generation, input.index());
        enqueue(&mut runner, click_task);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 1,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("task|task-microtask".to_owned()))
        );

        let select_task = BrowserTask::new(generation, BrowserTaskEvent::Select { target: input });
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: select_task,
                jobs_attempted: 1,
            }
        );
        assert_eq!(dispatches, 1, "the runner dispatches select internally");
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| match node.kind() {
                NodeKind::Text(text) => text.to_string(),
                _ => String::new(),
            })),
            Ok(Some(
                "task|task-microtask|input:true:true:true:false:false:false|parent:true:true|select-microtask"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn keyboard_and_pointer_selection_changes_queue_select_events() {
        let generation = generation();
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .unwrap();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abcd"),
                ],
            )
            .unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, input).unwrap();
        document.append_child(parent, status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut host_dispatches = 0;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            host_dispatches += 1;
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const parent = document.getElementById('parent'); const status = document.getElementById('status').firstChild; input.addEventListener('select', event => { status.data += '|input:' + input.selectionStart + ',' + input.selectionEnd + ',' + input.selectionDirection + ':' + event.bubbles + ':' + event.cancelable + ':' + event.composed + ':' + (event.target === input) + ':' + (event.currentTarget === input); }); parent.addEventListener('select', event => { status.data += '|parent:' + (event.target === input) + ':' + (event.currentTarget === parent); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down(target, key.script_key(), shift),
                ),
                BrowserTaskEvent::Click { target } => {
                    PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        };
        let mut expected = String::from("Ready");

        for (event, start, end, direction) in [
            (
                BrowserTaskEvent::KeyDown {
                    target: input,
                    key: BrowserKey::ArrowRight,
                    shift: true,
                },
                0,
                1,
                "forward",
            ),
            (
                BrowserTaskEvent::SetTextInputCaret {
                    target: input,
                    offset: 3,
                },
                3,
                3,
                "none",
            ),
            (
                BrowserTaskEvent::SetTextInputSelection {
                    target: input,
                    anchor: 1,
                    focus: 3,
                },
                1,
                3,
                "forward",
            ),
            (
                BrowserTaskEvent::ClickWithTextInputCaret {
                    target: input,
                    offset: 4,
                },
                4,
                4,
                "none",
            ),
        ] {
            let task = BrowserTask::new(generation, event);
            enqueue(&mut runner, task);
            assert!(matches!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete { task: actual, .. } if actual == task
            ));
            assert_eq!(
                runner.with_document(|document| document.node(status_text).map(|node| match node
                    .kind()
                {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })),
                Ok(Some(expected.clone())),
                "selection events wait until after the host selection task"
            );

            let select_task =
                BrowserTask::new(generation, BrowserTaskEvent::Select { target: input });
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: select_task,
                    jobs_attempted: 0,
                }
            );
            expected.push_str(&format!(
                "|input:{start},{end},{direction}:true:false:false:true:true|parent:true:true"
            ));
            assert_eq!(
                runner.with_document(|document| document.node(status_text).map(|node| match node
                    .kind()
                {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })),
                Ok(Some(expected.clone()))
            );
        }

        assert_eq!(
            host_dispatches, 2,
            "caret and range tasks bypass host callbacks"
        );
    }

    #[test]
    fn select_listener_selection_change_queues_a_later_event_without_recursion() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; globalThis.selectDepth = 0; globalThis.maxSelectDepth = 0; globalThis.selectCount = 0; input.addEventListener('click', () => { input.setSelectionRange(0, 2, 'forward'); status.data = 'click'; }); input.addEventListener('select', () => { selectDepth++; maxSelectDepth = Math.max(maxSelectDepth, selectDepth); selectCount++; status.data += '|select:' + selectCount + ':' + maxSelectDepth; if (selectCount === 1) input.selectionDirection = 'backward'; selectDepth--; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::Click { target } => {
                    PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        let click_task = click(generation, input.index());
        enqueue(&mut runner, click_task);
        assert!(matches!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == click_task
        ));
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("click".to_owned()))
        );

        for (count, expected) in [(1, "click|select:1:1"), (2, "click|select:1:1|select:2:1")] {
            let select_task =
                BrowserTask::new(generation, BrowserTaskEvent::Select { target: input });
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: select_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| document.node(status_text).map(|node| match node
                    .kind()
                {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })),
                Ok(Some(expected.to_owned()))
            );
            assert_eq!(count, if expected.contains("select:2") { 2 } else { 1 });
        }
    }

    #[test]
    fn select_event_queue_overflows_are_bounded_and_observable() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        for _ in 0..MAX_PENDING_SELECT_EVENTS - 1 {
            enqueue(&mut runner, click(generation, input.index()));
        }
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('click', () => { status.data = 'clicked'; for (let index = 0; index < 65; index++) input.selectionDirection = index % 2 ? 'backward' : 'forward'; }); input.addEventListener('select', () => { status.data += '|select'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::Click { target } => {
                    PageTaskDispatchOutcome::from(runtime.dispatch_click(target))
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        };
        let first = click(generation, input.index());
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: first,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("clicked".to_owned()))
        );
        assert_eq!(
            runner.dispatch_diagnostics().select_event_queue_overflows,
            (MAX_PENDING_SELECT_EVENTS - 1) as u64,
            "one pending-buffer event and 62 runner-queue events are dropped"
        );
    }

    #[test]
    fn input_pointer_click_places_caret_before_click_dispatch() {
        let generation = generation();
        let (mut document, input, _) = document_with_text_input_and_status();
        document
            .set_text_input_value(input, "abc")
            .expect("fixture value fits the document budget");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::ClickWithTextInputCaret {
                target: input,
                offset: 1,
            },
        );
        enqueue(&mut runner, task);
        let mut dispatches = 0;

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                dispatches += 1;
                assert_eq!(
                    dispatch_task.event(),
                    BrowserTaskEvent::Click { target: input }
                );
                assert_eq!(
                    runtime.with_document(|document| document.text_input_caret_offset(input)),
                    Ok(Some(1)),
                    "the click listener observes the pointer-positioned caret"
                );
                assert_eq!(
                    runtime.with_document_mut(|document| {
                        document.set_text_input_value(input, "after-click")
                    }),
                    Ok(Ok(true))
                );
                PageTaskDispatchOutcome::default()
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(dispatches, 1);
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_caret_offset(input),
                document.text_input_value(input),
            )),
            Ok((Some("after-click".len()), Some("after-click".to_owned())))
        );
    }

    #[test]
    fn text_input_task_skips_dispatch_when_document_value_budget_rejects_insert() {
        let generation = generation();
        let mut document = Document::with_limits(DocumentLimits {
            max_nodes: 2,
            max_attributes: 2,
            max_string_payload_bytes: 20,
        })
        .expect("small custom document limits are valid");
        let input = document
            .create_element(
                "input",
                vec![Attribute::new("type", "text"), Attribute::new("value", "x")],
            )
            .expect("input fits the configured document string budget");
        let initial_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("a")
            .expect("text commit fits the bounded task payload");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text,
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("rejected input must not dispatch")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.mutation_revision(),
                document.memory_stats().string_payload_bytes,
            )),
            Ok((Some("x".to_owned()), initial_revision, 19))
        );
    }

    #[test]
    fn unsupported_text_input_targets_dispatch_no_beforeinput_events() {
        let generation = generation();
        let mut document = Document::new();
        let target = document
            .create_element("div", vec![Attribute::new("id", "target")])
            .expect("target fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status fits default document limits");
        let status_text = document
            .create_text("none")
            .expect("status text fits default document limits");
        document.append_child(document.root(), target).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const target = document.getElementById('target'); const status = document.getElementById('status').firstChild; target.addEventListener('beforeinput', event => { status.data += ':' + event.inputType; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(target)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let text_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
                    .expect("text commit fits the bounded task payload"),
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, text_task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text editing events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: text_task,
                jobs_attempted: 0,
            }
        );

        let delete_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::Backspace,
                shift: false,
            },
        );
        enqueue(&mut runner, delete_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                    target,
                    ScriptKey::Backspace,
                    false,
                ))
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: delete_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("none".to_owned()))
        );
    }

    #[test]
    fn backspace_dispatches_keydown_before_grapheme_deletion_and_bubbling_input() {
        let generation = generation();
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .unwrap();
        let value = "A👨‍👩‍👧‍👦e\u{301}";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();
        let status = document
            .create_element("span", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, input).unwrap();
        document.append_child(parent, status).unwrap();
        document.append_child(status, status_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        assert_eq!(
            runner.with_document_mut(|document| {
                document.move_text_input_caret(input, TextInputCaretMove::End)
            }),
            Ok(Ok(true))
        );
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Backspace,
                shift: false,
            },
        );
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |dispatched_task, runtime| {
                assert_eq!(dispatched_task, task);
                assert_eq!(
                    runtime.evaluate(
                        "const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; const parent = document.getElementById('parent'); input.addEventListener('keydown', event => { status.data = 'keydown:' + event.key + ':' + input.value + ':' + event.bubbles; }); input.addEventListener('beforeinput', event => { status.data += '|beforeinput:' + event.inputType + ':' + event.data + ':' + input.value + ':' + event.cancelable + ':' + event.composed; }); input.addEventListener('input', event => { status.data += '|input:' + event.inputType + ':' + event.data + ':' + input.value + ':' + event.bubbles + ':' + event.composed; }); parent.addEventListener('input', () => { status.data += '|parent'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                PageTaskDispatchOutcome::from(runtime.dispatch_key_down(
                    input,
                    ScriptKey::Backspace,
                    false,
                ))
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => "not text".to_owned(),
                }),
            )),
            Ok((
                Some("A👨‍👩‍👧‍👦".to_owned()),
                Some(format!(
                    "keydown:Backspace:{value}:true|beforeinput:deleteContentBackward:null:{value}:true:true|input:deleteContentBackward:null:A👨‍👩‍👧‍👦:true:true|parent"
                )),
            ))
        );
    }

    #[test]
    fn beforeinput_cancellation_suppresses_insert_and_grapheme_delete() {
        let generation = generation();
        let (document, input, status_text) = document_with_text_input_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let setup_task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: input });
        enqueue(&mut runner, setup_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "globalThis.events = []; const input = document.getElementById('text-input'); const status = document.getElementById('status').firstChild; input.addEventListener('beforeinput', event => { events.push([event instanceof InputEvent, event.isTrusted, Object.isFrozen(event), event.inputType, String(event.data), input.value].join(':')); status.data = events.join('|'); event.preventDefault(); throw new Error('listener failure'); }); input.addEventListener('beforeinput', event => { events.push('prevented:' + event.defaultPrevented); status.data = events.join('|'); }); input.addEventListener('input', () => { events.push('input'); status.data = events.join('|'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                runtime.dispatch_click(input)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: setup_task,
                jobs_attempted: 0,
            }
        );

        let text_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target: input,
                text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("xy")
                    .expect("text commit fits the bounded task payload"),
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        enqueue(&mut runner, text_task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("text editing events are dispatched by the page task runner")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: text_task,
                jobs_attempted: 0,
            }
        );

        let delete_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: input,
                key: BrowserKey::Backspace,
                shift: false,
            },
        );
        enqueue(&mut runner, delete_task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                    input,
                    ScriptKey::Backspace,
                    false,
                ))
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: delete_task,
                jobs_attempted: 0,
            }
        );

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seed".to_owned()),
                Some("true:true:true:insertText:xy:seed|prevented:true|true:true:true:deleteContentBackward:null:seed|prevented:true".to_owned()),
            ))
        );
        assert_eq!(runner.dispatch_diagnostics().keyboard_dispatch_errors, 2);
    }

    #[test]
    fn script_disabled_checkbox_blocks_the_next_click_before_dispatch() {
        let generation = generation();
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        document
            .append_child(document.root(), checkbox)
            .expect("checkbox is detached");
        let initial_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");

        let script_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: checkbox,
                key: BrowserKey::Enter,
                shift: false,
            },
        );
        enqueue(&mut runner, script_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(task, script_task);
                assert_eq!(
                    runtime.evaluate("document.getElementById('checkbox').disabled = true"),
                    Ok(ScriptValue::Boolean(true))
                );
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: script_task,
                jobs_attempted: 0,
            }
        );
        let disabled_revision = runner
            .with_document(|document| document.mutation_revision())
            .expect("document remains available");
        assert_eq!(disabled_revision, initial_revision + 1);

        let click_task = click(generation, checkbox.index());
        enqueue(&mut runner, click_task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("script-disabled checkbox clicks must not dispatch")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.checkbox_is_disabled(checkbox),
                document.mutation_revision(),
            )),
            Ok((Some(false), Some(true), disabled_revision)),
            "the dropped click does not activate the checkbox or mutate the document"
        );
    }

    #[test]
    fn script_attribute_methods_block_the_next_disabled_checkbox_click() {
        let generation = generation();
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        document
            .append_child(document.root(), checkbox)
            .expect("checkbox is detached");
        let initial_revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");

        let script_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: checkbox,
                key: BrowserKey::Enter,
                shift: false,
            },
        );
        enqueue(&mut runner, script_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(task, script_task);
                assert_eq!(
                    runtime.evaluate(
                        "const checkbox = document.getElementById('checkbox'); checkbox.setAttribute('disabled', ''); checkbox.toggleAttribute('disabled', false); checkbox.toggleAttribute('DISABLED', true); checkbox.hasAttribute('disabled')"
                    ),
                    Ok(ScriptValue::Boolean(true))
                );
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: script_task,
                jobs_attempted: 0,
            }
        );
        let disabled_revision = runner
            .with_document(|document| document.mutation_revision())
            .expect("document remains available");
        assert_eq!(disabled_revision, initial_revision + 3);

        let click_task = click(generation, checkbox.index());
        enqueue(&mut runner, click_task);
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("script-disabled checkbox clicks must not dispatch")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.checkbox_is_disabled(checkbox),
                document.mutation_revision(),
            )),
            Ok((Some(false), Some(true), disabled_revision)),
            "the dropped click does not activate the checkbox or mutate the document"
        );
    }

    #[test]
    fn reset_button_pointer_and_keyboard_activation_follow_click_listeners() {
        let generation = generation();
        let (mut document, _owner, input, button, child, status_text) =
            document_with_reset_button();
        document
            .set_text_input_value(input, "pointer-edit")
            .expect("the test input accepts a dirty value");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let pointer_task = click(generation, child.index());
        let keyboard_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: button,
                key: KeyboardActivationKey::Enter,
            },
        );
        enqueue(&mut runner, pointer_task);
        enqueue(&mut runner, keyboard_task);
        let mut listeners_registered = false;

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const owner = document.getElementById('owner'); const field = document.getElementById('field'); const button = document.getElementById('reset'); const status = document.getElementById('status').firstChild; status.data = ''; button.addEventListener('click', () => { status.data += 'click:' + field.value; button.type = 'RESET'; status.data += ':' + button.type; button.setAttribute('form', 'owner'); }); owner.addEventListener('reset', event => { status.data += '|reset:' + field.value + ':' + event.bubbles + ':' + event.cancelable; }); field.addEventListener('input', () => { status.data += '|input'; }); field.addEventListener('change', () => { status.data += '|change'; });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: pointer_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                assert_eq!(
                    runtime.evaluate("document.getElementById('field').value = 'keyboard-edit'; document.getElementById('status').firstChild.data += '|start'; void 0;"),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: keyboard_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seed".to_owned()),
                Some("click:pointer-edit:reset|reset:pointer-edit:true:true|startclick:keyboard-edit:reset|reset:keyboard-edit:true:true".to_owned()),
            ))
        );
    }

    #[test]
    fn submit_button_pointer_and_keyboard_activation_dispatch_trusted_events() {
        let generation = generation();
        let (document, form, button, status_text) = document_with_submit_button();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        runner.set_form_submission_defaults_enabled(true);
        let pointer_task = click(generation, button.index());
        let keyboard_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: button,
                key: KeyboardActivationKey::Enter,
            },
        );
        enqueue(&mut runner, pointer_task);
        enqueue(&mut runner, keyboard_task);

        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const form = document.getElementById('owner'); const button = document.getElementById('submit'); const status = document.getElementById('status').firstChild; form.addEventListener('submit', event => { status.data += event.isTrusted + ':' + (event.submitter === button) + '|'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: pointer_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.run_next(generation, dispatch_page_click),
            PageTaskRunOutcome::CheckpointComplete {
                task: keyboard_task,
                jobs_attempted: 0,
            }
        );
        let mut requests = Vec::new();
        assert_eq!(
            runner.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|request| request.form == form));
        assert!(requests.iter().all(|request| request.submitter == button));
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some("true:true|true:true|".to_owned()))
        );
    }

    #[test]
    fn script_submit_defaults_are_bounded_and_report_overflow() {
        let generation = generation();
        let (document, _form, button, _status_text) = document_with_submit_button();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(generation, BrowserTaskEvent::Click { target: button });
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                let script = format!(
                    "const submitter = document.getElementById('submit'); for (let i = 0; i < {}; i++) submitter.click();",
                    MAX_PENDING_FORM_SUBMISSIONS + 1
                );
                assert_eq!(
                    runtime.evaluate(&script),
                    Ok(ScriptValue::Undefined)
                );
                PageTaskDispatchOutcome::default()
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );

        let mut requests = Vec::new();
        assert_eq!(
            runner.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), MAX_PENDING_FORM_SUBMISSIONS);
        assert_eq!(
            runner
                .dispatch_diagnostics()
                .form_submission_queue_overflows,
            1
        );
    }

    #[test]
    fn reset_input_pointer_and_keyboard_activation_reset_the_current_owner() {
        let generation = generation();
        let (mut document, input, reset, status_text, _owner) = document_with_reset_input();
        document
            .set_text_input_value(input, "pointer-edit")
            .expect("the test input accepts a dirty value");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let pointer_task = click(generation, reset.index());
        let keyboard_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: reset,
                key: KeyboardActivationKey::Enter,
            },
        );
        enqueue(&mut runner, pointer_task);
        enqueue(&mut runner, keyboard_task);
        let mut listeners_registered = false;

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const field = document.getElementById('field'); const reset = document.getElementById('reset'); const status = document.getElementById('status').firstChild; status.data = ''; reset.addEventListener('click', () => { status.data += 'click:' + field.value; }); document.getElementById('owner').addEventListener('reset', () => { status.data += '|reset:' + field.value; });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: pointer_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('field').value = 'keyboard-edit'; void 0;"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: keyboard_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seed".to_owned()),
                Some(
                    "click:pointer-edit|reset:pointer-editclick:keyboard-edit|reset:keyboard-edit"
                        .to_owned()
                ),
            ))
        );
    }

    #[test]
    fn button_input_pointer_and_keyboard_activation_dispatch_click_without_form_defaults() {
        let generation = generation();
        let (mut document, input, button, status_text, _owner) = document_with_reset_input();
        document
            .set_element_attribute(button, "type", "button")
            .expect("input becomes a button input");
        document
            .set_element_attribute(button, "value", "Run")
            .expect("button label fits the attribute budget");
        document
            .set_text_input_value(input, "initial-edit")
            .expect("the test input accepts a dirty value");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let tasks = [
            click(generation, button.index()),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyboardActivate {
                    target: button,
                    key: KeyboardActivationKey::Enter,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyboardActivate {
                    target: button,
                    key: KeyboardActivationKey::Space,
                },
            ),
        ];
        for task in tasks {
            enqueue(&mut runner, task);
        }
        let mut listeners_registered = false;

        for (index, task) in tasks.into_iter().enumerate() {
            assert_eq!(
                runner.run_next(generation, |dispatch_task, runtime| {
                    if !listeners_registered {
                        assert_eq!(
                            runtime.evaluate(
                                "const form = document.getElementById('owner'); const button = document.getElementById('reset'); const status = document.getElementById('status').firstChild; status.data = ''; button.addEventListener('click', () => { status.data += 'click;'; }); form.addEventListener('reset', () => { status.data += 'reset;'; });"
                            ),
                            Ok(ScriptValue::Undefined)
                        );
                        listeners_registered = true;
                    }
                    if index > 0 {
                        assert_eq!(
                            runtime.evaluate(&format!(
                                "document.getElementById('field').value = 'edit-{index}'; void 0;"
                            )),
                            Ok(ScriptValue::Undefined)
                        );
                    }
                    dispatch_page_click(dispatch_task, runtime)
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("edit-2".to_owned()),
                Some("click;click;click;".to_owned())
            ))
        );
    }

    #[test]
    fn button_input_value_property_mutation_is_published_in_the_page_snapshot() {
        let generation = generation();
        let (mut document, _input, button, _status_text, _owner) = document_with_reset_input();
        document
            .set_element_attribute(button, "type", "button")
            .expect("input becomes a button input");
        document
            .set_element_attribute(button, "value", "Run")
            .expect("button label fits the attribute budget");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, button.index());
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "globalThis.actionInput = document.getElementById('reset'); actionInput.addEventListener('click', () => { actionInput.value = 'Updated'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );

        let mailbox =
            LatestDocumentSnapshot::new(generation, crate::DocumentSnapshotLimits::default());
        let revision = runner
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runner.capture_document_snapshot(&mailbox),
            DocumentSnapshotCaptureOutcome::Published { revision }
        );
        let crate::DocumentSnapshotTakeOutcome::Snapshot(snapshot) = mailbox.take(generation)
        else {
            panic!("the updated button label should be published");
        };
        assert_eq!(snapshot.revision(), revision);
        assert_eq!(
            snapshot
                .document()
                .button_input_render_value_cow(button, 16)
                .map(|value| value.into_owned()),
            Some("Updated".into())
        );
    }

    #[test]
    fn input_type_property_mutation_is_published_in_the_page_snapshot() {
        let generation = generation();
        let (document, _input, button, _status_text, _owner) = document_with_reset_input();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, button.index());
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "globalThis.actionInput = document.getElementById('reset'); actionInput.addEventListener('click', () => { actionInput.type = 'button'; actionInput.value = 'Run'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );

        let mailbox =
            LatestDocumentSnapshot::new(generation, crate::DocumentSnapshotLimits::default());
        let revision = runner
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runner.capture_document_snapshot(&mailbox),
            DocumentSnapshotCaptureOutcome::Published { revision }
        );
        let crate::DocumentSnapshotTakeOutcome::Snapshot(snapshot) = mailbox.take(generation)
        else {
            panic!("the updated button should be published");
        };
        assert_eq!(
            snapshot
                .document()
                .button_input_render_value_cow(button, 16)
                .map(|value| value.into_owned()),
            Some("Run".into())
        );
    }

    #[test]
    fn reset_button_honors_click_and_reset_cancellation_and_listener_errors() {
        let generation = generation();
        let (mut document, _owner, input, button, _child, status_text) =
            document_with_reset_button();
        document
            .set_element_attribute(button, "type", "reset")
            .expect("button becomes a reset button");
        document
            .set_element_attribute(button, "form", "owner")
            .expect("button associates with the control form");
        document
            .set_text_input_value(input, "dirty")
            .expect("the test input accepts a dirty value");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let tasks = [
            click(generation, button.index()),
            click(generation, button.index()),
            click(generation, button.index()),
        ];
        for task in tasks {
            enqueue(&mut runner, task);
        }
        let mut listeners_registered = false;

        for (index, task) in tasks.into_iter().enumerate() {
            let outcome = runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const form = document.getElementById('owner'); const field = document.getElementById('field'); const button = document.getElementById('reset'); const status = document.getElementById('status').firstChild; status.data = ''; globalThis.cancelResetClick = true; globalThis.cancelResetEvent = true; globalThis.throwResetEvent = false; button.addEventListener('click', event => { status.data += '|click'; if (globalThis.cancelResetClick) { globalThis.cancelResetClick = false; event.preventDefault(); } }); form.addEventListener('reset', event => { status.data += '|reset:' + field.value; if (globalThis.cancelResetEvent) { globalThis.cancelResetEvent = false; event.preventDefault(); } if (globalThis.throwResetEvent) throw new Error('reset listener'); });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                } else if index == 1 {
                    assert_eq!(
                        runtime.evaluate("document.getElementById('field').value = 'cancel-reset'; document.getElementById('status').firstChild.data += '|second'; void 0;"),
                        Ok(ScriptValue::Undefined)
                    );
                } else if index == 2 {
                    assert_eq!(
                        runtime.evaluate("document.getElementById('field').value = 'listener-error'; document.getElementById('status').firstChild.data += '|third'; globalThis.throwResetEvent = true; void 0;"),
                        Ok(ScriptValue::Undefined)
                    );
                }
                dispatch_page_click(dispatch_task, runtime)
            });
            assert_eq!(
                outcome,
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }

        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seed".to_owned()),
                Some(
                    "|click|second|click|reset:cancel-reset|third|click|reset:listener-error"
                        .to_owned()
                ),
            ))
        );
        assert_eq!(runner.dispatch_diagnostics().click_dispatch_errors, 1);
        assert!(runner.dispatch_diagnostics().dispatch_error_count() >= 1);
    }

    #[test]
    fn label_activation_forwards_to_a_reset_input() {
        let generation = generation();
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "form")])
            .unwrap();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "field"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "seed"),
                ],
            )
            .unwrap();
        let label = document
            .create_element(
                "label",
                vec![
                    Attribute::new("id", "label"),
                    Attribute::new("for", "reset"),
                ],
            )
            .unwrap();
        let reset_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "reset"),
                    Attribute::new("type", "reset"),
                ],
            )
            .unwrap();
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .unwrap();
        let status_text = document.create_text("Ready").unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, input).unwrap();
        document.append_child(form, label).unwrap();
        document.append_child(form, reset_input).unwrap();
        document.append_child(document.root(), status).unwrap();
        document.append_child(status, status_text).unwrap();
        document.set_text_input_value(input, "dirty").unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut listeners_registered = false;
        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const form = document.getElementById('form'); const label = document.getElementById('label'); const reset = document.getElementById('reset'); const status = document.getElementById('status').firstChild; status.data = ''; label.addEventListener('click', () => { status.data += 'label'; }); reset.addEventListener('click', () => { status.data += '|reset-input'; }); form.addEventListener('reset', () => { status.data += '|reset'; });"
                        ),
                        Ok(ScriptValue::Undefined),
                        "script exception: {:?}",
                        runtime.last_exception_details()
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("seed".to_owned()),
                Some("label|reset-input|reset".to_owned())
            ))
        );
    }

    #[test]
    fn label_activation_forwards_to_button_input_without_form_default() {
        let generation = generation();
        let (mut document, input, button, status_text, owner) = document_with_reset_input();
        document
            .set_element_attribute(button, "type", "button")
            .expect("input becomes a button input");
        document
            .set_text_input_value(input, "dirty")
            .expect("the test input accepts a dirty value");
        let label = document
            .create_element(
                "label",
                vec![
                    Attribute::new("id", "label"),
                    Attribute::new("for", "reset"),
                ],
            )
            .expect("label fits default document limits");
        document.append_child(owner, label).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut listeners_registered = false;

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const buttonInputOwner = document.getElementById('owner'); const buttonInputLabel = document.getElementById('label'); const buttonInputControl = document.getElementById('reset'); const buttonInputStatus = document.getElementById('status').firstChild; buttonInputStatus.data = ''; buttonInputLabel.addEventListener('click', () => { buttonInputStatus.data += 'label'; }); buttonInputControl.addEventListener('click', () => { buttonInputStatus.data += '|button'; }); buttonInputOwner.addEventListener('reset', () => { buttonInputStatus.data += '|reset'; });"
                        ),
                        Ok(ScriptValue::Undefined),
                        "script exception: {:?}",
                        runtime.last_exception_details()
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some("dirty".to_owned()), Some("label|button".to_owned())))
        );
    }

    #[test]
    fn label_activation_forwards_to_submit_input_without_form_default() {
        let generation = generation();
        let (mut document, input, submitter, status_text, owner) = document_with_reset_input();
        document
            .set_element_attribute(submitter, "type", "submit")
            .expect("input becomes a submit input");
        document
            .set_text_input_value(input, "dirty")
            .expect("the test input accepts a dirty value");
        let label = document
            .create_element(
                "label",
                vec![
                    Attribute::new("id", "label"),
                    Attribute::new("for", "reset"),
                ],
            )
            .expect("label fits default document limits");
        document.append_child(owner, label).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut listeners_registered = false;

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const submitInputLabel = document.getElementById('label'); const submitInput = document.getElementById('reset'); const submitInputStatus = document.getElementById('status').firstChild; submitInputStatus.data = ''; submitInputLabel.addEventListener('click', () => { submitInputStatus.data += 'label'; }); submitInput.addEventListener('click', () => { submitInputStatus.data += '|submit-input'; });"
                        ),
                        Ok(ScriptValue::Undefined),
                        "script exception: {:?}",
                        runtime.last_exception_details()
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.text_input_value(input),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some("dirty".to_owned()),
                Some("label|submit-input".to_owned())
            ))
        );
    }

    #[test]
    fn disabled_fieldset_suppresses_reset_and_button_input_activation() {
        let generation = generation();
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "seed"),
                ],
            )
            .unwrap();
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .unwrap();
        let reset_input = document
            .create_element("input", vec![Attribute::new("type", "reset")])
            .unwrap();
        let button_input = document
            .create_element("input", vec![Attribute::new("type", "button")])
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, input).unwrap();
        document.append_child(form, fieldset).unwrap();
        document.append_child(fieldset, reset_input).unwrap();
        document.append_child(fieldset, button_input).unwrap();
        document.set_text_input_value(input, "dirty").unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, reset_input.index());
        let button_task = click(generation, button_input.index());
        enqueue(&mut runner, task);
        enqueue(&mut runner, button_task);

        for task in [task, button_task] {
            assert_eq!(
                runner.run_next(generation, |_, _| -> PageTaskDispatchOutcome {
                    panic!("disabled input controls do not dispatch click listeners")
                }),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }
        assert_eq!(
            runner.with_document(|document| document.text_input_value(input)),
            Ok(Some("dirty".to_owned()))
        );
    }

    #[test]
    fn stale_reset_button_task_does_not_dispatch_or_reset_controls() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let generation = navigation.current_generation();
        let (mut document, _owner, input, button, _child, _status_text) =
            document_with_reset_button();
        document
            .set_element_attribute(button, "type", "reset")
            .unwrap();
        document
            .set_element_attribute(button, "form", "owner")
            .unwrap();
        document.set_text_input_value(input, "dirty").unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, button.index());
        enqueue(&mut runner, task);
        let next_generation = navigation.navigate("fixture://local/two.html");

        assert_eq!(
            runner.run_next(next_generation, |_, _| -> PageTaskDispatchOutcome {
                panic!("stale reset-button tasks do not dispatch")
            }),
            PageTaskRunOutcome::StaleGeneration {
                discarded_tasks: 1,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.text_input_value(input)),
            Ok(Some("dirty".to_owned()))
        );
    }

    #[test]
    fn interrupted_reset_listener_retires_before_applying_the_reset_default() {
        let generation = generation();
        let (mut document, _owner, input, button, _child, _status_text) =
            document_with_reset_button();
        document
            .set_element_attribute(button, "type", "reset")
            .unwrap();
        document
            .set_element_attribute(button, "form", "owner")
            .unwrap();
        document.set_text_input_value(input, "dirty").unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, button.index());
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('owner').addEventListener('reset', () => { while (true) {} }); void 0;"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::RuntimeRetired {
                task,
                reason: TaskRuntimeRetirementReason::Interrupted,
                jobs_attempted: 0,
                discarded_tasks: 0,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.text_input_value(input)),
            Ok(Some("dirty".to_owned()))
        );
    }

    #[test]
    fn label_click_dispatches_label_then_control_input_and_change() {
        let generation = generation();
        let (document, label, checkbox, status_text) =
            document_with_label_checkbox_and_status(false);
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut listeners_registered = false;
        let mut click_dispatches = 0;

        assert!(matches!(
            runner.run_next(generation, |dispatch_task, runtime| {
                click_dispatches += 1;
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const label = document.getElementById('label'); const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status').firstChild; label.addEventListener('click', () => { status.data = 'label:' + checkbox.checked; }); checkbox.addEventListener('click', () => { status.data += '|control:' + checkbox.checked; }); checkbox.addEventListener('input', () => { status.data += '|input'; }); checkbox.addEventListener('change', () => { status.data += '|change'; });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(click_dispatches, 2);
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(true),
                Some("label:false|control:true|input|change".to_owned()),
            ))
        );
    }

    #[test]
    fn paired_label_click_preserves_second_click_detail_for_forwarded_control() {
        let generation = generation();
        let (document, label, checkbox, status_text) =
            document_with_label_checkbox_and_status(false);
        let position = acro_geometry::Point::new(13.5, 5.25);
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::ClickAndDoubleClick {
                target: label,
                caret_offset: None,
            }
            .with_pointer_position(position),
        );
        enqueue(&mut runner, task);
        let mut listeners_registered = false;

        assert!(matches!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const label = document.getElementById('label'); const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status').firstChild; const pointerFields = event => [event.pointerId, event.pointerType, event.isPrimary, event.button, event.buttons].join(':'); label.addEventListener('click', event => { status.data = 'label:' + event.detail + ':' + event.clientX + ',' + event.clientY + ':' + pointerFields(event); }); checkbox.addEventListener('click', event => { status.data += '|control:' + event.detail + ':' + event.clientX + ',' + event.clientY + ':' + pointerFields(event); }); checkbox.addEventListener('input', () => { status.data += '|input'; }); checkbox.addEventListener('change', () => { status.data += '|change'; }); label.addEventListener('dblclick', event => { status.data += '|dbl:' + event.detail + ':' + event.clientX + ',' + event.clientY + ':' + (event.pointerId === undefined); });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));

        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(true),
                Some(
                    "label:2:13.5,5.25:1:mouse:false:0:0|control:2:13.5,5.25:1:mouse:false:0:0|input|change|dbl:2:13.5,5.25:true".to_owned()
                )
            ))
        );
    }

    #[test]
    fn prevented_label_click_suppresses_associated_control_activation() {
        let generation = generation();
        let (document, label, checkbox, status_text) =
            document_with_label_checkbox_and_status(false);
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut click_dispatches = 0;

        assert!(matches!(
            runner.run_next(generation, |dispatch_task, runtime| {
                click_dispatches += 1;
                assert_eq!(
                    runtime.evaluate(
                        "const label = document.getElementById('label'); const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status').firstChild; label.addEventListener('click', event => { status.data = 'label'; event.preventDefault(); }); checkbox.addEventListener('click', () => { status.data += '|control'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(click_dispatches, 1);
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(false), Some("label".to_owned())))
        );
    }

    #[test]
    fn prevented_control_click_rolls_back_label_activation_and_skips_default_events() {
        let generation = generation();
        let (document, label, checkbox, status_text) =
            document_with_label_checkbox_and_status(false);
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut listeners_registered = false;

        assert!(matches!(
            runner.run_next(generation, |dispatch_task, runtime| {
                if !listeners_registered {
                    assert_eq!(
                        runtime.evaluate(
                            "const label = document.getElementById('label'); const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status').firstChild; label.addEventListener('click', () => { status.data = 'label'; }); checkbox.addEventListener('click', event => { status.data += '|control:' + checkbox.checked; event.preventDefault(); }); checkbox.addEventListener('input', () => { status.data += '|input'; }); checkbox.addEventListener('change', () => { status.data += '|change'; });"
                        ),
                        Ok(ScriptValue::Undefined)
                    );
                    listeners_registered = true;
                }
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(false), Some("label|control:true".to_owned())))
        );
    }

    #[test]
    fn disabled_label_control_receives_no_synthetic_click() {
        let generation = generation();
        let (document, label, checkbox, status_text) =
            document_with_label_checkbox_and_status(true);
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, label.index());
        enqueue(&mut runner, task);
        let mut click_dispatches = 0;

        assert!(matches!(
            runner.run_next(generation, |dispatch_task, runtime| {
                click_dispatches += 1;
                assert_eq!(
                    runtime.evaluate(
                        "const label = document.getElementById('label'); const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status').firstChild; label.addEventListener('click', () => { status.data = 'label'; }); checkbox.addEventListener('click', () => { status.data += '|control'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(click_dispatches, 1);
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(false), Some("label".to_owned())))
        );
    }

    #[test]
    fn non_checkbox_click_does_not_dispatch_input_or_change() {
        let generation = generation();
        let (document, status_text) = document_with_status("Ready");
        let target = NodeId::from_index(1).expect("first document element has a node ID");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        enqueue(&mut runner, click(generation, target.index()));

        let outcome = runner.run_next(generation, |task, runtime| {
            assert_eq!(task.event(), BrowserTaskEvent::Click { target });
            assert_eq!(
                runtime.evaluate(
                    "const status = document.getElementById('status'); status.addEventListener('input', () => { status.firstChild.data = 'input'; }); status.addEventListener('change', () => { status.firstChild.data = 'change'; });"
                ),
                Ok(ScriptValue::Undefined)
            );
            let _ = runtime.dispatch_click(target);
        });

        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { .. }
        ));
        assert_eq!(
            runner.with_document(|document| {
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            }),
            Ok(Some("Ready".to_owned()))
        );
    }

    #[test]
    fn details_summary_pointer_and_keyboard_defaults_toggle_once_and_honor_cancellation() {
        let generation = generation();
        let mut document = Document::new();
        let details = document.create_element("details", vec![]).unwrap();
        let summary = document.create_element("summary", vec![]).unwrap();
        let summary_text = document.create_text("Details").unwrap();
        let link = document
            .create_element("a", vec![Attribute::new("href", "/next")])
            .unwrap();
        let link_text = document.create_text("link").unwrap();
        let later_summary = document.create_element("summary", vec![]).unwrap();
        document.append_child(document.root(), details).unwrap();
        document.append_child(details, summary).unwrap();
        document.append_child(summary, summary_text).unwrap();
        document.append_child(summary, link).unwrap();
        document.append_child(link, link_text).unwrap();
        document.append_child(details, later_summary).unwrap();

        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let tasks = [
            click(generation, summary.index()),
            click(generation, summary.index()),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyboardActivate {
                    target: summary,
                    key: KeyboardActivationKey::Enter,
                },
            ),
            BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyboardActivate {
                    target: summary,
                    key: KeyboardActivationKey::Space,
                },
            ),
            click(generation, later_summary.index()),
            click(generation, link.index()),
        ];
        let expected_open = [false, true, false, true, true, true];
        let mut listeners_registered = false;
        let initial_revision = runner
            .with_document(|document| document.mutation_revision())
            .unwrap();
        let mut expected_revision = initial_revision;

        for (index, task) in tasks.into_iter().enumerate() {
            enqueue(&mut runner, task);
            assert!(matches!(
                runner.run_next(generation, |dispatch_task, runtime| {
                    if !listeners_registered {
                        assert_eq!(
                            runtime.evaluate(
                                "const summary = document.querySelector('summary'); globalThis.cancelDisclosureClick = true; summary.addEventListener('click', event => { if (globalThis.cancelDisclosureClick) { globalThis.cancelDisclosureClick = false; event.preventDefault(); } });"
                            ),
                            Ok(ScriptValue::Undefined)
                        );
                        listeners_registered = true;
                    }
                    dispatch_page_click(dispatch_task, runtime)
                }),
                PageTaskRunOutcome::CheckpointComplete { task: completed, .. }
                    if completed == task
            ));

            let changed = index == 1 || (2..=3).contains(&index);
            if changed {
                expected_revision += 1;
            }
            assert_eq!(
                runner.with_document(|document| (
                    document.details_is_open(details),
                    document.mutation_revision(),
                )),
                Ok((Some(expected_open[index]), expected_revision)),
                "activation {index} has one uncanceled default effect"
            );
        }
    }

    #[test]
    fn stale_details_activation_cannot_mutate_the_replacement_generation() {
        let generation = generation();
        let replacement_generation =
            NavigationController::new("fixture://local/replacement.html").current_generation();
        let mut document = Document::new();
        let details = document.create_element("details", vec![]).unwrap();
        let summary = document.create_element("summary", vec![]).unwrap();
        document.append_child(document.root(), details).unwrap();
        document.append_child(details, summary).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, summary.index());
        enqueue(&mut runner, task);

        assert!(matches!(
            runner.run_next(replacement_generation, |_, _| -> PageTaskDispatchOutcome {
                unreachable!("stale task is not dispatched")
            }),
            PageTaskRunOutcome::StaleGeneration { .. }
        ));
        assert_eq!(
            runner.with_document(|document| document.details_is_open(details)),
            Ok(Some(false))
        );
    }

    #[test]
    fn paired_double_click_follows_click_defaults_before_the_microtask_checkpoint() {
        let generation = generation();
        let (document, target, status_text) = document_with_checkbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status').firstChild; checkbox.addEventListener('click', event => { status.data += '|click:' + event.detail + ':' + event.clientX + ',' + event.clientY; Promise.resolve().then(() => { status.data += '|micro-click'; }); }); checkbox.addEventListener('input', () => { status.data += '|input'; }); checkbox.addEventListener('change', () => { status.data += '|change'; }); checkbox.addEventListener('dblclick', event => { event.preventDefault(); status.data += '|dbl:' + event.detail + ':' + event.clientX + ',' + event.clientY + ':' + checkbox.checked + ':' + event.defaultPrevented; Promise.resolve().then(() => { status.data += '|micro-dbl'; }); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::Click { target }
                | BrowserTaskEvent::ClickWithPosition { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClick { target, .. }
                | BrowserTaskEvent::ClickAndDoubleClickWithPosition { target, .. } => {
                    dispatch_click_task(task.event(), target, runtime)
                }
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        let first_click = click(generation, target.index());
        enqueue(&mut runner, first_click);
        assert!(matches!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == first_click
        ));
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some(
                "Ready|click:1:0,0|input|change|micro-click".to_owned()
            ))
        );

        let paired_click = BrowserTask::new(
            generation,
            BrowserTaskEvent::ClickAndDoubleClick {
                target,
                caret_offset: None,
            }
            .with_pointer_position(acro_geometry::Point::new(18.5, 11.25)),
        );
        enqueue(&mut runner, paired_click);
        assert!(matches!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == paired_click
        ));
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some(
                "Ready|click:1:0,0|input|change|micro-click|click:2:18.5,11.25|input|change|dbl:2:18.5,11.25:false:true|micro-click|micro-dbl"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn radio_click_pre_activates_then_dispatches_input_and_change_in_order() {
        let generation = generation();
        let (document, first, second, status_text) = document_with_radio_group_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, second.index());
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |dispatch_task, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const first = document.getElementById('first'); const second = document.getElementById('second'); const status = document.getElementById('status'); second.addEventListener('click', event => { status.firstChild.data = `click:${first.checked}:${second.checked}:${event.detail}`; }); second.addEventListener('input', event => { status.firstChild.data += '|input:' + (event instanceof InputEvent); }); second.addEventListener('change', event => { status.firstChild.data += '|change:' + (event instanceof InputEvent); });"
                ),
                Ok(ScriptValue::Undefined)
            );
            let detail = dispatch_task
                .event()
                .click_detail()
                .expect("keyboard activation carries click detail");
            PageTaskDispatchOutcome::from(
                runtime.dispatch_click_with_detail_outcome(second, detail),
            )
        });

        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((
                Some(false),
                Some(true),
                Some("click:false:true:1|input:false|change:false".to_owned())
            ))
        );
    }

    #[test]
    fn listbox_pointer_and_arrow_selection_skip_disabled_options_and_dispatch_events() {
        let generation = generation();
        let (document, select, first, disabled, third, status_text) =
            document_with_listbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let click_task = click(generation, third.index());
        enqueue(&mut runner, click_task);
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('click', () => { status.firstChild.data = 'click:' + select.selectedIndex; }); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => dispatch_page_click(task, runtime),
            }
        };

        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(2), Some("click:0|input:2|change:2".to_owned())))
        );

        for (key, selected_index, expected_status) in [
            (
                BrowserKey::ArrowUp,
                0,
                "click:0|input:2|change:2|input:0|change:0",
            ),
            (
                BrowserKey::End,
                2,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2",
            ),
            (
                BrowserKey::Home,
                0,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0",
            ),
            (
                BrowserKey::Home,
                0,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0",
            ),
        ] {
            let key_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key,
                    shift: false,
                },
            );
            enqueue(&mut runner, key_task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: key_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((Some(selected_index), Some(expected_status.to_owned())))
            );
        }

        let disabled_click = click(generation, disabled.index());
        enqueue(&mut runner, disabled_click);
        assert_eq!(
            runner.run_next(generation, |_, _| -> PageTaskDispatchOutcome {
                panic!("disabled listbox options do not dispatch click listeners")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: disabled_click,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.select_selected_index(select)),
            Ok(Some(0))
        );
        assert_eq!(
            runner.with_document(|document| document.node(status_text).map(|node| {
                match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }
            })),
            Ok(Some(
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0"
                    .to_owned()
            ))
        );
        assert_eq!(
            runner.with_document(|document| document.select_selected_option(select)),
            Ok(Some(first))
        );
    }

    #[test]
    fn size_one_select_option_click_updates_selection_after_click_and_skips_disabled_groups() {
        let generation = generation();
        let (mut document, select, _first, disabled, grouped, status_text) =
            document_with_grouped_listbox_and_status();
        document
            .set_element_attribute_value(select, "size", "1")
            .unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('click', () => { status.firstChild.data = 'click:' + select.selectedIndex; }); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            dispatch_page_click(task, runtime)
        };

        let grouped_click = click(generation, grouped.index());
        enqueue(&mut runner, grouped_click);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: grouped_click,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(2), Some("click:0|input:2|change:2".to_owned())))
        );

        let disabled_click = click(generation, disabled.index());
        enqueue(&mut runner, disabled_click);
        assert_eq!(
            runner.run_next(generation, |_, _| -> PageTaskDispatchOutcome {
                panic!("an option in a disabled optgroup does not dispatch click listeners")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: disabled_click,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(2), Some("click:0|input:2|change:2".to_owned())))
        );
    }

    #[test]
    fn prevented_size_one_select_option_click_preserves_selection_and_events() {
        let generation = generation();
        let (mut document, select, _first, _disabled, third, status_text) =
            document_with_listbox_and_status();
        document
            .set_element_attribute_value(select, "size", "1")
            .unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let click_task = click(generation, third.index());
        enqueue(&mut runner, click_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); select.addEventListener('click', event => event.preventDefault()); select.addEventListener('input', () => { throw new Error('prevented click changed selection'); }); select.addEventListener('change', () => { throw new Error('prevented click changed selection'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(0), Some("Ready".to_owned())))
        );
    }

    #[test]
    fn listbox_grouped_options_support_user_routes_and_disabled_optgroups() {
        let generation = generation();
        let (document, select, first, disabled, grouped, status_text) =
            document_with_grouped_listbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let disabled_click = click(generation, disabled.index());
        enqueue(&mut runner, disabled_click);
        assert_eq!(
            runner.run_next(generation, |_, _| -> PageTaskDispatchOutcome {
                panic!("an option in a disabled optgroup must not dispatch click listeners")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: disabled_click,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(0), Some("Ready".to_owned())))
        );

        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('click', () => { status.firstChild.data = 'click:' + select.selectedIndex; }); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => dispatch_page_click(task, runtime),
            }
        };

        let grouped_click = click(generation, grouped.index());
        enqueue(&mut runner, grouped_click);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: grouped_click,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.select_selected_option(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((
                Some(2),
                Some(grouped),
                Some("click:0|input:2|change:2".to_owned())
            ))
        );

        for (key, expected_index, expected_status) in [
            (
                BrowserKey::ArrowUp,
                0,
                "click:0|input:2|change:2|input:0|change:0",
            ),
            (
                BrowserKey::ArrowDown,
                2,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2",
            ),
            (
                BrowserKey::ArrowUp,
                0,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0",
            ),
        ] {
            let key_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key,
                    shift: false,
                },
            );
            enqueue(&mut runner, key_task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: key_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    })
                )),
                Ok((Some(expected_index), Some(expected_status.to_owned())))
            );
        }

        for (commit_id, prefix, expected_index, expected_status) in [
            (
                1,
                "eve",
                2,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0|input:2|change:2",
            ),
            (
                2,
                "clo",
                2,
                "click:0|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0|input:2|change:2",
            ),
        ] {
            let key_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key: BrowserKey::Other,
                    shift: false,
                },
            );
            let typeahead_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str(prefix).unwrap(),
                    commit_id,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            );
            enqueue(&mut runner, key_task);
            enqueue(&mut runner, typeahead_task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: key_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: typeahead_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| document.select_selected_index(select)),
                Ok(Some(expected_index))
            );
            assert_eq!(
                runner.with_document(|document| document.node(status_text).map(|node| match node
                    .kind()
                {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })),
                Ok(Some(expected_status.to_owned()))
            );
        }

        assert_eq!(
            runner.with_document(|document| document.select_selected_option(select)),
            Ok(Some(grouped))
        );
        assert_eq!(
            runner.with_document(|document| document.select_selected_index(select)),
            Ok(Some(2))
        );
        assert_eq!(
            runner.with_document(|document| document.option_is_disabled(first)),
            Ok(Some(false))
        );
    }

    #[test]
    fn prevented_listbox_click_and_key_defaults_keep_the_current_selection() {
        let generation = generation();
        let (document, select, _first, _disabled, third, status_text) =
            document_with_listbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let click_task = click(generation, third.index());
        enqueue(&mut runner, click_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); select.addEventListener('click', event => event.preventDefault()); select.addEventListener('input', () => { throw new Error('prevented click changed selection'); }); select.addEventListener('change', () => { throw new Error('prevented click changed selection'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: click_task,
                jobs_attempted: 0,
            }
        );

        let key_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::ArrowDown,
                shift: false,
            },
        );
        enqueue(&mut runner, key_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('choices').addEventListener('keydown', event => event.preventDefault())"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                    panic!("the listbox default test dispatches keydown")
                };
                PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                )
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: key_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(0), Some("Ready".to_owned())))
        );

        let end_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::End,
                shift: false,
            },
        );
        enqueue(&mut runner, end_task);
        assert_eq!(
            runner.run_next(generation, |task, runtime| {
                let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                    panic!("the listbox default test dispatches keydown")
                };
                PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                    target,
                    key.script_key(),
                    shift,
                ))
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: end_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(0), Some("Ready".to_owned())))
        );
    }

    #[test]
    fn listbox_home_end_skip_disabled_endpoint_options() {
        let generation = generation();
        let mut document = Document::new();
        let select = document
            .create_element("select", vec![Attribute::new("size", "2")])
            .expect("listbox fits default document limits");
        let disabled_first = document
            .create_element("option", vec![Attribute::new("disabled", "")])
            .expect("disabled first option fits default document limits");
        let first_enabled = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .expect("first enabled option fits default document limits");
        let last_enabled = document
            .create_element("option", Vec::new())
            .expect("last enabled option fits default document limits");
        let disabled_last = document
            .create_element("option", vec![Attribute::new("disabled", "")])
            .expect("disabled last option fits default document limits");
        document.append_child(document.root(), select).unwrap();
        for option in [disabled_first, first_enabled, last_enabled, disabled_last] {
            document.append_child(select, option).unwrap();
        }
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                panic!("the listbox Home/End test dispatches keydown")
            };
            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                target,
                key.script_key(),
                shift,
            ))
        };

        for (key, expected_index) in [(BrowserKey::End, 2), (BrowserKey::Home, 1)] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key,
                    shift: false,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| document.select_selected_index(select)),
                Ok(Some(expected_index))
            );
        }
    }

    #[test]
    fn size_one_select_keyboard_defaults_respect_cancellation_and_disabled_options() {
        let generation = generation();
        let (mut document, select, _first, _disabled, _third, status_text) =
            document_with_listbox_and_status();
        document
            .set_element_attribute_value(select, "size", "1")
            .unwrap();
        assert_eq!(document.select_is_display_size_one(select), Some(true));
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); globalThis.cancelNextSelectKey = true; select.addEventListener('keydown', event => { if (globalThis.cancelNextSelectKey && event.key === 'ArrowDown') { globalThis.cancelNextSelectKey = false; event.preventDefault(); } }); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                panic!("the size-one select test dispatches keydown")
            };
            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                target,
                key.script_key(),
                shift,
            ))
        };

        for (key, expected_index, expected_status) in [
            (BrowserKey::ArrowDown, 0, "Ready"),
            (BrowserKey::ArrowDown, 2, "Ready|input:2|change:2"),
            (BrowserKey::ArrowDown, 2, "Ready|input:2|change:2"),
            (
                BrowserKey::Home,
                0,
                "Ready|input:2|change:2|input:0|change:0",
            ),
            (
                BrowserKey::End,
                2,
                "Ready|input:2|change:2|input:0|change:0|input:2|change:2",
            ),
            (
                BrowserKey::ArrowUp,
                0,
                "Ready|input:2|change:2|input:0|change:0|input:2|change:2|input:0|change:0",
            ),
        ] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key,
                    shift: false,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    })
                )),
                Ok((Some(expected_index), Some(expected_status.to_owned())))
            );
        }
    }

    #[test]
    fn suppressed_size_one_select_default_still_dispatches_keydown() {
        let generation = generation();
        let (mut document, select, _first, _disabled, _third, status_text) =
            document_with_listbox_and_status();
        document
            .set_element_attribute_value(select, "size", "1")
            .unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('keydown', event => { status.firstChild.data += '|key:' + event.key; }); select.addEventListener('input', () => { status.firstChild.data += '|input'; }); select.addEventListener('change', () => { status.firstChild.data += '|change'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                panic!("the suppressed-default test dispatches keydown")
            };
            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                target,
                key.script_key(),
                shift,
            ))
        };
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::ArrowDown,
                shift: false,
            },
        )
        .with_suppressed_select_key_default();
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(0), Some("Ready|key:ArrowDown".to_owned())))
        );

        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::PageDown,
                shift: false,
            },
        )
        .with_suppressed_select_key_default();
        enqueue(&mut runner, task);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(0), Some("Ready|key:ArrowDown|key:PageDown".to_owned())))
        );
    }

    #[test]
    fn keydown_option_default_uses_worker_selection_events() {
        let generation = generation();
        let (mut document, select, _first, _disabled, third, status_text) =
            document_with_listbox_and_status();
        document
            .set_element_attribute_value(select, "size", "1")
            .unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); globalThis.preventNextSelectKey = true; select.addEventListener('keydown', event => { status.firstChild.data += '|key:' + event.key; if (globalThis.preventNextSelectKey) { globalThis.preventNextSelectKey = false; event.preventDefault(); } }); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                panic!("the option selection test dispatches keydown")
            };
            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                target,
                key.script_key(),
                shift,
            ))
        };
        let cancelled_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Enter,
                shift: false,
            },
        )
        .with_select_option_key_default(third);
        enqueue(&mut runner, cancelled_task);

        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: cancelled_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(0), Some("Ready|key:Enter".to_owned())))
        );

        let allowed_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Enter,
                shift: false,
            },
        )
        .with_select_option_key_default(third);
        enqueue(&mut runner, allowed_task);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: allowed_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((
                Some(2),
                Some("Ready|key:Enter|key:Enter|input:2|change:2".to_owned())
            ))
        );
    }

    #[test]
    fn listbox_typeahead_matches_labels_wraps_and_skips_disabled_options() {
        let generation = generation();
        let (mut document, select, first, disabled, third, status_text) =
            document_with_listbox_and_status();
        let first_text = document.create_text("Morning").unwrap();
        let disabled_text = document.create_text("Closed").unwrap();
        let third_text = document.create_text("Evening").unwrap();
        document.append_child(first, first_text).unwrap();
        document.append_child(disabled, disabled_text).unwrap();
        document.append_child(third, third_text).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        for (commit_id, prefix, expected_index, expected_status) in [
            (1, "even", 2, "Ready|input:2|change:2"),
            (2, "MOR", 0, "Ready|input:2|change:2|input:0|change:0"),
            (3, "mor", 0, "Ready|input:2|change:2|input:0|change:0"),
            (4, "x", 0, "Ready|input:2|change:2|input:0|change:0"),
            (5, "clo", 0, "Ready|input:2|change:2|input:0|change:0"),
        ] {
            let key_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key: BrowserKey::Other,
                    shift: false,
                },
            );
            let typeahead_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str(prefix).unwrap(),
                    commit_id,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            );
            enqueue(&mut runner, key_task);
            enqueue(&mut runner, typeahead_task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: key_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: typeahead_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((Some(expected_index), Some(expected_status.to_owned())))
            );
        }
    }

    #[test]
    fn size_one_select_typeahead_requires_uncanceled_keydown_and_a_complete_valid_commit() {
        let generation = generation();
        let (mut document, select, first, disabled, third, status_text) =
            document_with_listbox_and_status();
        document
            .set_element_attribute_value(select, "size", "1")
            .unwrap();
        assert_eq!(document.select_is_display_size_one(select), Some(true));
        for (option, label) in [(first, "Morning"), (disabled, "Closed"), (third, "Evening")] {
            let text = document.create_text(label).unwrap();
            document.append_child(option, text).unwrap();
        }
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); globalThis.cancelNextSelectKey = true; select.addEventListener('keydown', event => { if (globalThis.cancelNextSelectKey) { globalThis.cancelNextSelectKey = false; event.preventDefault(); } }); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };

        for (commit_id, prefix, chunk_index, chunk_count, expected_index, expected_status) in [
            (1, "eve", 0, 1, 0, "Ready"),
            (2, "eve", 0, 1, 2, "Ready|input:2|change:2"),
            (3, "clo", 0, 1, 2, "Ready|input:2|change:2"),
            (4, "mor", 0, 1, 0, "Ready|input:2|change:2|input:0|change:0"),
            (5, "eve", 1, 2, 0, "Ready|input:2|change:2|input:0|change:0"),
        ] {
            let key_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key: BrowserKey::Other,
                    shift: false,
                },
            );
            let typeahead_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str(prefix).unwrap(),
                    commit_id,
                    chunk_index,
                    chunk_count,
                },
            );
            enqueue(&mut runner, key_task);
            enqueue(&mut runner, typeahead_task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: key_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: typeahead_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((Some(expected_index), Some(expected_status.to_owned())))
            );
        }

        let key_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Other,
                shift: false,
            },
        );
        let first_chunk = BrowserTask::new(
            generation,
            BrowserTaskEvent::SelectTypeahead {
                target: select,
                text: InlineUtf8::try_from_str("e").unwrap(),
                commit_id: 6,
                chunk_index: 0,
                chunk_count: 2,
            },
        );
        let final_chunk = BrowserTask::new(
            generation,
            BrowserTaskEvent::SelectTypeahead {
                target: select,
                text: InlineUtf8::try_from_str("ve").unwrap(),
                commit_id: 6,
                chunk_index: 1,
                chunk_count: 2,
            },
        );
        for task in [key_task, first_chunk, final_chunk] {
            enqueue(&mut runner, task);
        }
        for task in [key_task, first_chunk] {
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((
                    Some(0),
                    Some("Ready|input:2|change:2|input:0|change:0".to_owned())
                )),
                "selection and events wait for the final native text chunk",
            );
        }
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: final_chunk,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((
                Some(2),
                Some("Ready|input:2|change:2|input:0|change:0|input:2|change:2".to_owned())
            ))
        );
    }

    #[test]
    fn listbox_typeahead_waits_for_the_complete_ordered_commit() {
        let generation = generation();
        let (mut document, select, first, _disabled, third, status_text) =
            document_with_listbox_and_status();
        for (option, label) in [(first, "Morning"), (third, "Evening")] {
            let text = document.create_text(label).unwrap();
            document.append_child(option, text).unwrap();
        }
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };
        let key_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Other,
                shift: false,
            },
        );
        enqueue(&mut runner, key_task);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: key_task,
                jobs_attempted: 0,
            }
        );

        for (chunk_index, value) in [(0, "E"), (1, "v"), (2, "e")] {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str(value).unwrap(),
                    commit_id: 1,
                    chunk_index,
                    chunk_count: 3,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
            let complete = chunk_index == 2;
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((
                    Some(if complete { 2 } else { 0 }),
                    Some(if complete {
                        "Ready|input:2|change:2".to_owned()
                    } else {
                        "Ready".to_owned()
                    }),
                ))
            );
        }
    }

    #[test]
    fn listbox_typeahead_queue_pressure_does_not_apply_partial_commits() {
        let generation = generation();
        let (mut document, select, first, _disabled, third, status_text) =
            document_with_listbox_and_status();
        for (option, label) in [(first, "Morning"), (third, "Evening")] {
            let text = document.create_text(label).unwrap();
            document.append_child(option, text).unwrap();
        }
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut listeners_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            if !listeners_registered {
                assert_eq!(
                    runtime.evaluate(
                        "const select = document.getElementById('choices'); const status = document.getElementById('status'); select.addEventListener('input', () => { status.firstChild.data += '|input:' + select.selectedIndex; }); select.addEventListener('change', () => { status.firstChild.data += '|change:' + select.selectedIndex; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listeners_registered = true;
            }
            match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            }
        };
        let key_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Other,
                shift: false,
            },
        );
        enqueue(&mut runner, key_task);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: key_task,
                jobs_attempted: 0,
            }
        );

        let first_chunk = BrowserTask::new(
            generation,
            BrowserTaskEvent::SelectTypeahead {
                target: select,
                text: InlineUtf8::try_from_str("E").unwrap(),
                commit_id: 42,
                chunk_index: 0,
                chunk_count: 2,
            },
        );
        enqueue(&mut runner, first_chunk);
        for filler_index in 0..crate::BROWSER_TASK_QUEUE_CAPACITY - 1 {
            let filler_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str("z").unwrap(),
                    commit_id: 100 + filler_index as u64,
                    chunk_index: 1,
                    chunk_count: 2,
                },
            );
            enqueue(&mut runner, filler_task);
        }

        let dropped_last_chunk = BrowserTask::new(
            generation,
            BrowserTaskEvent::SelectTypeahead {
                target: select,
                text: InlineUtf8::try_from_str("v").unwrap(),
                commit_id: 42,
                chunk_index: 1,
                chunk_count: 2,
            },
        );
        assert_eq!(
            runner.enqueue(dropped_last_chunk),
            PageTaskEnqueueOutcome::Queued(crate::BrowserTaskPushOutcome::QueueFull)
        );

        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: first_chunk,
                jobs_attempted: 0,
            }
        );
        for filler_index in 0..crate::BROWSER_TASK_QUEUE_CAPACITY - 1 {
            let filler_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str("z").unwrap(),
                    commit_id: 100 + filler_index as u64,
                    chunk_index: 1,
                    chunk_count: 2,
                },
            );
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: filler_task,
                    jobs_attempted: 0,
                }
            );
        }
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(0), Some("Ready".to_owned())))
        );

        enqueue(&mut runner, dropped_last_chunk);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: dropped_last_chunk,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(2), Some("Ready|input:2|change:2".to_owned()),))
        );
    }

    #[test]
    fn malformed_listbox_typeahead_chunks_do_not_change_selection() {
        let generation = generation();
        let (mut document, select, first, _disabled, third, status_text) =
            document_with_listbox_and_status();
        for (option, label) in [(first, "Morning"), (third, "Evening")] {
            let text = document.create_text(label).unwrap();
            document.append_child(option, text).unwrap();
        }
        for (case_index, (continuation_id, target, chunk_index, chunk_count)) in [
            (101, select, 1, 3),
            (2, status_text, 1, 3),
            (3, select, 1, 2),
            (4, select, 2, 3),
        ]
        .into_iter()
        .enumerate()
        {
            let commit_id = case_index as u64 + 1;
            let mut runner =
                PageTaskRunner::new(generation, document.clone(), ScriptLimits::default())
                    .expect("page task runner starts");
            let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| match task.event() {
                BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                    runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
                ),
                _ => PageTaskDispatchOutcome::default(),
            };
            let key_task = BrowserTask::new(
                generation,
                BrowserTaskEvent::KeyDown {
                    target: select,
                    key: BrowserKey::Other,
                    shift: false,
                },
            );
            let first_chunk = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str("E").unwrap(),
                    commit_id,
                    chunk_index: 0,
                    chunk_count: 3,
                },
            );
            enqueue(&mut runner, key_task);
            enqueue(&mut runner, first_chunk);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: key_task,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: first_chunk,
                    jobs_attempted: 0,
                }
            );

            let mismatched_chunk = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target,
                    text: InlineUtf8::try_from_str("v").unwrap(),
                    commit_id: continuation_id,
                    chunk_index,
                    chunk_count,
                },
            );
            enqueue(&mut runner, mismatched_chunk);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: mismatched_chunk,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| (
                    document.select_selected_index(select),
                    document.node(status_text).map(|node| match node.kind() {
                        NodeKind::Text(text) => text.to_string(),
                        _ => String::new(),
                    }),
                )),
                Ok((Some(0), Some("Ready".to_owned())))
            );

            let final_chunk = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str("e").unwrap(),
                    commit_id,
                    chunk_index: 2,
                    chunk_count: 3,
                },
            );
            enqueue(&mut runner, final_chunk);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task: final_chunk,
                    jobs_attempted: 0,
                }
            );
            assert_eq!(
                runner.with_document(|document| document.select_selected_index(select)),
                Ok(Some(0))
            );
        }
    }

    #[test]
    fn listbox_typeahead_discards_commits_over_the_text_byte_limit() {
        let generation = generation();
        let (mut document, select, _first, _disabled, _third, _) =
            document_with_listbox_and_status();
        let oversized_label = "x".repeat(MAX_TEXT_INPUT_COMMIT_BYTES + 64);
        let option = document
            .create_element(
                "option",
                vec![Attribute::new("label", oversized_label.as_str())],
            )
            .unwrap();
        document.append_child(select, option).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| match task.event() {
            BrowserTaskEvent::KeyDown { target, key, shift } => PageTaskDispatchOutcome::from(
                runtime.dispatch_key_down_with_outcome(target, key.script_key(), shift),
            ),
            _ => PageTaskDispatchOutcome::default(),
        };
        let key_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Other,
                shift: false,
            },
        );
        enqueue(&mut runner, key_task);
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: key_task,
                jobs_attempted: 0,
            }
        );

        let chunk_text = "x".repeat(INLINE_TEXT_INPUT_CAPACITY_BYTES);
        for chunk_index in 0..63 {
            let task = BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target: select,
                    text: InlineUtf8::try_from_str(&chunk_text).unwrap(),
                    commit_id: 9,
                    chunk_index,
                    chunk_count: 63,
                },
            );
            enqueue(&mut runner, task);
            assert_eq!(
                runner.run_next(generation, &mut dispatch),
                PageTaskRunOutcome::CheckpointComplete {
                    task,
                    jobs_attempted: 0,
                }
            );
        }
        assert_eq!(
            runner.with_document(|document| document.select_selected_index(select)),
            Ok(Some(0))
        );
    }

    #[test]
    fn prevented_listbox_keydown_suppresses_committed_text_typeahead() {
        let generation = generation();
        let (document, select, _first, _disabled, _third, status_text) =
            document_with_listbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let key_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: select,
                key: BrowserKey::Other,
                shift: false,
            },
        );
        let first_typeahead_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SelectTypeahead {
                target: select,
                text: InlineUtf8::try_from_str("E").unwrap(),
                commit_id: 1,
                chunk_index: 0,
                chunk_count: 2,
            },
        );
        let last_typeahead_task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SelectTypeahead {
                target: select,
                text: InlineUtf8::try_from_str("v").unwrap(),
                commit_id: 1,
                chunk_index: 1,
                chunk_count: 2,
            },
        );
        enqueue(&mut runner, key_task);
        enqueue(&mut runner, first_typeahead_task);
        enqueue(&mut runner, last_typeahead_task);
        let mut listener_registered = false;
        let mut dispatch = |task: BrowserTask, runtime: &mut ScriptRuntime| {
            let BrowserTaskEvent::KeyDown { target, key, shift } = task.event() else {
                return PageTaskDispatchOutcome::default();
            };
            if !listener_registered {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('choices').addEventListener('keydown', event => event.preventDefault()); document.getElementById('choices').addEventListener('input', () => { throw new Error('prevented typeahead changed selection'); }); document.getElementById('choices').addEventListener('change', () => { throw new Error('prevented typeahead changed selection'); });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                listener_registered = true;
            }
            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                target,
                key.script_key(),
                shift,
            ))
        };

        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: key_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: first_typeahead_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.run_next(generation, &mut dispatch),
            PageTaskRunOutcome::CheckpointComplete {
                task: last_typeahead_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.select_selected_index(select),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                }),
            )),
            Ok((Some(0), Some("Ready".to_owned())))
        );
    }

    #[test]
    fn stale_listbox_pointer_task_cannot_change_the_retained_document() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let generation = navigation.current_generation();
        let (document, select, _first, _disabled, third, _) = document_with_listbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, third.index());
        enqueue(&mut runner, task);
        let next_generation = navigation.navigate("fixture://local/two.html");

        assert_eq!(
            runner.run_next(next_generation, |_, _| -> PageTaskDispatchOutcome {
                panic!("stale listbox clicks do not dispatch")
            }),
            PageTaskRunOutcome::StaleGeneration {
                discarded_tasks: 1,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| document.select_selected_index(select)),
            Ok(Some(0))
        );
    }

    #[test]
    fn click_listener_name_reflection_changes_later_radio_activation_group() {
        let generation = generation();
        let (document, first, second, _status_text) = document_with_radio_group_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let first_task = click(generation, first.index());
        let second_task = click(generation, second.index());
        enqueue(&mut runner, first_task);
        enqueue(&mut runner, second_task);

        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const first = document.getElementById('first'); first.addEventListener('click', () => { first.name = 'moved'; });"
                    ),
                    Ok(ScriptValue::Undefined)
                );
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: first_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.run_next(generation, |dispatch_task, runtime| {
                dispatch_page_click(dispatch_task, runtime)
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task: second_task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.get_element_attribute_value(first, "name"),
                document.get_element_attribute_value(second, "name"),
            )),
            Ok((
                Some(true),
                Some(true),
                Ok(Some("moved".into())),
                Ok(Some("choice".into())),
            )),
            "the first click's script mutation separates the second radio before its activation"
        );
    }

    #[test]
    fn radio_space_activation_uses_the_same_group_and_event_defaults() {
        let generation = generation();
        let (document, first, second, status_text) = document_with_radio_group_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: second,
                key: KeyboardActivationKey::Space,
            },
        );
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |dispatch_task, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const first = document.getElementById('first'); const second = document.getElementById('second'); const status = document.getElementById('status'); second.addEventListener('click', event => { status.firstChild.data = `click:${first.checked}:${second.checked}:${event.detail}`; }); second.addEventListener('input', () => { status.firstChild.data += '|input'; }); second.addEventListener('change', () => { status.firstChild.data += '|change'; });"
                ),
                Ok(ScriptValue::Undefined)
            );
            let detail = dispatch_task
                .event()
                .click_detail()
                .expect("keyboard activation carries click detail");
            PageTaskDispatchOutcome::from(
                runtime.dispatch_click_with_detail_outcome(second, detail),
            )
        });

        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((
                Some(false),
                Some(true),
                Some("click:false:true:0|input|change".to_owned())
            ))
        );
    }

    #[test]
    fn canceled_and_interrupted_radio_clicks_restore_the_previous_selection() {
        let generation = generation();
        let (document, first, second, status_text) = document_with_radio_group_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, second.index());
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const second = document.getElementById('second'); const status = document.getElementById('status'); second.addEventListener('click', event => event.preventDefault()); second.addEventListener('input', () => { status.firstChild.data = 'input'; }); second.addEventListener('change', () => { status.firstChild.data = 'change'; });"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(second))
        });
        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { .. }
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(true), Some(false), Some("Ready".to_owned())))
        );

        let (document, first, second, _) = document_with_radio_group_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, second.index());
        enqueue(&mut runner, task);
        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "document.getElementById('second').addEventListener('click', () => { while (true) {} });"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(second))
        });
        assert_eq!(
            outcome,
            PageTaskRunOutcome::RuntimeRetired {
                task,
                reason: TaskRuntimeRetirementReason::Interrupted,
                jobs_attempted: 0,
                discarded_tasks: 0,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second)
            )),
            Ok((Some(true), Some(false)))
        );
    }

    #[test]
    fn canceled_click_on_selected_radio_preserves_indeterminateness() {
        let generation = generation();
        let (mut document, first, second, status_text) = document_with_radio_group_and_status();
        document
            .set_input_indeterminate(first, true)
            .expect("radio accepts its independent indeterminate state");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, first.index());
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const first = document.getElementById('first'); const status = document.getElementById('status'); first.addEventListener('click', event => { status.firstChild.data = `click:${first.checked}:${first.indeterminate}`; event.preventDefault(); });"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(first))
        });
        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.input_indeterminate(first),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((
                Some(true),
                Some(false),
                Some(true),
                Some("click:true:true".to_owned())
            ))
        );
    }

    #[test]
    fn disabled_radio_click_is_dropped_before_script_dispatch() {
        let generation = generation();
        let (mut document, first, second, _) = document_with_radio_group_and_status();
        document
            .set_element_attribute_value(second, "disabled", "")
            .expect("disabled attribute is valid");
        let revision = document.mutation_revision();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, second.index());
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("disabled radio clicks must not dispatch")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 0,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.mutation_revision(),
                document.supported_form_control_is_disabled(second)
            )),
            Ok((Some(true), Some(false), revision, Some(true)))
        );
    }

    #[test]
    fn click_and_checkbox_default_event_errors_are_counted_without_canceling_activation() {
        let generation = generation();
        let (document, checkbox, _) = document_with_checkbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, checkbox.index());
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); checkbox.addEventListener('click', () => { throw new Error('click'); }); checkbox.addEventListener('input', () => { throw new Error('input'); }); checkbox.addEventListener('change', () => { throw new Error('change'); });"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(checkbox))
        });

        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                click_dispatch_errors: 3,
                ..PageDispatchDiagnostics::default()
            }
        );
        assert_eq!(
            runner.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(true)),
            "listener errors do not cancel checkbox activation or suppress later default events"
        );
    }

    #[test]
    fn user_checkbox_activation_clears_and_restores_indeterminate_state() {
        let generation = generation();
        let (mut document, checkbox, status_text) = document_with_checkbox_and_status();
        document.set_input_indeterminate(checkbox, true).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, checkbox.index());
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status'); checkbox.addEventListener('click', event => { status.firstChild.data = `click:${checkbox.indeterminate}:${event.isTrusted}`; event.preventDefault(); });"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(checkbox))
        });
        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.input_indeterminate(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(false), Some(true), Some("click:false:true".to_owned())))
        );

        let (mut document, checkbox, status_text) = document_with_checkbox_and_status();
        document.set_input_indeterminate(checkbox, true).unwrap();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: checkbox,
                key: KeyboardActivationKey::Space,
            },
        );
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |dispatch_task, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status'); checkbox.addEventListener('click', () => { status.firstChild.data = `click:${checkbox.indeterminate}`; }); checkbox.addEventListener('input', () => { status.firstChild.data += '|input'; }); checkbox.addEventListener('change', () => { status.firstChild.data += '|change'; });"
                ),
                Ok(ScriptValue::Undefined)
            );
            let detail = dispatch_task
                .event()
                .click_detail()
                .expect("keyboard activation carries click detail");
            PageTaskDispatchOutcome::from(
                runtime.dispatch_click_with_detail_outcome(checkbox, detail),
            )
        });
        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.input_indeterminate(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((
                Some(true),
                Some(false),
                Some("click:false|input|change".to_owned())
            ))
        );
    }

    #[test]
    fn keyboard_listener_errors_are_counted_without_retiring_the_runner() {
        let generation = generation();
        let (document, _) = document_with_status("Ready");
        let target = NodeId::from_index(1).expect("first document element has a node ID");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::Enter,
                shift: false,
            },
        );
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "document.getElementById('status').addEventListener('keydown', () => { throw new Error('keydown'); });"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_key_down_with_outcome(
                target,
                ScriptKey::Enter,
                false,
            ))
        });

        assert!(matches!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert_eq!(
            runner.dispatch_diagnostics(),
            PageDispatchDiagnostics {
                keyboard_dispatch_errors: 1,
                ..PageDispatchDiagnostics::default()
            }
        );
        assert!(runner.runtime_is_active());
    }

    #[test]
    fn dispatch_diagnostic_counters_saturate_without_wrapping() {
        let mut counter = u64::MAX - 1;
        assert!(super::increment_saturating(&mut counter));
        assert_eq!(counter, u64::MAX);
        assert!(!super::increment_saturating(&mut counter));
        assert_eq!(counter, u64::MAX);
    }

    #[test]
    fn an_interrupted_checkbox_input_listener_retires_before_change_and_microtasks() {
        let generation = generation();
        let (document, checkbox, status_text) = document_with_checkbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, checkbox.index());
        enqueue(&mut runner, task);
        enqueue(&mut runner, click(generation, status_text.index()));

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status'); checkbox.addEventListener('input', () => { while (true) {} }); checkbox.addEventListener('change', () => { status.firstChild.data = 'change'; }); Promise.resolve().then(() => { status.firstChild.data = 'microtask'; }); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        });

        assert_eq!(
            outcome,
            PageTaskRunOutcome::RuntimeRetired {
                task,
                reason: TaskRuntimeRetirementReason::Interrupted,
                jobs_attempted: 0,
                discarded_tasks: 1,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(true), Some("Ready".to_owned())))
        );

        let (document, checkbox, status_text) = document_with_checkbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let click_task = click(generation, checkbox.index());
        enqueue(&mut runner, click_task);
        enqueue(&mut runner, click(generation, status_text.index()));
        let click_outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status'); checkbox.addEventListener('click', () => { while (true) {} }); checkbox.addEventListener('input', () => { status.firstChild.data = 'input'; }); checkbox.addEventListener('change', () => { status.firstChild.data = 'change'; }); Promise.resolve().then(() => { status.firstChild.data = 'microtask'; }); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
            PageTaskDispatchOutcome::from(runtime.dispatch_click_with_outcome(checkbox))
        });
        assert_eq!(
            click_outcome,
            PageTaskRunOutcome::RuntimeRetired {
                task: click_task,
                reason: TaskRuntimeRetirementReason::Interrupted,
                jobs_attempted: 0,
                discarded_tasks: 1,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(false), Some("Ready".to_owned())))
        );
    }

    #[test]
    fn an_interrupted_checkbox_change_listener_retires_before_microtasks() {
        let generation = generation();
        let (document, checkbox, status_text) = document_with_checkbox_and_status();
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let task = click(generation, checkbox.index());
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const checkbox = document.getElementById('checkbox'); const status = document.getElementById('status'); checkbox.addEventListener('input', () => { status.firstChild.data = 'input'; }); checkbox.addEventListener('change', () => { while (true) {} }); Promise.resolve().then(() => { status.firstChild.data = 'microtask'; }); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        });

        assert_eq!(
            outcome,
            PageTaskRunOutcome::RuntimeRetired {
                task,
                reason: TaskRuntimeRetirementReason::Interrupted,
                jobs_attempted: 0,
                discarded_tasks: 0,
                document_preserved: true,
            }
        );
        assert_eq!(
            runner.with_document(|document| (
                document.input_checkedness(checkbox),
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            )),
            Ok((Some(true), Some("input".to_owned())))
        );
    }

    fn enqueue(runner: &mut PageTaskRunner, task: BrowserTask) {
        assert_eq!(
            runner.enqueue(task),
            PageTaskEnqueueOutcome::Queued(crate::BrowserTaskPushOutcome::Queued)
        );
    }

    fn run_next_skipping_select_events<DispatchOutcome>(
        runner: &mut PageTaskRunner,
        generation: crate::NavigationGeneration,
        mut dispatch: impl FnMut(BrowserTask, &mut ScriptRuntime) -> DispatchOutcome,
    ) -> PageTaskRunOutcome
    where
        DispatchOutcome: Into<PageTaskDispatchOutcome>,
    {
        loop {
            let outcome = runner.run_next(generation, &mut dispatch);
            let task = match outcome {
                PageTaskRunOutcome::MicrotasksPending { task, .. }
                | PageTaskRunOutcome::CheckpointComplete { task, .. }
                | PageTaskRunOutcome::RuntimeRetired { task, .. } => task,
                PageTaskRunOutcome::Idle
                | PageTaskRunOutcome::StaleGeneration { .. }
                | PageTaskRunOutcome::Retired => return outcome,
            };
            if !matches!(task.event(), BrowserTaskEvent::Select { .. }) {
                return outcome;
            }
        }
    }

    #[test]
    fn one_task_finishes_its_microtasks_before_the_next_task_dispatches() {
        let generation = generation();
        let first = click(generation, 1);
        let second = click(generation, 2);
        let mut runner = runner(generation);
        enqueue(&mut runner, first);
        enqueue(&mut runner, second);

        let first_turn = runner.run_next(generation, |task, runtime| {
            assert_eq!(task, first);
            assert_eq!(
                runtime.evaluate(
                    "globalThis.order = []; Promise.resolve().then(() => order.push('microtask')); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        });
        assert_eq!(
            first_turn,
            PageTaskRunOutcome::CheckpointComplete {
                task: first,
                jobs_attempted: 1
            }
        );

        let second_turn = runner.run_next(generation, |task, runtime| {
            assert_eq!(task, second);
            assert_eq!(
                runtime.evaluate("order.join(',')"),
                Ok(ScriptValue::String("microtask".to_owned()))
            );
        });
        assert_eq!(
            second_turn,
            PageTaskRunOutcome::CheckpointComplete {
                task: second,
                jobs_attempted: 0
            }
        );
        assert_eq!(
            runner.run_next(generation, |_, _| -> () { panic!("no task remains") }),
            PageTaskRunOutcome::Idle
        );
    }

    #[test]
    fn a_checkpoint_resumes_in_256_job_slices_before_later_tasks() {
        let generation = generation();
        let first = click(generation, 1);
        let second = click(generation, 2);
        let mut runner = runner(generation);
        enqueue(&mut runner, first);
        enqueue(&mut runner, second);

        let first_slice = runner.run_next(generation, |task, runtime| {
            assert_eq!(task, first);
            assert_eq!(
                runtime.evaluate(
                    "globalThis.count = 0; const tick = () => { count++; if (count < 300) Promise.resolve().then(tick); }; Promise.resolve().then(tick); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        });
        assert_eq!(
            first_slice,
            PageTaskRunOutcome::MicrotasksPending {
                task: first,
                jobs_attempted: 256
            }
        );

        let second_slice = runner.run_next(generation, |_, _| -> () {
            panic!("later task overtook jobs")
        });
        assert_eq!(
            second_slice,
            PageTaskRunOutcome::CheckpointComplete {
                task: first,
                jobs_attempted: 300
            }
        );

        let later_task = runner.run_next(generation, |task, runtime| {
            assert_eq!(task, second);
            assert_eq!(runtime.evaluate("count"), Ok(ScriptValue::Number(300.0)));
        });
        assert_eq!(
            later_task,
            PageTaskRunOutcome::CheckpointComplete {
                task: second,
                jobs_attempted: 0
            }
        );
    }

    #[test]
    fn snapshots_wait_for_checkpoints_and_capture_only_the_final_document_revision() {
        let generation = generation();
        let (document, text_node) = document_with_status("Ready");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let mailbox = LatestDocumentSnapshot::new(generation, DocumentSnapshotLimits::default());
        let task = click(generation, 1);
        enqueue(&mut runner, task);

        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "document.getElementById('status').firstChild.data = 'Working'; globalThis.count = 0; const tick = () => { count++; if (count < 300) Promise.resolve().then(tick); }; Promise.resolve().then(tick); void 0;"
                    ),
                    Ok(ScriptValue::Undefined)
                );
            }),
            PageTaskRunOutcome::MicrotasksPending {
                task,
                jobs_attempted: 256,
            }
        );
        assert_eq!(
            runner.capture_document_snapshot(&mailbox),
            DocumentSnapshotCaptureOutcome::CheckpointPending
        );

        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("checkpoint dispatched twice")
            }),
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 300,
            }
        );
        assert_eq!(
            runner.capture_document_snapshot(&mailbox),
            DocumentSnapshotCaptureOutcome::Published { revision: 5 }
        );
        assert_eq!(
            runner.capture_document_snapshot(&mailbox),
            DocumentSnapshotCaptureOutcome::Unchanged { revision: 5 }
        );

        let DocumentSnapshotTakeOutcome::Snapshot(snapshot) = mailbox.take(generation) else {
            panic!("the final document snapshot should be ready");
        };
        assert_eq!(snapshot.generation(), generation);
        assert_eq!(snapshot.revision(), 5);
        assert_eq!(
            snapshot.document().node(text_node).map(|node| node.kind()),
            Some(&NodeKind::Text("Working".into()))
        );
    }

    #[test]
    fn timeout_runs_as_a_page_task_and_finishes_its_microtask_checkpoint() {
        let generation = generation();
        let (document, status_text) = document_with_status("Ready");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let input_task = click(generation, 1);
        enqueue(&mut runner, input_task);

        assert!(matches!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const status = document.getElementById('status'); setTimeout(() => { status.firstChild.data = 'timer callback'; Promise.resolve().then(() => status.firstChild.data += ' after microtask'); }, 0)"
                    ),
                    Ok(ScriptValue::Number(1.0))
                );
            }),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == input_task
        ));

        let timer_task = runner
            .due_timeout_task()
            .expect("zero-delay callback is due after its input task");
        assert!(matches!(timer_task.event(), BrowserTaskEvent::Timer { .. }));
        enqueue(&mut runner, timer_task);
        let mut external_dispatches = 0;
        assert!(matches!(
            runner.run_next(generation, |_, _| external_dispatches += 1),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == timer_task
        ));
        assert_eq!(external_dispatches, 0);
        assert!(matches!(
            runner.with_document(|document| {
                document.node(status_text).map(|node| match node.kind() {
                    NodeKind::Text(text) => text.to_string(),
                    _ => String::new(),
                })
            }),
            Ok(Some(text)) if text == "timer callback after microtask"
        ));
        assert_eq!(runner.next_timeout_delay(), None);
    }

    #[test]
    fn timeout_exception_is_diagnostic_and_still_finishes_its_microtask_checkpoint() {
        let generation = generation();
        let (document, _) = document_with_status("Ready");
        let mut runner = PageTaskRunner::new(generation, document, ScriptLimits::default())
            .expect("page task runner starts");
        let input_task = click(generation, 1);
        enqueue(&mut runner, input_task);

        assert!(matches!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "setTimeout(() => { Promise.resolve().then(() => globalThis.timerMicrotaskRan = true); throw new Error('timer failed'); }, 0)"
                    ),
                    Ok(ScriptValue::Number(1.0))
                );
            }),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == input_task
        ));

        let timer_task = runner
            .due_timeout_task()
            .expect("zero-delay callback is due after its input task");
        enqueue(&mut runner, timer_task);
        assert!(matches!(
            runner.run_next(generation, |_, _| -> () {
                panic!("timer used the host dispatcher")
            }),
            PageTaskRunOutcome::CheckpointComplete { task, .. } if task == timer_task
        ));
        assert_eq!(runner.dispatch_diagnostics().other_dispatch_errors, 1);
        assert!(matches!(runner.with_document(|_| ()), Ok(())));
        assert!(matches!(
            runner
                .runtime
                .as_mut()
                .map(|runtime| runtime.evaluate("timerMicrotaskRan")),
            Some(Ok(ScriptValue::Boolean(true)))
        ));
        assert_eq!(runner.next_timeout_delay(), None);
    }

    #[test]
    fn a_runaway_checkpoint_retires_runtime_after_4096_jobs_and_preserves_document() {
        let generation = generation();
        let task = click(generation, 1);
        let later = click(generation, 2);
        let mut runner = runner(generation);
        enqueue(&mut runner, task);
        enqueue(&mut runner, later);

        let mut outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "const tick = () => Promise.resolve().then(tick); Promise.resolve().then(tick); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        });
        for _ in 1..16 {
            if matches!(outcome, PageTaskRunOutcome::RuntimeRetired { .. }) {
                break;
            }
            outcome = runner.run_next(generation, |_, _| -> () {
                panic!("checkpoint task dispatched twice")
            });
        }

        assert_eq!(
            outcome,
            PageTaskRunOutcome::RuntimeRetired {
                task,
                reason: TaskRuntimeRetirementReason::CheckpointLimit,
                jobs_attempted: 4_096,
                discarded_tasks: 1,
                document_preserved: true,
            }
        );
        assert!(!runner.runtime_is_active());
        assert!(
            runner
                .with_document(|document| document.mutation_revision())
                .is_ok()
        );
        assert_eq!(
            runner.run_next(generation, |_, _| -> () {
                panic!("retired runtime dispatched a task")
            }),
            PageTaskRunOutcome::Retired
        );
    }

    #[test]
    fn a_rejected_promise_finishes_its_checkpoint_before_later_tasks() {
        let generation = generation();
        let task = click(generation, 1);
        let later = click(generation, 2);
        let mut runner = runner(generation);
        enqueue(&mut runner, task);
        enqueue(&mut runner, later);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate(
                    "globalThis.recovered = false; Promise.resolve().then(() => { throw new Error('fixture'); }).catch(() => { recovered = true; }); void 0;"
                ),
                Ok(ScriptValue::Undefined)
            );
        });
        assert_eq!(
            outcome,
            PageTaskRunOutcome::CheckpointComplete {
                task,
                jobs_attempted: 2,
            }
        );
        let later_outcome = runner.run_next(generation, |dispatched, runtime| {
            assert_eq!(dispatched, later);
            assert_eq!(
                runtime.evaluate("recovered"),
                Ok(ScriptValue::Boolean(true))
            );
        });
        assert_eq!(
            later_outcome,
            PageTaskRunOutcome::CheckpointComplete {
                task: later,
                jobs_attempted: 0,
            }
        );
    }

    #[test]
    fn an_interrupted_microtask_retires_runtime_and_discards_stale_generation_work() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let generation = navigation.current_generation();
        let task = click(generation, 1);
        let mut runner = runner(generation);
        enqueue(&mut runner, task);

        let outcome = runner.run_next(generation, |_, runtime| {
            assert_eq!(
                runtime.evaluate("Promise.resolve().then(() => { while (true) {} }); void 0;"),
                Ok(ScriptValue::Undefined)
            );
        });
        assert_eq!(
            outcome,
            PageTaskRunOutcome::RuntimeRetired {
                task,
                reason: TaskRuntimeRetirementReason::Interrupted,
                jobs_attempted: 1,
                discarded_tasks: 0,
                document_preserved: true,
            }
        );

        let current = navigation.navigate("fixture://local/two.html");
        assert_eq!(
            runner.run_next(current, |_, _| -> () {
                panic!("stale runtime dispatched a task")
            }),
            PageTaskRunOutcome::StaleGeneration {
                discarded_tasks: 0,
                document_preserved: true,
            }
        );
    }

    #[test]
    fn a_navigation_change_discards_an_in_flight_checkpoint_and_queued_tasks() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let generation = navigation.current_generation();
        let task = click(generation, 1);
        let later = click(generation, 2);
        let mut runner = runner(generation);
        enqueue(&mut runner, task);
        enqueue(&mut runner, later);

        assert_eq!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate(
                        "const tick = () => Promise.resolve().then(tick); Promise.resolve().then(tick); void 0;"
                    ),
                    Ok(ScriptValue::Undefined)
                );
            }),
            PageTaskRunOutcome::MicrotasksPending {
                task,
                jobs_attempted: 256,
            }
        );

        let next_generation = navigation.navigate("fixture://local/two.html");
        assert_eq!(
            runner.run_next(next_generation, |_, _| -> () {
                panic!("stale work was dispatched")
            }),
            PageTaskRunOutcome::StaleGeneration {
                discarded_tasks: 2,
                document_preserved: true,
            }
        );
        assert!(!runner.runtime_is_active());
        assert!(
            runner
                .with_document(|document| document.mutation_revision())
                .is_ok()
        );
    }

    #[test]
    fn a_navigation_change_discards_pending_timeout_callbacks() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let generation = navigation.current_generation();
        let mut runner = runner(generation);
        let task = click(generation, 1);
        enqueue(&mut runner, task);

        assert!(matches!(
            runner.run_next(generation, |_, runtime| {
                assert_eq!(
                    runtime.evaluate("setTimeout(() => { globalThis.staleTimerRan = true; }, 60000)"),
                    Ok(ScriptValue::Number(1.0))
                );
            }),
            PageTaskRunOutcome::CheckpointComplete { task: completed, .. } if completed == task
        ));
        assert!(runner.next_timeout_delay().is_some());

        let next_generation = navigation.navigate("fixture://local/two.html");
        assert_eq!(
            runner.run_next(next_generation, |_, _| -> () {
                panic!("stale timeout dispatched after navigation")
            }),
            PageTaskRunOutcome::StaleGeneration {
                discarded_tasks: 0,
                document_preserved: true,
            }
        );
        assert_eq!(runner.next_timeout_delay(), None);
        assert_eq!(runner.due_timeout_task(), None);
    }

    #[test]
    fn stale_enqueued_tasks_are_rejected_by_the_runner_queue() {
        let generation = generation();
        let mut navigation = NavigationController::new("fixture://local/two.html");
        let stale_task = click(navigation.current_generation(), 1);
        let mut runner = runner(generation);
        assert_eq!(
            runner.enqueue(stale_task),
            PageTaskEnqueueOutcome::Queued(crate::BrowserTaskPushOutcome::StaleGeneration)
        );
        navigation.navigate("fixture://local/three.html");
    }
}
