//! Generator objects. Calling a generator function runs its body up to `GeneratorStart`, which
//! saves the frame into a record on the new generator and returns it. `next`, `throw` and
//! `return` restore that frame, and `Yield` saves it again.

use crate::builtins::{Native, is_native, iter_result, new_array};
use crate::bytecode::Instr;
use crate::heap::{ATTR_WRITABLE, Kind, NO_OBJECT, names};
use crate::promise::{REJECTED, resolve_value};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exit, Exn, Failure, Frame, LoopStep, Vm, VmResult};

/// States of a generator, as `Kind::Generator` records them.
pub const START: u32 = 0;
pub const SUSPENDED: u32 = 1;
pub const RUNNING: u32 = 2;
pub const DONE: u32 = 3;

/// The elements of the record are the program counter, the environment and the callee, then the
/// registers of the frame. This is the index of the callee.
pub(crate) const CALLEE: u32 = 2;

/// The environment of a frame as an object value, so that the collector keeps it alive and moves
/// the reference with it while the generator is suspended.
#[inline]
fn saved_env(env: u32) -> Value {
    if env == NO_OBJECT {
        Value::NULL
    } else {
        Value::object(ObjRef(env))
    }
}

/// How a generator is resumed.
#[derive(Clone, Copy)]
pub enum Resume {
    Next,
    Throw,
    Return,
}

/// Where a generator stopped.
pub(crate) enum Paused {
    Yield(Value),
    Done(Value),
    /// At a `yield*`, with the result object of the inner iterator, which is passed on.
    Result(Value),
}

impl Vm {
    /// GeneratorStart: a generator for `frame`, which records the frame so that its body runs
    /// when the generator is first resumed.
    pub(crate) fn create_generator(&mut self, frame: Frame, frame_size: usize) -> VmResult<Value> {
        let proto = match self
            .get_named_uncached(frame.callee, names::PROTOTYPE)?
            .as_object()
        {
            Some(proto) => proto,
            None => {
                let fallback = self.realm.generator_proto;
                self.intrinsic_in_realm_of(frame.callee, fallback)?
            }
        };
        let generator = self
            .heap
            .alloc_object(Value::object(proto), Kind::Generator { state: START })?;
        let record = new_array(self)?;
        self.heap.add_property_with(
            generator,
            names::GENERATOR_RECORD,
            Value::object(record),
            ATTR_WRITABLE,
        )?;
        self.save_frame(record, frame, frame_size)?;
        Ok(Value::object(generator))
    }

    /// Yield: records the running frame of its generator, which the next resume restores.
    pub(crate) fn suspend_generator(&mut self, frame: Frame, frame_size: usize) -> VmResult<()> {
        let generator = frame
            .generator
            .as_object()
            .ok_or(Exn(&Failure::Internal("yield outside a generator")))?;
        let record = self.generator_record(generator)?;
        self.save_frame(record, frame, frame_size)?;
        self.yielded = true;
        Ok(())
    }

    /// `next`, `throw` and `return` on a generator object.
    pub(crate) fn resume_generator(
        &mut self,
        this: Value,
        resume: Resume,
        value: Value,
    ) -> VmResult<Value> {
        match self.run_generator(this, resume, value)? {
            Paused::Yield(value) => iter_result(self, value, false),
            Paused::Done(value) => iter_result(self, value, true),
            Paused::Result(result) => Ok(result),
        }
    }

    /// IteratorStepValue for a generator: its next value, or `None` when it has finished.
    pub(crate) fn step_generator(&mut self, this: Value) -> VmResult<Option<Value>> {
        match self.run_generator(this, Resume::Next, Value::UNDEFINED)? {
            Paused::Yield(value) => Ok(Some(value)),
            Paused::Done(_) => Ok(None),
            Paused::Result(result) => self.iterator_result(result),
        }
    }

