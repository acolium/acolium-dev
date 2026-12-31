//! acro-ecma behind the part of the API of `rquickjs` that the bindings of this crate use, so that
//! one set of bindings serves both engines.
//!
//! There is one difference that a binding has to know: a host function cannot call back into the
//! engine that is calling it. It has its arguments, copied, and makes its result from new values.
//! What needs the engine in between is two host functions with script around them.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::ops::Deref;
use std::rc::{Rc, Weak};
use std::string::String as Text;

use acro_ecma::{
    Completion, EvalError, HostCall, HostError, HostHandle, HostKey, HostName, HostValue, Limits,
    Receiver, ThrownDetails, ThrownKind, ThrownText,
};

use super::{InterruptState, ScriptExceptionDetails, ScriptThrownValueKind};

/// QuickJS-NG looks at the interrupt handler once in about as many calls and turns of loops, so
/// that a number of checks allows about as much work here.
const TICKS_PER_CHECK: u64 = 10_000;

/// How much of the stack limit one call of a script function counts for.
const BYTES_PER_CALL: usize = 32;

/// The bindings of this crate need this many nested calls, however small the limit is.
const LEAST_CALLS: usize = 256;

/// The properties of an object that a host function can read, if they are numbers. They are read
/// before it runs.
const READ_PROPERTIES: [&str; 3] = ["runtime", "generation", "node"];

/// `READ_PROPERTIES`, as the engine knows them.
type ReadNames = [HostName; READ_PROPERTIES.len()];

