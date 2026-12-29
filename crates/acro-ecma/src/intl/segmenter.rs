//! Intl.Segmenter (ECMA-402 section 19) with the default boundaries of Unicode Standard Annex #29.
//!
//! No dictionary is used: each ideograph and each hiragana letter is a word of its own, and a
//! run of letters in a script without spaces, such as Thai, is one word.

use super::segment_data::*;
use super::service::{named_option, read_locale_matcher, resolve_locale};
use super::{
    Op, SEGMENT_ITERATOR, SEGMENTER, SEGMENTS, arg, canonicalize_locale_list, incompatible,
    index_at, set_slot,
};
use crate::builtins::iter_result;
use crate::string::JsStr;
use crate::temporal::{options_object, string_value};
use crate::typed_array_builtins::prototype_from_new_target;
use crate::value::{ObjRef, Value};
use crate::vm::{ErrorKind, Exn, Failure, Vm, VmResult};

const GRANULARITY: [&str; 3] = ["grapheme", "word", "sentence"];

/// The segmentation properties of one code point.
#[derive(Clone, Copy)]
struct Properties(u16);

impl Properties {
    fn of(point: u32) -> Properties {
        let range = STARTS.partition_point(|&start| start <= point) - 1;
        let value = VALUES.get(range).copied().unwrap_or(0);
        // The table has the class of the first syllable, LV, for every Hangul syllable.
        let syllable = (0xAC00..=0xD7A3).contains(&point);
        if syllable && !(point - 0xAC00).is_multiple_of(28) {
            return Properties(value & !15 | G_LVT);
        }
        Properties(value)
    }

    fn grapheme(self) -> u16 {
        self.0 & 15
    }

    fn word(self) -> u16 {
        match self.0 >> 4 & 31 {
            W_COMPLEX => W_ALETTER,
            class => class,
        }
    }

    fn sentence(self) -> u16 {
        self.0 >> 9 & 15
    }

    fn conjunct(self) -> u16 {
        self.0 >> 13 & 3
    }

    fn is_pictographic(self) -> bool {
        self.0 >> 15 != 0
    }
}

/// The work of finding the class of one code point, in the units of `Vm::charge_native_work`. The
/// VM checks its deadline every quarter of a million units, which is a fraction of a millisecond.
const POINT_WORK: u64 = 32;

/// How many code points or units are read between charges.
const CHUNK: u32 = 1024;

/// Reads a text while charging the VM for the work, so that a scan of a long one is cancellable.
struct Scanner<'a> {
    vm: &'a mut Vm,
    text: &'a JsStr,
    uncharged: u32,
}

impl Scanner<'_> {
    /// The code point at `index`, and the index after it.
    fn point(&mut self, index: usize) -> VmResult<Option<(u32, usize)>> {
        self.uncharged += 1;
        if self.uncharged == CHUNK {
            self.settle()?;
        }
        let Some(first) = self.text.unit(index) else {
            return Ok(None);
        };
        if first & 0xFC00 == 0xD800 {
            let second = self.text.unit(index + 1);
            if let Some(second) = second.filter(|unit| unit & 0xFC00 == 0xDC00) {
                let high = u32::from(first & 0x3FF) << 10;
                let point = 0x10000 + high + u32::from(second & 0x3FF);
                return Ok(Some((point, index + 2)));
            }
        }
        Ok(Some((u32::from(first), index + 1)))
    }

    /// The properties of the code point at `index`, and the index after it.
    fn properties(&mut self, index: usize) -> VmResult<Option<(Properties, usize)>> {
        let found = self.point(index)?;
        Ok(found.map(|(point, next)| (Properties::of(point), next)))
    }

    /// Charges for the code points read since the last charge.
    fn settle(&mut self) -> VmResult<()> {
        let points = u64::from(core::mem::take(&mut self.uncharged));
        self.vm.charge_native_work(points * POINT_WORK)
    }

    /// The index after the last line feed in `from..to`, or `from`.
    fn line_start(&mut self, from: usize, to: usize) -> VmResult<usize> {
        let mut end = to;
        while end > from {
            let start = end.saturating_sub(CHUNK as usize).max(from);
            self.vm.charge_native_work((end - start) as u64)?;
            let found = (start..end)
                .rev()
                .find(|&at| self.text.unit(at) == Some(10));
            if let Some(at) = found {
                return Ok(at + 1);
            }
            end = start;
        }
        Ok(from)
    }
}

