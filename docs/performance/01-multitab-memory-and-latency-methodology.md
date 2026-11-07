# Multi-tab memory and latency methodology

Status: proposed repeatable benchmark contract. Existing synthetic evidence is
useful for pinpointing allocations but does **not** establish a faster browser
than Chrome/Firefox, a reclaimable tab, or production readiness.

## Primary metrics

| Metric | Record | Important caveat |
| --- | --- | --- |
| Total footprint | Browser and descendants, OS physical/committed metrics | Summed process RSS double-counts shared mappings; prefer PSS on Linux and clearly labeled OS equivalents elsewhere |
| Private/reclaimable memory | Private dirty, heap categories, caches, renderer allocation ownership | Cache accounting is not proof the OS has released pages |
| Foreground input-to-paint | p50/p95/p99, worst, cold/warm per scenario | Include queue, JS, layout, compositor and present time |
| Background work | CPU seconds, wakeups, timer dispatch, memory growth | A lower priority must not starve correct work |
| Tab operations | Open/close/switch/reload/recovery latency | Report cold and warm separately |
| Paging | Major faults, swap in/out, hard faults when available | Lab machines need controlled memory pressure, not forced swapping in normal runs |
| GPU | Device allocations, textures, surfaces, render-pass counts | GPU/driver memory may not appear in process RSS |
| Reliability | Crash/timeout/hang, incorrect DOM/JS/layout results | A performance win with correctness loss is a failure |

Use a monotonic clock and explicit event names. A sample record (one line of
JSON per event or sample) must contain `schema_version`, `run_id`,
`scenario`, `tab_count`, `platform`, `build`, `timestamp_ns`, `phase`, `metric`,
`value`, `unit`, `measurement_source`, and `notes` where applicable. Store raw
events and machine/environment details next to the aggregate. Do not compare
different OS memory counters as if they measured the same quantity.

### Platform memory counters

Record the counter name and source for every process and child process. These
are related observations, not interchangeable byte totals:

| Platform | Useful process or system observations | Interpretation |
| --- | --- | --- |
| macOS | `task_vm_info.phys_footprint`, `resident_size`, and `virtual_size`; memory-pressure notifications | Keep physical footprint distinct from resident and virtual size. Pressure notifications are policy signals, not byte measurements. |
| Windows | Process `PrivateUsage` and `WorkingSetSize`; low-memory/resource notifications | Private usage describes committed private memory; working set describes resident pages. Resource notifications describe pressure, not process bytes. |
| Linux | `/proc/<pid>/smaps_rollup` `Pss`, `Rss`, `Private_Clean`, and `Private_Dirty`; system/cgroup PSI | PSS apportions shared mappings; RSS can double-count them when summed. PSI measures time lost to resource stalls, not memory bytes. |

