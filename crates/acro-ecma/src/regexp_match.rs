//! The compiled form of a pattern, and the backtracking matcher that runs it.
//!
//! A pattern becomes a list of operations. The matcher keeps what it may have to return to on a
//! stack of its own, so that neither a long input nor a deep pattern uses native stack, and it
//! reads one-byte strings where they are. Before the matcher takes a branch it looks at the next
//! character: the characters that each side can start with are worked out when a pattern is
//! compiled, and a branch that cannot match, or a shorter length of a repeat that cannot, is not
//! put on the stack.

use crate::regexp::{
    CharSet, ClassV, Flags, Node, SetItem, case_variants, is_line_terminator, is_word_char,
    item_matches, same_char,
};
use crate::string::JsStr;
use std::collections::HashMap;

/// A capture register that holds no position.
const UNSET: u32 = u32::MAX;
/// An index that refers to nothing.
const NONE: u32 = u32::MAX;
/// The code units that a scan or a comparison looks at in the time of one step.
const UNITS_PER_STEP: u64 = 64;

/// Check VM cancellation in batches, without a callback on every backtracking step.
const WORK_CHECK_INTERVAL: u64 = 4096;
/// The most entries of the backtracking stack, 24 MiB. A match that needs more fails.
const MAX_ENTRIES: usize = 2 * 1024 * 1024;
/// The entries that a stack keeps for the next match.
const KEPT_ENTRIES: usize = 1024;
/// How many operations are looked at for the characters that a branch can start with.
const LOOKAHEAD_OPS: usize = 48;

/// The match needs more work than the caller allows, or more memory than a RegExp may use, so
/// nobody can say whether the pattern matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooComplex;

/// One character of the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Single {
    Char(u32),
    /// Either of two code units, such as both cases of a letter.
    Either(u16, u16),
    /// Any character, and any but a line terminator.
    Any,
    NotLine,
    Set(u32),
}

#[derive(Clone, Copy, Debug)]
enum Op {
    /// One code unit.
    Unit(u16),
    /// The code units `start..start + len` of `Program::text`.
    Text {
        start: u32,
        len: u32,
    },
    One(Single),
    /// The character before the position, in a lookbehind.
    OneBack(Single),
    Run(u32),
    /// Tries `first`, then `second`, if the next character fits `tests`.
    Split {
        first: u32,
        second: u32,
        tests: u32,
    },
    Jump(u32),
    /// Stores the position in a register.
    Save(u32),
    /// Empties the capture registers `from..to`.
    Clear {
        from: u32,
        to: u32,
    },
    /// Fails if nothing was matched since the position in the register.
    Advanced(u32),
    /// Sets the counter of a loop to zero.
    LoopStart(u32),
    Loop(u32),
    /// The end of a turn of a loop.
    LoopNext(u32),
    /// A lookaround, up to its `LookEnd`; the pattern goes on at `after`.
    Look {
        register: u32,
        after: u32,
        negated: bool,
    },
    LookEnd {
        register: u32,
        negated: bool,
    },
    /// The text of the first of the groups `Program::groups[start..start + len]` that matched.
    BackRef {
        start: u32,
        len: u16,
        ignore_case: bool,
        backward: bool,
    },
    /// A `v` class that has strings.
    Class {
        index: u32,
        backward: bool,
    },
    LineStart,
    LineEnd,
    /// The same with the `m` flag.
    AnyLineStart,
    AnyLineEnd,
    BufferEndLine,
    WordBoundary {
        negated: bool,
        folds: bool,
    },
    Match,
}

const _: () = assert!(core::mem::size_of::<Op>() <= 16);

/// A repeat of one character.
#[derive(Clone, Copy, Debug)]
struct Run {
    single: Single,
    min: u32,
    max: u32,
    greedy: bool,
    backward: bool,
    /// The operation after this one, and what it can start with, if that is known.
    next: u32,
    follow: u32,
    /// Whether what follows cannot start with a character of the run, so that only the longest
    /// run can match.
    exact: bool,
}

/// A repeat with a counter.
#[derive(Clone, Copy, Debug)]
struct Loop {
    /// The register of the counter; the one after it holds the position where a turn began.
    register: u32,
    min: u32,
    max: u32,
    greedy: bool,
    /// Where a turn starts, and where the pattern goes on. The `Loop` operation is at `head`.
    body: u32,
    exit: u32,
    head: u32,
}

/// A set of characters. Those below 256 are looked up in `bits`.
#[derive(Debug)]
struct CharClass {
    bits: [u64; 4],
    chars: CharSet,
    /// Whether `chars` is ranges in order that do not touch.
    sorted: bool,
    negated: bool,
    rules: Rules,
}

/// How the characters of a set are compared.
#[derive(Clone, Copy, Debug)]
struct Rules {
    ignore_case: bool,
    unicode: bool,
    unicode_sets: bool,
}

/// What an operation can start with: characters below 256, any other character, or nothing at the
/// end of the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct First {
    bits: [u64; 4],
    other: bool,
    end: bool,
}

impl First {
    const NOTHING: Self = Self {
        bits: [0; 4],
        other: false,
        end: false,
    };
    const ALL: Self = Self {
        bits: [u64::MAX; 4],
        other: true,
        end: true,
    };

    fn add(&mut self, more: &Self) {
        for (word, more) in self.bits.iter_mut().zip(more.bits) {
            *word |= more;
        }
        self.other |= more.other;
        self.end |= more.end;
    }

    #[inline]
    fn has(&self, value: u32) -> bool {
        if value < 256 {
            bit(&self.bits, value)
        } else {
            self.other
        }
    }

    /// Whether it can start with the unit at `pos`. The first half of a surrogate pair counts as
    /// the character that the pair is.
    #[inline]
    fn allows<U: Unit>(&self, input: &[U], pos: usize) -> bool {
        match input.get(pos) {
            Some(&unit) => self.has(unit.into()),
            None => self.end,
        }
    }

    fn overlaps(&self, other: &Self) -> bool {
        (self.other && other.other) || self.bits.iter().zip(other.bits).any(|(a, b)| a & b != 0)
    }
}

#[inline]
fn bit(bits: &[u64; 4], value: u32) -> bool {
    bits[(value >> 6) as usize & 3] >> (value & 63) & 1 != 0
}

fn set_bits(bits: &mut [u64; 4], from: u32, to: u32) {
    for value in from..=to.min(255) {
        bits[(value >> 6) as usize] |= 1 << (value & 63);
    }
}

impl Rules {
    /// Whether one of `items` matches `value`. When case is ignored, an item matches a value with
    /// the same canonical form as one of its characters.
    fn items_match(self, items: &[SetItem], value: u32) -> bool {
        if !self.ignore_case {
            return items.iter().any(|item| item_matches(*item, value, false));
        }
        let variants = case_variants(value, self.unicode);
        let matches = |item: SetItem| {
            item_matches(item, value, self.unicode)
                || variants
                    .iter()
                    .any(|&(_, variant)| item_matches(item, variant, self.unicode))
        };
        items.iter().any(|item| match item.complement() {
            // With the `v` flag a complement is that of the folded characters.
            Some(positive) if self.unicode_sets => !matches(positive),
            _ => matches(*item),
        })
    }

