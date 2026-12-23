//! ECMAScript regular expressions: the pattern grammar and a backtracking matcher over UTF-16
//! code units. In unicode mode the matcher reads code points, so a surrogate pair is one
//! character.

use crate::unicode_property_data::{
    BINARY_PROPERTY, GENERAL_CATEGORY, Property, SCRIPT, SCRIPT_EXTENSIONS,
};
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
enum SetItem {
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
    fn complement(self) -> Option<Self> {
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
struct Set {
    negated: bool,
    items: Vec<SetItem>,
}

/// A class of the `v` flag: the code points it matches, and the strings of other than one code
/// point that it matches, longest first. A negated class has no strings.
#[derive(Clone, Debug)]
struct ClassV {
    chars: CharSet,
    strings: Vec<Vec<u32>>,
}

/// A set of code points, built by the set operations of a `v` class.
#[derive(Clone, Debug)]
enum CharSet {
    Items(Vec<SetItem>),
    Union(Vec<CharSet>),
    Intersection(Box<CharSet>, Box<CharSet>),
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

    fn union(self, other: Self) -> Self {
        let mut strings = self.strings;
        if strings.len().saturating_add(other.strings.len()) > 8 {
            // String-set union is set-valued, and the completed class sorts
            // matches by descending length. Sort/dedup in place instead of
            // comparing each incoming string with every previous one.
            strings.extend(other.strings);
            strings.sort_unstable();
            strings.dedup();
        } else {
            for string in other.strings {
                if !strings.contains(&string) {
                    strings.push(string);
                }
            }
        }
        Self {
            chars: CharSet::Union(vec![self.chars, other.chars]),
            strings,
        }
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
            chars: CharSet::Intersection(Box::new(self.chars), Box::new(other.chars)),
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
            chars: CharSet::Difference(Box::new(self.chars), Box::new(other.chars)),
        }
    }
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Char(u32),
    /// Compact non-/i, non-/m anchored literal program.
    AnchoredAscii(Vec<u8>),
    /// Eight or fewer ASCII units fit in the Node itself, avoiding a native
    /// allocation for the common short, unique anchored pattern.
    AnchoredShort {
        bytes: [u8; 8],
        len: u8,
    },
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
    NamedBackRef(Vec<usize>),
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
    root: Node,
    pub group_count: usize,
    /// The named groups in order of first appearance, each with the indices of its groups. A name
    /// may belong to several groups in different alternatives.
    pub names: Vec<(String, Vec<usize>)>,
    pub flags: Flags,
    /// Safe positive-match shortcut for simple ^ASCII$ patterns. Other inputs
    /// always fall back to the same general matcher.
    fast_anchored_ascii: bool,
}

/// Retained allocation bytes of a compiled matcher (not temporary parser
/// scratch). Traverse iteratively: repeated Unicode-set operations can create
/// a deep left spine without consuming regular-expression grouping depth.
fn add_allocated<T>(total: &mut usize, capacity: usize) -> Option<()> {
    *total = (*total).checked_add(capacity.checked_mul(core::mem::size_of::<T>())?)?;
    Some(())
}

impl Compiled {
    /// Size of the Rc allocation and all nested, owned variable-length data.
    /// The caller additionally charges RegExpEntry's source/flags buffers.
    /// Returns None on size overflow or failure to reserve traversal scratch.
    pub(crate) fn native_payload_bytes(&self) -> Option<usize> {
        enum Visit<'a> {
            Node(&'a Node),
            ClassSet(&'a CharSet),
        }
        let mut total =
            core::mem::size_of::<Compiled>().checked_add(2 * core::mem::size_of::<usize>())?;
        // The common ^ASCII$ shortcut owns a single flat Node::Seq with no
        // names, captures, class sets or nested buffers. Keep native memory
        // bookkeeping O(1) for the regexp_churn benchmark hot path.
        if self.fast_anchored_ascii {
            if matches!(&self.root, Node::AnchoredShort { .. }) {
                debug_assert!(self.names.is_empty());
                return Some(total);
            }
            if let Node::AnchoredAscii(literal) = &self.root {
                debug_assert!(self.names.is_empty());
                add_allocated::<u8>(&mut total, literal.capacity())?;
                return Some(total);
            }
            if let Node::Seq(nodes) = &self.root {
                debug_assert!(self.names.is_empty());
                debug_assert!(
                    nodes.iter().all(|node| matches!(
                        node,
                        Node::LineStart | Node::LineEnd | Node::Char(_)
                    ))
                );
                add_allocated::<Node>(&mut total, nodes.capacity())?;
                return Some(total);
            }
        }
        add_allocated::<(String, Vec<usize>)>(&mut total, self.names.capacity())?;
        for (name, indices) in &self.names {
            add_allocated::<u8>(&mut total, name.capacity())?;
            add_allocated::<usize>(&mut total, indices.capacity())?;
        }
        let mut pending = Vec::new();
        pending.try_reserve(1).ok()?;
        pending.push(Visit::Node(&self.root));
        while let Some(item) = pending.pop() {
            match item {
                Visit::Node(node) => match node {
                    Node::AnchoredShort { .. } => {}
                    Node::AnchoredAscii(literal) => {
                        add_allocated::<u8>(&mut total, literal.capacity())?;
                    }
                    Node::Set(set) => add_allocated::<SetItem>(&mut total, set.items.capacity())?,
                    Node::NamedRef(name) => {
                        add_allocated::<u8>(&mut total, name.capacity())?;
                    }
                    Node::NamedBackRef(indices) => {
                        add_allocated::<usize>(&mut total, indices.capacity())?;
                    }
                    Node::Seq(nodes) | Node::Alt(nodes) => {
                        add_allocated::<Node>(&mut total, nodes.capacity())?;
                        pending.try_reserve(nodes.len()).ok()?;
                        pending.extend(nodes.iter().map(Visit::Node));
                    }
                    Node::Group { body, .. }
                    | Node::Look { body, .. }
                    | Node::Modified { body, .. }
                    | Node::Repeat { body, .. } => {
                        add_allocated::<Node>(&mut total, 1)?;
                        pending.try_reserve(1).ok()?;
                        pending.push(Visit::Node(body));
                    }
                    Node::Class(class) => {
                        add_allocated::<ClassV>(&mut total, 1)?;
                        add_allocated::<Vec<u32>>(&mut total, class.strings.capacity())?;
                        for sequence in &class.strings {
                            add_allocated::<u32>(&mut total, sequence.capacity())?;
                        }
                        pending.try_reserve(1).ok()?;
                        pending.push(Visit::ClassSet(&class.chars));
                    }
                    Node::Empty
                    | Node::Char(_)
                    | Node::Any
                    | Node::LineStart
                    | Node::LineEnd
                    | Node::BufferStart
                    | Node::BufferEnd
                    | Node::BufferEndLine
                    | Node::WordBoundary(_)
                    | Node::BackRef(_) => {}
                },
                Visit::ClassSet(set) => match set {
                    CharSet::Items(items) => {
                        add_allocated::<SetItem>(&mut total, items.capacity())?;
                    }
                    CharSet::Union(children) => {
                        add_allocated::<CharSet>(&mut total, children.capacity())?;
                        pending.try_reserve(children.len()).ok()?;
                        pending.extend(children.iter().map(Visit::ClassSet));
                    }
                    CharSet::Intersection(left, right) | CharSet::Difference(left, right) => {
                        add_allocated::<CharSet>(&mut total, 2)?;
                        pending.try_reserve(2).ok()?;
                        pending.push(Visit::ClassSet(left));
                        pending.push(Visit::ClassSet(right));
                    }
                },
            }
        }
        Some(total)
    }
}

/// A successful match: the whole match and each capture, as code-unit ranges.
pub type Captures = Vec<Option<(usize, usize)>>;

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

fn anchored_ascii_nodes(pattern: &[u16]) -> Option<Vec<Node>> {
    if !anchored_ascii_eligible(pattern) {
        return None;
    }
    let mut nodes = Vec::new();
    nodes.try_reserve_exact(pattern.len()).ok()?;
    nodes.push(Node::LineStart);
    nodes.extend(
        pattern[1..pattern.len() - 1]
            .iter()
            .map(|&unit| Node::Char(u32::from(unit))),
    );
    nodes.push(Node::LineEnd);
    Some(nodes)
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
                root: Node::AnchoredShort {
                    bytes,
                    len: size as u8,
                },
                group_count: 0,
                names: Vec::new(),
                flags,
                fast_anchored_ascii: true,
            });
        }
        let mut literal = Vec::new();
        // On scratch-allocation refusal keep the prior compiler path rather
        // than converting an allocation failure into a JavaScript SyntaxError.
        if literal.try_reserve_exact(pattern.len() - 2).is_ok() {
            literal.extend(pattern[1..pattern.len() - 1].iter().map(|&unit| unit as u8));
            return Ok(Compiled {
                root: Node::AnchoredAscii(literal),
                group_count: 0,
                names: Vec::new(),
                flags,
                fast_anchored_ascii: true,
            });
        }
    }
    if let Some(nodes) = anchored_ascii_nodes(pattern) {
        return Ok(Compiled {
            root: Node::Seq(nodes),
            group_count: 0,
            names: Vec::new(),
            flags,
            fast_anchored_ascii: true,
        });
    }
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
    resolve_names(&mut root, &names)?;
    Ok(Compiled {
        root,
        group_count: parser.groups,
        names,
        flags,
        fast_anchored_ascii: false,
    })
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
    for group in groups {
        match names.iter_mut().find(|(known, _)| *known == group.name) {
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

fn resolve_names(node: &mut Node, names: &[(String, Vec<usize>)]) -> Result<(), String> {
    match node {
        Node::NamedRef(name) => {
            let indices = names
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, indices)| indices.clone())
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
                let clash = self
                    .names
                    .iter()
                    .any(|group| group.name == name && !may_share_name(&group.path, &path));
                if clash {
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
        class
            .strings
            .sort_by_key(|string| std::cmp::Reverse(string.len()));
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
            class = class.union(element);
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
                    class = class.union(ClassV::single(current[0]));
                } else if !class.strings.contains(&current) {
                    class.strings.push(std::mem::take(&mut current));
                }
                current.clear();
                if value == u32::from('}') {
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
    fn has_named_group(&self) -> bool {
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
fn is_word_char(value: u32, folds: bool) -> bool {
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
fn case_variants(value: u32, unicode: bool) -> &'static [(u32, u32)] {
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

/// The matcher state for one attempt at a match.
struct Matcher<'a> {
    input: &'a [u16],
    flags: Flags,
    caps: Captures,
    depth: usize,
    overflowed: bool,
    stack_base: usize,
    check: &'a mut dyn FnMut(u64) -> bool,
    pending_work: u64,
    total_work: u64,
    /// Whether the body being matched reads right to left, as a lookbehind body does.
    backward: bool,
}

/// A recursion limit beyond which an attempt cannot continue, which keeps long inputs from
/// exhausting the native stack.
const MAX_DEPTH: usize = 8_000;

/// The native stack the matcher may use. It stays well inside a 2 MiB thread stack, and it bounds
/// the matcher in builds whose frames are larger than release builds' frames.
const STACK_BUDGET: usize = 512 * 1024;
/// Check VM cancellation in batches, without a callback on every backtracking step.
const WORK_CHECK_INTERVAL: u64 = 4096;
/// Bound pathological backtracking even when the VM's default tick budget is large.
const MAX_REGEX_WORK: u64 = 16 * 1024 * 1024;

/// The address of a local in the current frame, which measures how much native stack is in use.
#[inline(never)]
fn stack_address() -> usize {
    let marker = 0u8;
    std::ptr::from_ref(&marker) as usize
}

/// The matcher reached `MAX_DEPTH`, so it cannot say whether the pattern matches. A repeat of a
/// group recurses once per iteration, and a long enough input reaches this limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooComplex;

impl Matcher<'_> {
    /// Records search/backtracking work, and periodically charges the VM's native-work budget.
    /// The hard bound also prevents exponential patterns from monopolizing a default runtime.
    fn charge_work(&mut self, units: u64) -> bool {
        if self.overflowed {
            return false;
        }
        self.total_work = self.total_work.saturating_add(units);
        if self.total_work > MAX_REGEX_WORK {
            self.overflowed = true;
            return false;
        }
        self.pending_work += units;
        if self.pending_work >= WORK_CHECK_INTERVAL {
            return self.flush_work();
        }
        true
    }

    fn flush_work(&mut self) -> bool {
        if self.overflowed {
            return false;
        }
        let units = std::mem::take(&mut self.pending_work);
        if units != 0 && !(self.check)(units) {
            self.overflowed = true;
            return false;
        }
        true
    }

    /// The character at `pos` and the number of units it spans.
    fn read(&self, pos: usize) -> Option<(u32, usize)> {
        let first = u32::from(*self.input.get(pos)?);
        if self.flags.full_unicode() && (0xD800..0xDC00).contains(&first) {
            if let Some(&low) = self.input.get(pos + 1) {
                let low = u32::from(low);
                if (0xDC00..0xE000).contains(&low) {
                    return Some((0x10000 + ((first - 0xD800) << 10) + (low - 0xDC00), 2));
                }
            }
        }
        Some((first, 1))
    }

    /// The character that ends just before `pos`.
    fn read_before(&self, pos: usize) -> Option<u32> {
        if pos == 0 {
            return None;
        }
        let last = u32::from(self.input[pos - 1]);
        if self.flags.full_unicode() && (0xDC00..0xE000).contains(&last) && pos >= 2 {
            let high = u32::from(self.input[pos - 2]);
            if (0xD800..0xDC00).contains(&high) {
                return Some(0x10000 + ((high - 0xD800) << 10) + (last - 0xDC00));
            }
        }
        Some(last)
    }

    fn same_char(&self, left: u32, right: u32) -> bool {
        if left == right {
            return true;
        }
        self.flags.ignore_case
            && canonicalize(left, self.flags.full_unicode())
                == canonicalize(right, self.flags.full_unicode())
    }

    fn set_matches(&self, set: &Set, value: u32) -> bool {
        self.items_match(&set.items, value) != set.negated
    }

    /// Whether one of `items` matches `value`. When case is ignored, an item matches a value with
    /// the same canonical form as one of its characters.
    fn items_match(&self, items: &[SetItem], value: u32) -> bool {
        if !self.flags.ignore_case {
            return items.iter().any(|item| item_matches(*item, value, false));
        }
        let unicode = self.flags.full_unicode();
        let variants = case_variants(value, unicode);
        let matches = |item: SetItem| {
            item_matches(item, value, unicode)
                || variants
                    .iter()
                    .any(|&(_, variant)| item_matches(item, variant, unicode))
        };
        items.iter().any(|item| match item.complement() {
            // With the `v` flag a complement is that of the folded characters.
            Some(positive) if self.flags.unicode_sets => !matches(positive),
            _ => matches(*item),
        })
    }

    fn char_set_matches(&self, set: &CharSet, value: u32) -> bool {
        match set {
            CharSet::Items(items) => self.items_match(items, value),
            CharSet::Union(parts) => parts.iter().any(|part| self.char_set_matches(part, value)),
            CharSet::Intersection(left, right) => {
                self.char_set_matches(left, value) && self.char_set_matches(right, value)
            }
            CharSet::Difference(left, right) => {
                self.char_set_matches(left, value) && !self.char_set_matches(right, value)
            }
        }
    }

    /// Matches a `v` class at `pos`: its strings of more than one code point, longest first, then
    /// one code point, then the empty string.
    fn class_set_match(
        &mut self,
        class: &ClassV,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        if !class.strings.is_empty() {
            for end in self.class_string_ends(class, pos) {
                if next(self, end) {
                    return true;
                }
            }
        }
        if let Some((value, after)) = self.step(pos) {
            if self.char_set_matches(&class.chars, value) && next(self, after) {
                return true;
            }
        }
        class.strings.iter().any(|string| string.is_empty()) && next(self, pos)
    }

    /// The character one step from `pos` in the matching direction, and the position after it.
    fn step(&self, pos: usize) -> Option<(u32, usize)> {
        if self.backward {
            if pos == 0 {
                return None;
            }
            let start = self.char_start_before(pos);
            let (value, _) = self.read(start)?;
            Some((value, start))
        } else {
            let (value, width) = self.read(pos)?;
            Some((value, pos + width))
        }
    }

    /// The position one step back from `pos` in the matching direction, which is the position the
    /// step that reached `pos` started from.
    fn unstep(&self, pos: usize) -> usize {
        if self.backward {
            pos + self.read(pos).map_or(1, |(_, width)| width)
        } else {
            self.char_start_before(pos)
        }
    }

    /// The end of the code points `expected` at `pos` in the matching direction, or `None` when
    /// they do not match there. A backward match reads `expected` from its last code point.
    fn match_code_points(&self, expected: &[u32], pos: usize) -> Option<usize> {
        let mut at = pos;
        if self.backward {
            for &value in expected.iter().rev() {
                let (actual, after) = self.step(at)?;
                if !self.same_char(actual, value) {
                    return None;
                }
                at = after;
            }
        } else {
            for &value in expected {
                let (actual, after) = self.step(at)?;
                if !self.same_char(actual, value) {
                    return None;
                }
                at = after;
            }
        }
        Some(at)
    }

    /// Matches `node` at `pos`, then calls `next` with the end position. A `false` from `next`
    /// backtracks into `node`.
    fn matches(
        &mut self,
        node: &Node,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        if !self.charge_work(1) {
            return false;
        }
        if self.depth >= MAX_DEPTH || self.stack_base.abs_diff(stack_address()) > STACK_BUDGET {
            self.overflowed = true;
            return false;
        }
        self.depth += 1;
        let result = self.matches_inner(node, pos, next);
        self.depth -= 1;
        result
    }

    fn matches_inner(
        &mut self,
        node: &Node,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        match node {
            Node::Empty => next(self, pos),
            // Normally matched directly by Compiled::exec, retain a safe
            // exhaustive Node interpreter fallback.
            Node::AnchoredShort { bytes, len } => {
                let literal = &bytes[..usize::from(*len)];
                pos == 0
                    && self.input.len() == literal.len()
                    && self
                        .input
                        .iter()
                        .zip(literal)
                        .all(|(&unit, &byte)| unit == u16::from(byte))
                    && next(self, self.input.len())
            }
            Node::AnchoredAscii(literal) => {
                pos == 0
                    && self.input.len() == literal.len()
                    && self
                        .input
                        .iter()
                        .zip(literal)
                        .all(|(&unit, &byte)| unit == u16::from(byte))
                    && next(self, self.input.len())
            }
            Node::Char(expected) => match self.step(pos) {
                Some((value, after)) if self.same_char(value, *expected) => next(self, after),
                _ => false,
            },
            Node::Any => match self.step(pos) {
                Some((value, after)) if self.flags.dot_all || !is_line_terminator(value) => {
                    next(self, after)
                }
                _ => false,
            },
            Node::Set(set) => match self.step(pos) {
                Some((value, after)) if self.set_matches(set, value) => next(self, after),
                _ => false,
            },
            Node::LineStart => {
                let at_start = pos == 0
                    || (self.flags.multiline
                        && self.read_before(pos).is_some_and(is_line_terminator));
                at_start && next(self, pos)
            }
            Node::LineEnd => {
                let at_end = pos == self.input.len()
                    || (self.flags.multiline
                        && self
                            .read(pos)
                            .is_some_and(|(value, _)| is_line_terminator(value)));
                at_end && next(self, pos)
            }
            Node::BufferStart => pos == 0 && next(self, pos),
            Node::BufferEnd => pos == self.input.len() && next(self, pos),
            Node::BufferEndLine => {
                let at_end = match &self.input[pos..] {
                    [] | [0x0D, 0x0A] => true,
                    [unit] => is_line_terminator(u32::from(*unit)),
                    _ => false,
                };
                at_end && next(self, pos)
            }
            Node::WordBoundary(negated) => {
                let folds = self.flags.full_unicode() && self.flags.ignore_case;
                let before = self
                    .read_before(pos)
                    .is_some_and(|value| is_word_char(value, folds));
                let after = self
                    .read(pos)
                    .is_some_and(|(value, _)| is_word_char(value, folds));
                ((before != after) != *negated) && next(self, pos)
            }
            Node::Group { index, body } => {
                let index = *index;
                let backward = self.backward;
                self.matches(body, pos, &mut |matcher, end| {
                    let saved = matcher.caps[index];
                    // A body that reads right to left starts at its right end, so the span is
                    // stored from its left end to its right end.
                    matcher.caps[index] = Some(if backward { (end, pos) } else { (pos, end) });
                    if next(matcher, end) {
                        return true;
                    }
                    matcher.caps[index] = saved;
                    false
                })
            }
            Node::Look {
                behind,
                negated,
                body,
            } => self.look(*behind, *negated, body, pos, next),
            Node::BackRef(index) => self.back_reference(&[*index], pos, next),
            Node::NamedBackRef(indices) => self.back_reference(indices, pos, next),
            // References are resolved by `compile`.
            Node::NamedRef(_) => false,
            Node::Class(class) => self.class_set_match(class, pos, next),
            Node::Seq(nodes) => self.sequence(nodes, pos, next),
            Node::Alt(alternatives) => {
                for alternative in alternatives {
                    if self.matches(alternative, pos, next) {
                        return true;
                    }
                }
                false
            }
            Node::Modified {
                ignore_case,
                multiline,
                dot_all,
                body,
            } => {
                let outer = self.flags;
                let mut inner = outer;
                if let Some(value) = *ignore_case {
                    inner.ignore_case = value;
                }
                if let Some(value) = *multiline {
                    inner.multiline = value;
                }
                if let Some(value) = *dot_all {
                    inner.dot_all = value;
                }
                self.flags = inner;
                // The continuation runs after the group, so it sees the outer modifiers.
                let matched = self.matches(body, pos, &mut |matcher, end| {
                    let inside = matcher.flags;
                    matcher.flags = outer;
                    let continued = next(matcher, end);
                    matcher.flags = inside;
                    continued
                });
                self.flags = outer;
                matched
            }
            Node::Repeat {
                body,
                min,
                max,
                greedy,
                first,
                end,
            } => {
                let bounds = RepeatBounds {
                    min: *min,
                    max: *max,
                    greedy: *greedy,
                    groups: *first..*end,
                };
                if Self::is_single_char(body) {
                    self.repeat_single(body, &bounds, pos, next)
                } else if let Some(class) = match body.as_ref() {
                    Node::Class(class) if !class.strings.iter().any(Vec::is_empty) => Some(class),
                    _ => None,
                } {
                    self.repeat_class(class, &bounds, pos, next)
                } else if let Node::Seq(nodes) = body.as_ref() {
                    if bounds.groups.is_empty()
                        && (2..=32).contains(&nodes.len())
                        && nodes.iter().all(|node| matches!(node, Node::Char(_)))
                    {
                        self.repeat_literal(nodes, &bounds, pos, next)
                    } else {
                        self.repeat(body, bounds, 0, pos, next)
                    }
                } else {
                    self.repeat(body, bounds, 0, pos, next)
                }
            }
        }
    }

    /// Matches the text of the first of `indices` that took part in the match, or nothing when none
    /// did.
    fn back_reference(
        &mut self,
        indices: &[usize],
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        let Some((start, end)) = indices
            .iter()
            .find_map(|&index| self.caps.get(index).copied().flatten())
        else {
            return next(self, pos);
        };
        let length = end - start;
        // A backward body reads the captured text as the text that ends at `pos`.
        let from = if self.backward {
            match pos.checked_sub(length) {
                Some(from) => from,
                None => return false,
            }
        } else {
            pos
        };
        if from + length > self.input.len() {
            return false;
        }
        let matched = if self.flags.full_unicode() {
            // Unicode mode matches whole code points: the text matched must not start or end
            // inside a surrogate pair, and case folding compares code points.
            !self.splits_pair(from)
                && !self.splits_pair(from + length)
                && self.same_code_points(start, from, length)
        } else {
            (0..length).all(|offset| {
                self.same_char(
                    u32::from(self.input[start + offset]),
                    u32::from(self.input[from + offset]),
                )
            })
        };
        matched && next(self, if self.backward { from } else { pos + length })
    }

    /// Whether `index` falls between the two halves of a surrogate pair of the input.
    fn splits_pair(&self, index: usize) -> bool {
        index > 0
            && self
                .input
                .get(index - 1)
                .is_some_and(|&unit| (0xD800..0xDC00).contains(&unit))
            && self
                .input
                .get(index)
                .is_some_and(|&unit| (0xDC00..0xE000).contains(&unit))
    }

    /// Whether the `length` code units at `left` and at `right` hold the same code points, case
    /// folded under `i`.
    fn same_code_points(&self, left: usize, right: usize, length: usize) -> bool {
        let value = |decoded: Result<char, core::char::DecodeUtf16Error>| match decoded {
            Ok(character) => u32::from(character),
            Err(error) => u32::from(error.unpaired_surrogate()),
        };
        let mut first = char::decode_utf16(self.input[left..left + length].iter().copied());
        let mut second = char::decode_utf16(self.input[right..right + length].iter().copied());
        loop {
            match (first.next().map(value), second.next().map(value)) {
                (None, None) => return true,
                (Some(a), Some(b)) if self.same_char(a, b) => {}
                _ => return false,
            }
        }
    }

    fn sequence(
        &mut self,
        nodes: &[Node],
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        // A backward body matches its last node first, since it reads from its right end.
        if self.backward {
            return match nodes.split_last() {
                None => next(self, pos),
                Some((last, rest)) => self.matches(last, pos, &mut |matcher, end| {
                    matcher.sequence(rest, end, next)
                }),
            };
        }
        match nodes.split_first() {
            None => next(self, pos),
            Some((first, rest)) => self.matches(first, pos, &mut |matcher, end| {
                matcher.sequence(rest, end, next)
            }),
        }
    }

    /// A lookaround. Its body reads backward for a lookbehind and forward for a lookahead, and
    /// the continuation after it reads in the direction the lookaround was reached in.
    fn look(
        &mut self,
        behind: bool,
        negated: bool,
        body: &Node,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        let saved = self.caps.clone();
        let outer = self.backward;
        self.backward = behind;
        let found = self.matches(body, pos, &mut |_, _| true);
        self.backward = outer;
        if negated {
            self.caps = saved;
            return !found && next(self, pos);
        }
        if !found {
            self.caps = saved;
            return false;
        }
        if next(self, pos) {
            return true;
        }
        self.caps = saved;
        false
    }

    /// Whether `node` matches exactly one character and has no captures.
    fn is_single_char(node: &Node) -> bool {
        matches!(node, Node::Char(_) | Node::Any | Node::Set(_))
    }

    /// Whether the single-character `node` matches `value`.
    fn single_char_matches(&self, node: &Node, value: u32) -> bool {
        match node {
            Node::Char(expected) => self.same_char(value, *expected),
            Node::Any => self.flags.dot_all || !is_line_terminator(value),
            Node::Set(set) => self.set_matches(set, value),
            _ => false,
        }
    }

    /// A capture-free sequence of character atoms has exactly one matching
    /// length. Follow the same character decoding and case-folding rules as
    /// the generic matcher, in either direction, without recursive callbacks.
    fn match_char_run<'n>(
        &self,
        nodes: impl Iterator<Item = &'n Node>,
        pos: usize,
    ) -> Option<usize> {
        let mut at = pos;
        for node in nodes {
            let Node::Char(expected) = node else {
                return None;
            };
            let (actual, after) = self.step(at)?;
            if !self.same_char(actual, *expected) {
                return None;
            }
            at = after;
        }
        Some(at)
    }

    /// The position where the character that ends at `pos` starts. The input is read the same way
    /// forwards, so a surrogate pair is one character in full Unicode mode.
    fn char_start_before(&self, pos: usize) -> usize {
        if self.flags.full_unicode() && pos >= 2 {
            let high = self.input[pos - 2];
            let low = self.input[pos - 1];
            if (0xD800..0xDC00).contains(&high) && (0xDC00..0xE000).contains(&low) {
                return pos - 2;
            }
        }
        pos - 1
    }

    /// A repetition of a single-character atom. It scans the input in a loop and tries the
    /// continuation at each length, so a long run does not nest a call per character.
    fn repeat_single(
        &mut self,
        body: &Node,
        bounds: &RepeatBounds,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        let min = bounds.min as usize;
        let max = bounds.max.map_or(usize::MAX, |max| max as usize);
        let mut end = pos;
        let mut count = 0usize;
        if bounds.greedy {
            while count < max {
                if !self.charge_work(1) {
                    return false;
                }
                match self.step(end) {
                    Some((value, after)) if self.single_char_matches(body, value) => {
                        end = after;
                        count += 1;
                    }
                    _ => break,
                }
            }
            if count < min {
                return false;
            }
            loop {
                if !self.charge_work(1) {
                    return false;
                }
                if next(self, end) {
                    return true;
                }
                if count == min {
                    return false;
                }
                end = self.unstep(end);
                count -= 1;
            }
        } else {
            loop {
                if !self.charge_work(1) {
                    return false;
                }
                if count >= min && next(self, end) {
                    return true;
                }
                if count >= max {
                    return false;
                }
                match self.step(end) {
                    Some((value, after)) if self.single_char_matches(body, value) => {
                        end = after;
                        count += 1;
                    }
                    _ => return false,
                }
            }
        }
    }

    /// Where the non-empty strings of a `v` class that match at `pos` end, longest first. The
    /// character at `pos` is read once, and a string whose first character (last, matching
    /// backward) differs from it is skipped without reading on.
    fn class_string_ends(&self, class: &ClassV, pos: usize) -> Vec<usize> {
        let mut ends = Vec::new();
        let Some((actual, _)) = self.step(pos) else {
            return ends;
        };
        let folded = self
            .flags
            .ignore_case
            .then(|| canonicalize(actual, self.flags.full_unicode()));
        for string in &class.strings {
            let edge = if self.backward {
                string.last()
            } else {
                string.first()
            };
            let Some(&edge) = edge else {
                continue;
            };
            let plausible = edge == actual
                || folded
                    .is_some_and(|folded| canonicalize(edge, self.flags.full_unicode()) == folded);
            let end = if plausible {
                self.match_code_points(string, pos)
            } else {
                None
            };
            ends.extend(end);
        }
        ends
    }

    /// The positions one match of a `v` class can end at from `pos`, in the order the class tries
    /// them: its strings longest first, then one code point.
    fn class_ends(&mut self, class: &ClassV, pos: usize) -> Vec<usize> {
        let mut ends = self.class_string_ends(class, pos);
        if let Some((value, after)) = self.step(pos) {
            if self.char_set_matches(&class.chars, value) {
                ends.push(after);
            }
        }
        ends
    }

    /// A repetition of a `v` class with no empty string. Each iteration may end at several
    /// positions, so the choices are kept on an explicit stack instead of a native frame per
    /// iteration, and a long run does not reach the depth limit. The order of attempts is the
    /// recursive order: a greedy repeat tries another iteration before its continuation, a lazy
    /// one the continuation first.
    fn repeat_class(
        &mut self,
        class: &ClassV,
        bounds: &RepeatBounds,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        let min = bounds.min as usize;
        let max = bounds.max.map_or(usize::MAX, |max| max as usize);
        // Each frame holds the ends one iteration may take and the index of the one taken.
        let mut frames: Vec<(Vec<usize>, usize)> = Vec::new();
        let mut current = pos;
        loop {
            if !self.charge_work(1) {
                return false;
            }
            let count = frames.len();
            if !bounds.greedy && count >= min && next(self, current) {
                return true;
            }
            if count < max {
                let ends = self.class_ends(class, current);
                if let Some(&first) = ends.first() {
                    frames.push((ends, 0));
                    current = first;
                    continue;
                }
            }
            if bounds.greedy && count >= min && next(self, current) {
                return true;
            }
            // Backtrack to the most recent iteration with an untried end. A greedy repeat tries
            // the continuation of each state it leaves, once its iterations are exhausted.
            loop {
                let Some((ends, taken)) = frames.last_mut() else {
                    return false;
                };
                *taken += 1;
                if let Some(&end) = ends.get(*taken) {
                    current = end;
                    break;
                }
                frames.pop();
                current = frames.last().map_or(pos, |(ends, taken)| ends[*taken]);
                if !self.charge_work(1) {
                    return false;
                }
                if bounds.greedy && frames.len() >= min && next(self, current) {
                    return true;
                }
            }
        }
    }

    /// A repeated, capture-free fixed string can be scanned iteratively just
    /// like a single atom. Keep every greedy/lazy continuation choice and
    /// backtrack by code point, so /u, /v and reverse lookbehind still work.
    /// Charge the full literal length on each attempt; no native stack frames,
    /// scratch allocations or unbudgeted work are introduced per repetition.
    fn repeat_literal(
        &mut self,
        nodes: &[Node],
        bounds: &RepeatBounds,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        let min = bounds.min as usize;
        let max = bounds.max.map_or(usize::MAX, |max| max as usize);
        let mut end = pos;
        let mut count = 0usize;
        let charge = nodes.len() as u64;
        if bounds.greedy {
            while count < max {
                if !self.charge_work(charge) {
                    return false;
                }
                let after = if self.backward {
                    self.match_char_run(nodes.iter().rev(), end)
                } else {
                    self.match_char_run(nodes.iter(), end)
                };
                match after {
                    Some(after) => {
                        end = after;
                        count += 1;
                    }
                    None => break,
                }
            }
            if count < min {
                return false;
            }
            loop {
                if !self.charge_work(1) {
                    return false;
                }
                if next(self, end) {
                    return true;
                }
                if count == min {
                    return false;
                }
                for _ in nodes {
                    end = self.unstep(end);
                }
                count -= 1;
            }
        } else {
            loop {
                if !self.charge_work(1) {
                    return false;
                }
                if count >= min && next(self, end) {
                    return true;
                }
                if count >= max || !self.charge_work(charge) {
                    return false;
                }
                let after = if self.backward {
                    self.match_char_run(nodes.iter().rev(), end)
                } else {
                    self.match_char_run(nodes.iter(), end)
                };
                end = match after {
                    Some(after) => after,
                    None => return false,
                };
                count += 1;
            }
        }
    }

    fn repeat(
        &mut self,
        body: &Node,
        bounds: RepeatBounds,
        count: u32,
        pos: usize,
        next: &mut dyn FnMut(&mut Self, usize) -> bool,
    ) -> bool {
        let may_stop = count >= bounds.min;
        let may_more = match bounds.max {
            Some(max) => count < max,
            None => true,
        };
        if !may_more {
            return next(self, pos);
        }
        let try_iteration = |matcher: &mut Self, next: &mut dyn FnMut(&mut Self, usize) -> bool| {
            // Each iteration starts with its own captures, and an empty iteration after the
            // minimum is refused so the loop cannot spin.
            let saved: Vec<Option<(usize, usize)>> = matcher.caps[bounds.groups.clone()].to_vec();
            for slot in &mut matcher.caps[bounds.groups.clone()] {
                *slot = None;
            }
            let matched = matcher.matches(body, pos, &mut |inner, end| {
                if end == pos && may_stop {
                    return false;
                }
                inner.repeat(body, bounds.clone(), count + 1, end, next)
            });
            if !matched {
                matcher.caps[bounds.groups.clone()].copy_from_slice(&saved);
            }
            matched
        };
        if bounds.greedy {
            if try_iteration(self, next) {
                return true;
            }
            may_stop && next(self, pos)
        } else {
            if may_stop && next(self, pos) {
                return true;
            }
            try_iteration(self, next)
        }
    }
}

#[derive(Clone)]
struct RepeatBounds {
    min: u32,
    max: Option<u32>,
    greedy: bool,
    groups: std::ops::Range<usize>,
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

fn item_matches(item: SetItem, value: u32, folds: bool) -> bool {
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
    use crate::unicode_sequence_data::SEQUENCE_PROPERTIES;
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
    let find = |table: &'static [Property], name: &str| {
        table
            .iter()
            .find(|property| property.names.contains(&name))
            .map(|property| property.ranges)
    };
    match text.split_once('=') {
        Some(("General_Category" | "gc", value)) => find(GENERAL_CATEGORY, value),
        Some(("Script" | "sc", value)) => find(SCRIPT, value),
        Some(("Script_Extensions" | "scx", value)) => find(SCRIPT_EXTENSIONS, value),
        Some(_) => None,
        None => find(BINARY_PROPERTY, text).or_else(|| find(GENERAL_CATEGORY, text)),
    }
}

impl Compiled {
    /// Finds the first match at or after `start`, or only at `start` when `sticky`.
    pub fn exec(
        &self,
        input: &[u16],
        start: usize,
        sticky: bool,
        check: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Option<Captures>, TooComplex> {
        if self.fast_anchored_ascii {
            if let Node::AnchoredShort { bytes, len } = &self.root {
                let literal = &bytes[..usize::from(*len)];
                let exact = start == 0
                    && input.len() == literal.len()
                    && input
                        .iter()
                        .zip(literal)
                        .all(|(&unit, &byte)| unit == u16::from(byte));
                if !check(literal.len() as u64 + 1) {
                    return Err(TooComplex);
                }
                return Ok(exact.then(|| vec![Some((0, input.len()))]));
            }
            if let Node::AnchoredAscii(literal) = &self.root {
                let exact = start == 0
                    && input.len() == literal.len()
                    && input
                        .iter()
                        .zip(literal)
                        .all(|(&unit, &byte)| unit == u16::from(byte));
                if !check(literal.len() as u64 + 1) {
                    return Err(TooComplex);
                }
                return Ok(exact.then(|| vec![Some((0, input.len()))]));
            }
            if let Node::Seq(nodes) = &self.root {
                let literal = &nodes[1..nodes.len() - 1];
                let exact = start == 0
                    && input.len() == literal.len()
                    && input.iter().zip(literal).all(|(&unit, node)| {
                        matches!(node, Node::Char(value) if u32::from(unit) == *value)
                    });
                // Without case-folding or multiline anchors this simple
                // pattern can match *only* the exact whole input. Avoid
                // constructing Matcher/capture vectors on its common negative
                // path, while charging native work on both outcomes.
                if !self.flags.ignore_case && !self.flags.multiline {
                    if !check(literal.len() as u64 + 1) {
                        return Err(TooComplex);
                    }
                    return Ok(exact.then(|| vec![Some((0, input.len()))]));
                }
                // With i/m, an exact match is still always safe, but other
                // cases (different case or line boundaries) need the matcher.
                if exact {
                    if !check(literal.len() as u64 + 1) {
                        return Err(TooComplex);
                    }
                    return Ok(Some(vec![Some((0, input.len()))]));
                }
            }
        }
        let mut matcher = Matcher {
            input,
            flags: self.flags,
            caps: vec![None; self.group_count + 1],
            depth: 0,
            overflowed: false,
            stack_base: stack_address(),
            check,
            pending_work: 0,
            total_work: 0,
            backward: false,
        };
        let mut pos = start;
        while pos <= input.len() {
            matcher.caps.fill(None);
            let root = &self.root;
            let found = matcher.matches(root, pos, &mut |inner, end| {
                inner.caps[0] = Some((pos, end));
                true
            });
            if matcher.overflowed {
                return Err(TooComplex);
            }
            if found {
                if !matcher.flush_work() {
                    return Err(TooComplex);
                }
                return Ok(Some(matcher.caps));
            }
            if sticky {
                if !matcher.flush_work() {
                    return Err(TooComplex);
                }
                return Ok(None);
            }
            pos += match matcher.read(pos) {
                Some((_, width)) => width,
                None => 1,
            };
        }
        if !matcher.flush_work() {
            return Err(TooComplex);
        }
        Ok(None)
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

    fn sorted(mut set: ClassV) -> Vec<Vec<u32>> {
        set.strings.sort_unstable();
        set.strings
    }

    #[test]
    fn large_string_set_operations_match_mathematical_sets() {
        let left = set(0..32);
        let right = set(16..48);
        assert_eq!(
            sorted(left.clone().union(right.clone())),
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
            sorted(left.clone().union(right.clone())),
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
    use super::{Flags, NESTING_ERROR, compile};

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
                let found = regex.exec(&units("x"), 0, false, &mut |_| true);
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
            let found = regex.exec(&units("x"), 0, false, &mut |_| true);
            assert!(matches!(found, Ok(Some(_))));
        });
        let deep = format!("{}x{}", "[".repeat(257), "]".repeat(257));
        assert_eq!(compile(&units(&deep), flags).unwrap_err(), NESTING_ERROR);
    }
}

#[cfg(test)]
mod matcher_budget_tests {
    use super::{Flags, TooComplex, compile};

    #[test]
    fn backtracking_exhaustion_is_reported_instead_of_a_false_match() {
        let regex = compile(
            &"(a|aa)*b".encode_utf16().collect::<Vec<_>>(),
            Flags::default(),
        )
        .expect("regex");
        let input: Vec<u16> = "a".repeat(30).encode_utf16().collect();
        let mut units = 0;
        let result = regex.exec(&input, 0, true, &mut |work| {
            units += work;
            units < 128
        });
        assert_eq!(result, Err(TooComplex));
    }
}

#[cfg(test)]
mod anchored_ascii_fast_path_tests {
    use super::{Flags, Node, TooComplex, compile};

    #[test]
    fn exact_positive_and_generic_fallback_have_equivalent_results() {
        for flags in [
            Flags::default(),
            Flags {
                ignore_case: true,
                ..Flags::default()
            },
            Flags {
                multiline: true,
                ..Flags::default()
            },
            Flags {
                unicode: true,
                sticky: true,
                ..Flags::default()
            },
            Flags {
                has_indices: true,
                global: true,
                ..Flags::default()
            },
        ] {
            let fast = compile(&"^r123$".encode_utf16().collect::<Vec<_>>(), flags)
                .expect("simple pattern");
            assert!(fast.fast_anchored_ascii);
            let generic = compile(&"^(?:r123)$".encode_utf16().collect::<Vec<_>>(), flags)
                .expect("equivalent generic pattern");
            assert!(!generic.fast_anchored_ascii);
            for input in [
                "r123", "r123\n", "r123x", "xr123", "", "R123", "r12", "r123\r\n",
            ] {
                let input: Vec<u16> = input.encode_utf16().collect();
                for start in [0, 1] {
                    for sticky in [false, true] {
                        assert_eq!(
                            fast.exec(&input, start, sticky, &mut |_| true),
                            generic.exec(&input, start, sticky, &mut |_| true),
                            "flags={flags:?}, input={input:?}, start={start}, sticky={sticky}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn compact_anchored_literal_preserves_flags_and_bounded_payload() {
        let pattern = "^r123$".encode_utf16().collect::<Vec<_>>();
        let compiled = compile(&pattern, Flags::default()).expect("literal");
        assert!(matches!(
            compiled.root,
            Node::AnchoredShort { ref bytes, len: 4 } if &bytes[..4] == b"r123"
        ));
        let long = compile(
            &"^123456789$".encode_utf16().collect::<Vec<_>>(),
            Flags::default(),
        )
        .expect("longer literal");
        assert!(matches!(long.root, Node::AnchoredAscii(ref bytes) if bytes.len() == 9));
        let casefold = compile(
            &pattern,
            Flags {
                ignore_case: true,
                ..Flags::default()
            },
        )
        .expect("casefold");
        let multiline = compile(
            &pattern,
            Flags {
                multiline: true,
                ..Flags::default()
            },
        )
        .expect("multiline");
        assert!(matches!(casefold.root, Node::Seq(_)));
        assert!(matches!(multiline.root, Node::Seq(_)));
        let generic_pattern = "^(?:r123)$".encode_utf16().collect::<Vec<_>>();
        let generic = compile(&generic_pattern, Flags::default()).expect("generic");
        assert!(compiled.native_payload_bytes().unwrap() < generic.native_payload_bytes().unwrap());
        for input in ["r123", "r123\n", "R123", "r123x", "xr123", ""] {
            let units = input.encode_utf16().collect::<Vec<_>>();
            for start in [0, 1] {
                assert_eq!(
                    compiled.exec(&units, start, false, &mut |_| true),
                    generic.exec(&units, start, false, &mut |_| true),
                    "input={input:?}, start={start}"
                );
            }
        }
    }

    #[test]
    fn fast_literal_still_polls_runtime_budget() {
        let fast = compile(
            &"^abc$".encode_utf16().collect::<Vec<_>>(),
            Flags::default(),
        )
        .expect("simple pattern");
        let input: Vec<u16> = "abc".encode_utf16().collect();
        assert_eq!(fast.exec(&input, 0, false, &mut |_| false), Err(TooComplex));
    }
}
