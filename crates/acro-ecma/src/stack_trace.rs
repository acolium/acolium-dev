//! The call lists of errors: `error.stack`, `Error.captureStackTrace`, `Error.stackTraceLimit` and
//! `Error.prepareStackTrace`.
//!
//! An error notes the functions that run when it is made, or when it is first thrown if the engine
//! makes it, and where each of them is. The text is only made when script asks for it. Calls cost
//! nothing for this: a built-in function has no frame, and is found as the callee of the call that
//! the frame below is at.

use crate::builtins::{Native, new_array};
use crate::bytecode::Instr;
use crate::error::SourceError;
use crate::heap::{ATTR_CONFIGURABLE, ATTR_DEFAULT, ATTR_WRITABLE, Heap, Kind, NO_OBJECT, names};
use crate::ops::Key;
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// The most calls that an error notes, whatever `Error.stackTraceLimit` is.
const MOST_CALLS: usize = 64;

/// What each call takes in the array of a trace:
/// - a function, its instruction or undefined for a built-in one, and whether `new` called it;
/// - or the name of a file, a line and a column, for the code of a script. The name is true for
///   scripts and false for code made from a string, which have the same ones;
/// - or null, a line and a column, for where a text has a syntax error.
const PARTS: usize = 3;

/// The settings of a realm for its errors.
#[derive(Clone, Copy, Debug)]
pub struct StackTraces {
    /// `Error.stackTraceLimit`.
    pub limit: Value,
    /// `Error.prepareStackTrace`.
    pub prepare: Value,
    /// The prototype of what `prepare` is given for each call, once there is one.
    pub site_proto: Value,
}

impl StackTraces {
    pub fn new() -> Self {
        Self {
            limit: Value::number(10.0),
            prepare: Value::UNDEFINED,
            site_proto: Value::UNDEFINED,
        }
    }

    pub fn visit(&mut self, visitor: &mut dyn FnMut(&mut Value)) {
        visitor(&mut self.limit);
        visitor(&mut self.prepare);
        visitor(&mut self.site_proto);
    }
}

/// The calls to leave out of a trace.
#[derive(Clone, Copy)]
enum Skip {
    Nothing,
    /// The built-in function that runs, which makes the error.
    Maker,
    /// That one, and all calls above and with the last one of this function.
    Above(Value),
}

/// One call, in words.
struct Call {
    function: Value,
    name: String,
    /// The file, the line and the column, which a built-in function has none of.
    place: Option<(String, u32, u32)>,
    constructs: bool,
}

/// The register of the callee, for a call.
fn callee_register(instr: Option<&Instr>) -> Option<u16> {
    match *instr? {
        Instr::Call { callee, .. }
        | Instr::CallUndefined { callee, .. }
        | Instr::CallEval { callee, .. }
        | Instr::CallArray { callee, .. }
        | Instr::CallEvalArray { callee, .. }
        | Instr::New { callee, .. }
        | Instr::NewArray { callee, .. } => Some(callee),
        _ => None,
    }
}

impl Vm {
    /// Gives the error of a syntax error at `error` in `source` its trace.
    pub(crate) fn trace_syntax_error(&mut self, error: SourceError, source: &str) {
        let error = error.placed(source);
        self.trace_text_error(error.line, error.column);
    }

    /// The same for an error at a line and a column of a text.
    pub(crate) fn trace_text_error(&mut self, line: u32, column: u32) {
        let first = [
            Value::NULL,
            Value::number(f64::from(line)),
            Value::number(f64::from(column)),
        ];
        let _ = self.trace(self.exception, Skip::Nothing, Some(first));
    }

    /// Gives the thrown value its trace, if it is an error without one.
    #[cold]
    #[inline(never)]
    pub(crate) fn trace_thrown(&mut self) {
        let error = self.exception;
        let untraced = error.as_object().is_some_and(|object| {
            matches!(
                self.heap.object(object).map(|record| record.kind),
                Ok(Kind::Error { trace: NO_OBJECT })
            )
        });
        if untraced {
            // Without memory for it, the error has none.
            let _ = self.trace(error, Skip::Nothing, None);
        }
    }

    /// Gives `error`, which a constructor of errors makes, its trace.
    pub(crate) fn trace_made(&mut self, error: Value) -> VmResult<()> {
        self.trace(error, Skip::Maker, None)
    }

    /// Stores the calls that run in `error`.
    fn trace(&mut self, error: Value, skip: Skip, first: Option<[Value; PARTS]>) -> VmResult<()> {
        let trace = self.calls(skip, first)?;
        // The error has a trace from here on, so what `prepare` throws does not come back here.
        self.set_trace(error, trace)?;
        if let Some(prepared) = self.prepared(error, trace)? {
            let trace = self.array_of(&[prepared])?;
            self.set_trace(error, trace)?;
        }
        Ok(())
    }

