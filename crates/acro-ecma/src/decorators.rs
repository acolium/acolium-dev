//! Decorators (tc39/proposal-decorators, as specified in tc39/ecma262#2417): the engine-internal
//! functions that the code of a decorated class calls, and the functions of the context objects
//! that decorators receive.
//!
//! The compiler gathers each element of a decorated class into a record (`AddElement`), and
//! `DecorateElements` applies the decorators in the order of ClassDefinitionEvaluation: static
//! methods and accessors, instance ones, static fields, then instance fields. Public methods
//! and accessors are defined as their decorators finish; the compiler installs private ones
//! from the records afterwards. Each decorator list is applied last to first.
//!
//! A field's initial value runs through the initializers its decorators returned, in the order
//! they were applied, after its own initializer, as the proposal's README describes.

use crate::ast::Intrinsic;
use crate::builtins::{Native, new_array, store_element};
use crate::heap::{ATTR_DEFAULT, Kind, names};
use crate::ops::Key;
use crate::ops::PropertyDescriptor;
use crate::string::JsStr;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// The kinds of element records, in the record's `KIND` slot.
const FIELD: u32 = 0;
const METHOD: u32 = 1;
const GETTER: u32 = 2;
const SETTER: u32 = 3;
const ACCESSOR: u32 = 4;

/// The bits of a record's `FLAGS` slot.
const STATIC: u32 = 1;
const PRIVATE: u32 = 2;

/// The slots of an element record: its kind and flags; its key (a property key, or the private
/// name's symbol) and the name its context reports; its value (the method, getter or setter,
/// or an accessor's getter) and an accessor's setter; its decorators as function and receiver
/// pairs in the order they apply; and, for a field or accessor, the initializers and the extra
/// initializers its decorators added.
const KIND: u32 = 0;
const FLAGS: u32 = 1;
const KEY: u32 = 2;
const NAME: u32 = 3;
const VALUE: u32 = 4;
const SECOND: u32 = 5;
const DECORATORS: u32 = 6;
const INITIALIZERS: u32 = 7;
const EXTRA: u32 = 8;

/// The engine-internal function `Intrinsic::ALL[index]`.
pub(crate) fn intrinsic(vm: &mut Vm, index: u8) -> VmResult<Value> {
    let intrinsic = Intrinsic::ALL
        .get(usize::from(index))
        .copied()
        .ok_or(Exn(&Failure::Internal("intrinsic")))?;
    let native = match intrinsic {
        Intrinsic::AddElement => Native::DecoratorAddElement,
        Intrinsic::DecorateElements => Native::DecoratorDecorateElements,
        Intrinsic::DecorateClass => Native::DecoratorDecorateClass,
        Intrinsic::RunInitializers => Native::DecoratorRunInitializers,
        Intrinsic::InitializeField => Native::DecoratorInitializeField,
        Intrinsic::RunFieldInitializers => Native::DecoratorRunFieldInitializers,
    };
    let proto = Value::object(vm.realm.function_proto);
    let function = vm
        .heap
        .alloc_object(proto, Kind::Native(native as u16, vm.realm_id))?;
    Ok(Value::object(function))
}

/// Values a native holds across calls into script, which may move them: kept in the native
/// roots from `base` and read back after each call.
struct Held {
    base: usize,
}

impl Held {
    fn new(vm: &mut Vm, values: &[Value]) -> Self {
        let base = vm.native_roots.len();
        vm.native_roots.extend_from_slice(values);
        Self { base }
    }

    fn get(&self, vm: &Vm, slot: usize) -> Value {
        vm.native_roots
            .get(self.base + slot)
            .copied()
            .unwrap_or(Value::UNDEFINED)
    }

    fn set(&self, vm: &mut Vm, slot: usize, value: Value) {
        if let Some(entry) = vm.native_roots.get_mut(self.base + slot) {
            *entry = value;
        }
    }

    fn release(self, vm: &mut Vm) {
        vm.native_roots.truncate(self.base);
    }
}

/// Runs `body` with `values` held, releasing them however it ends.
fn holding<T>(
    vm: &mut Vm,
    values: &[Value],
    body: impl FnOnce(&mut Vm, &Held) -> VmResult<T>,
) -> VmResult<T> {
    let held = Held::new(vm, values);
    let result = body(vm, &held);
    held.release(vm);
    result
}

