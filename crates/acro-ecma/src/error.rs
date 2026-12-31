//! Host-facing error types.

use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceErrorKind {
    /// The source is not valid ECMAScript.
    Syntax,
    /// The source uses a language feature this staged engine does not implement yet.
    Unsupported,
}

/// A deterministic parse-time or compile-time failure with a 1-based source position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceError {
    pub kind: SourceErrorKind,
    pub message: &'static str,
    pub line: u32,
    pub column: u32,
}

/// The message of [`SourceError::out_of_memory`].
const OUT_OF_MEMORY: &str = "out of memory";

impl SourceError {
    /// An error at a byte offset of the source. Until [`SourceError::placed`] has the source to
    /// look for the lines, its line is zero and its column is the offset.
    pub(crate) fn at(kind: SourceErrorKind, message: &'static str, offset: u32) -> Self {
        Self {
            kind,
            message,
            line: 0,
            column: offset,
        }
    }

    /// What parsing and compiling end with when there is no memory for the lists that they make. It
    /// is reported as [`EvalError::OutOfMemory`], never as an error of the source.
    pub(crate) fn out_of_memory() -> Self {
        Self::at(SourceErrorKind::Unsupported, OUT_OF_MEMORY, 0)
    }

    pub(crate) fn is_out_of_memory(&self) -> bool {
        self.message == OUT_OF_MEMORY
    }

    /// The error with its line and column in `source`.
    pub(crate) fn placed(mut self, source: &str) -> Self {
        if self.line != 0 {
            return self;
        }
        let mut offset = source.len().min(self.column as usize);
        while !source.is_char_boundary(offset) {
            offset -= 1;
        }
        let before = &source[..offset];
        let ends = |(at, character): (usize, char)| match character {
            // The two characters of a CRLF end one line.
            '\r' => !source[at + 1..].starts_with('\n'),
            '\n' | '\u{2028}' | '\u{2029}' => true,
            _ => false,
        };
        self.line = 1 + before.char_indices().filter(|&next| ends(next)).count() as u32;
        let line_start = before
            .char_indices()
            .rev()
            .find(|&next| ends(next))
            .map_or(0, |(at, character)| at + character.len_utf8());
        self.column = (offset - line_start) as u32 + 1;
        self
    }
}

/// Why execution stopped before completing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptReason {
    /// The deterministic instruction budget was exhausted.
    Budget,
    /// The wall-clock deadline passed.
    Deadline,
    /// A [`crate::TerminateHandle`] requested termination.
    Terminated,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EvalError {
    /// The source was rejected before execution.
    Source(SourceError),
    /// Script threw a value that no handler caught. Text fields are bounded copies.
    Thrown { name: String, message: String },
    /// The heap limit could not satisfy an allocation even after collection. Uncatchable.
    OutOfMemory,
    /// Execution was interrupted. Uncatchable.
    Interrupted(InterruptReason),
    /// The source exceeded the configured byte limit.
    SourceTooLarge,
    /// An engine invariant failed. The runtime stays memory-safe; the realm should be discarded.
    Internal(&'static str),
}

impl fmt::Display for EvalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(error) => write!(
                formatter,
                "{}: {} at {}:{}",
                match error.kind {
                    SourceErrorKind::Syntax => "SyntaxError",
                    SourceErrorKind::Unsupported => "unsupported",
                },
                error.message,
                error.line,
                error.column
            ),
            Self::Thrown { name, message } => write!(formatter, "uncaught {name}: {message}"),
            Self::OutOfMemory => formatter.write_str("out of memory"),
            Self::Interrupted(reason) => write!(formatter, "interrupted: {reason:?}"),
            Self::SourceTooLarge => formatter.write_str("source too large"),
            Self::Internal(message) => write!(formatter, "internal engine fault: {message}"),
        }
    }
}

impl std::error::Error for EvalError {}

impl From<SourceError> for EvalError {
    fn from(error: SourceError) -> Self {
        if error.is_out_of_memory() {
            return Self::OutOfMemory;
        }
        Self::Source(error)
    }
}

#[cfg(test)]
mod tests {
    use super::{SourceError, SourceErrorKind};

    #[test]
    fn an_offset_is_placed_after_every_kind_of_line_end() {
        let source = "a\nbc\r\nd\re\u{2028}é f\n";
        let place = |offset| {
            let error = SourceError::at(SourceErrorKind::Syntax, "", offset).placed(source);
            (error.line, error.column)
        };
        assert_eq!(place(0), (1, 1));
        assert_eq!(place(1), (1, 2));
        assert_eq!(place(3), (2, 2));
        assert_eq!(place(6), (3, 1));
        assert_eq!(place(8), (4, 1));
        assert_eq!(place(12), (5, 1));
        assert_eq!(place(13), (5, 1), "inside a character");
        assert_eq!(place(15), (5, 4));
        assert_eq!(place(99), (6, 1));
    }
}
