use acro_foundation::{
    INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, MAX_TEXT_INPUT_COMMIT_BYTES,
    MAX_TEXT_INPUT_COMMIT_CHUNKS, NodeId,
};
use acro_geometry::Point;
use acro_script::{ClickEventDetail, ScriptKey, ScriptTimer};

use crate::NavigationGeneration;

/// Maximum number of page tasks retained by one queue.
pub const BROWSER_TASK_QUEUE_CAPACITY: usize = 64;

/// Platform-independent keys retained by the bounded page-task slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKey {
    Tab,
    Enter,
    Backspace,
    Delete,
    Space,
    Escape,
    SelectAll,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    Other,
}

impl BrowserKey {
    /// Maps a bounded browser-task key to the script event key value.
    #[must_use]
    pub const fn script_key(self) -> ScriptKey {
        match self {
            Self::Tab => ScriptKey::Tab,
            Self::Enter => ScriptKey::Enter,
            Self::Backspace => ScriptKey::Backspace,
            Self::Delete => ScriptKey::Delete,
            Self::Space => ScriptKey::Space,
            Self::Escape => ScriptKey::Escape,
            Self::SelectAll => ScriptKey::A,
            Self::ArrowLeft => ScriptKey::ArrowLeft,
            Self::ArrowRight => ScriptKey::ArrowRight,
            Self::ArrowUp => ScriptKey::ArrowUp,
            Self::ArrowDown => ScriptKey::ArrowDown,
            Self::Home => ScriptKey::Home,
            Self::End => ScriptKey::End,
            Self::PageUp => ScriptKey::PageUp,
            Self::PageDown => ScriptKey::PageDown,
            Self::Other => ScriptKey::Unidentified,
        }
    }
}

/// Keyboard keys whose trusted-fixture defaults can synthesize an activation click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardActivationKey {
    /// Activates the focused fixture control on key-down.
    Enter,
    /// Activates the focused fixture control on key-up.
    Space,
}

/// Typed page input accepted by the bounded task queue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BrowserTaskEvent {
    PointerMove {
        target: NodeId,
        client_position: Point,
        primary_button_pressed: bool,
    },
    /// Dispatches a primary mouse `pointerdown` resolved from the active scene.
    PointerDown {
        target: NodeId,
        client_position: Point,
    },
    /// Dispatches a primary mouse `pointerup` resolved from the active scene.
    PointerUp {
        target: NodeId,
        client_position: Point,
    },
    /// A primary-pointer click already resolved to its target in the active scene (`detail: 1`).
    Click { target: NodeId },
    /// Dispatches a primary-pointer click with viewport-relative client coordinates.
    ClickWithPosition {
        target: NodeId,
        client_position: Point,
        caret_offset: Option<u32>,
    },
    /// Dispatches one queued, bubbling text-control selection event.
    Select { target: NodeId },
    /// Runs one due timeout callback; only the page worker may create this task.
    #[doc(hidden)]
    Timer { timer: ScriptTimer },
    /// Sets a text input caret before dispatching a pointer click to the same input.
    ClickWithTextInputCaret { target: NodeId, offset: u32 },
    /// Dispatches a primary click and its qualifying `dblclick` in one browser task.
    ///
    /// An optional caret is applied before the click. The second click and `dblclick` carry
    /// `detail: 2`; click defaults run between them, before the task's microtask checkpoint.
    ClickAndDoubleClick {
        target: NodeId,
        caret_offset: Option<u32>,
    },
    /// Dispatches a primary click pair with viewport-relative client coordinates.
    ClickAndDoubleClickWithPosition {
        target: NodeId,
        client_position: Point,
        caret_offset: Option<u32>,
    },
    /// Dispatches a click produced by a trusted fixture's keyboard activation default (`detail: 0`).
    KeyboardActivate {
        target: NodeId,
        key: KeyboardActivationKey,
    },
    KeyDown {
        target: NodeId,
        key: BrowserKey,
        shift: bool,
    },
    KeyUp {
        target: NodeId,
        key: BrowserKey,
        shift: bool,
    },
    /// Dispatches an accepted owner focus transition within the current page generation.
    FocusTransition {
        previous_target: Option<NodeId>,
        next_target: Option<NodeId>,
        focus_visible: bool,
        owner_focus_revision: u64,
    },
    /// One bounded chunk of a native text commit routed to a focused trusted-fixture single-select.
    SelectTypeahead {
        target: NodeId,
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        /// Identifies one logical commit across its chunks.
        commit_id: u64,
        chunk_index: u8,
        chunk_count: u8,
    },
    /// Sets a focused text input's insertion caret to a validated grapheme boundary.
    SetTextInputCaret { target: NodeId, offset: u32 },
    /// Sets a text input's selection range to validated grapheme byte offsets.
    SetTextInputSelection {
        target: NodeId,
        anchor: u32,
        focus: u32,
    },
    /// Applies a bounded wheel delta to a textarea's retained visual-row scroll window.
    TextareaScroll {
        target: NodeId,
        delta_visual_lines: f32,
        maximum_top_visual_line: u32,
    },
    /// One bounded chunk of an OS text commit for an already focused input.
    ///
    /// All chunks for a commit share an ID that is unique within the page generation.
    TextInput {
        target: NodeId,
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        /// Identifies one logical commit across its chunks.
        commit_id: u64,
        chunk_index: u8,
        chunk_count: u8,
    },
    /// Replaces a text control's complete value from one bounded accessibility action.
    SetTextInputValue {
        target: NodeId,
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        commit_id: u64,
        chunk_index: u8,
        chunk_count: u8,
    },
    /// One bounded plain-text clipboard chunk routed to a focused text input.
    PasteText {
        target: NodeId,
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        /// Identifies one logical paste across its chunks.
        commit_id: u64,
        chunk_index: u8,
        chunk_count: u8,
    },
    /// Dispatches a paste event when an eligible user gesture produced no accepted text.
    Paste { target: NodeId },
}

/// A layout-resolved textarea caret destination attached to its key-down default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextareaVisualCaretTarget {
    expected_document_revision: u64,
    focus_offset: u32,
    preferred_x: f32,
    scroll_top_visual_line: u32,
}

