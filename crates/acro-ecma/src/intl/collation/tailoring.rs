//! Tailorings of the root order: the rules of a locale, in the syntax of UTS 35 part 5, and what
//! they make of the root order.
//!
//! The rules place characters after others at one of three levels. The builder keeps the weights
//! that rules refer to in linked lists, one for each primary weight, and gives the characters
//! their weights only at the end, from their places in the lists.

use super::root::{COMMON_SECONDARY, COMMON_TERTIARY, GROUPS, POSITIONS, UNASSIGNED};
use super::{CASE, Contraction, Element, Mappings, elements_of};
use crate::intl::cldr::Locale;
use crate::intl::locale_tag::LocaleTag;
use crate::normalization::decomposed_points;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

/// What a tailoring changes.
#[derive(Debug, Default)]
pub(in crate::intl) struct Tailoring {
    pub(super) mappings: Mappings,
    /// The ranges of primaries that move: the first one, the one after the last, and the
    /// distance, modulo 2^64.
    moves: Vec<(u64, u64, u64)>,
    /// Whether accents are compared from the end of the string.
    pub(super) backwards: bool,
    /// Whether punctuation is ignored unless the caller says otherwise.
    pub(in crate::intl) ignores_punctuation: bool,
    /// The case that comes first unless the caller says otherwise.
    pub(in crate::intl) upper_first: bool,
}

impl Tailoring {
    /// Whether this leaves the root order as it is.
    pub(super) fn is_root(&self) -> bool {
        self.moves.is_empty() && !self.backwards && self.mappings.is_empty()
    }

    pub(super) fn reorder(&self, elements: &mut [Element]) {
        if self.moves.is_empty() {
            return;
        }
        for element in elements {
            let next = self
                .moves
                .partition_point(|range| range.0 <= element.primary);
            if let Some(range) = self.moves.get(next.wrapping_sub(1)) {
                if element.primary < range.1 {
                    element.primary = element.primary.wrapping_add(range.2);
                }
            }
        }
    }

    /// Puts the scripts of `order` before all others.
    fn set_order(&mut self, order: &[&str]) {
        self.moves.clear();
        if order == ["others"] {
            return;
        }
        let ends = GROUPS.iter().skip(1).map(|group| group.1);
        let ranges = GROUPS.iter().zip(ends.chain([UNASSIGNED]));
        let ranges: Vec<(&str, u32, u32)> = ranges
            .map(|(&(script, first), end)| (script, first, end))
            .collect();
        let named = order
            .iter()
            .filter_map(|&script| ranges.iter().find(|range| range.0 == script));
        let others = ranges.iter().filter(|range| !order.contains(&range.0));
        let mut place = GROUPS.first().map_or(0, |group| group.1);
        for &(_, first, end) in named.chain(others) {
            let [from, to, start] = [first, end, place].map(|primary| u64::from(primary) << 32);
            if from != start {
                self.moves.push((from, to, start.wrapping_sub(from)));
            }
            place += end - first;
        }
        self.moves.sort_unstable();
    }
}

/// The locales whose rules apply to `name`, from the most to the least specific.
fn chain(name: &str) -> Vec<String> {
    let mut name = name.to_owned();
    if name == "zh" || name.starts_with("zh-") {
        // The default order depends on the script.
        if let Some(mut tag) = LocaleTag::parse(&name) {
            tag.id.maximize();
            name = tag.to_string();
        }
    }
    let mut out = vec![name.clone()];
    loop {
        name = match name.rsplit_once('-') {
            Some((parent, _)) => parent.to_owned(),
            None if name == "nb" || name == "nn" => "no".to_owned(),
            None => break,
        };
        out.push(name.clone());
    }
    out.push("root".to_owned());
    out
}

/// The rules by locale and kind.
fn sections() -> &'static HashMap<(&'static str, &'static str), &'static str> {
    static SECTIONS: OnceLock<HashMap<(&str, &str), &str>> = OnceLock::new();
    SECTIONS.get_or_init(|| {
        let mut out = HashMap::new();
        let mut lines = include_str!("rules.txt").lines();
        while let Some(line) = lines.next() {
            let title = line.strip_prefix('=').and_then(|line| line.split_once(' '));
            let Some((name, kind)) = title else {
                continue;
            };
            match kind.strip_prefix("default ") {
                Some(default) => out.insert((name, "default"), default),
                None => out.insert((name, kind), lines.next().unwrap_or_default()),
            };
        }
        out
    })
}

