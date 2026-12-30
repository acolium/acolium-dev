//! Promise objects, their reactions, and the job queue that runs them. A pending promise lazily
//! creates reaction arrays only once a handler is registered; settling queues their jobs.

use crate::builtins::{Native, arg, array_of_values, is_native_value, new_array, store_element};
use crate::heap::{ATTR_CONFIGURABLE, ATTR_DEFAULT, ATTR_WRITABLE, Atom, Heap, Kind, names};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

pub const PENDING: u32 = 0;
pub const FULFILLED: u32 = 1;
pub const REJECTED: u32 = 2;

/// The kind of a job, stored as its first entry.
const FULFILL_REACTION: f64 = 0.0;
const REJECT_REACTION: f64 = 1.0;
const THENABLE: f64 = 2.0;
/// A function that the host queued. What it throws goes to the host.
const HOST_CALL: f64 = 3.0;

/// How a reaction handler ended.
enum Outcome {
    Fulfilled(Value),
    Rejected(Value),
}

impl Vm {
    /// A pending promise with no reactions. Unobserved pending promises would otherwise retain
    /// two empty arrays, while immediately settled promises would allocate and discard them.
    pub(crate) fn new_promise(&mut self, proto: ObjRef) -> VmResult<ObjRef> {
        let promise = self
            .heap
            .alloc_object(Value::object(proto), Kind::Promise { state: PENDING })?;
        self.heap.add_property_with(
            promise,
            names::PROMISE_RESULT,
            Value::UNDEFINED,
            ATTR_WRITABLE,
        )?;
        self.heap.add_property_with(
            promise,
            names::PROMISE_FULFILL,
            Value::UNDEFINED,
            ATTR_WRITABLE,
        )?;
        self.heap.add_property_with(
            promise,
            names::PROMISE_REJECT,
            Value::UNDEFINED,
            ATTR_WRITABLE,
        )?;
        Ok(promise)
    }

    pub(crate) fn promise_state(&self, promise: ObjRef) -> VmResult<u32> {
        match self.heap.object(promise)?.kind {
            Kind::Promise { state } => Ok(state),
            _ => Err(Exn(&Failure::Internal("not a promise"))),
        }
    }

    /// The entry at `index` of a helper array, or undefined past its end.
    pub(crate) fn array_entry(&self, array: ObjRef, index: u32) -> VmResult<Value> {
        let record = *self.heap.object(array)?;
        Ok(self
            .heap
            .element(&record, index)?
            .unwrap_or(Value::UNDEFINED))
    }

    pub(crate) fn array_length(&self, array: ObjRef) -> VmResult<u32> {
        Ok(Heap::element_len(self.heap.object(array)?))
    }

    /// The value a JS throw carries. Other failures are passed on unchanged.
    pub(crate) fn thrown_value(&mut self, error: Exn) -> VmResult<Value> {
        match error {
            Exn::THROWN => {
                let value = self.exception;
                self.exception = Value::UNDEFINED;
                Ok(value)
            }
            other => Err(other),
        }
    }

    /// A bound native function: calling it calls `native` with `this` and the bound values
    /// followed by the call's arguments.
    pub(crate) fn bound_native(
        &mut self,
        native: Native,
        this: Value,
        bound: &[Value],
    ) -> VmResult<Value> {
        let length = crate::builtins::native_length(native);
        self.bound_with_id(native as u16, length, this, bound)
    }

    /// A bound native function without bound arguments, for a native function by id.
    pub(crate) fn bound_function(&mut self, id: u16, length: u8, this: Value) -> VmResult<Value> {
        self.bound_with_id(id, length, this, &[])
    }

    fn bound_with_id(
        &mut self,
        id: u16,
        length: u8,
        this: Value,
        bound: &[Value],
    ) -> VmResult<Value> {
        let function_proto = self.realm.function_proto;
        let target = self.heap.alloc_object(
            Value::object(function_proto),
            Kind::Native(id, self.realm_id),
        )?;
        let data = new_array(self)?;
        self.heap
            .save_elements(data, &[Value::object(target), this], bound, bound.len())?;
        let bound = self
            .heap
            .alloc_object(Value::object(function_proto), Kind::Bound { data: data.0 })?;
        let length = Value::number(f64::from(length));
        self.heap
            .add_property_with(bound, names::LENGTH, length, ATTR_CONFIGURABLE)?;
        let empty_name = self.intern_value("")?;
        self.heap
            .add_property_with(bound, names::NAME, empty_name, ATTR_CONFIGURABLE)?;
        Ok(Value::object(bound))
    }

    /// The resolve and reject functions of `promise`, which share one "already resolved" flag.
    pub(crate) fn resolving_functions(&mut self, promise: ObjRef) -> VmResult<(Value, Value)> {
        let flag = array_of_values(self, &[Value::FALSE])?;
        let resolve = self.bound_native(
            Native::PromiseResolveFunction,
            Value::object(promise),
            &[flag],
        )?;
        let reject = self.bound_native(
            Native::PromiseRejectFunction,
            Value::object(promise),
            &[flag],
        )?;
        Ok((resolve, reject))
    }

