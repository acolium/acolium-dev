//! Host-defined functions: Rust closures that script calls as ordinary functions, such as the
//! hooks of a test harness. A host function reads its arguments through [`HostCall`], may keep
//! an argument for later as a [`HostHandle`], and returns a [`HostValue`].
//!
//! A host never sees a raw value, as a collection may move what it refers to. It holds script
//! values by handle, and passes them back to script with [`HostValue::Handle`].

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use crate::Completion;
use crate::Receiver;
use crate::builtins::Native;
use crate::heap::{ATTR_DEFAULT, Atom, Kind};
use crate::ops::{Key, PropertyDescriptor};
use crate::shared_memory::SharedMemory;
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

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
    /// The script value that the host keeps under this handle, with its identity. The handle
    /// stays the host's to release.
    Handle(HostHandle),
    /// A new plain object with these properties.
    Object(Vec<(HostKey, HostValue)>),
    /// A new array of these elements.
    Array(Vec<HostValue>),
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

/// A property name that a runtime has looked up once, by [`crate::Runtime::keep_name`]. To use it
/// is faster than to use its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostName {
    runtime: u32,
    index: u32,
}

/// The name of a property of a new object: text, or a name that the runtime knows already.
#[derive(Clone, Debug)]
pub enum HostKey {
    Text(Cow<'static, str>),
    Name(HostName),
}

impl From<&'static str> for HostKey {
    fn from(text: &'static str) -> Self {
        Self::Text(Cow::Borrowed(text))
    }
}

impl From<String> for HostKey {
    fn from(text: String) -> Self {
        Self::Text(Cow::Owned(text))
    }
}

impl From<HostName> for HostKey {
    fn from(name: HostName) -> Self {
        Self::Name(name)
    }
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
/// [`HostCall`] methods raised, which goes on unwinding, or an error the host raises.
#[derive(Debug)]
pub struct HostError(HostErrorKind);

#[derive(Debug)]
enum HostErrorKind {
    Engine(Exn),
    Thrown(ErrorKind, String),
}

impl HostError {
    /// A TypeError with `message`, thrown to the caller.
    #[must_use]
    pub fn type_error(message: &str) -> Self {
        Self(HostErrorKind::Thrown(ErrorKind::Type, message.to_owned()))
    }