    fn set_matches(self, set: &CharSet, value: u32) -> bool {
        match set {
            CharSet::Items(items) => self.items_match(items, value),
            CharSet::Union(parts) => parts.iter().any(|part| self.set_matches(part, value)),
            CharSet::Intersection(parts) => parts.iter().all(|part| self.set_matches(part, value)),
            CharSet::Difference(left, right) => {
                self.set_matches(left, value) && !self.set_matches(right, value)
            }
        }
    }
}

/// Puts the ranges of a set in order and joins those that touch. The result is false, and the set
/// as it was, if it has anything else.
fn sort_ranges(set: &mut CharSet) -> bool {
    let CharSet::Items(items) = set else {
        return false;
    };
    let low = |item: &SetItem| match *item {
        SetItem::Range(low, _) => Some(low),
        _ => None,
    };
    if !items.iter().all(|item| low(item).is_some()) {
        return false;
    }
    items.sort_unstable_by_key(low);
    items.dedup_by(|next, last| match (next, last) {
        (SetItem::Range(low, high), SetItem::Range(_, end)) if *low <= end.saturating_add(1) => {
            *end = (*end).max(*high);
            true
        }
        _ => false,
    });
    true
}

impl CharClass {
    fn new(mut chars: CharSet, negated: bool, rules: Rules) -> Self {
        let mut bits = [0; 4];
        match &chars {
            CharSet::Items(items) if !rules.ignore_case => {
                for item in items {
                    match *item {
                        SetItem::Range(low, high) => set_bits(&mut bits, low, high),
                        item => {
                            for value in 0..256 {
                                if item_matches(item, value, false) {
                                    set_bits(&mut bits, value, value);
                                }
                            }
                        }
                    }
                }
            }
            chars => {
                for value in 0..256 {
                    if rules.set_matches(chars, value) {
                        set_bits(&mut bits, value, value);
                    }
                }
            }
        }
        if negated {
            bits = bits.map(|word| !word);
        }
        Self {
            bits,
            sorted: !rules.ignore_case && sort_ranges(&mut chars),
            chars,
            negated,
            rules,
        }
    }

    #[inline]
    fn has(&self, value: u32) -> bool {
        if value < 256 {
            bit(&self.bits, value)
        } else {
            let has = match &self.chars {
                CharSet::Items(items) if self.sorted => {
                    let above = items.partition_point(
                        |item| matches!(*item, SetItem::Range(low, _) if low <= value),
                    );
                    let last = above.checked_sub(1).and_then(|last| items.get(last));
                    matches!(last, Some(&SetItem::Range(_, high)) if value <= high)
                }
                chars => self.rules.set_matches(chars, value),
            };
            has != self.negated
        }
    }
}

/// A code unit of the input.
trait Unit: Copy + Into<u32> {
    /// Whether two units can be one character.
    const PAIRS: bool;
}

impl Unit for u8 {
    const PAIRS: bool = false;
}

impl Unit for u16 {
    const PAIRS: bool = true;
}

/// A compiled pattern.
#[derive(Debug)]
pub(crate) struct Program {
    ops: Vec<Op>,
    text: Vec<u16>,
    classes: Vec<CharClass>,
    strings: Vec<(ClassV, Rules)>,
    runs: Vec<Run>,
    loops: Vec<Loop>,
    groups: Vec<u32>,
    /// What the sides of a `Split` can start with.
    tests: Vec<[First; 2]>,
    follows: Vec<First>,
    /// What a match can start with, if that is not everything.
    start: Option<First>,
    /// Whether a match can only start at the start of the input.
    anchored: bool,
    /// The run of any length that the pattern begins with, if nothing in it refers to a group. When
    /// no match starts where such a run does, none starts further on in the run: each position where
    /// the run could end then, and what follows it, has been tried.
    leading: Option<u32>,
    unicode: bool,
    captures: usize,
    registers: usize,
    /// How many times longer than usual a step can take. It is above one when a class has very many
    /// parts, or a name very many groups.
    weight: u64,
}

/// Buffers that matches use one after the other.
#[derive(Debug, Default)]
pub struct Scratch {
    registers: Vec<u32>,
    stack: Vec<Entry>,
}

impl Scratch {
    /// The match of the whole of an input.
    pub(crate) fn whole(&mut self, length: usize) -> Captures {
        let mut registers = core::mem::take(&mut self.registers);
        registers.clear();
        registers.extend([0, length as u32]);
        Captures(registers)
    }

    /// Takes the buffer of a result back.
    pub fn recycle(&mut self, captures: Captures) {
        self.registers = captures.0;
    }
}

/// A match, as the registers that hold it.
#[derive(Debug, PartialEq, Eq)]
pub struct Captures(Vec<u32>);

impl Captures {
    #[must_use]
    pub fn ranges(&self) -> Ranges<'_> {
        Ranges(&self.0)
    }
}

/// The start and the end of a whole match, then those of each group, in code units.
#[derive(Clone, Copy, Debug)]
pub struct Ranges<'a>(pub(crate) &'a [u32]);

impl<'a> Ranges<'a> {
    /// The range of a group, or of the whole match for 0; `None` for a group that did not match.
    #[must_use]
    pub fn get(self, group: usize) -> Option<(usize, usize)> {
        match self.0.get(group * 2..group * 2 + 2) {
            Some(&[start, end]) if start != UNSET && end != UNSET => {
                Some((start as usize, end as usize))
            }
            _ => None,
        }
    }

    /// How many there are, with the whole match.
    #[must_use]
    pub fn count(self) -> usize {
        self.0.len() / 2
    }

    pub fn iter(self) -> impl Iterator<Item = Option<(usize, usize)>> + 'a {
        (0..self.count()).map(move |group| self.get(group))
    }
}

struct Compiler {
    program: Program,
    flags: Flags,
    backward: bool,
    /// Where the groups of a name start in the program, by the first of them.
    group_lists: HashMap<usize, u32>,
}

/// Turns the parsed pattern into operations. It nests as deep as the parser does.
pub(crate) fn assemble(root: Node, group_count: usize, flags: Flags) -> Program {
    let captures = (group_count + 1) * 2;
    let mut compiler = Compiler {
        program: Program {
            ops: Vec::new(),
            text: Vec::new(),
            classes: Vec::new(),
            strings: Vec::new(),
            runs: Vec::new(),
            loops: Vec::new(),
            groups: Vec::new(),
            tests: Vec::new(),
            follows: Vec::new(),
            start: None,
            anchored: false,
            leading: None,
            unicode: flags.full_unicode(),
            captures,
            registers: captures,
            weight: 1,
        },
        flags,
        backward: false,
        group_lists: HashMap::new(),
    };
    compiler.node(root);
    compiler.program.ops.push(Op::Match);
    compiler.program.look_ahead();
    compiler.program.weigh();
    compiler.program.shrink();
    compiler.program
}

