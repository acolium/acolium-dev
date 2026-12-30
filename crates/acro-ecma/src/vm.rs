//! Interpreter core: frames, dispatch loop, calls and exception unwinding.
//!
//! JavaScript-to-JavaScript calls never recurse on the native stack: frames live in `frames`
//! and registers in one contiguous `stack`. Only host or builtin code calling back into script
//! re-enters [`Vm::run`], bounded by `max_native_depth`.

use core::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::bigint::{NumericOp, NumericUnary};
use crate::bytecode::{Arith, Code, FrameEntry, Handler, Instr, SmiArith, TemplateSite};
use crate::error::InterruptReason;
use crate::heap::{Atom, Collected, Fault, Heap, Kind, NO_OBJECT, Roots};
use crate::ops::{Key, PropertyDescriptor};
use crate::parser::{NESTING_TOO_DEEP, StackGuard};
use crate::string::{IdMap, TextBuilder};
use crate::value::{ObjRef, Value};

/// Ticks between deadline/termination checks; each back-edge and call is one tick.
const TICK_CHUNK: u64 = 4096;
/// Native work units (an element visited or a code unit compared or copied) per tick.
pub const NATIVE_UNITS_PER_TICK: u64 = 64;
/// Code slots that may be claimed between collections regardless of the live amount.
const MIN_CODE_GROWTH: usize = 1024;
/// Native regex patterns are not part of the managed heap allocation trigger.
/// Reclaim their cache at geometric intervals during high-cardinality churn.
const MIN_REGEXP_GROWTH: usize = 128;
pub const ADD_TRANSITION: u32 = u32::MAX - 1;
/// Feedback marker for an array's virtual own `length` property (not a slot or GC handle).
pub const ARRAY_LENGTH_IC: u32 = u32::MAX - 2;
/// Feedback marker for a binding of the script scope, which keeps its slot for good.
pub const SCRIPT_BINDING_IC: u32 = u32::MAX - 3;
/// Feedback marker for the place of a property in a dictionary. It is only a hint: the key there
/// is compared on each use. For a global name, `holder_shape` is how many names the script scope
/// had, as a new one could hide the property.
pub const DICTIONARY_IC: u32 = u32::MAX - 4;
/// Feedback marker for the length of a typed array, whose getter is two prototypes away. `slot` is
/// the shape of the first of these, and `holder_shape` that of %TypedArray%.prototype.
pub const TYPED_LENGTH_IC: u32 = u32::MAX - 5;
/// Feedback marker for a read of an accessor of the object, or of its prototype: `slot` is where
/// that one has it, and `holder_shape` is its shape, which also says that this is an accessor. If
/// it is that of the object, the object has it, as a prototype of that shape would not be asked.
pub const GETTER_IC: u32 = u32::MAX - 6;
/// As [`GETTER_IC`], for a write.
pub const SETTER_IC: u32 = u32::MAX - 7;
/// Bytes per code slot across `codes`, `name_values` and `free_codes`.
const CODE_SLOT_BYTES: usize =
    core::mem::size_of::<Rc<Code>>() + core::mem::size_of::<Value>() + core::mem::size_of::<u32>();

/// Heap-limit charge for one installed code: its `Rc` allocation, arrays, constants and
/// inline caches.
#[must_use]
pub fn code_bytes(
    instrs: usize,
    names: usize,
    children: usize,
    handlers: usize,
    constants: usize,
    ics: usize,
    other: usize,
) -> usize {
    2 * core::mem::size_of::<usize>()
        + core::mem::size_of::<Code>()
        + instrs * core::mem::size_of::<Instr>()
        + names * core::mem::size_of::<Atom>()
        + children * core::mem::size_of::<u32>()
        + handlers * core::mem::size_of::<Handler>()
        + constants * core::mem::size_of::<Value>()
        + ics * core::mem::size_of::<Ic>()
        + other
}

/// The charge held by an installed slot; the shared empty placeholder holds none.
fn slot_bytes(code: &Rc<Code>, empty: &Rc<Code>) -> usize {
    if Rc::ptr_eq(code, empty) {
        return 0;
    }
    code_bytes(
        code.instrs.len(),
        code.names.len(),
        code.children.len(),
        code.handlers.len(),
        code.constants.len(),
        code.ics.len(),
        code.extra.as_ref().map_or(0, |extra| extra.bytes()) + code.positions.bytes(),
    )
}

/// Visits the constants of `code`, for the collector.
fn visit_constants(code: &Code, visitor: &mut dyn FnMut(&mut Value)) {
    for constant in &code.constants {
        let mut value = constant.get();
        visitor(&mut value);
        constant.set(value);
    }
}

/// `count` cells that hold `values`.
fn cells<T>(count: usize, values: impl Iterator<Item = T>) -> Result<Box<[Cell<T>]>, Fault> {
    let mut cells = Vec::new();
    cells
        .try_reserve_exact(count)
        .map_err(|_| Fault::OUT_OF_MEMORY)?;
    cells.extend(values.map(Cell::new));
    Ok(cells.into_boxed_slice())
}

/// The charge for shared source text that freeing `code` releases: the whole text when `code`
/// holds the last reference to it. [`crate::register`] charges each shared text once.
fn source_release(code: &Rc<Code>) -> usize {
    match &code.source {
        Some(source) if Rc::strong_count(code) == 1 && Rc::strong_count(&source.text) == 1 => {
            source.text.len()
        }
        _ => 0,
    }
}

/// What ends work early: the clock, the host and the native stack. The interpreter and the
/// compiler share it.
#[derive(Clone)]
pub struct Cancellation {
    terminate: Arc<AtomicBool>,
    deadline: Option<Instant>,
    pub stack: StackGuard,
}

impl Cancellation {
    /// Reports a termination request (consuming it) or an expired deadline.
    #[must_use]
    pub fn check(&self) -> Option<InterruptReason> {
        if self.terminate.swap(false, Ordering::Relaxed) {
            return Some(InterruptReason::Terminated);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Some(InterruptReason::Deadline);
        }
        None
    }
}

/// Why an operation has no result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A JavaScript exception; the value is in `Vm::exception`.
    Thrown,
    OutOfMemory,
    /// A string would exceed the maximum length; script sees a `RangeError`. Only concatenation
    /// creates long strings, and it reports that itself. Elsewhere this is `OutOfMemory`.
    StringTooLong,
    Interrupted(InterruptReason),
    Internal(&'static str),
    /// No error: the frame of a function is the last one now, and its result is that of the
    /// instruction. Only an instruction whose result is just its accumulator gets this.
    Entered,
}

/// The failure of an operation of the machine. It is one word, so a result with a value fits in
/// two registers, and the many calls of the instruction loop need no memory for theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exn(pub &'static Failure);

impl Exn {
    pub const THROWN: Self = Self(&Failure::Thrown);
    pub const OUT_OF_MEMORY: Self = Self(&Failure::OutOfMemory);
    pub const ENTERED: Self = Self(&Failure::Entered);

    /// Whether no more jobs may run after this.
    pub fn stops_jobs(self) -> bool {
        !matches!(self.0, Failure::Thrown | Failure::Entered)
    }

    pub const fn interrupted(reason: InterruptReason) -> Self {
        Self(match reason {
            InterruptReason::Budget => &Failure::Interrupted(InterruptReason::Budget),
            InterruptReason::Deadline => &Failure::Interrupted(InterruptReason::Deadline),
            InterruptReason::Terminated => &Failure::Interrupted(InterruptReason::Terminated),
        })
    }
}

impl From<Fault> for Exn {
    #[inline]
    fn from(fault: Fault) -> Self {
        Self(fault.0)
    }
}

pub type VmResult<T> = Result<T, Exn>;

/// The places of [`Vm::known_keys`].
pub(crate) const KNOWN_KEYS: usize = 32;

#[derive(Clone, Copy, Debug)]
pub struct Ic {
    pub shape: u32,
    pub slot: u32,
    /// `NO_OBJECT` for a slot, one of the other markers below, else the holder object.
    pub holder: u32,
    /// Holder shape, or the post-transition shape for `ADD_TRANSITION`.
    pub holder_shape: u32,
}

pub const EMPTY_IC: Ic = Ic {
    shape: u32::MAX,
    slot: 0,
    holder: NO_OBJECT,
    holder_shape: u32::MAX,
};

/// What the call lists of errors name scripts, and code that is made from a string.
pub(crate) struct Files {
    pub script: Rc<str>,
    pub input: Rc<str>,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub code: u32,
    pub pc: u32,
    pub base: u32,
    /// Where the registers of this frame and of all frames below it end. That can be above its own:
    /// the arguments of a call are in registers of the caller, which can have more of them.
    pub end: u32,
    pub env: u32,
    pub callee: Value,
    /// The object allocated by `new`, returned unless the constructor returns an object.
    pub construct: Value,
    /// The `new.target` of a construct, which is undefined for a call.
    pub new_target: Value,
    /// Set on frames entered from native code; returning from it leaves [`Vm::run`].
    pub entry: bool,
    /// Set on frames of a setter that a store entered, whose result is `construct` in any case.
    pub setter: bool,
    /// The generator a resumed generator body belongs to; `Yield` saves the frame into it.
    pub generator: Value,
}

#[derive(Clone, Copy, Debug)]
pub struct Realm {
    /// A handle above all of the handles here, except those of `regexp_statics` and
    /// `stack_traces`.
    pub(crate) handles_end: u32,
    pub global: ObjRef,
    pub object_proto: ObjRef,
    pub function_proto: ObjRef,
    /// %ThrowTypeError%, the getter and setter of a strict arguments object's `callee`.
    pub throw_type_error: ObjRef,
    pub array_proto: ObjRef,
    /// Original %Array.prototype.values%, used as arguments @@iterator.
    pub array_values: ObjRef,
    pub string_proto: ObjRef,
    pub error_proto: ObjRef,
    pub type_error_proto: ObjRef,
    pub range_error_proto: ObjRef,
    pub reference_error_proto: ObjRef,
    pub syntax_error_proto: ObjRef,
    pub eval_error_proto: ObjRef,
    pub uri_error_proto: ObjRef,
    pub aggregate_error_proto: ObjRef,
    pub weak_ref_proto: ObjRef,
    pub finalization_registry_proto: ObjRef,
    pub shared_array_buffer_proto: ObjRef,
    pub data_view_proto: ObjRef,
    pub number_proto: ObjRef,
    pub boolean_proto: ObjRef,
    pub symbol_proto: ObjRef,
    pub regexp_proto: ObjRef,
    /// %RegExp%, the default constructor of `SpeciesConstructor` for a RegExp.
    pub regexp_ctor: ObjRef,
    pub array_iterator_proto: ObjRef,
    pub date_proto: ObjRef,
    pub iterator_proto: ObjRef,
    pub generator_proto: ObjRef,
    pub promise_proto: ObjRef,
    /// The queue of promise jobs; entries before `job_head` have already run.
    pub job_queue: ObjRef,
    pub string_iterator_proto: ObjRef,
    pub regexp_string_iterator_proto: ObjRef,
    /// The prototype of generator functions, which carries `Symbol.toStringTag`.
    pub generator_function_proto: ObjRef,
    /// The prototype of async functions, which carries `Symbol.toStringTag`.
    pub async_function_proto: ObjRef,
    /// The prototype of async generator functions, which carries `Symbol.toStringTag`.
    pub async_generator_function_proto: ObjRef,
    /// The prototype of async generator objects, whose `next`, `return` and `throw` queue requests.
    pub async_generator_proto: ObjRef,
    /// The prototype of async iterators, which has `Symbol.asyncIterator`.
    pub async_iterator_proto: ObjRef,
    /// The prototype of the async iterators that wrap a sync iterator for `yield*`.
    pub async_from_sync_proto: ObjRef,
    pub map_proto: ObjRef,
    pub set_proto: ObjRef,
    pub weak_map_proto: ObjRef,
    pub weak_set_proto: ObjRef,
    pub map_iterator_proto: ObjRef,
    /// The `Iterator` constructor, and the prototypes of the helper objects and of the wrappers that
    /// `Iterator.from` makes.
    pub iterator_ctor: ObjRef,
    pub iterator_helper_proto: ObjRef,
    pub disposable_stack_proto: ObjRef,
    pub async_disposable_stack_proto: ObjRef,
    pub suppressed_error_proto: ObjRef,
    pub wrap_iterator_proto: ObjRef,
    pub set_iterator_proto: ObjRef,
    pub bigint_proto: ObjRef,
    pub array_buffer_proto: ObjRef,
    /// %ArrayBuffer%, the default species of `ArrayBuffer.prototype.slice`.
    pub array_buffer_ctor: ObjRef,
    /// %SharedArrayBuffer%, the default species of `SharedArrayBuffer.prototype.slice`.
    pub shared_array_buffer_ctor: ObjRef,
    /// %AbstractModuleSource%.prototype, which every module source object inherits from.
    pub abstract_module_source_proto: ObjRef,
    /// %AbstractModuleSource%, which no global names.
    pub abstract_module_source_ctor: ObjRef,
    /// %ShadowRealm.prototype%.
    pub shadow_realm_proto: ObjRef,
    /// The Temporal object, or %Object.prototype% until the host defines `Temporal`
    /// (`Runtime::define_temporal`).
    pub temporal: ObjRef,
    /// The prototypes of the Temporal classes, indexed by their `Kind::Temporal` class. Until
    /// the host defines `Temporal` each is %Object.prototype%.
    pub temporal_protos: [ObjRef; crate::temporal::CLASS_COUNT],
    /// Whether the host defined `Temporal`.
    pub temporal_defined: bool,
    /// The Intl object, or %Object.prototype% until the host defines `Intl`
    /// (`Runtime::define_intl`).
    pub intl: ObjRef,
    /// The prototypes of the Intl classes, indexed by their `Kind::Intl` class. Until the host
    /// defines `Intl` each is %Object.prototype%.
    pub intl_protos: [ObjRef; crate::intl::PROTO_COUNT],
    /// The object whose `symbol` property is %Intl%.[[FallbackSymbol]].
    pub intl_fallback: ObjRef,
    /// Whether the host defined `Intl`, which makes the `toLocaleString` methods use it.
    pub intl_defined: bool,
    pub typed_array_proto: ObjRef,
    /// The prototypes of the twelve typed array constructors, in `Element::ALL` order.
    pub typed_protos: [ObjRef; 12],
    /// The constructors of the twelve typed arrays, in `Element::ALL` order.
    pub typed_ctors: [ObjRef; 12],
    /// Holds the script-scope bindings (scripts' top-level `let`, `const` and `class`) in its
    /// property slots, in declaration order; `Vm::global_names` maps names to slots. Never
    /// exposed to script code.
    pub script_scope: ObjRef,
    /// The legacy static properties of this realm's %RegExp%, such as `RegExp.lastMatch`.
    pub regexp_statics: crate::regexp_builtins::RegExpStatics,
    pub stack_traces: crate::stack_trace::StackTraces,
}

impl Realm {
    pub(crate) fn handles_mut(&mut self) -> Vec<&mut ObjRef> {
        let mut handles: Vec<&mut ObjRef> = vec![
            &mut self.global,
            &mut self.object_proto,
            &mut self.function_proto,
            &mut self.throw_type_error,
            &mut self.array_proto,
            &mut self.array_values,
            &mut self.string_proto,
            &mut self.error_proto,
            &mut self.type_error_proto,
            &mut self.range_error_proto,
            &mut self.reference_error_proto,
            &mut self.syntax_error_proto,
            &mut self.eval_error_proto,
            &mut self.uri_error_proto,
            &mut self.aggregate_error_proto,
            &mut self.number_proto,
            &mut self.boolean_proto,
            &mut self.symbol_proto,
            &mut self.regexp_proto,
            &mut self.regexp_ctor,
            &mut self.array_iterator_proto,
            &mut self.date_proto,
            &mut self.iterator_proto,
            &mut self.generator_proto,
            &mut self.promise_proto,
            &mut self.job_queue,
            &mut self.string_iterator_proto,
            &mut self.regexp_string_iterator_proto,
            &mut self.generator_function_proto,
            &mut self.async_function_proto,
            &mut self.async_generator_function_proto,
            &mut self.async_generator_proto,
            &mut self.async_iterator_proto,
            &mut self.async_from_sync_proto,
            &mut self.map_proto,
            &mut self.set_proto,
            &mut self.weak_map_proto,
            &mut self.weak_set_proto,
            &mut self.map_iterator_proto,
            &mut self.iterator_ctor,
            &mut self.iterator_helper_proto,
            &mut self.disposable_stack_proto,
            &mut self.async_disposable_stack_proto,
            &mut self.suppressed_error_proto,
            &mut self.wrap_iterator_proto,
            &mut self.set_iterator_proto,
            &mut self.bigint_proto,
            &mut self.array_buffer_proto,
            &mut self.array_buffer_ctor,
            &mut self.shared_array_buffer_ctor,
            &mut self.abstract_module_source_proto,
            &mut self.abstract_module_source_ctor,
            &mut self.shadow_realm_proto,
            &mut self.temporal,
            &mut self.intl,
            &mut self.intl_fallback,
            &mut self.script_scope,
            &mut self.typed_array_proto,
            &mut self.weak_ref_proto,
            &mut self.finalization_registry_proto,
            &mut self.shared_array_buffer_proto,
            &mut self.data_view_proto,
        ];
        handles.extend(self.typed_protos.iter_mut());
        handles.extend(self.temporal_protos.iter_mut());
        handles.extend(self.intl_protos.iter_mut());
        handles.extend(self.typed_ctors.iter_mut());
        handles
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ErrorKind {
    Error,
    Type,
    Range,
    Reference,
    Syntax,
    Uri,
}

pub struct VmLimits {
    pub max_stack_values: usize,
    pub max_frames: usize,
    pub max_native_depth: u32,
    pub native_stack_bytes: usize,
    pub tick_budget: u64,
    pub source_bytes: usize,
}

/// How a built-in's loop over calls of one callback goes on when the callback returns `result`.
/// It puts the next arguments in place and gives their number. The result is 0, with nothing
/// changed, if the loop ends or the next step may run script, which leaves it to the built-in.
type Step = fn(&mut Vm, &mut Rounds, Value, &mut [Value; 4]) -> usize;

/// The state of such a loop, for [`Vm::call_rounds`].
#[derive(Clone, Copy)]
pub(crate) struct Rounds {
    step: Step,
    /// The index that the frame of the callback has.
    depth: usize,
    /// Where the roots of the built-in begin.
    pub(crate) at: usize,
    /// The places of the callback and its receiver in the roots.
    callback: usize,
    this: Option<usize>,
    /// The index of the element that the callback was called for.
    pub(crate) index: u64,
    /// How many elements follow it.
    pub(crate) left: u64,
    /// How many elements a filter has kept.
    pub(crate) count: u64,
}

impl Rounds {
    const NONE: Self = Self::new(|_, _, _, _| 0, 0, 0, None);

    pub(crate) const fn new(step: Step, at: usize, callback: usize, this: Option<usize>) -> Self {
        Self {
            step,
            depth: usize::MAX,
            at,
            callback,
            this,
            index: 0,
            left: 0,
            count: 0,
        }
    }
}

pub struct Vm {
    pub heap: Heap,
    /// The loop of the running call by [`Vm::call_rounds`].
    rounds: Rounds,
    /// The sorts with a comparator that are under way, innermost last.
    pub(crate) merges: Vec<crate::builtins::Merge>,
    pub codes: Vec<Rc<Code>>,
    /// Heap constants per code index; collector roots.
    /// Lazily materialized immutable function names, indexed by compiled Code.
    /// Traced only while their code is live; dead code slots clear their cache.
    pub(crate) name_values: Vec<Value>,
    pub stack: Vec<Value>,
    pub frames: Vec<Frame>,
    /// The current realm's intrinsics and global object.
    pub realm: Realm,
    /// The index of the current realm in `realms`.
    pub(crate) realm_id: u16,
    /// The realms that native code on the stack goes back to (`Vm::in_realm`).
    pub(crate) realm_callers: Vec<u16>,
    /// The ids of realms that were freed, which new ones take. It has room for every realm.
    pub(crate) free_realms: Vec<u16>,
    /// Every realm of the agent by index; the current one's entry is empty while its records
    /// are in `realm` and `global_names`.
    pub(crate) realms: Vec<Option<crate::realms::InactiveRealm>>,
    /// The globals the host defined, which realms the host creates also get.
    pub(crate) host_globals: Vec<(Rc<str>, crate::realms::HostGlobal)>,
    /// The script the host's realm creator runs in each new realm.
    pub(crate) realm_setup_script: Option<Rc<str>>,
    /// The shared data blocks this runtime's SharedArrayBuffers use, each with the bytes it
    /// charged to the heap; `Kind::ArrayBuffer::block` indexes it.
    /// The bodies of host functions, by the index their function objects carry.
    pub(crate) host_functions: Vec<crate::host::HostBody>,
    /// The values the host keeps (`HostHandle`); collector roots.
    pub(crate) host_handles: Vec<Option<Value>>,
    /// Where lookups along the prototypes ended, or empty before the first of them.
    pub(crate) chain_lookups: Vec<crate::chain_lookup::Entry>,
    /// The names the host keeps (`HostName`).
    pub(crate) host_names: Vec<Key>,
    /// The use of each `host_handles` slot, which a release advances; `u32::MAX` retires it.
    pub(crate) host_handle_generations: Vec<u32>,
    /// The `host_handles` slots to use again, with room for all of them.
    pub(crate) free_host_handles: Vec<u32>,
    /// The identity of this runtime in its `HostHandle`s.
    pub(crate) host_runtime_id: u32,
    /// How other agents wake this one's waiters.
    pub(crate) agent_signal: std::sync::Arc<crate::shared_memory::AgentSignal>,
    /// The token of the next waiter of this agent.
    pub(crate) next_waiter_token: u64,
    pub(crate) shared_blocks:
        Vec<Option<(std::sync::Arc<crate::shared_memory::SharedBlock>, usize)>>,
    pub exception: Value,
    /// Script result held across the microtask drain; the collector may move it.
    pub(crate) pending_completion: Value,
    /// The global environment's declared names, which compilation resolves free names against.
    pub(crate) global_names: crate::compiler::GlobalNames,
    /// Agent-level strong roots added by WeakRef construction/successful deref.
    /// They remain live through the associated Promise-microtask checkpoint.
    pub(crate) kept_alive: Vec<Value>,
    /// GC-traced temporary roots for reentrant native operations. Each caller
    /// records a base index and truncates back to it after invoking user JS.
    pub(crate) native_roots: Vec<Value>,
    /// Deduplicates repeated derefs in expected O(1) time; rebuilt after moving GC.
    kept_lookup: HashSet<Value>,
    /// Temporary roots while a host-initiated finalization task invokes JS.
    pub(crate) cleanup_registry: Value,
    pub(crate) cleanup_held: Value,
    /// Set by `Yield` and read by the generator resume that ran it.
    pub(crate) yielded: bool,
    /// The limbs of the last results of operators on large BigInts.
    pub(crate) bigint_scratch: Vec<u64>,
    /// Set by `YieldRaw`: the yielded value is already the generator's result object.
    pub(crate) yielded_raw: bool,
    /// Set by `Await`, so that the resume that ran it can tell an await from a yield.
    pub(crate) awaiting: bool,
    /// Set when a generator resumes with `return()`, and read by the check after its `yield`.
    pub(crate) resuming_return: bool,
    /// The last identity number handed to an object used as a collection key.
    pub(crate) next_object_hash: u32,
    /// The next job to run in `Realm::job_queue`.
    pub(crate) job_head: u32,
    /// HTML microtask checkpoints are non-reentrant. Keep the active job
    /// rooted throughout its callback, even across host re-entry.
    pub(crate) job_drain_active: bool,
    pub limits: VmLimits,
    ticks_left: u64,
    budget_left: u64,
    pub deadline: Option<Instant>,
    pub terminate: Arc<AtomicBool>,
    pub native_depth: u32,
    /// The stack address of the outermost native-to-script re-entry.
    native_stack_base: usize,
    pub(crate) gc_inhibit: u32,
    /// `gc_inhibit` when the running script was entered.
    script_inhibit: u32,
    /// Counts the times that native code has entered script.
    script_entries: u32,
    /// Whether an operation runs again because it ran out of memory the first time.
    repeating: bool,
    /// The serial number of the last code.
    code_serial: u32,
    /// The shape of `{ value, done }`, once there is one.
    pub(crate) result_shape: Option<u32>,
    /// The shape of the iterators over arrays and collections, once there is one.
    pub(crate) iterator_shape: Option<u32>,
    /// The shapes of the prototypes of an iterator over an array when none had a `return` method.
    pub(crate) shapes_without_return: Option<[u32; 3]>,
    /// The shape of a DataView without properties of its own, once there is one.
    pub(crate) view_shape: Option<u32>,
    /// Receivers of active Array.prototype.join calls (circular-array guard).
    pub joining: Vec<ObjRef>,
    /// Baseline shapes for built-in Array/Object prototypes that had no indexed properties.
    /// A shape or prototype-chain change disables the packed-array append shortcut.
    pub(crate) clean_array_proto_shapes: Option<(u32, u32)>,
    /// The standard length/name shape learned from the first script closure.
    /// The collector keeps the shape; no closure or string is rooted here.
    closure_shape: Option<u32>,
    /// The template object of each tagged template site that has run, by site id.
    pub(crate) template_objects: std::collections::HashMap<u32, ObjRef>,
    /// The `new.target` of the built-in that runs, undefined for a call. Restored by `call_native`.
    pub(crate) native_new_target: Value,
    /// The patterns of RegExp objects, by the index a RegExp object's kind holds.
    pub regexp_entries: Vec<crate::regexp_builtins::RegExpEntry>,
    /// Fingerprint -> first compiled RegExp entry. Collisions are linked through
    /// RegExpEntry::next_same_hash and always checked against full UTF-16 data.
    /// No duplicate source/flags buffers are retained by this native index.
    pub regexp_lookup: IdMap<u64, u32>,
    /// The code units that `RegExp.prototype.test` matched last, kept for their buffer when it
    /// is small.
    pub(crate) regexp_scratch: crate::regexp::Scratch,
    /// Where %RegExp.prototype% has what RegExp methods read. A collection forgets it, as it may
    /// give the number of the shape to another one.
    /// The shape of %TypedArray%.prototype and the slot of `length` in it. A collection clears it.
    pub(crate) typed_length_slot: Option<(u32, u32)>,
    pub(crate) regexp_proto_slots: Option<crate::regexp_builtins::ProtoSlots>,
    /// Lazily interned stable property key: RegExp creates and executes many
    /// instances, but atoms are immutable and survive compaction.
    /// The names in compiled code that is not registered yet, during a collection.
    pub(crate) compiled_names: Vec<Atom>,
    regexp_last_index_atom: Option<Atom>,
    /// Native cache size at the last collection attempt. Advance this even
    /// after an OOM to prevent repeated collection attempts at every call.
    regexp_entries_at_last_collection: usize,
    /// Shared heap strings for fixed text such as `typeof` results; collector roots.
    pub common_strings: Vec<(&'static str, Value)>,
    /// The strings of one ASCII character, made when they are first needed.
    pub(crate) unit_strings: Vec<Value>,
    /// The strings of some names, until the next collection.
    pub(crate) name_strings: Vec<(Atom, Value)>,
    /// Strings that were property keys since the last collection, with the names that they spell,
    /// each at the place that its handle gives. None of them is an array index. These keys need
    /// no search.
    pub(crate) known_keys: [(Atom, Value); KNOWN_KEYS],
    /// Code slots freed by the collector, reused by `claim_code_slot`.
    free_codes: Vec<u32>,
    /// Placeholder held by free code slots.
    empty_code: Rc<Code>,
    pub(crate) files: Files,
    /// Set while `Error.prepareStackTrace` runs, whose own errors it is not called for.
    pub(crate) preparing_trace: bool,
    live_codes_after_collection: usize,
    code_slots_claimed: usize,
    /// Slot capacity of the code tables, charged to the heap limit.
    code_table_capacity: usize,
    /// Every module record, by index. The module map keeps them as long as their realm lives.
    pub(crate) modules: Vec<crate::module::ModuleRecord>,
    /// The places of modules that were freed, for new ones. It has room for every module.
    pub(crate) free_modules: Vec<u32>,
    /// The module map: the record of each module key and module type in each realm, since a
    /// realm evaluates its own instance of a module. Host-registered module sources are under
    /// `module::ANY_REALM`.
    pub(crate) module_map: crate::module::ModuleMap,
    /// The host's module loader.
    pub(crate) module_loader: Option<crate::module::ModuleLoader>,
    /// The next [[AsyncEvaluationOrder]].
    pub(crate) async_evaluation_count: u64,
    /// Pending `Atomics.waitAsync` waiters, in the order they began waiting.
    pub(crate) async_waiters: Vec<crate::atomics::AsyncWaiter>,
    /// AgentCanSuspend: whether `Atomics.wait` may block this agent.
    pub(crate) agent_can_suspend: bool,
    /// Whether an object with an [[IsHTMLDDA]] slot was ever made: until then no conversion
    /// reads the slot.
    pub(crate) html_dda_exists: bool,
}

struct VmRoots<'a> {
    common_strings: &'a mut [(&'static str, Value)],
    unit_strings: &'a mut [Value],
    stack: &'a mut [Value],
    joining: &'a mut [ObjRef],
    template_objects: &'a mut std::collections::HashMap<u32, ObjRef>,
    frames: &'a mut [Frame],
    realm: &'a mut Realm,
    realms: &'a mut [Option<crate::realms::InactiveRealm>],
    realm_id: u16,
    realm_callers: &'a [u16],
    free_realms: &'a mut Vec<u16>,
    module_map: &'a mut crate::module::ModuleMap,
    free_modules: &'a mut Vec<u32>,
    host_handles: &'a mut [Option<Value>],
    host_names: &'a [Key],
    chain_lookups: &'a mut Vec<crate::chain_lookup::Entry>,
    exception: &'a mut Value,
    pending_completion: &'a mut Value,
    kept_alive: &'a mut [Value],
    native_roots: &'a mut [Value],
    cleanup_registry: &'a mut Value,
    cleanup_held: &'a mut Value,
    codes: &'a mut [Rc<Code>],
    name_values: &'a mut [Value],
    free_codes: &'a mut Vec<u32>,
    empty_code: &'a Rc<Code>,
    acc: &'a mut Value,
    global_names: &'a crate::compiler::GlobalNames,
    closure_shape: Option<u32>,
    clean_array_proto_shapes: Option<(u32, u32)>,
    compiled_names: &'a [Atom],
    regexp_last_index_atom: Option<Atom>,
    modules: &'a mut [crate::module::ModuleRecord],
    async_waiters: &'a mut [crate::atomics::AsyncWaiter],
    native_new_target: &'a mut Value,
    made_shapes: [Option<u32>; 3],
    /// The serial number of the last code that native frames may refer to.
    held_codes: u32,
    /// Charges of code freed by `visit_code`, released by the heap after collection.
    released: usize,
    /// What [`Roots::objects_stay_below`] told.
    objects_stay_below: u32,
}

