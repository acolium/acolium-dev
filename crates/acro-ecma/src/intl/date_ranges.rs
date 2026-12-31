//! Ranges of dates and times: which fields both ends share, and the pattern of a locale for the
//! others.

use super::date_patterns::{
    DAY, DateData, ERA, Field, HOUR, Item, MONTH, Pattern, Skeleton, YEAR, fill,
};
use super::dates::{Fields, Formatter, Moment};
use super::numbers::Part;

/// The fields that can be the greatest one that differs, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Difference {
    Era,
    Year,
    Month,
    Day,
    HalfDay,
    Hour,
    Minute,
    Second,
    Fraction,
}

impl Difference {
    /// The greatest field in which two moments differ.
    fn between(formatter: &Formatter, start: &Moment, end: &Moment) -> Option<Difference> {
        let from = Fields::new(formatter.calendar, start.date);
        let to = Fields::new(formatter.calendar, end.date);
        let (early, late) = (start.time, end.time);
        let differs = [
            (Difference::Era, from.era != to.era),
            (Difference::Year, from.era_year != to.era_year),
            (Difference::Month, from.month_code != to.month_code),
            (Difference::Day, from.date.day != to.date.day),
            (Difference::HalfDay, early.hour / 12 != late.hour / 12),
            (Difference::Hour, early.hour != late.hour),
            (Difference::Minute, early.minute != late.minute),
            (Difference::Second, early.second != late.second),
            (Difference::Fraction, early.millisecond != late.millisecond),
        ];
        let found = differs.iter().find(|(_, differs)| *differs);
        found.map(|(difference, _)| *difference)
    }

    /// The least field that a letter of a pattern shows.
    fn of_letter(letter: u8) -> Difference {
        match letter {
            b'y' | b'Y' | b'u' | b'U' | b'r' => Difference::Year,
            b'M' | b'L' => Difference::Month,
            b'd' | b'E' | b'e' | b'c' => Difference::Day,
            b'a' | b'b' | b'B' => Difference::HalfDay,
            b'h' | b'H' | b'k' | b'K' => Difference::Hour,
            b'm' => Difference::Minute,
            b's' => Difference::Second,
            b'S' => Difference::Fraction,
            _ => Difference::Era,
        }
    }

    /// Whether fields show nothing as small as this one.
    fn is_hidden(self, mut fields: impl Iterator<Item = Field>) -> bool {
        !fields.any(|field| self <= Difference::of_letter(field.letter))
    }

    /// The letters of this field in the data.
    fn letters(self) -> &'static [&'static str] {
        match self {
            Difference::Era => &["G"],
            Difference::Year => &["y"],
            Difference::Month => &["M"],
            Difference::Day => &["d"],
            Difference::HalfDay => &["a", "B"],
            Difference::Hour => &["h", "H"],
            Difference::Minute => &["m"],
            Difference::Second | Difference::Fraction => &[],
        }
    }
}

/// How to write a range.
enum Layout {
    /// A pattern for the start and one for the end, or the other way round.
    Split(Pattern, Pattern, bool),
    /// A pattern for each end.
    Both(Pattern),
}

/// The fields of a skeleton as letters with their lengths.
type Letters = Vec<Field>;

fn length_of(letters: &[Field], letter: u8) -> u8 {
    let found = letters.iter().find(|field| field.letter == letter);
    found.map_or(0, |field| field.length)
}

fn letters_of(skeleton: &str) -> Letters {
    Pattern::parse(skeleton).fields().collect()
}

fn text_of(letters: &[Field]) -> String {
    Pattern(letters.iter().map(|field| Item::Field(*field)).collect()).text()
}

/// The skeleton of a locale that is nearest to the one that is asked for.
struct Match {
    skeleton: &'static str,
    /// Whether it is the same skeleton.
    is_exact: bool,
}

/// A date or time skeleton with the lengths that the skeletons of ranges have.
fn normalized(fields: &[Field]) -> Letters {
    // The letters of the data for ranges come last.
    let known = |letter: u8| b"yMEdhHkKmzv".iter().position(|&known| known == letter);
    let mut letters: Letters = fields.to_vec();
    letters.sort_by_key(|field| known(field.letter).map_or(0, |at| at + 1));
    for field in &mut letters {
        field.length = match (field.letter, field.length) {
            (b'M', length @ 3..) => length.min(5),
            (b'E', length @ 4..) => length.min(5),
            (b'M' | b'E' | b'd' | b'h' | b'H' | b'k' | b'K' | b'm' | b'z' | b'v', _) => 1,
            (_, length) => length,
        };
    }
    letters
}