/// Why the engine or a host function has no result.
#[derive(Debug)]
pub(crate) enum Error {
    /// Script threw, or was stopped. [`take_exception`] tells what it threw.
    Exception,
    /// A value of another type was expected.
    Conversion(&'static str),
    /// A host function throws this TypeError.
    Type(&'static str),
    /// A host function throws this Error.
    Message(&'static str),
    /// The engine was asked for from a host function, or before there is a context.
    Unavailable,
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

impl From<Error> for HostError {
    fn from(error: Error) -> Self {
        match error {
            Error::Conversion(expected) => {
                HostError::type_error(&format!("a value is not {expected}"))
            }
            Error::Type(message) => HostError::type_error(message),
            Error::Message(message) => HostError::error(message),
            Error::Exception | Error::Unavailable => {
                HostError::error("the script engine is not available to a host function")
            }
        }
    }
}

/// Throws from a host function.
pub(crate) struct Exception;

impl Exception {
    pub(crate) fn throw_type(_ctx: &Ctx<'_>, message: &'static str) -> Error {
        Error::Type(message)
    }

    pub(crate) fn throw_message(_ctx: &Ctx<'_>, message: &'static str) -> Error {
        Error::Message(message)
    }
}

#[derive(Default)]
struct Shared {
    engine: RefCell<Option<acro_ecma::Runtime>>,
    names: Cell<Option<ReadNames>>,
    memory_limit: Cell<Option<usize>>,
    stack_limit: Cell<Option<usize>>,
    interrupts: RefCell<Option<Rc<Cell<InterruptState>>>>,
    /// Handles that nothing uses any more. They may be dropped while the engine runs, so they are
    /// released before it is used again.
    unused: RefCell<Vec<HostHandle>>,
    failure: RefCell<Option<ScriptExceptionDetails>>,
}

impl Shared {
    /// Runs `work` as one entry into the engine, within the checks that are left for the task.
    fn enter<T>(
        &self,
        work: impl FnOnce(&mut acro_ecma::Runtime) -> std::result::Result<T, EvalError>,
    ) -> Result<T> {
        let mut engine = self
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::Unavailable)?;
        let engine = engine.as_mut().ok_or(Error::Unavailable)?;
        self.release_unused(engine);
        let interrupts = self.interrupts.borrow().clone();
        if let Some(interrupts) = &interrupts {
            let checks = interrupts.get().remaining_checks as u64;
            engine.set_tick_budget(checks.saturating_add(1).saturating_mul(TICKS_PER_CHECK));
        }
        let result = work(engine);
        result.map_err(|error| {
            if let (EvalError::Interrupted(_), Some(interrupts)) = (&error, &interrupts) {
                interrupts.set(InterruptState {
                    remaining_checks: 0,
                    tripped: true,
                });
            }
            *self.failure.borrow_mut() = Some(details(&error, engine.thrown()));
            Error::Exception
        })
    }

    fn release_unused(&self, engine: &mut acro_ecma::Runtime) {
        for handle in self.unused.borrow_mut().drain(..) {
            engine.release_handle(handle);
        }
    }
}

/// What is known of the value that `error` reports.
fn details(error: &EvalError, thrown: Option<&ThrownDetails>) -> ScriptExceptionDetails {
    let split = |text: Option<ThrownText>| match text {
        Some(text) => (Some(text.text), text.truncated),
        None => (None, false),
    };
    let own_error = |name: &str, message: Text| ScriptExceptionDetails {
        thrown_value_kind: ScriptThrownValueKind::Error,
        name: Some(name.to_owned()),
        message: Some(message),
        stack: None,
        name_truncated: false,
        message_truncated: false,
        stack_truncated: false,
    };
    match (error, thrown) {
        (EvalError::Thrown { .. }, Some(thrown)) => {
            let (name, name_truncated) = split(thrown.name.clone());
            let (message, message_truncated) = split(thrown.message.clone());
            let (stack, stack_truncated) = split(thrown.stack.clone());
            ScriptExceptionDetails {
                thrown_value_kind: match thrown.kind {
                    ThrownKind::Error => ScriptThrownValueKind::Error,
                    ThrownKind::Object => ScriptThrownValueKind::Object,
                    ThrownKind::String => ScriptThrownValueKind::String,
                    ThrownKind::Number => ScriptThrownValueKind::Number,
                    ThrownKind::Boolean => ScriptThrownValueKind::Boolean,
                    ThrownKind::Null => ScriptThrownValueKind::Null,
                    ThrownKind::Undefined => ScriptThrownValueKind::Undefined,
                    ThrownKind::Symbol => ScriptThrownValueKind::Symbol,
                    ThrownKind::BigInt => ScriptThrownValueKind::BigInt,
                },
                name,
                message,
                stack,
                name_truncated,
                message_truncated,
                stack_truncated,
            }
        }
        (EvalError::Source(source), _) => own_error("SyntaxError", source.message.to_owned()),
        (EvalError::OutOfMemory, _) => own_error("InternalError", "out of memory".to_owned()),
        (error, _) => own_error("InternalError", error.to_string()),
    }
}

/// Lets the checks in `state` end script that runs too long.
pub(crate) fn install_interrupts(runtime: &Runtime, state: Rc<Cell<InterruptState>>) {
    *runtime.0.interrupts.borrow_mut() = Some(state);
}

/// The details of what script threw last.
pub(crate) fn take_exception(
    ctx: &Ctx<'_>,
    _reader: &ExceptionReader,
    _interrupts: &Cell<InterruptState>,
) -> ScriptExceptionDetails {
    let failure = ctx
        .shared
        .upgrade()
        .and_then(|shared| shared.failure.take());
    failure.unwrap_or_else(|| details(&EvalError::Internal("no exception"), None))
}

pub(crate) fn discard_exception(ctx: &Ctx<'_>) {
    if let Some(shared) = ctx.shared.upgrade() {
        shared.failure.take();
    }
}

/// The engine itself tells what was thrown, without running script.
#[derive(Clone)]
pub(crate) struct ExceptionReader;

impl ExceptionReader {
    pub(crate) fn install(_ctx: &Ctx<'_>) -> Result<Self> {
        Ok(Self)
    }
}

/// Runs `source` as an async function, and the jobs that it queues.
#[cfg(test)]
pub(crate) fn run_async(ctx: &Ctx<'_>, source: &str) -> Result<()> {
    ctx.eval::<(), _>(format!(
        "globalThis.__acroliumDone = false; (async () => {{ {source}\n }})().then(() => {{ __acroliumDone = true; }}); undefined"
    ))?;
    let shared = ctx.shared.upgrade().ok_or(Error::Unavailable)?;
    while shared.enter(acro_ecma::Runtime::run_one_job)? {}
    let done = ctx.eval::<bool, _>("__acroliumDone")?;
    done.then_some(()).ok_or(Error::Exception)
}

#[cfg(test)]
pub(crate) fn heap_bytes(context: &Context) -> i64 {
    let engine = context.0.0.engine.borrow();
    engine
        .as_ref()
        .map_or(0, |engine| engine.heap_stats().used_bytes as i64)
}

#[derive(Clone)]
pub(crate) struct Runtime(Rc<Shared>);

impl Runtime {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self(Rc::default()))
    }

    /// Takes effect when the context is made.
    pub(crate) fn set_memory_limit(&self, bytes: usize) {
        self.0.memory_limit.set(Some(bytes));
    }

    /// Takes effect when the context is made.
    pub(crate) fn set_max_stack_size(&self, bytes: usize) {
        self.0.stack_limit.set(Some(bytes));
    }

    pub(crate) fn is_job_pending(&self) -> bool {
        self.0
            .engine
            .borrow()
            .as_ref()
            .is_some_and(acro_ecma::Runtime::has_pending_jobs)
    }

    pub(crate) fn execute_pending_job(&self) -> std::result::Result<bool, JobException> {
        self.0
            .enter(acro_ecma::Runtime::run_one_job)
            .map_err(|_| JobException(Context(self.clone())))
    }

    #[cfg(test)]
    pub(crate) fn run_gc(&self) {
        if let Some(engine) = self.0.engine.borrow_mut().as_mut() {
            self.0.release_unused(engine);
            engine.collect_garbage();
        }
    }
}

/// The context in which a job failed.
pub(crate) struct JobException(pub(crate) Context);

#[derive(Clone)]
pub(crate) struct Context(Runtime);

impl Context {
    pub(crate) fn full(runtime: &Runtime) -> Result<Self> {
        let shared = &runtime.0;
        let mut limits = Limits::default();
        if let Some(bytes) = shared.memory_limit.get() {
            limits.heap_bytes = bytes;
        }
        if let Some(bytes) = shared.stack_limit.get() {
            // The limits of this crate suit QuickJS-NG, whose parser needs less stack. The default
            // is right for the 2 MiB that a thread of this crate has.
            limits.native_stack_bytes = bytes.max(limits.native_stack_bytes);
            // Functions of script that call each other use no native stack, so the limit is
            // turned into a number of calls.
            limits.frames = (bytes / BYTES_PER_CALL).clamp(LEAST_CALLS, limits.frames);
        }
        let mut engine = acro_ecma::Runtime::new(limits).map_err(|_| Error::Unavailable)?;
        let mut name = |index: usize| {
            let name = engine.keep_name(READ_PROPERTIES[index]);
            name.map_err(|_| Error::Unavailable)
        };
        let names = [name(0)?, name(1)?, name(2)?];
        shared.names.set(Some(names));
        *shared.engine.borrow_mut() = Some(engine);
        Ok(Self(runtime.clone()))
    }

