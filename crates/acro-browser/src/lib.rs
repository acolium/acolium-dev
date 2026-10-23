#![forbid(unsafe_code)]
//! Browser application state above the document and platform layers.

mod navigation;
mod navigation_url;
mod stylesheet;
mod stylesheet_response;

pub use navigation::{
    InvalidHistoryLimit, LoadState, MAX_HISTORY_ENTRIES, NavigationController, NavigationGeneration,
};
pub use navigation_url::{MAX_NAVIGATION_URL_BYTES, NavigationUrl, NavigationUrlError};
pub use stylesheet::{
    MAX_STYLESHEET_HEAD_CHILDREN, MAX_STYLESHEET_HEAD_LOOKUP_CHILDREN,
    MAX_STYLESHEET_LINK_REFERENCES, MAX_STYLESHEET_REFERENCE_URL_BYTES, StylesheetDiscovery,
    StylesheetDiscoveryLimit, StylesheetReference, discover_stylesheet_references,
};
pub use stylesheet_response::{
    LoadedStylesheetSource, MAX_STYLESHEET_RESPONSE_BYTES, StylesheetResponseError,
    StylesheetResponseFailure, StylesheetResponseSet, StylesheetResponseState,
    StylesheetResponseStats,
};