    fn set_trace(&mut self, error: Value, trace: ObjRef) -> VmResult<()> {
        if let Some(object) = error.as_object() {
            if let Kind::Error { trace: place } = &mut self.heap.object_mut(object)?.kind {
                *place = trace.0;
            }
        }
        Ok(())
    }

    /// An array of the calls that run, the last one first.
    fn calls(&mut self, skip: Skip, first: Option<[Value; PARTS]>) -> VmResult<ObjRef> {
        let limit = self.realm.stack_traces.limit.as_number().unwrap_or(0.0);
        // A negative number or NaN gives zero.
        let limit = (limit as usize).min(MOST_CALLS);
        let mut calls = Vec::new();
        calls
            .try_reserve(limit.min(self.frames.len() + 2))
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        calls.extend(first);
        let mut below = self.frames.len();
        let mut skips_native = !matches!(skip, Skip::Nothing);
        if let Skip::Above(function) = skip {
            if function.as_object().is_some() {
                let found = |frame: &crate::vm::Frame| frame.callee == function;
                if let Some(index) = self.frames.iter().rposition(found) {
                    below = index;
                    skips_native = false;
                }
            }
        }
        for index in (0..below).rev() {
            if calls.len() >= limit {
                break;
            }
            let Some(frame) = self.frames.get(index).copied() else {
                break;
            };
            let Some(code) = self.codes.get(frame.code as usize).cloned() else {
                break;
            };
            let pc = frame.pc.saturating_sub(1);
            // The function above, if it is built in. It has left when the frame above is of a
            // function that this frame called.
            let instr = code.instrs.get(pc as usize);
            let direct_eval = matches!(
                instr,
                Some(Instr::CallEval { .. } | Instr::CallEvalArray { .. })
            );
            let native = callee_register(instr)
                .and_then(|register| self.stack.get(frame.base as usize + usize::from(register)))
                .copied()
                .filter(|callee| {
                    callee.as_object().is_some_and(|object| {
                        self.heap
                            .object(object)
                            .is_ok_and(|record| matches!(record.kind, Kind::Native(..)))
                    }) && !(direct_eval && crate::builtins::is_realm_eval(self, *callee))
                });
            if let Some(native) = native {
                if !skips_native {
                    calls.push([native, Value::UNDEFINED, Value::UNDEFINED]);
                }
            }
            skips_native = false;
            if calls.len() >= limit {
                break;
            }
            let runs_callee = frame.callee.as_object().is_some_and(|object| {
                self.heap.object(object).is_ok_and(
                    |record| matches!(record.kind, Kind::Closure { code, .. } if code == frame.code),
                )
            });
            calls.push(if runs_callee {
                let constructs = !frame.new_target.is_undefined();
                [
                    frame.callee,
                    Value::number(f64::from(pc)),
                    Value::bool(constructs),
                ]
            } else {
                let file = if std::rc::Rc::ptr_eq(&code.file, &self.files.script) {
                    Value::bool(true)
                } else if std::rc::Rc::ptr_eq(&code.file, &self.files.input) {
                    Value::bool(false)
                } else {
                    self.alloc_string_value(JsStr::from_str_lossless(&code.file))?
                };
                let (line, column) = code.positions.at(pc);
                [
                    file,
                    Value::number(f64::from(line)),
                    Value::number(f64::from(column)),
                ]
            });
        }
        self.array_of(calls.as_flattened())
    }

    fn array_of(&mut self, values: &[Value]) -> VmResult<ObjRef> {
        let array = new_array(self)?;
        self.heap
            .reserve_element_capacity(array, values.len() as u32)?;
        self.heap.append_cells(array, values)?;
        Ok(array)
    }

    /// The parts of the call `index` of `trace`.
    fn parts(&self, trace: ObjRef, index: usize) -> VmResult<Option<[Value; PARTS]>> {
        let record = *self.heap.object(trace)?;
        let mut parts = [Value::UNDEFINED; PARTS];
        for (offset, part) in parts.iter_mut().enumerate() {
            match self
                .heap
                .element(&record, (index * PARTS + offset) as u32)?
            {
                Some(value) => *part = value,
                None => return Ok(None),
            }
        }
        Ok(Some(parts))
    }

