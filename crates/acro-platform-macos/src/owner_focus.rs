use std::collections::VecDeque;

use acro_browser::{BrowserTask, PAGE_WORKER_DISPATCH_RESULT_CAPACITY};
use acro_platform::PlatformEvent;

/// Maximum owner-focus transitions retained by the macOS adapter.
///
/// One staged transition may await a result slot in addition to all transitions that have
/// already reserved one. Input events are held until the staged transition completes.
pub const OWNER_FOCUS_TRANSITION_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY + 1;

/// Additional deferred-event capacity for focus and input changes after the normal queue fills.
pub const DEFERRED_FOCUS_EVENT_RESERVE_CAPACITY: usize = 3;

/// Maximum deferred native input events retained by the macOS adapter.
///
/// Resizes use the normal page-worker capacity. Other events may use the three reserved slots so
/// focus and pressed-state changes can follow a saturated resize backlog.
pub const DEFERRED_FOCUS_EVENT_CAPACITY: usize =
    PAGE_WORKER_DISPATCH_RESULT_CAPACITY + DEFERRED_FOCUS_EVENT_RESERVE_CAPACITY;

/// Retains owner-focus transitions until their matching page-worker result arrives.
#[derive(Debug)]
pub struct OwnerFocusQueue {
    transitions: VecDeque<BrowserTask>,
    active_result_id: Option<u64>,
    submission_failed: bool,
    deferred_events: VecDeque<PlatformEvent>,
}

impl Default for OwnerFocusQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl OwnerFocusQueue {
    #[must_use]
    pub fn new() -> Self {
        Self {
            transitions: VecDeque::with_capacity(OWNER_FOCUS_TRANSITION_CAPACITY),
            active_result_id: None,
            submission_failed: false,
            deferred_events: VecDeque::with_capacity(DEFERRED_FOCUS_EVENT_CAPACITY),
        }
    }

    /// Appends a transition without replacing an earlier accepted transition.
    pub fn push_transition(&mut self, task: BrowserTask) -> bool {
        if self.submission_failed || self.transitions.len() == OWNER_FOCUS_TRANSITION_CAPACITY {
            return false;
        }
        self.transitions.push_back(task);
        true
    }

    /// Returns the oldest transition that has not been submitted for a result.
    #[must_use]
    pub fn next_transition(&self) -> Option<BrowserTask> {
        if self.active_result_id.is_some() || self.submission_failed {
            None
        } else {
            self.transitions.front().copied()
        }
    }

    /// Updates the oldest unsent transition after assigning its result identifier.
    pub fn replace_next_transition(&mut self, task: BrowserTask) -> bool {
        if self.active_result_id.is_some() || self.submission_failed {
            return false;
        }
        let Some(front) = self.transitions.front_mut() else {
            return false;
        };
        *front = task;
        true
    }

    /// Counts queued transitions that already reserve a page-worker result slot.
    #[must_use]
    pub fn assigned_transition_count(&self) -> usize {
        self.transitions
            .iter()
            .filter(|task| task.dispatch_result_id().is_some())
            .count()
    }

    /// Marks the oldest transition as submitted, retaining it until the matching result arrives.
    pub fn mark_submitted(&mut self, dispatch_result_id: u64) -> bool {
        if self.active_result_id.is_some()
            || self.submission_failed
            || self
                .transitions
                .front()
                .and_then(|task| task.dispatch_result_id())
                != Some(dispatch_result_id)
        {
            return false;
        }
        self.active_result_id = Some(dispatch_result_id);
        true
    }

    /// Retains an unsubmitted transition and prevents it from being sent again after a terminal
    /// admission failure.
    pub fn mark_submission_failed(&mut self, dispatch_result_id: u64) -> bool {
        if self.active_result_id.is_some()
            || self.submission_failed
            || self
                .transitions
                .front()
                .and_then(|task| task.dispatch_result_id())
                != Some(dispatch_result_id)
        {
            return false;
        }
        self.submission_failed = true;
        true
    }

