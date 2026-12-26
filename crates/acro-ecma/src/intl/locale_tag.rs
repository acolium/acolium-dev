//! Unicode BCP 47 locale identifiers (UTS 35): parsing, canonicalization and likely subtags.
//!
//! A tag is parsed into [`LocaleTag`] only when it is structurally valid, so everything after
//! parsing works on known-good subtags. Subtags are lowercase until they are written.

use super::locale_data::{self, LIKELY_BY_LANGUAGE, LIKELY_OTHER};
use crate::packed::texts;

texts!(static LANGUAGE_ALIASES = locale_data::LANGUAGE_ALIASES, 0, 1);
texts!(static LANGUAGE_RULES = locale_data::LANGUAGE_RULES, 0, 1, 2, 3);
texts!(static SCRIPT_ALIASES = locale_data::SCRIPT_ALIASES, 0, 1);
texts!(static REGION_ALIASES = locale_data::REGION_ALIASES, 0, 1);
texts!(static VARIANT_ALIASES = locale_data::VARIANT_ALIASES, 0, 1);
texts!(static SUBDIVISION_ALIASES = locale_data::SUBDIVISION_ALIASES, 0, 1);
texts!(static VALUE_ALIASES = locale_data::VALUE_ALIASES, 0, 1, 2);
use core::fmt::{self, Write};

/// A language identifier: `unicode_language_id`. The script is in title case and the region in
/// upper case; a missing one is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LanguageId {
    pub(crate) language: String,
    pub(crate) script: String,
    pub(crate) region: String,
    pub(crate) variants: Vec<String>,
}

/// A locale identifier: `unicode_locale_id`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LocaleTag {
    pub(crate) id: LanguageId,
    /// The attributes of the `-u-` extension.
    pub(crate) attributes: Vec<String>,
    /// The keywords of the `-u-` extension. The value `true` is empty.
    pub(crate) keywords: Vec<(String, String)>,
    transform: Option<Transform>,
    /// Extensions with other singletons, each with its subtags.
    others: Vec<(char, String)>,
    /// The subtags after `-x-`, or nothing.
    private: String,
}

/// The `-t-` extension.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Transform {
    language: Option<LanguageId>,
    fields: Vec<(String, String)>,
}

fn is_alpha(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn is_alphanumeric(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(crate) fn is_language(text: &str) -> bool {
    matches!(text.len(), 2..=3 | 5..=8) && is_alpha(text)
}

pub(crate) fn is_script(text: &str) -> bool {
    text.len() == 4 && is_alpha(text)
}

pub(crate) fn is_region(text: &str) -> bool {
    match text.len() {
        2 => is_alpha(text),
        3 => text.bytes().all(|byte| byte.is_ascii_digit()),
        _ => false,
    }
}

pub(crate) fn is_variant(text: &str) -> bool {
    let long = matches!(text.len(), 5..=8);
    let short = text.len() == 4 && text.starts_with(|first: char| first.is_ascii_digit());
    (long || short) && is_alphanumeric(text)
}

fn is_value_part(text: &str) -> bool {
    matches!(text.len(), 3..=8) && is_alphanumeric(text)
}

/// Whether `text` matches the `type` nonterminal: the value of a `-u-` keyword.
pub(crate) fn is_value(text: &str) -> bool {
    text.split('-').all(is_value_part)
}

/// Whether `text` is a `-u-` key.
fn is_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphanumeric() && bytes[1].is_ascii_alphabetic()
}

/// Whether `text` is a `-t-` field key.
fn is_field_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1].is_ascii_digit()
}

pub(crate) fn title_case(text: &str) -> String {
    let mut out = text.to_ascii_lowercase();
    if let Some(first) = out.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    out
}

/// The subtags of a tag in lower case, read one at a time.
struct Subtags<'t> {
    rest: core::iter::Peekable<core::str::Split<'t, char>>,
}