    fn describe(&mut self, [subject, line, column]: [Value; PARTS]) -> Call {
        let number = |value: Value| value.as_number().unwrap_or(0.0) as u32;
        let Some(object) = subject.as_object() else {
            let file = match (subject.as_bool(), subject.as_string()) {
                (Some(true), _) => self.files.script.to_string(),
                (_, Some(name)) => self
                    .heap
                    .flat(name)
                    .map(|name| name.to_rust_string())
                    .unwrap_or_default(),
                _ => self.files.input.to_string(),
            };
            let name = if subject.is_null() { "" } else { "<eval>" };
            return Call {
                function: Value::UNDEFINED,
                name: name.to_owned(),
                place: Some((file, number(line), number(column))),
                constructs: false,
            };
        };
        let name = self
            .inert_property(subject, "name")
            .and_then(|name| name.as_string())
            .and_then(|name| self.heap.flat(name).ok())
            .map(|name| name.to_rust_string())
            .filter(|name| !name.is_empty());
        let code = match self.heap.object(object).map(|record| record.kind) {
            Ok(Kind::Closure { code, .. }) => self.codes.get(code as usize),
            _ => None,
        };
        let place = code.map(|code| {
            let (line, column) = code.positions.at(number(line));
            (code.file.to_string(), line, column)
        });
        Call {
            function: subject,
            name: name.unwrap_or_else(|| "<anonymous>".to_owned()),
            place,
            constructs: column == Value::bool(true),
        }
    }

    /// The value of `error.stack` for the trace that `error` has.
    pub(crate) fn stack_of(&mut self, error: ObjRef) -> VmResult<Value> {
        match self.heap.object(error)?.kind {
            Kind::Error { trace: NO_OBJECT } => self.intern_value(""),
            Kind::Error { trace } => self.text_of(ObjRef(trace)),
            _ => Ok(Value::UNDEFINED),
        }
    }

    fn text_of(&mut self, trace: ObjRef) -> VmResult<Value> {
        let record = *self.heap.object(trace)?;
        if Heap::element_len(&record) == 1 {
            let prepared = self.heap.element(&record, 0)?;
            return Ok(prepared.unwrap_or(Value::UNDEFINED));
        }
        let mut text = String::new();
        let mut index = 0;
        while let Some(parts) = self.parts(trace, index)? {
            index += 1;
            let call = self.describe(parts);
            text.push_str("    at ");
            text.push_str(&call.name);
            let place = match call.place {
                Some((file, line, column)) => format!("{file}:{line}:{column}"),
                None => "native".to_owned(),
            };
            if call.name.is_empty() {
                text.push_str(&place);
            } else {
                text.push_str(" (");
                text.push_str(&place);
                text.push(')');
            }
            text.push('\n');
        }
        self.alloc_string_value(JsStr::from_str_lossless(&text))
    }

    /// What `Error.prepareStackTrace` makes of a trace, if there is such a function.
    fn prepared(&mut self, error: Value, trace: ObjRef) -> VmResult<Option<Value>> {
        let prepare = self.realm.stack_traces.prepare;
        if self.preparing_trace || !self.is_callable(prepare) {
            return Ok(None);
        }
        self.preparing_trace = true;
        let exception = self.exception;
        let base = self.native_roots.len();
        let result = self.with_entries(|vm| {
            vm.native_roots
                .try_reserve(1)
                .map_err(|_| Exn::OUT_OF_MEMORY)?;
            vm.native_roots.push(exception);
            let sites = vm.call_sites(trace)?;
            // The function is called as a method of the constructor, as others do.
            let constructor =
                vm.get_named_uncached(Value::object(vm.realm.error_proto), names::CONSTRUCTOR)?;
            vm.call_value(prepare, constructor, &[error, Value::object(sites)])
        });
        self.exception = self.native_roots.get(base).copied().unwrap_or(exception);
        self.native_roots.truncate(base);
        self.preparing_trace = false;
        match result {
            Ok(value) => Ok(Some(value)),
            // What it throws is lost, but not that the script has to end.
            Err(Exn::THROWN) => Ok(Some(Value::NULL)),
            Err(other) => Err(other),
        }
    }

    fn call_sites(&mut self, trace: ObjRef) -> VmResult<ObjRef> {
        let proto = self.call_site_proto()?;
        let mut sites = Vec::new();
        let mut index = 0;
        while let Some(parts) = self.parts(trace, index)? {
            index += 1;
            let call = self.describe(parts);
            let name = self.alloc_string_value(JsStr::from_str_lossless(&call.name))?;
            let (file, line, column) = match call.place {
                Some((file, line, column)) => (
                    self.alloc_string_value(JsStr::from_str_lossless(&file))?,
                    Value::number(f64::from(line)),
                    Value::number(f64::from(column)),
                ),
                None => (Value::NULL, Value::NULL, Value::NULL),
            };
            let constructs = Value::bool(call.constructs);
            let record = self.array_of(&[name, file, line, column, call.function, constructs])?;
            let site = self.heap.alloc_object(proto, Kind::Ordinary)?;
            self.heap
                .add_property_with(site, names::CALL_SITE, Value::object(record), 0)?;
            // At most [`MOST_CALLS`].
            sites.push(Value::object(site));
        }
        self.array_of(&sites)
    }

