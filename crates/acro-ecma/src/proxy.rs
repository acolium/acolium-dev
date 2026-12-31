//! Proxy objects. Each internal method of a proxy calls the matching trap of its handler, and when
//! the handler has no such trap, does the same operation on the target. The object operations in
//! `ops.rs` and the natives call these functions for a proxy. Invariant checks are not modeled yet.

use core::ops::ControlFlow;

use crate::builtins::{
    arg, array_of_values, descriptor_object, key_value, own_descriptor, to_property_descriptor,
};
use crate::heap::{ATTR_CONFIGURABLE, Atom, Kind, NO_OBJECT, names};
use crate::ops::{Key, PropertyDescriptor};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// The target and handler of a proxy. A revoked proxy has no handler, so it throws on use.
///
/// Every internal method of a proxy starts here, so a chain of proxies, or one that leads back to
/// itself through a prototype, ends in a RangeError or at the deadline.
fn parts(vm: &mut Vm, proxy: ObjRef) -> VmResult<(ObjRef, ObjRef)> {
    vm.check_native_stack()?;
    vm.charge_native_work(1)?;
    match vm.heap.object(proxy)?.kind {
        Kind::Proxy { target, handler } if handler != NO_OBJECT => {
            Ok((ObjRef(target), ObjRef(handler)))
        }
        Kind::Proxy { .. } => Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot perform operation on a revoked proxy",
        )),
        _ => Err(vm.throw_error(ErrorKind::Type, "value is not a proxy")),
    }
}

/// The trap named `name` on `handler`, or `None` when the handler does not define one.
fn trap(vm: &mut Vm, handler: ObjRef, name: Atom) -> VmResult<Option<Value>> {
    let method = vm.get_named_uncached(Value::object(handler), name)?;
    if method.is_nullish() {
        return Ok(None);
    }
    if !vm.is_callable(method) {
        return Err(vm.throw_error(ErrorKind::Type, "proxy trap is not a function"));
    }
    Ok(Some(method))
}

/// The key as a trap gets it. Traps often use it to read the target, for which the virtual machine
/// remembers the name of its string.
fn trap_key(vm: &mut Vm, key: Key) -> VmResult<Value> {
    match key {
        // Script would decide what an internal slot holds.
        Key::Atom(atom) if vm.heap.atoms.is_private(atom) => {
            Err(Exn(&Failure::Internal("a private name at a proxy")))
        }
        Key::Atom(atom) if !vm.heap.atoms.is_symbol(atom) => vm.cached_name(atom),
        _ => key_value(vm, key),
    }
}

/// Whether `target` itself has a configurable property `key`, about which a trap may say what it
/// likes. A false result only means that the descriptor tells.
fn is_configurable_here(vm: &Vm, target: ObjRef, key: Key) -> VmResult<bool> {
    let Key::Atom(atom) = key else {
        return Ok(false);
    };
    let found = vm.heap.own_property(vm.heap.object(target)?, atom);
    Ok(found.is_some_and(|(_, attrs)| attrs & ATTR_CONFIGURABLE != 0))
}

/// The proxy of `new Proxy(target, handler)`.
pub(crate) fn constructor(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let (Some(target), Some(handler)) = (arg(args, 0).as_object(), arg(args, 1).as_object()) else {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Cannot create proxy with a non-object as target or handler",
        ));
    };
    let kind = Kind::Proxy {
        target: target.0,
        handler: handler.0,
    };
    Ok(Value::object(vm.heap.alloc_object(Value::NULL, kind)?))
}

/// Proxy.revocable: the proxy and a function that revokes it.
pub(crate) fn revocable(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let proxy = constructor(vm, args)?;
    let revoke = vm.bound_native(crate::builtins::Native::ProxyRevoke, proxy, &[])?;
    let result = vm
        .heap
        .alloc_object(Value::object(vm.realm.object_proto), Kind::Ordinary)?;
    let proxy_name = vm.heap.intern_str("proxy")?;
    let revoke_name = vm.heap.intern_str("revoke")?;
    vm.heap.add_property(result, proxy_name, proxy)?;
    vm.heap.add_property(result, revoke_name, revoke)?;
    Ok(Value::object(result))
}

/// The revocation function: the proxy loses its handler, and every later use throws.
pub(crate) fn revoke(vm: &mut Vm, this: Value) -> VmResult<Value> {
    if let Some(proxy) = this.as_object() {
        if let Kind::Proxy { target, .. } = vm.heap.object(proxy)?.kind {
            vm.heap.object_mut(proxy)?.kind = Kind::Proxy {
                target,
                handler: NO_OBJECT,
            };
        }
    }
    Ok(Value::UNDEFINED)
}

