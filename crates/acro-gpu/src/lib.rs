#![forbid(unsafe_code)]
//! Backend-neutral GPU renderer contract.

use acro_geometry::{Point, Size};
use acro_platform::{MAX_PAGE_ZOOM, MIN_PAGE_ZOOM, PhysicalSize, SurfaceMetrics};
use acro_scene::{Scene, SceneGeneration};
use acro_style::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScissorRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameDescriptor {
    pub logical_viewport: Size,
    pub physical_size: PhysicalSize,
    pub scale_factor: f32,
    /// Page-wide presentation scale, separate from the platform backing scale.
    pub page_zoom: f32,
    /// Document scroll offset in logical pixels. Positive values reveal lower/right content.
    pub scroll_offset: Point,
    /// Viewport-space origin where document coordinates are placed.
    pub document_origin: Point,
    pub clear_color: Color,
    pub scene_generation: u64,
    pub scissor: ScissorRect,
}

impl FrameDescriptor {
    #[must_use]
    pub fn for_scene(surface: SurfaceMetrics, scene: &Scene) -> Self {
        let physical_size = surface.physical_size();
        Self {
            logical_viewport: surface.logical_viewport(),
            physical_size,
            scale_factor: surface.normalized_scale_factor(),
            page_zoom: 1.0,
            scroll_offset: Point::default(),
            document_origin: Point::default(),
            clear_color: scene.canvas_background(),
            scene_generation: generation_as_u64(scene.generation()),
            scissor: ScissorRect {
                x: 0,
                y: 0,
                width: physical_size.width,
                height: physical_size.height,
            },
        }
    }

    /// Returns a finite, bounded page scale for renderer transforms and glyph rasterization.
    #[must_use]
    pub fn normalized_page_zoom(self) -> f32 {
        if self.page_zoom.is_finite() {
            self.page_zoom.clamp(MIN_PAGE_ZOOM, MAX_PAGE_ZOOM)
        } else {
            1.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Rgba8,
    Bgra8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureError {
    InvalidStride,
    SizeOverflow,
    BufferLengthMismatch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameCapture {
    pub frame: FrameDescriptor,
    pub format: PixelFormat,
    pub bytes_per_row: usize,
    pub pixels: Vec<u8>,
}

impl FrameCapture {
    pub fn new(
        frame: FrameDescriptor,
        format: PixelFormat,
        bytes_per_row: usize,
        pixels: Vec<u8>,
    ) -> Result<Self, CaptureError> {
        let minimum_stride = usize::try_from(frame.physical_size.width)
            .ok()
            .and_then(|width| width.checked_mul(4))
            .ok_or(CaptureError::SizeOverflow)?;
        if bytes_per_row < minimum_stride {
            return Err(CaptureError::InvalidStride);
        }
        let expected_len = bytes_per_row
            .checked_mul(
                usize::try_from(frame.physical_size.height)
                    .map_err(|_| CaptureError::SizeOverflow)?,
            )
            .ok_or(CaptureError::SizeOverflow)?;
        if pixels.len() != expected_len {
            return Err(CaptureError::BufferLengthMismatch);
        }
        Ok(Self {
            frame,
            format,
            bytes_per_row,
            pixels,
        })
    }
}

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

    fn render(&mut self, scene: &Scene, frame: FrameDescriptor) -> Result<FrameStats, Self::Error>;

    /// Allows backends to drop transient/cached resources after memory pressure
    /// or when a background tab becomes inactive.
    fn trim_memory(&mut self);
}

#[must_use]
pub fn generation_as_u64(generation: SceneGeneration) -> u64 {
    generation.get()
}

#[cfg(test)]
mod tests {
    use acro_geometry::{Point, Size};
    use acro_paint::{DisplayCommand, DisplayList};
    use acro_platform::{PhysicalSize, SurfaceMetrics};
    use acro_scene::Scene;
    use acro_style::Color;

    use super::{CaptureError, FrameCapture, FrameDescriptor, PixelFormat, ScissorRect};

    #[test]
    fn frame_descriptor_keeps_logical_and_physical_coordinates_separate() {
        let mut scene = Scene::default();
        let generation = scene.replace(&DisplayList {
            commands: vec![DisplayCommand::ClearCanvas {
                color: Color::rgb(12, 34, 56),
            }],
            ..DisplayList::default()
        });
        let frame = FrameDescriptor::for_scene(
            SurfaceMetrics {
                logical_size: Size::new(640.0, 480.0),
                scale_factor: 2.0,
            },
            &scene,
        );

        assert_eq!(frame.logical_viewport, Size::new(640.0, 480.0));
        assert_eq!(
            frame.physical_size,
            PhysicalSize {
                width: 1280,
                height: 960
            }
        );
        assert_eq!(frame.scale_factor, 2.0);
        assert_eq!(frame.normalized_page_zoom(), 1.0);
        assert_eq!(frame.scroll_offset, Point::default());
        assert_eq!(frame.clear_color, Color::rgb(12, 34, 56));
        assert_eq!(frame.scene_generation, generation.get());
        assert_eq!(
            frame.scissor,
            ScissorRect {
                x: 0,
                y: 0,
                width: 1280,
                height: 960,
            }
        );
    }

    #[test]
    fn frame_descriptor_bounds_page_zoom_and_rejects_non_finite_values() {
        let scene = Scene::default();
        let frame = FrameDescriptor::for_scene(
            SurfaceMetrics {
                logical_size: Size::new(10.0, 10.0),
                scale_factor: 1.0,
            },
            &scene,
        );

        assert_eq!(
            FrameDescriptor {
                page_zoom: 0.1,
                ..frame
            }
            .normalized_page_zoom(),
            0.25
        );
        assert_eq!(
            FrameDescriptor {
                page_zoom: 9.0,
                ..frame
            }
            .normalized_page_zoom(),
            5.0
        );
        assert_eq!(
            FrameDescriptor {
                page_zoom: f32::NAN,
                ..frame
            }
            .normalized_page_zoom(),
            1.0
        );
    }

    #[test]
    fn frame_capture_validates_stride_and_buffer_extent() {
        let mut scene = Scene::default();
        scene.replace(&DisplayList::default());
        let frame = FrameDescriptor::for_scene(
            SurfaceMetrics {
                logical_size: Size::new(2.0, 2.0),
                scale_factor: 1.0,
            },
            &scene,
        );
        let capture = FrameCapture::new(frame, PixelFormat::Rgba8, 12, vec![0; 24]).unwrap();
        assert_eq!(capture.bytes_per_row, 12);
        assert_eq!(
            FrameCapture::new(frame, PixelFormat::Rgba8, 7, vec![0; 14]),
            Err(CaptureError::InvalidStride)
        );
        assert_eq!(
            FrameCapture::new(frame, PixelFormat::Rgba8, 8, vec![0; 15]),
            Err(CaptureError::BufferLengthMismatch)
        );
        assert_eq!(
            FrameCapture::new(frame, PixelFormat::Rgba8, usize::MAX, Vec::new()),
            Err(CaptureError::SizeOverflow)
        );
    }

    #[test]
    fn zero_sized_frame_capture_is_empty_and_valid() {
        let scene = Scene::default();
        let frame = FrameDescriptor::for_scene(
            SurfaceMetrics {
                logical_size: Size::new(0.0, 0.0),
                scale_factor: 1.0,
            },
            &scene,
        );
        assert_eq!(
            FrameCapture::new(frame, PixelFormat::Bgra8, 0, Vec::new())
                .unwrap()
                .pixels,
            Vec::<u8>::new()
        );
    }
}