/// The end of the grapheme cluster that starts at `start`.
fn grapheme_end(scanner: &mut Scanner<'_>, start: usize) -> VmResult<usize> {
    let Some((first, mut index)) = scanner.properties(start)? else {
        return Ok(start);
    };
    let mut before = first.grapheme();
    let mut indicators = usize::from(before == G_REGIONAL_INDICATOR);
    // GB11: after `\p{Extended_Pictographic} Extend*`.
    let mut pictographic = first.is_pictographic();
    let mut joined = false;
    // GB9c: after a consonant, and a linker among the extending characters after it.
    let mut consonant = first.conjunct() == C_CONSONANT;
    let mut linked = false;
    while let Some((current, next)) = scanner.properties(index)? {
        let class = current.grapheme();
        let joins = match (before, class) {
            (G_CR, G_LF) => true,
            (G_CR | G_LF | G_CONTROL, _) | (_, G_CR | G_LF | G_CONTROL) => false,
            (G_L, G_L | G_V | G_LV | G_LVT)
            | (G_LV | G_V, G_V | G_T)
            | (G_LVT | G_T, G_T)
            | (_, G_EXTEND | G_ZWJ | G_SPACINGMARK)
            | (G_PREPEND, _) => true,
            (G_REGIONAL_INDICATOR, G_REGIONAL_INDICATOR) => indicators % 2 == 1,
            _ => joined && current.is_pictographic() || linked && current.conjunct() == C_CONSONANT,
        };
        if !joins {
            break;
        }
        indicators += usize::from(class == G_REGIONAL_INDICATOR);
        joined = pictographic && class == G_ZWJ;
        pictographic = current.is_pictographic() || pictographic && class == G_EXTEND;
        match current.conjunct() {
            C_CONSONANT => (consonant, linked) = (true, false),
            C_LINKER => linked = consonant,
            C_EXTEND => {}
            _ => (consonant, linked) = (false, false),
        }
        before = class;
        index = next;
    }
    Ok(index)
}

/// Whether WB4 passes over a character of this class.
fn is_word_filler(class: u16) -> bool {
    matches!(class, W_EXTEND | W_FORMAT | W_ZWJ)
}

/// The class of the first character from `index` that WB4 does not pass over.
fn word_class_after(scanner: &mut Scanner<'_>, mut index: usize) -> VmResult<u16> {
    while let Some((properties, next)) = scanner.properties(index)? {
        if !is_word_filler(properties.word()) {
            return Ok(properties.word());
        }
        index = next;
    }
    Ok(0)
}

