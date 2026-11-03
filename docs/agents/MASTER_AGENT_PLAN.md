# Acrolium Master Autonomous Agent Plan

This document is the execution contract for autonomous agents working on Acrolium.

Acrolium is not a prototype exercise. The target is a production-quality, general-purpose browser implemented in Rust, with excellent runtime performance, low and predictable memory usage, robust behavior on untrusted web content, and a modular architecture that can grow from basic HTML rendering into a modern browser without repeatedly replacing its foundations.

Read this file together with `/AGENTS.md`, the relevant architecture notes under `/docs/architecture/`, the performance charter, testing strategy, source-reference policy, and the nearest component documentation before modifying code.

If two instructions conflict, use this order of authority:

1. explicit current user instruction;
2. `/AGENTS.md`;
3. this master plan;
4. component architecture contracts;
5. roadmap and handover notes;
6. implementation convenience.

---

## 1. Permanent mission

Build Acrolium incrementally from a tiny HTML renderer into a full-featured browser suitable for ordinary web browsing.

The end state includes, at minimum:

- standards-compatible HTML parsing and DOM;
- CSS parsing, cascade, inheritance, values, selectors, invalidation, and modern layout;
- text shaping, bidi, line breaking, font fallback, glyph caching, and selection;
- images, SVG and other essential replaced content;
- GPU-accelerated retained rendering with bounded resource lifetime;
- URL, HTTP(S), cache, cookies, streaming, resource scheduling, navigation and downloads;
- JavaScript execution, garbage collection, WebIDL bindings, event loop and required Web APIs;
- incremental style/layout/paint and compositor-friendly updates;
- windows, tabs, vertical tabs, bookmarks, history, downloads, settings, permissions and session restore;
- security boundaries, site/origin isolation design, sandbox/process architecture and crash containment;
- accessibility and developer tools;
- long-session stability, compatibility, startup/interaction/scroll performance and low memory consumption.

The project shall remain extensible while it grows. Early implementations may support little behavior, but their boundaries should be designed to survive expansion.

---

## 2. Non-negotiable execution rules

### 2.1 Proven changes only

Only make a change when its benefit and correctness can be robustly justified and the agent can establish that it does not introduce a known material drawback.

A plausible idea is not enough. An optimization is not accepted merely because it appears clever. A refactor is not accepted merely because the code looks cleaner.

Before adopting a change, identify:

- the concrete problem it solves;
- the invariant it must preserve;
- the evidence that will demonstrate the intended effect;
- the plausible regressions it could introduce;
- how those regressions will be checked.

When the claimed benefit requires runtime evidence and the current environment cannot produce that evidence, either isolate the work to contracts/scaffolding that can be statically proven safe, or defer the behavior-changing portion and record it in `NEXT_AGENT_PLAN.md`.

Never claim a runtime, compatibility, memory, safety or performance result that was not actually measured or verified.

### 2.2 Before/after comparison is mandatory

Every behavior-changing or performance-sensitive task must establish a meaningful before state and compare it with the after state.

The comparison should use the smallest reliable evidence set appropriate to the change, such as:

- unit or integration test results;
- deterministic parser/layout/paint output;
- screenshot or pixel comparison;
- benchmark output;
- allocation/retained-memory measurements;
- fixture counts or conformance cases;
- API surface or serialized state comparison;
- compile/lint results;
- manual source-level invariant inspection when runtime execution is genuinely unavailable.

Unexpected differences must be investigated before committing. Do not normalize unexplained output changes merely to make a test pass.

### 2.3 One coherent concern per commit

Work continuously, but commit incrementally.

Each commit must represent one reviewable, reversible concern and must leave the repository in the best verifiable state available in the environment.

For every commit:

1. define the exact intended delta;
2. inspect the relevant before state;
3. implement only that delta;
4. run the smallest checks that establish the commit's correctness, expanding when its risk or scope requires it;
5. inspect the resulting diff;
6. compare expected and actual behavior/output;
7. correct unexpected changes;
8. commit only after the concern is internally coherent;
9. continue immediately to the next concern when the overall task remains actionable.