/// The kinds of rules of the locale and those it inherits from, sorted, without the ones that a
/// program cannot name.
pub(in crate::intl) fn kinds(locale: Locale) -> Vec<&'static str> {
    let chain = chain(locale.name());
    let mut out: Vec<&str> = sections()
        .keys()
        .filter(|(name, _)| chain.iter().any(|known| known == name))
        .map(|&(_, kind)| kind)
        .filter(|kind| {
            !matches!(*kind, "default" | "standard" | "search") && !kind.starts_with("private-")
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The kinds of all locales.
pub(in crate::intl) fn all_kinds() -> Vec<&'static str> {
    let mut out: Vec<&str> = (0..Locale::count())
        .flat_map(|index| kinds(Locale::at(index)))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

struct Built {
    name: String,
    kind: String,
    tailoring: &'static Tailoring,
}

/// The tailorings that were used so far. There are at most as many as sections in the rules, so
/// they are kept.
static BUILT: Mutex<Vec<Built>> = Mutex::new(Vec::new());

/// The number of the tailoring of `kind` for a locale, for [`tailoring_at`]. The kind is
/// `search`, `default` or one of [`kinds`].
pub(in crate::intl) fn tailoring(locale: Locale, kind: &str) -> usize {
    let sections = sections();
    let chain = chain(locale.name());
    let find = |kind: &str| {
        let mut names = chain.iter();
        names.find_map(|name| {
            sections
                .get(&(name.as_str(), kind))
                .map(|rules| (name, *rules))
        })
    };
    let kind = match kind {
        "default" => find("default").map_or("standard", |(_, kind)| kind),
        _ => kind,
    };
    let (name, rules) = find(kind).unwrap_or((&chain[0], ""));
    let mut built = BUILT.lock().unwrap_or_else(PoisonError::into_inner);
    let known = built
        .iter()
        .position(|built| built.name == *name && built.kind == kind);
    if let Some(index) = known {
        return index;
    }
    let mut builder = Builder::default();
    builder.apply(rules);
    built.push(Built {
        name: name.clone(),
        kind: kind.to_owned(),
        tailoring: Box::leak(Box::new(builder.finish())),
    });
    built.len() - 1
}

/// The tailoring with this number.
pub(in crate::intl) fn tailoring_at(index: usize) -> &'static Tailoring {
    static ROOT: OnceLock<Tailoring> = OnceLock::new();
    let built = BUILT.lock().unwrap_or_else(PoisonError::into_inner);
    let found = built.get(index).map(|built| built.tailoring);
    found.unwrap_or_else(|| ROOT.get_or_init(Tailoring::default))
}

// ---------------------------------------------------------------------------------- weights

const PRIMARY: u32 = 1;
const SECONDARY: u32 = 2;
const TERTIARY: u32 = 3;
const IDENTICAL: u32 = 4;

/// One weight in the list for a primary weight. After a primary comes its first secondary, and
/// after a secondary its first tertiary; the common weights are always in the list.
struct Node {
    level: u32,
    /// The rank in the root order, or `None` for a weight that a rule made.
    rank: Option<u32>,
    previous: usize,
    next: usize,
}

const NONE: usize = usize::MAX;

/// While rules are read, the element of a tailored character has this primary and the number of
/// its node, the level of the difference as its secondary weight and only a case as its tertiary.
const PENDING: u64 = 0xFFFF_FFFF << 32;

fn pending(node: usize, level: u32) -> Element {
    Element {
        primary: PENDING | node as u64,
        secondary: level,
        tertiary: 0,
    }
}

fn node_of(element: Element) -> Option<usize> {
    (element.primary >= PENDING).then_some((element.primary & 0xFFFF_FFFF) as usize)
}

/// The first level at which an element has a weight.
fn level_of(element: Element) -> u32 {
    if element.primary >= PENDING {
        element.secondary
    } else if element.primary != 0 {
        PRIMARY
    } else if element.secondary != 0 {
        SECONDARY
    } else if element.tertiary != 0 {
        TERTIARY
    } else {
        IDENTICAL
    }
}

#[derive(Default)]
struct Builder {
    out: Tailoring,
    nodes: Vec<Node>,
    /// The first node for each primary weight of the root order.
    primaries: HashMap<u32, usize>,
    /// The elements of the last reset or relation.
    current: Vec<Element>,
}

impl Builder {
    fn insert_after(&mut self, previous: usize, level: u32, rank: Option<u32>) -> usize {
        let index = self.nodes.len();
        let next = self.nodes.get(previous).map_or(NONE, |node| node.next);
        self.nodes.push(Node {
            level,
            rank,
            previous,
            next,
        });
        if let Some(node) = self.nodes.get_mut(previous) {
            node.next = index;
        }
        if let Some(node) = self.nodes.get_mut(next) {
            node.previous = index;
        }
        // The common weights of the levels below.
        if level == PRIMARY {
            self.insert_after(index, SECONDARY, Some(COMMON_SECONDARY));
        } else if level == SECONDARY {
            self.insert_after(index, TERTIARY, Some(COMMON_TERTIARY));
        }
        index
    }

    /// The last node before the next one of `level` or a stronger one.
    fn last_below(&self, mut index: usize, level: u32) -> usize {
        loop {
            let next = self.nodes[index].next;
            match self.nodes.get(next) {
                Some(node) if node.level > level => index = next,
                _ => return index,
            }
        }
    }

    fn primary(&mut self, rank: u32) -> usize {
        if let Some(&index) = self.primaries.get(&rank) {
            return index;
        }
        let index = self.insert_after(NONE, PRIMARY, Some(rank));
        self.primaries.insert(rank, index);
        index
    }

    /// The node for the root weight `rank` of `level` below the stronger node `parent`.
    fn weaker(&mut self, parent: usize, level: u32, rank: u32) -> usize {
        let mut index = parent;
        loop {
            let next = self.nodes[index].next;
            let Some(node) = self.nodes.get(next).filter(|node| node.level >= level) else {
                break;
            };
            if node.level == level {
                match node.rank {
                    Some(found) if found == rank => return next,
                    Some(found) if found > rank => break,
                    _ => {}
                }
            }
            index = next;
        }
        self.insert_after(index, level, Some(rank))
    }

    /// The node at `level` for a stronger or equal one: that of the common weights.
    fn common(&mut self, mut index: usize, level: u32) -> usize {
        if self.nodes[index].level < SECONDARY && level >= SECONDARY {
            index = self.weaker(index, SECONDARY, COMMON_SECONDARY);
        }
        if self.nodes[index].level < TERTIARY && level >= TERTIARY {
            index = self.weaker(index, TERTIARY, COMMON_TERTIARY);
        }
        index
    }

    /// The node for the weights of the last current element with a weight at `level` or a stronger
    /// one. The elements after it no longer matter.
    fn current_node(&mut self, level: u32) -> usize {
        while self
            .current
            .pop_if(|last| level_of(*last) > level)
            .is_some()
        {}
        if self.current.is_empty() {
            self.current.push(Element::default());
        }
        let element = self.current.last().copied().unwrap_or_default();
        if let Some(node) = node_of(element) {
            return node;
        }
        let mut index = self.primary((element.primary >> 32) as u32);
        if level >= SECONDARY {
            index = self.weaker(index, SECONDARY, element.secondary >> 16);
        }
        if level >= TERTIARY {
            index = self.weaker(index, TERTIARY, (element.tertiary & !CASE) >> 16);
        }
        index
    }

    fn set_current_node(&mut self, node: usize, level: u32) {
        if let Some(last) = self.current.last_mut() {
            *last = pending(node, level_of(*last).min(level));
        }
    }

    /// `&text` or `&[before level]text`: the place for the next relation.
    fn reset(&mut self, elements: Vec<Element>, before: Option<u32>) {
        self.current = elements;
        let Some(level) = before else {
            return;
        };
        let mut index = self.current_node(level);
        while self.nodes[index].level > level {
            index = self.nodes[index].previous;
        }
        index = self.common(index, level);
        let place = match self.nodes[index].rank {
            None => self.nodes[index].previous,
            Some(rank) if level == PRIMARY => {
                let previous = self.primary(rank.saturating_sub(1));
                self.last_below(previous, 0)
            }
            Some(rank) => {
                let mut parent = index;
                while self.nodes[parent].level >= level {
                    parent = self.nodes[parent].previous;
                }
                let previous = self.weaker(parent, level, rank.saturating_sub(1));
                self.last_below(previous, level)
            }
        };
        // Relations go after `place`, so its own level does not matter.
        let own = self.current.last().map_or(level, |last| level_of(*last));
        if let Some(last) = self.current.last_mut() {
            *last = pending(place, own);
        }
    }

    /// `<text`, `<<text`, `<<<text` or `=text`, with a prefix and an extension.
    fn relate(&mut self, level: u32, prefix: &[u32], text: &[u32], extension: &[u32]) {
        if level < IDENTICAL {
            let index = self.current_node(level);
            let index = self.common(index, level);
            let index = self.last_below(index, level);
            let index = self.insert_after(index, level, None);
            self.set_current_node(index, level);
        }
        self.set_case(text);
        let mut elements = self.current.clone();
        if !extension.is_empty() {
            elements.extend(self.elements(extension));
        }
        self.map(prefix, text, elements);
    }

    /// Gives the current elements the case of `text` in the root order.
    fn set_case(&mut self, text: &[u32]) {
        let mut count = self
            .current
            .iter()
            .filter(|element| level_of(**element) == PRIMARY)
            .count();
        let root = elements_of(&Mappings::default(), false, text.to_vec());
        let mut cases = root
            .iter()
            .filter(|element| element.primary != 0)
            .map(|element| element.tertiary & CASE);
        for element in &mut self.current {
            element.tertiary &= !CASE;
            match level_of(*element) {
                PRIMARY => {
                    let mut case = cases.next().unwrap_or(0);
                    count -= 1;
                    if count == 0 {
                        // The last one stands for all the others.
                        if cases.by_ref().any(|other| other != case) {
                            case = 1 << 30;
                        }
                    }
                    element.tertiary |= case;
                }
                // Such a difference counts as upper case, so it sorts after those of letters.
                TERTIARY => element.tertiary |= 2 << 30,
                _ => {}
            }
        }
    }

    fn elements(&self, text: &[u32]) -> Vec<Element> {
        elements_of(&self.out.mappings, false, text.to_vec())
    }

    /// The contractions of `first`, those of the root order included.
    fn contractions(&mut self, first: u32) -> &mut Vec<Contraction> {
        let inherited = || {
            let root = Mappings::root().contractions.get(&first);
            root.cloned().unwrap_or_default()
        };
        let contractions = &mut self.out.mappings.contractions;
        contractions.entry(first).or_insert_with(inherited)
    }

    fn map(&mut self, prefix: &[u32], text: &[u32], elements: Vec<Element>) {
        let Some((&first, suffix)) = text.split_first() else {
            return;
        };
        if prefix.is_empty() && suffix.is_empty() {
            self.out.mappings.set_single(first, &elements);
            return;
        }
        let contractions = self.contractions(first);
        let known = contractions
            .iter_mut()
            .find(|known| known.prefix == prefix && known.suffix == suffix);
        match known {
            Some(known) => known.elements = elements,
            None => contractions.push(Contraction {
                prefix: prefix.to_vec(),
                suffix: suffix.to_vec(),
                elements,
            }),
        }
    }

    /// Replaces the pending elements with their weights.
    fn finish(mut self) -> Tailoring {
        let mut weights = vec![Element::default(); self.nodes.len()];
        for (&rank, &start) in &self.primaries {
            let mut element = Element::root(rank, 0, 0);
            let mut index = start;
            while let Some(node) = self.nodes.get(index) {
                match (node.level, node.rank) {
                    (PRIMARY, None) => element.primary += 1,
                    (SECONDARY, Some(rank)) => element.secondary = rank << 16,
                    (SECONDARY, None) => element.secondary += 1,
                    (TERTIARY, Some(rank)) => element.tertiary = rank << 16,
                    (TERTIARY, None) => element.tertiary += 1,
                    _ => {}
                }
                weights[index] = element;
                index = node.next;
            }
        }
        // A primary node is before its own secondary and tertiary weights, which are common.
        let common = Element::common(0);
        let resolve = |element: &mut Element| {
            let Some(index) = node_of(*element) else {
                return;
            };
            let case = element.tertiary & CASE;
            let (Some(&weight), Some(node)) = (weights.get(index), self.nodes.get(index)) else {
                return;
            };
            *element = weight;
            if node.level == PRIMARY {
                element.secondary = common.secondary;
            }
            if node.level < TERTIARY {
                element.tertiary = common.tertiary;
            }
            element.tertiary |= case;
        };
        let mappings = &mut self.out.mappings;
        mappings.elements.iter_mut().for_each(resolve);
        for contraction in mappings.contractions.values_mut().flatten() {
            contraction.elements.iter_mut().for_each(resolve);
        }
        self.out
    }
}

// ------------------------------------------------------------------------------------ rules

/// Reads rules one character at a time.
struct Rules<'r> {
    rest: core::iter::Peekable<core::str::Chars<'r>>,
}