impl<'t> Subtags<'t> {
    fn next_if(&mut self, accepts: impl Fn(&str) -> bool) -> Option<&'t str> {
        self.rest.next_if(|subtag| accepts(subtag))
    }

    /// The subtags that `accepts` takes, joined.
    fn join_while(&mut self, accepts: impl Fn(&str) -> bool) -> String {
        let mut out = String::new();
        while let Some(subtag) = self.next_if(&accepts) {
            if !out.is_empty() {
                out.push('-');
            }
            out.push_str(subtag);
        }
        out
    }

    /// A language identifier, or `None` for a duplicate variant or no language.
    fn language_id(&mut self) -> Option<LanguageId> {
        let mut id = LanguageId {
            language: self.next_if(is_language)?.to_owned(),
            ..LanguageId::default()
        };
        if let Some(script) = self.next_if(is_script) {
            id.script = title_case(script);
        }
        if let Some(region) = self.next_if(is_region) {
            id.region = region.to_ascii_uppercase();
        }
        while let Some(variant) = self.next_if(is_variant) {
            if id.variants.iter().any(|known| known == variant) {
                return None;
            }
            id.variants.push(variant.to_owned());
        }
        Some(id)
    }

    fn transform(&mut self) -> Option<Transform> {
        let mut transform = Transform::default();
        if self.rest.peek().is_some_and(|subtag| is_language(subtag)) {
            transform.language = Some(self.language_id()?);
        }
        while let Some(key) = self.next_if(is_field_key) {
            let value = self.join_while(is_value_part);
            if value.is_empty() {
                return None;
            }
            transform.fields.push((key.to_owned(), value));
        }
        (transform.language.is_some() || !transform.fields.is_empty()).then_some(transform)
    }
}

impl LocaleTag {
    /// IsStructurallyValidLanguageTag: the parts of `tag`, or `None` when it is malformed.
    pub(crate) fn parse(tag: &str) -> Option<LocaleTag> {
        if !tag.is_ascii() {
            return None;
        }
        let lower = tag.to_ascii_lowercase();
        let mut subtags = Subtags {
            rest: lower.split('-').peekable(),
        };
        let mut out = LocaleTag {
            id: subtags.language_id()?,
            ..LocaleTag::default()
        };
        let mut seen_unicode = false;
        while let Some(singleton) = subtags.rest.next() {
            let mut bytes = singleton.bytes();
            let (Some(letter), None) = (bytes.next(), bytes.next()) else {
                return None;
            };
            match letter {
                b'x' => {
                    let accepts = |part: &str| matches!(part.len(), 1..=8) && is_alphanumeric(part);
                    out.private = subtags.join_while(accepts);
                    if out.private.is_empty() || subtags.rest.next().is_some() {
                        return None;
                    }
                }
                b'u' => {
                    if core::mem::replace(&mut seen_unicode, true) {
                        return None;
                    }
                    while let Some(attribute) = subtags.next_if(is_value_part) {
                        out.attributes.push(attribute.to_owned());
                    }
                    while let Some(key) = subtags.next_if(is_key) {
                        let value = subtags.join_while(is_value_part);
                        // The first keyword of a key wins.
                        if out.keyword(key).is_none() {
                            out.keywords.push((key.to_owned(), value));
                        }
                    }
                    if out.attributes.is_empty() && out.keywords.is_empty() {
                        return None;
                    }
                }
                b't' => {
                    if out.transform.is_some() {
                        return None;
                    }
                    out.transform = Some(subtags.transform()?);
                }
                _ if letter.is_ascii_alphanumeric() => {
                    let letter = char::from(letter);
                    let accepts = |part: &str| matches!(part.len(), 2..=8) && is_alphanumeric(part);
                    let parts = subtags.join_while(accepts);
                    if parts.is_empty() || out.others.iter().any(|(known, _)| *known == letter) {
                        return None;
                    }
                    out.others.push((letter, parts));
                }
                _ => return None,
            }
        }
        Some(out)
    }