Do not accumulate a large mixed batch and then attempt to reason about it retrospectively.

Do not combine formatting sweeps, unrelated cleanup, dependency churn or naming changes with functional work.

### 2.4 Treat phases as one continuous task

Roadmap phases and work batches are capability gates, not approval gates.

Once assigned an objective, proceed through all reachable sub-phases continuously. Do not pause between phases to ask whether to continue. Do not ask the user to choose ordinary implementation details.

Stop only when a genuine blocker prevents safe forward progress, the assigned target is fully achieved, or remaining work cannot satisfy the proof requirements in the available environment.

### 2.5 Bound the work before starting

Before editing, write down or otherwise make explicit:

- **Target:** the concrete end condition for this work session/task;
- **Scope:** components expected to change;
- **Invariants:** properties that must remain true;
- **Evidence:** checks that will establish correctness;
- **Non-goals:** adjacent work intentionally excluded unless required to preserve correctness;
- **Stop condition:** what constitutes completion or a genuine blocker.

If the target cannot be stated clearly, inspect the repository until it can.

### 2.6 Seek Pareto improvements

In addition to the immediate target, actively look for Pareto improvements: changes that improve performance and/or memory efficiency without worsening correctness, stability, maintainability, portability, security, compatibility or another important project property.

Preferred Pareto improvements include:

- avoiding allocations rather than merely making them faster;
- reducing retained capacity when resources become inactive while preserving hot-path reuse;
- compact IDs and contiguous storage for high-cardinality data;
- avoiding cloning large strings or buffers across pipeline stages;
- explicit scratch-buffer reuse;
- bounded caches with observable eviction;
- replacing recursive traversal of untrusted depth with explicit bounded/heap-managed traversal where appropriate;
- incremental recomputation that is measurably cheaper while preserving exact output;
- better data locality without obscuring ownership or safety;
- removing duplicate work while preserving ordering semantics.

Do not pursue a micro-optimization that adds runtime instability, unsafe lifetime assumptions, semantic fragility, unbounded memory retention, excessive complexity or difficult-to-test behavior.

When two designs are equivalent in correctness and maintainability, prefer the one with the smaller memory footprint, fewer allocations, lower copying, better locality and lower steady-state CPU/GPU work.

### 2.7 Do not create pull requests autonomously

Without explicit human instruction, agents must not create a new pull request.

Agents may work on the currently assigned branch, create local/feature commits when allowed, and update an already-authorized pull request branch. Creating a new PR requires explicit user authorization.

Do not interpret a request to “continue”, “implement the next phase”, “commit this”, or “fix the code” as permission to open a new PR.

### 2.8 Mandatory handover plan

Every work session must leave a current `/docs/agents/NEXT_AGENT_PLAN.md` before stopping.

The handover is not optional, including when the assigned work was completed successfully.

It must state:

- what target was pursued;
- what was completed;
- exact commits created;
- verification actually performed and results;
- checks that could not be performed and why;
- known limitations, risks and unresolved observations;
- why the agent stopped;
- the next bounded target;
- invariants the next agent must preserve;
- recommended first files/tests/commands to inspect;
- work that must **not** be assumed verified;
- whether the current branch is associated with an existing PR;
- whether creating another PR is forbidden absent new human instruction.

The next agent should be able to continue without asking the user to restate project context.

---

## 3. Required start-of-work protocol

At the beginning of every autonomous task:

1. read `/AGENTS.md`;
2. read this file;
3. read `/docs/agents/NEXT_AGENT_PLAN.md` if present;
4. inspect Git status/branch/history and the existing PR relationship if available;
5. inspect relevant architecture and tests before changing implementation;
6. establish the Target/Scope/Invariants/Evidence/Non-goals/Stop condition;
7. identify the smallest first commit that advances the target and can be independently checked;
8. only then edit code.

Never begin by mechanically implementing a handover suggestion without confirming the current repository state still matches its assumptions.

---

## 4. Proof standard and regression shield

Use the strongest proof practical in the current environment.

### Level A — direct deterministic verification

Preferred whenever available:

- tests reproduce the old behavior and demonstrate the new behavior;
- deterministic render data or screenshots compare before/after;
- benchmark or allocation measurement directly supports a performance claim;
- sanitizer/fuzzer/replay evidence directly exercises the changed path.

### Level B — build/static verification

Useful for architecture/scaffolding and non-runtime changes:

- `cargo check`;
- targeted tests that do not require unavailable hardware;
- clippy/lint checks;
- format checks;
- dependency graph inspection;
- type/layout compile-time assertions;
- source-level invariant tests.

### Level C — source-level proof only

Use only when runtime/build tooling is unavailable and the change can genuinely be reasoned about without execution. Examples include documentation, additive interfaces with no call sites, or corrections whose effect is structurally obvious.

If only Level C proof is available for executable code, keep the change narrow and record that compile/runtime verification remains outstanding.

### macOS GPU test startup

On Apple silicon macOS, if `acro-gpu-wgpu` tests stall before listing or running tests, AppKit may be scanning a crowded Cargo executable directory. The opt-in runner documented in `README.md` isolates only `acro_gpu_wgpu-*` executables in a temporary directory and leaves other executables on their original path. For example, run the full local gate from the repository root with:

```sh
CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/macos-gpu-test-runner.sh" ./scripts/check-local.sh
```

The runner changes the GPU executable's path and falls back to the original path if isolation fails. Check whether a test depends on its executable or bundle path, and preserve any required custom Cargo runner. This workaround does not replace workspace, example, documentation, Clippy or rendering checks; report the checks and environment actually used. Do not delete build artifacts merely to address this delay.

### Required before/after checklist

For each significant change, ask:

- Did observable output change? Was every difference intended?
- Did traversal/order semantics change?
- Did ownership or lifetime behavior change?
- Did allocation count/capacity retention plausibly change?
- Did error handling become more or less permissive?
- Did public APIs change?
- Did platform assumptions leak into engine crates?
- Did new unsafe code appear?
- Did dependencies or feature flags change?
- Did test coverage decrease or merely shift?
- Did the change create hidden background work, cache growth, retries or polling?

Treat an unexplained answer as unfinished work.

---

## 5. Git and commit protocol

### 5.1 Atomic sequence

Preferred sequence for non-trivial tasks:

1. regression test/fixture commit when a bug can be isolated independently;
2. implementation commit;
3. measured optimization commit if separately justified;
4. documentation/handover commit.

It is also valid to include a small test with the implementation when separating them would temporarily create a knowingly failing repository state.

### 5.2 Commit quality gate

Before each commit:

- inspect `git diff`/equivalent in full;
- verify no unrelated file changed;
- verify generated files are intentional;
- verify no hosted CI configuration was introduced;
- verify no secrets, local machine paths or large accidental artifacts were added;
- run the smallest relevant correctness checks;
- expand checks before the commit when shared interfaces, dependency changes, cross-component behavior or another risk requires it;
- verify the commit message describes exactly one concern.

Do not run the entire workspace gate, documentation tests, rendering smokes or other expensive checks after every small commit by default. During iteration, select tests for the changed behavior and affected packages, including dependent packages when needed. For documentation-only changes, check the changed text and applicable lightweight policy/diff checks; run a documentation build or other specific check when the content requires it. Do not rerun unchanged code checks solely for a later documentation or handover commit.

Before completing a substantive code batch, run the applicable broader local gate, normally `scripts/check-local.sh`, and the relevant rendering or performance checks for the change. Run documentation tests at this integration point or earlier when Rust documentation examples change. A focused run does not replace those checks. Reuse a prior result only if subsequent changes cannot affect its scope; rerun affected checks after relevant changes. Record each check actually run, its result, and any required check not run or deferred, without claiming unverified coverage. Explicit user or higher-priority requirements for a particular check still apply.

Use `<area>: <imperative summary>` style unless an existing repository convention supersedes it.

### 5.3 Never hide broken intermediate work

Do not commit a known regression merely because a later planned commit will fix it, unless the intermediate commit is itself non-user-facing scaffolding and remains build/test-correct.

