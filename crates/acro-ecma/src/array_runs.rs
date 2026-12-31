//! Work on many elements of an array at once.
//!
//! An own element that is present is a plain data property, whatever the prototypes are, so
//! reading a run of them cannot run script. A run ends at a hole, which the callers look up like
//! any other property before they go on with the next run.

use crate::heap::Kind;
use crate::value::{ObjRef, Value};
use crate::vm::{Exn, Failure, Vm, VmResult};

impl Vm {
    /// The present elements of an Array from `start` up to `end` or the first hole. There are
    /// none if `source` is not an Array.
    pub(crate) fn element_run(&self, source: Value, start: u64, end: u64) -> VmResult<&[Value]> {
        let run = self.dense_elements(source, u32::try_from(start).unwrap_or(u32::MAX))?;
        let most = usize::try_from(end.saturating_sub(start)).unwrap_or(usize::MAX);
        let run = &run[..run.len().min(most)];
        let length = run.iter().position(|value| value.is_hole());
        Ok(&run[..length.unwrap_or(run.len())])
    }

    /// Appends the run of `source` from `start` to `target`, an array that the running built-in
    /// made and that has all of its elements from 0 on. Gives the length of the run.
    pub(crate) fn append_run(
        &mut self,
        target: ObjRef,
        source: Value,
        start: u64,
        end: u64,
    ) -> VmResult<u64> {
        let count = self.element_run(source, start, end)?.len() as u64;
        if count != 0 {
            let source = source
                .as_object()
                .ok_or(Exn(&Failure::Internal("run of an array")))?;
            self.charge_native_work(count)?;
            self.heap
                .append_elements(target, source, start as u32, count as u32)?;
        }
        Ok(count)
    }

    /// Appends the run of `source` from `start` to `values`. Gives the length of the run.
    pub(crate) fn read_run(
        &mut self,
        source: Value,
        start: u64,
        end: u64,
        values: &mut Vec<Value>,
    ) -> VmResult<u64> {
        let run = self.element_run(source, start, end)?;
        values
            .try_reserve(run.len())
            .map_err(|_| Exn::OUT_OF_MEMORY)?;
        values.extend_from_slice(run);
        let count = run.len() as u64;
        self.charge_native_work(count)?;
        Ok(count)
    }

    /// Looks for `needle` in the run of `source` from `start`. Gives the place of the first value
    /// that is strictly equal to it, or else where the run ends. NaN equals NaN if `nan` is set.
    pub(crate) fn search_run(
        &mut self,
        source: Value,
        needle: Value,
        start: u64,
        end: u64,
        nan: bool,
    ) -> VmResult<(u64, bool)> {
        let count = self.element_run(source, start, end)?.len();
        self.charge_native_work(count as u64)?;
        let mut from = 0;
        while from < count {
            // No script runs, so the run stays.
            let run = &self.dense_elements(source, start as u32)?[from..count];
            let Some(at) = run
                .iter()
                .position(|&value| self.may_equal(value, needle, nan))
            else {
                break;
            };
            let value = run[at];
            from += at;
            if nan && needle.as_number().is_some_and(f64::is_nan)
                || self.strict_equals(value, needle)?
            {
                return Ok((start + from as u64, true));
            }
            from += 1;
        }
        Ok((start + count as u64, false))
    }

    /// The same from the element before `end` towards the first one. Without a match it gives the
    /// place after the hole at which the run ends.
    pub(crate) fn search_run_back(
        &mut self,
        source: Value,
        needle: Value,
        end: u64,
    ) -> VmResult<(u64, bool)> {
        let elements = self.dense_elements(source, 0)?;
        let mut end = usize::try_from(end).unwrap_or(usize::MAX);
        if end > elements.len() {
            return Ok((end as u64, false));
        }
        let hole = elements[..end].iter().rposition(|value| value.is_hole());
        let first = hole.map_or(0, |hole| hole + 1);
        self.charge_native_work((end - first) as u64)?;
        while end > first {
            let run = &self.dense_elements(source, 0)?[first..end];
            let Some(at) = run
                .iter()
                .rposition(|&value| self.may_equal(value, needle, false))
            else {
                break;
            };
            let value = run[at];
            end = first + at;
            if self.strict_equals(value, needle)? {
                return Ok((end as u64, true));
            }
        }
        Ok((first as u64, false))
    }

    /// The elements of an Array from `start` with its holes, and none of anything else.
    fn dense_elements(&self, source: Value, start: u32) -> VmResult<&[Value]> {
        let Some(object) = source.as_object() else {
            return Ok(&[]);
        };
        let record = self.heap.object(object)?;
        if record.kind != Kind::Array {
            return Ok(&[]);
        }
        Ok(self.heap.elements_from(record, start)?)
    }

    /// Whether the values can be equal, without a look at the text of a string or at the digits
    /// of a large BigInt. For all others the answer is exact.
    #[inline]
    fn may_equal(&self, value: Value, needle: Value, nan: bool) -> bool {
        if let Some(number) = needle.as_number() {
            return value
                .as_number()
                .is_some_and(|other| other == number || nan && other.is_nan() && number.is_nan());
        }
        if let Some(text) = needle.as_string() {
            return value.as_string().is_some_and(|other| {
                self.heap.string_len(other).ok() == self.heap.string_len(text).ok()
            });
        }
        value == needle || value.is_bigint() && needle.is_bigint()
    }

    /// The array of an operation that moves elements of `receiver` in place, all of which are
    /// before `end`: an ordinary Array, for which nothing can see how they move.
    pub(crate) fn movable_elements(&self, receiver: Value, end: u64) -> VmResult<Option<ObjRef>> {
        Ok(self
            .default_array(receiver, true)?
            .filter(|&(_, elements)| end <= u64::from(elements))
            .map(|(array, _)| array))
    }

    /// Turns the elements of an ordinary Array around. The result is `false`, with nothing
    /// changed, if `receiver` is not one or has elements elsewhere.
    pub(crate) fn try_reverse_elements(&mut self, receiver: Value, length: u64) -> VmResult<bool> {
        let Some(array) = self.movable_elements(receiver, length)? else {
            return Ok(false);
        };
        self.charge_native_work(length)?;
        self.heap.elements_mut(array)?.reverse();
        Ok(true)
    }

    /// Copies `count` elements of an ordinary Array from one place in it to another. The result
    /// is `false`, with nothing changed, if `receiver` is not one or has some of them elsewhere.
    pub(crate) fn try_copy_elements(
        &mut self,
        receiver: Value,
        from: usize,
        to: usize,
        count: usize,
    ) -> VmResult<bool> {
        let end = from.max(to).saturating_add(count);
        let Some(array) = self.movable_elements(receiver, end as u64)? else {
            return Ok(false);
        };
        self.charge_native_work(count as u64)?;
        self.heap
            .elements_mut(array)?
            .copy_within(from..from + count, to);
        Ok(true)
    }
}
