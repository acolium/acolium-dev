//! WeakRef and FinalizationRegistry. The heap recognizes weak targets and registry cells during
//! collection; a registry's held values and cleanup callback remain strongly reachable. The
//! registry's cells are a private flat array of target, held value and token triples.

use crate::builtins::{arg, array_of_values, new_array, store_element};
use crate::heap::{Atom, Heap, Kind, names};
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

/// CanBeHeldWeakly: an object, or a symbol that `Symbol.for` does not return.
/// Every weak reference is made after this has allowed it, so the collector learns here that
/// there may be one to a symbol.
pub(crate) fn can_be_held(vm: &mut Vm, value: Value) -> bool {
    match value.as_symbol() {
        Some(symbol) => {
            vm.heap.note_weak_symbol();
            !vm.heap.atoms.is_registered(Atom(symbol))
        }
        None => value.as_object().is_some(),
    }
}

/// The private slot `atom` of `this`, or `None` when `this` lacks it.
fn private_slot(vm: &Vm, this: Value, atom: Atom) -> VmResult<Option<Value>> {
    let Some(object) = this.as_object() else {
        return Ok(None);
    };
    let record = *vm.heap.object(object)?;
    Ok(match vm.heap.own_property(&record, atom) {
        Some((slot, _)) => Some(vm.heap.slot_value(&record, slot)?),
        None => None,
    })
}

/// The `WeakRef` constructor.
pub(crate) fn weak_ref_construct(vm: &mut Vm, args: &[Value], construct: bool) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(ErrorKind::Type, "Constructor WeakRef requires 'new'"));
    }
    let target = arg(args, 0);
    if !can_be_held(vm, target) {
        return Err(vm.throw_error(ErrorKind::Type, "WeakRef: target cannot be held weakly"));
    }
    let proto = Value::object(vm.realm.weak_ref_proto);
    let object = vm.heap.alloc_object(proto, Kind::weak_ref(target))?;
    // A newly constructed weak reference protects its target through this job
    // and the Promise-microtask checkpoint, even if a collection runs first.
    vm.add_kept_object(target)?;
    Ok(Value::object(object))
}

/// WeakRef.prototype.deref.
pub(crate) fn weak_ref_deref(vm: &mut Vm, this: Value) -> VmResult<Value> {
    let target = match this.as_object() {
        Some(object) => vm.heap.object(object)?.kind.weak_target(),
        None => None,
    };
    match target {
        Some(target) if target.is_hole() => Ok(Value::UNDEFINED),
        Some(target) => {
            vm.add_kept_object(target)?;
            Ok(target)
        }
        None => Err(vm.throw_error(
            ErrorKind::Type,
            "WeakRef.prototype.deref called on an incompatible receiver",
        )),
    }
}

/// The `FinalizationRegistry` constructor.
pub(crate) fn registry_construct(vm: &mut Vm, args: &[Value], construct: bool) -> VmResult<Value> {
    if !construct {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "Constructor FinalizationRegistry requires 'new'",
        ));
    }
    if !vm.is_callable(arg(args, 0)) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "FinalizationRegistry: cleanup must be callable",
        ));
    }
    let proto = Value::object(vm.realm.finalization_registry_proto);
    let object = vm
        .heap
        .alloc_object(proto, Kind::finalization_registry(arg(args, 0)))?;
    let cells = new_array(vm)?;
    vm.heap.object_mut(cells)?.kind = Kind::RegistryCells;
    vm.heap
        .add_property_with(object, names::REGISTRY_CELLS, Value::object(cells), 0)?;
    Ok(Value::object(object))
}

/// The registry object and its cells array, or a TypeError naming the method that got the wrong
/// receiver.
fn registry_cells(vm: &mut Vm, this: Value, method: &str) -> VmResult<(ObjRef, ObjRef)> {
    let cells = private_slot(vm, this, names::REGISTRY_CELLS)?.and_then(|cells| cells.as_object());
    match (this.as_object(), cells) {
        (Some(object), Some(cells))
            if matches!(
                vm.heap.object(object)?.kind,
                Kind::FinalizationRegistry { .. }
            ) =>
        {
            Ok((object, cells))
        }
        _ => {
            let message = format!("{method} called on an incompatible receiver");
            Err(vm.throw_error(ErrorKind::Type, &message))
        }
    }
}

/// FinalizationRegistry.prototype.register: records a cell for the target.
pub(crate) fn registry_register(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (_, cells) = registry_cells(vm, this, "FinalizationRegistry.prototype.register")?;
    let target = arg(args, 0);
    let held = arg(args, 1);
    let token = arg(args, 2);
    if !can_be_held(vm, target) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "FinalizationRegistry.prototype.register: target cannot be held weakly",
        ));
    }
    if target == held {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "FinalizationRegistry.prototype.register: target and held value must differ",
        ));
    }
    if !token.is_undefined() && !can_be_held(vm, token) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "FinalizationRegistry.prototype.register: unregister token cannot be held weakly",
        ));
    }
    // The cells array is private and append-only. Its element count is already stored
    // in the heap record; materializing all prior cells made N registrations quadratic
    // in time and allocated O(N) temporary memory on every registration.
    let index = Heap::element_len(vm.heap.object(cells)?);
    if index > u32::MAX - 3 {
        return Err(vm.throw_error(ErrorKind::Range, "too many cells"));
    }
    // A three-element registration is one logical operation. If growing the dense
    // array fails after a successful first or second store, restore the original
    // length; otherwise the next registration would misalign all following cells.
    let appended = (|| {
        store_element(vm, cells, index, target)?;
        store_element(vm, cells, index + 1, held)?;
        store_element(vm, cells, index + 2, token)
    })();
    if let Err(error) = appended {
        vm.heap.truncate_elements(cells, index)?;
        return Err(error);
    }
    Ok(Value::UNDEFINED)
}