impl VmRoots<'_> {
    /// Code that can still run: code of active frames and live closures, the initialization
    /// code of modules not yet linked, plus everything nested in such code, whose `Closure`
    /// instructions may create closures later.
    ///
    /// Returns `None` if its scratch cannot be reserved; callers then keep all code.
    fn live_codes(&self, closure_codes: &[u32]) -> Option<Vec<bool>> {
        let mut live = Vec::new();
        live.try_reserve_exact(self.codes.len()).ok()?;
        live.resize(self.codes.len(), false);
        // Each code is some template's child at most once, so pushes are bounded up front.
        let mut pending: Vec<u32> = Vec::new();
        pending
            .try_reserve_exact(
                self.frames.len() + closure_codes.len() + self.modules.len() + self.codes.len(),
            )
            .ok()?;
        pending.extend(self.frames.iter().map(|frame| frame.code));
        pending.extend(closure_codes.iter().copied());
        pending.extend(
            self.modules
                .iter()
                .filter_map(|module| module.pending_init_code()),
        );
        if self.held_codes != 0 {
            let held = self.codes.iter().enumerate();
            pending.try_reserve_exact(self.codes.len()).ok()?;
            pending.extend(
                held.filter(|(_, code)| (1..=self.held_codes).contains(&code.serial))
                    .map(|(index, _)| index as u32),
            );
        }
        while let Some(index) = pending.pop() {
            let Some(flag) = live.get_mut(index as usize) else {
                continue;
            };
            if *flag {
                continue;
            }
            *flag = true;
            if let Some(code) = self.codes.get(index as usize) {
                pending.extend(code.children.iter().copied());
            }
        }
        Some(live)
    }
}

fn visit_realm_handles(realm: &mut Realm, visitor: &mut dyn FnMut(&mut Value)) {
    for handle in realm.handles_mut() {
        let mut value = Value::object(*handle);
        visitor(&mut value);
        if let Some(object) = value.as_object() {
            *handle = object;
        }
    }
}

impl Roots for VmRoots<'_> {
    fn objects_stay_below(&mut self, first: u32) {
        self.objects_stay_below = first;
    }

    fn visit(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
        for value in self.stack.iter_mut() {
            visitor(value);
        }
        for handle in self.joining.iter_mut() {
            let mut value = Value::object(*handle);
            visitor(&mut value);
            if let Some(object) = value.as_object() {
                *handle = object;
            }
        }
        for handle in self.template_objects.values_mut() {
            let mut value = Value::object(*handle);
            visitor(&mut value);
            if let Some(object) = value.as_object() {
                *handle = object;
            }
        }
        let units = self.unit_strings.iter_mut();
        units
            .filter(|value| !value.is_undefined())
            .for_each(&mut *visitor);
        for (_, value) in self.common_strings.iter_mut() {
            visitor(value);
        }
        for frame in self.frames.iter_mut() {
            visitor(&mut frame.callee);
            visitor(&mut frame.construct);
            visitor(&mut frame.new_target);
            // A generator body can collect while it runs (an async body resumed from the job
            // loop), so its generator moves with the rest.
            visitor(&mut frame.generator);
            if frame.env != NO_OBJECT {
                let mut env = Value::object(ObjRef(frame.env));
                visitor(&mut env);
                frame.env = env.as_object().map_or(NO_OBJECT, |env| env.0);
            }
        }
        if self.realm.handles_end > self.objects_stay_below {
            visit_realm_handles(self.realm, visitor);
        } else {
            debug_assert!(
                self.realm
                    .handles_mut()
                    .iter()
                    .all(|handle| handle.0 < self.objects_stay_below)
            );
        }
        visitor(&mut self.realm.regexp_statics.input);
        visitor(&mut self.realm.regexp_statics.subject);
        self.realm.stack_traces.visit(visitor);
        for value in self.host_handles.iter_mut().flatten() {
            visitor(value);
        }
        visitor(self.exception);
        visitor(self.pending_completion);
        for value in self.kept_alive.iter_mut() {
            visitor(value);
        }
        for value in self.native_roots.iter_mut() {
            visitor(value);
        }
        visitor(self.cleanup_registry);
        visitor(self.cleanup_held);
        visitor(self.acc);
        visitor(self.native_new_target);
        // Those of other realms are visited with their realm.
        let current = self.realm_id;
        for module in self.modules.iter_mut() {
            if module.realm == current || module.realm == crate::module::ANY_REALM {
                module.visit_values(visitor);
            }
        }
        for waiter in self.async_waiters.iter_mut() {
            waiter.visit_values(visitor);
        }
    }

    /// Frees code that can no longer run, with the template object cache entries of its tagged
    /// template sites, then visits the constants of the code that remains.
    /// Idempotent for the same `closure_codes`: the forwarding pass frees nothing more.
    fn visit_code(&mut self, closure_codes: &[u32], visitor: &mut dyn FnMut(&mut Value)) {
        let Some(live) = self.live_codes(closure_codes) else {
            // Without liveness scratch, keep every code and its cached name.
            for code in self.codes.iter() {
                visit_constants(code, visitor);
            }
            self.name_values.iter_mut().for_each(&mut *visitor);
            return;
        };
        for (index, &is_live) in live.iter().enumerate() {
            let Some(code) = self.codes.get_mut(index) else {
                continue;
            };
            if is_live {
                visit_constants(code, visitor);
                if let Some(value) = self.name_values.get_mut(index) {
                    visitor(value);
                }
            } else if !Rc::ptr_eq(code, self.empty_code) {
                if let Some(value) = self.name_values.get_mut(index) {
                    *value = Value::UNDEFINED;
                }
                // Freed code can never evaluate its tagged template sites again, so their
                // template objects need no cache entry: this collection has already marked
                // them, and the next one frees them unless script still refers to them.
                for site in code.templates.iter() {
                    self.template_objects.remove(&site.id);
                }
                self.released += slot_bytes(code, self.empty_code) + source_release(code);
                *code = Rc::clone(self.empty_code);
                self.free_codes.push(index as u32);
            }
        }
    }

    fn visit_all_code(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
        for code in self.codes.iter() {
            visit_constants(code, visitor);
        }
        self.name_values.iter_mut().for_each(&mut *visitor);
    }

    fn visit_names(&mut self, names: &mut crate::heap::LiveNames) {
        self.visit(&mut |value| names.value(*value));
        for module in self.modules.iter_mut() {
            module.visit_values(&mut |value| names.value(*value));
        }
        let inactive = self.realms.iter().flatten();
        for realm in
            core::iter::once(self.global_names).chain(inactive.map(|entry| &entry.global_names))
        {
            realm.lexicals.keys().for_each(|&atom| names.atom(atom));
        }
        // The collection has freed the code that cannot run.
        for code in self.codes.iter() {
            code.names.iter().for_each(|&atom| names.atom(atom));
            code.constants
                .iter()
                .for_each(|value| names.value(value.get()));
        }
        self.compiled_names
            .iter()
            .for_each(|&atom| names.atom(atom));
        if let Some(atom) = self.regexp_last_index_atom {
            names.atom(atom);
        }
        for key in self.host_names {
            if let Key::Atom(atom) = key {
                names.atom(*atom);
            }
        }
        let prototypes = self
            .clean_array_proto_shapes
            .map(|(array, object)| [array, object]);
        for shape in self
            .closure_shape
            .into_iter()
            .chain(self.made_shapes.into_iter().flatten())
            .chain(prototypes.into_iter().flatten())
        {
            names.shape(shape);
        }
    }

    fn forget_shapes(&mut self, names: &crate::heap::LiveNames) {
        // The numbers of shapes and names that are free now get another meaning.
        self.chain_lookups.clear();
        for site in self.codes.iter().flat_map(|code| &code.ics) {
            let entry = site.get();
            if !names.has_shape(entry.shape)
                || !names.has_shape(entry.holder_shape)
                || entry.holder == TYPED_LENGTH_IC && !names.has_shape(entry.slot)
            {
                site.set(EMPTY_IC);
            }
        }
    }

    fn realm_count(&self) -> usize {
        if self.realms.len() > 1 {
            self.realms.len()
        } else {
            0
        }
    }

    fn held_realms(&self, hold: &mut dyn FnMut(u16)) {
        // The first realm is the host's.
        hold(0);
        hold(self.realm_id);
        self.realm_callers.iter().copied().for_each(&mut *hold);
        self.frames
            .iter()
            .filter_map(|frame| self.code_realm(frame.code))
            .for_each(hold);
    }

    fn code_realm(&self, code: u32) -> Option<u16> {
        self.codes.get(code as usize).map(|code| code.realm)
    }

    fn visit_realm(&mut self, realm: u16, visitor: &mut dyn FnMut(&mut Value)) {
        if let Some(Some(entry)) = self.realms.get_mut(usize::from(realm)) {
            visit_realm_handles(&mut entry.realm, visitor);
            visitor(&mut entry.realm.regexp_statics.input);
            visitor(&mut entry.realm.regexp_statics.subject);
            entry.realm.stack_traces.visit(visitor);
            for module in self.modules.iter_mut() {
                if module.realm == realm {
                    module.visit_values(visitor);
                }
            }
        }
    }

    fn module_realm(&self, module: u32) -> Option<u16> {
        let index = module & !crate::module::DEFERRED_NAMESPACE;
        self.modules.get(index as usize).map(|module| module.realm)
    }

    fn free_realms(&mut self, live: &[bool]) {
        let is_dead = |realm: u16| live.get(usize::from(realm)) == Some(&false);
        self.module_map.retain(|key, _| !is_dead(key.2));
        for (index, module) in self.modules.iter_mut().enumerate() {
            if is_dead(module.realm) {
                module.free();
                self.free_modules.push(index as u32);
            }
        }
        for (id, entry) in self.realms.iter_mut().enumerate() {
            if entry.is_some() && live.get(id) == Some(&false) {
                *entry = None;
                self.free_realms.push(id as u16);
            }
        }
    }

    fn forward_weak(&mut self, forwarding: &crate::heap::Forwarding) {
        // IC holders are disposable hints, not strong references. Keeping
        // them alive changes WeakRef/FinalizationRegistry reachability and can
        // retain large detached prototype graphs through otherwise-live code.
        // Invalidate on death; forward survivors before the arena indices can
        // be reused, without allocating or running JavaScript.
        for site in self.codes.iter().flat_map(|code| &code.ics) {
            let entry = site.get();
            if entry.holder >= SETTER_IC {
                continue;
            }
            site.set(match forwarding.handle(entry.holder) {
                NO_OBJECT => EMPTY_IC,
                holder => Ic { holder, ..entry },
            });
        }
    }

    fn take_released_bytes(&mut self) -> usize {
        core::mem::take(&mut self.released)
    }
}

// The parts of the instruction loop that many instructions share are functions, not macros:
// without optimization each use of a macro has its own variables in the frame of the loop.

/// The instructions of `code` from the one at `at` on.
#[inline]
fn instructions_from(code: &Code, at: u32) -> Option<std::slice::Iter<'_, Instr>> {
    code.instrs.get(at as usize..).map(<[Instr]>::iter)
}

/// The place in `code` where the instructions `rest` start.
#[inline]
fn place(code: &Code, rest: &std::slice::Iter<'_, Instr>) -> usize {
    code.instrs.len() - rest.len()
}

pub(crate) enum Exit {
    Return(Value),
    Error(Exn),
    /// Goes on with the last frame, which a generator step pushed or popped. That this is outside
    /// the loop keeps its machine code as fast as it is for all other instructions.
    Switch,
}

/// What an `IteratorNext` instruction got.
pub(crate) enum LoopStep {
    Value(Value),
    Done,
    /// The frame of the generator is the last one now. Its `Yield` or its end goes on after the
    /// instruction.
    Entered,
}

/// A function that a built-in calls again and again. It is valid as long as nothing moves.
#[derive(Clone, Copy)]
pub(crate) struct Callback {
    callee: Value,
    /// For a closure with a simple frame: its code and environment, the size of its frame, the
    /// count of its parameters, and whether its `this` is the global object.
    frame: Option<(u32, u32, u16, u16, bool)>,
}

impl Vm {
    pub fn new(mut heap: Heap, realm: Realm, limits: VmLimits) -> Self {
        heap.settle();
        let budget = limits.tick_budget;
        // Capture the *post-bootstrap* prototype shapes, not empty-root shapes.
        // Checking for numeric names once avoids constructing a decimal string
        // and walking the prototype chain on every ordinary Array.push(i).
        // Inspect shape/dictionary metadata directly: building temporary
        // property lists here penalizes every newly created runtime.
        let clean_array_proto_shapes = (|| {
            let array = *heap.object(realm.array_proto).ok()?;
            let object = *heap.object(realm.object_proto).ok()?;
            if array.proto() != Value::object(realm.object_proto)
                || !object.proto().is_null()
                || Heap::element_len(&array) != 0
                || Heap::element_len(&object) != 0
            {
                return None;
            }
            if heap.has_indexed_named_property(&array).ok()?
                || heap.has_indexed_named_property(&object).ok()?
            {
                return None;
            }
            Some((array.shape, object.shape))
        })();
        Self {
            heap,
            codes: Vec::new(),
            name_values: Vec::new(),
            stack: Vec::new(),
            frames: Vec::new(),
            realm,
            realm_id: 0,
            realm_callers: Vec::new(),
            free_realms: Vec::new(),
            realms: vec![None],
            host_globals: Vec::new(),
            realm_setup_script: None,
            shared_blocks: Vec::new(),
            host_functions: Vec::new(),
            host_handles: Vec::new(),
            host_names: Vec::new(),
            chain_lookups: Vec::new(),
            host_handle_generations: Vec::new(),
            free_host_handles: Vec::new(),
            host_runtime_id: crate::host::new_runtime_id(),
            agent_signal: std::sync::Arc::default(),
            next_waiter_token: 0,
            exception: Value::UNDEFINED,
            pending_completion: Value::UNDEFINED,
            global_names: crate::compiler::GlobalNames::default(),
            kept_alive: Vec::new(),
            native_roots: Vec::new(),
            kept_lookup: HashSet::new(),
            cleanup_registry: Value::UNDEFINED,
            cleanup_held: Value::UNDEFINED,
            yielded: false,
            bigint_scratch: Vec::new(),
            yielded_raw: false,
            awaiting: false,
            resuming_return: false,
            next_object_hash: 0,
            job_head: 0,
            job_drain_active: false,
            limits,
            // Refill on the first tick so every issued tick is debited once.
            ticks_left: 0,
            budget_left: budget,
            deadline: None,
            terminate: Arc::new(AtomicBool::new(false)),
            native_depth: 0,
            native_stack_base: 0,
            gc_inhibit: 0,
            rounds: Rounds::NONE,
            merges: Vec::new(),
            script_inhibit: 0,
            script_entries: 0,
            repeating: false,
            code_serial: 0,
            result_shape: None,
            iterator_shape: None,
            shapes_without_return: None,
            view_shape: None,
            joining: Vec::new(),
            clean_array_proto_shapes,
            closure_shape: None,
            template_objects: std::collections::HashMap::new(),
            native_new_target: Value::UNDEFINED,
            regexp_entries: Vec::new(),
            regexp_lookup: IdMap::default(),
            regexp_scratch: crate::regexp::Scratch::default(),
            typed_length_slot: None,
            regexp_proto_slots: None,
            compiled_names: Vec::new(),
            regexp_last_index_atom: None,
            regexp_entries_at_last_collection: 0,
            common_strings: Vec::new(),
            unit_strings: Vec::new(),
            name_strings: Vec::new(),
            known_keys: [(crate::heap::names::NAME, Value::UNDEFINED); KNOWN_KEYS],
            free_codes: Vec::new(),
            preparing_trace: false,
            files: Files {
                script: Rc::from("eval_script"),
                input: Rc::from("<input>"),
            },
            empty_code: Rc::new(Code {
                file: Rc::from(""),
                positions: Default::default(),
                serial: 0,
                instrs: Box::default(),
                names: Box::default(),
                constants: Box::default(),
                ics: Box::default(),
                children: Box::default(),
                handlers: Box::default(),
                frame_size: 1,
                param_count: 0,
                frame_entry: FrameEntry::General,
                arguments_reg: None,
                rest_reg: None,
                home_reg: None,
                new_target_reg: None,
                templates: Box::default(),
                is_arrow: false,
                is_method: false,
                is_generator: false,
                is_async: false,
                is_strict: false,
                unmapped_arguments: false,
                is_class_constructor: false,
                is_derived: false,
                needs_parent_env: false,
                length: 0,
                name: std::rc::Rc::from(Vec::new()),
                extra: None,
                realm: 0,
                source: None,
            }),
            live_codes_after_collection: 0,
            code_slots_claimed: 0,
            code_table_capacity: 0,
            modules: Vec::new(),
            free_modules: Vec::new(),
            module_map: std::collections::HashMap::new(),
            module_loader: None,
            async_evaluation_count: 1,
            async_waiters: Vec::new(),
            agent_can_suspend: false,
            html_dda_exists: false,
        }
    }

    /// The receiver and dense length of a normal built-in Array whose entire
    /// prototype chain is proven free of indexed keys. The same guard enables
    /// safe append and last-element deletion without a general property walk.
    pub(crate) fn default_packed_array(&self, receiver: Value) -> VmResult<Option<(ObjRef, u32)>> {
        self.default_array(receiver, false)
    }

    /// [`Vm::default_packed_array`] for an operation that changes the array. An Array that was made
    /// with a length keeps it as a property while it has fewer elements. Once they are all there,
    /// this removes the property, so that the array is like any other.
    pub(crate) fn packed_array(&mut self, receiver: Value) -> VmResult<Option<(ObjRef, u32)>> {
        let found = self.default_packed_array(receiver)?;
        if found.is_some() {
            return Ok(found);
        }
        let Some((array, elements)) = self.default_array(receiver, true)? else {
            return Ok(None);
        };
        let record = self.heap.object(array)?;
        if self.array_length_of(record) != elements
            || !self
                .heap
                .is_last_property(record, crate::heap::names::LENGTH)
        {
            return Ok(None);
        }
        self.heap
            .remove_property(array, crate::heap::names::LENGTH)?;
        self.default_packed_array(receiver)
    }

    /// [`Vm::default_packed_array`], which also accepts an Array that keeps a writable length past
    /// its elements if `sparse` is set.
    pub(crate) fn default_array(
        &self,
        receiver: Value,
        sparse: bool,
    ) -> VmResult<Option<(ObjRef, u32)>> {
        let Some(array) = receiver.as_object() else {
            return Ok(None);
        };
        let record = self.heap.object(array)?;
        if !matches!(record.kind, Kind::Array)
            || record.non_extensible()
            || record.proto() != Value::object(self.realm.array_proto)
            // A numeric own descriptor can shadow a dense index. The packed
            // path cannot skip an accessor or changed descriptor even when
            // the prototype chain is pristine.
            || (!record.has_no_named_property()
                && (self
                    .heap
                    .own_property(record, crate::heap::names::LENGTH)
                    .is_some_and(|(_, attrs)| !sparse || attrs & crate::heap::ATTR_WRITABLE == 0)
                    || self.heap.has_indexed_named_property(record)?))
        {
            return Ok(None);
        }
        let start = Heap::element_len(record);
        if !self.no_inherited_indices()? {
            return Ok(None);
        }
        Ok(Some((array, start)))
    }

    /// Whether an array whose prototype is the original one inherits nothing for any index.
    #[inline(always)]
    pub(crate) fn no_inherited_indices(&self) -> VmResult<bool> {
        let Some((array_shape, object_shape)) = self.clean_array_proto_shapes else {
            return Ok(false);
        };
        // Shared shapes are immutable; adding/reconfiguring/removing a named
        // indexed property switches the prototype's shape. Dense elements and
        // links in the chain are separately checked because they do not alter
        // a shape. Thus the bootstrap proof of no indexed properties holds.
        let array_proto = self.heap.object(self.realm.array_proto)?;
        let object_proto = self.heap.object(self.realm.object_proto)?;
        Ok(array_proto.shape == array_shape
            && object_proto.shape == object_shape
            && Heap::element_len(array_proto) == 0
            && Heap::element_len(object_proto) == 0
            && array_proto.proto() == Value::object(self.realm.object_proto)
            && object_proto.proto().is_null())
    }

    /// Stores an element of a normal Array, or the one after its last, for which nothing on the
    /// prototype chain has to be asked. The result is `false` in any other case, with nothing changed.
    #[inline]
    pub(crate) fn try_store_plain(
        &mut self,
        target: Value,
        key: Value,
        value: Value,
    ) -> VmResult<bool> {
        let (Some(object), Some(number)) = (target.as_object(), key.as_number()) else {
            return Ok(false);
        };
        let record = self.heap.object(object)?;
        let Some(index) = crate::ops::index_of_number(number) else {
            return Ok(false);
        };
        if record.kind != Kind::Array || index > Heap::element_len(record) {
            return Ok(false);
        }
        let Some((array, _)) = self.default_array(target, true)? else {
            return Ok(false);
        };
        Ok(self.heap.store_element(array, index, value)?)
    }

    /// Append onto a normal Array without allocating a decimal index string
    /// or running the generic [[Set]] prototype walk per element. This is
    /// narrower than an ordinary element store: a new index must honor any
    /// inherited setter, read-only descriptor or proxy trap.
    pub(crate) fn try_append_packed_array(
        &mut self,
        receiver: Value,
        values: &[Value],
    ) -> VmResult<Option<Value>> {
        // Even zero-argument push performs Set(length), which may throw.
        if values.is_empty() {
            return Ok(None);
        }
        let Some((array, start)) = self.packed_array(receiver)? else {
            return Ok(None);
        };
        let Some(end) = u32::try_from(values.len())
            .ok()
            .and_then(|count| start.checked_add(count))
        else {
            // Beyond the final valid array index, generic push handles named
            // properties and the eventual invalid array length assignment.
            return Ok(None);
        };

        for (offset, &value) in values.iter().enumerate() {
            let index = start + offset as u32;
            // default_packed_array proved a genuine Array. Unlike Arguments,
            // its elements have no aliased environment mapping to update, so
            // the low-level dense store is exactly the observable Set result.
            if !self.heap.store_element(array, index, value)? {
                return Err(Exn(&Failure::Internal("packed Array append became sparse")));
            }
        }
        // Array.length is virtual for a dense Array with no own length slot.
        // The contiguous stores increased elem_len, so Set(length) is already
        // reflected without invoking any script and cannot be refused.
        Ok(Some(Value::number(f64::from(end))))
    }

    /// Remove an ordinary Array's present final data element. An accessor,
    /// trailing hole, read-only length, altered prototype or proxy still goes
    /// through Array.prototype.pop's observable Get/Delete/Set sequence.
    pub(crate) fn try_pop_packed_array(&mut self, receiver: Value) -> VmResult<Option<Value>> {
        let Some((array, length)) = self.packed_array(receiver)? else {
            return Ok(None);
        };
        let Some(index) = length.checked_sub(1) else {
            return Ok(None);
        };
        let record = *self.heap.object(array)?;
        let Some(value) = self.heap.element(&record, index)? else {
            return Ok(None);
        };
        // Own dense entries have the default configurable descriptor; with
        // no own length slot, truncating the run updates the virtual length.
        self.heap.truncate_elements(array, index)?;
        Ok(Some(value))
    }

    /// Shift a built-in Array whose own indexed properties are all ordinary
    /// dense elements or holes. The private element slab can move its suffix
    /// as one overlapping copy, while the generic algorithm remains necessary
    /// for named indexed descriptors, inherited accessors and proxies.
    pub(crate) fn try_shift_packed_array(&mut self, receiver: Value) -> VmResult<Option<Value>> {
        let Some((array, length)) = self.packed_array(receiver)? else {
            return Ok(None);
        };
        // The empty-array case still performs a length assignment; leave it
        // on the generic path rather than extending this shortcut's contract.
        if length == 0 {
            return Ok(None);
        }
        let record = *self.heap.object(array)?;
        if self.heap.has_named_properties(&record) {
            return Ok(None);
        }
        let first = self.heap.element(&record, 0)?.unwrap_or(Value::UNDEFINED);
        if !self.heap.take_first(array)? {
            self.heap.discard_element_prefix(array, 1)?;
        }
        Ok(Some(first))
    }

    /// Puts `values` in the place of the `removed` elements from `start` on, if `receiver` is an
    /// ordinary Array of `length` whose indexed properties are all dense elements or holes, so
    /// that nothing can see how the elements after them move. The result is `false` if not.
    pub(crate) fn try_replace_elements(
        &mut self,
        receiver: Value,
        length: u64,
        start: u64,
        removed: u64,
        values: &[Value],
    ) -> VmResult<bool> {
        let Some((array, own)) = self.packed_array(receiver)? else {
            return Ok(false);
        };
        let (Ok(start), Ok(removed)) = (u32::try_from(start), u32::try_from(removed)) else {
            return Ok(false);
        };
        if u64::from(own) != length {
            return Ok(false);
        }
        self.charge_native_work(length - u64::from(start))?;
        Ok(self.heap.replace_elements(array, start, removed, values)?)
    }

