# `acro-ecma`: Acrolium's pure-Rust ECMAScript engine

Status 2026-11-03: staged engine on branch `claude/acro-ecma-engine-2026-11-03`. It is not yet used by `acro-script`, which still runs the frozen QuickJS-NG engine through `vendor/rquickjs`.

## Decision record

- **Rust only.** Acrolium replaces QuickJS-NG with an Acrolium-owned, clean-room engine written from ECMA-262 and Test262. No code from Boa, Nova, Brimstone, QuickJS or V8. These are architectural references only, consistent with the source-reference rule in `AGENTS.md`. Existing pure-Rust engines were assessed and rejected: each trails QuickJS-NG on throughput, and one relies on unsafe garbage collection.
- **Frozen QuickJS-NG.** `vendor/rquickjs` receives security fixes only until the switch. It is a dev-dependency of `acro-ecma`, used as a differential and benchmark oracle in tests and benches. It must never become a dependency of shipped code.
- **Objectives.** Beat QuickJS-NG on throughput, memory and robustness, and keep the binary small. Architectural changes are allowed; the implementation technique (interpreter tiers, caches, compilation) is chosen by these objectives alone.

## Invariants

- `#![forbid(unsafe_code)]` in the engine crate. No C, no build script, no dependencies.
- Panic-freedom on script input:
  - Heap and register access go through checked lookups that return internal faults.
  - Release builds use `panic = "abort"`, so a panic reachable from script would be a process crash.
- No native recursion proportional to script input:
  - JavaScript-to-JavaScript calls use the VM frame stack.
  - The parser and compiler are bounded by a nesting count (256) and by a native-stack byte guard (768 KiB). Frame sizes differ greatly between debug and release builds, so the count alone is not enough.
  - Collector marking, rope flattening and prototype walks are iterative.
  - The parser builds left-associative chains (`1+1+…`, `a.b.c…`, `f()()…`) without recursion, so expression-tree depth is bounded only by source size. Every pass over expressions must therefore be iterative or stack-guarded: the syntax-tree `Drop`, the free-name, capture and assignment analyses, and binary and logical chain emission use worklists or loops. The remaining recursive emission (member, index and call chains) is stack-guarded and fails as a source error. `tests/deep_nesting.rs` checks this on a 2 MiB thread.
- **Resource limits** are enforced by the engine itself:
  - Heap bytes, counted exactly and incrementally, and checked against a full recount at every collection in debug builds.
  - Register-stack values, frames and native re-entry depth.
  - An instruction-tick budget, a wall-clock deadline, and a cross-thread `TerminateHandle`. The budget counts back-edges and calls, plus native built-in loop work at 64 units (an element visited, or a code unit compared or copied) per tick. Termination and the deadline are checked at every tick refill, during compilation (every 256 steps), and before parsing and running.
  - Interrupts and out-of-memory are uncatchable. Stack exhaustion is a catchable `RangeError`.
- **Staging is explicit.** Syntax outside the supported subset fails before execution with `SourceErrorKind::Unsupported`, never with silent misbehaviour.

## Architecture

| Layer | Module | Notes |
|---|---|---|
| Values | `value.rs` | 8-byte NaN-boxed words; heap handles are 32-bit indices tagged in the quiet-NaN space. |
| Strings | `string.rs`, `heap.rs` | Canonical Latin-1 or UTF-16 storage, so derived equality is JavaScript equality. Concatenations of 64+ units are rope nodes, flattened in place on the first content read. |
| Heap | `heap.rs` | Struct-of-records objects (at most 48 bytes) with shared hidden-class shapes. Property slots and elements live in two contiguous slabs. Objects past 64 properties become dictionaries. |
| Collector | `heap.rs` | Exact mark-compact over all arenas with handle forwarding. Runs only at interpreter safepoints, and is inhibited while native code holds raw values. Compaction keeps bounded growth headroom (50%) so appends stay amortized O(1).  Compiled code is collected too: code with no active frame, live closure or enclosing live code is freed and its slot reused, and eval also collects when the code registered since the last collection exceeds the live amount (at least 1,024 slots). |
| Front end | `lexer.rs`, `parser.rs`, `ast.rs` | Hand-written lexer and recursive-descent parser with automatic semicolon insertion and deterministic error positions. |
| Compiler | `compiler.rs`, `compiler/emit.rs` | Static scope resolution. Bindings captured by nested functions live in heap environments; everything else is a frame register. Temporal dead-zone checks are skipped when a reference provably follows its declaration. Per-iteration `let` environments are supported. |
| Bytecode | `bytecode.rs` | 8-byte accumulator/register instructions. Fused compare-and-branch, in-place register increments, and call windows that become the callee frame without copying. |
| Interpreter | `vm.rs`, `ops.rs` | One dispatch loop that switches frames in place. Monomorphic inline caches cover own properties, depth-one prototypes and add-property transitions. Exception tables drive unwinding. |
| Built-ins | `builtins.rs` | Staged subset: Object, Function.prototype.call, Array, the Error family, String, Number, Math and isNaN. |