    pub(crate) fn with<R>(&self, work: impl for<'js> FnOnce(Ctx<'js>) -> R) -> R {
        work(Ctx::of(Rc::downgrade(&self.0.0)))
    }
}

/// The engine, for as long as `'js`. The lifetime is there to match that of `rquickjs`.
#[derive(Clone)]
pub(crate) struct Ctx<'js> {
    shared: Weak<Shared>,
    scope: PhantomData<&'js ()>,
}

impl<'js> Ctx<'js> {
    fn of(shared: Weak<Shared>) -> Self {
        Self {
            shared,
            scope: PhantomData,
        }
    }

    fn enter<T>(
        &self,
        work: impl FnOnce(&mut acro_ecma::Runtime) -> std::result::Result<T, EvalError>,
    ) -> Result<T> {
        self.shared.upgrade().ok_or(Error::Unavailable)?.enter(work)
    }

    /// The value under `handle`, which this now owns.
    fn value(&self, handle: HostHandle) -> Result<Value<'js>> {
        // Released with the value, unless an object keeps it.
        let kept = Rc::new(Kept {
            handle,
            shared: self.shared.clone(),
        });
        let repr = self.enter(|engine| {
            let seen = engine.handle_value(handle)?;
            Repr::seen(
                seen,
                || engine.has_lone_surrogate(handle),
                || Held::Kept(kept),
            )
        })?;
        Ok(Value::of(repr))
    }

    /// Runs `source` as strict code in the global scope.
    pub(crate) fn eval<V: FromValue<'js>, S: AsRef<str>>(&self, source: S) -> Result<V> {
        let handle = self.enter(|engine| engine.eval_task_kept(source.as_ref(), true))?;
        V::from_value(self.value(handle)?)
    }

    pub(crate) fn globals(&self) -> Object<'js> {
        let global = self
            .enter(acro_ecma::Runtime::keep_global)
            .and_then(|handle| Object::from_value(self.value(handle)?));
        // A host function cannot reach it: to use this object fails there.
        global.unwrap_or_else(|_| Object::of(Held::empty()))
    }
}

/// A script value that stays alive for as long as this.
struct Kept {
    handle: HostHandle,
    shared: Weak<Shared>,
}

impl Drop for Kept {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.upgrade() {
            shared.unused.borrow_mut().push(self.handle);
        }
    }
}

/// A script value, or a new one that script has not seen yet.
#[derive(Clone)]
pub(crate) struct Value<'js> {
    repr: Repr,
    scope: PhantomData<&'js ()>,
}

#[derive(Clone)]
enum Repr {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    /// `None` stands for a string with a lone surrogate, which no Rust string can hold.
    String(Option<Text>),
    Symbol,
    BigInt,
    Object(Held),
}