/// The end of the word segment that starts at `start`, and whether it is like a word.
fn word_end(scanner: &mut Scanner<'_>, start: usize) -> VmResult<(usize, bool)> {
    let is_letter = |class: u16| matches!(class, W_ALETTER | W_HEBREW_LETTER);
    let is_line = |class: u16| matches!(class, W_CR | W_LF | W_NEWLINE);
    let is_word = |class: u16| {
        matches!(
            class,
            W_ALETTER | W_HEBREW_LETTER | W_NUMERIC | W_KATAKANA | W_IDEOGRAPH
        )
    };
    let Some((first, mut index)) = scanner.properties(start)? else {
        return Ok((start, false));
    };
    // The class just before, and those of the last two characters that WB4 does not pass over.
    let mut adjacent = first.word();
    let mut before = adjacent;
    let mut earlier = 0;
    let mut indicators = usize::from(before == W_REGIONAL_INDICATOR);
    let mut word = is_word(before);
    while let Some((current, next)) = scanner.properties(index)? {
        let class = current.word();
        if is_line(adjacent) || is_line(class) {
            if (adjacent, class) != (W_CR, W_LF) {
                break;
            }
        } else if is_word_filler(class) {
            adjacent = class;
            index = next;
            continue;
        }
        let ends_word = |class: u16| is_letter(class) || matches!(class, W_NUMERIC | W_KATAKANA);
        let joins = match (before, class) {
            (W_CR, W_LF) => true,
            _ if adjacent == W_ZWJ && current.is_pictographic() => true,
            (W_WSEGSPACE, W_WSEGSPACE) => adjacent == W_WSEGSPACE,
            (W_HEBREW_LETTER, W_SINGLE_QUOTE) => true,
            (W_HEBREW_LETTER, W_DOUBLE_QUOTE) => {
                word_class_after(scanner, next)? == W_HEBREW_LETTER
            }
            (W_DOUBLE_QUOTE, W_HEBREW_LETTER) => earlier == W_HEBREW_LETTER,
            (left, W_MIDLETTER | W_MIDNUMLET | W_SINGLE_QUOTE) if is_letter(left) => {
                is_letter(word_class_after(scanner, next)?)
            }
            (W_MIDLETTER | W_MIDNUMLET | W_SINGLE_QUOTE, right) if is_letter(right) => {
                is_letter(earlier)
            }
            (W_NUMERIC, W_MIDNUM | W_MIDNUMLET | W_SINGLE_QUOTE) => {
                word_class_after(scanner, next)? == W_NUMERIC
            }
            (W_MIDNUM | W_MIDNUMLET | W_SINGLE_QUOTE, W_NUMERIC) => earlier == W_NUMERIC,
            (W_KATAKANA, W_KATAKANA) => true,
            (W_EXTENDNUMLET, W_EXTENDNUMLET) => true,
            (left, W_EXTENDNUMLET) => ends_word(left),
            (W_EXTENDNUMLET, right) => ends_word(right),
            (left, right) if is_letter(left) || left == W_NUMERIC => {
                is_letter(right) || right == W_NUMERIC
            }
            (W_REGIONAL_INDICATOR, W_REGIONAL_INDICATOR) => indicators % 2 == 1,
            _ => false,
        };
        if !joins {
            break;
        }
        word |= is_word(class) || class == W_EXTENDNUMLET;
        indicators += usize::from(class == W_REGIONAL_INDICATOR);
        adjacent = class;
        (earlier, before) = (before, class);
        index = next;
    }
    Ok((index, word))
}

/// The sentence class of the character at `index`, and the index after it.
fn sentence_class(
    scanner: &mut Scanner<'_>,
    index: usize,
    greek: bool,
) -> VmResult<Option<(u16, usize)>> {
    let found = scanner.point(index)?;
    Ok(found.map(|(point, next)| match point {
        0x3B | 0x37E if greek => (S_STERM, next),
        _ => (Properties::of(point).sentence(), next),
    }))
}

