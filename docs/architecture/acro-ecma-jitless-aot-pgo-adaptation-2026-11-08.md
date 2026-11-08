# Acro-ECMA: JITless AOT/PGO/adaptive-interpreter decision (2026-11-08)

Status: source-level architecture decision and experiment plan; **not** a claim of implemented adaptive tiers or measured PGO benefit.
Source: user-provided `js-engine-g03.md`, A35 benchmark and terminal log, and PR #19 source at `7e817d80` plus A35 format/warning fixes.
Scope: the pure-Rust `crates/acro-ecma` engine only. Do not create a new PR, switch `acro-script` from QuickJS-NG, enable hosted CI, or add unsafe Rust.

## 2026-11-08 follow-through: opt-in PGO training and broader benchmark coverage

**Implementation status:** The first **build-time-only** G03 experiment is now available on PR #19. Commit `05b470b1` adds an Acro-only `crates/acro-ecma/examples/pgo_train.rs` executable with twelve distinct representative workloads spanning calls, retained/ephemeral captures, monomorphic/polymorphic objects, constructors, dense and typed arrays, JSON/strings, RegExp churn, inherited properties, Promise jobs and proxy fallbacks. It uses bounded `Runtime::eval` calls and contains **no QuickJS oracle invocation**. Commit `03d23028` adds `scripts/acro-ecma-pgo.sh`: an explicit local-only three-build baseline/instrumented/PGO experiment with isolated target/profile directories, host-target detection, toolchain-local `llvm-profdata`, raw-profile presence check and `-pgo-warn-missing-function`. The normal production/release build is unchanged. Run it with `bash scripts/acro-ecma-pgo.sh` after `rustup component add llvm-tools-preview` if needed; it prints the baseline and trained binaries for independent paired comparison.

Commit `02165ac0` adds **two new oracle differential workloads** to the existing shared benchmark table: `polymorphic_named_reads` (three distinct receiver shapes at one named lookup site) and `retained_nested_closures` (captured values across multiple retained closure levels). The existing small-size `tests/workloads.rs` executes every listed program against QuickJS with a budget. The standard parity benchmark therefore expects **181 selected cases** (170 differential + 11 workloads) rather than A35's 179, assuming each new case passes. Compare all nine unchanged workload labels with A35 independently; the expanded suite changes aggregate composition.

**Verification boundary:** The new shell script passed `bash -n` and the files were source-reviewed. This environment has no installed Rust compiler, so the training executable, new oracle cases, and actual PGO linker/profile workflow have **not** yet been compiled, executed or performance-measured. PGO is deliberately opt-in. A clang-style G03 codegen pipeline, generic dispatch rewrite, PIC state expansion, lazy cache or new GC generation is **not** claimed implemented. Those runtime changes must first earn their memory, GC and branch-overhead budget with A36/profile evidence. In particular, current A35 property access already outperforms QuickJS, while call/retained-closure gaps remain.

**Next evidence gate:** `cargo fmt -p acro-ecma -- --check`, `cargo check -p acro-ecma --all-targets`, library and integration tests including `--test workloads`, full selected parity run, then one A36 report with `--samples 11 --profile-phases`. Only after the unprofiled source is green, execute the opt-in PGO script; compare baseline and PGO builds on **held-out** parity scripts and record cold/warm medians, tails, binary size, memory and any unexpected negative effects. If PGO or cache training is unrepresentative, do not ship it. A feedback/PIC redesign remains a separate change requiring the contracts below.

## 1. Architectural decision

**Adopt a JITless hybrid in measured stages:** Rust/LLVM build-time AOT and optional PGO; immutable or prevalidated bytecode; cheap generic execution by default; bounded, GC-aware per-site feedback; precompiled guarded handlers and only profitable superinstructions. Retain the generic operation and current frame/exception machinery as the sole semantic authority. Never compile page JavaScript to executable memory.

This preserves Acrolium's no-runtime-JIT and clean-room requirements. The proposal's C++/Clang commands are **illustrative only**; this project's implementation is Rust and must use `rustc`/Cargo's documented PGO flags. No code-layout, compiler-flag, cache or collector change is justified solely by a broad architectural analogy.

## 2. Source-evidence matrix

