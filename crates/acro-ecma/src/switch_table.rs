//! The jump tables of `switch` statements.
//!
//! Tests that are whole numbers or strings have no side effects, so a run of them can be answered
//! by one look-up in place of a comparison for each.

use std::rc::Rc;

use crate::bytecode::Code;
use crate::value::Value;
use crate::vm::{Exn, Failure, Vm, VmResult};

/// Runs with fewer constant tests than this are compared one after the other.
pub(crate) const LEAST_CASES: usize = 4;

/// A test that a table can hold.
#[derive(Clone)]
pub(crate) enum CaseKey {
    Number(i32),
    /// The units, and the index of the constant with them.
    Text(Rc<[u16]>, u32),
}

#[derive(Clone, Debug)]
pub struct SwitchTable {
    /// The targets of the numbers from `first` on, 0 for those without a case. No target is 0,
    /// where the code starts.
    first: i32,
    dense: Box<[u32]>,
    /// Numbers that are too far apart for that, in ascending order, with their targets.
    sparse: Box<[(i32, u32)]>,
    /// The strings, ordered by digest and then by units.
    texts: Box<[TextCase]>,
    /// The length of the longest string.
    longest: usize,
}

#[derive(Clone, Copy, Debug)]
struct TextCase {
    digest: u64,
    constant: u32,
    target: u32,
}

/// The length of a string with its first and last unit, which tell most strings apart.
fn digest(length: usize, first: u16, last: u16) -> u64 {
    (length as u64) << 32 | u64::from(first) << 16 | u64::from(last)
}

impl SwitchTable {
    /// The table of `cases`, each with its target. The first one of equal keys counts.
    pub(crate) fn new(cases: Vec<(CaseKey, u32)>) -> Self {
        let mut numbers = Vec::new();
        let mut texts = Vec::new();
        for (key, target) in cases {
            match key {
                CaseKey::Number(number) => numbers.push((number, target)),
                CaseKey::Text(units, constant) => {
                    let end = |unit: Option<&u16>| unit.copied().unwrap_or(0);
                    let digest = digest(units.len(), end(units.first()), end(units.last()));
                    texts.push((digest, units, constant, target));
                }
            }
        }
        // These sorts keep the order of equal keys.
        numbers.sort_by_key(|&(number, _)| number);
        numbers.dedup_by_key(|&mut (number, _)| number);
        texts.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        texts.dedup_by(|a, b| a.1 == b.1);
        let first = numbers.first().map_or(0, |&(number, _)| number);
        let last = numbers.last().map_or(0, |&(number, _)| number);
        let span = (i64::from(last) - i64::from(first)) as usize + 1;
        let mut dense = Vec::new();
        if !numbers.is_empty() && span <= numbers.len() * 4 {
            dense.resize(span, 0);
            for (number, target) in numbers.drain(..) {
                dense[(i64::from(number) - i64::from(first)) as usize] = target;
            }
        }
        Self {
            first,
            dense: dense.into(),
            sparse: numbers.into(),
            longest: texts.last().map_or(0, |(_, units, ..)| units.len()),
            texts: texts
                .into_iter()
                .map(|(digest, _, constant, target)| TextCase {
                    digest,
                    constant,
                    target,
                })
                .collect(),
        }
    }

    /// The bytes that the table takes.
    pub(crate) fn bytes(&self) -> usize {
        core::mem::size_of::<Self>()
            + core::mem::size_of_val(&*self.dense)
            + core::mem::size_of_val(&*self.sparse)
            + core::mem::size_of_val(&*self.texts)
    }

    fn number_target(&self, number: f64) -> Option<u32> {
        let whole = number as i32;
        if f64::from(whole) != number {
            return None;
        }
        let place = i64::from(whole) - i64::from(self.first);
        let dense = usize::try_from(place)
            .ok()
            .and_then(|at| self.dense.get(at));
        if let Some(&target) = dense {
            return (target != 0).then_some(target);
        }
        let found = self.sparse.binary_search_by_key(&whole, |&(key, _)| key);
        found.ok().map(|at| self.sparse[at].1)
    }
}

impl Vm {
    /// Where the `switch` table `index` of `code` sends `value`, if a case is strictly equal to it.
    pub(crate) fn switch_target(
        &mut self,
        code: &Code,
        index: u32,
        value: Value,
    ) -> VmResult<Option<u32>> {
        let table = code
            .extra
            .as_ref()
            .and_then(|extra| extra.switches.get(index as usize))
            .ok_or(Exn(&Failure::Internal("bad switch table")))?;
        if let Some(number) = value.as_number() {
            return Ok(table.number_target(number));
        }
        let Some(text) = value.as_string() else {
            return Ok(None);
        };
        let length = self.heap.string_len(text)?;
        if length > table.longest || table.texts.is_empty() {
            return Ok(None);
        }
        self.charge_text(length)?;
        self.heap.flatten(text)?;
        let text = self.heap.string(text)?;
        let last = text.unit(length.wrapping_sub(1));
        let key = digest(length, text.unit(0).unwrap_or(0), last.unwrap_or(0));
        let (mut low, mut high) = (0, table.texts.len());
        while low < high {
            let middle = (low + high) / 2;
            let case = table.texts[middle];
            let mut order = case.digest.cmp(&key);
            if order.is_eq() {
                let other = code
                    .constants
                    .get(case.constant as usize)
                    .and_then(|constant| constant.get().as_string())
                    .ok_or(Exn(&Failure::Internal("bad switch constant")))?;
                order = self.heap.string(other)?.cmp_units(text);
            }
            match order {
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
                core::cmp::Ordering::Equal => return Ok(Some(case.target)),
            }
        }
        Ok(None)
    }
}