/// The nearest skeleton with patterns of ranges, or `None` when each has other fields.
fn nearest(ranges: &[(&'static str, &'static str)], wanted: &[Field]) -> Option<Match> {
    const OTHER_FIELD: u32 = 0x1000;
    let mut best: Option<(u32, &'static str)> = None;
    for (skeleton, _) in ranges {
        let known = letters_of(skeleton);
        let mut distance = 0;
        for letter in b'A'..=b'z' {
            let (mine, theirs) = (length_of(wanted, letter), length_of(&known, letter));
            if mine == theirs {
                continue;
            }
            distance += if mine == 0 || theirs == 0 {
                OTHER_FIELD
            } else if letter == b'M' && (mine <= 2) != (theirs <= 2) {
                0x100
            } else {
                u32::from(mine.abs_diff(theirs))
            };
        }
        if best.is_none_or(|(least, _)| distance < least) {
            best = Some((distance, skeleton));
        }
    }
    let (distance, skeleton) = best?;
    (distance < OTHER_FIELD).then_some(Match {
        skeleton,
        is_exact: distance == 0,
    })
}

/// The pattern of a range of a skeleton of the data for a difference.
fn range_pattern(
    ranges: &[(&'static str, &'static str)],
    skeleton: &str,
    difference: Difference,
) -> Option<&'static str> {
    let (_, value) = ranges.iter().find(|(known, _)| *known == skeleton)?;
    let find = |letter: &&str| {
        let mut patterns = value.split('|');
        patterns.find_map(|pattern| pattern.strip_prefix(*letter)?.strip_prefix('='))
    };
    difference.letters().iter().find_map(find)
}

/// A pattern of a range with the lengths of `wanted` instead of those of `known`, which are the
/// skeleton it is for.
fn adjusted(pattern: &str, wanted: &[Field], known: &[Field]) -> Pattern {
    let mut pattern = Pattern::parse(pattern);
    for item in &mut pattern.0 {
        if let Item::Field(field) = item {
            let letter = if field.letter == b'L' {
                b'M'
            } else {
                field.letter
            };
            let (from, to) = (length_of(known, letter), length_of(wanted, letter));
            if field.length == from && to > from {
                field.length = to;
            }
        }
    }
    pattern
}

/// Splits the pattern of a range where a field comes for the second time.
fn split(pattern: Pattern, is_reversed: bool) -> Layout {
    let mut seen: Vec<u8> = Vec::new();
    let again = pattern.0.iter().position(|item| {
        let Item::Field(field) = item else {
            return false;
        };
        let is_known = seen.contains(&field.letter);
        seen.push(field.letter);
        is_known
    });
    let mut first = pattern;
    let second = first.0.split_off(again.unwrap_or(first.0.len()));
    Layout::Split(first, Pattern(second), is_reversed)
}

fn split_text(pattern: &str, wanted: &[Field], known: &[Field]) -> Layout {
    let (pattern, is_reversed) = match pattern.strip_prefix("latestFirst:") {
        Some(rest) => (rest, true),
        None => (pattern.trim_start_matches("earliestFirst:"), false),
    };
    split(adjusted(pattern, wanted, known), is_reversed)
}

/// The ranges in one pattern.
struct Ranges<'a> {
    formatter: &'a Formatter,
    /// The fields of the pattern of a single date.
    date: Letters,
    time: Letters,
    hour_letter: Option<u8>,
}

