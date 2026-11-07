# Browsing contexts, execution agents, and production isolation

Status: **proposed architecture contract**, not an implemented capability. The
supplied 2026-10-29 snapshot has a tab-state ledger and a single-page macOS
interactive path; it does not yet implement the production topology below.

## Objective and invariant

Make memory use grow with *live, independently necessary state*, not with the
count of visible tabs or copies of immutable assets. At the same time, preserve
web-observable behavior, cross-origin boundaries, crash isolation, responsiveness,
and durable user data. A memory optimization is not acceptable if it changes
script ordering, object identity, network/storage partitions, or lifecycle
semantics, or if it sacrifices security to save a process.

In particular, **a tab is neither a process nor a JavaScript heap**. One tab can
have multiple independently isolated frames; multiple tabs can have synchronous
relationships, and workers may outlive the window that created them.

HTML's document-sequence model distinguishes a `Navigable` (a sequence of
documents) from a `TraversableNavigable` (the top-level session-history
traversal), a browsing context, and the active `Document`. A browser tab or
window should own a traversable navigable; its nested frame tree can contain
other navigables. These identities do not collapse into one document, one
`WindowProxy`, or one agent cluster. This correspondence is a proposed
application model, not a capability present in the current code.

## Ownership model

| Entity | Owner and lifecycle | What may be shared |
| --- | --- | --- |
| Browser application | UI process, profiles, process registry, scheduler | Immutable engine binaries and carefully partitioned caches |
| Profile/storage partition | Persistent session, site data, origin/storage keys | Eligible cookies, HTTP cache, storage, worker registrations under their proper keys |
| Top-level tab/window | Browser context tree, history, focus, visibility | No mutable DOM simply because tabs have the same URL |
| Document/DOM | Exactly one live document, belonging to one navigable/frame | Immutable backing strings/resources with lifetime ownership; never live node identity |
| Window/Realm | Relevant agent, event loop and global object | Synchronous same-agent access only when HTML's rules permit it |
| Frame | Its own navigable; potentially a remote renderer | Embedder receives IPC/geometry, not raw remote DOM pointers |
| Dedicated worker | Its own worker global/scope and event loop | Explicit structured-clone/transfer and permitted shared memory |
| Shared worker | Match a non-closing scope by constructor storage key, constructor URL, and name; then check type, credentials, extended-lifetime, communication policy, and caller/worker secure-context equality | Reuse only when every specification lookup and compatibility check passes; never share globally by URL alone |
| Service worker | Registration/scope plus browser-managed lifetime | Event-driven reuse under storage partition; **no DOM access** |

The exact web-platform policy is not reducible to `same_origin == share_heap`.
Browsing context groups, agent clusters, COOP/COEP, origin-keying, sandbox
flags, opener relationships, storage partitioning, and cross-origin isolation
all affect eligibility. Keep policy in a single auditable component and test
against the applicable HTML and worker specifications, rather than scattering
origin string comparisons throughout the engine.

## Proposed topology

```mermaid
flowchart TD
    B["Browser coordinator"] --> P["Partition and process registry"]
    B --> M["Lifecycle and memory controller"]
    P --> R["Sandboxed renderer processes"]
    P --> W["Worker process or agent hosts"]
    R --> D["Documents, Realms, event loops"]
    R --> C["Partition-keyed immutable caches"]
    W --> C
```

This is a *policy and ownership* model, not a mandate for one OS process per
document, site, or worker. Process assignment is adaptive, subject to strict
isolation minimums; a cross-site frame may need out-of-process isolation even
when that costs memory. Scheduling and resource limits must work in both
single-process test harnesses and production multi-process hosts.

### Minimal core interfaces (design target, not current Rust API)

- `PartitionKey`: stable identity for profile, top-level site/storage partition,
  origin, and any additional browser/spec keys. Never use raw URL alone.
- `TraversableNavigableId`, `NavigableId`, `BrowsingContextId`, `DocumentId`,
  `AgentClusterId`, `RendererId`,
  `WorkerRegistrationId`: unguessable or generation-tagged identities;
  never rely on recycled array indices or raw pointers in IPC.
- `ContextRegistry`: parent/child relation, opener relation, navigation epoch,
  process placement, visibility and user-activation state.
- `AgentScheduler`: tasks/microtasks/timers, same-agent ordering and explicit
  cross-agent messaging. An isolated QuickJS context is not automatically a
  standards-compliant event loop.
- `ResourceBroker`: origin/partition-authorized cache lookup with immutable
  handles and explicit pin/release accounting.
- `PressureController`: emits advisory reclamation requests and observes actual
  memory changes; never kills a document merely on an unverified ledger label.

Every async completion and IPC message carries a document/navigation generation.
Recipients reject stale completions after navigation, tab close, renderer
crash, or process replacement. IPC messages have size, count, recursion, and
timeout bounds. Unknown versions fail closed. No raw DOM, QuickJS, compositor,
file descriptor, or mutable cache pointers cross a process boundary.