    /// Completes exactly the active transition; duplicate or stale results leave it untouched.
    pub fn complete(&mut self, dispatch_result_id: u64) -> bool {
        if self.active_result_id != Some(dispatch_result_id)
            || self
                .transitions
                .front()
                .and_then(|task| task.dispatch_result_id())
                != Some(dispatch_result_id)
        {
            return false;
        }
        self.transitions.pop_front();
        self.active_result_id = None;
        true
    }

    /// Removes the oldest transition when its document generation is obsolete.
    pub fn discard_next_transition(&mut self) -> Option<BrowserTask> {
        if self.active_result_id.is_some() {
            return None;
        }
        self.transitions.pop_front()
    }

    #[must_use]
    pub fn has_pending_transition(&self) -> bool {
        !self.transitions.is_empty()
    }

    #[must_use]
    pub fn is_waiting_for_result(&self) -> bool {
        self.active_result_id.is_some()
    }

    #[must_use]
    #[cfg(test)]
    fn transition_count(&self) -> usize {
        self.transitions.len()
    }

    /// Defers one platform event while a transition or related default is in flight.
    ///
    /// `false` means the hard queue bound was reached; the adapter must stop instead of continuing
    /// with an unprocessed focus or input change.
    pub fn defer_event(&mut self, event: PlatformEvent) -> bool {
        if self.submission_failed {
            return false;
        }
        let event_capacity = if can_use_reserved_capacity(event) {
            DEFERRED_FOCUS_EVENT_CAPACITY
        } else {
            PAGE_WORKER_DISPATCH_RESULT_CAPACITY
        };
        if self.deferred_events.len() >= event_capacity {
            return false;
        }
        self.deferred_events.push_back(event);
        true
    }

    #[must_use]
    pub fn deferred_events(&self) -> &VecDeque<PlatformEvent> {
        &self.deferred_events
    }

    pub fn pop_deferred_event(&mut self) -> Option<PlatformEvent> {
        self.deferred_events.pop_front()
    }

    /// Clears transitions, their result barrier and deferred input for an obsolete document.
    pub fn clear(&mut self) {
        self.clear_transitions();
        self.deferred_events.clear();
    }

    /// Clears transition tasks and result state while retaining deferred input order.
    pub fn clear_transitions(&mut self) {
        self.transitions.clear();
        self.active_result_id = None;
        self.submission_failed = false;
    }
}

fn can_use_reserved_capacity(event: PlatformEvent) -> bool {
    !matches!(event, PlatformEvent::Resized { .. })
}

#[cfg(test)]
mod tests {
    use acro_browser::{
        BrowserTask, BrowserTaskEvent, NavigationController, PAGE_WORKER_DISPATCH_RESULT_CAPACITY,
    };
    use acro_foundation::NodeId;
    use acro_platform::{KeyboardKey, PlatformEvent, PointerButton, SurfaceMetrics, WindowId};

    use super::{
        DEFERRED_FOCUS_EVENT_CAPACITY, DEFERRED_FOCUS_EVENT_RESERVE_CAPACITY,
        OWNER_FOCUS_TRANSITION_CAPACITY, OwnerFocusQueue,
    };
    use acro_geometry::Point;

    fn generation() -> acro_browser::NavigationGeneration {
        NavigationController::new("fixture://focus-queue").current_generation()
    }

    fn transition(previous: Option<usize>, next: Option<usize>) -> BrowserTask {
        BrowserTask::new(
            generation(),
            BrowserTaskEvent::FocusTransition {
                previous_target: previous.and_then(NodeId::from_index),
                next_target: next.and_then(NodeId::from_index),
                focus_visible: next.is_some(),
                owner_focus_revision: next.unwrap_or_default() as u64,
            },
        )
    }