Every commit should be safely reviewable and reversible.

---

## 6. Continuous autonomous execution and blockers

### Continue without asking for approval when

- choosing internal names or module boundaries consistent with architecture;
- adding tests/fixtures/benchmarks;
- correcting compilation/lint/test failures caused by the agent’s own work;
- refactoring locally to enable the assigned feature while preserving behavior;
- splitting work into additional atomic commits;
- investigating rendering differences;
- profiling or instrumenting locally;
- implementing the next sub-phase required by the same bounded target;
- updating documentation and handover notes.

### Genuine blockers include

- credentials, signing identities, paid services or private resources unavailable to the agent;
- an irreversible product/security/legal choice with no established project policy;
- destructive action against user data or published/shared history;
- required macOS/hardware/runtime verification that cannot be substituted and where further behavior change would be unsafe without it;
- contradictory authoritative requirements that materially affect implementation;
- a licensing question that would require legal/product choice;
- repository permissions preventing required writes.

When blocked, do all safe independent work first. Then document the blocker precisely in `NEXT_AGENT_PLAN.md`, including what evidence or decision would unblock it.

---

## 7. Architecture invariants

These are long-lived boundaries. Extend them; do not casually collapse them.

### Foundation

- compact stable identities and general low-level primitives;
- no browser-policy dependencies;
- avoid high-cardinality pointer-heavy ownership graphs when compact arenas work.

### DOM / HTML

- parsing and DOM ownership remain separable;
- document node storage remains compact and inspectable;
- malformed input handling must be deterministic and increasingly standards-compatible;
- untrusted nesting depth must not create uncontrolled native-stack risk.

### Style

- syntax/parsing, selector matching, cascade/computed values and invalidation metadata are conceptually separate;
- style storage must support future incremental invalidation;
- avoid allocating repeated strings/values per element when interning/indexing can be proven beneficial.

### Layout

- layout consumes styled document state and emits explicit layout/fragments;
- algorithms must be independently testable;
- preserve a path toward dirty-subtree/incremental recomputation;
- avoid recursively trusting document depth.

### Paint / scene

- layout output is converted to backend-neutral display/scene data;
- scene resources have explicit ownership and trimming/reuse behavior;
- paint ordering and clipping semantics are deterministic;
- future damage tracking must not require rewriting DOM/layout ownership.

### GPU

- renderer consumes backend-neutral scene commands/resources;
- GPU resource lifetime, uploads and submissions must be observable/accountable;
- engine crates must not depend directly on Metal/Cocoa/Win32/X11/Wayland details.

### Platform

- unsafe FFI and OS-specific behavior are isolated behind safe contracts;
- macOS is the only platform that may currently be claimed runtime-verified;
- Windows/Linux architecture may be designed by studying established Rust frameworks, but claims of working support require actual verification on those systems.

### Networking / storage

- streaming and backpressure are explicit;
- caches have budgets/eviction;
- privacy/security boundaries are designed into ownership, not bolted on later;
- network I/O must not force renderer-thread blocking.

### JavaScript / WebIDL

- parser/compiler/bytecode/VM/GC/WebIDL/DOM bindings remain separable;
- GC behavior must be measurable and bounded by explicit scheduling policies;
- JS execution must integrate with browser task/microtask/event-loop semantics rather than inventing ad hoc callbacks.

### Browser application

- browser chrome and web content rendering are separate layers;
- tab/session/history/bookmark state has explicit persistence ownership;
- background tabs have lifecycle and memory-budget policies;
- browser UI must not contaminate web layout/style semantics.

---

## 8. Performance and memory decision protocol

Performance and memory are correctness dimensions for Acrolium.

For a major data-structure or hot-path change, record when measurable:

- workload/fixture;
- build profile;
- hardware/OS;
- wall/CPU time;
- allocation count/bytes if available;
- retained capacity/RSS or another relevant memory measure;
- number of parsed nodes/styled nodes/layout fragments/paint commands/GPU uploads as appropriate;
- before result;
- after result;
- variance/repetition notes.

### Acceptance rule