/// The end of the sentence that starts at `start`. In Greek a semicolon is a question mark.
fn sentence_end(scanner: &mut Scanner<'_>, start: usize, greek: bool) -> VmResult<usize> {
    /// How far after a terminator the text is: `SATerm Close* Sp*`.
    #[derive(Clone, Copy, PartialEq)]
    enum After {
        Nothing,
        Term,
        Close,
        Space,
    }
    let Some((mut adjacent, mut index)) = sentence_class(scanner, start, greek)? else {
        return Ok(start);
    };
    let mut before = adjacent;
    let mut earlier = 0;
    let mut term = if matches!(before, S_ATERM | S_STERM) {
        before
    } else {
        0
    };
    let mut after = if term == 0 {
        After::Nothing
    } else {
        After::Term
    };
    while let Some((class, next)) = sentence_class(scanner, index, greek)? {
        match (adjacent, class) {
            (S_CR, S_LF) => {}
            (S_CR | S_LF | S_SEP, _) => break,
            (_, S_EXTEND | S_FORMAT) => {
                adjacent = class;
                index = next;
                continue;
            }
            _ => {}
        }
        let is_separator = matches!(class, S_SEP | S_CR | S_LF);
        let joins = after == After::Nothing
            || is_separator
            || matches!(class, S_SCONTINUE | S_ATERM | S_STERM | S_SP)
            || class == S_CLOSE && after != After::Space
            || term == S_ATERM
                && (after == After::Term && class == S_NUMERIC
                    || after == After::Term
                        && matches!(earlier, S_UPPER | S_LOWER)
                        && class == S_UPPER
                    || lower_case_follows(scanner, index, greek)?);
        if !joins {
            break;
        }
        after = match class {
            S_ATERM | S_STERM => {
                term = class;
                After::Term
            }
            S_CLOSE if after != After::Nothing => After::Close,
            S_SP if after != After::Nothing => After::Space,
            _ => After::Nothing,
        };
        adjacent = class;
        (earlier, before) = (before, class);
        index = next;
    }
    Ok(index)
}

/// SB8: whether a lower case letter is the first letter, terminator or separator from `index`.
fn lower_case_follows(scanner: &mut Scanner<'_>, mut index: usize, greek: bool) -> VmResult<bool> {
    while let Some((class, next)) = sentence_class(scanner, index, greek)? {
        match class {
            S_LOWER => return Ok(true),
            S_OLETTER | S_UPPER | S_SEP | S_CR | S_LF | S_STERM | S_ATERM => return Ok(false),
            _ => index = next,
        }
    }
    Ok(false)
}

/// The end of the segment that starts at `start`, and whether it is like a word.
fn segment_end(
    scanner: &mut Scanner<'_>,
    start: usize,
    granularity: usize,
    greek: bool,
) -> VmResult<(usize, bool)> {
    match granularity {
        0 => Ok((grapheme_end(scanner, start)?, false)),
        1 => word_end(scanner, start),
        _ => Ok((sentence_end(scanner, start, greek)?, false)),
    }
}

/// How many code units of a text one remembered boundary stands for.
const MARK_SPAN: usize = 256;

/// The last remembered boundary in `known..=index`, or `known`. `marks` holds four bytes for each
/// `MARK_SPAN` code units: a boundary in them plus one, or zero.
fn marked_start(vm: &mut Vm, marks: ObjRef, index: usize, known: usize) -> VmResult<usize> {
    let mut span = index / MARK_SPAN + 1;
    let first = known / MARK_SPAN;
    while span > first {
        span -= 1;
        vm.charge_native_work(1)?;
        let raw = vm.heap.read_bytes(marks, span * 4, 4)?;
        let boundary = u64::from_le_bytes(raw) as usize;
        if boundary > known && boundary <= index + 1 {
            return Ok(boundary - 1);
        }
    }
    Ok(known)
}

/// The segment that contains the code unit `index`: its start, its end and whether it is like a
/// word. `known` is the start of some segment. The boundaries on the way are remembered in
/// `marks`, so that going backward through a text does not read each line again from its start.
fn segment_with(
    scanner: &mut Scanner<'_>,
    index: usize,
    known: usize,
    marks: Option<ObjRef>,
    granularity: usize,
    greek: bool,
) -> VmResult<(usize, usize, bool)> {
    let mut known = if known <= index { known } else { 0 };
    if let Some(marks) = marks {
        known = marked_start(scanner.vm, marks, index, known)?;
    }
    // Every granularity has a boundary after a line feed, so the search can start there.
    let mut start = scanner.line_start(known, index)?;
    let mut marked = usize::MAX;
    loop {
        if let Some(marks) = marks.filter(|_| start / MARK_SPAN != marked) {
            marked = start / MARK_SPAN;
            let raw = (start as u64 + 1).to_le_bytes();
            scanner.vm.heap.write_bytes(marks, marked * 4, 4, raw)?;
        }
        let (end, word) = segment_end(scanner, start, granularity, greek)?;
        if end > index || end <= start {
            return Ok((start, end, word));
        }
        start = end;
    }
}