    /// The steps of a promise's resolve function: a thenable is adopted by a job, and any other
    /// value fulfils the promise.
    pub(crate) fn resolve_promise(&mut self, promise: ObjRef, resolution: Value) -> VmResult<()> {
        if resolution.as_object() == Some(promise) {
            let error = self.throw_error(ErrorKind::Type, "Chaining cycle detected for promise");
            let reason = self.thrown_value(error)?;
            return self.settle_promise(promise, REJECTED, reason);
        }
        let Some(object) = resolution.as_object() else {
            return self.settle_promise(promise, FULFILLED, resolution);
        };
        let then_name = self.heap.intern_str("then")?;
        let then = match self.get_named_uncached(Value::object(object), then_name) {
            Ok(then) => then,
            Err(error) => {
                let reason = self.thrown_value(error)?;
                return self.settle_promise(promise, REJECTED, reason);
            }
        };
        if !self.is_callable(then) {
            return self.settle_promise(promise, FULFILLED, resolution);
        }
        self.enqueue_job(THENABLE, then, resolution, Value::object(promise))
    }

    /// Settles a pending promise, queuing a job for each of its reactions. A settled promise is
    /// left as it is.
    pub(crate) fn settle_promise(
        &mut self,
        promise: ObjRef,
        state: u32,
        value: Value,
    ) -> VmResult<()> {
        if self.promise_state(promise)? != PENDING {
            return Ok(());
        }
        let (atom, kind) = if state == FULFILLED {
            (names::PROMISE_FULFILL, FULFILL_REACTION)
        } else {
            (names::PROMISE_REJECT, REJECT_REACTION)
        };
        let reactions = self.private_slot(Value::object(promise), atom)?.as_object();
        let count = match reactions {
            Some(reactions) => self.array_length(reactions)?,
            None => 0,
        };
        let queue = self.realm.job_queue;
        let queued_before = self.array_length(queue)?;
        for index in 0..count {
            let reaction = self
                .array_entry(
                    reactions.ok_or(Exn(&Failure::Internal("promise reactions")))?,
                    index,
                )?
                .as_object()
                .ok_or(Exn(&Failure::Internal("promise reaction")))?;
            let handler = self.array_entry(reaction, 0)?;
            let derived = self.array_entry(reaction, 1)?;
            if let Err(error) = self.enqueue_job(kind, handler, value, derived) {
                // Allocation can fail partway through a large reaction list.
                // Keep the promise pending with all reactions intact and
                // discard jobs scheduled by this failed settlement attempt.
                self.heap.truncate_elements(queue, queued_before)?;
                return Err(error);
            }
        }
        // Both alternatives become permanently unreachable after settlement.
        // Keeping the unchosen reaction list would retain every losing handler
        // and its captured lexical environment for as long as the settled
        // Promise remains live (often the entire page session).
        self.set_named_with(
            Value::object(promise),
            names::PROMISE_FULFILL,
            Value::UNDEFINED,
            None,
        )?;
        self.set_named_with(
            Value::object(promise),
            names::PROMISE_REJECT,
            Value::UNDEFINED,
            None,
        )?;
        self.heap.object_mut(promise)?.kind = Kind::Promise { state };
        self.set_named_with(Value::object(promise), names::PROMISE_RESULT, value, None)?;
        Ok(())
    }

    /// PerformPromiseThen: runs `on_fulfilled` or `on_rejected` when `promise` settles, and
    /// settles `derived` with the outcome.
    pub(crate) fn perform_then(
        &mut self,
        promise: ObjRef,
        on_fulfilled: Value,
        on_rejected: Value,
        derived: Value,
    ) -> VmResult<()> {
        let state = self.promise_state(promise)?;
        if state == PENDING {
            let index =
                self.append_reaction(promise, names::PROMISE_FULFILL, on_fulfilled, derived)?;
            if let Err(error) =
                self.append_reaction(promise, names::PROMISE_REJECT, on_rejected, derived)
            {
                // Both alternatives must register together: the failed then()
                // must not leave a phantom success handler capturing objects.
                let fulfill = self
                    .private_slot(Value::object(promise), names::PROMISE_FULFILL)?
                    .as_object()
                    .ok_or(Exn(&Failure::Internal("promise reactions")))?;
                self.heap.truncate_elements(fulfill, index)?;
                return Err(error);
            }
            return Ok(());
        }
        let result = self.private_slot(Value::object(promise), names::PROMISE_RESULT)?;
        if state == FULFILLED {
            self.enqueue_job(FULFILL_REACTION, on_fulfilled, result, derived)
        } else {
            self.enqueue_job(REJECT_REACTION, on_rejected, result, derived)
        }
    }

    fn append_reaction(
        &mut self,
        promise: ObjRef,
        atom: Atom,
        handler: Value,
        derived: Value,
    ) -> VmResult<u32> {
        let list = match self.private_slot(Value::object(promise), atom)?.as_object() {
            Some(list) => list,
            None => {
                // The own writable internal slot is present from construction.
                // Publish the array before creating a reaction so OOM cannot
                // strand a registered handler in an unrooted local object.
                let list = new_array(self)?;
                self.heap.reserve_element_capacity(list, 1)?;
                self.set_named_with(Value::object(promise), atom, Value::object(list), None)?;
                list
            }
        };
        let reaction = array_of_values(self, &[handler, derived])?;
        let index = self.array_length(list)?;
        store_element(self, list, index, reaction)?;
        Ok(index)
    }

    fn enqueue_job(
        &mut self,
        kind: f64,
        handler: Value,
        argument: Value,
        derived: Value,
    ) -> VmResult<()> {
        let job = array_of_values(self, &[Value::number(kind), handler, argument, derived])?;
        let queue = self.realm.job_queue;
        let index = self.array_length(queue)?;
        store_element(self, queue, index, job)
    }