/// [[Get]] with `receiver`. A getter on the target that is not configurable and not writable must
/// agree with the trap's answer.
pub(crate) fn get(vm: &mut Vm, proxy: ObjRef, key: Key, receiver: Value) -> VmResult<Value> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        return crate::module::get(vm, proxy, module, key);
    }
    let mut current = proxy;
    let (target, handler, method) = loop {
        let (target, handler) = parts(vm, current)?;
        if let Some(method) = trap(vm, handler, names::GET)? {
            break (target, handler, method);
        }
        if !matches!(vm.heap.object(target)?.kind, Kind::Proxy { .. }) {
            return vm.get_with_receiver(target, key, receiver);
        }
        // Preserve the original receiver and each handler lookup, but do not
        // recurse through native frames when a proxy has no get trap.
        current = target;
    };
    let name = trap_key(vm, key)?;
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), name, receiver],
    )?;
    if is_configurable_here(vm, target, key)? {
        return Ok(result);
    }
    if let Some(desc) = crate::builtins::own_descriptor(vm, target, key)? {
        if desc.configurable == Some(false) {
            if desc.is_accessor() {
                if desc.get.is_none_or(|getter| getter.is_undefined()) && !result.is_undefined() {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "proxy get returned a value for a non-configurable accessor without a getter",
                    ));
                }
            } else if desc.writable == Some(false) {
                let value = desc.value.unwrap_or(Value::UNDEFINED);
                if !vm.same_value(result, value)? {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "proxy get returned a different value for a non-configurable, non-writable property",
                    ));
                }
            }
        }
    }
    Ok(result)
}

/// [[Set]] with `receiver`. The result says whether the store took effect. A true answer must not
/// change a non-configurable property that the target keeps fixed.
pub(crate) fn set(
    vm: &mut Vm,
    proxy: ObjRef,
    key: Key,
    value: Value,
    receiver: Value,
) -> VmResult<bool> {
    // A module namespace's exports are read-only.
    if crate::module::namespace_module(vm, proxy).is_some() {
        return Ok(false);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::SET)? else {
        return vm.set_with_receiver(target, key, value, receiver);
    };
    let name = trap_key(vm, key)?;
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), name, value, receiver],
    )?;
    if !vm.to_boolean(result)? {
        return Ok(false);
    }
    if is_configurable_here(vm, target, key)? {
        return Ok(true);
    }
    if let Some(desc) = crate::builtins::own_descriptor(vm, target, key)? {
        if desc.configurable == Some(false) {
            if desc.is_accessor() {
                if desc.set.is_none_or(|setter| setter.is_undefined()) {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "proxy set succeeded for a non-configurable accessor without a setter",
                    ));
                }
            } else if desc.writable == Some(false) {
                let fixed = desc.value.unwrap_or(Value::UNDEFINED);
                if !vm.same_value(value, fixed)? {
                    return Err(vm.throw_error(
                        ErrorKind::Type,
                        "proxy set changed a non-configurable, non-writable property",
                    ));
                }
            }
        }
    }
    Ok(true)
}

/// [[HasProperty]], or the target to ask when the handler has no trap. The caller goes on there, so
/// that a cycle of proxies and prototypes has an end. A false answer may not hide a property the
/// target keeps fixed.
pub(crate) fn has(vm: &mut Vm, proxy: ObjRef, key: Key) -> VmResult<ControlFlow<bool, ObjRef>> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        return crate::module::has(vm, proxy, module, key).map(ControlFlow::Break);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::HAS)? else {
        return Ok(ControlFlow::Continue(target));
    };
    let name = trap_key(vm, key)?;
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), name],
    )?;
    let answer = vm.to_boolean(result)?;
    if !answer {
        if let Some(desc) = crate::builtins::own_descriptor(vm, target, key)? {
            if desc.configurable == Some(false) {
                return Err(
                    vm.throw_error(ErrorKind::Type, "proxy has hid a non-configurable property")
                );
            }
            if !vm.is_extensible_object(target)? {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy has hid a property of a non-extensible target",
                ));
            }
        }
    }
    Ok(ControlFlow::Break(answer))
}