    /// CanonicalizeUnicodeLocaleId.
    pub(crate) fn canonicalize(&mut self) {
        self.id.canonicalize();
        self.attributes.sort_unstable();
        self.attributes.dedup();
        for (key, value) in &mut self.keywords {
            canonicalize_value(key, value);
            if value == "true" {
                value.clear();
            }
        }
        self.keywords.sort_unstable();
        if let Some(transform) = &mut self.transform {
            if let Some(language) = &mut transform.language {
                language.canonicalize();
            }
            for (key, value) in &mut transform.fields {
                canonicalize_value(key, value);
            }
            transform.fields.sort_by(|one, two| one.0.cmp(&two.0));
        }
        self.others.sort_unstable();
    }

    /// Whether this is a language identifier: a tag without extensions.
    pub(crate) fn is_language_id(&self) -> bool {
        self.attributes.is_empty()
            && self.keywords.is_empty()
            && self.transform.is_none()
            && self.others.is_empty()
            && self.private.is_empty()
    }

    /// The value of a `-u-` keyword.
    pub(crate) fn keyword(&self, key: &str) -> Option<&str> {
        let found = self.keywords.iter().find(|(known, _)| known == key);
        found.map(|(_, value)| value.as_str())
    }

    /// Adds a `-u-` keyword or replaces its value.
    pub(crate) fn set_keyword(&mut self, key: &str, value: &str) {
        match self.keywords.iter_mut().find(|(known, _)| known == key) {
            Some((_, old)) => value.clone_into(old),
            None => self.keywords.push((key.to_owned(), value.to_owned())),
        }
    }
}

/// Replaces an alias of a keyword's or field's value.
fn canonicalize_value(key: &str, value: &mut String) {
    let found = if key == "rg" || key == "sd" {
        SUBDIVISION_ALIASES.value(value)
    } else {
        let text = |row, column| VALUE_ALIASES.text(row, column);
        (0..VALUE_ALIASES.len())
            .find(|&row| text(row, 0) == Some(key) && text(row, 1) == Some(value))
            .and_then(|row| text(row, 2))
    };
    if let Some(canonical) = found {
        canonical.clone_into(value);
    }
}

impl LanguageId {
    fn canonicalize(&mut self) {
        self.variants.sort_unstable();
        self.replace_language();
        if let Some(script) = SCRIPT_ALIASES.value(&self.script) {
            script.clone_into(&mut self.script);
        }
        if let Some(regions) = REGION_ALIASES.value(&self.region) {
            self.region = self.preferred_region(regions);
        }
        for variant in &mut self.variants {
            if let Some(canonical) = VARIANT_ALIASES.value(variant) {
                canonical.clone_into(variant);
            }
        }
        self.variants.sort_unstable();
        self.variants.dedup();
    }

    /// Applies language aliases until none matches.
    fn replace_language(&mut self) {
        // CLDR's aliases do not form cycles; the bound only guards against bad data.
        for _ in 0..8 {
            let mut rules = (0..LANGUAGE_RULES.len()).filter_map(|row| {
                let text = |column| LANGUAGE_RULES.text(row, column);
                Some((text(0)?, text(1)?, text(2)?, text(3)?))
            });
            let rule = rules.find(|(language, region, variants, _)| {
                (*language == "und" || *language == self.language)
                    && (region.is_empty() || *region == self.region)
                    && (variants.is_empty()
                        || variants
                            .split('-')
                            .all(|variant| self.variants.iter().any(|own| own == variant)))
            });
            let replacement = if let Some((_, region, variants, replacement)) = rule {
                if !region.is_empty() {
                    self.region.clear();
                }
                if !variants.is_empty() {
                    self.variants
                        .retain(|own| !variants.split('-').any(|variant| variant == own));
                }
                replacement
            } else if let Some(replacement) = LANGUAGE_ALIASES.value(&self.language) {
                replacement
            } else {
                return;
            };
            self.replace_with(replacement);
        }
    }

    /// Takes the language of a replacement, and its other subtags where this has none.
    fn replace_with(&mut self, replacement: &str) {
        for (index, part) in replacement.split('-').enumerate() {
            if index == 0 {
                if part != "und" {
                    part.clone_into(&mut self.language);
                }
            } else if is_script(part) {
                if self.script.is_empty() {
                    part.clone_into(&mut self.script);
                }
            } else if is_region(part) {
                if self.region.is_empty() {
                    part.clone_into(&mut self.region);
                }
            } else if !self.variants.iter().any(|own| own == part) {
                self.variants.push(part.to_owned());
            }
        }
    }