    /// Queues a call of `function`, which has no arguments.
    pub(crate) fn queue_host_call(&mut self, function: Value) -> VmResult<()> {
        self.enqueue_job(HOST_CALL, function, Value::UNDEFINED, Value::UNDEFINED)
    }

    /// Runs queued jobs in order until none remain, including the jobs they queue.
    pub fn run_jobs(&mut self) -> VmResult<()> {
        // A nested checkpoint could otherwise remove and unroot the running
        // callback while it is still on the Rust/JavaScript execution stack.
        if self.job_drain_active {
            return Ok(());
        }
        self.job_drain_active = true;
        let result = self.drain_jobs();
        self.job_drain_active = false;
        result
    }

    fn drain_jobs(&mut self) -> VmResult<()> {
        while self.run_next_job()? {}
        Ok(())
    }

    /// Whether a job waits in the queue.
    pub(crate) fn has_pending_jobs(&self) -> bool {
        self.array_length(self.realm.job_queue)
            .is_ok_and(|length| self.job_head < length)
    }

    /// Runs the job at the head of the queue and gives whether there was one. A host that
    /// schedules the jobs itself calls this, and never while [`Vm::run_jobs`] does.
    pub(crate) fn run_one_job(&mut self) -> VmResult<bool> {
        if self.job_drain_active {
            return Ok(false);
        }
        self.job_drain_active = true;
        let result = self.run_next_job();
        self.job_drain_active = false;
        result
    }

    #[inline(always)]
    fn run_next_job(&mut self) -> VmResult<bool> {
        let queue = self.realm.job_queue;
        let length = self.array_length(queue)?;
        if self.job_head >= length {
            if length > 0 {
                // Empty the queue in place: every realm of the agent holds this same
                // array, so replacing it would strand jobs that other realms queue later.
                self.heap.discard_element_prefix(queue, length)?;
                self.job_head = 0;
            }
            return Ok(false);
        }
        let index = self.job_head;
        let job = self
            .array_entry(queue, index)?
            .as_object()
            .ok_or(Exn(&Failure::Internal("promise job")))?;
        self.job_head += 1;
        // Keep the current job rooted in the queue throughout its call:
        // native/JS callbacks can trigger a compacting collection. Once
        // it finishes, immediately release its handler, argument and
        // derived promise, including on a job error. Otherwise every
        // executed closure remains strongly retained until the *entire*
        // (possibly very long) microtask queue finally empties.
        let result = self.run_job(job);
        let queue = self.realm.job_queue;
        if !self.heap.set_element(queue, index, Value::UNDEFINED)? {
            return Err(Exn(&Failure::Internal("executed promise job slot")));
        }
        result?;
        // Jobs run without an interpreter loop around them, so a chain of short
        // handlers (no loops, no calls back into the interpreter's safepoints)
        // would otherwise allocate until the limit without ever collecting.
        // No Rust frame holds a raw value here: the queue is reloaded below.
        let mut acc = Value::UNDEFINED;
        self.safepoint(&mut acc);
        // A job that spins on the clock (a host's timer stand-in) must see waiters time out.
        if !self.async_waiters.is_empty() {
            self.expire_async_waiters()?;
        }

        // A chain which adds one job for every completed job would make
        // the array length grow with total jobs ever executed. Rebase its
        // private unread suffix only after consuming at least half (and
        // at least 1,024 jobs). Total suffix-copy work is amortized linear.
        let queue = self.realm.job_queue;
        let length = self.array_length(queue)?;
        if self.job_head >= 1024 && self.job_head < length && self.job_head >= length / 2 {
            self.charge_native_work(u64::from(length - self.job_head))?;
            self.heap.discard_element_prefix(queue, self.job_head)?;
            self.job_head = 0;
        }
        Ok(true)
    }

    /// The body that awaits as `handler`, if it is one, with the realm it runs in.
    fn awaiting_body(&mut self, handler: Value) -> VmResult<Option<(ObjRef, u16)>> {
        let Some(object) = handler.as_object() else {
            return Ok(None);
        };
        if !matches!(
            self.heap.object(object)?.kind,
            Kind::Generator { .. } | Kind::AsyncGenerator { .. }
        ) {
            return Ok(None);
        }
        let record = self.generator_record(object)?;
        let callee = self.array_entry(record, crate::generator::CALLEE)?;
        Ok(Some((object, self.function_realm(callee)?)))
    }