/// Whether every match of `node` takes at least one character.
fn takes_input(node: &Node) -> bool {
    match node {
        Node::Char(_) | Node::Set(_) | Node::Any => true,
        Node::Class(class) => !class.strings.iter().any(Vec::is_empty),
        Node::Group { body, .. } | Node::Modified { body, .. } => takes_input(body),
        Node::Repeat { body, min, .. } => *min > 0 && takes_input(body),
        Node::Seq(nodes) => nodes.iter().any(takes_input),
        Node::Alt(nodes) => nodes.iter().all(takes_input),
        _ => false,
    }
}

impl Compiler {
    fn here(&self) -> u32 {
        self.program.ops.len() as u32
    }

    fn push(&mut self, op: Op) -> usize {
        self.program.ops.push(op);
        self.program.ops.len() - 1
    }

    fn registers(&mut self, count: usize) -> u32 {
        let first = self.program.registers;
        self.program.registers += count;
        first as u32
    }

    fn rules(&self) -> Rules {
        Rules {
            ignore_case: self.flags.ignore_case,
            unicode: self.flags.full_unicode(),
            unicode_sets: self.flags.unicode_sets,
        }
    }

    fn class(&mut self, chars: CharSet, negated: bool) -> Single {
        let class = CharClass::new(chars, negated, self.rules());
        self.program.classes.push(class);
        Single::Set(self.program.classes.len() as u32 - 1)
    }

    /// The form of a node that matches exactly one character, or the node.
    fn single(&mut self, node: Node) -> Result<Single, Node> {
        Ok(match node {
            Node::Char(value) => self.character(value),
            Node::Any if self.flags.dot_all => Single::Any,
            Node::Any => Single::NotLine,
            Node::Set(set) => self.class(CharSet::Items(set.items), set.negated),
            Node::Class(class) if class.strings.is_empty() => self.class(class.chars, false),
            node => return Err(node),
        })
    }

    fn character(&mut self, value: u32) -> Single {
        if !self.flags.ignore_case {
            return Single::Char(value);
        }
        let mut forms: Vec<u32> = case_variants(value, self.flags.full_unicode())
            .iter()
            .map(|&(_, form)| form)
            .collect();
        forms.sort_unstable();
        forms.dedup();
        match forms[..] {
            [] => Single::Char(value),
            [a, b] if self.is_unit(a) && self.is_unit(b) => Single::Either(a as u16, b as u16),
            _ => self.class(CharSet::Items(vec![SetItem::Range(value, value)]), false),
        }
    }

    /// Whether a character is one code unit that is no part of a pair.
    fn is_unit(&self, value: u32) -> bool {
        value < 0x10000 && !(self.flags.full_unicode() && (0xD800..0xE000).contains(&value))
    }

    fn one(&mut self, single: Single) {
        match single {
            single if self.backward => self.push(Op::OneBack(single)),
            Single::Char(value) if self.is_unit(value) => self.push(Op::Unit(value as u16)),
            single => self.push(Op::One(single)),
        };
    }

    fn sequence(&mut self, nodes: Vec<Node>) {
        if self.backward {
            // A body that is read backward matches its last node first.
            for node in nodes.into_iter().rev() {
                self.node(node);
            }
            return;
        }
        let mut nodes = nodes.into_iter().peekable();
        while let Some(node) = nodes.next() {
            let plain = |compiler: &Self, node: &Node| match node {
                Node::Char(value) if !compiler.flags.ignore_case && compiler.is_unit(*value) => {
                    Some(*value as u16)
                }
                _ => None,
            };
            let (Some(unit), Some(second)) = (
                plain(self, &node),
                nodes.peek().and_then(|node| plain(self, node)),
            ) else {
                self.node(node);
                continue;
            };
            let start = self.program.text.len();
            self.program.text.extend_from_slice(&[unit, second]);
            nodes.next();
            while let Some(unit) = nodes.peek().and_then(|node| plain(self, node)) {
                self.program.text.push(unit);
                nodes.next();
            }
            let len = (self.program.text.len() - start) as u32;
            let start = start as u32;
            self.push(Op::Text { start, len });
        }
    }

    fn node(&mut self, node: Node) {
        let node = match self.single(node) {
            Ok(single) => return self.one(single),
            Err(node) => node,
        };
        match node {
            Node::Empty | Node::Char(_) | Node::Any | Node::Set(_) => {}
            Node::LineStart | Node::BufferStart => {
                let any = self.flags.multiline && matches!(node, Node::LineStart);
                self.push(if any { Op::AnyLineStart } else { Op::LineStart });
            }
            Node::LineEnd | Node::BufferEnd => {
                let any = self.flags.multiline && matches!(node, Node::LineEnd);
                self.push(if any { Op::AnyLineEnd } else { Op::LineEnd });
            }
            Node::BufferEndLine => {
                self.push(Op::BufferEndLine);
            }
            Node::WordBoundary(negated) => {
                let folds = self.flags.full_unicode() && self.flags.ignore_case;
                self.push(Op::WordBoundary { negated, folds });
            }
            Node::Group { index, body } => {
                // A body that is read backward starts at its end.
                let (first, last) = (index as u32 * 2, index as u32 * 2 + 1);
                let (first, last) = if self.backward {
                    (last, first)
                } else {
                    (first, last)
                };
                self.push(Op::Save(first));
                self.node(*body);
                self.push(Op::Save(last));
            }
            Node::Look {
                behind,
                negated,
                body,
            } => {
                let register = self.registers(2);
                let look = self.push(Op::Match);
                let outer = core::mem::replace(&mut self.backward, behind);
                self.node(*body);
                self.backward = outer;
                self.push(Op::LookEnd { register, negated });
                self.program.ops[look] = Op::Look {
                    register,
                    after: self.here(),
                    negated,
                };
            }
            Node::BackRef(index) => self.back_reference(&[index]),
            Node::NamedBackRef(indices) => self.back_reference(&indices),
            // References by name are resolved after parsing.
            Node::NamedRef(_) => self.back_reference(&[]),
            Node::Class(class) => {
                let rules = self.rules();
                self.program.strings.push((*class, rules));
                self.push(Op::Class {
                    index: self.program.strings.len() as u32 - 1,
                    backward: self.backward,
                });
            }
            Node::Seq(nodes) => self.sequence(nodes),
            Node::Alt(alternatives) => {
                let mut exits = Vec::new();
                let count = alternatives.len();
                for (index, alternative) in alternatives.into_iter().enumerate() {
                    if index + 1 == count {
                        self.node(alternative);
                        break;
                    }
                    let split = self.push(Op::Match);
                    self.node(alternative);
                    exits.push(self.push(Op::Match));
                    self.program.ops[split] = Op::Split {
                        first: split as u32 + 1,
                        second: self.here(),
                        tests: NONE,
                    };
                }
                for exit in exits {
                    self.program.ops[exit] = Op::Jump(self.here());
                }
            }
            Node::Modified {
                ignore_case,
                multiline,
                dot_all,
                body,
            } => {
                let outer = self.flags;
                self.flags.ignore_case = ignore_case.unwrap_or(outer.ignore_case);
                self.flags.multiline = multiline.unwrap_or(outer.multiline);
                self.flags.dot_all = dot_all.unwrap_or(outer.dot_all);
                self.node(*body);
                self.flags = outer;
            }
            Node::Repeat {
                body,
                min,
                max,
                greedy,
                first,
                end,
            } => self.repeat(*body, (min, max.unwrap_or(UNSET)), greedy, first..end),
        }
    }

