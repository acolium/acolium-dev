#![forbid(unsafe_code)]
//! Platform-neutral application/window/event contracts.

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMetrics {
    pub logical_size: Size,
    pub scale_factor: f32,
}

impl SurfaceMetrics {
    #[must_use]
    pub fn physical_size(self) -> Size {
        Size::new(
            (self.logical_size.width * self.scale_factor).max(0.0),
            (self.logical_size.height * self.scale_factor).max(0.0),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Other(u8),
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
    },
    PointerUp {
        window: WindowId,
        button: PointerButton,
        position: Point,
    },
}

/// Application callback surface implemented above OS-specific event loops.
pub trait ApplicationHandler {
    fn event(&mut self, event: PlatformEvent);
}

/// Minimal event-loop capability. Native backends own lifecycle details and
/// invoke `ApplicationHandler`; engine crates never depend on OS APIs directly.
pub trait PlatformApplication {
    type Error;

    fn run(self, handler: &mut dyn ApplicationHandler) -> Result<(), Self::Error>;
}

#[cfg(test)]
mod tests {
    use acro_geometry::Size;

    use super::SurfaceMetrics;

    #[test]
    fn surface_metrics_convert_logical_to_physical_pixels() {
        let metrics = SurfaceMetrics {
            logical_size: Size::new(640.0, 480.0),
            scale_factor: 2.0,
        };
        assert_eq!(metrics.physical_size(), Size::new(1280.0, 960.0));
    }
}