    fn run_job(&mut self, job: ObjRef) -> VmResult<()> {
        let kind = self.array_entry(job, 0)?.as_number().unwrap_or(-1.0);
        let handler = self.array_entry(job, 1)?;
        let argument = self.array_entry(job, 2)?;
        let mut derived = self.array_entry(job, 3)?;
        if kind == HOST_CALL {
            return self
                .call_value_from_host(handler, Value::UNDEFINED, &[])
                .map(drop);
        }
        if kind == THENABLE {
            let promise = derived
                .as_object()
                .ok_or(Exn(&Failure::Internal("thenable job")))?;
            let (resolve, reject) = self.resolving_functions(promise)?;
            // The job loop is a host entry, so the handler may collect: root what is used after.
            let base = self.native_roots.len();
            self.native_roots.push(reject);
            let called = self.call_value_from_host(handler, argument, &[resolve, reject]);
            let reject = self.native_roots[base];
            self.native_roots.truncate(base);
            if let Err(error) = called {
                let reason = self.thrown_value(error)?;
                self.call_value(reject, Value::UNDEFINED, &[reason])?;
            }
            return Ok(());
        }
        // An async function's body is stepped here, where it may collect. Nothing hears of an
        // error that it does not catch itself.
        if let Some((body, realm)) = self.awaiting_body(handler)? {
            let rejected = kind == REJECT_REACTION;
            let resume = |vm: &mut Self, inhibit| {
                crate::generator::resume_awaiting(vm, body, argument, rejected, inhibit)
            };
            let resumed = if realm == self.realm_id {
                resume(self, u32::from(self.gc_inhibit != 0))
            } else {
                self.in_realm(realm, |vm| resume(vm, 1))
            };
            if let Err(error) = resumed {
                self.thrown_value(error)?;
            }
            return Ok(());
        }
        let outcome = if handler.is_undefined() {
            if kind == REJECT_REACTION {
                Outcome::Rejected(argument)
            } else {
                Outcome::Fulfilled(argument)
            }
        } else {
            let base = self.native_roots.len();
            self.native_roots.push(derived);
            let called = self.call_value_from_host(handler, Value::UNDEFINED, &[argument]);
            derived = self.native_roots[base];
            self.native_roots.truncate(base);
            match called {
                Ok(value) => Outcome::Fulfilled(value),
                Err(error) => Outcome::Rejected(self.thrown_value(error)?),
            }
        };
        let Some(target) = derived.as_object() else {
            return Ok(());
        };
        if matches!(self.heap.object(target)?.kind, Kind::Promise { .. }) {
            match outcome {
                Outcome::Fulfilled(value) => self.resolve_promise(target, value)?,
                Outcome::Rejected(reason) => self.settle_promise(target, REJECTED, reason)?,
            }
            return Ok(());
        }
        // A capability record that `then` made for a subclass: its resolve and reject functions.
        match outcome {
            Outcome::Fulfilled(value) => {
                let resolve = self.array_entry(target, 0)?;
                self.call_value(resolve, Value::UNDEFINED, &[value])?;
            }
            Outcome::Rejected(reason) => {
                let reject = self.array_entry(target, 1)?;
                self.call_value(reject, Value::UNDEFINED, &[reason])?;
            }
        }
        Ok(())
    }
}

fn promise_receiver(vm: &mut Vm, this: Value) -> VmResult<ObjRef> {
    if let Some(object) = this.as_object() {
        if matches!(vm.heap.object(object)?.kind, Kind::Promise { .. }) {
            return Ok(object);
        }
    }
    Err(vm.throw_error(ErrorKind::Type, "Promise method called on a non-promise"))
}

fn callable_or_undefined(vm: &Vm, value: Value) -> Value {
    if vm.is_callable(value) {
        value
    } else {
        Value::UNDEFINED
    }
}

/// SpeciesConstructor(object, %Promise%). It gives `None` when the species is the intrinsic
/// constructor, which callers serve without a capability.
fn species_constructor(vm: &mut Vm, object: Value) -> VmResult<Option<Value>> {
    let constructor_name = vm.heap.intern_str("constructor")?;
    let constructor = vm.get_named_uncached(object, constructor_name)?;
    if constructor.is_undefined() {
        return Ok(None);
    }
    if constructor.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Promise constructor is not an object"));
    }
    let species = vm.get_named_uncached(constructor, names::SPECIES)?;
    if species.is_nullish() || is_native_value(vm, species, Native::PromiseCtor) {
        return Ok(None);
    }
    if vm.is_constructor(species) {
        return Ok(Some(species));
    }
    Err(vm.throw_error(ErrorKind::Type, "Promise species is not a constructor"))
}

/// `new Promise(executor)`. The promise takes its prototype from `new.target`, so a subclass's
/// instances are subclass instances.
pub(crate) fn constructor(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let executor = arg(args, 0);
    if !vm.is_callable(executor) {
        return Err(vm.throw_error(ErrorKind::Type, "Promise resolver is not a function"));
    }
    let proto = constructed_proto(vm, vm.native_new_target)?;
    let promise = vm.new_promise(proto)?;
    let (resolve, reject) = vm.resolving_functions(promise)?;
    if let Err(error) = vm.call_value(executor, Value::UNDEFINED, &[resolve, reject]) {
        let reason = vm.thrown_value(error)?;
        vm.call_value(reject, Value::UNDEFINED, &[reason])?;
    }
    Ok(Value::object(promise))
}

/// Promise.prototype.then. A promise whose species is the intrinsic constructor gets an internal
/// derived promise. Any other species gets a capability, and the reaction settles its functions.
pub(crate) fn then(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let promise = promise_receiver(vm, this)?;
    let on_fulfilled = callable_or_undefined(vm, arg(args, 0));
    let on_rejected = callable_or_undefined(vm, arg(args, 1));
    let Some(constructor) = species_constructor(vm, this)? else {
        let derived = vm.new_promise(vm.realm.promise_proto)?;
        vm.perform_then(promise, on_fulfilled, on_rejected, Value::object(derived))?;
        return Ok(Value::object(derived));
    };
    let capability = new_capability(vm, constructor)?;
    let record = new_array(vm)?;
    store_element(vm, record, 0, capability.resolve)?;
    store_element(vm, record, 1, capability.reject)?;
    vm.perform_then(promise, on_fulfilled, on_rejected, Value::object(record))?;
    Ok(capability.promise)
}

/// Calls `target.then` with `args`.
fn invoke_then(vm: &mut Vm, target: Value, args: &[Value]) -> VmResult<Value> {
    let then_name = vm.heap.intern_str("then")?;
    let then = vm.get_named_uncached(target, then_name)?;
    vm.call_value(then, target, args)
}