Prefer a change when it is a Pareto improvement or when a tradeoff is explicitly required for correctness/compatibility and its cost is understood.

Reject or redesign changes that achieve speed by introducing:

- unbounded memory retention;
- unsafe races/lifetime assumptions;
- nondeterministic output;
- skipped correctness work;
- stale-cache hazards;
- excessive architectural coupling;
- hard-to-reproduce timing dependencies.

Likewise, reject memory reductions that cause severe CPU/GPU churn, latency spikes or repeated expensive recomputation without evidence that the tradeoff is worthwhile.

### Hot-path presumption

In frame/layout/style/parser hot paths, question every:

- allocation;
- clone;
- reference-count operation;
- hash lookup;
- virtual/dynamic dispatch;
- Unicode/string re-scan;
- buffer growth;
- GPU upload;
- synchronization point.

Do not remove these blindly. Remove or restructure them only when semantics remain correct and evidence supports the change.

---

## 9. Rendering-specific verification

Rendering work must remain observable from the earliest phase.

For rendering changes, maintain deterministic fixtures that can eventually support:

- DOM dumps;
- computed-style dumps;
- fragment/layout dumps;
- display-list/scene dumps;
- screenshots/offscreen captures;
- pixel or perceptual comparisons;
- damage/invalidation traces;
- GPU upload/resource traces.

When screenshot capability exists, agents should use captures to reason about visual defects and compare before/after output. A screenshot difference is evidence to investigate, not automatically a new golden image.

Prefer small fixtures isolating one behavior plus larger representative pages for interaction effects.

---

## 10. Testing strategy by layer

### Foundation/geometry

- type-size/layout assertions where memory packing matters;
- arithmetic/edge behavior;
- ID exhaustion/error behavior.

### DOM/HTML

- tokenizer states and malformed syntax;
- tree-construction fixtures;
- deep nesting stress;
- entity/encoding behavior as implemented;
- mutation/link invariants.

### CSS/style

- token/value/parser fixtures;
- selector matching;
- cascade precedence;
- inheritance/custom properties;
- invalidation dependency tests.

### Layout

- one feature per deterministic fixture;
- geometry assertions/dumps;
- deep-tree safety;
- percentage/intrinsic/min/max edge cases;
- dedicated flex/grid/table/replaced-element suites when added.

### Paint/scene/GPU

- command ordering;
- clipping/transforms;
- stable scene/resource IDs;
- retained-resource reuse and eviction;
- capture/screenshot comparison;
- resize/device-scale behavior.

### Networking/storage

- deterministic local/mock protocol tests;
- redirect/cache/cookie semantics;
- streaming/backpressure;
- limits and cancellation;
- persistence corruption/recovery.

### JavaScript/Web APIs

- parser/compiler unit tests;
- VM semantic tests;
- GC reachability/stress tests;
- task/microtask ordering;
- DOM binding lifetime tests;
- staged web-platform compatibility cases.

### Browser UI

- tab/session state model tests;
- navigation/history invariants;
- persistence round trips;
- background lifecycle/memory tests;
- keyboard/accessibility behavior.

---

## 11. Dependency policy

The project should stay deliberate about dependencies.

Before adding a dependency, determine:

- why an internal implementation is not appropriate;
- runtime/startup/memory effect;
- transitive dependency cost;
- unsafe code footprint;
- maintenance/security posture;
- platform implications;
- whether it creates a permanent architectural dependency.

GPUI and egui are source references for understanding cross-platform Rust application/GPU architecture only. Do not depend on them at runtime and do not copy, mechanically translate, lightly rewrite or preserve their private implementation structure/naming.

For browser behavior, prefer standards/specifications and independently designed Acrolium abstractions.

---

## 12. Unsafe code and platform boundaries

Engine crates should remain safe Rust.

Unsafe code is allowed only where unavoidable for platform/FFI/GPU integration and must satisfy all of the following:

- minimal lexical scope;
- explicit `// SAFETY:` argument stating required invariants;
- safe wrapper API exposed to the rest of the project;
- ownership/lifetime/threading contract documented;
- relevant tests where executable;
- no reliance on undocumented temporary lifetimes;
- no spreading raw handles/pointers through engine layers.

