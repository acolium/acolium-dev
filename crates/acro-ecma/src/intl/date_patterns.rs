//! Date and time patterns: their fields, the skeletons that ask for fields, and the choice of the
//! pattern of a locale that suits a skeleton best (Unicode Technical Standard 35, part 4).

use super::cldr::{Locale, RANGE_SKELETONS, SKELETONS};
use std::sync::{Arc, Mutex, PoisonError};

/// A field of a pattern: a letter and how often it is repeated, which is 0 for no field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) letter: u8,
    pub(super) length: u8,
}

/// The kinds of fields, in the order of the bits of a mask of fields.
pub(super) const ERA: usize = 0;
pub(super) const YEAR: usize = 1;
pub(super) const MONTH: usize = 2;
pub(super) const WEEKDAY: usize = 3;
pub(super) const DAY: usize = 4;
pub(super) const DAY_PERIOD: usize = 5;
pub(super) const HOUR: usize = 6;
pub(super) const MINUTE: usize = 7;
pub(super) const SECOND: usize = 8;
pub(super) const FRACTION: usize = 9;
pub(super) const ZONE: usize = 10;
pub(super) const FIELD_COUNT: usize = 11;

/// The fields of a date.
pub(super) const DATE_MASK: u16 = (1 << DAY_PERIOD) - 1;
/// The fields of a time and its zone.
pub(super) const TIME_MASK: u16 = ((1 << FIELD_COUNT) - 1) & !DATE_MASK;

// The forms of a field, which are compared to choose a pattern: positive for numbers, where the
// length is added, and negative for text.
const NARROW: i32 = -0x101;
const SHORTER: i32 = -0x102;
const SHORT: i32 = -0x103;
const LONG: i32 = -0x104;
const NUMERIC: i32 = 0x100;
/// How much another letter for the same thing differs.
const OTHER: i32 = 0x10;

impl Field {
    pub(super) const fn new(letter: u8, length: u8) -> Field {
        Field { letter, length }
    }

    /// Which kind of field this is, or `None` for one that Intl does not use.
    pub(super) fn kind(self) -> Option<usize> {
        Some(match self.letter {
            b'G' => ERA,
            b'y' | b'Y' | b'u' | b'r' | b'U' => YEAR,
            b'M' | b'L' => MONTH,
            b'E' | b'c' | b'e' => WEEKDAY,
            b'd' => DAY,
            b'a' | b'b' | b'B' => DAY_PERIOD,
            b'h' | b'H' | b'K' | b'k' => HOUR,
            b'm' => MINUTE,
            b's' => SECOND,
            b'S' => FRACTION,
            b'z' | b'v' | b'O' | b'V' | b'Z' | b'X' | b'x' => ZONE,
            _ => return None,
        })
    }

    /// The form of the field.
    fn form(self) -> i32 {
        if self.length == 0 {
            return 0;
        }
        let text = match self.length {
            4 => LONG,
            5 => NARROW,
            6 => SHORTER,
            _ => SHORT,
        };
        let number = NUMERIC + i32::from(self.length);
        let is_text = self.length > 2;
        match self.letter {
            b'Y' => number + OTHER,
            b'u' => number + 2 * OTHER,
            b'r' => number + 3 * OTHER,
            b'L' if is_text => text - OTHER,
            b'L' => number + OTHER,
            b'c' if is_text => text - 2 * OTHER,
            b'c' => number + 2 * OTHER,
            b'e' if is_text => text - OTHER,
            b'e' => number + OTHER,
            b'G' | b'U' | b'E' | b'a' | b'z' => text,
            b'M' if is_text => text,
            b'b' | b'O' | b'V' | b'Z' | b'X' | b'x' => text - OTHER,
            b'B' => text - 3 * OTHER,
            b'v' => text - 2 * OTHER,
            b'H' => number + 10 * OTHER,
            b'k' => number + 11 * OTHER,
            b'K' => number + OTHER,
            _ => number,
        }
    }

