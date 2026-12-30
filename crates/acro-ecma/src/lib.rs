#![forbid(unsafe_code)]
// Some helpers of other modules have only Intl or Temporal as users. The default build, which has
// both, finds the code that nothing uses.
#![cfg_attr(not(feature = "intl"), allow(dead_code))]
//! `acro-ecma`: Acrolium's pure-Rust ECMAScript engine.
//!
//! This is a staged engine. It runs a deliberately bounded language subset; anything outside it
//! is rejected before execution with [`SourceErrorKind::Unsupported`] instead of misbehaving.
//! Values are 8-byte NaN-boxed words, heap handles are 32-bit indices into a data-oriented heap
//! with shared shapes and contiguous slot slabs, property access uses per-site inline caches,
//! and a compacting collector reclaims memory exactly within an enforced byte limit.

mod array_runs;
mod ast;
mod async_generator;
mod atomics;
mod bigint;
mod bigint_builtins;
mod blocks;
mod builtins;
mod bytecode;
mod chain_lookup;
mod collections;
mod compiler;
mod data_view;
mod date;
mod date_builtins;
mod decorators;
mod disposable;
mod error;
mod exact_sum;
mod from_async;
mod generator;
mod heap;
mod host;
#[cfg(feature = "intl")]
mod intl;
#[cfg(not(feature = "intl"))]
#[path = "without_intl.rs"]
mod intl;
mod iterator_helpers;
mod json;
mod known_names;
mod legacy_function;
mod lexer;
mod module;
mod normalization;
mod ops;
#[cfg(feature = "temporal")]
mod packed;
mod parser;
mod positions;
mod promise;
mod proxy;
mod radix_text;
mod realms;
mod regexp;
mod regexp_builtins;
mod regexp_match;
mod shadow_realm;
mod shared_memory;
mod stack_trace;
mod string;
mod switch_table;
mod tables;
#[cfg(feature = "temporal")]
mod temporal;
#[cfg(not(feature = "temporal"))]
#[path = "without_temporal.rs"]
mod temporal;
mod thrown;
mod typed_array;
mod typed_array_builtins;
mod typed_array_methods;
mod typed_runs;
mod uint8_coding;
mod unicode_case;
mod unicode_property;
mod uri;
mod value;
mod vm;
mod weak_refs;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub use error::{EvalError, InterruptReason, SourceError, SourceErrorKind};
pub use heap::HeapStats;
pub use host::{HostCall, HostError, HostFunction, HostHandle, HostKey, HostName, HostValue};
pub use module::{ModuleLoader, ModuleSource};
pub use shared_memory::SharedMemory;
pub use thrown::{
    MAX_THROWN_MESSAGE_BYTES, MAX_THROWN_NAME_BYTES, MAX_THROWN_STACK_BYTES, ThrownDetails,
    ThrownKind, ThrownText,
};

use bytecode::{Code, Constant, GlobalDeclarations};
use heap::{Heap, Kind};
use string::number_to_string;
use value::{ObjRef, Value};
use vm::{ErrorKind, Exn, Failure, Vm, VmLimits, VmResult};

/// Execution and memory limits for one runtime.
///
/// `heap_bytes` bounds the engine's charged heap arenas, compiled code and retained
/// RegExp matcher payloads. It is not yet a hard process-wide native-memory limit:
/// stack/frame lists are bounded separately by `stack_values` and `frames`, while native
/// hash-table slack and some allocator overhead are excluded. Each evaluation also uses
/// uncharged transient memory that is freed before it returns: the syntax
/// tree and compiler buffers (measured at about 30 bytes per source byte for ordinary code and
/// up to about 65 for dense expressions, so at most about 70 MB at the default
/// `source_bytes`), and collector scratch proportional to the live heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Engine heap bytes: objects, slots, elements, strings, shapes, atoms and retained
    /// compiled code (instructions, constants and inline caches), and
    /// retained compiled RegExp AST payloads (excluding native table slack).
    pub heap_bytes: usize,
    /// Maximum register-stack values across all active frames.
    pub stack_values: usize,
    /// Maximum active script frames.
    pub frames: usize,
    /// Maximum nested native-to-script re-entries. By default `native_stack_bytes` ends such
    /// recursion first.
    pub native_depth: u32,
    /// How much of the thread's stack an evaluation may use, counted from the call of the
    /// `Runtime` method. A script that needs more gets a RangeError. An overflow of the real stack
    /// would end the process, so the thread needs this much free stack and
    /// [`Limits::NATIVE_STACK_MARGIN`] on top. The default suits the 2 MiB of threads that Rust
    /// starts. A thread with more stack can allow deeper recursion, and one with less, such as
    /// the main thread of a Windows program with 1 MiB, needs a lower value.
    pub native_stack_bytes: usize,
    /// Ticks allowed per [`Runtime::eval`]: one for each call, each turn of a loop and each step
    /// of a RegExp match, and one for every 64 units of other native work. The default ends an
    /// endless loop, or a pattern that takes exponential time, after some seconds to about a
    /// minute. A host that must answer sooner sets a deadline with [`Runtime::set_deadline`].
    pub tick_budget: u64,
    /// Maximum UTF-8 source bytes per evaluation.
    pub source_bytes: usize,
}

impl Limits {
    /// The stack that a thread needs besides [`Limits::native_stack_bytes`], for the functions
    /// that run between two checks. Builds without optimisation have larger frames.
    pub const NATIVE_STACK_MARGIN: usize = if cfg!(debug_assertions) {
        768 * 1024
    } else {
        256 * 1024
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            heap_bytes: 16 * 1024 * 1024,
            stack_values: 128 * 1024,
            frames: 10_000,
            native_depth: 10_000,
            native_stack_bytes: 1024 * 1024,
            tick_budget: 1 << 32,
            source_bytes: 1024 * 1024,
        }
    }
}

/// A value copied out of the engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Completion {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    /// Decimal text of an ECMAScript BigInt primitive.
    BigInt(String),
    /// A symbol, as its descriptive string such as `Symbol(description)`.
    Symbol(String),
    Object,
    Function,
}

/// Requests termination of the running script from any thread.
#[derive(Clone, Debug)]
pub struct TerminateHandle(Arc<AtomicBool>);

impl TerminateHandle {
    pub fn terminate(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// What `this` is in a call that the host makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    Undefined,
    /// The global object, as for the callback of a timer.
    Global,
    /// The value that the host keeps under this handle.
    Handle(HostHandle),
}

/// Whether the promise jobs run once an evaluation or a call of the host ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Jobs {
    Run,
    Leave,
}

pub struct Runtime {
    vm: Vm,
    limits: Limits,
    /// The `name` of the constructor of the value the last `EvalError::Thrown` reported.
    last_thrown_constructor: String,
    thrown: Option<ThrownDetails>,
}

/// The step of [`Runtime::eval_module_phased`] at which an error arose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModulePhase {
    /// The module's own source did not parse.
    Parse,
    /// Loading or linking its graph failed: a request did not resolve or load, a requested
    /// module did not parse, or an import did not resolve.
    Link,
    /// Evaluating the graph threw or rejected.
    Evaluate,
}

/// How a module's evaluation stands once the jobs it queued have run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleState {
    Fulfilled,
    /// A top-level await is still waiting. [`Runtime::module_state`] tells how the evaluation
    /// stands later; [`Runtime::release_module_evaluation`] gives up on it.
    Pending(ModuleEvaluation),
}

/// A module evaluation that was still pending. It is not a handle on a function, and a handle on
/// a function is not one of these:
///
/// ```compile_fail
/// fn state(runtime: &mut acro_ecma::Runtime, function: acro_ecma::HostHandle) {
///     let _ = runtime.module_state(function);
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleEvaluation(HostHandle);

/// Breakdown of a separately instrumented runtime initialization.
/// This is not measured on the ordinary `Runtime::new` path, and excludes
/// caller-side deadline/interrupt setup and subsequent script evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuntimeInitProfile {
    pub heap: Duration,
    pub realm: Duration,
    pub vm: Duration,
}

/// Native memory categories visible to the engine. These are allocator
/// reservations/charges, not peak process RSS. The two charged fields are
/// included in HeapStats::external_bytes; do not add them to used_bytes again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeMemoryStats {
    pub compiled_code_bytes: usize,
    pub regexp_payload_bytes: usize,
    pub regexp_entries: usize,
    /// Number of usable hash-table buckets/entries, not an exact byte count.
    pub regexp_lookup_capacity: usize,
    /// Capacity including unused entries; occupied entries are already
    /// represented in regexp_payload_bytes.
    pub regexp_entry_capacity: usize,
    /// Native VM stacks have separate hard element-count limits.
    pub stack_capacity_bytes: usize,
    pub frame_capacity_bytes: usize,
}

/// Diagnostic breakdown of one evaluated script. Timings are collected only
/// when the caller explicitly opts in; ordinary Runtime::eval avoids the clocks.
/// They describe Acro-ECMA, not an equivalent QuickJS-NG internal breakdown.
#[derive(Clone, Debug, Default)]
pub struct EvalPhaseProfile {
    pub preflight: Duration,
    pub parse: Duration,
    pub compile: Duration,
    /// Code registration plus any pre-execution GC.
    pub register: Duration,
    pub dispatch: Duration,
    pub jobs: Duration,
    pub completion: Duration,
    /// False for early failures (e.g. syntax error or compilation OOM).
    pub completed: bool,
    last: Option<Instant>,
}

#[derive(Clone, Copy)]
enum EvalPhase {
    Preflight,
    Parse,
    Compile,
    Register,
    Dispatch,
    Jobs,
    Completion,
}

impl EvalPhaseProfile {
    fn checkpoint(&mut self, phase: EvalPhase) {
        let now = Instant::now();
        let elapsed = self
            .last
            .replace(now)
            .map_or(Duration::ZERO, |start| now.saturating_duration_since(start));
        match phase {
            EvalPhase::Preflight => self.preflight = elapsed,
            EvalPhase::Parse => self.parse = elapsed,
            EvalPhase::Compile => self.compile = elapsed,
            EvalPhase::Register => self.register = elapsed,
            EvalPhase::Dispatch => self.dispatch = elapsed,
            EvalPhase::Jobs => self.jobs = elapsed,
            EvalPhase::Completion => self.completion = elapsed,
        }
    }
}

