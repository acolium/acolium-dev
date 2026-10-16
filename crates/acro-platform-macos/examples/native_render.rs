#[cfg(target_os = "macos")]
use acro_engine::render_html;
#[cfg(target_os = "macos")]
use acro_geometry::{Point, Size};
#[cfg(target_os = "macos")]
use acro_gpu::{FrameDescriptor, GpuRenderer, PixelFormat};
#[cfg(target_os = "macos")]
use acro_gpu_wgpu::{SystemFont, TextMeasurer, WgpuRenderer};
#[cfg(target_os = "macos")]
use acro_platform::{ApplicationHandler, PlatformEvent, SurfaceMetrics};
#[cfg(target_os = "macos")]
use acro_platform_macos::{MacApplication, MacWindow, MacWindowHandler};
#[cfg(target_os = "macos")]
use acro_scene::Scene;
#[cfg(target_os = "macos")]
use std::sync::Arc;

#[cfg(target_os = "macos")]
const CAPTURE_DIRECTORY: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/native-captures");

#[cfg(target_os = "macos")]
struct RenderApplication {
    scene: Scene,
    renderer: Option<WgpuRenderer>,
    font: Option<SystemFont>,
    metrics: Option<SurfaceMetrics>,
    content_height: f32,
    scroll_offset: Point,
    tall_page: bool,
    list_page: bool,
    links_page: bool,
    images_page: bool,
    css_page: bool,
    capture_count: u8,
    warm_redraw_pending: bool,
    steady_upload_bytes: Option<u64>,
    scroll_upload_bytes: Option<u64>,
    error: Option<String>,
}