fn array(value: Value) -> VmResult<ObjRef> {
    value
        .as_object()
        .ok_or(Exn(&Failure::Internal("decorator record")))
}

fn entry(vm: &Vm, array_value: Value, index: u32) -> VmResult<Value> {
    vm.array_entry(array(array_value)?, index)
}

fn small(vm: &Vm, array_value: Value, index: u32) -> VmResult<u32> {
    Ok(entry(vm, array_value, index)?.as_number().unwrap_or(0.0) as u32)
}

fn push(vm: &mut Vm, array_value: Value, value: Value) -> VmResult<()> {
    let target = array(array_value)?;
    let length = vm.array_length(target)?;
    store_element(vm, target, length, value)
}

fn length(vm: &Vm, array_value: Value) -> VmResult<u32> {
    vm.array_length(array(array_value)?)
}

/// `AddElement(records, kind, flags, key, name, value, second, ...decorators)`.
pub(crate) fn add_element(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let decorators = new_array(vm)?;
    // The decorators arrive in source order and apply last to first.
    let pairs: Vec<(Value, Value)> = args
        .get(7..)
        .unwrap_or(&[])
        .chunks(2)
        .map(|pair| (pair[0], pair.get(1).copied().unwrap_or(Value::UNDEFINED)))
        .collect();
    for (index, (function, receiver)) in pairs.into_iter().rev().enumerate() {
        let at = u32::try_from(index * 2).map_err(|_| Exn::OUT_OF_MEMORY)?;
        store_element(vm, decorators, at, function)?;
        store_element(vm, decorators, at + 1, receiver)?;
    }
    let initializers = new_array(vm)?;
    let extra = new_array(vm)?;
    let record = new_array(vm)?;
    let slots = [
        arg(1),
        arg(2),
        arg(3),
        arg(4),
        arg(5),
        arg(6),
        Value::object(decorators),
        Value::object(initializers),
        Value::object(extra),
    ];
    for (index, value) in slots.into_iter().enumerate() {
        store_element(vm, record, index as u32, value)?;
    }
    push(vm, arg(0), Value::object(record))?;
    Ok(Value::object(record))
}

/// `DecorateElements(constructor, prototype, records)`: the array of the instance and the
/// static method extra initializers.
pub(crate) fn decorate_elements(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let instance_extra = Value::object(new_array(vm)?);
    let static_extra = Value::object(new_array(vm)?);
    // Held: constructor, prototype, records, instance extra, static extra.
    holding(
        vm,
        &[arg(0), arg(1), arg(2), instance_extra, static_extra],
        |vm, held| {
            let count = length(vm, held.get(vm, 2))?;
            for pass in 0..4 {
                let (want_static, want_field) = match pass {
                    0 => (true, false),
                    1 => (false, false),
                    2 => (true, true),
                    _ => (false, true),
                };
                for index in 0..count {
                    let record = entry(vm, held.get(vm, 2), index)?;
                    let kind = small(vm, record, KIND)?;
                    let flags = small(vm, record, FLAGS)?;
                    if (flags & STATIC != 0) != want_static || (kind == FIELD) != want_field {
                        continue;
                    }
                    apply_to_element(vm, held, index, kind, flags)?;
                    if kind != FIELD && flags & PRIVATE == 0 {
                        let home = held.get(vm, if flags & STATIC != 0 { 0 } else { 1 });
                        let record = entry(vm, held.get(vm, 2), index)?;
                        define_method(vm, home, record, kind)?;
                    }
                }
            }
            let result = new_array(vm)?;
            store_element(vm, result, 0, held.get(vm, 3))?;
            store_element(vm, result, 1, held.get(vm, 4))?;
            Ok(Value::object(result))
        },
    )
}

