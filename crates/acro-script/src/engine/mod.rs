//! The script engine behind this crate. The bindings use the names below, and do not know which
//! engine that is.
//!
//! It is QuickJS-NG, unless the feature `acro-engine` chooses acro-ecma.

#[cfg(feature = "acro-engine")]
mod acro;
#[cfg(feature = "acro-engine")]
pub(crate) use acro::*;

// Both engines are in such a build, but only acro-ecma runs.
#[cfg(all(feature = "quickjs", feature = "acro-engine"))]
use rquickjs as _;

#[cfg(all(feature = "quickjs", not(feature = "acro-engine")))]
mod quickjs;
#[cfg(all(feature = "quickjs", not(feature = "acro-engine")))]
pub(crate) use quickjs::*;

#[cfg(not(any(feature = "quickjs", feature = "acro-engine")))]
compile_error!("acro-script needs the feature `quickjs` or `acro-engine`");

use crate::{InterruptState, ScriptExceptionDetails, ScriptThrownValueKind};