/// [[Delete]]. A true answer may not remove a property the target keeps fixed.
pub(crate) fn delete(vm: &mut Vm, proxy: ObjRef, key: Key) -> VmResult<bool> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        return crate::module::delete(vm, proxy, module, key);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::DELETE_PROPERTY)? else {
        return match key {
            Key::Atom(atom) => vm.delete_named(target, atom),
            Key::Index(index) => {
                vm.delete_property(Value::object(target), Value::number(f64::from(index)))
            }
            Key::Absent => Ok(true),
        };
    };
    let name = trap_key(vm, key)?;
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), name],
    )?;
    let answer = vm.to_boolean(result)?;
    if answer {
        if let Some(desc) = crate::builtins::own_descriptor(vm, target, key)? {
            if desc.configurable == Some(false) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy deleteProperty removed a non-configurable property",
                ));
            }
            if !vm.is_extensible_object(target)? {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy deleteProperty removed a property of a non-extensible target",
                ));
            }
        }
    }
    Ok(answer)
}

/// [[OwnPropertyKeys]]: the keys the trap gives, checked against the target's keys.
pub(crate) fn own_keys(vm: &mut Vm, proxy: ObjRef) -> VmResult<Vec<Key>> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        return crate::module::own_keys(vm, proxy, module);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::OWN_KEYS)? else {
        return vm.own_keys(target);
    };
    let list = vm.call_value(method, Value::object(handler), &[Value::object(target)])?;
    if list.as_object().is_none() {
        return Err(vm.throw_error(ErrorKind::Type, "proxy ownKeys did not return an object"));
    }
    let length = vm.get_by_key(list, Key::Atom(crate::heap::names::LENGTH))?;
    let length = vm.coerce_number(length)?.clamp(0.0, f64::from(u32::MAX));
    let mut keys = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut index = 0u32;
    while f64::from(index) < length {
        vm.charge_native_work(1)?;
        let element = vm.get_by_key(list, Key::Index(index))?;
        if element.as_string().is_none() && element.as_symbol().is_none() {
            return Err(vm.throw_error(ErrorKind::Type, "proxy ownKeys entry is not a key"));
        }
        let key = vm.property_key(element, true)?;
        if !seen.insert(key) {
            return Err(vm.throw_error(ErrorKind::Type, "proxy ownKeys lists a key twice"));
        }
        keys.push(key);
        index += 1;
    }
    let extensible = vm.is_extensible_object(target)?;
    let mut nonconfigurable = Vec::new();
    let mut configurable = Vec::new();
    for key in vm.own_keys(target)? {
        vm.tick()?;
        let fixed =
            own_descriptor(vm, target, key)?.is_some_and(|desc| desc.configurable == Some(false));
        if fixed {
            nonconfigurable.push(key);
        } else {
            configurable.push(key);
        }
    }
    if extensible && nonconfigurable.is_empty() {
        return Ok(keys);
    }
    let mut unchecked: std::collections::HashSet<Key> = keys.iter().copied().collect();
    for key in nonconfigurable {
        if !unchecked.remove(&key) {
            return Err(vm.throw_error(ErrorKind::Type, "proxy ownKeys hides a fixed property"));
        }
    }
    if extensible {
        return Ok(keys);
    }
    for key in configurable {
        if !unchecked.remove(&key) {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "proxy ownKeys hides a key of a non-extensible target",
            ));
        }
    }
    if !unchecked.is_empty() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "proxy ownKeys adds a key to a non-extensible target",
        ));
    }
    Ok(keys)
}

/// [[GetOwnProperty]], completed with the defaults of a complete descriptor.
pub(crate) fn get_own_property(
    vm: &mut Vm,
    proxy: ObjRef,
    key: Key,
) -> VmResult<Option<PropertyDescriptor>> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        return crate::module::get_own_property(vm, proxy, module, key);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::GET_OWN_PROPERTY_DESCRIPTOR)? else {
        return own_descriptor(vm, target, key);
    };
    let key_value = trap_key(vm, key)?;
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), key_value],
    )?;
    let target_desc = own_descriptor(vm, target, key)?;
    if result.is_undefined() {
        let Some(current) = target_desc else {
            return Ok(None);
        };
        if current.configurable == Some(false) {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "proxy getOwnPropertyDescriptor hides a fixed property",
            ));
        }
        if !vm.is_extensible_object(target)? {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "proxy getOwnPropertyDescriptor hides a property of a non-extensible target",
            ));
        }
        return Ok(None);
    }
    if result.as_object().is_none() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "proxy getOwnPropertyDescriptor did not return an object",
        ));
    }
    let mut desc = to_property_descriptor(vm, result)?;
    if desc.get.is_none() && desc.set.is_none() {
        desc.value.get_or_insert(Value::UNDEFINED);
        desc.writable.get_or_insert(false);
    } else {
        desc.get.get_or_insert(Value::UNDEFINED);
        desc.set.get_or_insert(Value::UNDEFINED);
    }
    desc.enumerable.get_or_insert(false);
    desc.configurable.get_or_insert(false);
    let extensible = vm.is_extensible_object(target)?;
    if !vm.is_compatible_descriptor(extensible, &desc, target_desc.as_ref())? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "proxy getOwnPropertyDescriptor reports an incompatible descriptor",
        ));
    }
    if desc.configurable == Some(false) {
        let fixed_writable = target_desc.is_some_and(|current| {
            current.is_data()
                && current.configurable == Some(false)
                && current.writable == Some(true)
        });
        let reported_fixed = target_desc.is_some_and(|current| current.configurable == Some(false));
        if !reported_fixed || (desc.writable == Some(false) && fixed_writable) {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "proxy getOwnPropertyDescriptor reports a fixed property the target lacks",
            ));
        }
    }
    Ok(Some(desc))
}

