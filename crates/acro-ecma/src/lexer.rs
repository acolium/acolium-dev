//! Tokenizer for the supported ECMAScript subset.

use crate::bigint::{BigNum, unmetered};
use crate::error::{SourceError, SourceErrorKind};
use std::rc::Rc;

/// A BigInt literal with more digits than this is converted when it is evaluated.
const LONG_BIGINT_LITERAL: usize = 1024;

/// A chunk of a tagged template: its cooked units, which are `None` for an invalid escape, its raw
/// units, and whether it ends the template.
pub(crate) type TemplateChunk = (Option<Vec<u16>>, Vec<u16>, bool);

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(Rc<str>),
    Keyword(Kw),
    /// A reserved word spelled with a `\u` escape. It is an identifier name, so a property name
    /// may use it, but it is no identifier reference or binding.
    EscapedWord(Rc<str>),
    Number(f64),
    /// A BigInt literal, as decimal digits.
    BigInt(Box<str>),
    Str(Rc<[u16]>),
    Punct(P),
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kw {
    Break,
    Case,
    Catch,
    Class,
    Const,
    Continue,
    Debugger,
    Default,
    Delete,
    Do,
    Else,
    Export,
    Extends,
    False,
    Finally,
    For,
    Function,
    If,
    Import,
    In,
    Instanceof,
    Let,
    New,
    Null,
    Return,
    Super,
    Switch,
    This,
    Throw,
    True,
    Try,
    Typeof,
    Var,
    Void,
    While,
    With,
    Yield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum P {
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Dot,
    Ellipsis,
    Semicolon,
    Comma,
    Lt,
    Gt,
    Le,
    Ge,
    EqEq,
    NotEq,
    EqEqEq,
    NotEqEq,
    Plus,
    Minus,
    Star,
    StarStar,
    Slash,
    Percent,
    PlusPlus,
    MinusMinus,
    Shl,
    Shr,
    UShr,
    Amp,
    Pipe,
    Caret,
    Bang,
    Tilde,
    AmpAmp,
    PipePipe,
    QuestionQuestion,
    Question,
    QuestionDot,
    Colon,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    StarStarAssign,
    SlashAssign,
    PercentAssign,
    ShlAssign,
    ShrAssign,
    UShrAssign,
    AmpAssign,
    PipeAssign,
    CaretAssign,
    AmpAmpAssign,
    PipePipeAssign,
    QuestionQuestionAssign,
    Arrow,
    Backtick,
    Hash,
    At,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub newline_before: bool,
    pub start: u32,
    /// The byte offset just past the token's last character.
    pub end: u32,
    /// Whether a legacy octal literal or escape, which only sloppy code may spell, made the token.
    pub legacy: bool,
    /// Whether an identifier token was spelled with a `\u` escape. An escaped contextual word
    /// (`async`, `static`, `get`, `of`, ...) is an identifier and never acts as that keyword.
    pub escaped: bool,
}

pub struct Lexer<'a> {
    source: &'a [u8],
    text: &'a str,
    /// The lone surrogates of source text that came from a JavaScript string, by the byte offset
    /// of the U+FFFD that stands for each in `text`, sorted. Literals restore the unit.
    lone: &'a [(u32, u16)],
    position: usize,
    /// Set when the token being scanned spells a legacy octal literal or escape.
    legacy: bool,
    escaped: bool,
    /// Whether `<!--` and a line's leading `-->` start comments, as in scripts but not modules
    /// (Annex B.1.1).
    html_comments: bool,
    /// Set until the first token is scanned: a `-->` there begins a comment.
    at_input_start: bool,
    names: RecentNames,
}

/// The identifiers scanned last, so that the uses of a name share its text.
#[derive(Default)]
struct RecentNames(Vec<Option<Rc<str>>>);

impl RecentNames {
    /// `length` is that of the source: a short one has few names, a long one many.
    fn get(&mut self, word: &str, length: usize) -> Rc<str> {
        if self.0.is_empty() {
            let places = match length {
                0..256 => 8,
                256..16_384 => 64,
                _ => 512,
            };
            self.0 = vec![None; places];
        }
        let mix = |hash: u32, &byte: &u8| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        let hash = word.as_bytes().iter().fold(0x811c_9dc5, mix);
        let places = self.0.len();
        let place = &mut self.0[(hash ^ hash >> 16) as usize & (places - 1)];
        match place {
            Some(name) if **name == *word => Rc::clone(name),
            _ => Rc::clone(place.insert(word.into())),
        }
    }
}

fn keyword(word: &str) -> Option<Kw> {
    Some(match word {
        "break" => Kw::Break,
        "case" => Kw::Case,
        "catch" => Kw::Catch,
        "class" => Kw::Class,
        "const" => Kw::Const,
        "continue" => Kw::Continue,
        "debugger" => Kw::Debugger,
        "default" => Kw::Default,
        "delete" => Kw::Delete,
        "do" => Kw::Do,
        "else" => Kw::Else,
        "export" => Kw::Export,
        "extends" => Kw::Extends,
        "false" => Kw::False,
        "finally" => Kw::Finally,
        "for" => Kw::For,
        "function" => Kw::Function,
        "if" => Kw::If,
        "import" => Kw::Import,
        "in" => Kw::In,
        "instanceof" => Kw::Instanceof,
        "let" => Kw::Let,
        "new" => Kw::New,
        "null" => Kw::Null,
        "return" => Kw::Return,
        "super" => Kw::Super,
        "switch" => Kw::Switch,
        "this" => Kw::This,
        "throw" => Kw::Throw,
        "true" => Kw::True,
        "try" => Kw::Try,
        "typeof" => Kw::Typeof,
        "var" => Kw::Var,
        "void" => Kw::Void,
        "while" => Kw::While,
        "with" => Kw::With,
        "yield" => Kw::Yield,
        _ => return None,
    })
}