    /// Fills a part of an ordinary Array whose length includes `end`, as one operation. The result
    /// is `false`, with nothing changed, if `receiver` is not one, if holes would stay before the
    /// part, or if there is no memory for all of it.
    pub(crate) fn try_fill_elements(
        &mut self,
        receiver: Value,
        start: usize,
        end: usize,
        value: Value,
    ) -> VmResult<bool> {
        let Some((array, elements)) = self.default_array(receiver, true)? else {
            return Ok(false);
        };
        let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) else {
            return Ok(false);
        };
        let length = self.array_length_of(self.heap.object(array)?);
        if start >= end || start > elements || end > length {
            return Ok(false);
        }
        self.charge_native_work(u64::from(end - start))?;
        Ok(self.heap.fill_elements(array, start, end, value).is_ok())
    }

    /// The termination flag and deadline, for work outside the interpreter such as compiling.
    #[must_use]
    pub fn cancellation(&self) -> Cancellation {
        Cancellation {
            terminate: Arc::clone(&self.terminate),
            deadline: self.deadline,
            stack: self.stack_guard(),
        }
    }

    pub fn reset_budget(&mut self) {
        self.budget_left = self.limits.tick_budget;
        self.ticks_left = 0;
    }

    /// Checks termination, the deadline and an exhausted budget even when a script runs no
    /// calls or loops.
    pub fn interrupt_preflight(&mut self) -> VmResult<()> {
        if let Some(reason) = self.cancellation().check() {
            return Err(Exn::interrupted(reason));
        }
        if self.budget_left == 0 && self.ticks_left == 0 {
            return Err(Exn::interrupted(InterruptReason::Budget));
        }
        Ok(())
    }

    #[cold]
    fn refill_ticks(&mut self) -> VmResult<()> {
        self.interrupt_preflight()?;
        self.ticks_left = TICK_CHUNK.min(self.budget_left);
        self.budget_left -= self.ticks_left;
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn tick(&mut self) -> VmResult<()> {
        if self.ticks_left == 0 {
            self.refill_ticks()?;
        }
        self.ticks_left -= 1;
        Ok(())
    }

    /// Charges native built-in work to the tick budget, at `NATIVE_UNITS_PER_TICK` units per
    /// tick (rounded up). Refills along the way check termination and the deadline, so a long
    /// native loop is cancellable with the same latency as an interpreted one.
    pub fn charge_native_work(&mut self, units: u64) -> VmResult<()> {
        self.charge_ticks(units.div_ceil(NATIVE_UNITS_PER_TICK))
    }

    /// Adds `value` to a list of a built-in. Script decides how long such a list gets, and the heap
    /// does not count it, so it may not take more than the limit of the heap.
    #[inline]
    pub(crate) fn push_within<T>(&self, list: &mut Vec<T>, value: T) -> VmResult<()> {
        if list.len() == list.capacity() {
            self.widen_within(list)?;
        }
        list.push(value);
        Ok(())
    }

    #[cold]
    fn widen_within<T>(&self, list: &mut Vec<T>) -> VmResult<()> {
        let most = self.heap.limit_bytes() / size_of::<T>().max(1);
        let more = list.len().max(4).min(most.saturating_sub(list.len()));
        if more == 0 {
            return Err(Exn::OUT_OF_MEMORY);
        }
        list.try_reserve_exact(more).map_err(|_| Exn::OUT_OF_MEMORY)
    }

    /// Fails if a text that a built-in makes is longer than the heap could hold.
    pub(crate) fn check_text(&self, text: &TextBuilder) -> VmResult<()> {
        if text.len() > self.heap.limit_bytes() {
            return Err(Exn::OUT_OF_MEMORY);
        }
        Ok(())
    }

    /// Adds a value to the roots of the built-ins that run, of which script decides the number.
    fn push_root(&mut self, value: Value) -> VmResult<()> {
        let mut roots = core::mem::take(&mut self.native_roots);
        let pushed = self.push_within(&mut roots, value);
        self.native_roots = roots;
        pushed
    }

    /// Charges ticks for native work.
    pub(crate) fn charge_ticks(&mut self, mut ticks: u64) -> VmResult<()> {
        while ticks > 0 {
            if self.ticks_left == 0 {
                self.refill_ticks()?;
            }
            let taken = ticks.min(self.ticks_left);
            self.ticks_left -= taken;
            ticks -= taken;
        }
        Ok(())
    }

    /// The canonical `lastIndex` key, interned only once per VM. Avoid a
    /// temporary UTF-16 string and atom-table lookup for every RegExp
    /// constructor, test and exec. Failed interning does not poison the cache.
    pub(crate) fn regexp_last_index_atom(&mut self) -> VmResult<Atom> {
        if let Some(atom) = self.regexp_last_index_atom {
            return Ok(atom);
        }
        let atom = self.heap.intern_str("lastIndex")?;
        self.regexp_last_index_atom = Some(atom);
        Ok(atom)
    }

    /// Runs a collection when the heap asks for one and no native frame holds raw values.
    #[inline]
    pub(crate) fn safepoint(&mut self, acc: &mut Value) {
        if self.gc_inhibit == 0 && self.at_safepoint() {
            self.collect_at_safepoint(acc);
        }
    }

    /// Whether a collection should run now. Script can always collect: what native frames below
    /// it may refer to is held (see [`Vm::run_entry`]).
    #[inline]
    fn at_safepoint(&mut self) -> bool {
        let allocated = self.heap.take_allocated();
        #[cfg(acro_gc_stress)]
        if allocated && self.heap.force_collection() {
            return true;
        }
        allocated && self.collection_is_due()
    }

    /// Runs a built-in's loop over calls into script with `values` as roots, which `body` finds in
    /// `native_roots` from the index it gets. During [`Vm::call_unheld`] these are the only values
    /// of the built-in that stay valid, and garbage of its earlier calls can be collected.
    ///
    /// Only for the outermost function of a built-in: a Rust caller must not need raw values.
    pub(crate) fn with_roots<T>(
        &mut self,
        values: &[Value],
        body: impl FnOnce(&mut Self, usize) -> VmResult<T>,
    ) -> VmResult<T> {
        let base = self.native_roots.len();
        self.native_roots
            .try_reserve(values.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.native_roots.extend_from_slice(values);
        self.gc_inhibit -= 1;
        let result = body(self, base);
        self.gc_inhibit += 1;
        self.native_roots.truncate(base);
        result
    }

    /// Every value that is left in `iterator`, for a built-in that holds no raw values but `held`,
    /// which can move. The same limit on its callers holds as for [`Vm::with_roots`].
    pub(crate) fn drain_iterator(
        &mut self,
        iterator: Value,
        next: Value,
        held: &mut [Value],
    ) -> VmResult<Vec<Value>> {
        self.with_roots(held, |vm, at| {
            let pair = at + held.len();
            let first = pair + 2;
            vm.native_roots
                .try_reserve(2)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.native_roots.extend_from_slice(&[iterator, next]);
            let mut run = Vec::new();
            crate::builtins::read_plain_array(vm, iterator, next, &mut run)?;
            vm.native_roots
                .try_reserve(run.len())
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.native_roots.append(&mut run);
            let mut work = crate::builtins::Work::new();
            while let Some(value) =
                vm.iterator_step(vm.native_roots[pair], vm.native_roots[pair + 1])?
            {
                work.add(vm, 1)?;
                vm.push_root(value)?;
            }
            work.finish(vm)?;
            let mut values = Vec::new();
            values
                .try_reserve_exact(vm.native_roots.len() - first)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            values.extend_from_slice(&vm.native_roots[first..]);
            Ok((values, vm.native_roots[at..pair].to_vec()))
        })
        .map(|(values, moved)| {
            held.copy_from_slice(&moved);
            values
        })
    }

    /// Appends what iterating `iterable` gives to the array `target`, which a register holds.
    #[inline(never)]
    fn spread_into(&mut self, target: Value, iterable: Value) -> VmResult<()> {
        let iterator = self.get_iterator(iterable)?;
        let next = self.iterator_next_method(iterator)?;
        self.gc_inhibit += 1;
        let result = self.with_roots(&[iterator, next, target], |vm, at| {
            crate::builtins::append_plain_array(vm, iterator, next, target)?;
            while let Some(value) =
                vm.iterator_step(vm.native_roots[at], vm.native_roots[at + 1])?
            {
                let target = vm.native_roots[at + 2]
                    .as_object()
                    .ok_or(Exn(&Failure::Internal("spread target")))?;
                let length = Heap::element_len(vm.heap.object(target)?);
                crate::builtins::store_element(vm, target, length, value)?;
            }
            Ok(())
        });
        self.gc_inhibit -= 1;
        result
    }

    /// As [`Vm::with_roots`], for a body that also has property keys from before. Those it
    /// gets later must be among the roots, for which there is [`Vm::root_keys`].
    pub(crate) fn with_roots_and_names<T>(
        &mut self,
        values: &[Value],
        body: impl FnOnce(&mut Self, usize) -> VmResult<T>,
    ) -> VmResult<T> {
        let held = self.heap.hold_names();
        let result = self.with_roots(values, body);
        self.heap.restore_held(held);
        result
    }

    /// Adds `keys` to the roots of [`Vm::with_roots`], so that their names stay.
    pub(crate) fn root_keys(&mut self, keys: &[Key]) -> VmResult<()> {
        self.native_roots
            .try_reserve(keys.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.native_roots
            .extend(keys.iter().filter_map(|key| match key {
                Key::Atom(atom) => Some(Value::symbol(atom.0)),
                _ => None,
            }));
        Ok(())
    }

    /// A point between the steps of a loop in [`Vm::with_roots`] that runs script indirectly,
    /// such as through a getter, where garbage of the earlier steps can be collected.
    #[inline]
    pub(crate) fn collect_between(&mut self) {
        if self.gc_inhibit == self.script_inhibit && self.at_safepoint() {
            self.collect_in_native();
        }
    }

    /// As [`Vm::collect_between`], for a function whose caller has its values as roots, but which
    /// has some of them itself.
    #[inline]
    pub(crate) fn collect_before<const N: usize>(&mut self, values: &mut [Value; N]) {
        if self.gc_inhibit == self.script_inhibit && self.at_safepoint() {
            let base = self.native_roots.len();
            if self.native_roots.try_reserve(N).is_ok() {
                self.native_roots.extend_from_slice(values);
                self.collect_in_native();
                values.copy_from_slice(&self.native_roots[base..]);
                self.native_roots.truncate(base);
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn collect_in_native(&mut self) {
        let worth_it = !self.has_many_regexps();
        let mut acc = Value::UNDEFINED;
        self.collect_if(&mut acc, worth_it, false);
    }

    /// Runs `again` after a collection, with the `operands` where they are then. For an operation
    /// of the running script that ran out of memory before it changed anything, when `entries`
    /// were the script entries before it. When a collection cannot help, the error stays.
    #[cold]
    #[inline(never)]
    fn repeat<const N: usize, T>(
        &mut self,
        operands: [Value; N],
        entries: u32,
        again: impl FnOnce(&mut Self, [Value; N]) -> VmResult<T>,
    ) -> VmResult<T> {
        if self.repeating
            || self.script_entries != entries
            || self.gc_inhibit != self.script_inhibit
        {
            return Err(Exn::OUT_OF_MEMORY);
        }
        let base = self.native_roots.len();
        self.native_roots
            .try_reserve(N)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.native_roots.extend_from_slice(&operands);
        let mut acc = Value::UNDEFINED;
        self.heap.sweep_names_next();
        self.collect_if(&mut acc, false, false);
        let mut moved = operands;
        moved.copy_from_slice(&self.native_roots[base..]);
        self.native_roots.truncate(base);
        self.repeating = true;
        let result = again(self, moved);
        self.repeating = false;
        result
    }

    /// Clears the registers from `end`, where the arguments of the running call end. Registers are
    /// given out in the order of their use, so none of those above the arguments holds anything
    /// that is still needed, but earlier statements may have left large things there.
    #[cold]
    fn clear_dead_registers(&mut self, end: usize) {
        let live_end = self.live_stack_end().min(self.stack.len());
        if let Some(dead) = self.stack.get_mut(end..live_end) {
            dead.fill(Value::UNDEFINED);
        }
    }

    /// The keyed store of the running script.
    fn store_keyed(
        &mut self,
        target: Value,
        key: Value,
        value: Value,
        strict: bool,
    ) -> VmResult<()> {
        let entries = self.script_entries;
        match self.set_keyed_checked(target, key, value, strict) {
            Err(Exn::OUT_OF_MEMORY) => {
                self.repeat([target, key, value], entries, |vm, [target, key, value]| {
                    vm.set_keyed_checked(target, key, value, strict)
                })
            }
            result => result,
        }
    }

    /// The call a built-in ends with, whose result is its own. Nothing of the built-in is needed
    /// any more, so nothing is held for it.
    pub(crate) fn tail_call(
        &mut self,
        callee: Value,
        this: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        self.gc_inhibit -= 1;
        let result = self.call_unheld(callee, this, args);
        self.gc_inhibit += 1;
        result
    }

    /// [`Vm::call_value`] for a caller that needs no raw value afterwards, or has said so by
    /// `gc_inhibit`. Unless another native frame above the running script does, a collection may
    /// move everything that is not a root.
    pub(crate) fn call_unheld(
        &mut self,
        callee: Value,
        this: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        if self.gc_inhibit == self.script_inhibit && self.at_safepoint() {
            return self.collect_and_call(callee, this, args);
        }
        self.call_unheld_now(callee, this, args)
    }

    /// [`Vm::call_unheld`] for a callback that a built-in calls again and again, which may run
    /// several rounds of its loop: the result is that of the call which `rounds` then describes.
    #[inline]
    pub(crate) fn call_rounds(&mut self, rounds: &mut Rounds, args: &[Value]) -> VmResult<Value> {
        rounds.depth = self.frames.len();
        let outer = core::mem::replace(&mut self.rounds, *rounds);
        let callback = self.native_roots[rounds.callback];
        let this = rounds
            .this
            .map_or(Value::UNDEFINED, |this| self.native_roots[this]);
        let result = self.call_unheld(callback, this, args);
        *rounds = core::mem::replace(&mut self.rounds, outer);
        result
    }

    /// Starts the callback of the innermost [`Vm::call_rounds`] again in its frame, which has just
    /// returned `result`, or gives `false` if the built-in has to go on by itself.
    #[inline(never)]
    fn next_round(&mut self, result: &mut Value) -> VmResult<bool> {
        if self.at_safepoint() {
            self.collect_at_safepoint(result);
        }
        let result = *result;
        let mut rounds = self.rounds;
        let callee = self.native_roots[rounds.callback];
        let this = rounds
            .this
            .map_or(Value::UNDEFINED, |this| self.native_roots[this]);
        // Another function may have taken the frame by a tail call, or been called by the callback
        // when that is no closure.
        let Some(frame) = self.frames.last().filter(|frame| frame.callee == callee) else {
            return Ok(false);
        };
        let (base, code) = (frame.base as usize, frame.code);
        let Some(compiled) = self.codes.get(code as usize) else {
            return Ok(false);
        };
        let this = match compiled.frame_entry {
            FrameEntry::Plain => this,
            FrameEntry::Sloppy if this.as_object().is_some() => this,
            FrameEntry::Sloppy if this.is_nullish() => {
                Value::object(self.realm_global(compiled.realm))
            }
            _ => return Ok(false),
        };
        let param_count = usize::from(compiled.param_count);
        let frame_size = usize::from(compiled.frame_size);
        let Some(Kind::Closure { env, .. }) = callee
            .as_object()
            .and_then(|object| self.heap.object(object).ok())
            .map(|record| record.kind)
        else {
            return Ok(false);
        };
        let mut args = [Value::UNDEFINED; 4];
        let argc = (rounds.step)(self, &mut rounds, result, &mut args);
        if argc == 0 {
            return Ok(false);
        }
        self.rounds = rounds;
        if rounds.left.is_multiple_of(NATIVE_UNITS_PER_TICK) {
            self.tick()?;
        }
        let window = self
            .stack
            .get_mut(base..base + frame_size.max(1 + argc.min(param_count)))
            .ok_or(Exn(&Failure::Internal("callback window")))?;
        window[0] = this;
        for (place, value) in window[1..].iter_mut().enumerate() {
            *value = if place < argc && place < param_count {
                args[place]
            } else {
                Value::UNDEFINED
            };
        }
        if let Some(frame) = self.frames.last_mut() {
            frame.pc = 0;
            frame.env = env;
        }
        Ok(true)
    }

    #[inline]
    pub(crate) fn call_unheld_now(
        &mut self,
        callee: Value,
        this: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        if let Some(object) = callee.as_object() {
            let kind = self.heap.object(object)?.kind;
            if matches!(kind, Kind::Closure { .. } | Kind::Native(..)) {
                if self.native_depth >= self.limits.max_native_depth
                    || self.native_stack_exhausted()
                {
                    return Err(
                        self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded")
                    );
                }
                if let Kind::Closure { code, env } = kind {
                    return self.call_closure(code, env, callee, this, args, 0);
                }
                if let Kind::Native(id, realm) = kind {
                    self.native_depth += 1;
                    self.gc_inhibit += 1;
                    let result =
                        crate::builtins::call_native(self, id, realm, this, args, Value::UNDEFINED);
                    self.gc_inhibit -= 1;
                    self.native_depth -= 1;
                    return result;
                }
            }
        }
        self.call_value(callee, this, args)
    }

    #[cold]
    #[inline(never)]
    fn collect_and_call(&mut self, callee: Value, this: Value, args: &[Value]) -> VmResult<Value> {
        let base = self.native_roots.len();
        self.native_roots
            .try_reserve(args.len() + 2)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.native_roots.extend_from_slice(&[callee, this]);
        self.native_roots.extend_from_slice(args);
        self.collect_in_native();
        let moved = self.native_roots.split_off(base);
        self.call_unheld_now(moved[0], moved[1], &moved[2..])
    }

    /// Whether the memory in use, or the number of compiled expressions, has grown enough. Each
    /// RegExp object that adds an expression is an allocation.
    #[inline]
    pub(crate) fn collection_is_due(&self) -> bool {
        self.heap.above_threshold() || self.has_many_regexps()
    }

    #[inline]
    fn has_many_regexps(&self) -> bool {
        self.regexp_entries.len()
            >= self
                .regexp_entries_at_last_collection
                .max(MIN_REGEXP_GROWTH)
                .saturating_mul(2)
    }

    #[must_use]
    pub fn live_code_count(&self) -> usize {
        self.codes.len() - self.free_codes.len()
    }

    /// Reserves a code slot, reusing one freed by the collector when possible. The slot holds
    /// the empty placeholder until [`Self::install_code`].
    pub fn claim_code_slot(&mut self) -> Result<u32, Fault> {
        self.code_slots_claimed += 1;
        if let Some(index) = self.free_codes.pop() {
            return Ok(index);
        }
        let index = u32::try_from(self.codes.len()).map_err(|_| Fault::OUT_OF_MEMORY)?;
        if self.codes.len() == self.code_table_capacity {
            self.grow_code_tables()?;
        }
        self.codes.push(Rc::clone(&self.empty_code));
        self.name_values.push(Value::UNDEFINED);
        Ok(index)
    }

    /// Grows every code table to the same slot capacity, charging the growth before reserving
    /// it. `free_codes` never outgrows its reservation, since it holds at most one entry per
    /// slot.
    fn grow_code_tables(&mut self) -> Result<(), Fault> {
        let target = self.code_table_capacity.saturating_mul(2).max(16);
        let added = target - self.code_table_capacity;
        self.heap.charge_external(added * CODE_SLOT_BYTES)?;
        let reserved = self
            .codes
            .try_reserve_exact(target - self.codes.len())
            .and_then(|()| {
                self.name_values
                    .try_reserve_exact(target - self.name_values.len())
            })
            .and_then(|()| {
                self.free_codes
                    .try_reserve_exact(target - self.free_codes.len())
            });
        if reserved.is_err() {
            // Capacity reserved by earlier tables in the chain stays, uncharged but bounded
            // by one doubling; the slot itself is refused.
            self.heap.release_external(added * CODE_SLOT_BYTES);
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.code_table_capacity = target;
        Ok(())
    }

    /// Installs compiled code in a claimed slot, charging it against the heap limit.
    pub fn install_code(
        &mut self,
        index: u32,
        mut code: Code,
        constants: Vec<Value>,
        ics: usize,
    ) -> Result<(), Fault> {
        let bytes = code_bytes(
            code.instrs.len(),
            code.names.len(),
            code.children.len(),
            code.handlers.len(),
            constants.len(),
            ics,
            code.extra.as_ref().map_or(0, |extra| extra.bytes()) + code.positions.bytes(),
        );
        let slot = self
            .codes
            .get_mut(index as usize)
            .ok_or(Fault(&Failure::Internal("bad code slot")))?;
        code.constants = cells(constants.len(), constants.into_iter())?;
        code.ics = cells(ics, core::iter::repeat_n(EMPTY_IC, ics))?;
        self.heap.charge_external(bytes)?;
        self.code_serial = self.code_serial.saturating_add(1);
        code.serial = self.code_serial;
        *slot = Rc::new(code);
        Ok(())
    }

    /// Returns claimed slots after a failed registration, releasing any installed code.
    pub fn release_code_slots(&mut self, slots: &[u32]) {
        for &index in slots {
            let index = index as usize;
            if let Some(slot) = self.codes.get_mut(index) {
                self.heap
                    .release_external(slot_bytes(slot, &self.empty_code) + source_release(slot));
                *slot = Rc::clone(&self.empty_code);
                if let Some(value) = self.name_values.get_mut(index) {
                    *value = Value::UNDEFINED;
                }
                self.free_codes.push(index as u32);
            }
        }
    }

    /// Whether enough code was registered since the last collection that one should run to
    /// reclaim finished scripts. Code lives outside the heap, so heap pressure alone may never
    /// trigger a collection; this keeps retained code below about twice the code that was live
    /// at the last collection, or `MIN_CODE_GROWTH` slots, whichever is larger.
    #[must_use]
    pub fn code_pressure(&self) -> bool {
        self.code_slots_claimed > self.live_codes_after_collection.max(MIN_CODE_GROWTH)
    }

    /// AddToKeptObjects, retained across a synchronous job and its microtasks.
    /// Explicitly fallible so untrusted code cannot bypass the VM's memory limits.
    pub(crate) fn add_kept_object(&mut self, target: Value) -> VmResult<()> {
        if self.kept_lookup.contains(&target) {
            return Ok(());
        }
        if self.kept_alive.len() >= self.limits.max_stack_values {
            return Err(Exn::OUT_OF_MEMORY);
        }
        self.kept_alive
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.kept_lookup
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.kept_lookup.insert(target);
        self.kept_alive.push(target);
        Ok(())
    }

    /// ClearKeptObjects. The host calls this only after draining Promise jobs.
    pub(crate) fn clear_kept_objects(&mut self) {
        // Retain a modest working set for the next job, but do not pin the
        // capacity of a one-off huge batch for the lifetime of the runtime.
        if self.kept_alive.capacity() > 4096 {
            self.kept_alive = Vec::new();
        } else {
            self.kept_alive.clear();
        }
        if self.kept_lookup.capacity() > 8192 {
            self.kept_lookup = HashSet::new();
        } else {
            self.kept_lookup.clear();
        }
    }

    pub fn collect_now(&mut self, acc: &mut Value) {
        self.collect_if(acc, false, true);
    }

    /// Collects at a safepoint. If it is only the size of the heap that asks for it, nothing is
    /// freed when little is dead; see [`Heap::collect_if`].
    fn collect_at_safepoint(&mut self, acc: &mut Value) {
        let worth_it = self.heap.above_threshold() && !self.has_many_regexps();
        if worth_it && self.heap.puts_off_collection() {
            return;
        }
        self.collect_if(acc, worth_it, true);
    }

    /// `top`: whether the last frame runs, so that nothing above its registers is in use.
    fn collect_if(&mut self, acc: &mut Value, worth_it: bool, top: bool) {
        if top {
            let live_end = self.live_stack_end();
            self.stack.truncate(live_end);
        }
        // A collection can take longer than all that runs before the next look at the deadline, so
        // that look comes with the next tick.
        self.budget_left += core::mem::take(&mut self.ticks_left);
        self.name_strings.clear();
        self.known_keys
            .fill((crate::heap::names::NAME, Value::UNDEFINED));
        self.typed_length_slot = None;
        self.shapes_without_return = None;
        self.regexp_proto_slots = None;
        let mut roots = VmRoots {
            common_strings: &mut self.common_strings,
            unit_strings: &mut self.unit_strings,
            stack: &mut self.stack,
            joining: &mut self.joining,
            template_objects: &mut self.template_objects,
            frames: &mut self.frames,
            realm: &mut self.realm,
            realms: &mut self.realms,
            realm_id: self.realm_id,
            realm_callers: &self.realm_callers,
            free_realms: &mut self.free_realms,
            module_map: &mut self.module_map,
            free_modules: &mut self.free_modules,
            host_handles: &mut self.host_handles,
            host_names: &self.host_names,
            chain_lookups: &mut self.chain_lookups,
            exception: &mut self.exception,
            pending_completion: &mut self.pending_completion,
            kept_alive: &mut self.kept_alive,
            native_roots: &mut self.native_roots,
            cleanup_registry: &mut self.cleanup_registry,
            cleanup_held: &mut self.cleanup_held,
            codes: &mut self.codes,
            name_values: &mut self.name_values,
            free_codes: &mut self.free_codes,
            empty_code: &self.empty_code,
            acc,
            global_names: &self.global_names,
            closure_shape: self.closure_shape,
            clean_array_proto_shapes: self.clean_array_proto_shapes,
            compiled_names: &self.compiled_names,
            regexp_last_index_atom: self.regexp_last_index_atom,
            modules: &mut self.modules,
            async_waiters: &mut self.async_waiters,
            native_new_target: &mut self.native_new_target,
            made_shapes: [self.result_shape, self.iterator_shape, self.view_shape],
            held_codes: self.heap.held().codes,
            released: 0,
            objects_stay_below: 0,
        };
        // A skipped collection leaves the heap intact; later allocations then report
        // OutOfMemory against the limit as usual. Both triggers still advance, so a failing
        // collection is retried only at a geometric rate.
        let collected = self.heap.collect_if(&mut roots, worth_it);
        if collected == Ok(Collected::Nothing) {
            // As if no collection had run, so the other triggers stay as they are.
            return;
        }
        if collected.is_ok() {
            // The compacting collector forwarded the vector's roots. Hash keys
            // must not keep their former object indices (which can be reused).
            // Reusing the already reserved hash capacity allocates nothing.
            self.kept_lookup.clear();
            for &target in &self.kept_alive {
                self.kept_lookup.insert(target);
            }
            if collected == Ok(Collected::Young) {
                // Compiled code and patterns wait for a full collection.
                return;
            }
            self.reclaim_unused_regexps();
            self.reclaim_shared_blocks();
            // Deep but short-lived recursive calls can leave native vectors
            // near their peak capacity long after all frames have returned.
            // Trim only after a successful compacting GC and only when there
            // is substantial slack, avoiding growth/shrink thrash in normal
            // call-heavy workloads. Live entries retain their indices.
            self.trim_slack_native_stacks();
        }
        self.regexp_entries_at_last_collection = self.regexp_entries.len();
        self.live_codes_after_collection = self.codes.len() - self.free_codes.len();
        self.code_slots_claimed = 0;
        debug_assert_eq!(
            self.heap.stats().external_bytes,
            self.code_charges()
                + self
                    .regexp_entries
                    .iter()
                    .map(|entry| entry.charged_bytes)
                    .sum::<usize>()
                + self
                    .shared_blocks
                    .iter()
                    .flatten()
                    .map(|entry| entry.1)
                    .sum::<usize>(),
            "code, regexp or shared block native charges drifted"
        );
    }

    /// Reclaim native call-stack high-water storage only at a GC safepoint.
    /// Values and frames above len are already dead; neither buffer is part of
    /// the moving heap, so capacity changes cannot invalidate object handles.
    fn trim_slack_native_stacks(&mut self) {
        const STACK_THRESHOLD: usize = 64 * 1024;
        const FRAME_THRESHOLD: usize = 2 * 1024;
        if self.stack.capacity() > STACK_THRESHOLD
            && self.stack.len().saturating_mul(8) < self.stack.capacity()
        {
            self.stack.shrink_to(self.stack.len().max(2 * 1024));
        }
        if self.frames.capacity() > FRAME_THRESHOLD
            && self.frames.len().saturating_mul(8) < self.frames.capacity()
        {
            self.frames.shrink_to(self.frames.len().max(128));
        }
    }

    /// Reclaim native compiled patterns no longer referenced by any live
    /// RegExp. Compaction can change native entry indices because no script or
    /// native callback is running at this safepoint. All allocations are
    /// fallible and happen before moving any entry or rewriting a heap Kind;
    /// on memory pressure we safely retain the existing cache until the next
    /// successful collection.
    fn reclaim_unused_regexps(&mut self) {
        let count = self.regexp_entries.len();
        if count == 0
            || self
                .regexp_lookup
                .values()
                .any(|&index| index as usize >= count)
        {
            return;
        }

        let mut live = Vec::new();
        if live.try_reserve_exact(count).is_err() {
            return;
        }
        live.resize(count, false);
        // Native code may hold the place of an entry. Those before it stay too, so it is the same
        // afterwards.
        let held = (self.heap.held().regexps as usize).min(count);
        live[..held].fill(true);
        for index in self.heap.live_regexp_indices() {
            let Some(flag) = live.get_mut(index as usize) else {
                // An inconsistent heap/cache must never be partially rewritten.
                return;
            };
            *flag = true;
        }
        let survivors = live.iter().filter(|&&present| present).count();
        if survivors == count {
            return;
        }

        let mut entries = Vec::new();
        if entries.try_reserve_exact(survivors).is_err() {
            return;
        }
        let mut lookup = IdMap::default();
        if lookup.try_reserve(survivors).is_err() {
            return;
        }
        let mut mapping = Vec::new();
        if mapping.try_reserve_exact(count).is_err() {
            return;
        }
        mapping.resize(count, u32::MAX);

        // All scratch reservations are complete. Move live payloads without
        // cloning UTF-16 data, then reconstruct collision chains from the
        // surviving entries. The old head may have died during collection.
        let mut released_native_bytes = 0usize;
        for (index, entry) in core::mem::take(&mut self.regexp_entries)
            .into_iter()
            .enumerate()
        {
            if live[index] {
                mapping[index] = entries.len() as u32;
                entries.push(entry);
            } else {
                released_native_bytes += entry.charged_bytes;
            }
        }
        for (index, entry) in entries.iter_mut().enumerate() {
            let fingerprint = crate::regexp_builtins::pattern_hash(&entry.source, &entry.flags);
            entry.next_same_hash = lookup.insert(fingerprint, index as u32);
        }
        self.heap.remap_regexp_indices(&mapping);
        self.regexp_entries = entries;
        self.regexp_lookup = lookup;
        self.heap.release_external(released_native_bytes);
    }

    /// Recomputes the external charge from the code tables; the reference for debug checks.
    pub(crate) fn code_charges(&self) -> usize {
        let installed: usize = self
            .codes
            .iter()
            .map(|code| slot_bytes(code, &self.empty_code))
            .sum();
        // Each shared source text is charged once, however many functions keep a range of it.
        let mut texts = HashSet::new();
        let sources: usize = self
            .codes
            .iter()
            .filter_map(|code| code.source.as_ref())
            .filter(|source| texts.insert(Rc::as_ptr(&source.text).cast::<u8>()))
            .map(|source| source.text.len())
            .sum();
        installed + sources + self.code_table_capacity * CODE_SLOT_BYTES
    }

    // ------------------------------------------------------------------ errors

    pub fn throw_value(&mut self, value: Value) -> Exn {
        self.exception = value;
        Exn::THROWN
    }

    #[cold]
    #[inline(never)]
    pub fn throw_error(&mut self, kind: ErrorKind, message: &str) -> Exn {
        let proto = match kind {
            ErrorKind::Error => self.realm.error_proto,
            ErrorKind::Type => self.realm.type_error_proto,
            ErrorKind::Range => self.realm.range_error_proto,
            ErrorKind::Reference => self.realm.reference_error_proto,
            ErrorKind::Syntax => self.realm.syntax_error_proto,
            ErrorKind::Uri => self.realm.uri_error_proto,
        };
        match self.make_error(proto, message) {
            Ok(error) => self.throw_value(Value::object(error)),
            Err(fault) => fault.into(),
        }
    }

    pub fn make_error(&mut self, proto: ObjRef, message: &str) -> Result<ObjRef, Fault> {
        let error = self
            .heap
            .alloc_object(Value::object(proto), Kind::NEW_ERROR)?;
        let text = self
            .heap
            .alloc_string(crate::string::JsStr::from_str_lossless(message))?;
        self.heap.add_property_with(
            error,
            crate::heap::names::MESSAGE,
            Value::string(text),
            crate::heap::ATTR_WRITABLE | crate::heap::ATTR_CONFIGURABLE,
        )?;
        Ok(error)
    }

    /// The text of a name for a message. An unpaired surrogate becomes U+FFFD, so script must get
    /// [`Self::name_value`] instead.
    pub fn atom_text(&self, atom: Atom) -> String {
        self.heap
            .atoms
            .name(atom)
            .map(crate::string::JsStr::to_rust_string)
            .unwrap_or_default()
    }

    // ------------------------------------------------------------------ registers

    #[inline]
    fn reg(&self, base: usize, reg: u16) -> VmResult<Value> {
        self.stack
            .get(base + usize::from(reg))
            .copied()
            .ok_or(Exn(&Failure::Internal("register out of range")))
    }

    #[inline]
    fn set_reg(&mut self, base: usize, reg: u16, value: Value) -> VmResult<()> {
        let cell = self
            .stack
            .get_mut(base + usize::from(reg))
            .ok_or(Exn(&Failure::Internal("register out of range")))?;
        *cell = value;
        Ok(())
    }

    #[inline]
    fn current_env(&self) -> u32 {
        self.frames.last().map_or(NO_OBJECT, |frame| frame.env)
    }

    fn set_current_env(&mut self, env: u32) {
        if let Some(frame) = self.frames.last_mut() {
            frame.env = env;
        }
    }

    /// The environment `depth` steps, at least one, outside `env`.
    #[inline]
    fn outer_env(&self, mut env: u32, depth: u16) -> VmResult<ObjRef> {
        for _ in 0..depth {
            env = self.heap.env_parent(ObjRef(env))?;
            if env == NO_OBJECT {
                return Err(Exn(&Failure::Internal("environment chain too short")));
            }
        }
        Ok(ObjRef(env))
    }

    #[inline(always)]
    fn env_at(&self, depth: u16) -> VmResult<ObjRef> {
        let env = self.current_env();
        if env == NO_OBJECT {
            return Err(Exn(&Failure::Internal("environment chain too short")));
        }
        // A direct capture lives at depth zero, and a child closure commonly
        // reads its immediate parent's environment at depth one. Avoid a
        // dynamically counted parent-chain loop for these hot instructions;
        // deeper captures still use the same checked generic walk.
        if depth == 0 {
            return Ok(ObjRef(env));
        }
        self.outer_env(env, depth)
    }

    // ------------------------------------------------------------------ calls

    /// A Vec with adequate capacity cannot fail to append, so avoid a
    /// fallible allocator/reservation call on every reused call window.
    #[inline]
    fn reserve_stack_additional(&mut self, additional: usize) -> VmResult<()> {
        if additional > self.stack.capacity() - self.stack.len() {
            self.stack
                .try_reserve(additional)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
        }
        Ok(())
    }

    /// Pushes `frame`, whose `this` and `argc` arguments already occupy the stack from
    /// `frame.base`.
    ///
    /// The register stack only grows while frames are active: everything above a frame's call
    /// window is dead, so returns leave stale values in place instead of resizing, and a
    /// collection trims them first. Entry frames truncate back to their base when they return.
    /// Builds an unmapped arguments object from the `count` stack values starting at `first`.
    /// The realm of `callee` when its arguments object is unmapped.
    fn unmapped_arguments_realm(&self, callee: Value) -> Option<u16> {
        let object = callee.as_object()?;
        match self.heap.object(object).map(|record| record.kind) {
            Ok(Kind::Closure { code, .. }) => self
                .codes
                .get(code as usize)
                .filter(|code| code.unmapped_arguments)
                .map(|code| code.realm),
            _ => None,
        }
    }

    fn create_arguments(&mut self, callee: Value, first: usize, count: usize) -> VmResult<ObjRef> {
        let proto = Value::object(self.realm.object_proto);
        let object = self.heap.alloc_object(
            proto,
            Kind::Arguments {
                env: NO_OBJECT,
                map: NO_OBJECT,
            },
        )?;
        let dense_count = u32::try_from(count)
            .map_err(|_| self.throw_error(ErrorKind::Range, "Invalid array length"))?;
        self.heap.reserve_element_capacity(object, dense_count)?;
        for index in 0..count {
            let value = self
                .stack
                .get(first + index)
                .copied()
                .unwrap_or(Value::UNDEFINED);
            if !self.heap.set_element(object, index as u32, value)? {
                return Err(self.throw_error(ErrorKind::Range, "Invalid array length"));
            }
        }
        let length = Value::number(count as f64);
        self.heap.add_property_with(
            object,
            crate::heap::names::LENGTH,
            length,
            crate::heap::ATTR_WRITABLE | crate::heap::ATTR_CONFIGURABLE,
        )?;
        // Every mapped and unmapped arguments object owns the original
        // %Array.prototype.values% iterator method. Keep that intrinsic even
        // if user code replaces Array.prototype.values later.
        self.heap.add_property_with(
            object,
            crate::heap::names::ITERATOR,
            Value::object(self.realm.array_values),
            crate::heap::ATTR_WRITABLE | crate::heap::ATTR_CONFIGURABLE,
        )?;
        let callee_name = self.heap.intern_str("callee")?;
        if let Some(realm) = self.unmapped_arguments_realm(callee) {
            // An unmapped arguments object, of strict code or a parameter list that is not
            // simple, has a callee that throws when read or written, and it is neither
            // enumerable nor configurable. The thrower is %ThrowTypeError% of the callee's realm.
            let thrower = self.realm_throw_type_error(realm);
            let pair = self.heap.alloc_object(
                Value::NULL,
                Kind::Accessor {
                    get: thrower.0,
                    set: thrower.0,
                },
            )?;
            self.heap.add_property_with(
                object,
                callee_name,
                Value::object(pair),
                crate::heap::ATTR_ACCESSOR,
            )?;
        } else {
            self.heap.add_property_with(
                object,
                callee_name,
                callee,
                crate::heap::ATTR_WRITABLE | crate::heap::ATTR_CONFIGURABLE,
            )?;
        }
        Ok(object)
    }

    /// Fast entry for an ordinary script closure whose Code has no materialized
    /// arguments/rest/home/new.target registers and whose receiver needs no
    /// user-observable ToObject. The dispatch caller has already verified those
    /// conditions against the *actual* callee's Code, not its shared shape.
    ///
    /// Keep exactly the generic frame's stack limits, argument window, local
    /// initialization and commit-after-reservation discipline. A failed push
    /// cannot expose a partly installed Frame to GC or exception unwinding.
    ///
    /// Inlined, so that the frame is written where it stays. Built elsewhere and then copied, it
    /// is read back in larger pieces than it was written, for which the CPU has to wait.
    #[inline(always)]
    fn push_simple_frame(
        &mut self,
        mut frame: Frame,
        argc: usize,
        frame_size: usize,
        param_count: usize,
        global_this: bool,
    ) -> VmResult<()> {
        let window = frame.base as usize;
        let needed = window + frame_size.max(1 + argc.min(param_count));
        if needed > self.limits.max_stack_values || self.frames.len() >= self.limits.max_frames {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        if self.frames.len() == self.frames.capacity() {
            self.frames.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
        }
        if needed > self.stack.len() {
            self.reserve_stack_additional(needed - self.stack.len())?;
            self.stack.resize(needed, Value::UNDEFINED);
        }
        let first_local = window + 1 + argc.min(param_count);
        if let Some(locals) = self.stack.get_mut(first_local..needed) {
            locals.fill(Value::UNDEFINED);
        }
        if global_this {
            // OrdinaryCallBindThis: the global object of the callee's realm.
            let global = self.realm_global(self.code_realm(frame.code));
            if let Some(receiver) = self.stack.get_mut(window) {
                *receiver = Value::object(global);
            }
        }
        frame.end = self.registers_end(needed);
        self.frames.push(frame);
        Ok(())
    }

    /// [`Self::push_simple_frame`] for a call from the interpreter, which is large enough without
    /// a copy of it. `layout` is the frame size, the parameter count and whether the receiver is
    /// the global object.
    #[inline(never)]
    fn enter_simple(
        &mut self,
        code: u32,
        env: u32,
        callee: Value,
        window: usize,
        argc: usize,
        layout: (u16, u16, bool),
    ) -> VmResult<()> {
        let (frame_size, param_count, global_this) = layout;
        self.push_simple_frame(
            Self::new_frame(code, window, env, callee, false),
            argc,
            usize::from(frame_size),
            usize::from(param_count),
            global_this,
        )
    }

    fn push_frame(&mut self, mut frame: Frame, argc: usize) -> VmResult<()> {
        let window = frame.base as usize;
        let (
            frame_size,
            param_count,
            is_arrow,
            is_strict,
            arguments_reg,
            rest_reg,
            home_reg,
            new_target_reg,
        ) = {
            let code = self
                .codes
                .get(frame.code as usize)
                .ok_or(Exn(&Failure::Internal("bad code index")))?;
            (
                usize::from(code.frame_size),
                usize::from(code.param_count),
                code.is_arrow,
                code.is_strict,
                code.arguments_reg,
                code.rest_reg,
                code.home_reg,
                code.new_target_reg,
            )
        };
        let needed = window + frame_size.max(1 + argc.min(param_count));
        if needed > self.limits.max_stack_values || self.frames.len() >= self.limits.max_frames {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        // A recursive call may grow the native Frame vector even when the
        // register stack already has spare capacity. Avoid infallible Vec::push
        // allocation on this untrusted path; the capacity check is cheap on
        // hot calls that fit the current frame buffer.
        if self.frames.len() == self.frames.capacity() {
            self.frames.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
        }
        if needed > self.stack.len() {
            self.reserve_stack_additional(needed - self.stack.len())?;
            self.stack.resize(needed, Value::UNDEFINED);
        }
        // The arguments object copies the values before the locals below overwrite the extras.
        let arguments = match arguments_reg {
            Some(_) => Some(self.create_arguments(frame.callee, window + 1, argc)?),
            None => None,
        };
        // The rest parameter collects the arguments that no named parameter takes.
        let rest = match rest_reg {
            Some(_) => {
                // Build the rest array from the still-live argument window. The previous
                // path copied every extra argument into a temporary Vec, then copied
                // that Vec into the heap array (with an infallible allocation).
                let extra_count = argc.saturating_sub(param_count);
                self.charge_native_work(extra_count as u64)?;
                let array = crate::builtins::new_array(self)?;
                let dense_count = u32::try_from(extra_count)
                    .map_err(|_| self.throw_error(ErrorKind::Range, "Invalid array length"))?;
                self.heap.reserve_element_capacity(array, dense_count)?;
                for index in 0..extra_count {
                    let source = window + 1 + param_count + index;
                    let value = *self
                        .stack
                        .get(source)
                        .ok_or(Exn(&Failure::Internal("rest argument out of range")))?;
                    crate::builtins::store_element(self, array, index as u32, value)?;
                }
                Some(Value::object(array))
            }
            None => None,
        };
        let first_local = window + 1 + argc.min(param_count);
        if let Some(locals) = self.stack.get_mut(first_local..needed) {
            locals.fill(Value::UNDEFINED);
        }
        if let (Some(reg), Some(array)) = (rest_reg, rest) {
            if let Some(cell) = self.stack.get_mut(window + usize::from(reg)) {
                *cell = array;
            }
        }
        if let (Some(reg), Some(object)) = (arguments_reg, arguments) {
            if let Some(cell) = self.stack.get_mut(window + usize::from(reg)) {
                *cell = Value::object(object);
            }
        }
        if let Some(reg) = home_reg {
            let home = self.private_slot(frame.callee, crate::heap::names::HOME_OBJECT)?;
            if let Some(cell) = self.stack.get_mut(window + usize::from(reg)) {
                *cell = home;
            }
        }
        if let Some(reg) = new_target_reg {
            if let Some(cell) = self.stack.get_mut(window + usize::from(reg)) {
                *cell = frame.new_target;
            }
        }
        if !is_arrow && !is_strict {
            // Sloppy-mode functions see the global object for a nullish `this`, and a wrapper
            // object for a primitive one.
            // OrdinaryCallBindThis works in the callee's realm: its global object, and its
            // wrapper prototypes for a primitive.
            let this = self.stack.get(window).copied().unwrap_or(Value::UNDEFINED);
            let realm = self.code_realm(frame.code);
            let this = if this.is_nullish() {
                Value::object(self.realm_global(realm))
            } else if this.as_object().is_none() {
                let caller = self.realm_id;
                self.enter_realm(realm);
                let wrapped = crate::builtins::to_object_value(self, this);
                self.enter_realm(caller);
                wrapped?
            } else {
                this
            };
            if let Some(cell) = self.stack.get_mut(window) {
                *cell = this;
            }
        }
        frame.end = self.registers_end(needed);
        self.frames.push(frame);
        Ok(())
    }

    /// [`Frame::end`] of a new frame whose own registers end at `own`.
    #[inline(always)]
    pub(crate) fn registers_end(&self, own: usize) -> u32 {
        let below = self.frames.last().map_or(0, |frame| frame.end);
        below.max(own as u32)
    }

    fn new_frame(code: u32, window: usize, env: u32, callee: Value, entry: bool) -> Frame {
        Frame {
            code,
            pc: 0,
            base: window as u32,
            end: 0,
            env,
            callee,
            construct: Value::UNDEFINED,
            new_target: Value::UNDEFINED,
            entry,
            setter: false,
            generator: Value::UNDEFINED,
        }
    }

    /// Whether `value` has [[Construct]]: a non-arrow closure, or a native that is a constructor.
    pub(crate) fn is_constructor(&self, value: Value) -> bool {
        let mut current = value;
        loop {
            let Some(object) = current.as_object() else {
                return false;
            };
            match self.heap.object(object).map(|record| record.kind) {
                Ok(Kind::Closure { code, .. }) => {
                    return self.codes.get(code as usize).is_some_and(|code| {
                        !code.is_arrow && !code.is_generator && !code.is_async && !code.is_method
                    });
                }
                Ok(Kind::Native(id, _)) => return crate::builtins::is_constructible_id(id),
                Ok(Kind::Proxy { target, .. }) => current = Value::object(ObjRef(target)),
                Ok(Kind::Bound { data }) => {
                    let Ok(record) = self.heap.object(ObjRef(data)).copied() else {
                        return false;
                    };
                    let Ok(Some(target)) = self.heap.element(&record, 0) else {
                        return false;
                    };
                    current = target;
                }
                _ => return false,
            }
        }
    }

    /// `new callee(...args)` from native code, which runs the constructor to completion.
    pub fn construct_value(&mut self, callee: Value, args: &[Value]) -> VmResult<Value> {
        self.construct_with_target(callee, args, callee)
    }

    /// Constructs `callee` with `new_target` as the `new.target` that its body sees. A base
    /// constructor's object takes its prototype from `new_target`.
    pub(crate) fn construct_with_target(
        &mut self,
        callee: Value,
        args: &[Value],
        new_target: Value,
    ) -> VmResult<Value> {
        let window = self.stack.len();
        self.reserve_stack_additional(args.len() + 1)?;
        self.stack.push(Value::UNDEFINED);
        self.stack.extend_from_slice(args);
        self.gc_inhibit += 1;
        let result = self.construct_on_stack(callee, window, args.len(), new_target);
        self.gc_inhibit -= 1;
        self.stack.truncate(window);
        result
    }

    /// `super(...args)`: constructs `parent`, the running derived constructor's prototype, with
    /// `new_target`. The `argc` arguments are on the stack from `first`.
    pub(crate) fn construct_parent(
        &mut self,
        parent: Value,
        first: usize,
        argc: usize,
        new_target: Value,
    ) -> VmResult<Value> {
        let window = self.stack.len();
        self.reserve_stack_additional(argc + 1)?;
        self.stack.push(Value::UNDEFINED);
        self.stack.extend_from_within(first..first + argc);
        self.gc_inhibit += 1;
        let result = self.construct_on_stack(parent, window, argc, new_target);
        self.gc_inhibit -= 1;
        self.stack.truncate(window);
        result
    }

    /// Resolves a chain of bound constructors iteratively. An ordinary `new`
    /// replaces new.target at each bound layer that names that layer, whereas
    /// Reflect.construct may supply a distinct target that must be preserved.
    fn construct_bound_chain(
        &mut self,
        callee: Value,
        window: usize,
        argc: usize,
        new_target: Value,
    ) -> VmResult<Value> {
        let mut current = callee;
        let mut target_for_new = new_target;
        let mut blocks: Vec<Vec<Value>> = Vec::new();
        let mut total = argc;
        let mut pending_work = 0u64;
        while let Some(object) = current.as_object() {
            let Kind::Bound { data } = self.heap.object(object)?.kind else {
                break;
            };
            let (target, _, bound_args) = self.bound_parts(data)?;
            total = total
                .checked_add(bound_args.len())
                .ok_or(Exn::OUT_OF_MEMORY)?;
            blocks.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
            blocks.push(bound_args);
            if target_for_new == current {
                target_for_new = target;
            }
            current = target;
            pending_work += 1;
            if pending_work == 256 {
                self.charge_native_work(pending_work)?;
                pending_work = 0;
            }
        }
        if pending_work != 0 {
            self.charge_native_work(pending_work)?;
        }
        let mut flattened = Vec::new();
        flattened
            .try_reserve_exact(total)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for block in blocks.iter().rev() {
            flattened.extend_from_slice(block);
        }
        let original_args =
            self.stack
                .get(window + 1..window + 1 + argc)
                .ok_or(Exn(&Failure::Internal(
                    "constructor argument window out of range",
                )))?;
        flattened.extend_from_slice(original_args);
        self.construct_with_target(current, &flattened, target_for_new)
    }

    /// Constructs `callee` from the stack: the receiver slot is at `window` and the `argc`
    /// arguments follow it. The caller keeps the arguments rooted and restores the stack.
    fn construct_on_stack(
        &mut self,
        callee: Value,
        window: usize,
        argc: usize,
        new_target: Value,
    ) -> VmResult<Value> {
        // A constructor can construct again, through a built-in or `super`.
        self.check_native_stack()?;
        if !self.is_constructor(callee) {
            return Err(self.throw_error(ErrorKind::Type, "value is not a constructor"));
        }
        let object = callee
            .as_object()
            .ok_or(Exn(&Failure::Internal("constructor object")))?;
        let kind = self.heap.object(object)?.kind;
        match kind {
            Kind::Bound { .. } => self.construct_bound_chain(callee, window, argc, new_target),
            Kind::Proxy { .. } => {
                let mut args = Vec::new();
                args.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
                args.extend_from_slice(&self.stack[window + 1..window + 1 + argc]);
                crate::proxy::construct(self, object, &args, new_target)
            }
            Kind::Native(id, realm) => {
                let mut args = Vec::new();
                args.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
                args.extend_from_slice(&self.stack[window + 1..window + 1 + argc]);
                self.native_depth += 1;
                self.gc_inhibit += 1;
                let result = crate::builtins::call_native(
                    self,
                    id,
                    realm,
                    Value::UNDEFINED,
                    &args,
                    new_target,
                );
                self.gc_inhibit -= 1;
                let result = match result {
                    Ok(created)
                        if new_target != callee
                            && !crate::builtins::resolves_own_prototype_id(id) =>
                    {
                        self.adopt_prototype(created, new_target, realm)
                    }
                    other => other,
                };
                self.native_depth -= 1;
                result
            }
            Kind::Closure { code, env } => {
                let derived = self
                    .codes
                    .get(code as usize)
                    .is_some_and(|code| code.is_derived);
                // A derived constructor's `this` is bound by `super(...)`, so none is made here.
                let created = if derived {
                    Value::UNDEFINED
                } else {
                    self.construct_receiver(new_target)?
                };
                if let Some(cell) = self.stack.get_mut(window) {
                    *cell = created;
                }
                let mut frame = Self::new_frame(code, window, env, callee, true);
                frame.construct = created;
                frame.new_target = new_target;
                self.native_depth += 1;
                let result = match self.push_frame(frame, argc) {
                    Ok(()) => {
                        let depth = self.frames.len() - 1;
                        self.run(depth)
                    }
                    Err(error) => Err(error),
                };
                self.native_depth -= 1;
                result
            }
            _ => Err(Exn(&Failure::Internal("constructor kind"))),
        }
    }

    /// The object that `new` allocates for a base constructor. Its prototype is the `prototype`
    /// of `new_target`, falling back to `Object.prototype`.
    /// The template object of a tagged template site: a frozen array of its cooked strings, whose
    /// `raw` property is a frozen array of the raw strings. A cooked string with an invalid escape
    /// is undefined. The object is kept for the site.
    fn make_template_object(&mut self, id: u32, site: &TemplateSite) -> VmResult<Value> {
        // Every reservation depends on source-controlled template count. Fail
        // with a VM OOM before publishing the site's identity if native
        // capacity is exhausted; HashMap::insert must not allocate afterward.
        self.template_objects
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        let mut raw = Vec::new();
        raw.try_reserve_exact(site.raw.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for units in &site.raw {
            raw.push(self.units_value(units)?);
        }
        let raw = crate::builtins::array_of_values(self, &raw)?;
        let mut cooked = Vec::new();
        cooked
            .try_reserve_exact(site.cooked.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for units in &site.cooked {
            cooked.push(match units {
                Some(units) => self.units_value(units)?,
                None => Value::UNDEFINED,
            });
        }
        let template = crate::builtins::array_of_values(self, &cooked)?;
        let (Some(template_object), Some(raw_object)) = (template.as_object(), raw.as_object())
        else {
            return Err(Exn(&Failure::Internal("template objects")));
        };
        let raw_key = self.heap.intern_str("raw")?;
        self.heap
            .add_property_with(template_object, raw_key, raw, 0)?;
        crate::builtins::set_integrity_level(self, raw_object, true)?;
        crate::builtins::set_integrity_level(self, template_object, true)?;
        self.template_objects.insert(id, template_object);
        Ok(template)
    }

    pub(crate) fn construct_receiver(&mut self, new_target: Value) -> VmResult<Value> {
        let proto = match self.own_prototype_object(new_target) {
            Some(proto) => proto,
            None => self.get_named_uncached(new_target, crate::heap::names::PROTOTYPE)?,
        };
        let proto = if proto.as_object().is_some() {
            proto
        } else {
            // %Object.prototype% of new.target's realm; GetFunctionRealm throws for a revoked
            // proxy.
            let fallback = self.realm.object_proto;
            Value::object(self.intrinsic_in_realm_of(new_target, fallback)?)
        };
        Ok(Value::object(
            self.heap.alloc_object(proto, Kind::Ordinary)?,
        ))
    }

    /// The value of a function's own `prototype`, if it exists by now and is an object.
    fn own_prototype_object(&self, function: Value) -> Option<Value> {
        let record = self.heap.object(function.as_object()?).ok()?;
        if !matches!(record.kind, Kind::Closure { .. }) {
            return None;
        }
        let (slot, attrs) = self
            .heap
            .own_property(record, crate::heap::names::PROTOTYPE)?;
        if attrs & crate::heap::ATTR_ACCESSOR != 0 {
            return None;
        }
        let proto = self.heap.slot_value(record, slot).ok()?;
        proto.as_object().map(|_| proto)
    }

    /// `new` on a function that needs nothing but its receiver and arguments in the new frame.
    /// The result is `false`, with nothing done, for any other callee.
    #[inline(never)]
    fn construct_plainly(&mut self, function: Value, window: usize, argc: usize) -> VmResult<bool> {
        let Some(object) = function.as_object() else {
            return Ok(false);
        };
        let Kind::Closure { code, env } = self.heap.object(object)?.kind else {
            return Ok(false);
        };
        let Some(compiled) = self.codes.get(code as usize) else {
            return Ok(false);
        };
        if compiled.frame_entry == FrameEntry::General
            || compiled.is_arrow
            || compiled.is_generator
            || compiled.is_async
            || compiled.is_method
            || compiled.is_derived
        {
            return Ok(false);
        }
        let (frame_size, param_count) = (
            usize::from(compiled.frame_size),
            usize::from(compiled.param_count),
        );
        let receiver = self.construct_receiver(function)?;
        *self
            .stack
            .get_mut(window)
            .ok_or(Exn(&Failure::Internal("receiver out of range")))? = receiver;
        let mut frame = Self::new_frame(code, window, env, function, false);
        frame.construct = receiver;
        frame.new_target = function;
        self.push_simple_frame(frame, argc, frame_size, param_count, false)?;
        Ok(true)
    }

    /// `super[key]`: reads `key` from the prototype of the home object, with `this` as receiver.
    fn super_get(&mut self, home: Value, key: Value, this: Value) -> VmResult<Value> {
        let Some(proto) = self.super_base(home)?.as_object() else {
            return Err(self.throw_error(ErrorKind::Type, "Cannot read properties of null"));
        };
        match self.lookup_key(key, proto)? {
            Key::Atom(atom) => {
                self.know_key(atom, key);
                self.get_named_from(this, proto, atom, None)
            }
            // Index properties live in elements, not under named atoms.
            index @ Key::Index(_) => self.get_with_receiver(proto, index, this),
            Key::Absent => Ok(Value::UNDEFINED),
        }
    }

    /// GetSuperBase: the prototype of the home object, or null.
    fn super_base(&mut self, home: Value) -> VmResult<Value> {
        let home = home.as_object().ok_or(Exn(&Failure::Internal(
            "super property without a home object",
        )))?;
        self.prototype_of_object(home)
    }

    /// `super[key] = value`: stores `value` on `proto`, the super base, with `this` as the receiver.
    /// A refused store is a TypeError in strict code.
    fn super_set(
        &mut self,
        proto: Value,
        key: Value,
        value: Value,
        this: Value,
        strict: bool,
    ) -> VmResult<()> {
        let Some(proto) = proto.as_object() else {
            return Err(self.throw_error(ErrorKind::Type, "Cannot set properties of null"));
        };
        let key = self.property_key(key, true)?;
        let stored = self.set_with_receiver(proto, key, value, this)?;
        if !stored && strict {
            return Err(self.throw_error(ErrorKind::Type, "Cannot assign to read only property"));
        }
        Ok(())
    }

    /// Links a derived class to its parent: the constructor inherits from `parent`, and the
    /// prototype from the parent's `prototype`. `extends null` leaves the prototype without one.
    fn setup_derived(
        &mut self,
        constructor: Value,
        prototype: Value,
        parent: Value,
    ) -> VmResult<()> {
        let (prototype_parent, constructor_parent) = if parent.is_null() {
            (Value::NULL, Value::object(self.realm.function_proto))
        } else {
            if !self.is_constructor(parent) {
                return Err(self.throw_error(
                    ErrorKind::Type,
                    "Class extends value is not a constructor or null",
                ));
            }
            let inherited = self.get_named_uncached(parent, crate::heap::names::PROTOTYPE)?;
            if !inherited.is_null() && inherited.as_object().is_none() {
                return Err(self.throw_error(
                    ErrorKind::Type,
                    "Class extends value does not have valid prototype property",
                ));
            }
            (inherited, parent)
        };
        let (Some(constructor), Some(prototype)) = (constructor.as_object(), prototype.as_object())
        else {
            return Err(Exn(&Failure::Internal("class objects")));
        };
        self.heap.object_mut(prototype)?.set_proto(prototype_parent);
        self.heap
            .object_mut(constructor)?
            .set_proto(constructor_parent);
        Ok(())
    }

    /// Gives an object that a built-in constructor made the prototype of `new_target`, so that a
    /// `super(...)` call to a built-in creates an instance of the derived class.
    /// The built-in belongs to `realm`, whose intrinsic prototype the object has; when
    /// `new_target.prototype` is not an object, the object gets the same intrinsic of
    /// `new_target`'s realm.
    fn adopt_prototype(
        &mut self,
        created: Value,
        new_target: Value,
        realm: u16,
    ) -> VmResult<Value> {
        let Some(object) = created.as_object() else {
            return Ok(created);
        };
        let proto = self.get_named_uncached(new_target, crate::heap::names::PROTOTYPE)?;
        if proto.as_object().is_some() {
            self.heap.object_mut(object)?.set_proto(proto);
        } else {
            // GetFunctionRealm throws for a revoked proxy, before the fallback.
            let target_realm = self.function_realm(new_target)?;
            if target_realm != realm {
                if let Some(intrinsic) = self.heap.object(object)?.proto().as_object() {
                    let translated = self.translate_intrinsic(intrinsic, realm, target_realm);
                    self.heap
                        .object_mut(object)?
                        .set_proto(Value::object(translated));
                }
            }
        }
        Ok(created)
    }

    /// Unwraps nested bound functions without a recursive native frame or repeated
    /// copying of previously accumulated arguments. The innermost bind controls
    /// `this`, and its arguments precede those of every later bind.
    fn call_bound_chain(&mut self, data: u32, args: &[Value]) -> VmResult<Value> {
        let (mut target, mut bound_this, mut head_args) = self.bound_parts(data)?;
        let mut total = head_args
            .len()
            .checked_add(args.len())
            .ok_or(Exn::OUT_OF_MEMORY)?;
        let mut outer_blocks: Vec<Vec<Value>> = Vec::new();
        let mut pending_work = 0u64;
        while let Some(object) = target.as_object() {
            let Kind::Bound { data } = self.heap.object(object)?.kind else {
                break;
            };
            outer_blocks
                .try_reserve(1)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            outer_blocks.push(head_args);
            let (next, next_this, next_args) = self.bound_parts(data)?;
            total = total
                .checked_add(next_args.len())
                .ok_or(Exn::OUT_OF_MEMORY)?;
            target = next;
            bound_this = next_this;
            head_args = next_args;
            pending_work += 1;
            if pending_work == 256 {
                self.charge_native_work(pending_work)?;
                pending_work = 0;
            }
        }
        if pending_work != 0 {
            self.charge_native_work(pending_work)?;
        }
        if outer_blocks.is_empty() {
            // Keep the one-bind case allocation-compatible with the prior path.
            head_args
                .try_reserve(args.len())
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            head_args.extend_from_slice(args);
            return self.call_value(target, bound_this, &head_args);
        }
        let mut flattened = Vec::new();
        flattened
            .try_reserve_exact(total)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        flattened.extend_from_slice(&head_args);
        for block in outer_blocks.iter().rev() {
            flattened.extend_from_slice(block);
        }
        flattened.extend_from_slice(args);
        self.call_value(target, bound_this, &flattened)
    }

    /// Records where the native stack is when the host enters the engine. Every method of
    /// `Runtime` that can run script or read a property calls this first.
    pub(crate) fn enter_from_host(&mut self) {
        let marker = 0u8;
        self.native_stack_base = std::ptr::addr_of!(marker) as usize;
    }

    /// Whether the engine uses more than `native_stack_bytes` of native stack here, counted
    /// from [`Vm::enter_from_host`]. The stack grows downwards on every supported target.
    #[inline]
    fn native_stack_exhausted(&self) -> bool {
        self.native_stack_used() > self.limits.native_stack_bytes
    }

    #[inline]
    fn native_stack_used(&self) -> usize {
        let marker = 0u8;
        let here = std::ptr::addr_of!(marker) as usize;
        self.native_stack_base.saturating_sub(here)
    }

    /// The RangeError of a native recursion that has used its stack. A native function that can
    /// call itself, also through others, as often as script or its data ask must call this on
    /// each level.
    #[inline]
    pub(crate) fn check_native_stack(&mut self) -> VmResult<()> {
        if self.native_stack_exhausted() {
            return Err(self.native_stack_error());
        }
        Ok(())
    }

    /// The limit of the native stack, for the recursion of the parser and the compiler.
    pub(crate) fn stack_guard(&self) -> StackGuard {
        StackGuard::new(self.native_stack_base, self.limits.native_stack_bytes)
    }

    /// The error of source text that did not parse. Text that is nested so deeply that it needs
    /// more native stack than there is left has a SyntaxError only if little was in use before it.
    pub(crate) fn source_failure(&mut self, error: crate::SourceError, source: &str) -> Exn {
        if error.is_out_of_memory() {
            return Exn::OUT_OF_MEMORY;
        }
        let message = error.message;
        if message == NESTING_TOO_DEEP
            && self.native_stack_used() > self.limits.native_stack_bytes / 4
        {
            return self.native_stack_error();
        }
        let thrown = self.throw_error(ErrorKind::Syntax, message);
        self.trace_syntax_error(error, source);
        thrown
    }

    /// The same for a function that needs up to half of the budget for itself, whatever it is given.
    pub(crate) fn check_native_stack_half(&mut self) -> VmResult<()> {
        if self.native_stack_used() > self.limits.native_stack_bytes / 2 {
            return Err(self.native_stack_error());
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn native_stack_error(&mut self) -> Exn {
        self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded")
    }

    /// The RangeError of a native-to-script re-entry past `max_native_depth` or the native stack
    /// budget, for re-entries such as a generator resume that do not go through `call_value`.
    pub(crate) fn check_native_reentry(&mut self) -> VmResult<()> {
        if self.native_depth >= self.limits.max_native_depth || self.native_stack_exhausted() {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        Ok(())
    }

    /// Calls `callee` from native code and runs it to completion.
    pub fn call_value(&mut self, callee: Value, this: Value, args: &[Value]) -> VmResult<Value> {
        if self.native_depth >= self.limits.max_native_depth || self.native_stack_exhausted() {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        let Some(object) = callee.as_object() else {
            return Err(self.throw_error(ErrorKind::Type, "value is not a function"));
        };
        let kind = self.heap.object(object)?.kind;
        match kind {
            Kind::Closure { code, env } => self.call_closure(code, env, callee, this, args, 1),
            Kind::Native(id, realm) => {
                self.native_depth += 1;
                // For the caller's raw values, and for those of the built-in.
                self.gc_inhibit += 2;
                let result =
                    crate::builtins::call_native(self, id, realm, this, args, Value::UNDEFINED);
                self.gc_inhibit -= 2;
                self.native_depth -= 1;
                result
            }
            Kind::Bound { data } => self.call_bound_chain(data, args),
            Kind::Proxy { .. } => crate::proxy::call(self, object, this, args),
            Kind::Wrapped { .. } => {
                self.native_depth += 1;
                self.gc_inhibit += 1;
                let result = self.call_wrapped(object, this, args);
                self.gc_inhibit -= 1;
                self.native_depth -= 1;
                result
            }
            _ => Err(self.throw_error(ErrorKind::Type, "value is not a function")),
        }
    }

    /// Calls the script closure `callee` with its `code` and `env`. A call from native code
    /// passes `inhibit` 1, since its caller may hold raw values; a host's top-level call passes
    /// 0, so that a long callback can collect like a script.
    #[inline(always)]
    fn call_closure(
        &mut self,
        code: u32,
        env: u32,
        callee: Value,
        this: Value,
        args: &[Value],
        inhibit: u32,
    ) -> VmResult<Value> {
        // Native built-ins (Array iteration, Promise reactions, etc.)
        // also enter ordinary script closures through call_value. Use
        // the same precomputed frame-entry guard as bytecode Call:
        // only plain frames and sloppy receivers that need no boxing
        // can skip materializing the generic implicit bindings.
        let (class_constructor, simple) = match self.codes.get(code as usize) {
            Some(compiled) => {
                let frame_size = usize::from(compiled.frame_size);
                let param_count = usize::from(compiled.param_count);
                let simple = match compiled.frame_entry {
                    FrameEntry::General => None,
                    FrameEntry::Plain => Some((frame_size, param_count, false)),
                    FrameEntry::Sloppy if this.is_nullish() => {
                        Some((frame_size, param_count, true))
                    }
                    FrameEntry::Sloppy if this.as_object().is_some() => {
                        Some((frame_size, param_count, false))
                    }
                    FrameEntry::Sloppy => None,
                };
                (compiled.is_class_constructor, simple)
            }
            None => (false, None),
        };
        if class_constructor {
            // The error is created in the callee's realm (ECMA-262 10.2.1 step 2).
            return Err(self.throw_error_in_realm(
                self.code_realm(code),
                ErrorKind::Type,
                "Class constructor cannot be invoked without 'new'",
            ));
        }
        let window = self.stack.len();
        self.reserve_stack_additional(args.len() + 1)?;
        self.stack.push(this);
        self.stack.extend_from_slice(args);
        self.native_depth += 1;
        self.gc_inhibit += inhibit;
        let frame = Self::new_frame(code, window, env, callee, true);
        let pushed = if let Some((frame_size, param_count, global_this)) = simple {
            self.push_simple_frame(frame, args.len(), frame_size, param_count, global_this)
        } else {
            self.push_frame(frame, args.len())
        };
        let result = match pushed {
            Ok(()) => {
                let depth = self.frames.len() - 1;
                self.run(depth)
            }
            Err(error) => {
                self.stack.truncate(window);
                Err(error)
            }
        };
        self.gc_inhibit -= inhibit;
        self.native_depth -= 1;
        result
    }

    /// `call_value` for a host's call from outside any script or native frame. The arguments
    /// are copied to the stack, so a script callee runs with collection allowed.
    pub(crate) fn call_value_from_host(
        &mut self,
        callee: Value,
        this: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        if self.gc_inhibit == 0
            && self.native_depth < self.limits.max_native_depth
            && !self.native_stack_exhausted()
        {
            if let Some(object) = callee.as_object() {
                if let Kind::Closure { code, env } = self.heap.object(object)?.kind {
                    return self.call_closure(code, env, callee, this, args, 0);
                }
            }
        }
        self.call_value(callee, this, args)
    }

    /// The value of a script-scope binding, which throws in its dead zone.
    fn script_binding(
        &mut self,
        lexical: crate::compiler::ScriptLexical,
        atom: Atom,
    ) -> VmResult<Value> {
        let scope = *self.heap.object(self.realm.script_scope)?;
        let value = self.heap.slot_value(&scope, lexical.slot)?;
        if value.is_hole() {
            let message = format!(
                "Cannot access '{}' before initialization",
                self.atom_text(atom)
            );
            return Err(self.throw_error(ErrorKind::Reference, &message));
        }
        Ok(value)
    }

    /// Runs an instruction that defines `value` as a member of a class or object literal. These
    /// are here because each runs few times, and the instruction loop is faster without them.
    #[inline(never)]
    fn define_member(
        &mut self,
        instr: Instr,
        code: &Code,
        base: usize,
        value: Value,
    ) -> VmResult<()> {
        let (obj, key) = match instr {
            Instr::DefineAccessor { obj, key, .. }
            | Instr::DefineMethod { obj, key }
            | Instr::DefineField { obj, key } => {
                let key = self.reg(base, key)?;
                (obj, self.property_key(key, true)?)
            }
            Instr::DefineNamedMethod { obj, name } => {
                let atom = code.names.get(usize::from(name)).copied();
                let atom = atom.ok_or(Exn(&Failure::Internal("bad name")))?;
                (obj, Key::Atom(atom))
            }
            _ => return Err(Exn(&Failure::Internal("not a member"))),
        };
        let target = self
            .reg(base, obj)?
            .as_object()
            .ok_or(Exn(&Failure::Internal("member target")))?;
        let mut desc = PropertyDescriptor {
            configurable: Some(true),
            ..PropertyDescriptor::default()
        };
        if let Instr::DefineAccessor {
            setter, enumerable, ..
        } = instr
        {
            desc.enumerable = Some(enumerable);
            *(if setter { &mut desc.set } else { &mut desc.get }) = Some(value);
        } else {
            desc.enumerable = Some(matches!(instr, Instr::DefineField { .. }));
            desc.value = Some(value);
            desc.writable = Some(true);
        }
        if self.define_property(target, key, desc)? {
            return Ok(());
        }
        // DefinePropertyOrThrow: a static `prototype` accessor or method fails here.
        let message = if matches!(instr, Instr::DefineField { .. }) {
            "Cannot define a class field on an object that refuses it"
        } else {
            "Cannot redefine a non-configurable property"
        };
        Err(self.throw_error(ErrorKind::Type, message))
    }

    /// A closure of the code at `code_index` in the environment `env`, or in the current one.
    #[inline(never)]
    pub(crate) fn make_closure(&mut self, code_index: u32, env: Option<u32>) -> VmResult<Value> {
        let code = self
            .codes
            .get(code_index as usize)
            .ok_or(Exn(&Failure::Internal("bad child code")))?;
        let proto = if code.is_generator && code.is_async {
            self.realm.async_generator_function_proto
        } else if code.is_generator {
            self.realm.generator_function_proto
        } else if code.is_async {
            self.realm.async_function_proto
        } else {
            self.realm.function_proto
        };
        let proto = Value::object(proto);
        let length = Value::number(f64::from(code.length));
        // Most callbacks in compiled UI bundles do not read any enclosing binding. Retaining
        // their creation environment pins objects used by unrelated sibling closures. The
        // compiler has conservatively marked transitive outer references, including through
        // nested functions/with.
        let env = match env {
            Some(env) => env,
            None if code.needs_parent_env => self.current_env(),
            None => NO_OBJECT,
        };
        // The name is a rooted value of the code after its first closure.
        let cached = *self
            .name_values
            .get(code_index as usize)
            .ok_or(Exn(&Failure::Internal("missing code name cache")))?;
        let name = if !cached.is_undefined() {
            cached
        } else {
            let name = Rc::clone(&code.name);
            let name = if name.is_empty() {
                self.intern_value("")?
            } else {
                self.units_value(&name)?
            };
            self.name_values[code_index as usize] = name;
            name
        };
        // All ordinary script functions have own configurable length/name properties. Reuse
        // the first closure's immutable shape after initialization, avoiding two
        // shape-transition lookups on every subsequent closure.
        if let Some(shape) = self.closure_shape {
            let closure = self
                .heap
                .alloc_closure_with_shape(proto, code_index, env, shape, length, name)?;
            return Ok(Value::object(closure));
        }
        let kind = Kind::Closure {
            code: code_index,
            env,
        };
        let closure = self.heap.alloc_object(proto, kind)?;
        for (key, value) in [
            (crate::heap::names::LENGTH, length),
            (crate::heap::names::NAME, name),
        ] {
            self.heap
                .add_property_with(closure, key, value, crate::heap::ATTR_CONFIGURABLE)?;
        }
        self.closure_shape = Some(self.heap.object(closure)?.shape);
        Ok(Value::object(closure))
    }

    /// Runs a fresh top-level script frame.
    pub fn run_script(&mut self, code_index: u32) -> VmResult<Value> {
        let window = self.stack.len();
        self.stack.push(Value::object(self.realm.global));
        let frame = Self::new_frame(code_index, window, NO_OBJECT, Value::UNDEFINED, true);
        if let Err(error) = self.push_frame(frame, 0) {
            // A rejected entry frame must not leave its `this` value on the stack.
            self.stack.truncate(window);
            return Err(error);
        }
        let depth = self.frames.len() - 1;
        self.run(depth)
    }

    /// A direct eval of `source` from the `CallEval` at `at` in `code`, which runs in the
    /// current environment. A source that is not a string is the result as it is. Kept out of
    /// the interpreter loop, which it would otherwise enlarge.
    #[inline(never)]
    fn call_direct_eval(&mut self, code: &Code, at: u32, source: Value) -> VmResult<Value> {
        if source.as_string().is_none() {
            return Ok(source);
        }
        let text = self.coerce_js_string(source)?;
        let scopes = code
            .extra
            .as_ref()
            .map_or(&[][..], |code| &code.eval_scopes);
        let scope = scopes
            .binary_search_by_key(&at, |(pc, _)| *pc)
            .map(|index| std::rc::Rc::clone(&scopes[index].1))
            .map_err(|_| Exn(&Failure::Internal("eval scope")))?;
        let env = self.current_env();
        self.gc_inhibit += 1;
        let result = crate::direct_eval(self, &text, &scope, env);
        self.gc_inhibit -= 1;
        result
    }

    /// Declares `name` on the eval `var` object `object` as undefined, unless it has the name.
    /// `HasGlobal`: whether a global reference to the name at `name` is resolvable.
    #[inline(never)]
    fn has_global(&mut self, code: &Code, name: u16) -> VmResult<Value> {
        let atom = code
            .names
            .get(usize::from(name))
            .copied()
            .ok_or(Exn(&Failure::Internal("bad name")))?;
        if self.global_names.lexicals.contains_key(&atom) {
            return Ok(Value::TRUE);
        }
        let global = self.realm.global;
        Ok(Value::bool(self.has_in_chain(global, Key::Atom(atom))?))
    }

    #[inline(never)]
    fn declare_eval_var(&mut self, object: Value, name: Atom) -> VmResult<()> {
        let target = object
            .as_object()
            .ok_or(Exn(&Failure::Internal("eval vars")))?;
        let key = crate::ops::Key::Atom(name);
        if crate::builtins::own_descriptor(self, target, key)?.is_none() {
            let desc = crate::ops::PropertyDescriptor {
                value: Some(Value::UNDEFINED),
                writable: Some(true),
                get: None,
                set: None,
                enumerable: Some(true),
                configurable: Some(true),
            };
            self.define_property(target, key, desc)?;
        }
        Ok(())
    }

    /// PrepareForTailCall: when the running frame is a plain call from JavaScript, moves the
    /// receiver and the `argc` arguments at `window` down to the frame's own window and pops the
    /// frame, so the callee's frame takes its place, and returns the callee's window. The running
    /// frame stays, and the call is an ordinary one, when it is a construct, a generator, or a
    /// frame entered from native code, which leaves [`Vm::run`] when it returns.
    #[cold]
    fn prepare_tail_call(&mut self, base: usize, window: usize, argc: usize) -> Option<usize> {
        let frame = self.frames.last()?;
        if frame.entry
            || !frame.construct.is_undefined()
            || !frame.new_target.is_undefined()
            || !frame.generator.is_undefined()
            || frame.base as usize != base
        {
            return None;
        }
        self.stack.copy_within(window..window + 1 + argc, base);
        self.frames.pop();
        Some(base)
    }

    /// A tail call of `function` with the receiver and `argc` arguments at `window`, when it is
    /// an ordinary closure: pushes its frame, in place of the running one unless that must stay,
    /// and returns true. Any other callee leaves the call to the caller.
    #[cold]
    fn tail_call_closure(
        &mut self,
        function: Value,
        base: usize,
        window: usize,
        argc: usize,
    ) -> VmResult<bool> {
        let Some(object) = function.as_object() else {
            return Ok(false);
        };
        let Ok(Kind::Closure { code, env }) = self.heap.object(object).map(|record| record.kind)
        else {
            return Ok(false);
        };
        if self
            .codes
            .get(code as usize)
            .is_none_or(|compiled| compiled.is_class_constructor)
        {
            return Ok(false);
        }
        let window = self.prepare_tail_call(base, window, argc).unwrap_or(window);
        self.push_frame(Self::new_frame(code, window, env, function, false), argc)?;
        Ok(true)
    }

    /// The direct eval of a `TailCallEval` at `at` in `code`, whose source is the first of the
    /// `argc` arguments after the receiver at `window`.
    #[cold]
    fn tail_direct_eval(
        &mut self,
        code: &Rc<Code>,
        at: u32,
        window: usize,
        argc: usize,
    ) -> VmResult<Value> {
        let source = match argc {
            0 => Value::UNDEFINED,
            _ => self
                .stack
                .get(window + 1)
                .copied()
                .unwrap_or(Value::UNDEFINED),
        };
        self.call_direct_eval(code, at, source)
    }

    /// Runs top-level code with no environment, `this` and the arguments in `values`.
    pub(crate) fn run_code_with_args(
        &mut self,
        code_index: u32,
        values: &[Value],
    ) -> VmResult<Value> {
        let window = self.stack.len();
        self.stack.extend_from_slice(values);
        let frame = Self::new_frame(code_index, window, NO_OBJECT, Value::UNDEFINED, true);
        if let Err(error) = self.push_frame(frame, values.len().saturating_sub(1)) {
            self.stack.truncate(window);
            return Err(error);
        }
        let depth = self.frames.len() - 1;
        self.run(depth)
    }

    /// Runs the code of a direct eval in the caller's environment `env`.
    pub(crate) fn run_eval_code(&mut self, code_index: u32, env: u32) -> VmResult<Value> {
        let window = self.stack.len();
        self.stack.push(Value::UNDEFINED);
        let frame = Self::new_frame(code_index, window, env, Value::UNDEFINED, true);
        if let Err(error) = self.push_frame(frame, 0) {
            self.stack.truncate(window);
            return Err(error);
        }
        let depth = self.frames.len() - 1;
        self.run(depth)
    }

    /// Pops frames above `depth` after an uncaught failure.
    fn abandon(&mut self, depth: usize) {
        for index in depth + 1..self.frames.len() {
            self.end_generator_of(self.frames[index]);
        }
        if let Some(frame) = self.frames.get(depth) {
            self.stack.truncate(frame.base as usize);
        }
        self.frames.truncate(depth);
    }

    /// Finds the innermost handler for the instruction that just failed, unwinding frames down to
    /// the entry frame at `depth`. Returns `false` when the exception escapes that frame.
    fn unwind(&mut self, depth: usize) -> VmResult<bool> {
        loop {
            let Some(frame) = self.frames.last().copied() else {
                return Ok(false);
            };
            let code = self
                .codes
                .get(frame.code as usize)
                .ok_or(Exn(&Failure::Internal("bad code index")))?;
            let failed_at = frame.pc.saturating_sub(1);
            if let Some(handler) = Handler::find(&code.handlers, failed_at) {
                let env = self
                    .stack
                    .get(frame.base as usize + usize::from(handler.env_reg))
                    .and_then(|value| value.as_object())
                    .map_or(NO_OBJECT, |env| env.0);
                if let Some(top) = self.frames.last_mut() {
                    top.pc = handler.target;
                    top.env = env;
                }
                return Ok(true);
            }
            if self.frames.len() - 1 <= depth {
                return Ok(false);
            }
            self.end_generator_of(frame);
            self.frames.pop();
        }
    }

    /// End of the highest register any active frame can read; everything above is dead.
    #[inline]
    fn live_stack_end(&self) -> usize {
        self.frames.last().map_or(0, |frame| frame.end as usize)
    }

    // ------------------------------------------------------------------ dispatch

    /// Executes until the frame at index `depth` returns.
    pub fn run(&mut self, depth: usize) -> VmResult<Value> {
        self.run_entry(depth, Value::UNDEFINED, None)
    }

    /// Like [`Vm::run`], but the accumulator starts as `acc`, or the frame starts by throwing
    /// `thrown`. A generator resumes this way.
    pub(crate) fn run_entry(
        &mut self,
        depth: usize,
        acc: Value,
        thrown: Option<Value>,
    ) -> VmResult<Value> {
        let pending = thrown.map(|value| {
            self.exception = value;
            Exit::Error(Exn::THROWN)
        });
        // Native callers may hold raw values. The host's calls hold none.
        let held = (self.gc_inhibit > self.script_inhibit).then(|| {
            self.heap
                .hold_existing(self.code_serial, self.regexp_entries.len() as u32)
        });
        self.script_entries = self.script_entries.wrapping_add(1);
        let script_inhibit = core::mem::replace(&mut self.script_inhibit, self.gc_inhibit);
        // The frames may run in other realms; the caller continues in its own.
        let caller_realm = self.realm_id;
        let result = if caller_realm == 0 {
            // The first realm is never freed, so the collector need not know it is waiting.
            let result = match pending {
                None => self.run_last_frame(depth, acc),
                pending => self.run_frames(depth, acc, pending),
            };
            if self.realm_id != caller_realm {
                self.enter_realm(caller_realm);
            }
            result
        } else {
            self.in_realm(caller_realm, |vm| vm.run_frames(depth, acc, pending))
        };
        self.script_inhibit = script_inhibit;
        if let Some(held) = held {
            self.heap.restore_held(held);
        }
        if matches!(result, Err(Exn::OUT_OF_MEMORY)) {
            self.heap.request_collection();
        }
        result
    }

    /// Runs `body`, which may enter script many times by [`Vm::run_callback`] and
    /// [`Vm::run_generator_step`]. What exists now stays where it is until the end, and values
    /// that are made later have to be roots or arguments while script runs.
    pub(crate) fn with_entries<T>(
        &mut self,
        body: impl FnOnce(&mut Self) -> VmResult<T>,
    ) -> VmResult<T> {
        self.check_native_reentry()?;
        let held = self
            .heap
            .hold_existing(self.code_serial, self.regexp_entries.len() as u32);
        self.native_depth += 1;
        self.gc_inhibit += 1;
        let result = body(self);
        self.gc_inhibit -= 1;
        self.native_depth -= 1;
        self.heap.restore_held(held);
        if matches!(result, Err(Exn::OUT_OF_MEMORY)) {
            self.heap.request_collection();
        }
        result
    }

    /// [`Vm::run_frames`], which this leaves everything to but a plain return.
    #[inline]
    fn run_last_frame(&mut self, depth: usize, mut acc: Value) -> VmResult<Value> {
        let exit = self.dispatch(&mut acc, depth);
        if let (Exit::Return(value), Some(frame)) = (&exit, self.frames.last()) {
            if self.frames.len() == depth + 1
                && self.rounds.depth != depth
                && frame.construct.is_undefined()
            {
                let (value, base) = (*value, frame.base as usize);
                self.frames.pop();
                self.stack.truncate(base);
                return Ok(value);
            }
        }
        self.run_frames(depth, acc, Some(exit))
    }

    /// Runs the last frame, at `depth`, inside [`Vm::with_entries`] and for the first realm.
    #[inline]
    fn run_entered(&mut self, depth: usize) -> VmResult<Value> {
        self.script_entries = self.script_entries.wrapping_add(1);
        let script_inhibit = core::mem::replace(&mut self.script_inhibit, self.gc_inhibit);
        let result = self.run_last_frame(depth, Value::UNDEFINED);
        if self.realm_id != 0 {
            self.enter_realm(0);
        }
        self.script_inhibit = script_inhibit;
        result
    }

    /// What [`Vm::run_callback`] needs to know about `callee`, inside [`Vm::with_entries`].
    pub(crate) fn callback(&self, callee: Value) -> VmResult<Callback> {
        let kind = match callee.as_object() {
            Some(object) if self.realm_id == 0 => self.heap.object(object)?.kind,
            _ => {
                return Ok(Callback {
                    callee,
                    frame: None,
                });
            }
        };
        let frame = match kind {
            Kind::Closure { code, env } => match self.codes.get(code as usize) {
                Some(compiled) if compiled.frame_entry != FrameEntry::General => Some((
                    code,
                    env,
                    compiled.frame_size,
                    compiled.param_count,
                    compiled.frame_entry == FrameEntry::Sloppy,
                )),
                _ => None,
            },
            _ => None,
        };
        Ok(Callback { callee, frame })
    }

    /// Calls `callback` with an undefined `this` inside the [`Vm::with_entries`] it is from.
    pub(crate) fn run_callback(&mut self, callback: &Callback, args: &[Value]) -> VmResult<Value> {
        let callee = callback.callee;
        let Some((code, env, frame_size, param_count, sloppy)) = callback.frame else {
            return self.call_unheld_now(callee, Value::UNDEFINED, args);
        };
        let (frame_size, param_count) = (usize::from(frame_size), usize::from(param_count));
        let window = self.stack.len();
        self.reserve_stack_additional(args.len() + 1)?;
        self.stack.push(Value::UNDEFINED);
        self.stack.extend_from_slice(args);
        let frame = Self::new_frame(code, window, env, callee, true);
        if let Err(error) =
            self.push_simple_frame(frame, args.len(), frame_size, param_count, sloppy)
        {
            self.stack.truncate(window);
            return Err(error);
        }
        self.run_entered(self.frames.len() - 1)
    }

    /// Resumes the generator `iterator` inside [`Vm::with_entries`], if `next` is the original
    /// method and it can go on. The result is what [`Vm::run_generator`] gives.
    pub(crate) fn run_generator_step(
        &mut self,
        iterator: Value,
        next: Value,
    ) -> VmResult<Option<crate::generator::Paused>> {
        if self.realm_id != 0 || !self.enter_generator(iterator, next)? {
            return Ok(None);
        }
        let result = self.run_entered(self.frames.len() - 1);
        self.generator_paused(iterator, result).map(Some)
    }

    fn run_frames(
        &mut self,
        depth: usize,
        mut acc: Value,
        mut pending: Option<Exit>,
    ) -> VmResult<Value> {
        let mut returned = false;
        loop {
            let exit = match pending.take() {
                Some(exit) => exit,
                None => self.dispatch(&mut acc, depth),
            };
            match exit {
                Exit::Return(value)
                    if !returned && self.frames.len() == self.rounds.depth.wrapping_add(1) =>
                {
                    // This is outside `dispatch`, whose machine code is slower for all
                    // instructions with it.
                    acc = value;
                    match self.next_round(&mut acc) {
                        Ok(true) => acc = Value::UNDEFINED,
                        Ok(false) => {
                            returned = true;
                            pending = Some(Exit::Return(acc));
                        }
                        Err(error) => pending = Some(Exit::Error(error)),
                    }
                }
                Exit::Return(value) => {
                    let Some(frame) = self.frames.pop() else {
                        return Err(Exn(&Failure::Internal("return without frame")));
                    };
                    if self.frames.len() > depth && !frame.generator.is_undefined() {
                        acc = value;
                        if let Err(error) = self.end_generator_step(frame, &mut acc) {
                            pending = Some(Exit::Error(error));
                        }
                        continue;
                    }
                    let value = if !frame.construct.is_undefined()
                        && (frame.setter || value.as_object().is_none())
                    {
                        frame.construct
                    } else {
                        value
                    };
                    if frame.entry || self.frames.len() <= depth {
                        self.stack.truncate(frame.base as usize);
                        return Ok(value);
                    }
                    acc = value;
                }
                Exit::Switch => {}
                Exit::Error(Exn::ENTERED) => acc = Value::UNDEFINED,
                Exit::Error(Exn::THROWN) => {
                    self.trace_thrown();
                    if self.unwind(depth)? {
                        acc = self.exception;
                        // The handler receives the value in the accumulator; keeping the
                        // exception slot populated would root it until the next throw.
                        self.exception = Value::UNDEFINED;
                    } else {
                        self.abandon(depth);
                        return Err(Exn::THROWN);
                    }
                }
                Exit::Error(other) => {
                    self.abandon(depth);
                    return Err(other);
                }
            }
        }
    }

    #[inline]
    fn save_place(&mut self, pc: usize) {
        if let Some(top) = self.frames.last_mut() {
            top.pc = pc as u32;
        }
    }

    /// The end of the instruction loop with an error of the instruction before `pc`.
    #[inline]
    fn leave(&mut self, pc: usize, error: Exn) -> Exit {
        self.save_place(pc);
        Exit::Error(error)
    }

    /// Runs instructions until the entry frame at `depth` returns or an error occurs. Calls and
    /// returns between script frames switch frames in place without leaving this loop.
    #[allow(clippy::too_many_lines)]
    fn dispatch(&mut self, acc_slot: &mut Value, depth: usize) -> Exit {
        let Some(frame) = self.frames.last().copied() else {
            return Exit::Error(Exn(&Failure::Internal("dispatch without frame")));
        };
        let Some(mut code) = self.codes.get(frame.code as usize).map(Rc::clone) else {
            return Exit::Error(Exn(&Failure::Internal("bad code index")));
        };
        if code.realm != self.realm_id {
            self.enter_realm(code.realm);
        }
        let mut code_index = frame.code as usize;
        let mut base = frame.base as usize;
        let mut acc = *acc_slot;
        // The instructions from the next one on. Going on to the next one then takes neither the
        // start nor the length of the code.
        let Some(mut rest) = instructions_from(&code, frame.pc) else {
            return Exit::Error(Exn(&Failure::Internal("pc out of range")));
        };
        // The place of the next instruction.
        macro_rules! pc {
            () => {
                place(&code, &rest)
            };
        }
        macro_rules! jump {
            ($target:expr) => {{
                let Some(found) = instructions_from(&code, $target) else {
                    return Exit::Error(Exn(&Failure::Internal("jump out of range")));
                };
                rest = found;
            }};
        }
        // Code with more cache sites than an operand can number uses this one for the others.
        // It starts out empty at each use, so they cache nothing.
        let spare_site = Cell::new(EMPTY_IC);

        macro_rules! cache_site {
            ($ic:expr) => {
                match code.ics.get(usize::from($ic)) {
                    Some(site) => site,
                    None => {
                        spare_site.set(EMPTY_IC);
                        &spare_site
                    }
                }
            };
        }
        macro_rules! run_code {
            ($index:expr) => {
                let next_index = $index;
                if code_index != next_index {
                    let Some(next) = self.codes.get(next_index) else {
                        return Exit::Error(Exn(&Failure::Internal("bad code index")));
                    };
                    code = Rc::clone(next);
                    code_index = next_index;
                    // A function runs in the realm its code was compiled in.
                    if code.realm != self.realm_id {
                        self.enter_realm(code.realm);
                    }
                }
                // Recursive calls retain the same code; its slot remains rooted by
                // the active frames, so no Rc increment/decrement is needed.
            };
        }
        macro_rules! load_top {
            () => {{
                // Only code/base/pc are needed at a frame handoff. Retained
                // closures and recursive calls keep many frames live, so do
                // not materialize a copy of the whole Frame (including its
                // Value roots) at every call and return.
                let Some(top) = self.frames.last() else {
                    return Exit::Error(Exn(&Failure::Internal("dispatch without frame")));
                };
                let next_index = top.code as usize;
                base = top.base as usize;
                let next_pc = top.pc;
                run_code!(next_index);
                jump!(next_pc);
            }};
        }

        macro_rules! tri {
            ($expression:expr) => {
                match $expression {
                    Ok(value) => value,
                    Err(error) => {
                        *acc_slot = acc;
                        return self.leave(pc!(), error);
                    }
                }
            };
        }
        macro_rules! save_pc {
            () => {
                self.save_place(pc!())
            };
        }
        // The accumulator lives in a CPU register, so only a collection takes its address.
        macro_rules! safepoint {
            () => {
                if self.at_safepoint() {
                    let mut root = acc;
                    self.collect_at_safepoint(&mut root);
                    acc = root;
                }
            };
        }
        macro_rules! binary {
            ($reg:expr, $method:ident) => {{
                let left = tri!(self.reg(base, $reg));
                acc = tri!(self.$method(left, acc));
            }};
        }
        macro_rules! numeric {
            ($reg:expr, $op:expr, |$a:ident, $b:ident| $body:expr) => {{
                let left = tri!(self.reg(base, $reg));
                if let (Some($a), Some($b)) = (left.as_number(), acc.as_number()) {
                    acc = Value::number($body);
                } else {
                    save_pc!();
                    acc = tri!(self.numeric_binary($op, left, acc));
                }
            }};
        }

        macro_rules! numeric_smi {
            ($value:expr, $op:ident, |$a:ident| $body:expr) => {
                if let Some($a) = acc.as_number() {
                    acc = Value::number($body);
                } else {
                    save_pc!();
                    let right = Value::number(f64::from($value));
                    acc = tri!(self.numeric_binary(NumericOp::$op, acc, right));
                }
            };
        }
        macro_rules! back_edge {
            ($target:expr) => {
                jump!($target);
                save_pc!();
                tri!(self.tick());
                safepoint!();
            };
        }

        loop {
            // Matched in place: a copy would be loaded whole and taken apart by shifts.
            let Some(instr) = rest.next() else {
                return Exit::Error(Exn(&Failure::Internal("pc out of range")));
            };
            match *instr {
                Instr::LdaUndefined => acc = Value::UNDEFINED,
                Instr::LdaNull => acc = Value::NULL,
                Instr::LdaTrue => acc = Value::TRUE,
                Instr::LdaFalse => acc = Value::FALSE,
                Instr::LdaHole => acc = Value::HOLE,
                Instr::LdaSmi(value) => acc = Value::number(f64::from(value)),
                Instr::NewRegExp { pattern, flags } => {
                    let constant = |index| {
                        let cell = code.constants.get(usize::from(index));
                        cell.map_or(Value::UNDEFINED, Cell::get)
                    };
                    let (pattern, flags) = (constant(pattern), constant(flags));
                    let proto = self.realm.regexp_proto;
                    acc = tri!(crate::regexp_builtins::create(self, pattern, flags, proto));
                }
                Instr::LdaConst(index) => {
                    acc = tri!(
                        code.constants
                            .get(usize::from(index))
                            .map(Cell::get)
                            .ok_or(Exn(&Failure::Internal("bad constant")))
                    );
                }
                Instr::LdaConstWide(index) => {
                    acc = tri!(
                        code.constants
                            .get(index as usize)
                            .map(Cell::get)
                            .ok_or(Exn(&Failure::Internal("bad constant")))
                    );
                }
                Instr::LdaConstStar { index, dst } => {
                    acc = tri!(
                        code.constants
                            .get(usize::from(index))
                            .map(Cell::get)
                            .ok_or(Exn(&Failure::Internal("bad constant")))
                    );
                    rest.next();
                    tri!(self.set_reg(base, dst, acc));
                }
                Instr::Ldar(reg) => acc = tri!(self.reg(base, reg)),
                Instr::Star(reg) => tri!(self.set_reg(base, reg, acc)),
                Instr::LdarStar { src, dst } => {
                    acc = tri!(self.reg(base, src));
                    rest.next();
                    tri!(self.set_reg(base, dst, acc));
                }
                Instr::LdaSmiStar { value, dst } => {
                    acc = Value::number(f64::from(value));
                    rest.next();
                    tri!(self.set_reg(base, dst, acc));
                }
                Instr::LdaUndefinedStar(dst) => {
                    acc = Value::UNDEFINED;
                    rest.next();
                    tri!(self.set_reg(base, dst, acc));
                }
                Instr::LdarArith { src, left, op } => {
                    // Leave the second opcode available to direct branches. When entered
                    // at the first opcode, skip it before any potentially throwing operation
                    // so exception PC and handler ownership match the original instruction.
                    acc = tri!(self.reg(base, src));
                    rest.next();
                    let lhs = tri!(self.reg(base, left));
                    if let (Some(a), Some(b)) = (lhs.as_number(), acc.as_number()) {
                        acc = Value::number(match op {
                            Arith::Add => a + b,
                            Arith::Sub => a - b,
                            Arith::Mul => a * b,
                            Arith::Div => a / b,
                        });
                    } else {
                        save_pc!();
                        acc = tri!(match op {
                            Arith::Add => self.add(lhs, acc),
                            Arith::Sub => self.numeric_binary(NumericOp::Sub, lhs, acc),
                            Arith::Mul => self.numeric_binary(NumericOp::Mul, lhs, acc),
                            Arith::Div => self.numeric_binary(NumericOp::Div, lhs, acc),
                        });
                    }
                }
                Instr::LdarArithSmi { src, value, op } => {
                    // As for `LdarArith`, a failure belongs to the second instruction.
                    acc = tri!(self.reg(base, src));
                    rest.next();
                    if let Some(left) = acc.as_number() {
                        let right = f64::from(value);
                        acc = Value::number(match op {
                            SmiArith::Add => left + right,
                            SmiArith::Sub => left - right,
                            SmiArith::Mul => left * right,
                        });
                    } else {
                        save_pc!();
                        let right = Value::number(f64::from(value));
                        acc = tri!(match op {
                            SmiArith::Add => self.add(acc, right),
                            SmiArith::Sub => self.numeric_binary(NumericOp::Sub, acc, right),
                            SmiArith::Mul => self.numeric_binary(NumericOp::Mul, acc, right),
                        });
                    }
                }
                Instr::LdaEnv { depth, slot } => {
                    let env = tri!(self.env_at(depth));
                    acc = tri!(self.heap.env_get(env, slot).map_err(Exn::from));
                }
                Instr::StaEnv { depth, slot } => {
                    let env = tri!(self.env_at(depth));
                    tri!(self.heap.env_set(env, slot, acc).map_err(Exn::from));
                }
                Instr::TemplateObject(index) => {
                    save_pc!();
                    let site = tri!(
                        code.templates
                            .get(usize::from(index))
                            .ok_or(Exn(&Failure::Internal("bad template site")))
                    );
                    let id = site.id;
                    let cached = self.template_objects.get(&id).copied();
                    acc = match cached {
                        Some(object) => Value::object(object),
                        None => {
                            let site = site.clone();
                            tri!(self.make_template_object(id, &site))
                        }
                    };
                }
                Instr::ThrowIfHole(name) => {
                    if acc.is_hole() {
                        let name = code.names.get(usize::from(name)).copied();
                        let text = name.map(|atom| self.atom_text(atom)).unwrap_or_default();
                        let message = format!("Cannot access '{text}' before initialization");
                        tri!(Err(self.throw_error(ErrorKind::Reference, &message)));
                    }
                }
                Instr::ThrowConstAssign(_) => {
                    tri!(Err(self.throw_error(
                        ErrorKind::Type,
                        "Assignment to constant variable."
                    )));
                }
                Instr::ThrowUnresolved(name) => {
                    save_pc!();
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    let message = format!("{} is not defined", self.atom_text(atom));
                    tri!(Err(self.throw_error(ErrorKind::Reference, &message)));
                }
                Instr::HasGlobal(name) => {
                    save_pc!();
                    acc = tri!(self.has_global(&code, name));
                }
                Instr::LdaGlobal { name, ic }
                | Instr::LdaGlobalStar { name, ic, .. }
                | Instr::TypeofGlobal { name, ic } => {
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    let global = self.realm.global;
                    let site = cache_site!(ic);
                    if let Some(value) = self.global_cached(atom, site) {
                        if let Instr::LdaGlobalStar { dst, .. } = *instr {
                            tri!(self.set_reg(base, dst, value));
                            acc = value;
                            rest.next();
                            continue;
                        }
                        if matches!(*instr, Instr::LdaGlobal { .. }) {
                            acc = value;
                            continue;
                        }
                    }
                    // Code compiled before a script declared the name lexically still sees
                    // the script-scope binding, which shadows the global object.
                    let found = match self.global_names.lexicals.get(&atom).copied() {
                        Some(lexical) => {
                            let value = tri!(self.script_binding(lexical, atom));
                            site.set(Ic {
                                shape: u32::MAX,
                                slot: lexical.slot,
                                holder: SCRIPT_BINDING_IC,
                                holder_shape: u32::MAX,
                            });
                            Some(value)
                        }
                        None => tri!(self.get_global(global, atom, site)),
                    };
                    // Without a cached value, the `Star` after a fused load runs by itself.
                    let is_typeof = matches!(*instr, Instr::TypeofGlobal { .. });
                    acc = match (found, is_typeof) {
                        (Some(value), false) => value,
                        (Some(value), true) => tri!(self.type_of(value)),
                        (None, false) => {
                            let message = format!("{} is not defined", self.atom_text(atom));
                            tri!(Err(self.throw_error(ErrorKind::Reference, &message)))
                        }
                        (None, true) => tri!(self.intern_value("undefined")),
                    };
                }
                Instr::StaGlobal { name, ic } => {
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    let site = cache_site!(ic);
                    if self.set_global_cached(atom, acc, site) {
                        continue;
                    }
                    let global = self.realm.global;
                    if let Some(lexical) = self.global_names.lexicals.get(&atom).copied() {
                        tri!(self.script_binding(lexical, atom));
                        if lexical.constant {
                            tri!(Err(self.throw_error(
                                ErrorKind::Type,
                                "Assignment to constant variable."
                            )));
                        }
                        let scope = self.realm.script_scope;
                        tri!(
                            self.heap
                                .set_slot_value(scope, lexical.slot, acc)
                                .map_err(Exn::from)
                        );
                        continue;
                    }
                    // Strict code does not create a global by assignment.
                    if code.is_strict_at(pc!()) && !tri!(self.has_in_chain(global, Key::Atom(atom)))
                    {
                        let message = format!("{} is not defined", self.atom_text(atom));
                        tri!(Err(self.throw_error(ErrorKind::Reference, &message)))
                    }
                    tri!(self.set_named(
                        Value::object(global),
                        atom,
                        acc,
                        site,
                        code.is_strict_at(pc!()),
                    ));
                }
                Instr::Add(reg) => {
                    let left = tri!(self.reg(base, reg));
                    if let (Some(a), Some(b)) = (left.as_number(), acc.as_number()) {
                        acc = Value::number(a + b);
                    } else {
                        save_pc!();
                        acc = tri!(self.add(left, acc));
                    }
                }
                Instr::Sub(reg) => numeric!(reg, NumericOp::Sub, |a, b| a - b),
                Instr::AddSmi(value) => {
                    if let Some(left) = acc.as_number() {
                        acc = Value::number(left + f64::from(value));
                    } else {
                        save_pc!();
                        acc = tri!(self.add(acc, Value::number(f64::from(value))));
                    }
                }
                Instr::SubSmi(value) => numeric_smi!(value, Sub, |a| a - f64::from(value)),
                Instr::MulSmi(value) => numeric_smi!(value, Mul, |a| a * f64::from(value)),
                Instr::ModSmi(value) => {
                    numeric_smi!(value, Mod, |a| crate::ops::remainder_by(a, value))
                }
                Instr::BitAndSmi(value) => numeric_smi!(value, BitAnd, |a| f64::from(
                    crate::string::to_int32(a) & value
                )),
                Instr::BitOrSmi(value) => numeric_smi!(value, BitOr, |a| f64::from(
                    crate::string::to_int32(a) | value
                )),
                Instr::ShlSmi(value) => numeric_smi!(value, Shl, |a| f64::from(
                    crate::string::to_int32(a).wrapping_shl(value as u32 & 31)
                )),
                Instr::ShrSmi(value) => numeric_smi!(value, Shr, |a| f64::from(
                    crate::string::to_int32(a) >> (value as u32 & 31)
                )),
                Instr::UShrSmi(value) => numeric_smi!(value, UShr, |a| f64::from(
                    crate::string::to_uint32(a) >> (value as u32 & 31)
                )),
                Instr::Mul(reg) => numeric!(reg, NumericOp::Mul, |a, b| a * b),
                Instr::Div(reg) => numeric!(reg, NumericOp::Div, |a, b| a / b),
                Instr::Mod(reg) => {
                    numeric!(reg, NumericOp::Mod, |a, b| crate::ops::remainder(a, b))
                }
                Instr::Exp(reg) => {
                    numeric!(reg, NumericOp::Exp, |a, b| crate::ops::exponentiate(a, b))
                }
                Instr::Shl(reg) => numeric!(reg, NumericOp::Shl, |a, b| f64::from(
                    crate::string::to_int32(a).wrapping_shl(crate::string::to_uint32(b) & 31)
                )),
                Instr::Shr(reg) => numeric!(reg, NumericOp::Shr, |a, b| f64::from(
                    crate::string::to_int32(a) >> (crate::string::to_uint32(b) & 31)
                )),
                Instr::UShr(reg) => numeric!(reg, NumericOp::UShr, |a, b| f64::from(
                    crate::string::to_uint32(a) >> (crate::string::to_uint32(b) & 31)
                )),
                Instr::BitAnd(reg) => numeric!(reg, NumericOp::BitAnd, |a, b| f64::from(
                    crate::string::to_int32(a) & crate::string::to_int32(b)
                )),
                Instr::BitOr(reg) => numeric!(reg, NumericOp::BitOr, |a, b| f64::from(
                    crate::string::to_int32(a) | crate::string::to_int32(b)
                )),
                Instr::BitXor(reg) => numeric!(reg, NumericOp::BitXor, |a, b| f64::from(
                    crate::string::to_int32(a) ^ crate::string::to_int32(b)
                )),
                Instr::Lt(reg) => {
                    let left = tri!(self.reg(base, reg));
                    acc = match (left.as_number(), acc.as_number()) {
                        (Some(a), Some(b)) => Value::bool(a < b),
                        _ => {
                            save_pc!();
                            Value::bool(tri!(self.less_than(left, acc, true)) == Some(true))
                        }
                    };
                }
                Instr::Gt(reg) => {
                    let left = tri!(self.reg(base, reg));
                    acc = match (left.as_number(), acc.as_number()) {
                        (Some(a), Some(b)) => Value::bool(a > b),
                        _ => {
                            save_pc!();
                            Value::bool(tri!(self.less_than(acc, left, false)) == Some(true))
                        }
                    };
                }
                Instr::Le(reg) => {
                    let left = tri!(self.reg(base, reg));
                    acc = match (left.as_number(), acc.as_number()) {
                        (Some(a), Some(b)) => Value::bool(a <= b),
                        _ => {
                            save_pc!();
                            Value::bool(tri!(self.less_than(acc, left, false)) == Some(false))
                        }
                    };
                }
                Instr::Ge(reg) => {
                    let left = tri!(self.reg(base, reg));
                    acc = match (left.as_number(), acc.as_number()) {
                        (Some(a), Some(b)) => Value::bool(a >= b),
                        _ => {
                            save_pc!();
                            Value::bool(tri!(self.less_than(left, acc, true)) == Some(false))
                        }
                    };
                }
                Instr::StrictEq(reg) => {
                    let left = tri!(self.reg(base, reg));
                    // Number equality has no coercions, user callbacks or GC.
                    if let (Some(a), Some(b)) = (left.as_number(), acc.as_number()) {
                        acc = Value::bool(a == b);
                    } else {
                        acc = Value::bool(tri!(self.strict_equals(left, acc)));
                    }
                }
                Instr::StrictNe(reg) => {
                    let left = tri!(self.reg(base, reg));
                    if let (Some(a), Some(b)) = (left.as_number(), acc.as_number()) {
                        acc = Value::bool(a != b);
                    } else {
                        acc = Value::bool(!tri!(self.strict_equals(left, acc)));
                    }
                }
                Instr::Eq(reg) => {
                    let left = tri!(self.reg(base, reg));
                    if let (Some(a), Some(b)) = (left.as_number(), acc.as_number()) {
                        acc = Value::bool(a == b);
                    } else {
                        // Mixed types may run ToPrimitive and invoke user code.
                        save_pc!();
                        acc = Value::bool(tri!(self.loose_equals(left, acc)));
                    }
                }
                Instr::Ne(reg) => {
                    let left = tri!(self.reg(base, reg));
                    if let (Some(a), Some(b)) = (left.as_number(), acc.as_number()) {
                        acc = Value::bool(a != b);
                    } else {
                        save_pc!();
                        acc = Value::bool(!tri!(self.loose_equals(left, acc)));
                    }
                }
                Instr::In(reg) => {
                    save_pc!();
                    binary!(reg, has_property_op);
                }
                Instr::InstanceOf(reg) => {
                    save_pc!();
                    binary!(reg, instance_of);
                }
                Instr::Neg => {
                    acc = match acc.as_number() {
                        Some(number) => Value::number(-number),
                        None => {
                            save_pc!();
                            tri!(self.numeric_unary(NumericUnary::Negate, acc))
                        }
                    };
                }
                Instr::ToNumber => {
                    if !acc.is_number() {
                        save_pc!();
                        acc = Value::number(tri!(self.coerce_number(acc)));
                    }
                }
                Instr::ToNumeric => {
                    if !acc.is_number() {
                        save_pc!();
                        acc = tri!(self.coerce_numeric(acc));
                    }
                }
                Instr::BigIntLiteral(index) => {
                    save_pc!();
                    let constant = code.constants.get(index as usize);
                    let constant = tri!(constant.ok_or(Exn(&Failure::Internal("bad constant"))));
                    acc = constant.get();
                    if !acc.is_bigint() {
                        acc = tri!(self.bigint_of_literal(acc));
                        constant.set(acc);
                    }
                }
                Instr::Not => acc = Value::bool(!tri!(self.to_boolean(acc))),
                Instr::BitNot => {
                    if let Some(number) = acc.as_number() {
                        acc = Value::number(f64::from(!crate::string::to_int32(number)));
                    } else {
                        // BigInt and coercible objects retain the full ToNumeric path.
                        save_pc!();
                        acc = tri!(self.numeric_unary(NumericUnary::BitNot, acc));
                    }
                }
                Instr::TypeOf => acc = tri!(self.type_of(acc)),
                Instr::Inc | Instr::Dec => {
                    let unary = if *instr == Instr::Inc {
                        NumericUnary::Increment
                    } else {
                        NumericUnary::Decrement
                    };
                    acc = match acc.as_number() {
                        Some(number) => Value::number(if unary == NumericUnary::Increment {
                            number + 1.0
                        } else {
                            number - 1.0
                        }),
                        None => {
                            save_pc!();
                            tri!(self.numeric_unary(unary, acc))
                        }
                    };
                }
                Instr::Jump(target) => jump!(target),
                Instr::Switch(index) => {
                    if let Some(target) = tri!(self.switch_target(&code, index, acc)) {
                        jump!(target);
                    }
                }
                Instr::JumpIfTrue(target) => {
                    if tri!(self.to_boolean(acc)) {
                        jump!(target);
                    }
                }
                Instr::JumpIfFalse(target) => {
                    if !tri!(self.to_boolean(acc)) {
                        jump!(target);
                    }
                }
                Instr::JumpIfNotNullish(target) => {
                    if !acc.is_nullish() {
                        jump!(target);
                    }
                }
                Instr::JumpIfNotUndefined(target) => {
                    if !acc.is_undefined() {
                        jump!(target);
                    }
                }
                Instr::JumpUnlessReturning(target) => {
                    if !core::mem::take(&mut self.resuming_return) {
                        jump!(target);
                    }
                }
                Instr::JumpUnlessCompare { op, reg, target } => {
                    let left = tri!(self.reg(base, reg));
                    let holds = if let (Some(a), Some(b)) = (left.as_number(), acc.as_number()) {
                        op.holds(a, b)
                    } else {
                        save_pc!();
                        tri!(self.compare(op, left, acc))
                    };
                    if !holds {
                        jump!(target);
                    }
                }
                Instr::JumpUnlessCompareSmi { op, value, target } => {
                    let holds = if let Some(a) = acc.as_number() {
                        op.holds(a, f64::from(value))
                    } else {
                        save_pc!();
                        tri!(self.compare(op, acc, Value::number(f64::from(value))))
                    };
                    if !holds {
                        jump!(target);
                    }
                }
                Instr::IncRegLoop { reg, target } => {
                    if let Some(number) = tri!(self.reg(base, reg)).as_number() {
                        tri!(self.set_reg(base, reg, Value::number(number + 1.0)));
                    } else {
                        save_pc!();
                        let value = tri!(self.reg(base, reg));
                        let value = tri!(self.numeric_unary(NumericUnary::Increment, value));
                        tri!(self.set_reg(base, reg, value));
                        // The jump of the next instruction, whose handler may differ.
                        continue;
                    }
                    back_edge!(target);
                }
                Instr::IncReg(reg) | Instr::DecReg(reg) => {
                    let value = tri!(self.reg(base, reg));
                    let increment = matches!(*instr, Instr::IncReg(_));
                    let result = match value.as_number() {
                        Some(number) => Value::number(if increment {
                            number + 1.0
                        } else {
                            number - 1.0
                        }),
                        // ToNumeric: a BigInt steps by 1n, an object converts first.
                        None => {
                            save_pc!();
                            let unary = if increment {
                                NumericUnary::Increment
                            } else {
                                NumericUnary::Decrement
                            };
                            tri!(self.numeric_unary(unary, value))
                        }
                    };
                    tri!(self.set_reg(base, reg, result));
                }
                Instr::Loop(target) => {
                    back_edge!(target);
                }
                Instr::CreateObject(room) => {
                    save_pc!();
                    safepoint!();
                    let proto = self.realm.object_proto;
                    let object = tri!(
                        self.heap
                            .alloc_with_room(proto, u32::from(room))
                            .map_err(Exn::from)
                    );
                    acc = Value::object(object);
                }
                Instr::CreateArray { start, count } => {
                    save_pc!();
                    safepoint!();
                    let proto = Value::object(self.realm.array_proto);
                    let array = tri!(
                        self.heap
                            .alloc_object(proto, Kind::Array)
                            .map_err(Exn::from)
                    );
                    tri!(
                        self.heap
                            .reserve_element_capacity(array, u32::from(count))
                            .map_err(Exn::from)
                    );
                    for index in 0..count {
                        let value = tri!(self.reg(base, start + index));
                        tri!(
                            self.heap
                                .set_element(array, u32::from(index), value)
                                .map_err(Exn::from)
                        );
                    }
                    acc = Value::object(array);
                }
                Instr::GetNamed { obj, name, ic } => {
                    let site = cache_site!(ic);
                    let target = tri!(self.reg(base, obj));
                    if let Some(value) = self.own_cached(target, site) {
                        acc = value;
                    } else {
                        save_pc!();
                        // Not `tri!`, which would set the position of a getter's new frame.
                        acc = match self.get_named_at(target, &code, name, site) {
                            Ok(value) => value,
                            Err(error) => return Exit::Error(error),
                        };
                    }
                }
                Instr::SetNamed { obj, name, ic } => {
                    let site = cache_site!(ic);
                    let target = tri!(self.reg(base, obj));
                    if !self.set_own_cached(target, acc, site) {
                        save_pc!();
                        // Not `tri!`, as for `GetNamed`.
                        if let Err(error) = self.set_named_at(target, &code, name, acc, site, pc!())
                        {
                            return Exit::Error(error);
                        }
                    }
                }
                Instr::GetKeyed(obj) => {
                    let target = tri!(self.reg(base, obj));
                    // An existing dense element of a plain object or Array is an
                    // own writable data property. Its Get cannot invoke a
                    // proxy, inherited accessor or user-defined getter.
                    // Holes, named descriptors and exotic receivers keep
                    // the fully observable generic path.
                    let direct = if let (Some(array), Some(number)) =
                        (target.as_object(), acc.as_number())
                    {
                        if let Some(index) = crate::ops::index_of_number(number) {
                            let record = tri!(self.heap.object(array).map_err(Exn::from));
                            match record.kind {
                                Kind::Array | Kind::Ordinary => {
                                    self.heap.dense_element(record, index)
                                }
                                Kind::TypedArray { .. } => {
                                    crate::typed_array::plain_get(self, record, index)
                                }
                                _ => Value::HOLE,
                            }
                        } else {
                            Value::HOLE
                        }
                    } else {
                        Value::HOLE
                    };
                    if direct.is_hole() {
                        save_pc!();
                        acc = tri!(self.get_keyed(target, acc));
                    } else {
                        acc = direct;
                    }
                }
                Instr::ToKey(obj) => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    if target.is_nullish() {
                        let kind = if target.is_null() {
                            "null"
                        } else {
                            "undefined"
                        };
                        let message = format!("Cannot read properties of {kind}");
                        tri!(Err(self.throw_error(ErrorKind::Type, &message)));
                    }
                    // A number that is an array index names the same property as its string.
                    let is_index = acc
                        .as_number()
                        .is_some_and(|number| crate::ops::index_of_number(number).is_some());
                    if !is_index {
                        acc = tri!(self.coerce_property_key(acc));
                    }
                }
                Instr::DeleteKeyed(obj) => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    // The base is converted to an object before its key (ECMA-262 13.5.1.2).
                    if target.is_nullish() {
                        tri!(Err(self.throw_error(
                            ErrorKind::Type,
                            "Cannot delete a property of null or undefined",
                        )));
                    }
                    let deleted = tri!(self.delete_property(target, acc));
                    if !deleted && code.is_strict_at(pc!()) {
                        tri!(Err(self.throw_error(
                            ErrorKind::Type,
                            "Cannot delete property in strict mode",
                        )));
                    }
                    acc = Value::bool(deleted);
                }
                Instr::DeleteGlobal { name } => {
                    save_pc!();
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    let global = self.realm.global;
                    acc = if self.global_names.lexicals.contains_key(&atom) {
                        Value::FALSE
                    } else {
                        Value::bool(tri!(self.delete_named(global, atom)))
                    };
                }
                Instr::UsingScope(scope) => {
                    let record = tri!(crate::disposable::new_using_scope(self));
                    tri!(self.set_reg(base, scope, record));
                }
                Instr::AddDisposable { scope, is_async } => {
                    save_pc!();
                    let record = tri!(self.reg(base, scope));
                    tri!(crate::disposable::add_using_resource(
                        self, record, acc, is_async
                    ));
                }
                Instr::DisposeStep { scope, done } => {
                    save_pc!();
                    let record = tri!(self.reg(base, scope));
                    match tri!(crate::disposable::using_step(self, record)) {
                        Some(awaited) => acc = awaited,
                        None => jump!(done),
                    }
                }
                Instr::DisposeError(scope) => {
                    save_pc!();
                    let record = tri!(self.reg(base, scope));
                    tri!(crate::disposable::using_error(self, record, acc));
                }
                Instr::DisposeEnd(scope) => {
                    save_pc!();
                    let record = tri!(self.reg(base, scope));
                    tri!(crate::disposable::using_end(self, record));
                }
                Instr::LdaImport(cell) => {
                    save_pc!();
                    acc = tri!(self.load_import(acc, cell));
                }
                Instr::LdaScript { slot } => {
                    let scope = *tri!(self.heap.object(self.realm.script_scope).map_err(Exn::from));
                    acc = tri!(self.heap.slot_value(&scope, slot).map_err(Exn::from));
                }
                Instr::StaScript { slot } => {
                    let scope = self.realm.script_scope;
                    tri!(
                        self.heap
                            .set_slot_value(scope, slot, acc)
                            .map_err(Exn::from)
                    );
                }
                Instr::ForInStart => {
                    save_pc!();
                    acc = tri!(self.for_in_start(acc));
                }
                Instr::GetIterator { record } => {
                    save_pc!();
                    acc = tri!(self.get_iterator(acc));
                    tri!(self.set_reg(base, record, acc));
                    let next = tri!(self.iterator_next_method(acc));
                    tri!(self.set_reg(base, record + 1, next));
                }
                Instr::IteratorNext { iterator, exit } => {
                    save_pc!();
                    let next = tri!(self.reg(base, iterator + 1));
                    let iterator = tri!(self.reg(base, iterator));
                    let element = crate::builtins::next_of_plain_array(self, iterator, next);
                    if !element.is_hole() {
                        acc = element;
                        continue;
                    }
                    match tri!(self.loop_step(iterator, next)) {
                        LoopStep::Value(value) => acc = value,
                        LoopStep::Done => jump!(exit),
                        LoopStep::Entered => {
                            // What `yield` gives in the generator that goes on.
                            acc = Value::UNDEFINED;
                            load_top!();
                        }
                    }
                }
                Instr::AsyncIterator => {
                    save_pc!();
                    acc = tri!(crate::async_generator::async_iterator_of(self, acc));
                }
                Instr::AsyncIteratorResult { exit } => {
                    save_pc!();
                    match tri!(self.iterator_result(acc)) {
                        Some(value) => acc = value,
                        None => jump!(exit),
                    }
                }
                Instr::ForInNext { state, exit } => {
                    save_pc!();
                    let state = tri!(self.reg(base, state));
                    match tri!(self.for_in_next(state)) {
                        Some(key) => acc = key,
                        None => jump!(exit),
                    }
                }
                Instr::SetKeyed { obj, key } => {
                    let target = tri!(self.reg(base, obj));
                    let key = tri!(self.reg(base, key));
                    // Only overwrite an *existing* own dense data slot.
                    // Adding an index must still check inherited setters,
                    // extensibility, length writability and Proxy traps.
                    let direct = if let (Some(array), Some(number)) =
                        (target.as_object(), key.as_number())
                    {
                        if let Some(index) = crate::ops::index_of_number(number) {
                            let record = tri!(self.heap.object(array).map_err(Exn::from));
                            if matches!(record.kind, Kind::TypedArray { .. }) {
                                if let Some(value) = acc.as_number() {
                                    if crate::typed_array::plain_set(self, array, index, value) {
                                        continue;
                                    }
                                }
                            }
                            let record = tri!(self.heap.object(array).map_err(Exn::from));
                            if matches!(record.kind, Kind::Array | Kind::Ordinary)
                                && tri!(self.heap.element(record, index).map_err(Exn::from))
                                    .is_some()
                            {
                                Some((array, index))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((array, index)) = direct {
                        tri!(self.heap.set_element(array, index, acc).map_err(Exn::from));
                    } else {
                        save_pc!();
                        tri!(self.store_keyed(target, key, acc, code.is_strict_at(pc!())));
                    }
                }
                Instr::CallEval { callee, args, argc } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    let window = usize::from(args);
                    let mut argv = Vec::new();
                    tri!(
                        argv.try_reserve_exact(usize::from(argc))
                            .map_err(|_| Exn::OUT_OF_MEMORY)
                    );
                    for index in 0..argc {
                        let reg = u16::try_from(window + 1 + usize::from(index))
                            .map_err(|_| Exn(&Failure::Internal("bad register")));
                        argv.push(tri!(self.reg(base, tri!(reg))));
                    }
                    let direct = crate::builtins::is_realm_eval(self, function);
                    let source = argv.first().copied().unwrap_or(Value::UNDEFINED);
                    if !direct {
                        // Another function is called as usual, with the receiver in the window.
                        let this = tri!(self.reg(base, args));
                        acc = tri!(self.call_value(function, this, &argv));
                    } else {
                        acc = tri!(self.call_direct_eval(&code, (pc!() - 1) as u32, source));
                    }
                }
                Instr::Call { callee, args, argc }
                | Instr::CallUndefined { callee, args, argc }
                | Instr::New { callee, args, argc } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    let window = base + usize::from(args);
                    if matches!(*instr, Instr::CallUndefined { .. }) {
                        tri!(self.set_reg(base, args, Value::UNDEFINED));
                    }
                    let argc = usize::from(argc);
                    let construct = matches!(*instr, Instr::New { .. });
                    if construct && tri!(self.construct_plainly(function, window, argc)) {
                        load_top!();
                        continue;
                    }
                    // The overwhelmingly common JS-to-JS call is an ordinary
                    // closure. Keep it on the interpreter's direct frame path
                    // rather than routing every call through invoke's native,
                    // proxy and bound-function machinery. All other kinds,
                    // including constructors, preserve the generic path.
                    // Classify a real callee object only once. The previous
                    // closure-versus-native fast paths each fetched the same
                    // heap record separately on every Array.push/pop call.
                    let ordinary_kind = if construct {
                        None
                    } else {
                        function
                            .as_object()
                            .and_then(|object| self.heap.object(object).ok())
                            .map(|record| record.kind)
                    };
                    let direct = match ordinary_kind {
                        Some(Kind::Closure { code, env }) => Some((code, env)),
                        _ => None,
                    };
                    if let Some((callee_code, env)) = direct {
                        // Guard by the callee's own compiled Code. A closure's
                        // shared object shape does not imply its frame layout.
                        // Sloppy non-arrow receivers are fast only when they
                        // are already objects or nullish (global-this case);
                        // primitive boxing remains on the generic path.
                        let (class_constructor, simple) = match self.codes.get(callee_code as usize)
                        {
                            Some(compiled) => {
                                let frame_size = usize::from(compiled.frame_size);
                                let param_count = usize::from(compiled.param_count);
                                let simple = match compiled.frame_entry {
                                    FrameEntry::General => None,
                                    FrameEntry::Plain => Some((frame_size, param_count, false)),
                                    FrameEntry::Sloppy => {
                                        self.stack.get(window).copied().and_then(|receiver| {
                                            if receiver.is_nullish() {
                                                Some((frame_size, param_count, true))
                                            } else if receiver.as_object().is_some() {
                                                Some((frame_size, param_count, false))
                                            } else {
                                                None
                                            }
                                        })
                                    }
                                };
                                (compiled.is_class_constructor, simple)
                            }
                            None => (false, None),
                        };
                        if class_constructor {
                            *acc_slot = acc;
                            return Exit::Error(self.throw_error_in_realm(
                                self.code_realm(callee_code),
                                ErrorKind::Type,
                                "Class constructor cannot be invoked without 'new'",
                            ));
                        }
                        if let Some((frame_size, param_count, global_this)) = simple {
                            let layout = (frame_size as u16, param_count as u16, global_this);
                            tri!(self.enter_simple(
                                callee_code,
                                env,
                                function,
                                window,
                                argc,
                                layout
                            ));
                        } else {
                            let frame = Self::new_frame(callee_code, window, env, function, false);
                            tri!(self.push_frame(frame, argc));
                        }
                        // The new frame starts with these values, so it is not read back.
                        base = window;
                        run_code!(callee_code as usize);
                        rest = code.instrs.iter();
                    } else {
                        // Avoid generic native argument copying and dispatch for the common
                        // single-element Array.prototype.push and zero-argument pop calls.
                        // The callee has already been evaluated (including getters/Proxy
                        // traps), so matching the *actual* native function preserves
                        // monkey-patching and call-order semantics. The packed helpers
                        // prove prototype, length and dense-storage invariants; any
                        // failed guard returns to the original invocation path.
                        let packed_method = match ordinary_kind {
                            Some(Kind::Native(id, _))
                                if id == crate::builtins::Native::ArrayPush as u16 && argc == 1 =>
                            {
                                Some(true)
                            }
                            Some(Kind::Native(id, _))
                                if id == crate::builtins::Native::ArrayPop as u16 && argc == 0 =>
                            {
                                Some(false)
                            }
                            _ => None,
                        };
                        let packed_result = match packed_method {
                            Some(push) => {
                                let receiver = tri!(self.reg(base, args));
                                if push {
                                    let value = tri!(self.stack.get(window + 1).copied().ok_or(
                                        Exn(&Failure::Internal("array push argument out of range"))
                                    ));
                                    tri!(self.try_append_packed_array(receiver, &[value]))
                                } else {
                                    tri!(self.try_pop_packed_array(receiver))
                                }
                            }
                            None => None,
                        };
                        let result = match (packed_result, ordinary_kind) {
                            (Some(value), _) => Some(value),
                            (None, Some(Kind::Native(id, realm))) => {
                                tri!(self.call_plain_native(id, realm, window, argc))
                            }
                            _ => None,
                        };
                        if let Some(value) = result {
                            acc = value;
                        } else {
                            match tri!(self.invoke(function, window, argc, construct)) {
                                Some(value) => acc = value,
                                None => load_top!(),
                            }
                        }
                    }
                }
                Instr::Closure(child) => {
                    save_pc!();
                    safepoint!();
                    let child = tri!(
                        code.children
                            .get(usize::from(child))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad child")))
                    );
                    acc = tri!(self.make_closure(child, None));
                }
                Instr::AsyncGeneratorStart => {
                    save_pc!();
                    let Some(&frame) = self.frames.last() else {
                        return Exit::Error(Exn(&Failure::Internal(
                            "generator start without frame",
                        )));
                    };
                    let size = usize::from(code.frame_size);
                    acc = tri!(crate::async_generator::create(self, frame, size));
                    if frame.entry || self.frames.len() - 1 <= depth {
                        *acc_slot = acc;
                        return Exit::Return(acc);
                    }
                    self.frames.pop();
                    load_top!();
                }
                Instr::GeneratorStart => {
                    save_pc!();
                    let Some(&frame) = self.frames.last() else {
                        return Exit::Error(Exn(&Failure::Internal(
                            "generator start without frame",
                        )));
                    };
                    let size = usize::from(code.frame_size);
                    acc = tri!(self.create_generator(frame, size));
                    if frame.entry || self.frames.len() - 1 <= depth {
                        *acc_slot = acc;
                        return Exit::Return(acc);
                    }
                    self.frames.pop();
                    load_top!();
                }
                Instr::ArrayPatternStep { iterator, done } => {
                    save_pc!();
                    let finished = tri!(self.reg(base, done)) == Value::TRUE;
                    acc = Value::UNDEFINED;
                    if !finished {
                        // A step that throws leaves the iterator done, so it is not closed.
                        tri!(self.set_reg(base, done, Value::TRUE));
                        let iterator_value = tri!(self.reg(base, iterator));
                        let next = tri!(self.reg(base, iterator + 1));
                        let element =
                            crate::builtins::next_of_plain_array(self, iterator_value, next);
                        let step = if element.is_hole() {
                            tri!(self.iterator_step(iterator_value, next))
                        } else {
                            Some(element)
                        };
                        if let Some(value) = step {
                            acc = value;
                            tri!(self.set_reg(base, done, Value::FALSE));
                        }
                    }
                }
                Instr::IteratorClose { iterator } => {
                    save_pc!();
                    let iterator = tri!(self.reg(base, iterator));
                    tri!(self.iterator_close(iterator));
                }
                Instr::AsyncIteratorReturn { iterator, skip } => {
                    save_pc!();
                    let iterator = tri!(self.reg(base, iterator));
                    match tri!(self.iterator_return_method(iterator)) {
                        Some(method) => acc = tri!(self.call_value(method, iterator, &[])),
                        None => jump!(skip),
                    }
                }
                Instr::IteratorResultCheck => {
                    save_pc!();
                    if acc.as_object().is_none() {
                        tri!(Err(self.throw_error(
                            ErrorKind::Type,
                            "Iterator result is not an object",
                        )));
                    }
                }
                Instr::IteratorCloseQuietly { iterator } => {
                    save_pc!();
                    let iterator = tri!(self.reg(base, iterator));
                    tri!(self.iterator_close_quietly(iterator));
                }
                Instr::ArrayPatternRest { iterator, done } => {
                    save_pc!();
                    // Collect directly into the result array. The previous Vec followed by
                    // array_of_values held two complete copies of a potentially large rest
                    // sequence, and Vec::push could abort on allocation failure.
                    let array = tri!(crate::builtins::new_array(self));
                    let root_base = self.native_roots.len();
                    tri!(
                        self.native_roots
                            .try_reserve(1)
                            .map_err(|_| Exn::OUT_OF_MEMORY)
                    );
                    self.native_roots.push(Value::object(array));
                    let collected = (|| -> VmResult<()> {
                        if self.reg(base, done)? != Value::TRUE {
                            // Mark done first: an iterator-step error must not close it.
                            self.set_reg(base, done, Value::TRUE)?;
                            let mut iterator_value = self.reg(base, iterator)?;
                            let mut next = self.reg(base, iterator + 1)?;
                            let mut index = 0_u32;
                            while let Some(value) = self.iterator_step(iterator_value, next)? {
                                let array = self.native_roots[root_base]
                                    .as_object()
                                    .ok_or(Exn(&Failure::Internal("rest array")))?;
                                crate::builtins::store_element(self, array, index, value)?;
                                index = index.checked_add(1).ok_or(Exn::OUT_OF_MEMORY)?;
                                iterator_value = self.reg(base, iterator)?;
                                next = self.reg(base, iterator + 1)?;
                            }
                        }
                        Ok(())
                    })();
                    acc = self.native_roots[root_base];
                    self.native_roots.truncate(root_base);
                    tri!(collected);
                }
                Instr::CheckObjectCoercible => {
                    save_pc!();
                    if acc.is_nullish() {
                        tri!(Err(self.throw_error(
                            ErrorKind::Type,
                            "Cannot destructure a nullish value",
                        )));
                    }
                }
                Instr::ArrayAppend { array } => {
                    save_pc!();
                    let target = tri!(self.reg(base, array));
                    let target = tri!(
                        target
                            .as_object()
                            .ok_or(Exn(&Failure::Internal("spread target")))
                    );
                    let length =
                        Heap::element_len(tri!(self.heap.object(target).map_err(Exn::from)));
                    tri!(crate::builtins::store_element(self, target, length, acc));
                }
                Instr::ArraySpread { array } => {
                    save_pc!();
                    let target = tri!(self.reg(base, array));
                    tri!(self.spread_into(target, acc));
                }
                Instr::CallArray {
                    callee,
                    this,
                    array,
                } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    let this_value = tri!(self.reg(base, this));
                    let array_value = tri!(self.reg(base, array));
                    let (window, argc) =
                        tri!(self.push_array_window(array_value, Some(this_value)));
                    match tri!(self.invoke(function, window, argc, false)) {
                        Some(value) => {
                            self.stack.truncate(window);
                            acc = value;
                        }
                        None => load_top!(),
                    }
                }
                Instr::ImportCall {
                    specifier,
                    options,
                    phase,
                } => {
                    save_pc!();
                    safepoint!();
                    let specifier = tri!(self.reg(base, specifier));
                    let options = tri!(self.reg(base, options));
                    let referrer = acc.as_number().map(|index| index as u32);
                    acc = tri!(crate::builtins::import_call(
                        self, specifier, options, referrer, phase
                    ));
                }
                Instr::CallEvalArray {
                    callee,
                    this,
                    array,
                } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    let this_value = tri!(self.reg(base, this));
                    let array_value = tri!(self.reg(base, array));
                    let (window, argc) =
                        tri!(self.push_array_window(array_value, Some(this_value)));
                    let direct = crate::builtins::is_realm_eval(self, function);
                    if direct {
                        let source = if argc > 0 {
                            self.stack
                                .get(window + 1)
                                .copied()
                                .unwrap_or(Value::UNDEFINED)
                        } else {
                            Value::UNDEFINED
                        };
                        self.stack.truncate(window);
                        acc = tri!(self.call_direct_eval(&code, (pc!() - 1) as u32, source));
                    } else {
                        match tri!(self.invoke(function, window, argc, false)) {
                            Some(value) => {
                                self.stack.truncate(window);
                                acc = value;
                            }
                            None => load_top!(),
                        }
                    }
                }
                Instr::SuperNew { callee, args, argc } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let parent = tri!(self.reg(base, callee));
                    let new_target = tri!(self.reg(base, args));
                    let first = base + usize::from(args) + 1;
                    acc = tri!(self.construct_parent(parent, first, usize::from(argc), new_target));
                }
                Instr::SuperNewArray {
                    callee,
                    new_target,
                    array,
                } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let parent = tri!(self.reg(base, callee));
                    let new_target = tri!(self.reg(base, new_target));
                    let array_value = tri!(self.reg(base, array));
                    let (first, argc) = tri!(self.push_array_window(array_value, None));
                    acc = tri!(self.construct_parent(parent, first, argc, new_target));
                    self.stack.truncate(first);
                }
                Instr::GetSuper { home, key, this } => {
                    save_pc!();
                    let home_value = tri!(self.reg(base, home));
                    let key_value = tri!(self.reg(base, key));
                    let this_value = tri!(self.reg(base, this));
                    acc = tri!(self.super_get(home_value, key_value, this_value));
                }
                Instr::SuperBase { home, proto } => {
                    save_pc!();
                    let home_value = tri!(self.reg(base, home));
                    let value = tri!(self.super_base(home_value));
                    tri!(self.set_reg(base, proto, value));
                }
                Instr::SetSuper { proto, key, this } => {
                    save_pc!();
                    let proto_value = tri!(self.reg(base, proto));
                    let key_value = tri!(self.reg(base, key));
                    let this_value = tri!(self.reg(base, this));
                    let strict = code.is_strict_at(pc!());
                    tri!(self.super_set(proto_value, key_value, acc, this_value, strict));
                }
                Instr::ThrowCallAssignment => {
                    save_pc!();
                    tri!(Err(self.throw_error(
                        ErrorKind::Reference,
                        "Invalid left-hand side in assignment"
                    )));
                }
                Instr::ThrowSuperReference => {
                    save_pc!();
                    tri!(Err(self.throw_error(
                        ErrorKind::Reference,
                        "Unsupported reference to 'super'"
                    )));
                }
                Instr::SetHome { func, home } => {
                    save_pc!();
                    let function = tri!(self.reg(base, func));
                    let home_value = tri!(self.reg(base, home));
                    if let Some(object) = function.as_object() {
                        tri!(
                            self.heap
                                .add_property_with(
                                    object,
                                    crate::heap::names::HOME_OBJECT,
                                    home_value,
                                    crate::heap::ATTR_WRITABLE,
                                )
                                .map_err(Exn::from)
                        );
                    }
                }
                Instr::SetupDerived {
                    constructor,
                    prototype,
                    parent,
                } => {
                    save_pc!();
                    let constructor_value = tri!(self.reg(base, constructor));
                    let prototype_value = tri!(self.reg(base, prototype));
                    let parent_value = tri!(self.reg(base, parent));
                    tri!(self.setup_derived(constructor_value, prototype_value, parent_value));
                }
                Instr::ThrowIfInitialized => {
                    if !acc.is_hole() {
                        tri!(Err(self.throw_error(
                            ErrorKind::Reference,
                            "Super constructor may only be called once",
                        )));
                    }
                }
                Instr::CheckDerivedReturn { value } => {
                    let result = tri!(self.reg(base, value));
                    if result.as_object().is_some() {
                        acc = result;
                    } else if !result.is_undefined() {
                        // [[Construct]] checks the result after leaving the callee, so the error
                        // is the caller's (ECMA-262 10.2.2 steps 10-12).
                        let realm = self.caller_frame_realm();
                        tri!(Err(self.throw_error_in_realm(
                            realm,
                            ErrorKind::Type,
                            "Derived constructors may only return object or undefined",
                        )));
                    } else if acc.is_hole() {
                        let realm = self.caller_frame_realm();
                        tri!(Err(self.throw_error_in_realm(
                            realm,
                            ErrorKind::Reference,
                            "Must call super constructor in derived class before accessing 'this' or returning from derived constructor",
                        )));
                    }
                }
                Instr::NewArray { callee, array } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    let array_value = tri!(self.reg(base, array));
                    let (window, argc) =
                        tri!(self.push_array_window(array_value, Some(Value::UNDEFINED)));
                    match tri!(self.invoke(function, window, argc, true)) {
                        Some(value) => {
                            self.stack.truncate(window);
                            acc = value;
                        }
                        None => load_top!(),
                    }
                }
                Instr::ToStringValue => {
                    save_pc!();
                    if !acc.is_number() {
                        acc = tri!(self.coerce_string_value(acc));
                    }
                }
                Instr::JoinTemplate { parts, count } => {
                    save_pc!();
                    let start = base + usize::from(parts);
                    acc = tri!(self.join_template(start, start + usize::from(count)));
                }
                Instr::SetLiteralPrototype { obj } => {
                    save_pc!();
                    if acc.as_object().is_some() || acc.is_null() {
                        let target = tri!(self.reg(base, obj));
                        let target = tri!(
                            target
                                .as_object()
                                .ok_or(Exn(&Failure::Internal("literal prototype")))
                        );
                        tri!(crate::proxy::set_prototype_of_object(self, target, acc));
                    }
                }
                Instr::SetFunctionName { key, prefix } => {
                    save_pc!();
                    let key_value = tri!(self.reg(base, key));
                    tri!(self.set_function_name(acc, key_value, prefix));
                }
                Instr::SuperConstructor => {
                    // The prototype is a plain field of the active constructor: reading it runs
                    // no script.
                    acc = match acc.as_object() {
                        Some(object) => tri!(self.heap.object(object).map_err(Exn::from)).proto(),
                        None => Value::NULL,
                    };
                }
                Instr::ToPropertyKey => {
                    save_pc!();
                    acc = tri!(self.coerce_property_key(acc));
                }
                Instr::DefineAccessor { .. }
                | Instr::DefineMethod { .. }
                | Instr::DefineNamedMethod { .. }
                | Instr::DefineField { .. } => {
                    save_pc!();
                    tri!(self.define_member(*instr, &code, base, acc));
                }
                Instr::DefineNamed { obj, name, ic } => {
                    save_pc!();
                    let site = cache_site!(ic);
                    let target = tri!(self.reg(base, obj));
                    let atom = code.names.get(usize::from(name)).copied();
                    let atom = tri!(atom.ok_or(Exn(&Failure::Internal("bad name"))));
                    tri!(self.define_literal(target, atom, acc, site));
                }
                Instr::AsyncStart => {
                    save_pc!();
                    let Some(&frame) = self.frames.last() else {
                        return Exit::Error(Exn(&Failure::Internal("async start without frame")));
                    };
                    let size = usize::from(code.frame_size);
                    acc = tri!(self.start_async(frame, size));
                    if frame.entry || self.frames.len() - 1 <= depth {
                        *acc_slot = acc;
                        return Exit::Return(acc);
                    }
                    self.frames.pop();
                    load_top!();
                }
                Instr::Await => {
                    save_pc!();
                    let Some(&frame) = self.frames.last() else {
                        return Exit::Error(Exn(&Failure::Internal("await without frame")));
                    };
                    let size = usize::from(code.frame_size);
                    tri!(self.await_value(frame, size, acc));
                    *acc_slot = acc;
                    return Exit::Return(acc);
                }
                Instr::Yield | Instr::YieldRaw => {
                    save_pc!();
                    *acc_slot = acc;
                    match self.yield_value(depth, acc, matches!(*instr, Instr::YieldRaw)) {
                        // The caller runs in this loop, and its step gives the value.
                        Exit::Switch => {
                            load_top!();
                        }
                        exit => return exit,
                    }
                }
                Instr::Return => {
                    let Some(frame) = self.frames.last() else {
                        return Exit::Error(Exn(&Failure::Internal("return without frame")));
                    };
                    // The returned frame is still a root until it is popped.
                    // Save only the constructor fallback value across the pop,
                    // avoiding a full Frame copy on ordinary JS returns.
                    let entry = frame.entry;
                    let construct = frame.construct;
                    let setter = frame.setter;
                    let first = frame.base as usize + 1;
                    if entry || self.frames.len() - 1 <= depth {
                        *acc_slot = acc;
                        return Exit::Return(acc);
                    }
                    self.frames.pop();
                    // The first argument is still in a register of the caller, which would keep
                    // it alive, such as a large tree while the script builds the next one.
                    if let Some(argument) = self.stack.get_mut(first) {
                        *argument = Value::UNDEFINED;
                    }
                    if !construct.is_undefined() && (setter || acc.as_object().is_none()) {
                        acc = construct;
                    }
                    load_top!();
                }
                Instr::Throw => {
                    let error = self.throw_value(acc);
                    tri!(Err(error));
                }
                Instr::PushEnv(size) => {
                    save_pc!();
                    safepoint!();
                    let parent = self.current_env();
                    let env = tri!(self.heap.alloc_env(parent, size).map_err(Exn::from));
                    self.set_current_env(env.0);
                }
                Instr::PopEnv => {
                    let env = self.current_env();
                    if env != NO_OBJECT {
                        let parent = tri!(self.heap.env_parent(ObjRef(env)).map_err(Exn::from));
                        self.set_current_env(parent);
                    }
                }
                Instr::CloneEnv => {
                    let env = self.current_env();
                    if env != NO_OBJECT {
                        let copy = tri!(self.heap.clone_env(ObjRef(env)).map_err(Exn::from));
                        self.set_current_env(copy.0);
                    }
                }
                Instr::GetEnv(reg) => {
                    let env = self.current_env();
                    let value = if env == NO_OBJECT {
                        Value::NULL
                    } else {
                        Value::object(ObjRef(env))
                    };
                    tri!(self.set_reg(base, reg, value));
                }
                Instr::LdaCallee => {
                    acc = self
                        .frames
                        .last()
                        .map_or(Value::UNDEFINED, |frame| frame.callee);
                }
                Instr::CopyDataProperties { target } => {
                    save_pc!();
                    let object = tri!(self.reg(base, target));
                    let record = tri!(
                        object
                            .as_object()
                            .ok_or(Exn(&Failure::Internal("object literal")))
                    );
                    tri!(crate::builtins::copy_data_properties(
                        self,
                        record,
                        acc,
                        &[],
                        false
                    ));
                }
                Instr::ObjectRest { source, excluded } => {
                    save_pc!();
                    let source_value = tri!(self.reg(base, source));
                    let excluded_array = tri!(self.reg(base, excluded));
                    let mut keys = Vec::new();
                    if let Some(array) = excluded_array.as_object() {
                        let record = *tri!(self.heap.object(array).map_err(Exn::from));
                        for index in 0..Heap::element_len(&record) {
                            let element =
                                tri!(self.heap.element(&record, index).map_err(Exn::from))
                                    .unwrap_or(Value::UNDEFINED);
                            let key = tri!(self.property_key(element, true));
                            if keys.len() == keys.capacity() {
                                tri!(keys.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY));
                            }
                            keys.push(key);
                        }
                    }
                    let proto = self.realm.object_proto;
                    let rest = tri!(
                        self.heap
                            .alloc_object(Value::object(proto), Kind::Ordinary)
                            .map_err(Exn::from)
                    );
                    // Exclusion membership is all that matters; sorting happens
                    // after every observable ToPropertyKey conversion, so it
                    // cannot reorder user callbacks. No new scratch allocation.
                    let excluded_sorted = keys.len() > 8;
                    if excluded_sorted {
                        keys.sort_unstable_by_key(|&key| crate::builtins::key_sort_key(key));
                        keys.dedup();
                    }
                    tri!(crate::builtins::copy_data_properties(
                        self,
                        rest,
                        source_value,
                        &keys,
                        excluded_sorted
                    ));
                    acc = Value::object(rest);
                }
                Instr::NewPrivateName => {
                    save_pc!();
                    let atom = tri!(self.heap.new_private_name().map_err(Exn::from));
                    acc = Value::symbol(atom.0);
                }
                Instr::GetPrivate { obj, key } => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    let key_value = tri!(self.reg(base, key));
                    acc = tri!(self.get_private(target, key_value));
                }
                Instr::SetPrivate { obj, key } => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    let key_value = tri!(self.reg(base, key));
                    tri!(self.set_private(target, key_value, acc));
                }
                Instr::DefinePrivate { obj, key } => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    let key_value = tri!(self.reg(base, key));
                    tri!(self.define_private(target, key_value, acc));
                }
                Instr::DefinePrivateMethod { obj, key } => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    let key_value = tri!(self.reg(base, key));
                    tri!(self.define_private_method(target, key_value, acc));
                }
                Instr::DefinePrivateAccessor { obj, key, setter } => {
                    save_pc!();
                    let target = tri!(self.reg(base, obj));
                    let key_value = tri!(self.reg(base, key));
                    tri!(self.define_private_accessor(target, key_value, acc, setter));
                }
                Instr::PrivateIn { key } => {
                    save_pc!();
                    let key_value = tri!(self.reg(base, key));
                    let present = tri!(self.private_in(acc, key_value));
                    acc = Value::bool(present);
                }
                Instr::RunInitializer { this } => {
                    save_pc!();
                    let receiver = tri!(self.reg(base, this));
                    if acc != Value::UNDEFINED {
                        let initializer = acc;
                        tri!(self.call_value(initializer, receiver, &[]));
                    }
                    acc = Value::UNDEFINED;
                }
                Instr::ToObject => {
                    save_pc!();
                    acc = tri!(crate::builtins::to_object_value(self, acc));
                }
                Instr::CreateVarObject => {
                    save_pc!();
                    safepoint!();
                    let object = tri!(
                        self.heap
                            .alloc_object(Value::NULL, Kind::Ordinary)
                            .map_err(Exn::from)
                    );
                    acc = Value::object(object);
                }
                Instr::DeclareEvalVar { object, name } => {
                    save_pc!();
                    let target = tri!(self.reg(base, object));
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    tri!(self.declare_eval_var(target, atom));
                }
                Instr::WithHas { object, name } => {
                    save_pc!();
                    let target = tri!(self.reg(base, object));
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    let visible = tri!(self.with_binding_visible(target, atom));
                    acc = Value::bool(visible);
                }
                Instr::WithGet { object, name } => {
                    save_pc!();
                    let target = tri!(self.reg(base, object));
                    let atom = tri!(
                        code.names
                            .get(usize::from(name))
                            .copied()
                            .ok_or(Exn(&Failure::Internal("bad name")))
                    );
                    let record = tri!(
                        target
                            .as_object()
                            .ok_or(Exn(&Failure::Internal("with object")))
                    );
                    if tri!(self.has_in_chain(record, Key::Atom(atom))) {
                        acc = tri!(self.get_by_key(target, Key::Atom(atom)));
                    } else if code.is_strict_at(pc!()) {
                        let message = format!("{} is not defined", self.atom_text(atom));
                        tri!(Err(self.throw_error(ErrorKind::Reference, &message)));
                    } else {
                        acc = Value::UNDEFINED;
                    }
                }
                Instr::TailCall { callee, args, argc }
                | Instr::TailCallUndefined { callee, args, argc } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    if matches!(*instr, Instr::TailCallUndefined { .. }) {
                        tri!(self.set_reg(base, args, Value::UNDEFINED));
                    }
                    let window = base + usize::from(args);
                    let argc = usize::from(argc);
                    if tri!(self.tail_call_closure(function, base, window, argc)) {
                        load_top!();
                    } else {
                        match tri!(self.invoke(function, window, argc, false)) {
                            Some(value) => acc = value,
                            None => load_top!(),
                        }
                    }
                }
                Instr::TailCallEval { callee, args, argc } => {
                    save_pc!();
                    tri!(self.tick());
                    safepoint!();
                    let function = tri!(self.reg(base, callee));
                    let window = base + usize::from(args);
                    let argc = usize::from(argc);
                    let direct = crate::builtins::is_realm_eval(self, function);
                    if direct {
                        acc = tri!(self.tail_direct_eval(&code, (pc!() - 1) as u32, window, argc));
                    } else if tri!(self.tail_call_closure(function, base, window, argc)) {
                        load_top!();
                    } else {
                        match tri!(self.invoke(function, window, argc, false)) {
                            Some(value) => acc = value,
                            None => load_top!(),
                        }
                    }
                }
                Instr::LdaIntrinsic(index) => {
                    save_pc!();
                    acc = tri!(crate::decorators::intrinsic(self, index));
                }
                Instr::DelegateStart { state, is_async } => {
                    save_pc!();
                    let iterable = acc;
                    let (iterator, next) = tri!(crate::async_generator::delegate_start(
                        self, iterable, is_async
                    ));
                    tri!(self.set_reg(base, state, iterator));
                    tri!(self.set_reg(base, state + 1, next));
                    tri!(self.set_reg(base, state + 2, Value::number(0.0)));
                    tri!(self.set_reg(base, state + 3, Value::UNDEFINED));
                }
                Instr::DelegateCall { state } => {
                    save_pc!();
                    let iterator = tri!(self.reg(base, state));
                    let next = tri!(self.reg(base, state + 1));
                    let kind = tri!(self.reg(base, state + 2)).as_number().unwrap_or(0.0);
                    let value = tri!(self.reg(base, state + 3));
                    let (result, kind) = tri!(crate::async_generator::delegate_call(
                        self, iterator, next, kind, value
                    ));
                    tri!(self.set_reg(base, state + 2, Value::number(kind)));
                    acc = result;
                }
                Instr::DelegateCheck { state, done, raw } => {
                    save_pc!();
                    let kind = tri!(self.reg(base, state + 2)).as_number().unwrap_or(0.0);
                    let (finished, value, kind) =
                        tri!(crate::async_generator::delegate_check(self, acc, kind, raw));
                    tri!(self.set_reg(base, state + 2, Value::number(kind)));
                    tri!(self.set_reg(base, state + 3, value));
                    if finished {
                        jump!(done);
                    }
                }
                Instr::MapArgument {
                    arguments,
                    index,
                    slot,
                } => {
                    let env = self.current_env();
                    let value = tri!(self.reg(base, arguments));
                    if let Some(object) = value.as_object() {
                        tri!(
                            self.heap
                                .map_argument(object, env, u32::from(index), slot)
                                .map_err(Exn::from)
                        );
                    }
                }
            }
        }
    }

    /// Copies a private argument-array window directly onto the VM stack. This removes
    /// the intermediate Vec and second copy from spread calls and constructors.
    /// Holes are passed as undefined, as in the prior array_values path.
    /// Calls a getter for the running instruction. A script's getter only gets its frame here, and
    /// the result is [`Exn::ENTERED`].
    pub(crate) fn invoke_getter(&mut self, getter: Value, this: Value) -> VmResult<Value> {
        self.invoke_accessor(getter, this, None)
    }

    /// Calls a setter for the running instruction, whose frame is made as in
    /// [`Vm::invoke_getter`].
    fn invoke_setter(&mut self, setter: Value, this: Value, value: Value) -> VmResult<()> {
        if value.is_undefined() {
            // A frame cannot say that this is the result.
            return self.call_value(setter, this, &[value]).map(|_| ());
        }
        let result = self.invoke_accessor(setter, this, Some(value));
        if let (Err(Exn::ENTERED), Some(frame)) = (&result, self.frames.last_mut()) {
            frame.construct = value;
            frame.setter = true;
        }
        result.map(|_| ())
    }

    fn invoke_accessor(
        &mut self,
        function: Value,
        this: Value,
        argument: Option<Value>,
    ) -> VmResult<Value> {
        // Nothing above the registers of the frames is in use.
        let window = self.live_stack_end();
        self.stack.truncate(window);
        self.reserve_stack_additional(window + 2 - self.stack.len())?;
        self.stack.resize(window, Value::UNDEFINED);
        self.stack.push(this);
        self.stack.extend(argument);
        self.tick()?;
        match self.invoke(function, window, usize::from(argument.is_some()), false)? {
            Some(value) => Ok(value),
            None => Err(Exn::ENTERED),
        }
    }

    /// The value of a property that [`GETTER_IC`] in `site` says is an accessor, as
    /// [`Vm::invoke_getter`] gives it, or `None` if it is not that any more.
    pub(crate) fn get_through_getter(
        &mut self,
        target: Value,
        site: &Cell<Ic>,
    ) -> VmResult<Option<Value>> {
        let Some(accessor) = self.cached_accessor(target, site.get())? else {
            return Ok(None);
        };
        match self.accessor_functions(accessor)?.0 {
            Some(getter) => self.invoke_getter(getter, target).map(Some),
            None => Ok(Some(Value::UNDEFINED)),
        }
    }

    /// Stores to a property that [`SETTER_IC`] in `site` says is an accessor. The result is
    /// `false` if it is not that any more or has no setter.
    pub(crate) fn set_through_setter(
        &mut self,
        target: Value,
        value: Value,
        site: &Cell<Ic>,
    ) -> VmResult<bool> {
        let Some(accessor) = self.cached_accessor(target, site.get())? else {
            return Ok(false);
        };
        match self.accessor_functions(accessor)?.1 {
            Some(setter) => self.invoke_setter(setter, target, value).map(|()| true),
            None => Ok(false),
        }
    }

    /// The accessor that `entry` tells of, if `target` still has it.
    fn cached_accessor(&self, target: Value, entry: Ic) -> VmResult<Option<Value>> {
        let Some(object) = target.as_object() else {
            return Ok(None);
        };
        let record = self.heap.object(object)?;
        // Objects of other kinds have properties that their shape does not show.
        if entry.shape != record.shape || !matches!(record.kind, Kind::Ordinary) {
            return Ok(None);
        }
        if entry.holder_shape == record.shape {
            return Ok(Some(self.heap.slot_value(record, entry.slot)?));
        }
        let Some(proto) = record.proto().as_object() else {
            return Ok(None);
        };
        let proto = self.heap.object(proto)?;
        if proto.shape != entry.holder_shape {
            return Ok(None);
        }
        Ok(Some(self.heap.slot_value(proto, entry.slot)?))
    }

    /// Puts `this` and the elements of `array` above the registers of the running frame, as the
    /// arguments of a call.
    fn push_array_window(&mut self, array: Value, this: Option<Value>) -> VmResult<(usize, usize)> {
        // What functions that have returned left there is of no use. A window above it would
        // make the stack longer with each call.
        self.stack.truncate(self.live_stack_end());
        let object = array
            .as_object()
            .ok_or(Exn(&Failure::Internal("argument array")))?;
        let record = *self.heap.object(object)?;
        let argc = Heap::element_len(&record) as usize;
        let additional = argc
            .checked_add(usize::from(this.is_some()))
            .ok_or(Exn::OUT_OF_MEMORY)?;
        let window = self.stack.len();
        let required = window.checked_add(additional).ok_or(Exn::OUT_OF_MEMORY)?;
        if required > self.limits.max_stack_values {
            return Err(self.throw_error(ErrorKind::Range, "Maximum stack size exceeded"));
        }
        self.reserve_stack_additional(additional)?;
        if let Some(value) = this {
            self.stack.push(value);
        }
        for index in 0..argc as u32 {
            let value = match self.heap.element(&record, index) {
                Ok(Some(value)) => value,
                Ok(None) => Value::UNDEFINED,
                Err(fault) => {
                    self.stack.truncate(window);
                    return Err(fault.into());
                }
            };
            self.stack.push(value);
        }
        Ok((window, argc))
    }

    /// A bytecode call of a wrapped function (ShadowRealm), which never has [[Construct]].
    #[cold]
    #[inline(never)]
    fn invoke_wrapped(
        &mut self,
        object: ObjRef,
        window: usize,
        argc: usize,
    ) -> VmResult<Option<Value>> {
        let this = self.stack.get(window).copied().unwrap_or(Value::UNDEFINED);
        let mut args = Vec::new();
        args.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
        args.extend_from_slice(
            self.stack
                .get(window + 1..window + 1 + argc)
                .ok_or(Exn(&Failure::Internal("argument window out of range")))?,
        );
        self.gc_inhibit += 1;
        let result = self.call_wrapped(object, this, &args);
        self.gc_inhibit -= 1;
        result.map(Some)
    }

    /// What a call from the window `window` calls in the end. `call`, `apply` and `Reflect.apply`,
    /// and functions made by `bind`, only change the receiver and the arguments, so this puts the
    /// new ones in the window, and gives the function to call with them and their number. The
    /// call then needs no native stack, however deep such calls nest.
    ///
    /// Registers are given out in the order of their use, so the window can grow over the later
    /// ones. A call that will fail stays as it is, and the built-in throws its error.
    #[inline(never)]
    fn forwarded(
        &mut self,
        mut function: Value,
        window: usize,
        mut argc: usize,
    ) -> VmResult<(Value, usize)> {
        use crate::builtins::Native;
        while let Some(object) = function.as_object() {
            let at = |vm: &Self, index: usize| {
                if index > argc {
                    return Value::UNDEFINED;
                }
                vm.stack
                    .get(window + index)
                    .copied()
                    .unwrap_or(Value::UNDEFINED)
            };
            let (target, receiver, list) = match self.heap.object(object)?.kind {
                Kind::Native(id, realm) if realm == self.realm_id => {
                    let target = at(self, 0);
                    if id == Native::FunctionCall as u16 && self.is_callable(target) {
                        if argc == 0 {
                            self.stack[window] = Value::UNDEFINED;
                        } else {
                            self.stack
                                .copy_within(window + 1..window + 1 + argc, window);
                            argc -= 1;
                        }
                        self.charge_native_work(1)?;
                        function = target;
                        continue;
                    }
                    if id == Native::FunctionApply as u16 {
                        (target, at(self, 1), at(self, 2))
                    } else if id == Native::ReflectApply as u16 && !at(self, 3).is_nullish() {
                        (at(self, 1), at(self, 2), at(self, 3))
                    } else {
                        break;
                    }
                }
                Kind::Bound { data } => {
                    let (target, receiver, bound) = self.bound_parts(data)?;
                    let of_bound = target
                        .as_object()
                        .and_then(|target| self.heap.object(target).ok())
                        .is_some_and(|target| matches!(target.kind, Kind::Bound { .. }));
                    if of_bound {
                        // A chain is put together at once.
                        break;
                    }
                    let start = window + 1;
                    self.widen_window(window, bound.len() + argc)?;
                    self.stack
                        .copy_within(start..start + argc, start + bound.len());
                    self.stack[start..start + bound.len()].copy_from_slice(&bound);
                    self.stack[window] = receiver;
                    argc += bound.len();
                    self.charge_native_work(bound.len() as u64)?;
                    function = target;
                    continue;
                }
                _ => break,
            };
            if !self.is_callable(target) || !(list.is_nullish() || list.as_object().is_some()) {
                break;
            }
            let values = if list.is_nullish() {
                Vec::new()
            } else {
                // Reading the list may run script, and nothing holds the values here.
                self.gc_inhibit += 1;
                let values = crate::builtins::argument_list(self, list);
                self.gc_inhibit -= 1;
                values?
            };
            self.widen_window(window, values.len())?;
            self.stack[window] = receiver;
            self.stack[window + 1..window + 1 + values.len()].copy_from_slice(&values);
            argc = values.len();
            function = target;
        }
        Ok((function, argc))
    }

    /// Makes room for `argc` arguments in the window.
    fn widen_window(&mut self, window: usize, argc: usize) -> VmResult<()> {
        let end = argc.saturating_add(window + 1);
        if end > self.limits.max_stack_values {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        if end > self.stack.len() {
            self.reserve_stack_additional(end - self.stack.len())?;
            self.stack.resize(end, Value::UNDEFINED);
        }
        Ok(())
    }

    /// Calls a built-in of the current realm with few arguments, or returns `None` for
    /// [`Self::invoke`] to make the call: in any other case, and when the memory ran out before
    /// the built-in had an effect.
    #[inline(never)]
    fn call_plain_native(
        &mut self,
        id: u16,
        realm: u16,
        window: usize,
        argc: usize,
    ) -> VmResult<Option<Value>> {
        const MOST: usize = 4;
        if argc > MOST || realm != self.realm_id || crate::builtins::forwards_call(id) {
            return Ok(None);
        }
        // As many arguments as there can be, which takes no loop. Those past `argc` are not used.
        let cells = self.stack.get(window..).unwrap_or_default();
        let at = |index: usize| cells.get(index).copied().unwrap_or(Value::UNDEFINED);
        let this = at(0);
        let args: [Value; MOST] = [at(1), at(2), at(3), at(4)];
        let args = args.get(..argc).unwrap_or_default();
        let entries = self.script_entries;
        self.gc_inhibit += 1;
        let result = crate::builtins::call_native(self, id, realm, this, args, Value::UNDEFINED);
        self.gc_inhibit -= 1;
        match result {
            Ok(value) => Ok(Some(value)),
            Err(Exn::OUT_OF_MEMORY)
                if self.script_entries == entries
                    && crate::builtins::is_repeatable(self, id, this, args) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn invoke(
        &mut self,
        mut function: Value,
        window: usize,
        mut argc: usize,
        construct: bool,
    ) -> VmResult<Option<Value>> {
        let Some(mut object) = function.as_object() else {
            return Err(self.throw_error(ErrorKind::Type, "value is not a function"));
        };
        let mut kind = self.heap.object(object)?.kind;
        let forwards = match kind {
            Kind::Native(id, _) => crate::builtins::forwards_call(id),
            Kind::Bound { .. } => true,
            _ => false,
        };
        if forwards && !construct {
            (function, argc) = self.forwarded(function, window, argc)?;
            object = function
                .as_object()
                .ok_or(Exn(&Failure::Internal("forwarded call")))?;
            kind = self.heap.object(object)?.kind;
        }
        match kind {
            Kind::Proxy { .. } => {
                let this = self.stack.get(window).copied().unwrap_or(Value::UNDEFINED);
                let mut args = Vec::new();
                args.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
                for index in 0..argc {
                    args.push(
                        self.stack
                            .get(window + 1 + index)
                            .copied()
                            .unwrap_or(Value::UNDEFINED),
                    );
                }
                if construct {
                    crate::proxy::construct(self, object, &args, function).map(Some)
                } else {
                    crate::proxy::call(self, object, this, &args).map(Some)
                }
            }
            Kind::Bound { data } => {
                if construct {
                    // `new` on a bound function makes its target the new.target.
                    let (target, _, mut args) = self.bound_parts(data)?;
                    args.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
                    for index in 0..argc {
                        args.push(
                            self.stack
                                .get(window + 1 + index)
                                .copied()
                                .unwrap_or(Value::UNDEFINED),
                        );
                    }
                    return self.construct_with_target(target, &args, target).map(Some);
                }
                let (target, bound_this, mut args) = self.bound_parts(data)?;
                args.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
                for index in 0..argc {
                    args.push(
                        self.stack
                            .get(window + 1 + index)
                            .copied()
                            .unwrap_or(Value::UNDEFINED),
                    );
                }
                self.call_value(target, bound_this, &args).map(Some)
            }
            Kind::Closure { code, env } => {
                if !construct
                    && self
                        .codes
                        .get(code as usize)
                        .is_some_and(|code| code.is_class_constructor)
                {
                    return Err(self.throw_error(
                        ErrorKind::Type,
                        "Class constructor cannot be invoked without 'new'",
                    ));
                }
                let mut new_object = Value::UNDEFINED;
                if construct {
                    let is_arrow = self.codes.get(code as usize).is_some_and(|code| {
                        code.is_arrow || code.is_generator || code.is_async || code.is_method
                    });
                    if is_arrow {
                        return Err(self.throw_error(ErrorKind::Type, "value is not a constructor"));
                    }
                    // A derived constructor's `this` is bound by `super(...)`, so none is made here.
                    let derived = self
                        .codes
                        .get(code as usize)
                        .is_some_and(|code| code.is_derived);
                    if !derived {
                        new_object = self.construct_receiver(function)?;
                        if let Some(cell) = self.stack.get_mut(window) {
                            *cell = new_object;
                        }
                    }
                }
                let mut frame = Self::new_frame(code, window, env, function, false);
                frame.construct = new_object;
                if construct {
                    frame.new_target = function;
                }
                self.push_frame(frame, argc)?;
                Ok(None)
            }
            Kind::Native(id, realm) => {
                let mut args = [Value::UNDEFINED; 8];
                let mut spill = Vec::new();
                let slice: &[Value] = if argc <= args.len() {
                    for (index, slot) in args.iter_mut().take(argc).enumerate() {
                        *slot = self
                            .stack
                            .get(window + 1 + index)
                            .copied()
                            .unwrap_or(Value::UNDEFINED);
                    }
                    &args[..argc]
                } else {
                    spill.try_reserve(argc).map_err(|_| Exn::OUT_OF_MEMORY)?;
                    spill.extend_from_slice(
                        self.stack
                            .get(window + 1..window + 1 + argc)
                            .ok_or(Exn(&Failure::Internal("argument window out of range")))?,
                    );
                    &spill
                };
                let this = self.stack.get(window).copied().unwrap_or(Value::UNDEFINED);
                self.gc_inhibit += 1;
                let new_target = if construct {
                    function
                } else {
                    Value::UNDEFINED
                };
                let entries = self.script_entries;
                let result = crate::builtins::call_native(self, id, realm, this, slice, new_target);
                self.gc_inhibit -= 1;
                if matches!(result, Err(Exn::OUT_OF_MEMORY))
                    && crate::builtins::is_repeatable(self, id, this, slice)
                {
                    self.clear_dead_registers(window + 1 + argc);
                    if let Some(unused) = self.stack.get_mut(window).filter(|_| construct) {
                        *unused = Value::UNDEFINED;
                    }
                    return self.repeat([function], entries, |vm, [function]| {
                        vm.invoke(function, window, argc, construct)
                    });
                }
                result.map(Some)
            }
            Kind::Wrapped { .. } if !construct => self.invoke_wrapped(object, window, argc),
            _ => Err(self.throw_error(
                ErrorKind::Type,
                if construct {
                    "value is not a constructor"
                } else {
                    "value is not a function"
                },
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_proxy_and_bound_classification_avoids_native_recursion() {
        let mut heap = Heap::new(16 * 1024 * 1024);
        let realm = crate::builtins::create_realm(&mut heap, 0).expect("realm");
        let limits = VmLimits {
            max_stack_values: 128,
            max_frames: 4,
            max_native_depth: 4,
            native_stack_bytes: 1024 * 1024,
            tick_budget: 1_000,
            source_bytes: 1_024,
        };
        let mut vm = Vm::new(heap, realm, limits);
        let object_name = vm.heap.intern_str("Object").expect("name");
        let mut function = vm
            .get_named_uncached(Value::object(vm.realm.global), object_name)
            .expect("Object constructor");
        for _ in 0..2_048 {
            let target = function.as_object().expect("function object");
            let proxy = vm
                .heap
                .alloc_object(
                    Value::NULL,
                    Kind::Proxy {
                        target: target.0,
                        handler: vm.realm.object_proto.0,
                    },
                )
                .expect("proxy");
            function = Value::object(proxy);
        }
        assert!(vm.is_callable(function));
        assert!(vm.is_constructor(function));
        for _ in 0..512 {
            let data = crate::builtins::new_array(&mut vm).expect("bound data");
            crate::builtins::store_element(&mut vm, data, 0, function).expect("target");
            crate::builtins::store_element(&mut vm, data, 1, Value::UNDEFINED).expect("bound this");
            let bound = vm
                .heap
                .alloc_object(Value::NULL, Kind::Bound { data: data.0 })
                .expect("bound function");
            function = Value::object(bound);
        }
        assert!(vm.is_callable(function));
        assert!(vm.is_constructor(function));
    }

    #[test]
    fn rejected_script_entry_restores_stack() {
        let mut heap = Heap::new(1024 * 1024);
        let realm = crate::builtins::create_realm(&mut heap, 0).expect("realm");
        let limits = VmLimits {
            max_stack_values: 128,
            max_frames: 1,
            max_native_depth: 1,
            native_stack_bytes: 1024 * 1024,
            tick_budget: 10,
            source_bytes: 1024,
        };
        let mut vm = Vm::new(heap, realm, limits);
        assert_eq!(
            vm.run_script(u32::MAX),
            Err(Exn(&Failure::Internal("bad code index")))
        );
        assert!(vm.stack.is_empty());
    }

    #[test]
    fn pending_completion_is_forwarded_by_compacting_collection() {
        let mut heap = Heap::new(1024 * 1024);
        let realm = crate::builtins::create_realm(&mut heap, 0).expect("realm");
        let limits = VmLimits {
            max_stack_values: 128,
            max_frames: 4,
            max_native_depth: 2,
            native_stack_bytes: 1024 * 1024,
            tick_budget: 1000,
            source_bytes: 1024,
        };
        let mut vm = Vm::new(heap, realm, limits);
        let _unreachable = vm
            .heap
            .alloc_string(crate::string::JsStr::from_str_lossless("unreachable"))
            .expect("garbage string");
        let retained = vm
            .heap
            .alloc_string(crate::string::JsStr::from_str_lossless("retained"))
            .expect("completion string");
        vm.pending_completion = Value::string(retained);
        let mut acc = Value::UNDEFINED;
        vm.collect_now(&mut acc);
        let forwarded = vm.pending_completion.as_string().expect("rooted string");
        assert_eq!(
            vm.heap
                .flat(forwarded)
                .expect("still in the heap")
                .to_rust_string(),
            "retained"
        );
    }

    #[test]
    fn number_operator_fast_paths_keep_coercion_nan_and_bitwise_semantics() {
        let mut runtime = crate::Runtime::new(crate::Limits::default()).expect("realm");
        let result = runtime
            .eval(
                "let calls = 0; let object = { valueOf() { calls++; return 3; } }; \
                 let counter = 0; while (counter != 20) counter++; \
                 counter === 20 && 3 == 3 && !(3 != 3) && \
                 3 !== 4 && !(3 === 4) && 0 === -0 && \
                 !(NaN === NaN) && NaN !== NaN && \
                 '3' == 3 && '3' !== 3 && \
                 object == 3 && !(object != 3) && calls === 2 && \
                 ~5 === -6 && ~(-1) === 0 && ~NaN === -1 && \
                 ~4294967296 === -1",
            )
            .expect("operator semantics");
        assert_eq!(result, crate::Completion::Bool(true));
    }
}