    #[test]
    fn focus_transitions_remain_fifo_across_mixed_producers_and_stale_results() {
        let mut queue = OwnerFocusQueue::new();
        let pointer = transition(Some(1), Some(2)).with_dispatch_result_id(10);
        let radio = transition(Some(2), Some(3));
        let keyboard = transition(Some(3), Some(4));
        let deactivation = transition(Some(4), None);

        assert!(queue.push_transition(pointer));
        assert!(queue.mark_submitted(10));
        assert!(queue.push_transition(radio));
        assert!(queue.push_transition(keyboard));
        assert!(queue.push_transition(deactivation));
        assert_eq!(queue.transition_count(), 4);
        assert!(queue.next_transition().is_none());
        assert!(!queue.complete(11));
        assert_eq!(queue.transition_count(), 4);

        assert!(queue.complete(10));
        for (index, expected) in [radio, keyboard, deactivation].into_iter().enumerate() {
            let result_id = 20 + index as u64;
            let task = queue
                .next_transition()
                .expect("the next transition is retained");
            assert_eq!(task, expected);
            let submitted = task.with_dispatch_result_id(result_id);
            assert!(queue.replace_next_transition(submitted));
            assert!(queue.mark_submitted(result_id));
            assert!(queue.complete(result_id));
        }
        assert!(!queue.has_pending_transition());
        assert!(!queue.is_waiting_for_result());
    }

    #[test]
    fn failed_submission_retains_the_head_without_resending_or_accepting_input() {
        let mut queue = OwnerFocusQueue::new();
        let task = transition(None, Some(1)).with_dispatch_result_id(42);
        assert!(queue.push_transition(task));

        assert!(!queue.mark_submission_failed(41));
        assert_eq!(queue.next_transition(), Some(task));
        assert!(queue.mark_submission_failed(42));
        assert!(queue.has_pending_transition());
        assert!(!queue.is_waiting_for_result());
        assert_eq!(queue.assigned_transition_count(), 1);
        assert!(queue.next_transition().is_none());
        assert!(!queue.mark_submitted(42));
        assert!(!queue.push_transition(transition(None, Some(2))));
        assert!(!queue.defer_event(PlatformEvent::KeyDown {
            window: WindowId::new(1),
            key: KeyboardKey::Tab,
            shift: false,
        }));

        queue.clear();
        assert!(!queue.has_pending_transition());
        assert!(!queue.is_waiting_for_result());
        assert!(queue.next_transition().is_none());
    }

    #[test]
    fn owner_focus_queue_saturation_preserves_accepted_order() {
        let mut queue = OwnerFocusQueue::new();
        for index in 0..OWNER_FOCUS_TRANSITION_CAPACITY {
            assert!(queue.push_transition(transition(None, Some(index))));
        }
        assert!(!queue.push_transition(transition(None, Some(OWNER_FOCUS_TRANSITION_CAPACITY))));
        assert_eq!(queue.transition_count(), OWNER_FOCUS_TRANSITION_CAPACITY);

        for index in 0..OWNER_FOCUS_TRANSITION_CAPACITY {
            let task = queue
                .next_transition()
                .expect("accepted transitions remain queued");
            assert_eq!(
                task.event(),
                BrowserTaskEvent::FocusTransition {
                    previous_target: None,
                    next_target: NodeId::from_index(index),
                    focus_visible: true,
                    owner_focus_revision: index as u64,
                }
            );
            let result_id = index as u64;
            let submitted = task.with_dispatch_result_id(result_id);
            assert!(queue.replace_next_transition(submitted));
            assert!(queue.mark_submitted(result_id));
            assert!(queue.complete(result_id));
        }
        assert_eq!(queue.transition_count(), 0);
    }

    #[test]
    fn deferred_focus_event_saturation_keeps_the_earlier_fifo() {
        let mut queue = OwnerFocusQueue::new();
        for index in 0..DEFERRED_FOCUS_EVENT_CAPACITY {
            let event = PlatformEvent::KeyDown {
                window: WindowId::new(1),
                key: if index % 2 == 0 {
                    KeyboardKey::Tab
                } else {
                    KeyboardKey::ArrowDown
                },
                shift: index % 2 == 1,
            };
            assert!(queue.defer_event(event));
        }
        assert!(!queue.defer_event(PlatformEvent::FocusChanged {
            window: WindowId::new(1),
            focused: false,
        }));
        for index in 0..DEFERRED_FOCUS_EVENT_CAPACITY {
            let event = queue
                .pop_deferred_event()
                .expect("accepted input remains queued in arrival order");
            assert_eq!(
                event,
                PlatformEvent::KeyDown {
                    window: WindowId::new(1),
                    key: if index % 2 == 0 {
                        KeyboardKey::Tab
                    } else {
                        KeyboardKey::ArrowDown
                    },
                    shift: index % 2 == 1,
                }
            );
        }
    }