/// Whether an identifier may have this byte after its start, as a character of its own.
const ASCII_NAME: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0_u8;
    while byte.is_ascii() {
        table[byte as usize] = byte.is_ascii_alphanumeric() || byte == b'$' || byte == b'_';
        byte += 1;
    }
    table
};

/// Whether `character` may start an identifier: `ID_Start`, `$` or `_`.
fn is_id_start(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphabetic() || character == '$' || character == '_';
    }
    let ranges = crate::unicode_property::binary("ID_Start");
    crate::unicode_property::contains(ranges, u32::from(character))
}

/// Whether `character` may continue an identifier: `ID_Continue`, `$`, or a joiner.
fn is_id_continue(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '$' || character == '_';
    }
    if matches!(character, '\u{200C}' | '\u{200D}') {
        return true;
    }
    let ranges = crate::unicode_property::binary("ID_Continue");
    crate::unicode_property::contains(ranges, u32::from(character))
}

/// Whether `text` is an IdentifierName.
pub(crate) fn is_identifier_name(text: &str) -> bool {
    let mut characters = text.chars();
    characters.next().is_some_and(is_id_start) && characters.all(is_id_continue)
}

/// Whether `character` may appear at the start (`first`) or later in an identifier.
fn is_identifier_char(character: char, first: bool) -> bool {
    if first {
        is_id_start(character)
    } else {
        is_id_continue(character)
    }
}