impl Ranges<'_> {
    fn data(&self) -> DateData {
        self.formatter.data
    }

    /// The best pattern of a single date for fields.
    fn best(&self, fields: &[Field]) -> Pattern {
        let skeleton = Skeleton::new(fields.iter().copied());
        let mut pattern = self
            .data()
            .patterns()
            .best(&skeleton, self.formatter.numbering, true);
        if let Some(letter) = self.hour_letter {
            pattern.set_hour_letter(letter);
        }
        pattern
    }

    /// The layout for a date without a time.
    fn of_date(&self, difference: Difference) -> Option<Layout> {
        let patterns = self.data().patterns();
        let ranges = &patterns.ranges;
        let mut wanted = normalized(&self.date);
        let mut found = nearest(ranges, &wanted)?;
        let mut known = letters_of(found.skeleton);
        // Differences greater than the fields need more of them, one at a time.
        for step in [
            Difference::Day,
            Difference::Month,
            Difference::Year,
            Difference::Era,
        ] {
            let mut pattern = range_pattern(ranges, found.skeleton, step);
            let mut is_extended = false;
            let (mut longer, mut known_longer) = (wanted.clone(), known.clone());
            if pattern.is_none() && !step.is_hidden(known.iter().copied()) {
                let letter = step.letters()[0].as_bytes()[0];
                longer.insert(0, Field::new(letter, 1));
                known_longer.insert(0, Field::new(letter, 1));
                pattern = range_pattern(ranges, &text_of(&known_longer), step);
                if pattern.is_none() && found.is_exact {
                    if let Some(other) = nearest(ranges, &known_longer) {
                        pattern = range_pattern(ranges, other.skeleton, step);
                        known_longer = letters_of(other.skeleton);
                    }
                }
                is_extended = pattern.is_some();
            }
            if step == difference {
                return Some(split_text(pattern?, &longer, &known_longer));
            }
            if is_extended && step == Difference::Month {
                let text = text_of(&known_longer);
                let same = ranges.iter().find(|(skeleton, _)| *skeleton == text)?;
                (wanted, known) = (longer, known_longer);
                found.skeleton = same.0;
            }
        }
        None
    }

    /// The layout of the time of a date.
    fn of_time(&self, difference: Difference) -> Option<Layout> {
        let patterns = self.data().patterns();
        // The data has these letters for all others that mean the same.
        let mut wanted = normalized(&self.time);
        wanted.retain(|field| !matches!(field.letter, b'a' | b'b'));
        for field in &mut wanted {
            field.letter = match field.letter {
                b'z' => b'v',
                b'K' => b'h',
                b'k' => b'H',
                letter => letter,
            };
        }
        let found = nearest(&patterns.ranges, &wanted)?;
        let pattern = |difference| range_pattern(&patterns.ranges, found.skeleton, difference);
        let text = match difference {
            Difference::HalfDay => {
                pattern(Difference::HalfDay).or_else(|| pattern(Difference::Hour))
            }
            _ => pattern(difference),
        };
        let layout = split_text(text?, &wanted, &letters_of(found.skeleton));
        let Layout::Split(mut first, mut second, is_reversed) = layout else {
            return Some(layout);
        };
        let zone = self.time.iter().find(|field| field.letter == b'z');
        for item in first.0.iter_mut().chain(&mut second.0) {
            match item {
                Item::Field(field) if field.letter == b'v' => {
                    *field = zone.copied().unwrap_or(*field);
                }
                Item::Field(field) if field.kind() == Some(HOUR) => {
                    field.letter = self.hour_letter.unwrap_or(field.letter);
                }
                _ => {}
            }
        }
        Some(Layout::Split(first, second, is_reversed))
    }

    /// The layout of a date with a time.
    fn of_both(&self, difference: Difference) -> Option<Layout> {
        if difference >= Difference::HalfDay {
            let Layout::Split(first, second, is_reversed) = self.of_time(difference)? else {
                return None;
            };
            let mut time = first;
            time.extend(&second);
            let joined = fill(self.join(), &[&time, &self.best(&self.date)]);
            return Some(split(joined, is_reversed));
        }
        // Both ends need all fields that differ or are smaller.
        let steps = [
            (Difference::Day, DAY, b'd'),
            (Difference::Month, MONTH, b'M'),
            (Difference::Year, YEAR, b'y'),
            (Difference::Era, ERA, b'G'),
        ];
        let mut fields: Letters = self.date.iter().chain(&self.time).copied().collect();
        for (step, kind, letter) in steps {
            let is_missing = !fields.iter().any(|field| field.kind() == Some(kind));
            if is_missing {
                fields.push(Field::new(letter, 1));
            }
            if step == difference {
                return is_missing.then(|| Layout::Both(self.best(&fields)));
            }
        }
        None
    }

    /// The format that joins a date with the times of a range.
    fn join(&self) -> &'static str {
        let data = DateData {
            calendar: "gregorian",
            ..self.data()
        };
        data.part("join", 2)
    }

    fn layout(&self, difference: Difference) -> Option<Layout> {
        if self.time.is_empty() {
            return self.of_date(difference);
        }
        if !self.date.is_empty() {
            return self.of_both(difference);
        }
        if difference >= Difference::HalfDay {
            return self.of_time(difference);
        }
        // Times of different days need the date.
        let mut fields = letters_of("yMd");
        if difference == Difference::Era {
            fields.push(Field::new(b'G', 1));
        }
        fields.extend(&self.time);
        Some(Layout::Both(self.best(&fields)))
    }
}

