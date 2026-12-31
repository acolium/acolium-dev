//! ECMAScript regular expressions: the pattern grammar. `regexp_match` runs what it reads. In
//! unicode mode patterns are read as code points, so a surrogate pair is one character.

pub use crate::regexp_match::{Captures, Ranges, Scratch, TooComplex};
use crate::regexp_match::{Program, assemble};
use crate::string::JsStr;
use crate::unicode_property::{BINARY_PROPERTY, GENERAL_CATEGORY, SCRIPT, SCRIPT_EXTENSIONS};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

/// The flags of a RegExp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub global: bool,
    pub ignore_case: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub unicode: bool,
    /// The `v` flag: unicode mode with set notation in classes.
    pub unicode_sets: bool,
    pub sticky: bool,
    pub has_indices: bool,
}

impl Flags {
    /// Parses a flags string, or `None` for an unknown or repeated flag.
    #[must_use]
    pub fn parse(text: &[u16]) -> Option<Self> {
        let mut flags = Self::default();
        for &unit in text {
            let slot = match u8::try_from(unit).ok()? {
                b'g' => &mut flags.global,
                b'i' => &mut flags.ignore_case,
                b'm' => &mut flags.multiline,
                b's' => &mut flags.dot_all,
                b'u' => &mut flags.unicode,
                b'v' => &mut flags.unicode_sets,
                b'y' => &mut flags.sticky,
                b'd' => &mut flags.has_indices,
                _ => return None,
            };
            if *slot {
                return None;
            }
            *slot = true;
        }
        if flags.unicode && flags.unicode_sets {
            return None;
        }
        Some(flags)
    }

    /// Whether the pattern reads code points, which `u` and `v` both do.
    #[must_use]
    pub fn full_unicode(&self) -> bool {
        self.unicode || self.unicode_sets
    }
}

/// One member of a character class.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SetItem {
    Range(u32, u32),
    /// `\d`, or its complement when the flag is set.
    Digit(bool),
    Word(bool),
    Space(bool),
    /// A `\p{...}` property, as pairs of inclusive code points, or its complement when negated.
    Property {
        ranges: &'static [u32],
        negated: bool,
    },
}