    /// A reference to the one of `groups` that took part. There are several only for a name, and
    /// all references to it share the list.
    fn back_reference(&mut self, groups: &[usize]) {
        let mut start = self.program.groups.len() as u32;
        let known = match groups {
            [first, _, ..] => *self.group_lists.entry(*first).or_insert(start),
            _ => start,
        };
        if known == start {
            let groups = groups.iter().map(|&group| group as u32);
            self.program.groups.extend(groups);
        }
        start = known;
        self.push(Op::BackRef {
            start,
            len: groups.len().min(usize::from(u16::MAX)) as u16,
            ignore_case: self.flags.ignore_case,
            backward: self.backward,
        });
    }

    fn repeat(
        &mut self,
        body: Node,
        (min, max): (u32, u32),
        greedy: bool,
        groups: core::ops::Range<usize>,
    ) {
        if max == 0 {
            return;
        }
        let body = match self.single(body) {
            Ok(single) => {
                let next = self.here() + 1;
                self.program.runs.push(Run {
                    single,
                    min,
                    max,
                    greedy,
                    backward: self.backward,
                    next,
                    follow: NONE,
                    exact: false,
                });
                self.push(Op::Run(self.program.runs.len() as u32 - 1));
                return;
            }
            Err(body) => body,
        };
        // A turn that takes nothing is refused once there are enough of them, so that a loop
        // ends.
        let advances = takes_input(&body);
        let clear = (!groups.is_empty()).then(|| Op::Clear {
            from: groups.start as u32 * 2,
            to: groups.end as u32 * 2,
        });
        if min == 0 && (max == UNSET || max == 1) {
            let split = self.push(Op::Match);
            let start = (!advances).then(|| self.registers(1));
            if let Some(register) = start {
                self.push(Op::Save(register));
            }
            if let Some(clear) = clear {
                self.push(clear);
            }
            self.node(body);
            if let Some(register) = start {
                self.push(Op::Advanced(register));
            }
            if max == UNSET {
                self.push(Op::Jump(split as u32));
            }
            let (turn, exit) = (split as u32 + 1, self.here());
            self.program.ops[split] = Op::Split {
                first: if greedy { turn } else { exit },
                second: if greedy { exit } else { turn },
                tests: NONE,
            };
            return;
        }
        let register = self.registers(2);
        let index = self.program.loops.len();
        self.push(Op::LoopStart(index as u32));
        let head = self.push(Op::Loop(index as u32)) as u32;
        self.program.loops.push(Loop {
            register,
            min,
            max,
            greedy,
            body: head + 1,
            exit: 0,
            head,
        });
        if !advances {
            self.push(Op::Save(register + 1));
        }
        if let Some(clear) = clear {
            self.push(clear);
        }
        self.node(body);
        self.push(Op::LoopNext(index as u32));
        self.program.loops[index].exit = self.here();
    }
}

impl Program {
    fn single_first(&self, single: Single) -> First {
        let mut first = First::NOTHING;
        match single {
            Single::Char(value) => {
                set_bits(&mut first.bits, value, value);
                first.other = value > 255;
            }
            Single::Either(a, b) => {
                for value in [u32::from(a), u32::from(b)] {
                    set_bits(&mut first.bits, value, value);
                    first.other |= value > 255;
                }
            }
            Single::Any => {
                first = First::ALL;
                first.end = false;
            }
            Single::NotLine => {
                first = First::ALL;
                first.end = false;
                first.bits[0] &= !(1 << 10 | 1 << 13);
            }
            Single::Set(index) => {
                first.bits = self.classes[index as usize].bits;
                first.other = true;
            }
        }
        first
    }

    /// What a match from the operation `at` on can start with. It may say more than is true.
    fn first(&self, at: u32) -> First {
        let mut first = First::NOTHING;
        let mut seen: Vec<u32> = Vec::new();
        let mut open = vec![at];
        while let Some(mut at) = open.pop() {
            while !seen.contains(&at) {
                if seen.len() == LOOKAHEAD_OPS {
                    return First::ALL;
                }
                seen.push(at);
                at = match self.ops[at as usize] {
                    Op::Unit(unit) => {
                        first.add(&self.single_first(Single::Char(u32::from(unit))));
                        break;
                    }
                    Op::Text { start, .. } => {
                        let unit = self.text[start as usize];
                        first.add(&self.single_first(Single::Char(u32::from(unit))));
                        break;
                    }
                    Op::One(single) => {
                        first.add(&self.single_first(single));
                        break;
                    }
                    Op::Run(index) => {
                        let run = &self.runs[index as usize];
                        if run.backward {
                            return First::ALL;
                        }
                        first.add(&self.single_first(run.single));
                        if run.min > 0 {
                            break;
                        }
                        at + 1
                    }
                    Op::Split {
                        first: one, second, ..
                    } => {
                        open.push(second);
                        one
                    }
                    Op::Jump(to) => to,
                    Op::LoopStart(index) if self.loops[index as usize].min > 0 => {
                        self.loops[index as usize].body
                    }
                    Op::Loop(index) => {
                        open.push(self.loops[index as usize].exit);
                        at + 1
                    }
                    Op::LoopNext(index) => self.loops[index as usize].head,
                    Op::Look { after, .. } => after,
                    Op::LineEnd => {
                        first.end = true;
                        break;
                    }
                    Op::AnyLineEnd | Op::BufferEndLine => {
                        first.bits[0] |= 1 << 10 | 1 << 13;
                        first.other = true;
                        first.end = true;
                        break;
                    }
                    Op::Save(_)
                    | Op::Clear { .. }
                    | Op::Advanced(_)
                    | Op::LoopStart(_)
                    | Op::LineStart
                    | Op::AnyLineStart
                    | Op::WordBoundary { .. } => at + 1,
                    Op::OneBack(_)
                    | Op::LookEnd { .. }
                    | Op::BackRef { .. }
                    | Op::Class { .. }
                    | Op::Match => return First::ALL,
                };
            }
        }
        first
    }