impl TextareaVisualCaretTarget {
    /// Creates a caret destination that is valid only for the document revision it was measured.
    #[must_use]
    pub const fn new(expected_document_revision: u64, focus_offset: u32, preferred_x: f32) -> Self {
        Self {
            expected_document_revision,
            focus_offset,
            preferred_x,
            scroll_top_visual_line: 0,
        }
    }

    /// Creates a caret destination with the bounded textarea scroll window from current layout.
    #[must_use]
    pub const fn new_with_scroll_top(
        expected_document_revision: u64,
        focus_offset: u32,
        preferred_x: f32,
        scroll_top_visual_line: u32,
    ) -> Self {
        Self {
            expected_document_revision,
            focus_offset,
            preferred_x,
            scroll_top_visual_line,
        }
    }

    /// Returns the document revision used to resolve the visual row.
    #[must_use]
    pub const fn expected_document_revision(self) -> u64 {
        self.expected_document_revision
    }

    /// Returns the grapheme-safe UTF-8 focus offset on the adjacent visual row.
    #[must_use]
    pub const fn focus_offset(self) -> u32 {
        self.focus_offset
    }

    /// Returns the retained horizontal caret coordinate in CSS pixels.
    #[must_use]
    pub const fn preferred_x(self) -> f32 {
        self.preferred_x
    }

    /// Returns the first visual row to display after applying the caret destination.
    #[must_use]
    pub const fn scroll_top_visual_line(self) -> u32 {
        self.scroll_top_visual_line
    }
}

impl BrowserTaskEvent {
    pub(crate) const fn is_internal(self) -> bool {
        matches!(self, Self::Timer { .. })
    }

    /// Attaches a viewport-relative pointer position to a click event when it dispatches one.
    #[must_use]
    pub const fn with_pointer_position(self, client_position: Point) -> Self {
        match self {
            Self::Click { target } => Self::ClickWithPosition {
                target,
                client_position,
                caret_offset: None,
            },
            Self::ClickWithTextInputCaret { target, offset } => Self::ClickWithPosition {
                target,
                client_position,
                caret_offset: Some(offset),
            },
            Self::ClickAndDoubleClick {
                target,
                caret_offset,
            } => Self::ClickAndDoubleClickWithPosition {
                target,
                client_position,
                caret_offset,
            },
            event => event,
        }
    }

    /// Marks a click task as a qualifying primary-pointer double-click pair.
    #[must_use]
    pub const fn with_double_click(self) -> Self {
        match self {
            Self::Click { target } => Self::ClickAndDoubleClick {
                target,
                caret_offset: None,
            },
            Self::ClickWithTextInputCaret { target, offset } => Self::ClickAndDoubleClick {
                target,
                caret_offset: Some(offset),
            },
            Self::ClickWithPosition {
                target,
                client_position,
                caret_offset,
            } => Self::ClickAndDoubleClickWithPosition {
                target,
                client_position,
                caret_offset,
            },
            event => event,
        }
    }

    /// Returns a click's viewport-relative client coordinates, if carried by the task.
    #[must_use]
    pub const fn client_position(self) -> Option<Point> {
        match self {
            Self::ClickWithPosition {
                client_position, ..
            }
            | Self::ClickAndDoubleClickWithPosition {
                client_position, ..
            } => Some(client_position),
            _ => None,
        }
    }

    /// Returns the trusted-fixture click detail for events that dispatch a click.
    #[must_use]
    pub const fn click_detail(self) -> Option<ClickEventDetail> {
        match self {
            Self::Click { .. }
            | Self::ClickWithTextInputCaret { .. }
            | Self::ClickWithPosition { .. } => Some(ClickEventDetail::PrimaryPointerClick),
            Self::ClickAndDoubleClick { .. } | Self::ClickAndDoubleClickWithPosition { .. } => {
                Some(ClickEventDetail::PrimaryPointerDoubleClick)
            }
            Self::KeyboardActivate { .. } => Some(ClickEventDetail::KeyboardActivation),
            _ => None,
        }
    }
}

/// One input task tied to the page generation that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserTask {
    generation: NavigationGeneration,
    event: BrowserTaskEvent,
    dispatch_result_id: Option<u64>,
    textarea_visual_caret_target: Option<TextareaVisualCaretTarget>,
    suppress_select_key_default: bool,
    select_option_key_default: Option<NodeId>,
}

impl BrowserTask {
    /// Creates a typed input task for one navigation generation.
    #[must_use]
    pub const fn new(generation: NavigationGeneration, event: BrowserTaskEvent) -> Self {
        Self {
            generation,
            event,
            dispatch_result_id: None,
            textarea_visual_caret_target: None,
            suppress_select_key_default: false,
            select_option_key_default: None,
        }
    }

    pub(crate) const fn timer(generation: NavigationGeneration, timer: ScriptTimer) -> Self {
        Self {
            generation,
            event: BrowserTaskEvent::Timer { timer },
            dispatch_result_id: None,
            textarea_visual_caret_target: None,
            suppress_select_key_default: false,
            select_option_key_default: None,
        }
    }

    /// Requests a worker result for this task's host event dispatch.
    ///
    /// The identifier is copied into the eventual result and should be unique among outstanding
    /// requests in the navigation generation.
    #[must_use]
    pub const fn with_dispatch_result_id(mut self, id: u64) -> Self {
        self.dispatch_result_id = Some(id);
        self
    }

    /// Attaches a visual textarea destination for the matching vertical key default.
    #[must_use]
    pub const fn with_textarea_visual_caret_target(
        mut self,
        target: TextareaVisualCaretTarget,
    ) -> Self {
        self.textarea_visual_caret_target = Some(target);
        self
    }

    /// Suppresses the built-in select selectedness default for this key-down task.
    ///
    /// The key-down event is still dispatched to page listeners. This is for a host-owned
    /// select popup that keeps its active option out of the worker's ordinary key default.
    #[must_use]
    pub const fn with_suppressed_select_key_default(mut self) -> Self {
        self.suppress_select_key_default = true;
        self
    }

