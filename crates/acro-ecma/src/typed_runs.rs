//! Work on many elements of a typed array at once.
//!
//! The bytes of an ArrayBuffer are in 64-bit words of the heap, and an element is always inside
//! one word, since the offset of a view is a multiple of the element size. No script runs in any
//! of these operations, so the buffer and the length of the view stay what they are. The bytes of
//! a SharedArrayBuffer are elsewhere, and the elements of those are handled one by one.

use std::cmp::Ordering;

use crate::builtins::Work;
use crate::typed_array::{Element, Numeric, View, buffer_bytes, convert, encode};
use crate::typed_array::{decode_number, encode_number};
use crate::value::{ObjRef, Value};
use crate::vm::{Exn, Vm, VmResult};

/// Runs `$body` with `$kind` as the constant that `$element` is, so that each type gets a loop of
/// its own.
macro_rules! per_element {
    ($element:expr, $kind:ident => $body:expr) => {
        match $element {
            Element::Int8 => per_element!(@ Int8, $kind => $body),
            Element::Uint8 => per_element!(@ Uint8, $kind => $body),
            Element::Uint8Clamped => per_element!(@ Uint8Clamped, $kind => $body),
            Element::Int16 => per_element!(@ Int16, $kind => $body),
            Element::Uint16 => per_element!(@ Uint16, $kind => $body),
            Element::Int32 => per_element!(@ Int32, $kind => $body),
            Element::Uint32 => per_element!(@ Uint32, $kind => $body),
            Element::Float16 => per_element!(@ Float16, $kind => $body),
            Element::Float32 => per_element!(@ Float32, $kind => $body),
            Element::Float64 => per_element!(@ Float64, $kind => $body),
            Element::BigInt64 => per_element!(@ BigInt64, $kind => $body),
            Element::BigUint64 => per_element!(@ BigUint64, $kind => $body),
        }
    };
    (@ $name:ident, $kind:ident => $body:expr) => {{
        const $kind: Element = Element::$name;
        $body
    }};
}

/// The word at byte `at`, shifted so that its low bytes are the element there.
#[inline(always)]
fn raw_at(words: &[u64], at: usize) -> u64 {
    words.get(at / 8).map_or(0, |word| word >> (8 * (at % 8)))
}

#[inline(always)]
fn number_at(kind: Element, words: &[u64], at: usize) -> f64 {
    decode_number(kind, raw_at(words, at).to_le_bytes()).unwrap_or(0.0)
}

/// Stores the low `size` bytes of `bits`, whose others are zero, at byte `at`.
#[inline(always)]
fn put_at(words: &mut [u64], at: usize, size: usize, bits: u64) {
    if let Some(word) = words.get_mut(at / 8) {
        let shift = 8 * (at % 8);
        let mask = u64::MAX >> (64 - 8 * size);
        *word = *word & !(mask << shift) | bits << shift;
    }
}

#[inline(always)]
fn put_number(kind: Element, words: &mut [u64], at: usize, number: f64) {
    let bits = u64::from_le_bytes(encode_number(kind, number));
    put_at(words, at, kind.size(), bits);
}

/// The default order of numbers in a typed array: -0 before +0, and NaN last.
fn number_order(x: &f64, y: &f64) -> Ordering {
    x.partial_cmp(y)
        .filter(|order| order.is_ne())
        .unwrap_or_else(|| {
            let key = |value: &f64| (value.is_nan(), value.is_sign_positive() || value.is_nan());
            key(x).cmp(&key(y))
        })
}

impl View {
    /// The record with the bytes of the buffer, unless that is shared or detached.
    fn block(&self, vm: &Vm) -> VmResult<Option<ObjRef>> {
        buffer_bytes(vm, self.buffer)
    }

    /// Counts work on `count` elements. Copying and filling is counted by the word.
    fn charge(&self, vm: &mut Vm, count: usize) -> VmResult<()> {
        vm.charge_native_work((count * self.element.size()).div_ceil(8) as u64)
    }

    /// Appends `count` elements from `from` on to `values`, and undefined for those that are not
    /// in the window.
    pub(crate) fn read_run(
        &self,
        vm: &mut Vm,
        from: usize,
        count: usize,
        values: &mut Vec<Value>,
    ) -> VmResult<()> {
        values.try_reserve(count).map_err(|_| Exn::OUT_OF_MEMORY)?;
        vm.charge_native_work(count as u64)?;
        let length = self.length(vm)?.unwrap_or(0);
        let present = length.saturating_sub(from).min(count);
        let block = self.block(vm)?.filter(|_| !self.element.is_bigint());
        if let Some(block) = block {
            let words = vm.heap.byte_words(block)?;
            per_element!(self.element, KIND => {
                let start = self.offset + from * KIND.size();
                values.extend((0..present).map(|index| {
                    Value::number(number_at(KIND, words, start + index * KIND.size()))
                }));
            });
        } else {
            for index in from..from + present {
                let value = self.get(vm, index)?;
                values.push(value);
            }
        }
        values.resize(values.len() + count - present, Value::UNDEFINED);
        Ok(())
    }