    /// The shortest field with this form.
    fn shortest(self) -> Field {
        let is_text = self.form() < 0;
        let length = match self.length {
            0 => 0,
            3 if is_text && matches!(self.letter, b'M' | b'L' | b'c' | b'e') => 3,
            length @ 4.. if is_text => length,
            _ => 1,
        };
        Field::new(self.letter, length)
    }
}

/// A piece of a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Text(String),
    Field(Field),
}

/// A pattern: the texts and fields of a formatted date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Pattern(pub(super) Vec<Item>);

impl Pattern {
    /// A pattern from its text, where letters are fields and quotes surround other letters.
    pub(super) fn parse(text: &str) -> Pattern {
        let mut pattern = Pattern::default();
        let mut quoted = false;
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '\'' {
                if characters.next_if_eq(&'\'').is_some() {
                    pattern.push_text("'");
                } else {
                    quoted = !quoted;
                }
            } else if !quoted && character.is_ascii_alphabetic() {
                let mut length = 1;
                while characters.next_if_eq(&character).is_some() {
                    length += 1;
                }
                let field = Field::new(character as u8, length);
                pattern.0.push(Item::Field(field));
            } else {
                pattern.push_text(character.encode_utf8(&mut [0; 4]));
            }
        }
        pattern
    }

    pub(super) fn push_text(&mut self, text: &str) {
        match self.0.last_mut() {
            Some(Item::Text(last)) => last.push_str(text),
            _ => self.0.push(Item::Text(text.to_owned())),
        }
    }

    pub(super) fn extend(&mut self, other: &Pattern) {
        for item in &other.0 {
            match item {
                Item::Text(text) => self.push_text(text),
                Item::Field(field) => self.0.push(Item::Field(*field)),
            }
        }
    }

    /// The text of the pattern, which [`Pattern::parse`] reads.
    pub(super) fn text(&self) -> String {
        let mut out = String::new();
        for item in &self.0 {
            match item {
                Item::Field(field) => {
                    let letters =
                        std::iter::repeat_n(char::from(field.letter), field.length.into());
                    out.extend(letters);
                }
                Item::Text(text) => {
                    let quote = text.contains(|c: char| c.is_ascii_alphabetic());
                    let mark = if quote { "'" } else { "" };
                    out.push_str(mark);
                    out.push_str(&text.replace('\'', "''"));
                    out.push_str(mark);
                }
            }
        }
        out
    }

    pub(super) fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.0.iter().filter_map(|item| match item {
            Item::Field(field) => Some(*field),
            Item::Text(_) => None,
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Changes every hour to the letter of an hour cycle.
    pub(super) fn set_hour_letter(&mut self, letter: u8) {
        for item in &mut self.0 {
            if let Item::Field(field) = item {
                if field.kind() == Some(HOUR) {
                    field.letter = letter;
                }
            }
        }
    }
}

/// `format`, a pattern with the places `{0}`, `{1}` and so on, with `parts` in its places.
pub(super) fn fill(format: &str, parts: &[&Pattern]) -> Pattern {
    let mut filled = Pattern::default();
    for item in Pattern::parse(format).0 {
        let Item::Text(text) = item else {
            filled.0.push(item);
            continue;
        };
        let mut rest = text.as_str();
        while let Some((before, after)) = rest.split_once('{') {
            filled.push_text(before);
            let Some((place, after)) = after.split_once('}') else {
                break;
            };
            if let Some(part) = place.parse().ok().and_then(|at: usize| parts.get(at)) {
                filled.extend(part);
            }
            rest = after;
        }
        filled.push_text(rest);
    }
    filled.0.retain(|item| *item != Item::Text(String::new()));
    filled
}

/// The fields that a pattern has or that are asked for, at most one of each kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Skeleton {
    fields: [Field; FIELD_COUNT],
    /// Whether the fields say nothing of the day period that comes with a 12-hour clock.
    implies_day_period: bool,
}

impl Skeleton {
    pub(super) fn new(fields: impl IntoIterator<Item = Field>) -> Skeleton {
        let mut skeleton = Skeleton::default();
        for field in fields {
            if let Some(kind) = field.kind() {
                skeleton.fields[kind] = field;
            }
        }
        skeleton.complete();
        skeleton
    }

