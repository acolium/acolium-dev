#![forbid(unsafe_code)]
//! WGPU-backed scene renderer for the native macOS surface.

#[cfg(target_os = "macos")]
mod atlas;

#[cfg(target_os = "macos")]
mod font;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
pub use font::{ShapingCacheStats, SystemFont};

#[cfg(target_os = "macos")]
pub use macos::{WgpuFrameMetrics, WgpuRenderer, WgpuRendererError};

#[cfg(target_os = "macos")]
pub use acro_layout::TextMeasurer;

#[cfg(not(target_os = "macos"))]
pub struct WgpuRenderer;