impl Rules<'_> {
    fn skip_space(&mut self) {
        while self
            .rest
            .next_if(|character| character.is_ascii_whitespace())
            .is_some()
        {}
    }

    /// Text up to the next syntax character. In quotes, every character is text.
    fn text(&mut self) -> String {
        let mut out = String::new();
        loop {
            self.skip_space();
            let is_syntax = |character: &char| {
                character.is_ascii_punctuation() && !matches!(character, '\'' | '\\' | '-')
            };
            match self.rest.next_if(|character| !is_syntax(character)) {
                None => return out,
                Some('\\') => out.extend(self.rest.next()),
                Some('\'') => {
                    if self.rest.next_if_eq(&'\'').is_some() {
                        out.push('\'');
                        continue;
                    }
                    while let Some(character) = self.rest.next() {
                        if character != '\'' {
                            out.push(character);
                        } else if self.rest.next_if_eq(&'\'').is_some() {
                            out.push('\'');
                        } else {
                            break;
                        }
                    }
                }
                // An escaped or quoted hyphen is not told apart from a range, which no rule
                // has next to one.
                Some(character) => out.push(character),
            }
        }
    }

    /// The text of a `[...]` whose first bracket was read. Brackets in it nest.
    fn bracketed(&mut self) -> String {
        let mut out = String::new();
        let mut depth = 1;
        for character in self.rest.by_ref() {
            match character {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            out.push(character);
        }
        out
    }
}

