#![forbid(unsafe_code)]
//! Native macOS window and event-loop adapter.

#[cfg(not(target_os = "macos"))]
use acro_platform::{ApplicationHandler, PlatformApplication};

#[derive(Clone, Copy, Debug, Default)]
pub struct MacApplication;

#[cfg(target_os = "macos")]
mod macos {
    use acro_geometry::{Point, Size};
    use acro_platform::{
        ApplicationHandler as AcroApplicationHandler, PlatformApplication, PlatformEvent,
        PointerButton, SurfaceMetrics, WindowId,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::error::{EventLoopError, OsError};
    use winit::event::{ElementState, MouseButton, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowAttributes, WindowId as WinitWindowId};

    use super::MacApplication;

    #[derive(Debug)]
    pub enum MacApplicationError {
        EventLoop(EventLoopError),
        Window(OsError),
    }

    impl std::fmt::Display for MacApplicationError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::EventLoop(error) => write!(f, "macOS event loop failed: {error}"),
                Self::Window(error) => write!(f, "macOS window creation failed: {error}"),
            }
        }
    }

    impl std::error::Error for MacApplicationError {}

    struct NativeApplication<'a> {
        handler: &'a mut dyn AcroApplicationHandler,
        window: Option<Window>,
        cursor_position: Point,
        window_error: Option<OsError>,
    }

    impl NativeApplication<'_> {
        fn send_resize(&mut self) {
            let Some(window) = self.window.as_ref() else {
                return;
            };
            let scale_factor = window.scale_factor();
            let physical_size = window.inner_size();
            let logical_size = Size::new(
                physical_size.width as f32 / scale_factor as f32,
                physical_size.height as f32 / scale_factor as f32,
            );
            self.handler.event(PlatformEvent::Resized {
                window: WindowId::new(1),
                metrics: SurfaceMetrics {
                    logical_size,
                    scale_factor: scale_factor as f32,
                },
            });
        }
    }

    impl ApplicationHandler for NativeApplication<'_> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attributes = WindowAttributes::default()
                .with_title("Acrolium")
                .with_inner_size(LogicalSize::new(800.0, 600.0))
                .with_min_inner_size(LogicalSize::new(320.0, 240.0));
            match event_loop.create_window(attributes) {
                Ok(window) => {
                    self.window = Some(window);
                    self.send_resize();
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
                Err(error) => {
                    self.window_error = Some(error);
                    event_loop.exit();
                }
            }
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            window_id: WinitWindowId,
            event: WindowEvent,
        ) {
            if self
                .window
                .as_ref()
                .is_none_or(|window| window.id() != window_id)
            {
                return;
            }

            let acro_window = WindowId::new(1);
            match event {
                WindowEvent::CloseRequested => {
                    self.handler.event(PlatformEvent::CloseRequested {
                        window: acro_window,
                    });
                    self.window.take();
                    event_loop.exit();
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    self.send_resize();
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
                WindowEvent::RedrawRequested => {
                    self.handler.event(PlatformEvent::RedrawRequested {
                        window: acro_window,
                    })
                }
                WindowEvent::CursorMoved { position, .. } => {
                    let scale = self
                        .window
                        .as_ref()
                        .expect("window event belongs to an active window")
                        .scale_factor();
                    self.cursor_position = Point::new(
                        position.x as f32 / scale as f32,
                        position.y as f32 / scale as f32,
                    );
                    self.handler.event(PlatformEvent::PointerMoved {
                        window: acro_window,
                        position: self.cursor_position,
                    });
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    let button = map_button(button);
                    let event = match state {
                        ElementState::Pressed => PlatformEvent::PointerDown {
                            window: acro_window,
                            button,
                            position: self.cursor_position,
                        },
                        ElementState::Released => PlatformEvent::PointerUp {
                            window: acro_window,
                            button,
                            position: self.cursor_position,
                        },
                    };
                    self.handler.event(event);
                }
                _ => {}
            }
        }
    }

    fn map_button(button: MouseButton) -> PointerButton {
        match button {
            MouseButton::Left => PointerButton::Primary,
            MouseButton::Right => PointerButton::Secondary,
            MouseButton::Middle => PointerButton::Middle,
            MouseButton::Back => PointerButton::Other(4),
            MouseButton::Forward => PointerButton::Other(5),
            MouseButton::Other(value) => PointerButton::Other(value.min(u8::MAX as u16) as u8),
        }
    }

    impl PlatformApplication for MacApplication {
        type Error = MacApplicationError;

        fn run(self, handler: &mut dyn AcroApplicationHandler) -> Result<(), Self::Error> {
            let event_loop = EventLoop::new().map_err(MacApplicationError::EventLoop)?;
            event_loop.set_control_flow(ControlFlow::Wait);
            let mut application = NativeApplication {
                handler,
                window: None,
                cursor_position: Point::default(),
                window_error: None,
            };
            event_loop
                .run_app(&mut application)
                .map_err(MacApplicationError::EventLoop)?;
            if let Some(error) = application.window_error {
                return Err(MacApplicationError::Window(error));
            }
            Ok(())
        }
    }

    pub use MacApplicationError as Error;

    #[cfg(test)]
    mod tests {
        use acro_platform::PointerButton;
        use winit::event::MouseButton;

        use super::map_button;

        #[test]
        fn native_mouse_buttons_map_to_platform_buttons() {
            assert_eq!(map_button(MouseButton::Left), PointerButton::Primary);
            assert_eq!(map_button(MouseButton::Right), PointerButton::Secondary);
            assert_eq!(map_button(MouseButton::Middle), PointerButton::Middle);
            assert_eq!(map_button(MouseButton::Back), PointerButton::Other(4));
            assert_eq!(
                map_button(MouseButton::Other(300)),
                PointerButton::Other(255)
            );
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::Error as MacApplicationError;

#[cfg(not(target_os = "macos"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacApplicationError;

#[cfg(not(target_os = "macos"))]
impl std::fmt::Display for MacApplicationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the native window backend is only available on macOS")
    }
}

#[cfg(not(target_os = "macos"))]
impl std::error::Error for MacApplicationError {}

#[cfg(not(target_os = "macos"))]
impl PlatformApplication for MacApplication {
    type Error = MacApplicationError;

    fn run(self, _handler: &mut dyn ApplicationHandler) -> Result<(), Self::Error> {
        Err(MacApplicationError)
    }
}