impl SetItem {
    /// The item that this one, as a negated escape, is the complement of.
    pub fn complement(self) -> Option<Self> {
        match self {
            Self::Digit(true) => Some(Self::Digit(false)),
            Self::Word(true) => Some(Self::Word(false)),
            Self::Space(true) => Some(Self::Space(false)),
            Self::Property {
                ranges,
                negated: true,
            } => Some(Self::Property {
                ranges,
                negated: false,
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Set {
    pub negated: bool,
    pub items: Vec<SetItem>,
}

/// A class of the `v` flag: the code points it matches, and the strings of other than one code
/// point that it matches, longest first. A negated class has no strings.
#[derive(Clone, Debug)]
pub(crate) struct ClassV {
    pub chars: CharSet,
    pub strings: Vec<Vec<u32>>,
}

/// A set of code points, built by the set operations of a `v` class.
#[derive(Clone, Debug)]
pub(crate) enum CharSet {
    Items(Vec<SetItem>),
    Union(Vec<CharSet>),
    Intersection(Vec<CharSet>),
    Difference(Box<CharSet>, Box<CharSet>),
}

/// The largest code point.
const MAX_CODE_POINT: u32 = 0x10FFFF;

/// The syntax characters that a `v` class takes only when escaped.
const CLASS_SET_SYNTAX: &[char] = &['(', ')', '[', ']', '{', '}', '/', '-', '|'];

/// The punctuators a `v` class reserves: none may repeat, and a repeated pair is an error.
const CLASS_SET_DOUBLE: &[char] = &[
    '&', '!', '#', '$', '%', '*', '+', ',', '.', ':', ';', '<', '=', '>', '?', '@', '^', '`', '~',
];

/// The reserved punctuators that an escape may stand for in a `v` class.
const CLASS_SET_ESCAPABLE: &str = "&-!#%,:;<=>@`~";

impl CharSet {
    /// How many parts a test of a character looks at.
    pub fn parts(&self) -> usize {
        match self {
            Self::Items(items) => items.len(),
            Self::Union(parts) | Self::Intersection(parts) => parts.iter().map(Self::parts).sum(),
            Self::Difference(left, right) => left.parts() + right.parts(),
        }
    }

    fn add(&mut self, other: Self) {
        match (&mut *self, other) {
            (Self::Items(own), Self::Items(items)) => own.extend(items),
            (Self::Union(parts), Self::Items(items)) => match parts.last_mut() {
                Some(Self::Items(own)) => own.extend(items),
                _ => parts.push(Self::Items(items)),
            },
            (Self::Union(parts), other) => parts.push(other),
            (_, other) => {
                let own = core::mem::replace(self, Self::Items(Vec::new()));
                *self = Self::Union(vec![own, other]);
            }
        }
    }

    /// The code points that are in `other` as well. The sets of a long class do not nest.
    fn intersection(self, other: Self) -> Self {
        match self {
            Self::Intersection(mut parts) => {
                parts.push(other);
                Self::Intersection(parts)
            }
            own => Self::Intersection(vec![own, other]),
        }
    }

    /// The code points that are not in `other`. The sets of a long class do not nest.
    fn difference(self, other: Self) -> Self {
        match self {
            Self::Difference(own, mut without) => {
                without.add(other);
                Self::Difference(own, without)
            }
            own => Self::Difference(Box::new(own), Box::new(other)),
        }
    }
}

impl ClassV {
    fn empty() -> Self {
        Self::items(Vec::new())
    }

    fn items(items: Vec<SetItem>) -> Self {
        Self {
            chars: CharSet::Items(items),
            strings: Vec::new(),
        }
    }

    fn single(character: u32) -> Self {
        Self::items(vec![SetItem::Range(character, character)])
    }

    /// Adds what `other` matches. A long class is made with one call for each element, so the sets
    /// do not nest, and strings can be there twice until [`Self::tidy`].
    fn add(&mut self, other: Self) {
        self.strings.extend(other.strings);
        self.chars.add(other.chars);
    }

    /// Leaves one of each string, longest first.
    fn tidy(&mut self) {
        self.strings
            .sort_unstable_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        self.strings.dedup();
    }

    fn intersection(self, other: Self) -> Self {
        let strings = if other.strings.len() > 8 {
            let mut candidates = other.strings;
            candidates.sort_unstable();
            self.strings
                .into_iter()
                .filter(|string| candidates.binary_search(string).is_ok())
                .collect()
        } else {
            self.strings
                .into_iter()
                .filter(|string| other.strings.contains(string))
                .collect()
        };
        Self {
            strings,
            chars: self.chars.intersection(other.chars),
        }
    }

    fn difference(self, other: Self) -> Self {
        let strings = if other.strings.len() > 8 {
            let mut candidates = other.strings;
            candidates.sort_unstable();
            self.strings
                .into_iter()
                .filter(|string| candidates.binary_search(string).is_err())
                .collect()
        } else {
            self.strings
                .into_iter()
                .filter(|string| !other.strings.contains(string))
                .collect()
        };
        Self {
            strings,
            chars: self.chars.difference(other.chars),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Node {
    Empty,
    Char(u32),
    Set(Set),
    Any,
    LineStart,
    LineEnd,
    /// `\A`, `\z` and `\Z`, which ignore the `m` flag.
    BufferStart,
    BufferEnd,
    /// The end of the input, or a line terminator (or CR LF) that ends it.
    BufferEndLine,
    WordBoundary(bool),
    Group {
        index: usize,
        body: Box<Node>,
    },
    Look {
        behind: bool,
        negated: bool,
        body: Box<Node>,
    },
    /// A group that turns the modifiers `i`, `m` and `s` on or off for its body, as in `(?i-s:a)`.
    /// A modifier the group leaves alone is `None`.
    Modified {
        ignore_case: Option<bool>,
        multiline: Option<bool>,
        dot_all: Option<bool>,
        body: Box<Node>,
    },
    BackRef(usize),
    /// A reference by name, resolved once the whole pattern is parsed.
    NamedRef(String),
    /// A reference to a name that several groups share: the group that took part in the match is
    /// the one read.
    NamedBackRef(Rc<[usize]>),
    /// A class of the `v` flag.
    Class(Box<ClassV>),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        body: Box<Node>,
        min: u32,
        max: Option<u32>,
        greedy: bool,
        /// Capturing groups inside the body, which each iteration resets: `first..end`.
        first: usize,
        end: usize,
    },
}

/// A pattern compiled for matching.
#[derive(Debug)]
pub struct Compiled {
    body: Body,
    /// The named groups in order of first appearance, each with the indices of its groups. A name
    /// may belong to several groups in different alternatives.
    pub names: Vec<(String, Vec<usize>)>,
    pub flags: Flags,
}

/// What a pattern compiles to. `^literal$` with a literal of ASCII letters and digits, and
/// without the flags `i` and `m`, matches only that text.
#[derive(Debug)]
enum Body {
    /// A literal of up to eight bytes needs no allocation.
    Short {
        bytes: [u8; 8],
        len: u8,
    },
    Ascii(Vec<u8>),
    Program(Box<Program>),
}

impl Compiled {
    /// Bytes of the shared record and of everything that it owns. The caller also charges the
    /// source and the flags.
    pub(crate) fn native_payload_bytes(&self) -> usize {
        let names = |indices: &Vec<usize>| indices.capacity() * core::mem::size_of::<usize>();
        let body = match &self.body {
            Body::Short { .. } => 0,
            Body::Ascii(literal) => literal.capacity(),
            Body::Program(program) => core::mem::size_of::<Program>() + program.payload_bytes(),
        };
        core::mem::size_of::<Self>()
            + 2 * core::mem::size_of::<usize>()
            + body
            + self.names.capacity() * core::mem::size_of::<(String, Vec<usize>)>()
            + self
                .names
                .iter()
                .map(|(name, indices)| name.capacity() + names(indices))
                .sum::<usize>()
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
        let literal = match &self.body {
            Body::Program(program) => return program.exec(input, start, sticky, scratch, check),
            Body::Short { bytes, len } => &bytes[..usize::from(*len)],
            Body::Ascii(literal) => literal,
        };
        if !check(literal.len() as u64 + 1) {
            return Err(TooComplex);
        }
        let same = match input {
            JsStr::Latin1(units) => **units == *literal,
            JsStr::Utf16(_) => false,
        };
        Ok((start == 0 && same).then(|| scratch.whole(literal.len())))
    }
}

/// Bounds recursive pattern parsing on ordinary native thread stacks. This is independent of
/// the matcher's depth limit: the pattern itself can be attacker-controlled.
const MAX_PARSE_NESTING: usize = 256;
const NESTING_ERROR: &str = "Regular expression nesting limit exceeded";

/// A common, unambiguous anchor/literal/anchor sequence can be compiled
/// without allocating a second decoded character buffer or running the
/// general recursive parser. All matching semantics stay in the regular
/// `Node` representation.
fn anchored_ascii_eligible(pattern: &[u16]) -> bool {
    pattern.len() >= 3
        && pattern.len() <= 128
        && pattern[0] == u16::from(b'^')
        && pattern[pattern.len() - 1] == u16::from(b'$')
        && pattern[1..pattern.len() - 1].iter().all(|&unit| {
            u8::try_from(unit)
                .ok()
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}

/// Compiles `pattern`, given as UTF-16 units, under `flags`. An error is a message such as
/// "Unterminated group", without the pattern.
pub fn compile(pattern: &[u16], flags: Flags) -> Result<Compiled, String> {
    // A short anchored literal needs no per-character AST nodes; case-folding
    // or multiline flags keep the existing generic fallback.
    if !flags.ignore_case && !flags.multiline && anchored_ascii_eligible(pattern) {
        let size = pattern.len() - 2;
        if size <= 8 {
            let mut bytes = [0; 8];
            for (dest, &unit) in bytes.iter_mut().zip(&pattern[1..pattern.len() - 1]) {
                *dest = unit as u8;
            }
            return Ok(Compiled {
                body: Body::Short {
                    bytes,
                    len: size as u8,
                },
                names: Vec::new(),
                flags,
            });
        }
        let mut literal = Vec::new();
        // On scratch-allocation refusal keep the prior compiler path rather
        // than converting an allocation failure into a JavaScript SyntaxError.
        if literal.try_reserve_exact(pattern.len() - 2).is_ok() {
            literal.extend(pattern[1..pattern.len() - 1].iter().map(|&unit| unit as u8));
            return Ok(Compiled {
                body: Body::Ascii(literal),
                names: Vec::new(),
                flags,
            });
        }
    }
    let (root, group_count, names) = parse(pattern, flags)?;
    Ok(Compiled {
        body: Body::Program(Box::new(assemble(root, group_count, flags))),
        names,
        flags,
    })
}

/// Whether `pattern` is one, without compiling it.
pub(crate) fn check(pattern: &[u16], flags: Flags) -> Result<(), String> {
    parse(pattern, flags).map(|_| ())
}

/// The names of groups, each with the groups that have it.
type Names = Vec<(String, Vec<usize>)>;

/// Parses a pattern: its tree, the number of its groups, and their names.
fn parse(pattern: &[u16], flags: Flags) -> Result<(Node, usize, Names), String> {
    let chars: Vec<u32> = if flags.full_unicode() {
        char::decode_utf16(pattern.iter().copied())
            .map(|result| {
                result.map_or_else(|error| u32::from(error.unpaired_surrogate()), u32::from)
            })
            .collect()
    } else {
        pattern.iter().map(|&unit| u32::from(unit)).collect()
    };
    let total_groups = count_groups(&chars);
    let mut parser = Parser {
        chars: &chars,
        pos: 0,
        unicode: flags.full_unicode(),
        unicode_sets: flags.unicode_sets,
        ignore_case: flags.ignore_case,
        groups: 0,
        total_groups,
        names: Vec::new(),
        last_named: HashMap::new(),
        any_named: None,
        path: Vec::new(),
        disjunctions: 0,
        nesting: 0,
    };
    let root = parser.disjunction()?;
    if parser.pos != chars.len() {
        return Err("Unmatched ')'".to_string());
    }
    let mut root = root;
    let names = group_names(&parser.names);
    if names
        .iter()
        .any(|(_, groups)| groups.len() > usize::from(u16::MAX))
    {
        return Err("Too many groups with one name".to_string());
    }
    if !names.is_empty() || parser.any_named.is_some() || parser.unicode {
        let places = names
            .iter()
            .map(|(name, indices)| (name.as_str(), indices.as_slice().into()))
            .collect();
        resolve_names(&mut root, &places)?;
    }
    Ok((root, parser.groups, names))
}

/// A named capture group, with the alternatives it sits in: each entry is a disjunction's number
/// and the index of the alternative that holds the group.
struct NamedGroup {
    name: String,
    index: usize,
    path: Vec<(usize, usize)>,
}

/// Whether two groups with one name may coexist: they must sit in different alternatives of the
/// same disjunction, which is where their paths first differ.
fn may_share_name(left: &[(usize, usize)], right: &[(usize, usize)]) -> bool {
    left.iter()
        .zip(right)
        .find(|(a, b)| a != b)
        .is_some_and(|(a, b)| a.0 == b.0)
}

/// The named groups in order of first appearance, each with the indices of its groups.
fn group_names(groups: &[NamedGroup]) -> Vec<(String, Vec<usize>)> {
    let mut names: Vec<(String, Vec<usize>)> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for group in groups {
        let place = *places.entry(&group.name).or_insert(names.len());
        match names.get_mut(place) {
            Some((_, indices)) => indices.push(group.index),
            None => names.push((group.name.clone(), vec![group.index])),
        }
    }
    names
}

/// Counts capturing groups before parsing, so `\N` can tell a backreference from an octal escape.
fn count_groups(chars: &[u32]) -> usize {
    let mut count = 0;
    let mut in_class = false;
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            0x5C => index += 1,
            0x5B => in_class = true,
            0x5D => in_class = false,
            0x28 if !in_class => {
                let next = chars.get(index + 1).copied();
                let named = next == Some(0x3F)
                    && chars.get(index + 2) == Some(&0x3C)
                    && !matches!(chars.get(index + 3), Some(&0x3D | &0x21));
                if next != Some(0x3F) || named {
                    count += 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    count
}

fn resolve_names(node: &mut Node, names: &HashMap<&str, Rc<[usize]>>) -> Result<(), String> {
    match node {
        Node::NamedRef(name) => {
            let indices = names
                .get(name.as_str())
                .cloned()
                .ok_or_else(|| "Invalid named capture referenced".to_string())?;
            *node = Node::NamedBackRef(indices);
            Ok(())
        }
        Node::Group { body, .. }
        | Node::Look { body, .. }
        | Node::Repeat { body, .. }
        | Node::Modified { body, .. } => resolve_names(body, names),
        Node::Seq(nodes) | Node::Alt(nodes) => {
            for child in nodes {
                resolve_names(child, names)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// One item of a class before it is combined into a range.
enum ClassAtom {
    Char(u32),
    Item(SetItem),
}

struct Parser<'a> {
    chars: &'a [u32],
    pos: usize,
    unicode: bool,
    unicode_sets: bool,
    /// The `i` modifier where the parser is.
    ignore_case: bool,
    groups: usize,
    total_groups: usize,
    names: Vec<NamedGroup>,
    /// The place in `names` of the last group of each name.
    last_named: HashMap<String, usize>,
    /// Whether a group with a name is anywhere in the pattern, once that is known.
    any_named: Option<bool>,
    /// The alternatives enclosing the current position, outermost first.
    path: Vec<(usize, usize)>,
    /// The disjunctions parsed so far, which number them.
    disjunctions: usize,
    nesting: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u32> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u32> {
        self.chars.get(self.pos + offset).copied()
    }

    fn next(&mut self) -> Option<u32> {
        let value = self.peek();
        if value.is_some() {
            self.pos += 1;
        }
        value
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(u32::from(expected)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn disjunction(&mut self) -> Result<Node, String> {
        if self.nesting >= MAX_PARSE_NESTING {
            return Err(NESTING_ERROR.to_string());
        }
        self.nesting += 1;
        let result = self.disjunction_inner();
        self.nesting -= 1;
        result
    }

    fn disjunction_inner(&mut self) -> Result<Node, String> {
        let id = self.disjunctions;
        self.disjunctions += 1;
        let mut alternatives = Vec::new();
        loop {
            self.path.push((id, alternatives.len()));
            let alternative = self.alternative();
            self.path.pop();
            alternatives.push(alternative?);
            if !self.eat('|') {
                break;
            }
        }
        Ok(if alternatives.len() == 1 {
            alternatives.remove(0)
        } else {
            Node::Alt(alternatives)
        })
    }

    fn alternative(&mut self) -> Result<Node, String> {
        let mut terms = Vec::new();
        while let Some(value) = self.peek() {
            if value == u32::from('|') || value == u32::from(')') {
                break;
            }
            terms.push(self.term()?);
        }
        Ok(match terms.len() {
            0 => Node::Empty,
            1 => terms.remove(0),
            _ => Node::Seq(terms),
        })
    }

    fn term(&mut self) -> Result<Node, String> {
        let first_group = self.groups + 1;
        let (atom, quantifiable) = match self.peek() {
            Some(0x5E) => {
                self.pos += 1;
                (Node::LineStart, false)
            }
            Some(0x24) => {
                self.pos += 1;
                (Node::LineEnd, false)
            }
            Some(0x5C) if matches!(self.peek_at(1), Some(0x62 | 0x42)) => {
                let negated = self.peek_at(1) == Some(0x42);
                self.pos += 2;
                (Node::WordBoundary(negated), false)
            }
            Some(0x5C) if self.unicode && matches!(self.peek_at(1), Some(0x41 | 0x5A | 0x7A)) => {
                let node = match self.peek_at(1) {
                    Some(0x41) => Node::BufferStart,
                    Some(0x5A) => Node::BufferEndLine,
                    _ => Node::BufferEnd,
                };
                self.pos += 2;
                (node, false)
            }
            Some(0x28) if self.peek_at(1) == Some(0x3F) => {
                let kind = self.peek_at(2);
                let behind = kind == Some(0x3C) && matches!(self.peek_at(3), Some(0x3D | 0x21));
                let lookahead = matches!(kind, Some(0x3D | 0x21));
                if lookahead || behind {
                    let negated_at = if behind { 3 } else { 2 };
                    let negated = self.peek_at(negated_at) == Some(0x21);
                    self.pos += if behind { 4 } else { 3 };
                    let body = self.disjunction()?;
                    self.expect_close()?;
                    let node = Node::Look {
                        behind,
                        negated,
                        body: Box::new(body),
                    };
                    // Annex B lets a lookahead take a quantifier outside unicode mode.
                    (node, !behind && !self.unicode)
                } else {
                    (self.atom()?, true)
                }
            }
            _ => (self.atom()?, true),
        };
        if !quantifiable {
            if matches!(self.peek(), Some(0x2A | 0x2B | 0x3F)) {
                return Err("Nothing to repeat".to_string());
            }
            return Ok(atom);
        }
        let (min, max) = match self.peek() {
            Some(0x2A) => {
                self.pos += 1;
                (0, None)
            }
            Some(0x2B) => {
                self.pos += 1;
                (1, None)
            }
            Some(0x3F) => {
                self.pos += 1;
                (0, Some(1))
            }
            Some(0x7B) => match self.braces()? {
                Some(bounds) => bounds,
                None => return Ok(atom),
            },
            _ => return Ok(atom),
        };
        if let Some(max) = max {
            if min > max {
                return Err("numbers out of order in {} quantifier".to_string());
            }
        }
        let greedy = !self.eat('?');
        Ok(Node::Repeat {
            body: Box::new(atom),
            min,
            max,
            greedy,
            first: first_group,
            end: self.groups + 1,
        })
    }

    /// Parses `{n}`, `{n,}` or `{n,m}` at the current position. Outside unicode mode a brace that
    /// does not form a quantifier is a literal, so the result is `None` with nothing consumed.
    fn braces(&mut self) -> Result<Option<(u32, Option<u32>)>, String> {
        let start = self.pos;
        self.pos += 1;
        let min = self.number();
        let Some(min) = min else {
            self.pos = start;
            return self.literal_brace();
        };
        let max = if self.eat(',') {
            if self.peek() == Some(0x7D) {
                None
            } else {
                match self.number() {
                    Some(max) => Some(max),
                    None => {
                        self.pos = start;
                        return self.literal_brace();
                    }
                }
            }
        } else {
            Some(min)
        };
        if !self.eat('}') {
            self.pos = start;
            return self.literal_brace();
        }
        Ok(Some((min, max)))
    }

    /// Outside unicode mode `{` is a literal when no quantifier follows; in unicode mode it is an
    /// error. Returns `None` so the caller keeps the brace as an atom on the next pass.
    fn literal_brace(&mut self) -> Result<Option<(u32, Option<u32>)>, String> {
        if self.unicode {
            Err("Incomplete quantifier".to_string())
        } else {
            Ok(None)
        }
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(digit) = self.peek().and_then(decimal_value) {
            value = value.saturating_mul(10).saturating_add(digit);
            self.pos += 1;
        }
        (self.pos > start).then_some(value)
    }

    fn expect_close(&mut self) -> Result<(), String> {
        if self.eat(')') {
            Ok(())
        } else {
            Err("Unterminated group".to_string())
        }
    }

    /// Whether the text after a `{` that was just read is a braced quantifier, `n}`, `n,}` or
    /// `n,m}`. Annex B refuses such a text where an atom is expected, unlike a lone `{`.
    fn at_braced_quantifier(&self) -> bool {
        let digit = |offset: usize| {
            self.peek_at(offset)
                .is_some_and(|value| (0x30..=0x39).contains(&value))
        };
        let mut offset = 0;
        if !digit(offset) {
            return false;
        }
        while digit(offset) {
            offset += 1;
        }
        if self.peek_at(offset) == Some(u32::from(',')) {
            offset += 1;
            while digit(offset) {
                offset += 1;
            }
        }
        self.peek_at(offset) == Some(u32::from('}'))
    }

    fn atom(&mut self) -> Result<Node, String> {
        let Some(value) = self.next() else {
            return Err("Unexpected end of pattern".to_string());
        };
        match char::from_u32(value).unwrap_or('\u{FFFD}') {
            '.' => Ok(Node::Any),
            '(' => self.group(),
            '[' if self.unicode_sets => Ok(Node::Class(Box::new(self.class_v()?))),
            '[' => Ok(Node::Set(self.class()?)),
            '\\' => self.atom_escape(),
            '*' | '+' | '?' => Err("Nothing to repeat".to_string()),
            '{' => {
                if self.unicode {
                    Err("Lone quantifier brackets".to_string())
                } else if self.at_braced_quantifier() {
                    Err("Nothing to repeat".to_string())
                } else {
                    Ok(Node::Char(value))
                }
            }
            '}' | ']' if self.unicode => Err("Lone quantifier brackets".to_string()),
            _ => Ok(Node::Char(value)),
        }
    }

    /// Reads a modifier group after `(?`, as in `(?i-s:`: the modifiers to turn on, then `-` and the
    /// modifiers to turn off. Each modifier appears at most once, and none is both turned on and
    /// off.
    fn modifier_group(&mut self) -> Result<Node, String> {
        // The modifiers are `i`, `m` and `s`, in that order.
        let mut on = [false; 3];
        let mut off = [false; 3];
        let mut removing = false;
        loop {
            if self.eat('-') {
                if removing {
                    return Err("Invalid regular expression modifiers".to_string());
                }
                removing = true;
                continue;
            }
            let index = match self.peek() {
                Some(0x69) => 0,
                Some(0x6D) => 1,
                Some(0x73) => 2,
                _ => break,
            };
            self.pos += 1;
            let slot = if removing {
                &mut off[index]
            } else {
                &mut on[index]
            };
            if *slot {
                return Err("Repeated regular expression modifier".to_string());
            }
            *slot = true;
        }
        if !self.eat(':') {
            return Err("Invalid group".to_string());
        }
        if on.iter().zip(&off).any(|(on, off)| *on && *off) {
            return Err("A regular expression modifier is both turned on and off".to_string());
        }
        if !on.contains(&true) && !off.contains(&true) {
            return Err("A regular expression modifier group changes no modifier".to_string());
        }
        let ignore_case = change(on[0], off[0]);
        let outer = self.ignore_case;
        self.ignore_case = ignore_case.unwrap_or(outer);
        let body = self.disjunction()?;
        self.ignore_case = outer;
        self.expect_close()?;
        Ok(Node::Modified {
            ignore_case,
            multiline: change(on[1], off[1]),
            dot_all: change(on[2], off[2]),
            body: Box::new(body),
        })
    }

    fn group(&mut self) -> Result<Node, String> {
        if self.eat('?') {
            if self.eat(':') {
                let body = self.disjunction()?;
                self.expect_close()?;
                return Ok(body);
            }
            if self.eat('<') {
                let name = self.group_name()?;
                self.groups += 1;
                let index = self.groups;
                let path = self.path.clone();
                // When the last group of the name may share it, the ones before it may too: they
                // are in alternatives that come before that of the last one.
                let last = self.last_named.insert(name.clone(), self.names.len());
                let last = last.and_then(|last| self.names.get(last));
                if last.is_some_and(|last| !may_share_name(&last.path, &path)) {
                    return Err("Duplicate capture group name".to_string());
                }
                self.names.push(NamedGroup { name, index, path });
                let body = self.disjunction()?;
                self.expect_close()?;
                return Ok(Node::Group {
                    index,
                    body: Box::new(body),
                });
            }
            if matches!(self.peek(), Some(0x69 | 0x6D | 0x73 | 0x2D)) {
                return self.modifier_group();
            }
            return Err("Invalid group".to_string());
        }
        self.groups += 1;
        let index = self.groups;
        let body = self.disjunction()?;
        self.expect_close()?;
        Ok(Node::Group {
            index,
            body: Box::new(body),
        })
    }

    /// A `\u` escape in a group name. Braces and a surrogate pair are allowed in every mode.
    fn name_escape(&mut self) -> Result<u32, String> {
        if !self.eat('u') {
            return Err("Invalid capture group name".to_string());
        }
        if self.eat('{') {
            let mut value: u32 = 0;
            let mut digits = 0;
            while let Some(digit) = self.peek().and_then(hex_value) {
                value = value.saturating_mul(16).saturating_add(digit);
                self.pos += 1;
                digits += 1;
            }
            if digits == 0 || !self.eat('}') || value > 0x10FFFF {
                return Err("Invalid capture group name".to_string());
            }
            return Ok(value);
        }
        let value = self.hex4()?;
        if (0xD800..0xDC00).contains(&value)
            && self.peek() == Some(u32::from('\\'))
            && self.peek_at(1) == Some(u32::from('u'))
        {
            let saved = self.pos;
            self.pos += 2;
            match self.hex4() {
                Ok(trail) if (0xDC00..0xE000).contains(&trail) => {
                    return Ok(0x10000 + ((value - 0xD800) << 10) + (trail - 0xDC00));
                }
                _ => self.pos = saved,
            }
        }
        Ok(value)
    }

    /// Four hexadecimal digits, read as one code unit.
    fn hex4(&mut self) -> Result<u32, String> {
        let mut value = 0;
        for offset in 0..4 {
            match self.peek_at(offset).and_then(hex_value) {
                Some(digit) => value = value * 16 + digit,
                None => return Err("Invalid capture group name".to_string()),
            }
        }
        self.pos += 4;
        Ok(value)
    }

    /// Reads `name>` after `(?<` or `\k<`.
    fn group_name(&mut self) -> Result<String, String> {
        let mut name = String::new();
        loop {
            let Some(value) = self.next() else {
                return Err("Invalid capture group name".to_string());
            };
            if value == u32::from('>') {
                break;
            }
            let code = if value == u32::from('\\') {
                self.name_escape()?
            } else if (0xD800..0xDC00).contains(&value)
                && self
                    .peek()
                    .is_some_and(|low| (0xDC00..0xE000).contains(&low))
            {
                // A raw surrogate pair in the source is one code point of the name.
                let low = self.next().unwrap_or(0);
                0x10000 + ((value - 0xD800) << 10) + (low - 0xDC00)
            } else {
                value
            };
            let Some(character) = char::from_u32(code) else {
                return Err("Invalid capture group name".to_string());
            };
            let valid = if name.is_empty() {
                is_id_start(code)
            } else {
                is_id_part(code)
            };
            if !valid {
                return Err("Invalid capture group name".to_string());
            }
            name.push(character);
        }
        if name.is_empty() {
            return Err("Invalid capture group name".to_string());
        }
        Ok(name)
    }

    fn atom_escape(&mut self) -> Result<Node, String> {
        let Some(value) = self.next() else {
            return Err("\\ at end of pattern".to_string());
        };
        let character = char::from_u32(value).unwrap_or('\u{FFFD}');
        match character {
            'd' => Ok(set_of(SetItem::Digit(false))),
            'D' => Ok(set_of(SetItem::Digit(true))),
            'w' => Ok(set_of(SetItem::Word(false))),
            'W' => Ok(set_of(SetItem::Word(true))),
            's' => Ok(set_of(SetItem::Space(false))),
            'S' => Ok(set_of(SetItem::Space(true))),
            'p' | 'P' if self.unicode_sets => {
                Ok(Node::Class(Box::new(self.property_v(character == 'P')?)))
            }
            'p' | 'P' if self.unicode => Ok(set_of(self.property(character == 'P')?)),
            '1'..='9' => {
                self.pos -= 1;
                let start = self.pos;
                let number = self.number().unwrap_or(0) as usize;
                if number <= self.total_groups {
                    return Ok(Node::BackRef(number));
                }
                if self.unicode {
                    return Err("Invalid escape".to_string());
                }
                // Outside unicode mode an unmatched \N is an octal escape or an identity escape.
                self.pos = start;
                Ok(Node::Char(self.legacy_octal()))
            }
            'k' if self.unicode || !self.names.is_empty() || self.has_named_group() => {
                if !self.eat('<') {
                    return Err("Invalid named reference".to_string());
                }
                Ok(Node::NamedRef(self.group_name()?))
            }
            _ => {
                self.pos -= 1;
                Ok(Node::Char(self.character_escape(false)?))
            }
        }
    }

    /// Reads the `{name}` of a `\p` or `\P` escape, whose letter is already consumed.
    fn property(&mut self, negated: bool) -> Result<SetItem, String> {
        let text = self.property_name()?;
        let ranges = property_ranges(&text).ok_or_else(|| "Invalid property name".to_string())?;
        Ok(SetItem::Property { ranges, negated })
    }

    /// A `\p` or `\P` escape of a `v`-flag pattern, whose letter is already consumed. Its name may
    /// also be a property of strings, which `\P` cannot negate.
    fn property_v(&mut self, negated: bool) -> Result<ClassV, String> {
        let text = self.property_name()?;
        if let Some(class) = sequence_class(&text) {
            if negated {
                return Err("Invalid property name".to_string());
            }
            return Ok(class);
        }
        let ranges = property_ranges(&text).ok_or_else(|| "Invalid property name".to_string())?;
        Ok(ClassV::items(vec![SetItem::Property { ranges, negated }]))
    }

    /// The `name` of a `\p{name}` escape, braces included.
    fn property_name(&mut self) -> Result<String, String> {
        if !self.eat('{') {
            return Err("Invalid property name".to_string());
        }
        let mut text = String::new();
        loop {
            let Some(value) = self.next() else {
                return Err("Invalid property name".to_string());
            };
            if value == u32::from('}') {
                break;
            }
            match char::from_u32(value) {
                Some(character)
                    if character.is_ascii_alphanumeric() || matches!(character, '_' | '=') =>
                {
                    text.push(character);
                }
                _ => return Err("Invalid property name".to_string()),
            }
        }
        Ok(text)
    }

    /// A class of the `v` flag, whose `[` is consumed. A negated class takes the complement of its
    /// set, which can have no strings.
    fn class_v(&mut self) -> Result<ClassV, String> {
        if self.nesting >= MAX_PARSE_NESTING {
            return Err(NESTING_ERROR.to_string());
        }
        self.nesting += 1;
        let result = self.class_v_inner();
        self.nesting -= 1;
        result
    }

    fn class_v_inner(&mut self) -> Result<ClassV, String> {
        let negated = self.eat('^');
        let mut class = self.class_v_body()?;
        class.tidy();
        if negated {
            if !class.strings.is_empty() {
                return Err("Negated character class may contain strings".to_string());
            }
            class.chars = CharSet::Difference(
                Box::new(CharSet::Items(vec![SetItem::Range(0, MAX_CODE_POINT)])),
                Box::new(class.chars),
            );
        }
        Ok(class)
    }

    /// The contents of a `v` class up to and including its `]`. Either a union of elements, or one
    /// operand with `&&` or `--` operators, each with one operand after it.
    fn class_v_body(&mut self) -> Result<ClassV, String> {
        if self.eat(']') {
            return Ok(ClassV::empty());
        }
        let (mut class, is_range) = self.class_v_element()?;
        if self.at_pair('&', '&') || self.at_pair('-', '-') {
            if is_range {
                return Err("Invalid set operation in character class".to_string());
            }
            let intersection = self.at_pair('&', '&');
            let (first, second) = if intersection { ('&', '&') } else { ('-', '-') };
            while self.at_pair(first, second) {
                self.pos += 2;
                let (operand, _) = self.class_v_operand()?;
                class = if intersection {
                    class.intersection(operand)
                } else {
                    class.difference(operand)
                };
            }
            if !self.eat(']') {
                return Err("Invalid set operation in character class".to_string());
            }
            return Ok(class);
        }
        while !self.eat(']') {
            if self.peek().is_none() {
                return Err("Unterminated character class".to_string());
            }
            if self.at_pair('&', '&') || self.at_pair('-', '-') {
                return Err("Invalid set operation in character class".to_string());
            }
            let (element, _) = self.class_v_element()?;
            class.add(element);
        }
        Ok(class)
    }

    /// One element of a `v` class: a range of two characters, or one operand. The flag tells
    /// which, since a range cannot be the first operand of an operator.
    fn class_v_element(&mut self) -> Result<(ClassV, bool), String> {
        let (class, single) = self.class_v_operand()?;
        let Some(low) = single else {
            return Ok((class, false));
        };
        if self.peek() == Some(u32::from('-')) && self.peek_at(1) != Some(u32::from('-')) {
            self.pos += 1;
            let (_, high) = self.class_v_operand()?;
            let Some(high) = high else {
                return Err("Invalid character class range".to_string());
            };
            if low > high {
                return Err("Range out of order in character class".to_string());
            }
            return Ok((ClassV::items(vec![SetItem::Range(low, high)]), true));
        }
        Ok((class, false))
    }

    /// One operand of a `v` class: a nested class, an escape, or a character. A character operand
    /// also returns its code point.
    fn class_v_operand(&mut self) -> Result<(ClassV, Option<u32>), String> {
        let Some(value) = self.peek() else {
            return Err("Unterminated character class".to_string());
        };
        if value == u32::from('[') {
            self.pos += 1;
            return Ok((self.class_v()?, None));
        }
        if value == u32::from('\\') {
            self.pos += 1;
            return self.class_v_escape();
        }
        let character = self.class_v_character()?;
        Ok((ClassV::single(character), Some(character)))
    }

    /// A character of a `v` class, which must not be a syntax character or repeat a reserved
    /// punctuator.
    fn class_v_character(&mut self) -> Result<u32, String> {
        let Some(value) = self.next() else {
            return Err("Unterminated character class".to_string());
        };
        let Some(character) = char::from_u32(value) else {
            return Ok(value);
        };
        if CLASS_SET_SYNTAX.contains(&character) {
            return Err("Invalid character in character class".to_string());
        }
        if CLASS_SET_DOUBLE.contains(&character) && self.peek() == Some(value) {
            return Err("Invalid set operation in character class".to_string());
        }
        Ok(value)
    }

    /// An escape of a `v` class, whose backslash is consumed.
    fn class_v_escape(&mut self) -> Result<(ClassV, Option<u32>), String> {
        let Some(value) = self.peek() else {
            return Err("\\ at end of pattern".to_string());
        };
        let character = char::from_u32(value).unwrap_or('\u{FFFD}');
        let item = match character {
            'd' => Some(SetItem::Digit(false)),
            'D' => Some(SetItem::Digit(true)),
            'w' => Some(SetItem::Word(false)),
            'W' => Some(SetItem::Word(true)),
            's' => Some(SetItem::Space(false)),
            'S' => Some(SetItem::Space(true)),
            'p' | 'P' => {
                self.pos += 1;
                return Ok((self.property_v(character == 'P')?, None));
            }
            _ => None,
        };
        if let Some(item) = item {
            self.pos += 1;
            return Ok((ClassV::items(vec![item]), None));
        }
        if character == 'q' {
            self.pos += 1;
            return Ok((self.class_strings()?, None));
        }
        let code = if char::from_u32(value).is_some_and(|c| CLASS_SET_ESCAPABLE.contains(c)) {
            self.pos += 1;
            value
        } else if character == 'b' {
            self.pos += 1;
            0x08
        } else {
            self.character_escape(true)?
        };
        Ok((ClassV::single(code), Some(code)))
    }

    /// The strings of a `\q{...}` escape, whose `q` is consumed. A string of one code point is a
    /// character of the class.
    fn class_strings(&mut self) -> Result<ClassV, String> {
        if !self.eat('{') {
            return Err("Invalid escape in character class".to_string());
        }
        let mut class = ClassV::empty();
        let mut current = Vec::new();
        loop {
            let Some(value) = self.peek() else {
                return Err("Unterminated character class".to_string());
            };
            if value == u32::from('}') || value == u32::from('|') {
                self.pos += 1;
                if current.len() == 1 {
                    class.add(ClassV::single(current[0]));
                } else {
                    class.strings.push(std::mem::take(&mut current));
                }
                current.clear();
                if value == u32::from('}') {
                    class.tidy();
                    return Ok(class);
                }
                continue;
            }
            let code = if self.eat('\\') {
                match self.class_v_escape()? {
                    (_, Some(code)) => code,
                    _ => return Err("Invalid escape in character class".to_string()),
                }
            } else {
                self.class_v_character()?
            };
            // MaybeSimpleCaseFolding, so that set operations see equal strings as such.
            current.push(if self.ignore_case {
                canonicalize(code, true)
            } else {
                code
            });
        }
    }

    /// Whether the next two units are `first` and `second`.
    fn at_pair(&self, first: char, second: char) -> bool {
        self.peek() == Some(u32::from(first)) && self.peek_at(1) == Some(u32::from(second))
    }

    /// Whether the pattern has a GroupName `(?<name>`, which makes `\\k` a named reference even
    /// without the `u` flag (Annex B.1.2). Lookbehinds, escaped characters and class contents
    /// do not count.
    fn has_named_group(&mut self) -> bool {
        if let Some(known) = self.any_named {
            return known;
        }
        let found = self.find_named_group();
        self.any_named = Some(found);
        found
    }

    fn find_named_group(&self) -> bool {
        let chars = &self.chars;
        let mut index = 0;
        let mut in_class = false;
        while index < chars.len() {
            match chars[index] {
                0x5C => index += 1,
                0x5B => in_class = true,
                0x5D => in_class = false,
                0x28 if !in_class
                    && chars.get(index + 1) == Some(&0x3F)
                    && chars.get(index + 2) == Some(&0x3C)
                    && !matches!(chars.get(index + 3), Some(0x3D | 0x21)) =>
                {
                    return true;
                }
                _ => {}
            }
            index += 1;
        }
        false
    }

    /// A legacy octal escape: up to three octal digits with a value of at most 0o377.
    fn legacy_octal(&mut self) -> u32 {
        let mut value = 0;
        let mut digits = 0;
        while digits < 3 {
            let Some(digit) = self.peek().and_then(octal_value) else {
                break;
            };
            if value * 8 + digit > 0o377 {
                break;
            }
            value = value * 8 + digit;
            self.pos += 1;
            digits += 1;
        }
        if digits == 0 {
            // Identity escape of an 8 or 9.
            let value = self.next().unwrap_or(0);
            return value;
        }
        value
    }

    /// A character escape, after the backslash has been consumed and `self.pos` points at its
    /// letter. Inside a class `\b` is backspace.
    fn character_escape(&mut self, in_class: bool) -> Result<u32, String> {
        let Some(value) = self.next() else {
            return Err("\\ at end of pattern".to_string());
        };
        let character = char::from_u32(value).unwrap_or('\u{FFFD}');
        Ok(match character {
            'f' => 0x0C,
            'n' => 0x0A,
            'r' => 0x0D,
            't' => 0x09,
            'v' => 0x0B,
            'b' if in_class => 0x08,
            '-' if in_class => u32::from('-'),
            '0' if self.peek().and_then(decimal_value).is_none() => 0,
            'c' => match self.peek().and_then(ascii_letter) {
                Some(letter) => {
                    self.pos += 1;
                    letter % 32
                }
                // Annex B ClassControlLetter: in a class, a digit or `_` also names a control
                // character.
                None if in_class
                    && !self.unicode
                    && self.peek().is_some_and(|unit| {
                        unit == u32::from('_') || decimal_value(unit).is_some()
                    }) =>
                {
                    let unit = self.next().unwrap_or(0);
                    unit % 32
                }
                None if self.unicode => return Err("Invalid unicode escape".to_string()),
                None => {
                    // Annex B reads the backslash as a literal and the `c` as its own character.
                    self.pos -= 1;
                    u32::from('\\')
                }
            },
            'x' => match (
                self.peek().and_then(hex_value),
                self.peek_at(1).and_then(hex_value),
            ) {
                (Some(high), Some(low)) => {
                    self.pos += 2;
                    high * 16 + low
                }
                _ if self.unicode => return Err("Invalid escape".to_string()),
                _ => u32::from('x'),
            },
            'u' => self.unicode_escape()?,
            '0'..='7' if !self.unicode => {
                self.pos -= 1;
                self.legacy_octal()
            }
            _ => {
                if self.unicode && !is_syntax_character(value) && value != u32::from('/') {
                    return Err("Invalid escape".to_string());
                }
                value
            }
        })
    }

    fn unicode_escape(&mut self) -> Result<u32, String> {
        if self.unicode && self.eat('{') {
            let mut value: u32 = 0;
            let mut digits = 0;
            while let Some(digit) = self.peek().and_then(hex_value) {
                value = value.saturating_mul(16).saturating_add(digit);
                self.pos += 1;
                digits += 1;
            }
            if digits == 0 || !self.eat('}') || value > 0x10FFFF {
                return Err("Invalid Unicode escape".to_string());
            }
            return Ok(value);
        }
        let mut value = 0;
        for offset in 0..4 {
            match self.peek_at(offset).and_then(hex_value) {
                Some(digit) => value = value * 16 + digit,
                None if self.unicode => return Err("Invalid Unicode escape".to_string()),
                None => return Ok(u32::from('u')),
            }
        }
        self.pos += 4;
        // In unicode mode a lead surrogate escape followed by a trail escape is one code point.
        if self.unicode
            && (0xD800..0xDC00).contains(&value)
            && self.peek() == Some(u32::from('\\'))
            && self.peek_at(1) == Some(u32::from('u'))
        {
            let mut trail = 0;
            let mut complete = true;
            for offset in 0..4 {
                match self.peek_at(2 + offset).and_then(hex_value) {
                    Some(digit) => trail = trail * 16 + digit,
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete && (0xDC00..0xE000).contains(&trail) {
                self.pos += 6;
                return Ok(0x10000 + ((value - 0xD800) << 10) + (trail - 0xDC00));
            }
        }
        Ok(value)
    }

    fn class(&mut self) -> Result<Set, String> {
        let negated = self.eat('^');
        let mut items = Vec::new();
        loop {
            let Some(value) = self.peek() else {
                return Err("Unterminated character class".to_string());
            };
            if value == u32::from(']') {
                self.pos += 1;
                break;
            }
            let first = self.class_atom()?;
            let is_range = self.peek() == Some(u32::from('-'))
                && self.peek_at(1).is_some_and(|next| next != u32::from(']'));
            if !is_range {
                push_class_atom(&mut items, first);
                continue;
            }
            self.pos += 1;
            let second = self.class_atom()?;
            match (first, second) {
                (ClassAtom::Char(low), ClassAtom::Char(high)) => {
                    if low > high {
                        return Err("Range out of order in character class".to_string());
                    }
                    items.push(SetItem::Range(low, high));
                }
                (first, second) => {
                    if self.unicode {
                        return Err("Invalid character class".to_string());
                    }
                    push_class_atom(&mut items, first);
                    items.push(SetItem::Range(u32::from('-'), u32::from('-')));
                    push_class_atom(&mut items, second);
                }
            }
        }
        Ok(Set { negated, items })
    }

    fn class_item(&mut self, item: SetItem) -> ClassAtom {
        self.pos += 1;
        ClassAtom::Item(item)
    }

    fn class_atom(&mut self) -> Result<ClassAtom, String> {
        let Some(value) = self.next() else {
            return Err("Unterminated character class".to_string());
        };
        if value != u32::from('\\') {
            return Ok(ClassAtom::Char(value));
        }
        let Some(escape) = self.peek() else {
            return Err("\\ at end of pattern".to_string());
        };
        let character = char::from_u32(escape).unwrap_or('\u{FFFD}');
        // The escape letter is consumed by the arms below that read it themselves.
        Ok(match character {
            'd' => self.class_item(SetItem::Digit(false)),
            'D' => self.class_item(SetItem::Digit(true)),
            'w' => self.class_item(SetItem::Word(false)),
            'W' => self.class_item(SetItem::Word(true)),
            's' => self.class_item(SetItem::Space(false)),
            'S' => self.class_item(SetItem::Space(true)),
            'p' | 'P' if self.unicode => {
                self.pos += 1;
                ClassAtom::Item(self.property(character == 'P')?)
            }
            '0'..='7' if !self.unicode => ClassAtom::Char(self.legacy_octal()),
            _ => ClassAtom::Char(self.character_escape(true)?),
        })
    }
}

fn set_of(item: SetItem) -> Node {
    Node::Set(Set {
        negated: false,
        items: vec![item],
    })
}

fn push_class_atom(items: &mut Vec<SetItem>, atom: ClassAtom) {
    match atom {
        ClassAtom::Char(value) => items.push(SetItem::Range(value, value)),
        ClassAtom::Item(item) => items.push(item),
    }
}

fn decimal_value(value: u32) -> Option<u32> {
    char::from_u32(value)?.to_digit(10)
}

fn octal_value(value: u32) -> Option<u32> {
    char::from_u32(value)?.to_digit(8)
}

fn hex_value(value: u32) -> Option<u32> {
    char::from_u32(value)?.to_digit(16)
}

fn ascii_letter(value: u32) -> Option<u32> {
    let character = char::from_u32(value)?;
    character
        .is_ascii_alphabetic()
        .then_some(u32::from(character) & 0x7F)
}

fn is_syntax_character(value: u32) -> bool {
    char::from_u32(value).is_some_and(|character| "^$\\.*+?()[]{}|".contains(character))
}

/// Whether a code unit or code point is a line terminator.
#[must_use]
pub fn is_line_terminator(value: u32) -> bool {
    matches!(value, 0x0A | 0x0D | 0x2028 | 0x2029)
}

/// Whether a code unit or code point is a WhiteSpace or LineTerminator character.
#[must_use]
pub fn is_space(value: u32) -> bool {
    matches!(
        value,
        0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000
            ..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF
    )
}

fn is_word(value: u32) -> bool {
    matches!(value, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x5F)
}

/// Whether `value` is a word character for `\w` and `\b`. When `folds` is set (`i` with `u` or `v`),
/// U+017F and U+212A are too, since their simple case folding is an ASCII letter.
pub(crate) fn is_word_char(value: u32, folds: bool) -> bool {
    is_word(value) || (folds && matches!(value, 0x017F | 0x212A))
}

/// The simple case folding of a character whose folding is not its single lower case, such as
/// U+017F (LATIN SMALL LETTER LONG S), which folds to `s` although its lower case is itself, or a
/// Cherokee letter, which folds to its capital. Unicode mode needs this table.
fn simple_fold_exception(value: u32) -> Option<u32> {
    Some(match value {
        0x00B5 => 0x03BC,
        // Cherokee folds to its capital letters, the reverse of its lower case.
        0x13A0..=0x13F5 => value,
        0x13F8..=0x13FD => value - 8,
        0xAB70..=0xABBF => value - 0xAB70 + 0x13A0,
        0x1C80 => 0x0432,
        0x1C81 => 0x0434,
        0x1C82 => 0x043E,
        0x1C83 => 0x0441,
        0x1C84 | 0x1C85 => 0x0442,
        0x1C86 => 0x044A,
        0x1C87 => 0x0463,
        0x1C88 => 0xA64B,
        0x0345 | 0x1FBE => 0x03B9,
        0x017F => 0x0073,
        0x03C2 => 0x03C3,
        0x03D0 => 0x03B2,
        0x03D1 => 0x03B8,
        0x03D5 => 0x03C6,
        0x03D6 => 0x03C0,
        0x03F0 => 0x03BA,
        0x03F1 => 0x03C1,
        0x03F5 => 0x03B5,
        0x1E9B => 0x1E61,
        0x1FD3 => 0x0390,
        0xFB05 => 0xFB06,
        0x1FE3 => 0x03B0,
        _ => return None,
    })
}

/// The canonical form of a character for case-insensitive comparison: its upper case when that
/// is a single character.
fn canonicalize(value: u32, unicode: bool) -> u32 {
    if unicode {
        if let Some(folded) = simple_fold_exception(value) {
            return folded;
        }
        return crate::unicode_case::single_lower(value);
    }
    let mapped = crate::unicode_case::single_upper(value);
    // A non-ASCII character never folds to ASCII outside unicode mode.
    if value >= 0x80 && mapped < 0x80 {
        value
    } else {
        mapped
    }
}

/// The characters with the same canonical form as `value`, each after that form, when one of them
/// differs from it.
pub(crate) fn case_variants(value: u32, unicode: bool) -> &'static [(u32, u32)] {
    static VARIANTS: [OnceLock<Vec<(u32, u32)>>; 2] = [const { OnceLock::new() }; 2];
    let all = VARIANTS[usize::from(unicode)].get_or_init(|| {
        let mut all = Vec::new();
        for character in crate::unicode_case::changing() {
            let canonical = canonicalize(character, unicode);
            if canonical != character {
                all.extend([(canonical, character), (canonical, canonical)]);
            }
        }
        all.sort_unstable();
        all.dedup();
        all
    });
    let canonical = canonicalize(value, unicode);
    let start = all.partition_point(|&(form, _)| form < canonical);
    let length = all[start..]
        .iter()
        .take_while(|&&(form, _)| form == canonical);
    &all[start..start + length.count()]
}

/// Whether two characters are equal when case is ignored.
pub(crate) fn same_char(left: u32, right: u32, unicode: bool) -> bool {
    left == right || canonicalize(left, unicode) == canonicalize(right, unicode)
}

/// The value a modifier group sets a flag to, or `None` when the group leaves the flag alone.
fn change(on: bool, off: bool) -> Option<bool> {
    if on {
        Some(true)
    } else if off {
        Some(false)
    } else {
        None
    }
}

pub(crate) fn item_matches(item: SetItem, value: u32, folds: bool) -> bool {
    match item {
        SetItem::Range(low, high) => (low..=high).contains(&value),
        SetItem::Digit(negated) => ((0x30..=0x39).contains(&value)) != negated,
        SetItem::Word(negated) => is_word_char(value, folds) != negated,
        SetItem::Space(negated) => is_space(value) != negated,
        SetItem::Property { ranges, negated } => {
            crate::unicode_property::contains(ranges, value) != negated
        }
    }
}

/// Whether `code` may start a capture group name: `$`, `_`, or an `ID_Start` character.
fn is_id_start(code: u32) -> bool {
    code == u32::from('$')
        || code == u32::from('_')
        || property_ranges("ID_Start")
            .is_some_and(|ranges| crate::unicode_property::contains(ranges, code))
}

/// Whether `code` may continue a capture group name: an `ID_Continue` character, `$`, ZWNJ or ZWJ,
/// or any start character.
fn is_id_part(code: u32) -> bool {
    is_id_start(code)
        || code == 0x200C
        || code == 0x200D
        || property_ranges("ID_Continue")
            .is_some_and(|ranges| crate::unicode_property::contains(ranges, code))
}

/// The code points of a property named in `\p{...}`: `Name=value` for a General_Category, Script
/// or Script_Extensions value, or a lone name, which is a binary property or a General_Category
/// value.
/// The class of the property of strings called `name`, or `None` when no such property has that
/// name: its strings of one code point as characters, and its longer strings longest first.
fn sequence_class(name: &str) -> Option<ClassV> {
    use crate::tables::unicode_sequence_data::SEQUENCE_PROPERTIES;
    let rgi = name == "RGI_Emoji";
    let mut tables = SEQUENCE_PROPERTIES
        .iter()
        .filter(|property| rgi || property.name == name)
        .peekable();
    tables.peek()?;
    let mut singles = Vec::new();
    let mut strings = Vec::new();
    for table in tables {
        let mut words = table.strings;
        while let Some((&length, rest)) = words.split_first() {
            let (string, after) = rest.split_at(length as usize);
            if let [single] = string {
                singles.push(*single);
            } else {
                strings.push(string.to_vec());
            }
            words = after;
        }
    }
    singles.sort_unstable();
    let mut items: Vec<SetItem> = Vec::new();
    for value in singles {
        match items.last_mut() {
            Some(SetItem::Range(_, high)) if *high + 1 == value => *high = value,
            _ => items.push(SetItem::Range(value, value)),
        }
    }
    strings.sort_by_key(|string| std::cmp::Reverse(string.len()));
    Some(ClassV {
        chars: CharSet::Items(items),
        strings,
    })
}

fn property_ranges(text: &str) -> Option<&'static [u32]> {
    match text.split_once('=') {
        Some(("General_Category" | "gc", value)) => GENERAL_CATEGORY.find(value),
        Some(("Script" | "sc", value)) => SCRIPT.find(value),
        Some(("Script_Extensions" | "scx", value)) => SCRIPT_EXTENSIONS.find(value),
        Some(_) => None,
        None => BINARY_PROPERTY
            .find(text)
            .or_else(|| GENERAL_CATEGORY.find(text)),
    }
}

#[cfg(test)]
mod unicode_set_operations_tests {
    use super::{CharSet, ClassV};

    fn set(values: impl IntoIterator<Item = u32>) -> ClassV {
        ClassV {
            chars: CharSet::Items(Vec::new()),
            strings: values.into_iter().map(|unit| vec![unit]).collect(),
        }
    }

    fn union(mut left: ClassV, right: ClassV) -> ClassV {
        left.add(right);
        left.tidy();
        left
    }

    fn sorted(mut set: ClassV) -> Vec<Vec<u32>> {
        set.strings.sort_unstable();
        set.strings
    }

    #[test]
    fn large_string_set_operations_match_mathematical_sets() {
        let left = set(0..32);
        let right = set(16..48);
        assert_eq!(
            sorted(union(left.clone(), right.clone())),
            sorted(set(0..48))
        );
        assert_eq!(
            sorted(left.clone().intersection(right.clone())),
            sorted(set(16..32))
        );
        assert_eq!(sorted(left.difference(right)), sorted(set(0..16)));
    }

    #[test]
    fn small_string_sets_still_preserve_deduplication() {
        let left = set([1, 2]);
        let right = set([2, 3]);
        assert_eq!(
            sorted(union(left.clone(), right.clone())),
            sorted(set([1, 2, 3]))
        );
        assert_eq!(
            sorted(left.clone().intersection(right.clone())),
            sorted(set([2]))
        );
        assert_eq!(sorted(left.difference(right)), sorted(set([1])));
    }
}

#[cfg(test)]
mod nesting_tests {
    use super::{Flags, NESTING_ERROR, Scratch, compile};
    use crate::string::JsStr;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// Runs `body` on a thread with the smallest stack the engine supports, so that the deepest
    /// accepted patterns are shown to compile, match and drop within it.
    fn on_small_stack(body: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(body)
            .expect("thread starts")
            .join()
            .expect("no stack overflow");
    }

    #[test]
    fn deeply_nested_capture_groups_are_rejected_without_stack_overflow() {
        let shallow = format!("{}x{}", "(".repeat(16), ")".repeat(16));
        assert!(compile(&units(&shallow), Flags::default()).is_ok());
        // Test262 S15.10.2.8_A3_T15 and _T16 nest 200 groups.
        on_small_stack(|| {
            for open in ["(", "(?:"] {
                let limit = format!("{}x{}", open.repeat(255), ")".repeat(255));
                let regex = compile(&units(&limit), Flags::default()).expect("at the limit");
                let found = regex.exec(
                    &JsStr::from_str_lossless("x"),
                    0,
                    false,
                    &mut Scratch::default(),
                    &mut |_| true,
                );
                assert!(matches!(found, Ok(Some(_))), "{open}");
            }
        });
        let deep = format!("{}x{}", "(".repeat(257), ")".repeat(257));
        assert_eq!(
            compile(&units(&deep), Flags::default()).unwrap_err(),
            NESTING_ERROR
        );
    }

    #[test]
    fn deeply_nested_unicode_set_classes_are_rejected_without_stack_overflow() {
        let flags = Flags {
            unicode_sets: true,
            ..Flags::default()
        };
        on_small_stack(move || {
            let limit = format!("{}x{}", "[".repeat(255), "]".repeat(255));
            let regex = compile(&units(&limit), flags).expect("at the limit");
            let found = regex.exec(
                &JsStr::from_str_lossless("x"),
                0,
                false,
                &mut Scratch::default(),
                &mut |_| true,
            );
            assert!(matches!(found, Ok(Some(_))));
        });
        let deep = format!("{}x{}", "[".repeat(257), "]".repeat(257));
        assert_eq!(compile(&units(&deep), flags).unwrap_err(), NESTING_ERROR);
    }
}

#[cfg(test)]
mod matcher_budget_tests {
    use super::{Flags, Scratch, TooComplex, compile};
    use crate::string::JsStr;

    #[test]
    fn backtracking_exhaustion_is_reported_instead_of_a_false_match() {
        let regex = compile(
            &"(a|aa)*b".encode_utf16().collect::<Vec<_>>(),
            Flags::default(),
        )
        .expect("regex");
        let input = JsStr::from_str_lossless(&"a".repeat(30));
        let mut units = 0;
        let result = regex.exec(&input, 0, true, &mut Scratch::default(), &mut |work| {
            units += work;
            units < 8192
        });
        assert_eq!(result, Err(TooComplex));
    }
}

#[cfg(test)]
mod anchored_literal_tests {
    use super::{Body, Flags, Scratch, TooComplex, compile};
    use crate::string::JsStr;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn a_literal_between_anchors_matches_as_its_program_does() {
        let plain = Flags::default();
        for flags in [
            plain,
            Flags {
                unicode: true,
                sticky: true,
                ..plain
            },
            Flags {
                has_indices: true,
                global: true,
                ..plain
            },
        ] {
            for literal in ["r123", "r123456789"] {
                let fast = compile(&units(&format!("^{literal}$")), flags).expect("pattern");
                assert!(!matches!(fast.body, Body::Program(_)));
                let general = compile(&units(&format!("^(?:{literal})$")), flags).expect("pattern");
                assert!(matches!(general.body, Body::Program(_)));
                assert!(fast.native_payload_bytes() < general.native_payload_bytes());
                for input in ["$", "$\n", "$x", "x$", "", "$\r\n", "$ሴ", "R123"] {
                    let input = JsStr::from_str_lossless(&input.replace('$', literal));
                    for (start, sticky) in [(0, false), (0, true), (1, false), (1, true)] {
                        let run = |pattern: &super::Compiled| {
                            pattern.exec(
                                &input,
                                start,
                                sticky,
                                &mut Scratch::default(),
                                &mut |_| true,
                            )
                        };
                        assert_eq!(
                            run(&fast),
                            run(&general),
                            "{literal} {input:?} {start} {sticky}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn case_and_lines_need_a_program() {
        for flags in ["i", "m"] {
            let flags = Flags::parse(&units(flags)).expect("flags");
            let compiled = compile(&units("^r123$"), flags).expect("pattern");
            assert!(matches!(compiled.body, Body::Program(_)));
        }
    }

    #[test]
    fn a_literal_still_polls_the_budget() {
        let fast = compile(&units("^abc$"), Flags::default()).expect("pattern");
        let input = JsStr::from_str_lossless("abc");
        let result = fast.exec(&input, 0, false, &mut Scratch::default(), &mut |_| false);
        assert_eq!(result, Err(TooComplex));
    }
}
