//! ShadowRealm (TC39 proposal): a realm whose code runs on the same agent but exchanges only
//! primitives and wrapped functions with its creator. A value crossing the boundary goes through
//! GetWrappedValue: primitives pass unchanged, callables become wrapped function exotic objects
//! (`Kind::Wrapped`) of the receiving realm, and any other object is refused with a TypeError.
//! An exception never crosses: the receiving realm sees a fresh TypeError of its own.

use crate::builtins::Native;
use crate::heap::{ATTR_CONFIGURABLE, Kind, names};
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Vm, VmResult};

/// `new ShadowRealm()`: a new realm with the default global bindings, which stays inactive
/// until code is evaluated in it. Realms are never freed, so each lives as long as the agent.
pub(crate) fn construct(vm: &mut Vm, construct: bool) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(ErrorKind::Type, "Constructor ShadowRealm requires 'new'"));
    }
    let realm = vm.create_realm()?;
    let proto = Value::object(vm.realm.shadow_realm_proto);
    let object = vm.heap.alloc_object(proto, Kind::ShadowRealm { realm })?;
    Ok(Value::object(object))
}

/// The evaluation realm of the ShadowRealm `this`, or a TypeError naming `method`.
fn evaluation_realm(vm: &mut Vm, this: Value, method: &str) -> VmResult<u16> {
    if let Some(object) = this.as_object() {
        if let Kind::ShadowRealm { realm } = vm.heap.object(object)?.kind {
            return Ok(realm);
        }
    }
    let message = format!("{method} called on incompatible receiver");
    Err(vm.throw_error(ErrorKind::Type, &message))
}

/// An abrupt completion from the other side of the boundary becomes a TypeError of the running
/// realm; resource exhaustion and interruption pass through unchanged.
fn boundary_error(vm: &mut Vm, error: Exn, message: &str) -> Exn {
    match error {
        Exn::Thrown => vm.throw_error(ErrorKind::Type, message),
        other => other,
    }
}

/// ShadowRealm.prototype.evaluate (PerformShadowRealmEval). The source parses in the caller's
/// realm, so a SyntaxError is the caller's; it then runs in the evaluation realm with
/// EvalDeclarationInstantiation, as an indirect eval does: its lexical declarations live in a
/// fresh scope, so a later evaluation may declare them again, and its `var`s become
/// configurable global properties.
pub(crate) fn evaluate(vm: &mut Vm, this: Value, source: Value) -> VmResult<Value> {
    let realm = evaluation_realm(vm, this, "ShadowRealm.prototype.evaluate")?;
    if source.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "ShadowRealm.prototype.evaluate requires a string",
        ));
    }
    let text = vm.coerce_js_string(source)?;
    let (body, text) = crate::parse_source(vm, &text)?;
    let caller = vm.realm_id;
    vm.enter_realm(realm);
    let result = crate::run_global_script(vm, body, &text, crate::compiler::ScriptKind::Eval);
    vm.enter_realm(caller);
    let value =
        result.map_err(|error| boundary_error(vm, error, "ShadowRealm evaluation threw"))?;
    wrapped_value(vm, caller, value)
}

/// GetWrappedValue: `value` as realm `realm` may receive it.
fn wrapped_value(vm: &mut Vm, realm: u16, value: Value) -> VmResult<Value> {
    let Some(target) = value.as_object() else {
        return Ok(value);
    };
    if !vm.is_callable(value) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "only primitives and callables cross a ShadowRealm boundary",
        ));
    }
    let proto = vm.realm_function_proto(realm);
    let wrapped = vm.heap.alloc_object(
        Value::object(proto),
        Kind::Wrapped {
            target: target.0,
            realm,
        },
    )?;
    copy_name_and_length(vm, wrapped, value)
        .map_err(|error| boundary_error(vm, error, "a wrapped function cannot copy its name"))?;
    Ok(Value::object(wrapped))
}

