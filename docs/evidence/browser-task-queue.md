# Bounded browser task queue and checkpoint runner evidence

## Scope

`acro-browser::BrowserTaskQueue` stores typed pointer-move, click and key-down records in a 64-slot fixed array. Each record carries a `NavigationGeneration`. The queue is page-generation scoped; a stale enqueue is rejected, and a dequeue attempted against a different current generation discards all pending records and permanently retires that queue. `PageTaskRunner` owns this queue, a trusted-fixture `ScriptRuntime`, and fixed metadata for one in-flight checkpoint. Create a new runner for a new page generation.

Adjacent pointer-move records coalesce to the latest CSS-pixel position. Motion does not coalesce across a click or key-down record, preserving their FIFO order. A non-coalescible record submitted while all 64 slots are occupied returns `QueueFull`. Non-finite pointer positions are rejected before occupying a slot. The queue exposes its length and capacity for deterministic inspection.

## Before and after

Before the queue change, Acrolium had no browser task queue. It now has a bounded, allocation-free queue with observable enqueue/dequeue outcomes and a runner that dispatches one caller-supplied synchronous handler. The runner pumps at most 256 jobs per call. It retains an unfinished task checkpoint across calls, so a later task cannot overtake it, and retires the script runtime if the pump reports a thrown job or interruption, or if 4,096 attempted jobs leave work pending. Retirement discards queued tasks and extracts the bound `Document`; generation changes also discard an active checkpoint and queued work while preserving that document. Promise callback exceptions become promise rejections and can be recovered in JavaScript; they are not reported as thrown jobs by this pump.

## Invariants and evidence

The queue's retained task storage is exactly 64 `Option<BrowserTask>` slots plus fixed metadata; it does not grow in response to input. Pointer coalescing only replaces the tail record. The runner adds one fixed-size checkpoint record and does not retain a growing task or microtask vector. The engine still uses bounded internal allocations. Navigation mismatch and runtime retirement clear pending work, preventing later delivery through that instance. No unsafe code, dedicated worker thread, native event wiring, renderer integration or page event listener API was added.

Queue tests cover adjacent-motion coalescing and event order, capacity and observable overflow, full-queue tail-motion replacement, explicit retirement, stale-generation rejection and non-finite coordinate rejection. Runner tests cover one-task/one-checkpoint order, 256-job slice resumption, the 4,096-job cap, rejected-promise recovery, interrupted jobs, stale task rejection and document preservation. `CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-script -p acro-browser --locked` passed 25 script tests, 25 browser unit tests, 10 navigation URL tests and 12 stylesheet integration tests.

No benchmark, allocator/RSS measurement, native input acceptance, page-worker integration or renderer snapshot behavior is claimed. The next slice should send a bounded versioned document snapshot after a task mutation, rebuild style/layout/paint on the UI-owned path, and reject stale generations/revisions before replacing the retained scene.