    pub(super) fn parse(text: &str) -> Skeleton {
        Skeleton::new(Pattern::parse(text).fields())
    }

    fn complete(&mut self) {
        let fields = &mut self.fields;
        if fields[MINUTE].length > 0 && fields[FRACTION].length > 0 && fields[SECOND].length == 0 {
            fields[SECOND] = Field::new(b's', 1);
        }
        match fields[HOUR].letter {
            b'h' | b'K' if fields[DAY_PERIOD].length == 0 => {
                fields[DAY_PERIOD] = Field::new(b'a', 1);
                self.implies_day_period = true;
            }
            b'H' | b'k' => fields[DAY_PERIOD] = Field::default(),
            _ => {}
        }
    }

    /// The skeleton with only the fields in `mask`.
    pub(super) fn only(&self, mask: u16) -> Skeleton {
        let kept = self.fields.iter().enumerate();
        let kept = kept.filter(|(kind, _)| mask & 1 << kind != 0);
        Skeleton::new(kept.map(|(_, field)| *field))
    }

    pub(super) fn mask(&self) -> u16 {
        let set = self.fields.iter().enumerate();
        set.filter(|(_, field)| field.length > 0)
            .fold(0, |mask, (kind, _)| mask | 1 << kind)
    }

    /// The fields in order, with the shortest length of the same form.
    fn base(&self) -> [Field; FIELD_COUNT] {
        let mut base = self.fields.map(Field::shortest);
        if self.implies_day_period {
            base[DAY_PERIOD] = Field::default();
        }
        base
    }

    /// How much the fields in `mask` differ from those of `other`, and which of them that lacks.
    fn distance(&self, other: &Skeleton, mask: u16) -> Distance {
        let mut result = Distance::default();
        for kind in 0..FIELD_COUNT {
            let mine = if mask & 1 << kind == 0 {
                0
            } else {
                self.fields[kind].form()
            };
            let theirs = other.fields[kind].form();
            if mine == theirs {
                continue;
            }
            if mine == 0 {
                result.amount += 0x10000;
                result.has_extra = true;
            } else if theirs == 0 {
                result.amount += 0x1000;
                result.missing |= 1 << kind;
            } else {
                result.amount += (mine - theirs).abs();
            }
        }
        result
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Distance {
    amount: i32,
    missing: u16,
    has_extra: bool,
}

// --------------------------------------------------------------------------------- data

/// The date data of a locale for a calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DateData {
    pub(super) locale: Locale,
    /// The calendar by the name it has in the data.
    pub(super) calendar: &'static str,
    /// Whether numeric dates are written as in ISO 8601.
    pub(super) is_iso: bool,
}

/// The numeric dates of ISO 8601, which has no words for dates.
const ISO_PATTERNS: [(&str, &str); 8] = [
    ("format.GyMd", "G y-MM-dd"),
    ("format.MEd", "MM-dd, E"),
    ("format.Md", "MM-dd"),
    ("format.yM", "y-MM"),
    ("format.yMEd", "y-MM-dd, E"),
    ("format.yMd", "y-MM-dd"),
    ("range.Md", "M=MM-dd – MM-dd|d=MM-dd – MM-dd"),
    (
        "range.yMd",
        "y=y-MM-dd – y-MM-dd|M=y-MM-dd – y-MM-dd|d=y-MM-dd – y-MM-dd",
    ),
];

impl DateData {
    /// The value of a key of the calendar, or of the nearest calendar or width that has it. The
    /// order is that of `fallback_of` in `scripts/generate-intl-cldr.py`.
    pub(super) fn get(&self, key: &str) -> Option<&'static str> {
        if self.is_iso {
            let found = ISO_PATTERNS.iter().find(|(known, _)| *known == key);
            if let Some((_, value)) = found {
                return Some(value);
            }
        }
        let mut calendar = self.calendar;
        let mut key = key.to_owned();
        loop {
            if let Some(value) = self.locale.get(&format!("date.{calendar}.{key}")) {
                return (value != "-").then_some(value);
            }
            let (kind, detail) = key.split_once('.').unwrap_or((&key, ""));
            key = match (kind, detail.split_at_checked(1)) {
                ("month" | "day" | "period", Some(("s", width))) => format!("{kind}.f{width}"),
                ("leap", _) if detail != "number" => "leap.number".to_owned(),
                ("era" | "cycle", _) if detail != "a" => format!("{kind}.a"),
                _ => {
                    calendar = match calendar {
                        "gregorian" => return None,
                        "generic" => "gregorian",
                        "dangi" => "chinese",
                        _ => "generic",
                    };
                    key
                }
            };
        }
    }