    /// Picks this enabled option after the task's uncanceled select key-down event.
    #[must_use]
    pub const fn with_select_option_key_default(mut self, option: NodeId) -> Self {
        self.select_option_key_default = Some(option);
        self
    }

    /// Returns the optional identifier for a requested host dispatch result.
    #[must_use]
    pub const fn dispatch_result_id(self) -> Option<u64> {
        self.dispatch_result_id
    }

    /// Returns the optional layout-resolved textarea caret destination.
    #[must_use]
    pub const fn textarea_visual_caret_target(self) -> Option<TextareaVisualCaretTarget> {
        self.textarea_visual_caret_target
    }

    /// Returns whether this key-down task skips the built-in select selectedness default.
    #[must_use]
    pub const fn suppresses_select_key_default(self) -> bool {
        self.suppress_select_key_default
    }

    /// Returns the option selected by this key-down task, when it has an explicit picker default.
    #[must_use]
    pub const fn select_option_key_default(self) -> Option<NodeId> {
        self.select_option_key_default
    }

    /// Returns the generation that owns this task.
    #[must_use]
    pub const fn generation(self) -> NavigationGeneration {
        self.generation
    }

    /// Returns the copied input event.
    #[must_use]
    pub const fn event(self) -> BrowserTaskEvent {
        self.event
    }
}

/// Observable result of attempting to enqueue one page task.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserTaskPushOutcome {
    Queued,
    CoalescedPointerMove,
    CoalescedTextInputSelection,
    CoalescedTextareaScroll,
    QueueFull,
    StaleGeneration,
    InvalidPointerPosition,
    EmptyTextInput,
    InvalidTextInputChunk,
    TextInputValueTooLarge,
    InvalidTextareaScroll,
}

/// Observable result of dequeuing one page task.
#[must_use]
// Tasks stay inline so the fixed-capacity queue never allocates while popping.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BrowserTaskPopOutcome {
    Task(BrowserTask),
    Empty,
    StaleGeneration { discarded_tasks: usize },
}

/// Allocation-free FIFO owned by one navigation generation.
#[derive(Debug)]
pub struct BrowserTaskQueue {
    generation: NavigationGeneration,
    head: usize,
    len: usize,
    retired: bool,
    entries: [Option<BrowserTask>; BROWSER_TASK_QUEUE_CAPACITY],
}

impl BrowserTaskQueue {
    /// Creates an empty queue that accepts tasks for `generation` only.
    #[must_use]
    pub const fn new(generation: NavigationGeneration) -> Self {
        Self {
            generation,
            head: 0,
            len: 0,
            retired: false,
            entries: [None; BROWSER_TASK_QUEUE_CAPACITY],
        }
    }

