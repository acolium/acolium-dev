# Bounded browser task queue evidence

## Scope

`acro-browser::BrowserTaskQueue` stores typed pointer-move, click and key-down records in a 64-slot fixed array. Each record carries a `NavigationGeneration`. The queue is page-generation scoped; a stale enqueue is rejected, and a dequeue attempted against a different current generation discards all pending records and permanently retires that queue. Create a new queue for a new page generation.

Adjacent pointer-move records coalesce to the latest CSS-pixel position. Motion does not coalesce across a click or key-down record, preserving their FIFO order. A non-coalescible record submitted while all 64 slots are occupied returns `QueueFull`. Non-finite pointer positions are rejected before occupying a slot. The queue exposes its length and capacity for deterministic inspection.

## Before and after

Before this change, Acrolium had no browser task queue. It now has a bounded, allocation-free queue primitive with observable enqueue/dequeue outcomes. It is not connected to native events, navigation orchestration or a page worker, and it does not execute JavaScript handlers.

## Invariants and evidence

The queue's retained task storage is exactly 64 `Option<BrowserTask>` slots plus fixed metadata; it does not grow in response to input. Pointer coalescing only replaces the tail record. Navigation mismatch clears queued tasks and retires the queue, preventing later delivery through that instance. No unsafe code, worker thread, script execution or UI integration was added.

Five deterministic queue tests cover adjacent-motion coalescing and event order, capacity and observable overflow, full-queue tail-motion replacement, stale-generation rejection/retirement and non-finite coordinate rejection. `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-browser --locked` passed the 17 unit tests plus the existing navigation URL and stylesheet integration tests.

No benchmark, allocator/RSS measurement or live native input acceptance is claimed. The next scheduler slice must execute one synchronous task and finish its microtask checkpoint before starting another task.