Use the process tree for browser-wide observations and retain per-process rows
so renderer and GPU children remain visible. Do not convert one platform's
counter into another platform's metric or sum resident sizes as if shared
pages were private. The platform APIs and kernel documents define the
counter-specific meaning: [Apple task VM information](https://developer.apple.com/documentation/kernel/task_vm_info_data_t),
[Apple memory-pressure dispatch](https://developer.apple.com/documentation/dispatch/dispatchsourcememorypressure),
[Windows process memory usage](https://learn.microsoft.com/en-us/windows/win32/psapi/process-memory-usage-information),
[Windows memory performance information](https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information),
[Linux `/proc` process accounting](https://docs.kernel.org/filesystems/proc.html), and
[Linux PSI](https://docs.kernel.org/accounting/psi.html).

On macOS, [`scripts/sample_macos_process_tree.py`](../../scripts/sample_macos_process_tree.py)
is an opt-in external harness. Pass the exact root PID and executable basename;
it records `/usr/bin/footprint` process-tree bytes, per-process RSS and virtual
size from `ps`, and a separate root-only `vmmap` physical-footprint reading.
It performs no browser polling. Required footprint or root-identity failures
produce an unavailable/null sample; a child that exits before the `ps` read has
null RSS/virtual fields. An unavailable `vmmap` cross-check does not invalidate
the primary tree sample. Preserve unavailable records with the raw run output,
and give only available numeric observations to the descriptive comparator.
The tool does not collect pressure notifications or establish that GPU/driver
memory is included; keep those limitations with every baseline.

## Workload matrix

Run tab counts **1, 10 and 50**; also exercise multiple top-level windows,
cross-site and same-site frames, and worker lifetimes. The committed generator
`scripts/generate_multitab_fixtures.py` creates *deterministic reference
content*, not a functioning multi-tab browser harness.

| Workload | Operations | Risk exposed |
| --- | --- | --- |
| Static simple | Open, background, return, close | Fixed per-tab overhead and reclamation |
| Dense DOM | Clone/mutate/scroll/close | Node capacity, whole-document relayout |
| Long wrapped text | Scroll a long page | O(number of fragments) retention outside viewport |
| Same-origin frames | Navigate/frame communication | Agent/Realm identity and lifecycle |
| Cross-site frame | Embed and navigate | Origin checks, remote frame/process isolation |
| Dedicated/shared/service workers | Spawn/send/reload/close | Registration reuse, lifetime, permission partition |
| Mixed interactive | Type, click, scroll while background tabs active | Foreground tail latency, scheduling fairness |
| Memory pressure | Background then apply OS-supported pressure | Actual released pages, recovery, data integrity |

Mark frames and workers **unsupported** until end-to-end capability tests
exist. Fixture files alone must not be counted as implementation or pass/fail
evidence. Real browser comparison requires representative versions, the same
URLs and scripts, identical hardware, fresh and warm profiles, matching
extension/cache/network conditions, and randomized run order. Modern Chromium
and Firefox already support tab/process sharing, suspending/discarding, and
cache optimizations; no generic victory claim is justified without data.

Use `scripts/compare_multitab_metrics.py --baseline baseline.jsonl --candidate
candidate.jsonl` for a conservative **descriptive** comparison. It refuses
mismatched scenarios, sampling phases, units or measurement sources; reports
medians and independent run-ID counts; and suppresses latency p95 below 20
observations and p99 below 100. These sample floors are *minimum display
guards*, not statistical power, independence, or regression acceptance tests.
Compare source builds and hardware/configuration separately; the comparator
cannot validate machine parity and never declares an optimization safe.

## Procedure

1. Pin source commit, build mode, feature flags, operating system, CPU,
   physical RAM, display scale, battery/AC, browser settings, driver and tool
   versions. Run each platform's functional smoke suite first.
2. Generate the deterministic fixtures, archive SHA256 manifest and fixture
   configuration. Host them under explicit test origins; mock or disable
   network variance for controlled runs.
3. Perform at least five warm and five cold repetitions per case, randomized
   between candidate and baseline where feasible. Include first-run transient
   measurements separately. More repetitions are required for noisy tails.
4. At each tab count sample baseline, after-open, after-idle, after-switch,
   after-pressure, after-close and post-reclaim. Measure the difference from
   idle browser overhead in addition to total process-tree footprint.
5. Validate scene correctness, JS task order, input responsiveness, storage
   and restored state. Separate expected throttling from dropped operations.
6. Report raw observations, median and p95/p99 distributions or confidence
   intervals, errors and environment. Do not infer p99 from five samples;
   gather a sufficient number of per-interaction observations.

## Explicit hard gates

- **Correctness:** no new failures in the relevant existing Rust tests, no
  silent changed DOM/JS/CSS outputs, and no new hangs/crashes.
- **Security:** cross-origin/mismatched partition content cannot be observed
  through a shared cache, script realm, messaging endpoint or IPC handle.
- **Memory:** reclaimed bytes must be observable after an OS-appropriate
  stabilization window; merely decrementing estimates or evicting logical
  entries does not count.
- **Latency:** the measured foreground p95/p99 must not regress outside a
  predeclared noise band; identify and disclose any platform-specific tradeoff.
- **Repeatability:** any claimed gain includes before/after runs from the same
  machine and reports raw metrics. No absolute performance targets are asserted
  before a baseline exists.

Specific known hot spots to profile first: cloning `Document` per snapshot;
layout/scene accumulation for long wrapped strings; complete restyle and
relayout after many changes; independently allocated page-worker stacks and
heaps; GPU surface and resource duplication. Bounds or coalescing queues alone
are not proof of acceptable production scale.
