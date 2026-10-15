#![forbid(unsafe_code)]
//! Backend-neutral GPU renderer contract.

use acro_platform::SurfaceMetrics;
use acro_scene::{Scene, SceneGeneration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Bytes newly uploaded to GPU-visible memory for this frame.
    pub uploaded_bytes: u64,
    /// Backend draw/dispatch calls submitted for document content.
    pub submission_count: u32,
    /// Scene generation consumed by the frame.
    pub scene_generation: u64,
}

/// Rendering contract implemented by Metal first, and later DX12/Vulkan.
///
/// The contract is intentionally scene-based rather than DOM-based: GPU code
/// must not know HTML, CSS, layout trees, browser tabs, or application state.
pub trait GpuRenderer {
    type Error;

    fn resize(&mut self, metrics: SurfaceMetrics) -> Result<(), Self::Error>;

    fn render(&mut self, scene: &Scene) -> Result<FrameStats, Self::Error>;

    /// Allows backends to drop transient/cached resources after memory pressure
    /// or when a background tab becomes inactive.
    fn trim_memory(&mut self);
}

#[must_use]
pub fn generation_as_u64(generation: SceneGeneration) -> u64 {
    generation.get()
}