    fn run_generator(&mut self, this: Value, resume: Resume, value: Value) -> VmResult<Paused> {
        let generator = match this.as_object() {
            Some(object) => object,
            None => {
                return Err(self.throw_error(ErrorKind::Type, "not a generator object"));
            }
        };
        let Kind::Generator { state } = self.heap.object(generator)?.kind else {
            return Err(self.throw_error(ErrorKind::Type, "not a generator object"));
        };
        match (state, resume) {
            (RUNNING, _) => {
                return Err(self.throw_error(ErrorKind::Type, "Generator is already running"));
            }
            (DONE, Resume::Next) => return Ok(Paused::Done(Value::UNDEFINED)),
            (DONE | START, Resume::Return) => {
                self.set_generator_state(generator, DONE)?;
                return Ok(Paused::Done(value));
            }
            (DONE, Resume::Throw) | (START, Resume::Throw) => {
                self.set_generator_state(generator, DONE)?;
                return Err(self.throw_value(value));
            }
            _ => {}
        }
        let sent = match resume {
            Resume::Next | Resume::Return if state == SUSPENDED => value,
            _ => Value::UNDEFINED,
        };
        let thrown = matches!(resume, Resume::Throw).then_some(value);
        self.check_native_reentry()?;
        let record = self.generator_record(generator)?;
        self.set_generator_state(generator, RUNNING)?;
        self.restore_frame(generator, record)?;
        let depth = self.frames.len() - 1;
        self.native_depth += 1;
        self.gc_inhibit += 1;
        self.yielded = false;
        self.resuming_return = matches!(resume, Resume::Return);
        let result = self.run_entry(depth, sent, thrown);
        self.resuming_return = false;
        self.gc_inhibit -= 1;
        self.native_depth -= 1;
        self.generator_paused(this, result)
    }

    /// Notes the new state of `generator`, whose frame has ended with `result`.
    pub(crate) fn generator_paused(
        &mut self,
        generator: Value,
        result: VmResult<Value>,
    ) -> VmResult<Paused> {
        let generator = generator
            .as_object()
            .ok_or(Exn(&Failure::Internal("generator frame")))?;
        let yielded = core::mem::take(&mut self.yielded);
        let raw = core::mem::take(&mut self.yielded_raw);
        self.awaiting = false;
        match result {
            Ok(result) if yielded => {
                self.set_generator_state(generator, SUSPENDED)?;
                Ok(if raw {
                    Paused::Result(result)
                } else {
                    Paused::Yield(result)
                })
            }
            Ok(result) => {
                self.set_generator_state(generator, DONE)?;
                Ok(Paused::Done(result))
            }
            Err(error) => {
                self.set_generator_state(generator, DONE)?;
                Err(error)
            }
        }
    }

    /// One step of a `for`-`of` loop. A suspended generator goes on in the loop that runs its
    /// caller, if `next` is the original method of its realm.
    #[inline(never)]
    pub(crate) fn loop_step(&mut self, iterator: Value, next: Value) -> VmResult<LoopStep> {
        if self.enter_generator(iterator, next)? {
            return Ok(LoopStep::Entered);
        }
        Ok(match self.iterator_step(iterator, next)? {
            Some(value) => LoopStep::Value(value),
            None => LoopStep::Done,
        })
    }

    #[inline]
    pub(crate) fn enter_generator(&mut self, iterator: Value, next: Value) -> VmResult<bool> {
        let Some(generator) = iterator.as_object() else {
            return Ok(false);
        };
        let Kind::Generator {
            state: START | SUSPENDED,
        } = self.heap.object(generator)?.kind
        else {
            return Ok(false);
        };
        let own = match next.as_object() {
            Some(next) => match self.heap.object(next)?.kind {
                Kind::Native(id, realm) => {
                    realm == self.realm_id && is_native(id, Native::GeneratorNext)
                }
                _ => false,
            },
            None => false,
        };
        if !own {
            return Ok(false);
        }
        let record = self.generator_record(generator)?;
        self.restore_frame(generator, record)?;
        self.heap.object_mut(generator)?.kind = Kind::Generator { state: RUNNING };
        self.yielded = false;
        self.resuming_return = false;
        Ok(true)
    }