    pub(super) fn part(&self, key: &str, index: usize) -> &'static str {
        let value = self.get(key).unwrap_or_default();
        value.split('|').nth(index).unwrap_or_default()
    }

    /// The part `<name>=<text>` of a value.
    pub(super) fn named(&self, key: &str, name: &str) -> Option<&'static str> {
        let mut parts = self.get(key)?.split('|');
        parts.find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
    }

    /// The patterns of the locale, built on first use and kept for the last few locales.
    pub(super) fn patterns(self) -> Arc<Patterns> {
        const KEPT: usize = 8;
        static RECENT: Mutex<Vec<Arc<Patterns>>> = Mutex::new(Vec::new());
        let mut recent = RECENT.lock().unwrap_or_else(PoisonError::into_inner);
        let found = match recent.iter().position(|patterns| patterns.data == self) {
            Some(index) => recent.remove(index),
            None => Arc::new(Patterns::new(self)),
        };
        recent.insert(0, found.clone());
        recent.truncate(KEPT);
        found
    }
}

// ------------------------------------------------------------------------------- choice

/// A pattern that a locale has.
struct Candidate {
    skeleton: Skeleton,
    pattern: Pattern,
    /// Whether the locale says which skeleton the pattern is for.
    has_own_skeleton: bool,
}

/// The patterns of a locale for a calendar.
pub(super) struct Patterns {
    data: DateData,
    candidates: Vec<Candidate>,
    /// The skeletons with patterns of ranges, and those patterns by the letter of the greatest
    /// field that differs.
    pub(super) ranges: Vec<(&'static str, &'static str)>,
}

/// The names of the fields that are added to a pattern, and the index of the format for that in
/// the data.
const ADDED: [Option<(&str, usize)>; FIELD_COUNT] = [
    Some(("era", 0)),
    Some(("year", 1)),
    Some(("month", 3)),
    Some(("weekday", 5)),
    Some(("day", 6)),
    None,
    Some(("hour", 7)),
    Some(("minute", 8)),
    Some(("second", 9)),
    None,
    Some(("timeZoneName", 10)),
];

impl Patterns {
    fn new(data: DateData) -> Patterns {
        let mut patterns = Patterns {
            data,
            candidates: Vec::new(),
            ranges: Vec::new(),
        };
        for letter in "GyMEdaHmsSv".chars() {
            let pattern = Pattern::parse(letter.encode_utf8(&mut [0; 4]));
            patterns.add(pattern, None);
        }
        for key in ["styles", "times"] {
            for index in 0..4 {
                patterns.add(style_pattern(data.part(key, index)).1, None);
            }
        }
        for skeleton in SKELETONS {
            if let Some(pattern) = data.get(&format!("format.{skeleton}")) {
                patterns.add(Pattern::parse(pattern), Some(Skeleton::parse(skeleton)));
            }
        }
        // Of equally good patterns, the one whose first field has the first letter wins.
        patterns.candidates.sort_by_key(|candidate| {
            let base = candidate.skeleton.base();
            base.iter()
                .find(|field| field.length > 0)
                .map(|field| field.letter)
        });
        for skeleton in RANGE_SKELETONS {
            if let Some(value) = data.get(&format!("range.{skeleton}")) {
                patterns.ranges.push((skeleton, value));
            }
        }
        patterns
    }