/// [[DefineOwnProperty]].
pub(crate) fn define_property(
    vm: &mut Vm,
    proxy: ObjRef,
    key: Key,
    desc: PropertyDescriptor,
) -> VmResult<bool> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        return crate::module::define_property(vm, proxy, module, key, &desc);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::DEFINE_PROPERTY)? else {
        return vm.define_property(target, key, desc);
    };
    let key_arg = key_value(vm, key)?;
    let descriptor = descriptor_object(vm, desc)?;
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), key_arg, descriptor],
    )?;
    if !vm.to_boolean(result)? {
        return Ok(false);
    }
    let target_desc = own_descriptor(vm, target, key)?;
    let setting_fixed = desc.configurable == Some(false);
    match target_desc {
        None => {
            if !vm.is_extensible_object(target)? {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy defineProperty adds a property to a non-extensible target",
                ));
            }
            if setting_fixed {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy defineProperty reports a fixed property the target lacks",
                ));
            }
        }
        Some(current) => {
            let extensible = vm.is_extensible_object(target)?;
            if !vm.is_compatible_descriptor(extensible, &desc, Some(&current))? {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy defineProperty is incompatible with the target property",
                ));
            }
            if setting_fixed && current.configurable == Some(true) {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy defineProperty fixes a property the target leaves configurable",
                ));
            }
            if current.is_data()
                && current.configurable == Some(false)
                && current.writable == Some(true)
                && desc.writable == Some(false)
            {
                return Err(vm.throw_error(
                    ErrorKind::Type,
                    "proxy defineProperty makes a writable fixed property read-only",
                ));
            }
        }
    }
    Ok(true)
}

/// [[GetPrototypeOf]].
pub(crate) fn get_prototype(vm: &mut Vm, proxy: ObjRef) -> VmResult<Value> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        let _ = module;
        return Ok(Value::NULL);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::GET_PROTOTYPE_OF)? else {
        return vm.prototype_of_object(target);
    };
    let result = vm.call_value(method, Value::object(handler), &[Value::object(target)])?;
    if result.as_object().is_none() && !result.is_null() {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "proxy getPrototypeOf did not return an object or null",
        ));
    }
    if !vm.is_extensible_object(target)? {
        let target_proto = vm.prototype_of_object(target)?;
        if !vm.same_value(result, target_proto)? {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "proxy getPrototypeOf differs from a non-extensible target",
            ));
        }
    }
    Ok(result)
}

/// [[SetPrototypeOf]] of a proxy. A true answer for a non-extensible target must name its prototype.
pub(crate) fn set_prototype(vm: &mut Vm, proxy: ObjRef, proto: Value) -> VmResult<bool> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        let _ = module;
        return Ok(proto.is_null());
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::SET_PROTOTYPE_OF)? else {
        return set_prototype_of_object(vm, target, proto);
    };
    let result = vm.call_value(
        method,
        Value::object(handler),
        &[Value::object(target), proto],
    )?;
    if !vm.to_boolean(result)? {
        return Ok(false);
    }
    if !vm.is_extensible_object(target)? {
        let target_proto = vm.prototype_of_object(target)?;
        if !vm.same_value(proto, target_proto)? {
            return Err(vm.throw_error(
                ErrorKind::Type,
                "proxy setPrototypeOf differs from a non-extensible target",
            ));
        }
    }
    Ok(true)
}