    /// What [`Vm::yield_value`] does for a plain `yield` of a generator that is not async,
    /// if its record has its size already.
    #[inline]
    fn yield_quickly(&mut self, depth: usize, value: Value) -> Option<Exit> {
        let frame = self.frames.last()?;
        let base = frame.base as usize;
        let generator = frame.generator.as_object()?;
        let saved = self.heap.generator_cells(generator, SUSPENDED)?;
        let [pc, env, _, saved @ ..] = saved else {
            return None;
        };
        saved.copy_from_slice(self.stack.get(base..base + saved.len())?);
        *pc = Value::number(f64::from(frame.pc));
        *env = saved_env(frame.env);
        self.yielded_raw = false;
        // The native code that runs the frame at `depth` ends that itself.
        self.yielded = self.frames.len() - 1 <= depth;
        if self.yielded {
            return Some(Exit::Return(value));
        }
        self.frames.pop();
        self.stack.truncate(base);
        Some(Exit::Switch)
    }

    /// Suspends the generator that the last frame runs, with `value` for its caller. If
    /// [`Vm::loop_step`] went on with it in the loop for the frame at `depth`, its frame is popped.
    #[inline(never)]
    pub(crate) fn yield_value(&mut self, depth: usize, value: Value, raw: bool) -> Exit {
        if !raw {
            if let Some(exit) = self.yield_quickly(depth, value) {
                return exit;
            }
        }
        self.yielded_raw = raw;
        let suspended = (|| {
            let frame = self.frames.last().copied();
            let frame = frame.ok_or(Exn(&Failure::Internal("yield without frame")))?;
            let code = self.codes.get(frame.code as usize);
            let size = code.map_or(0, |code| usize::from(code.frame_size));
            self.suspend_generator(frame, size)?;
            if raw || self.frames.len() - 1 <= depth {
                return Ok(Exit::Return(value));
            }
            let generator = frame
                .generator
                .as_object()
                .ok_or(Exn(&Failure::Internal("yield outside a generator")))?;
            self.heap.object_mut(generator)?.kind = Kind::Generator { state: SUSPENDED };
            self.yielded = false;
            self.frames.pop();
            self.stack.truncate(frame.base as usize);
            Ok(Exit::Switch)
        })();
        suspended.unwrap_or_else(Exit::Error)
    }

    /// What `IteratorNext` does with a generator that did not leave through a plain `yield`: it
    /// has returned, or it is at a `yield*`. `frame` is popped already and `acc` its result.
    pub(crate) fn end_generator_step(&mut self, frame: Frame, acc: &mut Value) -> VmResult<()> {
        let generator = frame
            .generator
            .as_object()
            .ok_or(Exn(&Failure::Internal("generator frame")))?;
        self.stack.truncate(frame.base as usize);
        let yielded = core::mem::take(&mut self.yielded);
        self.yielded_raw = false;
        self.set_generator_state(generator, if yielded { SUSPENDED } else { DONE })?;
        if yielded {
            if let Some(value) = self.iterator_result(*acc)? {
                *acc = value;
                return Ok(());
            }
        }
        *acc = Value::UNDEFINED;
        let top = self
            .frames
            .last_mut()
            .ok_or(Exn(&Failure::Internal("generator without a caller")))?;
        let code = self.codes.get(top.code as usize);
        match code.and_then(|code| code.instrs.get(top.pc as usize - 1)) {
            Some(&Instr::IteratorNext { exit, .. }) => {
                top.pc = exit;
                Ok(())
            }
            _ => Err(Exn(&Failure::Internal("generator step"))),
        }
    }

    /// Ends the generator that `frame`, which an error leaves, belongs to.
    pub(crate) fn end_generator_of(&mut self, frame: Frame) {
        if let Some(generator) = frame.generator.as_object() {
            // It is one, so this does not fail.
            let _ = self.set_generator_state(generator, DONE);
        }
    }

    pub(crate) fn set_generator_state(&mut self, generator: ObjRef, state: u32) -> VmResult<()> {
        if state == DONE {
            self.clear_finished_generator_frame(generator)?;
        }
        self.heap.object_mut(generator)?.kind = Kind::Generator { state };
        Ok(())
    }

