#![forbid(unsafe_code)]

mod dom_binding;
mod timers;

use dom_binding::PointerEventDispatch;

pub use dom_binding::{
    DocumentBindingError, DocumentGeneration, MAX_CLICK_LISTENERS,
    MAX_EVENT_LISTENERS_PER_DOCUMENT, MAX_PENDING_FORM_SUBMISSIONS, MAX_PENDING_SELECT_EVENTS,
    NodeHandle, ScriptFocusRequest, ScriptFormSubmissionRequest,
};

use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    rc::Rc,
    time::Duration,
};

use acro_dom::{Document, NodeKind};
use acro_foundation::NodeId;
use rquickjs::{Context, Function, Object, Persistent, Runtime, Type, Value};

pub use timers::ScriptTimer;
use timers::TimerRegistry;

const MIN_MEMORY_LIMIT_BYTES: usize = 1024 * 1024;
const MAX_MEMORY_LIMIT_BYTES: usize = 128 * 1024 * 1024;
const MAX_STACK_LIMIT_BYTES: usize = 256 * 1024;
const DOM_BOOTSTRAP_STACK_LIMIT_BYTES: usize = 64 * 1024;
const MAX_SOURCE_BYTES: usize = 1024 * 1024;
const MAX_RESULT_BYTES: usize = 1024 * 1024;
const MAX_INTERRUPT_CHECKS: usize = 1_000_000;
/// Largest number of pending JavaScript jobs that one pump call can execute.
pub const MAX_JOBS_PER_PUMP: usize = 256;
/// Maximum UTF-8 bytes retained for a thrown error name.
pub const MAX_EXCEPTION_NAME_BYTES: usize = 128;
/// Maximum UTF-8 bytes retained for a thrown message or string value.
pub const MAX_EXCEPTION_MESSAGE_BYTES: usize = 1024;
/// Maximum UTF-8 bytes retained for a thrown error stack.
pub const MAX_EXCEPTION_STACK_BYTES: usize = 4096;
const MAX_EXCEPTION_PROTOTYPE_DEPTH: usize = 8;
// Capture this intrinsic before fixture code can replace Object.getOwnPropertyDescriptor.
const EXCEPTION_PROPERTY_DESCRIPTOR_READER: &str = r#"
(() => {
  const getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
  const hasOwn = Object.hasOwn;
  return (object, key) => {
    const descriptor = getOwnPropertyDescriptor(object, key);
    if (descriptor === undefined) return null;
    if (!hasOwn(descriptor, 'value')) return false;
    return { value: descriptor.value };
  };
})()
"#;

/// Engine and input limits for one trusted-fixture JavaScript runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptLimits {
    memory_limit_bytes: usize,
    stack_limit_bytes: usize,
    max_source_bytes: usize,
    max_result_bytes: usize,
    max_interrupt_checks: usize,
}

impl ScriptLimits {
    /// Creates validated limits. Zero disables engine limits in QuickJS and is rejected.
    pub fn new(
        memory_limit_bytes: usize,
        stack_limit_bytes: usize,
        max_source_bytes: usize,
        max_result_bytes: usize,
        max_interrupt_checks: usize,
    ) -> Result<Self, ScriptError> {
        if !(MIN_MEMORY_LIMIT_BYTES..=MAX_MEMORY_LIMIT_BYTES).contains(&memory_limit_bytes)
            || !(1..=MAX_STACK_LIMIT_BYTES).contains(&stack_limit_bytes)
            || !(1..=MAX_SOURCE_BYTES).contains(&max_source_bytes)
            || !(1..=MAX_RESULT_BYTES).contains(&max_result_bytes)
            || !(1..=MAX_INTERRUPT_CHECKS).contains(&max_interrupt_checks)
        {
            return Err(ScriptError::InvalidLimits);
        }

        Ok(Self {
            memory_limit_bytes,
            stack_limit_bytes,
            max_source_bytes,
            max_result_bytes,
            max_interrupt_checks,
        })
    }

    #[must_use]
    pub const fn memory_limit_bytes(self) -> usize {
        self.memory_limit_bytes
    }

    #[must_use]
    pub const fn stack_limit_bytes(self) -> usize {
        self.stack_limit_bytes
    }

    #[must_use]
    pub const fn max_source_bytes(self) -> usize {
        self.max_source_bytes
    }

    #[must_use]
    pub const fn max_result_bytes(self) -> usize {
        self.max_result_bytes
    }

    #[must_use]
    pub const fn max_interrupt_checks(self) -> usize {
        self.max_interrupt_checks
    }
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            memory_limit_bytes: 16 * 1024 * 1024,
            stack_limit_bytes: 256 * 1024,
            max_source_bytes: 256 * 1024,
            max_result_bytes: 64 * 1024,
            max_interrupt_checks: 256,
        }
    }
}

/// A value copied out of the engine without retaining a JavaScript handle.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptValue {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
}

/// A bounded key value accepted by trusted-fixture keyboard dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptKey {
    Tab,
    Enter,
    Backspace,
    Delete,
    Space,
    Escape,
    A,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    Unidentified,
}

/// A bounded text-edit input type accepted by trusted-fixture input dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptInputType {
    InsertText,
    InsertReplacementText,
    InsertFromPaste,
    InsertLineBreak,
    DeleteContentBackward,
    DeleteContentForward,
}

impl ScriptInputType {
    const fn as_str(self) -> &'static str {
        match self {
            Self::InsertText => "insertText",
            Self::InsertReplacementText => "insertReplacementText",
            Self::InsertFromPaste => "insertFromPaste",
            Self::InsertLineBreak => "insertLineBreak",
            Self::DeleteContentBackward => "deleteContentBackward",
            Self::DeleteContentForward => "deleteContentForward",
        }
    }
}

impl ScriptKey {
    const fn as_str(self, shift_key: bool) -> &'static str {
        match self {
            Self::Tab => "Tab",
            Self::Enter => "Enter",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::Space => " ",
            Self::Escape => "Escape",
            Self::A if shift_key => "A",
            Self::A => "a",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Unidentified => "Unidentified",
        }
    }
}

/// Errors reported by the bounded trusted-fixture runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptError {
    InvalidLimits,
    InvalidJobBatch,
    RuntimeInitialization,
    SourceTooLarge,
    ResultTooLarge,
    UnsupportedResult,
    Interrupted,
    EvaluationFailed,
    InvalidPointerCoordinates,
}

/// Broad type of a JavaScript value thrown by a failed evaluation or job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptThrownValueKind {
    Error,
    String,
    Number,
    Boolean,
    Null,
    Undefined,
    Object,
    Symbol,
    BigInt,
    Other,
}

/// Bounded details from the most recent thrown JavaScript value.
///
/// Text is copied out of QuickJS, truncated at UTF-8 boundaries, and never
/// retains an engine handle. Error fields are read only from data descriptors
/// on the error and up to eight non-proxy prototypes; accessor fields are
/// omitted without invocation. Details are cleared when the next evaluation or
/// job-pump call starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptExceptionDetails {
    thrown_value_kind: ScriptThrownValueKind,
    name: Option<String>,
    message: Option<String>,
    stack: Option<String>,
    name_truncated: bool,
    message_truncated: bool,
    stack_truncated: bool,
}

impl ScriptExceptionDetails {
    #[must_use]
    pub const fn thrown_value_kind(&self) -> ScriptThrownValueKind {
        self.thrown_value_kind
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    #[must_use]
    pub fn stack(&self) -> Option<&str> {
        self.stack.as_deref()
    }

    #[must_use]
    pub const fn name_truncated(&self) -> bool {
        self.name_truncated
    }

    #[must_use]
    pub const fn message_truncated(&self) -> bool {
        self.message_truncated
    }

    #[must_use]
    pub const fn stack_truncated(&self) -> bool {
        self.stack_truncated
    }
}

/// Result of dispatching one cancelable click through the trusted-fixture listeners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptClickDispatchOutcome {
    /// Whether any registered listener on the target's ancestor path was invoked.
    pub listeners_invoked: bool,
    /// Whether a click listener called `preventDefault()`.
    pub default_prevented: bool,
    /// Whether one or more listeners threw while dispatching.
    pub listener_error: bool,
}

/// Bounded `UIEvent.detail` values for trusted-fixture click dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickEventDetail {
    /// A click synthesized by keyboard activation has no pointer click count.
    KeyboardActivation,
    /// The first click from a primary pointer activation.
    PrimaryPointerClick,
    /// The second click in a qualifying primary-pointer double-click pair.
    PrimaryPointerDoubleClick,
}

impl ClickEventDetail {
    /// Returns the integer exposed as `UIEvent.detail`.
    #[must_use]
    pub const fn value(self) -> i32 {
        match self {
            Self::KeyboardActivation => 0,
            Self::PrimaryPointerClick => 1,
            Self::PrimaryPointerDoubleClick => 2,
        }
    }
}

/// Result of dispatching one cancelable `dblclick` through trusted-fixture listeners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptDoubleClickDispatchOutcome {
    /// Whether any registered listener on the target's ancestor path was invoked.
    pub listeners_invoked: bool,
    /// Whether a `dblclick` listener called `preventDefault()`.
    pub default_prevented: bool,
    /// Whether one or more listeners threw while dispatching.
    pub listener_error: bool,
}

/// Result of dispatching one cancelable keydown through the trusted-fixture listeners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptKeyDownDispatchOutcome {
    /// Whether any registered listener on the target's ancestor path was invoked.
    pub listeners_invoked: bool,
    /// Whether a keydown listener called `preventDefault()`.
    pub default_prevented: bool,
    /// Whether one or more listeners threw while dispatching.
    pub listener_error: bool,
}

/// Result of dispatching a trusted owner-driven focus transition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptFocusTransitionDispatchOutcome {
    /// Whether at least one event from the focus transition was dispatched.
    pub dispatched: bool,
    /// Whether one or more focus listeners threw while dispatching.
    pub listener_error: bool,
}

/// Result of dispatching one cancelable `beforeinput` event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptBeforeInputDispatchOutcome {
    /// Whether any registered listener on the target's ancestor path was invoked.
    pub listeners_invoked: bool,
    /// Whether a listener called `preventDefault()`.
    pub default_prevented: bool,
    /// Whether one or more listeners threw while dispatching.
    pub listener_error: bool,
}

/// Detailed cancellation and listener-error results for one bounded paste event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptPasteDispatchOutcome {
    /// Whether one or more listeners ran.
    pub listeners_invoked: bool,
    /// Whether a non-passive listener canceled the paste default.
    pub default_prevented: bool,
    /// Whether a listener threw while the event continued dispatching.
    pub listener_error: bool,
}

/// Result of running the trusted-fixture form reset event and default algorithm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptFormResetDispatchOutcome {
    /// Whether the form's reset event was dispatched for a live document target.
    pub event_dispatched: bool,
    /// Whether a reset listener canceled the reset algorithm.
    pub default_prevented: bool,
    /// Whether one or more reset listeners threw while dispatching.
    pub listener_error: bool,
    /// Whether the bounded reset algorithm ran for a live form.
    pub reset_applied: bool,
}

/// Result of dispatching a trusted-fixture `submit` event for one activated submitter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptFormSubmitDispatchOutcome {
    /// Whether the current form owner received the submit event.
    pub event_dispatched: bool,
    /// Whether a submit listener canceled the default.
    pub default_prevented: bool,
    /// Whether one or more submit listeners threw while dispatching.
    pub listener_error: bool,
}

// Click and simple fixture events use the same private outcome layout in DOM_BOOTSTRAP.
const EVENT_DISPATCH_LISTENERS_INVOKED: u32 = 1;
const EVENT_DISPATCH_DEFAULT_PREVENTED: u32 = 2;
const EVENT_DISPATCH_LISTENER_ERROR: u32 = 4;
const FOCUS_TRANSITION_DISPATCHED: u32 = 8;
// Keep these bits aligned with the private keydown outcome encoding in DOM_BOOTSTRAP.
const KEY_DOWN_DISPATCH_LISTENERS_INVOKED: u32 = 1;
const KEY_DOWN_DISPATCH_DEFAULT_PREVENTED: u32 = 2;
const KEY_DOWN_DISPATCH_LISTENER_ERROR: u32 = 4;
// Keep these bits aligned with the private beforeinput outcome encoding in DOM_BOOTSTRAP.
const BEFORE_INPUT_DISPATCH_LISTENERS_INVOKED: u32 = 1;
const BEFORE_INPUT_DISPATCH_DEFAULT_PREVENTED: u32 = 2;
const BEFORE_INPUT_DISPATCH_LISTENER_ERROR: u32 = 4;

/// Why a bounded pending-job batch stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobPumpStopReason {
    /// The runtime has no remaining jobs.
    QueueEmpty,
    /// The batch limit was reached and jobs remain queued.
    BatchLimit,
    /// The attempted job threw. Bounded details are available from the runtime.
    /// Any later jobs remain queued.
    JobException,
    /// The attempted job was interrupted; it was consumed and any later jobs remain queued.
    Interrupted,
}

/// Work completed by one bounded call to [`ScriptRuntime::pump_jobs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobPumpResult {
    /// Number of jobs attempted, including a job that threw or was interrupted.
    pub jobs_attempted: usize,
    /// Whether the runtime still has queued jobs after this call.
    pub has_pending_jobs: bool,
    /// Reason the pump stopped.
    pub stop_reason: JobPumpStopReason,
}

#[derive(Clone, Copy, Debug, Default)]
struct InterruptState {
    remaining_checks: usize,
    tripped: bool,
}

/// A single-thread-owned runtime for deterministic, trusted JavaScript fixtures.
///
/// This prototype binds a small existing-node DOM surface for trusted fixtures.
/// It does not bind network, filesystem, operating system, or native modules,
/// and is not an isolation boundary for code from external pages.
///
/// Construct it near the top of a dedicated thread with at least a 2 MiB native
/// stack. The runtime does not create or verify that thread, so do not run it on
/// a UI thread or a thread with a smaller stack.
pub struct ScriptRuntime {
    dom_controls: dom_binding::DomBindingControls,
    exception_property_descriptor_reader: Persistent<Function<'static>>,
    timer_callback_apply: Persistent<Function<'static>>,
    timers: Rc<RefCell<TimerRegistry>>,
    context: Context,
    runtime: Runtime,
    limits: ScriptLimits,
    interrupt_state: Rc<Cell<InterruptState>>,
    dom_binding: dom_binding::DomBinding,
    last_exception_details: Option<ScriptExceptionDetails>,
    _thread_bound: PhantomData<Rc<()>>,
}

impl Drop for ScriptRuntime {
    fn drop(&mut self) {
        self.timers.borrow_mut().clear_all();
    }
}

impl ScriptRuntime {
    pub fn new(limits: ScriptLimits) -> Result<Self, ScriptError> {
        let runtime = Runtime::new().map_err(|_| ScriptError::RuntimeInitialization)?;
        runtime.set_memory_limit(limits.memory_limit_bytes);
        // Keep host binding setup bounded while giving its static bootstrap enough stack.
        runtime.set_max_stack_size(
            limits
                .stack_limit_bytes
                .max(DOM_BOOTSTRAP_STACK_LIMIT_BYTES),
        );

        let interrupt_state = Rc::new(Cell::new(InterruptState::default()));
        let callback_state = Rc::clone(&interrupt_state);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let mut state = callback_state.get();
            if state.remaining_checks == 0 {
                state.tripped = true;
                callback_state.set(state);
                true
            } else {
                state.remaining_checks -= 1;
                callback_state.set(state);
                false
            }
        })));

        let context = Context::full(&runtime).map_err(|_| ScriptError::RuntimeInitialization)?;
        let dom_binding =
            dom_binding::DomBinding::new().ok_or(ScriptError::RuntimeInitialization)?;
        interrupt_state.set(InterruptState {
            remaining_checks: limits.max_interrupt_checks,
            tripped: false,
        });
        let dom_controls = dom_binding::DomBindingControls::install(&context, &dom_binding)
            .map_err(|_| ScriptError::RuntimeInitialization)?;
        let timers = Rc::new(RefCell::new(TimerRegistry::new()));
        let timer_callback_apply = context
            .with(|ctx| timers::install(&ctx, Rc::clone(&timers)))
            .map_err(|_| ScriptError::RuntimeInitialization)?;
        let exception_property_descriptor_reader = context
            .with(|ctx| {
                let reader: Function = ctx.eval(EXCEPTION_PROPERTY_DESCRIPTOR_READER)?;
                Ok::<_, rquickjs::Error>(Persistent::save(&ctx, reader))
            })
            .map_err(|_| ScriptError::RuntimeInitialization)?;
        // Fixture code uses the stack limit requested for this runtime.
        runtime.set_max_stack_size(limits.stack_limit_bytes);
        interrupt_state.set(InterruptState::default());

        Ok(Self {
            dom_controls,
            exception_property_descriptor_reader,
            timer_callback_apply,
            timers,
            context,
            runtime,
            limits,
            interrupt_state,
            dom_binding,
            last_exception_details: None,
            _thread_bound: PhantomData,
        })
    }

    #[must_use]
    pub const fn limits(&self) -> ScriptLimits {
        self.limits
    }

    /// Returns details for the most recent thrown JavaScript value.
    ///
    /// A new call to [`Self::evaluate`] or [`Self::pump_jobs`] clears the
    /// previous details before it begins.
    #[must_use]
    pub fn last_exception_details(&self) -> Option<&ScriptExceptionDetails> {
        self.last_exception_details.as_ref()
    }

    /// Replaces the active document and invalidates every previously returned node handle.
    pub fn bind_document(
        &mut self,
        document: Document,
    ) -> Result<DocumentGeneration, DocumentBindingError> {
        self.dom_binding.next_generation()?;
        self.timers.borrow_mut().clear_all();
        self.reset_event_listeners()?;
        let generation = self.dom_binding.bind_document(document)?;
        self.timers.borrow_mut().activate();
        Ok(generation)
    }

    /// Removes the bound document and invalidates all handles while preserving the document value.
    pub fn take_document(&mut self) -> Result<Document, DocumentBindingError> {
        if self.dom_binding.generation().is_some() {
            self.reset_event_listeners()?;
        }
        let document = self.dom_binding.take_document()?;
        self.timers.borrow_mut().clear_all();
        Ok(document)
    }

    /// Returns the remaining monotonic delay for the earliest active fixture timeout.
    #[must_use]
    pub fn next_timeout_delay(&self) -> Option<Duration> {
        let timers = self.timers.borrow();
        timers.next_delay(timers.elapsed())
    }

    /// Returns the earliest timeout task when its deadline has passed.
    #[must_use]
    pub fn due_timeout(&self) -> Option<ScriptTimer> {
        let timers = self.timers.borrow();
        timers.due_key(timers.elapsed())
    }

    /// Invokes one due timeout callback with the global object as `this`.
    ///
    /// The callback is removed from the active timer registry before invocation. Its caller must
    /// complete the normal page-task microtask checkpoint before advancing to other work.
    pub fn dispatch_timeout(&mut self, timer: ScriptTimer) -> Result<bool, ScriptError> {
        self.last_exception_details = None;
        let due = {
            let mut timers = self.timers.borrow_mut();
            let now = timers.elapsed();
            timers.take_due(timer, now)
        };
        let Some(due) = due else {
            return Ok(false);
        };

        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let interrupt_state = Rc::clone(&self.interrupt_state);
        let exception_property_descriptor_reader =
            self.exception_property_descriptor_reader.clone();
        let apply_callback = self.timer_callback_apply.clone();
        let callback = due.callback;
        let mut exception_details = None;
        let result = self.context.with(|ctx| {
            let callback = callback
                .restore(&ctx)
                .map_err(|_| ScriptError::EvaluationFailed)?;
            let apply_callback = apply_callback
                .restore(&ctx)
                .map_err(|_| ScriptError::EvaluationFailed)?;
            match apply_callback.call::<_, ()>((callback, ctx.globals())) {
                Ok(()) => Ok(()),
                Err(error) => {
                    let interrupted = interrupt_state.get().tripped;
                    if matches!(error, rquickjs::Error::Exception) && !interrupted {
                        let thrown = ctx.catch();
                        exception_details = Some(capture_exception_details(
                            &ctx,
                            thrown,
                            &exception_property_descriptor_reader,
                            &interrupt_state,
                        ));
                    }
                    Err(if interrupted {
                        ScriptError::Interrupted
                    } else {
                        ScriptError::EvaluationFailed
                    })
                }
            }
        });
        self.last_exception_details = exception_details;
        self.dom_binding.cancel_unfinished_clicks();
        result.map(|()| true)
    }

    /// Ends the active timeout task after its microtask checkpoint completes.
    pub fn finish_timeout_task(&mut self) {
        self.timers.borrow_mut().finish_callback();
    }

    /// Returns the generation of the currently bound document, if any.
    #[must_use]
    pub fn document_generation(&self) -> Option<DocumentGeneration> {
        self.dom_binding.generation()
    }

    /// Supplies the owner-resolved element for the active document's URL fragment.
    ///
    /// Call with `None` when the current URL has no matching element. Rebinding or taking the
    /// document clears this state. The supplied node must be an element in the active document.
    pub fn set_document_target(
        &mut self,
        target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_document_target(target)
    }

    /// Supplies the owner-resolved focused element for the active document.
    ///
    /// Call with `None` when the owner has no focused element. Invalid values clear the previous
    /// focus target, and document mutation, extraction or replacement cannot retain a disconnected
    /// target.
    pub fn set_document_focus_target(
        &mut self,
        focus_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_document_focus_target(focus_target)
    }

    /// Supplies the owner focus state and its monotonic revision before a page task.
    ///
    /// An outstanding script focus request remains visible to script while the owner revision is
    /// unchanged. A newer owner revision supersedes that optimistic state.
    pub fn set_document_focus_owner_state(
        &mut self,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_document_focus_owner_state(
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        )
    }

    /// Returns whether a page task carries the current owner focus revision.
    #[must_use]
    pub fn is_document_focus_owner_revision_current(&self, owner_focus_revision: u64) -> bool {
        self.dom_binding
            .is_focus_owner_revision_current(owner_focus_revision)
    }

    /// Dispatches one trusted owner-driven focus transition when its owner revision is current.
    ///
    /// The runtime temporarily clears focus before old-target events and installs the accepted
    /// focus state before new-target events. A stale revision, disconnected target or no-op
    /// transition dispatches nothing.
    pub fn dispatch_owner_focus_transition(
        &mut self,
        previous_target: Option<NodeId>,
        next_target: Option<NodeId>,
        focus_visible: bool,
        owner_focus_revision: u64,
    ) -> Result<ScriptFocusTransitionDispatchOutcome, ScriptError> {
        let Some(generation_id) = self.dom_binding.focus_transition_generation() else {
            return Ok(ScriptFocusTransitionDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_focus_transition(
            &self.context,
            generation_id,
            previous_target,
            next_target,
            focus_visible,
            owner_focus_revision,
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptFocusTransitionDispatchOutcome {
            dispatched: outcome & FOCUS_TRANSITION_DISPATCHED != 0,
            listener_error: outcome & EVENT_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Takes the latest focus request made during the current task checkpoint.
    #[must_use]
    pub fn take_focus_request(&mut self) -> Option<ScriptFocusRequest> {
        self.dom_binding.take_focus_request()
    }

    /// Applies an owner acknowledgement if it matches the newest outstanding request.
    pub fn acknowledge_focus_request(
        &mut self,
        generation: DocumentGeneration,
        sequence: u64,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> Result<bool, DocumentBindingError> {
        self.dom_binding.acknowledge_focus_request(
            generation,
            sequence,
            focus_target,
            focus_visible_target,
            owner_focus_revision,
        )
    }

    /// Supplies the owner-resolved focused element when the focus-indication heuristic applies.
    ///
    /// A visible focus target must equal the current connected focus target. Invalid or mismatched
    /// values clear the previous visible target.
    pub fn set_document_focus_visible_target(
        &mut self,
        focus_visible_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding
            .set_document_focus_visible_target(focus_visible_target)
    }

    /// Supplies the owner-resolved hovered element for the active document.
    ///
    /// The query selector subset also treats its connected element ancestors as hovered. Invalid
    /// values clear the previous target, and document mutation, extraction or replacement cannot
    /// retain a disconnected target.
    pub fn set_document_hover_target(
        &mut self,
        hover_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_document_hover_target(hover_target)
    }

    /// Supplies the owner-resolved active element for the active document.
    ///
    /// The query selector subset also treats its connected element ancestors as active. Invalid
    /// values clear the previous target, and document mutation, extraction or replacement cannot
    /// retain a disconnected target.
    pub fn set_document_active_target(
        &mut self,
        active_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_document_active_target(active_target)
    }

    /// Looks up the first element with the exact `id` value in document tree order.
    pub fn lookup_element_by_id(
        &self,
        id: &str,
    ) -> Result<Option<NodeHandle>, DocumentBindingError> {
        self.dom_binding.lookup_element_by_id(id)
    }

    /// Returns the first child of a live node handle, if present.
    pub fn first_child(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<NodeHandle>, DocumentBindingError> {
        self.dom_binding.first_child(handle)
    }

    /// Returns the next sibling of a live node handle, if present.
    pub fn next_sibling(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<NodeHandle>, DocumentBindingError> {
        self.dom_binding.next_sibling(handle)
    }

    /// Copies text content from a live element or text-node handle.
    ///
    /// Returns `None` for the document node, whose `textContent` value is null.
    pub fn read_text_content(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<String>, DocumentBindingError> {
        self.dom_binding.read_text_content(handle)
    }

    /// Replaces text content on a live document, element or text-node handle.
    pub fn set_text_content(
        &mut self,
        handle: NodeHandle,
        text: &str,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_text_content(handle, text)
    }

    /// Replaces the data of a live text-node handle under the document's shared limits.
    pub fn set_text_node_data(
        &mut self,
        handle: NodeHandle,
        text: &str,
    ) -> Result<(), DocumentBindingError> {
        self.dom_binding.set_text_node_data(handle, text)
    }

    /// Dispatches one click on an existing element and bubbles through its ancestors.
    ///
    /// Only registered trusted-fixture click listeners run. Capture-phase listeners and other
    /// event types are outside this runtime subset. Listener errors remain reported as
    /// [`ScriptError::EvaluationFailed`].
    pub fn dispatch_click(&mut self, target: NodeId) -> Result<bool, ScriptError> {
        let outcome = self.dispatch_click_with_outcome(target)?;
        if outcome.listener_error {
            return Err(ScriptError::EvaluationFailed);
        }
        Ok(outcome.listeners_invoked)
    }

    /// Dispatches one cancelable primary-pointer click with `detail: 1` and returns outcomes.
    ///
    /// The runtime runs all listeners allowed by propagation even when one throws, so this
    /// method reports callback errors in the outcome while [`Self::dispatch_click`] preserves
    /// the legacy error result.
    pub fn dispatch_click_with_outcome(
        &mut self,
        target: NodeId,
    ) -> Result<ScriptClickDispatchOutcome, ScriptError> {
        self.dispatch_click_with_detail_outcome(target, ClickEventDetail::PrimaryPointerClick)
    }

    /// Dispatches one cancelable click with a bounded trusted-fixture click count and returns
    /// listener, cancellation and error outcomes.
    pub fn dispatch_click_with_detail_outcome(
        &mut self,
        target: NodeId,
        detail: ClickEventDetail,
    ) -> Result<ScriptClickDispatchOutcome, ScriptError> {
        self.dispatch_click_with_detail_and_coordinates_outcome(target, detail, 0.0, 0.0)
    }

    /// Dispatches one click with bounded click detail and viewport-relative client coordinates.
    pub fn dispatch_click_with_detail_and_coordinates_outcome(
        &mut self,
        target: NodeId,
        detail: ClickEventDetail,
        client_x: f32,
        client_y: f32,
    ) -> Result<ScriptClickDispatchOutcome, ScriptError> {
        if !client_x.is_finite() || !client_y.is_finite() {
            return Err(ScriptError::InvalidPointerCoordinates);
        }
        let (client_x, client_y) = if detail == ClickEventDetail::KeyboardActivation {
            (0.0, 0.0)
        } else {
            (client_x, client_y)
        };
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(ScriptClickDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_click(
            &self.context,
            runtime,
            generation,
            node,
            detail.value(),
            (client_x, client_y),
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptClickDispatchOutcome {
            listeners_invoked: outcome & EVENT_DISPATCH_LISTENERS_INVOKED != 0,
            default_prevented: outcome & EVENT_DISPATCH_DEFAULT_PREVENTED != 0,
            listener_error: outcome & EVENT_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Dispatches one cancelable, bubbling `dblclick` with `detail: 2` and returns outcomes.
    pub fn dispatch_double_click_with_outcome(
        &mut self,
        target: NodeId,
    ) -> Result<ScriptDoubleClickDispatchOutcome, ScriptError> {
        self.dispatch_double_click_with_position_outcome(target, 0.0, 0.0)
    }

    /// Dispatches one `dblclick` with viewport-relative client coordinates.
    pub fn dispatch_double_click_with_position_outcome(
        &mut self,
        target: NodeId,
        client_x: f32,
        client_y: f32,
    ) -> Result<ScriptDoubleClickDispatchOutcome, ScriptError> {
        if !client_x.is_finite() || !client_y.is_finite() {
            return Err(ScriptError::InvalidPointerCoordinates);
        }
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(ScriptDoubleClickDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_double_click(
            &self.context,
            runtime,
            generation,
            node,
            client_x,
            client_y,
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptDoubleClickDispatchOutcome {
            listeners_invoked: outcome & EVENT_DISPATCH_LISTENERS_INVOKED != 0,
            default_prevented: outcome & EVENT_DISPATCH_DEFAULT_PREVENTED != 0,
            listener_error: outcome & EVENT_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Dispatches one cancelable keydown synchronously on an existing element.
    ///
    /// The event bubbles through the target's ancestors and exposes only the bounded key set in
    /// [`ScriptKey`]. Listener errors are reported as [`ScriptError::EvaluationFailed`].
    pub fn dispatch_key_down(
        &mut self,
        target: NodeId,
        key: ScriptKey,
        shift_key: bool,
    ) -> Result<bool, ScriptError> {
        let outcome = self.dispatch_key_down_with_outcome(target, key, shift_key)?;
        if outcome.listener_error {
            return Err(ScriptError::EvaluationFailed);
        }
        Ok(outcome.listeners_invoked)
    }

    /// Dispatches one cancelable keydown and returns listener, cancellation and error outcomes.
    ///
    /// The runtime runs all listeners allowed by propagation even when one throws, so this
    /// method reports callback errors in the outcome while [`Self::dispatch_key_down`] preserves
    /// the legacy error result.
    pub fn dispatch_key_down_with_outcome(
        &mut self,
        target: NodeId,
        key: ScriptKey,
        shift_key: bool,
    ) -> Result<ScriptKeyDownDispatchOutcome, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(ScriptKeyDownDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_key_down(
            &self.context,
            runtime,
            generation,
            node,
            key.as_str(shift_key),
            shift_key,
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptKeyDownDispatchOutcome {
            listeners_invoked: outcome & KEY_DOWN_DISPATCH_LISTENERS_INVOKED != 0,
            default_prevented: outcome & KEY_DOWN_DISPATCH_DEFAULT_PREVENTED != 0,
            listener_error: outcome & KEY_DOWN_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Dispatches one cancelable keyup synchronously on an existing element.
    ///
    /// The cancelable event bubbles through the target's ancestors and exposes only the bounded
    /// key set in [`ScriptKey`] plus the supplied shift state. Listeners may call `preventDefault`,
    /// but this method reports listener presence only; it does not generate keypress, composition
    /// or text input.
    pub fn dispatch_key_up(
        &mut self,
        target: NodeId,
        key: ScriptKey,
        shift_key: bool,
    ) -> Result<bool, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(false);
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_key_up(
            &self.context,
            runtime,
            generation,
            node,
            key.as_str(shift_key),
            shift_key,
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        result.map(|outcome| outcome != 0).map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })
    }

    /// Dispatches one cancelable primary-mouse `pointerdown` with finite client coordinates.
    ///
    /// The bounded event object bubbles through fixture elements and exposes the primary mouse
    /// metadata supported by this runtime. It is not a general `PointerEvent` implementation.
    pub fn dispatch_pointer_down(
        &mut self,
        target: NodeId,
        client_x: f32,
        client_y: f32,
    ) -> Result<bool, ScriptError> {
        self.dispatch_pointer_event(target, client_x, client_y, "pointerdown", 1)
    }

    /// Dispatches one cancelable primary-mouse `pointerup` with finite client coordinates.
    pub fn dispatch_pointer_up(
        &mut self,
        target: NodeId,
        client_x: f32,
        client_y: f32,
    ) -> Result<bool, ScriptError> {
        self.dispatch_pointer_event(target, client_x, client_y, "pointerup", 0)
    }

    /// Dispatches one cancelable primary-mouse `pointermove` with finite client coordinates.
    pub fn dispatch_pointer_move(
        &mut self,
        target: NodeId,
        client_x: f32,
        client_y: f32,
        primary_button_pressed: bool,
    ) -> Result<bool, ScriptError> {
        self.dispatch_pointer_event(
            target,
            client_x,
            client_y,
            "pointermove",
            u8::from(primary_button_pressed),
        )
    }

    fn dispatch_pointer_event(
        &mut self,
        target: NodeId,
        client_x: f32,
        client_y: f32,
        event_type: &'static str,
        buttons: u8,
    ) -> Result<bool, ScriptError> {
        if !client_x.is_finite() || !client_y.is_finite() {
            return Err(ScriptError::InvalidPointerCoordinates);
        }
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(false);
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_pointer_event(
            &self.context,
            PointerEventDispatch {
                runtime_id: runtime,
                generation_id: generation,
                node_id: node,
                client_x,
                client_y,
                event_type,
                buttons,
            },
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        if outcome & EVENT_DISPATCH_LISTENER_ERROR != 0 {
            return Err(ScriptError::EvaluationFailed);
        }
        Ok(outcome & EVENT_DISPATCH_LISTENERS_INVOKED != 0)
    }

    /// Dispatches one trusted-fixture `input` event synchronously on an existing element.
    ///
    /// The event bubbles, is composed and is not cancelable. User activation dispatch is owned by
    /// `PageTaskRunner`; this method is a low-level host dispatch hook for deterministic tests.
    pub fn dispatch_input(&mut self, target: NodeId) -> Result<bool, ScriptError> {
        self.dispatch_simple_event(target, "input", 0)
    }

    /// Dispatches one cancelable plain-text `paste` event on an existing element.
    ///
    /// The bounded fixture event exposes no `ClipboardEvent` or `clipboardData` object. The
    /// caller owns the clipboard read and only applies the insertion default when this event is
    /// not canceled.
    pub fn dispatch_paste_event(
        &mut self,
        target: NodeId,
    ) -> Result<ScriptPasteDispatchOutcome, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(ScriptPasteDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_simple_event(
            &self.context,
            "paste",
            runtime,
            generation,
            node,
            0,
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let encoded = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptPasteDispatchOutcome {
            listeners_invoked: encoded & EVENT_DISPATCH_LISTENERS_INVOKED != 0,
            default_prevented: encoded & EVENT_DISPATCH_DEFAULT_PREVENTED != 0,
            listener_error: encoded & EVENT_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Dispatches one cancelable trusted-fixture `beforeinput` event for a text edit.
    pub fn dispatch_before_input(
        &mut self,
        target: NodeId,
        data: Option<&str>,
        input_type: ScriptInputType,
    ) -> Result<ScriptBeforeInputDispatchOutcome, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(ScriptBeforeInputDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_before_input(
            &self.context,
            runtime,
            generation,
            node,
            data,
            input_type.as_str(),
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptBeforeInputDispatchOutcome {
            listeners_invoked: outcome & BEFORE_INPUT_DISPATCH_LISTENERS_INVOKED != 0,
            default_prevented: outcome & BEFORE_INPUT_DISPATCH_DEFAULT_PREVENTED != 0,
            listener_error: outcome & BEFORE_INPUT_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Dispatches the non-cancelable `input` event after a text edit.
    pub fn dispatch_input_for_text_edit(
        &mut self,
        target: NodeId,
        data: Option<&str>,
        input_type: ScriptInputType,
    ) -> Result<bool, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(false);
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_text_input(
            &self.context,
            runtime,
            generation,
            node,
            data,
            input_type.as_str(),
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let outcome = result.map(|outcome| outcome != 0).map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(outcome)
    }

    /// Dispatches one trusted-fixture `change` event synchronously on an existing element.
    ///
    /// The event bubbles, is not composed or cancelable. User activation dispatch is owned by
    /// `PageTaskRunner`; this method is a low-level host dispatch hook for deterministic tests.
    pub fn dispatch_change(&mut self, target: NodeId) -> Result<bool, ScriptError> {
        self.dispatch_simple_event(target, "change", 0)
    }

    /// Dispatches one trusted-fixture `select` event on an existing element.
    ///
    /// User selection changes are queued by `PageTaskRunner`; this method is a low-level host
    /// dispatch hook for deterministic tests and task schedulers.
    pub fn dispatch_select_event(&mut self, target: NodeId) -> Result<bool, ScriptError> {
        self.dispatch_simple_event(target, "select", 0)
    }

    /// Dispatches a trusted-fixture form `reset` event, then applies the supported reset default.
    ///
    /// Listener exceptions do not cancel the reset. `preventDefault()` skips the reset algorithm
    /// but preserves synchronous listener side effects. Runtime interruption is returned so the
    /// page-task owner can retire the active fixture.
    pub fn dispatch_form_reset_with_outcome(
        &mut self,
        form: NodeId,
    ) -> Result<ScriptFormResetDispatchOutcome, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(form) else {
            return Ok(ScriptFormResetDispatchOutcome::default());
        };
        let is_form = self
            .with_document(|document| {
                document.node(form).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element)
                        if element.tag_name.eq_ignore_ascii_case("form"))
                })
            })
            .map_err(|_| ScriptError::EvaluationFailed)?;
        if !is_form {
            return Ok(ScriptFormResetDispatchOutcome::default());
        }
        let reset_started = self
            .dom_controls
            .begin_form_reset(&self.context, runtime, generation, node)
            .map_err(|_| ScriptError::EvaluationFailed)?;
        if !reset_started {
            return Ok(ScriptFormResetDispatchOutcome::default());
        }

        let outcome = (|| {
            self.interrupt_state.set(InterruptState {
                remaining_checks: self.limits.max_interrupt_checks,
                tripped: false,
            });
            let result = self.dom_controls.dispatch_simple_event(
                &self.context,
                "reset",
                runtime,
                generation,
                node,
                0,
            );
            let interrupted = self.interrupt_state.get().tripped;
            if result.is_err() {
                self.clear_active_dispatch_after_error();
            }
            let encoded = result.map_err(|_| {
                if interrupted {
                    ScriptError::Interrupted
                } else {
                    ScriptError::EvaluationFailed
                }
            })?;
            if interrupted {
                return Err(ScriptError::Interrupted);
            }

            let event_dispatched = encoded & EVENT_DISPATCH_LISTENERS_INVOKED != 0;
            let default_prevented = encoded & EVENT_DISPATCH_DEFAULT_PREVENTED != 0;
            let listener_error = encoded & EVENT_DISPATCH_LISTENER_ERROR != 0;
            let reset_applied = if event_dispatched && !default_prevented {
                self.with_document_mut(|document| document.reset_form_controls(form))
                    .map_err(|_| ScriptError::EvaluationFailed)?
                    .map_err(|_| ScriptError::EvaluationFailed)?
            } else {
                false
            };
            Ok(ScriptFormResetDispatchOutcome {
                event_dispatched,
                default_prevented,
                listener_error,
                reset_applied,
            })
        })();
        let reset_ended =
            self.dom_controls
                .end_form_reset(&self.context, runtime, generation, node);
        if reset_ended.is_err() {
            return Err(ScriptError::EvaluationFailed);
        }
        outcome
    }

    /// Dispatches a trusted-fixture submit event and queues its uncanceled form default.
    ///
    /// The submitter's current type, disabled state and form owner are resolved immediately
    /// before dispatch. The bounded page-task owner drains the queued default after the script
    /// checkpoint.
    pub fn dispatch_form_submit_for_activation(
        &mut self,
        submitter: NodeId,
    ) -> Result<ScriptFormSubmitDispatchOutcome, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(submitter)
        else {
            return Ok(ScriptFormSubmitDispatchOutcome::default());
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result =
            self.dom_controls
                .dispatch_form_submit(&self.context, runtime, generation, node);
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        let encoded = result.map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })?;
        if interrupted {
            return Err(ScriptError::Interrupted);
        }
        Ok(ScriptFormSubmitDispatchOutcome {
            event_dispatched: encoded & EVENT_DISPATCH_LISTENERS_INVOKED != 0,
            default_prevented: encoded & EVENT_DISPATCH_DEFAULT_PREVENTED != 0,
            listener_error: encoded & EVENT_DISPATCH_LISTENER_ERROR != 0,
        })
    }

    /// Queues a selection event target for delivery by the owning page task scheduler.
    pub fn queue_select_event(&mut self, target: NodeId) {
        self.dom_binding.queue_select_event(target);
    }

    /// Drains queued selection events into the owning page task queue without allocating.
    ///
    /// The callback returns `true` when it retained the target. The returned count includes
    /// targets rejected by the callback and targets discarded after this runtime's fixed-capacity
    /// pending queue filled.
    pub fn drain_pending_select_events(&mut self, enqueue: impl FnMut(NodeId) -> bool) -> u64 {
        self.dom_binding.drain_pending_select_events(enqueue)
    }

    /// Drains pending form submission requests into the owning page task scheduler.
    ///
    /// The callback returns `true` when it retained the request. The returned count includes
    /// requests rejected by the callback and requests discarded after the fixed-capacity queue
    /// filled.
    pub fn drain_pending_form_submissions(
        &mut self,
        mut enqueue: impl FnMut(ScriptFormSubmissionRequest) -> bool,
    ) -> u64 {
        self.dom_binding
            .drain_pending_form_submissions(|form, submitter| {
                enqueue(ScriptFormSubmissionRequest { form, submitter })
            })
    }

    fn dispatch_simple_event(
        &mut self,
        target: NodeId,
        event_type: &'static str,
        detail: i32,
    ) -> Result<bool, ScriptError> {
        let Some((runtime, generation, node)) = self.dom_binding.event_dispatch_target(target)
        else {
            return Ok(false);
        };
        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });
        let result = self.dom_controls.dispatch_simple_event(
            &self.context,
            event_type,
            runtime,
            generation,
            node,
            detail,
        );
        let interrupted = self.interrupt_state.get().tripped;
        if result.is_err() {
            self.clear_active_dispatch_after_error();
        }
        result.map(|outcome| outcome != 0).map_err(|_| {
            if interrupted {
                ScriptError::Interrupted
            } else {
                ScriptError::EvaluationFailed
            }
        })
    }

    /// Runs a synchronous read while the document remains borrowed on this runtime's owner thread.
    pub fn with_document<R>(
        &self,
        operation: impl FnOnce(&Document) -> R,
    ) -> Result<R, DocumentBindingError> {
        self.dom_binding.with_document(operation)
    }

    /// Runs a synchronous mutation while the document remains borrowed on this runtime's owner thread.
    pub fn with_document_mut<R>(
        &mut self,
        operation: impl FnOnce(&mut Document) -> R,
    ) -> Result<R, DocumentBindingError> {
        self.dom_binding.with_document_mut(operation)
    }

    fn reset_event_listeners(&self) -> Result<(), DocumentBindingError> {
        // This private cleanup runs no page callbacks and clears maps bounded by the current DOM.
        self.interrupt_state.set(InterruptState {
            remaining_checks: usize::MAX,
            tripped: false,
        });
        let result = self.dom_controls.clear_document(&self.context);
        self.interrupt_state.set(InterruptState::default());
        result.map_err(|_| DocumentBindingError::ListenerRegistryResetFailed)
    }

    fn clear_active_dispatch_after_error(&self) {
        self.interrupt_state.set(InterruptState {
            remaining_checks: usize::MAX,
            tripped: false,
        });
        let _ = self.dom_controls.abort_dispatch(&self.context);
        self.dom_binding.cancel_unfinished_clicks();
        self.interrupt_state.set(InterruptState::default());
    }

    /// Evaluates one synchronous script and returns only copied primitive values.
    ///
    /// This does not execute pending jobs. Pump them before starting another
    /// top-level task when microtask checkpoint ordering is required.
    pub fn evaluate(&mut self, source: &str) -> Result<ScriptValue, ScriptError> {
        self.last_exception_details = None;
        if source.len() > self.limits.max_source_bytes {
            return Err(ScriptError::SourceTooLarge);
        }

        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });

        let interrupt_state = Rc::clone(&self.interrupt_state);
        let exception_property_descriptor_reader =
            self.exception_property_descriptor_reader.clone();
        let mut exception_details = None;
        let result = self.context.with(|ctx| {
            let value: Value = match ctx.eval(source) {
                Ok(value) => value,
                Err(error) => {
                    let interrupted = interrupt_state.get().tripped;
                    if matches!(error, rquickjs::Error::Exception) {
                        let thrown = ctx.catch();
                        if !interrupted {
                            exception_details = Some(capture_exception_details(
                                &ctx,
                                thrown,
                                &exception_property_descriptor_reader,
                                &interrupt_state,
                            ));
                        }
                    }
                    return Err(if interrupted {
                        ScriptError::Interrupted
                    } else {
                        ScriptError::EvaluationFailed
                    });
                }
            };

            copy_primitive(value, self.limits.max_result_bytes)
        });
        self.last_exception_details = exception_details;
        self.dom_binding.cancel_unfinished_clicks();
        result
    }

    /// Executes at most `max_jobs` pending QuickJS jobs and reports remaining work.
    ///
    /// A thrown or interrupted job counts as attempted, stops this batch and is
    /// consumed. A thrown job's bounded details are available through
    /// [`Self::last_exception_details`]. Any later queued jobs remain available
    /// to a subsequent call.
    pub fn pump_jobs(&mut self, max_jobs: usize) -> Result<JobPumpResult, ScriptError> {
        self.last_exception_details = None;
        if !(1..=MAX_JOBS_PER_PUMP).contains(&max_jobs) {
            return Err(ScriptError::InvalidJobBatch);
        }

        let mut jobs_attempted = 0;
        while jobs_attempted < max_jobs {
            self.interrupt_state.set(InterruptState {
                remaining_checks: self.limits.max_interrupt_checks,
                tripped: false,
            });

            match self.runtime.execute_pending_job() {
                Ok(true) => {
                    jobs_attempted += 1;
                    if self.interrupt_state.get().tripped {
                        self.dom_binding.cancel_unfinished_clicks();
                        return Ok(JobPumpResult {
                            jobs_attempted,
                            has_pending_jobs: self.runtime.is_job_pending(),
                            stop_reason: JobPumpStopReason::Interrupted,
                        });
                    }
                }
                Ok(false) => {
                    return Ok(JobPumpResult {
                        jobs_attempted,
                        has_pending_jobs: false,
                        stop_reason: JobPumpStopReason::QueueEmpty,
                    });
                }
                Err(job_exception) => {
                    jobs_attempted += 1;
                    self.dom_binding.cancel_unfinished_clicks();
                    let interrupted = self.interrupt_state.get().tripped;
                    if interrupted {
                        job_exception.0.with(|ctx| drop(ctx.catch()));
                    } else {
                        self.last_exception_details = Some(job_exception.0.with(|ctx| {
                            capture_exception_details(
                                &ctx,
                                ctx.catch(),
                                &self.exception_property_descriptor_reader,
                                &self.interrupt_state,
                            )
                        }));
                    }
                    return Ok(JobPumpResult {
                        jobs_attempted,
                        has_pending_jobs: self.runtime.is_job_pending(),
                        stop_reason: if interrupted {
                            JobPumpStopReason::Interrupted
                        } else {
                            JobPumpStopReason::JobException
                        },
                    });
                }
            }
        }

        let has_pending_jobs = self.runtime.is_job_pending();
        Ok(JobPumpResult {
            jobs_attempted,
            has_pending_jobs,
            stop_reason: if has_pending_jobs {
                JobPumpStopReason::BatchLimit
            } else {
                JobPumpStopReason::QueueEmpty
            },
        })
    }

    #[cfg(test)]
    fn evaluate_async_fixture(&mut self, source: &str) -> Result<ScriptValue, ScriptError> {
        self.last_exception_details = None;
        if source.len() > self.limits.max_source_bytes {
            return Err(ScriptError::SourceTooLarge);
        }

        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });

        self.context.with(|ctx| {
            let promise = ctx
                .eval_promise(source)
                .map_err(|_| ScriptError::EvaluationFailed)?;
            let _: Value = promise
                .finish()
                .map_err(|_| ScriptError::EvaluationFailed)?;
            let value: Value = ctx
                .eval("globalThis.__acroliumFixtureResult")
                .map_err(|_| ScriptError::EvaluationFailed)?;
            copy_primitive(value, self.limits.max_result_bytes)
        })
    }
}

fn copy_primitive(value: Value<'_>, max_result_bytes: usize) -> Result<ScriptValue, ScriptError> {
    match value.type_of() {
        Type::Undefined => Ok(ScriptValue::Undefined),
        Type::Null => Ok(ScriptValue::Null),
        Type::Bool => value
            .as_bool()
            .map(ScriptValue::Boolean)
            .ok_or(ScriptError::UnsupportedResult),
        Type::Int | Type::Float => value
            .as_number()
            .map(ScriptValue::Number)
            .ok_or(ScriptError::UnsupportedResult),
        Type::String => {
            let string = value.into_string().ok_or(ScriptError::UnsupportedResult)?;
            let string = string
                .to_string()
                .map_err(|_| ScriptError::EvaluationFailed)?;
            if string.len() > max_result_bytes {
                return Err(ScriptError::ResultTooLarge);
            }
            Ok(ScriptValue::String(string))
        }
        _ => Err(ScriptError::UnsupportedResult),
    }
}

fn capture_exception_details<'js>(
    ctx: &rquickjs::Ctx<'js>,
    thrown: Value<'js>,
    property_descriptor_reader: &Persistent<Function<'static>>,
    interrupt_state: &Cell<InterruptState>,
) -> ScriptExceptionDetails {
    let thrown_value_kind = if thrown.is_error() {
        ScriptThrownValueKind::Error
    } else {
        match thrown.type_of() {
            Type::String => ScriptThrownValueKind::String,
            Type::Int | Type::Float => ScriptThrownValueKind::Number,
            Type::Bool => ScriptThrownValueKind::Boolean,
            Type::Null => ScriptThrownValueKind::Null,
            Type::Undefined => ScriptThrownValueKind::Undefined,
            Type::Symbol => ScriptThrownValueKind::Symbol,
            Type::BigInt => ScriptThrownValueKind::BigInt,
            Type::Array
            | Type::Constructor
            | Type::Function
            | Type::Object
            | Type::Promise
            | Type::Proxy => ScriptThrownValueKind::Object,
            Type::Exception => ScriptThrownValueKind::Error,
            Type::Uninitialized | Type::Module | Type::Unknown => ScriptThrownValueKind::Other,
        }
    };

    let mut details = ScriptExceptionDetails {
        thrown_value_kind,
        name: None,
        message: None,
        stack: None,
        name_truncated: false,
        message_truncated: false,
        stack_truncated: false,
    };

    if thrown_value_kind == ScriptThrownValueKind::String {
        if let Some((message, truncated)) =
            bounded_js_string(ctx, thrown, MAX_EXCEPTION_MESSAGE_BYTES)
        {
            details.message = Some(message);
            details.message_truncated = truncated;
        }
    } else if thrown_value_kind == ScriptThrownValueKind::Error && !interrupt_state.get().tripped {
        if let (Some(object), Ok(reader)) = (
            thrown.as_object(),
            property_descriptor_reader.clone().restore(ctx),
        ) {
            if let Some((name, truncated)) = read_error_string_property(
                ctx,
                &reader,
                object,
                "name",
                MAX_EXCEPTION_NAME_BYTES,
                interrupt_state,
            ) {
                details.name = Some(name);
                details.name_truncated = truncated;
            }
            if let Some((message, truncated)) = read_error_string_property(
                ctx,
                &reader,
                object,
                "message",
                MAX_EXCEPTION_MESSAGE_BYTES,
                interrupt_state,
            ) {
                details.message = Some(message);
                details.message_truncated = truncated;
            }
            if let Some((stack, truncated)) = read_error_string_property(
                ctx,
                &reader,
                object,
                "stack",
                MAX_EXCEPTION_STACK_BYTES,
                interrupt_state,
            ) {
                details.stack = Some(stack);
                details.stack_truncated = truncated;
            }
        }
    }

    details
}

fn read_error_string_property<'js>(
    ctx: &rquickjs::Ctx<'js>,
    descriptor_reader: &Function<'js>,
    object: &Object<'js>,
    key: &str,
    max_bytes: usize,
    interrupt_state: &Cell<InterruptState>,
) -> Option<(String, bool)> {
    let mut current = object.clone();
    for _ in 0..=MAX_EXCEPTION_PROTOTYPE_DEPTH {
        if interrupt_state.get().tripped || current.is_proxy() {
            return None;
        }

        let descriptor_value: Value = match descriptor_reader.call((current.clone(), key)) {
            Ok(value) => value,
            Err(_) => {
                drop(ctx.catch());
                return None;
            }
        };
        if descriptor_value.type_of() == Type::Null {
            current = current.get_prototype()?;
            continue;
        }

        let descriptor = descriptor_value.into_object()?;
        let value = match descriptor.get::<_, Value>("value") {
            Ok(value) => value,
            Err(_) => {
                drop(ctx.catch());
                return None;
            }
        };
        return bounded_js_string(ctx, value, max_bytes);
    }

    None
}

fn bounded_js_string(
    ctx: &rquickjs::Ctx<'_>,
    value: Value<'_>,
    max_bytes: usize,
) -> Option<(String, bool)> {
    if value.type_of() != Type::String {
        return None;
    }

    let string = value.into_string()?;
    let cstring = match string.to_cstring() {
        Ok(cstring) => cstring,
        Err(_) => {
            drop(ctx.catch());
            return None;
        }
    };
    let text = cstring.as_str();
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Some((text[..end].to_owned(), end < text.len()))
}

#[cfg(test)]
mod tests {
    use super::{
        ClickEventDetail, DocumentBindingError, JobPumpStopReason, MAX_CLICK_LISTENERS,
        MAX_EVENT_LISTENERS_PER_DOCUMENT, MAX_EXCEPTION_MESSAGE_BYTES, MAX_JOBS_PER_PUMP,
        ScriptBeforeInputDispatchOutcome, ScriptClickDispatchOutcome,
        ScriptDoubleClickDispatchOutcome, ScriptError, ScriptInputType, ScriptKey,
        ScriptKeyDownDispatchOutcome, ScriptLimits, ScriptRuntime, ScriptThrownValueKind,
        ScriptValue,
    };
    use acro_dom::{Attribute, Document, DocumentLimits, Node, NodeKind};
    use acro_foundation::NodeId;
    use rquickjs::Function;

    fn document_with_status(text: &str) -> Document {
        let mut document = Document::new();
        let element = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("fixture element fits default document limits");
        let text_node = document
            .create_text(text)
            .expect("fixture text fits default document limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        document
            .append_child(element, text_node)
            .expect("text node is detached");
        document
    }

    fn document_with_query_targets() -> Document {
        let mut document = Document::new();
        let main = document
            .create_element(
                "main",
                vec![
                    Attribute::new("id", "main"),
                    Attribute::new("class", "page shell"),
                ],
            )
            .expect("main fits default document limits");
        let first = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "shared"),
                    Attribute::new("class", "action primary"),
                    Attribute::new("DATA-state", "ready"),
                    Attribute::new("data-empty", ""),
                    Attribute::new("data-tokens", "alpha\tbeta\x0cgamma\rdelta\nomega zeta"),
                    Attribute::new("data-vtab", "alpha\u{000b}beta"),
                    Attribute::new("data-unicode-space", "alpha\u{0120}beta"),
                    Attribute::new("lang", "en-US"),
                    Attribute::new("data-path", "/images/icon.svg"),
                ],
            )
            .expect("first button fits default document limits");
        let second = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "shared"),
                    Attribute::new("class", "action"),
                ],
            )
            .expect("second button fits default document limits");
        document
            .append_child(document.root(), main)
            .expect("main is detached");
        document
            .append_child(main, first)
            .expect("first button is detached");
        document
            .append_child(main, second)
            .expect("second button is detached");
        document
    }

    fn document_with_query_combinator_targets() -> Document {
        let mut document = Document::new();
        let body = document
            .create_element("body", Vec::new())
            .expect("body fits default document limits");
        let body_before = document
            .create_element("header", vec![Attribute::new("class", "body-before")])
            .expect("body sibling predecessor fits default document limits");
        let main = document
            .create_element("main", vec![Attribute::new("id", "query-root")])
            .expect("main fits default document limits");
        let adjacent_before = document
            .create_element(
                "aside",
                vec![
                    Attribute::new("id", "adjacent-before"),
                    Attribute::new("class", "adjacent-before"),
                ],
            )
            .expect("adjacent predecessor fits default document limits");
        let adjacent_text = document
            .create_text("text between adjacent elements")
            .expect("adjacent text fits default document limits");
        let adjacent_target = document
            .create_element("aside", vec![Attribute::new("id", "adjacent-target")])
            .expect("adjacent target fits default document limits");
        let adjacent_gap = document
            .create_element("aside", vec![Attribute::new("id", "adjacent-gap")])
            .expect("adjacent gap fits default document limits");
        let adjacent_far = document
            .create_element("aside", vec![Attribute::new("id", "adjacent-far")])
            .expect("non-adjacent target fits default document limits");
        let direct_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "direct"),
                    Attribute::new("data-note", "a > b, c"),
                ],
            )
            .expect("direct button fits default document limits");
        let section = document
            .create_element("section", Vec::new())
            .expect("section fits default document limits");
        let nested_button = document
            .create_element("button", vec![Attribute::new("id", "nested")])
            .expect("nested button fits default document limits");
        let nested_section = document
            .create_element("section", Vec::new())
            .expect("nested section fits default document limits");
        let sibling_backtrack_target = document
            .create_element(
                "span",
                vec![Attribute::new("id", "sibling-backtrack-target")],
            )
            .expect("sibling backtracking target fits default document limits");
        let nested_adjacent_before = document
            .create_element("aside", vec![Attribute::new("class", "adjacent-prefix")])
            .expect("nested adjacent predecessor fits default document limits");
        let nested_adjacent_text = document
            .create_text("text between nested siblings")
            .expect("nested adjacent text fits default document limits");
        let outer_div = document
            .create_element("div", Vec::new())
            .expect("outer div fits default document limits");
        let matching_section = document
            .create_element("section", Vec::new())
            .expect("matching section fits default document limits");
        let nearer_section = document
            .create_element("section", Vec::new())
            .expect("nearer section fits default document limits");
        let backtracking_span = document
            .create_element("span", vec![Attribute::new("id", "backtracking")])
            .expect("backtracking span fits default document limits");
        let aside = document
            .create_element("aside", Vec::new())
            .expect("aside fits default document limits");
        let outside_button = document
            .create_element("button", vec![Attribute::new("id", "outside")])
            .expect("outside button fits default document limits");

        document
            .append_child(document.root(), body)
            .expect("body is detached");
        document
            .append_child(body, body_before)
            .expect("body sibling predecessor is detached");
        document.append_child(body, main).expect("main is detached");
        document
            .append_child(main, direct_button)
            .expect("direct button is detached");
        document
            .append_child(main, adjacent_before)
            .expect("adjacent predecessor is detached");
        document
            .append_child(main, adjacent_text)
            .expect("adjacent text is detached");
        document
            .append_child(main, adjacent_target)
            .expect("adjacent target is detached");
        document
            .append_child(main, adjacent_gap)
            .expect("adjacent gap is detached");
        document
            .append_child(main, adjacent_far)
            .expect("non-adjacent target is detached");
        document
            .append_child(main, section)
            .expect("section is detached");
        document
            .append_child(section, nested_adjacent_before)
            .expect("nested adjacent predecessor is detached");
        document
            .append_child(section, nested_adjacent_text)
            .expect("nested adjacent text is detached");
        document
            .append_child(section, nested_button)
            .expect("nested button is detached");
        document
            .append_child(section, nested_section)
            .expect("nested section is detached");
        document
            .append_child(nested_section, sibling_backtrack_target)
            .expect("sibling backtracking target is detached");
        document
            .append_child(main, outer_div)
            .expect("outer div is detached");
        document
            .append_child(outer_div, matching_section)
            .expect("matching section is detached");
        document
            .append_child(matching_section, nearer_section)
            .expect("nearer section is detached");
        document
            .append_child(nearer_section, backtracking_span)
            .expect("backtracking span is detached");
        document
            .append_child(body, aside)
            .expect("aside is detached");
        document
            .append_child(aside, outside_button)
            .expect("outside button is detached");
        document
    }

    fn assert_throws_named(runtime: &mut ScriptRuntime, source: &str, name: &str) {
        assert_eq!(runtime.evaluate(source), Err(ScriptError::EvaluationFailed));
        assert_eq!(
            runtime
                .last_exception_details()
                .and_then(|details| details.name()),
            Some(name)
        );
    }

    fn document_with_checkbox() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                    Attribute::new("checked", ""),
                ],
            )
            .expect("checkbox fits default document limits");
        let radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "radio"),
                    Attribute::new("type", "radio"),
                    Attribute::new("checked", ""),
                ],
            )
            .expect("radio fits default document limits");
        document
            .append_child(document.root(), checkbox)
            .expect("checkbox is detached");
        document
            .append_child(document.root(), radio)
            .expect("radio is detached");
        (document, checkbox, radio)
    }

    fn document_with_nested_checkbox(initially_checked: bool) -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .expect("parent fits default document limits");
        let mut attributes = vec![
            Attribute::new("id", "checkbox"),
            Attribute::new("type", "checkbox"),
        ];
        if initially_checked {
            attributes.push(Attribute::new("checked", ""));
        }
        let checkbox = document
            .create_element("input", attributes)
            .expect("checkbox fits default document limits");
        document
            .append_child(document.root(), parent)
            .expect("parent is detached");
        document
            .append_child(parent, checkbox)
            .expect("checkbox is detached");
        (document, parent, checkbox)
    }

    fn document_with_radio_group() -> (Document, NodeId, NodeId) {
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
        document
            .append_child(document.root(), first)
            .expect("first radio is detached");
        document
            .append_child(document.root(), second)
            .expect("second radio is detached");
        (document, first, second)
    }

    fn document_with_click_target() -> (Document, NodeId) {
        let mut document = Document::new();
        let action = document
            .create_element("button", vec![Attribute::new("id", "action")])
            .expect("action element fits default document limits");
        let action_text = document
            .create_text("Run")
            .expect("action text fits default document limits");
        let status = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("status element fits default document limits");
        let status_text = document
            .create_text("Ready")
            .expect("status text fits default document limits");
        document
            .append_child(document.root(), action)
            .expect("action is detached");
        document
            .append_child(action, action_text)
            .expect("action text is detached");
        document
            .append_child(document.root(), status)
            .expect("status is detached");
        document
            .append_child(status, status_text)
            .expect("status text is detached");
        (document, action)
    }

    fn document_with_nested_click_target() -> (Document, NodeId) {
        let mut document = Document::new();
        let outer = document
            .create_element("div", vec![Attribute::new("id", "outer")])
            .expect("outer element fits default document limits");
        let middle = document
            .create_element("section", vec![Attribute::new("id", "middle")])
            .expect("middle element fits default document limits");
        let action = document
            .create_element("button", vec![Attribute::new("id", "action")])
            .expect("action element fits default document limits");
        let action_text = document
            .create_text("Run")
            .expect("action text fits default document limits");
        document
            .append_child(document.root(), outer)
            .expect("outer is detached");
        document
            .append_child(outer, middle)
            .expect("middle is detached");
        document
            .append_child(middle, action)
            .expect("action is detached");
        document
            .append_child(action, action_text)
            .expect("action text is detached");
        (document, action)
    }

    fn document_with_form() -> (Document, NodeId) {
        let mut document = Document::new();
        let outer = document
            .create_element("div", vec![Attribute::new("id", "outer")])
            .expect("outer element fits default document limits");
        let form = document
            .create_element("form", vec![Attribute::new("id", "form")])
            .expect("form element fits default document limits");
        let field = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "field"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "default"),
                ],
            )
            .expect("input element fits default document limits");
        document
            .append_child(document.root(), outer)
            .expect("outer element is detached");
        document
            .append_child(outer, form)
            .expect("form element is detached");
        document
            .append_child(form, field)
            .expect("input element is detached");
        (document, form)
    }

    fn limits(
        memory_limit_bytes: usize,
        stack_limit_bytes: usize,
        max_source_bytes: usize,
        max_result_bytes: usize,
        max_interrupt_checks: usize,
    ) -> ScriptLimits {
        ScriptLimits::new(
            memory_limit_bytes,
            stack_limit_bytes,
            max_source_bytes,
            max_result_bytes,
            max_interrupt_checks,
        )
        .expect("test limits are valid")
    }

    #[test]
    fn timeout_runs_with_global_this_and_defers_microtasks_to_its_checkpoint() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("waiting"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.timerThis = false; setTimeout(function() { 'use strict'; timerThis = this === globalThis; const status = document.getElementById('status'); status.firstChild.data = 'callback'; Promise.resolve().then(() => status.firstChild.data += ' microtask'); }, 0)"
            ),
            Ok(ScriptValue::Number(1.0))
        );
        let timer = runtime.due_timeout().expect("zero-delay timer is due");
        assert_eq!(timer.id(), 1);
        assert_eq!(runtime.dispatch_timeout(timer), Ok(true));
        assert_eq!(
            runtime.pump_jobs(MAX_JOBS_PER_PUMP),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: false,
                stop_reason: JobPumpStopReason::QueueEmpty,
            })
        );
        runtime.finish_timeout_task();
        assert_eq!(
            runtime.evaluate(
                "timerThis && document.getElementById('status').firstChild.data === 'callback microtask'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.next_timeout_delay(), None);
    }

    #[test]
    fn clear_timeout_releases_callbacks_and_reuses_only_inactive_ids() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("waiting"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.timerCallback = () => {}; globalThis.timerWeak = new WeakRef(timerCallback); globalThis.timerId = setTimeout(timerCallback, 1000); globalThis.timerCallback = null; clearTimeout(timerId); setTimeout(() => {}, 1000)"
            ),
            Ok(ScriptValue::Number(1.0))
        );
        runtime.runtime.run_gc();
        assert_eq!(
            runtime.evaluate("timerWeak.deref() === undefined"),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(
            runtime.evaluate("setTimeout('globalThis.badTimer = true', 0)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert!(runtime.next_timeout_delay().is_some());
    }

    #[test]
    fn document_replacement_discards_pending_timeout_callbacks() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("first"))
            .expect("first document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.timerCallback = () => {}; globalThis.timerWeak = new WeakRef(timerCallback); globalThis.timerId = setTimeout(timerCallback, 1000); globalThis.timerCallback = null; timerId"
            ),
            Ok(ScriptValue::Number(1.0))
        );
        runtime
            .bind_document(document_with_status("second"))
            .expect("replacement document binds");
        runtime.runtime.run_gc();
        assert_eq!(
            runtime.evaluate("timerWeak.deref() === undefined"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.next_timeout_delay(), None);
    }

    fn enqueue_deferred_job(runtime: &mut ScriptRuntime, function_source: &str) {
        runtime.interrupt_state.set(super::InterruptState {
            remaining_checks: runtime.limits.max_interrupt_checks,
            tripped: false,
        });
        runtime.context.with(|ctx| {
            let function: Function = ctx.eval(function_source).expect("job function compiles");
            function.defer(()).expect("job queues");
        });
    }

    #[test]
    fn evaluates_and_copies_primitive_values() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(runtime.evaluate("undefined"), Ok(ScriptValue::Undefined));
        assert_eq!(runtime.evaluate("null"), Ok(ScriptValue::Null));
        assert_eq!(runtime.evaluate("true"), Ok(ScriptValue::Boolean(true)));
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
        assert_eq!(
            runtime.evaluate("'ready'"),
            Ok(ScriptValue::String("ready".to_owned()))
        );
        assert_eq!(
            runtime.evaluate("'\\uD800'"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("() => 1"),
            Err(ScriptError::UnsupportedResult)
        );
    }

    #[test]
    fn captures_bounded_details_for_synchronous_exceptions() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate("throw new TypeError('sync failed')"),
            Err(ScriptError::EvaluationFailed)
        );
        let details = runtime
            .last_exception_details()
            .expect("exception details are available");
        assert_eq!(details.thrown_value_kind(), ScriptThrownValueKind::Error);
        assert_eq!(details.name(), Some("TypeError"));
        assert_eq!(details.message(), Some("sync failed"));
        assert_eq!(details.stack(), None);
        assert!(!details.name_truncated());
        assert!(!details.message_truncated());
        assert!(!details.stack_truncated());

        assert_eq!(runtime.evaluate("42"), Ok(ScriptValue::Number(42.0)));
        assert!(runtime.last_exception_details().is_none());
    }

    #[test]
    fn bounds_thrown_string_diagnostics_at_utf8_boundaries() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        let source = format!(
            "throw 'a'.repeat({}) + '🦊'",
            MAX_EXCEPTION_MESSAGE_BYTES - 1
        );

        assert_eq!(
            runtime.evaluate(&source),
            Err(ScriptError::EvaluationFailed)
        );
        let details = runtime
            .last_exception_details()
            .expect("exception details are available");
        assert_eq!(details.thrown_value_kind(), ScriptThrownValueKind::String);
        assert_eq!(
            details.message().map(str::len),
            Some(MAX_EXCEPTION_MESSAGE_BYTES - 1)
        );
        assert!(details.message_truncated());
        assert_eq!(details.name(), None);
        assert_eq!(details.stack(), None);
    }

    #[test]
    fn caps_error_name_message_and_stack_independently() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                "const e = new Error('x'); e.name = 'n'.repeat(129); e.message = 'm'.repeat(1025); e.stack = 's'.repeat(4097); throw e"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        let details = runtime
            .last_exception_details()
            .expect("exception details are available");
        assert_eq!(details.name().map(str::len), Some(128));
        assert_eq!(details.message().map(str::len), Some(1024));
        assert_eq!(details.stack().map(str::len), Some(4096));
        assert!(details.name_truncated());
        assert!(details.message_truncated());
        assert!(details.stack_truncated());
    }

    #[test]
    fn thrown_object_diagnostics_do_not_coerce_the_value() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                "globalThis.exceptionStringified = false; throw { toString() { globalThis.exceptionStringified = true; return 'x'; } }"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        let details = runtime
            .last_exception_details()
            .expect("exception details are available");
        assert_eq!(details.thrown_value_kind(), ScriptThrownValueKind::Object);
        assert_eq!(details.message(), None);

        assert_eq!(
            runtime.evaluate("exceptionStringified"),
            Ok(ScriptValue::Boolean(false))
        );
        assert!(runtime.last_exception_details().is_none());
    }

    #[test]
    fn error_accessors_are_not_executed_during_diagnostic_capture() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                "globalThis.exceptionGetterCalls = 0; const error = new TypeError('hidden'); for (const key of ['name', 'message', 'stack']) Object.defineProperty(error, key, { get() { exceptionGetterCalls++; return 'changed'; } }); Object.defineProperty(Object.prototype, 'value', { configurable: true, get() { exceptionGetterCalls++; return 'polluted'; } }); Object.getOwnPropertyDescriptor = () => { exceptionGetterCalls++; throw new Error('replaced intrinsic'); }; Object.hasOwn = () => { exceptionGetterCalls++; return false; }; throw error"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        let details = runtime
            .last_exception_details()
            .expect("exception details are available");
        assert_eq!(details.thrown_value_kind(), ScriptThrownValueKind::Error);
        assert_eq!(details.name(), None);
        assert_eq!(details.message(), None);
        assert_eq!(details.stack(), None);

        assert_eq!(
            runtime.evaluate("exceptionGetterCalls"),
            Ok(ScriptValue::Number(0.0))
        );
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
    }

    #[test]
    fn rejects_sources_and_results_over_their_byte_caps() {
        let mut runtime = ScriptRuntime::new(limits(4 * 1024 * 1024, 64 * 1024, 16, 4, 8))
            .expect("runtime starts");

        assert_eq!(
            runtime.evaluate("'1234'          "),
            Ok(ScriptValue::String("1234".into()))
        );
        assert_eq!(
            runtime.evaluate("'12345'"),
            Err(ScriptError::ResultTooLarge)
        );
        assert_eq!(
            runtime.evaluate("'12345678901234567890'"),
            Err(ScriptError::SourceTooLarge)
        );
    }

    #[test]
    fn rejects_unbounded_engine_limits() {
        assert_eq!(
            ScriptLimits::new(0, 64 * 1024, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
        assert_eq!(
            ScriptLimits::new(4 * 1024 * 1024, 0, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
        assert_eq!(
            ScriptLimits::new(4 * 1024 * 1024, usize::MAX, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
        assert_eq!(
            ScriptLimits::new(4 * 1024 * 1024, 256 * 1024 + 1, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
    }

    #[test]
    fn interrupts_an_infinite_loop_and_remains_usable() {
        let mut runtime = ScriptRuntime::new(limits(4 * 1024 * 1024, 64 * 1024, 128, 128, 1))
            .expect("runtime starts");

        assert_eq!(
            runtime.evaluate("while (true) {}"),
            Err(ScriptError::Interrupted)
        );
        assert!(runtime.last_exception_details().is_none());
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
    }

    #[test]
    fn pumps_microtasks_in_order_and_resumes_after_batch_limit() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                "globalThis.jobOrder = []; Promise.resolve().then(() => { jobOrder.push('a'); Promise.resolve().then(() => jobOrder.push('c')); }); Promise.resolve().then(() => jobOrder.push('b')); 7"
            ),
            Ok(ScriptValue::Number(7.0))
        );
        assert_eq!(
            runtime.pump_jobs(1),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: true,
                stop_reason: JobPumpStopReason::BatchLimit,
            })
        );
        assert_eq!(
            runtime.pump_jobs(1),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: true,
                stop_reason: JobPumpStopReason::BatchLimit,
            })
        );
        assert_eq!(
            runtime.pump_jobs(1),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: false,
                stop_reason: JobPumpStopReason::QueueEmpty,
            })
        );
        assert_eq!(
            runtime.evaluate("jobOrder.join('')"),
            Ok(ScriptValue::String("abc".into()))
        );
    }

    #[test]
    fn rejects_job_batches_outside_the_hard_cap() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(runtime.pump_jobs(0), Err(ScriptError::InvalidJobBatch));
        assert_eq!(
            runtime.pump_jobs(MAX_JOBS_PER_PUMP + 1),
            Err(ScriptError::InvalidJobBatch)
        );

        runtime
            .evaluate(
                "globalThis.jobCount = 0; for (let i = 0; i < 257; i++) Promise.resolve().then(() => jobCount++); 1",
            )
            .expect("fixture queues 257 jobs");
        assert_eq!(
            runtime.pump_jobs(MAX_JOBS_PER_PUMP),
            Ok(super::JobPumpResult {
                jobs_attempted: MAX_JOBS_PER_PUMP,
                has_pending_jobs: true,
                stop_reason: JobPumpStopReason::BatchLimit,
            })
        );
        assert_eq!(
            runtime.pump_jobs(1),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: false,
                stop_reason: JobPumpStopReason::QueueEmpty,
            })
        );
        assert_eq!(runtime.evaluate("jobCount"), Ok(ScriptValue::Number(257.0)));
    }

    #[test]
    fn consumes_a_throwing_job_and_resumes_the_remaining_queue() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        enqueue_deferred_job(&mut runtime, "() => { throw new Error('job failed'); }");
        enqueue_deferred_job(&mut runtime, "() => { globalThis.afterJobError = true; }");

        assert_eq!(
            runtime.pump_jobs(2),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: true,
                stop_reason: JobPumpStopReason::JobException,
            })
        );
        let details = runtime
            .last_exception_details()
            .expect("job exception details are available");
        assert_eq!(details.thrown_value_kind(), ScriptThrownValueKind::Error);
        assert_eq!(details.name(), Some("Error"));
        assert_eq!(details.message(), Some("job failed"));
        assert_eq!(details.stack(), None);
        assert_eq!(
            runtime.pump_jobs(1),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: false,
                stop_reason: JobPumpStopReason::QueueEmpty,
            })
        );
        assert!(runtime.last_exception_details().is_none());
        assert_eq!(
            runtime.evaluate("afterJobError"),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn interrupts_a_pending_job_and_keeps_runtime_usable() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        enqueue_deferred_job(&mut runtime, "() => { while (true) {} }");

        assert_eq!(
            runtime.pump_jobs(1),
            Ok(super::JobPumpResult {
                jobs_attempted: 1,
                has_pending_jobs: false,
                stop_reason: JobPumpStopReason::Interrupted,
            })
        );
        assert!(runtime.last_exception_details().is_none());
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
    }

    #[test]
    fn memory_limit_rejects_oversized_typed_array_allocation() {
        let memory_limit = 2 * 1024 * 1024;
        let mut runtime = ScriptRuntime::new(limits(memory_limit, 64 * 1024, 128, 128, 64))
            .expect("runtime starts within the memory limit");

        assert_eq!(
            runtime.evaluate("new Uint8Array(16 * 1024 * 1024)"),
            Err(ScriptError::EvaluationFailed)
        );
        let used = runtime.context.runtime().memory_usage().malloc_size;
        assert!(used >= 0);
        assert!(usize::try_from(used).expect("memory usage fits usize") <= memory_limit);
    }

    #[test]
    fn stack_limit_turns_recursion_overflow_into_an_engine_error() {
        let source = "function recurse(n) { return n === 0 ? 42 : recurse(n - 1); } recurse(16);";
        // Native frame size depends on the compiler and build profile, so a
        // shallow recursion may fit in 32 KiB. 10,000 frames cannot, and the
        // error must come from the stack limit rather than another limit.
        let deep_source =
            "function recurse(n) { return n === 0 ? 42 : recurse(n - 1); } recurse(10000);";
        let mut runtime =
            ScriptRuntime::new(limits(8 * 1024 * 1024, 32 * 1024, 128, 128, 1_000_000))
                .expect("runtime starts");

        assert_eq!(
            runtime.evaluate(deep_source),
            Err(ScriptError::EvaluationFailed)
        );
        let details = runtime
            .last_exception_details()
            .expect("stack overflow details are available");
        assert_eq!(details.name(), Some("RangeError"));
        assert_eq!(details.message(), Some("Maximum call stack size exceeded"));

        let mut default_stack_runtime =
            ScriptRuntime::new(limits(8 * 1024 * 1024, 256 * 1024, 128, 128, 1_000_000))
                .expect("runtime starts");
        assert_eq!(
            default_stack_runtime.evaluate(source),
            Ok(ScriptValue::Number(42.0))
        );
    }

    #[test]
    fn exposes_intrinsics_without_host_globals() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                "typeof process + '|' + typeof require + '|' + typeof fetch + '|' + typeof std + '|' + typeof os"
            ),
            Ok(ScriptValue::String(
                "undefined|undefined|undefined|undefined|undefined".into()
            ))
        );
    }

    #[test]
    fn exercises_pinned_engine_regressions() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate("'A\\u030A'.normalize('NFC')"),
            Ok(ScriptValue::String("Å".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { for (let i = 0; i < 64; i++) { const d = Promise.withResolvers(); d.resolve(i); } return true; })()"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("new Uint8Array(8).length"),
            Ok(ScriptValue::Number(8.0))
        );
        assert_eq!(
            runtime.evaluate_async_fixture(
                "globalThis.__acroliumDisposeRejected = false; const stack = new AsyncDisposableStack(); stack.defer(() => { throw new Error('dispose'); }); await stack.disposeAsync().catch(() => { globalThis.__acroliumDisposeRejected = true; }); globalThis.__acroliumFixtureResult = globalThis.__acroliumDisposeRejected;"
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn runs_selected_es2026_intrinsics_through_the_runtime_api() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate("Math.sumPrecise([1e20, 0.1, -1e20])"),
            Ok(ScriptValue::Number(0.1))
        );
        assert_eq!(
            runtime.evaluate("Array.from(Iterator.concat([1, 2], [3])).join(',')"),
            Ok(ScriptValue::String("1,2,3".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "globalThis.__acroliumFromAsync = 'pending'; Array.fromAsync([1, 2, 3]).then(values => { globalThis.__acroliumFromAsync = values.join(','); }); 1"
            ),
            Ok(ScriptValue::Number(1.0))
        );
        let from_async_jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("finite Array.fromAsync jobs pump");
        assert!(from_async_jobs.jobs_attempted > 0);
        assert!(!from_async_jobs.has_pending_jobs);
        assert_eq!(from_async_jobs.stop_reason, JobPumpStopReason::QueueEmpty);
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsync"),
            Ok(ScriptValue::String("1,2,3".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "globalThis.__acroliumAsyncIterableFromAsync = 'pending'; Array.fromAsync((async function* () { yield 2; yield 3; })(), async value => { await Promise.resolve(); return value * 2; }).then(values => { globalThis.__acroliumAsyncIterableFromAsync = values.join(','); }); 1"
            ),
            Ok(ScriptValue::Number(1.0))
        );
        let async_iterable_jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("finite async-iterable Array.fromAsync jobs pump");
        assert!(async_iterable_jobs.jobs_attempted > 0);
        assert!(!async_iterable_jobs.has_pending_jobs);
        assert_eq!(
            async_iterable_jobs.stop_reason,
            JobPumpStopReason::QueueEmpty
        );
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumAsyncIterableFromAsync"),
            Ok(ScriptValue::String("4,6".into()))
        );
        assert_eq!(
            runtime.evaluate("Error.isError(new Error()) + '|' + Error.isError({})"),
            Ok(ScriptValue::String("true|false".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const m = new Map([['known', 1]]); let calls = 0; const a = m.getOrInsert('known', 2); const b = m.getOrInsertComputed('new', () => ++calls); return a + '|' + b + '|' + calls; })()"
            ),
            Ok(ScriptValue::String("1|1|1".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const key = {}; const m = new WeakMap([[key, 1]]); let calls = 0; const a = m.getOrInsert(key, 2); const b = m.getOrInsertComputed({}, () => ++calls); return a + '|' + b + '|' + calls; })()"
            ),
            Ok(ScriptValue::String("1|1|1".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "Uint8Array.fromHex('00ff').toHex() + '|' + new Uint8Array([0, 255]).toBase64() + '|' + Uint8Array.fromBase64('AP8=').toHex()"
            ),
            Ok(ScriptValue::String("00ff|AP8=|00ff".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const hex = new Uint8Array([9, 9, 9]); const hexResult = hex.setFromHex('00ff'); const base64 = new Uint8Array([9, 9, 9]); const base64Result = base64.setFromBase64('AP8='); return [hexResult.read, hexResult.written, hex.toHex(), base64Result.read, base64Result.written, base64.toHex()].join('|'); })()"
            ),
            Ok(ScriptValue::String("4|2|00ff09|4|2|00ff09".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "JSON.parse('{\"value\":17}', (key, value, context) => key === 'value' ? context.source : value).value"
            ),
            Ok(ScriptValue::String("17".into()))
        );
        assert_eq!(
            runtime.evaluate("JSON.stringify({ value: JSON.rawJSON('1.20') })"),
            Ok(ScriptValue::String("{\"value\":1.20}".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "JSON.isRawJSON(JSON.rawJSON('1.20')) + '|' + JSON.isRawJSON({ value: 1 })"
            ),
            Ok(ScriptValue::String("true|false".into()))
        );
    }

    #[test]
    fn iterator_concat_is_lazy_and_closes_only_the_active_source() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const calls = [];
                    const source = name => ({
                        get [Symbol.iterator]() {
                            calls.push(`get:${name}`);
                            return function () {
                                calls.push(`open:${name}`);
                                let yielded = false;
                                return {
                                    next() {
                                        calls.push(`next:${name}`);
                                        if (!yielded) {
                                            yielded = true;
                                            return { value: name, done: false };
                                        }
                                        return { done: true };
                                    },
                                    return() {
                                        calls.push(`return:${name}`);
                                        return { done: true };
                                    },
                                };
                            };
                        },
                    });

                    const combined = Iterator.concat(source('first'), source('second'));
                    const afterCreate = calls.join(',');
                    const iterator = combined[Symbol.iterator]();
                    const beforeNext = calls.join(',');
                    const first = iterator.next();
                    const closed = iterator.return();
                    const closedAgain = iterator.return();
                    const callsAtClose = calls.join(',');
                    const firstAfterClose = iterator.next();
                    const secondAfterClose = iterator.next();
                    const callsAfterClose = calls.join(',');

                    return [
                        afterCreate,
                        beforeNext === afterCreate,
                        first.value,
                        first.done,
                        closed.done,
                        closedAgain.done,
                        firstAfterClose.done,
                        secondAfterClose.done,
                        callsAfterClose === callsAtClose,
                        callsAtClose,
                    ].join('|');
                })()"#
            ),
            Ok(ScriptValue::String(
                "get:first,get:second|true|first|false|true|true|true|true|true|get:first,get:second,open:first,next:first,return:first".into()
            ))
        );
    }

    #[test]
    fn array_from_async_closes_source_when_mapper_rejects() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const calls = [];
                    const rejection = {};
                    const source = {
                        [Symbol.asyncIterator]() {
                            calls.push('open');
                            const iterator = {
                                next() {
                                    calls.push('next');
                                    return Promise.resolve({ value: 'item', done: false });
                                },
                                return() {
                                    calls.push('return');
                                    globalThis.__acroliumFromAsyncClose = calls.join(',');
                                    return new Promise(resolve => {
                                        globalThis.__acroliumFromAsyncCloseRelease = () => {
                                            calls.push('close-settled');
                                            resolve({ done: true });
                                        };
                                    });
                                },
                            };
                            iterator.return.call = () => {
                                calls.push('poisoned-call');
                                throw new Error('poisoned call');
                            };
                            return iterator;
                        },
                    };

                    globalThis.__acroliumFromAsyncClose = 'pending';
                    Array.fromAsync(source, () => Promise.reject(rejection)).then(
                        () => { globalThis.__acroliumFromAsyncClose = 'resolved'; },
                        error => {
                            globalThis.__acroliumFromAsyncClose = [
                                error === rejection,
                                calls.join(','),
                            ].join('|');
                        },
                    );
                    return 1;
                })()"#
            ),
            Ok(ScriptValue::Number(1.0))
        );

        let jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("mapper rejection reaches the pending asynchronous close");
        assert!(jobs.jobs_attempted > 0);
        assert!(!jobs.has_pending_jobs);
        assert_eq!(jobs.stop_reason, JobPumpStopReason::QueueEmpty);
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsyncClose"),
            Ok(ScriptValue::String("open,next,return".into()))
        );

        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsyncCloseRelease()"),
            Ok(ScriptValue::Undefined)
        );
        let close_jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("asynchronous close and mapper rejection settle within the job bound");
        assert!(close_jobs.jobs_attempted > 0);
        assert!(!close_jobs.has_pending_jobs);
        assert_eq!(close_jobs.stop_reason, JobPumpStopReason::QueueEmpty);
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsyncClose"),
            Ok(ScriptValue::String(
                "true|open,next,return,close-settled".into()
            ))
        );
    }

    #[test]
    fn array_from_async_does_not_close_source_after_normal_completion() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const calls = [];
                    const source = {
                        [Symbol.asyncIterator]() {
                            calls.push('open');
                            return {
                                next() {
                                    calls.push('next');
                                    return Promise.resolve({ done: true });
                                },
                                return() {
                                    calls.push('return');
                                    return Promise.resolve({ done: true });
                                },
                            };
                        },
                    };

                    globalThis.__acroliumFromAsyncNormalCompletion = 'pending';
                    Array.fromAsync(source).then(
                        values => {
                            globalThis.__acroliumFromAsyncNormalCompletion = [
                                values.length,
                                calls.join(','),
                            ].join('|');
                        },
                        () => { globalThis.__acroliumFromAsyncNormalCompletion = 'rejected'; },
                    );
                    return 1;
                })()"#
            ),
            Ok(ScriptValue::Number(1.0))
        );

        let jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("normal async-iterator completion settles within the job bound");
        assert!(jobs.jobs_attempted > 0);
        assert!(!jobs.has_pending_jobs);
        assert_eq!(jobs.stop_reason, JobPumpStopReason::QueueEmpty);
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsyncNormalCompletion"),
            Ok(ScriptValue::String("0|open,next".into()))
        );
    }

    #[test]
    fn array_from_async_propagates_next_rejection_without_closing() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const calls = [];
                    const rejection = {};
                    const source = {
                        [Symbol.asyncIterator]() {
                            calls.push('open');
                            return {
                                next() {
                                    calls.push('next');
                                    return Promise.reject(rejection);
                                },
                                return() {
                                    calls.push('return');
                                    return Promise.resolve({ done: true });
                                },
                            };
                        },
                    };

                    globalThis.__acroliumFromAsyncNextRejection = 'pending';
                    Array.fromAsync(source).then(
                        () => { globalThis.__acroliumFromAsyncNextRejection = 'resolved'; },
                        error => {
                            globalThis.__acroliumFromAsyncNextRejection = [
                                error === rejection,
                                calls.join(','),
                            ].join('|');
                        },
                    );
                    return 1;
                })()"#
            ),
            Ok(ScriptValue::Number(1.0))
        );

        let jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("next rejection settles within the job bound");
        assert!(jobs.jobs_attempted > 0);
        assert!(!jobs.has_pending_jobs);
        assert_eq!(jobs.stop_reason, JobPumpStopReason::QueueEmpty);
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsyncNextRejection"),
            Ok(ScriptValue::String("true|open,next".into()))
        );
    }

    #[test]
    fn array_from_async_sync_value_rejection_does_not_await_iterator_close() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const calls = [];
                    const rejection = {};
                    const source = {
                        [Symbol.iterator]() {
                            calls.push('open');
                            return {
                                next() {
                                    calls.push('next');
                                    return { value: Promise.reject(rejection), done: false };
                                },
                                return() {
                                    calls.push('return');
                                    return new Promise(() => {});
                                },
                            };
                        },
                    };

                    globalThis.__acroliumFromAsyncSyncValueRejection = 'pending';
                    Array.fromAsync(source).then(
                        () => { globalThis.__acroliumFromAsyncSyncValueRejection = 'resolved'; },
                        error => {
                            globalThis.__acroliumFromAsyncSyncValueRejection = [
                                error === rejection,
                                calls.join(','),
                            ].join('|');
                        },
                    );
                    return 1;
                })()"#
            ),
            Ok(ScriptValue::Number(1.0))
        );

        let jobs = runtime
            .pump_jobs(MAX_JOBS_PER_PUMP)
            .expect("sync yielded-value rejection settles without awaiting iterator close");
        assert!(jobs.jobs_attempted > 0);
        assert!(!jobs.has_pending_jobs);
        assert_eq!(jobs.stop_reason, JobPumpStopReason::QueueEmpty);
        assert_eq!(
            runtime.evaluate("globalThis.__acroliumFromAsyncSyncValueRejection"),
            Ok(ScriptValue::String("true|open,next,return".into()))
        );
    }

    #[test]
    fn runs_es2026_set_composition_methods_through_the_runtime_api() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const left = new Set([1, 2, 3]);
                    const right = new Set([3, 4]);
                    return [
                        [...left.union(right)].join(','),
                        [...left.intersection(right)].join(','),
                        [...left.difference(right)].join(','),
                        [...left.symmetricDifference(right)].join(','),
                        left.isSubsetOf(new Set([1, 2, 3, 4])),
                        left.isSupersetOf(new Set([1, 2])),
                        left.isDisjointFrom(new Set([4, 5])),
                    ].join('|');
                })()"#
            ),
            Ok(ScriptValue::String(
                "1,2,3,4|3|1,2|1,2,4|true|true|true".into()
            ))
        );

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                    const setLike = {
                        size: 4,
                        has(value) {
                            if (this !== setLike) throw new Error('incorrect has receiver');
                            return value === 2 || value === 3 || value === 4 || value === 5;
                        },
                        keys() {
                            if (this !== setLike) throw new Error('incorrect keys receiver');
                            return [3, 2, 4, 5][Symbol.iterator]();
                        },
                    };
                    const left = new Set([1, 2, 3]);
                    const list = value => [...value].join(',');
                    return [
                        list(left.union(setLike)),
                        list(left.intersection(setLike)),
                        list(left.difference(setLike)),
                        list(left.symmetricDifference(setLike)),
                        new Set([2, 3]).isSubsetOf(setLike),
                        left.isSubsetOf(setLike),
                        new Set([1, 2, 3, 4, 5]).isSupersetOf(setLike),
                        new Set([9]).isDisjointFrom(setLike),
                        new Set([1, 2, 3, 4, 5]).isDisjointFrom(setLike),
                    ].join('|');
                })()"#
            ),
            Ok(ScriptValue::String(
                "1,2,3,4,5|2,3|1|1,4,5|true|false|true|true|false".into()
            ))
        );
    }

    #[test]
    fn set_composition_methods_report_invalid_set_like_inputs() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        let cases = [
            (
                "new Set().union({ size: -1, has() {}, keys() { return [][Symbol.iterator](); } })",
                "RangeError",
            ),
            (
                "new Set().union({ size: NaN, has() {}, keys() { return [][Symbol.iterator](); } })",
                "TypeError",
            ),
            (
                "new Set().union({ size: Symbol(), has() {}, keys() { return [][Symbol.iterator](); } })",
                "TypeError",
            ),
            (
                "new Set().union({ size: 1, keys() { return [][Symbol.iterator](); } })",
                "TypeError",
            ),
            (
                "new Set().union({ size: 1, has() {}, keys: null })",
                "TypeError",
            ),
            (
                "new Set([1]).union({ size: 1, has() {}, keys() { throw new RangeError('keys failed'); } })",
                "RangeError",
            ),
        ];

        for (source, expected_name) in cases {
            assert_eq!(
                runtime.evaluate(source),
                Err(ScriptError::EvaluationFailed),
                "unexpected evaluation result for {source}"
            );
            assert_eq!(
                runtime
                    .last_exception_details()
                    .and_then(|details| details.name()),
                Some(expected_name),
                "unexpected exception for {source}"
            );
        }

        assert_eq!(
            runtime.evaluate(
                "new Set().union({ size: Infinity, has() {}, keys() { return [][Symbol.iterator](); } }).size"
            ),
            Ok(ScriptValue::Number(0.0))
        );
        assert_eq!(
            runtime.evaluate(
                "new Set().union({ size: -0.5, has() {}, keys() { return [][Symbol.iterator](); } }).size"
            ),
            Ok(ScriptValue::Number(0.0))
        );
    }

    #[test]
    fn dropping_runtime_releases_fixture_state() {
        let mut first = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        assert_eq!(
            first.evaluate("globalThis.fixtureState = 19"),
            Ok(ScriptValue::Number(19.0))
        );
        drop(first);

        let mut second =
            ScriptRuntime::new(ScriptLimits::default()).expect("second runtime starts");
        assert_eq!(
            second.evaluate("typeof fixtureState"),
            Ok(ScriptValue::String("undefined".into()))
        );
    }

    #[test]
    fn bound_document_supports_copied_reads_and_bounded_text_updates() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.status = document.getElementById('status'); [status.nodeType, status.nodeName, status.textContent].join('|')"
            ),
            Ok(ScriptValue::String("1|DIV|Ready".into()))
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('missing') === null"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const node = document.getElementById('status'); return node === document.getElementById('status') && node.firstChild === node.firstChild; })()"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('status').data"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('status')"),
            Err(ScriptError::UnsupportedResult)
        );

        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("status.firstChild.textContent = 'Working'; status.textContent"),
            Ok(ScriptValue::String("Working".into()))
        );
        let changed_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(changed_revision, revision + 1);
        assert_eq!(
            runtime.evaluate("status.firstChild.data = 'Working'; status.textContent"),
            Ok(ScriptValue::String("Working".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(changed_revision)
        );
    }

    #[test]
    fn text_content_aggregates_descendants_and_replaces_children_with_stable_detached_nodes() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.status = document.getElementById('status');
                  globalThis.root = status.parentNode;
                  globalThis.oldText = status.firstChild;
                  globalThis.nested = document.createElement('span');
                  globalThis.nestedText = document.createTextNode('nested');
                  nested.appendChild(nestedText);
                  status.appendChild(nested);
                  return root.nodeType === 9
                    && root.textContent === null
                    && status.textContent === 'Readynested';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  let conversions = 0;
                  globalThis.String = () => { throw new Error('replaceable String was used'); };
                  status.textContent = { toString() { conversions++; return 'Replacement'; } };
                  globalThis.newText = status.firstChild;
                  return conversions === 1
                    && status.textContent === 'Replacement'
                    && newText.nodeType === 3
                    && newText !== oldText
                    && oldText.parentNode === null
                    && oldText.data === 'Ready'
                    && nested.parentNode === null
                    && nested.firstChild === nestedText
                    && nestedText.parentNode === nested;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision + 3),
            "the replacement Text node is created, the old children are detached, then the new node is attached"
        );

        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate("status.textContent = ''; status.firstChild === null"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision + 1),
            "empty replacement detaches children without allocating a Text node"
        );
    }

    #[test]
    fn text_content_uses_nullable_dom_string_conversion_and_storage_limits() {
        let limits = ScriptLimits::new(
            16 * 1024 * 1024,
            256 * 1024,
            256 * 1024,
            64 * 1024,
            1_000_000,
        )
        .expect("limits are supported");
        let mut runtime = ScriptRuntime::new(limits).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.status = document.getElementById('status');
                  globalThis.text = status.firstChild;
                  globalThis.root = status.parentNode;
                  let conversions = 0;
                  root.textContent = { toString() { conversions++; return '\uD800'; } };
                  return root.textContent === null && conversions === 1;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(
            &mut runtime,
            "root.textContent = Symbol('text')",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(Object.getPrototypeOf(status))), 'textContent').get.call({})",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("globalThis.conversions = 0"),
            Ok(ScriptValue::Number(0.0))
        );
        assert_throws_named(
            &mut runtime,
            "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(Object.getPrototypeOf(status))), 'textContent').set.call({}, { toString() { conversions++; return 'ignored'; } })",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("conversions"),
            Ok(ScriptValue::Number(0.0))
        );
        assert_throws_named(
            &mut runtime,
            "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(Object.getPrototypeOf(status))), 'textContent').set.call({}, { toString() { conversions++; throw new Error('conversion should not run'); } })",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("conversions"),
            Ok(ScriptValue::Number(0.0))
        );
        assert_throws_named(
            &mut runtime,
            "status.textContent = '\\uD800'",
            "NotSupportedError",
        );
        assert_throws_named(
            &mut runtime,
            "text.textContent = '\\uD800'",
            "NotSupportedError",
        );
        assert_eq!(
            runtime
                .evaluate("root.textContent = 'x'.repeat(1048577); status.textContent === 'Ready'"),
            Ok(ScriptValue::Boolean(true)),
            "document textContent ignores writes after conversion, regardless of storage bounds"
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_throws_named(
            &mut runtime,
            "status.textContent = 'x'.repeat(1048577)",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("status.textContent === 'Ready' && text.data === 'Ready'"),
            Ok(ScriptValue::Boolean(true)),
            "oversized Element replacement leaves existing children intact"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision)
        );

        assert_eq!(
            runtime.evaluate(
                "status.textContent = null; status.textContent === '' && status.firstChild === null"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("text.textContent = undefined; text.textContent === ''"),
            Ok(ScriptValue::Boolean(true)),
            "Text textContent maps undefined to empty data"
        );
    }

    #[test]
    fn document_query_selector_matches_bounded_simple_compounds_in_tree_order() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('main.page'); const first = document.querySelector('button.action'); return main === document.getElementById('main') && first === document.getElementById('shared') && first === document.querySelector('#shared') && first === document.querySelector('.primary') && main === document.querySelector('*') && document.querySelector('article') === null; })()"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const first = document.querySelector('#shared'); const main = document.querySelector('.page'); first.className = 'inactive'; first.setAttribute('id', 'first'); const second = document.querySelector('BUTTON.action'); const added = document.createElement('span'); added.className = 'dynamic'; main.appendChild(added); return second === document.querySelector('#shared') && second === document.querySelector('button.action') && added === document.querySelector('span.dynamic') && document.querySelector('.primary') === null; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "queries see attribute changes and appended nodes immediately"
        );
        assert_throws_named(&mut runtime, "document.querySelector('')", "SyntaxError");
        assert_throws_named(&mut runtime, "document.querySelector('#')", "SyntaxError");
        assert_eq!(
            runtime.evaluate(
                "document.querySelector('button ~ span') === document.querySelector('span.dynamic')"
            ),
            Ok(ScriptValue::Boolean(true)),
            "general sibling queries include dynamically appended following elements"
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('.item'.repeat(33))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('a'.repeat(1025))",
            "RangeError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector(Symbol('selector'))",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("globalThis.oldQueryResult = document.querySelector('#shared'); true"),
            Ok(ScriptValue::Boolean(true))
        );
        runtime
            .bind_document(document_with_query_targets())
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate(
                "document.querySelector('#shared') === document.getElementById('shared')"
            ),
            Ok(ScriptValue::Boolean(true)),
            "query results share the generation's stable node wrapper"
        );
        assert_throws_named(&mut runtime, "oldQueryResult.nodeName", "TypeError");
    }

    #[test]
    fn element_query_selector_matches_only_current_descendants_in_tree_order() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        let scope_result = runtime.evaluate(
            "(() => { const main = document.querySelector('main'); const first = document.querySelector('#shared'); const nested = document.createElement('span'); nested.setAttribute('id', 'nested'); nested.className = 'hit'; const deep = document.createElement('em'); deep.className = 'hit'; first.appendChild(nested); nested.appendChild(deep); const text = document.createTextNode('text'); deep.appendChild(text); globalThis.queryRoot = main; globalThis.queryFirst = first; globalThis.queryNested = nested; globalThis.queryText = text; return main.querySelector('#main') === null && main.querySelector('button.action') === first && main.querySelector('.hit') === nested && first.querySelector('#shared') === null && first.querySelector('.page') === null && first.querySelector('em.hit') === deep && nested.querySelector('#nested') === null && first.querySelector('#nested') === nested && first.querySelector('#nested') === first.querySelector('#nested') && typeof text.querySelector === 'undefined'; })()",
        );
        assert_eq!(
            scope_result,
            Ok(ScriptValue::Boolean(true)),
            "element queries exclude the receiver, ancestors and sibling subtrees while observing descendants in preorder; exception: {:?}",
            runtime.last_exception_details()
        );
        assert_throws_named(
            &mut runtime,
            "Object.getPrototypeOf(queryFirst).querySelector.call(queryText, '*')",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate(
                "queryNested.className = 'changed'; queryNested.setAttribute('id', 'fresh'); const appended = document.createElement('strong'); appended.className = 'live'; queryFirst.appendChild(appended); queryFirst.querySelector('.changed') === queryNested && queryFirst.querySelector('#fresh') === queryNested && queryFirst.querySelector('.live') === appended && queryRoot.querySelector('#nested') === null"
            ),
            Ok(ScriptValue::Boolean(true)),
            "element queries observe current ID and class values"
        );
        assert_eq!(
            runtime.evaluate("queryFirst.querySelector('aside') === null"),
            Ok(ScriptValue::Boolean(true)),
            "element queries return null when no descendant matches"
        );
        assert_throws_named(&mut runtime, "queryFirst.querySelector('')", "SyntaxError");
        assert_eq!(
            runtime.evaluate("queryFirst.querySelector('button ~ span')"),
            Ok(ScriptValue::Null),
            "a scoped query accepts general sibling syntax without a matching descendant"
        );
        assert_throws_named(
            &mut runtime,
            "queryFirst.querySelector('.item'.repeat(33))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "queryFirst.querySelector('a'.repeat(1025))",
            "RangeError",
        );
        assert_throws_named(
            &mut runtime,
            "queryFirst.querySelector(Symbol('selector'))",
            "TypeError",
        );

        runtime
            .bind_document(document_with_query_targets())
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "queryRoot.querySelector('*')", "TypeError");
    }

    #[test]
    fn document_query_selector_all_returns_static_tree_ordered_node_lists() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "(() => { const buttons = document.querySelectorAll('button'); const first = document.getElementById('shared'); const second = buttons[1]; const all = document.querySelectorAll('*'); const iterated = Array.from(buttons); return buttons.length === 2 && buttons[0] === first && buttons.item(0) === first && buttons.item(1) === second && buttons.item(2) === null && buttons.item(-1) === null && buttons[2] === undefined && all.length === 3 && all[0] === document.querySelector('main') && all[1] === first && all[2] === second && iterated.length === 2 && iterated[0] === first && iterated[1] === second; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "document results are static NodeLists in element tree order"
        );
        assert_eq!(
            runtime.evaluate("document.querySelectorAll('article').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "an empty result is still a NodeList"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const list = document.querySelectorAll('button'); const first = list[0]; const descriptor = Object.getOwnPropertyDescriptor(list, '0'); list.expando = 'available'; return Object.isExtensible(list) && list.expando === 'available' && descriptor.writable === false && descriptor.enumerable === true && descriptor.configurable === true && Reflect.set(list, '0', null) === false && list[0] === first && Reflect.defineProperty(list, '0', { value: null }) === false && Reflect.deleteProperty(list, '0') === false && Reflect.preventExtensions(list) === false && Object.isExtensible(list); })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "NodeList snapshots allow expandos while preserving their indexed membership"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const snapshot = document.querySelectorAll('button'); const main = document.querySelector('main'); const first = snapshot[0]; const second = snapshot[1]; first.className = 'inactive'; main.removeChild(second); const added = document.createElement('button'); added.className = 'action'; main.appendChild(added); const current = document.querySelectorAll('button.action'); return snapshot.length === 2 && snapshot[0] === first && snapshot.item(1) === second && current.length === 1 && current[0] === added; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "querySelectorAll snapshots do not change after attribute or tree mutations"
        );
        assert_throws_named(&mut runtime, "document.querySelectorAll('')", "SyntaxError");
        assert_throws_named(
            &mut runtime,
            "Object.getPrototypeOf(document.querySelectorAll('button')).item.call({}, 0)",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("document.querySelectorAll('button ~ span').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "querySelectorAll accepts general sibling syntax without matches"
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelectorAll('.item'.repeat(33))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelectorAll('a'.repeat(1025))",
            "RangeError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelectorAll(Symbol('selector'))",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("globalThis.oldQueryList = document.querySelectorAll('button'); true"),
            Ok(ScriptValue::Boolean(true))
        );
        runtime
            .bind_document(document_with_query_targets())
            .expect("replacement document binds");
        assert_eq!(
            runtime
                .evaluate("oldQueryList.length === 2 && oldQueryList.item(0) === oldQueryList[0]"),
            Ok(ScriptValue::Boolean(true)),
            "a retained list preserves its static membership across document rebinding"
        );
        assert_throws_named(&mut runtime, "oldQueryList[0].nodeName", "TypeError");
    }

    #[test]
    fn document_query_selector_all_uses_indexed_webidl_iterable_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const list = document.querySelectorAll('button');
                  const prototype = Object.getPrototypeOf(list);
                  const keys = Array.from(list.keys());
                  const values = Array.from(list.values());
                  const entries = Array.from(list.entries());
                  const arrayIteratorPrototype = Object.getPrototypeOf(Array.prototype.values.call([]));
                  const thisArg = {};
                  let callbackCount = 0;
                  let callbackArgumentsMatch = true;
                  list.forEach(function(value, index, collection) {
                    callbackCount++;
                    callbackArgumentsMatch = callbackArgumentsMatch &&
                      value === list[index] && index === callbackCount - 1 &&
                      collection === list && this === thisArg;
                  }, thisArg);
                  const empty = document.querySelectorAll('article');
                  let emptyCallbackCount = 0;
                  empty.forEach(() => emptyCallbackCount++);
                  const iteratorDescriptor = Object.getOwnPropertyDescriptor(prototype, Symbol.iterator);
                  const methodsHaveWebIdlDescriptors = ['entries', 'forEach', 'keys', 'values']
                    .every(name => {
                      const descriptor = Object.getOwnPropertyDescriptor(prototype, name);
                      return descriptor.writable && descriptor.enumerable && descriptor.configurable;
                    });
                  const itemDescriptor = Object.getOwnPropertyDescriptor(prototype, 'item');
                  const lengthDescriptor = Object.getOwnPropertyDescriptor(prototype, 'length');
                  return prototype[Symbol.iterator] === prototype.values &&
                    prototype.values === Array.prototype.values &&
                    prototype.keys === Array.prototype.keys &&
                    prototype.entries === Array.prototype.entries &&
                    prototype.forEach === Array.prototype.forEach &&
                    iteratorDescriptor.value === prototype.values &&
                    iteratorDescriptor.writable && !iteratorDescriptor.enumerable && iteratorDescriptor.configurable &&
                    methodsHaveWebIdlDescriptors &&
                    itemDescriptor.writable && itemDescriptor.enumerable && itemDescriptor.configurable &&
                    typeof lengthDescriptor.get === 'function' && lengthDescriptor.set === undefined &&
                    lengthDescriptor.enumerable && lengthDescriptor.configurable &&
                    Object.isExtensible(prototype) &&
                    Object.getPrototypeOf(list.keys()) === arrayIteratorPrototype &&
                    Object.getPrototypeOf(list.values()) === arrayIteratorPrototype &&
                    Object.getPrototypeOf(list.entries()) === arrayIteratorPrototype &&
                    keys.length === 2 && keys[0] === 0 && keys[1] === 1 &&
                    values.length === 2 && values[0] === list[0] && values[1] === list[1] &&
                    entries.length === 2 && entries[0][0] === 0 && entries[0][1] === list[0] &&
                    entries[1][0] === 1 && entries[1][1] === list[1] &&
                    callbackCount === 2 && callbackArgumentsMatch &&
                    Array.from(empty.keys()).length === 0 && Array.from(empty.values()).length === 0 &&
                    Array.from(empty.entries()).length === 0 && emptyCallbackCount === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "NodeList exposes indexed iterable methods with Array behavior and Web IDL descriptors"
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelectorAll('article').forEach(null)",
            "TypeError",
        );
    }

    #[test]
    fn element_query_selector_all_matches_only_current_descendants() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('main'); const first = document.querySelector('#shared'); const second = document.querySelectorAll('button')[1]; const span = document.createElement('span'); span.className = 'hit'; const nested = document.createElement('em'); nested.className = 'hit'; first.appendChild(span); span.appendChild(nested); const descendants = main.querySelectorAll('*'); const matches = first.querySelectorAll('.hit'); const text = document.createTextNode('text'); return descendants.length === 4 && descendants[0] === first && descendants[1] === span && descendants[2] === nested && descendants[3] === second && matches.length === 2 && matches[0] === span && matches[1] === nested && first.querySelectorAll('button').length === 0 && main.querySelectorAll('main').length === 0 && text.querySelectorAll === undefined; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "element results exclude the receiver and contain only descendants in tree order"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const first = document.querySelector('#shared'); const matches = first.querySelectorAll('.hit'); const span = matches[0]; const nested = matches[1]; span.className = 'changed'; first.removeChild(span); return matches.length === 2 && matches[0] === span && matches.item(1) === nested && first.querySelectorAll('.hit').length === 0; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "an element result remains a static snapshot after descendant mutations"
        );
        assert_throws_named(
            &mut runtime,
            "Object.getPrototypeOf(document.querySelector('button')).querySelectorAll.call(document.createTextNode('x'), '*')",
            "TypeError",
        );
    }

    #[test]
    fn structural_child_pseudo_classes_share_live_scoped_dom_selector_semantics() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('#shared');
                  const second = document.querySelectorAll('button')[1];
                  const textBefore = document.createTextNode('between buttons');
                  main.insertBefore(textBefore, second);
                  const section = document.createElement('section');
                  const onlyChild = document.createElement('i');
                  section.appendChild(onlyChild);
                  main.appendChild(section);
                  const last = document.createElement('span');
                  main.appendChild(last);
                  main.appendChild(document.createTextNode('trailing text'));
                  const detached = document.createElement('aside');
                  const staticFirstChildren = document.querySelectorAll(':first-child');
                  const initial = [
                    ['document first match', document.querySelector('button:first-child') === first],
                    ['document last match ignores trailing text', document.querySelector('span:last-child') === last],
                    ['root is a sole child in the document tree', document.querySelector('main:first-child:last-child:only-child') === main],
                    ['document only-child order', document.querySelectorAll(':only-child').length === 2 && document.querySelectorAll(':only-child')[0] === main && document.querySelectorAll(':only-child')[1] === onlyChild],
                    ['element query excludes root and sees first child', main.querySelector('button:first-child') === first && main.querySelector('main:first-child') === null],
                    ['element queryAll preserves tree order and ignores text', main.querySelectorAll(':first-child').length === 2 && main.querySelectorAll(':first-child')[0] === first && main.querySelectorAll(':first-child')[1] === onlyChild],
                    ['mixed sibling types', first.matches('button:first-child') && !second.matches('button:first-child') && last.matches('span:last-child')],
                    ['adjacent composition', document.querySelector('button:first-child + button') === second],
                    ['general sibling composition', document.querySelector('button:first-child ~ button') === second],
                    ['matches and closest include their receiver', onlyChild.matches('i:only-child') && onlyChild.closest(':only-child') === onlyChild],
                    ['closest walks to a matching ancestor', last.closest('main:only-child') === main],
                    ['unattached element has no element siblings', detached.matches(':first-child:last-child:only-child') && detached.closest(':only-child') === detached],
                    ['static query list starts in tree order', staticFirstChildren.length === 3 && staticFirstChildren[0] === main && staticFirstChildren[1] === first && staticFirstChildren[2] === onlyChild]
                  ];
                  const insertedFirst = document.createElement('header');
                  main.insertBefore(insertedFirst, first);
                  const liveInsertion = insertedFirst.matches(':first-child') && !first.matches(':first-child') && document.querySelector('header:first-child') === insertedFirst && staticFirstChildren[1] === first;
                  main.removeChild(insertedFirst);
                  const insertedLast = document.createElement('strong');
                  main.appendChild(insertedLast);
                  const liveAppend = insertedLast.matches(':last-child') && !last.matches(':last-child') && document.querySelector('strong:last-child') === insertedLast;
                  main.removeChild(insertedLast);
                  return initial.every(([, ok]) => ok) && liveInsertion && liveAppend && last.matches(':last-child');
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "all six DOM selector methods count element siblings, include parentless elements, and observe live mutations; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":",
            "::first-child",
            ":first-child()",
            ":first-of-type()",
            ":last-childish",
            "button:first-child, :only-of-type()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':first-child'.repeat(86))",
            "RangeError",
        );
    }

    #[test]
    fn nth_child_selectors_match_bounded_an_plus_b_formulas_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const [first, second] = document.querySelectorAll('button');
                  main.insertBefore(document.createTextNode('interleaved'), second);
                  const third = document.createElement('span');
                  main.appendChild(third);
                  main.appendChild(document.createTextNode('between elements'));
                  const fourth = document.createElement('button');
                  main.appendChild(fourth);
                  const fifth = document.createElement('button');
                  main.appendChild(fifth);
                  const sixth = document.createElement('span');
                  main.appendChild(sixth);
                  const detached = document.createElement('aside');
                  const staticOddButtons = main.querySelectorAll('button:nth-child(odd)');
                  const initial = [
                    document.querySelector('span:nth-child(+3)') === third,
                    main.querySelectorAll('button:nth-child(even)').length === 2 &&
                      main.querySelectorAll('button:nth-child(even)')[0] === second &&
                      main.querySelectorAll('button:nth-child(even)')[1] === fourth,
                    main.querySelectorAll('button:nth-child(odd)').length === 2 &&
                      staticOddButtons[0] === first && staticOddButtons[1] === fifth,
                    main.querySelectorAll('button:nth-child(2n - 1)').length === 2,
                    main.querySelectorAll('button:nth-child(+3n-2)').length === 2,
                    main.querySelectorAll('button:nth-child(-n + 4)').length === 3,
                    main.querySelectorAll('button:nth-child(-2n+4)').length === 2,
                    main.querySelectorAll('button:nth-child(0n+5)').length === 1,
                    main.querySelectorAll('button:nth-child(0n)').length === 0,
                    main.querySelectorAll('button:nth-child(1):nth-child(2)').length === 0,
                    main.querySelectorAll('button:Nth-Child(ODD)').length === 2,
                    main.querySelector('main:nth-child(1) > button:nth-child(4)') === fourth,
                    main.querySelector('button:nth-child(1) + button:nth-child(2)') === second,
                    main.querySelector('button:nth-child(1) ~ button:nth-child(4)') === fourth,
                    main.querySelector('button + button, span:nth-child(3)') === second,
                    !main.querySelector('button:nth-child(3)') &&
                      !main.querySelector('button:nth-child(6)'),
                    fourth.matches('button:nth-child(4)') &&
                      second.matches('button:nth-child(-2n+4)') &&
                      !second.matches('button:nth-child(4)'),
                    third.matches('span:nth-child(-n + 3)') &&
                      !sixth.matches('span:nth-child(-n + 3)'),
                    fifth.closest('main:nth-child(1)') === main,
                    detached.matches(':nth-child(1)') &&
                      !detached.matches(':nth-child(2)'),
                    document.querySelectorAll(
                      'button:nth-child(odd), button:nth-child(2n - 1)'
                    ).length === 2
                  ];
                  const inserted = document.createElement('header');
                  main.insertBefore(inserted, first);
                  const liveInsert = first.matches('button:nth-child(2)') &&
                    second.matches('button:nth-child(3)') &&
                    main.querySelector('button:nth-child(2)') === first &&
                    staticOddButtons.length === 2 && staticOddButtons[0] === first;
                  main.removeChild(inserted);
                  const liveRemoval = first.matches('button:nth-child(1)') &&
                    second.matches('button:nth-child(2)') && fifth.matches('button:nth-child(5)');
                  return initial.every(Boolean) && liveInsert && liveRemoval;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "nth-child formulas match element positions and current tree mutations; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":nth-child",
            ":nth-child()",
            ":nth-child(n+-1)",
            ":nth-child(3 n)",
            ":nth-child(+ 2n)",
            ":nth-child(+ 2)",
            ":nth-child(1,2)",
            ":nth-child((2))",
            ":nth-child(n)tail",
            ":nth-child(1",
            ":nth-child(1))",
            ":nth-child(9223372036854775808)",
            ":nth-child(-9223372036854775809n)",
            ":nth-child(1n-9223372036854775809)",
            "button:nth-child(odd), :nth-child(1,2)",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':nth-child(1)'.repeat(80))",
            "RangeError",
        );
    }

    #[test]
    fn nth_last_child_selectors_match_bounded_an_plus_b_formulas_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const [first, second] = document.querySelectorAll('button');
                  main.insertBefore(document.createTextNode('interleaved'), second);
                  const third = document.createElement('span');
                  main.appendChild(third);
                  main.appendChild(document.createTextNode('between elements'));
                  const fourth = document.createElement('button');
                  main.appendChild(fourth);
                  const fifth = document.createElement('button');
                  main.appendChild(fifth);
                  const sixth = document.createElement('span');
                  main.appendChild(sixth);
                  const detached = document.createElement('aside');
                  const staticOddButtons = main.querySelectorAll('button:nth-last-child(odd)');
                  const initial = [
                    document.querySelector('span:nth-last-child(+1)') === sixth,
                    main.querySelector('button:nth-last-child(2)') === fifth,
                    main.querySelectorAll('button:nth-last-child(even)').length === 2 &&
                      main.querySelectorAll('button:nth-last-child(even)')[0] === first &&
                      main.querySelectorAll('button:nth-last-child(even)')[1] === fifth,
                    main.querySelectorAll('button:nth-last-child(odd)').length === 2 &&
                      staticOddButtons[0] === second && staticOddButtons[1] === fourth,
                    main.querySelectorAll('button:nth-last-child(2n - 1)').length === 2,
                    main.querySelectorAll('button:nth-last-child(+3n-2)').length === 0,
                    main.querySelectorAll('button:nth-last-child(-n + 3)').length === 2,
                    main.querySelectorAll('button:nth-last-child(-2n+4)').length === 1,
                    main.querySelectorAll('button:nth-last-child(0n+5)').length === 1 &&
                      main.querySelector('button:nth-last-child(0n+5)') === second,
                    main.querySelectorAll('button:nth-last-child(0n)').length === 0,
                    main.querySelectorAll('button:nth-last-child(1):nth-last-child(2)').length === 0,
                    main.querySelectorAll('button:Nth-Last-Child(ODD)').length === 2,
                    main.querySelector('main:nth-last-child(1) > button:nth-last-child(2)') === fifth,
                    main.querySelector('button:nth-last-child(3) + button:nth-last-child(2)') === fifth,
                    main.querySelector('button:nth-last-child(6) ~ span:nth-last-child(1)') === sixth,
                    main.querySelector('button:nth-last-child(6) ~ span:nth-last-child(1), span:nth-last-child(4)') === third,
                    !main.querySelector('button:nth-last-child(7)'),
                    fifth.matches('button:nth-last-child(2)') &&
                      second.matches('button:nth-last-child(-2n+5)') &&
                      !second.matches('button:nth-last-child(2)'),
                    third.matches('span:nth-last-child(0n + 4)') &&
                      !sixth.matches('span:nth-last-child(0n + 4)'),
                    fifth.closest('main:nth-last-child(1)') === main,
                    detached.matches(':nth-last-child(1)') &&
                      !detached.matches(':nth-last-child(2)'),
                    document.querySelectorAll(
                      'button:nth-last-child(odd), button:nth-last-child(2n - 1)'
                    ).length === 2
                  ];
                  const inserted = document.createElement('header');
                  main.insertBefore(inserted, sixth);
                  const liveInsert = first.matches('button:nth-last-child(7)') &&
                    second.matches('button:nth-last-child(6)') &&
                    main.querySelector('button:nth-last-child(7)') === first &&
                    main.querySelectorAll('button:nth-last-child(odd)').length === 2 &&
                    main.querySelectorAll('button:nth-last-child(odd)')[0] === first &&
                    staticOddButtons.length === 2 && staticOddButtons[0] === second;
                  main.removeChild(inserted);
                  const liveRemoval = first.matches('button:nth-last-child(6)') &&
                    second.matches('button:nth-last-child(5)') &&
                    sixth.matches('span:nth-last-child(1)');
                  return initial.every(Boolean) && liveInsert && liveRemoval;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "nth-last-child formulas match reverse element positions and current tree mutations; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":nth-last-child",
            ":nth-last-child()",
            ":nth-last-child(n+-1)",
            ":nth-last-child(3 n)",
            ":nth-last-child(+ 2n)",
            ":nth-last-child(+ 2)",
            ":nth-last-child(1,2)",
            ":nth-last-child((2))",
            ":nth-last-child(n)tail",
            ":nth-last-child(1",
            ":nth-last-child(1))",
            ":nth-last-child(9223372036854775808)",
            ":nth-last-child(-9223372036854775809n)",
            ":nth-last-child(1n-9223372036854775809)",
            "button:nth-last-child(odd), :nth-last-child(1,2)",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':nth-last-child(1)'.repeat(80))",
            "RangeError",
        );
    }

    #[test]
    fn nth_of_type_selectors_match_bounded_an_plus_b_formulas_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  main.textContent = '';
                  const first = document.createElement('P');
                  const other = document.createElement('span');
                  const second = document.createElement('p');
                  const third = document.createElement('P');
                  main.appendChild(first);
                  main.appendChild(document.createTextNode('interleaved'));
                  main.appendChild(other);
                  main.appendChild(second);
                  main.appendChild(third);
                  const oddSnapshot = main.querySelectorAll('p:nth-of-type(odd)');
                  const initial = [
                    document.querySelector('p:nth-of-type(2)') === second,
                    document.querySelectorAll('P:nth-of-type(odd)').length === 2 &&
                      document.querySelectorAll('p:nth-of-type(odd)')[0] === first &&
                      document.querySelectorAll('p:nth-of-type(odd)')[1] === third,
                    main.querySelectorAll(':nth-of-type(odd)').length === 3 &&
                      main.querySelectorAll(':nth-last-of-type(1)').length === 2,
                    main.querySelectorAll(':nth-last-of-type(1)')[0] === other &&
                      main.querySelectorAll(':nth-last-of-type(1)')[1] === third,
                    main.querySelectorAll(':nth-last-of-type(2)').length === 1 &&
                      main.querySelectorAll(':nth-last-of-type(2)')[0] === second,
                    main.querySelector('P:NTH-OF-TYPE(2)') === second,
                    main.querySelectorAll('p:nth-of-type(-2n + 3)').length === 2,
                    main.querySelectorAll('p:nth-of-type(0n)').length === 0,
                    main.querySelectorAll('p:nth-last-of-type(2)').length === 1 &&
                      main.querySelector('p:nth-last-of-type(2)') === second,
                    main.querySelectorAll('p:nth-last-of-type(-n + 2)').length === 2,
                    main.querySelector('p:nth-of-type(2) + p:nth-last-of-type(1)') === third,
                    main.querySelector('p:nth-of-type(1) ~ p:nth-last-of-type(1)') === third,
                    main.querySelectorAll(
                      'p:nth-of-type(1), p:nth-last-of-type(1), p:nth-of-type(1)'
                    ).length === 2,
                    document.querySelectorAll(
                      'p:nth-of-type(1), span:nth-of-type(1)'
                    ).length === 2,
                    second.matches('p:nth-of-type(2)') &&
                      second.matches('p:nth-last-of-type(2)') &&
                      !first.matches('p:nth-of-type(2)'),
                    third.closest('main > p:nth-of-type(3)') === third,
                    third.closest('main:nth-of-type(1)') === main,
                    oddSnapshot.length === 2 && oddSnapshot[0] === first && oddSnapshot[1] === third
                  ];
                  const detached = document.createElement('aside');
                  const detachedMatches = detached.matches(':nth-of-type(1)') &&
                    detached.matches(':nth-last-of-type(1)') &&
                    !detached.matches(':nth-of-type(2)') &&
                    detached.closest('aside:nth-last-of-type(1)') === detached;
                  const inserted = document.createElement('p');
                  main.insertBefore(inserted, second);
                  const liveInsertion = second.matches('p:nth-of-type(3)') &&
                    third.matches('p:nth-of-type(4)') &&
                    third.matches('p:nth-last-of-type(1)') &&
                    oddSnapshot.length === 2 && oddSnapshot[1] === third;
                  main.removeChild(inserted);
                  const liveRemoval = second.matches('p:nth-of-type(2)') &&
                    third.matches('p:nth-of-type(3)') &&
                    second.matches('p:nth-last-of-type(2)');
                  return initial.every(Boolean) && detachedMatches && liveInsertion && liveRemoval;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "same-type ordinal selectors match across DOM methods and current tree mutations; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":nth-of-type",
            ":nth-of-type()",
            ":nth-of-type(n+-1)",
            ":nth-of-type(3 n)",
            ":nth-of-type(+ 2n)",
            ":nth-of-type(1,2)",
            ":nth-of-type((2))",
            ":nth-last-of-type(n)tail",
            ":nth-last-of-type(1",
            ":nth-last-of-type(1))",
            ":nth-last-of-type(-9223372036854775809n)",
            ":nth-last-of-type(1n-9223372036854775809)",
            "p:nth-of-type(odd), :nth-last-of-type(1,2)",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':nth-of-type(1)'.repeat(80))",
            "RangeError",
        );
    }

    #[test]
    fn first_last_and_only_of_type_match_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  main.textContent = '';
                  const first = document.createElement('P');
                  const onlySpan = document.createElement('span');
                  const last = document.createElement('p');
                  const onlyEm = document.createElement('em');
                  main.appendChild(first);
                  main.appendChild(document.createTextNode('interleaved'));
                  main.appendChild(onlySpan);
                  main.appendChild(last);
                  main.appendChild(onlyEm);

                  const firstTypes = main.querySelectorAll(':first-of-type');
                  const initial = [
                    document.querySelector('p:first-of-type') === first,
                    document.querySelectorAll('p:first-of-type').length === 1 &&
                      document.querySelectorAll('p:first-of-type')[0] === first,
                    main.querySelector('p:last-of-type') === last,
                    main.querySelectorAll(':last-of-type').length === 3 &&
                      main.querySelectorAll(':last-of-type')[0] === onlySpan &&
                      main.querySelectorAll(':last-of-type')[1] === last &&
                      main.querySelectorAll(':last-of-type')[2] === onlyEm,
                    main.querySelectorAll(':only-of-type').length === 2 &&
                      main.querySelectorAll(':only-of-type')[0] === onlySpan &&
                      main.querySelectorAll(':only-of-type')[1] === onlyEm,
                    first.matches('p:first-of-type') && last.matches('P:last-of-type'),
                    last.closest('main > p:last-of-type') === last,
                    document.querySelector('p:first-of-type + span:last-of-type') === onlySpan,
                    document.querySelectorAll(
                      'p:first-of-type, p:only-of-type, p:first-of-type'
                    ).length === 1,
                    main.matches('main:only-of-type'),
                    main.closest('main:only-of-type') === main,
                    firstTypes.length === 3 && firstTypes[0] === first &&
                      firstTypes[1] === onlySpan && firstTypes[2] === onlyEm
                  ];

                  const detached = document.createElement('aside');
                  const uniform = document.createElement('section');
                  const firstButton = document.createElement('button');
                  const middleButton = document.createElement('button');
                  const lastButton = document.createElement('button');
                  uniform.appendChild(firstButton);
                  uniform.appendChild(middleButton);
                  uniform.appendChild(lastButton);
                  const detachedMatch = detached.matches(
                    ':first-of-type:last-of-type:only-of-type'
                  ) && detached.closest('aside:only-of-type') === detached &&
                    uniform.querySelectorAll(':last-of-type').length === 1 &&
                    uniform.querySelector(':last-of-type') === lastButton;
                  const inserted = document.createElement('p');
                  main.insertBefore(inserted, first);
                  const liveInsertion = inserted.matches('p:first-of-type') &&
                    !first.matches('p:first-of-type') &&
                    document.querySelector('p:first-of-type') === inserted &&
                    firstTypes.length === 3 && firstTypes[0] === first;
                  main.removeChild(inserted);
                  const liveRemoval = first.matches('p:first-of-type') &&
                    last.matches('p:last-of-type');
                  const extraSpan = document.createElement('SPAN');
                  main.appendChild(extraSpan);
                  const liveAppend = onlySpan.matches('span:first-of-type') &&
                    extraSpan.matches('span:last-of-type') &&
                    main.querySelectorAll('span:only-of-type').length === 0;
                  main.removeChild(extraSpan);
                  return initial.every(Boolean) && detachedMatch && liveInsertion &&
                    liveRemoval && liveAppend;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "same-type boundary pseudo-classes match across DOM methods and live mutations; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":first-of-type()",
            ":last-of-type()",
            ":only-of-type()",
            "p:first-of-type, :only-of-type()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
    }

    #[test]
    fn language_selectors_match_inherited_html_lang_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const [first, second] = main.querySelectorAll('button');
                  const initial =
                    document.querySelector('button:LaNg( en )') === first &&
                    document.querySelectorAll('button:lang(en)').length === 1 &&
                    document.querySelector('button:lang(en-US)') === first &&
                    document.querySelector('button:lang(e)') === null &&
                    document.querySelector('button:lang(en-U)') === null &&
                    document.querySelector('button:lang(fr)') === null &&
                    first.matches('button:lang(EN-us)') &&
                    first.closest('main > button:lang(en)') === first &&
                    !main.matches(':lang(en)');

                  main.setAttribute('LANG', 'fr-CA');
                  const inherited =
                    document.querySelector('button:lang(fr)') === second &&
                    main.matches(':lang(fr-CA)') &&
                    second.matches('main:lang(fr) > button:lang(FR)') &&
                    second.closest('main[lang]:lang(fr)') === main;
                  const snapshot = document.querySelectorAll(
                    'button:lang(fr), button:lang(en), button:lang(fr)'
                  );
                  const orderedAndDeduplicated = snapshot.length === 2 &&
                    snapshot[0] === first && snapshot[1] === second;
                  const scoped = main.querySelector('button:lang(fr)') === second &&
                    main.querySelectorAll('button:lang(fr)').length === 1;

                  main.setAttribute('lang', '');
                  const emptyOverride = !second.matches(':lang(fr)') &&
                    !second.matches(':lang(en)') && first.matches(':lang(en)');
                  main.removeAttribute('lang');
                  main.setAttribute('xml:lang', 'en');
                  first.removeAttribute('lang');
                  const noHtmlLanguage = !first.matches(':lang(en)') &&
                    !second.matches(':lang(en)');

                  first.setAttribute('lang', 'fr');
                  main.setAttribute('lang', '日本語-JP');
                  const unicodeBoundary = second.matches(':lang(日本語)') &&
                    document.querySelector('button:lang(日本語)') === second;
                  first.setAttribute('LANG', 'de');
                  const liveMutation = first.matches(':lang(DE)') &&
                    !first.matches(':lang(fr)') && snapshot.length === 2 &&
                    snapshot[0] === first && snapshot[1] === second;
                  return initial && inherited && orderedAndDeduplicated && scoped &&
                    emptyOverride && noHtmlLanguage && unicodeBoundary && liveMutation;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":lang inherits the nearest HTML lang attribute across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":lang",
            ":lang()",
            ":lang('en')",
            r#":lang("en")"#,
            ":lang(2en)",
            ":lang(-)",
            ":lang(--en)",
            ":lang(en US)",
            ":lang(en,fr)",
            r":lang(en\-US)",
            ":lang(\u{0080})",
            ":lang(en)tail",
            "button:lang(en), :lang()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':lang(a)'.repeat(129))",
            "RangeError",
        );
    }

    #[test]
    fn checked_selectors_follow_live_input_and_single_select_state_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const form = document.createElement('form');
                  const checkbox = document.createElement('input');
                  checkbox.setAttribute('type', 'checkbox');
                  checkbox.setAttribute('checked', '');
                  const textInput = document.createElement('input');
                  textInput.setAttribute('type', 'text');
                  textInput.setAttribute('checked', '');
                  const firstRadio = document.createElement('input');
                  firstRadio.setAttribute('type', 'radio');
                  firstRadio.setAttribute('name', 'choice');
                  firstRadio.setAttribute('checked', '');
                  const secondRadio = document.createElement('input');
                  secondRadio.setAttribute('type', 'radio');
                  secondRadio.setAttribute('name', 'choice');
                  const select = document.createElement('select');
                  const firstOption = document.createElement('option');
                  const secondOption = document.createElement('option');
                  firstOption.textContent = 'First';
                  secondOption.textContent = 'Second';
                  select.appendChild(firstOption);
                  select.appendChild(secondOption);
                  form.appendChild(checkbox);
                  form.appendChild(textInput);
                  form.appendChild(firstRadio);
                  form.appendChild(secondRadio);
                  form.appendChild(select);
                  main.appendChild(form);

                  const initial = checkbox.matches(':CHECKED') &&
                    document.querySelector('input:checked') === checkbox &&
                    document.querySelectorAll('input:checked').length === 2 &&
                    main.querySelector('input:checked') === checkbox &&
                    main.querySelectorAll('input:checked').length === 2 &&
                    firstRadio.closest('form > input:checked') === firstRadio &&
                    secondRadio.matches(':checked') === false &&
                    firstOption.matches(':checked') && !secondOption.matches(':checked') &&
                    firstOption.closest('select > option:checked') === firstOption &&
                    !textInput.matches(':checked') &&
                    !document.querySelector('button').matches(':checked');
                  const snapshot = document.querySelectorAll(':checked');
                  const initialSnapshot = snapshot.length === 3 &&
                    snapshot[0] === checkbox && snapshot[1] === firstRadio &&
                    snapshot[2] === firstOption;

                  checkbox.checked = false;
                  secondRadio.checked = true;
                  secondOption.selected = true;
                  const live = !checkbox.matches(':checked') &&
                    !firstRadio.matches(':checked') && secondRadio.matches(':checked') &&
                    secondRadio.closest('form > input:checked') === secondRadio &&
                    !firstOption.matches(':checked') && secondOption.matches(':checked') &&
                    document.querySelectorAll('input:checked').length === 1 &&
                    document.querySelectorAll(':checked').length === 2 &&
                    snapshot.length === 3 && snapshot[0] === checkbox &&
                    snapshot[1] === firstRadio && snapshot[2] === firstOption;

                  form.reset();
                  const reset = checkbox.matches(':checked') &&
                    firstRadio.matches(':checked') && !secondRadio.matches(':checked');
                  return initial && initialSnapshot && live && reset;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":checked reads live supported input and single-select state across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [":checked()", ":checked(value)", "input:checked, :checked()"] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':checked'.repeat(129))",
            "RangeError",
        );
    }

    #[test]
    fn indeterminate_selectors_follow_checkbox_radio_and_progress_state_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const form = document.createElement('form');
                  const makeInput = (type, id, checked = false) => {
                    const input = document.createElement('input');
                    input.setAttribute('type', type);
                    input.setAttribute('id', id);
                    if (type === 'radio') input.setAttribute('name', 'choice');
                    if (checked) input.setAttribute('checked', '');
                    return input;
                  };
                  const checkbox = makeInput('checkbox', 'indeterminate-checkbox', true);
                  checkbox.indeterminate = true;
                  const firstRadio = makeInput('radio', 'first-radio');
                  const secondRadio = makeInput('radio', 'second-radio');
                  const textInput = makeInput('text', 'plain-text');
                  textInput.indeterminate = true;
                  const progress = document.createElement('progress');
                  const determinateProgress = document.createElement('progress');
                  determinateProgress.setAttribute('value', '');
                  form.appendChild(checkbox);
                  form.appendChild(firstRadio);
                  form.appendChild(secondRadio);
                  form.appendChild(textInput);
                  form.appendChild(progress);
                  form.appendChild(determinateProgress);
                  main.appendChild(form);

                  const initialSnapshot = document.querySelectorAll(':INDETERMINATE');
                  const initial =
                    document.querySelector(':indeterminate') === checkbox &&
                    document.querySelectorAll('input:indeterminate').length === 3 &&
                    initialSnapshot.length === 4 && initialSnapshot[0] === checkbox &&
                    initialSnapshot[1] === firstRadio && initialSnapshot[2] === secondRadio &&
                    initialSnapshot[3] === progress &&
                    main.querySelector(':indeterminate') === checkbox &&
                    main.querySelectorAll(':indeterminate').length === 4 &&
                    checkbox.matches(':indeterminate') &&
                    checkbox.matches(':not(:checked):indeterminate') &&
                    !checkbox.matches(':checked:indeterminate') &&
                    !checkbox.matches(':checked') &&
                    firstRadio.matches(':indeterminate') &&
                    firstRadio.closest('form > input:indeterminate') === firstRadio &&
                    secondRadio.matches(':indeterminate') &&
                    !textInput.matches(':indeterminate') &&
                    progress.matches(':indeterminate') &&
                    !determinateProgress.matches(':indeterminate') &&
                    document.querySelectorAll('input:not(:indeterminate)').length === 1;

                  secondRadio.checked = true;
                  checkbox.indeterminate = false;
                  progress.setAttribute('value', '0');
                  const live = checkbox.matches(':checked') &&
                    !checkbox.matches(':indeterminate') &&
                    secondRadio.matches(':checked') &&
                    !firstRadio.matches(':indeterminate') &&
                    !secondRadio.matches(':indeterminate') &&
                    !progress.matches(':indeterminate') &&
                    document.querySelector(':indeterminate') === null &&
                    document.querySelectorAll(':indeterminate').length === 0 &&
                    main.querySelectorAll('input:not(:indeterminate)').length === 4 &&
                    initialSnapshot.length === 4 && initialSnapshot[0] === checkbox &&
                    initialSnapshot[1] === firstRadio && initialSnapshot[2] === secondRadio &&
                    initialSnapshot[3] === progress;

                  secondRadio.checked = false;
                  progress.removeAttribute('value');
                  return initial && live && secondRadio.matches(':indeterminate') &&
                    firstRadio.matches(':indeterminate') && progress.matches(':indeterminate') &&
                    document.querySelectorAll(':indeterminate').length === 3;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":indeterminate follows live checkbox, radio-group and progress state across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":indeterminate()",
            ":indeterminate-state",
            "input, :indeterminate()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':indeterminate'.repeat(129))",
            "RangeError",
        );
    }

    #[test]
    fn enabled_disabled_selectors_follow_live_html_control_state_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const make = (tag, id, disabled = false) => {
                    const element = document.createElement(tag);
                    if (id) element.setAttribute('id', id);
                    if (disabled) element.setAttribute('disabled', 'false');
                    return element;
                  };

                  const outer = make('fieldset', 'outer-disabled-fieldset', true);
                  outer.appendChild(document.createElement('span'));
                  const firstLegend = make('legend', 'first-legend');
                  const legendInput = make('input', 'legend-input');
                  firstLegend.appendChild(legendInput);
                  const legendFieldset = make('fieldset', 'legend-fieldset');
                  const legendFieldsetInput = make('input', 'legend-fieldset-input');
                  legendFieldset.appendChild(legendFieldsetInput);
                  firstLegend.appendChild(legendFieldset);
                  outer.appendChild(firstLegend);

                  const outerButton = make('button', 'outer-disabled-button');
                  outer.appendChild(outerButton);
                  const secondLegend = make('legend', 'second-legend');
                  const secondLegendInput = make('input', 'second-legend-input');
                  secondLegend.appendChild(secondLegendInput);
                  outer.appendChild(secondLegend);

                  const nestedFieldset = make('fieldset', 'nested-inherited-fieldset');
                  const nestedLegend = make('legend', 'nested-first-legend');
                  const nestedLegendInput = make('input', 'nested-legend-input');
                  nestedLegend.appendChild(nestedLegendInput);
                  nestedFieldset.appendChild(nestedLegend);
                  const nestedInput = make('input', 'nested-disabled-input');
                  nestedFieldset.appendChild(nestedInput);
                  outer.appendChild(nestedFieldset);
                  main.appendChild(outer);

                  const directButton = make('button', 'direct-disabled-button', true);
                  const hiddenButton = make('button', 'hidden-enabled-button');
                  hiddenButton.setAttribute('style', 'display:none; visibility:hidden');
                  const enabledTextarea = make('textarea', 'enabled-textarea');
                  const disabledTextarea = make('textarea', 'disabled-textarea', true);
                  const nonControl = make('div', 'disabled-non-control', true);
                  main.appendChild(directButton);
                  main.appendChild(hiddenButton);
                  main.appendChild(enabledTextarea);
                  main.appendChild(disabledTextarea);
                  main.appendChild(nonControl);

                  const disabledMultiple = make('select', 'disabled-multiple-select', true);
                  disabledMultiple.setAttribute('multiple', '');
                  const multipleGroup = make('optgroup', 'multiple-select-group');
                  const multipleOption = make('option', 'multiple-select-option');
                  multipleGroup.appendChild(multipleOption);
                  disabledMultiple.appendChild(multipleGroup);
                  main.appendChild(disabledMultiple);

                  const enabledSelect = make('select', 'enabled-select');
                  const disabledGroup = make('optgroup', 'direct-disabled-group', true);
                  const groupOption = make('option', 'group-disabled-option');
                  disabledGroup.appendChild(groupOption);
                  enabledSelect.appendChild(disabledGroup);
                  const directOption = make('option', 'direct-disabled-option', true);
                  enabledSelect.appendChild(directOption);
                  main.appendChild(enabledSelect);

                  const malformedDisabledSelect = make('select', 'malformed-disabled-select', true);
                  const malformedEnabledSelect = make('select', 'malformed-enabled-select');
                  const malformedSelectOption = make('option', 'malformed-select-option');
                  malformedEnabledSelect.appendChild(malformedSelectOption);
                  malformedDisabledSelect.appendChild(malformedEnabledSelect);
                  main.appendChild(malformedDisabledSelect);
                  const malformedDisabledGroup = make('optgroup', 'malformed-disabled-group', true);
                  const malformedEnabledGroup = make('optgroup', 'malformed-enabled-group');
                  const malformedGroupOption = make('option', 'malformed-group-option');
                  malformedEnabledGroup.appendChild(malformedGroupOption);
                  malformedDisabledGroup.appendChild(malformedEnabledGroup);
                  enabledSelect.appendChild(malformedDisabledGroup);

                  const initialSnapshot = main.querySelectorAll('button:disabled, input:disabled');
                  const disabledOptions = document.querySelectorAll('option:disabled');
                  const initial =
                    document.querySelector('fieldset:disabled') === outer &&
                    document.querySelectorAll('#outer-disabled-fieldset:disabled').length === 1 &&
                    main.querySelector('fieldset#outer-disabled-fieldset:disabled') === outer &&
                    main.querySelectorAll('button:disabled').length === 2 &&
                    legendInput.matches('input:enabled') &&
                    legendFieldset.matches('fieldset:enabled') &&
                    legendFieldsetInput.matches('input:enabled') &&
                    nestedFieldset.matches('fieldset:disabled') &&
                    nestedInput.closest('fieldset:disabled') === nestedFieldset &&
                    secondLegendInput.matches('input:disabled') &&
                    outerButton.matches('button:disabled') &&
                    outerButton.closest('fieldset:disabled') === outer &&
                    directButton.disabled && directButton.matches(':disabled') &&
                    hiddenButton.matches(':enabled') && !nonControl.matches(':enabled') &&
                    !nonControl.matches(':disabled') &&
                    enabledTextarea.matches('textarea:enabled') &&
                    disabledTextarea.matches('textarea:disabled') &&
                    disabledMultiple.matches('select:disabled') &&
                    multipleGroup.matches('optgroup:disabled') &&
                    multipleOption.matches('option:disabled') && !multipleOption.disabled &&
                    enabledSelect.matches('select:enabled') &&
                    disabledGroup.matches('optgroup:disabled') &&
                    groupOption.matches('option:disabled') &&
                    directOption.matches('option:disabled') &&
                    malformedDisabledSelect.matches('select:disabled') &&
                    malformedEnabledSelect.matches('select:enabled') &&
                    malformedSelectOption.matches('option:enabled') &&
                    malformedDisabledGroup.matches('optgroup:disabled') &&
                    malformedEnabledGroup.matches('optgroup:enabled') &&
                    malformedGroupOption.matches('option:enabled') &&
                    main.querySelector('fieldset:disabled > button:disabled') === outerButton &&
                    main.querySelectorAll('button:disabled, input:disabled').length === 5 &&
                    initialSnapshot.length === 5 && initialSnapshot[0] === outerButton &&
                    disabledOptions.length === 3;

                  outer.removeAttribute('disabled');
                  directButton.removeAttribute('DISABLED');
                  disabledMultiple.removeAttribute('disabled');
                  const live =
                    outer.matches('fieldset:enabled') &&
                    nestedFieldset.matches('fieldset:enabled') &&
                    outerButton.matches('button:enabled') &&
                    secondLegendInput.matches('input:enabled') &&
                    nestedInput.matches('input:enabled') &&
                    directButton.matches('button:enabled') &&
                    disabledMultiple.matches('select:enabled') &&
                    multipleGroup.matches('optgroup:enabled') &&
                    multipleOption.matches('option:enabled') &&
                    groupOption.matches('option:disabled') &&
                    directOption.matches('option:disabled') &&
                    initialSnapshot.length === 5 && initialSnapshot[0] === outerButton &&
                    disabledOptions.length === 3 && disabledOptions[0] === multipleOption;
                  return initial && live;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":enabled and :disabled follow live HTML control state and fieldset/select inheritance across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":enabled()",
            ":disabled(value)",
            "button:disabled, :enabled()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':disabled'.repeat(129))",
            "RangeError",
        );
    }

    #[test]
    fn required_optional_selectors_follow_html_attribute_applicability_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const form = document.createElement('form');
                  main.appendChild(form);
                  const makeInput = (id, type, required) => {
                    const input = document.createElement('input');
                    input.setAttribute('id', id);
                    if (type !== null) input.setAttribute('TYPE', type);
                    if (required) input.setAttribute('REQUIRED', 'false');
                    form.appendChild(input);
                    return input;
                  };
                  const supportedTypes = [
                    'text', 'search', 'tel', 'url', 'EMAIL', 'password', 'date',
                    'month', 'week', 'time', 'datetime-local', 'number', 'checkbox',
                    'radio', 'file'
                  ];
                  const requiredTypedInputs = supportedTypes.map((type, index) =>
                    makeInput(`required-type-${index}`, type, true));
                  const excludedInputs = [
                    'hidden', 'range', 'color', 'submit', 'image', 'reset', 'button'
                  ].map((type, index) => makeInput(`excluded-type-${index}`, type, true));
                  const requiredDefaultInputs = [
                    makeInput('required-missing-type', null, true),
                    makeInput('required-empty-type', '', true),
                    makeInput('required-invalid-type', 'not-a-type', true)
                  ];
                  const optionalDefaultInputs = [
                    makeInput('optional-missing-type', null, false),
                    makeInput('optional-empty-type', '', false),
                    makeInput('optional-invalid-type', 'not-a-type', false)
                  ];
                  const optionalEmail = makeInput('optional-email', 'email', false);
                  const requiredSelect = document.createElement('select');
                  requiredSelect.setAttribute('required', '');
                  const optionalSelect = document.createElement('select');
                  const requiredTextarea = document.createElement('textarea');
                  requiredTextarea.setAttribute('required', '');
                  const optionalTextarea = document.createElement('textarea');
                  form.appendChild(requiredSelect);
                  form.appendChild(optionalSelect);
                  form.appendChild(requiredTextarea);
                  form.appendChild(optionalTextarea);
                  const requiredDiv = document.createElement('div');
                  requiredDiv.setAttribute('required', '');
                  const requiredButton = document.createElement('button');
                  requiredButton.setAttribute('required', '');
                  form.appendChild(requiredDiv);
                  form.appendChild(requiredButton);

                  const inputSnapshot = document.querySelectorAll('input:required');
                  const allRequiredSnapshot = document.querySelectorAll(':required');
                  const initial =
                    requiredTypedInputs.length === 15 &&
                    requiredTypedInputs.every(input => input.matches(':required') &&
                      !input.matches(':optional')) &&
                    excludedInputs.every(input => !input.matches(':required') &&
                      !input.matches(':optional')) &&
                    requiredDefaultInputs.every(input => input.matches(':required')) &&
                    optionalDefaultInputs.every(input => input.matches(':optional')) &&
                    optionalEmail.matches('input:optional') &&
                    requiredSelect.matches(':required') && optionalSelect.matches(':optional') &&
                    requiredTextarea.matches(':required') && optionalTextarea.matches(':optional') &&
                    !requiredDiv.matches(':required') && !requiredDiv.matches(':optional') &&
                    !requiredButton.matches(':required') && !requiredButton.matches(':optional') &&
                    document.querySelector('input:required') === requiredTypedInputs[0] &&
                    document.querySelector('input:optional') === optionalDefaultInputs[0] &&
                    main.querySelector('input:required') === requiredTypedInputs[0] &&
                    main.querySelectorAll('input:required').length === 18 &&
                    document.querySelectorAll('input:optional').length === 4 &&
                    main.querySelectorAll('form > input:required').length === 18 &&
                    main.querySelectorAll('form > input:optional').length === 4 &&
                    document.querySelectorAll(
                      'input:required, select:required, textarea:required'
                    ).length === 20 &&
                    document.querySelectorAll('input:required, input:required').length === 18 &&
                    document.querySelectorAll('input:required:optional').length === 0 &&
                    requiredTypedInputs[0].matches('input:REQUIRED') &&
                    requiredTypedInputs[0].closest('form > input:required') ===
                      requiredTypedInputs[0] &&
                    inputSnapshot.length === 18 && allRequiredSnapshot.length === 20;

                  const mutable = requiredTypedInputs[1];
                  mutable.removeAttribute('required');
                  const removal = mutable.matches(':optional') && !mutable.matches(':required');
                  mutable.setAttribute('required', '');
                  const addition = mutable.matches(':required') && !mutable.matches(':optional');
                  mutable.setAttribute('type', 'hidden');
                  const excludedTypeMutation = !mutable.matches(':required') &&
                    !mutable.matches(':optional');
                  mutable.setAttribute('type', 'invalid-type');
                  const invalidTypeMutation = mutable.matches(':required');
                  mutable.removeAttribute('required');
                  const optionalInvalidTypeMutation = mutable.matches(':optional');
                  mutable.setAttribute('required', 'true');
                  mutable.setAttribute('type', 'BUTTON');
                  const excludedUppercaseTypeMutation = !mutable.matches(':required') &&
                    !mutable.matches(':optional');
                  mutable.setAttribute('type', 'text');
                  const restoredTypeMutation = mutable.matches(':required');
                  return initial && removal && addition && excludedTypeMutation &&
                    invalidTypeMutation && optionalInvalidTypeMutation &&
                    excludedUppercaseTypeMutation && restoredTypeMutation &&
                    inputSnapshot.length === 18 && inputSnapshot[1] === mutable &&
                    allRequiredSnapshot.length === 20 &&
                    allRequiredSnapshot[1] === mutable;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":required and :optional follow live HTML required-attribute applicability across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":required()",
            ":optional(value)",
            "input:required, :optional()",
            ":requireding",
            "::required",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':required'.repeat(114))",
            "RangeError",
        );
    }

    #[test]
    fn read_only_mutability_selectors_follow_live_html_control_state_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const form = document.createElement('form');
                  main.appendChild(form);
                  const input = (id, type, readOnly = false) => {
                    const element = document.createElement('input');
                    element.setAttribute('id', id);
                    if (type !== null) element.setAttribute('type', type);
                    if (readOnly) element.setAttribute('READONLY', 'false');
                    form.appendChild(element);
                    return element;
                  };
                  const writable = input('writable', 'TEXT');
                  const missingType = input('missing-type', null);
                  const emptyType = input('empty-type', '');
                  const invalidType = input('invalid-type', 'not-a-type');
                  const readonlyInput = input('readonly-input', 'text', true);
                  const disabledInput = input('disabled-input', 'text');
                  disabledInput.setAttribute('disabled', '');
                  const unsupportedInput = input('unsupported-input', 'search');
                  const textarea = document.createElement('textarea');
                  textarea.setAttribute('id', 'writable-textarea');
                  form.appendChild(textarea);
                  const readonlyTextarea = document.createElement('textarea');
                  readonlyTextarea.setAttribute('id', 'readonly-textarea');
                  readonlyTextarea.setAttribute('readonly', '');
                  form.appendChild(readonlyTextarea);
                  const disabledTextarea = document.createElement('textarea');
                  disabledTextarea.setAttribute('id', 'disabled-textarea');
                  disabledTextarea.setAttribute('disabled', '');
                  form.appendChild(disabledTextarea);

                  const fieldset = document.createElement('fieldset');
                  fieldset.setAttribute('disabled', '');
                  const legend = document.createElement('legend');
                  const nested = document.createElement('span');
                  const legendInput = document.createElement('input');
                  legendInput.setAttribute('id', 'legend-input');
                  nested.appendChild(legendInput);
                  legend.appendChild(nested);
                  fieldset.appendChild(legend);
                  const fieldsetInput = document.createElement('input');
                  fieldsetInput.setAttribute('id', 'fieldset-input');
                  fieldset.appendChild(fieldsetInput);
                  form.appendChild(fieldset);

                  const snapshot = document.querySelectorAll(':read-write');
                  const initial =
                    document.querySelector('input:read-write') === writable &&
                    document.querySelectorAll('input:read-write').length === 5 &&
                    main.querySelector('textarea:read-write') === textarea &&
                    main.querySelectorAll('input:read-write, textarea:read-write').length === 6 &&
                    writable.matches(':READ-WRITE') && main.matches(':read-only') &&
                    !readonlyInput.matches(':read-write') &&
                    readonlyInput.matches(':read-only') && disabledInput.matches(':read-only') &&
                    disabledTextarea.matches(':read-only') &&
                    unsupportedInput.matches(':read-only') &&
                    textarea.matches(':read-write') && readonlyTextarea.matches(':read-only') &&
                    legendInput.matches(':read-write') && fieldsetInput.matches(':read-only') &&
                    fieldsetInput.closest(':read-only') === fieldsetInput &&
                    readonlyInput.matches('input:not(:read-write)') &&
                    writable.matches(':not(:read-only)') &&
                    document.querySelectorAll(':read-only').length > 0;

                  writable.setAttribute('readonly', 'false');
                  const readonlyMutation = writable.matches(':read-only') &&
                    !writable.matches(':read-write');
                  writable.removeAttribute('readonly');
                  const restored = writable.matches(':read-write');
                  unsupportedInput.setAttribute('type', 'text');
                  const typeMutation = unsupportedInput.matches(':read-write');
                  unsupportedInput.setAttribute('type', 'search');
                  const excludedTypeMutation = unsupportedInput.matches(':read-only');
                  disabledInput.removeAttribute('disabled');
                  const enabledMutation = disabledInput.matches(':read-write');
                  disabledInput.setAttribute('disabled', '');
                  const disabledMutation = disabledInput.matches(':read-only');
                  fieldset.removeAttribute('disabled');
                  const fieldsetMutation = fieldsetInput.matches(':read-write');
                  fieldset.setAttribute('disabled', '');
                  const fieldsetDisabledMutation = fieldsetInput.matches(':read-only');
                  return initial && readonlyMutation && restored && typeMutation &&
                    excludedTypeMutation && enabledMutation && disabledMutation &&
                    fieldsetMutation && fieldsetDisabledMutation && snapshot.length === 6 &&
                    snapshot[0] === writable && snapshot[1] === missingType &&
                    snapshot[2] === emptyType && snapshot[3] === invalidType &&
                    snapshot[4] === textarea && snapshot[5] === legendInput;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":read-only and :read-write follow live supported text-control mutability across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":read-only()",
            ":read-write(value)",
            ":readwrite",
            "input:read-only, :read-write()",
            "::read-only",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':read-write'.repeat(114))",
            "RangeError",
        );
    }

    #[test]
    fn target_selector_is_valid_when_the_document_has_no_fragment_target() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('button');
                  return document.querySelector(':TARGET') === null &&
                    document.querySelectorAll(':target').length === 0 &&
                    main.querySelector(':target') === null &&
                    main.querySelectorAll(':target').length === 0 &&
                    first.matches(':target') === false &&
                    first.closest(':target') === null &&
                    document.querySelectorAll(':not(:target)').length === 3;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":target is a valid selector with no current fragment target; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn target_selectors_follow_the_owner_supplied_element_across_dom_methods() {
        let mut document = document_with_query_targets();
        let detached = document
            .create_element("aside", vec![Attribute::new("id", "detached")])
            .expect("detached element fits the fixture");
        let targets: Vec<_> = document
            .node_ids()
            .filter(|node_id| {
                matches!(
                    document.node(*node_id).map(Node::kind),
                    Some(NodeKind::Element(element))
                        if element.attributes.iter().any(|attribute|
                            attribute.name.as_ref() == "id"
                                && attribute.value.as_ref() == "shared")
                )
            })
            .collect();
        assert_eq!(targets.len(), 2, "the fixture has two same-ID targets");
        let first_target = targets[0];
        let second_target = targets[1];
        let document_root = document.root();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.set_document_target(Some(document_root)),
            Err(DocumentBindingError::WrongNodeKind)
        );
        assert_eq!(
            runtime.set_document_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        runtime
            .set_document_target(Some(first_target))
            .expect("the owner supplies a live element target");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const buttons = document.querySelectorAll('button');
                  const first = buttons[0];
                  const second = buttons[1];
                  globalThis.targetSnapshot = document.querySelectorAll(':target');
                  return document.querySelector(':TARGET') === first &&
                    targetSnapshot.length === 1 && targetSnapshot[0] === first &&
                    main.querySelector(':target') === first &&
                    main.querySelectorAll(':target').length === 1 &&
                    first.matches(':target') && first.closest(':target') === first &&
                    !second.matches(':target') && second.closest(':target') === null &&
                    document.querySelectorAll(':not(:target)').length === 2 &&
                    document.querySelectorAll(':target, button#shared').length === 2;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":target uses the owner-supplied element across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_target(Some(second_target))
            .expect("the owner may update the current fragment target");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const second = document.querySelectorAll('button')[1];
                  const first = document.querySelectorAll('button')[0];
                  return document.querySelector(':target') === second &&
                    document.querySelectorAll(':target')[0] === second &&
                    second.matches(':target') && !first.matches(':target') &&
                    targetSnapshot.length === 1 &&
                    targetSnapshot[0] === first;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "target changes are live while querySelectorAll results stay static; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_target(Some(first_target))
            .expect("the first target is restored before tree mutation");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelectorAll('button')[0];
                  main.removeChild(first);
                  const detached = !first.matches(':target') &&
                    first.closest(':target') === null &&
                    document.querySelectorAll(':target').length === 0 &&
                    document.querySelectorAll(':not(:target)').length === 2;
                  main.appendChild(first);
                  return detached && first.matches(':target') &&
                    document.querySelectorAll(':target')[0] === first;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "a detached target stops matching until it returns to the document; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_target(None)
            .expect("no matching fragment clears the target");
        assert_eq!(
            runtime.evaluate(
                "document.querySelectorAll(':target').length === 0 && document.querySelectorAll(':not(:target)').length === 3"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        runtime
            .set_document_target(Some(second_target))
            .expect("target is set before document replacement");
        let document = runtime.take_document().expect("document is returned");
        assert_eq!(
            runtime.set_document_target(Some(second_target)),
            Err(DocumentBindingError::NoDocument)
        );
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':target').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "taking or rebinding a document clears the previous target; exception: {:?}",
            runtime.last_exception_details()
        );
        runtime
            .set_document_target(Some(first_target))
            .expect("target is set before document replacement");
        runtime
            .bind_document(document_with_query_targets())
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':target').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "document replacement clears the previous target; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn focus_selectors_follow_the_owner_supplied_element_across_dom_methods() {
        let mut document = document_with_query_targets();
        let detached = document
            .create_element("aside", vec![Attribute::new("id", "detached-focus")])
            .expect("detached element fits the fixture");
        let targets: Vec<_> = document
            .node_ids()
            .filter(|node_id| {
                matches!(
                    document.node(*node_id).map(Node::kind),
                    Some(NodeKind::Element(element))
                        if element.tag_name.as_ref() == "button"
                )
            })
            .collect();
        assert_eq!(targets.len(), 2, "the fixture has two focus candidates");
        let first_focus = targets[0];
        let second_focus = targets[1];
        let document_root = document.root();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.set_document_focus_target(Some(document_root)),
            Err(DocumentBindingError::WrongNodeKind)
        );
        assert_eq!(
            runtime.set_document_focus_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('button');
                  return document.querySelector(':FoCuS') === null &&
                    document.querySelectorAll(':focus').length === 0 &&
                    main.querySelector(':focus') === null &&
                    main.querySelectorAll(':focus').length === 0 &&
                    first.matches(':focus') === false &&
                    first.closest(':focus') === null &&
                    document.querySelectorAll(':not(:focus)').length === 3;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":focus is valid with no current owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(first_focus))
            .expect("the owner supplies a connected focused element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const buttons = document.querySelectorAll('button');
                  const first = buttons[0];
                  const second = buttons[1];
                  globalThis.focusSnapshot = document.querySelectorAll(':focus');
                  globalThis.focusSecond = second;
                  return document.querySelector(':focus') === first &&
                    focusSnapshot.length === 1 && focusSnapshot[0] === first &&
                    main.querySelector(':focus') === first &&
                    main.querySelectorAll(':focus').length === 1 &&
                    first.matches(':focus') && first.closest(':focus') === first &&
                    !second.matches(':focus') && second.closest(':focus') === null &&
                    document.querySelectorAll(':not(:focus)').length === 2 &&
                    document.querySelectorAll(':focus, button#shared').length === 2;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":focus uses the owner-supplied element across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("the owner may update the focused element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const buttons = document.querySelectorAll('button');
                  return document.querySelector(':focus') === buttons[1] &&
                    document.querySelectorAll(':focus')[0] === buttons[1] &&
                    buttons[1].matches(':focus') && !buttons[0].matches(':focus') &&
                    focusSnapshot.length === 1 && focusSnapshot[0] === buttons[0];
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "focus changes are live while querySelectorAll results stay static; exception: {:?}",
            runtime.last_exception_details()
        );

        assert_eq!(
            runtime.set_document_focus_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':focus').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "an invalid focus update clears the prior owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(first_focus))
            .expect("focus is restored before tree mutation");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('button');
                  main.removeChild(first);
                  const cleared = document.querySelectorAll(':focus').length === 0 &&
                    first.matches(':focus') === false;
                  main.appendChild(first);
                  return cleared && document.querySelectorAll(':focus').length === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "removing the focused subtree clears the owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("focus is restored before text replacement");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const second = focusSecond;
                  main.textContent = 'replacement';
                  const cleared = document.querySelectorAll(':focus').length === 0;
                  main.appendChild(second);
                  return cleared && document.querySelectorAll(':focus').length === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "replacing a focused subtree with text clears the owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("focus is set before document extraction");
        let document = runtime.take_document().expect("document is returned");
        assert_eq!(
            runtime.set_document_focus_target(Some(second_focus)),
            Err(DocumentBindingError::NoDocument)
        );
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':focus').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "document extraction and rebinding clear focus; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn focus_within_selectors_follow_the_owner_focus_across_dom_methods() {
        let mut document = document_with_query_targets();
        let detached = document
            .create_element("aside", vec![Attribute::new("id", "detached-focus")])
            .expect("detached element fits the fixture");
        let targets: Vec<_> = document
            .node_ids()
            .filter(|node_id| {
                matches!(
                    document.node(*node_id).map(Node::kind),
                    Some(NodeKind::Element(element))
                        if element.tag_name.as_ref() == "button"
                )
            })
            .collect();
        assert_eq!(targets.len(), 2, "the fixture has two focus candidates");
        let first_focus = targets[0];
        let second_focus = targets[1];
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('button');
                  return document.querySelector(':FoCuS-WiThIn') === null &&
                    document.querySelectorAll(':focus-within').length === 0 &&
                    main.querySelector(':focus-within') === null &&
                    main.querySelectorAll(':focus-within').length === 0 &&
                    first.matches(':focus-within') === false &&
                    first.closest(':focus-within') === null &&
                    document.querySelectorAll(':not(:focus-within)').length === 3;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":focus-within is valid with no current owner target; exception: {:?}",
            runtime.last_exception_details()
        );
        for selector in [
            ":focus-within()",
            ":focus-within-parent",
            "button, :focus-within()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }

        runtime
            .set_document_focus_target(Some(first_focus))
            .expect("the owner supplies a connected focused element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const buttons = document.querySelectorAll('button');
                  const first = buttons[0];
                  const second = buttons[1];
                  globalThis.focusWithinSnapshot = document.querySelectorAll(':focus-within');
                  const selectorList = document.querySelectorAll(':focus-within, button#shared');
                  return document.querySelector(':focus-within') === main &&
                    focusWithinSnapshot.length === 2 &&
                    focusWithinSnapshot[0] === main && focusWithinSnapshot[1] === first &&
                    main.querySelector(':FoCuS-WiThIn') === first &&
                    main.querySelectorAll(':focus-within').length === 1 &&
                    main.querySelectorAll(':focus-within')[0] === first &&
                    first.matches(':focus-within') && first.closest(':focus-within') === first &&
                    !second.matches(':focus-within') && second.closest(':focus-within') === main &&
                    document.querySelectorAll(':not(:focus-within)').length === 1 &&
                    main.querySelectorAll(':not(:focus-within)').length === 1 &&
                    selectorList.length === 3 && selectorList[0] === main &&
                    selectorList[1] === first && selectorList[2] === second;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":focus-within follows the focused element and its ancestors across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("the owner may update the focused element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const buttons = document.querySelectorAll('button');
                  const current = document.querySelectorAll(':focus-within');
                  return current.length === 2 && current[0] === main && current[1] === buttons[1] &&
                    focusWithinSnapshot.length === 2 && focusWithinSnapshot[0] === main &&
                    focusWithinSnapshot[1] === buttons[0] &&
                    buttons[0].matches(':not(:focus-within)') &&
                    buttons[1].matches(':focus-within');
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "focus changes are live while querySelectorAll results stay static; exception: {:?}",
            runtime.last_exception_details()
        );

        assert_eq!(
            runtime.set_document_focus_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate(
                "document.querySelectorAll(':focus-within').length === 0 && document.querySelectorAll(':not(:focus-within)').length === 3"
            ),
            Ok(ScriptValue::Boolean(true)),
            "an invalid focus update clears the prior owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(first_focus))
            .expect("focus is restored before tree mutation");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('button');
                  main.removeChild(first);
                  const cleared = document.querySelectorAll(':focus-within').length === 0;
                  main.appendChild(first);
                  return cleared && document.querySelectorAll(':focus-within').length === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "removing the focused subtree clears owner state; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("focus is set before document extraction");
        let document = runtime.take_document().expect("document is returned");
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':focus-within').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "document extraction and rebinding clear focus; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn focus_visible_selectors_follow_the_owner_target_across_dom_methods() {
        let mut document = document_with_query_targets();
        let detached = document
            .create_element(
                "aside",
                vec![Attribute::new("id", "detached-visible-focus")],
            )
            .expect("detached element fits the fixture");
        let targets: Vec<_> = document
            .node_ids()
            .filter(|node_id| {
                matches!(
                    document.node(*node_id).map(Node::kind),
                    Some(NodeKind::Element(element)) if element.tag_name.as_ref() == "button"
                )
            })
            .collect();
        assert_eq!(targets.len(), 2, "the fixture has two focus candidates");
        let first_focus = targets[0];
        let second_focus = targets[1];
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const first = document.querySelector('button');
                  return document.querySelector(':FoCuS-ViSiBlE') === null &&
                    document.querySelectorAll(':focus-visible').length === 0 &&
                    first.matches(':focus-visible') === false &&
                    first.closest(':focus-visible') === null &&
                    document.querySelectorAll(':not(:focus-visible)').length === 3;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":focus-visible is hidden without an owner target; exception: {:?}",
            runtime.last_exception_details()
        );
        for selector in [
            ":focus-visible()",
            ":focus-visible-ring",
            "button, :focus-visible()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }

        runtime
            .set_document_focus_target(Some(first_focus))
            .expect("the owner supplies ordinary focus");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':focus-visible').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "ordinary focus remains hidden until the owner heuristic enables it"
        );
        runtime
            .set_document_focus_visible_target(Some(first_focus))
            .expect("the owner marks the focused element visible");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const buttons = document.querySelectorAll('button');
                  const first = buttons[0];
                  const second = buttons[1];
                  globalThis.focusVisibleSnapshot = document.querySelectorAll(':FoCuS-ViSiBlE');
                  const selectorList = document.querySelectorAll(':focus-visible, button#shared');
                  return document.querySelector(':focus-visible') === first &&
                    focusVisibleSnapshot.length === 1 && focusVisibleSnapshot[0] === first &&
                    main.querySelector(':focus-visible') === first &&
                    main.querySelectorAll(':focus-visible').length === 1 &&
                    first.matches(':focus-visible') && first.closest(':focus-visible') === first &&
                    !second.matches(':focus-visible') && second.closest(':focus-visible') === null &&
                    document.querySelectorAll(':not(:focus-visible)').length === 2 &&
                    main.querySelectorAll(':not(:focus-visible)').length === 1 &&
                    selectorList.length === 2 && selectorList[0] === first &&
                    selectorList[1] === second;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":focus-visible matches only the owner target across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("the owner can update ordinary focus");
        assert_eq!(
            runtime.evaluate(
                "document.querySelectorAll(':focus-visible').length === 0 && document.querySelectorAll(':not(:focus-visible)').length === 3 && focusVisibleSnapshot.length === 1"
            ),
            Ok(ScriptValue::Boolean(true)),
            "changing ordinary focus clears the prior visible target"
        );
        runtime
            .set_document_focus_visible_target(Some(second_focus))
            .expect("the heuristic enables visible indication for the new focus");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const buttons = document.querySelectorAll('button');
                  return document.querySelector(':focus-visible') === buttons[1] &&
                    buttons[0].matches(':not(:focus-visible)') &&
                    buttons[1].matches(':focus-visible') &&
                    focusVisibleSnapshot[0] === buttons[0];
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "visible focus changes live while querySelectorAll results stay static"
        );

        assert_eq!(
            runtime.set_document_focus_visible_target(Some(first_focus)),
            Err(DocumentBindingError::InvalidNode),
            "a visible target must equal ordinary focus"
        );
        assert_eq!(
            runtime.evaluate(
                "document.querySelectorAll(':focus-visible').length === 0 && document.querySelectorAll(':not(:focus-visible)').length === 3"
            ),
            Ok(ScriptValue::Boolean(true)),
            "a mismatched visible focus update clears prior visible state"
        );
        runtime
            .set_document_focus_visible_target(Some(second_focus))
            .expect("the current focus can become visible again");
        assert_eq!(
            runtime.set_document_focus_visible_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.set_document_focus_visible_target(Some(NodeId::from_index(65_535).unwrap())),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':focus-visible').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "invalid visible targets fail closed"
        );

        runtime
            .set_document_focus_target(Some(first_focus))
            .expect("focus is restored before tree mutation");
        runtime
            .set_document_focus_visible_target(Some(first_focus))
            .expect("visible focus is restored before tree mutation");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('button');
                  main.removeChild(first);
                  const cleared = document.querySelectorAll(':focus-visible').length === 0;
                  main.appendChild(first);
                  return cleared && document.querySelectorAll(':focus-visible').length === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "removing the focused subtree clears owner visible state"
        );

        runtime
            .set_document_focus_target(Some(second_focus))
            .expect("focus is set before document extraction");
        runtime
            .set_document_focus_visible_target(Some(second_focus))
            .expect("visible focus is set before document extraction");
        let document = runtime.take_document().expect("document is returned");
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':focus-visible').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "document extraction and rebinding clear visible focus"
        );
    }

    #[test]
    fn document_active_element_tracks_focus_and_document_fallbacks() {
        let mut document = Document::new();
        let html = document
            .create_element("html", Vec::new())
            .expect("html fits the fixture");
        let body = document
            .create_element("body", vec![Attribute::new("id", "body")])
            .expect("body fits the fixture");
        let first = document
            .create_element("button", vec![Attribute::new("id", "first")])
            .expect("first button fits the fixture");
        let second = document
            .create_element("input", vec![Attribute::new("id", "second")])
            .expect("second input fits the fixture");
        document
            .append_child(document.root(), html)
            .expect("html is detached");
        document.append_child(html, body).expect("body is detached");
        document
            .append_child(body, first)
            .expect("first is detached");
        document
            .append_child(body, second)
            .expect("second is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const descriptor = Object.getOwnPropertyDescriptor(document, 'activeElement');
                  return document.activeElement === document.getElementById('body') &&
                    descriptor.get instanceof Function && descriptor.set === undefined &&
                    descriptor.enumerable && !descriptor.configurable;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "an unfocused fixture document falls back to its body and exposes a read-only getter; exception: {:?}",
            runtime.last_exception_details()
        );
        assert_throws_named(
            &mut runtime,
            "Object.getOwnPropertyDescriptor(document, 'activeElement').get.call({})",
            "TypeError",
        );

        runtime
            .set_document_focus_target(Some(first))
            .expect("owner focus is connected");
        assert_eq!(
            runtime.evaluate("document.activeElement === document.getElementById('first')"),
            Ok(ScriptValue::Boolean(true)),
            "the getter follows the current owner focus"
        );
        runtime
            .set_document_focus_target(Some(second))
            .expect("owner focus can change");
        assert_eq!(
            runtime.evaluate("document.activeElement === document.getElementById('second')"),
            Ok(ScriptValue::Boolean(true)),
            "focus updates are live"
        );
        runtime
            .set_document_focus_target(None)
            .expect("focus can clear");
        assert_eq!(
            runtime.evaluate("document.activeElement === document.getElementById('body')"),
            Ok(ScriptValue::Boolean(true)),
            "no element focus follows the document body fallback"
        );

        runtime
            .set_document_focus_target(Some(first))
            .expect("focus is set before disconnection");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const body = document.getElementById('body');
                  const first = document.getElementById('first');
                  globalThis.oldFocused = first;
                  body.removeChild(first);
                  return document.activeElement === body;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "disconnecting the focus target clears it before the next getter call"
        );
        assert_eq!(
            runtime.evaluate(
                "document.querySelector('html').removeChild(document.getElementById('body')); document.activeElement === document.querySelector('html')"
            ),
            Ok(ScriptValue::Boolean(true)),
            "the document element is the fallback when it has no body child"
        );

        let document = runtime.take_document().expect("document is returned");
        runtime.bind_document(document).expect("document rebinds");
        assert_throws_named(&mut runtime, "oldFocused.nodeName", "TypeError");
        runtime
            .bind_document(Document::new())
            .expect("an empty replacement document binds");
        assert_eq!(
            runtime.evaluate("document.activeElement === null"),
            Ok(ScriptValue::Boolean(true)),
            "a document without a focused area or document element returns null"
        );
    }

    #[test]
    fn owner_focus_transitions_dispatch_trusted_events_for_the_current_revision() {
        let mut document = Document::new();
        let html = document.create_element("html", Vec::new()).unwrap();
        let body = document.create_element("body", Vec::new()).unwrap();
        let old = document
            .create_element("button", vec![Attribute::new("id", "old")])
            .unwrap();
        let new = document
            .create_element("input", vec![Attribute::new("id", "new")])
            .unwrap();
        document.append_child(document.root(), html).unwrap();
        document.append_child(html, body).unwrap();
        document.append_child(body, old).unwrap();
        document.append_child(body, new).unwrap();

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).unwrap();
        runtime.bind_document(document).unwrap();
        runtime
            .set_document_focus_owner_state(Some(old), Some(old), 1)
            .unwrap();
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const old = document.getElementById('old');
                  const next = document.getElementById('new');
                  const body = document.querySelector('body');
                  const events = [];
                  const name = target => target === old ? 'old' : target === next ? 'new' :
                    target === body ? 'body' : '-';
                  const record = event => events.push([
                    event.type, name(event.target),
                    event.relatedTarget === null ? '-' : name(event.relatedTarget),
                    event.isTrusted, event.bubbles, event.cancelable, event.composed,
                    document.activeElement === body, document.activeElement === next
                  ].join(':'));
                  for (const target of [old, next]) {
                    for (const type of ['blur', 'focusout', 'focus', 'focusin']) {
                      target.addEventListener(type, record, true);
                    }
                  }
                  globalThis.focusTransitionEvents = events;
                  return document.activeElement === old;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true))
        );

        runtime
            .set_document_focus_owner_state(Some(new), Some(new), 2)
            .unwrap();
        let moved = runtime
            .dispatch_owner_focus_transition(Some(old), Some(new), true, 2)
            .expect("current owner transition dispatches");
        assert!(moved.dispatched);
        assert!(!moved.listener_error);
        assert_eq!(
            runtime.evaluate("focusTransitionEvents.join(',')"),
            Ok(ScriptValue::String(
                "blur:old:new:true:false:false:true:true:false,focusout:old:new:true:true:false:true:true:false,focus:new:old:true:false:false:true:false:true,focusin:new:old:true:true:false:true:false:true".into()
            ))
        );
        assert_eq!(runtime.take_focus_request(), None);
        let stale = runtime
            .dispatch_owner_focus_transition(Some(old), Some(new), true, 1)
            .expect("stale owner revision is rejected without dispatch");
        assert!(!stale.dispatched);
        assert_eq!(
            runtime.evaluate("focusTransitionEvents.length"),
            Ok(ScriptValue::Number(4.0))
        );

        runtime
            .set_document_focus_owner_state(None, None, 3)
            .unwrap();
        let exited = runtime
            .dispatch_owner_focus_transition(Some(new), None, false, 3)
            .expect("owner transition to browser chrome dispatches");
        assert!(exited.dispatched);
        assert_eq!(
            runtime.evaluate("focusTransitionEvents.slice(4).join(',')"),
            Ok(ScriptValue::String(
                "blur:new:-:true:false:false:true:true:false,focusout:new:-:true:true:false:true:true:false".into()
            ))
        );

        runtime
            .set_document_focus_owner_state(Some(old), Some(old), 4)
            .unwrap();
        let entered = runtime
            .dispatch_owner_focus_transition(None, Some(old), true, 4)
            .expect("owner transition from browser chrome dispatches");
        assert!(entered.dispatched);
        assert_eq!(
            runtime.evaluate("focusTransitionEvents.slice(6).join(',')"),
            Ok(ScriptValue::String(
                "focus:old:-:true:false:false:true:false:false,focusin:old:-:true:true:false:true:false:false".into()
            ))
        );
        let unchanged = runtime
            .dispatch_owner_focus_transition(Some(old), Some(old), true, 4)
            .expect("same-target transition is ignored");
        assert!(!unchanged.dispatched);
        assert_eq!(
            runtime.evaluate("focusTransitionEvents.length"),
            Ok(ScriptValue::Number(8.0))
        );
    }

    #[test]
    fn owner_focus_transition_preserves_reentrant_focus_redirects() {
        let mut document = Document::new();
        let html = document.create_element("html", Vec::new()).unwrap();
        let body = document.create_element("body", Vec::new()).unwrap();
        let old = document
            .create_element("button", vec![Attribute::new("id", "old")])
            .unwrap();
        let next = document
            .create_element("input", vec![Attribute::new("id", "next")])
            .unwrap();
        let redirect = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "redirect"),
                    Attribute::new("tabindex", "0"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), html).unwrap();
        document.append_child(html, body).unwrap();
        document.append_child(body, old).unwrap();
        document.append_child(body, next).unwrap();
        document.append_child(body, redirect).unwrap();

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).unwrap();
        runtime.bind_document(document).unwrap();
        runtime
            .set_document_focus_owner_state(Some(old), Some(old), 1)
            .unwrap();
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const old = document.getElementById('old');
                  const next = document.getElementById('next');
                  const redirect = document.getElementById('redirect');
                  const events = [];
                  const name = target => target === old ? 'old' :
                    target === next ? 'next' : target === redirect ? 'redirect' : '-';
                  old.addEventListener('blur', event => {
                    events.push('blur:' + name(event.relatedTarget));
                    redirect.focus();
                  });
                  old.addEventListener('focusout', event =>
                    events.push('focusout:' + name(event.relatedTarget)));
                  redirect.addEventListener('focus', event =>
                    events.push('focus:redirect:' + name(event.relatedTarget)));
                  redirect.addEventListener('focusin', event =>
                    events.push('focusin:redirect:' + name(event.relatedTarget)));
                  globalThis.redirectEvents = events;
                  return true;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true))
        );
        runtime
            .set_document_focus_owner_state(Some(next), Some(next), 2)
            .unwrap();

        let outcome = runtime
            .dispatch_owner_focus_transition(Some(old), Some(next), true, 2)
            .expect("current transition permits reentrant focus");
        assert!(outcome.dispatched);
        assert!(!outcome.listener_error);
        assert_eq!(
            runtime.evaluate(
                "redirectEvents.join(',') + '|' + (document.activeElement === document.getElementById('redirect'))"
            ),
            Ok(ScriptValue::String(
                "blur:next,focus:redirect:-,focusin:redirect:-,focusout:redirect|true".into()
            ))
        );
        let request = runtime
            .take_focus_request()
            .expect("the reentrant request is retained");
        assert_eq!(request.target, Some(redirect));
        assert_eq!(request.owner_focus_revision, 2);
    }

    #[test]
    fn element_focus_and_blur_update_worker_state_synchronously() {
        let mut document = Document::new();
        let html = document
            .create_element("html", Vec::new())
            .expect("html fits the fixture");
        let body = document
            .create_element("body", Vec::new())
            .expect("body fits the fixture");
        let button = document
            .create_element("button", vec![Attribute::new("id", "button")])
            .expect("button fits the fixture");
        let input = document
            .create_element("input", vec![Attribute::new("id", "input")])
            .expect("input fits the fixture");
        let hidden_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "hidden-input"),
                    Attribute::new("type", "hidden"),
                    Attribute::new("tabindex", "0"),
                ],
            )
            .expect("hidden input fits the fixture");
        let unsupported_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "unsupported-input"),
                    Attribute::new("type", "email"),
                ],
            )
            .expect("unsupported input fits the fixture");
        let image_map_area = document
            .create_element(
                "area",
                vec![
                    Attribute::new("id", "image-map-area"),
                    Attribute::new("href", "#target"),
                    Attribute::new("tabindex", "0"),
                ],
            )
            .expect("image-map area fits the fixture");
        let generic = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "generic"),
                    Attribute::new("tabindex", "-1"),
                ],
            )
            .expect("focusable generic fits the fixture");
        let unfocusable = document
            .create_element("div", vec![Attribute::new("id", "unfocusable")])
            .expect("generic element fits the fixture");
        let disabled = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "disabled"),
                    Attribute::new("disabled", ""),
                ],
            )
            .expect("disabled button fits the fixture");
        document
            .append_child(document.root(), html)
            .expect("html is detached");
        document.append_child(html, body).expect("body is detached");
        for child in [
            button,
            input,
            hidden_input,
            unsupported_input,
            image_map_area,
            generic,
            unfocusable,
            disabled,
        ] {
            document
                .append_child(body, child)
                .expect("fixture target is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const button = document.getElementById('button');
                  let initialFocusEvent = null;
                  let initialFocusInEvent = null;
                  button.addEventListener('focus', event => { initialFocusEvent = event; });
                  button.addEventListener('focusin', event => { initialFocusInEvent = event; });
                  return button.focus instanceof Function && button.focus.length === 0 &&
                    button.focus() === undefined && document.activeElement === button &&
                    button.matches(':focus') && !button.matches(':focus-visible') &&
                    initialFocusEvent instanceof FocusEvent && initialFocusEvent.isTrusted &&
                    initialFocusEvent.relatedTarget === null && !initialFocusEvent.bubbles &&
                    !initialFocusEvent.cancelable && initialFocusEvent.composed &&
                    initialFocusEvent.detail === 0 && initialFocusEvent.view === null &&
                    initialFocusEvent.currentTarget === null && initialFocusEvent.eventPhase === 0 &&
                    initialFocusInEvent instanceof FocusEvent && initialFocusInEvent.isTrusted &&
                    initialFocusInEvent.relatedTarget === null && initialFocusInEvent.bubbles &&
                    !initialFocusInEvent.cancelable && initialFocusInEvent.composed &&
                    initialFocusInEvent.detail === 0 && initialFocusInEvent.view === null &&
                    initialFocusInEvent.currentTarget === null && initialFocusInEvent.eventPhase === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "focus changes activeElement and :focus before the calling task continues; exception: {:?}",
            runtime.last_exception_details()
        );
        let first_request = runtime
            .take_focus_request()
            .expect("focus creates a worker-to-owner request");
        assert_eq!(first_request.sequence, 1);
        assert_eq!(first_request.target, Some(button));
        assert_eq!(first_request.previous_target, None);
        assert_eq!(first_request.owner_focus_revision, 0);
        runtime
            .set_document_focus_owner_state(None, None, 0)
            .expect("an outstanding script request keeps its optimistic target");
        assert_eq!(
            runtime.evaluate("document.activeElement === document.getElementById('button')"),
            Ok(ScriptValue::Boolean(true))
        );
        assert!(
            runtime
                .acknowledge_focus_request(
                    first_request.generation,
                    first_request.sequence,
                    Some(button),
                    None,
                    0
                )
                .expect("the current request acknowledgement is valid")
        );

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const button = document.getElementById('button');
                  const input = document.getElementById('input');
                  const body = document.querySelector('body');
                  const focusEvents = [];
                  const activeDuringFocusEvents = [];
                  const targetName = target => target === button ? 'button' :
                    target === input ? 'input' : '?';
                  const capturedBubblingEvents = [];
                  const bubbledEvents = [];
                  const observeFocus = event => {
                    focusEvents.push(event);
                    activeDuringFocusEvents.push(document.activeElement === button ? 'button' :
                      document.activeElement === input ? 'input' :
                      document.activeElement === body ? 'body' : 'other');
                  };
                  for (const type of ['blur', 'focus', 'focusout', 'focusin']) {
                    button.addEventListener(type, observeFocus);
                    input.addEventListener(type, observeFocus);
                  }
                  const recordCaptured = event => capturedBubblingEvents.push(
                    event.type + ':' + targetName(event.target) + ':' + event.eventPhase);
                  const recordBubbled = event => bubbledEvents.push(
                    event.type + ':' + targetName(event.target) + ':' + event.eventPhase);
                  body.addEventListener('focusout', recordCaptured, true);
                  body.addEventListener('focusin', recordCaptured, true);
                  body.addEventListener('focusout', recordBubbled);
                  body.addEventListener('focusin', recordBubbled);
                  button.focus();
                  const sameTargetIsNoop = document.activeElement === button;
                  input.focus();
                  const movedSynchronously = document.activeElement === input &&
                    input.matches(':focus') && !button.matches(':focus');
                  button.blur();
                  const otherBlurIsNoop = document.activeElement === input;
                  input.blur();
                  const eventSummary = focusEvents.map(event => [
                    event.type,
                    event.target === button ? 'button' : event.target === input ? 'input' : '?',
                    event.relatedTarget === null ? '-' :
                      event.relatedTarget === button ? 'button' : event.relatedTarget === input ? 'input' : '?',
                    event.isTrusted, event.bubbles, event.cancelable, event.composed,
                    event.detail, event.view === null, event.currentTarget === null,
                    event.eventPhase === 0
                  ].join(':')).join(',');
                  const trustedFocusEvents = focusEvents.length === 6 &&
                    focusEvents.every(event => event instanceof FocusEvent && event.isTrusted &&
                      event.bubbles === (event.type === 'focusin' || event.type === 'focusout') &&
                      !event.cancelable && event.composed && event.detail === 0 &&
                      event.view === null && event.currentTarget === null && event.eventPhase === 0);
                  return [sameTargetIsNoop, movedSynchronously, otherBlurIsNoop,
                    trustedFocusEvents, eventSummary, activeDuringFocusEvents.join(','),
                    capturedBubblingEvents.join(','), bubbledEvents.join(','),
                    document.activeElement === document.querySelector('body'),
                    document.querySelectorAll(':focus').length].join('|');
                })()"#
            ),
            Ok(ScriptValue::String(
                "true|true|true|true|blur:button:input:true:false:false:true:0:true:true:true,focusout:button:input:true:true:false:true:0:true:true:true,focus:input:button:true:false:false:true:0:true:true:true,focusin:input:button:true:true:false:true:0:true:true:true,blur:input:-:true:false:false:true:0:true:true:true,focusout:input:-:true:true:false:true:0:true:true:true|body,body,input,input,body,body|focusout:button:1,focusin:input:1,focusout:input:1|focusout:button:3,focusin:input:3,focusout:input:3|true|0".into()
            )),
            "focus and blur are visible in the same JavaScript task"
        );
        let latest_request = runtime
            .take_focus_request()
            .expect("the latest request in the task is retained");
        assert_eq!(latest_request.sequence, 4);
        assert_eq!(latest_request.target, None);
        assert_eq!(latest_request.previous_target, Some(input));
        assert_eq!(
            runtime.take_focus_request(),
            None,
            "the task exposes at most its latest coalesced focus request"
        );
        assert!(
            !runtime
                .acknowledge_focus_request(
                    first_request.generation,
                    first_request.sequence,
                    Some(button),
                    None,
                    0
                )
                .expect("an older request acknowledgement is ignored")
        );
        runtime
            .set_document_focus_owner_state(None, None, 1)
            .expect("a newer owner revision supersedes the optimistic script request");
        assert_eq!(
            runtime.evaluate("document.activeElement === document.querySelector('body')"),
            Ok(ScriptValue::Boolean(true))
        );
        assert!(
            !runtime
                .acknowledge_focus_request(
                    latest_request.generation,
                    latest_request.sequence,
                    None,
                    None,
                    0
                )
                .expect("a stale request acknowledgement is ignored")
        );

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const body = document.querySelector('body');
                  let focusEventCount = 0;
                  body.addEventListener('blur', () => focusEventCount++, true);
                  body.addEventListener('focus', () => focusEventCount++, true);
                  document.getElementById('unfocusable').focus();
                  document.getElementById('disabled').focus();
                  document.getElementById('hidden-input').focus();
                  document.getElementById('unsupported-input').focus();
                  document.getElementById('image-map-area').focus();
                  return document.activeElement === body &&
                    document.querySelectorAll(':focus').length === 0 && focusEventCount === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "non-focusable and disabled elements do not change focus"
        );
        assert_eq!(runtime.take_focus_request(), None);

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const generic = document.getElementById('generic');
                  generic.focus();
                  return document.activeElement === generic && generic.matches(':focus');
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "negative tabindex permits script focus without joining sequential order"
        );
        let generic_request = runtime
            .take_focus_request()
            .expect("explicit negative tabindex is programmatically focusable");
        assert_eq!(generic_request.sequence, 5);
        assert_eq!(generic_request.target, Some(generic));

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const body = document.querySelector('body');
                  const button = document.getElementById('button');
                  const input = document.getElementById('input');
                  const generic = document.getElementById('generic');
                  const events = [];
                  const name = target => target === generic ? 'generic' :
                    target === button ? 'button' : target === input ? 'input' : '?';
                  const record = event => events.push([
                    event.type, name(event.target),
                    event.relatedTarget === null ? '-' : name(event.relatedTarget),
                    event.isTrusted, event.bubbles, event.currentTarget === body, event.eventPhase,
                    document.activeElement === body
                  ].join(':'));
                  body.addEventListener('blur', record, true);
                  body.addEventListener('focus', record, true);
                  body.addEventListener('focusout', record, true);
                  body.addEventListener('focusin', record, true);
                  generic.redirectAndBlur = false;
                  generic.addEventListener('blur', () => {
                    input.focus();
                    if (generic.redirectAndBlur) input.blur();
                  });
                  button.focus();
                  return events.join(',') + '|' + (document.activeElement === input);
                })()"#
            ),
            Ok(ScriptValue::String(
                "blur:generic:button:true:false:true:1:true,focus:input:-:true:false:true:1:false,focusin:input:-:true:true:true:1:false,focusout:generic:input:true:true:true:1:false|true"
                    .into()
            )),
            "a reentrant focus change does not dispatch focus for a target that lost focus during blur"
        );
        let reentrant_request = runtime
            .take_focus_request()
            .expect("the reentrant transition publishes the latest owner target");
        assert_eq!(reentrant_request.target, Some(input));
        assert_eq!(reentrant_request.previous_target, None);

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const body = document.querySelector('body');
                  const button = document.getElementById('button');
                  const input = document.getElementById('input');
                  const generic = document.getElementById('generic');
                  let genericFocusOutRelatedTarget = undefined;
                  body.addEventListener('focusout', event => {
                    if (event.target === generic) {
                      genericFocusOutRelatedTarget = event.relatedTarget;
                    }
                  }, true);
                  generic.redirectAndBlur = true;
                  generic.focus();
                  button.focus();
                  const redirectWasCleared = genericFocusOutRelatedTarget === null &&
                    document.activeElement === body;
                  input.focus();
                  return redirectWasCleared && document.activeElement === input;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "focusout reports no related target when a reentrant redirect is then blurred"
        );
        assert_eq!(
            runtime
                .take_focus_request()
                .expect("the redirect-and-clear sequence retains its final owner target")
                .target,
            Some(input)
        );

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const button = document.getElementById('button');
                  const input = document.getElementById('input');
                  let dispatchCount = 0;
                  input.addEventListener('blur', () => dispatchCount++);
                  button.addEventListener('focus', () => dispatchCount++);
                  Object.defineProperty(input, 'matches', { value: () => false, configurable: true });
                  button.focus();
                  delete input.matches;
                  return dispatchCount === 2 && document.activeElement === button;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "focus transition tracking does not call a page-overridden Element.matches"
        );
        assert_eq!(
            runtime
                .take_focus_request()
                .expect("the final focus transition remains owner-scoped")
                .target,
            Some(button)
        );
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const body = document.querySelector('body');
                  const button = document.getElementById('button');
                  let eventCount = 0;
                  body.addEventListener('blur', () => eventCount++, true);
                  body.addEventListener('focus', () => eventCount++, true);
                  button.addEventListener('blur', () => eventCount++);
                  document.getElementById('unfocusable').focus();
                  document.getElementById('disabled').focus();
                  document.getElementById('hidden-input').focus();
                  return eventCount === 0 && document.activeElement === button &&
                    button.matches(':focus');
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "a rejected focus request leaves the current target focused without events"
        );
        assert_eq!(runtime.take_focus_request(), None);
    }

    #[test]
    fn hover_selectors_follow_the_owner_element_and_its_ancestors_across_dom_methods() {
        let mut document = Document::new();
        let main = document
            .create_element("main", vec![Attribute::new("id", "main")])
            .expect("main fits the fixture");
        let section = document
            .create_element("section", vec![Attribute::new("id", "section")])
            .expect("section fits the fixture");
        let button = document
            .create_element("button", vec![Attribute::new("id", "button")])
            .expect("button fits the fixture");
        let aside = document
            .create_element("aside", vec![Attribute::new("id", "aside")])
            .expect("aside fits the fixture");
        let detached = document
            .create_element("aside", vec![Attribute::new("id", "detached")])
            .expect("detached element fits the fixture");
        document
            .append_child(document.root(), main)
            .expect("main is detached");
        document
            .append_child(main, section)
            .expect("section is detached");
        document
            .append_child(section, button)
            .expect("button is detached");
        document
            .append_child(main, aside)
            .expect("aside is detached");
        let document_root = document.root();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.set_document_hover_target(Some(document_root)),
            Err(DocumentBindingError::WrongNodeKind)
        );
        assert_eq!(
            runtime.set_document_hover_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  return document.querySelector(':HoVeR') === null &&
                    document.querySelectorAll(':hover').length === 0 &&
                    main.querySelector(':hover') === null &&
                    main.querySelectorAll(':hover').length === 0 &&
                    main.matches(':hover') === false &&
                    main.closest(':hover') === null &&
                    document.querySelectorAll(':not(:hover)').length === 4 &&
                    (() => { try { document.querySelector(':hover::before'); } catch (error) { return error.name === 'SyntaxError'; } return false; })();
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":hover is valid without an owner target and invalid selector syntax still fails; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_hover_target(Some(button))
            .expect("the owner supplies a connected hovered element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const section = document.querySelector('#section');
                  const button = document.querySelector('#button');
                  const aside = document.querySelector('#aside');
                  globalThis.hoverSnapshot = document.querySelectorAll(':hover');
                  return hoverSnapshot.length === 3 &&
                    hoverSnapshot[0] === main && hoverSnapshot[1] === section && hoverSnapshot[2] === button &&
                    document.querySelector(':hover') === main &&
                    document.querySelectorAll(':not(:hover)').length === 1 &&
                    document.querySelector(':not(:hover)') === aside &&
                    main.querySelector(':hover') === section &&
                    main.querySelectorAll(':hover').length === 2 &&
                    main.querySelectorAll(':not(:hover)').length === 1 &&
                    main.matches(':hover') && section.matches(':hover') && button.matches(':hover') &&
                    !aside.matches(':hover') && button.closest(':hover') === button &&
                    aside.closest(':hover') === main &&
                    document.querySelectorAll(':hover, #aside').length === 4;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":hover matches the owner element and DOM element ancestors across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_hover_target(Some(aside))
            .expect("the owner may move hover to another element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const section = document.querySelector('#section');
                  const button = document.querySelector('#button');
                  const aside = document.querySelector('#aside');
                  return document.querySelectorAll(':hover').length === 2 &&
                    document.querySelector(':hover') === main &&
                    main.querySelector(':hover') === aside &&
                    aside.matches(':hover') && !button.matches(':hover') &&
                    button.matches(':not(:hover)') && button.closest(':hover') === main &&
                    document.querySelectorAll(':not(:hover)').length === 2 &&
                    document.querySelectorAll(':hover, #aside').length === 2 &&
                    hoverSnapshot.length === 3 && hoverSnapshot[0] === main &&
                    hoverSnapshot[1] === section && hoverSnapshot[2] === button;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "hover changes are live while querySelectorAll results remain static; exception: {:?}",
            runtime.last_exception_details()
        );

        assert_eq!(
            runtime.set_document_hover_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':hover').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "an invalid hover update clears the previous owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_hover_target(Some(button))
            .expect("hover is restored before tree mutation");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const section = document.querySelector('#section');
                  main.removeChild(section);
                  const cleared = document.querySelectorAll(':hover').length === 0 &&
                    section.matches(':hover') === false;
                  main.appendChild(section);
                  return cleared && document.querySelectorAll(':hover').length === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "removing the hovered subtree clears the owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_hover_target(Some(button))
            .expect("hover is restored before document extraction");
        let document = runtime.take_document().expect("document is returned");
        assert_eq!(
            runtime.set_document_hover_target(Some(button)),
            Err(DocumentBindingError::NoDocument)
        );
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':hover').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "document extraction and rebinding clear hover; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn element_tab_index_reflects_html_defaults_and_long_attributes() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const button = document.querySelector('button');
                  const defaults = ['a', 'area', 'button', 'frame', 'iframe', 'input', 'object', 'select', 'textarea']
                    .every(tag => document.createElement(tag).tabIndex === 0);
                  const generic = document.createElement('div');
                  const details = document.createElement('details');
                  const firstSummary = document.createElement('summary');
                  const secondSummary = document.createElement('summary');
                  details.appendChild(firstSummary);
                  details.appendChild(secondSummary);
                  main.appendChild(details);

                  let prototype = Object.getPrototypeOf(button);
                  while (prototype && !Object.prototype.hasOwnProperty.call(prototype, 'tabIndex')) {
                    prototype = Object.getPrototypeOf(prototype);
                  }
                  const descriptor = Object.getOwnPropertyDescriptor(prototype, 'tabIndex');
                  let receiverRejected = false;
                  try { descriptor.get.call({}); } catch (error) { receiverRejected = error instanceof TypeError; }

                  button.setAttribute('tabindex', '  +0002');
                  const plusAndWhitespace = button.tabIndex === 2;
                  button.setAttribute('tabindex', '1trailing');
                  const digitPrefix = button.tabIndex === 1;
                  button.setAttribute('tabindex', '-7');
                  const negative = button.tabIndex === -7;
                  button.setAttribute('tabindex', '0');
                  const zero = button.tabIndex === 0;
                  button.setAttribute('tabindex', '2147483647');
                  const longMaximum = button.tabIndex === 2147483647;
                  button.setAttribute('tabindex', '-2147483648');
                  const longMinimum = button.tabIndex === -2147483648;
                  button.setAttribute('tabindex', '2147483648');
                  const positiveOverflowUsesDefault = button.tabIndex === 0;
                  button.setAttribute('tabindex', '-2147483649');
                  const negativeOverflowUsesDefault = button.tabIndex === 0;
                  button.setAttribute('tabindex', '\u000b2');
                  const verticalTabIsNotHtmlWhitespace = button.tabIndex === 0;
                  button.setAttribute('tabindex', 'not-an-integer');
                  const invalidUsesDefault = button.tabIndex === 0;
                  button.tabIndex = -1.9;
                  const longSetterTruncates = button.tabIndex === -1 && button.getAttribute('tabindex') === '-1';
                  button.tabIndex = 4294967299;
                  const longSetterWraps = button.tabIndex === 3 && button.getAttribute('tabindex') === '3';
                  button.tabIndex = NaN;
                  const longSetterCoercesNaN = button.tabIndex === 0 && button.getAttribute('tabindex') === '0';
                  button.removeAttribute('tabindex');
                  const missingUsesDefault = button.tabIndex === 0;
                  generic.setAttribute('tabindex', '2147483648');

                  return defaults && generic.tabIndex === -1 && firstSummary.tabIndex === 0 &&
                    secondSummary.tabIndex === -1 && plusAndWhitespace && digitPrefix && negative && zero &&
                    longMaximum && longMinimum && positiveOverflowUsesDefault && negativeOverflowUsesDefault &&
                    verticalTabIsNotHtmlWhitespace && invalidUsesDefault && longSetterTruncates &&
                    longSetterWraps && longSetterCoercesNaN && missingUsesDefault &&
                    generic.tabIndex === -1 && typeof descriptor.get === 'function' &&
                    typeof descriptor.set === 'function' && receiverRejected;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "tabIndex reflects HTML defaults, signed-long parsing and WebIDL setter conversion; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn element_tab_index_wrappers_are_generation_bound() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.savedTabIndexTarget = document.querySelector('button'); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        let document = runtime.take_document().expect("document is returned");
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  try { void savedTabIndexTarget.tabIndex; return false; } catch (error) {
                    return error instanceof TypeError;
                  }
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "tabIndex rejects a wrapper from the previous document generation; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn active_selectors_follow_the_owner_element_and_its_ancestors_across_dom_methods() {
        let mut document = Document::new();
        let main = document
            .create_element("main", vec![Attribute::new("id", "main")])
            .expect("main fits the fixture");
        let section = document
            .create_element("section", vec![Attribute::new("id", "section")])
            .expect("section fits the fixture");
        let button = document
            .create_element("button", vec![Attribute::new("id", "button")])
            .expect("button fits the fixture");
        let aside = document
            .create_element("aside", vec![Attribute::new("id", "aside")])
            .expect("aside fits the fixture");
        let detached = document
            .create_element("aside", vec![Attribute::new("id", "detached")])
            .expect("detached element fits the fixture");
        document
            .append_child(document.root(), main)
            .expect("main is detached");
        document
            .append_child(main, section)
            .expect("section is detached");
        document
            .append_child(section, button)
            .expect("button is detached");
        document
            .append_child(main, aside)
            .expect("aside is detached");
        let document_root = document.root();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.set_document_active_target(Some(document_root)),
            Err(DocumentBindingError::WrongNodeKind)
        );
        assert_eq!(
            runtime.set_document_active_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  return document.querySelector(':AcTiVe') === null &&
                    document.querySelectorAll(':active').length === 0 &&
                    main.querySelector(':active') === null &&
                    main.querySelectorAll(':active').length === 0 &&
                    main.matches(':active') === false &&
                    main.closest(':active') === null &&
                    document.querySelectorAll(':not(:active)').length === 4 &&
                    (() => { try { document.querySelector(':active::before'); } catch (error) { return error.name === 'SyntaxError'; } return false; })();
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":active is valid without an owner target and invalid selector syntax still fails; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_active_target(Some(button))
            .expect("the owner supplies a connected active element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const section = document.querySelector('#section');
                  const button = document.querySelector('#button');
                  const aside = document.querySelector('#aside');
                  globalThis.activeSnapshot = document.querySelectorAll(':active');
                  return activeSnapshot.length === 3 &&
                    activeSnapshot[0] === main && activeSnapshot[1] === section && activeSnapshot[2] === button &&
                    document.querySelector(':active') === main &&
                    document.querySelectorAll(':not(:active)').length === 1 &&
                    document.querySelector(':not(:active)') === aside &&
                    main.querySelector(':active') === section &&
                    main.querySelectorAll(':active').length === 2 &&
                    main.querySelectorAll(':not(:active)').length === 1 &&
                    main.matches(':active') && section.matches(':active') && button.matches(':active') &&
                    !aside.matches(':active') && button.closest(':active') === button &&
                    aside.closest(':active') === main &&
                    document.querySelectorAll(':active, #aside').length === 4;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":active matches the owner element and DOM element ancestors across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_active_target(Some(aside))
            .expect("the owner may move active state to another element");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const section = document.querySelector('#section');
                  const button = document.querySelector('#button');
                  const aside = document.querySelector('#aside');
                  return document.querySelectorAll(':active').length === 2 &&
                    document.querySelector(':active') === main &&
                    main.querySelector(':active') === aside &&
                    aside.matches(':active') && !button.matches(':active') &&
                    button.matches(':not(:active)') && button.closest(':active') === main &&
                    document.querySelectorAll(':not(:active)').length === 2 &&
                    document.querySelectorAll(':active, #aside').length === 2 &&
                    activeSnapshot.length === 3 && activeSnapshot[0] === main &&
                    activeSnapshot[1] === section && activeSnapshot[2] === button;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "active changes are live while querySelectorAll results remain static; exception: {:?}",
            runtime.last_exception_details()
        );

        assert_eq!(
            runtime.set_document_active_target(Some(detached)),
            Err(DocumentBindingError::InvalidNode)
        );
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':active').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "an invalid active update clears the previous owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_active_target(Some(button))
            .expect("active is restored before tree mutation");
        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#main');
                  const section = document.querySelector('#section');
                  main.removeChild(section);
                  const cleared = document.querySelectorAll(':active').length === 0 &&
                    section.matches(':active') === false;
                  main.appendChild(section);
                  return cleared && document.querySelectorAll(':active').length === 0;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            "removing the active subtree clears the owner target; exception: {:?}",
            runtime.last_exception_details()
        );

        runtime
            .set_document_active_target(Some(button))
            .expect("active is restored before document extraction");
        let document = runtime.take_document().expect("document is returned");
        assert_eq!(
            runtime.set_document_active_target(Some(button)),
            Err(DocumentBindingError::NoDocument)
        );
        runtime.bind_document(document).expect("document rebinds");
        assert_eq!(
            runtime.evaluate("document.querySelectorAll(':active').length === 0"),
            Ok(ScriptValue::Boolean(true)),
            "document extraction and rebinding clear active; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn link_selectors_match_live_html_hyperlinks_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const makeElement = (tag, id, href) => {
                    const element = document.createElement(tag);
                    element.setAttribute('id', id);
                    if (href !== null) element.setAttribute('HREF', href);
                    return element;
                  };
                  const anchor = makeElement('a', 'empty-href', '');
                  const nested = document.createElement('span');
                  anchor.appendChild(nested);
                  const area = makeElement('area', 'area-link', 'map');
                  const noHrefAnchor = makeElement('a', 'no-href-anchor', null);
                  const noHrefArea = makeElement('area', 'no-href-area', null);
                  const unrelated = makeElement('div', 'unrelated-href', 'target');
                  main.appendChild(anchor);
                  main.appendChild(document.createTextNode('between links'));
                  main.appendChild(area);
                  main.appendChild(noHrefAnchor);
                  main.appendChild(noHrefArea);
                  main.appendChild(unrelated);

                  const snapshot = document.querySelectorAll(':link');
                  const initial =
                    document.querySelector('A:LiNk') === anchor &&
                    document.querySelectorAll(':link').length === 2 &&
                    snapshot[0] === anchor && snapshot[1] === area &&
                    main.querySelector('a:link') === anchor &&
                    main.querySelector('area:link') === area &&
                    main.querySelectorAll('A:link, AREA:LINK').length === 2 &&
                    document.querySelector('a:link + area:link') === area &&
                    anchor.matches(':link') && area.matches('AREA:LINK') &&
                    nested.closest(':link') === anchor &&
                    !noHrefAnchor.matches(':link') && !noHrefArea.matches(':link') &&
                    !unrelated.matches(':link');
                  const privacy =
                    document.querySelector(':ViSiTeD') === null &&
                    document.querySelectorAll(':visited').length === 0 &&
                    main.querySelector(':visited') === null &&
                    main.querySelectorAll(':visited').length === 0 &&
                    anchor.matches(':visited') === false &&
                    anchor.closest(':visited') === null &&
                    anchor.matches(':not(:visited)') &&
                    document.querySelectorAll('a:link:visited').length === 0 &&
                    document.querySelectorAll(':link, :visited').length === 2;

                  anchor.removeAttribute('href');
                  noHrefAnchor.setAttribute('href', '');
                  const live =
                    !anchor.matches(':link') && noHrefAnchor.matches(':link') &&
                    nested.closest(':link') === null &&
                    document.querySelectorAll(':link').length === 2 &&
                    document.querySelectorAll(':link')[0] === area &&
                    document.querySelectorAll(':link')[1] === noHrefAnchor &&
                    snapshot.length === 2 && snapshot[0] === anchor && snapshot[1] === area;
                  area.removeAttribute('HREF');
                  const removal = !area.matches(':link') &&
                    document.querySelectorAll(':link').length === 1 &&
                    document.querySelector(':link') === noHrefAnchor;
                  return initial && live && removal && privacy;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":link follows live href presence across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":link()",
            ":linking",
            ":visited()",
            ":visiteding",
            ":target()",
            ":targeting",
            ":any-link",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':link'.repeat(205))",
            "RangeError",
        );
    }

    #[test]
    fn not_selectors_match_live_simple_selector_negations_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const [first, second] = main.querySelectorAll('button');
                  const child = document.createElement('span');
                  first.appendChild(child);
                  const snapshot = main.querySelectorAll('button:not(.disabled)');
                  const checks = {
                    documentQueryOne: document.querySelector(':not(main)') === first,
                    documentQueryAll: document.querySelectorAll('button:not(.primary)').length === 1 &&
                      document.querySelectorAll('button:not(.primary)')[0] === second,
                    elementQueryOne: main.querySelector('button:not(.primary)') === second,
                    elementQueryAll: main.querySelectorAll('button:not(.disabled)').length === 2,
                    multipleNegations: first.matches('button:not(#other):not([data-state="missing"])'),
                    classRange: first.matches('button.action:not(.missing).primary'),
                    idRange: first.matches('button#shared:not(#other)#shared'),
                    attributeRange: first.matches('button[data-state="ready"]:not([data-missing])[data-empty]'),
                    typeAndUniversal: !first.matches(':not(button)') && main.matches(':not(button)') &&
                      !first.matches(':not(*)'),
                    rootAndEmpty: first.matches(':not(:empty)') && !main.matches(':not(:root)') &&
                      first.matches(':not(:root)'),
                    classAndLanguage: second.matches(':not(.primary)') &&
                      !first.matches(':not(:lang(en))') && second.matches(':not(:lang(en))'),
                    childPosition: second.matches(':not(:nth-child(1))') &&
                      !first.matches(':not(:nth-child(1))') &&
                      main.querySelectorAll('button:not(:nth-child(1))')[0] === second &&
                      first.matches(':not(:first-child)') === false &&
                      second.matches(':not(:first-child)'),
                    typePosition: second.matches(':not(:nth-of-type(1))') &&
                      !first.matches(':not(:nth-of-type(1))') &&
                      document.querySelectorAll('button:not(:nth-of-type(1))')[0] === second,
                    reversePosition: first.matches(':not(:nth-last-child(1))') &&
                      !second.matches(':not(:nth-last-child(1))') &&
                      first.matches(':not(:nth-last-of-type(1))') &&
                      !second.matches(':not(:nth-last-of-type(1))') &&
                      document.querySelectorAll('button:not(:nth-last-child(1))')[0] === first,
                    listAndCombinator: document.querySelector('main:not(.shell), button:not(.primary)') === second &&
                      second.matches('main > button:not(.primary)'),
                    closest: child.closest('button:not(.disabled)') === first,
                    snapshot: snapshot.length === 2 && snapshot[0] === first && snapshot[1] === second
                  };
                  const initial = Object.values(checks).every(Boolean);
                  first.setAttribute('data-label', 'left, (middle)');
                  const quoted = first.matches('button:not([data-label="other"])') &&
                    !first.matches('button:not([data-label="left, (middle)"])');
                  second.className = 'action disabled';
                  const live = !second.matches(':not(.disabled)') &&
                    main.querySelectorAll('button:not(.disabled)').length === 1 &&
                    snapshot.length === 2 && snapshot[1] === second;
                  return initial && quoted && live;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":not() should match its one supported simple selector across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":not()",
            ":not(.a.b)",
            ":not(div.foo)",
            ":not(.a, .b)",
            ":not(div > span)",
            ":not(::before)",
            ":not(:not(.nested))",
            ":not(.open",
            ":not(.valid), :not(.a, .b)",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':not(:empty)'.repeat(65))",
            "SyntaxError",
        );
    }

    #[test]
    fn empty_selectors_match_live_child_content_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const [first, second] = main.querySelectorAll('button');
                  const emptyTextElement = document.createElement('div');
                  const emptyTextNode = document.createTextNode('');
                  emptyTextElement.appendChild(emptyTextNode);
                  main.appendChild(emptyTextElement);
                  const whitespaceElement = document.createElement('div');
                  whitespaceElement.appendChild(document.createTextNode(' '));
                  main.appendChild(whitespaceElement);
                  const childElement = document.createElement('div');
                  childElement.appendChild(document.createElement('span'));
                  main.appendChild(childElement);
                  const adjacentEmpty = document.createElement('aside');
                  const adjacentTarget = document.createElement('button');
                  adjacentTarget.appendChild(document.createTextNode('target content'));
                  main.appendChild(adjacentEmpty);
                  main.appendChild(adjacentTarget);
                  const detached = document.createElement('aside');
                  const emptySnapshot = main.querySelectorAll('button:empty');
                  const initial = [
                    document.querySelector(':EMPTY') === first,
                    document.querySelectorAll('button:empty').length === 2,
                    main.querySelector('button:empty') === first,
                    main.querySelectorAll('button:empty')[1] === second,
                    first.matches('main > button:empty') &&
                      second.closest('main > button:empty') === second,
                    emptyTextElement.matches('div:EmPtY'),
                    !whitespaceElement.matches(':empty') && !childElement.matches(':empty'),
                    detached.matches(':empty') && detached.closest(':empty') === detached,
                    document.querySelector('aside:empty + button') === adjacentTarget &&
                      main.querySelectorAll('aside:empty ~ button').length === 1 &&
                      adjacentTarget.matches('aside:empty + button') &&
                      adjacentTarget.closest('aside:empty + button') === adjacentTarget,
                    emptySnapshot.length === 2 &&
                      emptySnapshot[0] === first && emptySnapshot[1] === second
                  ];
                  const liveText = document.createTextNode('');
                  first.appendChild(liveText);
                  const emptyTextAppend = first.matches(':empty');
                  liveText.nodeValue = 'content';
                  const textMutation = !first.matches(':empty') &&
                    main.querySelectorAll('button:empty').length === 1 &&
                    emptySnapshot[0] === first;
                  first.removeChild(liveText);
                  const textRemoval = first.matches(':empty');
                  const child = document.createElement('span');
                  second.appendChild(child);
                  const elementAppend = !second.matches(':empty');
                  second.removeChild(child);
                  const elementRemoval = second.matches(':empty');
                  emptyTextNode.nodeValue = '';
                  const zeroLengthTextMatches = emptyTextElement.matches(':empty');
                  emptyTextNode.nodeValue = ' ';
                  const whitespaceMutation = !emptyTextElement.matches(':empty');
                  emptyTextNode.nodeValue = '';
                  const restoredEmpty = emptyTextElement.matches(':empty');
                  const detachedText = document.createTextNode('detached content');
                  detached.appendChild(detachedText);
                  const detachedMutation = !detached.matches(':empty');
                  detached.removeChild(detachedText);
                  return initial.every(Boolean) && emptyTextAppend && textMutation &&
                    textRemoval && elementAppend && elementRemoval && zeroLengthTextMatches &&
                    whitespaceMutation && restoredEmpty && detachedMutation &&
                    detached.matches(':empty');
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":empty matches only elements without element or non-empty text children across all six DOM selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [
            ":",
            "::empty",
            ":empty()",
            ":emptying",
            "button:empty, :empty()",
        ] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':empty'.repeat(129))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':empty'.repeat(171))",
            "RangeError",
        );
    }

    #[test]
    fn root_selectors_match_the_current_document_element_across_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const documentNode = main.parentNode;
                  const leadingText = document.createTextNode('document text');
                  documentNode.insertBefore(leadingText, main);
                  const [first, second] = main.querySelectorAll('button');
                  const replacement = document.createElement('article');
                  documentNode.appendChild(replacement);
                  const detached = document.createElement('aside');
                  const detachedChild = document.createElement('span');
                  detached.appendChild(detachedChild);
                  const rootSnapshot = document.querySelectorAll(':root');
                  const initial = [
                    document.querySelector(':ROOT') === main,
                    document.querySelectorAll(':root').length === 1 && rootSnapshot[0] === main,
                    document.querySelector(':root, button') === main &&
                      document.querySelectorAll(':root, button').length === 3,
                    main.matches('main:root') && main.closest(':root') === main,
                    main.querySelector(':root') === null &&
                      main.querySelector(':root > button') === first &&
                      main.querySelectorAll(':root > button').length === 2,
                    first.matches(':root') === false && first.closest(':root') === main,
                    document.querySelector('main:root + article') === replacement &&
                      document.querySelectorAll('main:root ~ article').length === 1 &&
                      replacement.matches('main:root + article') &&
                      replacement.closest('main:root + article') === replacement,
                    !detached.matches(':root') && detached.closest(':root') === null &&
                      !detachedChild.matches(':root') && detachedChild.closest(':root') === null
                  ];
                  documentNode.removeChild(main);
                  documentNode.removeChild(replacement);
                  const noRoot = document.querySelector(':root') === null &&
                    document.querySelectorAll(':root').length === 0 &&
                    !main.matches(':root') &&
                    main.querySelectorAll(':root > button').length === 0 &&
                    first.closest(':root') === null &&
                    rootSnapshot.length === 1 && rootSnapshot[0] === main;
                  documentNode.appendChild(replacement);
                  const replacementRoot = document.querySelector(':root') === replacement &&
                    document.querySelectorAll(':root').length === 1 &&
                    replacement.matches(':root') && replacement.closest(':root') === replacement;
                  documentNode.appendChild(main);
                  const firstElementChildRemainsRoot =
                    document.querySelector(':root') === replacement && !main.matches(':root');
                  return initial.every(Boolean) && noRoot && replacementRoot &&
                    firstElementChildRemainsRoot;
                })()"#
            ),
            Ok(ScriptValue::Boolean(true)),
            ":root matches only the current document element across all six selector methods; exception: {:?}",
            runtime.last_exception_details()
        );

        for selector in [":", "::root", ":root()", ":rooting", ":root, :root()"] {
            assert_throws_named(
                &mut runtime,
                &format!("document.querySelector({selector:?})"),
                "SyntaxError",
            );
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':root'.repeat(129))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector(':root'.repeat(205))",
            "RangeError",
        );
    }

    #[test]
    fn selector_lists_are_bounded_and_shared_by_dom_query_apis() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('main');
                  const first = document.querySelector('#shared');
                  const second = document.querySelectorAll('button')[1];
                  const span = document.createElement('span');
                  span.setAttribute('data-label', 'red,blue');
                  first.appendChild(span);
                  const snapshot = document.querySelectorAll('button, span');
                  globalThis.selectorSnapshot = snapshot;
                  globalThis.selectorSnapshotSpan = span;
                  const all = document.querySelectorAll('button, #main, button');
                  const deduplicated = first.querySelectorAll('[data-label="red,blue"], span');
                  const exactTermLimit = Array(4).fill('#shared'.repeat(32)).join(',');
                  const checks = [
                    ['document first match', document.querySelector('button, #main') === main],
                    ['document list length', document.querySelectorAll('button, #shared').length === 2],
                    ['document list order', document.querySelectorAll('button, #shared')[0] === first && document.querySelectorAll('button, #shared')[1] === second],
                    ['union order and deduplication', all.length === 3 && all[0] === main && all[1] === first && all[2] === second],
                    ['element query excludes receiver', main.querySelector('button, #main') === first],
                    ['element list excludes receiver', main.querySelectorAll('button, #main').length === 2],
                    ['element first match', first.querySelector('span, button') === span],
                    ['quoted comma and deduplication', deduplicated.length === 1 && deduplicated[0] === span],
                    ['matches', main.matches('button, main') && span.matches('[data-label="red,blue"], em')],
                    ['closest', span.closest('main, button') === first && span.closest('span, main') === span],
                    ['aggregate term limit', document.querySelectorAll(exactTermLimit).length === 2],
                    ['branch limit', document.querySelectorAll(Array(8).fill('button').join(',')).length === 2],
                    ['static list tree order', snapshot.length === 3 && snapshot[1] === span && snapshot[2] === second]
                  ];
                  return checks.filter(([, ok]) => !ok).map(([name]) => name).join(',');
                })()"#
            ),
            Ok(ScriptValue::String(String::new())),
            "selector lists preserve tree order and scope, deduplicate results, and accept quoted commas"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('main'); const first = document.querySelector('#shared'); const span = first.querySelector('span'); first.removeChild(span); return document.querySelectorAll('button, span').length === 2 && main.querySelectorAll('button, main').length === 2 && selectorSnapshot.length === 3 && selectorSnapshot[1] === selectorSnapshotSpan; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "selector-list queries observe later mutations while existing lists remain static"
        );

        for selector in [",button", "button,", "button,,span"] {
            let expression = format!("document.querySelector({selector:?})");
            assert_throws_named(&mut runtime, &expression, "SyntaxError");
        }
        for expression in [
            "document.querySelector('button, > span')",
            "document.querySelectorAll('button, > span')",
            "document.querySelector('main').querySelector('button, > span')",
            "document.querySelector('main').querySelectorAll('button, > span')",
            "document.querySelector('button').matches('button, > span')",
            "document.querySelector('button').closest('button, > span')",
            "document.querySelector('> button')",
            "document.querySelectorAll('button >')",
            "document.querySelector('main').querySelector('button > > span')",
            "document.querySelector('main').querySelectorAll('button > > span')",
            "document.querySelector('button').matches('button > > span')",
            "document.querySelector('button').closest('button > > span')",
            "document.querySelector('button ~~ span')",
            "document.querySelectorAll('button ~~ span')",
            "document.querySelector('main').querySelector('button ~~ span')",
            "document.querySelector('main').querySelectorAll('button ~~ span')",
            "document.querySelector('button').matches('button ~~ span')",
            "document.querySelector('button').closest('button ~~ span')",
            "document.querySelector('button a b c d')",
            "document.querySelectorAll('button a b c d')",
            "document.querySelector('main').querySelector('button a b c d')",
            "document.querySelector('main').querySelectorAll('button a b c d')",
            "document.querySelector('button').matches('button a b c d')",
            "document.querySelector('button').closest('button a b c d')",
        ] {
            assert_throws_named(&mut runtime, expression, "SyntaxError");
        }
        assert_throws_named(
            &mut runtime,
            "document.querySelectorAll(Array(9).fill('button').join(','))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelectorAll(Array(5).fill('#x'.repeat(32)).join(','))",
            "SyntaxError",
        );
    }

    #[test]
    fn selector_combinators_match_dom_relations_and_scoped_queries() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_combinator_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r#"(() => {
                  const main = document.querySelector('#query-root');
                  const direct = document.querySelector('#direct');
                  const nested = document.querySelector('#nested');
                  const backtracking = document.querySelector('#backtracking');
                  const strictDescendants = main.querySelectorAll('main, button');
                  const overlapping = document.querySelectorAll('button, body main > button');
                  const mixedDepth = document.querySelectorAll('div > section span, body main > button');
                  const generalSiblings = main.querySelectorAll('#adjacent-before ~ aside');
                  const checks = [
                    ['document descendant and child', document.querySelector('body main > button') === direct],
                    ['ancestor above query root', main.querySelector('body main > button') === direct],
                    ['query root participates as ancestor', main.querySelector('main > section > button') === nested],
                    ['child combinator requires a direct child', main.querySelectorAll('main > button').length === 1 && main.querySelector('main > button') === direct],
                    ['mixed relations and whitespace', main.querySelector('body \t> main \n section > button') === nested],
                    ['all child relations', document.querySelector('body > main > section > button') === nested],
                    ['descendant backtracks to farther matching ancestor', document.querySelector('div > section span') === backtracking],
                    ['matches uses receiver as subject', direct.matches('body main > button') && !nested.matches('body main > button')],
                    ['closest checks each element subject', backtracking.closest('div > section span') === backtracking && nested.closest('body main section > button') === nested],
                    ['strict descendant filtering excludes query root', main.querySelector('main') === null && strictDescendants.length === 2 && strictDescendants[0] === direct && strictDescendants[1] === nested],
                    ['quoted combinator and comma stay in attribute value', main.querySelector('button[data-note="a > b, c"]') === direct],
                    ['query all deduplicates and preserves tree order', overlapping.length === 3 && overlapping[0] === direct && overlapping[1] === nested && overlapping[2] === document.querySelector('#outside')],
                    ['query one ignores branch order', document.querySelector('div > section span, body main > button') === direct],
                    ['mixed-depth branches stay tree ordered', mixedDepth.length === 2 && mixedDepth[0] === direct && mixedDepth[1] === backtracking],
                    ['adjacent selector skips text nodes', document.querySelector('#adjacent-before + #adjacent-target') === document.querySelector('#adjacent-target')],
                    ['adjacent selector composes with child and descendant prefixes', document.querySelector('body main > .adjacent-before + aside#adjacent-target') === document.querySelector('#adjacent-target')],
                    ['adjacent selector backtracks across farther descendant candidates', document.querySelector('#adjacent-far + section #sibling-backtrack-target') === document.querySelector('#sibling-backtrack-target')],
                    ['element query uses ancestors above its scope', main.querySelector('body main > .adjacent-before + #adjacent-target') === document.querySelector('#adjacent-target')],
                    ['element query excludes first child without a preceding element', main.querySelector('.adjacent-before + #direct') === null],
                    ['adjacent selector rejects a non-adjacent preceding element', main.querySelector('#adjacent-before + #adjacent-far') === null],
                    ['adjacent selector rejects a match under another parent', main.querySelector('#outside + #adjacent-target') === null],
                    ['general sibling skips text and matches a later element', document.querySelector('#adjacent-before ~ #adjacent-target') === document.querySelector('#adjacent-target')],
                    ['general sibling matches multiple preceding candidates', document.querySelector('aside ~ #adjacent-far') === document.querySelector('#adjacent-far')],
                    ['general sibling composes with child and descendant prefixes', document.querySelector('main > .adjacent-before ~ section #sibling-backtrack-target') === document.querySelector('#sibling-backtrack-target')],
                    ['general sibling rejects a later predecessor', main.querySelector('#adjacent-far ~ #adjacent-target') === null],
                    ['general sibling rejects a different parent', main.querySelector('#outside ~ #adjacent-target') === null],
                    ['query root uses preceding sibling context outside its scope', main.querySelector('.body-before ~ main > #direct') === direct],
                    ['general sibling matches receiver subject for matches and closest', document.querySelector('#adjacent-far').matches('main > #adjacent-before ~ #adjacent-far') && document.querySelector('#adjacent-far').closest('main > #adjacent-before ~ #adjacent-far') === document.querySelector('#adjacent-far')],
                    ['general sibling query all returns every later aside in tree order', generalSiblings.length === 3 && generalSiblings[0] === document.querySelector('#adjacent-target') && generalSiblings[1] === document.querySelector('#adjacent-gap') && generalSiblings[2] === document.querySelector('#adjacent-far')],
                    ['general sibling query all removes overlapping branch matches', main.querySelectorAll('#adjacent-before ~ aside, main > #adjacent-before ~ #adjacent-far').length === 3],
                    ['general sibling branches preserve query one branch independence', document.querySelector('#adjacent-far, #adjacent-before ~ #adjacent-far') === document.querySelector('#adjacent-far')],
                    ['query all deduplicates overlapping adjacent branches', document.querySelectorAll('#adjacent-before + #adjacent-target, body main > .adjacent-before + #adjacent-target').length === 1],
                    ['scoped query all keeps adjacent result in tree order', main.querySelectorAll('body main > .adjacent-before + #adjacent-target, #adjacent-before + #adjacent-target').length === 1],
                    ['matches evaluates the receiver in sibling context', document.querySelector('#adjacent-target').matches('body main > .adjacent-before + #adjacent-target')],
                    ['closest evaluates ancestor subjects in sibling context', (() => { const child = document.createElement('span'); nested.appendChild(child); return child.closest('aside.adjacent-prefix + button#nested') === nested; })()]
                  ];
                  return checks.filter(([, ok]) => !ok).map(([name]) => name).join(',');
                })()"#
            ),
            Ok(ScriptValue::String(String::new())),
            "descendant and child combinators preserve selector subjects, scoping and tree order; exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn selector_combinator_matching_handles_deep_trees_iteratively() {
        let mut document = Document::new();
        let main = document
            .create_element("main", Vec::new())
            .expect("main fits default document limits");
        document
            .append_child(document.root(), main)
            .expect("main is detached");
        let mut parent = main;
        for _ in 0..4_096 {
            let child = document
                .create_element("div", Vec::new())
                .expect("deep div fits default document limits");
            document
                .append_child(parent, child)
                .expect("deep div is detached");
            parent = child;
        }
        let target = document
            .create_element("button", vec![Attribute::new("id", "deep-target")])
            .expect("deep target fits default document limits");
        document
            .append_child(parent, target)
            .expect("deep target is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "(() => { const target = document.getElementById('deep-target'); const selector = 'main div div button#deep-target'; return document.querySelector(selector) === target && document.querySelectorAll(selector).length === 1 && document.querySelector('main').querySelector(selector) === target && target.matches(selector) && target.closest(selector) === target; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "query matching walks deep ancestry without native recursion"
        );
    }

    #[test]
    fn attribute_query_selectors_are_bounded_and_shared_by_dom_methods() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => { const main = document.querySelector('main'); const button = document.querySelector('button.action'); return document.querySelector('[DATA-state]') === button && document.querySelector('button.action[data-state="ready"]#shared') === button && main.querySelector('[ data-state = "ready" ]') === button && main.querySelector("[ data-state = 'ready' ]") === button && button.matches('[DATA-state="ready"]') && button.matches('[data-empty=""]') && !button.matches('[data-state="READY"]') && button.matches("[data-tokens ~= 'beta']") && button.matches('[data-tokens~="gamma"]') && button.matches('[data-tokens~="delta"]') && button.matches('[data-tokens~="omega"]') && button.matches('[data-tokens~="zeta"]') && !button.matches('[data-tokens~="alphabet"]') && button.matches('[data-vtab~="' + 'alpha' + String.fromCharCode(11) + 'beta"]') && !button.matches('[data-vtab~="beta"]') && button.matches('[data-unicode-space~="alpha' + String.fromCharCode(0x120) + 'beta"]') && !button.matches('[data-unicode-space~="beta"]') && button.matches('[lang|="en"]') && button.matches('[lang|="en-US"]') && !button.matches('[lang|="e"]') && button.matches('[data-path^="/images"]') && !button.matches('[data-path^="images"]') && button.matches('[data-path$="icon.svg"]') && !button.matches('[data-path$="icon"]') && button.matches('[data-path*="images/icon"]') && !button.matches('[data-path*="missing"]') && !button.matches('[data-empty~=""]') && !button.matches('[data-empty^=""]') && !button.matches('[data-empty$=""]') && !button.matches('[data-empty*=""]') && button.matches('[data-empty|=""]') && !button.matches('[missing]'); })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "document, subtree and receiver matching share presence and the bounded attribute operator subset; exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('main'); const button = document.querySelector('button.action'); button.setAttribute('data-live', 'alpha-beta'); return document.querySelector('[data-live^=\"alpha\"]') === button && main.querySelector('[data-live$=\"beta\"]') === button && button.matches('[data-live*=\"ha-be\"]') && button.matches('[data-live|=\"alpha\"]') && !button.matches('[data-live~=\"alpha\"]'); })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "all three APIs observe current attribute values for each operator"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const button = document.querySelector('button.action'); button.setAttribute('data-live', '-tail'); return button.matches('[data-live|=\"\"]') && !button.matches('[data-live^=\"\"]') && !button.matches('[data-live$=\"\"]') && !button.matches('[data-live*=\"\"]'); })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "empty substring operands only match the dash-match hyphen case"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('main'); const button = document.querySelector('button.action'); button.setAttribute('data-state', 'busy'); return document.querySelector('[data-state=\"busy\"]') === button && main.querySelector('[data-state=\"busy\"]') === button && button.matches('[DATA-state=\"busy\"]') && !button.matches('[data-state=\"ready\"]'); })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "all three APIs observe current attribute values"
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('main'); const button = document.querySelector('button.action'); button.removeAttribute('data-state'); return document.querySelector('[data-state]') === null && main.querySelector('[data-state]') === null && !button.matches('[data-state]') && button.matches('[data-empty]'); })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "all three APIs observe removed attributes while empty values remain present"
        );

        assert_eq!(
            runtime.evaluate("document.querySelector('[data-empty]'.repeat(32)) !== null"),
            Ok(ScriptValue::Boolean(true)),
            "32 fixed-capacity attribute terms parse and match"
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-empty]'.repeat(33))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-state=ready]')",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-state=\"ready]')",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-state=\"ready\" i]')",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-state! =\"ready\"]')",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-state~ =\"ready\"]')",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('[data-state=\"rea' + String.fromCharCode(92) + 'dy\"]')",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "document.querySelector('a'.repeat(1025))",
            "RangeError",
        );
    }

    #[test]
    fn element_closest_matches_the_receiver_then_nearest_element_ancestors() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => { const main = document.querySelector('main'); const button = document.querySelector('button.action'); const child = document.createElement('span'); child.className = 'ancestor'; button.className = 'action ancestor'; main.className = 'page ancestor'; button.appendChild(child); globalThis.closestMain = main; globalThis.closestButton = button; globalThis.closestChild = child; const select = document.createElement('select'); const option = document.createElement('option'); select.appendChild(option); globalThis.closestOption = option; globalThis.closestText = document.createTextNode('text'); return child.closest('.ancestor') === child && child.closest('#shared') === button && child.closest('.page') === main && child.closest('[data-state~="ready"]') === button && button.closest('.ancestor') === button && button.closest('body') === null && main.closest('main') === main && option.closest('select') === select && option.closest('option') === option && typeof closestText.closest === 'undefined'; })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "closest includes its receiver, selects the nearest ancestor and works on specialized wrappers; exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.evaluate(
                "closestChild.className = 'changed'; closestChild.closest('.ancestor') === closestButton && closestButton.setAttribute('data-live', 'ready-one') === undefined && closestChild.closest('[data-live|=\"ready\"]') === closestButton && closestButton.setAttribute('data-live', 'busy') === undefined && closestChild.closest('[data-live|=\"ready\"]') === null"
            ),
            Ok(ScriptValue::Boolean(true)),
            "closest observes current receiver and ancestor attributes"
        );
        assert_throws_named(&mut runtime, "closestChild.closest('')", "SyntaxError");
        assert_eq!(
            runtime.evaluate("closestChild.closest('span ~ button')"),
            Ok(ScriptValue::Null),
            "closest accepts general sibling syntax when no ancestor subject matches"
        );
        assert_throws_named(
            &mut runtime,
            "closestChild.closest('.item'.repeat(33))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "closestChild.closest('a'.repeat(1025))",
            "RangeError",
        );
        assert_throws_named(
            &mut runtime,
            "closestChild.closest(Symbol('selector'))",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "Object.getPrototypeOf(closestButton).closest.call(closestText, '*')",
            "TypeError",
        );

        runtime
            .bind_document(document_with_query_targets())
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "closestChild.closest('*')", "TypeError");
        assert_throws_named(&mut runtime, "closestOption.closest('*')", "TypeError");
    }

    #[test]
    fn element_matches_tests_only_the_current_receiver_element() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        let mut document = document_with_query_targets();
        let main = document
            .node(document.root())
            .and_then(|node| node.first_child())
            .expect("query fixture has a main element");
        let select = document
            .create_element("select", vec![Attribute::new("id", "match-select")])
            .expect("select fits document limits");
        let option = document
            .create_element("option", vec![Attribute::new("id", "match-option")])
            .expect("option fits document limits");
        document
            .append_child(select, option)
            .expect("option is detached");
        document
            .append_child(main, select)
            .expect("select is detached");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "(() => { const main = document.querySelector('#main'); const button = document.querySelector('#shared'); const generic = document.createElement('x-widget'); generic.setAttribute('id', 'generic'); generic.setAttribute('data-state', 'nested'); generic.className = 'custom token'; const select = document.querySelector('#match-select'); const option = document.querySelector('#match-option'); const text = document.createTextNode('text'); button.appendChild(generic); globalThis.matchMain = main; globalThis.matchButton = button; globalThis.matchGeneric = generic; globalThis.matchSelect = select; globalThis.matchOption = option; globalThis.matchText = text; return main.matches('MAIN') && main.matches('*') && main.matches('.page.shell#main') && !main.matches('section') && button.matches('BUTTON.action#shared') && !button.matches('.page') && !button.matches('x-widget') && !button.matches('[data-state=\"nested\"]') && generic.matches('X-WIDGET#generic.custom') && generic.matches('*') && !generic.matches('button') && select.matches('SELECT') && option.matches('option') && typeof text.matches === 'undefined'; })()"
            ),
            Ok(ScriptValue::Boolean(true)),
            "matches checks generic, name-reflecting, select and option element wrappers"
        );
        assert_eq!(
            runtime.evaluate(
                "matchButton.className = 'changed'; matchButton.setAttribute('id', 'fresh'); matchButton.matches('button.changed#fresh') && !matchButton.matches('.action') && !matchButton.matches('#shared') && matchMain.matches('.page')"
            ),
            Ok(ScriptValue::Boolean(true)),
            "matches observes current receiver attributes without changing the receiver"
        );
        assert_throws_named(
            &mut runtime,
            "Object.getPrototypeOf(matchButton).matches.call(matchText, '*')",
            "TypeError",
        );
        assert_throws_named(&mut runtime, "matchButton.matches('')", "SyntaxError");
        assert_eq!(
            runtime.evaluate("matchButton.matches('button ~ span')"),
            Ok(ScriptValue::Boolean(false)),
            "matches accepts general sibling syntax when the receiver does not match"
        );
        assert_throws_named(
            &mut runtime,
            "matchButton.matches('.item'.repeat(33))",
            "SyntaxError",
        );
        assert_throws_named(
            &mut runtime,
            "matchButton.matches('a'.repeat(1025))",
            "RangeError",
        );
        assert_throws_named(
            &mut runtime,
            "matchButton.matches(Symbol('selector'))",
            "TypeError",
        );

        runtime
            .bind_document(document_with_query_targets())
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "matchButton.matches('*')", "TypeError");
    }

    #[test]
    fn trusted_scripts_create_nodes_and_append_with_stable_wrapper_identity() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        let document = document_with_status("Ready");
        let revision = document.mutation_revision();
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.status = document.getElementById('status'); globalThis.created = document.createElement('SpAn'); globalThis.createdText = document.createTextNode('child'); status.appendChild(created) === created && created.appendChild(createdText) === createdText && status.firstChild.nextSibling === created && created.firstChild === createdText && created.nodeName === 'SPAN' && created.textContent === 'child'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision + 4),
            "two node creations and two successful insertions each advance the document revision"
        );

        let document = runtime.take_document().expect("document is returned");
        let status = NodeId::from_index(1).expect("fixture status node exists");
        let created = NodeId::from_index(3).expect("created element exists");
        let created_text = NodeId::from_index(4).expect("created text exists");
        assert_eq!(
            document.node(created).and_then(|node| node.parent()),
            Some(status)
        );
        assert_eq!(
            document.node(created).and_then(|node| node.first_child()),
            Some(created_text)
        );
        assert_eq!(
            document.node(created).map(|node| node.kind()),
            Some(&NodeKind::Element(acro_dom::ElementData {
                tag_name: "span".into(),
                attributes: Vec::new(),
            }))
        );
    }

    #[test]
    fn trusted_node_reverse_traversal_getters_follow_live_tree_links() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const status = document.getElementById('status');
                  const root = status.parentNode;
                  const text = status.firstChild;
                  const parent = document.createElement('section');
                  const empty = document.createElement('aside');
                  const single = document.createElement('p');
                  const only = document.createTextNode('only');
                  const first = document.createElement('i');
                  const middle = document.createElement('div');
                  const middleLeaf = document.createTextNode('leaf');
                  const middleTail = document.createTextNode('tail');
                  const last = document.createElement('b');
                  const inserted = document.createElement('u');
                  const replacement = document.createElement('strong');
                  single.appendChild(only);
                  middle.appendChild(middleLeaf);
                  middle.appendChild(middleTail);
                  parent.appendChild(first);
                  parent.appendChild(middle);
                  parent.appendChild(last);

                  const initial = root.nodeType === 9
                    && root.parentNode === null
                    && root.lastChild === status
                    && status.parentNode === root
                    && status.lastChild === text
                    && text.parentNode === status
                    && text.previousSibling === null
                    && parent.parentNode === null
                    && empty.lastChild === null
                    && single.lastChild === only
                    && only.parentNode === single
                    && first.previousSibling === null
                    && middle.previousSibling === first
                    && last.previousSibling === middle
                    && parent.lastChild === last
                    && parent.lastChild === parent.lastChild;

                  parent.insertBefore(inserted, middle);
                  const insertedOrder = middle.previousSibling === inserted
                    && inserted.previousSibling === first;
                  parent.removeChild(inserted);
                  const removedOrder = middle.previousSibling === first;
                  parent.replaceChild(replacement, middle);
                  const replacedOrder = replacement.previousSibling === first
                    && last.previousSibling === replacement
                    && parent.lastChild === last
                    && middle.parentNode === null
                    && middle.previousSibling === null
                    && middle.firstChild === middleLeaf
                    && middleLeaf.parentNode === middle
                    && middleTail.previousSibling === middleLeaf;
                  return initial && insertedOrder && removedOrder && replacedOrder;
                })()"###,
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn trusted_node_reverse_traversal_rejects_wrong_and_stale_receivers() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.retainedText = document.getElementById('status').firstChild; globalThis.parentGetter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(retainedText)), 'parentNode').get; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "parentGetter.call({})", "TypeError");

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "retainedText.parentNode", "TypeError");
        assert_throws_named(&mut runtime, "retainedText.lastChild", "TypeError");
        assert_throws_named(&mut runtime, "retainedText.previousSibling", "TypeError");
    }

    #[test]
    fn trusted_node_contains_is_inclusive_and_covers_detached_trees() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        let result = runtime.evaluate(
            r###"(() => {
                  const status = document.getElementById('status');
                  const root = status.parentNode;
                  const text = status.firstChild;
                  const detached = document.createElement('section');
                  const leaf = document.createTextNode('leaf');
                  detached.appendChild(leaf);
                  return root.contains(root)
                    && root.contains(status)
                    && status.contains(status)
                    && status.contains(text)
                    && !text.contains(status)
                    && !root.contains(detached)
                    && detached.contains(detached)
                    && detached.contains(leaf)
                    && !root.contains(null)
                    && !root.contains(undefined);
                })()"###,
        );
        assert_eq!(
            result,
            Ok(ScriptValue::Boolean(true)),
            "exception details: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn trusted_node_contains_tracks_live_tree_changes_and_deep_chains() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const parent = document.createElement('main');
                  const other = document.createElement('aside');
                  const child = document.createElement('section');
                  const leaf = document.createTextNode('leaf');
                  const inserted = document.createElement('i');
                  const replacement = document.createElement('b');
                  child.appendChild(leaf);
                  parent.appendChild(child);
                  const initial = parent.contains(leaf) && !other.contains(leaf);
                  parent.insertBefore(inserted, child);
                  const insertedState = parent.contains(inserted) && parent.contains(leaf);
                  parent.removeChild(child);
                  const removedState = !parent.contains(child) && !parent.contains(leaf)
                    && child.contains(leaf);
                  other.appendChild(child);
                  const attachedState = other.contains(child) && other.contains(leaf);
                  parent.replaceChild(replacement, inserted);
                  const replacedState = parent.contains(replacement) && !parent.contains(inserted);

                  const deepRoot = document.createElement('span');
                  let deepLeaf = deepRoot;
                  for (let index = 0; index < 2048; index++) {
                    const next = document.createElement('span');
                    deepLeaf.appendChild(next);
                    deepLeaf = next;
                  }
                  return initial && insertedState && removedState && attachedState
                    && replacedState && deepRoot.contains(deepLeaf)
                    && deepLeaf.contains(deepLeaf) && !deepLeaf.contains(deepRoot);
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn trusted_node_contains_checks_arguments_receivers_and_generation() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.containsNode = document.getElementById('status'); globalThis.containsMethod = containsNode.contains; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "containsNode.contains()", "TypeError");
        assert_throws_named(&mut runtime, "containsNode.contains({})", "TypeError");
        assert_throws_named(
            &mut runtime,
            "containsNode.contains(Symbol('node'))",
            "TypeError",
        );
        assert_throws_named(&mut runtime, "containsMethod.call({}, null)", "TypeError");

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "containsNode.contains(null)", "TypeError");
    }

    #[test]
    fn trusted_node_is_connected_tracks_live_document_ancestry() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const status = document.getElementById('status');
                  const root = status.parentNode;
                  const text = status.firstChild;
                  const detached = document.createElement('section');
                  const leaf = document.createTextNode('leaf');
                  detached.appendChild(leaf);
                  const initial = root.isConnected && status.isConnected && text.isConnected
                    && !detached.isConnected && !leaf.isConnected;

                  status.appendChild(detached);
                  const attached = detached.isConnected && leaf.isConnected;
                  const replacement = document.createElement('strong');
                  status.replaceChild(replacement, detached);
                  const replaced = replacement.isConnected && !detached.isConnected
                    && !leaf.isConnected;
                  status.removeChild(replacement);
                  return initial && attached && replaced && !replacement.isConnected;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn trusted_node_is_connected_rejects_wrong_and_stale_receivers() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.connectedText = document.getElementById('status').firstChild; globalThis.isConnectedGetter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(connectedText)), 'isConnected').get; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "isConnectedGetter.call({})", "TypeError");

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "connectedText.isConnected", "TypeError");
    }

    #[test]
    fn trusted_node_parent_element_tracks_immediate_element_parent() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const status = document.getElementById('status');
                  const root = status.parentNode;
                  const text = status.firstChild;
                  const detached = document.createElement('section');
                  const leaf = document.createTextNode('leaf');
                  detached.appendChild(leaf);
                  const initial = root.parentElement === null
                    && status.parentElement === null
                    && text.parentElement === status
                    && detached.parentElement === null
                    && leaf.parentElement === detached;

                  status.appendChild(detached);
                  const attached = detached.parentElement === status;
                  const replacement = document.createElement('strong');
                  status.replaceChild(replacement, detached);
                  const replaced = replacement.parentElement === status
                    && detached.parentElement === null
                    && leaf.parentElement === detached;
                  status.removeChild(replacement);
                  return initial && attached && replaced
                    && replacement.parentElement === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn trusted_node_parent_element_rejects_wrong_and_stale_receivers() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.parentElementText = document.getElementById('status').firstChild; globalThis.parentElementGetter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(parentElementText)), 'parentElement').get; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "parentElementGetter.call({})", "TypeError");

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "parentElementText.parentElement", "TypeError");
    }

    #[test]
    fn trusted_node_has_child_nodes_tracks_live_child_links() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const status = document.getElementById('status');
                  const root = status.parentNode;
                  const text = status.firstChild;
                  const detached = document.createElement('section');
                  const first = document.createTextNode('first');
                  const replacement = document.createTextNode('replacement');
                  const initial = root.hasChildNodes()
                    && status.hasChildNodes()
                    && !text.hasChildNodes()
                    && !detached.hasChildNodes();

                  detached.appendChild(first);
                  const appended = detached.hasChildNodes() && !first.hasChildNodes();
                  detached.replaceChild(replacement, first);
                  const replaced = detached.hasChildNodes()
                    && !first.hasChildNodes()
                    && !replacement.hasChildNodes();
                  detached.removeChild(replacement);
                  return initial && appended && replaced && !detached.hasChildNodes();
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn trusted_node_has_child_nodes_rejects_wrong_and_stale_receivers() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.hasChildNodesText = document.getElementById('status').firstChild; globalThis.hasChildNodesMethod = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(hasChildNodesText)), 'hasChildNodes').value; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "hasChildNodesMethod.call({})", "TypeError");

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(
            &mut runtime,
            "hasChildNodesText.hasChildNodes()",
            "TypeError",
        );
    }

    #[test]
    fn trusted_node_owner_document_covers_connected_and_detached_nodes() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(document.getElementById('status').firstChild)), 'ownerDocument').enumerable"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(document.getElementById('status').firstChild)), 'ownerDocument').configurable"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(document.getElementById('status').firstChild)), 'ownerDocument').set === undefined"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const descriptor = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(document.getElementById('status').firstChild)), 'hasChildNodes'); return typeof descriptor.value === 'function' && descriptor.writable && descriptor.enumerable && descriptor.configurable; })()"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "Object.isExtensible(Object.getPrototypeOf(document.getElementById('status').firstChild))"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const status = document.getElementById('status');
                  const documentNode = status.parentNode;
                  const text = status.firstChild;
                  const detached = document.createElement('section');
                  const detachedText = document.createTextNode('detached');
                  detached.appendChild(detachedText);
                  return documentNode.ownerDocument === null
                    && status.ownerDocument === documentNode
                    && text.ownerDocument === documentNode
                    && detached.ownerDocument === documentNode
                    && detachedText.ownerDocument === documentNode;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn trusted_node_owner_document_rejects_wrong_and_stale_receivers() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.ownerDocumentText = document.getElementById('status').firstChild; globalThis.ownerDocumentGetter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(ownerDocumentText)), 'ownerDocument').get; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "ownerDocumentGetter.call({})", "TypeError");

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "ownerDocumentText.ownerDocument", "TypeError");
    }

    #[test]
    fn trusted_node_value_follows_text_and_non_text_node_semantics() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const element = document.getElementById('status');
                  const text = element.firstChild;
                  const documentNode = element.parentNode;
                  const descriptor = Object.getOwnPropertyDescriptor(
                    Object.getPrototypeOf(Object.getPrototypeOf(text)), 'nodeValue'
                  );
                  return text.nodeValue === 'Ready'
                    && element.nodeValue === null
                    && documentNode.nodeValue === null
                    && descriptor.enumerable
                    && descriptor.configurable
                    && typeof descriptor.get === 'function'
                    && typeof descriptor.set === 'function';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );

        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "globalThis.nodeValueConversions = 0; globalThis.status = document.getElementById('status'); status.firstChild.nodeValue = { toString() { nodeValueConversions++; return 'converted'; } }; status.firstChild.nodeValue === 'converted' && nodeValueConversions === 1"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let converted_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(converted_revision, initial_revision + 1);

        assert_eq!(
            runtime.evaluate(
                "status.firstChild.nodeValue = 'converted'; status.firstChild.nodeValue === 'converted'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(converted_revision)
        );

        assert_eq!(
            runtime
                .evaluate("status.firstChild.nodeValue = null; status.firstChild.nodeValue === ''"),
            Ok(ScriptValue::Boolean(true))
        );
        let empty_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(empty_revision, converted_revision + 1);
        assert_eq!(
            runtime.evaluate(
                "status.firstChild.nodeValue = undefined; status.firstChild.nodeValue === ''"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(empty_revision)
        );

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const element = document.getElementById('status');
                  const documentNode = element.parentNode;
                  let conversions = 0;
                  const value = { toString() { conversions++; return 'ignored'; } };
                  element.nodeValue = value;
                  documentNode.nodeValue = value;
                  let large = 'x';
                  while (large.length < 1_048_577) large += large;
                  element.nodeValue = large;
                  documentNode.nodeValue = large;
                  return conversions === 2
                    && element.nodeValue === null
                    && documentNode.nodeValue === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(empty_revision)
        );
    }

    #[test]
    fn trusted_node_value_rejects_invalid_receivers_and_preserves_payload_limits() {
        let limits = ScriptLimits::new(
            16 * 1024 * 1024,
            256 * 1024,
            256 * 1024,
            64 * 1024,
            1_000_000,
        )
        .expect("test runtime limits are valid");
        let mut runtime = ScriptRuntime::new(limits).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.nodeValueText = document.getElementById('status').firstChild; globalThis.nodeValueDescriptor = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Object.getPrototypeOf(nodeValueText)), 'nodeValue'); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(
            &mut runtime,
            "nodeValueText.nodeValue = Symbol('value')",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "document.getElementById('status').nodeValue = Symbol('value')",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "nodeValueText.nodeValue = { [Symbol.toPrimitive]() { return Symbol('value'); } }",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('status').nodeValue = '\\uD800'; true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(
            &mut runtime,
            "nodeValueText.nodeValue = '\\uD800'",
            "NotSupportedError",
        );
        assert_throws_named(
            &mut runtime,
            "nodeValueDescriptor.get.call({})",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "nodeValueDescriptor.set.call({}, 'value')",
            "TypeError",
        );

        let before_per_call_failure = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "let oversized = 'x'; while (oversized.length < 1_048_577) oversized += oversized; nodeValueText.nodeValue = oversized"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        assert!(
            runtime
                .last_exception_details()
                .and_then(|details| details.message())
                .is_some_and(|message| message.contains("per-call byte limit"))
        );
        assert_eq!(
            runtime.evaluate("nodeValueText.nodeValue"),
            Ok(ScriptValue::String("Ready".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_per_call_failure)
        );

        let mut limited = Document::with_limits(DocumentLimits {
            max_nodes: 3,
            max_string_payload_bytes: 12,
            ..DocumentLimits::default()
        })
        .expect("custom document limits are valid");
        let element = limited
            .create_element("div", vec![Attribute::new("id", "x")])
            .expect("element fits the string payload limit");
        let text = limited
            .create_text("ab")
            .expect("text fits the string payload limit");
        limited
            .append_child(limited.root(), element)
            .expect("element is detached");
        limited
            .append_child(element, text)
            .expect("text is detached");
        runtime
            .bind_document(limited)
            .expect("limited document binds");
        let before_aggregate_failure = runtime
            .with_document(|document| document.mutation_revision())
            .expect("limited document is bound");
        assert_throws_named(
            &mut runtime,
            "document.getElementById('x').firstChild.nodeValue = '1234567'",
            "TypeError",
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('x').firstChild.nodeValue"),
            Ok(ScriptValue::String("ab".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_aggregate_failure)
        );

        runtime
            .bind_document(document_with_status("Replacement"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "nodeValueText.nodeValue", "TypeError");
        assert_throws_named(
            &mut runtime,
            "nodeValueText.nodeValue = 'stale'",
            "TypeError",
        );
    }

    #[test]
    fn trusted_node_creation_uses_dom_string_conversion_and_checks_arguments() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = 0; const text = document.createTextNode({ toString() { calls++; return 'converted'; } }); const astralText = document.createTextNode('😀'); const element = document.createElement(undefined); const colon = document.createElement(':local'); const unicode = document.createElement('éclair'); text.data === 'converted' && astralText.data === '😀' && element.nodeName === 'UNDEFINED' && colon.nodeName === ':LOCAL' && unicode.nodeName === 'éCLAIR' && calls === 1"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let before_unpaired_surrogates = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_throws_named(
            &mut runtime,
            r#"document.createTextNode("\uD800")"#,
            "NotSupportedError",
        );
        assert_throws_named(
            &mut runtime,
            r#"document.createElement("x\uD800")"#,
            "NotSupportedError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_unpaired_surrogates),
            "unsupported unpaired surrogates fail before allocating a node or advancing revision"
        );
        assert_throws_named(&mut runtime, "document.createElement()", "TypeError");
        assert_throws_named(&mut runtime, "document.createTextNode()", "TypeError");
        assert_throws_named(
            &mut runtime,
            "document.createElement(Symbol('tag'))",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "document.createTextNode(Symbol('text'))",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "document.getElementById('status').appendChild()",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "document.createElement('invalid tag')",
            "InvalidCharacterError",
        );
        assert_throws_named(
            &mut runtime,
            "document.createElement('span', {})",
            "NotSupportedError",
        );
    }

    #[test]
    fn append_child_rejects_text_parents_and_stale_generations_atomically() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.status = document.getElementById('status'); globalThis.detached = document.createTextNode('child'); globalThis.attached = document.createElement('span'); status.appendChild(attached); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let before_text_parent = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_throws_named(
            &mut runtime,
            "status.firstChild.appendChild(detached)",
            "HierarchyRequestError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_text_parent),
            "a rejected text parent leaves the document revision unchanged"
        );

        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate("globalThis.newChild = document.createTextNode('new'); true"),
            Ok(ScriptValue::Boolean(true))
        );
        let before_stale_append = runtime
            .with_document(|document| document.mutation_revision())
            .expect("replacement document remains bound");
        assert_throws_named(&mut runtime, "attached.appendChild(newChild)", "TypeError");
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_stale_append),
            "a handle from the previous generation cannot mutate the replacement document"
        );
    }

    #[test]
    fn append_child_moves_attached_nodes_and_preserves_wrapper_identity() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const root = document.querySelector('#main');
                  globalThis.source = document.createElement('section');
                  globalThis.destination = document.createElement('aside');
                  globalThis.before = document.createElement('i');
                  globalThis.moving = document.createElement('span');
                  globalThis.after = document.createElement('b');
                  globalThis.destinationFirst = document.createElement('strong');
                  globalThis.nested = document.createTextNode('nested');
                  root.appendChild(source);
                  root.appendChild(destination);
                  source.appendChild(before);
                  source.appendChild(moving);
                  source.appendChild(after);
                  moving.appendChild(nested);
                  destination.appendChild(destinationFirst);
                  return true;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );

        let before_move = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate(
                "destination.appendChild(moving) === moving && source.firstChild === before && before.nextSibling === after && after.nextSibling === null && destination.firstChild === destinationFirst && destinationFirst.nextSibling === moving && moving.parentNode === destination && moving.firstChild === nested"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_move + 1),
            "reparenting advances one mutation revision"
        );

        let before_cycle = before_move + 1;
        assert_throws_named(
            &mut runtime,
            "moving.appendChild(destination)",
            "HierarchyRequestError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_cycle),
            "a rejected cycle leaves the mutation revision unchanged"
        );
        assert_throws_named(
            &mut runtime,
            "source.insertBefore(moving, null)",
            "HierarchyRequestError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_cycle),
            "insertBefore retains its detached-node-only limit"
        );

        let before_reorder = before_move + 1;
        assert_eq!(
            runtime.evaluate(
                "destination.appendChild(destinationFirst) === destinationFirst && destination.firstChild === moving && moving.nextSibling === destinationFirst && destination.lastChild === destinationFirst"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_reorder + 1),
            "same-parent append moves the child to the end"
        );

        assert_eq!(
            runtime.evaluate("destination.appendChild(destinationFirst) === destinationFirst"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_reorder + 1),
            "appending the last child leaves the tree revision unchanged"
        );
    }

    #[test]
    fn element_replace_children_replaces_all_children_atomically() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.main = document.querySelector('#main');
                  globalThis.parent = document.createElement('div');
                  globalThis.oldFirst = document.createElement('span');
                  oldFirst.className = 'replace-old';
                  globalThis.oldNested = document.createTextNode('retained subtree');
                  oldFirst.appendChild(oldNested);
                  globalThis.oldLast = document.createTextNode('old last');
                  parent.appendChild(oldFirst);
                  parent.appendChild(oldLast);
                  main.appendChild(parent);
                  globalThis.oldSnapshot = document.querySelectorAll('.replace-old');
                  globalThis.replacement = document.createElement('article');
                  replacement.className = 'replace-new';
                  globalThis.replacementText = document.createTextNode('replacement');
                  replacement.appendChild(replacementText);
                  globalThis.finalText = document.createTextNode('final text');
                  globalThis.detachedParent = document.createElement('section');
                  globalThis.detachedOld = document.createElement('i');
                  detachedParent.appendChild(detachedOld);
                  globalThis.detachedNew = document.createElement('b');
                  const prototype = Object.getPrototypeOf(parent);
                  const descriptor = Object.getOwnPropertyDescriptor(prototype, 'replaceChildren');
                  return typeof parent.replaceChildren === 'function'
                    && parent.replaceChildren.length === 0
                    && descriptor.value === parent.replaceChildren
                    && typeof main.parentNode.replaceChildren === 'undefined'
                    && typeof oldLast.replaceChildren === 'undefined';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "replaceChildren is available only on Elements with zero function length"
        );

        let focused = runtime
            .with_document(|document| {
                document
                    .node_ids()
                    .find(|id| {
                        document
                            .get_element_attribute_value(*id, "id")
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("shared")
                    })
                    .expect("the fixture has a focus target")
            })
            .expect("document remains bound");
        let removed_focus = runtime
            .with_document(|document| {
                document
                    .node_ids()
                    .find(|id| {
                        document
                            .get_element_attribute_value(*id, "class")
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("replace-old")
                    })
                    .expect("the replaced subtree has a focusable element")
            })
            .expect("document remains bound");
        runtime
            .set_document_focus_target(Some(removed_focus))
            .expect("old child focus target is connected");
        let mut revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_eq!(
            runtime.evaluate("parent.replaceChildren(replacement) === undefined"),
            Ok(ScriptValue::Boolean(true))
        );
        revision += 1;
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "replacing multiple children advances the revision once"
        );
        assert_eq!(
            runtime.evaluate(
                r###"(() => parent.firstChild === replacement
                  && parent.lastChild === replacement
                  && replacement.firstChild === replacementText
                  && oldFirst.parentNode === null
                  && oldLast.parentNode === null
                  && oldFirst.firstChild === oldNested
                  && oldNested.parentNode === oldFirst
                  && oldSnapshot.length === 1
                  && oldSnapshot[0] === oldFirst
                  && document.querySelector('.replace-old') === null
                  && main.querySelector('.replace-new') === replacement
                  && document.querySelector(':focus') === null)()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "replacement preserves wrappers/subtrees, updates live queries and clears disconnected focus"
        );
        runtime
            .set_document_focus_target(Some(focused))
            .expect("unrelated fixture focus target remains connected");
        assert_eq!(
            runtime
                .evaluate("document.querySelector(':focus') === document.getElementById('shared')"),
            Ok(ScriptValue::Boolean(true)),
            "a connected focus target outside the replaced subtree remains interactive"
        );

        assert_eq!(
            runtime.evaluate("parent.replaceChildren() === undefined"),
            Ok(ScriptValue::Boolean(true)),
            "zero arguments clear the current children"
        );
        revision += 1;
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "clearing nonempty children advances the revision once"
        );
        assert_eq!(
            runtime.evaluate(
                "parent.firstChild === null && parent.lastChild === null && replacement.parentNode === null && replacement.firstChild === replacementText && parent.replaceChildren() === undefined"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "clearing an empty parent is a no-op"
        );

        assert_eq!(
            runtime.evaluate("parent.replaceChildren(finalText) === undefined"),
            Ok(ScriptValue::Boolean(true)),
            "one detached Text can replace children of an empty parent"
        );
        revision += 1;
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision)
        );
        assert_eq!(
            runtime.evaluate("detachedParent.replaceChildren(detachedNew) === undefined"),
            Ok(ScriptValue::Boolean(true)),
            "detached Element parents support replacement"
        );
        revision += 1;
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision)
        );
        assert_eq!(
            runtime.evaluate(
                "parent.firstChild === finalText && finalText.nextSibling === null && detachedParent.firstChild === detachedNew && detachedOld.parentNode === null && !detachedParent.isConnected && document.querySelector('.replace-new') === null"
            ),
            Ok(ScriptValue::Boolean(true)),
            "replacement handles Text and detached parents without leaking disconnected nodes into live queries"
        );
    }

    #[test]
    fn element_replace_children_rejects_unsupported_inputs_atomically() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.main = document.querySelector('#main');
                  globalThis.documentRoot = main.parentNode;
                  globalThis.parent = document.createElement('div');
                  globalThis.original = document.createElement('span');
                  globalThis.textNode = document.createTextNode('text');
                  parent.appendChild(original);
                  document.querySelector('#main').appendChild(parent);
                  globalThis.otherParent = document.createElement('aside');
                  globalThis.attached = document.createElement('b');
                  otherParent.appendChild(attached);
                  globalThis.candidate = document.createTextNode('detached');
                  globalThis.method = Object.getPrototypeOf(parent).replaceChildren;
                  return typeof documentRoot.replaceChildren === 'undefined'
                    && typeof textNode.replaceChildren === 'undefined';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "Document and Text wrappers do not expose replaceChildren"
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        for (expression, expected) in [
            ("parent.replaceChildren('text')", "TypeError"),
            ("parent.replaceChildren(candidate, attached)", "TypeError"),
            ("parent.replaceChildren({})", "TypeError"),
            (
                "parent.replaceChildren(document.querySelector('#main').parentNode)",
                "HierarchyRequestError",
            ),
            ("parent.replaceChildren(attached)", "HierarchyRequestError"),
            ("parent.replaceChildren(original)", "HierarchyRequestError"),
            ("method.call(textNode, candidate)", "TypeError"),
            ("method.call(documentRoot, candidate)", "TypeError"),
            ("method.call({}, candidate)", "TypeError"),
        ] {
            assert_eq!(
                runtime.evaluate(expression),
                Err(ScriptError::EvaluationFailed),
                "{expression} throws"
            );
            assert_eq!(
                runtime
                    .last_exception_details()
                    .and_then(|details| details.name()),
                Some(expected),
                "{expression} uses the expected error name"
            );
        }
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "rejected calls do not advance the mutation revision"
        );
        assert_eq!(
            runtime.evaluate(
                "parent.firstChild === original && original.parentNode === parent && attached.parentNode === otherParent && candidate.parentNode === null"
            ),
            Ok(ScriptValue::Boolean(true)),
            "rejected calls preserve old, attached and detached links"
        );

        runtime
            .evaluate(
                "globalThis.staleParent = parent; globalThis.staleCandidate = candidate; true",
            )
            .expect("stale wrappers are retained");
        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        runtime
            .evaluate("globalThis.freshParent = document.createElement('main'); true")
            .expect("fresh parent is prepared");
        let fresh_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_throws_named(&mut runtime, "staleParent.replaceChildren()", "TypeError");
        assert_throws_named(
            &mut runtime,
            "freshParent.replaceChildren(staleCandidate)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(fresh_revision),
            "stale receivers and arguments cannot mutate the replacement document"
        );
    }

    #[test]
    fn element_append_prepend_preserve_order_and_support_detached_parents() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.main = document.querySelector('#main');
                  globalThis.parent = document.createElement('div');
                  globalThis.originalElement = document.createElement('span');
                  globalThis.originalText = document.createTextNode('original');
                  parent.appendChild(originalElement);
                  parent.appendChild(originalText);
                  main.appendChild(parent);
                  globalThis.emptyParent = document.createElement('aside');
                  main.appendChild(emptyParent);
                  globalThis.detachedParent = document.createElement('section');
                  globalThis.prependedElement = document.createElement('b');
                  prependedElement.className = 'append-added';
                  globalThis.prependedText = document.createTextNode('prepended');
                  globalThis.appendedElement = document.createElement('i');
                  appendedElement.className = 'append-added';
                  globalThis.appendedText = document.createTextNode('appended');
                  globalThis.emptyPrependedText = document.createTextNode('first in empty parent');
                  globalThis.emptyAppendedElement = document.createElement('u');
                  emptyAppendedElement.className = 'append-added';
                  globalThis.detachedAppendedElement = document.createElement('strong');
                  detachedAppendedElement.className = 'append-added';
                  globalThis.detachedPrependedText = document.createTextNode('detached first');
                  const prototype = Object.getPrototypeOf(parent);
                  const appendDescriptor = Object.getOwnPropertyDescriptor(prototype, 'append');
                  const prependDescriptor = Object.getOwnPropertyDescriptor(prototype, 'prepend');
                  return typeof parent.append === 'function'
                    && typeof parent.prepend === 'function'
                    && parent.append.length === 0
                    && parent.prepend.length === 0
                    && appendDescriptor.value === parent.append
                    && prependDescriptor.value === parent.prepend
                    && typeof document.append === 'undefined'
                    && typeof document.prepend === 'undefined'
                    && typeof originalText.append === 'undefined'
                    && typeof originalText.prepend === 'undefined';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "append and prepend are available only on Element wrappers with zero function length"
        );
        let focused = runtime
            .with_document(|document| {
                document
                    .node_ids()
                    .find(|id| {
                        document
                            .get_element_attribute_value(*id, "id")
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("shared")
                    })
                    .expect("the fixture has a focused element")
            })
            .expect("document remains bound");
        runtime
            .set_document_focus_target(Some(focused))
            .expect("fixture focus target is connected");
        runtime
            .evaluate("globalThis.appendFocusSnapshot = document.querySelectorAll(':focus'); true")
            .expect("focus selector snapshot is captured");
        let mut revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_eq!(
            runtime.evaluate("parent.append() === undefined && parent.prepend() === undefined"),
            Ok(ScriptValue::Boolean(true)),
            "zero-argument calls return undefined"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "zero-argument calls do not advance the revision"
        );
        for (expression, description) in [
            (
                "parent.prepend(prependedElement)",
                "prepend an Element before the current first child",
            ),
            (
                "parent.prepend(prependedText)",
                "prepend Text before the new first child",
            ),
            (
                "parent.append(appendedElement)",
                "append an Element after the current last child",
            ),
            (
                "parent.append(appendedText)",
                "append Text after the new last child",
            ),
            (
                "emptyParent.prepend(emptyPrependedText)",
                "prepend to an empty Element",
            ),
            (
                "emptyParent.append(emptyAppendedElement)",
                "append after the first child of the formerly empty Element",
            ),
            (
                "detachedParent.append(detachedAppendedElement)",
                "append to an empty detached Element",
            ),
            (
                "detachedParent.prepend(detachedPrependedText)",
                "prepend to a detached Element",
            ),
        ] {
            assert_eq!(
                runtime.evaluate(expression),
                Ok(ScriptValue::Undefined),
                "{description}"
            );
            revision += 1;
            assert_eq!(
                runtime.with_document(|document| document.mutation_revision()),
                Ok(revision),
                "{description} advances the revision exactly once"
            );
        }

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const expectedParent = [
                    prependedText,
                    prependedElement,
                    originalElement,
                    originalText,
                    appendedElement,
                    appendedText
                  ];
                  let current = parent.firstChild;
                  for (const node of expectedParent) {
                    if (current !== node) return false;
                    current = current.nextSibling;
                  }
                  if (current !== null) return false;
                  return emptyParent.firstChild === emptyPrependedText
                    && emptyPrependedText.nextSibling === emptyAppendedElement
                    && emptyAppendedElement.nextSibling === null
                    && detachedParent.firstChild === detachedPrependedText
                    && detachedPrependedText.nextSibling === detachedAppendedElement
                    && detachedAppendedElement.nextSibling === null
                    && !detachedParent.isConnected
                    && main.querySelector('.append-added') === prependedElement
                    && main.querySelectorAll('.append-added').length === 3
                    && document.querySelector(':focus') === document.getElementById('shared')
                    && appendFocusSnapshot.length === 1
                    && appendFocusSnapshot[0] === document.querySelector(':focus');
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "Element append and prepend preserve order, detached trees, live selectors and focus"
        );
    }

    #[test]
    fn element_append_prepend_validate_unsupported_inputs_atomically() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const main = document.querySelector('#main');
                  globalThis.parent = document.createElement('div');
                  globalThis.originalText = document.createTextNode('original');
                  parent.appendChild(originalText);
                  main.appendChild(parent);
                  globalThis.otherParent = document.createElement('section');
                  globalThis.attached = document.createElement('span');
                  otherParent.appendChild(attached);
                  main.appendChild(otherParent);
                  globalThis.detachedElement = document.createElement('b');
                  globalThis.detachedText = document.createTextNode('detached');
                  globalThis.childNodeRoot = main.parentNode;
                  const prototype = Object.getPrototypeOf(parent);
                  globalThis.appendMethod = prototype.append;
                  globalThis.prependMethod = prototype.prepend;
                  return typeof childNodeRoot.append === 'undefined'
                    && typeof childNodeRoot.prepend === 'undefined';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "Document wrapper does not expose Element append/prepend"
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        for (expression, expected) in [
            ("parent.append('text')", "TypeError"),
            ("parent.prepend(detachedElement, detachedText)", "TypeError"),
            ("parent.append({})", "TypeError"),
            ("parent.append(childNodeRoot)", "HierarchyRequestError"),
            ("parent.prepend(childNodeRoot)", "HierarchyRequestError"),
            ("parent.append(attached)", "HierarchyRequestError"),
            ("parent.prepend(attached)", "HierarchyRequestError"),
            (
                "appendMethod.call(originalText, detachedElement)",
                "TypeError",
            ),
            (
                "prependMethod.call(childNodeRoot, detachedText)",
                "TypeError",
            ),
            ("appendMethod.call({}, detachedElement)", "TypeError"),
        ] {
            assert_throws_named(&mut runtime, expression, expected);
        }
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "unsupported operations leave the revision unchanged"
        );
        assert_eq!(
            runtime.evaluate(
                "parent.firstChild === originalText && originalText.nextSibling === null && attached.parentNode === otherParent && detachedElement.parentNode === null && detachedText.parentNode === null"
            ),
            Ok(ScriptValue::Boolean(true)),
            "rejected operations preserve existing and detached tree links"
        );

        runtime
            .evaluate(
                "globalThis.staleParent = parent; globalThis.staleArgument = detachedElement; true",
            )
            .expect("stale wrappers are retained");
        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        runtime
            .evaluate("globalThis.freshParent = document.createElement('aside'); true")
            .expect("fresh Element parent is prepared");
        let fresh_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("replacement document remains bound");
        assert_throws_named(&mut runtime, "staleParent.append()", "TypeError");
        assert_throws_named(
            &mut runtime,
            "freshParent.prepend(staleArgument)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(fresh_revision),
            "stale receivers and arguments cannot mutate the replacement document"
        );
    }

    #[test]
    fn remove_child_returns_stable_wrapper_and_keeps_detached_subtree_traversable() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const main = document.querySelector('#main');
                  const button = document.querySelector('.primary');
                  const sibling = main.firstChild.nextSibling;
                  const group = document.createElement('div');
                  group.className = 'detached';
                  const leaf = document.createElement('span');
                  leaf.className = 'leaf';
                  button.appendChild(group);
                  group.appendChild(leaf);
                  const removed = main.removeChild(button);
                  const detached = removed === button
                    && main.firstChild === sibling
                    && sibling.nextSibling === null
                    && main.querySelector('.primary') === null
                    && button.firstChild === group
                    && group.firstChild === leaf
                    && leaf.closest('.detached') === group
                    && leaf.closest('.primary') === button;
                  const reattached = main.appendChild(removed) === button
                    && main.querySelector('.primary') === button
                    && main.firstChild === sibling
                    && sibling.nextSibling === button
                    && button.firstChild === group;
                  return detached && reattached;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn remove_child_reports_not_found_and_rejects_missing_or_stale_arguments() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.status = document.getElementById('status'); globalThis.detached = document.createElement('span'); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        let before_wrong_parent = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_throws_named(
            &mut runtime,
            "status.removeChild(detached)",
            "NotFoundError",
        );
        assert_throws_named(
            &mut runtime,
            "status.firstChild.removeChild(detached)",
            "NotFoundError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_wrong_parent),
            "rejected removals leave the tree revision unchanged"
        );
        assert_throws_named(&mut runtime, "status.removeChild()", "TypeError");

        assert_eq!(
            runtime.evaluate(
                "globalThis.attached = document.createElement('span'); status.appendChild(attached) === attached"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate("globalThis.newChild = document.createElement('span'); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(&mut runtime, "attached.removeChild(newChild)", "TypeError");
    }

    #[test]
    fn child_node_remove_updates_connected_and_detached_trees() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const main = document.querySelector('#main');
                  const button = main.firstChild;
                  const following = button.nextSibling;
                  const text = document.createTextNode('between');
                  main.insertBefore(text, following);
                  const group = document.createElement('div');
                  group.className = 'detached-group';
                  const leaf = document.createElement('span');
                  button.appendChild(group);
                  group.appendChild(leaf);
                  globalThis.removeMain = main;
                  globalThis.removeButton = button;
                  globalThis.removeText = text;
                  globalThis.removeFollowing = following;
                  globalThis.removeGroup = group;
                  globalThis.removeLeaf = leaf;
                  globalThis.removeSnapshot = document.querySelectorAll('.primary');
                  globalThis.removeDetached = document.createElement('aside');
                  const removeDescriptor = Object.getOwnPropertyDescriptor(
                    Object.getPrototypeOf(text), 'remove'
                  );
                  return typeof button.remove === 'function'
                    && typeof text.remove === 'function'
                    && typeof document.remove === 'undefined'
                    && typeof main.parentNode.remove === 'undefined'
                    && removeDescriptor.value === text.remove
                    && removeDescriptor.writable
                    && removeDescriptor.enumerable
                    && removeDescriptor.configurable;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "remove is exposed by element and text wrappers, but not Document"
        );
        let focused = runtime
            .with_document(|document| {
                document
                    .node_ids()
                    .find(|id| {
                        document
                            .get_element_attribute_value(*id, "id")
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("shared")
                    })
                    .expect("the fixture has a focused element")
            })
            .expect("document remains bound");
        runtime
            .set_document_focus_target(Some(focused))
            .expect("fixture focus target is connected");
        let before_button_remove = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const result = removeButton.remove();
                  const detached = result === undefined
                    && removeButton.parentNode === null
                    && !removeButton.isConnected
                    && removeMain.firstChild === removeText
                    && removeText.nextSibling === removeFollowing
                    && removeMain.querySelector('.primary') === null
                    && removeSnapshot.length === 1
                    && removeSnapshot[0] === removeButton
                    && removeButton.firstChild === removeGroup
                    && removeGroup.firstChild === removeLeaf
                    && removeLeaf.closest('.detached-group') === removeGroup
                    && document.activeElement !== removeButton
                    && document.querySelector(':focus') === null;
                  const nestedResult = removeGroup.remove();
                  const nestedDetached = nestedResult === undefined
                    && removeGroup.parentNode === null
                    && removeButton.firstChild === null
                    && removeGroup.firstChild === removeLeaf
                    && removeLeaf.parentNode === removeGroup;
                  return detached && nestedDetached;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "remove updates live tree, focus and selector state while retaining wrappers and subtrees"
        );
        let after_button_remove = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            after_button_remove,
            before_button_remove + 2,
            "removing a connected element and a parented node in its detached subtree each advance the revision once"
        );

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const result = removeText.remove();
                  const detached = result === undefined
                    && removeText.parentNode === null
                    && removeMain.firstChild === removeFollowing
                    && removeFollowing.previousSibling === null;
                  const noParentResult = removeDetached.remove();
                  return detached && noParentResult === undefined && removeDetached.parentNode === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "text removal works and removing a parentless element is a no-op"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(after_button_remove + 1),
            "text removal advances the revision once and the detached no-op does not advance it"
        );
        assert_throws_named(&mut runtime, "removeButton.remove.call({})", "TypeError");
        assert_throws_named(
            &mut runtime,
            "removeButton.remove.call(removeMain.parentNode)",
            "TypeError",
        );

        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        assert_throws_named(&mut runtime, "removeButton.remove()", "TypeError");
    }

    #[test]
    fn child_node_replace_with_replaces_text_and_removes_in_place() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const parent = document.getElementById('status');
                  globalThis.replaceOriginal = parent.firstChild;
                  globalThis.replaceParent = parent;
                  globalThis.replaceBefore = document.createElement('b');
                  globalThis.replaceOld = document.createElement('div');
                  replaceOld.setAttribute('id', 'replace-target');
                  replaceOld.appendChild(document.createTextNode('old child'));
                  globalThis.replaceText = document.createTextNode('middle');
                  globalThis.replaceAfter = document.createTextNode('tail');
                  globalThis.replaceNew = document.createElement('section');
                  replaceNew.setAttribute('id', 'replace-target');
                  globalThis.replaceNewLeaf = document.createTextNode('new child');
                  replaceNew.appendChild(replaceNewLeaf);
                  parent.insertBefore(replaceBefore, replaceOriginal);
                  parent.insertBefore(replaceOld, replaceOriginal);
                  parent.insertBefore(replaceText, replaceOriginal);
                  parent.appendChild(replaceAfter);
                  globalThis.replaceSnapshot = document.querySelectorAll('#replace-target');
                  globalThis.replaceNewText = document.createTextNode('replacement text');
                  globalThis.replaceRemove = document.createElement('aside');
                  parent.appendChild(replaceRemove);
                  globalThis.replaceParentless = document.createElement('aside');
                  globalThis.replaceParentlessReplacement = document.createElement('b');
                  const descriptor = Object.getOwnPropertyDescriptor(
                    Object.getPrototypeOf(Object.getPrototypeOf(replaceOld)), 'replaceWith'
                  );
                  return typeof replaceOld.replaceWith === 'function'
                    && typeof replaceText.replaceWith === 'function'
                    && replaceOld.replaceWith.length === 0
                    && typeof document.replaceWith === 'undefined'
                    && descriptor !== undefined
                    && descriptor.value === replaceOld.replaceWith
                    && descriptor.writable
                    && descriptor.enumerable
                    && descriptor.configurable;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "replaceWith is exposed on Element and Text wrappers through ChildNode"
        );
        let focused = runtime
            .with_document(|document| {
                document
                    .node_ids()
                    .find(|id| {
                        document
                            .get_element_attribute_value(*id, "id")
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("replace-target")
                    })
                    .expect("the fixture has the replacement target")
            })
            .expect("document remains bound");
        runtime
            .set_document_focus_target(Some(focused))
            .expect("replacement target is connected");
        let before_element_replace = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const result = replaceOld.replaceWith(replaceNew);
                  return result === undefined
                    && replaceOld.parentNode === null
                    && !replaceOld.isConnected
                    && replaceOld.firstChild.textContent === 'old child'
                    && replaceBefore.nextSibling === replaceNew
                    && replaceNew.nextSibling === replaceText
                    && replaceText.nextSibling === replaceOriginal
                    && replaceOriginal.nextSibling === replaceAfter
                    && replaceRemove.previousSibling === replaceAfter
                    && replaceNew.firstChild === replaceNewLeaf
                    && document.querySelector('#replace-target') === replaceNew
                    && replaceSnapshot.length === 1
                    && replaceSnapshot[0] === replaceOld
                    && document.querySelector(':focus') === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "element replacement preserves order and wrappers while refreshing live state"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_element_replace + 1),
            "element replacement advances the document revision once"
        );

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const result = replaceText.replaceWith(replaceNewText);
                  const textReplaced = result === undefined
                    && replaceText.parentNode === null
                    && replaceNew.previousSibling === replaceBefore
                    && replaceNew.nextSibling === replaceNewText
                    && replaceNewText.nextSibling === replaceOriginal
                    && replaceOriginal.nextSibling === replaceAfter
                    && replaceRemove.previousSibling === replaceAfter
                    && replaceText.data === 'middle';
                  const removed = replaceRemove.replaceWith();
                  const removedText = replaceNewText.replaceWith();
                  const parentless = replaceParentless.replaceWith(replaceParentlessReplacement);
                  return textReplaced
                    && removed === undefined
                    && removedText === undefined
                    && replaceRemove.parentNode === null
                    && replaceNewText.parentNode === null
                    && parentless === undefined
                    && replaceParentlessReplacement.parentNode === null
                    && replaceParentless.parentNode === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "text replacement, zero-argument removal and parentless no-op retain bounded semantics"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_element_replace + 4),
            "text replacement and both effective removals each advance once; parentless no-op does not"
        );
    }

    #[test]
    fn child_node_replace_with_rejects_unsupported_inputs_atomically() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.replaceParent = document.getElementById('status'); globalThis.replaceOld = document.createElement('div'); globalThis.replaceDetached = document.createElement('b'); globalThis.replaceParentless = document.createElement('aside'); globalThis.replaceOtherParent = document.createElement('aside'); globalThis.replaceAttached = document.createElement('i'); globalThis.rootTextCandidate = document.createTextNode('invalid root child'); globalThis.rootElementCandidate = document.createElement('section'); rootElementCandidate.setAttribute('id', 'status'); replaceOtherParent.appendChild(replaceAttached); replaceParent.appendChild(replaceOld); globalThis.replaceMethod = replaceOld.replaceWith; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_throws_named(&mut runtime, "replaceOld.replaceWith('text')", "TypeError");
        assert_throws_named(
            &mut runtime,
            "replaceOld.replaceWith(replaceDetached, replaceDetached)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "replaceParentless.replaceWith({}, {})",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "replaceParentless.replaceWith('text')",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "replaceOld.replaceWith(replaceAttached)",
            "HierarchyRequestError",
        );
        assert_throws_named(
            &mut runtime,
            "replaceParent.replaceWith(rootTextCandidate)",
            "HierarchyRequestError",
        );
        assert_throws_named(
            &mut runtime,
            "replaceMethod.call(document, replaceDetached)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "replaceMethod.call({}, replaceDetached)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "unsupported inputs leave document links and revision unchanged"
        );
        assert_eq!(
            runtime.evaluate("replaceParent.lastChild === replaceOld && replaceOld.parentNode === replaceParent && replaceDetached.parentNode === null"),
            Ok(ScriptValue::Boolean(true)),
            "rejected replacements preserve source and replacement state"
        );
        assert_eq!(
            runtime.evaluate("replaceParent.replaceWith(rootElementCandidate) === undefined"),
            Ok(ScriptValue::Boolean(true)),
            "document-root replacement returns undefined"
        );
        assert_eq!(
            runtime.evaluate("replaceParent.parentNode === null"),
            Ok(ScriptValue::Boolean(true)),
            "document-root replacement detaches the old element"
        );
        assert_eq!(
            runtime.evaluate("rootElementCandidate.parentNode.nodeType"),
            Ok(ScriptValue::Number(9.0)),
            "document-root replacement retains the Document parent"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('status') === rootElementCandidate"),
            Ok(ScriptValue::Boolean(true)),
            "document-root replacement is visible to live lookup"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision + 1),
            "document-root replacement advances one revision"
        );

        runtime
            .evaluate(
                "globalThis.staleReplaceParent = replaceParent; globalThis.staleReplaceNode = replaceDetached; true",
            )
            .expect("stale wrappers are retained");
        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        runtime
            .evaluate(
                "globalThis.freshReplaceParent = document.getElementById('status'); globalThis.freshReplaceOld = document.createElement('div'); globalThis.freshReplaceParentless = document.createElement('aside'); freshReplaceParent.appendChild(freshReplaceOld); true",
            )
            .expect("fresh replacement target is prepared");
        let fresh_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("replacement document remains bound");
        assert_throws_named(
            &mut runtime,
            "freshReplaceOld.replaceWith(staleReplaceNode)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "staleReplaceParent.replaceWith(freshReplaceOld)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "freshReplaceParentless.replaceWith(staleReplaceNode)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(fresh_revision),
            "stale replacement handles cannot mutate the new document"
        );
    }

    #[test]
    fn child_node_before_after_preserve_order_focus_and_selectors() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const main = document.querySelector('#main');
                  const relativeParent = document.createElement('div');
                  relativeParent.className = 'relative-parent';
                  globalThis.beforeElementReceiver = document.createElement('section');
                  globalThis.beforeTextReceiver = document.createTextNode('before text');
                  globalThis.afterElementReceiver = document.createElement('article');
                  globalThis.afterTextReceiver = document.createTextNode('after text');
                  globalThis.lastTextReceiver = document.createTextNode('last text');
                  relativeParent.appendChild(beforeElementReceiver);
                  relativeParent.appendChild(beforeTextReceiver);
                  relativeParent.appendChild(afterElementReceiver);
                  relativeParent.appendChild(afterTextReceiver);
                  relativeParent.appendChild(lastTextReceiver);
                  globalThis.insertedTextBeforeElement = document.createTextNode('inserted before element');
                  globalThis.insertedElementBeforeText = document.createElement('b');
                  insertedElementBeforeText.className = 'relative-inserted';
                  globalThis.insertedElementLeaf = document.createTextNode('preserved leaf');
                  insertedElementBeforeText.appendChild(insertedElementLeaf);
                  globalThis.insertedElementAfterElement = document.createElement('i');
                  insertedElementAfterElement.className = 'relative-inserted';
                  globalThis.insertedTextAfterText = document.createTextNode('inserted after text');
                  globalThis.insertedElementAfterLast = document.createElement('u');
                  insertedElementAfterLast.className = 'relative-inserted';
                  main.appendChild(relativeParent);
                  const childNodePrototype = Object.getPrototypeOf(Object.getPrototypeOf(beforeElementReceiver));
                  const beforeDescriptor = Object.getOwnPropertyDescriptor(childNodePrototype, 'before');
                  const afterDescriptor = Object.getOwnPropertyDescriptor(childNodePrototype, 'after');
                  return typeof beforeElementReceiver.before === 'function'
                    && typeof beforeTextReceiver.after === 'function'
                    && beforeElementReceiver.before.length === 0
                    && beforeTextReceiver.after.length === 0
                    && Object.getPrototypeOf(beforeTextReceiver) === childNodePrototype
                    && beforeDescriptor.value === beforeElementReceiver.before
                    && afterDescriptor.value === beforeTextReceiver.after
                    && beforeDescriptor.writable && beforeDescriptor.enumerable && beforeDescriptor.configurable
                    && afterDescriptor.writable && afterDescriptor.enumerable && afterDescriptor.configurable
                    && typeof document.before === 'undefined'
                    && typeof document.after === 'undefined';
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "before and after are shared zero-argument-length methods on Element and Text wrappers"
        );
        let focused = runtime
            .with_document(|document| {
                document
                    .node_ids()
                    .find(|id| {
                        document
                            .get_element_attribute_value(*id, "id")
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some("shared")
                    })
                    .expect("the fixture has a focused element")
            })
            .expect("document remains bound");
        runtime
            .set_document_focus_target(Some(focused))
            .expect("fixture focus target is connected");
        runtime
            .evaluate("globalThis.beforeFocusSnapshot = document.querySelectorAll(':focus'); true")
            .expect("focus selector snapshot is captured");
        assert_eq!(
            runtime.evaluate(
                "beforeFocusSnapshot.length === 1 && beforeFocusSnapshot[0] === document.querySelector(':focus')"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let mut revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        for (expression, description) in [
            (
                "beforeElementReceiver.before(insertedTextBeforeElement)",
                "before inserts a Text before an Element receiver",
            ),
            (
                "beforeTextReceiver.before(insertedElementBeforeText)",
                "before inserts an Element before a Text receiver",
            ),
            (
                "afterElementReceiver.after(insertedElementAfterElement)",
                "after inserts before an Element receiver's current next sibling",
            ),
            (
                "afterTextReceiver.after(insertedTextAfterText)",
                "after inserts before a Text receiver's current next sibling",
            ),
            (
                "lastTextReceiver.after(insertedElementAfterLast)",
                "after appends when the Text receiver has no next sibling",
            ),
        ] {
            assert_eq!(
                runtime.evaluate(expression),
                Ok(ScriptValue::Undefined),
                "{description}"
            );
            revision += 1;
            assert_eq!(
                runtime.with_document(|document| document.mutation_revision()),
                Ok(revision),
                "{description} advances the revision exactly once"
            );
        }

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const expected = [
                    insertedTextBeforeElement,
                    beforeElementReceiver,
                    insertedElementBeforeText,
                    beforeTextReceiver,
                    afterElementReceiver,
                    insertedElementAfterElement,
                    afterTextReceiver,
                    insertedTextAfterText,
                    lastTextReceiver,
                    insertedElementAfterLast
                  ];
                  let current = beforeElementReceiver.parentNode.firstChild;
                  for (const node of expected) {
                    if (current !== node) return false;
                    current = current.nextSibling;
                  }
                  return current === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true)),
            "before and after preserve source sibling order, including append after the last child"
        );
        assert_eq!(
            runtime.evaluate("insertedElementBeforeText.firstChild === insertedElementLeaf"),
            Ok(ScriptValue::Boolean(true)),
            "insertion preserves the supplied element subtree"
        );
        assert_eq!(
            runtime.evaluate(
                "beforeElementReceiver.parentNode.querySelector('.relative-inserted') === insertedElementBeforeText && beforeElementReceiver.parentNode.querySelectorAll('.relative-inserted').length === 3"
            ),
            Ok(ScriptValue::Boolean(true)),
            "live selectors observe connected inserted elements"
        );
        assert_eq!(
            runtime.evaluate(
                "document.querySelector(':focus') === document.getElementById('shared') && beforeFocusSnapshot.length === 1 && beforeFocusSnapshot[0] === document.querySelector(':focus')"
            ),
            Ok(ScriptValue::Boolean(true)),
            "insertion preserves the connected focus target and static selector snapshot"
        );
    }

    #[test]
    fn child_node_before_after_validate_noops_and_rejections() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_query_targets())
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.main = document.querySelector('#main');
                  globalThis.receiver = document.createElement('div');
                  globalThis.attached = document.createElement('span');
                  main.appendChild(receiver);
                  main.appendChild(attached);
                  globalThis.parentlessElement = document.createElement('aside');
                  globalThis.parentlessText = document.createTextNode('detached receiver');
                  globalThis.detachedElement = document.createElement('b');
                  globalThis.detachedText = document.createTextNode('detached argument');
                  globalThis.rootCandidate = document.createElement('section');
                  globalThis.childNodeMethods = Object.getPrototypeOf(parentlessElement);
                  globalThis.beforeMethod = childNodeMethods.before;
                  globalThis.afterMethod = childNodeMethods.after;
                  return true;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_eq!(
            runtime.evaluate(
                "parentlessElement.before() === undefined && parentlessText.after() === undefined && parentlessElement.before(detachedElement) === undefined && parentlessText.after(detachedText) === undefined"
            ),
            Ok(ScriptValue::Boolean(true)),
            "valid parentless and no-argument calls are no-ops returning undefined"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "valid parentless calls do not advance the revision"
        );
        for (expression, expected) in [
            (
                "parentlessElement.before(detachedElement, detachedText)",
                "TypeError",
            ),
            ("parentlessText.after('text')", "TypeError"),
            ("parentlessElement.before({})", "TypeError"),
            (
                "parentlessElement.before(main.parentNode)",
                "HierarchyRequestError",
            ),
            ("receiver.before(attached)", "HierarchyRequestError"),
            ("main.before(rootCandidate)", "HierarchyRequestError"),
            ("main.after(rootCandidate)", "HierarchyRequestError"),
            ("beforeMethod.call(document, rootCandidate)", "TypeError"),
            ("afterMethod.call({}, detachedElement)", "TypeError"),
        ] {
            assert_throws_named(&mut runtime, expression, expected);
        }
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "unsupported operations leave tree links and revision unchanged"
        );
        assert_eq!(
            runtime.evaluate(
                "receiver.nextSibling === attached && attached.parentNode === main && detachedElement.parentNode === null && detachedText.parentNode === null && main.parentNode.nodeType === 9"
            ),
            Ok(ScriptValue::Boolean(true)),
            "rejected operations preserve existing and detached node state"
        );

        runtime
            .evaluate(
                "globalThis.staleReceiver = parentlessElement; globalThis.staleArgument = detachedElement; true",
            )
            .expect("stale wrappers are retained");
        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        runtime
            .evaluate("globalThis.freshReceiver = document.createElement('aside'); true")
            .expect("fresh parentless receiver is prepared");
        let fresh_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("replacement document remains bound");
        assert_throws_named(&mut runtime, "staleReceiver.before()", "TypeError");
        assert_throws_named(
            &mut runtime,
            "freshReceiver.after(staleArgument)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(fresh_revision),
            "stale receivers and arguments cannot mutate the replacement document"
        );
    }

    #[test]
    fn insert_before_returns_stable_wrapper_and_preserves_order() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const parent = document.getElementById('status');
                  const original = parent.firstChild;
                  const first = document.createElement('b');
                  const middle = document.createTextNode('middle');
                  const last = document.createElement('i');
                  const end = document.createElement('u');
                  return parent.insertBefore(first, original) === first
                    && parent.insertBefore(middle, original) === middle
                    && parent.insertBefore(last, null) === last
                    && parent.insertBefore(end, undefined) === end
                    && parent.firstChild === first
                    && first.nextSibling === middle
                    && middle.nextSibling === original
                    && original.nextSibling === last
                    && last.nextSibling === end
                    && end.nextSibling === null;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn replace_child_returns_old_wrapper_and_preserves_sibling_order() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.parent = document.createElement('main');
                  globalThis.before = document.createElement('b');
                  globalThis.old = document.createElement('section');
                  globalThis.oldLeaf = document.createElement('i');
                  globalThis.after = document.createTextNode('after');
                  globalThis.replacement = document.createElement('article');
                  globalThis.replacementLeaf = document.createTextNode('new');
                  parent.appendChild(before);
                  parent.appendChild(old);
                  old.appendChild(oldLeaf);
                  parent.appendChild(after);
                  replacement.appendChild(replacementLeaf);
                  return true;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let before_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  const returned = parent.replaceChild(replacement, old);
                  return returned === old
                    && parent.firstChild === before
                    && before.nextSibling === replacement
                    && replacement.nextSibling === after
                    && after.nextSibling === null
                    && old.firstChild === oldLeaf
                    && oldLeaf.nextSibling === null
                    && replacement.firstChild === replacementLeaf;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_revision + 1),
            "a successful replacement advances the document revision once"
        );
    }

    #[test]
    fn replace_child_reports_invalid_hierarchy_and_stale_handles_without_mutation() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                r###"(() => {
                  globalThis.parent = document.createElement('main');
                  globalThis.other = document.createElement('aside');
                  globalThis.old = document.createElement('section');
                  globalThis.foreign = document.createElement('b');
                  globalThis.attached = document.createElement('i');
                  globalThis.detached = document.createElement('u');
                  globalThis.textParent = document.createTextNode('text');
                  globalThis.cycleRoot = document.createElement('div');
                  globalThis.cycleParent = document.createElement('section');
                  globalThis.cycleOld = document.createElement('span');
                  parent.appendChild(old);
                  other.appendChild(foreign);
                  other.appendChild(attached);
                  cycleRoot.appendChild(cycleParent);
                  cycleParent.appendChild(cycleOld);
                  return true;
                })()"###
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_throws_named(&mut runtime, "parent.replaceChild()", "TypeError");
        assert_throws_named(&mut runtime, "parent.replaceChild(detached)", "TypeError");
        assert_throws_named(&mut runtime, "parent.replaceChild({}, old)", "TypeError");
        assert_throws_named(
            &mut runtime,
            "parent.replaceChild(detached, {})",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "parent.replaceChild(detached, foreign)",
            "NotFoundError",
        );
        assert_throws_named(
            &mut runtime,
            "textParent.replaceChild(detached, old)",
            "HierarchyRequestError",
        );
        assert_throws_named(
            &mut runtime,
            "parent.replaceChild(attached, old)",
            "HierarchyRequestError",
        );
        assert_throws_named(
            &mut runtime,
            "cycleParent.replaceChild(cycleRoot, cycleOld)",
            "HierarchyRequestError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "rejected replacements leave the document revision unchanged"
        );
        assert_eq!(
            runtime.evaluate("parent.firstChild === old && old.nextSibling === null"),
            Ok(ScriptValue::Boolean(true)),
            "rejected replacements preserve the original child links"
        );

        assert_eq!(
            runtime.evaluate(
                "globalThis.staleParent = parent; globalThis.staleOld = old; globalThis.staleNew = detached; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.freshParent = document.createElement('main'); globalThis.freshOld = document.createElement('b'); globalThis.freshNew = document.createElement('i'); freshParent.appendChild(freshOld); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let fresh_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("replacement document remains bound");
        assert_throws_named(
            &mut runtime,
            "freshParent.replaceChild(staleNew, freshOld)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "freshParent.replaceChild(freshNew, staleOld)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "staleParent.replaceChild(freshNew, freshOld)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(fresh_revision),
            "stale receivers and operands cannot mutate the replacement document"
        );
        assert_eq!(
            runtime
                .evaluate("freshParent.firstChild === freshOld && freshOld.nextSibling === null"),
            Ok(ScriptValue::Boolean(true)),
            "stale replacements preserve the current sibling links"
        );
    }

    #[test]
    fn insert_before_reports_invalid_reference_and_hierarchy_without_mutation() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.status = document.getElementById('status'); globalThis.other = document.createElement('div'); globalThis.otherRef = document.createTextNode('other'); other.appendChild(otherRef); globalThis.attached = document.createElement('span'); status.appendChild(attached); globalThis.detached = document.createElement('strong'); globalThis.root = document.createElement('section'); globalThis.nested = document.createElement('article'); root.appendChild(nested); globalThis.staleChild = document.createElement('em'); globalThis.staleReference = document.createElement('b'); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");

        assert_throws_named(&mut runtime, "status.insertBefore()", "TypeError");
        assert_throws_named(&mut runtime, "status.insertBefore(detached)", "TypeError");
        assert_throws_named(&mut runtime, "status.insertBefore({}, null)", "TypeError");
        assert_throws_named(
            &mut runtime,
            "status.insertBefore(detached, {})",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "status.insertBefore(detached, otherRef)",
            "NotFoundError",
        );
        assert_throws_named(
            &mut runtime,
            "status.insertBefore(detached, detached)",
            "NotFoundError",
        );
        assert_throws_named(
            &mut runtime,
            "status.firstChild.insertBefore(detached, null)",
            "HierarchyRequestError",
        );
        assert_throws_named(
            &mut runtime,
            "status.insertBefore(attached, null)",
            "HierarchyRequestError",
        );
        assert_throws_named(
            &mut runtime,
            "nested.insertBefore(root, null)",
            "HierarchyRequestError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision),
            "rejected insertions leave the tree revision unchanged"
        );

        runtime
            .bind_document(document_with_status("Fresh"))
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate("globalThis.freshParent = document.getElementById('status'); globalThis.freshOriginal = freshParent.firstChild; globalThis.fresh = document.createElement('span'); freshParent.appendChild(document.createElement('i')); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_throws_named(
            &mut runtime,
            "status.insertBefore(fresh, null)",
            "TypeError",
        );
        let fresh_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("replacement document remains bound");
        assert_throws_named(
            &mut runtime,
            "freshParent.insertBefore(staleChild, null)",
            "TypeError",
        );
        assert_throws_named(
            &mut runtime,
            "freshParent.insertBefore(fresh, staleReference)",
            "TypeError",
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(fresh_revision),
            "stale child and reference handles do not mutate the replacement document"
        );
        assert_eq!(
            runtime.evaluate("freshParent.firstChild === freshOriginal && freshOriginal.nextSibling.nodeName === 'I'"),
            Ok(ScriptValue::Boolean(true)),
            "stale handles leave the new sibling links unchanged"
        );
    }

    #[test]
    fn trusted_node_creation_respects_aggregate_document_limits() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        let document = Document::with_limits(DocumentLimits {
            max_nodes: 2,
            ..DocumentLimits::default()
        })
        .expect("small node budget is valid");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime
                .evaluate("globalThis.onlyNode = document.createElement('x'); onlyNode.nodeName"),
            Ok(ScriptValue::String("X".into()))
        );
        let before_node_limit = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate("document.createTextNode('')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.with_document(|document| (document.len(), document.mutation_revision())),
            Ok((2, before_node_limit)),
            "node-cap rejection does not allocate a node or advance the revision"
        );

        let mut runtime =
            ScriptRuntime::new(ScriptLimits::default()).expect("second runtime starts");
        let document = Document::with_limits(DocumentLimits {
            max_string_payload_bytes: 4,
            ..DocumentLimits::default()
        })
        .expect("small string budget is valid");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.onlyElement = document.createElement('span'); onlyElement.nodeName"
            ),
            Ok(ScriptValue::String("SPAN".into()))
        );
        let before_string_limit = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate("document.createTextNode('x')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.with_document(|document| (document.len(), document.mutation_revision())),
            Ok((2, before_string_limit)),
            "aggregate string-cap rejection leaves the arena and revision unchanged"
        );
    }

    #[test]
    fn element_attribute_methods_mutate_bounded_html_attributes() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.statusElement = document.getElementById('status'); statusElement.getAttribute('ID') + '|' + statusElement.getAttribute('missing') + '|' + statusElement.hasAttribute('ID') + '|' + statusElement.hasAttribute('missing')"
            ),
            Ok(ScriptValue::String("status|null|true|false".into()))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate(
                "globalThis.savedString = String; String = () => 'spoofed'; statusElement.setAttribute('DaTa-State', 17); const value = statusElement.getAttribute('DATA-state'); String = savedString; value"
            ),
            Ok(ScriptValue::String("17".into()))
        );
        let set_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(set_revision, initial_revision + 1);
        assert_eq!(
            runtime.with_document(|document| document
                .get_element_attribute_value(NodeId::from_index(1).unwrap(), "data-state")),
            Ok(Ok(Some("17".into())))
        );

        assert_eq!(
            runtime.evaluate("statusElement.hasAttribute('DATA-state')"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("statusElement.toggleAttribute('data-state', true)"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(set_revision),
            "forcing an existing attribute present is a no-op"
        );

        assert_eq!(
            runtime.evaluate("statusElement.toggleAttribute('DATA-state', false)"),
            Ok(ScriptValue::Boolean(false))
        );
        let forced_remove_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(forced_remove_revision, set_revision + 1);
        assert_eq!(
            runtime.evaluate("statusElement.hasAttribute('data-state')"),
            Ok(ScriptValue::Boolean(false))
        );
        assert_eq!(
            runtime.evaluate("statusElement.toggleAttribute('data-state')"),
            Ok(ScriptValue::Boolean(true))
        );
        let toggle_add_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(toggle_add_revision, forced_remove_revision + 1);
        assert_eq!(
            runtime.evaluate("statusElement.getAttribute('data-state')"),
            Ok(ScriptValue::String(String::new()))
        );
        assert_eq!(
            runtime.evaluate("statusElement.toggleAttribute('data-state', undefined)"),
            Ok(ScriptValue::Boolean(false))
        );
        let toggle_undefined_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(toggle_undefined_revision, toggle_add_revision + 1);
        assert_eq!(
            runtime.evaluate("statusElement.toggleAttribute('data-state', {})"),
            Ok(ScriptValue::Boolean(true))
        );
        let toggle_truthy_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(toggle_truthy_revision, toggle_undefined_revision + 1);

        assert_eq!(
            runtime.evaluate("statusElement.setAttribute('data-state', ''); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(toggle_truthy_revision),
            "identical attribute writes are no-ops"
        );
        assert_eq!(
            runtime.evaluate("statusElement.removeAttribute('DATA-state'); statusElement.getAttribute('data-state')"),
            Ok(ScriptValue::Null)
        );
        let remove_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(remove_revision, toggle_truthy_revision + 1);
        assert_eq!(
            runtime.evaluate("statusElement.removeAttribute('data-state'); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(remove_revision),
            "removing an absent attribute is a no-op"
        );

        for source in [
            "statusElement.getAttribute(Symbol())",
            "statusElement.hasAttribute(Symbol())",
            "statusElement.setAttribute('data-state', Symbol())",
            "statusElement.setAttribute('bad name', 'value')",
            "statusElement.toggleAttribute(Symbol())",
            "statusElement.toggleAttribute('bad name')",
            "statusElement.firstChild.getAttribute('id')",
            "statusElement.firstChild.hasAttribute('id')",
            "statusElement.firstChild.toggleAttribute('id')",
        ] {
            assert_eq!(
                runtime.evaluate(&format!(
                    "(() => {{ try {{ {source}; return false; }} catch (error) {{ return error instanceof TypeError; }} }})()"
                )),
                Ok(ScriptValue::Boolean(true)),
                "unsupported attribute operation must throw TypeError: {source}"
            );
        }
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(remove_revision),
            "rejected conversions and receivers leave the document unchanged"
        );
    }

    #[test]
    fn class_name_reads_and_updates_existing_elements_with_string_conversion() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate("document.getElementById('status').className"),
            Ok(ScriptValue::String(String::new()))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate(
                "globalThis.statusElement = document.getElementById('status'); statusElement.className = 17; statusElement.className"
            ),
            Ok(ScriptValue::String("17".into()))
        );
        let changed_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(changed_revision, initial_revision + 1);

        for source in [
            "document.getElementById('\\uD800')",
            "statusElement.className = '\\uD800'",
            "statusElement.firstChild.data = '\\uD800'",
        ] {
            assert_eq!(
                runtime.evaluate(source),
                Err(ScriptError::EvaluationFailed),
                "rejected invalid UTF-8 conversion for {source:?}"
            );
        }
        assert_eq!(
            runtime.evaluate("statusElement.className + ':' + statusElement.textContent"),
            Ok(ScriptValue::String("17:Ready".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(changed_revision)
        );

        assert_eq!(
            runtime.evaluate(
                "globalThis.String = () => 'overridden'; statusElement.className = 24; statusElement.className"
            ),
            Ok(ScriptValue::String("24".into()))
        );
        let latest_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(latest_revision, changed_revision + 1);
        assert_eq!(
            runtime.evaluate("statusElement.firstChild.className"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("statusElement.className = Symbol('class')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("statusElement.className = '24'; statusElement.className"),
            Ok(ScriptValue::String("24".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(latest_revision)
        );
    }

    #[test]
    fn class_list_is_stable_and_mutates_ordered_class_tokens() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("class", " ready\tbusy ready "),
                    Attribute::new("title", "status"),
                ],
            )
            .expect("element fits default document limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.statusElement = document.getElementById('status'); globalThis.classTokens = statusElement.classList; classTokens === statusElement.classList"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("classTokens.value + ':' + classTokens.toString()"),
            Ok(ScriptValue::String(
                " ready\tbusy ready : ready\tbusy ready ".into()
            ))
        );
        assert_eq!(
            runtime.evaluate("classTokens.contains('busy') && !classTokens.contains('missing')"),
            Ok(ScriptValue::Boolean(true))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate("classTokens.add(); statusElement.className"),
            Ok(ScriptValue::String("ready busy".into()))
        );
        let normalized_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(normalized_revision, initial_revision + 1);
        assert_eq!(
            runtime.evaluate("classTokens.add('selected', 'busy', 'new'); statusElement.className"),
            Ok(ScriptValue::String("ready busy selected new".into()))
        );
        let add_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(add_revision, normalized_revision + 1);
        assert_eq!(
            runtime.evaluate("classTokens.add('selected'); classTokens.value"),
            Ok(ScriptValue::String("ready busy selected new".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(add_revision)
        );
        assert_eq!(
            runtime.evaluate("classTokens.remove('ready', 'missing'); statusElement.className"),
            Ok(ScriptValue::String("busy selected new".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(add_revision + 1)
        );
        assert_eq!(
            runtime.evaluate("classTokens.toggle('busy') + ':' + statusElement.className"),
            Ok(ScriptValue::String("false:selected new".into()))
        );
        assert_eq!(
            runtime.evaluate("classTokens.toggle('active', undefined)"),
            Ok(ScriptValue::Boolean(false))
        );
        assert_eq!(
            runtime.evaluate("classTokens.toggle('active', {}) + ':' + statusElement.className"),
            Ok(ScriptValue::String("true:selected new active".into()))
        );
        let toggle_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(toggle_revision, add_revision + 3);
        assert_eq!(
            runtime.evaluate("classTokens.toggle('active', 1)"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("classTokens.toggle('active', 0) + ':' + statusElement.className"),
            Ok(ScriptValue::String("false:selected new".into()))
        );
        assert_eq!(
            runtime.evaluate("classTokens.value = ' raw\\tvalue '; classTokens.toString()"),
            Ok(ScriptValue::String(" raw\tvalue ".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(toggle_revision + 2)
        );
        assert_eq!(
            runtime.with_document(|document| {
                matches!(
                    document.node(element).unwrap().kind(),
                    acro_dom::NodeKind::Element(data)
                        if data.attributes == [
                    Attribute::new("id", "status"),
                    Attribute::new("class", " raw\tvalue "),
                    Attribute::new("title", "status"),
                        ]
                )
            }),
            Ok(true)
        );
    }

    #[test]
    fn class_list_exposes_bounded_indexing_and_ordered_replace() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("class", "alpha beta gamma"),
                ],
            )
            .expect("element fits default document limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.statusElement = document.getElementById('status'); globalThis.classTokens = statusElement.classList; classTokens.length"
            ),
            Ok(ScriptValue::Number(3.0))
        );
        assert_eq!(
            runtime.evaluate(
                "classTokens.item(0) + ':' + classTokens.item('1.9') + ':' + classTokens.item(3) + ':' + classTokens.item(-1)"
            ),
            Ok(ScriptValue::String("alpha:beta:null:null".into()))
        );
        assert_eq!(
            runtime.evaluate("classTokens.item(null)"),
            Ok(ScriptValue::String("alpha".into()))
        );
        assert_eq!(
            runtime.evaluate("try { classTokens.item(); 'missed' } catch (error) { error.name }"),
            Ok(ScriptValue::String("TypeError".into()))
        );
        assert_eq!(
            runtime.evaluate("try { classTokens.item(1n); 'missed' } catch (error) { error.name }"),
            Ok(ScriptValue::String("TypeError".into()))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime
                .evaluate("classTokens.replace('beta', 'delta') + ':' + statusElement.className"),
            Ok(ScriptValue::String("true:alpha delta gamma".into()))
        );
        assert_eq!(
            runtime
                .evaluate("classTokens.replace('alpha', 'gamma') + ':' + statusElement.className"),
            Ok(ScriptValue::String("true:gamma delta".into()))
        );
        assert_eq!(
            runtime
                .evaluate("classTokens.replace('delta', 'gamma') + ':' + statusElement.className"),
            Ok(ScriptValue::String("true:gamma".into()))
        );
        assert_eq!(
            runtime
                .evaluate("classTokens.replace('missing', 'new') + ':' + statusElement.className"),
            Ok(ScriptValue::String("false:gamma".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 3)
        );
        assert_eq!(
            runtime.evaluate("classTokens.replace('gamma', 'gamma') + ':' + classTokens.length"),
            Ok(ScriptValue::String("true:1".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 3)
        );
        assert_eq!(
            runtime.evaluate(
                "globalThis.convertedReplacement = 0; try { classTokens.replace('bad token', { toString() { convertedReplacement++; return 'valid'; } }); 'missed' } catch (error) { error.name + ':' + convertedReplacement }"
            ),
            Ok(ScriptValue::String("InvalidCharacterError:1".into()))
        );
        assert_eq!(
            runtime.evaluate("statusElement.className"),
            Ok(ScriptValue::String("gamma".into()))
        );
        for (source, expected_name) in [
            (
                "try { classTokens.replace('bad token', ''); 'missed' } catch (error) { error.name }",
                "SyntaxError",
            ),
            (
                "try { classTokens.replace('', 'bad token'); 'missed' } catch (error) { error.name }",
                "SyntaxError",
            ),
            (
                "try { classTokens.replace('bad token', 'also bad'); 'missed' } catch (error) { error.name }",
                "InvalidCharacterError",
            ),
        ] {
            assert_eq!(
                runtime.evaluate(source),
                Ok(ScriptValue::String(expected_name.into()))
            );
            assert_eq!(
                runtime.evaluate("statusElement.className"),
                Ok(ScriptValue::String("gamma".into()))
            );
        }
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 3)
        );
    }

    #[test]
    fn class_list_rejects_invalid_and_over_limit_operations_atomically() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("class", "initial"),
                ],
            )
            .expect("element fits default document limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        for (source, expected_name) in [
            (
                "try { classTokens.add('new', 'bad token'); 'missed' } catch (error) { error.name }",
                "InvalidCharacterError",
            ),
            (
                "try { classTokens.add('', 'new'); 'missed' } catch (error) { error.name }",
                "SyntaxError",
            ),
            (
                "globalThis.conversions = 0; try { classTokens.add('bad token', { toString() { conversions++; return 'later'; } }); 'missed' } catch (error) { error.name + ':' + conversions }",
                "InvalidCharacterError:1",
            ),
            (
                "try { classTokens.contains(Symbol()); 'missed' } catch (error) { error.name }",
                "TypeError",
            ),
            (
                "try { classTokens.toggle(); 'missed' } catch (error) { error.name }",
                "TypeError",
            ),
            (
                "try { classTokens.value = Symbol(); 'missed' } catch (error) { error.name }",
                "TypeError",
            ),
            (
                "try { classTokens.add(...Array(65).fill('extra')); 'missed' } catch (error) { error.name }",
                "RangeError",
            ),
        ] {
            assert_eq!(
                runtime.evaluate(&format!(
                    "globalThis.statusElement = document.getElementById('status'); globalThis.classTokens = statusElement.classList; {source}"
                )),
                Ok(ScriptValue::String(expected_name.into())),
                "classList should reject {source}"
            );
            assert_eq!(
                runtime.evaluate("statusElement.className"),
                Ok(ScriptValue::String("initial".into()))
            );
            assert_eq!(
                runtime.with_document(|document| document.mutation_revision()),
                Ok(initial_revision)
            );
        }

        assert_eq!(
            runtime.evaluate(
                "globalThis.String = () => 'overridden'; classTokens.add(17); statusElement.className"
            ),
            Ok(ScriptValue::String("initial 17".into()))
        );
    }

    #[test]
    fn class_list_tokenization_is_bounded() {
        let class_value = (0..=4096)
            .map(|index| format!("token{index}"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("class", class_value),
                ],
            )
            .expect("element fits default document limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        let runtime_limits = limits(16 * 1024 * 1024, 256 * 1024, 256 * 1024, 64 * 1024, 100_000);
        let mut runtime = ScriptRuntime::new(runtime_limits).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate(
                "globalThis.statusElement = document.getElementById('status'); try { statusElement.classList.contains('token0'); 'missed' } catch (error) { error.name }"
            ),
            Ok(ScriptValue::String("RangeError".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision)
        );
    }

    #[test]
    fn class_list_updates_obey_document_string_budgets_atomically() {
        let mut document = Document::with_limits(DocumentLimits {
            max_nodes: 2,
            max_attributes: 2,
            max_string_payload_bytes: 20,
        })
        .expect("custom limits are valid");
        let element = document
            .create_element(
                "div",
                vec![Attribute::new("id", "status"), Attribute::new("class", "x")],
            )
            .expect("element fits custom limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate("document.getElementById('status').classList.add('long')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('status').className"),
            Ok(ScriptValue::String("x".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision)
        );
    }

    #[test]
    fn checked_property_tracks_dirty_checkbox_state_and_boolean_conversion() {
        let (document, checkbox, radio) = document_with_checkbox();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); checkbox.checked"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate("checkbox.checked = 0; checkbox.checked"),
            Ok(ScriptValue::Boolean(false))
        );
        let changed_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(changed_revision, initial_revision + 1);
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(false))
        );
        assert!(runtime
            .with_document(|document| matches!(
                document.node(checkbox).map(acro_dom::Node::kind),
                Some(acro_dom::NodeKind::Element(element))
                    if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "checked")
            ))
            .expect("document is bound"));

        assert_eq!(
            runtime.evaluate("checkbox.checked = ''; checkbox.checked"),
            Ok(ScriptValue::Boolean(false))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(changed_revision),
            "writing the current dirty value is a no-op"
        );

        assert_eq!(
            runtime.with_document_mut(|document| {
                document.set_element_attributes(
                    checkbox,
                    vec![
                        Attribute::new("id", "checkbox"),
                        Attribute::new("type", "checkbox"),
                    ],
                )
            }),
            Ok(Ok(()))
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(false)),
            "attribute removal does not override dirty checkedness"
        );

        assert_eq!(
            runtime.evaluate("checkbox.checked = 'yes'; checkbox.checked"),
            Ok(ScriptValue::Boolean(true))
        );
        let latest_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(latest_revision, changed_revision + 2);
        assert!(runtime
            .with_document(|document| matches!(
                document.node(checkbox).map(acro_dom::Node::kind),
                Some(acro_dom::NodeKind::Element(element))
                    if element.attributes.iter().all(|attribute| attribute.name.as_ref() != "checked")
            ))
            .expect("document remains bound"));

        assert_eq!(
            runtime.evaluate("checkbox.checked = Symbol('truthy'); checkbox.checked"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(latest_revision)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('radio').checked"),
            Ok(ScriptValue::Boolean(true)),
            "radio controls share the live checkedness bridge"
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(radio)),
            Ok(Some(true))
        );
    }

    #[test]
    fn indeterminate_property_is_boolean_input_state_independent_of_type_and_checkedness() {
        let (mut document, checkbox, radio) = document_with_checkbox();
        let text_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                ],
            )
            .expect("text input fits default document limits");
        document
            .append_child(document.root(), text_input)
            .expect("text input is detached");
        let div = document.create_element("div", vec![]).unwrap();
        document
            .append_child(document.root(), div)
            .expect("div is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); const radio = document.getElementById('radio'); const textInput = document.getElementById('text-input'); const initial = `${checkbox.indeterminate}:${radio.indeterminate}:${textInput.indeterminate}:${checkbox.checked}:${checkbox.hasAttribute('indeterminate')}`; checkbox.indeterminate = 'false'; const truthyString = checkbox.indeterminate; checkbox.indeterminate = 0; const falsyNumber = checkbox.indeterminate; textInput.indeterminate = 1; textInput.type = 'checkbox'; `${initial}|${truthyString}:${falsyNumber}:${textInput.indeterminate}:${textInput.type}`"
            ),
            Ok(ScriptValue::String(
                "false:false:false:true:false|true:false:true:checkbox".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("checkbox.indeterminate = true; checkbox.indeterminate"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 1)
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_indeterminate(checkbox),
                document.input_indeterminate(radio),
                document.input_indeterminate(text_input),
                document.input_checkedness(checkbox),
                document.input_indeterminate(div),
            )),
            Ok((Some(true), Some(false), Some(true), Some(true), None))
        );
    }

    #[test]
    fn checked_property_enforces_radio_exclusivity_without_synthesizing_events() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "form")])
            .expect("form fits default document limits");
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
        document
            .append_child(document.root(), form)
            .expect("form is detached");
        document
            .append_child(form, first)
            .expect("first radio is detached");
        document
            .append_child(form, second)
            .expect("second radio is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.first = document.getElementById('first'); globalThis.second = document.getElementById('second'); globalThis.events = 0; first.addEventListener('input', () => events++); first.addEventListener('change', () => events++); second.addEventListener('input', () => events++); second.addEventListener('change', () => events++); second.checked = 'yes'; `${first.checked}|${second.checked}|${events}`"
            ),
            Ok(ScriptValue::String("false|true|0".into()))
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second)
            )),
            Ok((Some(false), Some(true)))
        );
        assert_eq!(
            runtime
                .evaluate("second.checked = false; `${first.checked}|${second.checked}|${events}`"),
            Ok(ScriptValue::String("false|false|0".into()))
        );
    }

    #[test]
    fn checked_radio_attribute_mutations_normalize_through_element_methods() {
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
        let moved = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "moved"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "other"),
                    Attribute::new("checked", ""),
                ],
            )
            .expect("moved radio fits default document limits");
        let checked_peer = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checked-peer"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "checked-choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .expect("checked peer fits default document limits");
        let checked_target = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checked-target"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "checked-choice"),
                ],
            )
            .expect("checked target fits default document limits");
        for id in [first, moved, checked_peer, checked_target] {
            document
                .append_child(document.root(), id)
                .expect("radio is connected");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "const first = document.getElementById('first'); const moved = document.getElementById('moved'); const checkedPeer = document.getElementById('checked-peer'); const checkedTarget = document.getElementById('checked-target'); moved.setAttribute('NAME', 'choice'); const afterName = `${first.checked}|${moved.checked}`; checkedTarget.setAttribute('checked', ''); const afterChecked = `${checkedPeer.checked}|${checkedTarget.checked}`; checkedTarget.removeAttribute('CHECKED'); `${afterName}|${afterChecked}|${checkedTarget.checked}`"
            ),
            Ok(ScriptValue::String("false|true|false|true|false".into()))
        );
    }

    #[test]
    fn text_input_value_property_tracks_dirty_value_and_dom_string_conversion() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "TEXT"),
                    Attribute::new("value", "default\r\nvalue"),
                ],
            )
            .expect("text input fits document limits");
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits document limits");
        for node in [input, checkbox, div] {
            document
                .append_child(document.root(), node)
                .expect("element is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime
                .evaluate("globalThis.input = document.getElementById('text-input'); input.value"),
            Ok(ScriptValue::String("defaultvalue".into()))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");

        assert_eq!(
            runtime.evaluate("input.value = input.value; input.value"),
            Ok(ScriptValue::String("defaultvalue".into()))
        );
        let dirty_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(dirty_revision, initial_revision + 1);
        assert_eq!(
            runtime.with_document(|document| document.text_input_value(input)),
            Ok(Some("defaultvalue".into()))
        );

        assert_eq!(
            runtime.evaluate("input.setAttribute('value', 'new\\r\\ndefault'); input.value"),
            Ok(ScriptValue::String("defaultvalue".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.get_element_attribute_value(input, "value")),
            Ok(Ok(Some("new\r\ndefault".into())))
        );
        let attribute_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(attribute_revision, dirty_revision + 1);
        assert_eq!(
            runtime.evaluate("input.value = 17; input.value"),
            Ok(ScriptValue::String("17".into()))
        );
        let converted_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(converted_revision, attribute_revision + 1);

        assert_eq!(
            runtime.evaluate("input.value = 'typed\\r\\nvalue'; input.value"),
            Ok(ScriptValue::String("typedvalue".into()))
        );
        let typed_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(typed_revision, converted_revision + 1);
        assert_eq!(
            runtime.evaluate("input.value = 'typed\\nvalue'; input.value"),
            Ok(ScriptValue::String("typedvalue".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(typed_revision),
            "an unchanged dirty value is a no-op"
        );

        assert_eq!(
            runtime.evaluate("input.value = Symbol('value')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("input.value = '\\uD800'"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('checkbox').value"),
            Err(ScriptError::EvaluationFailed),
            "unsupported input states do not claim text-value behavior"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('checkbox').value = 'unsupported'"),
            Err(ScriptError::EvaluationFailed),
            "unsupported input states reject text-value writes"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').value"),
            Err(ScriptError::EvaluationFailed),
            "non-input elements reject the partial input value property"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(typed_revision),
            "rejected values and receivers preserve the document"
        );

        assert_eq!(
            runtime
                .evaluate("globalThis.String = () => 'overridden'; input.value = 42; input.value"),
            Ok(ScriptValue::String("42".into())),
            "DOMString conversion is unaffected by replacing the global String binding"
        );
    }

    #[test]
    fn button_and_reset_input_value_property_reflects_the_value_attribute() {
        let mut document = Document::new();
        let button = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "button"),
                    Attribute::new("type", "BUTTON"),
                    Attribute::new("value", "Run"),
                ],
            )
            .expect("button input fits document limits");
        let reset = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "reset"),
                    Attribute::new("type", "reset"),
                ],
            )
            .expect("reset input fits document limits");
        let switching_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "switching-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "Original"),
                ],
            )
            .expect("switching input fits document limits");
        document
            .append_child(document.root(), button)
            .expect("button input is detached");
        document
            .append_child(document.root(), reset)
            .expect("reset input is detached");
        document
            .append_child(document.root(), switching_input)
            .expect("switching input is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.buttonInput = document.getElementById('button'); globalThis.resetInput = document.getElementById('reset'); globalThis.switchingInput = document.getElementById('switching-input'); `${buttonInput.value}|${resetInput.value}`"
            ),
            Ok(ScriptValue::String("Run|".into()))
        );
        assert_eq!(
            runtime.with_document(|document| {
                document
                    .reset_input_render_value_cow(reset, 16)
                    .map(|value| value.into_owned())
            }),
            Ok(Some("Reset".into()))
        );

        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("buttonInput.value = 23; `${buttonInput.value}|${buttonInput.getAttribute('value')}`"),
            Ok(ScriptValue::String("23|23".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 1)
        );
        assert_eq!(
            runtime.with_document(|document| document.get_element_attribute_value(button, "value")),
            Ok(Ok(Some("23".into())))
        );
        assert_eq!(
            runtime.with_document(|document| {
                document
                    .button_input_render_value_cow(button, 16)
                    .map(|value| value.into_owned())
            }),
            Ok(Some("23".into()))
        );
        assert_eq!(
            runtime.evaluate("buttonInput.value = '23'; buttonInput.value"),
            Ok(ScriptValue::String("23".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 1),
            "writing the same reflected attribute does not advance the revision"
        );

        assert_eq!(
            runtime.evaluate("resetInput.value = 'Clear'; resetInput.value"),
            Ok(ScriptValue::String("Clear".into()))
        );
        assert_eq!(
            runtime.with_document(|document| {
                document
                    .reset_input_render_value_cow(reset, 16)
                    .map(|value| value.into_owned())
            }),
            Ok(Some("Clear".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "resetInput.value = ''; `${resetInput.value}|${resetInput.getAttribute('value')}`"
            ),
            Ok(ScriptValue::String("|".into()))
        );
        assert_eq!(
            runtime.with_document(|document| {
                document
                    .reset_input_render_value_cow(reset, 16)
                    .map(|value| value.into_owned())
            }),
            Ok(Some("".into()))
        );
        assert_eq!(
            runtime.evaluate("resetInput.removeAttribute('value'); resetInput.value"),
            Ok(ScriptValue::String("".into()))
        );
        assert_eq!(
            runtime.with_document(|document| {
                document
                    .reset_input_render_value_cow(reset, 16)
                    .map(|value| value.into_owned())
            }),
            Ok(Some("Reset".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "switchingInput.value = 'Edited'; switchingInput.setAttribute('type', 'button'); switchingInput.value"
            ),
            Ok(ScriptValue::String("Edited".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "switchingInput.value = 'Action'; switchingInput.setAttribute('type', 'text'); switchingInput.value"
            ),
            Ok(ScriptValue::String("Action".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.text_input_value(switching_input)),
            Ok(Some("Action".into()))
        );
    }

    #[test]
    fn input_type_property_reflects_known_values_and_default_text_state() {
        const INPUT_TYPES: &[&str] = &[
            "hidden",
            "text",
            "search",
            "tel",
            "url",
            "email",
            "password",
            "date",
            "month",
            "week",
            "time",
            "datetime-local",
            "number",
            "range",
            "color",
            "checkbox",
            "radio",
            "file",
            "submit",
            "image",
            "reset",
            "button",
        ];
        let mut document = Document::new();
        let missing_type = document
            .create_element("input", vec![Attribute::new("id", "missing-type")])
            .expect("input fits document limits");
        let invalid_type = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "invalid-type"),
                    Attribute::new("type", "DATETIME"),
                ],
            )
            .expect("input fits document limits");
        let transitioning_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "transitioning-input"),
                    Attribute::new("type", "TEXT"),
                    Attribute::new("value", "Default"),
                ],
            )
            .expect("input fits document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits document limits");
        let mut known_type_inputs = Vec::with_capacity(INPUT_TYPES.len());
        for input_type in INPUT_TYPES {
            let id = format!("known-{input_type}");
            let element = document
                .create_element(
                    "input",
                    vec![
                        Attribute::new("id", id.clone()),
                        Attribute::new("type", input_type.to_ascii_uppercase()),
                    ],
                )
                .expect("known type input fits document limits");
            document
                .append_child(document.root(), element)
                .expect("known type input is detached");
            known_type_inputs.push((id, input_type));
        }
        for element in [missing_type, invalid_type, transitioning_input, div] {
            document
                .append_child(document.root(), element)
                .expect("element is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.missingType = document.getElementById('missing-type'); globalThis.invalidType = document.getElementById('invalid-type'); globalThis.transitioningInput = document.getElementById('transitioning-input'); `${missingType.type}|${invalidType.type}|${transitioningInput.type}`"
            ),
            Ok(ScriptValue::String("text|text|text".into()))
        );
        let known_type_expression = known_type_inputs
            .iter()
            .map(|(id, _)| format!("document.getElementById('{id}').type"))
            .collect::<Vec<_>>()
            .join(" + '|' + ");
        let expected_known_types = known_type_inputs
            .iter()
            .map(|(_, input_type)| **input_type)
            .collect::<Vec<_>>()
            .join("|");
        assert_eq!(
            runtime.evaluate(&known_type_expression),
            Ok(ScriptValue::String(expected_known_types)),
            "all standard type keywords reflect their canonical lowercase spelling"
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "transitioningInput.value = 'Live'; transitioningInput.type = 'BUTTON'; `${transitioningInput.type}|${transitioningInput.value}|${transitioningInput.getAttribute('type')}`"
            ),
            Ok(ScriptValue::String("button|Live|BUTTON".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 2),
            "the dirty value write and type transition each advance the revision once"
        );
        assert_eq!(
            runtime.with_document(|document| document.text_input_value(transitioning_input)),
            Ok(None),
            "switching into default mode clears dirty text-input storage"
        );
        assert_eq!(
            runtime.with_document(
                |document| document.get_element_attribute_value(transitioning_input, "value")
            ),
            Ok(Ok(Some("Live".into()))),
            "switching into default mode transfers the live value to its attribute"
        );
        assert_eq!(
            runtime.evaluate(
                "transitioningInput.type = 'TEXT'; `${transitioningInput.type}|${transitioningInput.value}`"
            ),
            Ok(ScriptValue::String("text|Live".into()))
        );
        let text_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("transitioningInput.type = 'TEXT'; transitioningInput.type"),
            Ok(ScriptValue::String("text".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(text_revision),
            "repeating the same raw reflected value is a no-op"
        );
        assert_eq!(
            runtime.evaluate(
                "missingType.type = 42; `${missingType.type}|${missingType.getAttribute('type')}`"
            ),
            Ok(ScriptValue::String("text|42".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "missingType.type = 'CHECKBOX'; `${missingType.type}|${missingType.getAttribute('type')}`"
            ),
            Ok(ScriptValue::String("checkbox|CHECKBOX".into()))
        );
        let valid_type_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("missingType.type = Symbol('type')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').type"),
            Err(ScriptError::EvaluationFailed),
            "non-input elements reject the reflected type property"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').type = 'button'"),
            Err(ScriptError::EvaluationFailed),
            "non-input elements reject writes to the reflected type property"
        );
        assert_eq!(
            runtime.with_document(
                |document| document.get_element_attribute_value(missing_type, "type")
            ),
            Ok(Ok(Some("CHECKBOX".into())))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(valid_type_revision),
            "rejected receivers and Symbol conversions leave the document unchanged"
        );
    }

    #[test]
    fn button_type_property_reflects_known_values_and_contextual_auto_state() {
        let mut document = Document::new();
        let default_button = document
            .create_element("button", vec![Attribute::new("id", "default")])
            .expect("button fits document limits");
        let invalid_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "invalid"),
                    Attribute::new("type", "DATETIME"),
                ],
            )
            .expect("button fits document limits");
        let command_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "command"),
                    Attribute::new("command", ""),
                ],
            )
            .expect("button fits document limits");
        let command_for_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "commandfor"),
                    Attribute::new("commandfor", "target"),
                ],
            )
            .expect("button fits document limits");
        let select = document
            .create_element("select", vec![])
            .expect("select fits document limits");
        let select_button = document
            .create_element("button", vec![Attribute::new("id", "select-button")])
            .expect("button fits document limits");
        let button_type = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "button-type"),
                    Attribute::new("type", "BUTTON"),
                ],
            )
            .expect("button fits document limits");
        let reset_type = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "reset-type"),
                    Attribute::new("type", "RESET"),
                ],
            )
            .expect("button fits document limits");
        let submit_type = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "submit-type"),
                    Attribute::new("type", "SUBMIT"),
                ],
            )
            .expect("button fits document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits document limits");
        document
            .append_child(select, select_button)
            .expect("button is detached");
        for element in [
            default_button,
            invalid_button,
            command_button,
            command_for_button,
            select,
            button_type,
            reset_type,
            submit_type,
            div,
        ] {
            document
                .append_child(document.root(), element)
                .expect("element is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.defaultButton = document.getElementById('default'); globalThis.invalidButton = document.getElementById('invalid'); globalThis.commandButton = document.getElementById('command'); globalThis.commandForButton = document.getElementById('commandfor'); globalThis.selectButton = document.getElementById('select-button'); `${defaultButton.type}|${invalidButton.type}|${commandButton.type}|${commandForButton.type}|${selectButton.type}|${document.getElementById('button-type').type}|${document.getElementById('reset-type').type}|${document.getElementById('submit-type').type}`"
            ),
            Ok(ScriptValue::String(
                "submit|submit|button|button|button|button|reset|submit".into()
            )),
            "known values canonicalize and the Auto state follows button context"
        );

        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "defaultButton.type = 'RESET'; `${defaultButton.type}|${defaultButton.getAttribute('type')}`"
            ),
            Ok(ScriptValue::String("reset|RESET".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 1)
        );
        assert_eq!(
            runtime.evaluate("defaultButton.type = 'RESET'; defaultButton.type"),
            Ok(ScriptValue::String("reset".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 1),
            "repeating the raw reflected value is a no-op"
        );
        assert_eq!(
            runtime.evaluate(
                "defaultButton.type = 42; `${defaultButton.type}|${defaultButton.getAttribute('type')}`"
            ),
            Ok(ScriptValue::String("submit|42".into()))
        );
        let before_context_changes = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "commandButton.removeAttribute('command'); commandForButton.removeAttribute('commandfor'); `${commandButton.type}|${commandForButton.type}`"
            ),
            Ok(ScriptValue::String("submit|submit".into())),
            "removing either command attribute changes the Auto-state getter"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_context_changes + 2),
            "both attribute changes advance the document revision"
        );
        let valid_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("defaultButton.type = Symbol('type')"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').type"),
            Err(ScriptError::EvaluationFailed),
            "other element types reject the reflected type property"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').type = 'button'"),
            Err(ScriptError::EvaluationFailed),
            "other element types reject writes to the reflected type property"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(valid_revision),
            "failed conversions and receiver checks leave the document unchanged"
        );
    }

    #[test]
    fn name_property_reflects_supported_form_elements_and_updates_radio_groups() {
        let mut document = Document::new();
        let form = document
            .create_element(
                "form",
                vec![
                    Attribute::new("id", "owner"),
                    Attribute::new("name", "account"),
                ],
            )
            .expect("form fits document limits");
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
            .expect("first radio fits document limits");
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "second"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .expect("second radio fits document limits");
        let textarea = document
            .create_element(
                "textarea",
                vec![
                    Attribute::new("id", "message"),
                    Attribute::new("name", "message"),
                ],
            )
            .expect("textarea fits document limits");
        let button = document
            .create_element("button", vec![Attribute::new("id", "action")])
            .expect("button fits document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits document limits");
        let div_text = document
            .create_text("child")
            .expect("div text fits document limits");
        document
            .append_child(div, div_text)
            .expect("text node is detached");
        document
            .append_child(document.root(), form)
            .expect("form is detached");
        for control in [first, second, textarea, button, div] {
            let parent = if control == div {
                document.root()
            } else {
                form
            };
            document
                .append_child(parent, control)
                .expect("control is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.first = document.getElementById('first'); globalThis.second = document.getElementById('second'); globalThis.message = document.getElementById('message'); globalThis.action = document.getElementById('action'); globalThis.owner = document.getElementById('owner'); `${first.name}|${second.name}|${message.name}|${action.name}|${owner.name}|${'name' in first}|${'name' in action}`"
            ),
            Ok(ScriptValue::String("choice|choice|message||account|true|true".into()))
        );

        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "first.name = 'moved'; second.checked = true; `${first.name}|${first.checked}|${second.checked}`"
            ),
            Ok(ScriptValue::String("moved|true|true".into())),
            "changing a radio name updates its group before later checkedness writes"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(initial_revision + 2)
        );
        assert_eq!(
            runtime.evaluate(
                "action.name = 42; message.name = null; owner.name = 'profile'; `${action.name}|${message.name}|${owner.name}`"
            ),
            Ok(ScriptValue::String("42|null|profile".into()))
        );
        let reflected_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(reflected_revision, initial_revision + 5);
        assert_eq!(
            runtime.evaluate("action.name = 42; action.name"),
            Ok(ScriptValue::String("42".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(reflected_revision),
            "repeating the reflected value is a no-op"
        );
        assert_eq!(
            runtime.evaluate("message.setAttribute('NAME', 'caption'); message.name"),
            Ok(ScriptValue::String("caption".into())),
            "property reads observe content-attribute mutations"
        );
        let before_rejected_writes = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate("action.name = Symbol('name')"),
            Err(ScriptError::EvaluationFailed),
            "DOMString conversion rejects Symbol"
        );
        assert_eq!(
            runtime.evaluate(
                "globalThis.div = document.getElementById('div'); globalThis.textNode = div.firstChild; globalThis.nameExpando = Symbol('expando'); const interfacesAbsent = !('name' in div) && div.name === undefined && !('name' in textNode) && textNode.name === undefined; div.name = nameExpando; textNode.name = nameExpando; interfacesAbsent && div.name === nameExpando && textNode.name === nameExpando && Object.hasOwn(div, 'name') && Object.hasOwn(textNode, 'name')"
            ),
            Ok(ScriptValue::Boolean(true)),
            "other wrappers leave name absent and allow ordinary expando assignment"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_rejected_writes),
            "rejected conversions and receivers leave the document unchanged"
        );
    }

    #[test]
    fn single_select_value_and_index_reflect_dom_selectedness() {
        let mut document = Document::new();
        let select = document
            .create_element(
                "select",
                vec![
                    Attribute::new("id", "choices"),
                    Attribute::new("name", "choice"),
                    Attribute::new("size", "2"),
                ],
            )
            .expect("select fits document limits");
        let first = document
            .create_element("option", vec![Attribute::new("id", "first")])
            .expect("first option fits document limits");
        let first_text = document
            .create_text("  First\n  choice ")
            .expect("option text fits document limits");
        let second = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "second"),
                    Attribute::new("value", "two"),
                    Attribute::new("selected", ""),
                ],
            )
            .expect("second option fits document limits");
        let second_text = document
            .create_text("Second")
            .expect("option text fits document limits");
        let option_group = document
            .create_element("optgroup", vec![Attribute::new("label", "Grouped")])
            .expect("option group fits document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits document limits");
        document
            .append_child(document.root(), select)
            .expect("select is detached");
        document
            .append_child(select, first)
            .expect("first option is detached");
        document
            .append_child(first, first_text)
            .expect("first option text is detached");
        document
            .append_child(select, option_group)
            .expect("option group is detached");
        document
            .append_child(option_group, second)
            .expect("second option is detached");
        document
            .append_child(second, second_text)
            .expect("second option text is detached");
        document
            .append_child(document.root(), div)
            .expect("div is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "const select = document.getElementById('choices'); const div = document.getElementById('div'); let events = 0; select.addEventListener('input', () => events++); select.addEventListener('change', () => events++); const initial = `${select.name}|${select.value}|${select.selectedIndex}`; select.selectedIndex = '4294967297'; const converted = `${select.value}|${select.selectedIndex}`; select.value = { toString() { return 'First choice'; } }; const textValue = `${select.value}|${select.selectedIndex}`; select.selectedIndex = -1; `${initial}|${converted}|${textValue}|${select.value}|${select.selectedIndex}|${events}|${!('selectedIndex' in div)}`"
            ),
            Ok(ScriptValue::String(
                "choice|two|1|two|1|First choice|0||-1|0|true".into()
            ))
        );
        assert_eq!(
            runtime.with_document(|document| document.select_selected_index(select)),
            Ok(Some(-1))
        );
    }

    #[test]
    fn single_select_option_selected_reflects_live_dom_state() {
        let mut document = Document::new();
        let select = document
            .create_element(
                "select",
                vec![Attribute::new("id", "choices"), Attribute::new("size", "2")],
            )
            .expect("select fits document limits");
        let first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "first"),
                    Attribute::new("selected", ""),
                ],
            )
            .expect("first option fits document limits");
        let group = document
            .create_element("optgroup", Vec::new())
            .expect("option group fits document limits");
        let grouped = document
            .create_element("option", vec![Attribute::new("id", "grouped")])
            .expect("grouped option fits document limits");
        let nested_group = document
            .create_element("optgroup", Vec::new())
            .expect("nested option group fits document limits");
        let nested = document
            .create_element("option", vec![Attribute::new("id", "nested")])
            .expect("nested option fits document limits");
        let disabled_group = document
            .create_element("optgroup", vec![Attribute::new("disabled", "")])
            .expect("disabled option group fits document limits");
        let disabled = document
            .create_element("option", vec![Attribute::new("id", "disabled")])
            .expect("disabled option fits document limits");
        let outside = document
            .create_element("option", vec![Attribute::new("id", "outside")])
            .expect("outside option fits document limits");
        let multiple = document
            .create_element(
                "select",
                vec![
                    Attribute::new("id", "multiple"),
                    Attribute::new("multiple", ""),
                ],
            )
            .expect("multiple select fits document limits");
        let multiple_option = document
            .create_element("option", vec![Attribute::new("id", "multiple-option")])
            .expect("multiple option fits document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "other")])
            .expect("div fits document limits");
        document
            .append_child(document.root(), select)
            .expect("select is detached");
        document
            .append_child(select, first)
            .expect("first option is detached");
        document
            .append_child(select, group)
            .expect("option group is detached");
        document
            .append_child(group, grouped)
            .expect("grouped option is detached");
        document
            .append_child(group, nested_group)
            .expect("nested option group is detached");
        document
            .append_child(nested_group, nested)
            .expect("nested option is detached");
        document
            .append_child(select, disabled_group)
            .expect("disabled option group is detached");
        document
            .append_child(disabled_group, disabled)
            .expect("disabled option is detached");
        document
            .append_child(document.root(), outside)
            .expect("outside option is detached");
        document
            .append_child(document.root(), multiple)
            .expect("multiple select is detached");
        document
            .append_child(multiple, multiple_option)
            .expect("multiple option is detached");
        document
            .append_child(document.root(), div)
            .expect("div is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "const select = document.getElementById('choices'); const first = document.getElementById('first'); const grouped = document.getElementById('grouped'); const disabled = document.getElementById('disabled'); const outside = document.getElementById('outside'); const nested = document.getElementById('nested'); const multipleOption = document.getElementById('multiple-option'); const div = document.getElementById('other'); let events = 0; select.addEventListener('input', () => events++); select.addEventListener('change', () => events++); const initial = `${first.selected}|${grouped.selected}|${disabled.selected}|${select.selectedIndex}`; grouped.selected = 'yes'; const afterGroup = `${first.selected}|${grouped.selected}|${select.selectedIndex}|${first.hasAttribute('selected')}|${grouped.hasAttribute('selected')}`; disabled.selected = true; const afterDisabled = `${grouped.selected}|${disabled.selected}|${select.selectedIndex}`; disabled.selected = false; const afterClear = `${first.selected}|${grouped.selected}|${disabled.selected}|${select.selectedIndex}`; const unsupported = !('selected' in outside) && outside.selected === undefined && !('selected' in nested) && !('selected' in multipleOption) && !('selected' in div); `${initial}|${afterGroup}|${afterDisabled}|${afterClear}|${events}|${unsupported}`"
            ),
            Ok(ScriptValue::String(
                "true|false|false|0|false|true|1|true|false|false|true|2|false|false|false|-1|0|true".into()
            ))
        );
        assert_eq!(
            runtime.with_document(|document| document.select_selected_index(select)),
            Ok(Some(-1))
        );
        assert_eq!(
            runtime.with_document(|document| document.has_element_attribute(first, "selected")),
            Ok(Ok(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.has_element_attribute(grouped, "selected")),
            Ok(Ok(false))
        );
    }

    #[test]
    fn selected_reflection_tracks_multiple_attribute_changes() {
        let mut document = Document::new();
        let select = document
            .create_element("select", vec![Attribute::new("id", "single")])
            .expect("single select fits document limits");
        let selected = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "single-option"),
                    Attribute::new("selected", ""),
                ],
            )
            .expect("selected option fits document limits");
        let multiple = document
            .create_element(
                "select",
                vec![
                    Attribute::new("id", "multiple"),
                    Attribute::new("multiple", ""),
                ],
            )
            .expect("multiple select fits document limits");
        let multiple_option = document
            .create_element("option", vec![Attribute::new("id", "multiple-option")])
            .expect("multiple option fits document limits");
        document
            .append_child(document.root(), select)
            .expect("single select is detached");
        document
            .append_child(select, selected)
            .expect("selected option is detached");
        document
            .append_child(document.root(), multiple)
            .expect("multiple select is detached");
        document
            .append_child(multiple, multiple_option)
            .expect("multiple option is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "const select = document.getElementById('single'); const selected = document.getElementById('single-option'); const multiple = document.getElementById('multiple'); const multipleOption = document.getElementById('multiple-option'); const initiallySingle = ('selected' in selected) && selected.selected && ('selectedIndex' in select) && ('value' in select); Object.freeze(select); Object.freeze(selected); select.setAttribute('MULTIPLE', ''); const becameMultiple = !('selected' in selected) && selected.selected === undefined && !('selectedIndex' in select) && !('value' in select) && select.value === undefined; select.toggleAttribute('multiple', false); const becameSingle = ('selected' in selected) && selected.selected && ('selectedIndex' in select) && ('value' in select); select.setAttribute('size', '2'); selected.selected = false; const frozenOptionWrite = !selected.selected && select.selectedIndex === -1; const initiallyMultiple = !('selected' in multipleOption) && multipleOption.selected === undefined && !('selectedIndex' in multiple) && !('value' in multiple) && multiple.value === undefined; multiple.removeAttribute('multiple'); const multipleBecameSingle = ('selected' in multipleOption) && multipleOption.selected && ('selectedIndex' in multiple) && ('value' in multiple); `${initiallySingle}|${becameMultiple}|${becameSingle}|${frozenOptionWrite}|${initiallyMultiple}|${multipleBecameSingle}`"
            ),
            Ok(ScriptValue::String("true|true|true|true|true|true".into()))
        );
    }

    #[test]
    fn textarea_value_property_normalizes_line_endings_without_changing_children() {
        let mut document = Document::new();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("id", "message")])
            .expect("textarea fits document limits");
        let child = document
            .create_text("default\r\ntext")
            .expect("default text fits document limits");
        document
            .append_child(document.root(), textarea)
            .expect("textarea is detached");
        document
            .append_child(textarea, child)
            .expect("default text is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime
                .evaluate("globalThis.message = document.getElementById('message'); message.value"),
            Ok(ScriptValue::String("default\ntext".into()))
        );
        assert_eq!(
            runtime.evaluate("message.value = 'live\\r\\ntext\\rlast'; message.value"),
            Ok(ScriptValue::String("live\ntext\nlast".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.textarea_value(textarea)),
            Ok(Some("live\ntext\nlast".into()))
        );
        assert!(matches!(
            runtime.with_document(|document| {
                document.node(child).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Text(text) if &**text == "default\r\ntext")
                })
            }),
            Ok(true)
        ));
        let dirty_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate("message.value = 'live\\ntext\\nlast'; message.value"),
            Ok(ScriptValue::String("live\ntext\nlast".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(dirty_revision),
            "reassigning the same normalized dirty value is a no-op"
        );
    }

    #[test]
    fn textarea_selection_properties_use_grapheme_safe_utf16_offsets() {
        let mut document = Document::new();
        let value = "A🙂e\u{301}";
        let textarea = document
            .create_element(
                "textarea",
                vec![
                    Attribute::new("id", "message"),
                    Attribute::new("readonly", ""),
                ],
            )
            .expect("textarea fits default document limits");
        let child = document
            .create_text(value)
            .expect("textarea value fits default document limits");
        document
            .append_child(document.root(), textarea)
            .expect("textarea is detached");
        document
            .append_child(textarea, child)
            .expect("textarea text is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.message = document.getElementById('message'); \
                 message.value === 'A🙂é' && message.readOnly && \
                 message.selectionStart === 0 && message.selectionEnd === 0 && \
                 message.selectionDirection === 'none'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "textarea exposes value, readonly state and collapsed selection endpoints"
        );
        assert_eq!(
            runtime.evaluate(
                "message.setSelectionRange(2, 3, 'backward'); \
                 message.selectionStart === 1 && message.selectionEnd === 3 && \
                 message.selectionDirection === 'backward'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "offsets inside an emoji snap to the preceding grapheme boundary"
        );
        assert_eq!(
            runtime.with_document(|document| {
                (
                    document.text_input_selection_range(textarea),
                    document.text_input_selection_is_backward(textarea),
                )
            }),
            Ok((Some((1, 5)), Some(true)))
        );
        assert_eq!(
            runtime.evaluate(
                "message.selectionStart = 0; \
                 message.selectionStart === 0 && message.selectionEnd === 3 && \
                 message.selectionDirection === 'backward'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "endpoint setters preserve the existing backward orientation"
        );
        assert_eq!(
            runtime.evaluate(
                "message.select(); \
                 message.selectionStart === 0 && message.selectionEnd === 5 && \
                 message.selectionDirection === 'none'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "select() selects the full value even when readonly"
        );
        assert_eq!(
            runtime.with_document(|document| document.text_input_selection_range(textarea)),
            Ok(Some((0, value.len())))
        );
        let mut select_targets = Vec::new();
        assert_eq!(
            runtime.drain_pending_select_events(|target| {
                select_targets.push(target);
                true
            }),
            0
        );
        assert_eq!(select_targets, vec![textarea; 3]);

        assert_eq!(
            runtime.evaluate(
                "message.readOnly = false; !message.readOnly && \
                 message.readOnly === false"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.has_element_attribute(textarea, "readonly")),
            Ok(Ok(false))
        );
        assert_eq!(
            runtime.evaluate("message.readOnly = true; message.readOnly"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.has_element_attribute(textarea, "readonly")),
            Ok(Ok(true))
        );
    }

    #[test]
    fn disabled_property_reflects_boolean_attribute_on_supported_controls() {
        let (document, checkbox, radio) = document_with_checkbox();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); checkbox.disabled"
            ),
            Ok(ScriptValue::Boolean(false))
        );
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        runtime
            .with_document_mut(|document| {
                document.set_element_attribute_value(checkbox, "disabled", "false")
            })
            .expect("document remains bound")
            .expect("attribute update succeeds");
        assert_eq!(
            runtime.evaluate("checkbox.disabled"),
            Ok(ScriptValue::Boolean(true)),
            "boolean reflection uses attribute presence rather than its value"
        );

        assert_eq!(
            runtime.evaluate("checkbox.disabled = 'false'; checkbox.disabled"),
            Ok(ScriptValue::Boolean(true)),
            "nonempty strings use JavaScript Boolean conversion"
        );
        let disabled_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(disabled_revision, initial_revision + 2);
        assert_eq!(
            runtime.with_document(|document| document.checkbox_is_disabled(checkbox)),
            Ok(Some(true))
        );
        assert!(
            runtime
                .with_document(|document| matches!(
                    document.node(checkbox).map(acro_dom::Node::kind),
                    Some(acro_dom::NodeKind::Element(element))
                        if element.attributes.last().is_some_and(|attribute| {
                            attribute.name.as_ref() == "disabled" && attribute.value.is_empty()
                        })
                ))
                .expect("document remains bound")
        );

        assert_eq!(
            runtime.evaluate("checkbox.disabled = 0; checkbox.disabled"),
            Ok(ScriptValue::Boolean(false))
        );
        let enabled_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(enabled_revision, disabled_revision + 1);
        assert_eq!(
            runtime.with_document(|document| document.checkbox_is_disabled(checkbox)),
            Ok(Some(false))
        );

        assert_eq!(
            runtime.evaluate("checkbox.disabled = Symbol('disabled'); checkbox.disabled"),
            Ok(ScriptValue::Boolean(true)),
            "Boolean conversion accepts Symbols"
        );
        let symbol_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(symbol_revision, enabled_revision + 1);
        assert_eq!(
            runtime.evaluate("checkbox.disabled = 1; checkbox.disabled"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(symbol_revision),
            "repeated presence writes are no-ops"
        );

        assert_eq!(
            runtime.evaluate("document.getElementById('radio').disabled = true"),
            Ok(ScriptValue::Boolean(true)),
            "disabled is reflected for radio inputs even though radio activation is unsupported"
        );
        assert_eq!(
            runtime.with_document(|document| document.node(radio).map(|node| matches!(
                node.kind(),
                acro_dom::NodeKind::Element(element)
                    if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "disabled")
            ))),
            Ok(Some(true))
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('missing')"),
            Ok(ScriptValue::Null)
        );
        runtime
            .with_document_mut(|document| {
                let text = document.create_text("child")?;
                document.append_child(radio, text)?;
                Ok::<_, acro_dom::DomError>(())
            })
            .expect("document remains bound")
            .expect("text node fits the document");
        assert_eq!(
            runtime.evaluate("document.getElementById('radio').firstChild.disabled"),
            Err(ScriptError::EvaluationFailed),
            "text nodes do not expose the form-control property"
        );
    }

    #[test]
    fn read_only_property_reflects_boolean_attribute_on_input_elements() {
        let mut document = Document::new();
        let text_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("READONLY", "false"),
                ],
            )
            .expect("text input fits default document limits");
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .expect("fieldset fits default document limits");
        let inherited_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "inherited-input"),
                    Attribute::new("type", "text"),
                ],
            )
            .expect("fieldset input fits default document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits default document limits");
        for node in [text_input, checkbox, fieldset, div] {
            document
                .append_child(document.root(), node)
                .expect("element is detached");
        }
        document
            .append_child(fieldset, inherited_input)
            .expect("input is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.input = document.getElementById('text-input'); input.readOnly"
            ),
            Ok(ScriptValue::Boolean(true)),
            "the getter uses case-insensitive attribute presence"
        );
        assert_eq!(
            runtime.evaluate(
                "globalThis.inheritedInput = document.getElementById('inherited-input'); inheritedInput.readOnly"
            ),
            Ok(ScriptValue::Boolean(false)),
            "a disabled fieldset does not affect the reflected property"
        );
        assert_eq!(
            runtime.with_document(|document| document.text_input_is_read_only(inherited_input)),
            Ok(Some(false)),
            "the direct readonly state remains false under a disabled fieldset"
        );
        assert_eq!(
            runtime.with_document(|document| {
                document.supported_form_control_is_disabled(inherited_input)
            }),
            Ok(Some(true)),
            "effective disabled state remains separate from the reflected property"
        );

        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("input.readOnly = true; input.readOnly"),
            Ok(ScriptValue::Boolean(true))
        );
        let normalized_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(normalized_revision, initial_revision + 1);
        assert_eq!(
            runtime.with_document(
                |document| document.get_element_attribute_value(text_input, "readonly")
            ),
            Ok(Ok(Some(String::new()))),
            "true normalizes the existing boolean attribute value"
        );
        assert_eq!(
            runtime.with_document(|document| document.text_input_is_read_only(text_input)),
            Ok(Some(true)),
            "the existing mutability state reads the reflected attribute immediately"
        );

        assert_eq!(
            runtime.evaluate("input.readOnly = true; input.readOnly"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(normalized_revision),
            "repeated presence writes are no-ops"
        );
        assert_eq!(
            runtime.evaluate("input.readOnly = 0; input.readOnly"),
            Ok(ScriptValue::Boolean(false))
        );
        let writable_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(writable_revision, normalized_revision + 1);
        assert_eq!(
            runtime.with_document(|document| document.text_input_is_read_only(text_input)),
            Ok(Some(false)),
            "false removes the attribute and makes the supported text input writable"
        );

        assert_eq!(
            runtime.evaluate("input.readOnly = 'false'; input.readOnly"),
            Ok(ScriptValue::Boolean(true)),
            "nonempty strings use JavaScript Boolean conversion"
        );
        let present_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(present_revision, writable_revision + 1);
        assert_eq!(
            runtime.evaluate("input.readOnly = Symbol('readonly'); input.readOnly"),
            Ok(ScriptValue::Boolean(true)),
            "Boolean conversion accepts Symbols"
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(present_revision),
            "setting an already-present attribute is a no-op"
        );

        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); checkbox.readOnly = true; checkbox.readOnly"
            ),
            Ok(ScriptValue::Boolean(true)),
            "the property is exposed on the input wrapper subset"
        );
        assert_eq!(
            runtime.with_document(|document| document.has_element_attribute(checkbox, "readonly")),
            Ok(Ok(true))
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').readOnly"),
            Err(ScriptError::EvaluationFailed),
            "non-input elements reject the input property"
        );
    }

    #[test]
    fn input_select_method_selects_supported_live_value_without_focus_or_editing() {
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦B";
        let text_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                    Attribute::new("readonly", ""),
                ],
            )
            .expect("text input fits default document limits");
        let empty_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "empty-input"),
                    Attribute::new("type", "text"),
                ],
            )
            .expect("empty text input fits default document limits");
        let search_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "search-input"),
                    Attribute::new("type", "search"),
                    Attribute::new("value", "query"),
                ],
            )
            .expect("search input fits default document limits");
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits default document limits");
        for node in [text_input, empty_input, search_input, checkbox, div] {
            document
                .append_child(document.root(), node)
                .expect("element is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let initial_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate(
                "globalThis.input = document.getElementById('text-input'); input.select()"
            ),
            Ok(ScriptValue::Undefined)
        );
        let selected_revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(selected_revision, initial_revision + 1);
        assert_eq!(
            runtime.with_document(|document| (
                document.text_input_value(text_input),
                document.text_input_selection_range(text_input),
                document.text_input_caret_offset(text_input),
                document.text_input_is_read_only(text_input),
            )),
            Ok((
                Some(value.to_owned()),
                Some((0, value.len())),
                Some(value.len()),
                Some(true),
            )),
            "selection uses the live UTF-8 value boundaries and works for read-only inputs"
        );
        assert_eq!(
            runtime.evaluate("input.select()"),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(selected_revision),
            "reselecting the existing range is a no-op"
        );

        let new_value = "e\u{301}🙂";
        assert_eq!(
            runtime.evaluate(&format!("input.value = '{new_value}'; input.select()")),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.text_input_value(text_input),
                document.text_input_selection_range(text_input),
            )),
            Ok((Some(new_value.to_owned()), Some((0, new_value.len())),)),
            "selection follows the current dirty value and ends on a grapheme boundary"
        );

        let before_empty = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document remains bound");
        assert_eq!(
            runtime.evaluate("document.getElementById('empty-input').select()"),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.text_input_selection_range(empty_input),
                document.text_input_caret_offset(empty_input),
                document.mutation_revision(),
            )),
            Ok((None, Some(0), before_empty)),
            "selecting an empty value is a no-op"
        );

        for id in ["search-input", "checkbox"] {
            assert_eq!(
                runtime.evaluate(&format!("document.getElementById('{id}').select()")),
                Ok(ScriptValue::Undefined),
                "input types outside the text-value subset are harmless no-ops"
            );
        }
        assert_eq!(
            runtime.evaluate("document.getElementById('div').select()"),
            Err(ScriptError::EvaluationFailed),
            "non-input receivers reject select through the existing binding error"
        );
    }

    #[test]
    fn input_selection_endpoint_properties_report_utf16_offsets() {
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦e\u{301}🙂";
        let value_bytes = value.len();
        let value_utf16 = value.encode_utf16().count();
        let after_family_bytes = "A👨‍👩‍👧‍👦".len();
        let after_family_utf16 = "A👨‍👩‍👧‍👦".encode_utf16().count();
        let text_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "A\r\n👨‍👩‍👧‍👦e\u{301}🙂"),
                    Attribute::new("readonly", ""),
                ],
            )
            .expect("text input fits default document limits");
        let empty_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "empty-input"),
                    Attribute::new("type", "text"),
                ],
            )
            .expect("empty text input fits default document limits");
        let search_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "search-input"),
                    Attribute::new("type", "search"),
                ],
            )
            .expect("search input fits default document limits");
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "checkbox"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        let div = document
            .create_element("div", vec![Attribute::new("id", "div")])
            .expect("div fits default document limits");
        for node in [text_input, empty_input, search_input, checkbox, div] {
            document
                .append_child(document.root(), node)
                .expect("element is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.input = document.getElementById('text-input'); \
                 input.selectionStart === 0 && input.selectionEnd === 0 && \
                 input.selectionDirection === 'none'",
            ),
            Ok(ScriptValue::Boolean(true)),
            "an untouched input starts at the value beginning"
        );
        assert_eq!(
            runtime.with_document_mut(|document| {
                document.set_text_input_caret_offset(text_input, after_family_bytes)
            }),
            Ok(Ok(true))
        );
        assert_eq!(
            runtime.evaluate(&format!(
                "input.selectionStart === {after_family_utf16} && \
                 input.selectionEnd === {after_family_utf16}"
            )),
            Ok(ScriptValue::Boolean(true)),
            "a collapsed caret after an astral grapheme maps to its UTF-16 code-unit offset"
        );
        assert_eq!(
            runtime.evaluate(&format!(
                "input.setSelectionRange(2, {}, 'backward'); \
                 input.selectionStart === 1 && input.selectionEnd === {after_family_utf16} && \
                 input.selectionDirection === 'backward'",
                after_family_utf16 + 1
            )),
            Ok(ScriptValue::Boolean(true)),
            "UTF-16 offsets inside graphemes snap backward to their preceding boundaries"
        );
        assert_eq!(
            runtime.with_document(|document| {
                document.text_input_selection_is_backward(text_input)
            }),
            Ok(Some(true)),
            "setSelectionRange preserves backward anchor/focus orientation"
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionStart = 0; \
                 input.selectionStart === 0 && input.selectionEnd > 1 && \
                 input.selectionDirection === 'backward'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "the selectionStart setter preserves the existing range orientation"
        );
        assert_eq!(
            runtime.with_document(|document| {
                document.text_input_selection_is_backward(text_input)
            }),
            Ok(Some(true))
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionEnd = 0; \
                 input.selectionStart === 0 && input.selectionEnd === 0"
            ),
            Ok(ScriptValue::Boolean(true)),
            "selectionEnd below selectionStart collapses at the new end"
        );
        assert_eq!(
            runtime.evaluate(&format!(
                "input.setSelectionRange(1, {after_family_utf16}); \
                 input.selectionStart === 1 && \
                 input.selectionEnd === {after_family_utf16} && \
                 input.selectionDirection === 'none'"
            )),
            Ok(ScriptValue::Boolean(true)),
            "the default none direction uses the model's forward orientation"
        );
        assert_eq!(
            runtime.with_document(|document| {
                document.text_input_selection_is_backward(text_input)
            }),
            Ok(Some(false))
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionDirection = 'backward'; \
                 input.selectionDirection === 'backward' && \
                 input.selectionStart === 1 && input.selectionEnd > 1"
            ),
            Ok(ScriptValue::Boolean(true)),
            "setting direction preserves ordered endpoints and updates anchor/focus orientation"
        );
        let direction_revision = runtime
            .with_document(Document::mutation_revision)
            .expect("bound document is readable");
        assert_eq!(
            runtime.evaluate(
                "input.selectionDirection = 'forward'; \
                 input.selectionDirection === 'forward'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.with_document(Document::mutation_revision),
            Ok(direction_revision + 1),
            "a direction-only update advances the DOM revision"
        );
        assert_eq!(
            runtime.evaluate(
                "input.setSelectionRange(1, 2, 'invalid'); \
                 input.selectionDirection === 'none' && \
                 input.setSelectionRange(1, 1, 'backward') === undefined && \
                 input.selectionDirection === 'backward' && \
                 input.selectionStart === 1 && input.selectionEnd === 1"
            ),
            Ok(ScriptValue::Boolean(true)),
            "invalid directions reset to none while collapsed ranges retain explicit direction"
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionDirection = 'invalid'; \
                 input.selectionDirection === 'none'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "invalid property values reset direction to none"
        );
        assert_eq!(
            runtime.evaluate("input.selectionDirection = Symbol()"),
            Err(ScriptError::EvaluationFailed),
            "selectionDirection uses captured DOMString conversion and rejects Symbols"
        );
        assert_eq!(
            runtime.evaluate("input.setSelectionRange()"),
            Err(ScriptError::EvaluationFailed),
            "setSelectionRange requires both endpoint arguments"
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionStart === 1 && input.selectionEnd === 1 && \
                 input.selectionDirection === 'none'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "omitted endpoints leave the current selection unchanged"
        );
        assert_eq!(
            runtime.evaluate("input.setSelectionRange(0)"),
            Err(ScriptError::EvaluationFailed),
            "setSelectionRange rejects a missing end argument"
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionStart === 1 && input.selectionEnd === 1 && \
                 input.selectionDirection === 'none'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "a missing end argument leaves the current selection unchanged"
        );
        assert_eq!(
            runtime.evaluate(&format!(
                "input.setSelectionRange(-1, -1); \
                 input.selectionStart === {value_utf16} && \
                 input.selectionEnd === {value_utf16}"
            )),
            Ok(ScriptValue::Boolean(true)),
            "Web IDL unsigned-long conversion and range clamping reach the value end"
        );
        assert_eq!(
            runtime.evaluate("input.setSelectionRange(Symbol(), 0)"),
            Err(ScriptError::EvaluationFailed),
            "offset conversion rejects Symbols through ToNumber"
        );
        assert_eq!(
            runtime.evaluate("input.setSelectionRange(0n, 1)"),
            Err(ScriptError::EvaluationFailed),
            "unsigned-long conversion rejects BigInts through ToNumber"
        );
        assert_eq!(
            runtime.with_document_mut(|document| {
                document.set_text_input_selection_offsets(text_input, value_bytes, 1)
            }),
            Ok(Ok(true))
        );
        assert_eq!(
            runtime.evaluate(&format!(
                "input.selectionStart === 1 && input.selectionEnd === {value_utf16}"
            )),
            Ok(ScriptValue::Boolean(true)),
            "reverse selections expose ordered endpoints"
        );
        assert_eq!(
            runtime.evaluate(
                "input.value = 'é🙂'; \
                 input.selectionStart === 4 && input.selectionEnd === 4"
            ),
            Ok(ScriptValue::Boolean(true)),
            "dirty combining and astral values report their current collapsed offset"
        );
        assert_eq!(
            runtime.evaluate(
                "input.select(); \
                 input.selectionStart === 0 && input.selectionEnd === 4 && \
                 input.selectionDirection === 'none'"
            ),
            Ok(ScriptValue::Boolean(true)),
            "select() updates the same endpoint properties"
        );
        assert_eq!(
            runtime.evaluate(
                "input.value = 'abcdef'; \
                 input.setSelectionRange(3, 5, 'backward'); \
                 input.selectionEnd = 2; \
                 input.selectionStart === 2 && input.selectionEnd === 2"
            ),
            Ok(ScriptValue::Boolean(true)),
            "selectionEnd below the current start collapses at the new end"
        );
        assert_eq!(
            runtime.evaluate(
                "input.selectionStart = 9; \
                 input.selectionStart === 6 && input.selectionEnd === 6"
            ),
            Ok(ScriptValue::Boolean(true)),
            "selectionStart beyond the current end collapses at its clamped offset"
        );
        assert_eq!(
            runtime.evaluate(
                "const empty = document.getElementById('empty-input'); \
                 empty.selectionStart === 0 && empty.selectionEnd === 0 && \
                 document.getElementById('search-input').selectionStart === null && \
                 document.getElementById('search-input').selectionEnd === null && \
                 document.getElementById('search-input').selectionDirection === null && \
                 document.getElementById('checkbox').selectionStart === null && \
                 document.getElementById('checkbox').selectionEnd === null"
            ),
            Ok(ScriptValue::Boolean(true)),
            "empty supported inputs return zero and unsupported input types return null"
        );
        assert_eq!(
            runtime.evaluate(
                "const inputPrototype = Object.getPrototypeOf(Object.getPrototypeOf(Object.getPrototypeOf(Object.getPrototypeOf(input)))); \
                 Object.getOwnPropertyDescriptor(inputPrototype, \
                 'selectionStart').set instanceof Function && \
                 Object.getOwnPropertyDescriptor(inputPrototype, \
                 'selectionEnd').set instanceof Function && \
                 Object.getOwnPropertyDescriptor(inputPrototype, \
                 'selectionDirection').set instanceof Function && \
                 Object.getOwnPropertyDescriptor(inputPrototype, \
                 'setSelectionRange').value.length === 2"
            ),
            Ok(ScriptValue::Boolean(true)),
            "selection endpoints are writable and setSelectionRange has two required arguments"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('search-input').selectionStart = 1"),
            Err(ScriptError::EvaluationFailed),
            "unsupported input states reject selection mutation"
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('search-input').selectionDirection = 'backward'"
            ),
            Err(ScriptError::EvaluationFailed),
            "unsupported input states reject selectionDirection writes"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').setSelectionRange(0, 0)"),
            Err(ScriptError::EvaluationFailed),
            "non-input receivers reject setSelectionRange through the binding error"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').selectionStart"),
            Err(ScriptError::EvaluationFailed),
            "non-input receivers reject selection access through the existing binding error"
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('div').selectionDirection"),
            Err(ScriptError::EvaluationFailed),
            "non-input receivers reject selectionDirection access through the binding error"
        );
    }

    #[test]
    fn disabled_property_reports_own_attribute_not_fieldset_inheritance() {
        let mut document = Document::new();
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .expect("fieldset fits default document limits");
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
            .append_child(document.root(), fieldset)
            .expect("fieldset is detached");
        document
            .append_child(fieldset, checkbox)
            .expect("checkbox is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate("document.getElementById('checkbox').disabled"),
            Ok(ScriptValue::Boolean(false))
        );
        assert_eq!(
            runtime.with_document(|document| document.checkbox_is_disabled(checkbox)),
            Ok(Some(true)),
            "the fieldset affects effective disabled state without changing the reflected property"
        );
    }

    #[test]
    fn class_name_updates_obey_attribute_and_string_payload_limits() {
        let mut attribute_limited = Document::with_limits(DocumentLimits {
            max_nodes: 2,
            max_attributes: 1,
            max_string_payload_bytes: 32,
        })
        .expect("custom limits are valid");
        let element = attribute_limited
            .create_element("div", vec![Attribute::new("id", "x")])
            .expect("element fits custom limits");
        attribute_limited
            .append_child(attribute_limited.root(), element)
            .expect("element is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(attribute_limited)
            .expect("document binds");
        let before_attribute_failure = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("document.getElementById('x').className = 'active'"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_attribute_failure)
        );

        let mut string_limited = Document::with_limits(DocumentLimits {
            max_nodes: 2,
            max_attributes: 2,
            max_string_payload_bytes: 10,
        })
        .expect("custom limits are valid");
        let element = string_limited
            .create_element(
                "p",
                vec![Attribute::new("id", "x"), Attribute::new("class", "x")],
            )
            .expect("element exactly fits the string limit");
        string_limited
            .append_child(string_limited.root(), element)
            .expect("element is detached");
        runtime
            .bind_document(string_limited)
            .expect("second document binds");
        let before_string_failure = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("document.getElementById('x').className = 'long'"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('x').className"),
            Ok(ScriptValue::String("x".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(before_string_failure)
        );
    }

    #[test]
    fn form_reset_dispatches_cancelable_bubbling_event_before_resetting_controls() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        let result = runtime.evaluate(
            "globalThis.trace = []; globalThis.form = document.getElementById('form'); globalThis.outer = document.getElementById('outer'); globalThis.field = document.getElementById('field'); globalThis.lastReset = null; field.value = 'edited'; outer.addEventListener('reset', event => trace.push(['capture', event.target === form, event.currentTarget === outer, event.eventPhase].join(':')), true); form.addEventListener('reset', function(event) { lastReset = event; trace.push(['target', event.type, event.bubbles, event.cancelable, event.isTrusted, event.composed, event.defaultPrevented, event.eventPhase, event.target === form, event.currentTarget === form, this === form, Object.isFrozen(event), field.value].join(':')); }); outer.addEventListener('reset', event => trace.push(['bubble', event.target === form, event.currentTarget === outer, event.eventPhase, event.defaultPrevented].join(':'))); field.addEventListener('input', () => trace.push('input')); field.addEventListener('change', () => trace.push('change')); form.reset(); trace.join('|') + '|default:' + field.value + '|after:' + (lastReset.currentTarget === null)",
        );
        assert_eq!(
            result,
            Ok(ScriptValue::String(
                "capture:true:true:1|target:reset:true:true:true:false:false:2:true:true:true:true:edited|bubble:true:true:3:false|default:default|after:true".into()
            ))
        );
    }

    #[test]
    fn form_reset_cancellation_prevents_the_default_action() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.observed = ''; globalThis.cancelReset = event => { observed += event.defaultPrevented + ':' + field.value; event.preventDefault(); }; field.value = 'edited'; form.addEventListener('reset', cancelReset); form.reset(); observed + ':' + field.value"
            ),
            Ok(ScriptValue::String("false:edited:edited".into()))
        );
        assert_eq!(
            runtime.evaluate("form.removeEventListener('reset', cancelReset)"),
            Ok(ScriptValue::Undefined)
        );
    }

    #[test]
    fn passive_once_reset_listener_cannot_cancel_and_is_removed_before_invocation() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.calls = 0; const listener = event => { calls++; event.preventDefault(); }; field.value = 'edited'; form.addEventListener('reset', listener, { once: true, passive: true }); form.reset(); field.value = 'edited-again'; form.reset(); calls + ':' + field.value + ':' + form.removeEventListener('reset', listener)"
            ),
            Ok(ScriptValue::String("1:default:undefined".into()))
        );
    }

    #[test]
    fn form_reset_listener_errors_are_reported_without_canceling_reset_or_emitting_input_events() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.trace = []; field.value = 'edited'; field.addEventListener('input', () => trace.push('input')); field.addEventListener('change', () => trace.push('change')); form.addEventListener('reset', () => { trace.push('throw'); throw new Error('listener failure'); }); form.addEventListener('reset', () => trace.push('continued')); form.reset(); trace.join('|') + ':' + field.value"
            ),
            Ok(ScriptValue::String("throw|continued:default".into()))
        );
    }

    #[test]
    fn form_reset_reentry_is_ignored_while_the_same_form_is_resetting() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.form = document.getElementById('form'); globalThis.outer = document.getElementById('outer'); globalThis.field = document.getElementById('field'); globalThis.nested = false; field.value = 'edited'; form.addEventListener('reset', function(event) { if (!nested) { nested = true; form.reset(); nested = false; trace.push(['outer-resume', event.currentTarget === form, event.eventPhase, event.defaultPrevented].join(':')); } else { trace.push('inner-first'); event.preventDefault(); } }); form.addEventListener('reset', event => trace.push(['target-second', event.currentTarget === form, event.eventPhase, event.defaultPrevented].join(':'))); outer.addEventListener('reset', event => trace.push(['ancestor', event.currentTarget === outer, event.eventPhase, event.defaultPrevented].join(':'))); form.reset(); trace.join('|') + '|value:' + field.value"
            ),
            Ok(ScriptValue::String(
                "outer-resume:true:2:false|target-second:true:2:false|ancestor:true:3:false|value:default".into()
            ))
        );
    }

    #[test]
    fn form_reset_reentry_does_not_dispatch_recursively_and_non_form_reset_is_rejected() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.calls = 0; field.value = 'edited'; form.addEventListener('reset', () => { calls++; form.reset(); }); form.reset(); calls === 1 && field.value === 'default'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("field.reset()"),
            Err(ScriptError::EvaluationFailed)
        );
    }

    #[test]
    fn form_reset_host_dispatch_shares_the_same_form_reset_lock() {
        let (document, form) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.calls = 0; field.value = 'edited'; form.addEventListener('reset', () => { calls++; form.reset(); }); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        let outcome = runtime
            .dispatch_form_reset_with_outcome(form)
            .expect("host reset dispatch completes");
        assert!(outcome.event_dispatched);
        assert!(!outcome.default_prevented);
        assert!(!outcome.listener_error);
        assert!(outcome.reset_applied);
        assert_eq!(
            runtime.evaluate("calls + ':' + field.value"),
            Ok(ScriptValue::String("1:default".into()))
        );
    }

    #[test]
    fn element_click_runs_bounded_button_and_input_reset_defaults() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.form = document.getElementById('form'); globalThis.outer = document.getElementById('outer'); globalThis.field = document.getElementById('field'); globalThis.button = document.createElement('button'); button.setAttribute('type', 'reset'); form.appendChild(button); globalThis.inputButton = document.createElement('input'); inputButton.setAttribute('type', 'reset'); inputButton.setAttribute('form', 'form'); outer.appendChild(inputButton); globalThis.disabledButton = document.createElement('button'); disabledButton.setAttribute('type', 'reset'); disabledButton.setAttribute('disabled', ''); form.appendChild(disabledButton); globalThis.badButton = document.createElement('button'); badButton.setAttribute('type', 'reset'); badButton.setAttribute('popovertarget', 'panel'); form.appendChild(badButton); globalThis.disabledClicks = 0; button.addEventListener('click', event => trace.push('button-click:' + event.isTrusted)); inputButton.addEventListener('click', event => trace.push('input-click:' + event.isTrusted)); disabledButton.addEventListener('click', () => disabledClicks++); form.addEventListener('reset', event => trace.push('reset:' + event.isTrusted + ':' + field.value)); field.addEventListener('input', () => trace.push('input-event')); field.addEventListener('change', () => trace.push('change-event')); field.value = 'edited'; button.click(); field.value = 'edited-again'; inputButton.click(); field.value = 'disabled'; disabledButton.click(); let actionError = ''; try { badButton.click(); } catch (error) { actionError = error.name; } trace.join('|') + '|default:' + field.value + '|disabled:' + disabledClicks + '|action:' + actionError"
            ),
            Ok(ScriptValue::String(
                "button-click:false|reset:true:edited|input-click:false|reset:true:edited-again|default:disabled|disabled:0|action:NotSupportedError".into()
            ))
        );
    }

    #[test]
    fn element_click_submit_dispatches_trusted_submit_event_with_submitter() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.button = document.createElement('button'); button.setAttribute('type', 'submit'); form.appendChild(button); globalThis.trace = []; button.addEventListener('click', event => trace.push(['click', event.isTrusted, event.defaultPrevented].join(':'))); form.addEventListener('submit', function(event) { trace.push(['submit', event.type, event.bubbles, event.cancelable, event.isTrusted, event.composed, event.defaultPrevented, event.submitter === button, event.eventPhase, this === form, Object.isFrozen(event)].join(':')); }); button.click(); trace.join('|')"
            ),
            Ok(ScriptValue::String(
                "click:false:false|submit:submit:true:true:true:false:false:true:2:true:true".into()
            ))
        );
    }

    #[test]
    fn element_click_submit_defaults_require_uncanceled_click_and_submit_events() {
        let (document, form) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.allowed = document.createElement('button'); allowed.setAttribute('type', 'submit'); allowed.setAttribute('id', 'allowed'); form.appendChild(allowed); globalThis.clickCanceled = document.createElement('button'); clickCanceled.setAttribute('type', 'submit'); form.appendChild(clickCanceled); clickCanceled.addEventListener('click', event => event.preventDefault()); globalThis.submitCanceled = document.createElement('button'); submitCanceled.setAttribute('type', 'submit'); form.appendChild(submitCanceled); form.addEventListener('submit', event => { if (event.submitter === submitCanceled) event.preventDefault(); }); clickCanceled.click(); submitCanceled.click(); allowed.click(); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        let mut requests = Vec::new();
        assert_eq!(
            runtime.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].form, form);
        assert!(
            runtime
                .with_document(|document| document.node(requests[0].submitter).is_some())
                .expect("document remains bound")
        );
    }

    #[test]
    fn element_click_submit_listener_errors_do_not_cancel_the_default() {
        let (document, form) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const form = document.getElementById('form'); const button = document.createElement('button'); button.setAttribute('type', 'submit'); form.appendChild(button); globalThis.trace = []; form.addEventListener('submit', () => { throw new Error('listener failure'); }); form.addEventListener('submit', event => trace.push(event.submitter === button)); button.click(); trace.join(',')"
            ),
            Ok(ScriptValue::String("true".into()))
        );

        let mut requests = Vec::new();
        assert_eq!(
            runtime.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].form, form);
    }

    #[test]
    fn element_click_submit_guards_same_form_reentry_but_allows_other_forms() {
        let (document, form) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.first = document.createElement('button'); first.setAttribute('type', 'submit'); first.setAttribute('id', 'first'); form.appendChild(first); globalThis.second = document.createElement('button'); second.setAttribute('type', 'submit'); form.appendChild(second); globalThis.otherForm = document.createElement('form'); document.getElementById('outer').appendChild(otherForm); globalThis.other = document.createElement('button'); other.setAttribute('type', 'submit'); otherForm.appendChild(other); globalThis.trace = []; form.addEventListener('submit', event => { trace.push('form:' + (event.submitter === first ? 'first' : 'second')); if (event.submitter === first) { second.click(); other.click(); } }); otherForm.addEventListener('submit', event => trace.push('other:' + (event.submitter === other))); first.click(); trace.join('|')"
            ),
            Ok(ScriptValue::String("form:first|other:true".into()))
        );

        let mut requests = Vec::new();
        assert_eq!(
            runtime.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), 2);
        assert_ne!(requests[0].form, form);
        assert_eq!(requests[1].form, form);
        assert_ne!(requests[0].submitter, requests[1].submitter);
    }

    #[test]
    fn element_click_submit_resolves_current_type_and_form_owner_after_click_listeners() {
        let (document, form) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.otherForm = document.createElement('form'); otherForm.setAttribute('id', 'other'); document.getElementById('outer').appendChild(otherForm); globalThis.button = document.createElement('button'); button.setAttribute('type', 'button'); button.setAttribute('id', 'submit-after-click'); form.appendChild(button); globalThis.submits = []; otherForm.addEventListener('submit', event => submits.push(event.submitter === button)); button.addEventListener('click', () => { button.setAttribute('type', 'submit'); button.setAttribute('form', 'other'); }); button.click(); submits.join(',')"
            ),
            Ok(ScriptValue::String("true".into()))
        );

        let mut requests = Vec::new();
        assert_eq!(
            runtime.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), 1);
        assert_ne!(requests[0].form, form);
        assert!(runtime
            .with_document(|document| matches!(
                document.node(requests[0].form).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("form")
            ))
            .expect("document remains bound"));
    }

    #[test]
    fn element_click_submit_keeps_captured_form_when_submit_listener_moves_submitter() {
        let (document, form) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.otherForm = document.createElement('form'); otherForm.setAttribute('id', 'other'); document.getElementById('outer').appendChild(otherForm); globalThis.button = document.createElement('button'); button.setAttribute('type', 'submit'); form.appendChild(button); globalThis.submits = []; form.addEventListener('submit', event => { submits.push(event.submitter === button); button.setAttribute('form', 'other'); }); otherForm.addEventListener('submit', () => submits.push(false)); button.click(); submits.join(',')"
            ),
            Ok(ScriptValue::String("true".into()))
        );

        let mut requests = Vec::new();
        assert_eq!(
            runtime.drain_pending_form_submissions(|request| {
                requests.push(request);
                true
            }),
            0
        );
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].form, form);
        assert!(
            runtime
                .with_document(|document| document
                    .form_owner_for_submit_activation(requests[0].submitter)
                    != Some((requests[0].form, requests[0].submitter)))
                .expect("submitter remains in the bound document")
        );
    }

    #[test]
    fn element_click_reset_activates_without_click_listeners() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.button = document.createElement('button'); button.setAttribute('type', 'reset'); form.appendChild(button); globalThis.input = document.createElement('input'); input.setAttribute('type', 'reset'); form.appendChild(input); field.value = 'button-edited'; button.click(); const buttonReset = field.value === 'default'; field.value = 'input-edited'; input.click(); buttonReset && field.value === 'default'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn element_click_reset_obeys_click_and_reset_cancellation_and_live_type() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.field = document.getElementById('field'); globalThis.button = document.createElement('button'); button.setAttribute('type', 'reset'); form.appendChild(button); globalThis.resets = 0; globalThis.cancelClick = event => event.preventDefault(); globalThis.cancelReset = event => event.preventDefault(); field.value = 'click-canceled'; button.addEventListener('click', cancelClick); button.click(); const clickStayed = field.value === 'click-canceled'; button.removeEventListener('click', cancelClick); form.addEventListener('reset', cancelReset); field.value = 'reset-canceled'; button.click(); const resetStayed = field.value === 'reset-canceled'; form.removeEventListener('reset', cancelReset); form.addEventListener('reset', () => resets++); button.setAttribute('type', 'button'); button.addEventListener('click', () => button.setAttribute('type', 'reset')); field.value = 'type-mutated'; button.click(); const typeMutationReset = field.value === 'default'; const nestedButton = document.createElement('button'); nestedButton.setAttribute('type', 'reset'); const child = document.createElement('span'); nestedButton.appendChild(child); form.appendChild(nestedButton); nestedButton.addEventListener('click', () => nestedButton.removeChild(child)); field.value = 'child-removed'; child.click(); clickStayed && resetStayed && typeMutationReset && resets === 2 && field.value === 'default'"
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn element_click_reset_resolves_form_owner_after_click_listeners() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.form = document.getElementById('form'); globalThis.outer = document.getElementById('outer'); globalThis.field = document.getElementById('field'); globalThis.otherForm = document.createElement('form'); otherForm.setAttribute('id', 'other-form'); outer.appendChild(otherForm); globalThis.otherField = document.createElement('input'); otherField.setAttribute('value', 'other-default'); otherForm.appendChild(otherField); globalThis.reset = document.createElement('input'); reset.setAttribute('type', 'reset'); reset.setAttribute('form', 'form'); outer.appendChild(reset); globalThis.trace = []; form.addEventListener('reset', () => trace.push('original')); otherForm.addEventListener('reset', () => trace.push('current')); reset.addEventListener('click', () => reset.setAttribute('form', 'other-form')); field.value = 'original-edited'; otherField.value = 'other-edited'; reset.click(); trace.join('|') + ':' + field.value + ':' + otherField.value"
            ),
            Ok(ScriptValue::String(
                "current:original-edited:other-default".into()
            ))
        );
    }

    #[test]
    fn registered_click_listener_receives_direct_target_and_mutates_the_bound_document() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.action = document.getElementById('action'); globalThis.lastClick = null; globalThis.clickBefore = null; globalThis.clickCount = 0; action.addEventListener('click', function(event) { lastClick = event; clickBefore = event.cancelable + ':' + event.defaultPrevented + ':' + Object.isFrozen(event) + ':' + event.isTrusted + ':' + Reflect.set(event, 'isTrusted', false); event.preventDefault(); clickCount++; document.getElementById('status').firstChild.data = event.type + ':' + (event.target === action) + ':' + (event.currentTarget === action) + ':' + (this === action); }); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(
            runtime.dispatch_click_with_outcome(action),
            Ok(ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: false,
            })
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("document.getElementById('status').textContent + ':' + clickCount + ':' + clickBefore + ':' + lastClick.defaultPrevented + ':' + (lastClick.currentTarget === null)"),
            Ok(ScriptValue::String(
                "click:true:true:true:2:true:false:true:true:false:true:true".into()
            ))
        );
        assert_eq!(
            runtime.dispatch_click_with_outcome(NodeId::from_index(3).unwrap()),
            Ok(ScriptClickDispatchOutcome::default())
        );
    }

    #[test]
    fn click_and_double_click_expose_bounded_frozen_detail_and_client_coordinates() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "const action = document.getElementById('action'); const status = document.getElementById('status').firstChild; const record = event => { status.data += event.type + ':' + event.detail + ':' + event.clientX + ',' + event.clientY + ':' + (event.type === 'click' ? [event.pointerId, event.pointerType, event.isPrimary, event.button, event.buttons].join(',') : event.pointerId === undefined) + ':' + event.isTrusted + ':' + Object.isFrozen(event) + ':' + Reflect.set(event, 'clientX', 9) + ':' + event.clientX + '|'; }; action.addEventListener('click', record); action.addEventListener('dblclick', record);"
            ),
            Ok(ScriptValue::Undefined)
        );

        for detail in [
            ClickEventDetail::PrimaryPointerClick,
            ClickEventDetail::PrimaryPointerDoubleClick,
        ] {
            assert!(
                runtime
                    .dispatch_click_with_detail_and_coordinates_outcome(action, detail, 12.5, 4.25)
                    .expect("click dispatch succeeds")
                    .listeners_invoked
            );
        }
        assert!(
            runtime
                .dispatch_click_with_detail_and_coordinates_outcome(
                    action,
                    ClickEventDetail::KeyboardActivation,
                    8.0,
                    9.0,
                )
                .expect("keyboard click dispatch succeeds")
                .listeners_invoked
        );
        assert!(
            runtime
                .dispatch_double_click_with_position_outcome(action, 15.25, 9.5)
                .expect("double-click dispatch succeeds")
                .listeners_invoked
        );

        assert_eq!(
            runtime.evaluate("document.getElementById('status').textContent"),
            Ok(ScriptValue::String(
                "Readyclick:1:12.5,4.25:1,mouse,false,0,0:true:true:false:12.5|click:2:12.5,4.25:1,mouse,false,0,0:true:true:false:12.5|click:0:0,0:-1,,false,0,0:true:true:false:0|dblclick:2:15.25,9.5:true:true:true:false:15.25|".into()
            ))
        );
    }

    #[test]
    fn element_click_dispatches_an_untrusted_synthetic_pointer_event_synchronously() {
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .expect("parent fits default document limits");
        let target = document
            .create_element("div", vec![Attribute::new("id", "target")])
            .expect("target fits default document limits");
        document
            .append_child(document.root(), parent)
            .expect("parent is detached");
        document
            .append_child(parent, target)
            .expect("target is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.parent = document.getElementById('parent'); globalThis.target = document.getElementById('target'); globalThis.trace = []; target.addEventListener('click', event => { trace.push(['target', event.isTrusted, event.detail, event.pointerId, event.pointerType, event.isPrimary, event.clientX, event.clientY, event.width, event.height, event.pressure, event.bubbles, event.cancelable, event.composed, event.target === target, Object.isFrozen(event), Reflect.set(event, 'isTrusted', true)].join(':')); target.click(); }); parent.addEventListener('click', event => trace.push('parent:' + (event.target === target))); for (const type of ['pointerdown', 'pointerup', 'pointermove']) target.addEventListener(type, () => trace.push(type)); const firstResult = target.click(); const secondResult = target.click(); trace.join('|') + ':' + (firstResult === undefined) + ':' + (secondResult === undefined)"
            ),
            Ok(ScriptValue::String(
                "target:false:0:0::false:0:0:1:1:0:true:true:true:true:true:false|parent:true|target:false:0:0::false:0:0:1:1:0:true:true:true:true:true:false|parent:true:true:true".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn button_type_button_click_keeps_its_no_default_and_reset_buttons_activate() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "form")])
            .expect("form fits default document limits");
        let button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "button"),
                    Attribute::new("TYPE", "BuTtOn"),
                ],
            )
            .expect("button fits default document limits");
        let submit_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "submit"),
                    Attribute::new("type", "submit"),
                ],
            )
            .expect("submit button fits default document limits");
        let reset_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "reset"),
                    Attribute::new("type", "reset"),
                ],
            )
            .expect("reset button fits default document limits");
        let command_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "command"),
                    Attribute::new("type", "button"),
                    Attribute::new("commandfor", "target"),
                    Attribute::new("command", "--custom"),
                ],
            )
            .expect("command button fits default document limits");
        let popover_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "popover"),
                    Attribute::new("type", "button"),
                    Attribute::new("popovertarget", "target"),
                ],
            )
            .expect("popover button fits default document limits");
        document
            .append_child(document.root(), form)
            .expect("form is detached");
        document
            .append_child(form, button)
            .expect("button is detached");
        for target in [submit_button, reset_button, command_button, popover_button] {
            document
                .append_child(form, target)
                .expect("button is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const form = document.getElementById('form'); const button = document.getElementById('button'); globalThis.trace = []; globalThis.defaults = []; form.addEventListener('click', event => trace.push('form:' + (event.target === button) + ':' + event.defaultPrevented)); form.addEventListener('reset', () => defaults.push('reset')); for (const type of ['input', 'change']) button.addEventListener(type, () => defaults.push(type)); button.addEventListener('click', event => { event.preventDefault(); trace.push(['button', event.isTrusted, event.detail, event.pointerId, event.pointerType, event.isPrimary, event.button, event.buttons, event.width, event.height, event.pressure, event.bubbles, event.cancelable, event.composed, event.defaultPrevented, Object.isFrozen(event), Reflect.set(event, 'isTrusted', true)].join(':')); button.click(); }); const result = button.click(); const errors = []; for (const id of ['submit', 'reset', 'command', 'popover']) { try { document.getElementById(id).click(); errors.push('missing error'); } catch (error) { errors.push(error.name); } } trace.join('|') + ':' + (result === undefined) + ':' + button.type + ':' + defaults.join(',') + ':' + errors.join(',')"
            ),
            Ok(ScriptValue::String(
                "button:false:0:0::false:0:0:1:1:0:true:true:true:true:true:false|form:true:true|form:false:false|form:false:false:true:button:reset:missing error,missing error,NotSupportedError,NotSupportedError".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn input_type_button_click_is_generic_and_reset_inputs_activate() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "form")])
            .expect("form fits default document limits");
        let button = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "button"),
                    Attribute::new("TYPE", "BuTtOn"),
                ],
            )
            .expect("input button fits default document limits");
        let popover_target = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "popover-target"),
                    Attribute::new("type", "button"),
                    Attribute::new("popovertarget", "target"),
                ],
            )
            .expect("popover input fits default document limits");
        let popover_action = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "popover-action"),
                    Attribute::new("type", "button"),
                    Attribute::new("popovertargetaction", "hide"),
                ],
            )
            .expect("popover input fits default document limits");
        let submit = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "submit"),
                    Attribute::new("type", "submit"),
                ],
            )
            .expect("submit input fits default document limits");
        let reset = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "reset"),
                    Attribute::new("type", "reset"),
                ],
            )
            .expect("reset input fits default document limits");
        let image = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "image"),
                    Attribute::new("type", "image"),
                ],
            )
            .expect("image input fits default document limits");
        let text = document
            .create_element(
                "input",
                vec![Attribute::new("id", "text"), Attribute::new("type", "text")],
            )
            .expect("text input fits default document limits");
        let default_type = document
            .create_element("input", vec![Attribute::new("id", "default-type")])
            .expect("default-type input fits default document limits");
        document
            .append_child(document.root(), form)
            .expect("form is detached");
        for control in [
            button,
            popover_target,
            popover_action,
            submit,
            reset,
            image,
            text,
            default_type,
        ] {
            document
                .append_child(form, control)
                .expect("input is detached");
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const form = document.getElementById('form'); const button = document.getElementById('button'); globalThis.trace = []; globalThis.defaults = []; let cancelAndReenter = true; form.addEventListener('click', event => trace.push('form:' + (event.target === button) + ':' + event.defaultPrevented)); form.addEventListener('reset', () => defaults.push('reset')); for (const type of ['input', 'change']) button.addEventListener(type, () => defaults.push(type)); button.addEventListener('click', event => { trace.push(['input', event.isTrusted, event.detail, event.pointerId, event.pointerType, event.isPrimary, event.button, event.buttons, event.width, event.height, event.pressure, event.bubbles, event.cancelable, event.composed, event.defaultPrevented, Object.isFrozen(event), Reflect.set(event, 'isTrusted', true)].join(':')); if (cancelAndReenter) { cancelAndReenter = false; event.preventDefault(); button.click(); } }); const canceledResult = button.click(); const uncanceledResult = button.click(); const errors = []; for (const id of ['popover-target', 'popover-action', 'submit', 'reset', 'image', 'text', 'default-type']) { try { document.getElementById(id).click(); errors.push('missing error'); } catch (error) { errors.push(error.name); } } trace.join('|') + ':' + (canceledResult === undefined) + ':' + (uncanceledResult === undefined) + ':' + button.type + ':' + defaults.join(',') + ':' + errors.join(',')"
            ),
            Ok(ScriptValue::String(
                "input:false:0:0::false:0:0:1:1:0:true:true:true:false:true:false|form:true:true|input:false:0:0::false:0:0:1:1:0:true:true:true:false:true:false|form:true:false|form:false:false|form:false:false:true:true:button:reset:NotSupportedError,NotSupportedError,missing error,missing error,NotSupportedError,NotSupportedError,NotSupportedError".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn checkbox_element_click_toggles_before_click_and_fires_trusted_input_then_change() {
        let (document, _, checkbox) = document_with_nested_checkbox(true);
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.parent = document.getElementById('parent'); globalThis.checkbox = document.getElementById('checkbox'); globalThis.trace = []; globalThis.pointerEvents = 0; globalThis.clickCount = 0; globalThis.inputEvent = null; globalThis.changeEvent = null; checkbox.addEventListener('click', event => { clickCount++; trace.push(['click', event.isTrusted, checkbox.checked, event.detail, event.pointerId, event.pointerType, event.isPrimary, event.clientX, event.clientY, event.width, event.height, event.pressure, event.bubbles, event.cancelable, event.composed, event.target === checkbox].join(':')); checkbox.click(); }); parent.addEventListener('click', event => trace.push('parent-click:' + (event.target === checkbox))); for (const type of ['pointerdown', 'pointerup', 'pointermove']) checkbox.addEventListener(type, () => pointerEvents++); checkbox.addEventListener('input', event => { inputEvent = event; trace.push(['input', event.isTrusted, event.bubbles, event.cancelable, event.composed, event.target === checkbox, event.currentTarget === checkbox, Object.isFrozen(event)].join(':')); }); parent.addEventListener('input', event => trace.push('parent-input:' + (event.target === checkbox))); checkbox.addEventListener('change', event => { changeEvent = event; trace.push(['change', event.isTrusted, event.bubbles, event.cancelable, event.composed, event.target === checkbox, event.currentTarget === checkbox, Object.isFrozen(event)].join(':')); }); parent.addEventListener('change', event => trace.push('parent-change:' + (event.target === checkbox))); const result = checkbox.click(); trace.join('|') + '|' + checkbox.checked + ':' + (result === undefined) + ':' + clickCount + ':' + (inputEvent.currentTarget === null) + ':' + (changeEvent.currentTarget === null) + ':' + pointerEvents"
            ),
            Ok(ScriptValue::String(
                "click:false:false:0:0::false:0:0:1:1:0:true:true:true:true|parent-click:true|input:true:true:false:true:true:true:true|parent-input:true|change:true:true:false:false:true:true:true|parent-change:true|false:true:1:true:true:0".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(false))
        );
    }

    #[test]
    fn canceled_checkbox_element_click_restores_checkedness_and_skips_default_events() {
        let (document, _, checkbox) = document_with_nested_checkbox(false);
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); let during = null; let defaults = 0; checkbox.addEventListener('click', event => { during = checkbox.checked; checkbox.checked = true; event.preventDefault(); }); checkbox.addEventListener('input', () => defaults++); checkbox.addEventListener('change', () => defaults++); const result = checkbox.click(); `${during}:${checkbox.checked}:${defaults}:${result === undefined}`"
            ),
            Ok(ScriptValue::String("true:false:0:true".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(false))
        );
    }

    #[test]
    fn canceled_checkbox_element_click_restores_indeterminate_and_skips_default_events() {
        let (document, _, checkbox) = document_with_nested_checkbox(false);
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); checkbox.indeterminate = true; let trace = []; checkbox.addEventListener('click', event => { trace.push(`click:${event.isTrusted}:${checkbox.checked}:${checkbox.indeterminate}`); checkbox.indeterminate = false; event.preventDefault(); }); checkbox.addEventListener('input', () => trace.push('input')); checkbox.addEventListener('change', () => trace.push('change')); checkbox.click(); `${trace.join('|')}:${checkbox.checked}:${checkbox.indeterminate}`"
            ),
            Ok(ScriptValue::String("click:false:true:false:false:true".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(checkbox),
                document.input_indeterminate(checkbox),
            )),
            Ok((Some(false), Some(true)))
        );
    }

    #[test]
    fn uncanceled_checkbox_element_click_keeps_indeterminate_cleared() {
        let (document, _, checkbox) = document_with_nested_checkbox(true);
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); checkbox.indeterminate = true; const trace = []; checkbox.addEventListener('click', () => trace.push(`click:${checkbox.indeterminate}`)); checkbox.addEventListener('input', () => trace.push(`input:${checkbox.indeterminate}`)); checkbox.addEventListener('change', () => trace.push(`change:${checkbox.indeterminate}`)); checkbox.click(); `${trace.join('|')}:${checkbox.checked}:${checkbox.indeterminate}`"
            ),
            Ok(ScriptValue::String("click:false|input:false|change:false:false:false".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(checkbox),
                document.input_indeterminate(checkbox),
            )),
            Ok((Some(false), Some(false)))
        );
    }

    #[test]
    fn checkbox_element_click_uses_current_type_for_cancelled_activation() {
        let mut document = Document::new();
        for (id, checked) in [
            ("to-text", false),
            ("to-radio", false),
            ("round-trip", true),
            ("uncanceled-radio", false),
        ] {
            let mut attributes = vec![Attribute::new("id", id), Attribute::new("type", "checkbox")];
            if checked {
                attributes.push(Attribute::new("checked", ""));
            }
            let input = document
                .create_element("input", attributes)
                .expect("checkbox fits default document limits");
            document
                .append_child(document.root(), input)
                .expect("checkbox is detached");
        }
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const toText = document.getElementById('to-text'); const toRadio = document.getElementById('to-radio'); const roundTrip = document.getElementById('round-trip'); const uncanceledRadio = document.getElementById('uncanceled-radio'); const trace = []; toText.addEventListener('click', event => { toText.type = 'text'; event.preventDefault(); }); toRadio.addEventListener('click', event => { toRadio.type = 'radio'; event.preventDefault(); }); roundTrip.addEventListener('click', event => { roundTrip.type = 'text'; roundTrip.type = 'checkbox'; event.preventDefault(); }); uncanceledRadio.addEventListener('click', () => { uncanceledRadio.type = 'radio'; }); uncanceledRadio.addEventListener('input', event => trace.push(`input:${event.isTrusted}:${uncanceledRadio.checked}`)); uncanceledRadio.addEventListener('change', event => trace.push(`change:${event.isTrusted}:${uncanceledRadio.checked}`)); toText.click(); toRadio.click(); roundTrip.click(); uncanceledRadio.click(); toText.type = 'checkbox'; `${toText.checked}:${toRadio.checked}:${roundTrip.checked}:${uncanceledRadio.checked}:${trace.join('|')}`"
            ),
            Ok(ScriptValue::String(
                "true:false:true:true:input:true:true|change:true:true".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn checkbox_element_click_checks_connectivity_after_click_and_keeps_change_after_removal() {
        let (mut document, parent, removed_checkbox) = document_with_nested_checkbox(false);
        let reconnected_checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "reconnected"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .expect("checkbox fits default document limits");
        document
            .append_child(parent, reconnected_checkbox)
            .expect("second checkbox is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const removed = document.getElementById('checkbox'); const reconnected = document.getElementById('reconnected'); const parent = document.getElementById('parent'); let removedDefaults = 0; const trace = []; removed.addEventListener('click', () => removed.remove()); removed.addEventListener('input', () => removedDefaults++); removed.addEventListener('change', () => removedDefaults++); reconnected.addEventListener('click', () => { reconnected.remove(); parent.appendChild(reconnected); }); reconnected.addEventListener('input', () => { trace.push('input'); reconnected.remove(); }); reconnected.addEventListener('change', () => trace.push('change')); removed.click(); reconnected.click(); `${removed.checked}:${removed.isConnected}:${removedDefaults}:${reconnected.isConnected}:${trace.join('|')}`"
            ),
            Ok(ScriptValue::String("true:false:0:false:input|change".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(removed_checkbox)),
            Ok(Some(true))
        );
    }

    #[test]
    fn checkbox_input_listener_errors_do_not_skip_change_or_later_listeners() {
        let (document, parent, _) = document_with_nested_checkbox(false);
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); globalThis.trace = []; const parent = document.getElementById('parent'); parent.addEventListener('click', event => { if (event.target === parent) checkbox.click(); }); checkbox.addEventListener('click', () => { trace.push('click-throw'); throw new Error('click listener'); }); checkbox.addEventListener('input', () => { trace.push('input-throw'); throw new Error('input listener'); }); checkbox.addEventListener('input', () => trace.push('input-next')); checkbox.addEventListener('change', () => trace.push('change'));"
            ),
            Ok(ScriptValue::Undefined),
            "script exception: {:?}",
            runtime.last_exception_details()
        );

        assert_eq!(
            runtime.dispatch_click_with_outcome(parent),
            Ok(ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: false,
                listener_error: true,
            })
        );
        assert_eq!(
            runtime.evaluate("trace.join('|')"),
            Ok(ScriptValue::String(
                "click-throw|input-throw|input-next|change".into()
            ))
        );
    }

    #[test]
    fn interrupted_checkbox_script_click_restores_preactivation_state() {
        let (document, checkbox, _) = document_with_checkbox();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.checkbox = document.getElementById('checkbox'); checkbox.addEventListener('click', () => { while (true) {} });"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.evaluate("checkbox.click()"),
            Err(ScriptError::Interrupted)
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(checkbox)),
            Ok(Some(true))
        );
    }

    #[test]
    fn radio_element_click_preselects_group_and_dispatches_trusted_events() {
        let (mut document, first, second) = document_with_radio_group();
        let isolated = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "isolated"),
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "other"),
                    Attribute::new("checked", ""),
                ],
            )
            .expect("isolated radio fits default document limits");
        document
            .append_child(document.root(), isolated)
            .expect("isolated radio is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.first = document.getElementById('first'); globalThis.second = document.getElementById('second'); const isolated = document.getElementById('isolated'); globalThis.trace = []; let clicks = 0; second.addEventListener('click', event => { clicks++; trace.push(`click:${event.isTrusted}:${first.checked}:${second.checked}:${event.detail}`); second.click(); }); second.addEventListener('input', event => { trace.push(['input', event.isTrusted, event.bubbles, event.cancelable, event.composed, event.target === second, event.currentTarget === second, Object.isFrozen(event)].join(':')); throw new Error('input listener'); }); second.addEventListener('input', () => trace.push('input-next')); second.addEventListener('change', event => trace.push(['change', event.isTrusted, event.bubbles, event.cancelable, event.composed, event.target === second, event.currentTarget === second, Object.isFrozen(event)].join(':'))); const result = second.click(); `${trace.join('|')}|${first.checked}:${second.checked}:${isolated.checked}:${clicks}:${result === undefined}`"
            ),
            Ok(ScriptValue::String(
                "click:false:false:true:0|input:true:true:false:true:true:true:true|input-next|change:true:true:false:false:true:true:true|false:true:true:1:true".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.input_checkedness(isolated),
            )),
            Ok((Some(false), Some(true), Some(true)))
        );
    }

    #[test]
    fn canceled_radio_element_click_uses_current_type_and_group() {
        let (document, first, second) = document_with_radio_group();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const first = document.getElementById('first'); const second = document.getElementById('second'); second.indeterminate = true; second.addEventListener('click', event => { second.type = 'checkbox'; second.indeterminate = false; event.preventDefault(); }); second.click(); `${first.checked}:${second.checked}:${second.type}:${second.indeterminate}`"
            ),
            Ok(ScriptValue::String("false:false:checkbox:true".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
                document.input_indeterminate(second),
            )),
            Ok((Some(false), Some(false), Some(true)))
        );
    }

    #[test]
    fn canceled_radio_script_click_respects_group_mutation_before_rollback() {
        let (document, first, second) = document_with_radio_group();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const first = document.getElementById('first'); const second = document.getElementById('second'); second.addEventListener('click', event => { second.name = 'other'; event.preventDefault(); }); second.click(); `${first.checked}:${second.checked}:${second.name}`"
            ),
            Ok(ScriptValue::String("false:false:other".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
            )),
            Ok((Some(false), Some(false)))
        );
    }

    #[test]
    fn uncanceled_radio_script_click_dispatches_events_for_its_current_checkbox_type() {
        let (document, _, _) = document_with_radio_group();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const second = document.getElementById('second'); const trace = []; second.addEventListener('click', () => { second.type = 'checkbox'; }); second.addEventListener('input', event => trace.push(`input:${event.isTrusted}:${second.checked}`)); second.addEventListener('change', event => trace.push(`change:${event.isTrusted}:${second.checked}`)); second.click(); `${second.type}:${second.checked}:${trace.join('|')}`"
            ),
            Ok(ScriptValue::String(
                "checkbox:true:input:true:true|change:true:true".into()
            )),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
    }

    #[test]
    fn disconnected_radio_script_click_skips_automatic_events() {
        let (document, _, second) = document_with_radio_group();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "const second = document.getElementById('second'); let clicks = 0; let defaults = 0; second.addEventListener('click', () => clicks++); second.addEventListener('input', () => defaults++); second.addEventListener('change', () => defaults++); second.remove(); second.click(); `${second.isConnected}:${second.checked}:${clicks}:${defaults}`"
            ),
            Ok(ScriptValue::String("false:true:1:0".into())),
            "script exception: {:?}",
            runtime.last_exception_details()
        );
        assert_eq!(
            runtime.with_document(|document| document.input_checkedness(second)),
            Ok(Some(true))
        );
    }

    #[test]
    fn interrupted_radio_script_click_restores_the_previous_group_selection() {
        let (document, first, second) = document_with_radio_group();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.second = document.getElementById('second'); second.addEventListener('click', () => { while (true) {} });"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.evaluate("second.click()"),
            Err(ScriptError::Interrupted)
        );
        assert_eq!(
            runtime.with_document(|document| (
                document.input_checkedness(first),
                document.input_checkedness(second),
            )),
            Ok((Some(true), Some(false)))
        );
    }

    #[test]
    fn element_click_skips_disabled_controls_and_rejects_unhandled_activation_targets() {
        let mut document = Document::new();
        let disabled = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "disabled"),
                    Attribute::new("disabled", ""),
                ],
            )
            .expect("disabled button fits default document limits");
        let disabled_checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "disabled-checkbox"),
                    Attribute::new("type", "checkbox"),
                    Attribute::new("disabled", ""),
                ],
            )
            .expect("disabled checkbox fits default document limits");
        let disabled_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "disabled-radio"),
                    Attribute::new("type", "radio"),
                    Attribute::new("disabled", ""),
                ],
            )
            .expect("disabled radio fits default document limits");
        let fieldset = document
            .create_element(
                "fieldset",
                vec![
                    Attribute::new("id", "fieldset"),
                    Attribute::new("disabled", ""),
                ],
            )
            .expect("disabled fieldset fits default document limits");
        let inherited = document
            .create_element(
                "button",
                vec![
                    Attribute::new("id", "inherited"),
                    Attribute::new("type", "button"),
                ],
            )
            .expect("inherited button fits default document limits");
        let inherited_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "inherited-input"),
                    Attribute::new("type", "button"),
                ],
            )
            .expect("inherited input button fits default document limits");
        let enabled = document
            .create_element("button", vec![Attribute::new("id", "enabled")])
            .expect("enabled button fits default document limits");
        let activation_targets = [
            ("input", "input", None),
            ("label", "label", None),
            ("option", "option", None),
            ("select", "select", None),
            ("summary", "summary", None),
            ("textarea", "textarea", None),
            ("anchor", "a", Some("href")),
            ("area", "area", Some("href")),
        ]
        .into_iter()
        .map(|(id, tag, extra_attribute)| {
            let mut attributes = vec![Attribute::new("id", id)];
            if let Some(name) = extra_attribute {
                attributes.push(Attribute::new(name, "#target"));
            }
            document
                .create_element(tag, attributes)
                .expect("activation target fits default document limits")
        })
        .collect::<Vec<_>>();
        document
            .append_child(document.root(), disabled)
            .expect("disabled button is detached");
        document
            .append_child(document.root(), disabled_checkbox)
            .expect("disabled checkbox is detached");
        document
            .append_child(document.root(), disabled_radio)
            .expect("disabled radio is detached");
        document
            .append_child(document.root(), fieldset)
            .expect("disabled fieldset is detached");
        document
            .append_child(fieldset, inherited)
            .expect("inherited button is detached");
        document
            .append_child(fieldset, inherited_input)
            .expect("inherited input is detached");
        document
            .append_child(document.root(), enabled)
            .expect("enabled button is detached");
        for activation_target in activation_targets {
            document
                .append_child(document.root(), activation_target)
                .expect("activation target is detached");
        }
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; const disabled = document.getElementById('disabled'); const disabledCheckbox = document.getElementById('disabled-checkbox'); const disabledRadio = document.getElementById('disabled-radio'); const inherited = document.getElementById('inherited'); const inheritedInput = document.getElementById('inherited-input'); for (const element of [disabled, disabledCheckbox, disabledRadio, inherited, inheritedInput]) element.addEventListener('click', () => trace.push(element.id)); disabled.click(); disabledCheckbox.click(); disabledRadio.click(); inherited.click(); inheritedInput.click(); const errorNames = []; for (const id of ['enabled', 'input', 'label', 'option', 'select', 'summary', 'textarea', 'anchor', 'area']) { try { document.getElementById(id).click(); errorNames.push('missing error'); } catch (error) { errorNames.push(error.name); } } trace.join(',') + ':' + errorNames.join(',')"
            ),
            Ok(ScriptValue::String(
                ":missing error,NotSupportedError,NotSupportedError,NotSupportedError,NotSupportedError,NotSupportedError,NotSupportedError,NotSupportedError,NotSupportedError".into()
            ))
        );
    }

    #[test]
    fn nested_element_click_listener_errors_reach_the_host_dispatch_outcome() {
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .expect("parent fits default document limits");
        let child = document
            .create_element("div", vec![Attribute::new("id", "child")])
            .expect("child fits default document limits");
        document
            .append_child(document.root(), parent)
            .expect("parent is detached");
        document
            .append_child(parent, child)
            .expect("child is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "const parent = document.getElementById('parent'); const child = document.getElementById('child'); parent.addEventListener('click', event => { if (event.target === parent) child.click(); }); child.addEventListener('click', () => { throw new Error('nested click listener'); });"
            ),
            Ok(ScriptValue::Undefined),
            "script exception: {:?}",
            runtime.last_exception_details()
        );

        assert_eq!(
            runtime.dispatch_click_with_outcome(parent),
            Ok(ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: false,
                listener_error: true,
            })
        );
    }

    #[test]
    fn object_event_listener_uses_handle_event_identity_and_current_method() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); globalThis.objectListener = { handleEvent(event) { trace.push('first:' + (this === objectListener) + ':' + (event.currentTarget === action) + ':' + event.type); } }; action.addEventListener('click', null); action.addEventListener('click', undefined); action.addEventListener('click', objectListener); action.addEventListener('click', objectListener); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate(
                "objectListener.handleEvent = function(event) { trace.push('second:' + (this === objectListener) + ':' + (event.currentTarget === action) + ':' + event.type); }; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime
                .evaluate("action.removeEventListener('click', objectListener); trace.join(',')"),
            Ok(ScriptValue::String(
                "first:true:true:click,second:true:true:click".into()
            ))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(false));
    }

    #[test]
    fn click_bubbles_target_to_root_with_stable_event_fields() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastClickEvent = null; action.addEventListener('click', function(event) { lastClickEvent = event; trace.push(['action', event.type, event.target === action, event.currentTarget === action, this === action, event.bubbles].join(':')); }); middle.addEventListener('click', function(event) { trace.push(['middle', event.target === action, event.currentTarget === middle, this === middle].join(':')); }); outer.addEventListener('click', function(event) { trace.push(['outer', event.target === action, event.currentTarget === outer, this === outer].join(':')); })"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("trace.join('|') + '|' + (lastClickEvent.currentTarget === null)"),
            Ok(ScriptValue::String(
                "action:click:true:true:true:true|middle:true:true:true|outer:true:true:true|true"
                    .into()
            ))
        );
    }

    #[test]
    fn double_click_captures_and_bubbles_as_a_cancelable_composed_event() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastDoubleClick = null; const removed = () => trace.push('removed'); action.addEventListener('dblclick', removed); action.removeEventListener('dblclick', removed); outer.addEventListener('dblclick', event => trace.push(['outer-capture', event.eventPhase, event.currentTarget === outer].join(':')), true); middle.addEventListener('dblclick', event => trace.push(['middle-capture', event.eventPhase, event.currentTarget === middle].join(':')), true); action.addEventListener('dblclick', event => trace.push(['action-capture', event.eventPhase, event.currentTarget === action].join(':')), true); action.addEventListener('dblclick', function(event) { lastDoubleClick = event; trace.push(['action', event.type, event.target === action, event.currentTarget === action, this === action, event.bubbles, event.cancelable, event.composed, event.defaultPrevented, Object.isFrozen(event), event.eventPhase].join(':')); event.preventDefault(); throw new Error('listener failure'); }); middle.addEventListener('dblclick', event => trace.push(['middle', event.defaultPrevented, event.target === action, event.currentTarget === middle].join(':'))); outer.addEventListener('dblclick', event => trace.push(['outer', event.defaultPrevented, event.target === action, event.currentTarget === outer].join(':')));"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_double_click_with_outcome(action),
            Ok(ScriptDoubleClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: true,
            })
        );
        assert_eq!(
            runtime.evaluate("trace.join('|') + '|' + (lastDoubleClick.currentTarget === null)"),
            Ok(ScriptValue::String(
                "outer-capture:1:true|middle-capture:1:true|action-capture:2:true|action:dblclick:true:true:true:true:true:true:false:true:2|middle:true:true:true|outer:true:true:true|true"
                    .into()
            ))
        );
    }

    #[test]
    fn capture_listeners_follow_tree_order_and_report_event_phases() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastClickEvent = null; action.addEventListener('click', event => { lastClickEvent = event; trace.push('target-bubble:' + event.eventPhase); }); action.addEventListener('click', event => trace.push('target-capture:' + event.eventPhase), true); middle.addEventListener('click', event => trace.push('middle-bubble:' + event.eventPhase)); middle.addEventListener('click', event => trace.push('middle-capture:' + event.eventPhase), { capture: true }); outer.addEventListener('click', event => trace.push('outer-bubble:' + event.eventPhase)); outer.addEventListener('click', event => trace.push('outer-capture:' + event.eventPhase), true)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("trace.join('|') + '|done:' + lastClickEvent.eventPhase + ':' + (lastClickEvent.currentTarget === null)"),
            Ok(ScriptValue::String(
                "outer-capture:1|middle-capture:1|target-capture:2|target-bubble:2|middle-bubble:3|outer-bubble:3|done:0:true".into()
            ))
        );
    }

    #[test]
    fn capture_listener_identity_and_removal_include_capture_flag() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const listener = () => calls.push('listener'); action.addEventListener('click', listener); action.addEventListener('click', listener, true); action.addEventListener('click', listener, { capture: true }); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("listener,listener".into()))
        );
        assert_eq!(
            runtime
                .evaluate("action.removeEventListener('click', listener, { capture: true }); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("listener,listener,listener".into()))
        );
        assert_eq!(
            runtime.evaluate("action.removeEventListener('click', listener, false); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(false));
    }

    #[test]
    fn stop_propagation_during_capture_finishes_current_phase_then_stops() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); outer.addEventListener('click', event => { calls.push('outer-first'); event.stopPropagation(); }, true); outer.addEventListener('click', () => calls.push('outer-second'), true); middle.addEventListener('click', () => calls.push('middle-capture'), true); action.addEventListener('click', () => calls.push('target')); outer.addEventListener('click', () => calls.push('outer-bubble'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("outer-first,outer-second".into()))
        );
    }

    #[test]
    fn stop_propagation_at_target_capture_skips_target_bubble_invocation() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); action.addEventListener('click', event => { calls.push('capture-first'); event.stopPropagation(); }, true); action.addEventListener('click', () => calls.push('capture-second'), true); action.addEventListener('click', () => calls.push('bubble'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("capture-first,capture-second".into()))
        );
    }

    #[test]
    fn capture_phase_listener_mutations_wait_for_later_dispatch() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const outer = document.getElementById('outer'); const removed = () => calls.push('removed'); const late = () => calls.push('late'); const mutate = () => { calls.push('outer-capture'); action.removeEventListener('click', removed, true); outer.removeEventListener('click', removed); action.addEventListener('click', late); }; action.addEventListener('click', removed, true); action.addEventListener('click', () => calls.push('target-bubble')); outer.addEventListener('click', mutate, true); outer.addEventListener('click', removed); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("outer-capture,target-bubble".into()))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String(
                "outer-capture,target-bubble,outer-capture,target-bubble,late".into()
            ))
        );
    }

    #[test]
    fn text_input_selection_changes_queue_bubbling_select_events() {
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .expect("parent fits default document limits");
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "text-input"),
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abcd"),
                ],
            )
            .expect("text input fits default document limits");
        document
            .append_child(document.root(), parent)
            .expect("parent is detached");
        document
            .append_child(parent, input)
            .expect("text input is detached");
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.lastSelect = null; const input = document.getElementById('text-input'); const parent = document.getElementById('parent'); input.addEventListener('select', function(event) { lastSelect = event; event.preventDefault(); trace.push(['target', event.type, event.target === input, event.currentTarget === input, this === input, event.bubbles, event.cancelable, event.composed, event.defaultPrevented].join(':')); }); parent.addEventListener('select', function(event) { trace.push(['parent', event.target === input, event.currentTarget === parent, this === parent, event.bubbles].join(':')); }); input.setSelectionRange(1, 3, 'forward'); input.setSelectionRange(1, 3, 'forward'); input.selectionDirection = 'backward'; input.selectionStart = 2; input.select(); trace.length"
            ),
            Ok(ScriptValue::Number(0.0)),
            "selection setters queue events instead of dispatching inline"
        );

        let mut targets = Vec::new();
        assert_eq!(
            runtime.drain_pending_select_events(|target| {
                targets.push(target);
                true
            }),
            0
        );
        assert_eq!(targets, vec![input; 4]);
        for target in targets {
            assert_eq!(runtime.dispatch_select_event(target), Ok(true));
        }
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastSelect.currentTarget === null) + ':' + lastSelect.defaultPrevented"
            ),
            Ok(ScriptValue::String(
                "target:select:true:true:true:true:false:false:false|parent:true:true:true:true|target:select:true:true:true:true:false:false:false|parent:true:true:true:true|target:select:true:true:true:true:false:false:false|parent:true:true:true:true|target:select:true:true:true:true:false:false:false|parent:true:true:true:true|true:false"
                    .into()
            ))
        );
    }

    #[test]
    fn pending_select_events_do_not_cross_document_generations() {
        fn document_with_text_input() -> Document {
            let mut document = Document::new();
            let input = document
                .create_element(
                    "input",
                    vec![
                        Attribute::new("id", "text-input"),
                        Attribute::new("type", "text"),
                        Attribute::new("value", "abcd"),
                    ],
                )
                .expect("text input fits default document limits");
            document
                .append_child(document.root(), input)
                .expect("text input is detached");
            document
        }

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_text_input())
            .expect("first document binds");
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('text-input').setSelectionRange(1, 3, 'forward')"
            ),
            Ok(ScriptValue::Undefined)
        );

        runtime
            .bind_document(document_with_text_input())
            .expect("replacement document binds");
        assert_eq!(
            runtime.drain_pending_select_events(|_| false),
            0,
            "a queued target from the prior generation is cleared on rebind"
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('text-input').setSelectionRange(1, 3, 'forward')"
            ),
            Ok(ScriptValue::Undefined)
        );
        runtime
            .take_document()
            .expect("bound document is extracted");
        assert_eq!(
            runtime.drain_pending_select_events(|_| false),
            0,
            "extraction clears targets before the document leaves the runtime"
        );
    }

    #[test]
    fn pointerdown_and_pointerup_bubble_with_primary_mouse_metadata_before_click() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastPointerEvent = null; action.addEventListener('pointerdown', function(event) { lastPointerEvent = event; event.preventDefault(); trace.push(['action', event.type, event.pointerId, event.pointerType, event.isPrimary, event.composed, event.button, event.buttons, event.clientX, event.clientY, event.width, event.height, event.pressure, event.target === action, event.currentTarget === action, this === action, event.bubbles, event.cancelable, event.defaultPrevented, Object.isFrozen(event)].join(':')); }); middle.addEventListener('pointerdown', function(event) { trace.push(['middle', event.target === action, event.currentTarget === middle, this === middle].join(':')); }); outer.addEventListener('pointerdown', function(event) { trace.push(['outer', event.target === action, event.currentTarget === outer, this === outer].join(':')); }); action.addEventListener('pointerup', function(event) { lastPointerEvent = event; trace.push(['up', event.type, event.pointerId, event.pointerType, event.isPrimary, event.composed, event.button, event.buttons, event.clientX, event.clientY, event.pressure, event.cancelable].join(':')); }); action.addEventListener('click', () => trace.push('click'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_pointer_down(action, 12.5, 4.25), Ok(true));
        assert_eq!(runtime.dispatch_pointer_up(action, 15.0, 9.0), Ok(true));
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastPointerEvent.currentTarget === null)"
            ),
            Ok(ScriptValue::String(
                "action:pointerdown:1:mouse:true:true:0:1:12.5:4.25:1:1:0.5:true:true:true:true:true:true:true|middle:true:true:true|outer:true:true:true|up:pointerup:1:mouse:true:true:0:0:15:9:0:true|click|true".into()
            ))
        );
    }

    #[test]
    fn pointermove_bubbles_with_primary_mouse_button_state() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastPointerEvent = null; action.addEventListener('pointermove', function(event) { lastPointerEvent = event; event.preventDefault(); trace.push(['action', event.type, event.pointerId, event.pointerType, event.isPrimary, event.composed, event.button, event.buttons, event.clientX, event.clientY, event.pressure, event.bubbles, event.cancelable, event.defaultPrevented, event.target === action, event.currentTarget === action, this === action, Object.isFrozen(event)].join(':')); }); middle.addEventListener('pointermove', function(event) { trace.push(['middle', event.target === action, event.currentTarget === middle, this === middle].join(':')); }); outer.addEventListener('pointermove', event => trace.push(['outer', event.target === action, event.currentTarget === outer].join(':')));"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_pointer_move(action, 12.5, 4.25, false),
            Ok(true)
        );
        assert_eq!(
            runtime.dispatch_pointer_move(action, 15.0, 9.0, true),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastPointerEvent.currentTarget === null)"
            ),
            Ok(ScriptValue::String(
                "action:pointermove:1:mouse:true:true:-1:0:12.5:4.25:0:true:true:true:true:true:true:true|middle:true:true:true|outer:true:true|action:pointermove:1:mouse:true:true:-1:1:15:9:0.5:true:true:true:true:true:true:true|middle:true:true:true|outer:true:true|true"
                    .into()
            ))
        );
    }

    #[test]
    fn pointer_listener_removal_and_coordinates_are_bounded() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const removed = () => calls.push('removed'); action.addEventListener('pointerdown', removed); action.removeEventListener('pointerdown', removed); action.addEventListener('pointerdown', event => { calls.push(event.defaultPrevented); event.preventDefault(); calls.push(event.defaultPrevented); throw new Error('pointer listener failure'); }); action.addEventListener('pointerdown', () => calls.push('later'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_pointer_down(action, 1.0, 2.0),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("false,true,later".into()))
        );
        assert_eq!(
            runtime.dispatch_pointer_up(action, f32::NAN, 0.0),
            Err(ScriptError::InvalidPointerCoordinates)
        );
        assert_eq!(
            runtime.dispatch_pointer_move(action, 0.0, f32::INFINITY, false),
            Err(ScriptError::InvalidPointerCoordinates)
        );
        assert_eq!(
            runtime.dispatch_click_with_detail_and_coordinates_outcome(
                action,
                ClickEventDetail::PrimaryPointerClick,
                f32::NAN,
                0.0,
            ),
            Err(ScriptError::InvalidPointerCoordinates)
        );
        assert_eq!(
            runtime.dispatch_double_click_with_position_outcome(action, 0.0, f32::INFINITY),
            Err(ScriptError::InvalidPointerCoordinates)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').addEventListener('pointerover', () => {})"
            ),
            Ok(ScriptValue::Undefined)
        );
    }

    #[test]
    fn input_and_change_bubble_with_html_event_fields() {
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![Attribute::new("id", "parent")])
            .expect("parent fits default document limits");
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
            .append_child(document.root(), parent)
            .expect("parent is detached");
        document
            .append_child(parent, checkbox)
            .expect("checkbox is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.checkbox = document.getElementById('checkbox'); const parent = document.getElementById('parent'); globalThis.lastInput = null; globalThis.lastChange = null; checkbox.addEventListener('input', function(event) { lastInput = event; event.preventDefault(); trace.push(['input', event.type, event.target === checkbox, event.currentTarget === checkbox, this === checkbox, event.bubbles, event.composed, event.cancelable, event.defaultPrevented, Object.isFrozen(event)].join(':')); }); parent.addEventListener('input', function(event) { trace.push(['input-parent', event.target === checkbox, event.currentTarget === parent, this === parent].join(':')); }); checkbox.addEventListener('change', function(event) { lastChange = event; event.preventDefault(); trace.push(['change', event.type, event.target === checkbox, event.currentTarget === checkbox, this === checkbox, event.bubbles, event.composed, event.cancelable, event.defaultPrevented, Object.isFrozen(event)].join(':')); }); parent.addEventListener('change', function(event) { trace.push(['change-parent', event.target === checkbox, event.currentTarget === parent, this === parent].join(':')); }); checkbox.checked = false; trace.length"
            ),
            Ok(ScriptValue::Number(0.0)),
            "programmatic checkedness changes do not synthesize user input events"
        );

        assert_eq!(runtime.dispatch_input(checkbox), Ok(true));
        assert_eq!(runtime.dispatch_change(checkbox), Ok(true));
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastInput.currentTarget === null) + ':' + (lastChange.currentTarget === null)"
            ),
            Ok(ScriptValue::String(
                "input:input:true:true:true:true:true:false:false:true|input-parent:true:true:true|change:change:true:true:true:true:false:false:false:true|change-parent:true:true:true|true:true"
                    .into()
            ))
        );
    }

    #[test]
    fn text_edit_events_expose_input_metadata_and_cancel_beforeinput_after_listener_errors() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; const action = document.getElementById('action'); const middle = document.getElementById('middle'); globalThis.lastBeforeInput = null; globalThis.lastInput = null; action.addEventListener('beforeinput', event => { lastBeforeInput = event; trace.push(['before', event.data, event.inputType, event.isComposing, event.cancelable, event.bubbles, event.composed, event.target === action, event.currentTarget === action, Object.isFrozen(event)].join(':')); }); middle.addEventListener('beforeinput', event => trace.push('before-parent:' + (event.target === action) + ':' + (event.currentTarget === middle))); action.addEventListener('input', event => { lastInput = event; trace.push(['input', event.data, event.inputType, event.isComposing, event.cancelable, event.bubbles, event.composed].join(':')); });"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_before_input(action, Some("東京"), ScriptInputType::InsertText),
            Ok(ScriptBeforeInputDispatchOutcome {
                listeners_invoked: true,
                default_prevented: false,
                listener_error: false,
            })
        );
        assert_eq!(
            runtime
                .dispatch_input_for_text_edit(action, Some("東京"), ScriptInputType::InsertText,),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastBeforeInput.currentTarget === null) + ':' + (lastInput.currentTarget === null)"
            ),
            Ok(ScriptValue::String(
                "before:東京:insertText:false:true:true:true:true:true:true|before-parent:true:true|input:東京:insertText:false:false:true:true|true:true".into()
            ))
        );

        assert_eq!(
            runtime.evaluate(
                "action.addEventListener('beforeinput', event => { event.preventDefault(); throw new Error('listener failure'); }); action.addEventListener('beforeinput', event => trace.push('after-error:' + event.defaultPrevented));"
            ),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.dispatch_before_input(action, None, ScriptInputType::DeleteContentBackward,),
            Ok(ScriptBeforeInputDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: true,
            })
        );
        assert_eq!(
            runtime.evaluate("trace.includes('after-error:true')"),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn keydown_bubbles_with_frozen_key_fields_and_stable_targets() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastKeyEvent = null; action.addEventListener('keydown', function(event) { lastKeyEvent = event; try { event.key = 'changed'; } catch {} trace.push(['action', event.type, event.key, event.shiftKey, event.target === action, event.currentTarget === action, this === action, event.bubbles, Object.isFrozen(event)].join(':')); }); middle.addEventListener('keydown', function(event) { trace.push(['middle', event.target === action, event.currentTarget === middle, this === middle].join(':')); }); outer.addEventListener('keydown', function(event) { trace.push(['outer', event.target === action, event.currentTarget === outer, this === outer].join(':')); })"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::ArrowDown, true),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastKeyEvent.currentTarget === null) + ':' + lastKeyEvent.key"
            ),
            Ok(ScriptValue::String(
                "action:keydown:ArrowDown:true:true:true:true:true:true|middle:true:true:true|outer:true:true:true|true:ArrowDown"
                    .into()
            ))
        );
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Delete, false),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate("lastKeyEvent.key"),
            Ok(ScriptValue::String("Delete".into()))
        );
    }

    #[test]
    fn keydown_is_cancelable_and_reports_prevention_after_listener_errors() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; const action = document.getElementById('action'); action.addEventListener('keydown', event => { trace.push(event.cancelable + ':' + event.defaultPrevented); event.preventDefault(); trace.push(event.defaultPrevented); throw new Error('listener failure'); }); action.addEventListener('keydown', event => trace.push(event.defaultPrevented));"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_down_with_outcome(action, ScriptKey::ArrowLeft, false),
            Ok(ScriptKeyDownDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: true,
            })
        );
        assert_eq!(
            runtime.evaluate("trace.join(',')"),
            Ok(ScriptValue::String("true:false,true,true".into()))
        );
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::ArrowLeft, false),
            Err(ScriptError::EvaluationFailed)
        );
    }

    #[test]
    fn keyup_bubbles_with_frozen_key_fields_and_stable_targets() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; globalThis.action = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.lastKeyEvent = null; action.addEventListener('keyup', function(event) { lastKeyEvent = event; try { event.key = 'changed'; } catch {} trace.push(['action', event.type, event.key, event.shiftKey, event.target === action, event.currentTarget === action, this === action, event.bubbles, Object.isFrozen(event)].join(':')); }); middle.addEventListener('keyup', function(event) { trace.push(['middle', event.target === action, event.currentTarget === middle, this === middle].join(':')); }); outer.addEventListener('keyup', function(event) { trace.push(['outer', event.target === action, event.currentTarget === outer, this === outer].join(':')); })"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_up(action, ScriptKey::ArrowDown, true),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate(
                "trace.join('|') + '|' + (lastKeyEvent.currentTarget === null) + ':' + lastKeyEvent.key"
            ),
            Ok(ScriptValue::String(
                "action:keyup:ArrowDown:true:true:true:true:true:true|middle:true:true:true|outer:true:true:true|true:ArrowDown"
                    .into()
            ))
        );
    }

    #[test]
    fn keyboard_event_constructor_matches_bounded_webidl_surface() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"
              const action = document.getElementById('action');
              const defaults = new KeyboardEvent('default');
              const event = new KeyboardEvent('keydown', {
                bubbles: 1, cancelable: 1, composed: 1,
                altKey: 1, ctrlKey: 1, metaKey: 1,
                modifierAltGraph: 1, modifierCapsLock: 1, modifierFn: 1, modifierFnLock: 1,
                modifierHyper: 1, modifierNumLock: 1, modifierScrollLock: 1, modifierSuper: 1,
                modifierSymbol: 1, modifierSymbolLock: 1, shiftKey: 1,
                code: { toString() { return 'KeyA'; } }, isComposing: 1,
                key: { toString() { return 'A'; } }, location: 4294967298, repeat: 1
              });
              const modifiers = ['Control','Shift','Alt','Meta','AltGraph','CapsLock','Fn','FnLock','Hyper',
                'NumLock','ScrollLock','Super','Symbol','SymbolLock'];
              const orderedKeys = ['bubbles','cancelable','composed','detail','view','altKey','ctrlKey','metaKey',
                'modifierAltGraph','modifierCapsLock','modifierFn','modifierFnLock','modifierHyper',
                'modifierNumLock','modifierScrollLock','modifierSuper','modifierSymbol','modifierSymbolLock',
                'shiftKey','code','isComposing','key','location','repeat'];
              const order = [];
              const init = {};
              for (const key of orderedKeys) Object.defineProperty(init, key, { get() {
                order.push(key);
                return key === 'detail' ? 7 : key === 'view' ? null :
                  key === 'code' ? 'KeyA' : key === 'key' ? 'A' : false;
              } });
              const ordered = new KeyboardEvent('ordered', init);
              const inheritedUiFields = [];
              const inheritedUiEvent = new KeyboardEvent('inherited', {
                get detail() { inheritedUiFields.push('detail'); return 9; },
                get view() { inheritedUiFields.push('view'); return null; }
              });
              const conversionOrder = [];
              const conversionInit = {};
              Object.defineProperty(conversionInit, 'code', { get() {
                conversionOrder.push('code'); return Symbol('code');
              } });
              Object.defineProperty(conversionInit, 'isComposing', { get() {
                conversionOrder.push('isComposing'); return false;
              } });
              let conversionError;
              try { new KeyboardEvent('conversion-error', conversionInit); }
              catch (error) { conversionError = error; }
              const rejects = (key, value) => {
                try { new KeyboardEvent('invalid', { [key]: value }); return false; }
                catch (error) { return error instanceof TypeError; }
              };
              const fields = ['key','code','location','ctrlKey','shiftKey','altKey','metaKey',
                'modifierAltGraph','modifierCapsLock','modifierFn','modifierFnLock','modifierHyper',
                'modifierNumLock','modifierScrollLock','modifierSuper','modifierSymbol','modifierSymbolLock',
                'repeat','isComposing'];
              const readOnly = fields.every(key => {
                const descriptor = Object.getOwnPropertyDescriptor(KeyboardEvent.prototype, key);
                return descriptor && typeof descriptor.get === 'function' && descriptor.set === undefined;
              });
              const invalidBrands = fields.every(key => {
                try { Object.getOwnPropertyDescriptor(KeyboardEvent.prototype, key).get.call({}); return false; }
                catch (error) { return error instanceof TypeError; }
              }) && (() => {
                try { KeyboardEvent.prototype.getModifierState.call({}, 'Shift'); return false; }
                catch (error) { return error instanceof TypeError; }
              })();
              const invalidModifierArguments = (() => {
                try { event.getModifierState(); return false; }
                catch (error) { return error instanceof TypeError; }
              })() && (() => {
                try { event.getModifierState(Symbol('Shift')); return false; }
                catch (error) { return error instanceof TypeError; }
              })();
              const missingType = (() => { try { new KeyboardEvent(); return false; }
                catch (error) { return error instanceof TypeError; } })();
              const missingNew = (() => { try { KeyboardEvent('key'); return false; }
                catch (error) { return error instanceof TypeError; } })();
              const constants = [KeyboardEvent.DOM_KEY_LOCATION_STANDARD, KeyboardEvent.DOM_KEY_LOCATION_LEFT,
                KeyboardEvent.DOM_KEY_LOCATION_RIGHT, KeyboardEvent.DOM_KEY_LOCATION_NUMPAD,
                KeyboardEvent.prototype.DOM_KEY_LOCATION_STANDARD, KeyboardEvent.prototype.DOM_KEY_LOCATION_LEFT,
                KeyboardEvent.prototype.DOM_KEY_LOCATION_RIGHT, KeyboardEvent.prototype.DOM_KEY_LOCATION_NUMPAD]
                .join(',') === '0,1,2,3,0,1,2,3';
              const dispatched = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, key: 'A' });
              let observedDispatch = false;
              action.addEventListener('keydown', received => {
                observedDispatch = received === dispatched && received instanceof KeyboardEvent
                  && !received.isTrusted;
                received.preventDefault();
              });
              const dispatchResult = action.dispatchEvent(dispatched);
              [typeof KeyboardEvent === 'function', event instanceof KeyboardEvent && event instanceof UIEvent
                  && event instanceof Event && !(event instanceof MouseEvent),
                Object.getPrototypeOf(KeyboardEvent.prototype) === UIEvent.prototype,
                Object.prototype.toString.call(event) === '[object KeyboardEvent]',
                defaults.key === '' && defaults.code === '' && defaults.location === 0 && defaults.detail === 0
                  && defaults.view === null && !defaults.ctrlKey && !defaults.shiftKey && !defaults.altKey
                  && !defaults.metaKey && !defaults.repeat && !defaults.isComposing,
                event.key === 'A' && event.code === 'KeyA' && event.location === 2 && event.isComposing
                  && event.repeat && event.bubbles && event.cancelable && event.composed,
                modifiers.every(key => event.getModifierState(key)) && !event.getModifierState('unknown'),
                order.join(',') === orderedKeys.join(','), ordered.key === 'A' && ordered.detail === 7,
                inheritedUiFields.join(',') === 'detail,view' && inheritedUiEvent.detail === 9
                  && inheritedUiEvent.view === null,
                conversionError instanceof TypeError && conversionOrder.join(',') === 'code',
                rejects('code', Symbol('code')) && rejects('key', Symbol('key'))
                  && rejects('location', Symbol('location')),
                readOnly && (() => { try { (() => { 'use strict'; event.key = 'changed'; })(); return false; }
                  catch (error) { return error instanceof TypeError; } })(),
                invalidBrands, invalidModifierArguments, missingType, missingNew, constants,
                dispatchResult === false && observedDispatch && dispatched.defaultPrevented
                  && !dispatched.isTrusted].every(Boolean)
            "#),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn host_key_events_are_trusted_keyboard_event_instances() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "globalThis.events = []; globalThis.lastDown = null; globalThis.lastUp = null; const action = document.getElementById('action'); action.addEventListener('keydown', event => { lastDown = event; event.preventDefault(); events.push(event.type === 'keydown' && event instanceof KeyboardEvent && event instanceof UIEvent && event instanceof Event && !(event instanceof MouseEvent) && event.isTrusted && event.bubbles && event.cancelable && event.composed && event.key === 'ArrowDown' && event.shiftKey && event.getModifierState('Shift') && event.code === '' && event.location === 0 && !event.ctrlKey && !event.altKey && !event.metaKey && !event.repeat && !event.isComposing && event.defaultPrevented && Object.isFrozen(event)); }); action.addEventListener('keyup', event => { lastUp = event; event.preventDefault(); events.push(event.type === 'keyup' && event instanceof KeyboardEvent && event instanceof UIEvent && event instanceof Event && !(event instanceof MouseEvent) && event.isTrusted && event.bubbles && event.cancelable && event.composed && event.key === 'Enter' && !event.shiftKey && !event.getModifierState('Shift') && event.code === '' && event.location === 0 && !event.ctrlKey && !event.altKey && !event.metaKey && !event.repeat && !event.isComposing && event.defaultPrevented && Object.isFrozen(event)); });"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::ArrowDown, true),
            Ok(true)
        );
        assert_eq!(
            runtime.dispatch_key_up(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate("events.join(',')"),
            Ok(ScriptValue::String("true,true".into()))
        );
        assert_eq!(
            runtime.evaluate("lastDown.currentTarget === null && lastUp.currentTarget === null"),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn keydown_stop_propagation_finishes_the_current_target_listeners() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const middle = document.getElementById('middle'); action.addEventListener('keydown', event => { calls.push('first'); event.stopPropagation(); }); action.addEventListener('keydown', () => calls.push('second')); middle.addEventListener('keydown', () => calls.push('middle'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("first,second".into()))
        );
    }

    #[test]
    fn stop_immediate_propagation_stops_all_listener_types() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const middle = document.getElementById('middle'); const observe = type => { action.addEventListener(type, event => { calls.push(type + '-first'); event.stopImmediatePropagation(); }); action.addEventListener(type, () => calls.push(type + '-second')); middle.addEventListener(type, () => calls.push(type + '-middle')); }; ['click', 'beforeinput', 'input', 'change', 'keydown', 'keyup'].forEach(observe)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        let before_input = runtime
            .dispatch_before_input(action, Some("x"), ScriptInputType::InsertText)
            .expect("beforeinput dispatch succeeds");
        assert!(before_input.listeners_invoked);
        assert_eq!(runtime.dispatch_input(action), Ok(true));
        assert_eq!(runtime.dispatch_change(action), Ok(true));
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(
            runtime.dispatch_key_up(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String(
                "click-first,beforeinput-first,input-first,change-first,keydown-first,keyup-first"
                    .into()
            ))
        );
    }

    #[test]
    fn pointer_and_existing_events_share_listener_cap_and_removal_slots() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let source = format!(
            "globalThis.calls = 0; const action = document.getElementById('action'); const duplicate = () => calls++; action.addEventListener('click', duplicate); action.addEventListener('click', duplicate); for (let index = 1; index < {}; index++) action.addEventListener('click', () => calls++); action.addEventListener('dblclick', duplicate); action.addEventListener('keydown', duplicate); action.addEventListener('keyup', duplicate); const keyListener = event => {{ calls++; globalThis.lastKey = event.key; }}; action.addEventListener('keyup', keyListener); action.addEventListener('input', () => calls++); action.addEventListener('beforeinput', () => calls++); action.addEventListener('pointermove', duplicate); action.addEventListener('pointerdown', duplicate); action.addEventListener('pointerup', duplicate); action.addEventListener('select', duplicate); let limited = false; try {{ action.addEventListener('change', () => calls++); }} catch (error) {{ limited = error instanceof RangeError; }} action.removeEventListener('click', duplicate); action.addEventListener('change', () => calls++); limited",
            MAX_EVENT_LISTENERS_PER_DOCUMENT - 10
        );

        assert_eq!(runtime.evaluate(&source), Ok(ScriptValue::Boolean(true)));
        assert_eq!(
            runtime.dispatch_key_up(action, ScriptKey::Space, false),
            Ok(true)
        );
        assert_eq!(runtime.evaluate("calls"), Ok(ScriptValue::Number(2.0)));
        assert_eq!(
            runtime.evaluate("lastKey === ' '"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_select_event(action), Ok(true));
        assert_eq!(runtime.evaluate("calls"), Ok(ScriptValue::Number(3.0)));
        assert_eq!(runtime.dispatch_change(action), Ok(true));
        assert_eq!(runtime.evaluate("calls"), Ok(ScriptValue::Number(4.0)));
    }

    #[test]
    fn keydown_listener_mutation_and_errors_keep_dispatch_order() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; globalThis.action = document.getElementById('action'); const outer = document.getElementById('outer'); const removed = () => calls.push('removed'); const late = () => calls.push('late'); const survivor = () => calls.push('outer'); const mutator = function(event) { calls.push('target'); action.removeEventListener('keydown', mutator); outer.removeEventListener('keydown', removed); outer.addEventListener('keydown', late); globalThis.savedKeyEvent = event; throw new Error('listener failure'); }; action.addEventListener('keydown', mutator); action.addEventListener('keydown', () => calls.push('target-next')); outer.addEventListener('keydown', removed); outer.addEventListener('keydown', survivor)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Tab, false),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',') + ':' + (savedKeyEvent.currentTarget === null)"),
            Ok(ScriptValue::String("target,target-next,outer:true".into()))
        );
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Tab, false),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String(
                "target,target-next,outer,target-next,outer,late".into()
            ))
        );
    }

    #[test]
    fn rebinding_retires_keydown_listeners_and_callbacks() {
        let (first_document, first_action) = document_with_click_target();
        let (second_document, second_action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(first_document)
            .expect("first document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.keyCount = 0; globalThis.listenerRef = (() => { const listener = () => keyCount++; document.getElementById('action').addEventListener('keydown', listener); return new WeakRef(listener); })(); listenerRef.deref() !== undefined"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        runtime
            .bind_document(second_document)
            .expect("replacement document binds");
        runtime.runtime.run_gc();

        assert_eq!(
            runtime.dispatch_key_down(first_action, ScriptKey::Enter, false),
            Ok(false)
        );
        assert_eq!(
            runtime.dispatch_key_down(second_action, ScriptKey::Enter, false),
            Ok(false)
        );
        assert_eq!(
            runtime.evaluate("listenerRef.deref() === undefined"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').addEventListener('keydown', () => keyCount++)"
            ),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.dispatch_key_down(second_action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(runtime.evaluate("keyCount"), Ok(ScriptValue::Number(1.0)));
    }

    #[test]
    fn keydown_listener_execution_uses_the_runtime_interrupt_budget() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = 0; globalThis.action = document.getElementById('action'); globalThis.loopListener = event => { globalThis.interruptedEvent = event; while (true) {} }; action.addEventListener('keydown', loopListener); action.addEventListener('keydown', () => calls++)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Unidentified, false),
            Err(ScriptError::Interrupted)
        );
        assert_eq!(
            runtime.evaluate("interruptedEvent.currentTarget === null"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("action.removeEventListener('keydown', loopListener)"),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(runtime.evaluate("calls"), Ok(ScriptValue::Number(1.0)));
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
    }

    #[test]
    fn click_reaches_ancestor_listener_when_target_has_no_listener() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.action = document.getElementById('action'); const outer = document.getElementById('outer'); globalThis.received = false; outer.addEventListener('click', function(event) { received = event.target === action && event.currentTarget === outer && this === outer; })"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(runtime.evaluate("received"), Ok(ScriptValue::Boolean(true)));
    }

    #[test]
    fn stop_propagation_finishes_current_target_listeners_before_stopping() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const middle = document.getElementById('middle'); action.addEventListener('click', event => { calls.push('first'); event.stopPropagation(); }); action.addEventListener('click', () => calls.push('second')); middle.addEventListener('click', () => calls.push('middle'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("first,second".into()))
        );
    }

    #[test]
    fn bubbling_snapshots_ancestors_and_continues_after_listener_errors() {
        let (document, action) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; globalThis.action = document.getElementById('action'); const outer = document.getElementById('outer'); const removed = () => calls.push('removed'); const late = () => calls.push('late'); const survivor = () => calls.push('outer'); const mutator = function(event) { calls.push('target'); action.removeEventListener('click', mutator); outer.removeEventListener('click', removed); outer.addEventListener('click', late); globalThis.savedEvent = event; throw new Error('listener failure'); }; action.addEventListener('click', mutator); action.addEventListener('click', () => calls.push('target-next')); outer.addEventListener('click', removed); outer.addEventListener('click', survivor)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_click(action),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',') + ':' + (savedEvent.currentTarget === null)"),
            Ok(ScriptValue::String("target,target-next,outer:true".into()))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String(
                "target,target-next,outer,target-next,outer,late".into()
            ))
        );
    }

    #[test]
    fn event_listener_registration_accepts_custom_types_and_rejects_non_objects() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').addEventListener('mouseover', () => {})"
            ),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('action').addEventListener('click', 1)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('action').addEventListener('keydown', 1)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('action').addEventListener('keyup', 1)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('status').firstChild.addEventListener('click', () => {})"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('status').firstChild.addEventListener('keydown', () => {})"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('status').firstChild.addEventListener('keyup', () => {})"
            ),
            Err(ScriptError::EvaluationFailed)
        );
    }

    #[test]
    fn event_constructor_and_listener_type_names_are_bounded_and_case_sensitive() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const action = document.getElementById('action'); const event = new Event({ toString() { return 'Ping'; } }, { bubbles: true, cancelable: true, composed: true }); const empty = new Event(''); globalThis.calls = []; globalThis.ping = item => calls.push(item.type); action.addEventListener('Ping', ping); action.addEventListener('ping', () => calls.push('lower')); action.addEventListener('', () => calls.push('empty')); const results = [action.dispatchEvent(event), action.dispatchEvent(new Event('ping')), action.dispatchEvent(empty)]; action.removeEventListener('Ping', ping); action.dispatchEvent(new Event('Ping')); const maxType = '🙂'.repeat(32); action.addEventListener(maxType, () => calls.push('max')); action.dispatchEvent(new Event(maxType)); let eventLimit = false; let listenerLimit = false; let missingNew = false; try { new Event('🙂'.repeat(33)); } catch (error) { eventLimit = error instanceof RangeError; } try { action.addEventListener('a'.repeat(129), () => {}); } catch (error) { listenerLimit = error instanceof RangeError; } try { Event('plain'); } catch (error) { missingNew = error instanceof TypeError; } [event.type, event.bubbles, event.cancelable, event.composed, event.isTrusted, empty.type.length, empty.bubbles, empty.cancelable, empty.composed, calls.join(','), results.join(','), eventLimit, listenerLimit, missingNew].join('|')"#),
            Ok(ScriptValue::String("Ping|true|true|true|false|0|false|false|false|Ping,lower,empty,max|true,true,true|true|true|true".into()))
        );
    }

    #[test]
    fn event_constructors_reject_primitive_init_dictionaries() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const primitives = [0, false, 'options', 1n, Symbol('options')]; const rejects = Constructor => primitives.every(value => { try { new Constructor('event', value); return false; } catch (error) { return error instanceof TypeError; } }); const callable = function() {}; callable.bubbles = true; callable.detail = 23; callable.view = null; callable.pointerId = 9; const constructors = [Event, UIEvent, KeyboardEvent, FocusEvent, InputEvent, MouseEvent, PointerEvent, CustomEvent]; const nullDefaults = constructors.every(Constructor => { try { new Constructor('null', null); new Constructor('undefined', undefined); return true; } catch (_) { return false; } }); const baseCallable = new Event('base', callable); const customCallable = new CustomEvent('custom', callable); const mouseCallable = new MouseEvent('mouse', callable); const pointerCallable = new PointerEvent('pointer', callable); const focusCallable = new FocusEvent('focus', callable); const inputCallable = new InputEvent('input', callable); const nullBase = new Event('base-null', null); const undefinedBase = new Event('base-undefined', undefined); const nullCustom = new CustomEvent('custom-null', null); const undefinedCustom = new CustomEvent('custom-undefined', undefined); [constructors.every(rejects), baseCallable.bubbles, customCallable.bubbles, customCallable.detail, mouseCallable.bubbles, mouseCallable.detail, pointerCallable.bubbles, pointerCallable.detail, pointerCallable.pointerId, focusCallable.bubbles, focusCallable.detail, focusCallable.relatedTarget === null, inputCallable.bubbles, inputCallable.detail, inputCallable.data === null, inputCallable.inputType, inputCallable.isComposing, nullBase.bubbles, undefinedBase.bubbles, nullCustom.detail === null, undefinedCustom.detail === null, nullDefaults].join('|')"#),
            Ok(ScriptValue::String("true|true|true|23|true|23|true|23|9|true|23|true|true|23|true||false|false|false|true|true|true".into()))
        );
    }

    #[test]
    fn custom_event_inherits_event_and_preserves_read_only_detail() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const order = []; const detail = { value: 7 }; const event = new CustomEvent('ready', { get bubbles() { order.push('bubbles'); return true; }, get cancelable() { order.push('cancelable'); return true; }, get composed() { order.push('composed'); return true; }, get detail() { order.push('detail'); return detail; } }); const primitive = new CustomEvent('primitive', { detail: 23 }); const marker = Symbol('detail'); const symbolEvent = new CustomEvent('symbol', { detail: marker }); const missingNew = (() => { try { CustomEvent('ready'); return false; } catch (error) { return error instanceof TypeError; } })(); const missingType = (() => { try { new CustomEvent(); return false; } catch (error) { return error instanceof TypeError; } })(); const detailDescriptor = Object.getOwnPropertyDescriptor(CustomEvent.prototype, 'detail'); const invalidBrand = (() => { try { detailDescriptor.get.call({}); return false; } catch (error) { return error instanceof TypeError; } })(); const readOnly = (() => { try { (() => { 'use strict'; event.detail = null; })(); return false; } catch (error) { return error instanceof TypeError; } })(); class DerivedCustomEvent extends CustomEvent {} const derived = new DerivedCustomEvent('derived'); const defaults = new CustomEvent('default').detail === null && new CustomEvent('undefined', { detail: undefined }).detail === null; [event instanceof CustomEvent, event instanceof Event, Object.getPrototypeOf(CustomEvent.prototype) === Event.prototype, Object.prototype.toString.call(event), event.detail === detail, event.detail.value, event.bubbles, event.cancelable, event.composed, event.isTrusted, order.join(','), primitive.detail === 23, symbolEvent.detail === marker, defaults, readOnly && detailDescriptor.set === undefined && event.detail === detail, missingNew, missingType, invalidBrand, derived instanceof DerivedCustomEvent && derived instanceof CustomEvent && derived instanceof Event].join('|')"#),
            Ok(ScriptValue::String("true|true|true|[object CustomEvent]|true|7|true|true|true|false|bubbles,cancelable,composed,detail|true|true|true|true|true|true|true|true".into()))
        );
    }

    #[test]
    fn ui_mouse_and_pointer_events_expose_bounded_inherited_interfaces() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"
              const action = document.getElementById('action');
              const ui = new UIEvent('ui');
              const mouse = new MouseEvent('mouse');
              const pointer = new PointerEvent('pointer');
              const modifiers = ['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'CapsLock', 'Fn', 'FnLock', 'Hyper', 'NumLock', 'ScrollLock', 'Super', 'Symbol', 'SymbolLock'];
              const fields = [
                [UIEvent.prototype, 'view'], [UIEvent.prototype, 'detail'],
                [MouseEvent.prototype, 'ctrlKey'], [MouseEvent.prototype, 'shiftKey'], [MouseEvent.prototype, 'altKey'], [MouseEvent.prototype, 'metaKey'],
                [MouseEvent.prototype, 'screenX'], [MouseEvent.prototype, 'screenY'], [MouseEvent.prototype, 'clientX'], [MouseEvent.prototype, 'clientY'],
                [MouseEvent.prototype, 'button'], [MouseEvent.prototype, 'buttons'], [MouseEvent.prototype, 'relatedTarget'],
                [PointerEvent.prototype, 'pointerId'], [PointerEvent.prototype, 'width'], [PointerEvent.prototype, 'height'],
                [PointerEvent.prototype, 'pressure'], [PointerEvent.prototype, 'tangentialPressure'], [PointerEvent.prototype, 'tiltX'],
                [PointerEvent.prototype, 'tiltY'], [PointerEvent.prototype, 'twist'], [PointerEvent.prototype, 'altitudeAngle'],
                [PointerEvent.prototype, 'azimuthAngle'], [PointerEvent.prototype, 'pointerType'], [PointerEvent.prototype, 'isPrimary']
              ];
              const readOnly = fields.every(([prototype, key]) => {
                const descriptor = Object.getOwnPropertyDescriptor(prototype, key);
                return descriptor && typeof descriptor.get === 'function' && descriptor.set === undefined;
              });
              const invalidBrands = fields.every(([prototype, key]) => {
                try { Object.getOwnPropertyDescriptor(prototype, key).get.call({}); return false; }
                catch (error) { return error instanceof TypeError; }
              }) && (() => {
                try { MouseEvent.prototype.getModifierState.call({}, 'Shift'); return false; }
                catch (error) { return error instanceof TypeError; }
              })();
              const missingType = Constructor => {
                try { new Constructor(); return false; }
                catch (error) { return error instanceof TypeError; }
              };
              const missingNew = Constructor => {
                try { Constructor('event'); return false; }
                catch (error) { return error instanceof TypeError; }
              };
              [typeof UIEvent === 'function', typeof MouseEvent === 'function', typeof PointerEvent === 'function',
                ui instanceof UIEvent && ui instanceof Event,
                mouse instanceof MouseEvent && mouse instanceof UIEvent && mouse instanceof Event,
                pointer instanceof PointerEvent && pointer instanceof MouseEvent && pointer instanceof UIEvent && pointer instanceof Event,
                Object.getPrototypeOf(UIEvent.prototype) === Event.prototype && Object.getPrototypeOf(MouseEvent.prototype) === UIEvent.prototype && Object.getPrototypeOf(PointerEvent.prototype) === MouseEvent.prototype,
                Object.prototype.toString.call(ui) === '[object UIEvent]' && Object.prototype.toString.call(mouse) === '[object MouseEvent]' && Object.prototype.toString.call(pointer) === '[object PointerEvent]',
                ui.view === null && ui.detail === 0,
                mouse.screenX === 0 && mouse.screenY === 0 && mouse.clientX === 0 && mouse.clientY === 0 && mouse.ctrlKey === false && mouse.shiftKey === false && mouse.altKey === false && mouse.metaKey === false && mouse.button === 0 && mouse.buttons === 0 && mouse.relatedTarget === null,
                pointer.pointerId === 0 && pointer.width === 1 && pointer.height === 1 && pointer.pressure === 0 && pointer.tangentialPressure === 0 && pointer.tiltX === 0 && pointer.tiltY === 0 && pointer.twist === 0 && pointer.altitudeAngle === Math.PI / 2 && pointer.azimuthAngle === 0 && pointer.pointerType === '' && pointer.isPrimary === false,
                modifiers.every(key => mouse.getModifierState(key) === false) && mouse.getModifierState('unrecognized') === false,
                pointer.coalescedEvents === undefined && pointer.predictedEvents === undefined && pointer.getCoalescedEvents === undefined && pointer.getPredictedEvents === undefined,
                readOnly && (() => { try { (() => { 'use strict'; pointer.pointerId = 9; })(); return false; } catch (error) { return error instanceof TypeError; } })(),
                invalidBrands,
                [UIEvent, MouseEvent, PointerEvent].every(missingType),
                [UIEvent, MouseEvent, PointerEvent].every(missingNew)
              ].join('|')
            "#),
            Ok(ScriptValue::String("true|true|true|true|true|true|true|true|true|true|true|true|true|true|true|true|true".into()))
        );
    }

    #[test]
    fn specialized_event_dictionaries_preserve_webidl_conversion_and_getter_order() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"
              const action = document.getElementById('action');
              const pointer = new PointerEvent('pointermove', {
                detail: 4294967297, ctrlKey: 1, shiftKey: 0, altKey: '', metaKey: {},
                modifierAltGraph: true, modifierCapsLock: true, modifierFn: true, modifierFnLock: true,
                modifierHyper: true, modifierNumLock: true, modifierScrollLock: true, modifierSuper: true,
                modifierSymbol: true, modifierSymbolLock: true, screenX: 4294967297,
                screenY: -4294967297, clientX: 4294967295, clientY: -1, button: 65535, buttons: -1,
                relatedTarget: action, pointerId: 4294967295, width: 1.25, height: 2.5,
                pressure: 0.1, tangentialPressure: -0.25, tiltX: 4294967295, tiltY: 4294967297,
                twist: 4294967295, altitudeAngle: Math.PI / 4, azimuthAngle: Math.PI,
                pointerType: { toString() { return 'pen'; } }, isPrimary: 1
              });
              const state = ['AltGraph','CapsLock','Fn','FnLock','Hyper','NumLock','ScrollLock','Super','Symbol','SymbolLock'];
              const order = [];
              const init = {};
              const orderedKeys = [
                'bubbles','cancelable','composed','detail','view',
                'altKey','ctrlKey','metaKey','modifierAltGraph','modifierCapsLock','modifierFn','modifierFnLock',
                'modifierHyper','modifierNumLock','modifierScrollLock','modifierSuper','modifierSymbol','modifierSymbolLock','shiftKey',
                'button','buttons','clientX','clientY','relatedTarget','screenX','screenY',
                'altitudeAngle','azimuthAngle','height','isPrimary','pointerId','pointerType','pressure',
                'tangentialPressure','tiltX','tiltY','twist','width'
              ];
              for (const key of orderedKeys) Object.defineProperty(init, key, { get() {
                order.push(key);
                return key === 'relatedTarget' || key === 'view' ? null : key === 'pointerType' ? '' :
                  key === 'width' || key === 'height' ? 1 : key === 'altitudeAngle' ? Math.PI / 2 :
                  key === 'bubbles' || key === 'cancelable' || key === 'composed' ? false : 0;
              } });
              new PointerEvent('ordered', init);
              const errorOrder = [];
              const marker = {};
              const failingInit = {};
              Object.defineProperty(failingInit, 'detail', { get() { errorOrder.push('detail'); return 4; } });
              Object.defineProperty(failingInit, 'view', { get() { errorOrder.push('view'); throw marker; } });
              let getterError;
              try { new UIEvent('ordered-error', failingInit); } catch (error) { getterError = error; }
              const conversionOrder = [];
              const conversionInit = {};
              Object.defineProperty(conversionInit, 'detail', { get() { conversionOrder.push('detail'); return Symbol('detail'); } });
              Object.defineProperty(conversionInit, 'view', { get() { conversionOrder.push('view'); return null; } });
              let conversionError;
              try { new UIEvent('conversion-error', conversionInit); } catch (error) { conversionError = error; }
              const rejects = (key, value) => {
                try { new PointerEvent('bad', { [key]: value }); return false; }
                catch (error) { return error instanceof TypeError; }
              };
              [pointer.detail === 1, pointer.ctrlKey && !pointer.shiftKey && !pointer.altKey && pointer.metaKey,
                pointer.getModifierState('Control') && pointer.getModifierState('Meta') && state.every(key => pointer.getModifierState(key)),
                !pointer.getModifierState('Shift') && !pointer.getModifierState('Alt') && !pointer.getModifierState('unknown'),
                pointer.screenX === 1 && pointer.screenY === -1 && pointer.clientX === -1 && pointer.clientY === -1,
                pointer.button === -1 && pointer.buttons === 65535, pointer.relatedTarget === action,
                pointer.pointerId === -1 && pointer.width === 1.25 && pointer.height === 2.5 && pointer.pressure === Math.fround(0.1) &&
                  pointer.tangentialPressure === -0.25 && pointer.tiltX === -1 && pointer.tiltY === 1 && pointer.twist === -1,
                pointer.altitudeAngle === Math.PI / 4 && pointer.azimuthAngle === Math.PI && pointer.pointerType === 'pen' && pointer.isPrimary,
                order.join(','), getterError === marker && errorOrder.join(',') === 'detail,view',
                conversionError instanceof TypeError && conversionOrder.join(',') === 'detail',
                rejects('view', {}), rejects('relatedTarget', {}), rejects('width', Infinity), rejects('height', NaN),
                rejects('pressure', 1e100), rejects('tangentialPressure', NaN), rejects('altitudeAngle', Infinity),
                rejects('azimuthAngle', NaN), rejects('pointerType', Symbol()), rejects('screenX', Symbol()),
                rejects('button', Symbol()),
                (() => { try { pointer.getModifierState(); return false; } catch (error) { return error instanceof TypeError; } })(),
                (() => { try { pointer.getModifierState(Symbol()); return false; } catch (error) { return error instanceof TypeError; } })()
              ].join('|')
            "#),
            Ok(ScriptValue::String("true|true|true|true|true|true|true|true|true|bubbles,cancelable,composed,detail,view,altKey,ctrlKey,metaKey,modifierAltGraph,modifierCapsLock,modifierFn,modifierFnLock,modifierHyper,modifierNumLock,modifierScrollLock,modifierSuper,modifierSymbol,modifierSymbolLock,shiftKey,button,buttons,clientX,clientY,relatedTarget,screenX,screenY,altitudeAngle,azimuthAngle,height,isPrimary,pointerId,pointerType,pressure,tangentialPressure,tiltX,tiltY,twist,width|true|true|true|true|true|true|true|true|true|true|true|true|true|true|true".into()))
        );
    }

    #[test]
    fn specialized_event_fields_apply_each_webidl_conversion_error() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"
              const rejects = (key, value) => {
                try { new PointerEvent('invalid', { [key]: value }); return false; }
                catch (error) { return error instanceof TypeError; }
              };
              const integerFields = ['detail', 'screenX', 'screenY', 'clientX', 'clientY', 'button', 'buttons', 'pointerId', 'tiltX', 'tiltY', 'twist'];
              const doubleFields = ['width', 'height', 'altitudeAngle', 'azimuthAngle'];
              const floatFields = ['pressure', 'tangentialPressure'];
              const modifierFields = [['modifierAltGraph', 'AltGraph'], ['modifierCapsLock', 'CapsLock'], ['modifierFn', 'Fn'], ['modifierFnLock', 'FnLock'], ['modifierHyper', 'Hyper'], ['modifierNumLock', 'NumLock'], ['modifierScrollLock', 'ScrollLock'], ['modifierSuper', 'Super'], ['modifierSymbol', 'Symbol'], ['modifierSymbolLock', 'SymbolLock']];
              const booleanFields = ['ctrlKey', 'shiftKey', 'altKey', 'metaKey', ...modifierFields.map(([key]) => key), 'isPrimary'];
              const booleanInit = {};
              for (const key of booleanFields) booleanInit[key] = Symbol(key);
              const booleanEvent = new PointerEvent('boolean', booleanInit);
              [integerFields.every(key => rejects(key, Symbol(key))),
                doubleFields.every(key => rejects(key, Infinity)),
                floatFields.every(key => rejects(key, 1e100)),
                rejects('pointerType', Symbol('pointerType')),
                booleanEvent.ctrlKey && booleanEvent.shiftKey && booleanEvent.altKey && booleanEvent.metaKey && booleanEvent.isPrimary &&
                  modifierFields.every(([, key]) => booleanEvent.getModifierState(key))].join('|')
            "#),
            Ok(ScriptValue::String("true|true|true|true|true".into()))
        );
    }

    #[test]
    fn focus_event_constructor_matches_bounded_webidl_surface() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"
              const action = document.getElementById('action');
              const defaults = new FocusEvent('default');
              const event = new FocusEvent('focus', {
                bubbles: true, cancelable: true, composed: true,
                detail: 9, view: null, relatedTarget: action
              });
              const order = [];
              const init = {};
              for (const key of ['bubbles','cancelable','composed','detail','view','relatedTarget']) {
                Object.defineProperty(init, key, { get() { order.push(key); return key === 'detail' ? 7 : null; } });
              }
              const ordered = new FocusEvent('ordered', init);
              const conversionOrder = [];
              const conversionInit = {};
              for (const key of ['detail','view','relatedTarget']) Object.defineProperty(conversionInit, key, {
                get() { conversionOrder.push(key); return key === 'detail' ? Symbol('detail') : null; }
              });
              let conversionError;
              try { new FocusEvent('conversion-error', conversionInit); }
              catch (error) { conversionError = error; }
              const rejects = value => {
                try { new FocusEvent('invalid-related-target', { relatedTarget: value }); return false; }
                catch (error) { return error instanceof TypeError; }
              };
              const descriptor = Object.getOwnPropertyDescriptor(FocusEvent.prototype, 'relatedTarget');
              const invalidBrand = (() => { try { descriptor.get.call({}); return false; }
                catch (error) { return error instanceof TypeError; } })();
              const missingNew = (() => { try { FocusEvent('focus'); return false; }
                catch (error) { return error instanceof TypeError; } })();
              const missingType = (() => { try { new FocusEvent(); return false; }
                catch (error) { return error instanceof TypeError; } })();
              class DerivedFocusEvent extends FocusEvent {}
              const derived = new DerivedFocusEvent('derived');
              const dispatched = new FocusEvent('custom-focus', { bubbles: true, cancelable: true });
              let observedDispatch = false;
              action.addEventListener('custom-focus', received => {
                observedDispatch = received === dispatched && received instanceof FocusEvent
                  && !received.isTrusted && received.relatedTarget === null;
                received.preventDefault();
              });
              const dispatchResult = action.dispatchEvent(dispatched);
              const activeBeforeSyntheticFocus = document.activeElement;
              const syntheticFocus = new FocusEvent('focus');
              let observedSyntheticFocus = false;
              action.addEventListener('focus', received => {
                observedSyntheticFocus = received === syntheticFocus && !received.isTrusted &&
                  received.relatedTarget === null;
              });
              const syntheticFocusResult = action.dispatchEvent(syntheticFocus);
              [typeof FocusEvent === 'function', event instanceof FocusEvent && event instanceof UIEvent
                && !(event instanceof MouseEvent), Object.getPrototypeOf(FocusEvent.prototype) === UIEvent.prototype,
                Object.prototype.toString.call(event), event.type, event.bubbles, event.cancelable, event.composed,
                event.detail, event.view === null, event.relatedTarget === action,
                defaults.relatedTarget === null && new FocusEvent('undefined', { relatedTarget: undefined }).relatedTarget === null,
                ordered.relatedTarget === null, order.join(','), conversionError instanceof TypeError,
                conversionOrder.join(','), rejects(document), invalidBrand && descriptor.set === undefined,
                missingNew, missingType, derived instanceof DerivedFocusEvent && derived instanceof FocusEvent
                  && derived instanceof UIEvent, dispatchResult, observedDispatch, dispatched.defaultPrevented,
                dispatched.target === action && dispatched.currentTarget === null && !dispatched.isTrusted,
                syntheticFocusResult, observedSyntheticFocus, !syntheticFocus.isTrusted,
                document.activeElement === activeBeforeSyntheticFocus].join('|')
            "#),
            Ok(ScriptValue::String("true|true|true|[object FocusEvent]|focus|true|true|true|9|true|true|true|true|bubbles,cancelable,composed,detail,view,relatedTarget|true|detail|true|true|true|true|true|false|true|true|true|true|true|true|true".into()))
        );
    }

    #[test]
    fn focus_event_related_target_rejects_stale_generation_wrappers() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate("globalThis.staleTarget = document.getElementById('action'); true"),
            Ok(ScriptValue::Boolean(true))
        );

        let mut replacement = Document::new();
        let element = replacement
            .create_element("button", vec![Attribute::new("id", "current")])
            .expect("replacement element fits default document limits");
        replacement
            .append_child(replacement.root(), element)
            .expect("replacement element is detached");
        runtime
            .bind_document(replacement)
            .expect("replacement binds");

        assert_eq!(
            runtime.evaluate(r#"const currentTarget = document.getElementById('current'); try { new FocusEvent('stale', { relatedTarget: staleTarget }); false; } catch (error) { error instanceof TypeError; }"#),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn input_event_constructor_matches_bounded_webidl_surface() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"
              const action = document.getElementById('action');
              const defaults = new InputEvent('default');
              const event = new InputEvent('input', {
                bubbles: true, cancelable: true, composed: true,
                detail: 8, view: null, data: '東京', isComposing: true, inputType: 'insertText'
              });
              const converted = new InputEvent('converted', {
                data: { toString() { return 'typed'; } },
                inputType: { toString() { return 'insertReplacementText'; } }
              });
              const order = [];
              const init = {};
              for (const key of ['bubbles','cancelable','composed','detail','view','data','isComposing','inputType']) {
                Object.defineProperty(init, key, { get() {
                  order.push(key);
                  return key === 'detail' ? 7 : key === 'view' || key === 'data' ? null :
                    key === 'inputType' ? 'deleteContentBackward' : false;
                } });
              }
              const ordered = new InputEvent('ordered', init);
              const conversionOrder = [];
              const conversionInit = {};
              for (const key of ['data','isComposing','inputType']) Object.defineProperty(conversionInit, key, {
                get() { conversionOrder.push(key); return key === 'data' ? Symbol('data') : false; }
              });
              let conversionError;
              try { new InputEvent('conversion-error', conversionInit); }
              catch (error) { conversionError = error; }
              const rejectsSymbol = (() => { try { new InputEvent('symbol', { inputType: Symbol('inputType') }); return false; }
                catch (error) { return error instanceof TypeError; } })();
              const normalizedData = new InputEvent('well-formed', { data: '\ud800' }).data === '\ufffd';
              const fields = ['data','isComposing','inputType'];
              const descriptors = fields.every(key => {
                const descriptor = Object.getOwnPropertyDescriptor(InputEvent.prototype, key);
                return descriptor && typeof descriptor.get === 'function' && descriptor.set === undefined;
              });
              const invalidBrands = fields.every(key => {
                try { Object.getOwnPropertyDescriptor(InputEvent.prototype, key).get.call({}); return false; }
                catch (error) { return error instanceof TypeError; }
              });
              const missingNew = (() => { try { InputEvent('input'); return false; }
                catch (error) { return error instanceof TypeError; } })();
              const missingType = (() => { try { new InputEvent(); return false; }
                catch (error) { return error instanceof TypeError; } })();
              class DerivedInputEvent extends InputEvent {}
              const derived = new DerivedInputEvent('derived');
              const dispatched = new InputEvent('custom-input', { bubbles: true, cancelable: true, data: 'edit' });
              let observedDispatch = false;
              action.addEventListener('custom-input', received => {
                observedDispatch = received === dispatched && received instanceof InputEvent
                  && !received.isTrusted && received.data === 'edit';
                received.preventDefault();
              });
              const dispatchResult = action.dispatchEvent(dispatched);
              [typeof InputEvent === 'function', event instanceof InputEvent && event instanceof UIEvent
                && !(event instanceof MouseEvent), Object.getPrototypeOf(InputEvent.prototype) === UIEvent.prototype,
                Object.prototype.toString.call(event), event.data, event.isComposing, event.inputType,
                event.detail, event.view === null,
                converted.data === 'typed' && converted.inputType === 'insertReplacementText',
                defaults.data === null && defaults.isComposing === false && defaults.inputType === '',
                new InputEvent('null-data', { data: null }).data === null
                  && new InputEvent('undefined-data', { data: undefined }).data === null
                  && new InputEvent('null-init', null).data === null,
                ordered.data === null && !ordered.isComposing && ordered.inputType === 'deleteContentBackward',
                order.join(','), conversionError instanceof TypeError, conversionOrder.join(','), rejectsSymbol,
                normalizedData, descriptors && invalidBrands,
                missingNew, missingType, derived instanceof DerivedInputEvent && derived instanceof InputEvent
                  && derived instanceof UIEvent, dispatchResult, observedDispatch,
                dispatched.defaultPrevented && dispatched.target === action && dispatched.currentTarget === null
                  && !dispatched.isTrusted].join('|')
            "#),
            Ok(ScriptValue::String("true|true|true|[object InputEvent]|東京|true|insertText|8|true|true|true|true|true|bubbles,cancelable,composed,detail,view,data,isComposing,inputType|true|data|true|true|true|true|true|true|false|true|true".into()))
        );
    }

    #[test]
    fn synthetic_pointer_event_dispatch_uses_existing_path_without_control_defaults() {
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
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const checkbox = document.getElementById('checkbox'); let observed = ''; checkbox.addEventListener('click', event => { observed = [event instanceof PointerEvent, event instanceof MouseEvent, event instanceof UIEvent, event.isTrusted, event.target === checkbox, event.currentTarget === checkbox, event.eventPhase, event.clientX, event.pointerType].join(':'); event.preventDefault(); }); const event = new PointerEvent('click', { bubbles: true, cancelable: true, composed: true, clientX: 12, clientY: 34, pointerType: 'mouse', isPrimary: true }); const result = checkbox.dispatchEvent(event); [result, checkbox.checked, observed, event.target === checkbox, event.currentTarget === null, event.eventPhase, event.defaultPrevented, event.isTrusted].join('|')"#),
            Ok(ScriptValue::String("false|false|true:true:true:false:true:true:2:12:mouse|true|true|0|true|false".into()))
        );
    }

    #[test]
    fn mouse_event_related_target_rejects_stale_generation_wrappers() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate("globalThis.staleTarget = document.getElementById('action'); true"),
            Ok(ScriptValue::Boolean(true))
        );

        let mut replacement = Document::new();
        let element = replacement
            .create_element("button", vec![Attribute::new("id", "current")])
            .expect("replacement element fits default document limits");
        replacement
            .append_child(replacement.root(), element)
            .expect("replacement element is detached");
        runtime
            .bind_document(replacement)
            .expect("replacement binds");

        assert_eq!(
            runtime.evaluate(r#"const currentTarget = document.getElementById('current'); try { new MouseEvent('stale', { relatedTarget: staleTarget }); false; } catch (error) { error instanceof TypeError; }"#),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn custom_event_dispatches_detail_and_keeps_click_default_isolated() {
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
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const checkbox = document.getElementById('checkbox'); const detail = { source: 'custom' }; let observed = ''; const listener = event => { observed = [event.detail === detail, event.isTrusted, event.target === checkbox, event.currentTarget === checkbox, event.eventPhase, event.bubbles, event.composed].join(':'); event.preventDefault(); }; checkbox.addEventListener('click', listener); const event = new CustomEvent('click', { detail, bubbles: true, cancelable: true, composed: true }); const dispatched = checkbox.dispatchEvent(event); checkbox.removeEventListener('click', listener); const reused = checkbox.dispatchEvent(event); const uncanceled = checkbox.dispatchEvent(new CustomEvent('click')); [dispatched, reused, uncanceled, checkbox.checked, observed, event.isTrusted, event.target === checkbox, event.currentTarget === null, event.eventPhase, event.defaultPrevented].join('|')"#),
            Ok(ScriptValue::String("false|false|true|false|true:false:true:true:2:true:true|false|true|true|0|true".into()))
        );
    }

    #[test]
    fn custom_event_listener_types_share_the_document_cap_and_free_slots_on_remove() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const action = document.getElementById('action'); const callbacks = []; for (let index = 0; index < 63; index++) { const callback = () => {}; callbacks.push(callback); action.addEventListener('custom-' + index, callback); } const duplicate = () => {}; action.addEventListener('custom-duplicate', duplicate); action.addEventListener('custom-duplicate', duplicate); let capped = false; try { action.addEventListener('custom-overflow', () => {}); } catch (error) { capped = error instanceof RangeError; } action.removeEventListener('custom-duplicate', duplicate); action.addEventListener('custom-replacement', () => {}); [callbacks.length, capped, action.dispatchEvent(new Event('unobserved'))].join(':')"#),
            Ok(ScriptValue::String("63:true:true".into()))
        );
    }

    #[test]
    fn element_dispatch_event_honors_flags_propagation_and_cancellation() {
        let (document, _) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const target = document.getElementById('action'); const middle = document.getElementById('middle'); const outer = document.getElementById('outer'); globalThis.trace = []; const add = (node, name, capture, action = () => {}) => node.addEventListener(name, event => { const label = event.currentTarget === outer ? 'outer' : event.currentTarget === middle ? 'middle' : 'action'; trace.push(name + ':' + label + ':' + event.eventPhase + ':' + (event.target === target)); action(event); }, capture); add(outer, 'custom', true); add(middle, 'custom', true); add(target, 'custom', true); add(target, 'custom', false, event => event.preventDefault()); add(middle, 'custom', false); add(outer, 'custom', false); const event = new Event('custom', { bubbles: true, cancelable: true, composed: true }); const before = event.target === null && event.currentTarget === null && event.eventPhase === 0; const result = target.dispatchEvent(event); const after = event.target === target && event.currentTarget === null && event.eventPhase === 0 && event.defaultPrevented && !event.isTrusted; globalThis.plainTrace = []; outer.addEventListener('plain', event => plainTrace.push('capture:' + event.eventPhase), true); target.addEventListener('plain', event => plainTrace.push('target:' + event.eventPhase)); outer.addEventListener('plain', () => plainTrace.push('bubble')); const plain = new Event('plain'); const plainResult = target.dispatchEvent(plain); [before, result, after, trace.join(','), plainResult, plain.bubbles, plain.cancelable, plain.composed, plainTrace.join(',')].join('|')"#),
            Ok(ScriptValue::String("true|false|true|custom:outer:1:true,custom:middle:1:true,custom:action:2:true,custom:action:2:true,custom:middle:3:true,custom:outer:3:true|true|false|false|false|capture:1,target:2".into()))
        );
    }

    #[test]
    fn synthetic_event_dispatch_skips_control_defaults_and_validates_live_receivers() {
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
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"globalThis.checkbox = document.getElementById('checkbox'); globalThis.calls = 0; checkbox.addEventListener('click', event => { calls++; event.preventDefault(); }); globalThis.syntheticClick = new Event('click', { bubbles: true, cancelable: true }); globalThis.reusable = new Event('reuse'); const canceled = checkbox.dispatchEvent(syntheticClick); [canceled, checkbox.checked, calls, syntheticClick.isTrusted, syntheticClick.defaultPrevented].join(':')"#),
            Ok(ScriptValue::String("false:false:1:false:true".into()))
        );

        let (next_document, _) = document_with_click_target();
        runtime
            .bind_document(next_document)
            .expect("new document binds");
        assert_eq!(
            runtime.evaluate(r#"let staleRejected = false; try { checkbox.dispatchEvent(reusable); } catch (_) { staleRejected = true; } const current = document.getElementById('action'); const dispatched = current.dispatchEvent(reusable); [staleRejected, dispatched, reusable.target === current, reusable.currentTarget === null, reusable.eventPhase].join(':')"#),
            Ok(ScriptValue::String("true:true:true:true:0".into()))
        );
    }

    #[test]
    fn synthetic_event_dispatch_rejects_reentry_and_continues_after_listener_errors() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const target = document.getElementById('action'); const event = new Event('repeat', { bubbles: true }); globalThis.trace = []; let reentry = ''; target.addEventListener('repeat', function first(current) { try { target.dispatchEvent(current); } catch (error) { reentry = error.name; } trace.push('first'); throw new Error('listener failure'); }, { once: true }); target.addEventListener('repeat', () => trace.push('second')); const firstResult = target.dispatchEvent(event); const afterFirst = event.target === target && event.currentTarget === null && event.eventPhase === 0; const secondResult = target.dispatchEvent(event); [firstResult, secondResult, afterFirst, reentry, trace.join(',')].join('|')"#),
            Ok(ScriptValue::String("true|true|true|InvalidStateError|first,second,second".into()))
        );
    }

    #[test]
    fn synthetic_event_dispatch_honors_passive_and_immediate_stop_flags() {
        let (document, _) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const target = document.getElementById('action'); const outer = document.getElementById('outer'); const passive = new Event('passive', { cancelable: true }); target.addEventListener('passive', event => event.preventDefault(), { passive: true }); const passiveResult = target.dispatchEvent(passive); const preCanceled = new Event('pre-canceled', { cancelable: true }); preCanceled.preventDefault(); const preCanceledResult = target.dispatchEvent(preCanceled); globalThis.trace = []; target.addEventListener('stop', event => { trace.push('first'); event.stopImmediatePropagation(); }); target.addEventListener('stop', () => trace.push('second')); outer.addEventListener('stop', () => trace.push('outer')); const stopResult = target.dispatchEvent(new Event('stop', { bubbles: true })); [passiveResult, passive.defaultPrevented, preCanceledResult, preCanceled.defaultPrevented, stopResult, trace.join(',')].join('|')"#),
            Ok(ScriptValue::String("true|false|false|true|true|first".into()))
        );
    }

    #[test]
    fn synthetic_event_stop_propagation_finishes_current_target_listeners() {
        let (document, _) = document_with_nested_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const target = document.getElementById('action'); const outer = document.getElementById('outer'); globalThis.trace = []; target.addEventListener('stop', event => { trace.push('first'); event.stopPropagation(); }); target.addEventListener('stop', () => trace.push('second')); outer.addEventListener('stop', () => trace.push('outer')); const result = target.dispatchEvent(new Event('stop', { bubbles: true })); [result, trace.join(',')].join('|')"#),
            Ok(ScriptValue::String("true|first,second".into()))
        );
    }

    #[test]
    fn synthetic_reset_and_submit_events_do_not_run_form_defaults() {
        let (document, _) = document_with_form();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const form = document.getElementById('form'); const field = document.getElementById('field'); field.value = 'edited'; globalThis.trace = []; form.addEventListener('reset', event => trace.push(event.isTrusted)); form.addEventListener('submit', event => trace.push(event.isTrusted)); const resetResult = form.dispatchEvent(new Event('reset', { bubbles: true, cancelable: true })); const afterReset = field.value; const submitResult = form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); [resetResult, afterReset, submitResult, trace.join(',')].join('|')"#),
            Ok(ScriptValue::String("true|edited|true|false,false".into()))
        );
    }

    #[test]
    fn event_and_dispatch_methods_validate_required_arguments_and_brands() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(r#"const target = document.getElementById('action'); const event = new Event(undefined); let missingEvent = false; let invalidBrand = false; let missingType = false; let surrogateType = false; let symbolType = false; let wrongReceiver = false; try { target.dispatchEvent(); } catch (error) { missingEvent = error instanceof TypeError; } try { target.dispatchEvent({ type: 'plain' }); } catch (error) { invalidBrand = error instanceof TypeError; } try { target.addEventListener(); } catch (error) { missingType = error instanceof TypeError; } try { new Event('\uD800'); } catch (error) { surrogateType = error.name === 'NotSupportedError'; } try { new Event(Symbol('type')); } catch (error) { symbolType = error instanceof TypeError; } try { Object.getPrototypeOf(target).dispatchEvent.call(document, event); } catch (error) { wrongReceiver = error instanceof TypeError; } [event.type, missingEvent, invalidBrand, missingType, surrogateType, symbolType, wrongReceiver].join('|')"#),
            Ok(ScriptValue::String("undefined|true|true|true|true|true|true".into()))
        );
    }

    #[test]
    fn click_dispatch_uses_captured_intrinsics_after_page_code_mutates_globals() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.clickCount = 0; globalThis.action = document.getElementById('action'); action.addEventListener('click', event => { if (event.type === 'click' && event.target === action && event.currentTarget === action) clickCount++; }); globalThis.String = () => 'wrong'; Object.freeze = () => {}; true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(runtime.evaluate("clickCount"), Ok(ScriptValue::Number(1.0)));
    }

    #[test]
    fn click_listener_execution_uses_the_runtime_interrupt_budget() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').addEventListener('click', () => { while (true) {} })"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_click(action),
            Err(ScriptError::Interrupted)
        );
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
    }

    #[test]
    fn a_throwing_click_listener_does_not_skip_later_listeners() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.listenerCalls = []; const action = document.getElementById('action'); action.addEventListener('click', event => { event.preventDefault(); listenerCalls.push('first'); throw new Error('listener failure'); }); action.addEventListener('click', () => listenerCalls.push('second'))"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(
            runtime.dispatch_click_with_outcome(action),
            Ok(ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: true,
            })
        );
        assert_eq!(
            runtime.dispatch_click(action),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("listenerCalls.join(',')"),
            Ok(ScriptValue::String("first,second,first,second".into()))
        );
    }

    #[test]
    fn click_listeners_are_capped_and_duplicate_callbacks_are_ignored() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let source = format!(
            "globalThis.clickCount = 0; const action = document.getElementById('action'); const listener = () => clickCount++; action.addEventListener('click', listener); action.addEventListener('click', listener); for (let index = 1; index < {MAX_CLICK_LISTENERS}; index++) action.addEventListener('click', () => clickCount++); globalThis.__acrolium_dispatch_click?.(); try {{ action.addEventListener('click', () => clickCount++); false; }} catch (error) {{ error instanceof RangeError; }}"
        );

        assert_eq!(runtime.evaluate(&source), Ok(ScriptValue::Boolean(true)));
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("clickCount"),
            Ok(ScriptValue::Number(MAX_CLICK_LISTENERS as f64))
        );
    }

    #[test]
    fn once_click_listeners_are_removed_before_callback_and_do_not_change_identity() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const once = () => { calls.push('once'); action.addEventListener('click', once, { once: true }); }; const removable = () => calls.push('removed'); action.addEventListener('click', once, { once: true }); action.addEventListener('click', once); action.addEventListener('click', removable, { once: true }); action.removeEventListener('click', removable, { once: true })"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("once,once".into()))
        );
    }

    #[test]
    fn once_and_passive_options_apply_to_all_bounded_event_types() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const listener = event => calls.push(event.type); for (const type of ['click', 'beforeinput', 'input', 'change', 'select', 'keydown', 'keyup', 'pointermove', 'pointerdown', 'pointerup']) action.addEventListener(type, listener, { capture: true, once: true, passive: true }); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(runtime.dispatch_click(action), Ok(false));
        assert!(
            runtime
                .dispatch_before_input(action, Some("x"), ScriptInputType::InsertText)
                .unwrap()
                .listeners_invoked
        );
        assert!(
            !runtime
                .dispatch_before_input(action, Some("x"), ScriptInputType::InsertText)
                .unwrap()
                .listeners_invoked
        );
        assert_eq!(runtime.dispatch_input(action), Ok(true));
        assert_eq!(
            runtime.dispatch_input_for_text_edit(action, Some("x"), ScriptInputType::InsertText),
            Ok(false)
        );
        assert_eq!(runtime.dispatch_change(action), Ok(true));
        assert_eq!(runtime.dispatch_change(action), Ok(false));
        assert_eq!(runtime.dispatch_select_event(action), Ok(true));
        assert_eq!(runtime.dispatch_select_event(action), Ok(false));
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(
            runtime.dispatch_key_down(action, ScriptKey::Enter, false),
            Ok(false)
        );
        assert_eq!(
            runtime.dispatch_key_up(action, ScriptKey::Enter, false),
            Ok(true)
        );
        assert_eq!(
            runtime.dispatch_key_up(action, ScriptKey::Enter, false),
            Ok(false)
        );
        assert_eq!(
            runtime.dispatch_pointer_move(action, 1.0, 2.0, false),
            Ok(true)
        );
        assert_eq!(
            runtime.dispatch_pointer_move(action, 1.0, 2.0, false),
            Ok(false)
        );
        assert_eq!(runtime.dispatch_pointer_down(action, 1.0, 2.0), Ok(true));
        assert_eq!(runtime.dispatch_pointer_down(action, 1.0, 2.0), Ok(false));
        assert_eq!(runtime.dispatch_pointer_up(action, 1.0, 2.0), Ok(true));
        assert_eq!(runtime.dispatch_pointer_up(action, 1.0, 2.0), Ok(false));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String(
                "click,beforeinput,input,change,select,keydown,keyup,pointermove,pointerdown,pointerup".into()
            ))
        );
    }

    #[test]
    fn once_click_listener_releases_its_cap_slot_before_invocation() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let source = format!(
            "globalThis.clickCount = 0; const action = document.getElementById('action'); const replacement = () => clickCount++; const once = () => {{ clickCount++; action.addEventListener('click', replacement); }}; action.addEventListener('click', once, {{ once: true }}); for (let index = 1; index < {MAX_CLICK_LISTENERS}; index++) action.addEventListener('click', () => clickCount++); true"
        );

        assert_eq!(runtime.evaluate(&source), Ok(ScriptValue::Boolean(true)));
        assert_eq!(
            runtime.dispatch_click_with_outcome(action),
            Ok(ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: false,
                listener_error: false,
            })
        );
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("clickCount"),
            Ok(ScriptValue::Number((MAX_CLICK_LISTENERS * 2) as f64))
        );
        assert_eq!(
            runtime.evaluate("try { action.addEventListener('click', () => {}); false; } catch (error) { error instanceof RangeError; }"),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn event_listener_options_support_capture_and_reject_signal() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate("const action = document.getElementById('action'); const callback = () => {}; action.addEventListener('click', callback, { capture: false, once: false, passive: false, signal: null }); action.removeEventListener('click', callback, false); true"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("globalThis.optionReadOrder = []; const options = { get capture() { optionReadOrder.push('capture'); return false; }, get passive() { optionReadOrder.push('passive'); return false; }, get once() { optionReadOrder.push('once'); return false; }, get signal() { optionReadOrder.push('signal'); return null; } }; document.getElementById('action').addEventListener('click', () => {}, options); optionReadOrder.join(',')"),
            Ok(ScriptValue::String(
                "capture,passive,once,signal".into()
            ))
        );
        assert_eq!(
            runtime.evaluate("globalThis.optionReadOrder = []; const captureOptions = { get capture() { optionReadOrder.push('capture'); return true; }, get passive() { optionReadOrder.push('passive'); return false; }, get once() { optionReadOrder.push('once'); return false; }, get signal() { optionReadOrder.push('signal'); return null; } }; document.getElementById('action').addEventListener('click', () => {}, captureOptions); optionReadOrder.join(',')"),
            Ok(ScriptValue::String("capture,passive,once,signal".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').addEventListener('click', () => {}, { signal: {} })"
            ),
            Err(ScriptError::EvaluationFailed)
        );
    }

    #[test]
    fn passive_click_listener_cannot_cancel_and_resets_after_exception() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.trace = []; const action = document.getElementById('action'); action.addEventListener('click', event => { event.preventDefault(); trace.push('passive:' + event.defaultPrevented); throw new Error('passive listener failure'); }, { passive: true }); action.addEventListener('click', event => { trace.push('active-before:' + event.defaultPrevented); event.preventDefault(); trace.push('active-after:' + event.defaultPrevented); }); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(
            runtime.dispatch_click_with_outcome(action),
            Ok(ScriptClickDispatchOutcome {
                listeners_invoked: true,
                default_prevented: true,
                listener_error: true,
            })
        );
        assert_eq!(
            runtime.evaluate("trace.join(',')"),
            Ok(ScriptValue::String(
                "passive:false,active-before:false,active-after:true".into()
            ))
        );
    }

    #[test]
    fn click_dispatch_control_is_not_exposed_to_evaluated_scripts() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "typeof globalThis.__acrolium_dispatch_click + ':' + Object.getOwnPropertyNames(globalThis).includes('__acrolium_dispatch_click')"
            ),
            Ok(ScriptValue::String("undefined:false".into()))
        );
    }

    #[test]
    fn event_listener_removal_accepts_custom_types_and_rejects_non_objects() {
        let (document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");

        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').removeEventListener('mouseover', () => {})"
            ),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('action').removeEventListener('click', 1)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('action').removeEventListener('keydown', 1)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('action').removeEventListener('keyup', 1)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').removeEventListener('keyup', () => {})"
            ),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('status').firstChild.removeEventListener('click', () => {})"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('status').firstChild.removeEventListener('keydown', () => {})"
            ),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('status').firstChild.removeEventListener('keyup', () => {})"
            ),
            Err(ScriptError::EvaluationFailed)
        );
    }

    #[test]
    fn click_listener_removal_preserves_order_and_is_scoped_to_its_element() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; globalThis.action = document.getElementById('action'); const status = document.getElementById('status'); globalThis.first = () => calls.push('first'); globalThis.removed = () => calls.push('removed'); globalThis.last = () => calls.push('last'); action.addEventListener('click', first); action.addEventListener('click', removed); action.addEventListener('click', last); status.addEventListener('click', removed); Array.prototype.splice = () => { throw new Error('mutated splice'); }; Map.prototype.delete = () => { throw new Error('mutated delete'); }; action.removeEventListener('click', removed); action.removeEventListener('click', removed); action.removeEventListener('click', () => {}); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("first,last".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "action.removeEventListener('click', first); action.removeEventListener('click', last); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(false));
        assert_eq!(
            runtime.dispatch_click(NodeId::from_index(3).unwrap()),
            Ok(true)
        );
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("first,last,removed".into()))
        );
    }

    #[test]
    fn changing_click_listeners_during_dispatch_preserves_the_current_listener_snapshot() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; const action = document.getElementById('action'); const late = () => calls.push('late'); const first = () => { calls.push('first'); action.removeEventListener('click', first); action.addEventListener('click', late); }; const second = () => calls.push('second'); action.addEventListener('click', first); action.addEventListener('click', second)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("first,second,second,late".into()))
        );
    }

    #[test]
    fn removing_earlier_and_current_click_listeners_does_not_skip_remaining_listeners() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.calls = []; globalThis.action = document.getElementById('action'); const first = () => calls.push('first'); const second = () => { calls.push('second'); action.removeEventListener('click', first); action.removeEventListener('click', second); }; const third = () => calls.push('third'); action.addEventListener('click', first); action.addEventListener('click', second); action.addEventListener('click', third)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("calls.join(',')"),
            Ok(ScriptValue::String("first,second,third,third".into()))
        );
    }

    #[test]
    fn removing_a_click_listener_reuses_its_registration_slot() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let source = format!(
            "globalThis.clickCount = 0; const action = document.getElementById('action'); const listeners = []; for (let index = 0; index < {MAX_CLICK_LISTENERS}; index++) {{ const listener = () => clickCount++; listeners.push(listener); action.addEventListener('click', listener); }} action.removeEventListener('click', listeners[0]); action.addEventListener('click', () => clickCount++); try {{ action.addEventListener('click', () => clickCount++); false; }} catch (error) {{ error instanceof RangeError; }}"
        );

        assert_eq!(runtime.evaluate(&source), Ok(ScriptValue::Boolean(true)));
        assert_eq!(runtime.dispatch_click(action), Ok(true));
        assert_eq!(
            runtime.evaluate("clickCount"),
            Ok(ScriptValue::Number(MAX_CLICK_LISTENERS as f64))
        );
    }

    #[test]
    fn removing_a_click_listener_after_rebinding_only_changes_the_new_generation() {
        let (first_document, _) = document_with_click_target();
        let (second_document, second_action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(first_document)
            .expect("first document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.clickCount = 0; globalThis.listener = () => clickCount++; document.getElementById('action').addEventListener('click', listener)"
            ),
            Ok(ScriptValue::Undefined)
        );
        runtime
            .bind_document(second_document)
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate(
                "const action = document.getElementById('action'); action.addEventListener('click', listener); action.removeEventListener('click', listener)"
            ),
            Ok(ScriptValue::Undefined)
        );

        assert_eq!(runtime.dispatch_click(second_action), Ok(false));
        assert_eq!(runtime.evaluate("clickCount"), Ok(ScriptValue::Number(0.0)));
    }

    #[test]
    fn removing_the_last_click_listener_releases_its_callback() {
        let (document, action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.action = document.getElementById('action'); globalThis.listenerRef = (() => { const listener = () => {}; action.addEventListener('click', listener); return new WeakRef(listener); })(); action.removeEventListener('click', listenerRef.deref()); true"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        runtime.runtime.run_gc();

        assert_eq!(
            runtime.evaluate("listenerRef.deref() === undefined"),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(runtime.dispatch_click(action), Ok(false));
    }

    #[test]
    fn rebinding_a_document_retires_its_click_listeners() {
        let (first_document, action) = document_with_click_target();
        let (second_document, second_action) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(first_document)
            .expect("first document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.clickCount = 0; document.getElementById('action').addEventListener('click', () => clickCount++)"
            ),
            Ok(ScriptValue::Undefined)
        );
        runtime
            .bind_document(second_document)
            .expect("replacement document binds");

        assert_eq!(runtime.dispatch_click(action), Ok(false));
        assert_eq!(runtime.evaluate("clickCount"), Ok(ScriptValue::Number(0.0)));
        assert_eq!(
            runtime.evaluate(
                "document.getElementById('action').addEventListener('click', () => clickCount++)"
            ),
            Ok(ScriptValue::Undefined)
        );
        assert_eq!(runtime.dispatch_click(second_action), Ok(true));
        assert_eq!(runtime.evaluate("clickCount"), Ok(ScriptValue::Number(1.0)));
    }

    #[test]
    fn rebinding_releases_callbacks_from_the_previous_generation_immediately() {
        let (first_document, _) = document_with_click_target();
        let (second_document, _) = document_with_click_target();
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(first_document)
            .expect("first document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.action = document.getElementById('action'); globalThis.listenerRef = (() => { const listener = () => {}; action.addEventListener('click', listener); return new WeakRef(listener); })(); listenerRef.deref() !== undefined"
            ),
            Ok(ScriptValue::Boolean(true))
        );

        runtime
            .bind_document(second_document)
            .expect("replacement document binds");
        runtime.runtime.run_gc();

        assert_eq!(
            runtime.evaluate("listenerRef.deref() === undefined"),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn javascript_wrappers_and_rust_handles_expire_after_document_replacement() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Before"))
            .expect("first document binds");
        let old_element = runtime
            .lookup_element_by_id("status")
            .expect("lookup succeeds")
            .expect("element exists");
        let old_text = runtime
            .first_child(old_element)
            .expect("child lookup succeeds")
            .expect("text exists");
        assert_eq!(
            runtime.evaluate(
                "globalThis.retainedElement = document.getElementById('status'); globalThis.retainedNode = retainedElement.firstChild; retainedNode.data"
            ),
            Ok(ScriptValue::String("Before".into()))
        );

        runtime
            .bind_document(document_with_status("After"))
            .expect("replacement document binds");
        assert_eq!(
            runtime.evaluate("retainedNode.data"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("retainedNode.textContent"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.read_text_content(old_text),
            Err(super::DocumentBindingError::StaleHandle)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('status').textContent"),
            Ok(ScriptValue::String("After".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { const node = document.getElementById('status'); return node !== retainedElement && node === document.getElementById('status') && node.firstChild !== retainedNode && node.firstChild === node.firstChild; })()"
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn taking_a_document_invalidates_handles_and_preserves_the_document_value() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime
            .bind_document(document_with_status("Ready"))
            .expect("document binds");
        assert_eq!(
            runtime.evaluate(
                "globalThis.retainedNode = document.getElementById('status').firstChild; retainedNode.data"
            ),
            Ok(ScriptValue::String("Ready".to_owned()))
        );
        let handle = runtime
            .lookup_element_by_id("status")
            .expect("lookup succeeds")
            .expect("element exists");

        let document = runtime.take_document().expect("document is returned");

        assert_eq!(
            runtime.read_text_content(handle),
            Err(super::DocumentBindingError::StaleHandle)
        );
        assert_eq!(
            runtime.evaluate("retainedNode.data"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Err(super::DocumentBindingError::NoDocument)
        );
        assert_eq!(document.memory_stats().node_count, 3);
    }

    #[test]
    fn javascript_text_update_obeys_custom_aggregate_document_limit() {
        let mut document = Document::with_limits(DocumentLimits {
            max_nodes: 3,
            max_attributes: 1,
            max_string_payload_bytes: 12,
        })
        .expect("custom limits are valid");
        let element = document
            .create_element("div", vec![Attribute::new("id", "x")])
            .expect("element uses six bytes");
        let text = document.create_text("abc").expect("total payload is nine");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        document
            .append_child(element, text)
            .expect("text is detached");

        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(document).expect("document binds");
        let revision = runtime
            .with_document(|document| document.mutation_revision())
            .expect("document is bound");
        assert_eq!(
            runtime.evaluate("document.getElementById('x').firstChild.data = '1234567'"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('x').firstChild.data = 'x'.repeat(1048577)"),
            Err(ScriptError::EvaluationFailed)
        );
        assert_eq!(
            runtime.evaluate("document.getElementById('x').textContent"),
            Ok(ScriptValue::String("abc".into()))
        );
        assert_eq!(
            runtime.with_document(|document| document.mutation_revision()),
            Ok(revision)
        );
    }

    #[test]
    fn minimum_runtime_limits_still_allow_bounded_host_bindings() {
        let runtime = ScriptRuntime::new(limits(1024 * 1024, 32 * 1024, 128, 128, 256));
        assert!(runtime.is_ok());
    }
}