/// OrdinarySetPrototypeOf for any object. A proxy asks its own trap. Object.prototype is an
/// immutable prototype, a non-extensible object keeps its prototype, and a cycle is refused.
pub(crate) fn set_prototype_of_object(vm: &mut Vm, object: ObjRef, proto: Value) -> VmResult<bool> {
    if vm.is_proxy(object) {
        return set_prototype(vm, object, proto);
    }
    let record = *vm.heap.object(object)?;
    if record.proto() == proto {
        return Ok(true);
    }
    if record.non_extensible() || object == vm.realm.object_proto {
        return Ok(false);
    }
    let mut current = proto.as_object();
    while let Some(handle) = current {
        if handle == object {
            return Ok(false);
        }
        // A proxy on the chain answers for its own prototype, so the walk for a cycle stops there.
        let ancestor = *vm.heap.object(handle)?;
        if matches!(ancestor.kind, Kind::Proxy { .. }) {
            break;
        }
        current = ancestor.proto().as_object();
    }
    vm.heap.object_mut(object)?.set_proto(proto);
    Ok(true)
}

/// [[IsExtensible]]. The trap's answer must agree with the target.
pub(crate) fn is_extensible(vm: &mut Vm, proxy: ObjRef) -> VmResult<bool> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        let _ = module;
        return Ok(false);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::IS_EXTENSIBLE)? else {
        return vm.is_extensible_object(target);
    };
    let result = vm.call_value(method, Value::object(handler), &[Value::object(target)])?;
    let answer = vm.to_boolean(result)?;
    if answer != vm.is_extensible_object(target)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "proxy isExtensible differs from its target",
        ));
    }
    Ok(answer)
}

/// [[PreventExtensions]]. A true answer requires a target that is no longer extensible.
pub(crate) fn prevent_extensions(vm: &mut Vm, proxy: ObjRef) -> VmResult<bool> {
    if let Some(module) = crate::module::namespace_module(vm, proxy) {
        let _ = module;
        return Ok(true);
    }
    let (target, handler) = parts(vm, proxy)?;
    let Some(method) = trap(vm, handler, names::PREVENT_EXTENSIONS)? else {
        return vm.prevent_extensions_object(target);
    };
    let result = vm.call_value(method, Value::object(handler), &[Value::object(target)])?;
    let answer = vm.to_boolean(result)?;
    if answer && vm.is_extensible_object(target)? {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "proxy preventExtensions returned true for an extensible target",
        ));
    }
    Ok(answer)
}

/// [[Call]] of a proxy whose target is callable.
pub(crate) fn call(vm: &mut Vm, proxy: ObjRef, this: Value, args: &[Value]) -> VmResult<Value> {
    let mut current = proxy;
    let mut pending_work = 0u64;
    loop {
        let (target, handler) = parts(vm, current)?;
        if let Some(method) = trap(vm, handler, names::APPLY)? {
            if pending_work != 0 {
                vm.charge_native_work(pending_work)?;
            }
            let list = array_of_values(vm, args)?;
            return vm.call_value(
                method,
                Value::object(handler),
                &[Value::object(target), this, list],
            );
        }
        if matches!(vm.heap.object(target)?.kind, Kind::Proxy { .. }) {
            // No trap: a transparent proxy does not need another native frame.
            current = target;
            pending_work += 1;
            if pending_work == 256 {
                vm.charge_native_work(pending_work)?;
                pending_work = 0;
            }
        } else {
            if pending_work != 0 {
                vm.charge_native_work(pending_work)?;
            }
            return vm.call_value(Value::object(target), this, args);
        }
    }
}

/// [[Construct]] of a proxy whose target is a constructor.
pub(crate) fn construct(
    vm: &mut Vm,
    proxy: ObjRef,
    args: &[Value],
    new_target: Value,
) -> VmResult<Value> {
    let mut current = proxy;
    let mut pending_work = 0u64;
    loop {
        let (target, handler) = parts(vm, current)?;
        if let Some(method) = trap(vm, handler, names::CONSTRUCT)? {
            if pending_work != 0 {
                vm.charge_native_work(pending_work)?;
            }
            let list = array_of_values(vm, args)?;
            let result = vm.call_value(
                method,
                Value::object(handler),
                &[Value::object(target), list, new_target],
            )?;
            if result.as_object().is_none() {
                return Err(
                    vm.throw_error(ErrorKind::Type, "proxy construct did not return an object")
                );
            }
            return Ok(result);
        }
        if matches!(vm.heap.object(target)?.kind, Kind::Proxy { .. }) {
            current = target;
            pending_work += 1;
            if pending_work == 256 {
                vm.charge_native_work(pending_work)?;
                pending_work = 0;
            }
        } else {
            if pending_work != 0 {
                vm.charge_native_work(pending_work)?;
            }
            return vm.construct_with_target(Value::object(target), args, new_target);
        }
    }
}