    /// A generator's frame must survive yields, but never its terminal state.
    /// An application can retain a completed iterator indefinitely: leaving
    /// the snapshot in its private record would pin the final registers,
    /// captured environment and callee long after their last execution.
    pub(crate) fn clear_finished_generator_frame(&mut self, generator: ObjRef) -> VmResult<()> {
        let record = self.generator_record(generator)?;
        self.heap.truncate_elements(record, 0)?;
        Ok(())
    }

    pub(crate) fn generator_record(&mut self, generator: ObjRef) -> VmResult<ObjRef> {
        // It is the first property that any generator gets.
        let object = self.heap.object(generator)?;
        debug_assert_eq!(self.heap.own_slot(object, names::GENERATOR_RECORD), Some(0));
        self.heap
            .slot_value(object, 0)?
            .as_object()
            .ok_or(Exn(&Failure::Internal("generator record")))
    }

    /// Writes the frame's program counter, environment, callee and registers into `record`.
    pub(crate) fn save_frame(
        &mut self,
        record: ObjRef,
        frame: Frame,
        frame_size: usize,
    ) -> VmResult<()> {
        let header = [
            Value::number(f64::from(frame.pc)),
            saved_env(frame.env),
            frame.callee,
        ];
        let base = frame.base as usize;
        // A frame is as large as its code says, though the stack may end before that.
        let registers = self.stack.get(base..).unwrap_or_default();
        let registers = &registers[..registers.len().min(frame_size)];
        self.heap
            .save_elements(record, &header, registers, frame_size)?;
        Ok(())
    }

    /// Pushes the frame saved in `record` as the entry frame of `generator`.
    pub(crate) fn restore_frame(&mut self, generator: ObjRef, record: ObjRef) -> VmResult<()> {
        let record = self.heap.object(record)?;
        let [pc, env, callee, saved @ ..] = self.heap.elements_from(record, 0)? else {
            return Err(Exn(&Failure::Internal("generator frame")));
        };
        let pc = pc.as_number().unwrap_or(0.0) as u32;
        let env = env.as_object().map_or(NO_OBJECT, |env| env.0);
        let callee = *callee;
        let callee_object = callee
            .as_object()
            .ok_or(Exn(&Failure::Internal("generator callee")))?;
        let Kind::Closure { code, .. } = self.heap.object(callee_object)?.kind else {
            return Err(Exn(&Failure::Internal("generator callee kind")));
        };
        let frame_size = usize::from(
            self.codes
                .get(code as usize)
                .ok_or(Exn(&Failure::Internal("generator code")))?
                .frame_size,
        );
        let window = self.stack.len();
        let needed = window + frame_size;
        if needed > self.limits.max_stack_values || self.frames.len() >= self.limits.max_frames {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        // A saved hole is a binding still in its temporal dead zone, which must stay there.
        self.stack
            .extend_from_slice(&saved[..saved.len().min(frame_size)]);
        if self.stack.len() < needed {
            self.stack.resize(needed, Value::HOLE);
        }
        let frame = Frame {
            code,
            pc,
            base: window as u32,
            end: self.registers_end(needed),
            env,
            callee,
            construct: Value::UNDEFINED,
            new_target: Value::UNDEFINED,
            entry: true,
            setter: false,
            generator: Value::object(generator),
        };
        self.frames.push(frame);
        Ok(())
    }
}

impl Vm {
    /// AsyncStart: runs an async body until its first `await`, and returns the promise that the
    /// body's result settles.
    pub(crate) fn start_async(&mut self, frame: Frame, frame_size: usize) -> VmResult<Value> {
        let coroutine = self.create_coroutine(frame, frame_size)?;
        let promise = self.new_promise(self.realm.promise_proto)?;
        self.heap.add_property_with(
            coroutine,
            names::ASYNC_PROMISE,
            Value::object(promise),
            ATTR_WRITABLE,
        )?;
        self.step_async(coroutine, Resume::Next, Value::UNDEFINED)?;
        Ok(Value::object(promise))
    }

