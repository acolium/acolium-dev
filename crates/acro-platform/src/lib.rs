#![forbid(unsafe_code)]
//! Platform-neutral application/window/event contracts.

use acro_foundation::{INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8, MAX_TEXT_INPUT_COMMIT_BYTES};
use acro_geometry::{Point, Size};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId(u64);

impl WindowId {
    #[must_use]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

pub const MAX_PHYSICAL_SURFACE_DIMENSION: u32 = 32_768;
pub const MAX_PHYSICAL_SURFACE_PIXELS: u64 = 64 * 1024 * 1024;
pub const MAX_PLATFORM_TEXT_COMMIT_BYTES: usize = MAX_TEXT_INPUT_COMMIT_BYTES;
pub const MIN_PAGE_ZOOM: f32 = 0.25;
pub const MAX_PAGE_ZOOM: f32 = 5.0;
pub const DEFAULT_PAGE_ZOOM: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicalSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMetrics {
    pub logical_size: Size,
    pub scale_factor: f32,
}

impl SurfaceMetrics {
    #[must_use]
    pub fn normalized_scale_factor(self) -> f32 {
        if self.scale_factor.is_finite() && self.scale_factor > 0.0 {
            self.scale_factor
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn logical_viewport(self) -> Size {
        self.drawable_geometry().0
    }

    #[must_use]
    pub fn physical_size(self) -> PhysicalSize {
        self.drawable_geometry().1
    }

    fn drawable_geometry(self) -> (Size, PhysicalSize) {
        let scale = self.normalized_scale_factor();
        let logical_width = finite_nonnegative(self.logical_size.width);
        let logical_height = finite_nonnegative(self.logical_size.height);
        if scale == 0.0 {
            return (Size::default(), PhysicalSize::default());
        }

        let raw_width = f64::from(logical_width) * f64::from(scale);
        let raw_height = f64::from(logical_height) * f64::from(scale);
        let mut resize = 1.0_f64;
        let max_dimension = f64::from(MAX_PHYSICAL_SURFACE_DIMENSION);
        if raw_width > max_dimension {
            resize = resize.min(max_dimension / raw_width);
        }
        if raw_height > max_dimension {
            resize = resize.min(max_dimension / raw_height);
        }
        let raw_pixels = raw_width * raw_height;
        if raw_pixels > MAX_PHYSICAL_SURFACE_PIXELS as f64 {
            resize = resize.min((MAX_PHYSICAL_SURFACE_PIXELS as f64 / raw_pixels).sqrt());
        }

        let mut physical_width = (raw_width * resize).ceil() as u32;
        let mut physical_height = (raw_height * resize).ceil() as u32;
        let mut pixel_count = u64::from(physical_width) * u64::from(physical_height);
        if pixel_count > MAX_PHYSICAL_SURFACE_PIXELS {
            let pixel_scale = (MAX_PHYSICAL_SURFACE_PIXELS as f64 / pixel_count as f64).sqrt();
            physical_width = (f64::from(physical_width) * pixel_scale).floor() as u32;
            physical_height = (f64::from(physical_height) * pixel_scale).floor() as u32;
            pixel_count = u64::from(physical_width) * u64::from(physical_height);
            while pixel_count > MAX_PHYSICAL_SURFACE_PIXELS {
                if physical_width >= physical_height {
                    physical_width -= 1;
                } else {
                    physical_height -= 1;
                }
                pixel_count = u64::from(physical_width) * u64::from(physical_height);
            }
            resize = 0.0;
        }

        let physical_size = PhysicalSize {
            width: physical_width,
            height: physical_height,
        };
        let logical_viewport = if resize < 1.0 {
            Size::new(
                physical_width as f32 / scale,
                physical_height as f32 / scale,
            )
        } else {
            Size::new(logical_width, logical_height)
        };
        (logical_viewport, physical_size)
    }
}

fn finite_nonnegative(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Other(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyboardKey {
    Tab,
    Enter,
    Backspace,
    Delete,
    Space,
    Escape,
    Copy,
    Paste,
    SelectAll,
    FocusAddress,
    Back,
    Forward,
    Reload,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorStyle {
    #[default]
    Default,
    None,
    ContextMenu,
    Help,
    Link,
    Progress,
    Wait,
    Cell,
    Crosshair,
    Text,
    VerticalText,
    Alias,
    Copy,
    Move,
    NoDrop,
    NotAllowed,
    Grab,
    Grabbing,
    EResize,
    NResize,
    NeResize,
    NwResize,
    SResize,
    SeResize,
    SwResize,
    WResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize,
    AllScroll,
    ZoomIn,
    ZoomOut,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlatformEvent {
    CloseRequested {
        window: WindowId,
    },
    RedrawRequested {
        window: WindowId,
    },
    Resized {
        window: WindowId,
        metrics: SurfaceMetrics,
    },
    PointerMoved {
        window: WindowId,
        position: Point,
    },
    PointerDown {
        window: WindowId,
        button: PointerButton,
        position: Point,
        shift: bool,
        alt: bool,
    },
    PointerUp {
        window: WindowId,
        button: PointerButton,
        position: Point,
    },
    PointerLeft {
        window: WindowId,
    },
    FocusChanged {
        window: WindowId,
        focused: bool,
    },
    KeyDown {
        window: WindowId,
        key: KeyboardKey,
        shift: bool,
    },
    KeyUp {
        window: WindowId,
        key: KeyboardKey,
        shift: bool,
    },
    /// One UTF-8 chunk from a bounded OS committed-text event.
    ///
    /// Every chunk in one commit carries the same ID, unique among commits submitted to a page
    /// worker, so concurrent producers cannot combine separate text commits.
    TextInput {
        window: WindowId,
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        commit_id: u64,
        chunk_index: u8,
        chunk_count: u8,
    },
    /// One UTF-8 chunk from a bounded, user-requested plain-text clipboard paste.
    PasteText {
        window: WindowId,
        text: InlineUtf8<INLINE_TEXT_INPUT_CAPACITY_BYTES>,
        /// Identifies one logical paste across its chunks.
        commit_id: u64,
        chunk_index: u8,
        chunk_count: u8,
    },
    /// A user-requested paste with no accepted plain-text payload.
    Paste {
        window: WindowId,
    },
    /// Scroll distance in logical pixels. Positive values reveal content farther right/down.
    Scroll {
        window: WindowId,
        delta: Point,
    },
    /// Multiplicative page zoom input. `factor` is positive and `anchor` is in logical viewport
    /// coordinates; consumers apply their configured bounds and anchor policy.
    PageZoom {
        window: WindowId,
        factor: f32,
        anchor: Point,
    },
    /// Additive page zoom change, used by pinch APIs whose gesture delta is defined additively.
    /// `anchor` is in logical viewport coordinates; consumers apply their configured bounds and
    /// anchor policy.
    PageZoomDelta {
        window: WindowId,
        delta: f32,
        anchor: Point,
    },
}

/// Application callback surface implemented above OS-specific event loops.
pub trait ApplicationHandler {
    fn event(&mut self, event: PlatformEvent);

    fn cursor_style(&self) -> CursorStyle {
        CursorStyle::Default
    }
}

/// Minimal event-loop capability. Native backends own lifecycle details and
/// invoke `ApplicationHandler`; engine crates never depend on OS APIs directly.
pub trait PlatformApplication {
    type Error;

    fn run(self, handler: &mut dyn ApplicationHandler) -> Result<(), Self::Error>;
}

#[cfg(test)]
mod tests {
    use acro_foundation::{INLINE_TEXT_INPUT_CAPACITY_BYTES, InlineUtf8};
    use acro_geometry::Size;

    use super::{
        MAX_PHYSICAL_SURFACE_DIMENSION, MAX_PHYSICAL_SURFACE_PIXELS,
        MAX_PLATFORM_TEXT_COMMIT_BYTES, PhysicalSize, PlatformEvent, SurfaceMetrics, WindowId,
    };

    #[test]
    fn committed_text_platform_event_is_copyable_and_utf8_complete() {
        let event = PlatformEvent::TextInput {
            window: WindowId::new(4),
            text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("東京")
                .expect("text fits the platform payload"),
            commit_id: 7,
            chunk_index: 0,
            chunk_count: 1,
        };
        let copy = event;

        assert_eq!(copy, event);
        assert_eq!(MAX_PLATFORM_TEXT_COMMIT_BYTES, 8_000);
        assert!(matches!(
            copy,
            PlatformEvent::TextInput { text, .. } if text.as_str() == "東京"
        ));
        let paste = PlatformEvent::PasteText {
            window: WindowId::new(4),
            text: InlineUtf8::<INLINE_TEXT_INPUT_CAPACITY_BYTES>::try_from_str("paste")
                .expect("text fits the platform payload"),
            commit_id: 8,
            chunk_index: 0,
            chunk_count: 1,
        };
        assert!(matches!(
            paste,
            PlatformEvent::PasteText { text, commit_id: 8, .. } if text.as_str() == "paste"
        ));
        let empty_paste = PlatformEvent::Paste {
            window: WindowId::new(4),
        };
        assert_eq!(
            empty_paste,
            PlatformEvent::Paste {
                window: WindowId::new(4)
            }
        );
    }

    #[test]
    fn surface_metrics_convert_logical_to_physical_pixels() {
        let metrics = SurfaceMetrics {
            logical_size: Size::new(640.0, 480.0),
            scale_factor: 2.0,
        };
        assert_eq!(
            metrics.physical_size(),
            PhysicalSize {
                width: 1280,
                height: 960,
            }
        );
        assert_eq!(metrics.logical_viewport(), Size::new(640.0, 480.0));

        let fractional = SurfaceMetrics {
            logical_size: Size::new(10.1, 5.2),
            scale_factor: 1.5,
        };
        assert_eq!(
            fractional.physical_size(),
            PhysicalSize {
                width: 16,
                height: 8,
            }
        );
    }

    #[test]
    fn invalid_and_oversized_surface_dimensions_are_bounded() {
        let invalid = SurfaceMetrics {
            logical_size: Size::new(-1.0, f32::INFINITY),
            scale_factor: 2.0,
        };
        assert_eq!(invalid.physical_size(), PhysicalSize::default());
        assert_eq!(invalid.logical_viewport(), Size::default());

        let oversized = SurfaceMetrics {
            logical_size: Size::new(50_000.0, 50_000.0),
            scale_factor: 2.0,
        };
        let physical_size = oversized.physical_size();
        assert!(physical_size.width <= MAX_PHYSICAL_SURFACE_DIMENSION);
        assert!(physical_size.height <= MAX_PHYSICAL_SURFACE_DIMENSION);
        assert!(
            u64::from(physical_size.width) * u64::from(physical_size.height)
                <= MAX_PHYSICAL_SURFACE_PIXELS
        );
        assert_eq!(oversized.logical_viewport(), Size::new(4096.0, 4096.0));
    }

    #[test]
    fn zero_or_invalid_scale_has_zero_physical_extent() {
        for scale_factor in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let metrics = SurfaceMetrics {
                logical_size: Size::new(640.0, 480.0),
                scale_factor,
            };
            assert_eq!(metrics.physical_size(), PhysicalSize::default());
            assert_eq!(metrics.normalized_scale_factor(), 0.0);
        }
    }
}