    /// Stores `values`, which are Numbers or BigInts as the element type asks for, from `to` on.
    /// Those past the window are left out.
    pub(crate) fn store_run(&self, vm: &mut Vm, to: usize, values: &[Value]) -> VmResult<()> {
        let stored = self.store_numbers(vm, to, values)?;
        for (index, &value) in values.iter().enumerate().skip(stored) {
            vm.tick()?;
            let converted = convert(vm, self.element, value)?;
            self.store(vm, to + index, &converted)?;
        }
        Ok(())
    }

    /// Stores the Numbers at the start of `values` from `to` on, and gives how many these are.
    /// There may be more, which the caller stores in another way.
    pub(crate) fn store_numbers(
        &self,
        vm: &mut Vm,
        to: usize,
        values: &[Value],
    ) -> VmResult<usize> {
        vm.charge_native_work(values.len() as u64)?;
        let Some(block) = self.block(vm)?.filter(|_| !self.element.is_bigint()) else {
            return Ok(0);
        };
        let room = self.length(vm)?.unwrap_or(0).saturating_sub(to);
        let words = vm.heap.byte_words_mut(block)?;
        Ok(per_element!(self.element, KIND => {
            let start = self.offset + to * KIND.size();
            let mut count = 0;
            for number in values.iter().map_while(|value| value.as_number()) {
                if count < room {
                    put_number(KIND, words, start + count * KIND.size(), number);
                }
                count += 1;
            }
            count
        }))
    }

    /// Stores the first `length` elements of an array-like from `to` on. Each is read after the
    /// one before it is stored, since a getter or a conversion can see that.
    pub(crate) fn store_array_like(
        &self,
        vm: &mut Vm,
        to: usize,
        source: Value,
        length: usize,
    ) -> VmResult<()> {
        let (mut index, mut most) = (0, 64);
        let mut values = Vec::new();
        while index < length {
            // Neither the elements of an Array that are Numbers nor their conversion run script.
            values.clear();
            let end = length.min(index + most);
            vm.read_run(source, index as u64, end as u64, &mut values)?;
            let stored = self.store_numbers(vm, to + index, &values)?;
            index += stored;
            most = if stored == most { 4096 } else { 1 };
            if index == end {
                continue;
            }
            if index < length {
                let value = vm.get_keyed(source, Value::number(index as f64))?;
                let converted = convert(vm, self.element, value)?;
                self.store(vm, to + index, &converted)?;
                index += 1;
            }
        }
        Ok(())
    }

    /// Copies `count` elements to `target`, a view of the same element type, as raw bytes, so NaN
    /// payloads are kept. The views may overlap: the target gets what the source held before. The
    /// caller must establish that the source elements are present. A target element that is not is
    /// skipped, as `store` skips it.
    pub(crate) fn copy_elements(
        &self,
        vm: &mut Vm,
        from: usize,
        count: usize,
        target: &View,
        to: usize,
    ) -> VmResult<()> {
        let size = self.element.size();
        let present = target.length(vm)?.unwrap_or(0).saturating_sub(to);
        let count = count.min(present);
        if count == 0 {
            // Then `from` can be past the end of a buffer that was made smaller.
            return Ok(());
        }
        self.charge(vm, count)?;
        let (start, end) = (self.offset + from * size, target.offset + to * size);
        if let (Some(source), Some(block)) = (self.block(vm)?, target.block(vm)?) {
            return Ok(vm
                .heap
                .move_bytes(source, start, block, end, count * size)?);
        }
        let mut raw = Vec::new();
        raw.try_reserve_exact(count)
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        for index in 0..count {
            let at = start + index * size;
            raw.push(crate::typed_array::read_bytes(vm, self.buffer, at, size)?);
        }
        for (index, bytes) in raw.into_iter().enumerate() {
            let at = end + index * size;
            crate::typed_array::write_bytes(vm, target.buffer, at, size, bytes)?;
        }
        Ok(())
    }