/// Promise.prototype.catch: `this.then(undefined, onRejected)`.
pub(crate) fn catch(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    invoke_then(vm, this, &[Value::UNDEFINED, arg(args, 0)])
}

/// Promise.prototype.finally. The species of `this` is looked up first, and the handlers that run
/// `onFinally` resolve through it. Undefined stands for the intrinsic constructor.
pub(crate) fn finally(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Promise.prototype.finally called on a non-object",
        ));
    }
    let constructor = species_constructor(vm, this)?.unwrap_or(Value::UNDEFINED);
    let on_finally = arg(args, 0);
    if !vm.is_callable(on_finally) {
        return invoke_then(vm, this, &[on_finally, on_finally]);
    }
    let then_finally = vm.bound_native(
        Native::PromiseFinallyThen,
        Value::UNDEFINED,
        &[on_finally, constructor],
    )?;
    let catch_finally = vm.bound_native(
        Native::PromiseFinallyCatch,
        Value::UNDEFINED,
        &[on_finally, constructor],
    )?;
    invoke_then(vm, this, &[then_finally, catch_finally])
}

/// The handler `finally` passes to `then`. Its bound state is `onFinally`, the constructor (or
/// undefined), and the value or reason.
pub(crate) fn finally_then(vm: &mut Vm, args: &[Value], rejected: bool) -> VmResult<Value> {
    let on_finally = arg(args, 0);
    let constructor = arg(args, 1);
    let value = arg(args, 2);
    let result = vm.call_value(on_finally, Value::UNDEFINED, &[])?;
    let promise = if constructor.is_undefined() {
        Value::object(resolve_value(vm, result)?)
    } else {
        static_resolve(vm, constructor, result)?
    };
    let continuation = if rejected {
        vm.bound_native(Native::PromiseThrower, Value::UNDEFINED, &[value])?
    } else {
        vm.bound_native(Native::PromiseValueThunk, Value::UNDEFINED, &[value])?
    };
    invoke_then(vm, promise, &[continuation])
}

/// PromiseResolve(%Promise%, value) (ECMA-262 27.2.4.7.1): `value` itself when it is a promise
/// whose `constructor` is %Promise%, and otherwise a new promise resolved with it. Reading
/// `constructor` is observable, as Await and async iteration rely on.
pub(crate) fn resolve_value(vm: &mut Vm, value: Value) -> VmResult<ObjRef> {
    if let Some(object) = value.as_object() {
        if matches!(vm.heap.object(object)?.kind, Kind::Promise { .. }) {
            let constructor = vm.get_by_key(value, crate::ops::Key::Atom(names::CONSTRUCTOR))?;
            if is_native_value(vm, constructor, Native::PromiseCtor) {
                return Ok(object);
            }
        }
    }
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    vm.resolve_promise(promise, value)?;
    Ok(promise)
}

/// GetPrototypeFromConstructor for a promise: the `prototype` of `new_target`, or the intrinsic
/// prototype when that is not an object.
fn constructed_proto(vm: &mut Vm, new_target: Value) -> VmResult<ObjRef> {
    let prototype = vm.get_named_uncached(new_target, names::PROTOTYPE)?;
    match prototype.as_object() {
        Some(prototype) => Ok(prototype),
        None => {
            let fallback = vm.realm.promise_proto;
            vm.intrinsic_in_realm_of(new_target, fallback)
        }
    }
}

/// Promise.resolve called on `this`: `value` itself when it is a promise whose constructor is
/// `this`, and otherwise a promise from `this`'s capability, resolved with `value`.
pub(crate) fn static_resolve(vm: &mut Vm, this: Value, value: Value) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Promise.resolve called on a non-object"));
    }
    if is_promise_of(vm, value, this)? {
        return Ok(value);
    }
    let capability = new_capability(vm, this)?;
    vm.call_value(capability.resolve, Value::UNDEFINED, &[value])?;
    Ok(capability.promise)
}

/// The test of PromiseResolve (ECMA-262 27.2.4.7.1 step 1): `value` is a promise whose
/// `constructor` is `constructor`.
fn is_promise_of(vm: &mut Vm, value: Value, constructor: Value) -> VmResult<bool> {
    let Some(object) = value.as_object() else {
        return Ok(false);
    };
    if !matches!(vm.heap.object(object)?.kind, Kind::Promise { .. }) {
        return Ok(false);
    }
    let constructor_name = vm.heap.intern_str("constructor")?;
    Ok(vm.get_named_uncached(value, constructor_name)? == constructor)
}

/// Promise.reject called on `this`: a promise from `this`'s capability, rejected with `reason`.
pub(crate) fn static_reject(vm: &mut Vm, this: Value, reason: Value) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Promise.reject called on a non-object"));
    }
    let capability = new_capability(vm, this)?;
    vm.call_value(capability.reject, Value::UNDEFINED, &[reason])?;
    Ok(capability.promise)
}

/// A resolve or reject function. Its `this` is the promise, and its first bound value is the
/// shared "already resolved" flag.
pub(crate) fn resolving_function(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    reject: bool,
) -> VmResult<Value> {
    let promise = promise_receiver(vm, this)?;
    let flag = arg(args, 0)
        .as_object()
        .ok_or(Exn(&Failure::Internal("promise resolving flag")))?;
    if vm.array_entry(flag, 0)? == Value::TRUE {
        return Ok(Value::UNDEFINED);
    }
    vm.heap.set_element(flag, 0, Value::TRUE)?;
    if reject {
        vm.settle_promise(promise, REJECTED, arg(args, 1))?;
    } else {
        vm.resolve_promise(promise, arg(args, 1))?;
    }
    Ok(Value::UNDEFINED)
}