    /// A coroutine for an async body. It has no prototype, and its frame is recorded.
    fn create_coroutine(&mut self, frame: Frame, frame_size: usize) -> VmResult<ObjRef> {
        let coroutine = self
            .heap
            .alloc_object(Value::NULL, Kind::Generator { state: START })?;
        let record = new_array(self)?;
        self.heap.add_property_with(
            coroutine,
            names::GENERATOR_RECORD,
            Value::object(record),
            ATTR_WRITABLE,
        )?;
        self.save_frame(record, frame, frame_size)?;
        Ok(coroutine)
    }

    /// Runs an async body from its suspension point until its next `await` or its end. Returning
    /// fulfils the body's promise, and a throw rejects it.
    pub(crate) fn step_async(
        &mut self,
        coroutine: ObjRef,
        resume: Resume,
        value: Value,
    ) -> VmResult<()> {
        self.step_async_with(coroutine, resume, value, 1)
    }

    /// [`Vm::step_async`] with the collection inhibit amount the body runs with: 1 from native
    /// code, which may hold raw values; 0 from the job loop, a host entry, where the body can
    /// collect like a script and the coroutine is rooted across it.
    pub(crate) fn step_async_with(
        &mut self,
        coroutine: ObjRef,
        resume: Resume,
        value: Value,
        inhibit: u32,
    ) -> VmResult<()> {
        self.check_native_reentry()?;
        self.set_generator_state(coroutine, RUNNING)?;
        let record = self.generator_record(coroutine)?;
        self.restore_frame(coroutine, record)?;
        let depth = self.frames.len() - 1;
        let sent = match resume {
            Resume::Next => value,
            Resume::Throw | Resume::Return => Value::UNDEFINED,
        };
        let thrown = matches!(resume, Resume::Throw).then_some(value);
        self.native_depth += 1;
        self.gc_inhibit += inhibit;
        self.yielded = false;
        let base = self.native_roots.len();
        self.native_roots.push(Value::object(coroutine));
        let result = self.run_entry(depth, sent, thrown);
        let coroutine = self.native_roots[base].as_object().unwrap_or(coroutine);
        self.native_roots.truncate(base);
        self.gc_inhibit -= inhibit;
        self.native_depth -= 1;
        let yielded = core::mem::take(&mut self.yielded);
        self.awaiting = false;
        if yielded {
            return self.set_generator_state(coroutine, SUSPENDED);
        }
        self.set_generator_state(coroutine, DONE)?;
        let promise = self
            .private_slot(Value::object(coroutine), names::ASYNC_PROMISE)?
            .as_object()
            .ok_or(Exn(&Failure::Internal("async promise")))?;
        match result {
            Ok(result) => self.resolve_promise(promise, result),
            Err(error) => {
                let reason = self.thrown_value(error)?;
                self.settle_promise(promise, REJECTED, reason)
            }
        }
    }

    /// Await: subscribes the body to the promise of `value`, and suspends it until that settles.
    pub(crate) fn await_value(
        &mut self,
        frame: Frame,
        frame_size: usize,
        value: Value,
    ) -> VmResult<()> {
        let coroutine = frame
            .generator
            .as_object()
            .ok_or(Exn(&Failure::Internal("await outside an async body")))?;
        let promise = resolve_value(self, value)?;
        // The job that resumes the body tells by its kind how the promise settled.
        let coroutine = Value::object(coroutine);
        self.perform_then(promise, coroutine, coroutine, Value::UNDEFINED)?;
        self.awaiting = true;
        self.suspend_generator(frame, frame_size)
    }
}

/// Resumes the async function or async generator `coroutine` with the outcome of the promise that
/// it awaits. `inhibit` is as for [`Vm::step_async_with`].
pub(crate) fn resume_awaiting(
    vm: &mut Vm,
    coroutine: ObjRef,
    outcome: Value,
    rejected: bool,
    inhibit: u32,
) -> VmResult<()> {
    if crate::async_generator::is_async_generator(vm, coroutine) {
        vm.gc_inhibit += 1;
        let settled = crate::async_generator::await_settled(vm, coroutine, outcome, rejected);
        vm.gc_inhibit -= 1;
        return settled;
    }
    let resume = if rejected {
        Resume::Throw
    } else {
        Resume::Next
    };
    vm.step_async_with(coroutine, resume, outcome, inhibit)
}
