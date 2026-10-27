use super::MediaViewport;

pub const MAX_LINK_MEDIA_QUERY_BYTES: usize = 4_096;

const MAX_MEDIA_QUERIES: usize = 32;
const MAX_FEATURES_PER_QUERY: usize = 16;

pub(crate) fn matches_link_media(media: Option<&str>, viewport: MediaViewport) -> bool {
    let Some(media) = media else {
        return true;
    };
    matches_media_query_list(media, Some(viewport))
}

pub(crate) fn matches_style_element_media(
    media: Option<&str>,
    viewport: Option<MediaViewport>,
) -> bool {
    let Some(media) = media else {
        return true;
    };
    if media.len() > MAX_LINK_MEDIA_QUERY_BYTES || trim_css_whitespace(media).is_empty() {
        return false;
    }
    matches_media_query_list(media, viewport)
}

pub(crate) fn matches_media_query_list(media: &str, viewport: Option<MediaViewport>) -> bool {
    if media.len() > MAX_LINK_MEDIA_QUERY_BYTES {
        return false;
    }
    let media = trim_css_whitespace(media);
    if media.is_empty() {
        return true;
    }
    if !media.is_ascii() {
        return false;
    }

    let mut query_start = 0;
    let mut query_count = 1;
    let mut parenthesis_depth: usize = 0;
    let mut query_is_valid = true;
    let mut matches = false;
    for (index, byte) in media.bytes().enumerate() {
        match byte {
            b'(' => parenthesis_depth += 1,
            b')' => {
                if let Some(depth) = parenthesis_depth.checked_sub(1) {
                    parenthesis_depth = depth;
                } else {
                    query_is_valid = false;
                }
            }
            b',' if parenthesis_depth == 0 => {
                if query_count == MAX_MEDIA_QUERIES {
                    return false;
                }
                if query_is_valid {
                    matches |= query_matches(&media[query_start..index], viewport);
                }
                query_count += 1;
                query_start = index + 1;
                query_is_valid = true;
            }
            _ => {}
        }
    }
    if parenthesis_depth != 0 {
        return matches;
    }

    matches || (query_is_valid && query_matches(&media[query_start..], viewport))
}

fn query_matches(query: &str, viewport: Option<MediaViewport>) -> bool {
    parse_query(query, viewport).unwrap_or(false)
}

fn parse_query(query: &str, viewport: Option<MediaViewport>) -> Result<bool, ()> {
    let query = trim_css_whitespace(query);
    if query.is_empty() || !query.is_ascii() {
        return Err(());
    }

    let mut parser = QueryParser::new(query);
    let first_word = parser.read_word();
    let modifier = match first_word {
        Some(word) if word.eq_ignore_ascii_case("not") => Some(QueryModifier::Not),
        Some(word) if word.eq_ignore_ascii_case("only") => Some(QueryModifier::Only),
        Some(_) => {
            parser.position = 0;
            None
        }
        None => None,
    };

    if parser.peek_byte() == Some(b'(') {
        if modifier.is_some() {
            return Err(());
        }
        let matched = parser.read_feature(viewport)?;
        return parser.at_end().then_some(matched).ok_or(());
    }

    if modifier.is_some() && parser.position == 0 {
        return Err(());
    }
    if modifier.is_some() && parser.skip_whitespace() == 0 {
        return Err(());
    }
    let media_type = parser.read_word().ok_or(())?;
    let mut matched = media_type_matches(media_type);
    let mut feature_count = 0;

    loop {
        let whitespace_before_and = parser.skip_whitespace();
        if parser.at_end() {
            break;
        }
        if whitespace_before_and == 0
            || !parser
                .read_word()
                .is_some_and(|word| word.eq_ignore_ascii_case("and"))
            || parser.skip_whitespace() == 0
        {
            return Err(());
        }
        matched &= parser.read_feature(viewport)?;
        feature_count += 1;
        if feature_count > MAX_FEATURES_PER_QUERY {
            return Err(());
        }
    }

    Ok(if modifier == Some(QueryModifier::Not) {
        !matched
    } else {
        matched
    })
}