/// A promise capability: the promise, and the resolve and reject functions that settle it.
#[derive(Clone, Copy)]
pub(crate) struct Capability {
    pub(crate) promise: Value,
    pub(crate) resolve: Value,
    pub(crate) reject: Value,
}

/// The combinators that iterate their argument: `all`, `race`, `allSettled` and `any`.
#[derive(Clone, Copy)]
pub(crate) enum Combinator {
    All,
    Race,
    AllSettled,
    Any,
}

/// Promise.allKeyed and Promise.allSettledKeyed (the await-dictionary proposal): like `all` and
/// `allSettled`, over the enumerable own properties of an object, fulfilling with a
/// null-prototype object that has the same keys.
pub(crate) fn keyed_combinator(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    settled: bool,
) -> VmResult<Value> {
    let capability = new_capability(vm, this)?;
    if let Err(error) = keyed_steps(vm, this, arg(args, 0), settled, capability) {
        let reason = vm.thrown_value(error)?;
        vm.call_value(capability.reject, Value::UNDEFINED, &[reason])?;
    }
    Ok(capability.promise)
}

/// GetPromiseResolve, the argument check, then PerformPromiseAllKeyed. The elements are the
/// combinator elements of `all` or `allSettled`; only the final fulfilment differs, through a
/// function that builds the keyed result from the values.
fn keyed_steps(
    vm: &mut Vm,
    constructor: Value,
    promises: Value,
    settled: bool,
    capability: Capability,
) -> VmResult<()> {
    let resolve_name = vm.heap.intern_str("resolve")?;
    let promise_resolve = vm.get_named_uncached(constructor, resolve_name)?;
    if !vm.is_callable(promise_resolve) {
        return Err(vm.throw_error(ErrorKind::Type, "Promise resolve is not a function"));
    }
    let Some(object) = promises.as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "Promise keyed argument is not an object"));
    };
    let all_keys = vm.own_keys(object)?;
    let keys = new_array(vm)?;
    let finish = vm.bound_native(
        Native::PromiseKeyedResult,
        Value::UNDEFINED,
        &[Value::object(keys), capability.resolve],
    )?;
    let remaining = new_array(vm)?;
    store_element(vm, remaining, 0, Value::number(1.0))?;
    let run = Run {
        constructor,
        promise_resolve,
        kind: if settled {
            Combinator::AllSettled
        } else {
            Combinator::All
        },
        capability: Capability {
            resolve: finish,
            ..capability
        },
        values: new_array(vm)?,
        remaining,
    };
    let mut index: u32 = 0;
    for key in all_keys {
        vm.tick()?;
        let enumerable = crate::builtins::own_descriptor(vm, object, key)?
            .is_some_and(|desc| desc.enumerable == Some(true));
        if !enumerable {
            continue;
        }
        let value = vm.get_with_receiver(object, key, promises)?;
        let key_value = crate::builtins::key_value(vm, key)?;
        store_element(vm, keys, index, key_value)?;
        combinator_element(vm, &run, value, index)?;
        index = index
            .checked_add(1)
            .ok_or_else(|| vm.throw_error(ErrorKind::Range, "too many keyed promises"))?;
    }
    if count_pending(vm, remaining, -1.0)? == 0.0 {
        settle_combined(vm, &run)?;
    }
    Ok(())
}

/// The fulfilment of a keyed combinator: its bound state is the keys and the result's resolve
/// function, and its argument is the values. The result has a null prototype and a data property
/// for each key, in order (CreateKeyedPromiseCombinatorResultObject).
pub(crate) fn keyed_result(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let keys = arg(args, 0)
        .as_object()
        .ok_or(Exn(&Failure::Internal("keyed combinator keys")))?;
    let resolve = arg(args, 1);
    let values = arg(args, 2)
        .as_object()
        .ok_or(Exn(&Failure::Internal("keyed combinator values")))?;
    let result = vm.heap.alloc_object(Value::NULL, Kind::Ordinary)?;
    for index in 0..vm.array_length(keys)? {
        vm.tick()?;
        let key_value = vm.array_entry(keys, index)?;
        let key = vm.property_key(key_value, true)?;
        let value = vm.array_entry(values, index)?;
        let desc = crate::ops::PropertyDescriptor {
            value: Some(value),
            writable: Some(true),
            enumerable: Some(true),
            configurable: Some(true),
            ..Default::default()
        };
        if !vm.define_property(result, key, desc)? {
            return Err(vm.throw_error(ErrorKind::Type, "Cannot define keyed result property"));
        }
    }
    vm.call_value(resolve, Value::UNDEFINED, &[Value::object(result)])?;
    Ok(Value::UNDEFINED)
}

/// The per-element handlers of `all`, `allSettled` and `any`.
#[derive(Clone, Copy)]
pub(crate) enum Element {
    All,
    Fulfilled,
    Rejected,
    AnyRejected,
}

/// The state that every element of one combinator call shares.
#[derive(Clone, Copy)]
struct Run {
    constructor: Value,
    promise_resolve: Value,
    kind: Combinator,
    capability: Capability,
    values: ObjRef,
    remaining: ObjRef,
}