#[derive(Clone)]
enum Held {
    Kept(Rc<Kept>),
    /// What was read of an argument of a host function: `READ_PROPERTIES`, with NaN for what is
    /// not a number.
    Read([f64; READ_PROPERTIES.len()]),
    /// The properties of an object that is made when script gets it.
    New(Rc<RefCell<Vec<(&'static str, Repr)>>>),
    /// The elements of an array that is made when script gets it.
    NewArray(Rc<RefCell<Vec<Repr>>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Type {
    Undefined,
    Null,
    Bool,
    Int,
    Float,
    String,
    Symbol,
    BigInt,
    Object,
}

impl Held {
    /// An object of which nothing can be read.
    fn empty() -> Self {
        Self::Read([f64::NAN; READ_PROPERTIES.len()])
    }
}

impl Repr {
    /// What the engine shows of a value. `lone` tells whether that is a string with a lone
    /// surrogate.
    fn seen<E>(
        value: Completion,
        lone: impl FnOnce() -> std::result::Result<bool, E>,
        object: impl FnOnce() -> Held,
    ) -> std::result::Result<Self, E> {
        Ok(match value {
            Completion::Undefined => Self::Undefined,
            Completion::Null => Self::Null,
            Completion::Bool(value) => Self::Bool(value),
            Completion::Number(value) => Self::Number(value),
            Completion::String(value) => {
                let lone = value.contains(char::REPLACEMENT_CHARACTER) && lone()?;
                Self::String((!lone).then_some(value))
            }
            Completion::Symbol(_) => Self::Symbol,
            Completion::BigInt(_) => Self::BigInt,
            Completion::Function | Completion::Object => Self::Object(object()),
        })
    }

    /// This may drop the last use of a handle, which the engine releases when it is entered next.
    /// `names` are the names that need not be looked up by their text.
    fn into_host(self, names: Option<&ReadNames>) -> HostValue {
        match self {
            // Values of these kinds are not made here, and those of script are not passed on.
            Self::Undefined | Self::String(None) | Self::Symbol | Self::BigInt => {
                HostValue::Undefined
            }
            Self::Null => HostValue::Null,
            Self::Bool(value) => HostValue::Bool(value),
            Self::Number(value) => HostValue::Number(value),
            Self::String(Some(value)) => HostValue::String(value),
            Self::Object(Held::Kept(kept)) => HostValue::Handle(kept.handle),
            // An argument is not passed on.
            Self::Object(Held::Read(_)) => HostValue::Undefined,
            Self::Object(Held::New(properties)) => {
                let key = |name: &'static str| {
                    let index = READ_PROPERTIES.iter().position(|known| *known == name);
                    let known = index.and_then(|index| Some(names?[index]));
                    known.map_or_else(|| HostKey::from(name), HostKey::from)
                };
                let properties = Rc::try_unwrap(properties)
                    .map_or_else(|shared| shared.borrow().clone(), RefCell::into_inner);
                HostValue::Object(
                    (properties.into_iter())
                        .map(|(name, value)| (key(name), value.into_host(names)))
                        .collect(),
                )
            }
            Self::Object(Held::NewArray(elements)) => {
                let elements = Rc::try_unwrap(elements)
                    .map_or_else(|shared| shared.borrow().clone(), RefCell::into_inner);
                HostValue::Array(
                    (elements.into_iter())
                        .map(|element| element.into_host(names))
                        .collect(),
                )
            }
        }
    }
}

impl<'js> Value<'js> {
    fn of(repr: Repr) -> Self {
        Self {
            repr,
            scope: PhantomData,
        }
    }

    pub(crate) fn new_null(_ctx: Ctx<'js>) -> Self {
        Self::of(Repr::Null)
    }

    pub(crate) fn new_bool(_ctx: Ctx<'js>, value: bool) -> Self {
        Self::of(Repr::Bool(value))
    }

    pub(crate) fn type_of(&self) -> Type {
        match self.repr {
            Repr::Undefined => Type::Undefined,
            Repr::Null => Type::Null,
            Repr::Bool(_) => Type::Bool,
            Repr::Number(value) if value == f64::from(value as i32) => Type::Int,
            Repr::Number(_) => Type::Float,
            Repr::String(_) => Type::String,
            Repr::Symbol => Type::Symbol,
            Repr::BigInt => Type::BigInt,
            Repr::Object(_) => Type::Object,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self.repr {
            Repr::Bool(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn as_number(&self) -> Option<f64> {
        match self.repr {
            Repr::Number(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn into_string(self) -> Option<String<'js>> {
        match self.repr {
            Repr::String(text) => Some(String {
                text,
                scope: PhantomData,
            }),
            _ => None,
        }
    }
}

/// A copy of a string of script. One with a lone surrogate cannot be turned into text.
pub(crate) struct String<'js> {
    text: Option<Text>,
    scope: PhantomData<&'js ()>,
}

impl String<'_> {
    fn text(&self) -> Result<&Text> {
        self.text
            .as_ref()
            .ok_or(Error::Conversion("well-formed text"))
    }

    pub(crate) fn to_string(&self) -> Result<Text> {
        Ok(self.text()?.clone())
    }

    pub(crate) fn to_cstring(&self) -> Result<CString<'_>> {
        Ok(CString(self.text()?))
    }
}

pub(crate) struct CString<'a>(&'a str);

impl CString<'_> {
    pub(crate) fn as_str(&self) -> &str {
        self.0
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Clone)]
pub(crate) struct Object<'js>(Value<'js>);

impl<'js> Object<'js> {
    pub(crate) fn new(_ctx: Ctx<'js>) -> Result<Self> {
        Ok(Self::of(Held::New(Rc::default())))
    }

    fn of(held: Held) -> Self {
        Self(Value::of(Repr::Object(held)))
    }

    pub(crate) fn into_value(self) -> Value<'js> {
        self.0
    }

    pub(crate) fn get<K: AsRef<str>, V: FromValue<'js>>(&self, name: K) -> Result<V> {
        let name = name.as_ref();
        let Repr::Object(held) = &self.0.repr else {
            return Err(Error::Unavailable);
        };
        match held {
            Held::Kept(kept) => {
                let ctx = Ctx::of(kept.shared.clone());
                let handle = ctx.enter(|engine| engine.keep_property(kept.handle, name))?;
                V::from_value(ctx.value(handle)?)
            }
            Held::Read(properties) => {
                let index = READ_PROPERTIES.iter().position(|own| *own == name);
                let number = properties[index.ok_or(Error::Unavailable)?];
                V::from_value(Value::of(if number.is_nan() {
                    Repr::Undefined
                } else {
                    Repr::Number(number)
                }))
            }
            Held::New(_) | Held::NewArray(_) => Err(Error::Unavailable),
        }
    }

    pub(crate) fn set<V: IntoValue<'js>>(&self, name: &'static str, value: V) -> Result<()> {
        let value = value.into_value().repr;
        match &self.0.repr {
            Repr::Object(Held::New(properties)) => {
                properties.borrow_mut().push((name, value));
                Ok(())
            }
            Repr::Object(Held::Kept(kept)) => Ctx::of(kept.shared.clone()).enter(|engine| {
                engine.set_property(kept.handle, name, &value.clone().into_host(None))
            }),
            _ => Err(Error::Unavailable),
        }
    }

