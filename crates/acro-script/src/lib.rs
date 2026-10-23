#![forbid(unsafe_code)]

use std::{cell::Cell, marker::PhantomData, rc::Rc};

use rquickjs::{CString, Context, Runtime, Type, Value};

const MIN_MEMORY_LIMIT_BYTES: usize = 1024 * 1024;
const MAX_MEMORY_LIMIT_BYTES: usize = 128 * 1024 * 1024;
const MAX_STACK_LIMIT_BYTES: usize = 256 * 1024;
const MAX_SOURCE_BYTES: usize = 1024 * 1024;
const MAX_RESULT_BYTES: usize = 1024 * 1024;
const MAX_INTERRUPT_CHECKS: usize = 1_000_000;

/// Engine and input limits for one trusted-fixture JavaScript runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptLimits {
    memory_limit_bytes: usize,
    stack_limit_bytes: usize,
    max_source_bytes: usize,
    max_result_bytes: usize,
    max_interrupt_checks: usize,
}

impl ScriptLimits {
    /// Creates validated limits. Zero disables engine limits in QuickJS and is rejected.
    pub fn new(
        memory_limit_bytes: usize,
        stack_limit_bytes: usize,
        max_source_bytes: usize,
        max_result_bytes: usize,
        max_interrupt_checks: usize,
    ) -> Result<Self, ScriptError> {
        if !(MIN_MEMORY_LIMIT_BYTES..=MAX_MEMORY_LIMIT_BYTES).contains(&memory_limit_bytes)
            || !(1..=MAX_STACK_LIMIT_BYTES).contains(&stack_limit_bytes)
            || !(1..=MAX_SOURCE_BYTES).contains(&max_source_bytes)
            || !(1..=MAX_RESULT_BYTES).contains(&max_result_bytes)
            || !(1..=MAX_INTERRUPT_CHECKS).contains(&max_interrupt_checks)
        {
            return Err(ScriptError::InvalidLimits);
        }

        Ok(Self {
            memory_limit_bytes,
            stack_limit_bytes,
            max_source_bytes,
            max_result_bytes,
            max_interrupt_checks,
        })
    }

    #[must_use]
    pub const fn memory_limit_bytes(self) -> usize {
        self.memory_limit_bytes
    }

    #[must_use]
    pub const fn stack_limit_bytes(self) -> usize {
        self.stack_limit_bytes
    }

    #[must_use]
    pub const fn max_source_bytes(self) -> usize {
        self.max_source_bytes
    }

    #[must_use]
    pub const fn max_result_bytes(self) -> usize {
        self.max_result_bytes
    }

    #[must_use]
    pub const fn max_interrupt_checks(self) -> usize {
        self.max_interrupt_checks
    }
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            memory_limit_bytes: 16 * 1024 * 1024,
            stack_limit_bytes: 256 * 1024,
            max_source_bytes: 256 * 1024,
            max_result_bytes: 64 * 1024,
            max_interrupt_checks: 256,
        }
    }
}

/// A value copied out of the engine without retaining a JavaScript handle.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptValue {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
}

/// Errors reported by the bounded trusted-fixture runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptError {
    InvalidLimits,
    RuntimeInitialization,
    SourceTooLarge,
    ResultTooLarge,
    UnsupportedResult,
    Interrupted,
    EvaluationFailed,
}

#[derive(Clone, Copy, Debug, Default)]
struct InterruptState {
    remaining_checks: usize,
    tripped: bool,
}

/// A single-thread-owned runtime for deterministic, trusted JavaScript fixtures.
///
/// This prototype exposes ECMAScript intrinsics only. It does not bind the DOM,
/// network, filesystem, operating system, or native modules, and is not an
/// isolation boundary for code from external pages.
///
/// Construct it near the top of a dedicated thread with at least a 2 MiB native
/// stack. The runtime does not create or verify that thread, so do not run it on
/// a UI thread or a thread with a smaller stack.
pub struct ScriptRuntime {
    context: Context,
    limits: ScriptLimits,
    interrupt_state: Rc<Cell<InterruptState>>,
    _thread_bound: PhantomData<Rc<()>>,
}