    fn weigh(&mut self) {
        let parts = |rules: Rules, chars: &CharSet| {
            let variants = if rules.ignore_case { 4 } else { 1 };
            chars.parts() * variants
        };
        let classes = self.classes.iter();
        let classes = classes.map(|class| match class.sorted {
            true => 1,
            false => parts(class.rules, &class.chars),
        });
        let strings = self.strings.iter();
        let strings =
            strings.map(|(class, rules)| class.strings.len() + parts(*rules, &class.chars));
        let groups = self.ops.iter().map(|op| match *op {
            Op::BackRef { len, .. } => usize::from(len),
            Op::Clear { from, to } => (to - from) as usize,
            _ => 0,
        });
        let most = classes.chain(strings).chain(groups).max().unwrap_or(0);
        self.weight = 1 + most as u64 / UNITS_PER_STEP;
    }

    /// Works out what branches, repeats and the whole pattern can start with.
    fn look_ahead(&mut self) {
        for at in 0..self.ops.len() {
            match self.ops[at] {
                Op::Split { first, second, .. } => {
                    let tests = [self.first(first), self.first(second)];
                    if tests != [First::ALL; 2] {
                        self.ops[at] = Op::Split {
                            first,
                            second,
                            tests: self.tests.len() as u32,
                        };
                        self.tests.push(tests);
                    }
                }
                Op::Run(index) => {
                    let run = self.runs[index as usize];
                    if run.backward || run.min == run.max {
                        continue;
                    }
                    let follow = self.first(run.next);
                    if follow == First::ALL {
                        continue;
                    }
                    let exact = !self.single_first(run.single).overlaps(&follow);
                    let run = &mut self.runs[index as usize];
                    run.follow = self.follows.len() as u32;
                    run.exact = exact;
                    self.follows.push(follow);
                }
                _ => {}
            }
        }
        let start = self.first(0);
        self.start = (start != First::ALL).then_some(start);
        self.anchored = self
            .ops
            .iter()
            .find(|op| !matches!(op, Op::Save(_)))
            .is_some_and(|op| matches!(op, Op::LineStart));
        self.leading = match self.ops.iter().find(|op| !matches!(op, Op::Save(_))) {
            Some(&Op::Run(index)) => Some(index),
            _ => None,
        }
        .filter(|&index| {
            let run = &self.runs[index as usize];
            run.max == u32::MAX && !run.backward
        })
        .filter(|_| !self.ops.iter().any(|op| matches!(op, Op::BackRef { .. })));
    }

    fn shrink(&mut self) {
        self.ops.shrink_to_fit();
        self.text.shrink_to_fit();
        self.classes.shrink_to_fit();
        self.strings.shrink_to_fit();
        self.runs.shrink_to_fit();
        self.loops.shrink_to_fit();
        self.groups.shrink_to_fit();
        self.tests.shrink_to_fit();
        self.follows.shrink_to_fit();
    }

    /// Bytes that the pattern keeps outside its own record.
    pub(crate) fn payload_bytes(&self) -> usize {
        fn list<T>(list: &Vec<T>) -> usize {
            list.capacity() * core::mem::size_of::<T>()
        }
        let mut total = list(&self.ops)
            + list(&self.text)
            + list(&self.classes)
            + list(&self.strings)
            + list(&self.runs)
            + list(&self.loops)
            + list(&self.groups)
            + list(&self.tests)
            + list(&self.follows);
        let mut sets: Vec<&CharSet> = self.classes.iter().map(|class| &class.chars).collect();
        for (class, _) in &self.strings {
            total += list(&class.strings) + class.strings.iter().map(list).sum::<usize>();
            sets.push(&class.chars);
        }
        while let Some(set) = sets.pop() {
            match set {
                CharSet::Items(items) => total += list(items),
                CharSet::Union(parts) | CharSet::Intersection(parts) => {
                    total += list(parts);
                    sets.extend(parts);
                }
                CharSet::Difference(left, right) => {
                    total += 2 * core::mem::size_of::<CharSet>();
                    sets.extend([&**left, &**right]);
                }
            }
        }
        total
    }

    /// Finds the first match at or after `start`, or only at `start` when `sticky`.
    pub(crate) fn exec(
        &self,
        input: &JsStr,
        start: usize,
        sticky: bool,
        scratch: &mut Scratch,
        check: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Option<Captures>, TooComplex> {
        match input {
            JsStr::Latin1(units) => self.find::<u8>(units, start, sticky, scratch, check),
            JsStr::Utf16(units) => self.find::<u16>(units, start, sticky, scratch, check),
        }
    }

    fn find<U: Unit>(
        &self,
        input: &[U],
        start: usize,
        sticky: bool,
        scratch: &mut Scratch,
        check: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Option<Captures>, TooComplex> {
        let mut work = Work {
            check,
            pending: 0,
            weight: self.weight,
        };
        let mut registers = core::mem::take(&mut scratch.registers);
        registers.clear();
        registers.resize(self.registers, UNSET);
        let mut matcher = Matcher {
            program: self,
            input,
            pairs: U::PAIRS && self.unicode,
            registers: &mut registers,
            stack: &mut scratch.stack,
        };
        let found = matcher.search(start, sticky, &mut work);
        if scratch.stack.capacity() > KEPT_ENTRIES {
            scratch.stack = Vec::new();
        }
        let found = found.and_then(|found| work.flush().map(|()| found));
        if found == Ok(true) {
            registers.truncate(self.captures);
            return Ok(Some(Captures(registers)));
        }
        scratch.registers = registers;
        found.map(|_| None)
    }
}

/// Counts what a match costs, and charges it to the VM's budget from time to time.
struct Work<'a> {
    check: &'a mut dyn FnMut(u64) -> bool,
    pending: u64,
    /// See [`Program::weight`].
    weight: u64,
}

impl Work<'_> {
    #[inline]
    fn charge(&mut self, units: u64) -> Result<(), TooComplex> {
        self.pending += units * self.weight;
        if self.pending >= WORK_CHECK_INTERVAL {
            return self.flush();
        }
        Ok(())
    }

    /// Counts `len` tests of a character, and `steps`.
    #[inline]
    fn charge_run(&mut self, len: usize, steps: u64) -> Result<(), TooComplex> {
        self.pending += (len as u64 / UNITS_PER_STEP + steps) * self.weight;
        if self.weight > 1 {
            // A short run counts as well when each of its tests takes long.
            self.pending += len as u64 % UNITS_PER_STEP * self.weight / UNITS_PER_STEP;
        }
        self.charge(0)
    }

    #[inline(never)]
    fn flush(&mut self) -> Result<(), TooComplex> {
        let units = core::mem::take(&mut self.pending);
        if units != 0 && !(self.check)(units) {
            return Err(TooComplex);
        }
        Ok(())
    }
}

/// Something to return to, or to undo on the way there. The two highest bits of `what` say which
/// kind it is.
#[derive(Clone, Copy, Debug)]
struct Entry {
    what: u32,
    a: u32,
    b: u32,
}