    /// An Error with `message`, thrown to the caller.
    #[must_use]
    pub fn error(message: &str) -> Self {
        Self(HostErrorKind::Thrown(ErrorKind::Error, message.to_owned()))
    }
}

impl From<Exn> for HostError {
    fn from(error: Exn) -> Self {
        Self(HostErrorKind::Engine(error))
    }
}

/// The body of a host function.
pub type HostFunction = Box<dyn FnMut(&mut HostCall<'_>) -> Result<HostValue, HostError>>;

/// A host function that can be called again while it runs, by script that it calls.
pub(crate) type SharedHostFunction = Rc<dyn Fn(&mut HostCall<'_>) -> Result<HostValue, HostError>>;

/// How the engine holds a host function.
#[derive(Clone)]
pub(crate) enum HostBody {
    Exclusive(Rc<RefCell<HostFunction>>),
    Shared(SharedHostFunction),
}

impl HostBody {
    pub(crate) fn exclusive(function: HostFunction) -> Self {
        Self::Exclusive(Rc::new(RefCell::new(function)))
    }

    pub(crate) fn shared(
        function: impl Fn(&mut HostCall<'_>) -> Result<HostValue, HostError> + 'static,
    ) -> Self {
        Self::Shared(Rc::new(function))
    }
}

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

    /// Keeps argument `index` alive for the host, whatever it is.
    pub fn keep(&mut self, index: usize) -> Result<HostHandle, HostError> {
        Ok(self.vm.keep_host_value(self.arg(index))?)
    }

    /// Stops keeping the value under `handle`.
    pub fn release(&mut self, handle: HostHandle) {
        self.vm.release_host_value(handle);
    }

    /// Argument `index` as it is, without a conversion and so without calling script.
    pub fn value(&mut self, index: usize) -> Result<Completion, HostError> {
        Ok(self.vm.completion_of(self.arg(index))?)
    }

    /// Whether argument `index` is a string with a lone surrogate, for which a Rust string has
    /// U+FFFD instead.
    pub fn has_lone_surrogate(&mut self, index: usize) -> Result<bool, HostError> {
        Ok(self.vm.has_lone_surrogate(self.arg(index))?)
    }

    /// The property `name` of argument `index`, which may call a getter.
    pub fn property(&mut self, index: usize, name: &str) -> Result<Completion, HostError> {
        let value = self.vm.host_property(self.arg(index), name)?;
        Ok(self.vm.completion_of(value)?)
    }

    /// As [`HostCall::property`], for a name that the runtime knows.
    pub fn named_property(
        &mut self,
        index: usize,
        name: HostName,
    ) -> Result<Completion, HostError> {
        let key = self.vm.known_host_key(name)?;
        let value = self.vm.get_by_key(self.arg(index), key)?;
        Ok(self.vm.completion_of(value)?)
    }

    /// Calls the function kept under `handle`. The promise jobs that it queues stay queued. What
    /// it throws goes on to the caller of this host function if that returns the error.
    pub fn call(
        &mut self,
        handle: HostHandle,
        receiver: Receiver,
        args: &[HostValue],
    ) -> Result<Completion, HostError> {
        let base = self.vm.native_roots.len();
        let result = self.vm.call_host_value(handle, receiver, args, false);
        self.vm.native_roots.truncate(base);
        Ok(self.vm.completion_of(result?)?)
    }
}

impl Vm {
    /// Defines the global `name` as a host function.
    pub(crate) fn define_host_function(
        &mut self,
        name: &str,
        function: HostFunction,
    ) -> VmResult<()> {
        let value = self.new_host_function(HostBody::exclusive(function))?;
        self.define_host_property(self.realm.global, name, value, false)
    }

    /// A function that calls `function`, which stays until the runtime ends.
    pub(crate) fn new_host_function(&mut self, function: HostBody) -> VmResult<Value> {
        let index = u32::try_from(self.host_functions.len()).map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.host_functions
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        let bound = [Value::number(f64::from(index))];
        let value = self.bound_native(Native::HostFunction, Value::UNDEFINED, &bound)?;
        self.host_functions.push(function);
        Ok(value)
    }

    /// Roots `value` for the host in `host_handles`.
    pub(crate) fn keep_host_value(&mut self, value: Value) -> VmResult<HostHandle> {
        let slot = match self.free_host_handles.pop() {
            Some(slot) => {
                self.host_handles[slot as usize] = Some(value);
                slot
            }
            None => {
                let slot =
                    u32::try_from(self.host_handles.len()).map_err(|_| Exn::OUT_OF_MEMORY)?;
                let count = self.host_handles.len() + 1;
                self.host_handles
                    .try_reserve(1)
                    .and_then(|()| self.host_handle_generations.try_reserve(1))
                    .and_then(|()| self.free_host_handles.try_reserve(count))
                    .map_err(|_| Exn::OUT_OF_MEMORY)?;
                self.host_handles.push(Some(value));
                self.host_handle_generations.push(0);
                slot
            }
        };
        Ok(HostHandle {
            runtime: self.host_runtime_id,
            slot,
            generation: self.host_handle_generations[slot as usize],
        })
    }

    /// The number of values that the host keeps.
    pub(crate) fn kept_host_values(&self) -> usize {
        self.host_handles.iter().flatten().count()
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
            // A slot whose generation is spent is not used again.
            if *generation != u32::MAX {
                self.free_host_handles.push(index as u32);
            }
        }
    }

    /// The script value of a host value.
    pub(crate) fn host_value_to_script(&mut self, value: &HostValue) -> VmResult<Value> {
        Ok(match value {
            HostValue::Undefined => Value::UNDEFINED,
            HostValue::Null => Value::NULL,
            HostValue::Bool(boolean) => Value::bool(*boolean),
            HostValue::Number(number) => Value::number(*number),
            HostValue::String(text) => self.text_value(text)?,
            HostValue::SharedMemory(memory) => self.shared_array_buffer(memory)?,
            HostValue::Handle(handle) => self.live_host_value(*handle)?,
            HostValue::Object(properties) => {
                let proto = Value::object(self.realm.object_proto);
                let object = self.heap.alloc_object(proto, Kind::Ordinary)?;
                for (name, value) in properties {
                    let value = self.host_value_to_script(value)?;
                    let key = match name {
                        HostKey::Text(text) => self.host_key(text)?,
                        HostKey::Name(name) => self.known_host_key(*name)?,
                    };
                    self.add_host_property(object, key, value)?;
                }
                Value::object(object)
            }
            HostValue::Array(elements) => {
                let array = crate::builtins::new_array(self)?;
                for (index, element) in elements.iter().enumerate() {
                    let element = self.host_value_to_script(element)?;
                    let index = u32::try_from(index).map_err(|_| Exn::OUT_OF_MEMORY)?;
                    crate::builtins::store_element(self, array, index, element)?;
                }
                Value::object(array)
            }
        })
    }

    /// Adds a data property to a new plain object, or gives it another value if it has it.
    fn add_host_property(&mut self, object: ObjRef, key: Key, value: Value) -> VmResult<()> {
        if let Key::Atom(atom) = key {
            if self
                .heap
                .own_slot(self.heap.object(object)?, atom)
                .is_none()
            {
                self.heap
                    .add_property_with(object, atom, value, ATTR_DEFAULT)?;
                return Ok(());
            }
        }
        let descriptor = PropertyDescriptor {
            value: Some(value),
            writable: Some(true),
            enumerable: Some(true),
            configurable: Some(true),
            ..PropertyDescriptor::default()
        };
        self.define_property(object, key, descriptor)?;
        Ok(())
    }

    fn host_key(&mut self, name: &str) -> VmResult<Key> {
        // Only text that starts with a digit can be an array index.
        if !name.starts_with(|first: char| first.is_ascii_digit()) {
            return Ok(Key::Atom(self.heap.intern_str(name)?));
        }
        let name = self.text_value(name)?;
        self.property_key(name, true)
    }

    /// Keeps the name `text` until the runtime ends.
    pub(crate) fn keep_host_name(&mut self, text: &str) -> VmResult<HostName> {
        let index = u32::try_from(self.host_names.len()).map_err(|_| Exn::OUT_OF_MEMORY)?;
        self.host_names
            .try_reserve(1)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        let key = self.host_key(text)?;
        self.host_names.push(key);
        Ok(HostName {
            runtime: self.host_runtime_id,
            index,
        })
    }

    /// The key of `name`. To use one of another runtime is a mistake of the host.
    fn known_host_key(&self, name: HostName) -> VmResult<Key> {
        let known = (name.runtime == self.host_runtime_id)
            .then(|| self.host_names.get(name.index as usize));
        (known.flatten().copied()).ok_or(Exn(&Failure::Internal("unknown host name")))
    }

    /// The value under `handle`. To use one that was released is a mistake of the host, which
    /// script cannot catch.
    pub(crate) fn live_host_value(&self, handle: HostHandle) -> VmResult<Value> {
        self.host_value(handle)
            .ok_or(Exn(&Failure::Internal("released host handle")))
    }

    /// The property `name` of `target`.
    pub(crate) fn host_property(&mut self, target: Value, name: &str) -> VmResult<Value> {
        let key = self.host_key(name)?;
        self.get_by_key(target, key)
    }

    /// Assigns to the property `name` of the value under `target`, as strict code does.
    pub(crate) fn set_host_property(
        &mut self,
        target: HostHandle,
        name: &str,
        value: &HostValue,
    ) -> VmResult<()> {
        let target = self.live_host_value(target)?;
        let value = self.host_value_to_script(value)?;
        let name = self.text_value(name)?;
        self.set_keyed_throwing(target, name, value)
    }

    /// Calls the function under `handle`. This leaves values in `native_roots` for the caller to
    /// remove. `outside` tells that no script or native function runs.
    pub(crate) fn call_host_value(
        &mut self,
        handle: HostHandle,
        receiver: Receiver,
        args: &[HostValue],
        outside: bool,
    ) -> VmResult<Value> {
        let function = self.live_host_value(handle)?;
        let this = match receiver {
            Receiver::Undefined => Value::UNDEFINED,
            Receiver::Global => Value::object(self.realm.global),
            Receiver::Handle(handle) => self.live_host_value(handle)?,
        };
        let base = self.native_roots.len();
        for arg in args {
            let value = self.host_value_to_script(arg)?;
            self.native_roots.push(value);
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(args.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        values.extend_from_slice(&self.native_roots[base..]);
        if outside {
            self.call_value_from_host(function, this, &values)
        } else {
            self.call_value(function, this, &values)
        }
    }

    pub(crate) fn has_lone_surrogate(&mut self, value: Value) -> VmResult<bool> {
        let Some(string) = value.as_string() else {
            return Ok(false);
        };
        let length = self.heap.string_len(string)?;
        self.charge_text(length)?;
        Ok(match self.heap.flat(string)? {
            JsStr::Latin1(_) => false,
            JsStr::Utf16(units) => {
                char::decode_utf16(units.iter().copied()).any(|unit| unit.is_err())
            }
        })
    }

    /// What the host gets to see of `value`.
    pub(crate) fn completion_of(&mut self, value: Value) -> VmResult<Completion> {
        if let Some(number) = value.as_number() {
            return Ok(Completion::Number(number));
        }
        if let Some(boolean) = value.as_bool() {
            return Ok(Completion::Bool(boolean));
        }
        if value.is_null() {
            return Ok(Completion::Null);
        }
        if let Some(string) = value.as_string() {
            // Flattening a rope can require more heap than is available. Never return an
            // empty string on that failure: it would silently corrupt an eval result.
            let text = self.heap.flat(string)?;
            return Ok(Completion::String(text.to_rust_string()));
        }
        if value.is_bigint() {
            let number = self.read_bigint(value)?;
            return Ok(Completion::BigInt(
                number.to_string_radix(10, &mut self.meter())?,
            ));
        }
        if let Some(symbol) = value.as_symbol() {
            let description = self
                .heap
                .atoms
                .description(Atom(symbol))
                .map(JsStr::to_rust_string)
                .unwrap_or_default();
            return Ok(Completion::Symbol(format!("Symbol({description})")));
        }
        if let Some(object) = value.as_object() {
            let kind = self.heap.object(object)?.kind;
            return Ok(match kind {
                Kind::Closure { .. }
                | Kind::Native(..)
                | Kind::Bound { .. }
                | Kind::Wrapped { .. } => Completion::Function,
                _ => Completion::Object,
            });
        }
        Ok(Completion::Undefined)
    }
}

/// Runs host function `args[0]` (its index, bound when it was defined) with the other arguments.
pub(crate) fn call(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let index = args
        .first()
        .and_then(|value| value.as_number())
        .ok_or(Exn(&Failure::Internal("host function index")))? as usize;
    let function = vm
        .host_functions
        .get(index)
        .cloned()
        .ok_or(Exn(&Failure::Internal("unknown host function")))?;
    let mut call = HostCall {
        vm,
        args: args.get(1..).unwrap_or_default(),
    };
    let result = match &function {
        HostBody::Shared(body) => body(&mut call),
        HostBody::Exclusive(body) => match body.try_borrow_mut() {
            Ok(mut body) => body(&mut call),
            Err(_) => Err(HostError::type_error("host function called re-entrantly")),
        },
    };
    match result {
        Ok(value) => vm.host_value_to_script(&value),
        Err(HostError(HostErrorKind::Engine(error))) => Err(error),
        Err(HostError(HostErrorKind::Thrown(kind, message))) => Err(vm.throw_error(kind, &message)),
    }
}