    /// The region that replaces a former region: the likely one for the language and script if
    /// it is one of `regions`, and otherwise the first.
    fn preferred_region(&self, regions: &str) -> String {
        let mut likely = LanguageId {
            language: self.language.clone(),
            script: self.script.clone(),
            ..LanguageId::default()
        };
        likely.maximize();
        let found = regions.split(' ').find(|region| *region == likely.region);
        found
            .or_else(|| regions.split(' ').next())
            .unwrap_or_default()
            .to_owned()
    }

    /// Add Likely Subtags: fills in the script and region, and replaces `und`. Subtags stay as
    /// they are when nothing is known of the language.
    pub(crate) fn maximize(&mut self) {
        let known = self.language != "und";
        if known && !self.script.is_empty() && !self.region.is_empty() {
            return;
        }
        let keys: [(&str, &str); 4] = [
            (&self.script, &self.region),
            ("", &self.region),
            (&self.script, ""),
            ("", ""),
        ];
        let found = keys
            .iter()
            .find_map(|&(script, region)| likely(&self.language, script, region));
        let Some((language, script, region)) = found else {
            return;
        };
        if !known {
            language.clone_into(&mut self.language);
        }
        if self.script.is_empty() {
            script.clone_into(&mut self.script);
        }
        if self.region.is_empty() {
            region.clone_into(&mut self.region);
        }
    }

    /// Remove Likely Subtags.
    pub(crate) fn minimize(&mut self) {
        let mut full = self.clone();
        full.maximize();
        let candidates = [
            (String::new(), String::new()),
            (String::new(), full.region.clone()),
            (full.script.clone(), String::new()),
        ];
        for (script, region) in candidates {
            let candidate = LanguageId {
                language: full.language.clone(),
                script,
                region,
                variants: self.variants.clone(),
            };
            let mut maximized = candidate.clone();
            maximized.maximize();
            if maximized == full {
                *self = candidate;
                return;
            }
        }
        *self = full;
    }
}

/// The likely (language, script, region) of a language, script and region, each of which may be
/// empty; `None` when CLDR does not list exactly this combination.
fn likely(
    language: &str,
    script: &str,
    region: &str,
) -> Option<(&'static str, &'static str, &'static str)> {
    fn find(records: &'static str, key: &str, width: usize) -> Option<&'static str> {
        let record = |index: usize| records.get(index * width..(index + 1) * width);
        let (mut low, mut high) = (0, records.len() / width);
        while low < high {
            let middle = low + (high - low) / 2;
            let found = record(middle)?;
            match found.get(..key.len())?.cmp(key) {
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
                core::cmp::Ordering::Equal => return Some(found),
            }
        }
        None
    }
    if language.len() > 3 {
        return None;
    }
    if script.is_empty() && region.is_empty() && language != "und" {
        let found = find(LIKELY_BY_LANGUAGE, &format!("{language:3}"), 10)?;
        return Some((
            found.get(..3)?.trim_end(),
            found.get(3..7)?,
            found.get(7..)?.trim_end(),
        ));
    }
    let found = find(
        LIKELY_OTHER,
        &format!("{language:3}{script:4}{region:3}"),
        20,
    )?;
    Some((
        found.get(10..13)?.trim_end(),
        found.get(13..17)?,
        found.get(17..)?.trim_end(),
    ))
}

impl fmt::Display for LanguageId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.language)?;
        for part in [&self.script, &self.region] {
            if !part.is_empty() {
                write!(out, "-{part}")?;
            }
        }
        for variant in &self.variants {
            write!(out, "-{variant}")?;
        }
        Ok(())
    }
}

