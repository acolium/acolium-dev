//! Host-defined functions: Rust closures that script calls as ordinary functions, such as the
//! hooks of a test harness. A host function reads its arguments through [`HostCall`], may keep
//! an argument for later as a [`HostHandle`], and returns a [`HostValue`].

use std::cell::RefCell;
use std::rc::Rc;

use crate::builtins::Native;
use crate::heap;
use crate::shared_memory::SharedMemory;
use crate::string::JsStr;
use crate::value::Value;
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// A value passed between a host and script.
#[derive(Clone, Debug)]
pub enum HostValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    /// A new SharedArrayBuffer over these bytes, when passed to script.
    SharedMemory(SharedMemory),
}

/// A script value that the host keeps alive until it releases it with
/// [`crate::Runtime::release_handle`]. A handle names its runtime and the use of its slot, so a
/// released handle, or one of another runtime, never reaches a value kept later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostHandle {
    runtime: u32,
    slot: u32,
    generation: u32,
}

/// The identity of the next runtime that keeps a host value; 0 is never used.
static NEXT_RUNTIME_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// A new runtime identity for host handles. After 2^32 - 1 runtimes the identities repeat.
pub(crate) fn new_runtime_id() -> u32 {
    loop {
        let id = NEXT_RUNTIME_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if id != 0 {
            return id;
        }
    }
}

/// Why a host function did not return a value: a script exception that one of the
/// [`HostCall`] methods raised, which goes on unwinding, or a TypeError the host raises.
#[derive(Debug)]
pub struct HostError(HostErrorKind);

#[derive(Debug)]
enum HostErrorKind {
    Engine(Exn),
    TypeError(String),
}

impl HostError {
    /// A TypeError with `message`, thrown to the caller.
    #[must_use]
    pub fn type_error(message: &str) -> Self {
        Self(HostErrorKind::TypeError(message.to_owned()))
    }
}

impl From<Exn> for HostError {
    fn from(error: Exn) -> Self {
        Self(HostErrorKind::Engine(error))
    }
}

/// The body of a host function.
pub type HostFunction = Box<dyn FnMut(&mut HostCall<'_>) -> Result<HostValue, HostError>>;

/// One call of a host function: its arguments, and what the host may do with them.
pub struct HostCall<'a> {
    vm: &'a mut Vm,
    args: &'a [Value],
}

impl HostCall<'_> {
    /// The number of arguments.
    #[must_use]
    pub fn len(&self) -> usize {
        self.args.len()
    }

    /// Whether the call has no arguments.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.args.is_empty()
    }

    fn arg(&self, index: usize) -> Value {
        self.args.get(index).copied().unwrap_or(Value::UNDEFINED)
    }

    /// Whether argument `index` is undefined or missing.
    #[must_use]
    pub fn is_undefined(&self, index: usize) -> bool {
        self.arg(index).is_undefined()
    }

    /// ToString of argument `index`, which may call script.
    pub fn string(&mut self, index: usize) -> Result<String, HostError> {
        let value = self.arg(index);
        Ok(self.vm.coerce_js_string(value)?.to_rust_string())
    }

    /// ToNumber of argument `index`, which may call script.
    pub fn number(&mut self, index: usize) -> Result<f64, HostError> {
        let value = self.arg(index);
        Ok(self.vm.coerce_number(value)?)
    }

    /// The bytes of argument `index` when it is a SharedArrayBuffer or a typed array over one.
    pub fn shared_memory(&mut self, index: usize) -> Result<Option<SharedMemory>, HostError> {
        let value = self.arg(index);
        if let Some(memory) = self.vm.shared_memory_of(value)? {
            return Ok(Some(memory));
        }
        let Some(object) = value.as_object() else {
            return Ok(None);
        };
        match crate::typed_array::view(self.vm, object)? {
            Some(view) => Ok(self.vm.shared_memory_of(Value::object(view.buffer))?),
            None => Ok(None),
        }
    }

    /// Keeps argument `index` alive for the host, which may call it later with
    /// [`crate::Runtime::call_handle`]; a TypeError when it is not callable.
    pub fn keep_function(&mut self, index: usize) -> Result<HostHandle, HostError> {
        let value = self.arg(index);
        if !self.vm.is_callable(value) {
            return Err(HostError::type_error("expected a function"));
        }
        Ok(self.vm.keep_host_value(value)?)
    }
}