fn points(text: &str) -> Vec<u32> {
    decomposed_points(&text.encode_utf16().collect::<Vec<u16>>())
}

/// The characters of `text`, where `a-c` stands for all from `a` to `c`.
fn expand(text: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let last = out.last().copied();
        match (character, last, characters.peek().copied()) {
            ('-', Some(first), Some(end)) => {
                characters.next();
                out.extend((first..=end).skip(1));
            }
            _ => out.push(character),
        }
    }
    out
}

impl Builder {
    /// Applies rules to what is there so far.
    fn apply(&mut self, rules: &str) {
        let mut rules = Rules {
            rest: rules.chars().peekable(),
        };
        loop {
            rules.skip_space();
            match rules.rest.next() {
                None => return,
                Some('[') => self.set(&rules.bracketed()),
                Some('&') => {
                    rules.skip_space();
                    let mut before = None;
                    let mut position = String::new();
                    while rules.rest.next_if_eq(&'[').is_some() {
                        let setting = rules.bracketed();
                        match setting.strip_prefix("before ") {
                            Some(level) => before = level.trim().parse().ok(),
                            None => position = setting,
                        }
                        rules.skip_space();
                    }
                    let text = rules.text();
                    let named = POSITIONS.iter().find(|(name, _)| *name == position);
                    let elements = match named {
                        Some(&(_, [primary, secondary, tertiary])) => {
                            vec![Element::root(primary, secondary, tertiary)]
                        }
                        None => self.elements(&points(&text)),
                    };
                    self.reset(elements, before);
                }
                Some('=') => self.relations(&mut rules, IDENTICAL),
                Some(_) => {
                    let mut level = PRIMARY;
                    while rules.rest.next_if_eq(&'<').is_some() {
                        level += 1;
                    }
                    self.relations(&mut rules, level);
                }
            }
        }
    }