impl fmt::Display for LocaleTag {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", self.id)?;
        // Extensions are in the order of their singletons.
        let mut extensions: Vec<(char, String)> = self.others.clone();
        if !self.attributes.is_empty() || !self.keywords.is_empty() {
            let mut text = self.attributes.join("-");
            for (key, value) in &self.keywords {
                for part in [key, value] {
                    if !text.is_empty() && !part.is_empty() {
                        text.push('-');
                    }
                    text.push_str(part);
                }
            }
            extensions.push(('u', text));
        }
        if let Some(transform) = &self.transform {
            let mut text = String::new();
            if let Some(language) = &transform.language {
                write!(text, "{language}")?;
                text.make_ascii_lowercase();
            }
            for (key, value) in &transform.fields {
                if !text.is_empty() {
                    text.push('-');
                }
                write!(text, "{key}-{value}")?;
            }
            extensions.push(('t', text));
        }
        extensions.sort_unstable();
        for (singleton, text) in extensions {
            write!(out, "-{singleton}-{text}")?;
        }
        if !self.private.is_empty() {
            write!(out, "-x-{}", self.private)?;
        }
        Ok(())
    }
}

/// The canonical form of a tag, or `None` when it is malformed.
pub(crate) fn canonical(tag: &str) -> Option<LocaleTag> {
    let mut tag = LocaleTag::parse(tag)?;
    tag.canonicalize();
    Some(tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canonical_text(tag: &str) -> String {
        canonical(tag).map_or_else(|| "invalid".to_owned(), |tag| tag.to_string())
    }

    #[test]
    fn tables_are_sorted() {
        for table in [
            &LANGUAGE_ALIASES,
            &REGION_ALIASES,
            &VARIANT_ALIASES,
            &SUBDIVISION_ALIASES,
        ] {
            assert!(table.names().is_sorted_by(|one, two| one < two));
        }
        for (records, key, width) in [(LIKELY_BY_LANGUAGE, 3, 10), (LIKELY_OTHER, 10, 20)] {
            assert_eq!(records.len() % width, 0);
            let keys: Vec<&[u8]> = records
                .as_bytes()
                .chunks(width)
                .map(|record| &record[..key])
                .collect();
            assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    #[test]
    fn canonical_tags() {
        for (tag, expected) in [
            ("EN-latn-us", "en-Latn-US"),
            ("sh", "sr-Latn"),
            ("sh-Cyrl", "sr-Cyrl"),
            ("sgn-GR", "gss"),
            ("hy-arevela", "hy"),
            ("ja-latn-hepburn-heploc", "ja-Latn-alalc97"),
            ("und-Armn-SU", "und-Armn-AM"),
            ("en-u-ks-primary-kn-true", "en-u-kn-ks-level1"),
            ("und-u-rg-lud", "und-u-rg-lucl"),
            ("de-x-a-b", "de-x-a-b"),
            ("en-b-bb-a-aa-x-u", "en-a-aa-b-bb-x-u"),
            ("de-t-m0-din-k0-qwertz", "de-t-k0-qwertz-m0-din"),
            ("en-u-nu-latn-nu-arab", "en-u-nu-latn"),
        ] {
            assert_eq!(canonical_text(tag), expected, "{tag}");
        }
        for tag in [
            "",
            "i",
            "x-foo",
            "en-",
            "en-u",
            "en-a-bb-a-cc",
            "de-1996-1996",
            "en-t-en-0",
        ] {
            assert_eq!(canonical_text(tag), "invalid", "{tag}");
        }
    }

    #[test]
    fn likely_subtags_both_ways() {
        for (tag, maximal, minimal) in [
            ("en", "en-Latn-US", "en"),
            ("zh-TW", "zh-Hant-TW", "zh-TW"),
            ("und-Thai", "th-Thai-TH", "th"),
            ("und-AT", "de-Latn-AT", "de-AT"),
            ("en-Shaw", "en-Shaw-GB", "en-Shaw"),
            ("xx", "xx", "xx"),
        ] {
            let id = canonical(tag).expect("valid").id;
            let mut one = id.clone();
            one.maximize();
            assert_eq!(one.to_string(), maximal);
            let mut two = id;
            two.minimize();
            assert_eq!(two.to_string(), minimal);
        }
    }
}