/// ApplyDecoratorsToElementDefinition for the record at `index` of the held records.
fn apply_to_element(vm: &mut Vm, held: &Held, index: u32, kind: u32, flags: u32) -> VmResult<()> {
    let record = entry(vm, held.get(vm, 2), index)?;
    let count = length(vm, entry(vm, record, DECORATORS)?)? / 2;
    for step in 0..count {
        // Script ran since the last step, so everything is read again.
        let record = entry(vm, held.get(vm, 2), index)?;
        let decorators = entry(vm, record, DECORATORS)?;
        let decorator = entry(vm, decorators, step * 2)?;
        let receiver = entry(vm, decorators, step * 2 + 1)?;
        let extra = if kind == FIELD || kind == ACCESSOR {
            entry(vm, record, EXTRA)?
        } else if flags & STATIC != 0 {
            held.get(vm, 4)
        } else {
            held.get(vm, 3)
        };
        let state = Value::object(new_array(vm)?);
        let context = element_context(vm, record, kind, flags, extra, state)?;
        let value = match kind {
            FIELD => Value::UNDEFINED,
            ACCESSOR => {
                let pair = new_object(vm)?;
                let get = entry(vm, record, VALUE)?;
                let set = entry(vm, record, SECOND)?;
                add_data(vm, pair, "get", get)?;
                add_data(vm, pair, "set", set)?;
                Value::object(pair)
            }
            _ => entry(vm, record, VALUE)?,
        };
        let result = call_decorator(vm, decorator, receiver, value, context, state)?;
        apply_result(vm, held, index, kind, result)?;
    }
    Ok(())
}

/// Calls a decorator with its value and context, then marks its decoration state finished, so
/// the context's addInitializer throws from then on.
fn call_decorator(
    vm: &mut Vm,
    decorator: Value,
    receiver: Value,
    value: Value,
    context: Value,
    state: Value,
) -> VmResult<Value> {
    holding(vm, &[state], |vm, held| {
        let result = vm.call_value(decorator, receiver, &[value, context])?;
        store_element(vm, array(held.get(vm, 0))?, 0, Value::TRUE)?;
        Ok(result)
    })
}

/// Takes the value a decorator returned for the element at `index`.
fn apply_result(vm: &mut Vm, held: &Held, index: u32, kind: u32, result: Value) -> VmResult<()> {
    let record = entry(vm, held.get(vm, 2), index)?;
    match kind {
        FIELD => {
            if vm.is_callable(result) {
                push(vm, entry(vm, record, INITIALIZERS)?, result)?;
            } else if !result.is_undefined() {
                return Err(not_callable(vm, "a field decorator"));
            }
        }
        ACCESSOR => {
            if result.as_object().is_some() {
                holding(vm, &[result], |vm, inner| {
                    for (name, slot) in [("get", VALUE), ("set", SECOND)] {
                        let function = get_named(vm, inner.get(vm, 0), name)?;
                        let record = entry(vm, held.get(vm, 2), index)?;
                        if vm.is_callable(function) {
                            store_element(vm, array(record)?, slot, function)?;
                        } else if !function.is_undefined() {
                            return Err(not_callable(vm, "an accessor decorator's get or set"));
                        }
                    }
                    let init = get_named(vm, inner.get(vm, 0), "init")?;
                    let record = entry(vm, held.get(vm, 2), index)?;
                    if vm.is_callable(init) {
                        push(vm, entry(vm, record, INITIALIZERS)?, init)?;
                    } else if !init.is_undefined() {
                        return Err(not_callable(vm, "an accessor decorator's init"));
                    }
                    Ok(())
                })?;
            } else if !result.is_undefined() {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "an accessor decorator must return an object or undefined",
                ));
            }
        }
        _ => {
            if vm.is_callable(result) {
                store_element(vm, array(record)?, VALUE, result)?;
            } else if !result.is_undefined() {
                return Err(not_callable(vm, "a method decorator"));
            }
        }
    }
    Ok(())
}

fn not_callable(vm: &mut Vm, what: &str) -> Exn {
    let message = format!("{what} must return a function or undefined");
    vm.throw_error(ErrorKind::Type, &message)
}

fn get_named(vm: &mut Vm, target: Value, name: &str) -> VmResult<Value> {
    let atom = vm.heap.intern_str(name)?;
    vm.get_named_uncached(target, atom)
}

fn new_object(vm: &mut Vm) -> VmResult<ObjRef> {
    let proto = Value::object(vm.realm.object_proto);
    Ok(vm.heap.alloc_object(proto, Kind::Ordinary)?)
}

/// CreateDataPropertyOrThrow on a new ordinary object.
fn add_data(vm: &mut Vm, object: ObjRef, name: &str, value: Value) -> VmResult<()> {
    let atom = vm.heap.intern_str(name)?;
    vm.heap
        .add_property_with(object, atom, value, ATTR_DEFAULT)?;
    Ok(())
}

