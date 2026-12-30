//! What a host learns of a value that script threw. Nothing here runs script: a getter is never
//! called, and the walk along the prototypes stops at a proxy.

use crate::builtins::own_descriptor;
use crate::heap::Kind;
use crate::ops::Key;
use crate::string::{JsStr, number_to_string};
use crate::value::Value;
use crate::vm::Vm;

/// The most UTF-8 bytes kept of the name of a thrown error.
pub const MAX_THROWN_NAME_BYTES: usize = 128;
/// The most UTF-8 bytes kept of the message of a thrown error, or of a thrown string.
pub const MAX_THROWN_MESSAGE_BYTES: usize = 1024;
/// The most UTF-8 bytes kept of the stack of a thrown error.
pub const MAX_THROWN_STACK_BYTES: usize = 4096;
/// How many prototypes of a thrown error may supply a property.
const MAX_PROTOTYPES: usize = 8;

/// The broad type of a thrown value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThrownKind {
    /// An object that an Error constructor made.
    Error,
    Object,
    String,
    Number,
    Boolean,
    Null,
    Undefined,
    Symbol,
    BigInt,
}

/// A copy of text of script, cut at a character boundary when it is longer than its limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThrownText {
    pub text: String,
    pub truncated: bool,
}

/// Bounded copies of what a thrown value says of itself. An error's texts are the string values
/// of data properties, its own or of one of its first eight prototypes; an accessor is not
/// called, and its text is missing. A thrown string is its own message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThrownDetails {
    pub kind: ThrownKind,
    pub name: Option<ThrownText>,
    pub message: Option<ThrownText>,
    pub stack: Option<ThrownText>,
}

/// The first bytes of `text`, at most `limit`. A lone surrogate becomes U+FFFD.
fn bounded(text: &JsStr, limit: usize) -> ThrownText {
    let mut copy = String::new();
    let mut add = |character: char| {
        let fits = copy.len() + character.len_utf8() <= limit;
        if fits {
            copy.push(character);
        }
        fits
    };
    let whole = match text {
        JsStr::Latin1(bytes) => bytes.iter().all(|&byte| add(char::from(byte))),
        JsStr::Utf16(units) => char::decode_utf16(units.iter().copied())
            .all(|unit| add(unit.unwrap_or(char::REPLACEMENT_CHARACTER))),
    };
    ThrownText {
        text: copy,
        truncated: !whole,
    }
}

impl Vm {
    /// The value of the data property `name` that `object` has or inherits, without running
    /// script.
    pub(crate) fn inert_property(&mut self, object: Value, name: &str) -> Option<Value> {
        let mut object = object.as_object()?;
        let key = Key::Atom(self.heap.intern_str(name).ok()?);
        for _ in 0..=MAX_PROTOTYPES {
            if self.is_proxy(object) {
                return None;
            }
            if let Some(found) = own_descriptor(self, object, key).ok()? {
                return found.value;
            }
            object = self.heap.object(object).ok()?.proto().as_object()?;
        }
        None
    }

    fn inert_text(&mut self, object: Value, name: &str, limit: usize) -> Option<ThrownText> {
        let text = self.inert_property(object, name)?.as_string()?;
        Some(bounded(self.heap.flat(text).ok()?, limit))
    }

    /// The `name` of the `constructor` of a thrown object, or empty.
    pub(crate) fn thrown_constructor_name(&mut self, value: Value) -> String {
        self.inert_property(value, "constructor")
            .and_then(|constructor| self.inert_text(constructor, "name", MAX_THROWN_MESSAGE_BYTES))
            .map(|name| name.text)
            .unwrap_or_default()
    }

    pub(crate) fn thrown_details(&mut self, value: Value) -> ThrownDetails {
        let kind = if let Some(object) = value.as_object() {
            match self.heap.object(object).map(|object| object.kind) {
                Ok(Kind::Error { .. }) => ThrownKind::Error,
                _ => ThrownKind::Object,
            }
        } else if value.as_string().is_some() {
            ThrownKind::String
        } else if value.as_number().is_some() {
            ThrownKind::Number
        } else if value.as_bool().is_some() {
            ThrownKind::Boolean
        } else if value.is_null() {
            ThrownKind::Null
        } else if value.as_symbol().is_some() {
            ThrownKind::Symbol
        } else if value.is_bigint() {
            ThrownKind::BigInt
        } else {
            ThrownKind::Undefined
        };
        let mut details = ThrownDetails {
            kind,
            name: None,
            message: None,
            stack: None,
        };
        if kind == ThrownKind::Error {
            details.name = self.inert_text(value, "name", MAX_THROWN_NAME_BYTES);
            details.message = self.inert_text(value, "message", MAX_THROWN_MESSAGE_BYTES);
            details.stack = self
                .inert_text(value, "stack", MAX_THROWN_STACK_BYTES)
                .or_else(|| self.traced_text(value));
        } else if let Some(text) = value.as_string() {
            details.message =
                (self.heap.flat(text).ok()).map(|text| bounded(text, MAX_THROWN_MESSAGE_BYTES));
        }
        details
    }

    /// The call list of an error that inherits the accessor for it.
    fn traced_text(&mut self, error: Value) -> Option<ThrownText> {
        let object = error.as_object()?;
        let key = Key::Atom(self.heap.intern_str("stack").ok()?);
        if own_descriptor(self, object, key).ok()?.is_some() {
            return None;
        }
        let text = self.stack_of(object).ok()?.as_string()?;
        let text = bounded(self.heap.flat(text).ok()?, MAX_THROWN_STACK_BYTES);
        (!text.text.is_empty()).then_some(text)
    }

    /// The name and message of [`crate::EvalError::Thrown`]. An object without a string `name`
    /// (the error of Test262's harness, for one) has its constructor's.
    pub(crate) fn describe_thrown(&mut self, value: Value) -> (String, String) {
        const LIMIT: usize = MAX_THROWN_MESSAGE_BYTES;
        if value.as_object().is_some() {
            let name = match self.inert_text(value, "name", LIMIT) {
                Some(name) => name.text,
                None => self.thrown_constructor_name(value),
            };
            let message = self.inert_text(value, "message", LIMIT);
            return (
                name,
                message.map(|message| message.text).unwrap_or_default(),
            );
        }
        let message = if let Some(number) = value.as_number() {
            number_to_string(number)
        } else {
            self.coerce_js_string(value)
                .map(|text| bounded(&text, LIMIT).text)
                .unwrap_or_default()
        };
        (String::new(), message)
    }
}