    /// Defines a property as `property` has it.
    pub(crate) fn prop(&self, name: &str, property: Property<'js>) -> Result<()> {
        let Repr::Object(Held::Kept(kept)) = &self.0.repr else {
            return Err(Error::Unavailable);
        };
        let define: Function = Ctx::of(kept.shared.clone()).eval(
            "(target, name, value, configurable) => { Object.defineProperty(target, name, { value, configurable }); }",
        )?;
        define.call((self.clone(), name, property.value, property.configurable))
    }
}

pub(crate) struct Property<'js> {
    value: Value<'js>,
    configurable: bool,
}

impl<'js> From<Object<'js>> for Property<'js> {
    fn from(object: Object<'js>) -> Self {
        Self {
            value: object.0,
            configurable: false,
        }
    }
}

impl Property<'_> {
    pub(crate) fn configurable(mut self) -> Self {
        self.configurable = true;
        self
    }
}

/// An array that is made when script gets it.
pub(crate) struct Array<'js>(Value<'js>, Rc<RefCell<Vec<Repr>>>);

impl<'js> Array<'js> {
    pub(crate) fn new(_ctx: Ctx<'js>) -> Result<Self> {
        let elements = Rc::<RefCell<Vec<Repr>>>::default();
        let held = Held::NewArray(Rc::clone(&elements));
        Ok(Self(Value::of(Repr::Object(held)), elements))
    }

    pub(crate) fn set<V: IntoValue<'js>>(&self, index: usize, value: V) -> Result<()> {
        let mut elements = self.1.borrow_mut();
        if index >= elements.len() {
            elements.resize(index + 1, Repr::Undefined);
        }
        elements[index] = value.into_value().repr;
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Function<'js> {
    kept: Rc<Kept>,
    scope: PhantomData<&'js ()>,
}

impl<'js> Function<'js> {
    fn of(kept: Rc<Kept>) -> Self {
        Self {
            kept,
            scope: PhantomData,
        }
    }

    /// A function whose calls run `body` with their arguments. It lives as long as the engine.
    pub(crate) fn new<P, F: HostBody<'js, P> + 'static>(ctx: Ctx<'js>, body: F) -> Result<Self> {
        let shared = ctx.shared.clone();
        let names = (shared.upgrade())
            .and_then(|shared| shared.names.get())
            .ok_or(Error::Unavailable)?;
        let handle = ctx.enter(|engine| {
            let ctx = Ctx::of(shared.clone());
            engine.keep_shared_host_function(move |call| body.run(&ctx, &names, call))
        })?;
        Ok(Self::of(Rc::new(Kept { handle, shared })))
    }

    /// Queues a call after the jobs that wait.
    #[cfg(test)]
    pub(crate) fn defer(&self, (): ()) -> Result<()> {
        Ctx::of(self.kept.shared.clone()).enter(|engine| engine.queue_call(self.kept.handle))
    }

    /// Calls the function with an undefined `this`. The jobs that it queues stay queued.
    pub(crate) fn call<A: Arguments<'js>, R: FromValue<'js>>(&self, args: A) -> Result<R> {
        let ctx = Ctx::of(self.kept.shared.clone());
        let values = args.into_values();
        // `values` keeps the handles alive until the call is over.
        let args: Vec<HostValue> = (values.iter())
            .map(|value| value.repr.clone().into_host(None))
            .collect();
        let handle = ctx.enter(|engine| {
            engine.call_handle_task_kept(self.kept.handle, Receiver::Undefined, &args)
        })?;
        R::from_value(ctx.value(handle)?)
    }
}