#[cfg(target_os = "macos")]
impl RenderApplication {
    fn replace_scene(&mut self, viewport: Size) -> Result<(), Box<dyn std::error::Error>> {
        let font = self
            .font
            .as_ref()
            .ok_or("system font was not initialized")?;
        let source = if self.css_page {
            include_str!("../../../tests/fixtures/author-css.html")
        } else if self.images_page {
            include_str!("../../../tests/fixtures/images.html")
        } else if self.links_page {
            include_str!("../../../tests/fixtures/links.html")
        } else if self.list_page {
            include_str!("../../../tests/fixtures/lists.html")
        } else if self.tall_page {
            include_str!("../../../tests/fixtures/tall.html")
        } else {
            include_str!("../../../tests/fixtures/basic.html")
        };
        let output = render_html(source, viewport, font as &dyn TextMeasurer)
            .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
        self.content_height = output.layout.content_size.height;
        self.scroll_offset.y = bounded_scroll_y(
            self.scroll_offset.y,
            0.0,
            self.content_height,
            viewport.height,
        );
        self.scene.replace(&output.display_list);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn bounded_scroll_y(current: f32, delta: f32, content_height: f32, viewport_height: f32) -> f32 {
    let maximum = if content_height.is_finite() && viewport_height.is_finite() {
        (content_height - viewport_height).max(0.0)
    } else {
        0.0
    };
    let current = if current.is_finite() { current } else { 0.0 };
    let delta = if delta.is_finite() { delta } else { 0.0 };
    (current + delta).clamp(0.0, maximum)
}

#[cfg(target_os = "macos")]
fn capture_path(capture_count: u8) -> Option<String> {
    match capture_count {
        0 => Some(format!("{CAPTURE_DIRECTORY}/basic-800x600.ppm")),
        1 => Some(format!("{CAPTURE_DIRECTORY}/basic-320x480.ppm")),
        2 => Some(format!("{CAPTURE_DIRECTORY}/basic-1000x600.ppm")),
        3 => Some(format!("{CAPTURE_DIRECTORY}/tall-top-320x480.ppm")),
        4 => Some(format!("{CAPTURE_DIRECTORY}/tall-scrolled-320x480.ppm")),
        5 => Some(format!("{CAPTURE_DIRECTORY}/lists-400x500.ppm")),
        6 => Some(format!("{CAPTURE_DIRECTORY}/links-420x520.ppm")),
        7 => Some(format!("{CAPTURE_DIRECTORY}/images-440x540.ppm")),
        8 => Some(format!("{CAPTURE_DIRECTORY}/author-css-500x520.ppm")),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
impl ApplicationHandler for RenderApplication {
    fn event(&mut self, event: PlatformEvent) {
        match event {
            PlatformEvent::Resized { metrics, .. } => {
                eprintln!("native render: resize {metrics:?}");
                if self.metrics == Some(metrics) {
                    return;
                }
                self.metrics = Some(metrics);
                if let Err(error) = self.replace_scene(metrics.logical_size) {
                    self.error = Some(error.to_string());
                }
                if let Some(renderer) = self.renderer.as_mut() {
                    if let Err(error) = renderer.resize(metrics) {
                        self.error = Some(error.to_string());
                    }
                    if self.capture_count > 0 {
                        renderer.request_capture_next_frame();
                    }
                    renderer.request_redraw();
                }
            }
            PlatformEvent::RedrawRequested { .. } => {
                eprintln!("native render: redraw requested");
                let (Some(renderer), Some(metrics)) = (self.renderer.as_mut(), self.metrics) else {
                    return;
                };
                let mut frame = FrameDescriptor::for_scene(metrics, &self.scene);
                frame.scroll_offset = self.scroll_offset;
                match renderer.render(&self.scene, frame) {
                    Ok(stats) => {
                        if self.warm_redraw_pending {
                            self.warm_redraw_pending = false;
                            self.steady_upload_bytes = Some(stats.uploaded_bytes);
                            if stats.uploaded_bytes != 0 {
                                self.error = Some(format!(
                                    "unchanged redraw uploaded {} bytes",
                                    stats.uploaded_bytes
                                ));
                            } else {
                                renderer.request_inner_size(Size::new(320.0, 480.0));
                            }
                        }
                        if let Some(capture) = renderer.take_capture() {
                            let Some(path) = capture_path(self.capture_count) else {
                                self.error = Some("unexpected extra captured frame".to_owned());
                                return;
                            };
                            match write_capture(&path, &capture) {
                                Ok(()) => {
                                    if let Err(error) = write_capture_metadata(
                                        &path,
                                        &capture,
                                        stats,
                                        renderer.glyph_atlas_capacity_bytes(),
                                        renderer.gpu_capacity_bytes(),
                                        self.content_height,
                                    ) {
                                        self.error = Some(error.to_string());
                                        return;
                                    }
                                    println!(
                                        "capture={} logical={}x{} physical={}x{} scale={} scroll_y={} uploaded_bytes={} submissions={} atlas_capacity={} gpu_capacity={}",
                                        path,
                                        frame.logical_viewport.width,
                                        frame.logical_viewport.height,
                                        frame.physical_size.width,
                                        frame.physical_size.height,
                                        frame.scale_factor,
                                        frame.scroll_offset.y,
                                        stats.uploaded_bytes,
                                        stats.submission_count,
                                        renderer.glyph_atlas_capacity_bytes(),
                                        renderer.gpu_capacity_bytes(),
                                    );
                                    if self.capture_count == 4 {
                                        self.scroll_upload_bytes = Some(stats.uploaded_bytes);
                                    }
                                    self.capture_count += 1;
                                    match self.capture_count {
                                        1 => {
                                            self.warm_redraw_pending = true;
                                            renderer.request_redraw();
                                        }
                                        2 => renderer.request_inner_size(Size::new(1000.0, 600.0)),
                                        3 => {
                                            self.tall_page = true;
                                            self.scroll_offset = Point::default();
                                            renderer.request_inner_size(Size::new(320.0, 480.0));
                                        }
                                        4 => {
                                            let previous = self.scroll_offset;
                                            self.scroll_offset.y = bounded_scroll_y(
                                                previous.y,
                                                120.0,
                                                self.content_height,
                                                frame.logical_viewport.height,
                                            );
                                            if self.scroll_offset == previous {
                                                self.error = Some(
                                                    "tall fixture has no scrollable content"
                                                        .to_owned(),
                                                );
                                            } else {
                                                renderer.request_capture_next_frame();
                                                renderer.request_redraw();
                                            }
                                        }
                                        5 => {
                                            self.list_page = true;
                                            self.scroll_offset = Point::default();
                                            renderer.request_inner_size(Size::new(400.0, 500.0));
                                        }
                                        6 => {
                                            self.links_page = true;
                                            self.scroll_offset = Point::default();
                                            renderer.request_inner_size(Size::new(420.0, 520.0));
                                        }
                                        7 => {
                                            self.images_page = true;
                                            self.scroll_offset = Point::default();
                                            renderer.request_inner_size(Size::new(440.0, 540.0));
                                        }
                                        8 => {
                                            self.css_page = true;
                                            self.scroll_offset = Point::default();
                                            renderer.request_inner_size(Size::new(500.0, 520.0));
                                        }
                                        9 => {}
                                        _ => {
                                            self.error = Some("unexpected capture count".to_owned())
                                        }
                                    }
                                }
                                Err(error) => self.error = Some(error.to_string()),
                            }
                        }
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            PlatformEvent::CloseRequested { .. } if self.capture_count != 9 => {
                self.error = Some("native window closed before all captures completed".to_owned());
            }
            PlatformEvent::CloseRequested { .. } => {}
            PlatformEvent::Scroll { delta, .. } => self.apply_scroll(delta),
            _ => {}
        }
    }
}

#[cfg(target_os = "macos")]
impl RenderApplication {
    fn apply_scroll(&mut self, delta: Point) {
        let Some(metrics) = self.metrics else {
            return;
        };
        let viewport = metrics.logical_viewport();
        let next_y = bounded_scroll_y(
            self.scroll_offset.y,
            delta.y,
            self.content_height,
            viewport.height,
        );
        if next_y != self.scroll_offset.y {
            self.scroll_offset.y = next_y;
            if let Some(renderer) = self.renderer.as_ref() {
                renderer.request_redraw();
            }
        }
    }
}

#[cfg(target_os = "macos")]
impl MacWindowHandler for RenderApplication {
    fn window_created(&mut self, window: Arc<MacWindow>) {
        eprintln!("native render: window created");
        let setup = (|| -> Result<(SystemFont, WgpuRenderer), Box<dyn std::error::Error>> {
            let font = SystemFont::load_default()?;
            eprintln!("native render: system font loaded");
            self.font = Some(font.clone());
            self.replace_scene(Size::new(800.0, 600.0))?;
            eprintln!("native render: requesting Metal device");
            let mut renderer = WgpuRenderer::new(window, font)?;
            eprintln!("native render: Metal device ready");
            renderer.request_capture_next_frame();
            Ok((
                self.font.clone().ok_or("system font was not initialized")?,
                renderer,
            ))
        })();
        match setup {
            Ok((font, renderer)) => {
                self.font = Some(font);
                self.renderer = Some(renderer);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn should_exit(&self) -> bool {
        self.capture_count == 9 || self.error.is_some()
    }
}

#[cfg(target_os = "macos")]
fn write_capture(
    path: &str,
    capture: &acro_gpu::FrameCapture,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;

    let parent = std::path::Path::new(path)
        .parent()
        .ok_or("capture output has no parent directory")?;
    std::fs::create_dir_all(parent)?;
    let mut file = std::fs::File::create(path)?;
    write!(
        file,
        "P6\n{} {}\n255\n",
        capture.frame.physical_size.width, capture.frame.physical_size.height
    )?;
    for row in capture
        .pixels
        .chunks_exact(capture.bytes_per_row)
        .take(capture.frame.physical_size.height as usize)
    {
        for pixel in row
            .chunks_exact(4)
            .take(capture.frame.physical_size.width as usize)
        {
            match capture.format {
                PixelFormat::Rgba8 => file.write_all(&pixel[..3])?,
                PixelFormat::Bgra8 => file.write_all(&[pixel[2], pixel[1], pixel[0]])?,
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn write_capture_metadata(
    capture_path: &str,
    capture: &acro_gpu::FrameCapture,
    stats: acro_gpu::FrameStats,
    glyph_atlas_capacity_bytes: usize,
    gpu_capacity_bytes: u64,
    content_height: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new(capture_path).with_extension("json");
    let frame = capture.frame;
    let json = format!(
        "{{\n  \"logical_viewport\": [{}, {}],\n  \"physical_size\": [{}, {}],\n  \"scale_factor\": {},\n  \"scroll_offset\": [{}, {}],\n  \"content_height\": {},\n  \"pixel_format\": \"{:?}\",\n  \"bytes_per_row\": {},\n  \"scene_generation\": {},\n  \"uploaded_bytes\": {},\n  \"submission_count\": {},\n  \"glyph_atlas_capacity_bytes\": {},\n  \"gpu_capacity_bytes\": {}\n}}\n",
        frame.logical_viewport.width,
        frame.logical_viewport.height,
        frame.physical_size.width,
        frame.physical_size.height,
        frame.scale_factor,
        frame.scroll_offset.x,
        frame.scroll_offset.y,
        content_height,
        capture.format,
        capture.bytes_per_row,
        frame.scene_generation,
        stats.uploaded_bytes,
        stats.submission_count,
        glyph_atlas_capacity_bytes,
        gpu_capacity_bytes,
    );
    std::fs::write(path, json)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn json_string(value: &str) -> String {
    let mut escaped = String::from("\"");
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character.is_control() => escaped.push(' '),
            character => escaped.push(character),
        }
    }
    escaped.push('"');
    escaped
}

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut application = RenderApplication {
        scene: Scene::default(),
        renderer: None,
        font: None,
        metrics: None,
        content_height: 0.0,
        scroll_offset: Point::default(),
        tall_page: false,
        list_page: false,
        links_page: false,
        images_page: false,
        css_page: false,
        capture_count: 0,
        warm_redraw_pending: false,
        steady_upload_bytes: None,
        scroll_upload_bytes: None,
        error: None,
    };
    let run_result = MacApplication.run_native(&mut application);
    let error = application
        .error
        .clone()
        .or_else(|| run_result.as_ref().err().map(ToString::to_string))
        .or_else(|| {
            (application.capture_count != 9)
                .then(|| "native render exited before completing all captures".to_owned())
        })
        .or_else(|| {
            (application.steady_upload_bytes != Some(0))
                .then(|| "unchanged redraw did not report zero GPU upload bytes".to_owned())
        })
        .or_else(|| {
            (application.scroll_upload_bytes != Some(16))
                .then(|| "scroll frame did not upload only the view transform".to_owned())
        });
    let error_value = error
        .as_deref()
        .map(json_string)
        .unwrap_or_else(|| "null".to_owned());
    let steady_upload = application
        .steady_upload_bytes
        .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string());
    let status = format!(
        "{{\n  \"successful\": {},\n  \"capture_count\": {},\n  \"steady_redraw_uploaded_bytes\": {},\n  \"scroll_uploaded_bytes\": {},\n  \"error\": {}\n}}\n",
        error.is_none(),
        application.capture_count,
        steady_upload,
        application
            .scroll_upload_bytes
            .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string()),
        error_value,
    );
    std::fs::write(format!("{CAPTURE_DIRECTORY}/run-status.json"), status)?;
    if let Some(error) = error {
        return Err(error.into());
    }
    run_result?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("the native renderer example is only available on macOS");
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::bounded_scroll_y;

    #[test]
    fn scroll_offset_is_clamped_to_document_bounds() {
        assert_eq!(bounded_scroll_y(0.0, 120.0, 900.0, 480.0), 120.0);
        assert_eq!(bounded_scroll_y(350.0, 100.0, 900.0, 480.0), 420.0);
        assert_eq!(bounded_scroll_y(10.0, -30.0, 900.0, 480.0), 0.0);
        assert_eq!(bounded_scroll_y(5.0, f32::NAN, 900.0, 480.0), 5.0);
    }
}