/// CopyNameAndLength with no argument count, as WrappedFunctionCreate does.
fn copy_name_and_length(vm: &mut Vm, wrapped: ObjRef, target: Value) -> VmResult<()> {
    let length = crate::builtins::bound_length(vm, target, 0)?;
    vm.heap
        .add_property_with(wrapped, names::LENGTH, length, ATTR_CONFIGURABLE)?;
    let name = vm.get_named_uncached(target, names::NAME)?;
    let name = match name.as_string() {
        Some(_) => name,
        None => vm.alloc_string_value(JsStr::from_str_lossless(""))?,
    };
    vm.heap
        .add_property_with(wrapped, names::NAME, name, ATTR_CONFIGURABLE)?;
    Ok(())
}

impl Vm {
    /// [[Call]] of the wrapped function `object`: runs in the wrapper's realm, wraps `this` and
    /// the arguments into the target's realm, and wraps the result back.
    #[cold]
    #[inline(never)]
    pub(crate) fn call_wrapped(
        &mut self,
        object: ObjRef,
        this: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        let Kind::Wrapped { target, realm } = self.heap.object(object)?.kind else {
            return Err(Exn::Internal("wrapped function"));
        };
        let previous = self.realm_id;
        self.enter_realm(realm);
        let result = self.wrapped_call_steps(Value::object(ObjRef(target)), realm, this, args);
        self.enter_realm(previous);
        result
    }

    fn wrapped_call_steps(
        &mut self,
        target: Value,
        caller: u16,
        this: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        let target_realm = self.function_realm(target)?;
        let mut wrapped = Vec::new();
        wrapped
            .try_reserve(args.len())
            .map_err(|_| Exn::OutOfMemory)?;
        for &arg in args {
            wrapped.push(wrapped_value(self, target_realm, arg)?);
        }
        let this = wrapped_value(self, target_realm, this)?;
        let result = self.call_value(target, this, &wrapped);
        if self.realm_id != caller {
            self.enter_realm(caller);
        }
        let value =
            result.map_err(|error| boundary_error(self, error, "a wrapped function threw"))?;
        wrapped_value(self, caller, value)
    }
}

/// ShadowRealm.prototype.importValue (ShadowRealmImportValue): the module loads and evaluates
/// in the evaluation realm, and the returned promise, of the caller's realm, fulfills with the
/// wrapped export or rejects with a TypeError of the caller's realm.
pub(crate) fn import_value(
    vm: &mut Vm,
    this: Value,
    specifier: Value,
    export_name: Value,
) -> VmResult<Value> {
    let realm = evaluation_realm(vm, this, "ShadowRealm.prototype.importValue")?;
    let specifier = vm.coerce_js_string(specifier)?;
    if export_name.as_string().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "ShadowRealm.prototype.importValue requires a string export name",
        ));
    }
    let specifier = vm.alloc_string_value(specifier)?;
    let caller = vm.realm_id;
    vm.enter_realm(realm);
    let inner = crate::builtins::import_call(vm, specifier, Value::UNDEFINED, None, 0);
    vm.enter_realm(caller);
    let inner = inner?.as_object().ok_or(Exn::Internal("import promise"))?;
    let on_fulfilled = vm.bound_native(
        Native::ShadowRealmImportFulfilled,
        Value::UNDEFINED,
        &[export_name],
    )?;
    let on_rejected = Value::object(vm.realm.throw_type_error);
    let promise = vm.new_promise(vm.realm.promise_proto)?;
    vm.perform_then(inner, on_fulfilled, on_rejected, Value::object(promise))?;
    Ok(Value::object(promise))
}

/// The ExportGetter of importValue, which runs in the caller's realm: the export of the
/// namespace `args[1]` named `args[0]`, wrapped for the caller.
pub(crate) fn import_fulfilled(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let name = args.first().copied().unwrap_or(Value::UNDEFINED);
    let exports = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let Some(namespace) = exports.as_object() else {
        return Err(Exn::Internal("module namespace"));
    };
    let key = vm.property_key(name, true)?;
    if !vm.has_own(namespace, key)? {
        return Err(vm.throw_error(ErrorKind::Type, "the module has no export of that name"));
    }
    let value = vm.get_by_key(exports, key)?;
    let caller = vm.realm_id;
    wrapped_value(vm, caller, value)
}