fn media_type_matches(media_type: &str) -> bool {
    media_type.eq_ignore_ascii_case("all") || media_type.eq_ignore_ascii_case("screen")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueryModifier {
    Not,
    Only,
}

struct QueryParser<'a> {
    input: &'a str,
    position: usize,
}

impl<'a> QueryParser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, position: 0 }
    }

    fn at_end(&self) -> bool {
        self.position == self.input.len()
    }

    fn peek_byte(&self) -> Option<u8> {
        self.input.as_bytes().get(self.position).copied()
    }

    fn read_word(&mut self) -> Option<&'a str> {
        let start = self.position;
        while self.peek_byte().is_some_and(is_word_byte) {
            self.position += 1;
        }
        (self.position > start).then(|| &self.input[start..self.position])
    }

    fn skip_whitespace(&mut self) -> usize {
        let start = self.position;
        while self.peek_byte().is_some_and(is_css_whitespace_byte) {
            self.position += 1;
        }
        self.position - start
    }

    fn read_feature(&mut self, viewport: Option<MediaViewport>) -> Result<bool, ()> {
        if self.peek_byte() != Some(b'(') {
            return Err(());
        }
        let start = self.position + 1;
        let mut end = start;
        while let Some(byte) = self.input.as_bytes().get(end).copied() {
            match byte {
                b'(' => return Err(()),
                b')' => break,
                _ => end += 1,
            }
        }
        if self.input.as_bytes().get(end) != Some(&b')') {
            return Err(());
        }
        self.position = end + 1;
        evaluate_feature(&self.input[start..end], viewport)
    }
}

fn evaluate_feature(feature: &str, viewport: Option<MediaViewport>) -> Result<bool, ()> {
    let (name, value) = feature
        .split_once(':')
        .map_or((feature, None), |(name, value)| (name, Some(value)));
    let name = trim_css_whitespace(name);
    if name.eq_ignore_ascii_case("aspect-ratio")
        || name.eq_ignore_ascii_case("min-aspect-ratio")
        || name.eq_ignore_ascii_case("max-aspect-ratio")
    {
        let viewport = viewport.ok_or(())?;
        let actual = viewport_aspect_ratio(viewport)?;
        let Some(value) = value else {
            return if name.eq_ignore_ascii_case("aspect-ratio") {
                Ok(actual != 0.0 && !actual.is_nan())
            } else {
                Err(())
            };
        };
        let expected = parse_ratio(value)?;
        if actual.is_nan() || expected.is_nan() {
            return Ok(false);
        }
        let comparison = if name.eq_ignore_ascii_case("min-aspect-ratio") {
            Comparison::Minimum
        } else if name.eq_ignore_ascii_case("max-aspect-ratio") {
            Comparison::Maximum
        } else {
            Comparison::Equal
        };
        return Ok(match comparison {
            Comparison::Equal => actual == expected,
            Comparison::Minimum => actual >= expected,
            Comparison::Maximum => actual <= expected,
        });
    }

    let value = value.ok_or(())?;
    let viewport = viewport.ok_or(())?;
    if name.eq_ignore_ascii_case("orientation") {
        if !viewport.width_px.is_finite()
            || viewport.width_px < 0.0
            || !viewport.height_px.is_finite()
            || viewport.height_px < 0.0
        {
            return Err(());
        }
        let orientation = if viewport.height_px >= viewport.width_px {
            "portrait"
        } else {
            "landscape"
        };
        let value = trim_css_whitespace(value);
        return if orientation.eq_ignore_ascii_case(value) {
            Ok(true)
        } else if value.eq_ignore_ascii_case("portrait") || value.eq_ignore_ascii_case("landscape")
        {
            Ok(false)
        } else {
            Err(())
        };
    }
    let expected = parse_nonnegative_px(value)?;
    let (actual, comparison) = if name.eq_ignore_ascii_case("width") {
        (viewport.width_px, Comparison::Equal)
    } else if name.eq_ignore_ascii_case("min-width") {
        (viewport.width_px, Comparison::Minimum)
    } else if name.eq_ignore_ascii_case("max-width") {
        (viewport.width_px, Comparison::Maximum)
    } else if name.eq_ignore_ascii_case("height") {
        (viewport.height_px, Comparison::Equal)
    } else if name.eq_ignore_ascii_case("min-height") {
        (viewport.height_px, Comparison::Minimum)
    } else if name.eq_ignore_ascii_case("max-height") {
        (viewport.height_px, Comparison::Maximum)
    } else {
        return Err(());
    };
    if !actual.is_finite() || actual < 0.0 {
        return Err(());
    }

    Ok(match comparison {
        Comparison::Equal => actual == expected,
        Comparison::Minimum => actual >= expected,
        Comparison::Maximum => actual <= expected,
    })
}