/// The instruction loop handles this one itself.
const ENTERED: &str = "a frame entered outside the instruction loop";

impl Runtime {
    /// Creates a runtime with its own heap and realm.
    pub fn new(limits: Limits) -> Result<Self, EvalError> {
        let mut heap = Heap::new(limits.heap_bytes);
        let realm = builtins::create_realm(&mut heap, 0).map_err(|_| EvalError::OutOfMemory)?;
        let vm = Vm::new(
            heap,
            realm,
            VmLimits {
                max_stack_values: limits.stack_values,
                max_frames: limits.frames,
                max_native_depth: limits.native_depth,
                native_stack_bytes: limits.native_stack_bytes,
                tick_budget: limits.tick_budget,
                source_bytes: limits.source_bytes,
            },
        );
        Ok(Self {
            vm,
            limits,
            last_thrown_constructor: String::new(),
            thrown: None,
        })
    }

    /// Constructs the same runtime with opt-in clocks around heap creation,
    /// built-in realm/bootstrap and VM initialization. This deliberately keeps
    /// the ordinary startup path untouched, including its instruction count.
    pub fn new_profiled(limits: Limits) -> Result<(Self, RuntimeInitProfile), EvalError> {
        let start = Instant::now();
        let mut heap = Heap::new(limits.heap_bytes);
        let heap_elapsed = start.elapsed();

        let start = Instant::now();
        let realm = builtins::create_realm(&mut heap, 0).map_err(|_| EvalError::OutOfMemory)?;
        let realm_elapsed = start.elapsed();

        let start = Instant::now();
        let vm = Vm::new(
            heap,
            realm,
            VmLimits {
                max_stack_values: limits.stack_values,
                max_frames: limits.frames,
                max_native_depth: limits.native_depth,
                native_stack_bytes: limits.native_stack_bytes,
                tick_budget: limits.tick_budget,
                source_bytes: limits.source_bytes,
            },
        );
        let vm_elapsed = start.elapsed();
        Ok((
            Self {
                vm,
                limits,
                last_thrown_constructor: String::new(),
                thrown: None,
            },
            RuntimeInitProfile {
                heap: heap_elapsed,
                realm: realm_elapsed,
                vm: vm_elapsed,
            },
        ))
    }

    #[must_use]
    pub fn terminate_handle(&self) -> TerminateHandle {
        TerminateHandle(Arc::clone(&self.vm.terminate))
    }