| Proposal from G03 | PR #19 source reality | Decision | Why |
| --- | --- | --- | --- |
| AOT native interpreter/handlers | The Rust release binary already compiles `vm.rs`, `ops.rs`, built-ins and `regexp.rs` to machine code; it does not JIT script | Keep | Already provides release-time AOT; no handler generator required for correctness |
| LLVM instrumentation PGO | No dedicated Acro-only training pipeline or profile comparison in the reviewed branch | **P0 experiment** | Native call/dispatch/heap code has long-lived hot branches; no runtime-semantic change, but profile bias or code-size increase can lose |
| Register/accumulator bytecode | `Instr` is eight bytes, `Code::instrs` boxed, `Vm::dispatch` maintains accumulator and register windows | Keep | Rewriting the value/frame model would risk GC and OOM for limited demonstrated value |
| Bytecode verifier and persistent cache | Compiler-generated bytecode uses checked operands/PC; no independently versioned persistent bytecode cache is shipped | **P1 before caching** | A future untrusted/reused cache needs version, operand, frame, branch, handler and source-context validation before execution |
| Cold/warm/hot adaptive tiers | Monomorphic IC feedback exists; load/store and arithmetic fusion happens at compile time; `FrameEntry` is cached by Code. There is **no complete threshold-driven 3-tier controller** | **P1 bounded feedback tier** | Separate immutable instruction stream from runtime hints; do not falsely describe current static fusion as hot-code tiering |
| Monomorphic/polymorphic/megamorphic IC | `Vm::feedback: Vec<Vec<Ic>>` stores one guarded entry per site; getters and setters use one receiver shape, with restricted prototype holder guards and GC weak forwarding | **P1 lazy 2–4-way PIC** | Useful for multi-shape React/Vue-like sites, but four records everywhere multiply retained native memory |
| Guarded arithmetic quickening | Fused `LdarArith` tests both numeric tags and falls back to full ECMAScript coercion; standalone numeric fast branches exist | Keep; measure adaptive side table | Do not introduce an extra dispatch/feedback read for numeric loops without a proven net gain |
| Precompiled superinstructions | `fuse_load_store` retains every PC and branch target; `LdarStar`, `LdarArith`, immediate-to-register and compare-branch exist | **P2 measured extensions** | More fusions may bloat dispatch and hurt I-cache; preserve exception PC and loop ticks |
| Direct-threaded dispatch | Portable safe-Rust `match instr` dispatcher | Defer | GNU computed-goto labels are not a portable, safe-Rust primitive. A C shim or unsafe extension conflicts with crate policy; measure alternative safe dispatch layouts first |
| Lazy parser and bytecode cache | Parsing/compilation eager today; no versioned cross-navigation cache | **P2 only with conformance** | Early syntax/early-error checks, source semantics, realm/security partition and memory budgets make this a separate feature |
| Generational/incremental GC | Stop-the-world mark-compact with exact root forwarding, internal weak references and explicit GC safepoints; no generational write barriers | **P3 research** | Must account for barrier cost on every property/env/element update, OOM, weak refs/finalization and peak RSS; no benchmark proof yet |
| JITless RegExp/Wasm | RegExp uses an interpreted compiled tree/shortcut; an independently verified Wasm interpreter and full host contract are outside this crate | Keep RegExp JITless; scope Wasm separately | Full browser readiness depends on E0/E6 host integration and Wasm, not interpreter throughput alone |
| Single generated opcode/handler DSL | Hand-maintained `Instr` variants and dispatcher | Defer | Generator complexity and generated code size only pay off after a failing consistency proof or several new adaptive variants |

The current single-site IC checks a receiver shape and, for a one-step prototype hit, the exact holder and its shape; its holder index is weakly forwarded or invalidated by compacting GC. A multi-case cache must preserve **all** those guards and use a bounded, charged side allocation. Shapes never being reclaimed is not by itself a general invalidation protocol for prototype mutation or receiver extensibility.

## 3. What A35 actually shows

The attached macOS A35 run on the preceding code reports 179/179 selected parity passes; `cargo check --all-targets`, 105 lib tests, 2 RegExp-cache tests, 6 weak-GC tests, 5 closure-retention tests, 13 parity-example tests and release compilation all passed. The log separately reports one `rustfmt` hunk in `vm.rs` and one newly unused `initialize_closure_function` method; those defects were repaired in commits `2c29017e` and `febc195d` respectively. The earlier six `test262.rs` dead-code warnings are unchanged.