impl ScriptRuntime {
    pub fn new(limits: ScriptLimits) -> Result<Self, ScriptError> {
        let runtime = Runtime::new().map_err(|_| ScriptError::RuntimeInitialization)?;
        runtime.set_memory_limit(limits.memory_limit_bytes);
        runtime.set_max_stack_size(limits.stack_limit_bytes);

        let interrupt_state = Rc::new(Cell::new(InterruptState::default()));
        let callback_state = Rc::clone(&interrupt_state);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let mut state = callback_state.get();
            if state.remaining_checks == 0 {
                state.tripped = true;
                callback_state.set(state);
                true
            } else {
                state.remaining_checks -= 1;
                callback_state.set(state);
                false
            }
        })));

        let context = Context::full(&runtime).map_err(|_| ScriptError::RuntimeInitialization)?;
        drop(runtime);

        Ok(Self {
            context,
            limits,
            interrupt_state,
            _thread_bound: PhantomData,
        })
    }

    #[must_use]
    pub const fn limits(&self) -> ScriptLimits {
        self.limits
    }

    /// Evaluates one synchronous script and returns only copied primitive values.
    pub fn evaluate(&mut self, source: &str) -> Result<ScriptValue, ScriptError> {
        if source.len() > self.limits.max_source_bytes {
            return Err(ScriptError::SourceTooLarge);
        }

        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });

        let interrupt_state = Rc::clone(&self.interrupt_state);
        self.context.with(|ctx| {
            let value: Value = ctx.eval(source).map_err(|_| {
                if interrupt_state.get().tripped {
                    ScriptError::Interrupted
                } else {
                    ScriptError::EvaluationFailed
                }
            })?;

            copy_primitive(value, self.limits.max_result_bytes)
        })
    }

    #[cfg(test)]
    fn evaluate_async_fixture(&mut self, source: &str) -> Result<ScriptValue, ScriptError> {
        if source.len() > self.limits.max_source_bytes {
            return Err(ScriptError::SourceTooLarge);
        }

        self.interrupt_state.set(InterruptState {
            remaining_checks: self.limits.max_interrupt_checks,
            tripped: false,
        });

        self.context.with(|ctx| {
            let promise = ctx
                .eval_promise(source)
                .map_err(|_| ScriptError::EvaluationFailed)?;
            let _: Value = promise
                .finish()
                .map_err(|_| ScriptError::EvaluationFailed)?;
            let value: Value = ctx
                .eval("globalThis.__acroliumFixtureResult")
                .map_err(|_| ScriptError::EvaluationFailed)?;
            copy_primitive(value, self.limits.max_result_bytes)
        })
    }
}

fn copy_primitive(value: Value<'_>, max_result_bytes: usize) -> Result<ScriptValue, ScriptError> {
    match value.type_of() {
        Type::Undefined => Ok(ScriptValue::Undefined),
        Type::Null => Ok(ScriptValue::Null),
        Type::Bool => value
            .as_bool()
            .map(ScriptValue::Boolean)
            .ok_or(ScriptError::UnsupportedResult),
        Type::Int | Type::Float => value
            .as_number()
            .map(ScriptValue::Number)
            .ok_or(ScriptError::UnsupportedResult),
        Type::String => {
            let string = value.into_string().ok_or(ScriptError::UnsupportedResult)?;
            let c_string: CString<'_> = string
                .to_cstring()
                .map_err(|_| ScriptError::EvaluationFailed)?;
            if c_string.len() > max_result_bytes {
                return Err(ScriptError::ResultTooLarge);
            }
            Ok(ScriptValue::String(c_string.as_str().to_owned()))
        }
        _ => Err(ScriptError::UnsupportedResult),
    }
}

#[cfg(test)]
mod tests {
    use super::{ScriptError, ScriptLimits, ScriptRuntime, ScriptValue};

    fn limits(
        memory_limit_bytes: usize,
        stack_limit_bytes: usize,
        max_source_bytes: usize,
        max_result_bytes: usize,
        max_interrupt_checks: usize,
    ) -> ScriptLimits {
        ScriptLimits::new(
            memory_limit_bytes,
            stack_limit_bytes,
            max_source_bytes,
            max_result_bytes,
            max_interrupt_checks,
        )
        .expect("test limits are valid")
    }