/// A function that outlives the use of the engine in which it was made.
#[derive(Clone)]
pub(crate) struct Persistent<T>(T);

impl Persistent<Function<'static>> {
    pub(crate) fn save<'js>(_ctx: &Ctx<'js>, function: Function<'js>) -> Self {
        Self(Function::of(function.kept))
    }

    pub(crate) fn restore<'js>(self, _ctx: &Ctx<'js>) -> Result<Function<'js>> {
        Ok(Function::of(self.0.kept))
    }
}

/// What a value of script can be turned into, without running script.
pub(crate) trait FromValue<'js>: Sized {
    fn from_value(value: Value<'js>) -> Result<Self>;
}

impl<'js> FromValue<'js> for Value<'js> {
    fn from_value(value: Value<'js>) -> Result<Self> {
        Ok(value)
    }
}

impl FromValue<'_> for () {
    fn from_value(_value: Value<'_>) -> Result<Self> {
        Ok(())
    }
}

impl<'js> FromValue<'js> for Object<'js> {
    fn from_value(value: Value<'js>) -> Result<Self> {
        match value.repr {
            Repr::Object(_) => Ok(Self(value)),
            _ => Err(Error::Conversion("an object")),
        }
    }
}

impl<'js> FromValue<'js> for Function<'js> {
    fn from_value(value: Value<'js>) -> Result<Self> {
        match value.repr {
            Repr::Object(Held::Kept(kept)) => Ok(Self::of(kept)),
            _ => Err(Error::Conversion("a function")),
        }
    }
}

impl<'js> FromValue<'js> for String<'js> {
    fn from_value(value: Value<'js>) -> Result<Self> {
        value.into_string().ok_or(Error::Conversion("a string"))
    }
}

impl FromValue<'_> for Text {
    fn from_value(value: Value<'_>) -> Result<Self> {
        let text = String::from_value(value)?.text;
        text.ok_or(Error::Conversion("well-formed text"))
    }
}

impl FromValue<'_> for bool {
    fn from_value(value: Value<'_>) -> Result<Self> {
        value.as_bool().ok_or(Error::Conversion("a boolean"))
    }
}

/// Conversions of numbers. Those out of the range of the type are refused, and the others are
/// truncated.
macro_rules! numbers {
    ($($type:ident)*) => {$(
        impl FromValue<'_> for $type {
            fn from_value(value: Value<'_>) -> Result<Self> {
                let number = value.as_number().ok_or(Error::Conversion("a number"))?;
                if number < $type::MIN as f64 || number > $type::MAX as f64 {
                    return Err(Error::Conversion("a number in range"));
                }
                Ok(number as $type)
            }
        }

        impl<'js> IntoValue<'js> for $type {
            fn into_value(self) -> Value<'js> {
                Value::of(Repr::Number(self as f64))
            }
        }
    )*};
}

numbers! { u8 i32 u32 u64 usize }

/// What script can be given.
pub(crate) trait IntoValue<'js> {
    fn into_value(self) -> Value<'js>;
}

impl<'js> IntoValue<'js> for () {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::Undefined)
    }
}

impl<'js> IntoValue<'js> for bool {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::Bool(self))
    }
}

impl<'js> IntoValue<'js> for f32 {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::Number(f64::from(self)))
    }
}

impl<'js> IntoValue<'js> for f64 {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::Number(self))
    }
}

impl<'js> IntoValue<'js> for &str {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::String(Some(self.into())))
    }
}

impl<'js> IntoValue<'js> for Text {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::String(Some(self)))
    }
}

impl<'js> IntoValue<'js> for Value<'js> {
    fn into_value(self) -> Value<'js> {
        self
    }
}

impl<'js> IntoValue<'js> for Object<'js> {
    fn into_value(self) -> Value<'js> {
        self.0
    }
}

impl<'js> IntoValue<'js> for Array<'js> {
    fn into_value(self) -> Value<'js> {
        self.0
    }
}

impl<'js> IntoValue<'js> for Function<'js> {
    fn into_value(self) -> Value<'js> {
        Value::of(Repr::Object(Held::Kept(self.kept)))
    }
}

impl<'js, T: IntoValue<'js>> IntoValue<'js> for Option<T> {
    fn into_value(self) -> Value<'js> {
        self.map_or(Value::of(Repr::Undefined), T::into_value)
    }
}

impl<'js> From<Object<'js>> for Value<'js> {
    fn from(object: Object<'js>) -> Self {
        object.0
    }
}

/// The result of a host function.
pub(crate) trait IntoResult<'js> {
    fn into_result(self) -> Result<Value<'js>>;
}

impl<'js, T: IntoValue<'js>> IntoResult<'js> for T {
    fn into_result(self) -> Result<Value<'js>> {
        Ok(self.into_value())
    }
}