    #[test]
    fn deactivation_and_release_events_use_reserved_capacity_after_resize_saturation() {
        let mut queue = OwnerFocusQueue::new();
        let pointer = transition(Some(1), Some(2)).with_dispatch_result_id(42);
        assert!(queue.push_transition(pointer));
        assert!(queue.mark_submitted(42));

        let window = WindowId::new(1);
        for index in 0..PAGE_WORKER_DISPATCH_RESULT_CAPACITY {
            assert!(queue.defer_event(PlatformEvent::Resized {
                window,
                metrics: SurfaceMetrics {
                    logical_size: acro_geometry::Size::new(index as f32 + 1.0, 20.0),
                    scale_factor: 1.0,
                },
            }));
        }
        assert_eq!(
            queue.deferred_events().len(),
            PAGE_WORKER_DISPATCH_RESULT_CAPACITY
        );

        let keyup = PlatformEvent::KeyUp {
            window,
            key: KeyboardKey::Tab,
            shift: false,
        };
        let pointer_up = PlatformEvent::PointerUp {
            window,
            button: PointerButton::Primary,
            position: Point::new(8.0, 13.0),
        };
        let deactivation = PlatformEvent::FocusChanged {
            window,
            focused: false,
        };
        assert!(queue.defer_event(keyup));
        assert!(queue.defer_event(pointer_up));
        assert!(queue.defer_event(deactivation));
        assert_eq!(
            queue.deferred_events().len(),
            PAGE_WORKER_DISPATCH_RESULT_CAPACITY + DEFERRED_FOCUS_EVENT_RESERVE_CAPACITY
        );
        assert_eq!(
            queue
                .deferred_events()
                .iter()
                .rev()
                .take(3)
                .copied()
                .collect::<Vec<_>>(),
            [deactivation, pointer_up, keyup]
        );
        assert!(!queue.defer_event(PlatformEvent::FocusChanged {
            window,
            focused: true,
        }));

        assert!(queue.complete(42));
        assert_eq!(
            queue.pop_deferred_event(),
            Some(PlatformEvent::Resized {
                window,
                metrics: SurfaceMetrics {
                    logical_size: acro_geometry::Size::new(1.0, 20.0),
                    scale_factor: 1.0,
                },
            })
        );
        for _ in 1..PAGE_WORKER_DISPATCH_RESULT_CAPACITY {
            queue
                .pop_deferred_event()
                .expect("saturated input stays queued");
        }
        assert_eq!(queue.pop_deferred_event(), Some(keyup));
        assert_eq!(queue.pop_deferred_event(), Some(pointer_up));
        assert_eq!(queue.pop_deferred_event(), Some(deactivation));
        assert!(queue.deferred_events().is_empty());
    }

    #[test]
    fn window_deactivation_waits_behind_an_active_pointer_transition() {
        let mut queue = OwnerFocusQueue::new();
        let pointer = transition(Some(1), Some(2)).with_dispatch_result_id(42);
        assert!(queue.push_transition(pointer));
        assert!(queue.mark_submitted(42));

        let deactivation = PlatformEvent::FocusChanged {
            window: WindowId::new(1),
            focused: false,
        };
        let radio_key = PlatformEvent::KeyDown {
            window: WindowId::new(1),
            key: KeyboardKey::ArrowDown,
            shift: false,
        };
        let later_pointer = PlatformEvent::PointerDown {
            window: WindowId::new(1),
            button: PointerButton::Primary,
            position: Point::new(8.0, 13.0),
            shift: false,
            alt: false,
        };
        assert!(queue.defer_event(deactivation));
        assert!(queue.defer_event(radio_key));
        assert!(queue.defer_event(later_pointer));
        assert_eq!(
            queue.deferred_events().iter().copied().collect::<Vec<_>>(),
            [deactivation, radio_key, later_pointer]
        );
        assert!(!queue.complete(41));
        assert!(queue.is_waiting_for_result());
        assert!(queue.complete(42));
        assert_eq!(queue.pop_deferred_event(), Some(deactivation));
        assert_eq!(queue.pop_deferred_event(), Some(radio_key));
        assert_eq!(queue.pop_deferred_event(), Some(later_pointer));
    }
}