## Memory sharing: allowed, conditional, forbidden

**Generally sound candidates** (subject to keys/lifetimes): decoded font faces,
immutable shape runs, parsed immutable stylesheets, image encoded bytes,
decoded image surfaces, bytecode/code caches, network responses, built-in JS
tables, and source text. Verify end-to-end that the cache avoids duplicated
capacity rather than merely adding a second retained representation.

**Conditional candidates:** DOM-associated text buffers, stylesheet rule trees,
compiled script artifacts and GPU textures. Sharing requires immutable values,
correct partition/security scope, cache eviction, accounting for hardware and
CPU copies, and no semantic dependence on object identity. Shape-run keys must
include font/configuration, locale, script, direction, features and scale where
relevant.

**Do not globally share:** mutable DOM nodes, `Window` globals, `Document`
state, QuickJS runtime/heap objects, event queues, live JS closures, per-page
layout trees, mutable CSSOM, origin-scoped storage, or service worker state
across incompatible storage keys. Same-origin by itself does not imply these
objects are safe to merge.

Cache controls need a bounded byte budget, per-partition invalidation, LRU/clock
or measured-equivalent eviction, and cache-hit/miss/eviction metrics. Deduplicate
*after* fingerprinting copies and measuring contention. A global lock can trade
lower RAM for worse foreground p99 latency.

## Lifecycle rules

| State | Allowed savings | Required correctness guard |
| --- | --- | --- |
| Foreground | Shed obsolete caches, incremental work | Do not defer interaction-critical tasks |
| Background | Lower scheduling priority, coalesce eligible work | Preserve timer/event ordering and audible/media/activity constraints |
| Suspended | Stop eligible rendering and throttle eligible tasks | Check active media, downloads, communication, opener, workers, form state |
| Frozen/BFCache candidate | Retain or serialize eligible state under a formal protocol | Must obey page lifecycle and cache eligibility; no silent lost events |
| Discarded | Reclaim renderer/document state | Restore via navigation plus preserved permitted user/session state; do not promise exact JS heap resurrection |

Treat the existing `acro-profile` lifecycle as an *accounting prototype* until
measured allocations and actual worker/process reclamation are wired to it.
Do not infer RSS savings from changing a lifecycle enum. `Document::clone()`
snapshot capacity must be measured separately from the live document and
renderer scene; a one-slot mailbox bounds queued snapshots, not clone cost.

Pressure policy combines OS notifications with process private-dirty/working
set, reclaimability, activity and foreground latency. Platform adaptors:
macOS memory-pressure dispatch and Mach allocation/footprint; Windows low
memory/resource notifications and private working-set/commit; Linux PSI/cgroup
signals plus `smaps_rollup` PSS/private-dirty. These metrics are not directly
interchangeable. A portable core accepts normalized *signals*, not fabricated
cross-OS byte-equivalence.

## Security and platform gates

Production untrusted web execution requires an enforceable renderer sandbox,
browser-owned network/storage permissions, site/frame isolation, origin-checked
IPC, bounded parser/runtime inputs, graceful renderer failure, and worker/iframe
semantics. Explore macOS App Sandbox/Seatbelt, Windows AppContainer and Linux
namespaces/seccomp with maintained fallbacks, but verify actual entitlements,
distribution restrictions, and threat model before selecting implementations.

The snapshot's functional GPU path is macOS-specific; do not label a portable
crate as Windows/Linux shipping support until it renders, inputs, composes,
recovers devices and passes platform smoke tests. Software fallback is a valid
intermediate target if measured and security-reviewable.

## Safe implementation slices

1. Introduce read-only measurements: live Document bytes, clone bytes,
   layout/display retained capacity, GPU/CPU cache bytes, worker/process count,
   reclaim deltas. No scheduling changes.
2. Extract identifiers and context tree under unit tests, preserve one-document
   behavior byte-for-byte; do not expose iframe functionality prematurely.
3. Add immutable, partition-keyed resource sharing behind a feature switch,
   compare before/after under collisions, eviction and origin isolation.
4. Add real background cache reclamation (measured allocated bytes returned),
   with foreground latency and state-restoration invariants.
5. Only after sandboxing/process/IPC prerequisites, add frame and worker agents
   incrementally with cross-origin tests and crash recovery.

Roll back any slice that regresses correctness, causes process instability or
does not improve relevant Pareto metrics in repeated tests. Never collapse
security boundaries as an optimization.

## Normative references

- [HTML navigables and traversable navigables](https://html.spec.whatwg.org/multipage/document-sequences.html#navigables)
- [HTML browsing contexts](https://html.spec.whatwg.org/multipage/document-sequences.html#browsing-context)
- [HTML agents and agent clusters](https://html.spec.whatwg.org/multipage/webappapis.html#agents)
- [HTML workers](https://html.spec.whatwg.org/multipage/workers.html)
- [Service Workers](https://www.w3.org/TR/service-workers/)