impl Vm {
    /// Defines the global `name` as a host function.
    pub(crate) fn define_host_function(
        &mut self,
        name: &str,
        function: HostFunction,
    ) -> VmResult<()> {
        let index = u32::try_from(self.host_functions.len()).map_err(|_| Exn::OutOfMemory)?;
        self.host_functions
            .try_reserve(1)
            .map_err(|_| Exn::OutOfMemory)?;
        self.host_functions.push(Rc::new(RefCell::new(function)));
        let bound = [Value::number(f64::from(index))];
        let value = self.bound_native(Native::HostFunction, Value::UNDEFINED, &bound)?;
        let atom = self.heap.intern_str(name)?;
        self.heap.add_property_with(
            self.realm.global,
            atom,
            value,
            heap::ATTR_WRITABLE | heap::ATTR_CONFIGURABLE,
        )?;
        Ok(())
    }

    /// Roots `value` for the host in `host_handles`.
    pub(crate) fn keep_host_value(&mut self, value: Value) -> VmResult<HostHandle> {
        // A slot whose generation is spent is retired rather than reused.
        let vacant = self
            .host_handles
            .iter()
            .zip(&self.host_handle_generations)
            .position(|(slot, &generation)| slot.is_none() && generation != u32::MAX);
        if let Some(index) = vacant {
            self.host_handles[index] = Some(value);
            return Ok(HostHandle {
                runtime: self.host_runtime_id,
                slot: index as u32,
                generation: self.host_handle_generations[index],
            });
        }
        let index = u32::try_from(self.host_handles.len()).map_err(|_| Exn::OutOfMemory)?;
        self.host_handles
            .try_reserve(1)
            .map_err(|_| Exn::OutOfMemory)?;
        self.host_handle_generations
            .try_reserve(1)
            .map_err(|_| Exn::OutOfMemory)?;
        self.host_handles.push(Some(value));
        self.host_handle_generations.push(0);
        Ok(HostHandle {
            runtime: self.host_runtime_id,
            slot: index,
            generation: 0,
        })
    }

    /// The slot of `handle` while it is a live handle of this runtime.
    fn host_slot(&self, handle: HostHandle) -> Option<usize> {
        let index = handle.slot as usize;
        let live = handle.runtime == self.host_runtime_id
            && self.host_handle_generations.get(index) == Some(&handle.generation)
            && self.host_handles.get(index).is_some_and(Option::is_some);
        live.then_some(index)
    }

    /// The value the host keeps under `handle`.
    pub(crate) fn host_value(&self, handle: HostHandle) -> Option<Value> {
        self.host_slot(handle)
            .and_then(|index| self.host_handles[index])
    }

    /// Stops keeping `handle`'s value. A handle released before, or of another runtime, is
    /// ignored.
    pub(crate) fn release_host_value(&mut self, handle: HostHandle) {
        if let Some(index) = self.host_slot(handle) {
            self.host_handles[index] = None;
            let generation = &mut self.host_handle_generations[index];
            *generation = generation.saturating_add(1);
        }
    }

    /// The script value of a host value.
    pub(crate) fn host_value_to_script(&mut self, value: &HostValue) -> VmResult<Value> {
        Ok(match value {
            HostValue::Undefined => Value::UNDEFINED,
            HostValue::Null => Value::NULL,
            HostValue::Bool(boolean) => Value::bool(*boolean),
            HostValue::Number(number) => Value::number(*number),
            HostValue::String(text) => self.alloc_string_value(JsStr::from_str_lossless(text))?,
            HostValue::SharedMemory(memory) => self.shared_array_buffer(memory)?,
        })
    }
}

/// Runs host function `args[0]` (its index, bound when it was defined) with the other arguments.
pub(crate) fn call(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let index = args
        .first()
        .and_then(|value| value.as_number())
        .ok_or(Exn::Internal("host function index"))? as usize;
    let function = vm
        .host_functions
        .get(index)
        .cloned()
        .ok_or(Exn::Internal("unknown host function"))?;
    let Ok(mut body) = function.try_borrow_mut() else {
        return Err(vm.throw_error(ErrorKind::Type, "host function called re-entrantly"));
    };
    let mut call = HostCall {
        vm,
        args: args.get(1..).unwrap_or_default(),
    };
    let result = body(&mut call);
    drop(body);
    match result {
        Ok(value) => vm.host_value_to_script(&value),
        Err(HostError(HostErrorKind::Engine(error))) => Err(error),
        Err(HostError(HostErrorKind::TypeError(message))) => {
            Err(vm.throw_error(ErrorKind::Type, &message))
        }
    }
}