    #[test]
    fn evaluates_and_copies_primitive_values() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(runtime.evaluate("undefined"), Ok(ScriptValue::Undefined));
        assert_eq!(runtime.evaluate("null"), Ok(ScriptValue::Null));
        assert_eq!(runtime.evaluate("true"), Ok(ScriptValue::Boolean(true)));
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
        assert_eq!(
            runtime.evaluate("'ready'"),
            Ok(ScriptValue::String("ready".to_owned()))
        );
        assert_eq!(
            runtime.evaluate("() => 1"),
            Err(ScriptError::UnsupportedResult)
        );
    }

    #[test]
    fn rejects_sources_and_results_over_their_byte_caps() {
        let mut runtime = ScriptRuntime::new(limits(4 * 1024 * 1024, 64 * 1024, 16, 4, 8))
            .expect("runtime starts");

        assert_eq!(
            runtime.evaluate("'1234'          "),
            Ok(ScriptValue::String("1234".into()))
        );
        assert_eq!(
            runtime.evaluate("'12345'"),
            Err(ScriptError::ResultTooLarge)
        );
        assert_eq!(
            runtime.evaluate("'12345678901234567890'"),
            Err(ScriptError::SourceTooLarge)
        );
    }

    #[test]
    fn rejects_unbounded_engine_limits() {
        assert_eq!(
            ScriptLimits::new(0, 64 * 1024, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
        assert_eq!(
            ScriptLimits::new(4 * 1024 * 1024, 0, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
        assert_eq!(
            ScriptLimits::new(4 * 1024 * 1024, usize::MAX, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
        assert_eq!(
            ScriptLimits::new(4 * 1024 * 1024, 256 * 1024 + 1, 128, 128, 8),
            Err(ScriptError::InvalidLimits)
        );
    }

    #[test]
    fn interrupts_an_infinite_loop_and_remains_usable() {
        let mut runtime = ScriptRuntime::new(limits(4 * 1024 * 1024, 64 * 1024, 128, 128, 1))
            .expect("runtime starts");

        assert_eq!(
            runtime.evaluate("while (true) {}"),
            Err(ScriptError::Interrupted)
        );
        assert_eq!(runtime.evaluate("6 * 7"), Ok(ScriptValue::Number(42.0)));
    }

    #[test]
    fn memory_limit_rejects_oversized_typed_array_allocation() {
        let memory_limit = 2 * 1024 * 1024;
        let mut runtime = ScriptRuntime::new(limits(memory_limit, 64 * 1024, 128, 128, 64))
            .expect("runtime starts within the memory limit");

        assert_eq!(
            runtime.evaluate("new Uint8Array(16 * 1024 * 1024)"),
            Err(ScriptError::EvaluationFailed)
        );
        let used = runtime.context.runtime().memory_usage().malloc_size;
        assert!(used >= 0);
        assert!(usize::try_from(used).expect("memory usage fits usize") <= memory_limit);
    }

    #[test]
    fn stack_limit_turns_recursion_overflow_into_an_engine_error() {
        let source = "function recurse(n) { return n === 0 ? 42 : recurse(n - 1); } recurse(16);";
        let mut runtime =
            ScriptRuntime::new(limits(8 * 1024 * 1024, 32 * 1024, 128, 128, 1_000_000))
                .expect("runtime starts");

        assert_eq!(runtime.evaluate(source), Err(ScriptError::EvaluationFailed));

        let mut default_stack_runtime =
            ScriptRuntime::new(limits(8 * 1024 * 1024, 256 * 1024, 128, 128, 1_000_000))
                .expect("runtime starts");
        assert_eq!(
            default_stack_runtime.evaluate(source),
            Ok(ScriptValue::Number(42.0))
        );
    }

    #[test]
    fn exposes_intrinsics_without_host_globals() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate(
                "typeof process + '|' + typeof require + '|' + typeof fetch + '|' + typeof std + '|' + typeof os"
            ),
            Ok(ScriptValue::String(
                "undefined|undefined|undefined|undefined|undefined".into()
            ))
        );
    }

    #[test]
    fn exercises_pinned_engine_regressions() {
        let mut runtime = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");

        assert_eq!(
            runtime.evaluate("'A\\u030A'.normalize('NFC')"),
            Ok(ScriptValue::String("Å".into()))
        );
        assert_eq!(
            runtime.evaluate(
                "(() => { for (let i = 0; i < 64; i++) { const d = Promise.withResolvers(); d.resolve(i); } return true; })()"
            ),
            Ok(ScriptValue::Boolean(true))
        );
        assert_eq!(
            runtime.evaluate("new Uint8Array(8).length"),
            Ok(ScriptValue::Number(8.0))
        );
        assert_eq!(
            runtime.evaluate_async_fixture(
                "globalThis.__acroliumDisposeRejected = false; const stack = new AsyncDisposableStack(); stack.defer(() => { throw new Error('dispose'); }); await stack.disposeAsync().catch(() => { globalThis.__acroliumDisposeRejected = true; }); globalThis.__acroliumFixtureResult = globalThis.__acroliumDisposeRejected;"
            ),
            Ok(ScriptValue::Boolean(true))
        );
    }

    #[test]
    fn dropping_runtime_releases_fixture_state() {
        let mut first = ScriptRuntime::new(ScriptLimits::default()).expect("runtime starts");
        assert_eq!(
            first.evaluate("globalThis.fixtureState = 19"),
            Ok(ScriptValue::Number(19.0))
        );
        drop(first);

        let mut second =
            ScriptRuntime::new(ScriptLimits::default()).expect("second runtime starts");
        assert_eq!(
            second.evaluate("typeof fixtureState"),
            Ok(ScriptValue::String("undefined".into()))
        );
    }
}