impl<'js, T: IntoValue<'js>> IntoResult<'js> for Result<T> {
    fn into_result(self) -> Result<Value<'js>> {
        self.map(T::into_value)
    }
}

/// Reads the arguments of one call of a host function, from the first on.
pub(crate) struct Reader<'a, 'call, 'js> {
    call: &'a mut HostCall<'call>,
    ctx: &'a Ctx<'js>,
    names: &'a ReadNames,
    next: usize,
}

/// A parameter of a host function.
pub(crate) trait Parameter<'js>: Sized {
    fn read(reader: &mut Reader<'_, '_, 'js>) -> std::result::Result<Self, HostError>;
}

impl<'js> Parameter<'js> for Ctx<'js> {
    fn read(reader: &mut Reader<'_, '_, 'js>) -> std::result::Result<Self, HostError> {
        Ok(reader.ctx.clone())
    }
}

impl<'js> Parameter<'js> for Object<'js> {
    fn read(reader: &mut Reader<'_, '_, 'js>) -> std::result::Result<Self, HostError> {
        let index = reader.next;
        reader.next += 1;
        if !matches!(
            reader.call.value(index)?,
            Completion::Object | Completion::Function
        ) {
            return Err(Error::Conversion("an object").into());
        }
        let mut read = [f64::NAN; READ_PROPERTIES.len()];
        for (number, name) in read.iter_mut().zip(reader.names) {
            if let Completion::Number(value) = reader.call.named_property(index, *name)? {
                *number = value;
            }
        }
        Ok(Self::of(Held::Read(read)))
    }
}

impl<'js> Parameter<'js> for Function<'js> {
    fn read(reader: &mut Reader<'_, '_, 'js>) -> std::result::Result<Self, HostError> {
        let index = reader.next;
        reader.next += 1;
        Ok(Self::of(Rc::new(Kept {
            handle: reader.call.keep_function(index)?,
            shared: reader.ctx.shared.clone(),
        })))
    }
}

impl<'js, T: Parameter<'js>> Parameter<'js> for Option<T> {
    fn read(reader: &mut Reader<'_, '_, 'js>) -> std::result::Result<Self, HostError> {
        let missing = matches!(
            reader.call.value(reader.next)?,
            Completion::Undefined | Completion::Null
        );
        if missing {
            reader.next += 1;
            return Ok(None);
        }
        T::read(reader).map(Some)
    }
}

/// A value after the conversion of JavaScript, which can run script.
pub(crate) struct Coerced<T>(T);

impl<T> Deref for Coerced<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<'js> Parameter<'js> for Coerced<f64> {
    fn read(reader: &mut Reader<'_, '_, 'js>) -> std::result::Result<Self, HostError> {
        let index = reader.next;
        reader.next += 1;
        reader.call.number(index).map(Self)
    }
}

macro_rules! primitive_parameters {
    ($($type:ty)*) => {$(
        impl<'js> Parameter<'js> for $type {
            fn read(
                reader: &mut Reader<'_, '_, 'js>,
            ) -> std::result::Result<Self, HostError> {
                let index = reader.next;
                reader.next += 1;
                let value = reader.call.value(index)?;
                let lone = || reader.call.has_lone_surrogate(index);
                let value = Value::of(Repr::seen(value, lone, Held::empty)?);
                Ok(<$type>::from_value(value)?)
            }
        }
    )*};
}

primitive_parameters! { String<'js> bool i32 u32 u64 usize }

/// A closure that can be a host function. `P` tells its parameters.
pub(crate) trait HostBody<'js, P> {
    fn run(
        &self,
        ctx: &Ctx<'js>,
        names: &ReadNames,
        call: &mut HostCall<'_>,
    ) -> std::result::Result<HostValue, HostError>;
}

/// The arguments of a call.
pub(crate) trait Arguments<'js> {
    fn into_values(self) -> Vec<Value<'js>>;
}

impl<'js> Arguments<'js> for () {
    fn into_values(self) -> Vec<Value<'js>> {
        Vec::new()
    }
}

macro_rules! tuples {
    ($($($name:ident)+,)*) => {$(
        impl<'js, Body, Output, $($name),+> HostBody<'js, ($($name,)+)> for Body
        where
            Body: Fn($($name),+) -> Output,
            Output: IntoResult<'js>,
            $($name: Parameter<'js>),+
        {
            #[allow(non_snake_case)]
            fn run(
                &self,
                ctx: &Ctx<'js>,
                names: &ReadNames,
                call: &mut HostCall<'_>,
            ) -> std::result::Result<HostValue, HostError> {
                let mut reader = Reader { call, ctx, names, next: 0 };
                $(let $name = $name::read(&mut reader)?;)+
                Ok(self($($name),+).into_result()?.repr.into_host(Some(names)))
            }
        }

        impl<'js, $($name: IntoValue<'js>),+> Arguments<'js> for ($($name,)+) {
            #[allow(non_snake_case)]
            fn into_values(self) -> Vec<Value<'js>> {
                let ($($name,)+) = self;
                vec![$($name.into_value()),+]
            }
        }
    )*};
}