/// FinalizationRegistry.prototype.unregister: removes every cell registered with the token.
pub(crate) fn registry_unregister(vm: &mut Vm, this: Value, args: &[Value]) -> VmResult<Value> {
    let (_, cells) = registry_cells(vm, this, "FinalizationRegistry.prototype.unregister")?;
    let token = arg(args, 0);
    if !can_be_held(vm, token) {
        return Err(vm.throw_error(
            ErrorKind::Type,
            "FinalizationRegistry.prototype.unregister: unregister token cannot be held weakly",
        ));
    }
    // The private cells array is a sequence of triples. Compact it in place: the read
    // cursor is never behind the write cursor, and neither property gets exposed to JS.
    // The old path copied every cell and allocated a second heap array even if no token
    // matched, adding O(N) peak temporary memory for every unregister.
    let record = *vm.heap.object(cells)?;
    let original_len = Heap::element_len(&record);
    let length = original_len - original_len % 3;
    // Charge the full scan before editing anything. An interrupt during in-place
    // compaction would otherwise expose a partly rewritten registry on retry.
    vm.charge_native_work(u64::from(length / 3))?;
    // Recover incomplete records left by an earlier failed append, if any.
    if length != original_len {
        vm.heap.truncate_elements(cells, length)?;
    }
    let mut write = 0u32;
    let mut removed = false;
    for read in (0..length).step_by(3) {
        // Preserve a GC-cleared target's HOLE marker when compacting triples.
        // Ordinary indexed lookup turns HOLE into None, which would silently
        // turn an eligible finalizer into a permanently pending live-looking cell.
        let target = vm.heap.internal_element(&record, read)?;
        let held = vm.heap.internal_element(&record, read + 1)?;
        let registered = vm.heap.internal_element(&record, read + 2)?;
        if registered == token {
            removed = true;
            continue;
        }
        if write != read {
            vm.heap.set_element(cells, write, target)?;
            vm.heap.set_element(cells, write + 1, held)?;
            vm.heap.set_element(cells, write + 2, registered)?;
        }
        write += 3;
    }
    if removed {
        vm.heap.truncate_elements(cells, write)?;
    }
    Ok(Value::bool(removed))
}

/// Remove and return one eligible held value. This is called only by a host
/// finalization task, never by the collector or a Promise microtask.
///
/// The cleanup order is intentionally unspecified. Moving the final triple
/// into the hole is O(1) after the scan, keeps the remaining unregister tokens
/// valid, and releases the held value from the registry before invoking JS.
pub(crate) fn take_ready_cleanup(
    vm: &mut Vm,
    registry: ObjRef,
) -> VmResult<Option<(Value, Value)>> {
    let callback = vm
        .heap
        .object(registry)?
        .kind
        .cleanup_callback()
        .ok_or(Exn(&Failure::Internal("finalization registry kind")))?;
    let (_, cells) = registry_cells(vm, Value::object(registry), "FinalizationRegistry cleanup")?;
    let record = *vm.heap.object(cells)?;
    let length = Heap::element_len(&record);
    for index in (0..length - length % 3).step_by(3) {
        let target = vm.heap.internal_element(&record, index)?;
        if !target.is_hole() {
            continue;
        }
        let held = vm.heap.internal_element(&record, index + 1)?;
        let last = length - 3;
        if index != last {
            for offset in 0..3 {
                // The last cell may itself be eligible. Keep its cleared
                // target marker intact when moving it into the removed slot.
                let value = vm.heap.internal_element(&record, last + offset)?;
                vm.heap.set_element(cells, index + offset, value)?;
            }
        }
        vm.heap.truncate_elements(cells, last)?;
        return Ok(Some((callback, held)));
    }
    Ok(None)
}

/// The `errors` array of an AggregateError, built from the iterable it was given.
pub(crate) fn aggregate_errors(vm: &mut Vm, iterable: Value) -> VmResult<Value> {
    let iterator = vm.get_iterator(iterable)?;
    let next_method = vm.iterator_next_method(iterator)?;
    let mut errors = Vec::new();
    while let Some(error) = vm.iterator_step(iterator, next_method)? {
        // The list is temporary native memory, not a heap-managed allocation.
        // A failed growth must become the VM's OOM error instead of panicking.
        if errors.len() == errors.capacity() {
            errors.try_reserve(1).map_err(|_| Exn::OUT_OF_MEMORY)?;
        }
        errors.push(error);
    }
    array_of_values(vm, &errors)
}