impl<'a> Lexer<'a> {
    #[cfg(test)]
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        Self::with_lone_surrogates(text, &[])
    }

    /// A lexer over source text in which each U+FFFD at a byte offset that `lone` lists stands
    /// for that lone surrogate (see `JsStr::to_source_text`).
    #[must_use]
    pub fn with_lone_surrogates(text: &'a str, lone: &'a [(u32, u16)]) -> Self {
        let mut lexer = Self {
            source: text.as_bytes(),
            text,
            lone,
            position: 0,
            legacy: false,
            escaped: false,
            html_comments: true,
            at_input_start: true,
            names: RecentNames::default(),
        };
        lexer.skip_hashbang();
        lexer
    }

    /// Starts over at the beginning of the text, scanning it as module code, where HTML-like
    /// comments are not comments.
    pub fn restart_as_module(&mut self) {
        self.position = 0;
        self.html_comments = false;
        self.at_input_start = true;
        self.skip_hashbang();
    }

    /// Appends the code units of `character`, found at byte offset `at`, restoring a lone
    /// surrogate that the U+FFFD there stands for.
    fn push_char(&self, units: &mut Vec<u16>, character: char, at: usize) {
        let lone = if character == char::REPLACEMENT_CHARACTER {
            self.lone
                .binary_search_by_key(&(at as u32), |entry| entry.0)
                .ok()
        } else {
            None
        };
        if let Some(index) = lone {
            units.push(self.lone[index].1);
            return;
        }
        let mut buffer = [0_u16; 2];
        units.extend_from_slice(character.encode_utf16(&mut buffer));
    }

    /// The code units of the source between two byte offsets, with lone surrogates restored.
    fn units_between(&self, start: usize, end: usize) -> Vec<u16> {
        let mut units = Vec::with_capacity(end - start);
        for (offset, character) in self.text[start..end].char_indices() {
            self.push_char(&mut units, character, start + offset);
        }
        units
    }

    /// A hashbang comment, `#!` to the end of the first line, is ignored at the start of a script.
    /// The line terminator that ends it is left for the lexer, so line tracking stays exact.
    fn skip_hashbang(&mut self) {
        if !self.source.starts_with(b"#!") {
            return;
        }
        let mut index = 2;
        while index < self.source.len() {
            let rest = &self.source[index..];
            let ends_line = matches!(rest[0], b'\n' | b'\r')
                || rest.starts_with(&[0xE2, 0x80, 0xA8])
                || rest.starts_with(&[0xE2, 0x80, 0xA9]);
            if ends_line {
                break;
            }
            index += 1;
        }
        self.position = index;
    }

    /// A directive must have the exact unescaped source spelling, regardless of its cooked
    /// string value. In particular, "use\\x20strict" is not a Use Strict Directive.
    pub(crate) fn is_unescaped_use_strict_literal(&self, start: u32) -> bool {
        self.source.get(start as usize..).is_some_and(|source| {
            source.starts_with(b"\"use strict\"") || source.starts_with(b"'use strict'")
        })
    }

    fn error(&self, kind: SourceErrorKind, message: &'static str) -> SourceError {
        SourceError::at(kind, message, self.position as u32)
    }

    fn peek_byte(&self, offset: usize) -> Option<u8> {
        self.source.get(self.position + offset).copied()
    }

    fn peek_char(&self) -> Option<char> {
        self.text.get(self.position..)?.chars().next()
    }

    /// The source from here up to the first byte that is not ASCII or that `ends` names. Most text
    /// is such a run, which needs no look at each character.
    #[inline]
    fn plain_run(&self, ends: impl Fn(u8) -> bool) -> &'a [u8] {
        let rest = self.source.get(self.position..).unwrap_or_default();
        let length = rest.iter().position(|&byte| byte >= 0x80 || ends(byte));
        length.map_or(rest, |length| &rest[..length])
    }

    fn newline(&mut self, width: usize) {
        self.position += width;
    }

    /// Skips the rest of a single-line comment, up to its line terminator.
    fn skip_line_comment(&mut self) {
        loop {
            self.position += self.plain_run(|byte| matches!(byte, b'\n' | b'\r')).len();
            let Some(character) = self.peek_char() else {
                break;
            };
            if matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                break;
            }
            self.position += character.len_utf8();
        }
    }

    /// Skips whitespace and comments, reporting whether a line terminator was crossed.
    fn skip_trivia(&mut self) -> Result<bool, SourceError> {
        let mut newline = false;
        let line_start = std::mem::replace(&mut self.at_input_start, false);
        loop {
            match self.peek_byte(0) {
                Some(b' ' | b'\t' | 0x0B | 0x0C) => {
                    self.position += 1;
                    while self.peek_byte(0) == Some(b' ') {
                        self.position += 1;
                    }
                }
                Some(b'\n') => {
                    self.newline(1);
                    newline = true;
                }
                Some(b'\r') => {
                    let width = if self.peek_byte(1) == Some(b'\n') {
                        2
                    } else {
                        1
                    };
                    self.newline(width);
                    newline = true;
                }
                Some(b'/') if self.peek_byte(1) == Some(b'/') => self.skip_line_comment(),
                Some(b'<')
                    if self.html_comments && self.source[self.position..].starts_with(b"<!--") =>
                {
                    self.skip_line_comment();
                }
                Some(b'-')
                    if self.html_comments
                        && (newline || line_start)
                        && self.source[self.position..].starts_with(b"-->") =>
                {
                    self.skip_line_comment();
                }
                Some(b'/') if self.peek_byte(1) == Some(b'*') => {
                    self.position += 2;
                    loop {
                        self.position += self
                            .plain_run(|byte| matches!(byte, b'*' | b'\n' | b'\r'))
                            .len();
                        match self.peek_char() {
                            None => {
                                return Err(self
                                    .error(SourceErrorKind::Syntax, "unterminated block comment"));
                            }
                            Some('*') if self.peek_byte(1) == Some(b'/') => {
                                self.position += 2;
                                break;
                            }
                            Some('\r') => {
                                let width = if self.peek_byte(1) == Some(b'\n') {
                                    2
                                } else {
                                    1
                                };
                                self.newline(width);
                                newline = true;
                            }
                            Some('\n' | '\u{2028}' | '\u{2029}') => {
                                let width = self.peek_char().map_or(1, char::len_utf8);
                                self.newline(width);
                                newline = true;
                            }
                            Some(character) => self.position += character.len_utf8(),
                        }
                    }
                }
                Some(byte) if byte >= 0x80 => {
                    let Some(character) = self.peek_char() else {
                        return Ok(newline);
                    };
                    if matches!(character, '\u{2028}' | '\u{2029}') {
                        self.newline(character.len_utf8());
                        newline = true;
                    } else if u16::try_from(u32::from(character))
                        .is_ok_and(crate::string::is_js_whitespace)
                    {
                        self.position += character.len_utf8();
                    } else {
                        return Ok(newline);
                    }
                }
                _ => return Ok(newline),
            }
        }
    }

    pub fn text(&self) -> &'a str {
        self.text
    }

    /// The byte offset the scanner has reached.
    pub fn offset(&self) -> u32 {
        self.position as u32
    }

    /// Moves the scanner to a byte offset where a token was read before, so that the parser can
    /// scan it in a different mode.
    pub fn reset_to(&mut self, start: u32) {
        self.position = start as usize;
    }

    /// Scans a regular expression literal whose slash is the next character. Returns the body
    /// and the flags as UTF-16 units.
    pub fn scan_regex(&mut self) -> Result<(Vec<u16>, Vec<u16>), SourceError> {
        self.position += 1;
        let body_start = self.position;
        let mut in_class = false;
        loop {
            let Some(character) = self.text[self.position..].chars().next() else {
                return Err(self.error(SourceErrorKind::Syntax, "Unterminated regular expression"));
            };
            match character {
                '\n' | '\r' | '\u{2028}' | '\u{2029}' => {
                    return Err(
                        self.error(SourceErrorKind::Syntax, "Unterminated regular expression")
                    );
                }
                '\\' => {
                    self.position += 1;
                    let Some(escaped) = self.text[self.position..].chars().next() else {
                        return Err(
                            self.error(SourceErrorKind::Syntax, "Unterminated regular expression")
                        );
                    };
                    if matches!(escaped, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                        return Err(
                            self.error(SourceErrorKind::Syntax, "Unterminated regular expression")
                        );
                    }
                    self.position += escaped.len_utf8();
                }
                '[' => {
                    in_class = true;
                    self.position += 1;
                }
                ']' => {
                    in_class = false;
                    self.position += 1;
                }
                '/' if !in_class => break,
                _ => self.position += character.len_utf8(),
            }
        }
        let body_end = self.position;
        self.position += 1;
        let flags_start = self.position;
        while let Some(character) = self.text[self.position..].chars().next() {
            // RegularExpressionFlags are IdentifierPartChars, from the pinned identifier tables.
            if !is_id_continue(character) {
                break;
            }
            self.position += character.len_utf8();
        }
        Ok((
            self.units_between(body_start, body_end),
            self.units_between(flags_start, self.position),
        ))
    }

    pub fn next_token(&mut self) -> Result<Token, SourceError> {
        let newline_before = self.skip_trivia()?;
        let start = self.position as u32;
        self.legacy = false;
        self.escaped = false;
        let tok = self.scan()?;
        Ok(Token {
            tok,
            newline_before,
            start,
            end: self.position as u32,
            legacy: self.legacy,
            escaped: self.escaped,
        })
    }

    /// An identifier, whose characters may be spelled with `\u` escapes. An escaped identifier
    /// that spells a reserved word is an error, because it is not that keyword.
    fn identifier(&mut self) -> Result<Tok, SourceError> {
        let begin = self.position;
        let rest = self.source.get(begin..).unwrap_or_default();
        let length = rest
            .iter()
            .position(|&byte| !ASCII_NAME[usize::from(byte)])
            .unwrap_or(rest.len());
        // Nearly every identifier is ASCII, without escapes.
        if (rest.get(length)).is_none_or(|&end| end.is_ascii() && end != b'\\') {
            self.position += length;
            let word = self.text.get(begin..self.position).unwrap_or_default();
            return Ok(match keyword(word) {
                Some(keyword) => Tok::Keyword(keyword),
                None => Tok::Ident(self.names.get(word, self.source.len())),
            });
        }
        let mut spelled: Option<String> = None;
        let mut first = true;
        while let Some(character) = self.peek_char() {
            if character == '\\' {
                let escape = self.position;
                let decoded = self.unicode_identifier_escape()?;
                if !is_identifier_char(decoded, first) {
                    return Err(self.error(SourceErrorKind::Syntax, "invalid identifier escape"));
                }
                let text = spelled.get_or_insert_with(|| self.text[begin..escape].to_owned());
                text.push(decoded);
            } else if is_identifier_char(character, first) {
                self.position += character.len_utf8();
                if let Some(text) = spelled.as_mut() {
                    text.push(character);
                }
            } else {
                break;
            }
            first = false;
        }
        let word = match &spelled {
            Some(text) => text.as_str(),
            None => self.text.get(begin..self.position).unwrap_or_default(),
        };
        self.escaped = spelled.is_some();
        if spelled.is_some() && keyword(word).is_some() {
            return Ok(Tok::EscapedWord(word.into()));
        }
        if let Some(keyword) = keyword(word) {
            return Ok(Tok::Keyword(keyword));
        }
        Ok(Tok::Ident(self.names.get(word, self.source.len())))
    }

    /// The character that a `\u` escape spells: four hex digits, or a code point in braces.
    fn unicode_identifier_escape(&mut self) -> Result<char, SourceError> {
        self.position += 2;
        let value = if self.peek_byte(0) == Some(b'{') {
            self.position += 1;
            let start = self.position;
            while self
                .peek_byte(0)
                .is_some_and(|byte| byte.is_ascii_hexdigit())
            {
                self.position += 1;
            }
            let digits = self.text.get(start..self.position).unwrap_or_default();
            if digits.is_empty() || self.peek_byte(0) != Some(b'}') {
                None
            } else {
                self.position += 1;
                u32::from_str_radix(digits, 16).ok()
            }
        } else {
            let start = self.position;
            let digits = self.text.get(start..start + 4).unwrap_or_default();
            if digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                self.position += 4;
                u32::from_str_radix(digits, 16).ok()
            } else {
                None
            }
        };
        value
            .and_then(char::from_u32)
            .ok_or_else(|| self.error(SourceErrorKind::Syntax, "invalid unicode escape"))
    }

    fn scan(&mut self) -> Result<Tok, SourceError> {
        // The first byte tells what most tokens are.
        match self.peek_byte(0) {
            None => return Ok(Tok::Eof),
            Some(b'0'..=b'9') => return self.number(),
            Some(byte) if ASCII_NAME[usize::from(byte)] => return self.identifier(),
            Some(quote @ (b'"' | b'\'')) => return self.string(quote),
            Some(_) => {}
        }
        let Some(character) = self.peek_char() else {
            return Ok(Tok::Eof);
        };
        if is_id_start(character) || (character == '\\' && self.peek_byte(1) == Some(b'u')) {
            return self.identifier();
        }
        if character == '.' && self.peek_byte(1).is_some_and(|byte| byte.is_ascii_digit()) {
            return self.number();
        }
        self.punct()
    }

    fn digits(&mut self, radix: u32, out: &mut String) -> Result<(), SourceError> {
        let mut previous_separator = true;
        while let Some(byte) = self.peek_byte(0) {
            if byte == b'_' {
                if previous_separator {
                    return Err(self.error(SourceErrorKind::Syntax, "invalid numeric separator"));
                }
                previous_separator = true;
                self.position += 1;
                continue;
            }
            if !char::from(byte).is_digit(radix) {
                break;
            }
            out.push(char::from(byte));
            previous_separator = false;
            self.position += 1;
        }
        if previous_separator && !out.is_empty() {
            return Err(self.error(SourceErrorKind::Syntax, "invalid numeric separator"));
        }
        Ok(())
    }

    /// A BigInt literal whose digits are `digits` in `radix`, after the `n` that ends it. The token
    /// carries the decimal digits, or, for a very long one in another radix, whose conversion takes
    /// long, `0x`, `0o` or `0b` and its digits.
    fn bigint_token(&mut self, digits: &str, radix: u32) -> Result<Tok, SourceError> {
        self.position += 1;
        if self.peek_char().is_some_and(is_id_start)
            || self.peek_byte(0).is_some_and(|b| b.is_ascii_digit())
        {
            return Err(self.error(
                SourceErrorKind::Syntax,
                "identifier starts immediately after numeric literal",
            ));
        }
        if digits.is_empty() {
            return Err(self.error(SourceErrorKind::Syntax, "missing digits"));
        }
        if radix == 10 {
            let digits = digits.trim_start_matches('0');
            let digits = if digits.is_empty() { "0" } else { digits };
            return Ok(Tok::BigInt(digits.into()));
        }
        if digits.len() > LONG_BIGINT_LITERAL {
            let prefix = match radix {
                16 => "0x",
                8 => "0o",
                _ => "0b",
            };
            return Ok(Tok::BigInt((prefix.to_string() + digits).into()));
        }
        let value = BigNum::parse_digits(digits, radix, &mut unmetered)
            .ok()
            .flatten()
            .ok_or_else(|| self.error(SourceErrorKind::Syntax, "missing digits"))?;
        let text = value
            .to_string_radix(10, &mut unmetered)
            .unwrap_or_default();
        Ok(Tok::BigInt(text.into_boxed_str()))
    }

    /// Scans a decimal integer of at most 15 digits that nothing else follows. Otherwise the
    /// position stays.
    fn short_integer(&mut self) -> Option<f64> {
        let rest = self.source.get(self.position..)?;
        let digits = rest
            .iter()
            .take(16)
            .take_while(|byte| byte.is_ascii_digit());
        let mut length = 0;
        let mut value = 0_u64;
        for &digit in digits {
            value = value * 10 + u64::from(digit - b'0');
            length += 1;
        }
        let after = rest.get(length).copied().unwrap_or(b' ');
        // Everything that could belong to the literal or make it an error is left to others.
        let is_end =
            after.is_ascii() && !after.is_ascii_alphanumeric() && !b"._$\\".contains(&after);
        if !(1..16).contains(&length) || !is_end {
            return None;
        }
        self.position += length;
        Some(value as f64)
    }

    fn number(&mut self) -> Result<Tok, SourceError> {
        let radix = match (self.peek_byte(0), self.peek_byte(1)) {
            (Some(b'0'), Some(b'x' | b'X')) => 16,
            (Some(b'0'), Some(b'o' | b'O')) => 8,
            (Some(b'0'), Some(b'b' | b'B')) => 2,
            _ => 10,
        };
        let value = if radix == 10 {
            if self.peek_byte(0) == Some(b'0') && self.peek_byte(1) == Some(b'_') {
                return Err(self.error(SourceErrorKind::Syntax, "invalid numeric separator"));
            }
            if self.peek_byte(0) == Some(b'0')
                && self.peek_byte(1).is_some_and(|b| b.is_ascii_digit())
            {
                // A leading zero makes a legacy octal literal when every digit is octal. Otherwise
                // the digits are a decimal literal, which may still have a fraction. Neither form
                // takes a numeric separator.
                self.legacy = true;
                let start = self.position;
                while self.peek_byte(0).is_some_and(|byte| byte.is_ascii_digit()) {
                    self.position += 1;
                }
                if self.peek_byte(0) == Some(b'_') {
                    return Err(self.error(SourceErrorKind::Syntax, "invalid numeric separator"));
                }
                let digits = self.text.get(start..self.position).unwrap_or_default();
                if digits.bytes().all(|byte| byte < b'8') {
                    if self.peek_byte(0) == Some(b'n') {
                        return Err(self.error(SourceErrorKind::Syntax, "invalid BigInt literal"));
                    }
                    let digits = digits.bytes().map(|byte| u32::from(byte - b'0'));
                    return Ok(Tok::Number(crate::string::power_radix_value(digits, 8)));
                }
                // A non-octal legacy decimal such as 08 or 01239 may be a
                // Number in sloppy code, but the leading-zero grammar never
                // permits a BigInt suffix, even when it contains an 8 or 9.
                if self.peek_byte(0) == Some(b'n') {
                    return Err(self.error(SourceErrorKind::Syntax, "invalid BigInt literal"));
                }
                self.position = start;
            }
            if let Some(value) = self.short_integer() {
                return Ok(Tok::Number(value));
            }
            let mut text = String::new();
            self.digits(10, &mut text)?;
            if self.peek_byte(0) == Some(b'n') {
                return self.bigint_token(&text, 10);
            }
            if self.peek_byte(0) == Some(b'.') {
                self.position += 1;
                text.push('.');
                let mut fraction = String::new();
                self.digits(10, &mut fraction)?;
                text.push_str(&fraction);
            }
            if matches!(self.peek_byte(0), Some(b'e' | b'E')) {
                self.position += 1;
                text.push('e');
                if let Some(sign @ (b'+' | b'-')) = self.peek_byte(0) {
                    text.push(char::from(sign));
                    self.position += 1;
                }
                let mut exponent = String::new();
                self.digits(10, &mut exponent)?;
                if exponent.is_empty() {
                    return Err(self.error(SourceErrorKind::Syntax, "missing exponent"));
                }
                text.push_str(&exponent);
            }
            if text.starts_with('.') {
                text.insert(0, '0');
            }
            text.parse::<f64>()
                .map_err(|_| self.error(SourceErrorKind::Syntax, "invalid number"))?
        } else {
            self.position += 2;
            let mut text = String::new();
            self.digits(radix, &mut text)?;
            if text.is_empty() {
                return Err(self.error(SourceErrorKind::Syntax, "missing digits"));
            }
            if self.peek_byte(0) == Some(b'n') {
                return self.bigint_token(&text, radix);
            }
            let digits = text.chars().filter_map(|digit| digit.to_digit(radix));
            crate::string::power_radix_value(digits, radix)
        };
        if self.peek_char().is_some_and(is_id_start)
            || self.peek_byte(0).is_some_and(|b| b.is_ascii_digit())
        {
            return Err(self.error(
                SourceErrorKind::Syntax,
                "identifier starts immediately after numeric literal",
            ));
        }
        Ok(Tok::Number(value))
    }

    fn hex_value(&mut self, count: usize) -> Result<u32, SourceError> {
        let mut value = 0_u32;
        for _ in 0..count {
            let digit = self
                .peek_byte(0)
                .and_then(|byte| char::from(byte).to_digit(16))
                .ok_or_else(|| self.error(SourceErrorKind::Syntax, "invalid hexadecimal escape"))?;
            value = value * 16 + digit;
            self.position += 1;
        }
        Ok(value)
    }

    fn string(&mut self, quote: u8) -> Result<Tok, SourceError> {
        self.position += 1;
        let is_end = |byte| byte == quote || matches!(byte, b'\\' | b'\n' | b'\r');
        let plain = self.plain_run(is_end);
        crate::string::room(plain.len() * 2).ok_or_else(SourceError::out_of_memory)?;
        if self.peek_byte(plain.len()) == Some(quote) {
            self.position += plain.len() + 1;
            return Ok(Tok::Str(
                plain.iter().map(|&byte| u16::from(byte)).collect(),
            ));
        }
        let mut units: Vec<u16> = Vec::new();
        loop {
            let plain = self.plain_run(is_end);
            if units.try_reserve(plain.len()).is_err() {
                return Err(SourceError::out_of_memory());
            }
            units.extend(plain.iter().map(|&byte| u16::from(byte)));
            self.position += plain.len();
            let Some(character) = self.peek_char() else {
                return Err(self.error(SourceErrorKind::Syntax, "unterminated string literal"));
            };
            match character {
                '\n' | '\r' => {
                    return Err(self.error(SourceErrorKind::Syntax, "unterminated string literal"));
                }
                _ if character as u32 == u32::from(quote) => {
                    self.position += 1;
                    return Ok(Tok::Str(units.into()));
                }
                '\\' => {
                    self.position += 1;
                    self.escape(&mut units)?;
                }
                _ => {
                    self.push_char(&mut units, character, self.position);
                    self.position += character.len_utf8();
                }
            }
        }
    }

    /// Scans a template chunk from the current position, which follows a backtick or the brace
    /// that closes a substitution. Returns the cooked units, and whether the chunk ends the
    /// literal rather than opening a substitution.
    pub fn scan_template(&mut self) -> Result<(Vec<u16>, bool), SourceError> {
        let mut units: Vec<u16> = Vec::new();
        loop {
            let plain = self.plain_run(|byte| matches!(byte, b'`' | b'$' | b'\\' | b'\n' | b'\r'));
            if units.try_reserve(plain.len()).is_err() {
                return Err(SourceError::out_of_memory());
            }
            units.extend(plain.iter().map(|&byte| u16::from(byte)));
            self.position += plain.len();
            let Some(character) = self.peek_char() else {
                return Err(self.error(SourceErrorKind::Syntax, "unterminated template literal"));
            };
            match character {
                '`' => {
                    self.position += 1;
                    return Ok((units, true));
                }
                '$' if self.text[self.position + 1..].starts_with('{') => {
                    self.position += 2;
                    return Ok((units, false));
                }
                '\\' => {
                    self.position += 1;
                    self.template_escape(&mut units)?;
                }
                '\n' | '\r' => {
                    self.position += 1;
                    if character == '\r' && self.peek_byte(0) == Some(b'\n') {
                        self.position += 1;
                    }
                    units.push(0x0A);
                }
                _ => {
                    self.push_char(&mut units, character, self.position);
                    self.position += character.len_utf8();
                }
            }
        }
    }

    /// Scans a chunk of a tagged template. The cooked units are `None` when the chunk has an
    /// invalid escape, which a tagged template allows, and the raw units are the source text with
    /// each line terminator read as a line feed. The flag says whether the chunk ends the template.
    pub fn scan_tagged_template(&mut self) -> Result<TemplateChunk, SourceError> {
        let mut cooked: Option<Vec<u16>> = Some(Vec::new());
        let mut raw: Vec<u16> = Vec::new();
        loop {
            let Some(character) = self.peek_char() else {
                return Err(self.error(SourceErrorKind::Syntax, "unterminated template literal"));
            };
            match character {
                '`' => {
                    self.position += 1;
                    return Ok((cooked, raw, true));
                }
                '$' if self.text[self.position + 1..].starts_with('{') => {
                    self.position += 2;
                    return Ok((cooked, raw, false));
                }
                '\\' => {
                    let start = self.position;
                    self.position += 1;
                    let mut units = Vec::new();
                    match self.template_escape(&mut units) {
                        Ok(()) => {
                            if let Some(cooked) = cooked.as_mut() {
                                cooked.extend_from_slice(&units);
                            }
                        }
                        Err(_) => {
                            // Resume after the backslash and the character it escapes.
                            cooked = None;
                            self.position = start + 1;
                            if let Some(escaped) = self.peek_char() {
                                self.position += escaped.len_utf8();
                            }
                        }
                    }
                    let escaped = self.units_between(start, self.position);
                    push_raw_units(&mut raw, &escaped);
                }
                '\n' | '\r' => {
                    self.position += 1;
                    if character == '\r' && self.peek_byte(0) == Some(b'\n') {
                        self.position += 1;
                    }
                    raw.push(0x0A);
                    if let Some(cooked) = cooked.as_mut() {
                        cooked.push(0x0A);
                    }
                }
                _ => {
                    let first = raw.len();
                    self.push_char(&mut raw, character, self.position);
                    self.position += character.len_utf8();
                    if let Some(cooked) = cooked.as_mut() {
                        cooked.extend_from_slice(&raw[first..]);
                    }
                }
            }
        }
    }

    /// A template's escape: as a string's, except that a template has no legacy octal escape and
    /// no `\8` or `\9`; `\0` must not be followed by a digit (ECMA-262 12.9.6).
    fn template_escape(&mut self, units: &mut Vec<u16>) -> Result<(), SourceError> {
        match self.peek_byte(0) {
            Some(b'0') if !self.peek_byte(1).is_some_and(|byte| byte.is_ascii_digit()) => {}
            Some(b'0'..=b'9') => {
                return Err(self.error(
                    SourceErrorKind::Syntax,
                    "octal escape sequences are not allowed in template strings",
                ));
            }
            _ => {}
        }
        self.escape(units)
    }

    fn escape(&mut self, units: &mut Vec<u16>) -> Result<(), SourceError> {
        let Some(character) = self.peek_char() else {
            return Err(self.error(SourceErrorKind::Syntax, "unterminated string literal"));
        };
        self.position += character.len_utf8();
        let unit = match character {
            'n' => 0x0A,
            't' => 0x09,
            'r' => 0x0D,
            'b' => 0x08,
            'f' => 0x0C,
            'v' => 0x0B,
            '0' if !self.peek_byte(0).is_some_and(|byte| byte.is_ascii_digit()) => 0,
            '0'..='7' => {
                // A legacy octal escape: up to three digits, at most 0o377.
                self.legacy = true;
                let mut value = u32::from(character) - u32::from('0');
                let longest = if character <= '3' { 3 } else { 2 };
                for _ in 1..longest {
                    match self.peek_byte(0) {
                        Some(byte @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(byte - b'0');
                            self.position += 1;
                        }
                        _ => break,
                    }
                }
                value as u16
            }
            '8' | '9' => {
                // A non-octal decimal escape stands for the digit itself, as sloppy code allows.
                self.legacy = true;
                character as u16
            }
            'x' => self.hex_value(2)? as u16,
            'u' => {
                let code_point = if self.peek_byte(0) == Some(b'{') {
                    self.position += 1;
                    let mut value = 0_u32;
                    let mut count = 0;
                    while self.peek_byte(0) != Some(b'}') {
                        value = value
                            .checked_mul(16)
                            .and_then(|scaled| scaled.checked_add(self.hex_value(1).ok()?))
                            .filter(|&value| value <= 0x10_FFFF)
                            .ok_or_else(|| {
                                self.error(SourceErrorKind::Syntax, "invalid unicode escape")
                            })?;
                        count += 1;
                    }
                    self.position += 1;
                    if count == 0 {
                        return Err(self.error(SourceErrorKind::Syntax, "invalid unicode escape"));
                    }
                    value
                } else {
                    self.hex_value(4)?
                };
                if code_point > 0xFFFF {
                    let offset = code_point - 0x1_0000;
                    units.push(0xD800 + (offset >> 10) as u16);
                    units.push(0xDC00 + (offset & 0x3FF) as u16);
                    return Ok(());
                }
                code_point as u16
            }
            '\r' => {
                if self.peek_byte(0) == Some(b'\n') {
                    self.position += 1;
                }
                return Ok(());
            }
            '\n' | '\u{2028}' | '\u{2029}' => {
                return Ok(());
            }
            other => {
                self.push_char(units, other, self.position - other.len_utf8());
                return Ok(());
            }
        };
        units.push(unit);
        Ok(())
    }

    fn punct(&mut self) -> Result<Tok, SourceError> {
        let rest = self.source.get(self.position..).unwrap_or_default();
        let at = |place: usize| rest.get(place).copied().unwrap_or(0);
        let next = at(1);
        // The longest that the source has here.
        let (punct, length) = match at(0) {
            b'{' => (P::LBrace, 1),
            b'}' => (P::RBrace, 1),
            b'(' => (P::LParen, 1),
            b')' => (P::RParen, 1),
            b'[' => (P::LBracket, 1),
            b']' => (P::RBracket, 1),
            b';' => (P::Semicolon, 1),
            b',' => (P::Comma, 1),
            b'~' => (P::Tilde, 1),
            b':' => (P::Colon, 1),
            b'`' => (P::Backtick, 1),
            b'#' => (P::Hash, 1),
            b'@' => (P::At, 1),
            b'.' if next == b'.' && at(2) == b'.' => (P::Ellipsis, 3),
            b'.' => (P::Dot, 1),
            b'=' => match (next, at(2)) {
                (b'=', b'=') => (P::EqEqEq, 3),
                (b'=', _) => (P::EqEq, 2),
                (b'>', _) => (P::Arrow, 2),
                _ => (P::Assign, 1),
            },
            b'!' => match (next, at(2)) {
                (b'=', b'=') => (P::NotEqEq, 3),
                (b'=', _) => (P::NotEq, 2),
                _ => (P::Bang, 1),
            },
            b'<' => match (next, at(2)) {
                (b'<', b'=') => (P::ShlAssign, 3),
                (b'<', _) => (P::Shl, 2),
                (b'=', _) => (P::Le, 2),
                _ => (P::Lt, 1),
            },
            b'>' => match (next, at(2), at(3)) {
                (b'>', b'>', b'=') => (P::UShrAssign, 4),
                (b'>', b'>', _) => (P::UShr, 3),
                (b'>', b'=', _) => (P::ShrAssign, 3),
                (b'>', ..) => (P::Shr, 2),
                (b'=', ..) => (P::Ge, 2),
                _ => (P::Gt, 1),
            },
            b'&' => match (next, at(2)) {
                (b'&', b'=') => (P::AmpAmpAssign, 3),
                (b'&', _) => (P::AmpAmp, 2),
                (b'=', _) => (P::AmpAssign, 2),
                _ => (P::Amp, 1),
            },
            b'|' => match (next, at(2)) {
                (b'|', b'=') => (P::PipePipeAssign, 3),
                (b'|', _) => (P::PipePipe, 2),
                (b'=', _) => (P::PipeAssign, 2),
                _ => (P::Pipe, 1),
            },
            b'?' => match (next, at(2)) {
                (b'?', b'=') => (P::QuestionQuestionAssign, 3),
                (b'?', _) => (P::QuestionQuestion, 2),
                // `?.` followed by a digit is a conditional and a number.
                (b'.', after) if !after.is_ascii_digit() => (P::QuestionDot, 2),
                _ => (P::Question, 1),
            },
            b'*' => match (next, at(2)) {
                (b'*', b'=') => (P::StarStarAssign, 3),
                (b'*', _) => (P::StarStar, 2),
                (b'=', _) => (P::StarAssign, 2),
                _ => (P::Star, 1),
            },
            b'+' => match next {
                b'+' => (P::PlusPlus, 2),
                b'=' => (P::PlusAssign, 2),
                _ => (P::Plus, 1),
            },
            b'-' => match next {
                b'-' => (P::MinusMinus, 2),
                b'=' => (P::MinusAssign, 2),
                _ => (P::Minus, 1),
            },
            b'/' if next == b'=' => (P::SlashAssign, 2),
            b'/' => (P::Slash, 1),
            b'%' if next == b'=' => (P::PercentAssign, 2),
            b'%' => (P::Percent, 1),
            b'^' if next == b'=' => (P::CaretAssign, 2),
            b'^' => (P::Caret, 1),
            _ => return Err(self.error(SourceErrorKind::Syntax, "unexpected character")),
        };
        self.position += length;
        Ok(Tok::Punct(punct))
    }
}