/// NewPromiseCapability(C): a promise made by `constructor`, with the resolve and reject functions
/// that its executor received.
pub(crate) fn new_capability(vm: &mut Vm, constructor: Value) -> VmResult<Capability> {
    if !vm.is_constructor(constructor) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Promise capability target is not a constructor",
        ));
    }
    let slots = new_array(vm)?;
    let executor = vm.bound_native(
        Native::PromiseCapabilityExecutor,
        Value::UNDEFINED,
        &[Value::object(slots)],
    )?;
    let promise = vm.construct_value(constructor, &[executor])?;
    let resolve = vm.array_entry(slots, 0)?;
    let reject = vm.array_entry(slots, 1)?;
    if !vm.is_callable(resolve) || !vm.is_callable(reject) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Promise resolve or reject function is not callable",
        ));
    }
    Ok(Capability {
        promise,
        resolve,
        reject,
    })
}

/// The executor of a capability. Its bound state is the slots array, which records the resolve and
/// reject functions and refuses a second call.
pub(crate) fn capability_executor(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let slots = arg(args, 0)
        .as_object()
        .ok_or(Exn(&Failure::Internal("capability slots")))?;
    if !vm.array_entry(slots, 0)?.is_undefined() || !vm.array_entry(slots, 1)?.is_undefined() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Promise capability executor was already called",
        ));
    }
    store_element(vm, slots, 0, arg(args, 1))?;
    store_element(vm, slots, 1, arg(args, 2))?;
    Ok(Value::UNDEFINED)
}

/// Promise.all, Promise.race, Promise.allSettled and Promise.any. The receiver is the constructor of
/// the result, and each element is passed through its `resolve` and then subscribed to. An abrupt
/// step rejects the result, and an abrupt step during iteration closes the iterator first.
pub(crate) fn combinator(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    kind: Combinator,
) -> VmResult<Value> {
    let capability = new_capability(vm, this)?;
    if let Err(error) = combinator_steps(vm, this, arg(args, 0), kind, capability) {
        let reason = vm.thrown_value(error)?;
        vm.call_value(capability.reject, Value::UNDEFINED, &[reason])?;
    }
    Ok(capability.promise)
}
fn combinator_steps(
    vm: &mut Vm,
    constructor: Value,
    iterable: Value,
    kind: Combinator,
    capability: Capability,
) -> VmResult<()> {
    let resolve_name = vm.heap.intern_str("resolve")?;
    let promise_resolve = vm.get_named_uncached(constructor, resolve_name)?;
    if !vm.is_callable(promise_resolve) {
        return Err(vm.throw_error(ErrorKind::Type, "Promise resolve is not a function"));
    }
    let iterator = vm.get_iterator(iterable)?;
    let next_method = vm.iterator_next_method(iterator)?;
    // The count of elements still pending, plus one until iteration ends.
    let remaining = new_array(vm)?;
    store_element(vm, remaining, 0, Value::number(1.0))?;
    let run = Run {
        constructor,
        promise_resolve,
        kind,
        capability,
        values: new_array(vm)?,
        remaining,
    };
    let mut index: u32 = 0;
    while let Some(value) = vm.iterator_step(iterator, next_method)? {
        if let Err(error) = combinator_element(vm, &run, value, index) {
            // Closing may throw, and that throw would replace the pending reason, so keep it first.
            let reason = vm.thrown_value(error)?;
            vm.iterator_close_quietly(iterator)?;
            return Err(vm.throw_value(reason));
        }
        index += 1;
    }
    if !matches!(kind, Combinator::Race) && count_pending(vm, remaining, -1.0)? == 0.0 {
        settle_combined(vm, &run)?;
    }
    Ok(())
}

/// One element of a combinator: it is passed through `promiseResolve` and subscribed to.
fn combinator_element(vm: &mut Vm, run: &Run, value: Value, index: u32) -> VmResult<()> {
    if !matches!(run.kind, Combinator::Race) {
        store_element(vm, run.values, index, Value::UNDEFINED)?;
    }
    let next = vm.call_value(run.promise_resolve, run.constructor, &[value])?;
    let flag = new_array(vm)?;
    store_element(vm, flag, 0, Value::FALSE)?;
    let shared = [
        Value::object(run.values),
        Value::number(f64::from(index)),
        Value::object(run.remaining),
        Value::object(flag),
    ];
    let capability = run.capability;
    let (on_fulfilled, on_rejected) = match run.kind {
        Combinator::Race => (capability.resolve, capability.reject),
        Combinator::All => {
            count_pending(vm, run.remaining, 1.0)?;
            let state = element_state(&shared, capability.resolve);
            (
                vm.bound_native(Native::PromiseAllElement, Value::UNDEFINED, &state)?,
                capability.reject,
            )
        }
        Combinator::AllSettled => {
            count_pending(vm, run.remaining, 1.0)?;
            let state = element_state(&shared, capability.resolve);
            (
                vm.bound_native(Native::PromiseAllSettledFulfilled, Value::UNDEFINED, &state)?,
                vm.bound_native(Native::PromiseAllSettledRejected, Value::UNDEFINED, &state)?,
            )
        }
        Combinator::Any => {
            count_pending(vm, run.remaining, 1.0)?;
            let state = element_state(&shared, capability.reject);
            (
                capability.resolve,
                vm.bound_native(Native::PromiseAnyRejectElement, Value::UNDEFINED, &state)?,
            )
        }
    };
    let then_name = vm.heap.intern_str("then")?;
    let then = vm.get_named_uncached(next, then_name)?;
    vm.call_value(then, next, &[on_fulfilled, on_rejected])?;
    Ok(())
}

/// The bound state of an element function: the shared state, then the function that settles the
/// result, which is `resolve` for the fulfilment side of `all` and `reject` for `any`.
fn element_state(shared: &[Value; 4], settle: Value) -> [Value; 5] {
    [shared[0], shared[1], shared[2], shared[3], settle]
}