/// Runs `scan` on the string in a slot and charges for the rest of its work. The text is not
/// copied, since a segment is found many times for one text: it leaves the heap meanwhile, during
/// which no script runs and nothing else reads it.
fn scan<T>(
    vm: &mut Vm,
    string: Value,
    scan: impl FnOnce(&mut Scanner<'_>) -> VmResult<T>,
) -> VmResult<T> {
    let string = string
        .as_string()
        .ok_or(Exn(&Failure::Internal("segmented text")))?;
    let text = vm.heap.take_flat(string)?;
    let mut scanner = Scanner {
        vm: &mut *vm,
        text: &text,
        uncharged: 0,
    };
    let result = scan(&mut scanner).and_then(|found| {
        scanner.settle()?;
        Ok(found)
    });
    vm.heap.restore_flat(string, text);
    result
}

fn construct(vm: &mut Vm, args: &[Value]) -> VmResult<Value> {
    let fallback = vm.realm.intl_protos[usize::from(SEGMENTER)];
    let proto = prototype_from_new_target(vm, fallback)?;
    let requested = canonicalize_locale_list(vm, arg(args, 0))?;
    let options = options_object(vm, arg(args, 1))?;
    read_locale_matcher(vm, options)?;
    let resolved = resolve_locale(&requested, &[], |_, _, _| false)?;
    let granularity = named_option(vm, options, "granularity", &GRANULARITY, 0)?;
    let greek = resolved.locale.language() == "el";
    let slots = [
        string_value(vm, &resolved.tag)?,
        Value::number(granularity as f64),
        Value::bool(greek),
    ];
    super::alloc(vm, SEGMENTER, proto, &slots)
}

/// The string in a slot, not copied: a segment is found many times for one text.
fn flat(vm: &mut Vm, string: Value) -> VmResult<&JsStr> {
    let string = string
        .as_string()
        .ok_or(Exn(&Failure::Internal("segmented text")))?;
    Ok(vm.heap.flat(string)?)
}

/// The text of the segment from `start` to `end`.
fn segment_text(vm: &mut Vm, string: Value, start: usize, end: usize) -> VmResult<Value> {
    let text = flat(vm, string)?;
    let units: Vec<u16> = (start..end).filter_map(|index| text.unit(index)).collect();
    vm.charge_native_work(units.len() as u64)?;
    vm.alloc_string_value(JsStr::from_units(&units))
}

/// CreateSegmentDataObject, for the segment with the text `segment` that starts at `start`.
fn segment_data(
    vm: &mut Vm,
    string: Value,
    granularity: usize,
    segment: Value,
    start: usize,
    word: bool,
) -> VmResult<Value> {
    let mut entries = vec![
        ("segment", segment),
        ("index", Value::number(start as f64)),
        ("input", string),
    ];
    if granularity == 1 {
        entries.push(("isWordLike", Value::bool(word)));
    }
    super::data_object(vm, &entries)
}

fn wrong_receiver(vm: &mut Vm, method: &str) -> Exn {
    let message = format!("{method} called on incompatible receiver");
    vm.throw_error(ErrorKind::Type, &message)
}

/// Runs the Segmenter function `op`. A Segments object has the slots string, granularity, whether
/// the locale is Greek, and the start of the segment found last, from where the next search goes
/// on. Then come the rest of that segment: its end, whether it is like a word, and its text, which
/// is undefined before the first search. The last slot has the boundaries that `segment_with`
/// remembers, from the first search that goes backward. An iterator has only the first four, with its position in
/// place of the start.
pub(super) fn dispatch(vm: &mut Vm, op: Op, this: Value, args: &[Value]) -> VmResult<Value> {
    match op {
        Op::SegmenterCtor => construct(vm, args),
        Op::SegmenterSegment => {
            let Some(slots) = super::slots(vm, this, SEGMENTER)? else {
                return Err(incompatible(vm, SEGMENTER, "segment"));
            };
            let string = vm.coerce_string_value(arg(args, 0))?;
            let proto = vm.realm.intl_protos[usize::from(SEGMENTS)];
            let zero = Value::number(0.0);
            let undefined = Value::UNDEFINED;
            let slots = [
                string, slots[1], slots[2], zero, zero, undefined, undefined, undefined,
            ];
            super::alloc(vm, SEGMENTS, proto, &slots)
        }
        Op::SegmenterResolvedOptions => {
            let Some(slots) = super::slots(vm, this, SEGMENTER)? else {
                return Err(incompatible(vm, SEGMENTER, "resolvedOptions"));
            };
            let granularity = GRANULARITY[index_at(&slots, 1).min(2)];
            let entries = [
                ("locale", slots[0]),
                ("granularity", string_value(vm, granularity)?),
            ];
            super::data_object(vm, &entries)
        }
        Op::SegmentsContaining => {
            let Some(slots) = super::slots(vm, this, SEGMENTS)? else {
                return Err(wrong_receiver(vm, "containing"));
            };
            let index = vm.coerce_number(arg(args, 0))?;
            let index = if index.is_nan() { 0.0 } else { index.trunc() };
            let text = flat(vm, slots[0])?;
            if index < 0.0 || index >= text.len() as f64 {
                return Ok(Value::UNDEFINED);
            }
            let granularity = index_at(&slots, 1);
            let greek = slots[2] == Value::bool(true);
            let index = index as usize;
            let known = index_at(&slots, 3);
            // Another index in the segment found last needs no search.
            if !slots[6].is_undefined() && (known..index_at(&slots, 4)).contains(&index) {
                let word = slots[5] == Value::bool(true);
                return segment_data(vm, slots[0], granularity, slots[6], known, word);
            }
            let marks = match slots[7].as_object() {
                None if index < known => {
                    let spans = flat(vm, slots[0])?.len() / MARK_SPAN + 1;
                    vm.charge_native_work(spans as u64)?;
                    let marks = vm.heap.alloc_bytes(spans as u32 * 4)?;
                    set_slot(vm, this, 7, Value::object(marks))?;
                    Some(marks)
                }
                marks => marks,
            };
            let (start, end, word) = scan(vm, slots[0], |scanner| {
                segment_with(scanner, index, known, marks, granularity, greek)
            })?;
            let segment = segment_text(vm, slots[0], start, end)?;
            for (slot, value) in [
                (3, Value::number(start as f64)),
                (4, Value::number(end as f64)),
                (5, Value::bool(word)),
                (6, segment),
            ] {
                set_slot(vm, this, slot, value)?;
            }
            segment_data(vm, slots[0], granularity, segment, start, word)
        }
        Op::SegmentsIterator => {
            let Some(mut slots) = super::slots(vm, this, SEGMENTS)? else {
                return Err(wrong_receiver(vm, "[Symbol.iterator]"));
            };
            slots.truncate(4);
            slots[3] = Value::number(0.0);
            let proto = vm.realm.intl_protos[usize::from(SEGMENT_ITERATOR)];
            super::alloc(vm, SEGMENT_ITERATOR, proto, &slots)
        }
        _ => {
            let Some(slots) = super::slots(vm, this, SEGMENT_ITERATOR)? else {
                return Err(wrong_receiver(vm, "next"));
            };
            let text = flat(vm, slots[0])?;
            let start = index_at(&slots, 3);
            let granularity = index_at(&slots, 1);
            let greek = slots[2] == Value::bool(true);
            if start >= text.len() {
                return iter_result(vm, Value::UNDEFINED, true);
            }
            let (end, word) = scan(vm, slots[0], |scanner| {
                segment_end(scanner, start, granularity, greek)
            })?;
            set_slot(vm, this, 3, Value::number(end as f64))?;
            let segment = segment_text(vm, slots[0], start, end)?;
            let data = segment_data(vm, slots[0], granularity, segment, start, word)?;
            iter_result(vm, data, false)
        }
    }
}