    /// Enqueues a task, coalescing adjacent tail pointer moves or selection updates without
    /// requested dispatch results.
    pub fn push(&mut self, task: BrowserTask) -> BrowserTaskPushOutcome {
        if self.retired || task.generation != self.generation {
            return BrowserTaskPushOutcome::StaleGeneration;
        }
        if matches!(task.event, BrowserTaskEvent::ClickWithPosition { client_position, .. } | BrowserTaskEvent::ClickAndDoubleClickWithPosition { client_position, .. } | BrowserTaskEvent::PointerMove { client_position, .. } if !client_position.x.is_finite() || !client_position.y.is_finite())
            || matches!(task.event, BrowserTaskEvent::PointerDown { client_position, .. } | BrowserTaskEvent::PointerUp { client_position, .. } if !client_position.x.is_finite() || !client_position.y.is_finite())
        {
            return BrowserTaskPushOutcome::InvalidPointerPosition;
        }
        if matches!(task.event, BrowserTaskEvent::TextInput { text, .. } | BrowserTaskEvent::PasteText { text, .. } | BrowserTaskEvent::SelectTypeahead { text, .. } if text.is_empty())
            || matches!(task.event, BrowserTaskEvent::SetTextInputValue { text, chunk_count, .. } if text.is_empty() && chunk_count != 1)
        {
            return BrowserTaskPushOutcome::EmptyTextInput;
        }
        if matches!(task.event, BrowserTaskEvent::TextInput { chunk_index, chunk_count, .. } | BrowserTaskEvent::PasteText { chunk_index, chunk_count, .. } | BrowserTaskEvent::SelectTypeahead { chunk_index, chunk_count, .. } | BrowserTaskEvent::SetTextInputValue { chunk_index, chunk_count, .. }
            if chunk_count == 0
                || usize::from(chunk_count) > MAX_TEXT_INPUT_COMMIT_CHUNKS
                || chunk_index >= chunk_count)
        {
            return BrowserTaskPushOutcome::InvalidTextInputChunk;
        }
        if matches!(task.event, BrowserTaskEvent::TextareaScroll { delta_visual_lines, .. } if !delta_visual_lines.is_finite())
        {
            return BrowserTaskPushOutcome::InvalidTextareaScroll;
        }

        if self.len > 0 {
            let tail = (self.head + self.len - 1) % BROWSER_TASK_QUEUE_CAPACITY;
            if let Some(previous) = self.entries[tail] {
                if previous.dispatch_result_id().is_none() && task.dispatch_result_id().is_none() {
                    match (previous.event, task.event) {
                        (
                            BrowserTaskEvent::PointerMove { .. },
                            BrowserTaskEvent::PointerMove { .. },
                        ) => {
                            self.entries[tail] = Some(task);
                            return BrowserTaskPushOutcome::CoalescedPointerMove;
                        }
                        (
                            BrowserTaskEvent::SetTextInputSelection {
                                target: previous_target,
                                anchor: previous_anchor,
                                ..
                            },
                            BrowserTaskEvent::SetTextInputSelection { target, anchor, .. },
                        ) if previous_target == target && previous_anchor == anchor => {
                            self.entries[tail] = Some(task);
                            return BrowserTaskPushOutcome::CoalescedTextInputSelection;
                        }
                        (
                            BrowserTaskEvent::TextareaScroll {
                                target: previous_target,
                                delta_visual_lines: previous_delta,
                                maximum_top_visual_line: previous_maximum,
                            },
                            BrowserTaskEvent::TextareaScroll {
                                target,
                                delta_visual_lines,
                                maximum_top_visual_line,
                            },
                        ) if previous_target == target
                            && previous_maximum == maximum_top_visual_line =>
                        {
                            let combined_delta = previous_delta + delta_visual_lines;
                            if combined_delta.is_finite() {
                                self.entries[tail] = Some(BrowserTask::new(
                                    task.generation,
                                    BrowserTaskEvent::TextareaScroll {
                                        target,
                                        delta_visual_lines: combined_delta,
                                        maximum_top_visual_line,
                                    },
                                ));
                                return BrowserTaskPushOutcome::CoalescedTextareaScroll;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        if self.len == BROWSER_TASK_QUEUE_CAPACITY {
            return BrowserTaskPushOutcome::QueueFull;
        }
        let tail = (self.head + self.len) % BROWSER_TASK_QUEUE_CAPACITY;
        self.entries[tail] = Some(task);
        self.len += 1;
        BrowserTaskPushOutcome::Queued
    }

    /// Atomically appends the UTF-8 chunks for one complete text-control value replacement.
    ///
    /// The value is rejected whole when it exceeds the existing bounded text-commit budget or
    /// when the queue cannot retain every chunk.
    pub fn push_text_input_value(
        &mut self,
        target: NodeId,
        value: &str,
        commit_id: u64,
    ) -> BrowserTaskPushOutcome {
        if self.retired {
            return BrowserTaskPushOutcome::StaleGeneration;
        }
        if value.len() > MAX_TEXT_INPUT_COMMIT_BYTES {
            return BrowserTaskPushOutcome::TextInputValueTooLarge;
        }

        let mut chunk_count = 0usize;
        let mut start = 0usize;
        if value.is_empty() {
            chunk_count = 1;
        } else {
            while start < value.len() {
                start = next_text_chunk_end(value, start);
                chunk_count += 1;
            }
        }
        if chunk_count > MAX_TEXT_INPUT_COMMIT_CHUNKS {
            return BrowserTaskPushOutcome::TextInputValueTooLarge;
        }
        if self.len + chunk_count > BROWSER_TASK_QUEUE_CAPACITY {
            return BrowserTaskPushOutcome::QueueFull;
        }

        let chunk_count =
            u8::try_from(chunk_count).expect("the bounded text commit chunk count fits in u8");
        let mut start = 0usize;
        for chunk_index in 0..chunk_count {
            let end = if value.is_empty() {
                0
            } else {
                next_text_chunk_end(value, start)
            };
            let text = InlineUtf8::try_from_str(&value[start..end])
                .expect("each UTF-8 text chunk fits the inline task payload");
            let task = BrowserTask::new(
                self.generation,
                BrowserTaskEvent::SetTextInputValue {
                    target,
                    text,
                    commit_id,
                    chunk_index,
                    chunk_count,
                },
            );
            let outcome = self.push(task);
            debug_assert_eq!(outcome, BrowserTaskPushOutcome::Queued);
            start = end;
        }
        BrowserTaskPushOutcome::Queued
    }

    /// Pops one task for the current page, retiring and clearing stale queues.
    pub fn pop(&mut self, current_generation: NavigationGeneration) -> BrowserTaskPopOutcome {
        if self.retired || current_generation != self.generation {
            let discarded_tasks = self.retire();
            return BrowserTaskPopOutcome::StaleGeneration { discarded_tasks };
        }
        if self.len == 0 {
            return BrowserTaskPopOutcome::Empty;
        }

        let task = self.entries[self.head]
            .take()
            .expect("every occupied queue slot contains a task");
        self.head = (self.head + 1) % BROWSER_TASK_QUEUE_CAPACITY;
        self.len -= 1;
        BrowserTaskPopOutcome::Task(task)
    }

    /// Returns the oldest retained task without removing it.
    #[must_use]
    pub fn front(&self) -> Option<BrowserTask> {
        if self.len == 0 {
            None
        } else {
            self.entries[self.head]
        }
    }

    /// Clears pending work and permanently prevents this queue from accepting tasks.
    pub fn retire(&mut self) -> usize {
        let discarded_tasks = self.len;
        self.entries.fill(None);
        self.head = 0;
        self.len = 0;
        self.retired = true;
        discarded_tasks
    }

    /// Returns the number of retained tasks.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns whether the queue has no retained tasks.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the fixed queue capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        BROWSER_TASK_QUEUE_CAPACITY
    }
}

fn next_text_chunk_end(value: &str, start: usize) -> usize {
    let mut end = start
        .saturating_add(INLINE_TEXT_INPUT_CAPACITY_BYTES)
        .min(value.len());
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use acro_foundation::{INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, NodeId};
    use acro_geometry::Point;
    use acro_script::{ClickEventDetail, ScriptKey};

    use crate::{NavigationController, NavigationGeneration};

    use super::{
        BROWSER_TASK_QUEUE_CAPACITY, BrowserKey, BrowserTask, BrowserTaskEvent,
        BrowserTaskPopOutcome, BrowserTaskPushOutcome, BrowserTaskQueue, KeyboardActivationKey,
    };

    fn generation() -> NavigationGeneration {
        NavigationController::new("fixture://local/one.html").current_generation()
    }

    fn pointer_move(
        generation: NavigationGeneration,
        target: usize,
        client_position: Point,
        primary_button_pressed: bool,
    ) -> BrowserTask {
        BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerMove {
                target: NodeId::from_index(target).expect("small test node ID fits"),
                client_position,
                primary_button_pressed,
            },
        )
    }

    #[test]
    fn browser_keys_map_to_the_finite_script_key_set() {
        assert_eq!(BrowserKey::Tab.script_key(), ScriptKey::Tab);
        assert_eq!(BrowserKey::Enter.script_key(), ScriptKey::Enter);
        assert_eq!(BrowserKey::Backspace.script_key(), ScriptKey::Backspace);
        assert_eq!(BrowserKey::Delete.script_key(), ScriptKey::Delete);
        assert_eq!(BrowserKey::Space.script_key(), ScriptKey::Space);
        assert_eq!(BrowserKey::Escape.script_key(), ScriptKey::Escape);
        assert_eq!(BrowserKey::SelectAll.script_key(), ScriptKey::A);
        assert_eq!(BrowserKey::ArrowLeft.script_key(), ScriptKey::ArrowLeft);
        assert_eq!(BrowserKey::ArrowRight.script_key(), ScriptKey::ArrowRight);
        assert_eq!(BrowserKey::ArrowUp.script_key(), ScriptKey::ArrowUp);
        assert_eq!(BrowserKey::ArrowDown.script_key(), ScriptKey::ArrowDown);
        assert_eq!(BrowserKey::Home.script_key(), ScriptKey::Home);
        assert_eq!(BrowserKey::End.script_key(), ScriptKey::End);
        assert_eq!(BrowserKey::PageUp.script_key(), ScriptKey::PageUp);
        assert_eq!(BrowserKey::PageDown.script_key(), ScriptKey::PageDown);
        assert_eq!(BrowserKey::Other.script_key(), ScriptKey::Unidentified);
    }

    #[test]
    fn accessibility_text_value_chunks_preserve_utf8_and_replace_empty_values() {
        let generation = generation();
        let target = NodeId::from_index(7).unwrap();
        let value = "a界🦀".repeat(100);
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(
            queue.push_text_input_value(target, &value, 41),
            BrowserTaskPushOutcome::Queued
        );
        let chunk_count = queue.len();
        assert!(chunk_count > 1);
        let mut reconstructed = String::new();
        for expected_index in 0..chunk_count {
            let BrowserTaskPopOutcome::Task(task) = queue.pop(generation) else {
                panic!("all accessibility replacement chunks are queued");
            };
            let BrowserTaskEvent::SetTextInputValue {
                target: actual_target,
                text,
                commit_id,
                chunk_index,
                chunk_count: actual_count,
            } = task.event()
            else {
                panic!("the accessibility batch contains only replacement chunks");
            };
            assert_eq!(actual_target, target);
            assert_eq!(commit_id, 41);
            assert_eq!(usize::from(chunk_index), expected_index);
            assert_eq!(usize::from(actual_count), chunk_count);
            assert!(text.as_str().len() <= INLINE_TEXT_INPUT_CAPACITY_BYTES);
            reconstructed.push_str(text.as_str());
        }
        assert_eq!(reconstructed, value);

        assert_eq!(
            queue.push_text_input_value(target, "", 42),
            BrowserTaskPushOutcome::Queued
        );
        let BrowserTaskPopOutcome::Task(empty_task) = queue.pop(generation) else {
            panic!("an empty replacement is represented by one task");
        };
        assert!(matches!(
            empty_task.event(),
            BrowserTaskEvent::SetTextInputValue {
                text,
                chunk_index: 0,
                chunk_count: 1,
                ..
            } if text.is_empty()
        ));
    }

    #[test]
    fn accessibility_text_value_batch_rejects_oversize_and_saturation_atomically() {
        let generation = generation();
        let target = NodeId::from_index(7).unwrap();
        let mut oversized_queue = BrowserTaskQueue::new(generation);
        assert_eq!(
            oversized_queue.push_text_input_value(target, &"x".repeat(8_001), 1),
            BrowserTaskPushOutcome::TextInputValueTooLarge
        );
        assert_eq!(oversized_queue.len(), 0);

        let mut saturated_queue = BrowserTaskQueue::new(generation);
        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 2 {
            assert_eq!(
                saturated_queue.push(click(generation, index)),
                BrowserTaskPushOutcome::Queued
            );
        }
        assert_eq!(
            saturated_queue.push_text_input_value(target, &"x".repeat(257), 2),
            BrowserTaskPushOutcome::QueueFull
        );
        assert_eq!(saturated_queue.len(), BROWSER_TASK_QUEUE_CAPACITY - 2);
    }

    #[test]
    fn text_input_caret_task_preserves_target_and_byte_offset() {
        let generation = generation();
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputCaret {
                target: NodeId::from_index(7).unwrap(),
                offset: 4096,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
    }

    #[test]
    fn adjacent_text_input_selection_updates_coalesce_only_for_same_anchor() {
        let generation = generation();
        let target = NodeId::from_index(7).unwrap();
        let first = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target,
                anchor: 2,
                focus: 4,
            },
        );
        let latest = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target,
                anchor: 2,
                focus: 9,
            },
        );
        let changed_anchor = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target,
                anchor: 4,
                focus: 9,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(first), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(latest),
            BrowserTaskPushOutcome::CoalescedTextInputSelection
        );
        assert_eq!(queue.push(changed_anchor), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(click(generation, 1)),
            BrowserTaskPushOutcome::Queued
        );
        assert_eq!(
            queue.push(latest),
            BrowserTaskPushOutcome::Queued,
            "a non-selection task keeps its place in the queue"
        );

        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(latest));
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(changed_anchor)
        );
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(click(generation, 1))
        );
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(latest));
    }

    #[test]
    fn adjacent_textarea_scroll_deltas_coalesce_only_for_same_target_and_limit() {
        let generation = generation();
        let target = NodeId::from_index(7).unwrap();
        let first = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: 0.25,
                maximum_top_visual_line: 3,
            },
        );
        let second = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: 0.5,
                maximum_top_visual_line: 3,
            },
        );
        let different_limit = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextareaScroll {
                target,
                delta_visual_lines: 0.5,
                maximum_top_visual_line: 4,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(first), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(second),
            BrowserTaskPushOutcome::CoalescedTextareaScroll
        );
        assert_eq!(queue.push(different_limit), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(BrowserTask::new(
                generation,
                BrowserTaskEvent::TextareaScroll {
                    target,
                    delta_visual_lines: 0.75,
                    maximum_top_visual_line: 3,
                },
            ))
        );
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(different_limit)
        );
    }

    #[test]
    fn textarea_scroll_queue_rejects_non_finite_deltas() {
        let generation = generation();
        let target = NodeId::from_index(7).unwrap();
        let mut queue = BrowserTaskQueue::new(generation);

        for delta_visual_lines in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                queue.push(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::TextareaScroll {
                        target,
                        delta_visual_lines,
                        maximum_top_visual_line: 3,
                    },
                )),
                BrowserTaskPushOutcome::InvalidTextareaScroll
            );
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn front_inspects_the_oldest_task_without_changing_queue_order() {
        let generation = generation();
        let first = click(generation, 1);
        let second = click(generation, 2);
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.front(), None);
        assert_eq!(queue.push(first), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(second), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.front(), Some(first));
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(first));
        assert_eq!(queue.front(), Some(second));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(second));
        assert_eq!(queue.front(), None);
    }

    #[test]
    fn full_queue_accepts_a_tail_text_input_selection_update_by_coalescing() {
        let generation = generation();
        let mut queue = BrowserTaskQueue::new(generation);
        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.push(click(generation, index)),
                BrowserTaskPushOutcome::Queued
            );
        }
        let target = NodeId::from_index(80).unwrap();
        let first = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target,
                anchor: 3,
                focus: 4,
            },
        );
        let latest = BrowserTask::new(
            generation,
            BrowserTaskEvent::SetTextInputSelection {
                target,
                anchor: 3,
                focus: 8,
            },
        );
        assert_eq!(queue.push(first), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(latest),
            BrowserTaskPushOutcome::CoalescedTextInputSelection
        );

        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(click(generation, index))
            );
        }
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(latest));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Empty);
    }

    #[test]
    fn input_pointer_click_and_caret_share_one_queue_slot() {
        let generation = generation();
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::ClickWithTextInputCaret {
                target: NodeId::from_index(7).unwrap(),
                offset: 4,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        for _ in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.push(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::Click {
                        target: NodeId::from_index(6).unwrap(),
                    },
                )),
                BrowserTaskPushOutcome::Queued
            );
        }
        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(BrowserTask::new(
                generation,
                BrowserTaskEvent::Click {
                    target: NodeId::from_index(8).unwrap(),
                },
            )),
            BrowserTaskPushOutcome::QueueFull
        );
        for _ in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::Click {
                        target: NodeId::from_index(6).unwrap(),
                    },
                ))
            );
        }
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
    }

    #[test]
    fn paired_double_click_uses_one_fixed_queue_slot() {
        let generation = generation();
        let target = NodeId::from_index(9).unwrap();
        let mut queue = BrowserTaskQueue::new(generation);
        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.push(click(generation, index)),
                BrowserTaskPushOutcome::Queued
            );
        }
        let paired = BrowserTask::new(
            generation,
            BrowserTaskEvent::ClickAndDoubleClick {
                target,
                caret_offset: None,
            },
        );
        assert_eq!(queue.push(paired), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(click(generation, 99)),
            BrowserTaskPushOutcome::QueueFull
        );
        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(click(generation, index))
            );
        }
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(paired));
    }

    #[test]
    fn positioned_clicks_preserve_client_coordinates_and_click_counts() {
        let generation = generation();
        let target = NodeId::from_index(9).expect("test node ID fits");
        let position = Point::new(12.5, 4.25);
        let click = BrowserTask::new(
            generation,
            BrowserTaskEvent::Click { target }.with_pointer_position(position),
        );
        let double_click = BrowserTask::new(
            generation,
            BrowserTaskEvent::Click { target }
                .with_pointer_position(position)
                .with_double_click(),
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(click.event().client_position(), Some(position));
        assert_eq!(
            click.event().click_detail(),
            Some(ClickEventDetail::PrimaryPointerClick)
        );
        assert_eq!(double_click.event().client_position(), Some(position));
        assert_eq!(
            double_click.event().click_detail(),
            Some(ClickEventDetail::PrimaryPointerDoubleClick)
        );
        assert_eq!(queue.push(click), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(click));
        assert_eq!(queue.push(double_click), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(double_click)
        );
    }

    #[test]
    fn keydown_queue_record_preserves_focus_target_key_and_shift() {
        let generation = generation();
        let target = NodeId::from_index(3).expect("test node ID fits");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target,
                key: BrowserKey::Space,
                shift: true,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
    }

    #[test]
    fn owner_focus_transition_queue_record_preserves_targets_and_revision() {
        let generation = generation();
        let previous = NodeId::from_index(3).expect("test node ID fits");
        let next = NodeId::from_index(4).expect("test node ID fits");
        let moved = BrowserTask::new(
            generation,
            BrowserTaskEvent::FocusTransition {
                previous_target: Some(previous),
                next_target: Some(next),
                focus_visible: true,
                owner_focus_revision: 29,
            },
        );
        let exited = BrowserTask::new(
            generation,
            BrowserTaskEvent::FocusTransition {
                previous_target: Some(next),
                next_target: None,
                focus_visible: false,
                owner_focus_revision: 30,
            },
        );
        let entered = BrowserTask::new(
            generation,
            BrowserTaskEvent::FocusTransition {
                previous_target: None,
                next_target: Some(previous),
                focus_visible: true,
                owner_focus_revision: 31,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(moved), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(exited), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(entered), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(moved));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(exited));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(entered));
    }

    #[test]
    fn queue_preserves_dispatch_result_correlation_id() {
        let generation = generation();
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyDown {
                target: NodeId::from_index(3).expect("test node ID fits"),
                key: BrowserKey::Enter,
                shift: false,
            },
        )
        .with_dispatch_result_id(42);
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(task.dispatch_result_id(), Some(42));
        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
    }

    #[test]
    fn dispatch_result_tasks_are_not_removed_by_input_coalescing() {
        let generation = generation();
        let first =
            pointer_move(generation, 1, Point::new(1.0, 2.0), false).with_dispatch_result_id(10);
        let middle = pointer_move(generation, 2, Point::new(3.0, 4.0), true);
        let last =
            pointer_move(generation, 3, Point::new(5.0, 6.0), false).with_dispatch_result_id(11);
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(first), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(middle), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(last), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(first));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(middle));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(last));
    }

    #[test]
    fn keyup_queue_record_preserves_focus_target_key_and_shift() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("test node ID fits");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyUp {
                target,
                key: BrowserKey::Enter,
                shift: true,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
    }

    #[test]
    fn keyboard_activation_queue_record_preserves_target_and_activation_key() {
        let generation = generation();
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::KeyboardActivate {
                target: NodeId::from_index(5).expect("small index fits"),
                key: KeyboardActivationKey::Space,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
    }

    #[test]
    fn text_input_queue_record_preserves_target_and_complete_utf8_commit() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("small index fits");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("東京")
            .expect("text fits its fixed task payload");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::TextInput {
                target,
                text,
                commit_id: 7,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
        assert!(matches!(
            task.event(),
            BrowserTaskEvent::TextInput {
                target: actual,
                text: actual_text,
                commit_id,
                chunk_index,
                chunk_count,
            } if actual == target
                && actual_text.as_str() == "東京"
                && commit_id == 7
                && chunk_index == 0
                && chunk_count == 1
        ));
    }

    #[test]
    fn text_input_queue_rejects_empty_commits_without_retaining_them() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("small index fits");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("")
            .expect("empty text fits its fixed task payload");
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(
            queue.push(BrowserTask::new(
                generation,
                BrowserTaskEvent::TextInput {
                    target,
                    text,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            )),
            BrowserTaskPushOutcome::EmptyTextInput
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn text_input_queue_rejects_invalid_chunk_sequences() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("small index fits");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
            .expect("text fits its fixed task payload");
        let mut queue = BrowserTaskQueue::new(generation);

        for (chunk_index, chunk_count) in [(0, 0), (1, 1), (0, 65)] {
            assert_eq!(
                queue.push(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::TextInput {
                        target,
                        text,
                        commit_id: 1,
                        chunk_index,
                        chunk_count,
                    },
                )),
                BrowserTaskPushOutcome::InvalidTextInputChunk
            );
        }
        let empty = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("")
            .expect("empty paste payload fits its fixed task payload");
        assert_eq!(
            queue.push(BrowserTask::new(
                generation,
                BrowserTaskEvent::PasteText {
                    target,
                    text: empty,
                    commit_id: 11,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            )),
            BrowserTaskPushOutcome::EmptyTextInput
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn paste_text_queue_preserves_payload_and_rejects_invalid_chunks() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("small index fits");
        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("paste")
            .expect("text fits its fixed task payload");
        let task = BrowserTask::new(
            generation,
            BrowserTaskEvent::PasteText {
                target,
                text,
                commit_id: 9,
                chunk_index: 0,
                chunk_count: 1,
            },
        );
        let mut queue = BrowserTaskQueue::new(generation);
        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
        assert!(matches!(
            task.event(),
            BrowserTaskEvent::PasteText {
                target: actual_target,
                text: actual_text,
                commit_id: 9,
                chunk_index: 0,
                chunk_count: 1,
            } if actual_target == target && actual_text.as_str() == "paste"
        ));

        for (chunk_index, chunk_count) in [(0, 0), (1, 1), (0, 65)] {
            assert_eq!(
                queue.push(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::PasteText {
                        target,
                        text,
                        commit_id: 10,
                        chunk_index,
                        chunk_count,
                    },
                )),
                BrowserTaskPushOutcome::InvalidTextInputChunk
            );
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn paste_event_without_text_uses_one_bounded_targeted_task() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("small index fits");
        let task = BrowserTask::new(generation, BrowserTaskEvent::Paste { target });
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(task), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(task));
        assert!(matches!(
            task.event(),
            BrowserTaskEvent::Paste { target: actual } if actual == target
        ));
    }

    #[test]
    fn select_typeahead_queue_rejects_empty_and_invalid_chunks() {
        let generation = generation();
        let target = NodeId::from_index(4).expect("small index fits");
        let mut queue = BrowserTaskQueue::new(generation);
        let empty = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("")
            .expect("empty text fits its fixed task payload");
        assert_eq!(
            queue.push(BrowserTask::new(
                generation,
                BrowserTaskEvent::SelectTypeahead {
                    target,
                    text: empty,
                    commit_id: 1,
                    chunk_index: 0,
                    chunk_count: 1,
                },
            )),
            BrowserTaskPushOutcome::EmptyTextInput
        );

        let text = InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("x")
            .expect("text fits its fixed task payload");
        for (chunk_index, chunk_count) in [(0, 0), (1, 1), (0, 65)] {
            assert_eq!(
                queue.push(BrowserTask::new(
                    generation,
                    BrowserTaskEvent::SelectTypeahead {
                        target,
                        text,
                        commit_id: 1,
                        chunk_index,
                        chunk_count,
                    },
                )),
                BrowserTaskPushOutcome::InvalidTextInputChunk
            );
        }
        assert!(queue.is_empty());
    }

    fn click(generation: NavigationGeneration, index: usize) -> BrowserTask {
        BrowserTask::new(
            generation,
            BrowserTaskEvent::Click {
                target: NodeId::from_index(index).expect("test node ID fits"),
            },
        )
    }

    #[test]
    fn adjacent_pointer_moves_coalesce_without_reordering_other_tasks() {
        let generation = generation();
        let mut queue = BrowserTaskQueue::new(generation);
        let first_move = pointer_move(generation, 1, Point::new(1.0, 2.0), false);
        let latest_move = pointer_move(generation, 2, Point::new(3.0, 4.0), true);
        let click = click(generation, 1);

        assert_eq!(queue.push(first_move), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(latest_move),
            BrowserTaskPushOutcome::CoalescedPointerMove
        );
        assert_eq!(queue.push(click), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(latest_move), BrowserTaskPushOutcome::Queued);

        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(latest_move)
        );
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(click));
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::Task(latest_move)
        );
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Empty);
    }

    #[test]
    fn queue_capacity_is_fixed_and_full_outcome_is_observable() {
        let generation = generation();
        let mut queue = BrowserTaskQueue::new(generation);
        assert_eq!(queue.capacity(), BROWSER_TASK_QUEUE_CAPACITY);

        for index in 0..BROWSER_TASK_QUEUE_CAPACITY {
            assert_eq!(
                queue.push(click(generation, index)),
                BrowserTaskPushOutcome::Queued
            );
        }
        assert_eq!(queue.len(), BROWSER_TASK_QUEUE_CAPACITY);
        assert_eq!(
            queue.push(click(generation, BROWSER_TASK_QUEUE_CAPACITY)),
            BrowserTaskPushOutcome::QueueFull
        );

        let half = BROWSER_TASK_QUEUE_CAPACITY / 2;
        for index in 0..half {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(click(generation, index))
            );
        }
        for index in BROWSER_TASK_QUEUE_CAPACITY..BROWSER_TASK_QUEUE_CAPACITY + half {
            assert_eq!(
                queue.push(click(generation, index)),
                BrowserTaskPushOutcome::Queued
            );
        }
        for index in half..BROWSER_TASK_QUEUE_CAPACITY {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(click(generation, index))
            );
        }
        for index in BROWSER_TASK_QUEUE_CAPACITY..BROWSER_TASK_QUEUE_CAPACITY + half {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(click(generation, index))
            );
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn stale_generations_cannot_enqueue_or_deliver_queued_tasks() {
        let mut navigation = NavigationController::new("fixture://local/one.html");
        let old_generation = navigation.current_generation();
        let mut queue = BrowserTaskQueue::new(old_generation);
        let old_task = click(old_generation, 1);
        assert_eq!(queue.push(old_task), BrowserTaskPushOutcome::Queued);

        let current_generation = navigation.navigate("fixture://local/two.html");
        assert_eq!(
            queue.pop(current_generation),
            BrowserTaskPopOutcome::StaleGeneration { discarded_tasks: 1 }
        );
        assert_eq!(queue.len(), 0);
        assert_eq!(
            queue.push(old_task),
            BrowserTaskPushOutcome::StaleGeneration
        );
        assert_eq!(
            queue.pop(old_generation),
            BrowserTaskPopOutcome::StaleGeneration { discarded_tasks: 0 }
        );

        let mut current_queue = BrowserTaskQueue::new(current_generation);
        assert_eq!(
            current_queue.push(old_task),
            BrowserTaskPushOutcome::StaleGeneration
        );
        assert_eq!(
            current_queue.push(BrowserTask::new(
                current_generation,
                BrowserTaskEvent::KeyDown {
                    target: NodeId::from_index(2).expect("test node ID fits"),
                    key: BrowserKey::Enter,
                    shift: false,
                },
            )),
            BrowserTaskPushOutcome::Queued
        );
    }

    #[test]
    fn full_queue_still_accepts_a_tail_pointer_move_coalescing_update() {
        let generation = generation();
        let mut queue = BrowserTaskQueue::new(generation);
        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.push(click(generation, index)),
                BrowserTaskPushOutcome::Queued
            );
        }
        let original = pointer_move(generation, 1, Point::new(5.0, 6.0), false);
        let latest = pointer_move(generation, 2, Point::new(7.0, 8.0), true);
        assert_eq!(queue.push(original), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(latest),
            BrowserTaskPushOutcome::CoalescedPointerMove
        );
        assert_eq!(queue.len(), BROWSER_TASK_QUEUE_CAPACITY);
        for index in 0..BROWSER_TASK_QUEUE_CAPACITY - 1 {
            assert_eq!(
                queue.pop(generation),
                BrowserTaskPopOutcome::Task(click(generation, index))
            );
        }
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(latest));
    }

    #[test]
    fn non_finite_pointer_positions_are_rejected_without_occupying_slots() {
        let generation = generation();
        let mut queue = BrowserTaskQueue::new(generation);
        assert_eq!(
            queue.push(BrowserTask::new(
                generation,
                BrowserTaskEvent::PointerMove {
                    target: NodeId::from_index(1).unwrap(),
                    client_position: Point::new(f32::NAN, 0.0),
                    primary_button_pressed: false,
                },
            )),
            BrowserTaskPushOutcome::InvalidPointerPosition
        );
        for event in [
            BrowserTaskEvent::PointerDown {
                target: NodeId::from_index(1).unwrap(),
                client_position: Point::new(1.0, f32::INFINITY),
            },
            BrowserTaskEvent::PointerUp {
                target: NodeId::from_index(1).unwrap(),
                client_position: Point::new(f32::NAN, 2.0),
            },
        ] {
            assert_eq!(
                queue.push(BrowserTask::new(generation, event)),
                BrowserTaskPushOutcome::InvalidPointerPosition
            );
        }
        assert_eq!(
            queue.push(BrowserTask::new(
                generation,
                BrowserTaskEvent::Click {
                    target: NodeId::from_index(1).unwrap()
                }
                .with_pointer_position(Point::new(f32::NAN, 0.0)),
            )),
            BrowserTaskPushOutcome::InvalidPointerPosition
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn pointer_events_keep_fifo_slots_and_reject_stale_generations() {
        let generation = generation();
        let stale_generation =
            NavigationController::new("fixture://worker/stale").current_generation();
        let target = NodeId::from_index(7).unwrap();
        let down = BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerDown {
                target,
                client_position: Point::new(12.5, 4.25),
            },
        );
        let up = BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerUp {
                target,
                client_position: Point::new(15.0, 9.0),
            },
        );
        let click = BrowserTask::new(generation, BrowserTaskEvent::Click { target });
        let mut queue = BrowserTaskQueue::new(generation);

        assert_eq!(queue.push(down), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(up), BrowserTaskPushOutcome::Queued);
        assert_eq!(queue.push(click), BrowserTaskPushOutcome::Queued);
        assert_eq!(
            queue.push(BrowserTask::new(stale_generation, down.event())),
            BrowserTaskPushOutcome::StaleGeneration
        );
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(down));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(up));
        assert_eq!(queue.pop(generation), BrowserTaskPopOutcome::Task(click));
    }

    #[test]
    fn retiring_a_queue_discards_pending_tasks_and_rejects_future_work() {
        let generation = generation();
        let mut queue = BrowserTaskQueue::new(generation);
        let pending = click(generation, 1);
        assert_eq!(queue.push(pending), BrowserTaskPushOutcome::Queued);

        assert_eq!(queue.retire(), 1);
        assert!(queue.is_empty());
        assert_eq!(queue.push(pending), BrowserTaskPushOutcome::StaleGeneration);
        assert_eq!(
            queue.pop(generation),
            BrowserTaskPopOutcome::StaleGeneration { discarded_tasks: 0 }
        );
    }
}