impl Formatter {
    /// The parts of a range, with whether they belong to its start, its end or both. The pattern
    /// is that of a single date, with the special numbers of its style.
    pub(super) fn format_range(
        &self,
        pattern: &Pattern,
        digits: &str,
        start: &Moment,
        end: &Moment,
    ) -> Vec<(Part, &'static str)> {
        let single = |pattern: &Pattern, digits: &str, moment: &Moment| {
            let parts = self.format(pattern, digits, moment);
            parts.into_iter().map(|part| (part, "shared")).collect()
        };
        let difference = Difference::between(self, start, end);
        let Some(difference) = difference.filter(|found| !found.is_hidden(pattern.fields())) else {
            return single(pattern, digits, start);
        };
        let is_date = |field: &Field| field.kind().is_some_and(|kind| kind <= DAY);
        let fields: Vec<Field> = pattern.fields().collect();
        let hour = fields.iter().find(|field| field.kind() == Some(HOUR));
        let ranges = Ranges {
            formatter: self,
            date: fields.iter().copied().filter(is_date).collect(),
            time: fields
                .iter()
                .copied()
                .filter(|field| !is_date(field))
                .collect(),
            hour_letter: hour.map(|field| field.letter),
        };
        let mut parts: Vec<Part> = Vec::new();
        match ranges.layout(difference) {
            Some(Layout::Split(first, second, is_reversed)) => {
                let (one, two) = if is_reversed {
                    (end, start)
                } else {
                    (start, end)
                };
                parts.extend(self.format(&first, "", one));
                parts.extend(self.format(&second, "", two));
            }
            Some(Layout::Both(pattern)) => self.both(&pattern, "", start, end, &mut parts),
            None if difference >= Difference::HalfDay && !ranges.date.is_empty() => {
                // The date only once, and then the times.
                let time = ranges.best(&normalized(&ranges.time));
                let date = ranges.best(&normalized(&ranges.date));
                let join = ranges.join();
                let (places, is_date_first) = match (join.find("{0}"), join.find("{1}")) {
                    (Some(time), Some(date)) if date < time => ("{1}", true),
                    _ => ("{0}", false),
                };
                let (before, rest) = join.split_once(places).unwrap_or(("", join));
                let other = if is_date_first { "{0}" } else { "{1}" };
                let (between, after) = rest.split_once(other).unwrap_or((rest, ""));
                let literal = |text: &str, parts: &mut Vec<Part>| {
                    parts.extend(self.format(&Pattern::parse(text), "", start));
                };
                literal(before, &mut parts);
                if is_date_first {
                    parts.extend(self.format(&date, "", start));
                    literal(between, &mut parts);
                    self.both(&time, "", start, end, &mut parts);
                } else {
                    self.both(&time, "", start, end, &mut parts);
                    literal(between, &mut parts);
                    parts.extend(self.format(&date, "", start));
                }
                literal(after, &mut parts);
            }
            None => self.both(pattern, digits, start, end, &mut parts),
        }
        with_sources(parts)
    }

    /// Both ends in the same pattern.
    fn both(
        &self,
        pattern: &Pattern,
        digits: &str,
        start: &Moment,
        end: &Moment,
        parts: &mut Vec<Part>,
    ) {
        let between = self.data.get("between").unwrap_or("{0} – {1}");
        let (before, rest) = between.split_once("{0}").unwrap_or(("", between));
        let (middle, after) = rest.split_once("{1}").unwrap_or((rest, ""));
        let literal = |text: &str, parts: &mut Vec<Part>| {
            if !text.is_empty() {
                let value = text.to_owned();
                let kind = "literal";
                parts.push(Part { kind, value });
            }
        };
        literal(before, parts);
        parts.extend(self.format(pattern, digits, start));
        literal(middle, parts);
        parts.extend(self.format(pattern, digits, end));
        literal(after, parts);
    }
}

/// Says where the parts of a range belong: each end reaches from the first to the last of the
/// fields that come twice, and what is outside belongs to both.
fn with_sources(parts: Vec<Part>) -> Vec<(Part, &'static str)> {
    let mut merged: Vec<Part> = Vec::with_capacity(parts.len());
    for part in parts {
        match merged.last_mut() {
            Some(last) if last.kind == "literal" && part.kind == "literal" => {
                last.value.push_str(&part.value);
            }
            _ => merged.push(part),
        }
    }
    let (mut start, mut end) = ((usize::MAX, 0), (usize::MAX, 0));
    for (index, part) in merged.iter().enumerate() {
        if part.kind == "literal" {
            continue;
        }
        let again = merged
            .iter()
            .skip(index + 1)
            .position(|other| other.kind == part.kind);
        if let Some(again) = again {
            let again = index + 1 + again;
            start = (start.0.min(index), start.1.max(index));
            end = (end.0.min(again), end.1.max(again));
        }
    }
    let source = |index: usize| match index {
        _ if (start.0..=start.1).contains(&index) => "startRange",
        _ if (end.0..=end.1).contains(&index) => "endRange",
        _ => "shared",
    };
    let parts = merged.into_iter().enumerate();
    parts.map(|(index, part)| (part, source(index))).collect()
}