| A35 workload | Acro ms | QuickJS-NG ms | QuickJS/Acro | Interpretation |
| --- | ---: | ---: | ---: | --- |
| Recursive Fibonacci | 11.098 | 7.804 | 0.70× | Script call/return and dispatch remain main gap |
| Retained closures | 36.059 | 27.632 | 0.77× | Captures, closure allocation and heap pressure remain main gap |
| One-shot closures | 11.378 | 13.919 | 1.22× | Fast ephemeral closure path already competitive |
| RegExp churn | 1.084 | 0.839 | 0.77× | Short literal programs still carry constructor/cache work |
| Array push/sum | 19.965 | 21.190 | 1.06× | Guarded dense-array path should be preserved |
| Arithmetic | 78.668 | 85.795 | 1.09× | No evidence for wholesale arithmetic representation rewrite |
| Property access | 42.426 | 52.310 | 1.23× | Monomorphic IC already beats oracle here |
| Constructors | 58.487 | 67.913 | 1.16× | Preserve compact object/shape advantage |
| String building | 0.903 | 1.658 | 1.84× | Preserve rope implementation |

These are isolated workload medians, not representative end-to-end web workloads, and cannot establish that the latest commits improved runtime. Separate A34 and A35 runs are not a balanced A/B experiment. Native memory categories in the HTML are partial, not peak RSS. Full Test262 and browser host readiness remain unverified.

## 4. P0: opt-in Rust/LLVM PGO experiment

Rust's official PGO workflow is instrumentation -> representative training -> `llvm-profdata merge` -> same-toolchain optimized compilation with `-Cprofile-use`. It supports build-time optimization only; the runtime never generates executable code. See https://doc.rust-lang.org/rustc/profile-guided-optimization.html and https://doc.rust-lang.org/cargo/reference/profiles.html .

Implement behind an **explicit local-only experiment**, without changing default release flags or introducing CI. Use the same Rust toolchain, target triple, Cargo profiles, link settings and source revision for baseline, instrumented and PGO builds; isolate target directories and ensure `-Cprofile-*` flags reach the Acro crate. For example, on a Rust host after selecting a real target triple and absolute paths:

~~~bash
# Run outside the normal shipped build; do not reuse stale raw profiles.
# Set ACRO_PGO_TARGET to the machine's actual Rust target triple.
ACRO_PGO_RAW="$(pwd)/target/acro-pgo-raw"
ACRO_PGO_DATA="$(pwd)/target/acro-pgo.profdata"
CARGO_TARGET_DIR=target/acro-pgo-trained \
  RUSTFLAGS="-Cprofile-generate=$ACRO_PGO_RAW" \
  cargo build --release -p acro-ecma --example parity_bench --target "$ACRO_PGO_TARGET"

# Run a deliberately balanced Acro-only training driver here. Do not train
# exclusively on Fibonacci or the QuickJS-oracle comparison harness.
# Then merge the resulting .profraw files with matching LLVM llvm-profdata:
llvm-profdata merge -o "$ACRO_PGO_DATA" "$ACRO_PGO_RAW"

CARGO_TARGET_DIR=target/acro-pgo-optimized \
  RUSTFLAGS="-Cprofile-use=$ACRO_PGO_DATA -Cllvm-args=-pgo-warn-missing-function" \
  cargo build --release -p acro-ecma --example parity_bench --target "$ACRO_PGO_TARGET"
~~~

The snippet is a proposal, **not a tested script**. A real experiment must include the missing Acro-only workload training executable, platform-specific LLVM tool discovery, and correct target directory paths. Train on startup, closures, deep calls, object polymorphism, arrays, JSON, promises and RegExp with documented weights; hold out different scripts. Compare to ordinary `--release`, `lto = thin` and codegen-unit baselines separately so PGO is not credited for unrelated LTO changes. Check binary size, cold and warm elapsed time, tail latency, heap/RSS and phase timings. Reject a profile that improves one microbenchmark but regresses typical web workloads.

## 5. P1: safe adaptive bytecode and feedback contract

Keep `Rc<Code>` and `Code::instrs: Box<[Instr]>` immutable, including under recursive calls, code reuse, GC and exception unwinding. Put any adaptive state in a separately charged table indexed by (live code generation, bytecode PC/feedback slot). Never modify native executable pages.

