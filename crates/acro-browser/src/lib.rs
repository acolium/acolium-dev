#![forbid(unsafe_code)]
//! Browser application state above the document and platform layers.

mod navigation;

pub use navigation::{
    InvalidHistoryLimit, LoadState, MAX_HISTORY_ENTRIES, NavigationController, NavigationGeneration,
};