    fn call_site_proto(&mut self) -> VmResult<Value> {
        let made = self.realm.stack_traces.site_proto;
        if made.as_object().is_some() {
            return Ok(made);
        }
        let base = Value::object(self.realm.object_proto);
        let proto = self.heap.alloc_object(base, Kind::Ordinary)?;
        for (name, native) in [
            ("isNative", Native::CallSiteBuiltIn),
            ("isConstructor", Native::CallSiteIsConstructor),
            ("getFileName", Native::CallSiteFileName),
            ("getFunction", Native::CallSiteFunction),
            ("getFunctionName", Native::CallSiteFunctionName),
            ("getColumnNumber", Native::CallSiteColumn),
            ("getLineNumber", Native::CallSiteLine),
        ] {
            let name = self.heap.intern_str(name)?;
            let method = Value::lazy_native(native as u16, false);
            self.heap
                .add_property_with(proto, name, method, ATTR_WRITABLE | ATTR_CONFIGURABLE)?;
        }
        let tag = self.intern_value("CallSite")?;
        self.heap
            .add_property_with(proto, names::TO_STRING_TAG, tag, ATTR_CONFIGURABLE)?;
        let proto = Value::object(proto);
        self.realm.stack_traces.site_proto = proto;
        Ok(proto)
    }
}

/// The methods of what `Error.prepareStackTrace` is given for each call.
pub(crate) fn call_site(vm: &mut Vm, native: Native, this: Value) -> VmResult<Value> {
    let record = match this.as_object() {
        Some(site) => {
            let object = *vm.heap.object(site)?;
            match vm.heap.own_property(&object, names::CALL_SITE) {
                Some((slot, _)) => vm.heap.slot_value(&object, slot)?.as_object(),
                None => None,
            }
        }
        None => None,
    };
    let Some(record) = record else {
        return Err(vm.throw_error(ErrorKind::Type, "not a CallSite object"));
    };
    let record = *vm.heap.object(record)?;
    let index = match native {
        Native::CallSiteFunctionName => 0,
        Native::CallSiteFileName | Native::CallSiteBuiltIn => 1,
        Native::CallSiteLine => 2,
        Native::CallSiteColumn => 3,
        Native::CallSiteFunction => 4,
        _ => 5,
    };
    let value = vm.heap.element(&record, index)?.unwrap_or(Value::NULL);
    Ok(match native {
        Native::CallSiteBuiltIn => Value::bool(value.is_null()),
        _ => value,
    })
}

/// `Error.captureStackTrace(target, function)`: gives `target` an own `stack` of the calls that
/// run, without those above and with the last one of `function`.
pub(crate) fn capture(vm: &mut Vm, target: Value, function: Value) -> VmResult<Value> {
    let Some(object) = target.as_object() else {
        return Err(vm.throw_error(ErrorKind::Type, "not an object"));
    };
    let trace = vm.calls(Skip::Above(function), None)?;
    let stack = match vm.prepared(target, trace)? {
        Some(prepared) => prepared,
        None => vm.text_of(trace)?,
    };
    let key = Key::Atom(vm.heap.intern_str("stack")?);
    let descriptor =
        crate::builtins::data_descriptor(stack, ATTR_DEFAULT & !crate::heap::ATTR_ENUMERABLE);
    vm.define_property(object, key, descriptor)?;
    Ok(Value::UNDEFINED)
}

/// The accessors `Error.stackTraceLimit` and `Error.prepareStackTrace`.
pub(crate) fn setting(vm: &mut Vm, native: Native, this: Value, value: Value) -> VmResult<Value> {
    if this.is_nullish() {
        return Err(vm.throw_error(ErrorKind::Type, "not an object"));
    }
    let settings = &mut vm.realm.stack_traces;
    match native {
        Native::ErrorLimitGet => return Ok(settings.limit),
        Native::ErrorPrepareGet => return Ok(settings.prepare),
        Native::ErrorLimitSet => settings.limit = value,
        _ => settings.prepare = value,
    }
    Ok(Value::UNDEFINED)
}
