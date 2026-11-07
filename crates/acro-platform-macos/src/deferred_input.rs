use std::collections::VecDeque;

use acro_browser::PAGE_WORKER_DISPATCH_RESULT_CAPACITY;
use acro_platform::PlatformEvent;

/// Maximum number of deferred events retained by one interaction lane.
pub const DEFERRED_INPUT_EVENT_CAPACITY: usize = PAGE_WORKER_DISPATCH_RESULT_CAPACITY;

/// Bounded FIFO storage shared by platform-owned deferred input lanes.
#[derive(Debug, Default)]
pub struct DeferredInputEventQueue {
    events: VecDeque<PlatformEvent>,
}

impl DeferredInputEventQueue {
    /// Appends an event unless the lane has reached its fixed bound.
    #[must_use]
    pub fn push_back(&mut self, event: PlatformEvent) -> bool {
        if self.events.len() >= DEFERRED_INPUT_EVENT_CAPACITY {
            return false;
        }
        self.events.push_back(event);
        true
    }

    /// Restores a previously removed event at the front of the FIFO.
    #[must_use]
    pub fn push_front(&mut self, event: PlatformEvent) -> bool {
        if self.events.len() >= DEFERRED_INPUT_EVENT_CAPACITY {
            return false;
        }
        self.events.push_front(event);
        true
    }

    #[must_use]
    pub fn pop_front(&mut self) -> Option<PlatformEvent> {
        self.events.pop_front()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &PlatformEvent> {
        self.events.iter()
    }
}

#[cfg(test)]
mod tests {
    use acro_platform::{KeyboardKey, PlatformEvent, WindowId};

    use super::{DEFERRED_INPUT_EVENT_CAPACITY, DeferredInputEventQueue};

    fn event(index: usize) -> PlatformEvent {
        PlatformEvent::KeyDown {
            window: WindowId::new(1),
            key: if index.is_multiple_of(2) {
                KeyboardKey::Tab
            } else {
                KeyboardKey::ArrowDown
            },
            shift: !index.is_multiple_of(2),
        }
    }

    #[test]
    fn deferred_input_queue_rejects_saturation_without_reordering() {
        let mut queue = DeferredInputEventQueue::default();
        for index in 0..DEFERRED_INPUT_EVENT_CAPACITY {
            assert!(queue.push_back(event(index)));
        }
        assert!(!queue.push_back(event(DEFERRED_INPUT_EVENT_CAPACITY)));
        assert!(!queue.push_front(event(DEFERRED_INPUT_EVENT_CAPACITY + 1)));
        assert_eq!(queue.len(), DEFERRED_INPUT_EVENT_CAPACITY);

        for index in 0..DEFERRED_INPUT_EVENT_CAPACITY {
            assert_eq!(queue.pop_front(), Some(event(index)));
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn deferred_input_queue_front_retry_preserves_order_and_capacity() {
        let mut queue = DeferredInputEventQueue::default();
        assert!(queue.push_back(event(0)));
        assert!(queue.push_back(event(1)));

        let retry = queue.pop_front().expect("the oldest event is ready");
        assert!(queue.push_front(retry));
        assert_eq!(
            queue.iter().copied().collect::<Vec<_>>(),
            [event(0), event(1)]
        );

        queue.clear();
        assert!(queue.is_empty());
        assert!(queue.push_back(event(2)));
        assert_eq!(queue.pop_front(), Some(event(2)));
    }
}