/// Appends the raw text of a template chunk, where a carriage return and a carriage return with a
/// line feed each read as one line feed.
fn push_raw_units(raw: &mut Vec<u16>, text: &[u16]) {
    let mut units = text.iter().copied().peekable();
    while let Some(unit) = units.next() {
        if unit == 0x0D {
            if units.peek() == Some(&0x0A) {
                units.next();
            }
            raw.push(0x0A);
        } else {
            raw.push(unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(source: &str) -> Vec<Tok> {
        let mut lexer = Lexer::new(source);
        let mut out = Vec::new();
        loop {
            let token = lexer.next_token().expect("lexes");
            if token.tok == Tok::Eof {
                return out;
            }
            out.push(token.tok);
        }
    }

    #[test]
    fn lexes_numbers_strings_and_punctuators() {
        assert_eq!(
            tokens("x >>>= 0x1_0 + .5e1; 'a\\u{1F600}'"),
            vec![
                Tok::Ident("x".into()),
                Tok::Punct(P::UShrAssign),
                Tok::Number(16.0),
                Tok::Punct(P::Plus),
                Tok::Number(5.0),
                Tok::Punct(P::Semicolon),
                Tok::Str(vec![0x61, 0xD83D, 0xDE00].into()),
            ]
        );
    }

    #[test]
    fn records_newlines_for_semicolon_insertion() {
        let mut lexer = Lexer::new("a /* x\n */ b // c\n c");
        assert!(!lexer.next_token().expect("a").newline_before);
        let b = lexer.next_token().expect("b");
        assert!(b.newline_before);
        assert_eq!(b.start, 11);
        assert!(lexer.next_token().expect("c").newline_before);
    }

    #[test]
    fn rejects_malformed_input_deterministically() {
        for source in ["'abc", "1__0", "3in", "/* open", "0x", "1e+"] {
            let mut lexer = Lexer::new(source);
            let mut failed = false;
            for _ in 0..4 {
                match lexer.next_token() {
                    Err(_) => {
                        failed = true;
                        break;
                    }
                    Ok(token) if token.tok == Tok::Eof => break,
                    Ok(_) => {}
                }
            }
            assert!(failed, "{source}");
        }
    }
}