    fn relations(&mut self, rules: &mut Rules<'_>, level: u32) {
        if rules.rest.next_if_eq(&'*').is_some() {
            for character in expand(&rules.text()) {
                self.relate(level, &[], &points(character.encode_utf8(&mut [0; 4])), &[]);
            }
            return;
        }
        let mut text = points(&rules.text());
        let mut prefix = Vec::new();
        if rules.rest.next_if_eq(&'|').is_some() {
            prefix = std::mem::replace(&mut text, points(&rules.text()));
        }
        let mut extension = Vec::new();
        if rules.rest.next_if_eq(&'/').is_some() {
            extension = points(&rules.text());
        }
        self.relate(level, &prefix, &text, &extension);
    }

    /// A setting in brackets.
    fn set(&mut self, setting: &str) {
        let (name, value) = setting.split_once(' ').unwrap_or((setting, ""));
        let value = value.trim();
        match name {
            "import" => {
                let (name, kind) = value.split_once("-u-co-").unwrap_or((value, "standard"));
                let name = if name == "und" { "root" } else { name };
                if let Some(rules) = sections().get(&(name, kind)) {
                    self.apply(rules);
                }
            }
            "reorder" => {
                let order: Vec<&str> = value.split_whitespace().collect();
                self.out.set_order(&order);
            }
            "suppressContractions" => {
                let set = value.trim_start_matches('[').trim_end_matches(']');
                let set: String = set.chars().filter(|unit| !unit.is_whitespace()).collect();
                for character in expand(&set) {
                    self.contractions(u32::from(character)).clear();
                }
            }
            "backwards" => self.out.backwards = true,
            "alternate" => self.out.ignores_punctuation = value == "shifted",
            "caseFirst" => self.out.upper_first = value == "upper",
            // The others do not change the order: text is always normalized, and a fourth level
            // is not compared.
            _ => {}
        }
    }
}