    /// Adds a pattern, whose own skeleton lets it replace one without.
    fn add(&mut self, pattern: Pattern, own: Option<Skeleton>) {
        let skeleton = own.unwrap_or_else(|| Skeleton::new(pattern.fields()));
        let has_own_skeleton = own.is_some();
        let base = skeleton.base();
        let candidates = &mut self.candidates;
        if !has_own_skeleton {
            let same = candidates
                .iter()
                .find(|known| known.skeleton.base() == base);
            if same.is_some_and(|known| !known.has_own_skeleton) {
                return;
            }
        }
        let same = candidates
            .iter_mut()
            .find(|known| known.skeleton.fields == skeleton.fields);
        match same {
            Some(known) if known.has_own_skeleton || !has_own_skeleton => {}
            Some(known) if known.skeleton.base() == base => {
                known.pattern = pattern;
                known.has_own_skeleton = has_own_skeleton;
            }
            _ => candidates.push(Candidate {
                skeleton,
                pattern,
                has_own_skeleton,
            }),
        }
    }

    /// The nearest candidate for the fields of `skeleton` in `mask`.
    fn nearest(&self, skeleton: &Skeleton, mask: u16) -> Option<(&Candidate, Distance)> {
        let mut best: Option<(&Candidate, Distance)> = None;
        for candidate in &self.candidates {
            let distance = skeleton.distance(&candidate.skeleton, mask);
            let is_better = best.is_none_or(|(_, best)| {
                let order = distance.amount.cmp(&best.amount);
                order.is_lt() || order.is_eq() && distance.missing > best.missing
            });
            if is_better {
                best = Some((candidate, distance));
            }
        }
        best
    }

    /// The pattern of a candidate with the lengths that `skeleton` asks for. `keeps_hour` is
    /// whether hours have the length of the pattern.
    fn adjusted(&self, candidate: &Candidate, skeleton: &Skeleton, keeps_hour: bool) -> Pattern {
        let mut pattern = candidate.pattern.clone();
        for item in &mut pattern.0 {
            let Item::Field(field) = item else {
                continue;
            };
            let Some(kind) = field.kind() else {
                continue;
            };
            let asked = skeleton.fields[kind];
            if asked.length == 0 {
                continue;
            }
            let mut asked_length = asked.length;
            if asked.letter == b'E' {
                asked_length = asked_length.max(3);
            }
            let is_own_length = || {
                candidate.has_own_skeleton
                    && (candidate.skeleton.fields[kind].length == asked_length
                        || (field.form() > 0) != (asked.form() > 0))
            };
            let keeps = match kind {
                HOUR if keeps_hour => true,
                MINUTE | SECOND => true,
                _ => is_own_length(),
            };
            if !keeps {
                field.length = asked_length;
            }
            if !matches!(kind, HOUR | MONTH | WEEKDAY | YEAR) {
                field.letter = asked.letter;
            }
        }
        pattern
    }

    /// The best pattern for the fields of `skeleton` in `mask`, with what no candidate has added
    /// in the way of the locale.
    fn best_part(
        &self,
        skeleton: &Skeleton,
        mask: u16,
        numbering: usize,
        keeps_hour: bool,
    ) -> Pattern {
        let Some((candidate, mut distance)) = self.nearest(skeleton, mask) else {
            return Pattern::default();
        };
        let mut pattern = self.adjusted(candidate, skeleton, keeps_hour);
        let mut last_missing = 0;
        while distance.missing != 0 && distance.missing != last_missing {
            const SECONDS: u16 = 1 << SECOND | 1 << FRACTION;
            if distance.missing & SECONDS == 1 << FRACTION && mask & SECONDS == SECONDS {
                self.add_fraction(&mut pattern, skeleton.fields[FRACTION], numbering);
                distance.missing &= !(1 << FRACTION);
                continue;
            }
            last_missing = distance.missing;
            let Some((candidate, next)) = self.nearest(skeleton, last_missing) else {
                break;
            };
            let found = last_missing & !next.missing;
            let added = self.adjusted(candidate, skeleton, keeps_hour);
            let kind = found.checked_ilog2().unwrap_or(0) as usize;
            let mut name = Pattern::default();
            let format = match ADDED.get(kind).copied().flatten() {
                Some((field, index)) => {
                    let key = format!("name.long.field.{field}");
                    name.push_text(self.data.locale.get(&key).unwrap_or_default());
                    self.data.part("append", index)
                }
                None => "{0} ({1})",
            };
            pattern = fill(format, &[&pattern, &added, &name]);
            distance = next;
        }
        pattern
    }