fn string(vm: &mut Vm, text: &str) -> VmResult<Value> {
    vm.alloc_string_value(JsStr::from_str_lossless(text))
}

/// A bound native function named `name`.
fn context_function(vm: &mut Vm, native: Native, bound: &[Value], name: &str) -> VmResult<Value> {
    let function = vm.bound_native(native, Value::UNDEFINED, bound)?;
    if !name.is_empty() {
        let object = function
            .as_object()
            .ok_or(Exn(&Failure::Internal("context function")))?;
        let value = string(vm, name)?;
        let desc = PropertyDescriptor {
            value: Some(value),
            ..PropertyDescriptor::default()
        };
        vm.define_property(object, Key::Atom(names::NAME), desc)?;
    }
    Ok(function)
}

/// CreateDecoratorContextObject for a class element.
fn element_context(
    vm: &mut Vm,
    record: Value,
    kind: u32,
    flags: u32,
    extra: Value,
    state: Value,
) -> VmResult<Value> {
    let context = new_object(vm)?;
    let kind_name = match kind {
        FIELD => "field",
        METHOD => "method",
        GETTER => "getter",
        SETTER => "setter",
        _ => "accessor",
    };
    let kind_value = string(vm, kind_name)?;
    add_data(vm, context, "kind", kind_value)?;
    let key = entry(vm, record, KEY)?;
    let private = Value::bool(flags & PRIVATE != 0);
    let access = new_object(vm)?;
    if kind != SETTER {
        let get = context_function(vm, Native::DecoratorAccessGet, &[key, private], "")?;
        add_data(vm, access, "get", get)?;
    }
    if matches!(kind, FIELD | SETTER | ACCESSOR) {
        let set = context_function(vm, Native::DecoratorAccessSet, &[key, private], "")?;
        add_data(vm, access, "set", set)?;
    }
    let has = context_function(vm, Native::DecoratorAccessHas, &[key, private], "has")?;
    add_data(vm, access, "has", has)?;
    add_data(vm, context, "access", Value::object(access))?;
    add_data(vm, context, "static", Value::bool(flags & STATIC != 0))?;
    add_data(vm, context, "private", private)?;
    let name = entry(vm, record, NAME)?;
    add_data(vm, context, "name", name)?;
    let add = context_function(
        vm,
        Native::DecoratorAddInitializer,
        &[extra, state],
        "addInitializer",
    )?;
    add_data(vm, context, "addInitializer", add)?;
    Ok(Value::object(context))
}

/// DefineMethodProperty for a public method, getter, setter or auto-accessor.
fn define_method(vm: &mut Vm, home: Value, record: Value, kind: u32) -> VmResult<()> {
    let home = home
        .as_object()
        .ok_or(Exn(&Failure::Internal("home object")))?;
    let key = entry(vm, record, KEY)?;
    let key = vm.property_key(key, true)?;
    let value = entry(vm, record, VALUE)?;
    let mut desc = PropertyDescriptor {
        enumerable: Some(false),
        configurable: Some(true),
        ..PropertyDescriptor::default()
    };
    match kind {
        METHOD => {
            desc.value = Some(value);
            desc.writable = Some(true);
        }
        GETTER => desc.get = Some(value),
        SETTER => desc.set = Some(value),
        _ => {
            desc.get = Some(value);
            desc.set = Some(entry(vm, record, SECOND)?);
        }
    }
    if !vm.define_property(home, key, desc)? {
        return Err(vm.throw_error(ErrorKind::Type, "cannot define a class element"));
    }
    Ok(())
}

