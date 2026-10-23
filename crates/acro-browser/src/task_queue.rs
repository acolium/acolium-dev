use acro_foundation::NodeId;
use acro_geometry::Point;

use crate::NavigationGeneration;

/// Maximum number of page tasks retained by one queue.
pub const BROWSER_TASK_QUEUE_CAPACITY: usize = 64;

/// Platform-independent keys retained by the first page-task slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKey {
    Tab,
    Enter,
    Escape,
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

/// Typed page input accepted by the bounded task queue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BrowserTaskEvent {
    PointerMove {
        position: Point,
    },
    /// A click already resolved to its target in the active scene.
    Click {
        target: NodeId,
    },
    KeyDown {
        key: BrowserKey,
        shift: bool,
    },
}

/// One input task tied to the page generation that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserTask {
    generation: NavigationGeneration,
    event: BrowserTaskEvent,
}

impl BrowserTask {
    /// Creates a typed input task for one navigation generation.
    #[must_use]
    pub const fn new(generation: NavigationGeneration, event: BrowserTaskEvent) -> Self {
        Self { generation, event }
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
    QueueFull,
    StaleGeneration,
    InvalidPointerPosition,
}

/// Observable result of dequeuing one page task.
#[must_use]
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

    /// Enqueues a task, coalescing only an adjacent tail pointer move.
    pub fn push(&mut self, task: BrowserTask) -> BrowserTaskPushOutcome {
        if self.retired || task.generation != self.generation {
            return BrowserTaskPushOutcome::StaleGeneration;
        }
        if matches!(task.event, BrowserTaskEvent::PointerMove { position } if !position.x.is_finite() || !position.y.is_finite())
        {
            return BrowserTaskPushOutcome::InvalidPointerPosition;
        }

        if self.len > 0 {
            let tail = (self.head + self.len - 1) % BROWSER_TASK_QUEUE_CAPACITY;
            if let (Some(previous), BrowserTaskEvent::PointerMove { .. }) =
                (self.entries[tail], task.event)
            {
                if matches!(previous.event, BrowserTaskEvent::PointerMove { .. }) {
                    self.entries[tail] = Some(task);
                    return BrowserTaskPushOutcome::CoalescedPointerMove;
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

#[cfg(test)]
mod tests {
    use acro_foundation::NodeId;
    use acro_geometry::Point;

    use crate::{NavigationController, NavigationGeneration};

    use super::{
        BROWSER_TASK_QUEUE_CAPACITY, BrowserKey, BrowserTask, BrowserTaskEvent,
        BrowserTaskPopOutcome, BrowserTaskPushOutcome, BrowserTaskQueue,
    };

    fn generation() -> NavigationGeneration {
        NavigationController::new("fixture://local/one.html").current_generation()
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
        let first_move = BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerMove {
                position: Point::new(1.0, 2.0),
            },
        );
        let latest_move = BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerMove {
                position: Point::new(3.0, 4.0),
            },
        );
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
        let original = BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerMove {
                position: Point::new(5.0, 6.0),
            },
        );
        let latest = BrowserTask::new(
            generation,
            BrowserTaskEvent::PointerMove {
                position: Point::new(7.0, 8.0),
            },
        );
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
                    position: Point::new(f32::NAN, 0.0),
                },
            )),
            BrowserTaskPushOutcome::InvalidPointerPosition
        );
        assert!(queue.is_empty());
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