const KIND: u32 = 3 << 30;
/// Go on at an operation, from the position `a`.
const CHOICE: u32 = 0;
/// Put `a` back in a register.
const UNDO: u32 = 1 << 30;
/// Try a run that ends at `a` with one character less, but not less than to `b`.
const SHORTER: u32 = 2 << 30;
/// Try a run that ends at `a` and has `b` characters with one more.
const LONGER: u32 = 3 << 30;

struct Matcher<'a, U> {
    program: &'a Program,
    input: &'a [U],
    /// Whether a surrogate pair in the input is one character.
    pairs: bool,
    registers: &'a mut Vec<u32>,
    stack: &'a mut Vec<Entry>,
}

impl<U: Unit> Matcher<'_, U> {
    fn search(
        &mut self,
        start: usize,
        sticky: bool,
        work: &mut Work<'_>,
    ) -> Result<bool, TooComplex> {
        let program = self.program;
        if program.anchored && start > 0 {
            work.charge(1)?;
            return Ok(false);
        }
        let single = sticky || program.anchored;
        let mut pos = start;
        while pos <= self.input.len() {
            if let Some(first) = &program.start {
                if single {
                    if !first.allows(self.input, pos) {
                        break;
                    }
                } else {
                    let from = pos;
                    pos = self.candidate(first, pos);
                    work.charge((pos - from) as u64 / UNITS_PER_STEP)?;
                    if pos > self.input.len() {
                        break;
                    }
                }
            }
            work.charge(1 + self.registers.len() as u64 / UNITS_PER_STEP)?;
            self.stack.clear();
            if self.attempt(pos, work)? {
                return Ok(true);
            }
            if single {
                break;
            }
            let next = pos + self.read(pos).map_or(1, |(_, width)| width);
            pos = match program.leading {
                Some(index) => {
                    let run = &program.runs[index as usize];
                    let end = self.scan(run, pos).map_or(next, |(end, _)| end.max(next));
                    work.charge_run(end - pos, 0)?;
                    end
                }
                None => next,
            };
            self.registers.fill(UNSET);
        }
        work.charge(1)?;
        Ok(false)
    }

    /// The next position from `pos` on where a match can start, or one after the end.
    fn candidate(&self, first: &First, mut pos: usize) -> usize {
        if self.pairs {
            while let Some((value, width)) = self.read(pos) {
                if first.has(value) {
                    return pos;
                }
                pos += width;
            }
        } else if let Some(at) = self.input[pos..]
            .iter()
            .position(|&unit| first.has(unit.into()))
        {
            return pos + at;
        }
        self.input.len() + usize::from(!first.end)
    }

    /// The character at `pos` and the number of units it spans.
    #[inline]
    fn read(&self, pos: usize) -> Option<(u32, usize)> {
        let first: u32 = (*self.input.get(pos)?).into();
        if self.pairs && first & 0xFFFF_FC00 == 0xD800 {
            if let Some(&low) = self.input.get(pos + 1) {
                let low: u32 = low.into();
                if low & 0xFFFF_FC00 == 0xDC00 {
                    return Some((0x10000 + ((first - 0xD800) << 10) + (low - 0xDC00), 2));
                }
            }
        }
        Some((first, 1))
    }

    /// The character that ends at `pos` and the number of units it spans.
    #[inline]
    fn read_back(&self, pos: usize) -> Option<(u32, usize)> {
        let last: u32 = (*self.input.get(pos.checked_sub(1)?)?).into();
        if self.pairs && pos >= 2 && last & 0xFFFF_FC00 == 0xDC00 {
            let high: u32 = self.input[pos - 2].into();
            if high & 0xFFFF_FC00 == 0xD800 {
                return Some((0x10000 + ((high - 0xD800) << 10) + (last - 0xDC00), 2));
            }
        }
        Some((last, 1))
    }

    /// The character next to `pos` in the given direction, and the position beyond it.
    #[inline]
    fn step(&self, pos: usize, backward: bool) -> Option<(u32, usize)> {
        if backward {
            let (value, width) = self.read_back(pos)?;
            Some((value, pos - width))
        } else {
            let (value, width) = self.read(pos)?;
            Some((value, pos + width))
        }
    }

    #[inline]
    fn fits(&self, single: Single, value: u32) -> bool {
        match single {
            Single::Char(expected) => value == expected,
            Single::Either(a, b) => value == u32::from(a) || value == u32::from(b),
            Single::Any => true,
            Single::NotLine => !is_line_terminator(value),
            Single::Set(index) => self.program.classes[index as usize].has(value),
        }
    }

    #[inline]
    fn push(&mut self, what: u32, a: u32, b: u32) -> Result<(), TooComplex> {
        if self.stack.len() == self.stack.capacity() {
            self.grow()?;
        }
        self.stack.push(Entry { what, a, b });
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) -> Result<(), TooComplex> {
        let more = self.stack.capacity().max(32);
        if self.stack.len() >= MAX_ENTRIES || self.stack.try_reserve_exact(more).is_err() {
            return Err(TooComplex);
        }
        Ok(())
    }

    /// Changes a register so that going back restores it.
    #[inline]
    fn store(&mut self, register: u32, value: u32) -> Result<(), TooComplex> {
        let slot = &mut self.registers[register as usize];
        let old = core::mem::replace(slot, value);
        // Without anything to return to, there is nothing to restore it for.
        if old != value && !self.stack.is_empty() {
            self.push(UNDO | register, old, 0)?;
        }
        Ok(())
    }

    /// The end of the longest run of `single` from `pos` with at most `max` characters, and that
    /// after `min` characters, or `None` if there are fewer.
    fn scan(&self, run: &Run, pos: usize) -> Option<(usize, usize)> {
        let (min, max) = (run.min as usize, run.max as usize);
        if self.pairs || run.backward {
            let mut end = pos;
            let mut count = 0;
            let mut low = pos;
            while count < max {
                match self.step(end, run.backward) {
                    Some((value, after)) if self.fits(run.single, value) => end = after,
                    _ => break,
                }
                count += 1;
                if count == min {
                    low = end;
                }
            }
            return (count >= min).then_some((end, low));
        }
        let rest = &self.input[pos..];
        let rest = &rest[..rest.len().min(max)];
        let miss = match run.single {
            Single::Any => None,
            Single::NotLine => rest
                .iter()
                .position(|&unit| is_line_terminator(unit.into())),
            Single::Set(index) => {
                let class = &self.program.classes[index as usize];
                rest.iter().position(|&unit| !class.has(unit.into()))
            }
            single => rest
                .iter()
                .position(|&unit| !self.fits(single, unit.into())),
        };
        let length = miss.unwrap_or(rest.len());
        (length >= min).then_some((pos + length, pos + min))
    }

    /// Whether the pattern matches at `start`.
    fn attempt(&mut self, start: usize, work: &mut Work<'_>) -> Result<bool, TooComplex> {
        let program = self.program;
        let ops = &program.ops[..];
        let input = self.input;
        let mut pos = start;
        let mut at = 0usize;
        loop {
            // Each arm goes on with `continue` when it matched.
            match ops[at] {
                Op::Unit(unit) => {
                    if input
                        .get(pos)
                        .is_some_and(|&next| next.into() == u32::from(unit))
                    {
                        pos += 1;
                        at += 1;
                        continue;
                    }
                }
                Op::Text { start, len } => {
                    let len = len as usize;
                    let text = &program.text[start as usize..start as usize + len];
                    if input.len() - pos >= len {
                        let same = input[pos..pos + len]
                            .iter()
                            .zip(text)
                            .position(|(&unit, &other)| unit.into() != u32::from(other));
                        work.charge(same.unwrap_or(len) as u64 / UNITS_PER_STEP)?;
                        if same.is_none() {
                            pos += len;
                            at += 1;
                            continue;
                        }
                    }
                }
                Op::One(single) => {
                    if let Some((value, width)) = self.read(pos) {
                        if self.fits(single, value) {
                            pos += width;
                            at += 1;
                            continue;
                        }
                    }
                }
                Op::OneBack(single) => {
                    if let Some((value, width)) = self.read_back(pos) {
                        if self.fits(single, value) {
                            pos -= width;
                            at += 1;
                            continue;
                        }
                    }
                }
                Op::Run(index) => {
                    let run = &program.runs[index as usize];
                    if run.greedy {
                        if let Some((end, low)) = self.scan(run, pos) {
                            work.charge_run(end.abs_diff(pos), 1)?;
                            if end != low && !run.exact {
                                self.push(SHORTER | index, end as u32, low as u32)?;
                            }
                            pos = end;
                            at += 1;
                            continue;
                        }
                    } else {
                        let least = Run {
                            max: run.min,
                            ..*run
                        };
                        if let Some((end, _)) = self.scan(&least, pos) {
                            work.charge_run(end.abs_diff(pos), 1)?;
                            if run.max > run.min {
                                self.push(LONGER | index, end as u32, run.min)?;
                            }
                            pos = end;
                            at += 1;
                            continue;
                        }
                    }
                }
                Op::Split {
                    first,
                    second,
                    tests,
                } => {
                    let (one, two) = match program.tests.get(tests as usize) {
                        Some([one, two]) => (one.allows(input, pos), two.allows(input, pos)),
                        None => (true, true),
                    };
                    if one {
                        if two {
                            self.push(CHOICE | second, pos as u32, 0)?;
                        }
                        at = first as usize;
                        continue;
                    }
                    if two {
                        at = second as usize;
                        continue;
                    }
                }
                Op::Jump(to) => {
                    work.charge(1)?;
                    at = to as usize;
                    continue;
                }
                Op::Save(register) => {
                    self.store(register, pos as u32)?;
                    at += 1;
                    continue;
                }
                Op::Clear { from, to } => {
                    for register in from..to {
                        self.store(register, UNSET)?;
                    }
                    at += 1;
                    continue;
                }
                Op::Advanced(register) => {
                    if self.registers[register as usize] != pos as u32 {
                        at += 1;
                        continue;
                    }
                }
                Op::LoopStart(index) => {
                    self.store(program.loops[index as usize].register, 0)?;
                    at += 1;
                    continue;
                }
                Op::Loop(index) => {
                    work.charge(1)?;
                    let turns = &program.loops[index as usize];
                    let count = self.registers[turns.register as usize];
                    if count >= turns.max {
                        at = turns.exit as usize;
                        continue;
                    }
                    if count >= turns.min {
                        if turns.greedy {
                            self.push(CHOICE | turns.exit, pos as u32, 0)?;
                        } else {
                            self.push(CHOICE | turns.body, pos as u32, 0)?;
                            at = turns.exit as usize;
                            continue;
                        }
                    }
                    at = turns.body as usize;
                    continue;
                }
                Op::LoopNext(index) => {
                    let turns = &program.loops[index as usize];
                    let count = self.registers[turns.register as usize];
                    let empty = self.registers[turns.register as usize + 1] == pos as u32;
                    if !(empty && count >= turns.min) {
                        self.store(turns.register, count.saturating_add(1))?;
                        at = turns.head as usize;
                        continue;
                    }
                }
                Op::Look {
                    register,
                    after,
                    negated,
                } => {
                    self.registers[register as usize] = self.stack.len() as u32;
                    self.registers[register as usize + 1] = pos as u32;
                    if negated {
                        self.push(CHOICE | after, pos as u32, 0)?;
                    }
                    at += 1;
                    continue;
                }
                Op::LookEnd { register, negated } => {
                    let height = self.registers[register as usize] as usize;
                    if negated {
                        while self.stack.len() > height {
                            let Some(entry) = self.stack.pop() else {
                                break;
                            };
                            if entry.what & KIND == UNDO {
                                self.registers[(entry.what & !KIND) as usize] = entry.a;
                            }
                        }
                    } else {
                        // The body is not tried again, but what it captured can be undone.
                        let mut kept = height;
                        for index in height..self.stack.len() {
                            let entry = self.stack[index];
                            if height > 0 && entry.what & KIND == UNDO {
                                self.stack[kept] = entry;
                                kept += 1;
                            }
                        }
                        self.stack.truncate(kept);
                        pos = self.registers[register as usize + 1] as usize;
                        at += 1;
                        continue;
                    }
                }
                Op::BackRef {
                    start,
                    len,
                    ignore_case,
                    backward,
                } => {
                    let groups = &program.groups[start as usize..start as usize + usize::from(len)];
                    let group = groups.iter().find_map(|&group| {
                        let registers = &self.registers[group as usize * 2..][..2];
                        (registers[0] != UNSET && registers[1] != UNSET)
                            .then(|| registers[0] as usize..registers[1] as usize)
                    });
                    let end = match group {
                        Some(group) => {
                            work.charge(group.len() as u64 / UNITS_PER_STEP)?;
                            self.repeats(group, pos, ignore_case, backward)
                        }
                        None => Some(pos),
                    };
                    if let Some(end) = end {
                        pos = end;
                        at += 1;
                        continue;
                    }
                }
                Op::Class { index, backward } => {
                    let first = self.class_ends(index, pos, backward, at + 1)?;
                    work.charge(1)?;
                    if let Some(end) = first {
                        pos = end;
                        at += 1;
                        continue;
                    }
                }
                Op::LineStart => {
                    if pos == 0 {
                        at += 1;
                        continue;
                    }
                }
                Op::LineEnd => {
                    if pos == input.len() {
                        at += 1;
                        continue;
                    }
                }
                Op::AnyLineStart => {
                    if pos == 0 || is_line_terminator(input[pos - 1].into()) {
                        at += 1;
                        continue;
                    }
                }
                Op::AnyLineEnd => {
                    if input
                        .get(pos)
                        .is_none_or(|&unit| is_line_terminator(unit.into()))
                    {
                        at += 1;
                        continue;
                    }
                }
                Op::BufferEndLine => {
                    let ends = match input[pos..] {
                        [] => true,
                        [unit] => is_line_terminator(unit.into()),
                        [first, second] => first.into() == 0x0D && second.into() == 0x0A,
                        _ => false,
                    };
                    if ends {
                        at += 1;
                        continue;
                    }
                }
                Op::WordBoundary { negated, folds } => {
                    let word = |value: Option<(u32, usize)>| {
                        value.is_some_and(|(value, _)| is_word_char(value, folds))
                    };
                    if (word(self.read_back(pos)) != word(self.read(pos))) != negated {
                        at += 1;
                        continue;
                    }
                }
                Op::Match => {
                    self.registers[0] = start as u32;
                    self.registers[1] = pos as u32;
                    return Ok(true);
                }
            }
            match self.go_back(work)? {
                Some((next, position)) => (at, pos) = (next, position),
                None => return Ok(false),
            }
        }
    }

    /// Returns to the last choice: the operation and the position to go on from.
    fn go_back(&mut self, work: &mut Work<'_>) -> Result<Option<(usize, usize)>, TooComplex> {
        work.charge(1)?;
        let program = self.program;
        while let Some(top) = self.stack.last_mut() {
            let index = (top.what & !KIND) as usize;
            match top.what & KIND {
                UNDO => {
                    self.registers[index] = top.a;
                    self.stack.pop();
                }
                SHORTER => {
                    let run = &program.runs[index];
                    let (mut end, low) = (top.a as usize, top.b as usize);
                    let from = end;
                    let follow = program.follows.get(run.follow as usize);
                    loop {
                        end = if !self.pairs {
                            if run.backward { end + 1 } else { end - 1 }
                        } else {
                            self.step(end, !run.backward).map_or(low, |(_, end)| end)
                        };
                        if end == low || follow.is_none_or(|follow| follow.allows(self.input, end))
                        {
                            break;
                        }
                    }
                    if end == low {
                        self.stack.pop();
                    } else if let Some(top) = self.stack.last_mut() {
                        top.a = end as u32;
                    }
                    work.charge_run(end.abs_diff(from), 0)?;
                    return Ok(Some((run.next as usize, end)));
                }
                LONGER => {
                    let run = &program.runs[index];
                    let (mut end, mut count) = (top.a as usize, top.b);
                    let from = end;
                    let follow = program.follows.get(run.follow as usize);
                    let found = loop {
                        if count == run.max {
                            break false;
                        }
                        match self.step(end, run.backward) {
                            Some((value, after)) if self.fits(run.single, value) => end = after,
                            _ => break false,
                        }
                        count = count.saturating_add(1);
                        if follow.is_none_or(|follow| follow.allows(self.input, end)) {
                            break true;
                        }
                    };
                    work.charge_run(end.abs_diff(from), 0)?;
                    if !found {
                        self.stack.pop();
                        continue;
                    }
                    if let Some(top) = self.stack.last_mut() {
                        (top.a, top.b) = (end as u32, count);
                    }
                    return Ok(Some((run.next as usize, end)));
                }
                _ => {
                    let pos = top.a as usize;
                    self.stack.pop();
                    return Ok(Some((index, pos)));
                }
            }
        }
        Ok(None)
    }

    /// The position after the text of `group` at `pos`, in the given direction, if it is there.
    fn repeats(
        &self,
        group: core::ops::Range<usize>,
        pos: usize,
        ignore_case: bool,
        backward: bool,
    ) -> Option<usize> {
        let length = group.len();
        let from = if backward {
            pos.checked_sub(length)?
        } else {
            pos
        };
        let text = self.input.get(group)?;
        let there = self.input.get(from..from + length)?;
        let same = if !ignore_case {
            text.iter()
                .zip(there)
                .all(|(&a, &b)| Into::<u32>::into(a) == b.into())
        } else if self.pairs {
            let mut chars = code_points(text).zip(code_points(there));
            chars.all(|(a, b)| same_char(a, b, true))
        } else {
            let unicode = self.program.unicode;
            text.iter()
                .zip(there)
                .all(|(&a, &b)| same_char(a.into(), b.into(), unicode))
        };
        // Whole characters are matched: the text must not start or end inside a pair.
        if !same || (self.pairs && (self.splits_pair(from) || self.splits_pair(from + length))) {
            return None;
        }
        Some(if backward { from } else { pos + length })
    }

    /// Whether `index` falls between the two halves of a surrogate pair of the input.
    fn splits_pair(&self, index: usize) -> bool {
        self.read_back(index + 1)
            .is_some_and(|(_, width)| width == 2)
    }

    /// Where a `v` class with strings that is matched at `pos` first ends. The other ends, in the
    /// order in which they are to be tried, are put on the stack as choices to go on at `next`:
    /// strings are tried by length, the longest first, then one character, then no character.
    fn class_ends(
        &mut self,
        index: u32,
        pos: usize,
        backward: bool,
        next: usize,
    ) -> Result<Option<usize>, TooComplex> {
        let (class, rules) = &self.program.strings[index as usize];
        let mut first = None;
        let height = self.stack.len();
        let mut add = |matcher: &mut Self, end: usize| {
            if first.is_none() {
                first = Some(end);
                return Ok(());
            }
            matcher.push(CHOICE | next as u32, end as u32, 0)
        };
        if let Some((value, after)) = self.step(pos, backward) {
            for string in &class.strings {
                let edge = if backward {
                    string.last()
                } else {
                    string.first()
                };
                if edge.is_some_and(|&edge| rules.same(edge, value)) {
                    if let Some(end) = self.code_points_end(string, *rules, pos, backward) {
                        add(self, end)?;
                    }
                }
            }
            if rules.set_matches(&class.chars, value) {
                add(self, after)?;
            }
        }
        if class.strings.iter().any(Vec::is_empty) {
            add(self, pos)?;
        }
        self.stack[height..].reverse();
        Ok(first)
    }

    /// The end of the code points `expected` at `pos` in the given direction, if they are there.
    fn code_points_end(
        &self,
        expected: &[u32],
        rules: Rules,
        pos: usize,
        backward: bool,
    ) -> Option<usize> {
        let mut at = pos;
        for index in 0..expected.len() {
            let index = if backward {
                expected.len() - 1 - index
            } else {
                index
            };
            let (actual, after) = self.step(at, backward)?;
            if !rules.same(actual, expected[index]) {
                return None;
            }
            at = after;
        }
        Some(at)
    }
}

impl Rules {
    fn same(self, left: u32, right: u32) -> bool {
        left == right || (self.ignore_case && same_char(left, right, self.unicode))
    }
}

/// The code points of code units; half of a pair counts as one.
fn code_points<U: Unit>(units: &[U]) -> impl Iterator<Item = u32> + '_ {
    char::decode_utf16(units.iter().map(|&unit| {
        let unit: u32 = unit.into();
        unit as u16
    }))
    .map(|decoded| match decoded {
        Ok(character) => u32::from(character),
        Err(error) => u32::from(error.unpaired_surrogate()),
    })
}