- Start cold with existing `match` dispatch and monomorphic IC. Use a saturating invocation/backedge counter with a bounded, infrequent sampling cadence.
- On repeated stable observations, allow a tiny fixed set of precompiled hint IDs such as `NumberAdd`, `NumberCompareBranch` or `PackedArrayAccess`. A handler **always** tests current operand tags, receiver shape, prototype/holder guards and array invariants before any observable effect.
- A failed guard executes the ordinary opcode *once* from exactly the same semantic PC, preserving evaluation order, user calls, exception handler ownership, negative zero, NaN, BigInt and string coercion. Guard misses saturate and may disable the hint; no deopt frame repair is required because the canonical interpreter frame never changed.
- Shared `Code` must not imply shared receiver-specific feedback across distinct contexts where realm/security isolation matters. Code-slot reuse increments a generation or clears hints; no hint may hold a raw heap index unless it participates in `VmRoots::forward_weak` or equivalent invalidation. A hint that has only a primitive tag or instruction ID needs no GC tracing.
- Account for feedback vector capacity and all speculative cache entries through the engine's exact native-memory budget. Allocation refusal leaves the opcode generic; no `Vec::push` unchecked under untrusted input. Retire feedback with dead code; cap megamorphic sites and avoid turning cold-code metadata into a permanent heap tax.
- Use the already preserved source PC/handler table for exceptions, loop ticks and async/yield. New fused patterns require differential tests where the suffix is a direct branch target, a handler boundary, a throw point, or a GC safepoint.

The first measurable experiment should be an **optional feedback counter only**, recorded outside timed loops, to determine whether hot sites are stable enough to merit a new branch. If the instrumentation overhead exceeds predicted saved dispatches, retain the current static fusion.

## 6. P1: polymorphic inline caches only when observed

Do not widen every `Ic` from one case to four: monomorphic property access already has a 1.23× oracle ratio in A35, and four cases increase resident metadata and guard cost. Instead retain its compact inline record and allocate a 2-entry then at most 4-entry overflow vector **only** after demonstrably different, safe receiver shapes appear at one site. Per-case guards must include receiver shape, own-vs-prototype mode, holder identity and holder shape (or an explicit validated prototype-chain version). Accessors, proxies, exotic objects, dynamic setters, non-extensible receivers and longer prototype chains go generic. Invalidation/forwarding must be atomic with mark-compact GC, including weak holder death; allocation failure must leave the single-case generic path correct. Caches may go megamorphic/disabled after bounded misses and must not pin objects alive.

Measure polymorphic React/Vue-like scripts and memory in addition to single-shape object loops. A speedup isolated to the polymorphic cases is not enough if the added cache machinery slows ordinary monomorphic reads or increases peak RSS unacceptably.

## 7. P2/P3 targets, not yet approved as automatic rewrites

1. **Superinstructions:** profile frequent pairs/triples first. Compare total dispatches saved against larger match bodies, instruction-cache misses and compile-time/binary size. Keep fixed eight-byte instruction encoding and every original PC; especially protect branches into a fused suffix, exception table ranges, precise budget ticks and GC.
2. **Lazy parsing and bytecode persistence:** first implement a verifier and versioned encoding with checked instruction operands, branch targets, handler spans, constant indices, frame bounds and recursion. Reject incompatible versions, flags, security partitions and insufficient memory. Preserve syntax/early errors and function identity even when bodies are deferred; add repeat-navigation benchmarks.
3. **Generational GC:** only after allocation-lifetime and pause/RSS profiles. Audit every field/element/environment/proxy/weak-collection write for old-to-young barriers; specify precise roots, weak-key ephemerons, finalizer/kept-object semantics, moving-ID forwarding and allocation-failure behavior. Maintain current mark-compact as a correctness fallback until stress tests establish equivalence. Do not introduce parallel collection without a concurrency/root protocol.
4. **Host/WebAssembly completeness:** E0/E6 browser APIs, dynamic import, direct eval and a verified JITless Wasm interpreter are separate prerequisite projects. Neither PGO nor a faster bytecode dispatch proves QuickJS-NG replacement readiness.

## 8. Experiment acceptance and handover

Before any runtime-semantic change, write down a target workload, a generic fallback, a fixed upper bound on memory/time complexity and invariants for GC, OOM, `this`, proxies, accessors, exceptions and interrupts. Make one coherent change per commit; run format, all-target check, lib and dedicated integration tests, the pinned Test262 gate, GC/OOM stress and alternating baseline/new A/B. Report medians, tails, geometric mean, binary size and peak RSS, with negative results. Maintain a committed `docs/agents/NEXT_AGENT_PLAN.md` at each handoff.

**Current stop:** A35 errors and warnings discovered in the attached log have a bounded fix; PGO and adaptive tiers are approved only as next *experiments*, not proven improvements or permission to ship a full compiler/collector redesign. The safe no-JIT runtime stays the implementation baseline.