fn viewport_aspect_ratio(viewport: MediaViewport) -> Result<f64, ()> {
    if !viewport.width_px.is_finite()
        || viewport.width_px < 0.0
        || !viewport.height_px.is_finite()
        || viewport.height_px < 0.0
    {
        return Err(());
    }
    Ok(f64::from(viewport.width_px) / f64::from(viewport.height_px))
}

fn parse_ratio(value: &str) -> Result<f64, ()> {
    let value = trim_css_whitespace(value);
    let (numerator_text, denominator_text) =
        value.split_once('/').map_or((value, "1"), |(n, d)| (n, d));
    let numerator = parse_nonnegative_number(numerator_text)?;
    let denominator = parse_nonnegative_number(denominator_text)?;
    if denominator == 0.0 {
        return Ok(if numerator == 0.0 {
            f64::NAN
        } else {
            f64::INFINITY
        });
    }
    if numerator == 0.0 {
        return Ok(0.0);
    }
    Ok(decimal_ratio(numerator_text, denominator_text).unwrap_or(numerator / denominator))
}

fn parse_nonnegative_number(value: &str) -> Result<f64, ()> {
    let number = trim_css_whitespace(value).parse::<f64>().map_err(|_| ())?;
    if number.is_finite() && number >= 0.0 {
        Ok(number)
    } else {
        Err(())
    }
}

fn decimal_ratio(numerator: &str, denominator: &str) -> Option<f64> {
    let (mut numerator, numerator_scale) = decimal_component(numerator)?;
    let (mut denominator, denominator_scale) = decimal_component(denominator)?;
    if numerator == 0 || denominator == 0 {
        return None;
    }
    let exponent = numerator_scale.checked_sub(denominator_scale)?;
    let power = exponent.checked_abs()?;
    if power > 38 {
        return None;
    }

    let common = greatest_common_divisor(numerator, denominator);
    numerator /= common;
    denominator /= common;
    if exponent > 0 {
        let mut factor = 10_u128.checked_pow(power as u32)?;
        let common = greatest_common_divisor(denominator, factor);
        denominator /= common;
        factor /= common;
        numerator = numerator.checked_mul(factor)?;
    } else if exponent < 0 {
        let mut factor = 10_u128.checked_pow(power as u32)?;
        let common = greatest_common_divisor(numerator, factor);
        numerator /= common;
        factor /= common;
        denominator = denominator.checked_mul(factor)?;
    }
    Some(numerator as f64 / denominator as f64)
}