/// `DecorateClass(constructor, name, extraInitializers, ...decorators)`: the class after
/// ApplyDecoratorsToClassDefinition.
pub(crate) fn decorate_class(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let count = args.len().saturating_sub(3) / 2;
    holding(vm, args, |vm, held| {
        for step in (0..count).rev() {
            let decorator = held.get(vm, 3 + step * 2);
            let receiver = held.get(vm, 4 + step * 2);
            let state = Value::object(new_array(vm)?);
            let context = new_object(vm)?;
            let kind = string(vm, "class")?;
            add_data(vm, context, "kind", kind)?;
            add_data(vm, context, "name", held.get(vm, 1))?;
            let add = context_function(
                vm,
                Native::DecoratorAddInitializer,
                &[held.get(vm, 2), state],
                "addInitializer",
            )?;
            add_data(vm, context, "addInitializer", add)?;
            let class = held.get(vm, 0);
            let result = call_decorator(
                vm,
                decorator,
                receiver,
                class,
                Value::object(context),
                state,
            )?;
            if vm.is_callable(result) {
                held.set(vm, 0, result);
            } else if !result.is_undefined() {
                return Err(not_callable(vm, "a class decorator"));
            }
        }
        Ok(held.get(vm, 0))
    })
}

/// `RunInitializers(receiver, initializers)`.
pub(crate) fn run_initializers(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    run_list(vm, arg(0), arg(1))?;
    Ok(Value::UNDEFINED)
}

fn run_list(vm: &mut Vm, receiver: Value, list: Value) -> VmResult<()> {
    if list.as_object().is_none() {
        return Ok(());
    }
    holding(vm, &[receiver, list], |vm, held| {
        let mut index = 0;
        while index < length(vm, held.get(vm, 1))? {
            let function = entry(vm, held.get(vm, 1), index)?;
            vm.call_value(function, held.get(vm, 0), &[])?;
            index += 1;
        }
        Ok(())
    })
}

/// `InitializeField(receiver, record, value)`.
pub(crate) fn initialize_field(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    holding(vm, &[arg(0), arg(1), arg(2)], |vm, held| {
        let mut index = 0;
        loop {
            let initializers = entry(vm, held.get(vm, 1), INITIALIZERS)?;
            if index >= length(vm, initializers)? {
                break;
            }
            let initializer = entry(vm, initializers, index)?;
            let value = vm.call_value(initializer, held.get(vm, 0), &[held.get(vm, 2)])?;
            held.set(vm, 2, value);
            index += 1;
        }
        Ok(held.get(vm, 2))
    })
}

/// `RunFieldInitializers(receiver, record)`.
pub(crate) fn run_field_initializers(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let record = arg(1);
    if record.as_object().is_none() {
        return Ok(Value::UNDEFINED);
    }
    let extra = entry(vm, record, EXTRA)?;
    run_list(vm, arg(0), extra)?;
    Ok(Value::UNDEFINED)
}

fn access_target(vm: &mut Vm, target: Value) -> VmResult<()> {
    if target.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "a decorator access function needs an object",
        ));
    }
    Ok(())
}

/// `access.get(object)`, bound to the key and whether it is private.
pub(crate) fn access_get(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let (key, private, target) = (arg(0), arg(1), arg(2));
    access_target(vm, target)?;
    if private == Value::TRUE {
        vm.get_private(target, key)
    } else {
        vm.get_keyed(target, key)
    }
}

/// `access.set(object, value)`, bound to the key and whether it is private.
pub(crate) fn access_set(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let (key, private, target, value) = (arg(0), arg(1), arg(2), arg(3));
    access_target(vm, target)?;
    if private == Value::TRUE {
        vm.set_private(target, key, value)?;
    } else {
        vm.set_keyed_throwing(target, key, value)?;
    }
    Ok(Value::UNDEFINED)
}

/// `access.has(object)`, bound to the key and whether it is private.
pub(crate) fn access_has(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let (key, private, target) = (arg(0), arg(1), arg(2));
    access_target(vm, target)?;
    if private == Value::TRUE {
        Ok(Value::bool(vm.private_in(target, key)?))
    } else {
        vm.has_property_op(key, target)
    }
}

/// `addInitializer(initializer)`, bound to the list it appends to and the decoration state.
pub(crate) fn add_initializer(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let arg = |index: usize| args.get(index).copied().unwrap_or(Value::UNDEFINED);
    let (list, state, initializer) = (arg(0), arg(1), arg(2));
    if entry(vm, state, 0)? == Value::TRUE {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "addInitializer cannot be called after its decorator has returned",
        ));
    }
    if !vm.is_callable(initializer) {
        return Err(vm.throw_error(ErrorKind::Type, "an initializer must be a function"));
    }
    push(vm, list, initializer)?;
    Ok(Value::UNDEFINED)
}
