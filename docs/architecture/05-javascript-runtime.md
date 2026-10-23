# JavaScript runtime decision

Status: `rquickjs` is the candidate for a trusted-fixture prototype. This is not approval to execute third-party page scripts.

## Target and constraints

The language target is ECMA-262, 17th edition (ECMAScript 2026). A runtime choice must keep language execution, DOM/WebIDL bindings, browser task scheduling and page ownership separable. It must also provide enforceable execution and memory limits before it is connected to interactive page content. The workspace currently declares Rust 1.85 as its minimum supported version.

## Candidate comparison

| Candidate | Useful evidence | Unresolved cost or gap |
| --- | --- | --- |
| Boa 0.22.0 | Embeddable Rust engine; upstream reports support for more than 90% of the latest ECMAScript specification; MIT or Unlicense. Its public `RuntimeLimits` API exposes loop-iteration, stack and recursion limits. | The public API reviewed here does not document a heap limit or wall-clock interruption. Boa 0.22.0 requires Rust 1.91, which exceeds this workspace's declared minimum. The “more than 90%” statement is not an ES2026 conformance result. |
| `rquickjs` 0.14.0 / QuickJS-NG 0.16.2 | Safe high-level Rust bindings; MIT; the runtime API exposes memory, stack and interrupt limits. The published build includes QuickJS-NG 0.16.2 and ships bindings for macOS arm64. The engine exposes small, separately created runtime/context owners. | The wrapper requires Rust 1.87 and compiles embedded C. It trails the current QuickJS-NG 0.17 release. The wrapper's overview still describes QuickJS as supporting ES2020, while QuickJS-NG says it aims at the latest ECMAScript edition; neither claim establishes ES2026 conformance. The C engine and Rust bindings remain a native attack surface. |

Primary references: [ECMA-262 edition 17](https://ecma-international.org/publications-and-standards/standards/ecma-262/), [Boa project and license](https://github.com/boa-dev/boa), [Boa runtime limits](https://docs.rs/boa_engine/latest/boa_engine/vm/struct.RuntimeLimits.html), [`rquickjs` 0.14.0 overview](https://docs.rs/crate/rquickjs/0.14.0), [`rquickjs` runtime limits](https://docs.rs/rquickjs/0.14.0/rquickjs/struct.Runtime.html), [QuickJS-NG release history](https://github.com/quickjs-ng/quickjs/releases).

## Decision and limits

Prototype against `rquickjs` because the reviewed API exposes the three controls needed to begin bounded execution: engine memory allocation, maximum stack size and an interrupt callback. Use the default libc-backed allocator: the crate documents that `set_memory_limit` is a no-op with its `rust-alloc` feature or a custom allocator. Pin the engine and wrapper versions, test the actual configured quotas, and report binary size and startup cost before accepting its footprint.

The prototype must remain behind a narrow `acro-script` boundary and run on a dedicated owner thread. Keep OS, filesystem, unrestricted network, native module loading and user data unavailable to JavaScript. Add only the trusted fixture APIs required for the next vertical slice. Treat the runtime's allocator limit as an engine-heap limit, not a process-memory limit; host bindings and runtime overhead remain separately owned.

This choice does not authorize arbitrary external script execution. The QuickJS-NG C engine can contain engine-level defects reachable from script input, and an in-process interrupt or heap cap is not a process security boundary. Keep scripts from network pages disabled until Acrolium has a reviewed isolation boundary, origin/resource policy, enforceable process-level budgets and adversarial testing. Do not deserialize untrusted engine bytecode.

Before claiming ES2026 support, pin the Test262 revision and record per-feature results for the required language surface, including the 2026 additions. Engine project summaries and spec-version labels are not substitutes for that evidence. The current workspace MSRV is 1.85; a later `rquickjs` integration must make its Rust 1.87 requirement explicit and test the chosen minimum version rather than silently changing the declared floor.

## Next implementation slice

Add a minimal `acro-script` runtime wrapper with no DOM bindings or network module loader. Deterministic tests should prove ordinary evaluation, a loop interrupted at its budget, stack-limit failure, memory-limit failure and runtime teardown. The wrapper should own one runtime per execution worker, keep limits explicit in its configuration, and expose typed errors without leaking engine handles into DOM, layout, paint or platform crates. Do not integrate scripts into navigation or user pages in this slice.