fn decimal_component(value: &str) -> Option<(u128, i32)> {
    let value = trim_css_whitespace(value);
    let value = if let Some(unsigned) = value.strip_prefix('+') {
        unsigned
    } else if let Some(unsigned) = value.strip_prefix('-') {
        if value.parse::<f64>().ok()? != 0.0 {
            return None;
        }
        unsigned
    } else {
        value
    };
    let (significand, exponent) = if let Some(index) = value.find(['e', 'E']) {
        let (significand, exponent) = value.split_at(index);
        (significand, exponent.get(1..)?.parse::<i32>().ok()?)
    } else {
        (value, 0)
    };

    // Keep a bounded significand with more precision than the final f64 ratio.
    let mut coefficient = 0_u128;
    let mut fraction_digits = 0_i32;
    let mut significant_digits = 0_i32;
    let mut discarded_digits = 0_i32;
    let mut has_decimal_point = false;
    let mut has_digit = false;
    let mut has_nonzero = false;
    for byte in significand.bytes() {
        if byte == b'.' && !has_decimal_point {
            has_decimal_point = true;
            continue;
        }
        if !byte.is_ascii_digit() {
            return None;
        }
        has_digit = true;
        if has_decimal_point {
            fraction_digits = fraction_digits.checked_add(1)?;
        }
        let digit = u128::from(byte - b'0');
        if !has_nonzero && digit == 0 {
            continue;
        }
        has_nonzero = true;
        if significant_digits < 38 {
            coefficient = coefficient.checked_mul(10)?.checked_add(digit)?;
            significant_digits += 1;
        } else {
            discarded_digits = discarded_digits.checked_add(1)?;
        }
    }
    if !has_digit {
        return None;
    }
    if !has_nonzero {
        return Some((0, 0));
    }
    let mut trailing_zeros = 0_i32;
    while coefficient.is_multiple_of(10) {
        coefficient /= 10;
        trailing_zeros = trailing_zeros.checked_add(1)?;
    }
    let scale = exponent
        .checked_sub(fraction_digits)?
        .checked_add(discarded_digits)?
        .checked_add(trailing_zeros)?;
    Some((coefficient, scale))
}

fn greatest_common_divisor(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left
}

#[derive(Clone, Copy)]
enum Comparison {
    Equal,
    Minimum,
    Maximum,
}

fn parse_nonnegative_px(value: &str) -> Result<f32, ()> {
    let value = trim_css_whitespace(value);
    let number = if value == "0" {
        value
    } else if value.len() > 2 && value[value.len() - 2..].eq_ignore_ascii_case("px") {
        trim_css_whitespace(&value[..value.len() - 2])
    } else {
        return Err(());
    };
    let number = number.parse::<f32>().map_err(|_| ())?;
    if number.is_finite() && number >= 0.0 {
        Ok(number)
    } else {
        Err(())
    }
}

fn trim_css_whitespace(value: &str) -> &str {
    value.trim_matches(|character| matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' '))
}

