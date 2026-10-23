#![forbid(unsafe_code)]
//! Browser application state above the document and platform layers.

mod navigation;
mod navigation_url;

pub use navigation::{
    InvalidHistoryLimit, LoadState, MAX_HISTORY_ENTRIES, NavigationController, NavigationGeneration,
};
pub use navigation_url::{MAX_NAVIGATION_URL_BYTES, NavigationUrl, NavigationUrlError};