/// Settles the result once every element has settled: `any` rejects with an AggregateError, and the
/// other combinators fulfil with the values.
fn settle_combined(vm: &mut Vm, run: &Run) -> VmResult<()> {
    match run.kind {
        Combinator::Any => {
            let error = aggregate_error(vm, run.values)?;
            vm.call_value(run.capability.reject, Value::UNDEFINED, &[error])?;
        }
        _ => {
            vm.call_value(
                run.capability.resolve,
                Value::UNDEFINED,
                &[Value::object(run.values)],
            )?;
        }
    }
    Ok(())
}

/// An AggregateError whose `errors` property is `errors`, as Promise.any rejects with.
fn aggregate_error(vm: &mut Vm, errors: ObjRef) -> VmResult<Value> {
    let proto = vm.realm.aggregate_error_proto;
    let error = crate::builtins::create_error_with_prototype(
        vm,
        proto,
        Value::UNDEFINED,
        Value::UNDEFINED,
    )?;
    let object = error
        .as_object()
        .ok_or(Exn(&Failure::Internal("aggregate error")))?;
    let key = vm.heap.intern_str("errors")?;
    vm.heap.add_property_with(
        object,
        key,
        Value::object(errors),
        ATTR_WRITABLE | ATTR_CONFIGURABLE,
    )?;
    Ok(error)
}

/// Adds `delta` to the pending count in `remaining`, and returns the new count.
fn count_pending(vm: &mut Vm, remaining: ObjRef, delta: f64) -> VmResult<f64> {
    let count = vm.array_entry(remaining, 0)?.as_number().unwrap_or(0.0) + delta;
    store_element(vm, remaining, 0, Value::number(count))?;
    Ok(count)
}

/// An element handler of `all` or `allSettled`. Its bound state is the values, the element's
/// index, the pending count, the "already called" flag, and the result's resolve function.
pub(crate) fn element(vm: &mut Vm, args: &[Value], kind: Element) -> VmResult<Value> {
    let values = arg(args, 0)
        .as_object()
        .ok_or(Exn(&Failure::Internal("combinator values")))?;
    let index = arg(args, 1).as_number().unwrap_or(0.0) as u32;
    let remaining = arg(args, 2)
        .as_object()
        .ok_or(Exn(&Failure::Internal("combinator count")))?;
    let flag = arg(args, 3)
        .as_object()
        .ok_or(Exn(&Failure::Internal("combinator flag")))?;
    let settle = arg(args, 4);
    if vm.array_entry(flag, 0)? == Value::TRUE {
        return Ok(Value::UNDEFINED);
    }
    store_element(vm, flag, 0, Value::TRUE)?;
    let stored = match kind {
        Element::All | Element::AnyRejected => arg(args, 5),
        Element::Fulfilled => settled_record(vm, "fulfilled", "value", arg(args, 5))?,
        Element::Rejected => settled_record(vm, "rejected", "reason", arg(args, 5))?,
    };
    store_element(vm, values, index, stored)?;
    if count_pending(vm, remaining, -1.0)? == 0.0 {
        let outcome = match kind {
            Element::AnyRejected => aggregate_error(vm, values)?,
            _ => Value::object(values),
        };
        vm.call_value(settle, Value::UNDEFINED, &[outcome])?;
    }
    Ok(Value::UNDEFINED)
}

/// `{ status, value }` or `{ status, reason }`, the record allSettled reports for an element.
fn settled_record(vm: &mut Vm, status: &str, key: &str, value: Value) -> VmResult<Value> {
    let object = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let status_name = vm.heap.intern_str("status")?;
    let status_value = vm.text_value(status)?;
    vm.heap
        .add_property_with(object, status_name, status_value, ATTR_DEFAULT)?;
    let key_name = vm.heap.intern_str(key)?;
    vm.heap
        .add_property_with(object, key_name, value, ATTR_DEFAULT)?;
    Ok(Value::object(object))
}

/// Promise.withResolvers called on `this`: the promise and resolving functions of `this`'s
/// capability, in an object.
pub(crate) fn with_resolvers(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let capability = new_capability(vm, this)?;
    let object = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    for (name, value) in [
        ("promise", capability.promise),
        ("resolve", capability.resolve),
        ("reject", capability.reject),
    ] {
        let key = vm.heap.intern_str(name)?;
        vm.heap.add_property(object, key, value)?;
    }
    Ok(Value::object(object))
}

/// Promise.try called on `this`: calls the callback with the rest of the arguments, and settles a
/// capability of `this` with its result, or with the error it throws.
pub(crate) fn try_call(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    if this.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "Promise.try called on a non-object"));
    }
    let capability = new_capability(vm, this)?;
    let callback = args.first().copied().unwrap_or(Value::UNDEFINED);
    let rest = args.get(1..).unwrap_or(&[]);
    match vm.call_value(callback, Value::UNDEFINED, rest) {
        Ok(result) => {
            // A promise of the receiver's own constructor is returned as it is, as
            // PromiseResolve does (the 2026 change that avoids an extra wrapper).
            if is_promise_of(vm, result, this)? {
                return Ok(result);
            }
            vm.call_value(capability.resolve, Value::UNDEFINED, &[result])?;
        }
        Err(error) => {
            let reason = vm.thrown_value(error)?;
            vm.call_value(capability.reject, Value::UNDEFINED, &[reason])?;
        }
    }
    Ok(capability.promise)
}
