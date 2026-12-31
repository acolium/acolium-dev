//! QuickJS-NG, through `rquickjs`.

use std::cell::Cell;
use std::rc::Rc;

pub(crate) use rquickjs::object::Property;
pub(crate) use rquickjs::{
    Array, Coerced, Context, Ctx, Error, Exception, Function, Object, Persistent, Result, Runtime,
    String, Type, Value,
};

use super::{InterruptState, ScriptExceptionDetails, ScriptThrownValueKind};
use crate::{MAX_EXCEPTION_MESSAGE_BYTES, MAX_EXCEPTION_NAME_BYTES, MAX_EXCEPTION_STACK_BYTES};

const MAX_EXCEPTION_PROTOTYPE_DEPTH: usize = 8;
// Capture this intrinsic before fixture code can replace Object.getOwnPropertyDescriptor.
const EXCEPTION_PROPERTY_DESCRIPTOR_READER: &str = r#"
(() => {
  const getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
  const hasOwn = Object.hasOwn;
  return (object, key) => {
    const descriptor = getOwnPropertyDescriptor(object, key);
    if (descriptor === undefined) return null;
    if (!hasOwn(descriptor, 'value')) return false;
    return { value: descriptor.value };
  };
})()
"#;

/// Lets the checks in `state` end script that runs too long.
pub(crate) fn install_interrupts(runtime: &Runtime, state: Rc<Cell<InterruptState>>) {
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let mut checks = state.get();
        if checks.remaining_checks == 0 {
            checks.tripped = true;
            state.set(checks);
            true
        } else {
            checks.remaining_checks -= 1;
            state.set(checks);
            false
        }
    })));
}

/// Reads the properties of thrown errors with intrinsics that script cannot have replaced.
#[derive(Clone)]
pub(crate) struct ExceptionReader(Persistent<Function<'static>>);

impl ExceptionReader {
    pub(crate) fn install(ctx: &Ctx<'_>) -> Result<Self> {
        let reader: Function = ctx.eval(EXCEPTION_PROPERTY_DESCRIPTOR_READER)?;
        Ok(Self(Persistent::save(ctx, reader)))
    }
}

/// The details of what script threw last.
pub(crate) fn take_exception(
    ctx: &Ctx<'_>,
    reader: &ExceptionReader,
    interrupts: &Cell<InterruptState>,
) -> ScriptExceptionDetails {
    capture_exception_details(ctx, ctx.catch(), reader, interrupts)
}

pub(crate) fn discard_exception(ctx: &Ctx<'_>) {
    drop(ctx.catch());
}

/// Runs `source` as an async script, and the jobs that it queues.
#[cfg(test)]
pub(crate) fn run_async(ctx: &Ctx<'_>, source: &str) -> Result<()> {
    ctx.eval_promise(source)?.finish::<Value>().map(drop)
}

#[cfg(test)]
pub(crate) fn heap_bytes(context: &Context) -> i64 {
    context.runtime().memory_usage().malloc_size
}

fn capture_exception_details<'js>(
    ctx: &Ctx<'js>,
    thrown: Value<'js>,
    reader: &ExceptionReader,
    interrupt_state: &Cell<InterruptState>,
) -> ScriptExceptionDetails {
    let thrown_value_kind = if thrown.is_error() {
        ScriptThrownValueKind::Error
    } else {
        match thrown.type_of() {
            Type::String => ScriptThrownValueKind::String,
            Type::Int | Type::Float => ScriptThrownValueKind::Number,
            Type::Bool => ScriptThrownValueKind::Boolean,
            Type::Null => ScriptThrownValueKind::Null,
            Type::Undefined => ScriptThrownValueKind::Undefined,
            Type::Symbol => ScriptThrownValueKind::Symbol,
            Type::BigInt => ScriptThrownValueKind::BigInt,
            Type::Array
            | Type::Constructor
            | Type::Function
            | Type::Object
            | Type::Promise
            | Type::Proxy => ScriptThrownValueKind::Object,
            Type::Exception => ScriptThrownValueKind::Error,
            Type::Uninitialized | Type::Module | Type::Unknown => ScriptThrownValueKind::Other,
        }
    };

    let mut details = ScriptExceptionDetails {
        thrown_value_kind,
        name: None,
        message: None,
        stack: None,
        name_truncated: false,
        message_truncated: false,
        stack_truncated: false,
    };

    if thrown_value_kind == ScriptThrownValueKind::String {
        if let Some((message, truncated)) =
            bounded_js_string(ctx, thrown, MAX_EXCEPTION_MESSAGE_BYTES)
        {
            details.message = Some(message);
            details.message_truncated = truncated;
        }
    } else if thrown_value_kind == ScriptThrownValueKind::Error && !interrupt_state.get().tripped {
        if let (Some(object), Ok(reader)) = (thrown.as_object(), reader.0.clone().restore(ctx)) {
            if let Some((name, truncated)) = read_error_string_property(
                ctx,
                &reader,
                object,
                "name",
                MAX_EXCEPTION_NAME_BYTES,
                interrupt_state,
            ) {
                details.name = Some(name);
                details.name_truncated = truncated;
            }
            if let Some((message, truncated)) = read_error_string_property(
                ctx,
                &reader,
                object,
                "message",
                MAX_EXCEPTION_MESSAGE_BYTES,
                interrupt_state,
            ) {
                details.message = Some(message);
                details.message_truncated = truncated;
            }
            if let Some((stack, truncated)) = read_error_string_property(
                ctx,
                &reader,
                object,
                "stack",
                MAX_EXCEPTION_STACK_BYTES,
                interrupt_state,
            ) {
                details.stack = Some(stack);
                details.stack_truncated = truncated;
            }
        }
    }

    details
}

fn read_error_string_property<'js>(
    ctx: &Ctx<'js>,
    descriptor_reader: &Function<'js>,
    object: &Object<'js>,
    key: &str,
    max_bytes: usize,
    interrupt_state: &Cell<InterruptState>,
) -> Option<(std::string::String, bool)> {
    let mut current = object.clone();
    for _ in 0..=MAX_EXCEPTION_PROTOTYPE_DEPTH {
        if interrupt_state.get().tripped || current.is_proxy() {
            return None;
        }

        let descriptor_value: Value = match descriptor_reader.call((current.clone(), key)) {
            Ok(value) => value,
            Err(_) => {
                drop(ctx.catch());
                return None;
            }
        };
        if descriptor_value.type_of() == Type::Null {
            current = current.get_prototype()?;
            continue;
        }

        let descriptor = descriptor_value.into_object()?;
        let value = match descriptor.get::<_, Value>("value") {
            Ok(value) => value,
            Err(_) => {
                drop(ctx.catch());
                return None;
            }
        };
        return bounded_js_string(ctx, value, max_bytes);
    }

    None
}

fn bounded_js_string(
    ctx: &Ctx<'_>,
    value: Value<'_>,
    max_bytes: usize,
) -> Option<(std::string::String, bool)> {
    if value.type_of() != Type::String {
        return None;
    }

    let string = value.into_string()?;
    let cstring = match string.to_cstring() {
        Ok(cstring) => cstring,
        Err(_) => {
            drop(ctx.catch());
            return None;
        }
    };
    let text = cstring.as_str();
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Some((text[..end].to_owned(), end < text.len()))
}
