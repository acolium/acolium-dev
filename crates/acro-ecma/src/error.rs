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
        Self::Source(error)
    }
}