tuples! {
    A,
    A B,
    A B C,
    A B C D,
    A B C D E,
    A B C D E F,
    A B C D E F G,
    A B C D E F G H,
}

#[cfg(test)]
mod tests {
    use super::{Context, Ctx, Error, Function, Object, Persistent, Runtime, String};
    use crate::{ScriptError, ScriptLimits, ScriptRuntime, ScriptValue};
    use acro_dom::{Attribute, Document};

    fn context() -> (Runtime, Context) {
        let runtime = Runtime::new().expect("runtime starts");
        let context = Context::full(&runtime).expect("context starts");
        (runtime, context)
    }

    fn kept(runtime: &Runtime) -> usize {
        runtime.run_gc();
        let engine = runtime.0.engine.borrow();
        engine.as_ref().map_or(0, acro_ecma::Runtime::kept_handles)
    }

    #[test]
    fn dropped_values_release_their_handles() {
        let (runtime, context) = context();
        let before = kept(&runtime);
        let saved = context.with(|ctx| {
            for _ in 0..100 {
                let object: Object = ctx.eval("({ inner: { a: 1 } })").expect("evaluates");
                let inner: Object = object.get("inner").expect("reads");
                assert_eq!(inner.get::<_, i32>("a").expect("reads"), 1);
            }
            let function: Function = ctx.eval("() => 7").expect("evaluates");
            Persistent::save(&ctx, function)
        });
        assert_eq!(kept(&runtime), before + 1);
        let result = context.with(|ctx| saved.restore(&ctx)?.call::<_, i32>(()));
        assert_eq!(result.expect("calls"), 7);
        assert_eq!(kept(&runtime), before);
    }

    #[test]
    fn a_value_that_outlives_the_engine_is_harmless() {
        let (runtime, context) = context();
        let saved = context.with(|ctx| {
            let function: Function = ctx.eval("() => 7").expect("evaluates");
            Persistent::save(&ctx, function)
        });
        drop((runtime, context));
        let (_other, context) = self::context();
        let result = context.with(|ctx| saved.restore(&ctx)?.call::<_, i32>(()));
        assert!(matches!(result, Err(Error::Unavailable)));
    }

    #[test]
    fn a_host_function_cannot_use_the_engine_that_calls_it() {
        let (_runtime, context) = context();
        context.with(|ctx| {
            let host = Function::new(ctx.clone(), |ctx: Ctx<'_>, source: String<'_>| {
                ctx.eval::<i32, _>(source.to_string()?)
            })
            .expect("makes a function");
            ctx.globals().set("run", host).expect("sets");
            let seen: std::string::String = ctx
                .eval("try { run('1'); } catch (error) { String(error); }")
                .expect("the error can be caught");
            assert!(seen.starts_with("Error: "), "{seen}");
        });
    }

    #[test]
    fn a_timer_can_be_set_while_the_delay_of_another_is_converted() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        runtime.bind_document(Document::new()).expect("binds");
        assert_eq!(
            runtime.evaluate(
                "let inner; const outer = setTimeout(() => {}, { valueOf() { inner = setTimeout(() => {}, 5); return 1; } }); inner !== outer && inner > 0 && outer > 0"
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn a_script_that_exhausts_a_limit_leaves_the_runtime_usable() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        let mut document = Document::new();
        let attributes = vec![
            Attribute::new("id", "box"),
            Attribute::new("type", "checkbox"),
        ];
        let input = document
            .create_element("input", attributes)
            .expect("makes an element");
        document
            .append_child(document.root(), input)
            .expect("appends");
        runtime.bind_document(document).expect("binds");
        for source in [
            "const kept = []; for (;;) kept.push(new Array(1000).fill(0));",
            "'x'.repeat(2 ** 29).padEnd(2 ** 30)",
            "(function deep() { return 1 + deep(); })()",
            "let p = []; for (let i = 0; i < 100000; i++) p = [p]; JSON.stringify(p)",
        ] {
            assert_eq!(
                runtime.evaluate(&format!("{{ {source} }}")),
                Err(ScriptError::EvaluationFailed),
                "{source}"
            );
            assert!(runtime.last_exception_details().is_some());
        }
        for source in [
            "for (;;) {}",
            "2n ** 10000000n % 7n",
            "/(a+)+b/.test('a'.repeat(40))",
            "const box = document.getElementById('box'); box.addEventListener('click', () => { for (;;) {} }); box.click();",
        ] {
            assert_eq!(
                runtime.evaluate(&format!("{{ {source} }}")),
                Err(ScriptError::Interrupted),
                "{source}"
            );
        }
        assert_eq!(
            runtime.evaluate("document.getElementById('box').checked"),
            Ok(ScriptValue::Boolean(false))
        );
    }
}
