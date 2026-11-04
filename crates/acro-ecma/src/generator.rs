//! Generator objects. Calling a generator function runs its body up to `GeneratorStart`, which
//! saves the frame into a record on the new generator and returns it. `next`, `throw` and
//! `return` restore that frame, and `Yield` saves it again.

use crate::builtins::{iter_result, new_array};
use crate::heap::{ATTR_WRITABLE, Kind, NO_OBJECT, names};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Frame, Vm, VmResult};

/// States of a generator, as `Kind::Generator` records them.
pub const START: u32 = 0;
pub const SUSPENDED: u32 = 1;
pub const RUNNING: u32 = 2;
pub const DONE: u32 = 3;

/// Element indices of the record: the program counter, the environment and the callee, then the
/// registers of the frame.
const PC: u32 = 0;
const ENV: u32 = 1;
const CALLEE: u32 = 2;
const REGISTERS: u32 = 3;

/// How a generator is resumed.
#[derive(Clone, Copy)]
pub enum Resume {
    Next,
    Throw,
    Return,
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
            None => self.realm.generator_proto,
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
            .ok_or(Exn::Internal("yield outside a generator"))?;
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
            (DONE, Resume::Next) => return iter_result(self, Value::UNDEFINED, true),
            (DONE | START | SUSPENDED, Resume::Return) => {
                self.set_generator_state(generator, DONE)?;
                return iter_result(self, value, true);
            }
            (DONE, Resume::Throw) | (START, Resume::Throw) => {
                self.set_generator_state(generator, DONE)?;
                return Err(self.throw_value(value));
            }
            _ => {}
        }
        let sent = match resume {
            Resume::Next if state == SUSPENDED => value,
            _ => Value::UNDEFINED,
        };
        let thrown = matches!(resume, Resume::Throw).then_some(value);
        let record = self.generator_record(generator)?;
        self.set_generator_state(generator, RUNNING)?;
        self.restore_frame(generator, record)?;
        let depth = self.frames.len() - 1;
        self.native_depth += 1;
        self.gc_inhibit += 1;
        self.yielded = false;
        let result = self.run_entry(depth, sent, thrown);
        self.gc_inhibit -= 1;
        self.native_depth -= 1;
        let yielded = core::mem::take(&mut self.yielded);
        match result {
            Ok(result) if yielded => {
                self.set_generator_state(generator, SUSPENDED)?;
                iter_result(self, result, false)
            }
            Ok(result) => {
                self.set_generator_state(generator, DONE)?;
                iter_result(self, result, true)
            }
            Err(error) => {
                self.set_generator_state(generator, DONE)?;
                Err(error)
            }
        }
    }

    fn set_generator_state(&mut self, generator: ObjRef, state: u32) -> VmResult<()> {
        self.heap.object_mut(generator)?.kind = Kind::Generator { state };
        Ok(())
    }

    fn generator_record(&mut self, generator: ObjRef) -> VmResult<ObjRef> {
        self.get_named_uncached(Value::object(generator), names::GENERATOR_RECORD)?
            .as_object()
            .ok_or(Exn::Internal("generator record"))
    }

    /// Writes the frame's program counter, environment, callee and registers into `record`.
    fn save_frame(&mut self, record: ObjRef, frame: Frame, frame_size: usize) -> VmResult<()> {
        let header = [
            Value::number(f64::from(frame.pc)),
            Value::number(f64::from(frame.env)),
            frame.callee,
        ];
        for (index, value) in header.into_iter().enumerate() {
            self.store_record(record, index as u32, value)?;
        }
        let base = frame.base as usize;
        for offset in 0..frame_size {
            let value = self
                .stack
                .get(base + offset)
                .copied()
                .unwrap_or(Value::UNDEFINED);
            self.store_record(record, REGISTERS + offset as u32, value)?;
        }
        Ok(())
    }

    fn store_record(&mut self, record: ObjRef, index: u32, value: Value) -> VmResult<()> {
        if !self.heap.set_element(record, index, value)? {
            return Err(self.throw_error(ErrorKind::Range, "Invalid array length"));
        }
        Ok(())
    }

    /// Pushes the frame saved in `record` as the entry frame of `generator`.
    fn restore_frame(&mut self, generator: ObjRef, record: ObjRef) -> VmResult<()> {
        let record_object = *self.heap.object(record)?;
        let element = |vm: &mut Vm, index: u32| -> VmResult<Value> {
            Ok(vm
                .heap
                .element(&record_object, index)?
                .unwrap_or(Value::UNDEFINED))
        };
        let pc = element(self, PC)?.as_number().unwrap_or(0.0) as u32;
        let env = element(self, ENV)?
            .as_number()
            .map_or(NO_OBJECT, |env| env as u32);
        let callee = element(self, CALLEE)?;
        let callee_object = callee
            .as_object()
            .ok_or(Exn::Internal("generator callee"))?;
        let Kind::Closure { code, .. } = self.heap.object(callee_object)?.kind else {
            return Err(Exn::Internal("generator callee kind"));
        };
        let frame_size = usize::from(
            self.codes
                .get(code as usize)
                .ok_or(Exn::Internal("generator code"))?
                .frame_size,
        );
        let window = self.stack.len();
        let needed = window + frame_size;
        if needed > self.limits.max_stack_values || self.frames.len() >= self.limits.max_frames {
            return Err(self.throw_error(ErrorKind::Range, "Maximum call stack size exceeded"));
        }
        self.stack.resize(needed, Value::UNDEFINED);
        for offset in 0..frame_size {
            let value = element(self, REGISTERS + offset as u32)?;
            self.stack[window + offset] = value;
        }
        self.frames.push(Frame {
            code,
            pc,
            base: window as u32,
            env,
            callee,
            construct: Value::UNDEFINED,
            entry: true,
            generator: Value::object(generator),
        });
        Ok(())
    }
}