### Supported language subset

- **Declarations and statements:**
  - `var`, `let` and `const` (identifier bindings), function declarations and expressions, arrow functions with lexical `this`, and named function expressions that bind their own name.
  - `if`, `while`, `do`-`while`, `for(;;)`, labelled `break` and `continue`, `return`, `throw`, and `try`/`catch` without `finally`.
- **Expressions:**
  - Object literals with methods and computed keys, and array literals.
  - All unary, binary, logical, conditional, assignment, compound-assignment and update operators except logical assignment.
  - `new`, `instanceof`, `in` and `typeof`.

Everything else is reported as `Unsupported`. That includes classes, `switch`, `finally`, destructuring, spread, templates, regular expressions, `for-in`/`of`, generators, async, modules and optional chaining.

### Known semantic limits of this stage

- Script-level `let` and `const` are visible only within the same script evaluation; cross-script lexical scope is not implemented.
- All properties are plain writable, enumerable and configurable data properties; there are no accessors, `defineProperty` or `delete`.
- Atoms and shapes are never collected. Atom interning is charged against the heap limit and fails with out-of-memory when a new name does not fit. So a long session that keeps creating unique property names eventually reaches out-of-memory, and stays there until the runtime is discarded.
- The heap limit covers all retained memory except the register stack and frame list, which have their own limits. That includes atoms, shapes, dictionaries and compiled code (instructions, constants and inline caches). Hash-table charges follow std's table layout, and a unit test pins them to std's actual growth. A counting allocator measured live bytes within 0.04% of `used_bytes`. Transient memory during one evaluation is not charged: parsing and compiling peak at about 30 bytes per source byte for ordinary code (up to about 65 for dense expressions), and collector scratch is proportional to the live heap. Tokens are lexed on demand rather than stored, and `Stmt` (48 bytes) and `Expr` (32 bytes) box their rare large variants; compile-time assertions keep those sizes.
- Very sparse array writes are stored as named properties and do not update `length`.
- Collection is inhibited while a native built-in runs script code (for example `valueOf` during `+`).

## Migration plan

| Milestone | Scope |
|---|---|
| E0 | Host contract extracted from `acro-script`, plus a recorded frozen baseline. Not started on this branch, because `acro-script` is under active development elsewhere. |
| E1–E2 | Core heap, collector, parser, compiler and interpreter. **The staged slice is implemented here.** |
| E3–E4 | Built-in library breadth, RegExp, Date, typed arrays, Proxy and modules. |
| E5 | Performance tiers. Inline caches and ropes are started here. |
| E6 | Native DOM host kinds behind the E0 contract. |
| E7–E8 | ES2026 long tail, hardening, fuzzing, and the full switching gates. |
| E9 | Switch `acro-script`, delete `vendor/rquickjs`, update `05-javascript-runtime.md`. |

Switching gates (all required):
- Every Test262 test QuickJS-NG passes also passes on `acro-ecma`.
- At least 1.3× QuickJS-NG geometric-mean throughput, with no workload below 1.0×.
- Peak heap at most QuickJS-NG's, and a clean result from fuzzing and fault injection.

See [`docs/evidence/acro-ecma-engine.md`](../evidence/acro-ecma-engine.md) for the measurements.