fn is_css_whitespace_byte(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_LINK_MEDIA_QUERY_BYTES, MediaViewport, matches_link_media, matches_media_query_list,
        matches_style_element_media,
    };

    fn viewport(width_px: f32, height_px: f32) -> MediaViewport {
        MediaViewport::new(width_px, height_px)
    }

    #[test]
    fn empty_and_screen_media_queries_match_the_preview_environment() {
        let viewport = viewport(320.0, 200.0);
        assert!(matches_link_media(None, viewport));
        assert!(matches_link_media(Some(" \t"), viewport));
        assert!(matches_link_media(Some("all"), viewport));
        assert!(matches_link_media(Some("ONLY SCREEN"), viewport));
        assert!(matches_link_media(Some("not print"), viewport));
        assert!(matches_link_media(Some("screen, print"), viewport));
        assert!(!matches_link_media(Some("print"), viewport));
        assert!(!matches_link_media(Some("not screen"), viewport));
    }

    #[test]
    fn media_types_can_match_without_a_viewport_but_features_cannot() {
        assert!(matches_media_query_list("all", None));
        assert!(matches_media_query_list("screen", None));
        assert!(!matches_media_query_list("print", None));
        assert!(!matches_media_query_list("(min-width: 320px)", None));
    }

    #[test]
    fn style_element_media_defaults_only_when_the_attribute_is_missing() {
        assert!(matches_style_element_media(None, None));
        assert!(!matches_style_element_media(
            Some(""),
            Some(viewport(320.0, 200.0))
        ));
        assert!(!matches_style_element_media(
            Some(" \t\n "),
            Some(viewport(320.0, 200.0))
        ));
        assert!(matches_style_element_media(Some("screen"), None));
        assert!(!matches_style_element_media(Some("print"), None));
        assert!(!matches_style_element_media(
            Some("(min-width: 320px)"),
            None
        ));
        assert!(matches_style_element_media(
            Some("(min-width: 320px)"),
            Some(viewport(320.0, 200.0))
        ));
        assert!(!matches_style_element_media(
            Some("(min-width: 320px)"),
            Some(viewport(319.0, 200.0))
        ));
        assert!(!matches_style_element_media(
            Some("(width >= 320px)"),
            Some(viewport(320.0, 200.0))
        ));
        assert!(!matches_style_element_media(
            Some(&"x".repeat(MAX_LINK_MEDIA_QUERY_BYTES + 1)),
            Some(viewport(320.0, 200.0))
        ));
        assert!(!matches_style_element_media(
            Some(&" ".repeat(MAX_LINK_MEDIA_QUERY_BYTES + 1)),
            Some(viewport(320.0, 200.0))
        ));
    }

    #[test]
    fn width_and_height_features_match_inclusive_pixel_boundaries() {
        let viewport = viewport(320.0, 200.0);
        assert!(matches_link_media(
            Some("screen and (min-width: 320px) and (max-height: 200px)"),
            viewport
        ));
        assert!(matches_link_media(Some("(width: 320px)"), viewport));
        assert!(matches_link_media(
            Some("print, screen and (min-width: 321px), screen and (height: 200px)"),
            viewport
        ));
        assert!(!matches_link_media(
            Some("screen and (max-width: 319px)"),
            viewport
        ));
    }

    #[test]
    fn aspect_ratio_features_match_exact_and_inclusive_ratio_ranges() {
        let landscape = viewport(1920.0, 1080.0);
        assert!(matches_link_media(
            Some("screen and (aspect-ratio: 16 / 9)"),
            landscape
        ));
        assert!(matches_link_media(Some("(aspect-ratio: 32/18)"), landscape));
        assert!(matches_link_media(
            Some("(min-aspect-ratio: 16/9)"),
            landscape
        ));
        assert!(matches_link_media(
            Some("(max-aspect-ratio: 16/9)"),
            landscape
        ));
        assert!(matches_link_media(
            Some("(min-aspect-ratio: 1.6)"),
            landscape
        ));
        assert!(!matches_link_media(
            Some("(max-aspect-ratio: 1.6)"),
            landscape
        ));
        assert!(matches_link_media(
            Some("(aspect-ratio: 16)"),
            viewport(1600.0, 100.0)
        ));
        assert!(matches_link_media(
            Some("(aspect-ratio: 1.6e1 / 1e0)"),
            viewport(1600.0, 100.0)
        ));
        assert!(matches_link_media(
            Some("(aspect-ratio: 1.2/0.8)"),
            viewport(3.0, 2.0)
        ));
        assert!(matches_link_media(
            Some(
                "(aspect-ratio: 29651263126941407058771070645338833914716e-40/19767508751294271372514047096892555943144e-40)"
            ),
            viewport(3.0, 2.0)
        ));
    }

    #[test]
    fn aspect_ratio_presence_and_degenerate_ratios_are_bounded() {
        assert!(matches_link_media(
            Some("(aspect-ratio)"),
            viewport(320.0, 200.0)
        ));
        assert!(!matches_link_media(
            Some("(aspect-ratio)"),
            viewport(0.0, 200.0)
        ));
        assert!(matches_link_media(
            Some("(aspect-ratio)"),
            viewport(320.0, 0.0)
        ));
        assert!(!matches_link_media(
            Some("(aspect-ratio)"),
            viewport(0.0, 0.0)
        ));
        assert!(matches_link_media(
            Some("(aspect-ratio: 3/0)"),
            viewport(320.0, 0.0)
        ));
        assert!(!matches_media_query_list("(aspect-ratio)", None));
        assert!(matches_link_media(
            Some("(max-aspect-ratio: 0/1)"),
            viewport(0.0, 200.0)
        ));
        assert!(matches_link_media(
            Some("(max-aspect-ratio: 3/0)"),
            viewport(320.0, 200.0)
        ));
        assert!(!matches_link_media(
            Some("(min-aspect-ratio: 3/0)"),
            viewport(320.0, 200.0)
        ));
        for query in [
            "(min-aspect-ratio)",
            "(max-aspect-ratio)",
            "(aspect-ratio: 0/0)",
        ] {
            assert!(!matches_link_media(Some(query), viewport(320.0, 200.0)));
        }
    }

    #[test]
    fn aspect_ratio_rejects_negative_and_malformed_values() {
        let viewport = viewport(320.0, 200.0);
        for query in [
            "(aspect-ratio: -1/2)",
            "(aspect-ratio: 1/-2)",
            "(aspect-ratio: 1/)",
            "(aspect-ratio: /2)",
            "(aspect-ratio: 1/2/3)",
            "(aspect-ratio: NaN/2)",
            "(aspect-ratio: Infinity/1)",
            "(aspect-ratio: 2/1.2px)",
            "(min-aspect-ratio: 1/2/3)",
        ] {
            assert!(!matches_link_media(Some(query), viewport), "{query}");
        }
    }

    #[test]
    fn orientation_matches_viewport_axes_and_includes_square_as_portrait() {
        assert!(matches_link_media(
            Some("screen and (orientation: LANDSCAPE)"),
            viewport(320.0, 200.0)
        ));
        assert!(matches_link_media(
            Some("screen and (orientation: portrait)"),
            viewport(200.0, 320.0)
        ));
        assert!(matches_link_media(
            Some("screen and (orientation: portrait)"),
            viewport(200.0, 200.0)
        ));
        assert!(!matches_link_media(
            Some("screen and (orientation: landscape)"),
            viewport(200.0, 200.0)
        ));
        assert!(!matches_link_media(
            Some("screen and (orientation: portrait)"),
            viewport(f32::NAN, 200.0)
        ));
    }

    #[test]
    fn unsupported_malformed_and_over_budget_queries_do_not_match() {
        let viewport = viewport(320.0, 200.0);
        for query in [
            "screen and (orientation: sideways)",
            "screen and (min-width: 20em)",
            "screen and (min-width: -1px)",
            "screen and (min-width: NaNpx)",
            "screen and ((min-width: 320px))",
            "only (min-width: 320px)",
            "screen and (min-width: 320px",
        ] {
            assert!(!matches_link_media(Some(query), viewport), "{query}");
        }
        assert!(!matches_link_media(
            Some(&"x".repeat(MAX_LINK_MEDIA_QUERY_BYTES + 1)),
            viewport
        ));
    }

    #[test]
    fn malformed_queries_do_not_erase_other_matching_list_entries() {
        let viewport = viewport(320.0, 200.0);
        assert!(matches_link_media(
            Some("screen, (min-width: 1px"),
            viewport
        ));
        assert!(matches_link_media(Some("print), screen"), viewport));
        assert!(!matches_link_media(
            Some("print, (min-width: 1px"),
            viewport
        ));
    }

    #[test]
    fn query_and_feature_counts_are_bounded() {
        let viewport = viewport(320.0, 200.0);
        let queries = std::iter::repeat_n("screen", 33)
            .collect::<Vec<_>>()
            .join(", ");
        assert!(!matches_link_media(Some(&queries), viewport));

        let features = std::iter::repeat_n("(min-width: 1px)", 16)
            .collect::<Vec<_>>()
            .join(" and ");
        assert!(matches_link_media(
            Some(&format!("screen and {features}")),
            viewport
        ));

        let too_many_features = std::iter::repeat_n("(min-width: 1px)", 17)
            .collect::<Vec<_>>()
            .join(" and ");
        assert!(!matches_link_media(
            Some(&format!("screen and {too_many_features}")),
            viewport
        ));
    }
}