    /// Puts a fraction after the seconds.
    fn add_fraction(&self, pattern: &mut Pattern, fraction: Field, numbering: usize) {
        let second = |item: &Item| matches!(item, Item::Field(field) if field.letter == b's');
        if let Some(at) = pattern.0.iter().position(second) {
            let decimal = super::numbers::decimal_sign(self.data.locale, numbering);
            let added = [Item::Text(decimal.to_owned()), Item::Field(fraction)];
            pattern.0.splice(at + 1..at + 1, added);
        }
    }

    /// The best pattern for a skeleton. `numbering` has the sign before a fraction, and
    /// `keeps_hour` is whether hours have the length that the locale prefers rather than the one
    /// in the skeleton.
    pub(super) fn best(&self, skeleton: &Skeleton, numbering: usize, keeps_hour: bool) -> Pattern {
        let mask = skeleton.mask();
        match self.nearest(skeleton, mask) {
            Some((candidate, distance)) if distance.missing == 0 && !distance.has_extra => {
                return self.adjusted(candidate, skeleton, keeps_hour);
            }
            _ => {}
        }
        let part = |part: u16| match mask & part {
            0 => Pattern::default(),
            mask => self.best_part(skeleton, mask, numbering, keeps_hour),
        };
        let (date, time) = (part(DATE_MASK), part(TIME_MASK));
        if date.is_empty() || time.is_empty() {
            return if date.is_empty() { time } else { date };
        }
        let style = match (
            skeleton.fields[MONTH].length,
            skeleton.fields[WEEKDAY].length,
        ) {
            (4, 1..) => 0,
            (4, 0) => 1,
            (3, _) => 2,
            _ => 3,
        };
        fill(self.data.part("join-at", style), &[&time, &date])
    }
}

/// A style of the data as the digits it asks for, if any, and its pattern.
pub(super) fn style_pattern(text: &str) -> (&str, Pattern) {
    let (digits, pattern) = text.split_once('~').unwrap_or(("", text));
    (digits, Pattern::parse(pattern))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(locale: &str, skeleton: &str) -> String {
        let data = DateData {
            locale: Locale::named(locale).expect("available"),
            calendar: "gregorian",
            is_iso: false,
        };
        let skeleton = Skeleton::parse(skeleton);
        data.patterns().best(&skeleton, 0, false).text()
    }

    #[test]
    fn patterns_round_trip() {
        for text in [
            "d. MMMM y 'um' HH:mm",
            "h 'o''clock' a",
            "yyyy年M月d日",
            "''yy",
        ] {
            let pattern = Pattern::parse(text);
            assert_eq!(Pattern::parse(&pattern.text()), pattern, "{text}");
        }
        let (one, two) = (Pattern::parse("H:mm"), Pattern::parse("d.M."));
        assert_eq!(fill("{1} 'um' {0}", &[&one, &two]).text(), "d.M'. um 'H:mm");
    }

    #[test]
    fn the_best_pattern_is_adjusted_and_completed() {
        assert_eq!(best("en", "yMMMd"), "MMM d, y");
        assert_eq!(best("en", "yyMMdd"), "MM/dd/yy");
        assert_eq!(best("en", "yMMMMEEEEd"), "EEEE, MMMM d, y");
        assert_eq!(best("en", "hm"), "h:mm\u{202f}a");
        assert_eq!(best("en", "Hms"), "HH:mm:ss");
        assert_eq!(best("en", "msSSS"), "mm:ss.SSS");
        assert_eq!(best("de", "yMMMMdHm"), "d. MMMM y' um 'HH:mm");
        assert_eq!(best("en", "yMdhmz"), "M/d/y, h:mm\u{202f}a z");
    }
}