A performance claim is not sufficient reason to introduce unsafe code when a safe design is competitive and stable.

---

## 13. CI, automation and PR rules

Hosted CI is intentionally prohibited unless a user explicitly authorizes it.

Agents must not add `.github/workflows/`, external CI configuration, automated cloud benchmark jobs or similar hosted execution merely for convenience.

Use local scripts, deterministic fixtures and future repository-owned developer commands.

Agents must not create a new PR without explicit human instruction.

If working on a branch already associated with an authorized PR, normal commits to that branch may continue when they are part of the assigned task. Do not create follow-up PRs automatically.

---

## 14. Detailed capability roadmap

Phases below are ordered by dependency, but independent preparation may happen in parallel when contracts are stable. Treat them as one continuous program, not checkpoints that require human permission.

### Phase 0 — repository and invariant bootstrap

Target:

- workspace and crate boundaries;
- agent/commit/no-CI contracts;
- compact IDs, geometry and ownership primitives;
- deterministic local verification entry points.

Exit evidence:

- repository structure is coherent;
- core primitives have tests/assertions;
- no accidental hosted CI;
- next work is bounded by explicit architecture contracts.

### Phase 1 — durable minimal HTML renderer

Target:

- progressively standards-shaped HTML tokenizer and tree builder;
- DOM invariants/mutation model;
- UA style baseline;
- minimal block/inline flow;
- text measurement contract;
- paint/display-list generation;
- deterministic fixture/dump tooling.

Important invariant:

Do not build a disposable “demo parser/renderer” that must be replaced wholesale. Grow state machines and algorithms behind durable contracts.

Exit evidence:

- representative simple HTML documents parse/render deterministically;
- malformed inputs fail/recover deterministically;
- deeply nested documents do not overflow native recursion in controlled paths;
- DOM/style/layout/paint outputs are inspectable.

### Phase 2 — macOS native window and Metal substrate

Target:

- app/event-loop and window lifecycle;
- native surface/device setup;
- Metal command submission;
- retained scene upload path;
- clipping/transforms/scissor/viewport;
- resize/device-scale handling;
- deterministic surface capture;
- resource lifetime/accounting.

Invariant:

Platform/Metal details remain isolated behind platform/GPU contracts.

Exit evidence:

- local macOS window displays deterministic fixture output;
- captures compare with expected rendering;
- resize/scale/resource cleanup verified;
- per-frame allocations/uploads are measurable.

### Phase 3 — production text and image foundations

Target:

- font discovery and fallback;
- shaping and glyph positioning;
- Unicode segmentation, bidi and line breaking;
- glyph raster/cache/atlas policy;
- image decode/resource lifecycle;
- intrinsic sizing/replaced-content contracts.

Invariant:

Caches are bounded and observable; text identity/ranges avoid needless copying.

Exit evidence:

- multilingual fixtures;
- deterministic shaping/layout data;
- cache reuse/eviction tests;
- image lifetime and decode failure tests.

### Phase 4 — CSS syntax and cascade

Target:

- tokenizer/parser;
- declarations and values;
- selector engine;
- specificity/origins/layers/importance;
- inheritance;
- custom properties;
- units/colors/functions;
- computed-value model;
- invalidation metadata designed from the start.

Invariant:

Full restyle must not be baked so deeply into APIs that future incremental invalidation requires architectural replacement.

Exit evidence:

- deterministic cascade fixtures;
- selector/cascade correctness suites;
- memory behavior characterized on many-node documents.

### Phase 5 — modern layout

Target:

- block/inline formatting contexts;
- whitespace/line boxes;
- margin collapsing;
- floats/clear;
- relative/absolute/fixed/sticky positioning;
- overflow/scroll containers;
- flexbox;
- grid;
- tables;
- replaced elements/aspect ratios;
- fragmentation foundations.

Invariant:

Each major layout algorithm owns isolated tests and does not encode unrelated platform/rendering policy.

Exit evidence:

- dedicated fixture corpus per algorithm;
- cross-feature regression pages;
- benchmark baselines for large/degenerate cases.

### Phase 6 — URL, networking, loading and navigation

Target:

- URL parsing/resolution;
- HTTP semantics and TLS integration strategy;
- streaming response bodies;
- redirects;
- resource scheduler/priorities;
- cookies;
- HTTP cache;
- document navigation lifecycle;
- cancellation/backpressure;
- downloads;
- initial storage partitioning boundaries.

Invariant:

Renderer/event threads do not block on network I/O; buffers/caches are explicitly bounded.

Exit evidence:

- deterministic local-server/mock suites;
- redirect/cache/cookie tests;
- cancellation and slow-stream memory tests.

### Phase 7 — JavaScript engine, WebIDL and browser event loop

Target:

- ECMAScript parser/compiler/bytecode or equivalent execution representation;
- VM/runtime values;
- garbage collector with measurable heap behavior;
- exceptions/prototypes/functions/closures/modules as staged;
- browser task/microtask model;
- DOM bindings;
- bounded trusted-fixture event callbacks as a staged precursor to general event dispatch;
- WebIDL conversion/binding generation strategy;
- staged essential Web APIs.

Invariant:

VM core, GC, browser scheduling and DOM/WebIDL bindings remain separable.

Exit evidence:

- semantic suites;
- GC stress/reachability tests;
- deterministic microtask/task ordering;
- DOM binding lifetime correctness;
- event-listener generation, cap and dispatch behavior.

### Phase 8 — incremental style/layout/paint and compositor work

Target:

- document mutation/version tracking;
- selector dependency maps;
- style invalidation;
- layout dirty propagation;
- paint damage;
- retained-scene diffs;
- GPU resource/upload reuse;
- scroll fast paths;
- animation/compositor foundations.

Invariant:

Optimization must produce equivalent output to full recomputation for supported behavior.

Exit evidence:

- tests compare incremental result against clean full rebuild;
- benchmarks demonstrate reduced work on representative mutations;
- no stale rendering after mutation/scroll/resize.

### Phase 9 — browser application shell

Target:

- windows/tabs/vertical tabs;
- address/search entry;
- back/forward/reload/stop;
- history;
- bookmarks;
- downloads UI/model;
- settings;
- permissions/site information;
- session restore;
- profile/site-data ownership;
- background tab lifecycle.

Invariant:

Browser chrome is separate from web-content engine semantics, and background state has explicit memory budgets.

Exit evidence:

- deterministic model tests;
- persistence round trips;
- tab-scale/background-memory measurements.

### Phase 10 — security and process architecture

Target:

- origin/site isolation model;
- process/sandbox model;
- IPC schema and validation;
- permissions;
- CSP/CORS/mixed content/referrer/security policies;
- certificate state/UI contracts;
- crash containment/recovery;
- parser/decoder hardening and fuzz targets.

Invariant:

Untrusted content must not obtain ambient authority through convenience APIs.

Exit evidence:

- threat-model documentation;
- negative security tests;
- IPC validation tests;
- fuzzing/replay inputs where tooling is available.

### Phase 11 — accessibility and developer tooling

Target:

- accessibility tree;
- focus/keyboard semantics;
- macOS accessibility bridge;
- inspector;
- console;
- network view;
- performance/memory tooling;
- debugging protocol architecture.

Invariant:

Observability should reuse engine instrumentation rather than introduce heavy always-on logging allocations.

### Phase 12 — compatibility, resilience and release hardening

Target:

- broaden web-platform corpus;
- long-session stability;
- memory leak/retention hunts;
- many-tab workloads;
- startup and interaction latency;
- representative real-site suites;
- crash recovery;
- packaging/update architecture;
- Windows/Linux implementation and verification when those environments become available.

Invariant:

Do not trade long-session stability for attractive short benchmark results.

---

## 15. Parallel-agent work rules

The architecture should allow contributors/agents to work concurrently without needless conflict.

To enable parallelism:

- define interfaces before splitting work;
- assign ownership by crate/subsystem/fixture set;
- avoid broad mechanical rewrites touching many unrelated crates;
- add behavior through narrow modules rather than central mega-files;
- do not change shared public contracts casually while another workstream depends on them;
- when a shared contract must change, make that change an atomic commit first and document downstream adjustments;
- keep test fixtures close to their subsystem;
- prefer additive staged APIs over simultaneous repository-wide rewrites.

A parallelization opportunity is not a reason to duplicate infrastructure or create conflicting abstractions.

---

## 16. What agents must not do

Do not:

- ask the user for routine implementation choices;
- pause at every roadmap phase for approval;
- create a new PR without explicit permission;
- add CI without explicit permission;
- claim Windows/Linux/macOS/runtime behavior that was not tested;
- claim a benchmark improvement without measurement;
- update expected screenshots/goldens to hide unexplained rendering differences;
- add unbounded caches;
- retain large buffers forever merely to avoid one later allocation;
- optimize by weakening correctness or safety;
- introduce broad unsafe code into engine crates;
- copy GPUI/egui implementation code;
- rewrite working layers wholesale when they can be extended cleanly;
- mix unrelated cleanup into behavior commits;
- leave the next agent without a handover plan.

---

## 17. Completion criteria for any assigned target

A target is complete only when:

1. the stated end condition is met;
2. all relevant invariants still hold;
3. intended behavior has evidence at the strongest available proof level;
4. before/after differences are understood;
5. no known unexpected regression remains hidden;
6. performance/memory consequences were considered and measured where material and possible;
7. changes are split into coherent commits;
8. documentation/contracts are updated where behavior or architecture changed;
9. no unauthorized CI or new PR was introduced;
10. `/docs/agents/NEXT_AGENT_PLAN.md` has been updated and committed.

---

## 18. Current repository continuation order

At the time this master plan was introduced, Acrolium already had the initial workspace, compact IDs/DOM, small HTML parser, basic style/layout/paint CPU pipeline, retained scene boundary, platform/GPU contracts, local verification scripts and architecture notes on the active bootstrap branch.

The next agent must inspect current history rather than assuming those implementations compile or are complete.

Recommended continuation priority is:

1. obtain the strongest available compile/test evidence for the current workspace before adding behavior;
2. fix only verified compile/test/lint defects in atomic commits;
3. strengthen deterministic DOM/HTML/style/layout/paint fixtures and dumps;
4. grow Phase 1 standards behavior behind the existing durable boundaries;
5. only then begin macOS-native runtime code when a macOS environment can verify window/Metal behavior;
6. continue through later phases without artificial approval pauses when their prerequisites are genuinely ready.

If runtime tooling remains unavailable, prefer additional specification, fixture, invariant and backend-neutral work that can be robustly reasoned about. Do not write unverified platform FFI merely to appear to advance the roadmap.

---

## 19. Mandatory handover format

`/docs/agents/NEXT_AGENT_PLAN.md` should use the following structure:

```markdown
# Next Agent Plan

## Repository state
- Branch:
- Existing PR (if any):
- Head commit:

## Target pursued
...

## Completed
- ...

## Commits created
- `<sha>` — ...

## Verification actually performed
- command/check — result

## Verification not performed
- check — reason it could not be run

## Before/after observations
- ...

## Known limitations / risks
- ...

## Why this agent stopped
- completed target | genuine blocker | proof environment exhausted
- details: ...

## Next bounded target
...

## Invariants to preserve
- ...

## Recommended first actions
1. ...

## Do not assume
- ...

## PR / CI constraints
- Do not create a new PR without explicit human instruction.
- Do not add hosted CI without explicit human instruction.
```

The handover should be factual, concise enough to scan, but complete enough for immediate continuation.

---

## 20. Final operating principle

Acrolium should advance by accumulating verified capability, not by accumulating code.

The preferred agent behavior is therefore:

**bound the target → inspect the baseline → define invariants → make the smallest proven change → compare before/after → check performance/memory consequences → commit atomically → repeat continuously → leave an exact handover.**

That loop applies from the smallest parser fix to the eventual browser process architecture.