    /// Stores `value` in the elements from `start` up to `end` that are in the window.
    pub(crate) fn fill_run(
        &self,
        vm: &mut Vm,
        start: usize,
        end: usize,
        value: &Numeric,
    ) -> VmResult<()> {
        let end = end.min(self.length(vm)?.unwrap_or(0));
        let Some(count) = end.checked_sub(start) else {
            return Ok(());
        };
        self.charge(vm, count)?;
        let Some(block) = self.block(vm)? else {
            for index in start..end {
                self.store(vm, index, value)?;
            }
            return Ok(());
        };
        let size = self.element.size();
        // An element is aligned, so every word of the run holds the same bytes.
        let mut pattern = u64::from_le_bytes(encode(self.element, value));
        for filled in [1, 2, 4] {
            if size <= filled {
                pattern |= pattern << (8 * filled);
            }
        }
        let first = self.offset + start * size;
        Ok(vm.heap.fill_bytes(block, first, count * size, pattern)?)
    }

    /// Turns the first `length` elements around.
    pub(crate) fn reverse_run(&self, vm: &mut Vm, length: usize) -> VmResult<()> {
        self.charge(vm, length)?;
        let present = self.length(vm)?.is_some_and(|present| length <= present);
        let Some(block) = self.block(vm)?.filter(|_| present) else {
            let mut values = Vec::new();
            self.read_run(vm, 0, length, &mut values)?;
            values.reverse();
            return self.store_run(vm, 0, &values);
        };
        let (offset, size) = (self.offset, self.element.size());
        let mask = u64::MAX >> (64 - 8 * size);
        let words = vm.heap.byte_words_mut(block)?;
        for index in 0..length / 2 {
            let (low, high) = (offset + index * size, offset + (length - 1 - index) * size);
            let (first, last) = (raw_at(words, low) & mask, raw_at(words, high) & mask);
            put_at(words, low, size, last);
            put_at(words, high, size, first);
        }
        Ok(())
    }

    /// Puts the first `length` elements in the default order. The result is `false`, with nothing
    /// changed, if they are not in the heap.
    pub(crate) fn sort_run(&self, vm: &mut Vm, length: usize) -> VmResult<bool> {
        let present = self.length(vm)?.is_some_and(|present| length <= present);
        let Some(block) = self.block(vm)?.filter(|_| present) else {
            return Ok(false);
        };
        let rounds = usize::BITS - length.leading_zeros();
        vm.charge_native_work(length as u64 * u64::from(rounds))?;
        let words = vm.heap.byte_words_mut(block)?;
        let offset = self.offset;
        if self.element.is_bigint() {
            // The top bit turned makes the signed order that of the bits.
            let flip = u64::from(self.element == Element::BigInt64) << 63;
            let mut run = reserved(length)?;
            run.extend((0..length).map(|index| raw_at(words, offset + index * 8) ^ flip));
            run.sort_unstable();
            for (index, bits) in run.into_iter().enumerate() {
                put_at(words, offset + index * 8, 8, bits ^ flip);
            }
            return Ok(true);
        }
        let mut run: Vec<f64> = reserved(length)?;
        per_element!(self.element, KIND => {
            let size = KIND.size();
            run.extend((0..length).map(|index| number_at(KIND, words, offset + index * size)));
            run.sort_unstable_by(number_order);
            for (index, &number) in run.iter().enumerate() {
                put_number(KIND, words, offset + index * size, number);
            }
        });
        Ok(true)
    }

    /// The first index in `start..end` with a number equal to `needle`, or the last one if
    /// `backwards`. NaN equals NaN if `nan` is set. The outer `None` means that the elements have
    /// to be asked one by one.
    pub(crate) fn find_run(
        &self,
        vm: &mut Vm,
        needle: f64,
        (start, end): (usize, usize),
        nan: bool,
        backwards: bool,
    ) -> VmResult<Option<Option<usize>>> {
        let present = self.length(vm)?.is_some_and(|present| end <= present);
        let block = self
            .block(vm)?
            .filter(|_| present && !self.element.is_bigint());
        let Some(block) = block else {
            return Ok(None);
        };
        let mut work = Work::new();
        work.add(vm, end.saturating_sub(start))?;
        work.finish(vm)?;
        let words = vm.heap.byte_words(block)?;
        let any_nan = nan && needle.is_nan();
        Ok(Some(per_element!(self.element, KIND => {
            let equal = |index: &usize| {
                let number = number_at(KIND, words, self.offset + index * KIND.size());
                number == needle || any_nan && number.is_nan()
            };
            if backwards {
                (start..end).rev().find(equal)
            } else {
                (start..end).find(equal)
            }
        })))
    }
}

fn reserved<T>(count: usize) -> VmResult<Vec<T>> {
    let mut run = Vec::new();
    run.try_reserve_exact(count)
        .map_err(|_| Exn::OUT_OF_MEMORY)?;
    Ok(run)
}