    /// Sets or clears a wall-clock deadline for subsequent evaluations.
    pub fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.vm.deadline = deadline;
    }

    /// Allows `ticks` for each evaluation, call or job from now on, instead of
    /// [`Limits::tick_budget`].
    pub fn set_tick_budget(&mut self, ticks: u64) {
        self.vm.limits.tick_budget = ticks;
    }

    #[must_use]
    pub fn heap_stats(&self) -> HeapStats {
        self.vm.heap.stats()
    }

    /// Number of compiled functions (including script bodies) currently retained.
    #[must_use]
    pub fn compiled_functions(&self) -> usize {
        self.vm.live_code_count()
    }

    /// Breakdown for retention diagnostics. Cache hash-table allocation
    /// overhead and compiler scratch are not exact here, so a caller must not
    /// interpret these numbers as process-wide native bytes.
    #[must_use]
    pub fn native_memory_stats(&self) -> NativeMemoryStats {
        NativeMemoryStats {
            compiled_code_bytes: self.vm.code_charges(),
            regexp_payload_bytes: self
                .vm
                .regexp_entries
                .iter()
                .map(|entry| entry.charged_bytes)
                .sum(),
            regexp_entries: self.vm.regexp_entries.len(),
            regexp_lookup_capacity: self.vm.regexp_lookup.capacity(),
            regexp_entry_capacity: self.vm.regexp_entries.capacity(),
            stack_capacity_bytes: self.vm.stack.capacity() * core::mem::size_of::<Value>(),
            frame_capacity_bytes: self.vm.frames.capacity() * core::mem::size_of::<vm::Frame>(),
        }
    }

    /// Runs a full compacting collection now, which also frees every name that nothing uses.
    pub fn collect_garbage(&mut self) {
        self.vm.heap.sweep_names_next();
        self.collect();
    }

    fn collect(&mut self) {
        let mut acc = Value::UNDEFINED;
        self.vm.collect_now(&mut acc);
    }

    /// Whether a completed collection left registry cells eligible for cleanup.
    /// Hosts may use this to schedule a future JavaScript-engine **task**. This
    /// query never calls script and is not a Promise microtask checkpoint.
    #[must_use]
    pub fn has_pending_finalization_cleanup(&self) -> bool {
        self.vm.heap.has_pending_finalization()
    }

    /// Execute a host-scheduled batch of finalization callbacks, never from GC
    /// or the Promise-job queue. A browser host must call this from its own
    /// JavaScript-engine task source and schedule further batches while pending.
    /// Work is capped per call so cleanup cannot monopolize the event loop.
    pub fn run_finalization_cleanup_task(
        &mut self,
        max_callbacks: usize,
    ) -> Result<usize, EvalError> {
        let max_callbacks = max_callbacks.min(64);
        if max_callbacks == 0 {
            return Ok(0);
        }
        self.vm.enter_from_host();
        self.vm.reset_budget();
        let mut completed = 0usize;
        let mut error = None;
        // The collector retains only live registries. A callback may compact
        // the heap; the active registry is rooted and forwarded in VmRoots.
        // Other registries can be revisited by the next host task if indices
        // move during a callback.
        let initial_objects = self.vm.heap.stats().objects;
        for index in 0..initial_objects {
            if completed == max_callbacks {
                break;
            }
            let registry = ObjRef(index as u32);
            let is_registry = matches!(
                self.vm.heap.object(registry),
                Ok(record) if matches!(record.kind, Kind::FinalizationRegistry { .. })
            );
            if !is_registry {
                continue;
            }
            self.vm.cleanup_registry = Value::object(registry);
            while completed < max_callbacks {
                let Some(current) = self.vm.cleanup_registry.as_object() else {
                    error = Some(Exn(&Failure::Internal("cleanup registry root lost")));
                    break;
                };
                let next = weak_refs::take_ready_cleanup(&mut self.vm, current);
                let (callback, held) = match next {
                    Ok(Some(pair)) => pair,
                    Ok(None) => break,
                    Err(fault) => {
                        error = Some(fault);
                        break;
                    }
                };
                // The cell is removed before JS is invoked, so re-entry and
                // exceptions cannot cause duplicate finalization.
                self.vm.cleanup_held = held;
                let called = self.vm.call_value(callback, Value::UNDEFINED, &[held]);
                self.vm.cleanup_held = Value::UNDEFINED;
                completed += 1;
                if let Err(fault) = called {
                    error = Some(fault);
                    break;
                }
            }
            self.vm.cleanup_registry = Value::UNDEFINED;
            if error.is_some() {
                break;
            }
        }
        // A finalizer may queue Promise reactions. Drain those at the normal
        // checkpoint, not inside GC, before releasing its kept-alive targets.
        if matches!(error, Some(Exn::THROWN)) {
            self.vm.pending_completion = self.vm.exception;
            self.vm.exception = Value::UNDEFINED;
        }
        let jobs = if matches!(
            error,
            Some(error) if error.stops_jobs()
        ) {
            Ok(())
        } else {
            self.vm.run_jobs()
        };
        if matches!(error, Some(Exn::THROWN)) {
            self.vm.exception = self.vm.pending_completion;
            self.vm.pending_completion = Value::UNDEFINED;
        }
        // An embedded host may re-enter a Runtime API from a callback. Its
        // nested checkpoint does not end the outer agent checkpoint.
        if !self.vm.job_drain_active {
            self.vm.clear_kept_objects();
        }
        if let Some(error) = error {
            return Err(self.execution_error(error));
        }
        jobs.map_err(|error| self.execution_error(error))?;
        Ok(completed)
    }

    /// Sets the host hook that loads the modules that modules and `import()` calls request.
    pub fn set_module_loader(&mut self, loader: ModuleLoader) {
        self.vm.module_loader = Some(loader);
    }

    /// Defines a global function `name` that parses its argument as a new Script and evaluates
    /// it in this realm, returning the script's completion value: a host hook such as Test262's
    /// `$262.evalScript`. The property is writable and configurable, and not enumerable.
    pub fn define_script_evaluator(&mut self, name: &str) -> Result<(), EvalError> {
        let defined = self
            .vm
            .define_host_global(name, realms::HostGlobal::ScriptEvaluator);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Defines a global function `name` that creates a new realm, such as Test262's
    /// `$262.createRealm`. The new realm gets the globals defined through this runtime's
    /// `define_*` hooks, this one included; then `setup_script` runs as a script of the new
    /// realm, and its completion value is what the function returns.
    pub fn define_realm_creator(
        &mut self,
        name: &str,
        setup_script: &str,
    ) -> Result<(), EvalError> {
        self.vm.realm_setup_script = Some(std::rc::Rc::from(setup_script));
        let defined = self
            .vm
            .define_host_global(name, realms::HostGlobal::RealmCreator);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Registers under `key` a module made from a host module source object, such as a
    /// WebAssembly module, of the class `class_name`. A loader that resolves a specifier to
    /// `key` gives that module, which has no exports and binds its source object to
    /// `import source`. The object inherits from %AbstractModuleSource%.prototype.
    pub fn define_module_source(&mut self, key: &str, class_name: &str) -> Result<(), EvalError> {
        let defined = self.vm.register_module_source(key, class_name);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Defines the global `name` as a callable object with an [[IsHTMLDDA]] slot (Annex B), such
    /// as Test262's `$262.IsHTMLDDA`: it converts to false, its typeof is "undefined", it loosely
    /// equals null and undefined, and a call returns null.
    pub fn define_html_dda(&mut self, name: &str) -> Result<(), EvalError> {
        let defined = self
            .vm
            .define_host_global(name, realms::HostGlobal::HtmlDda);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Defines the global `name` as the Temporal namespace object. No global names it unless the
    /// host asks, and its system time zone is always UTC. Needs the feature `temporal`.
    #[cfg(feature = "temporal")]
    pub fn define_temporal(&mut self, name: &str) -> Result<(), EvalError> {
        let defined = self
            .vm
            .define_host_global(name, realms::HostGlobal::Temporal);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Defines the global `name` as the Intl object of ECMA-402 and makes the `toLocaleString`
    /// methods use it. The default locale is `en-US`. Needs the feature `intl`.
    #[cfg(feature = "intl")]
    pub fn define_intl(&mut self, name: &str) -> Result<(), EvalError> {
        let defined = self.vm.define_host_global(name, realms::HostGlobal::Intl);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Defines the global `name` as %AbstractModuleSource%, which no global names otherwise.
    pub fn define_abstract_module_source(&mut self, name: &str) -> Result<(), EvalError> {
        let defined = self
            .vm
            .define_host_global(name, realms::HostGlobal::AbstractModuleSource);
        defined.map_err(|error| self.execution_error(error))
    }

    /// Sets AgentCanSuspend: whether `Atomics.wait` may block this agent. A browser main thread
    /// may not block, which is the default.
    pub fn set_agent_can_suspend(&mut self, can_suspend: bool) {
        self.vm.agent_can_suspend = can_suspend;
    }

    /// The bytes of the SharedArrayBuffer that the global `name` holds, which another runtime,
    /// on any thread, can share with [`Runtime::define_shared_array_buffer`]. `None` when the
    /// global holds something else.
    pub fn global_shared_memory(&mut self, name: &str) -> Result<Option<SharedMemory>, EvalError> {
        self.vm.enter_from_host();
        let vm = &mut self.vm;
        let found = vm
            .heap
            .intern_str(name)
            .map_err(Exn::from)
            .and_then(|atom| {
                let global = Value::object(vm.realm.global);
                let value = vm.get_named_uncached(global, atom)?;
                vm.shared_memory_of(value)
            });
        found.map_err(|error| self.execution_error(error))
    }

    /// Defines the global `name` as a new SharedArrayBuffer over the bytes of `memory`. The
    /// property is writable, enumerable and configurable.
    pub fn define_shared_array_buffer(
        &mut self,
        name: &str,
        memory: &SharedMemory,
    ) -> Result<(), EvalError> {
        let vm = &mut self.vm;
        let defined = vm
            .shared_array_buffer(memory)
            .and_then(|buffer| vm.define_host_property(vm.realm.global, name, buffer, true));
        defined.map_err(|error| self.execution_error(error))
    }

    /// Defines the global function `name`, whose calls run `function`. The property is writable
    /// and configurable, and not enumerable.
    pub fn define_host_function(
        &mut self,
        name: &str,
        function: impl FnMut(&mut HostCall<'_>) -> Result<HostValue, HostError> + 'static,
    ) -> Result<(), EvalError> {
        let defined = self.vm.define_host_function(name, Box::new(function));
        defined.map_err(|error| self.execution_error(error))
    }

    /// Calls the function kept under `handle` with `args` and an undefined `this`, then runs the
    /// promise jobs, as [`Runtime::eval`] does after a script.
    pub fn call_handle(
        &mut self,
        handle: HostHandle,
        args: &[HostValue],
    ) -> Result<Completion, EvalError> {
        self.call_internal(handle, Receiver::Undefined, args, Jobs::Run)
    }

    /// Calls the function kept under `handle` as one task: the promise jobs that it queues stay
    /// queued, for [`Runtime::run_one_job`].
    pub fn call_handle_task(
        &mut self,
        handle: HostHandle,
        receiver: Receiver,
        args: &[HostValue],
    ) -> Result<Completion, EvalError> {
        self.call_internal(handle, receiver, args, Jobs::Leave)
    }

    fn call_internal(
        &mut self,
        handle: HostHandle,
        receiver: Receiver,
        args: &[HostValue],
        jobs: Jobs,
    ) -> Result<Completion, EvalError> {
        let result = self.enter(jobs, |vm| vm.call_host_value(handle, receiver, args, true))?;
        self.outcome(result)
    }

    /// As [`Runtime::call_handle_task`], but keeps the result for the host.
    pub fn call_handle_task_kept(
        &mut self,
        handle: HostHandle,
        receiver: Receiver,
        args: &[HostValue],
    ) -> Result<HostHandle, EvalError> {
        let result = self.enter(Jobs::Leave, |vm| {
            vm.call_host_value(handle, receiver, args, true)
        })?;
        self.kept(result)
    }

    /// Runs `work` as one entry of the host into the engine.
    fn enter(
        &mut self,
        jobs: Jobs,
        work: impl FnOnce(&mut Vm) -> VmResult<Value>,
    ) -> Result<VmResult<Value>, EvalError> {
        self.thrown = None;
        self.vm.enter_from_host();
        self.vm.reset_budget();
        self.preflight()?;
        let base = self.vm.native_roots.len();
        let result = work(&mut self.vm);
        self.vm.native_roots.truncate(base);
        Ok(self.checkpoint(result, jobs))
    }

    /// Keeps the value that script work ended with, or gives its error.
    fn kept(&mut self, result: VmResult<Value>) -> Result<HostHandle, EvalError> {
        let kept = result.and_then(|value| self.vm.keep_host_value(value));
        kept.map_err(|error| self.execution_error(error))
    }

    /// Keeps the script value of `value`, such as a new object. The host releases it with
    /// [`Runtime::release_handle`], like every handle.
    pub fn keep(&mut self, value: &HostValue) -> Result<HostHandle, EvalError> {
        let result = self.enter(Jobs::Leave, |vm| vm.host_value_to_script(value))?;
        self.kept(result)
    }

    /// Keeps the global object.
    pub fn keep_global(&mut self) -> Result<HostHandle, EvalError> {
        let global = Value::object(self.vm.realm.global);
        self.kept(Ok(global))
    }

    /// Looks up the property name `text`, which stays known until the runtime ends. Meant for the
    /// few names that a host uses all the time.
    pub fn keep_name(&mut self, text: &str) -> Result<HostName, EvalError> {
        let name = self.vm.keep_host_name(text);
        name.map_err(|error| self.execution_error(error))
    }

    /// Keeps a new function whose calls run `function`, as those of
    /// [`Runtime::define_host_function`] do, without a global property. The closure lives as long
    /// as the runtime.
    pub fn keep_host_function(
        &mut self,
        function: impl FnMut(&mut HostCall<'_>) -> Result<HostValue, HostError> + 'static,
    ) -> Result<HostHandle, EvalError> {
        let body = host::HostBody::exclusive(Box::new(function));
        let result = self.vm.new_host_function(body);
        self.kept(result)
    }

    /// As [`Runtime::keep_host_function`], for a function that can be called again while it runs:
    /// the conversion of an argument can run script that does so.
    pub fn keep_shared_host_function(
        &mut self,
        function: impl Fn(&mut HostCall<'_>) -> Result<HostValue, HostError> + 'static,
    ) -> Result<HostHandle, EvalError> {
        let body = host::HostBody::shared(function);
        let result = self.vm.new_host_function(body);
        self.kept(result)
    }

    /// What the value under `handle` is. This calls no script.
    pub fn handle_value(&mut self, handle: HostHandle) -> Result<Completion, EvalError> {
        let value = self.vm.live_host_value(handle);
        self.outcome(value)
    }

    /// Whether the value under `handle` is a string with a lone surrogate, for which
    /// [`Completion::String`] has U+FFFD instead.
    pub fn has_lone_surrogate(&mut self, handle: HostHandle) -> Result<bool, EvalError> {
        let value = self.vm.live_host_value(handle);
        let found = value.and_then(|value| self.vm.has_lone_surrogate(value));
        found.map_err(|error| self.execution_error(error))
    }

    /// Keeps the property `name` of the value under `handle`. A getter runs as a task: the promise
    /// jobs that it queues stay queued.
    pub fn keep_property(
        &mut self,
        handle: HostHandle,
        name: &str,
    ) -> Result<HostHandle, EvalError> {
        let result = self.enter(Jobs::Leave, |vm| {
            let target = vm.live_host_value(handle)?;
            vm.host_property(target, name)
        })?;
        self.kept(result)
    }

    /// Assigns `value` to the property `name` of the value under `handle`, with a TypeError where
    /// strict code gets one. A setter runs as a task.
    pub fn set_property(
        &mut self,
        handle: HostHandle,
        name: &str,
        value: &HostValue,
    ) -> Result<(), EvalError> {
        let result = self.enter(Jobs::Leave, |vm| {
            vm.set_host_property(handle, name, value)?;
            Ok(Value::UNDEFINED)
        })?;
        self.outcome(result).map(drop)
    }

    /// The number of values that the host keeps, to find handles that it forgot to release.
    #[must_use]
    pub fn kept_handles(&self) -> usize {
        self.vm.kept_host_values()
    }

    /// Stops keeping the value under `handle`.
    pub fn release_handle(&mut self, handle: HostHandle) {
        self.vm.release_host_value(handle);
    }

    /// Whether an `Atomics.waitAsync` wait of this runtime is pending.
    #[must_use]
    pub fn has_async_waiters(&self) -> bool {
        !self.vm.async_waiters.is_empty()
    }

    /// Blocks until another agent notifies an `Atomics.waitAsync` waiter of this runtime, or
    /// until `until`. A host's event loop then calls [`Runtime::run_async_wait_timeouts`].
    pub fn wait_for_notification(&self, until: Instant) {
        self.vm.sleep_until_notified(until);
    }

    /// When the earliest pending `Atomics.waitAsync` timeout falls due, if any. A host's event
    /// loop calls [`Runtime::run_async_wait_timeouts`] once it has.
    pub fn next_async_wait_timeout(&self) -> Option<Instant> {
        self.vm.next_async_waiter_deadline()
    }

    /// Settles every `Atomics.waitAsync` waiter that another agent notified with "ok", and every
    /// one whose timeout has passed with "timed-out", then runs the jobs that settling queued.
    pub fn run_async_wait_timeouts(&mut self) -> Result<(), EvalError> {
        self.vm.enter_from_host();
        self.vm.reset_budget();
        self.preflight()?;
        let result = self
            .vm
            .expire_async_waiters()
            .and_then(|()| self.vm.run_jobs());
        if !self.vm.job_drain_active {
            self.vm.clear_kept_objects();
        }
        result.map_err(|error| self.execution_error(error))
    }

    /// Parses `source` as a module with the module key `key`, loads, links and evaluates its
    /// graph, then runs queued jobs. A module whose evaluation is rejected, or still pending
    /// once the jobs have run, reports its error; a pending one completes with undefined.
    pub fn eval_module(&mut self, source: &str, key: &str) -> Result<Completion, EvalError> {
        match self.eval_module_phased(source, key) {
            Ok(state) => {
                if let ModuleState::Pending(evaluation) = state {
                    self.release_module_evaluation(evaluation);
                }
                Ok(Completion::Undefined)
            }
            Err((_, error)) => Err(error),
        }
    }

    /// Stops keeping a module evaluation that was pending. It goes on, but its outcome is lost.
    pub fn release_module_evaluation(&mut self, evaluation: ModuleEvaluation) {
        self.vm.release_host_value(evaluation.0);
    }

    /// How a module evaluation that was pending stands now, or the error it rejected with. It is
    /// released once it has settled.
    pub fn module_state(&mut self, evaluation: ModuleEvaluation) -> Result<ModuleState, EvalError> {
        self.vm.enter_from_host();
        let Some(promise) = self.vm.host_value(evaluation.0) else {
            return Err(EvalError::Internal("released module evaluation"));
        };
        let settled = self.promise_settled(promise);
        if !matches!(settled, Ok(false)) {
            self.release_module_evaluation(evaluation);
        }
        Ok(if settled? {
            ModuleState::Fulfilled
        } else {
            ModuleState::Pending(evaluation)
        })
    }

    /// Whether the promise of a module evaluation is fulfilled, or the error it rejected with.
    fn promise_settled(&mut self, promise: Value) -> Result<bool, EvalError> {
        let Some(object) = promise.as_object() else {
            return Ok(true);
        };
        let state = match self.vm.heap.object(object).map(|record| record.kind) {
            Ok(Kind::Promise { state }) => state,
            _ => promise::FULFILLED,
        };
        if state == promise::REJECTED {
            let reason = self.vm.private_slot(promise, heap::names::PROMISE_RESULT);
            return Err(match reason {
                Ok(reason) => self.thrown_error(reason),
                Err(error) => self.execution_error(error),
            });
        }
        Ok(state != promise::PENDING)
    }

    /// [`Runtime::eval_module`], reporting whether the evaluation is still pending once its
    /// jobs have run, and at which step an error arose.
    pub fn eval_module_phased(
        &mut self,
        source: &str,
        key: &str,
    ) -> Result<ModuleState, (ModulePhase, EvalError)> {
        self.thrown = None;
        let parse = |error| (ModulePhase::Parse, error);
        self.vm.enter_from_host();
        self.vm.reset_budget();
        self.preflight().map_err(parse)?;
        if source.len() > self.limits.source_bytes {
            return Err(parse(EvalError::SourceTooLarge));
        }
        source_room(source).map_err(parse)?;
        let module = parser::Parser::new(source)
            .with_stack(self.vm.stack_guard())
            .parse_module()
            .map_err(|error| parse(error.into()))?;
        let key: std::rc::Rc<str> = std::rc::Rc::from(key);
        let vm = &mut self.vm;
        let linked = vm
            .create_module_from(std::rc::Rc::clone(&key), module, source)
            .map_err(|error| (ModulePhase::Parse, error))
            .and_then(|index| {
                vm.register_root_module(key, index);
                vm.load_requested_modules(index)
                    .and_then(|()| vm.link_module(index))
                    .map(|()| index)
                    .map_err(|error| (ModulePhase::Link, error))
            });
        let started = linked.and_then(|index| {
            vm.evaluate_module(index)
                .map_err(|error| (ModulePhase::Evaluate, error))
        });
        let promise = match started {
            Ok(promise) => promise,
            Err((phase, error)) => return Err((phase, self.execution_error(error))),
        };
        let evaluate = |error| (ModulePhase::Evaluate, error);
        self.vm.pending_completion = promise;
        let jobs = self.vm.run_jobs();
        let promise = std::mem::replace(&mut self.vm.pending_completion, Value::UNDEFINED);
        if !self.vm.job_drain_active {
            self.vm.clear_kept_objects();
        }
        if let Err(error) = jobs {
            return Err(evaluate(self.execution_error(error)));
        }
        if self.promise_settled(promise).map_err(evaluate)? {
            return Ok(ModuleState::Fulfilled);
        }
        match self.vm.keep_host_value(promise) {
            Ok(evaluation) => Ok(ModuleState::Pending(ModuleEvaluation(evaluation))),
            Err(error) => Err(evaluate(self.execution_error(error))),
        }
    }

    /// The `name` of the constructor of the value that the last [`EvalError::Thrown`] reported,
    /// read from its `constructor` property; empty for a primitive or a nameless constructor.
    /// Unlike the error's own `name`, this tells an `Error` renamed to "TypeError" from a
    /// TypeError.
    #[must_use]
    pub fn last_thrown_constructor(&self) -> &str {
        &self.last_thrown_constructor
    }

    /// What the value said of itself that the last evaluation, call or job threw. `None` when it
    /// threw nothing. No script ran to find out.
    #[must_use]
    pub fn thrown(&self) -> Option<&ThrownDetails> {
        self.thrown.as_ref()
    }

    /// The error that reports a thrown `value`, recording its constructor's name.
    fn thrown_error(&mut self, value: Value) -> EvalError {
        self.vm.native_roots.push(value);
        let (name, message) = self.vm.describe_thrown(value);
        self.thrown = Some(self.vm.thrown_details(value));
        self.last_thrown_constructor = self.vm.thrown_constructor_name(value);
        self.vm.native_roots.pop();
        EvalError::Thrown { name, message }
    }

    /// Parses, compiles and runs a script, returning its completion value.
    pub fn eval(&mut self, source: &str) -> Result<Completion, EvalError> {
        self.eval_internal(source, compiler::ScriptKind::Script, Jobs::Run, None)
    }

    /// Parses, compiles and runs a script as one task of a host that schedules the promise jobs
    /// itself: they stay queued, for [`Runtime::run_one_job`]. With `strict` it is strict code
    /// from its start, as if in a strict function.
    pub fn eval_task(&mut self, source: &str, strict: bool) -> Result<Completion, EvalError> {
        self.eval_internal(source, script_kind(strict), Jobs::Leave, None)
    }

    /// As [`Runtime::eval_task`], but keeps the completion value for the host.
    pub fn eval_task_kept(&mut self, source: &str, strict: bool) -> Result<HostHandle, EvalError> {
        let kind = script_kind(strict);
        let result = self.eval_unreported(source, kind, Jobs::Leave, None)?;
        self.kept(result)
    }

    /// Whether a promise job is queued.
    #[must_use]
    pub fn has_pending_jobs(&self) -> bool {
        self.vm.has_pending_jobs()
    }

    /// Queues a call of the function under `handle` after the promise jobs that wait, as
    /// `queueMicrotask` of a browser does. [`Runtime::run_one_job`] reports what it throws.
    pub fn queue_call(&mut self, handle: HostHandle) -> Result<(), EvalError> {
        let queued = self
            .vm
            .live_host_value(handle)
            .and_then(|function| self.vm.queue_host_call(function));
        queued.map_err(|error| self.execution_error(error))
    }

    /// Runs the oldest queued promise job, with a tick budget of its own, and gives whether there
    /// was one. A job that fails is consumed, and the jobs after it stay queued. The targets that
    /// WeakRefs keep alive are let go once the queue is empty.
    pub fn run_one_job(&mut self) -> Result<bool, EvalError> {
        self.thrown = None;
        self.vm.enter_from_host();
        self.vm.reset_budget();
        self.preflight()?;
        let result = self.vm.run_one_job();
        self.end_task();
        result.map_err(|error| self.execution_error(error))
    }

    /// Lets go of the targets that WeakRefs keep alive, unless a promise job waits.
    fn end_task(&mut self) {
        if !self.vm.job_drain_active && !self.vm.has_pending_jobs() {
            self.vm.clear_kept_objects();
        }
    }

    /// Runs the identical script/checkpoint path with optional phase clocks.
    /// The benchmark runs this separately from its uninstrumented timing
    /// samples to avoid charging Acro-ECMA for profiling overhead.
    pub fn eval_profiled(
        &mut self,
        source: &str,
    ) -> (Result<Completion, EvalError>, EvalPhaseProfile) {
        let mut phases = EvalPhaseProfile {
            last: Some(Instant::now()),
            ..EvalPhaseProfile::default()
        };
        let result = self.eval_internal(
            source,
            compiler::ScriptKind::Script,
            Jobs::Run,
            Some(&mut phases),
        );
        (result, phases)
    }

    fn eval_internal(
        &mut self,
        source: &str,
        kind: compiler::ScriptKind,
        jobs: Jobs,
        mut profile: Option<&mut EvalPhaseProfile>,
    ) -> Result<Completion, EvalError> {
        let result = self.eval_unreported(source, kind, jobs, profile.as_deref_mut())?;
        let outcome = self.outcome(result);
        if let Some(profile) = profile {
            profile.checkpoint(EvalPhase::Completion);
            profile.completed = true;
        }
        outcome
    }

    /// Runs a script and gives what it ended with, before the host sees it.
    fn eval_unreported(
        &mut self,
        source: &str,
        kind: compiler::ScriptKind,
        jobs: Jobs,
        mut profile: Option<&mut EvalPhaseProfile>,
    ) -> Result<VmResult<Value>, EvalError> {
        self.thrown = None;
        self.vm.enter_from_host();
        self.vm.reset_budget();
        let preflight = self.preflight();
        if let Some(profile) = profile.as_mut() {
            profile.checkpoint(EvalPhase::Preflight);
        }
        preflight?;
        if source.len() > self.limits.source_bytes {
            return Err(EvalError::SourceTooLarge);
        }
        source_room(source)?;
        let parsed = parser::Parser::new(source)
            .with_stack(self.vm.stack_guard())
            .parse_script_in(kind == compiler::ScriptKind::StrictScript);
        if let Some(profile) = profile.as_mut() {
            profile.checkpoint(EvalPhase::Parse);
        }
        let body = parsed?;
        let available = self.vm.heap.available_bytes();
        let cancellation = self.vm.cancellation();
        let compiled = compiler::compile_script(
            &body,
            &mut self.vm.heap.atoms,
            available,
            cancellation,
            kind,
            &self.vm.global_names,
            source,
        )
        .map_err(|error| match error {
            compiler::CompileError::Source(error) => EvalError::Source(error.placed(source)),
            compiler::CompileError::OutOfMemory => EvalError::OutOfMemory,
            compiler::CompileError::Interrupted(reason) => EvalError::Interrupted(reason),
        });
        if let Some(profile) = profile.as_mut() {
            profile.checkpoint(EvalPhase::Compile);
        }
        let mut templates = compiled?;
        drop(body);
        let declarations = take_globals(&mut templates);
        self.preflight()?;
        let text = function_source(&templates, source);
        let code_bytes = templates
            .iter()
            .map(|code| template_bytes(code))
            .sum::<usize>()
            + text.as_ref().map_or(0, |text| text.len());
        if self.vm.code_pressure() || self.vm.heap.would_collect(code_bytes) {
            // No script is running between evaluations, so this is a safe collection point.
            // Until the code is registered, nothing else holds the names in it.
            let names = &mut self.vm.compiled_names;
            let count = declarations.globals.len()
                + declarations.lexicals.len()
                + templates.iter().map(|code| code.names.len()).sum::<usize>();
            if names.try_reserve_exact(count).is_ok() {
                names.extend(templates.iter().flat_map(|code| &code.names));
                names.extend(&declarations.globals);
                names.extend(declarations.lexicals.iter().map(|(name, _)| name));
                self.collect();
            }
            self.vm.compiled_names = Vec::new();
        }
        let file = std::rc::Rc::clone(&self.vm.files.script);
        let registered = register(&mut self.vm, templates, text, &file).map_err(Self::map_fault);
        if let Some(profile) = profile.as_mut() {
            profile.checkpoint(EvalPhase::Register);
        }
        let script = registered?;
        let script_result = declare_globals(&mut self.vm, &declarations, false)
            .and_then(|()| self.vm.run_script(script));
        if let Some(profile) = profile.as_mut() {
            profile.checkpoint(EvalPhase::Dispatch);
        }
        let result = self.checkpoint(script_result, jobs);
        if let Some(profile) = profile.as_mut() {
            profile.checkpoint(EvalPhase::Jobs);
        }
        Ok(result)
    }

    /// Runs the promise jobs after script work ending in `script_result`, and gives that result
    /// unless a job failed for want of memory or by interruption.
    fn checkpoint(&mut self, script_result: VmResult<Value>, jobs: Jobs) -> VmResult<Value> {
        if jobs == Jobs::Leave {
            self.end_task();
            return script_result;
        }
        // Promise jobs run at the checkpoint even when the script throws. Keep
        // either the completion or the thrown value rooted while jobs may GC.
        self.vm.pending_completion = match script_result {
            Ok(value) => value,
            Err(Exn::THROWN) => {
                let thrown = self.vm.exception;
                self.vm.exception = Value::UNDEFINED;
                thrown
            }
            Err(_) => Value::UNDEFINED,
        };
        let jobs = if matches!(
            script_result,
            Err(error) if error.stops_jobs()
        ) {
            Ok(())
        } else {
            self.vm.run_jobs()
        };
        let completion = std::mem::replace(&mut self.vm.pending_completion, Value::UNDEFINED);
        let result = match script_result {
            Ok(_) => jobs.map(|_| completion),
            Err(Exn::THROWN) => {
                self.vm.exception = completion;
                Err(Exn::THROWN)
            }
            Err(error) => Err(error),
        };
        // The standalone runtime owns one synchronous evaluation/checkpoint.
        // Do not clear these roots inside collect_garbage(): microtasks may GC
        // after a successful deref but before the checkpoint finishes.
        if !self.vm.job_drain_active {
            self.vm.clear_kept_objects();
        }
        result
    }

    /// The completion, or the error, that script work ending in `result` reports.
    fn outcome(&mut self, result: VmResult<Value>) -> Result<Completion, EvalError> {
        match result {
            Ok(value) => self.completion(value),
            Err(Exn::THROWN) => {
                let thrown = self.vm.exception;
                self.vm.exception = Value::UNDEFINED;
                Err(self.thrown_error(thrown))
            }
            Err(error) => Err(Self::stopped(error.0)),
        }
    }

    /// Reports a pending termination, an expired deadline or an exhausted budget before work.
    fn preflight(&mut self) -> Result<(), EvalError> {
        self.vm
            .interrupt_preflight()
            .map_err(|error| match *error.0 {
                Failure::Interrupted(reason) => EvalError::Interrupted(reason),
                _ => EvalError::Internal("interrupt preflight returned a non-interruption"),
            })
    }

    fn map_fault(fault: heap::Fault) -> EvalError {
        Self::stopped(fault.0)
    }

    /// The error of work that failed without a value that script threw.
    fn stopped(failure: &Failure) -> EvalError {
        match *failure {
            Failure::OutOfMemory | Failure::StringTooLong => EvalError::OutOfMemory,
            Failure::Interrupted(reason) => EvalError::Interrupted(reason),
            Failure::Internal(message) => EvalError::Internal(message),
            Failure::Entered => EvalError::Internal(ENTERED),
            Failure::Thrown => EvalError::Internal("an exception without its value"),
        }
    }

    fn execution_error(&mut self, error: Exn) -> EvalError {
        match error {
            Exn::THROWN => {
                let thrown = std::mem::replace(&mut self.vm.exception, Value::UNDEFINED);
                self.thrown_error(thrown)
            }
            error => Self::stopped(error.0),
        }
    }

    fn completion(&mut self, value: Value) -> Result<Completion, EvalError> {
        let seen = self.vm.completion_of(value);
        seen.map_err(|error| Self::stopped(error.0))
    }
}

fn script_kind(strict: bool) -> compiler::ScriptKind {
    if strict {
        compiler::ScriptKind::StrictScript
    } else {
        compiler::ScriptKind::Script
    }
}

/// The heap-limit charge that installing `template` will make.
fn template_bytes(template: &bytecode::CodeTemplate) -> usize {
    vm::code_bytes(
        template.instrs.len(),
        template.names.len(),
        template.children.len(),
        template.handlers.len(),
        template.constants.len(),
        usize::from(template.ic_count),
        template.extra.as_ref().map_or(0, |extra| extra.bytes()),
    )
}

impl Completion {
    /// JavaScript `String(value)` for primitive completions, used by tests and tools.
    #[must_use]
    pub fn to_js_string(&self) -> String {
        match self {
            Self::Undefined => "undefined".into(),
            Self::Null => "null".into(),
            Self::Bool(value) => value.to_string(),
            Self::Number(value) => number_to_string(*value),
            Self::String(value) | Self::BigInt(value) | Self::Symbol(value) => value.clone(),
            Self::Object => "[object]".into(),
            Self::Function => "[function]".into(),
        }
    }
}

/// The shared source text for the functions of `templates`, when any of them keeps a range of
/// it for `Function.prototype.toString`. Code without functions copies nothing.
fn function_source(
    templates: &[Box<bytecode::CodeTemplate>],
    text: &str,
) -> Option<std::rc::Rc<str>> {
    templates
        .iter()
        .any(|template| template.source.is_some())
        .then(|| std::rc::Rc::from(text))
}

/// Installs compiled templates, charging their shared source text once against the heap limit.
/// The last of its functions to be freed releases that charge.
///
/// It takes the text, because the code that is freed last recognizes itself by holding the only
/// reference to it. A reference elsewhere would keep the charge forever.
fn register(
    vm: &mut Vm,
    templates: compiler::Templates,
    source: Option<std::rc::Rc<str>>,
    file: &std::rc::Rc<str>,
) -> Result<u32, heap::Fault> {
    let text_bytes = source.as_ref().map_or(0, |text| text.len());
    vm.heap.charge_external(text_bytes)?;
    let registered = register_codes(vm, templates, source.as_ref(), file);
    if registered.is_err() {
        // The released codes did not free the text: `source` still refers to it.
        vm.heap.release_external(text_bytes);
    }
    registered
}

/// Installs compiled templates, returning the runtime index of the script code. Slots freed
/// by the collector are reused, so template indices are mapped through `slots`.
fn register_codes(
    vm: &mut Vm,
    templates: compiler::Templates,
    source: Option<&std::rc::Rc<str>>,
    file: &std::rc::Rc<str>,
) -> Result<u32, heap::Fault> {
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(templates.len())
        .map_err(|_| heap::Fault::OUT_OF_MEMORY)?;
    for _ in 0..templates.len() {
        match vm.claim_code_slot() {
            Ok(slot) => slots.push(slot),
            Err(fault) => {
                vm.release_code_slots(&slots);
                return Err(fault);
            }
        }
    }
    let script = slots
        .first()
        .copied()
        .ok_or(heap::Fault(&Failure::Internal("empty script")))?;
    for (template, &slot) in templates.into_iter().zip(&slots) {
        let template = *template;
        let mut constants = Vec::new();
        if constants
            .try_reserve_exact(template.constants.len())
            .is_err()
        {
            vm.release_code_slots(&slots);
            return Err(heap::Fault::OUT_OF_MEMORY);
        }
        for constant in template.constants.into_vec() {
            constants.push(match constant {
                Constant::Number(number) => Value::number(number),
                Constant::BigInt(number) => Value::small_bigint(number),
                Constant::String(string) => match vm.heap.alloc_string(string) {
                    Ok(handle) => Value::string(handle),
                    Err(fault) => {
                        // No collection runs during registration, so nothing else can
                        // have claimed or freed these slots meanwhile.
                        vm.release_code_slots(&slots);
                        return Err(fault);
                    }
                },
            });
        }
        let mut children = Vec::new();
        if children.try_reserve_exact(template.children.len()).is_err() {
            vm.release_code_slots(&slots);
            return Err(heap::Fault::OUT_OF_MEMORY);
        }
        children.extend(
            template
                .children
                .iter()
                .map(|&child| slots.get(child).copied().unwrap_or(u32::MAX)),
        );
        let frame_entry = if template.arguments_reg.is_some()
            || template.rest_reg.is_some()
            || template.home_reg.is_some()
            || template.new_target_reg.is_some()
        {
            bytecode::FrameEntry::General
        } else if template.is_arrow || template.is_strict || !template.reads_this {
            bytecode::FrameEntry::Plain
        } else {
            bytecode::FrameEntry::Sloppy
        };
        let installed = vm.install_code(
            slot,
            Code {
                serial: 0,
                instrs: template.instrs,
                names: template.names,
                constants: Box::default(),
                ics: Box::default(),
                children: children.into_boxed_slice(),
                handlers: template.handlers,
                frame_size: template.frame_size,
                param_count: template.param_count,
                frame_entry,
                arguments_reg: template.arguments_reg,
                rest_reg: template.rest_reg,
                home_reg: template.home_reg,
                new_target_reg: template.new_target_reg,
                templates: template.templates,
                is_arrow: template.is_arrow,
                is_method: template.is_method,
                is_generator: template.is_generator,
                is_async: template.is_async,
                is_strict: template.is_strict,
                unmapped_arguments: template.unmapped_arguments,
                is_class_constructor: template.is_class_constructor,
                is_derived: template.is_derived,
                needs_parent_env: template.needs_parent_env,
                length: template.length,
                name: template.name,
                extra: template.extra,
                realm: vm.realm_id,
                file: std::rc::Rc::clone(file),
                positions: template.positions,
                source: template.source.and_then(|(start, end)| {
                    Some(bytecode::FunctionSource {
                        text: std::rc::Rc::clone(source?),
                        start,
                        end,
                    })
                }),
            },
            constants,
            usize::from(template.ic_count),
        );
        if let Err(fault) = installed {
            vm.release_code_slots(&slots);
            return Err(fault);
        }
    }
    Ok(script)
}

/// Takes the global declarations from the template of a compiled script.
fn take_globals(templates: &mut [Box<bytecode::CodeTemplate>]) -> GlobalDeclarations {
    let script = templates.first_mut();
    let declared = script.and_then(|script| script.declared.take());
    declared.map_or_else(GlobalDeclarations::default, |declared| *declared)
}

/// The runtime part of GlobalDeclarationInstantiation and EvalDeclarationInstantiation
/// (ECMA-262 16.1.7, 19.2.1.3), after the compiler has rejected names that clash with earlier
/// declarations. Checks that each binding can be declared (HasRestrictedGlobalProperty,
/// CanDeclareGlobalFunction, CanDeclareGlobalVar) before creating any of them. Script
/// bindings are not configurable; eval ones are. A function binding starts out undefined: the
/// script stores its closure before running. Lexical bindings start in their dead zone.
fn declare_globals(
    vm: &mut Vm,
    declarations: &GlobalDeclarations,
    configurable: bool,
) -> VmResult<()> {
    let GlobalDeclarations {
        globals,
        functions,
        lexicals,
    } = declarations;
    let functions = *functions;
    let global = vm.realm.global;
    for &(atom, _) in lexicals {
        if builtins::own_descriptor(vm, global, ops::Key::Atom(atom))?
            .is_some_and(|current| current.configurable == Some(false))
        {
            return Err(vm.throw_error(
                ErrorKind::Syntax,
                "cannot redeclare a restricted global property",
            ));
        }
    }
    let extensible = vm.is_extensible_object(global)?;
    for (index, &atom) in globals.iter().enumerate() {
        let allowed = match builtins::own_descriptor(vm, global, ops::Key::Atom(atom))? {
            None => extensible,
            Some(_) if index >= functions => true,
            Some(current) => {
                current.configurable == Some(true)
                    || (!current.is_accessor()
                        && current.writable == Some(true)
                        && current.enumerable == Some(true))
            }
        };
        if !allowed {
            return Err(vm.throw_error(ErrorKind::Type, "cannot declare a global binding"));
        }
    }
    for (index, &atom) in globals.iter().enumerate() {
        let define = match builtins::own_descriptor(vm, global, ops::Key::Atom(atom))? {
            None => true,
            Some(current) => index < functions && current.configurable == Some(true),
        };
        if define {
            let desc = ops::PropertyDescriptor {
                value: Some(Value::UNDEFINED),
                writable: Some(true),
                get: None,
                set: None,
                enumerable: Some(true),
                configurable: Some(configurable),
            };
            if !vm.define_property(global, ops::Key::Atom(atom), desc)? {
                return Err(vm.throw_error(ErrorKind::Type, "cannot declare a global binding"));
            }
        }
    }
    vm.global_names
        .lexicals
        .try_reserve(lexicals.len())
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    let scope = vm.realm.script_scope;
    for &(atom, constant) in lexicals {
        let expected = vm.global_names.lexicals.len();
        let (_, slot) = vm
            .heap
            .add_property_with(scope, atom, Value::HOLE, heap::ATTR_WRITABLE)?;
        if usize::try_from(slot).ok() != Some(expected) {
            return Err(Exn(&Failure::Internal("script scope slot out of order")));
        }
        vm.global_names
            .lexicals
            .insert(atom, compiler::ScriptLexical { slot, constant });
    }
    Ok(())
}

/// An indirect `eval`: parses, compiles and runs `source` as eval code in the global scope.
/// A direct eval runs through [`direct_eval`] instead.
pub(crate) fn global_eval(vm: &mut Vm, source: &string::JsStr) -> VmResult<Value> {
    let (body, text) = parse_source(vm, source)?;
    run_global_script(vm, body, &text, compiler::ScriptKind::Eval)
}

/// ParseScript and ScriptEvaluation of `source` as a new Script in the realm, for a host's
/// script evaluation hook.
pub(crate) fn eval_script(vm: &mut Vm, source: &string::JsStr) -> VmResult<Value> {
    let (body, text) = parse_source(vm, source)?;
    run_global_script(vm, body, &text, compiler::ScriptKind::Nested)
}

/// Checks that a part of a dynamic function, assembled with the other part empty, is exactly one
/// function expression.
pub(crate) fn check_dynamic_function(vm: &mut Vm, source: SourceText) -> VmResult<()> {
    let (body, _) = parse_text(vm, source)?;
    match body.as_slice() {
        [ast::Stmt::Expr(ast::Expr::Function(_))] => Ok(()),
        _ => Err(vm.throw_error(ErrorKind::Syntax, "function body is not a single function")),
    }
}

/// CreateDynamicFunction for the Function constructor. The source must be exactly one function
/// expression, so a body cannot close the wrapper early and append statements.
pub(crate) fn dynamic_function(vm: &mut Vm, source: SourceText) -> VmResult<Value> {
    let (mut body, text) = parse_text(vm, source)?;
    let [ast::Stmt::Expr(ast::Expr::Function(function))] = body.as_mut_slice() else {
        return Err(vm.throw_error(ErrorKind::Syntax, "function body is not a single function"));
    };
    // The source names the function `anonymous` for its text, but that name is not bound in
    // its body (ECMA-262 20.2.1.1.1 CreateDynamicFunction).
    let function = std::rc::Rc::get_mut(function)
        .ok_or(Exn(&Failure::Internal("dynamic function node is shared")))?;
    function.name = None;
    function.self_binding = false;
    let available = vm.heap.available_bytes();
    let cancellation = vm.cancellation();
    let compiled = compiler::compile_function(
        function,
        "anonymous",
        &mut vm.heap.atoms,
        available,
        cancellation,
        &vm.global_names,
        &text,
    );
    let templates = compiled.map_err(|error| compile_failure(vm, error, &text))?;
    drop(body);
    let text = function_source(&templates, &text);
    let file = std::rc::Rc::clone(&vm.files.input);
    let code = register(vm, templates, text, &file).map_err(Exn::from)?;
    vm.make_closure(code, Some(heap::NO_OBJECT))
}

/// What a unit that did not compile throws, or how it ends the script.
fn compile_failure(vm: &mut Vm, error: compiler::CompileError, source: &str) -> Exn {
    match error {
        compiler::CompileError::Source(error) => vm.source_failure(error, source),
        compiler::CompileError::OutOfMemory => Exn::OUT_OF_MEMORY,
        compiler::CompileError::Interrupted(reason) => Exn::interrupted(reason),
    }
}

/// PerformEval for a direct eval (ECMA-262 19.2.1.1): the code runs in the caller's
/// environment `env`, with the bindings and context that `scope` recorded at the call.
pub(crate) fn direct_eval(
    vm: &mut Vm,
    source: &string::JsStr,
    scope: &compiler::EvalScope,
    env: u32,
) -> VmResult<Value> {
    vm.check_native_stack()?;
    if source.len() > vm.limits.source_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    vm.need(source.len().saturating_mul(SOURCE_WORK))?;
    let (source, lone) = source.to_source_text();
    if source.len() > vm.limits.source_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    let body = match parser::Parser::with_lone_surrogates(&source, &lone)
        .with_stack(vm.stack_guard())
        .parse_eval(scope.is_strict(), scope.context(), scope.private_names())
    {
        Ok(body) => body,
        Err(error) => return Err(vm.source_failure(error, &source)),
    };
    let available = vm.heap.available_bytes();
    let cancellation = vm.cancellation();
    let compiled = compiler::compile_direct_eval(
        &body,
        &mut vm.heap.atoms,
        available,
        cancellation,
        scope,
        &vm.global_names,
        &source,
    );
    let mut templates = compiled.map_err(|error| compile_failure(vm, error, &source))?;
    drop(body);
    let declarations = take_globals(&mut templates);
    let text = function_source(&templates, &source);
    let file = std::rc::Rc::clone(&vm.files.input);
    let code = register(vm, templates, text, &file).map_err(Exn::from)?;
    declare_globals(vm, &declarations, true)?;
    vm.run_eval_code(code, env)
}

fn parse_source(vm: &mut Vm, source: &string::JsStr) -> VmResult<(Vec<ast::Stmt>, String)> {
    // Dynamically generated source must obey the same cap as Runtime::eval. Without
    // this check, eval/Function could bypass the bound on transient compiler memory. The unit
    // count is checked before the text is made, and the text's byte length after.
    if source.len() > vm.limits.source_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    parse_text(vm, source.to_source_text())
}

/// A source text, and where it has lone surrogates.
pub(crate) type SourceText = (String, Vec<(u32, u16)>);

/// The tree and the code of a script take at least about this many bytes for each byte of a long
/// source, in many small blocks. The lists that can become large are checked as they grow.
pub(crate) const SOURCE_WORK: usize = 8;

/// Fails if there is not enough memory to parse and compile `source`.
fn source_room(source: &str) -> Result<(), EvalError> {
    string::room_for_work(source.len().saturating_mul(SOURCE_WORK)).ok_or(EvalError::OutOfMemory)
}

fn parse_text(vm: &mut Vm, (source, lone): SourceText) -> VmResult<(Vec<ast::Stmt>, String)> {
    vm.check_native_stack()?;
    vm.need(source.len().saturating_mul(SOURCE_WORK))?;
    if source.len() > vm.limits.source_bytes {
        return Err(Exn::OUT_OF_MEMORY);
    }
    match parser::Parser::with_lone_surrogates(&source, &lone)
        .with_stack(vm.stack_guard())
        .parse_script()
    {
        Ok(body) => Ok((body, source)),
        Err(error) => Err(vm.source_failure(error, &source)),
    }
}

fn run_global_script(
    vm: &mut Vm,
    body: Vec<ast::Stmt>,
    text: &str,
    kind: compiler::ScriptKind,
) -> VmResult<Value> {
    let available = vm.heap.available_bytes();
    let cancellation = vm.cancellation();
    let compiled = compiler::compile_script(
        &body,
        &mut vm.heap.atoms,
        available,
        cancellation,
        kind,
        &vm.global_names,
        text,
    );
    let mut templates = compiled.map_err(|error| compile_failure(vm, error, text))?;
    drop(body);
    let declarations = take_globals(&mut templates);
    let text = function_source(&templates, text);
    let file = std::rc::Rc::clone(&vm.files.input);
    let script = register(vm, templates, text, &file).map_err(Exn::from)?;
    declare_globals(vm, &declarations, kind == compiler::ScriptKind::Eval)?;
    vm.run_script(script)
}

#[cfg(test)]
mod allocation_regressions {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn a_failed_registration_releases_its_source_text_charge() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let body = parser::Parser::new("function f() { return 1; }")
            .parse_script()
            .expect("parses");
        let vm = &mut runtime.vm;
        let available = vm.heap.available_bytes();
        let cancellation = vm.cancellation();
        let templates = compiler::compile_script(
            &body,
            &mut vm.heap.atoms,
            available,
            cancellation,
            compiler::ScriptKind::Script,
            &vm.global_names,
            "function f() { return 1; }",
        )
        .unwrap_or_else(|_| panic!("compiles"));
        let before = vm.heap.stats().external_bytes;
        // A text that leaves no room for the code: its charge succeeds, installing fails.
        let text: Rc<str> = Rc::from("x".repeat(vm.heap.available_bytes() - 8));
        let file = Rc::clone(&vm.files.script);
        assert!(register(vm, templates, Some(std::rc::Rc::clone(&text)), &file).is_err());
        assert_eq!(vm.heap.stats().external_bytes, before);
    }

    #[test]
    fn json_stringify_reuses_internal_to_json_key_without_skipping_calls() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "let calls = 0; \
                 const first = { toJSON: function() { calls++; return 1; } }; \
                 const second = { toJSON: function() { calls++; return 2; } }; \
                 const output = JSON.stringify({ first: first, second: second, again: first }); \
                 output === '{\"first\":1,\"second\":2,\"again\":1}' && calls === 3",
            )
            .expect("nested toJSON calls");
        assert_eq!(result, Completion::Bool(true));
    }

    #[test]
    fn large_object_rest_exclusions_keep_remaining_keys_and_values() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "const source = { a: 0, b: 1, c: 2, d: 3, e: 4, f: 5, g: 6, h: 7, \
                 i: 8, j: 9, k: 10, l: 11, m: 12 }; \
                 const { a, b, c, d, e, f, g, h, i, j, k, ...rest } = source; \
                 Object.keys(rest).join(',') === 'l,m' && rest.l === 11 && \
                 rest.m === 12 && source.a === 0 && source.m === 12",
            )
            .expect("large object rest");
        assert_eq!(result, Completion::Bool(true));
    }

    #[test]
    fn global_is_nan_keeps_coercive_semantics_distinct_from_number_is_nan() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "typeof isNaN === 'function' && isNaN.name === 'isNaN' && \
                 isNaN('not a number') && !isNaN('12') && \
                 !Number.isNaN('not a number') && Number.isNaN(NaN)",
            )
            .expect("isNaN global and Number methods");
        assert_eq!(result, Completion::Bool(true));
    }

    #[test]
    fn date_constructor_methods_keep_names_and_callable_identity() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "typeof Date.now === 'function' && Date.now.name === 'now' && \
                 typeof Date.parse === 'function' && Date.parse.name === 'parse' && \
                 typeof Date.UTC === 'function' && Date.UTC.name === 'UTC' && \
                 Date.now === Date.now && Date.parse === Date.parse && Date.UTC === Date.UTC",
            )
            .expect("Date constructor methods");
        assert_eq!(result, Completion::Bool(true));
    }

    #[test]
    fn opt_in_runtime_init_profile_preserves_default_behavior_and_limits() {
        let limits = Limits::default();
        let mut ordinary = Runtime::new(limits).expect("ordinary realm");
        let (mut profiled, phases) = Runtime::new_profiled(limits).expect("profiled realm");
        assert!(phases.heap + phases.realm + phases.vm > Duration::ZERO);
        let source = "function answer(x) { return x + 2; } answer(40);";
        assert_eq!(
            profiled.eval(source).expect("profiled result"),
            ordinary.eval(source).expect("ordinary result")
        );
        let small = Limits {
            heap_bytes: 1,
            ..Limits::default()
        };
        assert!(matches!(Runtime::new(small), Err(EvalError::OutOfMemory)));
        assert!(matches!(
            Runtime::new_profiled(small),
            Err(EvalError::OutOfMemory)
        ));
    }

    #[test]
    fn thrown_objects_without_a_string_name_are_described_by_their_constructor() {
        let mut runtime = Runtime::new(Limits::default()).expect("runtime");
        let error = runtime
            .eval("function Custom(m) { this.message = m; } throw new Custom('why');")
            .expect_err("throws");
        assert!(matches!(&error, EvalError::Thrown { name, message }
            if name == "Custom" && message == "why"));
        let error = runtime
            .eval("throw { name: '', constructor: Custom };")
            .expect_err("throws");
        assert!(matches!(&error, EvalError::Thrown { name, .. } if name.is_empty()));
    }

    #[test]
    fn opt_in_evaluation_profile_preserves_completion_and_error_semantics() {
        let source = "function answer(x) { return x + 2; } answer(40);";
        let mut ordinary = Runtime::new(Limits::default()).expect("ordinary realm");
        let mut profiled = Runtime::new(Limits::default()).expect("profiled realm");
        let expected = ordinary.eval(source).expect("ordinary result");
        let (result, phases) = profiled.eval_profiled(source);
        assert_eq!(result.expect("profiled result"), expected);
        assert!(phases.completed);
        let (result, phases) = profiled.eval_profiled("throw new TypeError('intentional');");
        assert!(matches!(result, Err(EvalError::Thrown { name, .. }) if name == "TypeError"));
        assert!(
            phases.completed,
            "thrown scripts still drain their checkpoint"
        );
        let (result, phases) = profiled.eval_profiled("function (");
        assert!(matches!(result, Err(EvalError::Source(_))));
        assert!(!phases.completed, "parse errors have partial timings");
        assert!(
            phases.parse > Duration::ZERO,
            "failed parsing must still be included in phase diagnostics"
        );
        assert_eq!(
            phases.compile,
            Duration::ZERO,
            "compilation did not begin after a parse error"
        );
    }

    #[test]
    fn inline_cache_holders_are_weak_and_invalidated_after_compaction() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        runtime
            .eval(
                "globalThis.data = { x: 41 };
             function reader() { return data.x + 1; }
             reader();",
            )
            .expect("create live IC site");
        let name: Vec<u16> = "reader".encode_utf16().collect();
        let code_index = runtime
            .vm
            .codes
            .iter()
            .position(|code| code.name.as_ref() == name.as_slice())
            .expect("reader code");
        assert!(
            !runtime.vm.codes[code_index].ics.is_empty(),
            "IC site exists"
        );
        let unreachable = runtime
            .vm
            .heap
            .alloc_object(Value::NULL, heap::Kind::Ordinary)
            .expect("orphan");
        let cached = |runtime: &Runtime| runtime.vm.codes[code_index].ics[0].get();
        let hold = |runtime: &Runtime, holder: u32| {
            let entry = cached(runtime);
            runtime.vm.codes[code_index].ics[0].set(crate::vm::Ic { holder, ..entry });
        };
        hold(&runtime, unreachable.0);
        runtime.collect_garbage();
        assert_eq!(
            cached(&runtime).shape,
            u32::MAX,
            "a dead holder must invalidate, not pin or alias a compacted index"
        );
        assert_eq!(
            runtime.eval("reader()").expect("slow fallback"),
            Completion::Number(42.0)
        );

        let live = runtime
            .vm
            .heap
            .alloc_object(Value::NULL, heap::Kind::Ordinary)
            .expect("live holder");
        runtime.vm.pending_completion = Value::object(live);
        hold(&runtime, live.0);
        runtime.collect_garbage();
        let forwarded = runtime.vm.pending_completion.as_object().expect("root");
        assert_eq!(
            cached(&runtime).holder,
            forwarded.0,
            "a live holder must be forwarded rather than invalidated"
        );
    }

    #[test]
    fn named_closure_strings_are_shared_and_released_with_dead_code() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        runtime
            .eval(
                "function make() { return function recurring() { return 17; }; }
             globalThis.a = make(); globalThis.b = make();",
            )
            .expect("create two closures");
        assert_eq!(
            runtime
                .eval("a.name === b.name && a.name === 'recurring' && a() === 17")
                .expect("function behavior"),
            Completion::Bool(true)
        );
        let name: Vec<u16> = "recurring".encode_utf16().collect();
        let code_index = runtime
            .vm
            .codes
            .iter()
            .position(|code| code.name.as_ref() == name.as_slice())
            .expect("recurring code");
        let cached = runtime.vm.name_values[code_index];
        assert!(
            cached.as_string().is_some(),
            "name is materialized once per code"
        );
        runtime.collect_garbage();
        assert!(
            runtime.vm.name_values[code_index].as_string().is_some(),
            "live code must forward its cached name through GC"
        );
        assert_eq!(
            runtime
                .eval("a.name === 'recurring' && b() === 17")
                .expect("post-compaction semantics"),
            Completion::Bool(true)
        );

        runtime
            .eval("a = undefined; b = undefined; make = undefined;")
            .expect("drop all functions");
        runtime.collect_garbage();
        assert_eq!(
            runtime.vm.name_values[code_index],
            Value::UNDEFINED,
            "a dead code slot must not pin an unused function-name string"
        );
    }

    #[test]
    fn regexp_retained_native_payload_charge_is_failure_atomic_and_gc_released() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let proto = runtime.vm.realm.regexp_proto;
        let before = runtime.heap_stats().external_bytes;
        let before_native = runtime.native_memory_stats();
        assert_eq!(
            before,
            before_native.compiled_code_bytes + before_native.regexp_payload_bytes
        );
        runtime.vm.heap.fail_next_object_allocation_for_test();
        let failed =
            regexp_builtins::create(&mut runtime.vm, Value::UNDEFINED, Value::UNDEFINED, proto);
        assert!(matches!(failed, Err(Exn::OUT_OF_MEMORY)));
        assert_eq!(
            runtime.heap_stats().external_bytes,
            before,
            "failed initialization must release native matcher charge"
        );

        let _unrooted =
            regexp_builtins::create(&mut runtime.vm, Value::UNDEFINED, Value::UNDEFINED, proto)
                .expect("regexp");
        let with_regexp = runtime.heap_stats().external_bytes;
        assert!(with_regexp > before, "compiled matcher must be budgeted");
        assert_eq!(runtime.native_memory_stats().regexp_entries, 1);
        runtime.collect_garbage();
        assert_eq!(
            runtime.heap_stats().external_bytes,
            before,
            "collected regexp must release the full native matcher charge"
        );
        assert!(runtime.vm.regexp_entries.is_empty());
    }

    #[test]
    fn regexp_cache_miss_does_not_publish_entry_before_object_allocation() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let before_entries = runtime.vm.regexp_entries.len();
        let before_lookup = runtime.vm.regexp_lookup.len();
        let proto = runtime.vm.realm.regexp_proto;
        runtime.vm.heap.fail_next_object_allocation_for_test();
        let failed =
            regexp_builtins::create(&mut runtime.vm, Value::UNDEFINED, Value::UNDEFINED, proto);
        assert!(matches!(failed, Err(Exn::OUT_OF_MEMORY)));
        assert_eq!(runtime.vm.regexp_entries.len(), before_entries);
        assert_eq!(runtime.vm.regexp_lookup.len(), before_lookup);

        // A later attempt must not find an index for an object that was never
        // created, and successful creation should publish exactly one entry.
        assert!(
            regexp_builtins::create(&mut runtime.vm, Value::UNDEFINED, Value::UNDEFINED, proto,)
                .is_ok()
        );
        assert_eq!(runtime.vm.regexp_entries.len(), before_entries + 1);
        assert_eq!(runtime.vm.regexp_lookup.len(), before_lookup + 1);
    }

    #[test]
    fn regexp_cache_reclaims_dead_patterns_and_remaps_live_objects() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        runtime
            .eval("new RegExp('orphan'); var retained = new RegExp('retained');")
            .expect("two distinct patterns");
        assert_eq!(runtime.vm.regexp_entries.len(), 2);
        let abandoned = Rc::downgrade(&runtime.vm.regexp_entries[0].compiled);

        // The live object originally points at entry 1. The collector must
        // reclaim entry 0 and remap entry 1 without changing observable RegExp
        // behavior or leaving a stale lookup key.
        runtime.collect_garbage();
        assert!(
            abandoned.upgrade().is_none(),
            "dead compiled pattern was retained"
        );
        assert_eq!(runtime.vm.regexp_entries.len(), 1);
        assert_eq!(runtime.vm.regexp_lookup.len(), 1);
        assert_eq!(
            runtime
                .eval("retained.test('retained')")
                .expect("live regex"),
            Completion::Bool(true)
        );

        // High-cardinality RegExp churn should not accumulate compiled native
        // payload across collections, and a surviving cache hit stays valid.
        runtime
            .eval("for (let i = 0; i < 250; i++) new RegExp('temp' + i);")
            .expect("pattern churn");
        runtime.collect_garbage();
        assert_eq!(runtime.vm.regexp_entries.len(), 1);
        assert_eq!(runtime.vm.regexp_lookup.len(), 1);
        runtime
            .eval("var same = new RegExp('retained');")
            .expect("cache hit");
        assert_eq!(runtime.vm.regexp_entries.len(), 1);
        assert_eq!(
            runtime
                .eval("same.test('retained')")
                .expect("reused compiled regex"),
            Completion::Bool(true)
        );
    }

    #[test]
    fn regexp_cache_hash_collisions_check_full_keys_and_survive_compaction() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        runtime
            .eval("var alpha = new RegExp('alpha');")
            .expect("first pattern");
        assert_eq!(runtime.vm.regexp_entries.len(), 1);

        // Force the lookup for beta to begin at alpha: an otherwise rare
        // fingerprint collision must neither reuse the wrong compiled pattern
        // nor leave dangling links after the old entry is collected.
        let beta: Vec<u16> = "beta".encode_utf16().collect();
        let fingerprint = regexp_builtins::pattern_hash(&beta, &[]);
        runtime.vm.regexp_lookup.insert(fingerprint, 0);
        runtime
            .eval("var beta = new RegExp('beta');")
            .expect("colliding pattern");
        assert_eq!(runtime.vm.regexp_entries.len(), 2);
        assert_eq!(runtime.vm.regexp_entries[1].next_same_hash, Some(0));
        assert_eq!(
            runtime
                .eval("alpha.test('alpha') && beta.test('beta') && !beta.test('alpha')")
                .expect("distinct compiled regexps"),
            Completion::Bool(true)
        );

        runtime
            .eval("alpha = undefined;")
            .expect("drop first target");
        runtime.collect_garbage();
        assert_eq!(runtime.vm.regexp_entries.len(), 1);
        assert_eq!(runtime.vm.regexp_entries[0].next_same_hash, None);
        runtime
            .eval("var beta2 = new RegExp('beta');")
            .expect("cached regex");
        assert_eq!(runtime.vm.regexp_entries.len(), 1);
        assert_eq!(
            runtime.eval("beta2.test('beta')").expect("surviving cache"),
            Completion::Bool(true)
        );
    }

    #[test]
    fn direct_script_call_preserves_recursive_and_captured_environment_semantics() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
             function capture(x) { return function(y) { return x + y; }; }
             var f = capture(4);
             fib(8) + f(2) + f(3);",
            )
            .expect("direct recursive and captured calls");
        assert_eq!(result, Completion::Number(34.0));
        // Class constructors still throw when called without new; they must
        // not accidentally become ordinary closure calls on the fast path.
        let error = runtime
            .eval("class OnlyNew {} OnlyNew();")
            .expect_err("class call");
        assert!(matches!(error, EvalError::Thrown { name, .. } if name == "TypeError"));
    }

    #[test]
    fn idle_gc_safely_trims_native_stack_high_water_capacity() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        runtime
            .eval("var held = { answer: 42 };")
            .expect("keep reachable state");
        // Model the high-water mark of a transient deep call chain without
        // requiring a fragile host stack depth or an expensive recursive test.
        runtime
            .vm
            .stack
            .try_reserve_exact(128 * 1024)
            .expect("stack reserve");
        runtime
            .vm
            .frames
            .try_reserve_exact(8 * 1024)
            .expect("frame reserve");
        let stack_before = runtime.vm.stack.capacity();
        let frames_before = runtime.vm.frames.capacity();
        assert!(stack_before > 64 * 1024 && frames_before > 2 * 1024);
        runtime.collect_garbage();
        // Vec::shrink_to may retain allocator-specific extra capacity; it
        // must never grow either buffer or discard any reachable JS state.
        assert!(runtime.vm.stack.capacity() <= stack_before);
        assert!(runtime.vm.frames.capacity() <= frames_before);
        assert_eq!(
            runtime.eval("held.answer").expect("live object after GC"),
            Completion::Number(42.0)
        );
    }

    #[test]
    fn regexp_last_index_atom_reused_through_cache_churn_and_gc() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let atom = runtime
            .vm
            .regexp_last_index_atom()
            .expect("intern lastIndex");
        runtime
            .eval(
                "var retained = new RegExp('a', 'g');
             for (let i = 0; i < 256; i++) new RegExp('p' + i);
             retained.exec('ba');",
            )
            .expect("RegExp churn");
        runtime.collect_garbage();
        assert_eq!(
            runtime.vm.regexp_last_index_atom().expect("cached atom"),
            atom
        );
        assert_eq!(
            runtime.eval("retained.lastIndex").expect("state preserved"),
            Completion::Number(2.0)
        );
    }

    #[test]
    fn regexp_churn_triggers_collection_without_explicit_heap_pressure() {
        let mut runtime = Runtime::new(Limits::default()).expect("realm");
        let before = runtime.heap_stats().collections;
        runtime
            .eval("for (let i = 0; i < 600; i++) new RegExp('churn-' + i);")
            .expect("many distinct compiled patterns");
        assert!(
            runtime.heap_stats().collections > before,
            "native regex churn must trigger a GC checkpoint"
        );
        assert!(
            runtime.vm.regexp_entries.len() < 2 * 128,
            "obsolete compiled patterns must not remain unbounded"
        );
    }
}
