#[cfg(target_os = "macos")]
use acro_engine::{PipelineMetrics, render_html, render_html_with_images};
#[cfg(target_os = "macos")]
use acro_geometry::{Point, Rect, Size};
#[cfg(target_os = "macos")]
use acro_gpu::{FrameCapture, FrameDescriptor, GpuRenderer, PixelFormat};
#[cfg(target_os = "macos")]
use acro_gpu_wgpu::{SystemFont, TextMeasurer, WgpuFrameMetrics, WgpuRenderer, WgpuRendererError};
#[cfg(target_os = "macos")]
use acro_image::ImageResourcesBuilder;
#[cfg(target_os = "macos")]
use acro_interaction::{
    ContentViewport, ImageSelectionController, LinkInteractionController, NavigationRequest,
    ScrollbarPlacement, ScrollbarPolicy, ScrollbarTrackClickBehavior, ScrollbarVisibility,
    TextNavigationKey, TextSelectionController, compute_scrollbar_layout_with_visibility,
};
#[cfg(target_os = "macos")]
use acro_paint::DisplayCommand;
#[cfg(target_os = "macos")]
use acro_platform::{
    ApplicationHandler, CursorStyle, KeyboardKey, PhysicalSize, PlatformEvent, SurfaceMetrics,
};
#[cfg(target_os = "macos")]
use acro_platform_macos::{MacApplication, MacWindow, MacWindowHandler};
#[cfg(target_os = "macos")]
use acro_scene::{Scene, SceneResourceStats, ScrollbarOverlayRect};
#[cfg(target_os = "macos")]
use acro_style::{Color, Overflow, ScrollbarColor, ScrollbarStyle, ScrollbarWidth};
#[cfg(target_os = "macos")]
use std::sync::Arc;
#[cfg(target_os = "macos")]
use std::time::Instant;

#[cfg(target_os = "macos")]
const CAPTURE_DIRECTORY: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/native-captures");
#[cfg(target_os = "macos")]
const GPU_CLIP_CONTEXT_BYTES: u64 = 64;
#[cfg(target_os = "macos")]
const GPU_BLOCK_SCROLL_OFFSET_BYTES: u64 = 16;
#[cfg(target_os = "macos")]
const GPU_RETAINED_BASE_BYTES: u64 = 2048 * 2048 + 2 * 16 + GPU_BLOCK_SCROLL_OFFSET_BYTES;
#[cfg(target_os = "macos")]
const SCROLLBAR_THICKNESS: f32 = 12.0;
#[cfg(target_os = "macos")]
const SCROLLBAR_THIN_THICKNESS: f32 = 6.0;
#[cfg(target_os = "macos")]
const SCROLLBAR_MINIMUM_THUMB: f32 = 20.0;

#[cfg(target_os = "macos")]
struct RenderApplication {
    scene: Scene,
    interaction: LinkInteractionController,
    image_selection: ImageSelectionController,
    text_selection: TextSelectionController,
    renderer: Option<WgpuRenderer>,
    font: Option<SystemFont>,
    metrics: Option<SurfaceMetrics>,
    content_height: f32,
    pipeline_metrics: PipelineMetrics,
    replace_scene_total_ns: u64,
    scroll_offset: Point,
    zoom_reference_scroll_offset: Point,
    tall_page: bool,
    list_page: bool,
    links_page: bool,
    images_page: bool,
    css_page: bool,
    block_scroll_page: bool,
    opacity_page: bool,
    block_scroll_probe_phase: u8,
    block_scroll_probe_metrics: Option<WgpuFrameMetrics>,
    opacity_resize_probe_metrics: Option<OpacityResizeProbeMetrics>,
    block_scrollbar_style: Option<(ScrollbarStyle, ScrollbarVisibility)>,
    capture_count: u8,
    warm_redraw_pending: bool,
    image_redraw_pending: bool,
    image_restore_pending: bool,
    scroll_redraw_pending: bool,
    zoom_capture_pending: bool,
    steady_upload_bytes: Option<u64>,
    scroll_upload_bytes: Option<u64>,
    steady_redraw_metrics: Option<WgpuFrameMetrics>,
    image_redraw_uploaded_bytes: Option<u64>,
    image_redraw_metrics: Option<WgpuFrameMetrics>,
    image_capture_pixels: Option<Vec<u8>>,
    image_trim_gpu_capacity: Option<u64>,
    image_trim_idempotent: bool,
    image_restore_uploaded_bytes: Option<u64>,
    image_restore_metrics: Option<WgpuFrameMetrics>,
    scroll_metrics: Option<WgpuFrameMetrics>,
    reload_metrics: Option<ReloadMetrics>,
    error: Option<String>,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, Default)]
struct ReloadMetrics {
    count: usize,
    total_cpu_ns: u64,
    scene: SceneResourceStats,
    gpu_capacity_before: u64,
    gpu_capacity_after: u64,
    shaping_cache_hit_count: usize,
    glyph_cache_capacity_entries: usize,
    vertex_scratch_capacity_bytes: u64,
    vertex_buffer_used_bytes: u64,
    vertex_buffer_capacity_bytes: u64,
    blit_buffer_bytes: u64,
    glyph_atlas_dirty_bytes: usize,
    glyph_atlas_upload_bytes: u64,
    frame_target_bytes: u64,
    draw_call_count: u32,
    trim_metrics: WgpuFrameMetrics,
    trim_gpu_capacity_bytes: u64,
    trim_idempotent: bool,
    restore_metrics: WgpuFrameMetrics,
    restore_upload_bytes: u64,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug, Default)]
struct OpacityResizeProbeMetrics {
    budget_rejected: bool,
    resize_pending_after_rejection: bool,
    recovery_pixels_match: bool,
    target_accounting_unchanged_after_rejection: bool,
    target_bytes_before: u64,
    target_bytes_after: u64,
    recovery_submissions: u32,
}

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Debug)]
struct CaptureMeasurements {
    pipeline: PipelineMetrics,
    replace_scene_total_ns: u64,
    renderer: WgpuFrameMetrics,
    scene: SceneResourceStats,
    content_height: f32,
}

#[cfg(target_os = "macos")]
impl RenderApplication {
    fn replace_scene(&mut self, viewport: Size) -> Result<(), Box<dyn std::error::Error>> {
        let tall_fixture_active = self.tall_fixture_active();
        let started = Instant::now();
        let font = self
            .font
            .as_ref()
            .ok_or("system font was not initialized")?;
        let source = if self.opacity_page {
            include_str!("../../../tests/fixtures/opacity-groups.html")
        } else if self.block_scroll_page {
            include_str!("../../../tests/fixtures/block-scroll.html")
        } else if self.css_page {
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
        let mut output = if self.images_page {
            let mut builder = ImageResourcesBuilder::default();
            builder
                .push_encoded(
                    "explicit.png",
                    include_bytes!("../../../tests/fixtures/explicit.png"),
                )
                .map_err(std::io::Error::other)?;
            builder
                .push_encoded(
                    "intrinsic.jpg",
                    include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
                )
                .map_err(std::io::Error::other)?;
            let images = builder.finish();
            render_html_with_images(source, viewport, font as &dyn TextMeasurer, &images)
        } else {
            render_html(source, viewport, font as &dyn TextMeasurer)
        }
        .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
        if tall_fixture_active {
            output.display_list.append_viewport_overlay(&[
                DisplayCommand::FillRect {
                    rect: Rect::new(0.0, 0.0, viewport.width, 48.0),
                    color: Color::rgb(24, 40, 56),
                },
                DisplayCommand::DrawViewportText {
                    text: "Fixed preview".into(),
                    origin: Point::new(16.0, 0.0),
                    clip_rect: None,
                    baseline_y: 31.0,
                    color: Color::WHITE,
                    font_size: 16.0,
                    font_weight: 600,
                    italic: false,
                },
            ])?;
        }
        self.pipeline_metrics = output.metrics;
        self.content_height = output.layout.content_size.height;
        self.scroll_offset.y = bounded_scroll_y(
            self.scroll_offset.y,
            0.0,
            self.content_height,
            viewport.height - if tall_fixture_active { 48.0 } else { 0.0 },
        );
        self.scene.replace(&output.display_list);
        self.block_scrollbar_style = if self.block_scroll_page {
            self.scene.block_scroll_ports().first().map(|port| {
                let overflow = output.styles.get(port.node).overflow_y;
                (
                    output.styles.scrollbar_style(&output.document, port.node),
                    match overflow {
                        Overflow::Visible | Overflow::Auto => ScrollbarVisibility::Auto,
                        Overflow::Scroll => ScrollbarVisibility::Always,
                        Overflow::Hidden | Overflow::Clip => ScrollbarVisibility::Never,
                    },
                )
            })
        } else {
            None
        };
        Self::update_block_scrollbar_overlays(&mut self.scene, self.block_scrollbar_style);
        if tall_fixture_active {
            self.scene.set_viewport_feedback_rects(&[(
                Rect::new(8.0, 8.0, 48.0, 32.0),
                Color::rgba(80, 142, 236, 88),
            )]);
        }
        self.image_selection.scene_changed(&self.scene);
        self.text_selection.scene_changed(&self.scene);
        let selection_rects = if self.image_selection.selection().is_some() {
            self.image_selection.selection_rects()
        } else {
            self.text_selection.selection_rects()
        };
        self.scene.set_selection_rects(selection_rects);
        if tall_fixture_active {
            self.set_selection_binding_probe();
        }
        if let Some(metrics) = self.metrics {
            self.interaction
                .refresh_hover(&self.scene, self.content_viewport(metrics));
        }
        self.replace_scene_total_ns = elapsed_ns(started);
        Ok(())
    }

    fn content_viewport(&self, metrics: SurfaceMetrics) -> ContentViewport {
        let viewport = metrics.logical_viewport();
        ContentViewport::new(
            Rect::new(
                0.0,
                if self.tall_fixture_active() {
                    48.0
                } else {
                    0.0
                },
                viewport.width,
                viewport.height
                    - if self.tall_fixture_active() {
                        48.0
                    } else {
                        0.0
                    },
            ),
            self.scroll_offset,
        )
    }

    fn tall_fixture_active(&self) -> bool {
        self.tall_page
            && !self.list_page
            && !self.links_page
            && !self.images_page
            && !self.css_page
            && !self.opacity_page
    }

    fn set_selection_binding_probe(&mut self) -> bool {
        self.scene
            .set_selection_rects(&[Rect::new(200.0, -28.0, 24.0, 24.0)])
    }

    fn update_block_scrollbar_overlays(
        scene: &mut Scene,
        scrollbar_style: Option<(ScrollbarStyle, ScrollbarVisibility)>,
    ) {
        let (Some(port), Some((style, visibility))) =
            (scene.block_scroll_ports().first().copied(), scrollbar_style)
        else {
            scene.set_scrollbar_overlays(std::iter::empty());
            return;
        };
        if style.width == ScrollbarWidth::None || visibility == ScrollbarVisibility::Never {
            scene.set_scrollbar_overlays(std::iter::empty());
            return;
        }
        let policy = ScrollbarPolicy::new(
            ScrollbarPlacement::Overlay,
            ScrollbarTrackClickBehavior::JumpToPosition,
            SCROLLBAR_THICKNESS,
            SCROLLBAR_THIN_THICKNESS,
            SCROLLBAR_MINIMUM_THUMB,
        )
        .expect("native scrollbar policy uses valid dimensions");
        let content_extent = Size::new(
            port.viewport_rect.size.width,
            port.viewport_rect.size.height + port.max_scroll_y,
        );
        let Some(geometry) = compute_scrollbar_layout_with_visibility(
            port.viewport_rect,
            content_extent,
            Point::new(0.0, port.scroll_offset_y),
            style.width,
            policy,
            ScrollbarVisibility::Never,
            visibility,
        )
        .and_then(|layout| layout.vertical) else {
            scene.set_scrollbar_overlays(std::iter::empty());
            return;
        };
        let (thumb_color, track_color) = match style.color {
            ScrollbarColor::Auto => (Color::rgba(72, 82, 96, 176), Color::rgba(72, 82, 96, 32)),
            ScrollbarColor::Explicit { thumb, track } => (thumb, track),
        };
        scene.set_scrollbar_overlays(
            [
                ScrollbarOverlayRect {
                    rect: geometry.track(),
                    color: track_color,
                    clip_context_id: port.clip_context_id,
                    scroll_port_index: None,
                },
                ScrollbarOverlayRect {
                    rect: geometry.thumb(),
                    color: thumb_color,
                    clip_context_id: port.clip_context_id,
                    scroll_port_index: None,
                },
            ]
            .into_iter(),
        );
    }

    fn update_selection_overlay(&mut self) {
        let changed = if self.tall_fixture_active() {
            self.set_selection_binding_probe()
        } else {
            let focus_outline = self.interaction.focused_link_outline(&self.scene);
            let selection_rects = if self.image_selection.selection().is_some() {
                self.image_selection.selection_rects()
            } else if !self.text_selection.selection_rects().is_empty() {
                self.text_selection.selection_rects()
            } else if let Some(ref outline) = focus_outline {
                outline.as_slice()
            } else {
                &[]
            };
            self.scene.set_selection_rects(selection_rects)
        };
        if changed {
            if let Some(renderer) = self.renderer.as_ref() {
                renderer.request_redraw();
            }
        }
    }

    fn record_navigation_request(&self, request: NavigationRequest) {
        eprintln!(
            "native link request: href={:?} node={:?} scene_generation={:?}; unresolved request recorded only",
            request.href, request.source_node, request.scene_generation
        );
    }
}

#[cfg(target_os = "macos")]
fn verify_repeated_reloads(
    scene: &mut Scene,
    font: &SystemFont,
    renderer: &mut WgpuRenderer,
    frame: FrameDescriptor,
) -> Result<ReloadMetrics, Box<dyn std::error::Error>> {
    const RELOAD_COUNT: usize = 16;
    let expected_scene = scene.resource_stats();
    let gpu_capacity_before = renderer
        .gpu_capacity_bytes()
        .saturating_sub(renderer.frame_metrics().frame_target_bytes);
    let mut expected_renderer_storage = None;
    let started = Instant::now();
    for _ in 0..RELOAD_COUNT {
        let output = render_html(
            include_str!("../../../tests/fixtures/author-css.html"),
            frame.logical_viewport,
            font as &dyn TextMeasurer,
        )
        .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
        scene.replace(&output.display_list);
        let current = scene.resource_stats();
        if current != expected_scene {
            return Err("same-size page reload changed retained scene counts/capacities".into());
        }
        let mut reload_frame = frame;
        reload_frame.scene_generation = scene.generation().get();
        reload_frame.clear_color = scene.canvas_background();
        let stats = renderer.render(scene, reload_frame)?;
        if stats.submission_count != 1 || stats.uploaded_bytes == 0 {
            return Err("same-size page reload did not submit a rebuilt frame".into());
        }
        let metrics = renderer.frame_metrics();
        if !metrics.scene_rebuilt
            || metrics.text_commands_processed == 0
            || metrics.glyph_rasterization_count != 0
            || metrics.glyph_atlas_upload_bytes != 0
        {
            return Err("warmed page reload did not reuse its glyph atlas".into());
        }
        let renderer_storage = (
            metrics.glyph_count,
            metrics.glyph_cache_capacity_entries,
            metrics.glyph_atlas_accounted_bytes,
            metrics.glyph_atlas_capacity_bytes,
            metrics.vertex_scratch_capacity_bytes,
            metrics.frame_target_bytes,
            metrics.vertex_buffer_used_bytes,
            metrics.vertex_buffer_capacity_bytes,
            metrics.blit_buffer_bytes,
            metrics.clip_context_count,
            metrics.clip_context_buffer_bytes,
            metrics.clip_context_scratch_capacity_bytes,
        );
        if expected_renderer_storage.is_some_and(|previous| previous != renderer_storage) {
            return Err("same-size page reload changed retained renderer capacities".into());
        }
        expected_renderer_storage = Some(renderer_storage);
        if renderer.gpu_capacity_bytes() != gpu_capacity_before {
            return Err("same-size page reload changed accounted GPU capacity".into());
        }
    }
    let reload_total_cpu_ns = elapsed_ns(started);
    let gpu_capacity_after_reloads = renderer.gpu_capacity_bytes();
    let warmed_metrics = renderer.frame_metrics();
    let glyph_atlas_upload_bytes = warmed_metrics.glyph_atlas_upload_bytes;
    let before_trim = warmed_metrics;
    let gpu_capacity_before_trim = renderer.gpu_capacity_bytes();
    renderer.trim_memory();
    let trim_metrics = renderer.frame_metrics();
    let trim_gpu_capacity_bytes = renderer.gpu_capacity_bytes();
    if trim_metrics.glyph_count != 0
        || trim_metrics.glyph_cache_capacity_entries != 0
        || trim_metrics.glyph_atlas_extent_width != 0
        || trim_metrics.glyph_atlas_extent_height != 0
        || trim_metrics.glyph_atlas_accounted_bytes != 0
        || trim_metrics.glyph_atlas_capacity_bytes != 0
        || trim_metrics.vertex_scratch_capacity_bytes != 0
        || trim_metrics.vertex_buffer_used_bytes != 0
        || trim_metrics.vertex_buffer_capacity_bytes != 0
        || trim_metrics.clip_context_buffer_bytes != 64
        || trim_metrics.clip_context_scratch_capacity_bytes != 0
        || trim_metrics.frame_target_bytes != 0
        || !trim_releases_reported_capacity(
            before_trim,
            trim_metrics,
            gpu_capacity_before_trim,
            trim_gpu_capacity_bytes,
        )
    {
        return Err(
            format!("trim did not release accounted cold resources: {trim_metrics:?}").into(),
        );
    }
    renderer.trim_memory();
    let trim_idempotent = renderer.frame_metrics() == trim_metrics
        && renderer.gpu_capacity_bytes() == trim_gpu_capacity_bytes;
    if !trim_idempotent {
        return Err("repeated renderer trim changed the released-resource state".into());
    }

    renderer.request_capture_next_frame();
    let restore_stats = renderer.render(scene, frame)?;
    let restore_metrics = renderer.frame_metrics();
    let expected_frame_target_bytes =
        u64::from(frame.physical_size.width) * u64::from(frame.physical_size.height) * 4;
    if restore_stats.submission_count != 1
        || restore_stats.uploaded_bytes == 0
        || !restore_metrics.scene_rebuilt
        || restore_metrics.glyph_rasterization_count == 0
        || restore_metrics.glyph_atlas_upload_bytes == 0
        || restore_metrics.frame_target_bytes != expected_frame_target_bytes
        || restore_metrics.glyph_atlas_capacity_bytes == 0
        || restore_metrics.vertex_scratch_capacity_bytes == 0
        || restore_metrics.vertex_buffer_used_bytes == 0
        || restore_metrics.vertex_buffer_capacity_bytes == 0
        || restore_metrics.clip_context_buffer_bytes <= 64
        || restore_metrics.clip_context_scratch_capacity_bytes == 0
    {
        return Err(format!(
            "render after trim did not restore cold resources: {restore_metrics:?}"
        )
        .into());
    }
    let capture = renderer
        .take_capture()
        .ok_or("render after trim did not produce its requested capture")?;
    write_capture(
        &format!("{CAPTURE_DIRECTORY}/author-css-500x520-after-trim.ppm"),
        &capture,
    )?;

    Ok(ReloadMetrics {
        count: RELOAD_COUNT,
        total_cpu_ns: reload_total_cpu_ns,
        scene: scene.resource_stats(),
        gpu_capacity_before,
        gpu_capacity_after: gpu_capacity_after_reloads,
        shaping_cache_hit_count: warmed_metrics.shaping_cache_hit_count,
        glyph_cache_capacity_entries: warmed_metrics.glyph_cache_capacity_entries,
        vertex_scratch_capacity_bytes: warmed_metrics.vertex_scratch_capacity_bytes,
        vertex_buffer_used_bytes: warmed_metrics.vertex_buffer_used_bytes,
        vertex_buffer_capacity_bytes: warmed_metrics.vertex_buffer_capacity_bytes,
        blit_buffer_bytes: warmed_metrics.blit_buffer_bytes,
        glyph_atlas_dirty_bytes: warmed_metrics.glyph_atlas_dirty_bytes,
        glyph_atlas_upload_bytes,
        frame_target_bytes: warmed_metrics.frame_target_bytes,
        draw_call_count: warmed_metrics.draw_call_count,
        trim_metrics,
        trim_gpu_capacity_bytes,
        trim_idempotent,
        restore_metrics,
        restore_upload_bytes: restore_stats.uploaded_bytes,
    })
}

#[cfg(target_os = "macos")]
fn verify_opacity_resize_rejection(
    scene: &Scene,
    renderer: &mut WgpuRenderer,
    frame: FrameDescriptor,
    metrics: SurfaceMetrics,
    before_capture: &FrameCapture,
) -> Result<OpacityResizeProbeMetrics, Box<dyn std::error::Error>> {
    let before = renderer.frame_metrics();
    let gpu_capacity_before = renderer.gpu_capacity_bytes();
    if before.opacity_target_depth == 0
        || before.opacity_target_required_bytes == 0
        || before.opacity_target_required_bytes != before.opacity_target_retained_bytes
        || before.opacity_target_retained_bytes > 64 * 1024 * 1024
    {
        return Err(
            format!("opacity targets were not retained before rejection: {before:?}").into(),
        );
    }

    renderer.resize(metrics)?;
    let pending = renderer.frame_metrics();
    if !renderer.surface_resize_pending() {
        return Err("resize probe did not record a pending surface resize".into());
    }
    let gpu_capacity_pending = renderer.gpu_capacity_bytes();
    let mut rejected_frame = frame;
    // This stays under the texture dimension limit but exceeds the fixture's two-level byte budget.
    rejected_frame.physical_size = PhysicalSize {
        width: 2900,
        height: 2900,
    };
    rejected_frame.scissor.width = rejected_frame.physical_size.width;
    rejected_frame.scissor.height = rejected_frame.physical_size.height;
    if !matches!(
        renderer.render(scene, rejected_frame),
        Err(WgpuRendererError::OpacityTargetBudgetExceeded)
    ) {
        return Err("over-budget opacity frame was not rejected during preflight".into());
    }
    let after_rejection = renderer.frame_metrics();
    let resize_pending_after_rejection = renderer.surface_resize_pending();
    if after_rejection != pending
        || !resize_pending_after_rejection
        || renderer.gpu_capacity_bytes() != gpu_capacity_pending
    {
        return Err(format!(
            "opacity preflight rejection changed renderer state: before={pending:?}, after={after_rejection:?}"
        )
        .into());
    }

    renderer.request_capture_next_frame();
    let recovery_stats = renderer.render(scene, frame)?;
    let recovery_metrics = renderer.frame_metrics();
    let recovery_capture = renderer
        .take_capture()
        .ok_or("valid opacity render after rejection did not capture a frame")?;
    if recovery_stats.submission_count != 1
        || renderer.surface_resize_pending()
        || recovery_metrics.opacity_target_depth != before.opacity_target_depth
        || recovery_metrics.opacity_target_required_bytes != before.opacity_target_required_bytes
        || recovery_metrics.opacity_target_retained_bytes != before.opacity_target_retained_bytes
        || recovery_metrics.opacity_target_retained_bytes > 64 * 1024 * 1024
        || recovery_capture.pixels != before_capture.pixels
    {
        return Err(format!(
            "opacity render did not recover identically after rejection: stats={recovery_stats:?}, metrics={recovery_metrics:?}"
        )
        .into());
    }

    let repeated_stats = renderer.render(scene, frame)?;
    let repeated_metrics = renderer.frame_metrics();
    let gpu_capacity_after_repeat = renderer.gpu_capacity_bytes();
    let expected_gpu_capacity_after_repeat =
        gpu_capacity_before.saturating_sub(before.frame_target_bytes);
    if repeated_stats.submission_count != 1
        || renderer.surface_resize_pending()
        || repeated_metrics.opacity_target_depth != before.opacity_target_depth
        || repeated_metrics.opacity_target_required_bytes != before.opacity_target_required_bytes
        || repeated_metrics.opacity_target_retained_bytes != before.opacity_target_retained_bytes
        || repeated_metrics.frame_target_bytes != 0
        || gpu_capacity_after_repeat != expected_gpu_capacity_after_repeat
    {
        return Err(format!(
            "repeated opacity render changed target accounting after rejection: stats={repeated_stats:?}, metrics={repeated_metrics:?}, gpu_capacity={gpu_capacity_after_repeat}, expected_gpu_capacity={expected_gpu_capacity_after_repeat}"
        )
        .into());
    }

    Ok(OpacityResizeProbeMetrics {
        budget_rejected: true,
        resize_pending_after_rejection,
        recovery_pixels_match: recovery_capture.pixels == before_capture.pixels,
        target_accounting_unchanged_after_rejection: true,
        target_bytes_before: before.opacity_target_retained_bytes,
        target_bytes_after: repeated_metrics.opacity_target_retained_bytes,
        recovery_submissions: recovery_stats.submission_count,
    })
}

#[cfg(target_os = "macos")]
fn trim_releases_reported_capacity(
    before: WgpuFrameMetrics,
    after: WgpuFrameMetrics,
    before_gpu_capacity: u64,
    after_gpu_capacity: u64,
) -> bool {
    let after_reported_capacity = before_gpu_capacity
        .saturating_sub(before.frame_target_bytes)
        .saturating_sub(before.image_texture_bytes)
        .saturating_sub(before.vertex_buffer_capacity_bytes)
        .saturating_sub(before.viewport_overlay_vertex_buffer_capacity_bytes)
        .saturating_sub(before.selection_vertex_buffer_capacity_bytes)
        .saturating_sub(before.viewport_feedback_vertex_buffer_capacity_bytes)
        .saturating_sub(
            before
                .clip_context_buffer_bytes
                .saturating_sub(GPU_CLIP_CONTEXT_BYTES),
        );
    let after_reported_capacity = after_reported_capacity.saturating_sub(
        before
            .block_scroll_offset_buffer_bytes
            .saturating_sub(GPU_BLOCK_SCROLL_OFFSET_BYTES),
    );
    let after_retained_capacity_floor = GPU_RETAINED_BASE_BYTES
        .saturating_add(after.clip_context_buffer_bytes)
        .saturating_add(after.blit_buffer_bytes);
    after.frame_target_bytes == 0
        && after.clip_context_buffer_bytes == GPU_CLIP_CONTEXT_BYTES
        && after.image_texture_count == 0
        && after.image_texture_bytes == 0
        && after.glyph_atlas_capacity_bytes == 0
        && after.vertex_buffer_capacity_bytes == 0
        && after.viewport_overlay_vertex_buffer_capacity_bytes == 0
        && after.selection_vertex_buffer_capacity_bytes == 0
        && after.viewport_feedback_vertex_buffer_capacity_bytes == 0
        && after_gpu_capacity >= after_retained_capacity_floor
        && after_gpu_capacity <= after_reported_capacity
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
fn elapsed_ns(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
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
        9 => Some(format!("{CAPTURE_DIRECTORY}/opacity-groups-121x80.ppm")),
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
                let tall_fixture_active = self.tall_fixture_active();
                if tall_fixture_active {
                    self.set_selection_binding_probe();
                }
                let (Some(renderer), Some(metrics)) = (self.renderer.as_mut(), self.metrics) else {
                    return;
                };
                let mut frame = FrameDescriptor::for_scene(metrics, &self.scene);
                frame.scroll_offset = self.scroll_offset;
                if self.zoom_capture_pending {
                    frame.page_zoom = 1.25;
                }
                if tall_fixture_active {
                    frame.document_origin = Point::new(0.0, 48.0);
                }
                match renderer.render(&self.scene, frame) {
                    Ok(stats) => {
                        if self.warm_redraw_pending {
                            self.warm_redraw_pending = false;
                            self.steady_upload_bytes = Some(stats.uploaded_bytes);
                            let metrics = renderer.frame_metrics();
                            self.steady_redraw_metrics = Some(metrics);
                            if stats.uploaded_bytes != 0
                                || metrics.scene_rebuilt
                                || metrics.text_commands_processed != 0
                                || metrics.glyph_rasterization_count != 0
                                || metrics.frame_target_bytes != 0
                                || metrics.draw_call_count != 1
                            {
                                self.error = Some(format!(
                                    "unchanged redraw did scene/text work or uploaded {} bytes: {metrics:?}",
                                    stats.uploaded_bytes,
                                ));
                            } else {
                                renderer.request_inner_size(Size::new(320.0, 480.0));
                            }
                        }
                        if self.scroll_redraw_pending {
                            self.scroll_redraw_pending = false;
                            self.scroll_upload_bytes = Some(stats.uploaded_bytes);
                            let metrics = renderer.frame_metrics();
                            self.scroll_metrics = Some(metrics);
                            if stats.uploaded_bytes != 16
                                || metrics.scene_rebuilt
                                || metrics.text_commands_processed != 0
                                || metrics.glyph_rasterization_count != 0
                                || metrics.frame_target_bytes != 0
                                || metrics.selection_draw_call_count != 1
                                || metrics.viewport_feedback_rebuilt
                                || metrics.viewport_feedback_rect_count != 1
                                || metrics.viewport_feedback_draw_call_count != 1
                                || metrics.draw_call_count != 4
                            {
                                self.error = Some(format!(
                                    "direct scroll frame did avoidable scene work or allocation: uploaded={}, metrics={metrics:?}",
                                    stats.uploaded_bytes,
                                ));
                                return;
                            }
                            self.scroll_offset = self.zoom_reference_scroll_offset;
                            self.zoom_capture_pending = true;
                            renderer.request_capture_next_frame();
                            renderer.request_redraw();
                            return;
                        }
                        if self.image_redraw_pending {
                            self.image_redraw_pending = false;
                            self.image_redraw_uploaded_bytes = Some(stats.uploaded_bytes);
                            let image_metrics = renderer.frame_metrics();
                            self.image_redraw_metrics = Some(image_metrics);
                            if stats.uploaded_bytes != 0
                                || image_metrics.scene_rebuilt
                                || image_metrics.image_texture_count != 2
                                || image_metrics.image_texture_bytes != 4096
                                || image_metrics.image_texture_upload_bytes != 0
                                || image_metrics.image_draw_call_count != 3
                                || image_metrics.frame_target_bytes != 0
                            {
                                self.error = Some(format!(
                                    "unchanged image redraw re-uploaded or rebuilt image resources: uploaded={}, metrics={image_metrics:?}",
                                    stats.uploaded_bytes,
                                ));
                                return;
                            }
                            renderer.trim_memory();
                            let trim_metrics = renderer.frame_metrics();
                            let trim_gpu_capacity = renderer.gpu_capacity_bytes();
                            self.image_trim_gpu_capacity = Some(trim_gpu_capacity);
                            renderer.trim_memory();
                            self.image_trim_idempotent = renderer.frame_metrics() == trim_metrics
                                && renderer.gpu_capacity_bytes() == trim_gpu_capacity;
                            if !trim_releases_reported_capacity(
                                image_metrics,
                                trim_metrics,
                                image_metrics.gpu_capacity_bytes,
                                trim_gpu_capacity,
                            ) || !self.image_trim_idempotent
                            {
                                self.error = Some(format!(
                                    "image texture trim did not release accounted GPU resources: metrics={trim_metrics:?}, gpu_capacity={trim_gpu_capacity}"
                                ));
                                return;
                            }
                            self.image_restore_pending = true;
                            renderer.request_capture_next_frame();
                            renderer.request_redraw();
                            return;
                        }
                        if self.image_restore_pending {
                            self.image_restore_pending = false;
                            self.image_restore_uploaded_bytes = Some(stats.uploaded_bytes);
                            let restore_metrics = renderer.frame_metrics();
                            self.image_restore_metrics = Some(restore_metrics);
                            let Some(capture) = renderer.take_capture() else {
                                self.error =
                                    Some("image render after trim produced no capture".to_owned());
                                return;
                            };
                            if stats.submission_count != 1
                                || !restore_metrics.scene_rebuilt
                                || restore_metrics.image_texture_count != 2
                                || restore_metrics.image_texture_bytes != 4096
                                || restore_metrics.image_texture_upload_bytes != 4096
                                || self.image_capture_pixels.as_deref()
                                    != Some(capture.pixels.as_slice())
                            {
                                self.error = Some(format!(
                                    "render after image texture trim did not restore identical pixels: uploaded={}, metrics={restore_metrics:?}",
                                    stats.uploaded_bytes,
                                ));
                                return;
                            }
                            let path = format!("{CAPTURE_DIRECTORY}/images-after-trim.ppm");
                            if let Err(error) = write_capture(&path, &capture) {
                                self.error = Some(error.to_string());
                                return;
                            }
                            if let Err(error) = write_capture_metadata(
                                &path,
                                &capture,
                                stats,
                                CaptureMeasurements {
                                    pipeline: self.pipeline_metrics,
                                    replace_scene_total_ns: self.replace_scene_total_ns,
                                    renderer: restore_metrics,
                                    scene: self.scene.resource_stats(),
                                    content_height: self.content_height,
                                },
                            ) {
                                self.error = Some(error.to_string());
                                return;
                            }
                            self.images_page = false;
                            self.css_page = true;
                            self.scroll_offset = Point::default();
                            renderer.request_inner_size(Size::new(500.0, 520.0));
                            return;
                        }
                        if let Some(capture) = renderer.take_capture() {
                            if self.capture_count == 7 {
                                self.image_capture_pixels = Some(capture.pixels.clone());
                            }
                            let zoom_capture = self.zoom_capture_pending;
                            let path = if zoom_capture {
                                format!("{CAPTURE_DIRECTORY}/tall-scrolled-zoom-320x480.ppm")
                            } else if self.capture_count == 9 && self.block_scroll_page {
                                let name = match self.block_scroll_probe_phase {
                                    0 => "block-scroll-before",
                                    1 => "block-scroll-after",
                                    _ => {
                                        self.error = Some(
                                            "unexpected extra block-scroll capture".to_owned(),
                                        );
                                        return;
                                    }
                                };
                                format!("{CAPTURE_DIRECTORY}/{name}.ppm")
                            } else {
                                let Some(path) = capture_path(self.capture_count) else {
                                    self.error = Some("unexpected extra captured frame".to_owned());
                                    return;
                                };
                                path
                            };
                            match write_capture(&path, &capture) {
                                Ok(()) => {
                                    if let Err(error) = write_capture_metadata(
                                        &path,
                                        &capture,
                                        stats,
                                        CaptureMeasurements {
                                            pipeline: self.pipeline_metrics,
                                            replace_scene_total_ns: self.replace_scene_total_ns,
                                            renderer: renderer.frame_metrics(),
                                            scene: self.scene.resource_stats(),
                                            content_height: self.content_height,
                                        },
                                    ) {
                                        self.error = Some(error.to_string());
                                        return;
                                    }
                                    if self.capture_count == 9 && self.opacity_page {
                                        match verify_opacity_resize_rejection(
                                            &self.scene,
                                            renderer,
                                            frame,
                                            metrics,
                                            &capture,
                                        ) {
                                            Ok(probe) => {
                                                self.opacity_resize_probe_metrics = Some(probe);
                                            }
                                            Err(error) => {
                                                self.error = Some(error.to_string());
                                                return;
                                            }
                                        }
                                    }
                                    println!(
                                        "capture={} logical={}x{} physical={}x{} scale={} scroll_y={} uploaded_bytes={} submissions={} scene_rebuilt={} text_commands={} glyphs={} glyph_rasters={} atlas_capacity={} gpu_capacity={}",
                                        path,
                                        frame.logical_viewport.width,
                                        frame.logical_viewport.height,
                                        frame.physical_size.width,
                                        frame.physical_size.height,
                                        frame.scale_factor,
                                        frame.scroll_offset.y,
                                        stats.uploaded_bytes,
                                        stats.submission_count,
                                        renderer.frame_metrics().scene_rebuilt,
                                        renderer.frame_metrics().text_commands_processed,
                                        renderer.frame_metrics().glyph_count,
                                        renderer.frame_metrics().glyph_rasterization_count,
                                        renderer.frame_metrics().glyph_atlas_capacity_bytes,
                                        renderer.frame_metrics().gpu_capacity_bytes,
                                    );
                                    if zoom_capture {
                                        self.zoom_capture_pending = false;
                                        self.list_page = true;
                                        self.scroll_offset = Point::default();
                                        renderer.request_inner_size(Size::new(400.0, 500.0));
                                        return;
                                    }
                                    if self.capture_count == 9 && self.block_scroll_page {
                                        match self.block_scroll_probe_phase {
                                            0 => {
                                                let generation = self.scene.generation();
                                                let Some(port_index) = self
                                                    .scene
                                                    .block_scroll_ports()
                                                    .first()
                                                    .map(|port| port.port_index)
                                                else {
                                                    self.error = Some(
                                                        "block-scroll fixture has no scrollport"
                                                            .to_owned(),
                                                    );
                                                    return;
                                                };
                                                if !self.scene.set_block_scroll_offset(
                                                    generation, port_index, 40.0,
                                                ) {
                                                    self.error = Some(
                                                        "block-scroll fixture rejected its probe offset"
                                                            .to_owned(),
                                                    );
                                                    return;
                                                }
                                                Self::update_block_scrollbar_overlays(
                                                    &mut self.scene,
                                                    self.block_scrollbar_style,
                                                );
                                                self.block_scroll_probe_phase = 1;
                                                renderer.request_capture_next_frame();
                                                renderer.request_redraw();
                                                return;
                                            }
                                            1 => {
                                                let metrics = renderer.frame_metrics();
                                                self.block_scroll_probe_metrics = Some(metrics);
                                                if stats.uploaded_bytes <= 16
                                                    || stats.uploaded_bytes > 4096
                                                    || metrics.block_scroll_offset_upload_bytes
                                                        != 16
                                                    || metrics.scene_rebuilt
                                                    || metrics.text_commands_processed != 0
                                                    || metrics.glyph_rasterization_count != 0
                                                {
                                                    self.error = Some(format!(
                                                        "block-scroll frame performed scene work or uploaded unexpected bytes: uploaded={}, metrics={metrics:?}",
                                                        stats.uploaded_bytes,
                                                    ));
                                                    return;
                                                }
                                                self.block_scroll_probe_phase = 2;
                                                self.block_scroll_page = false;
                                                self.css_page = false;
                                                self.tall_page = false;
                                                self.opacity_page = true;
                                                self.scroll_offset = Point::default();
                                                renderer.request_inner_size(Size::new(121.0, 80.0));
                                                return;
                                            }
                                            _ => {
                                                self.error = Some(
                                                    "block-scroll probe exceeded its frame bound"
                                                        .to_owned(),
                                                );
                                                return;
                                            }
                                        }
                                    }
                                    if self.capture_count == 4 {
                                        let metrics = renderer.frame_metrics();
                                        if stats.uploaded_bytes != 16
                                            || metrics.scene_rebuilt
                                            || metrics.text_commands_processed != 0
                                            || metrics.glyph_rasterization_count != 0
                                        {
                                            self.error = Some(format!(
                                                "scroll frame did scene/text work or uploaded unexpected bytes: uploaded={}, metrics={metrics:?}",
                                                stats.uploaded_bytes,
                                            ));
                                            return;
                                        }
                                        self.zoom_reference_scroll_offset = frame.scroll_offset;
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
                                                frame.logical_viewport.height - 48.0,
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
                                            let previous = self.scroll_offset;
                                            self.scroll_offset.y = bounded_scroll_y(
                                                previous.y,
                                                40.0,
                                                self.content_height,
                                                frame.logical_viewport.height - 48.0,
                                            );
                                            if self.scroll_offset == previous {
                                                self.error = Some(
                                                    "tall fixture stopped being scrollable"
                                                        .to_owned(),
                                                );
                                            } else {
                                                self.scroll_redraw_pending = true;
                                                renderer.request_redraw();
                                            }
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
                                            self.image_redraw_pending = true;
                                            renderer.request_redraw();
                                        }
                                        9 => {
                                            let Some(font) = self.font.as_ref() else {
                                                self.error = Some(
                                                    "system font missing for reload measurement"
                                                        .to_owned(),
                                                );
                                                return;
                                            };
                                            match verify_repeated_reloads(
                                                &mut self.scene,
                                                font,
                                                renderer,
                                                frame,
                                            ) {
                                                Ok(metrics) => self.reload_metrics = Some(metrics),
                                                Err(error) => self.error = Some(error.to_string()),
                                            }
                                            self.block_scroll_page = true;
                                            renderer.request_inner_size(Size::new(120.0, 80.0));
                                        }
                                        10 => {}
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
            PlatformEvent::CloseRequested { .. }
                if self.capture_count != 10 || self.block_scroll_probe_phase != 2 =>
            {
                self.error = Some("native window closed before all captures completed".to_owned());
            }
            PlatformEvent::CloseRequested { .. } => {}
            PlatformEvent::Scroll { delta, .. } => self.apply_scroll(delta),
            PlatformEvent::PageZoom { .. } | PlatformEvent::PageZoomDelta { .. } => {}
            PlatformEvent::PointerMoved { position, .. } => {
                if let Some(metrics) = self.metrics {
                    let viewport = self.content_viewport(metrics);
                    self.interaction
                        .pointer_moved(&self.scene, viewport, position);
                    if self.image_selection.has_pending_gesture() {
                        if self
                            .image_selection
                            .pointer_moved(&self.scene, position)
                            .changed
                        {
                            self.text_selection.cancel();
                            self.update_selection_overlay();
                        }
                    } else if self
                        .text_selection
                        .pointer_moved(&self.scene, viewport, position)
                        .changed
                    {
                        self.update_selection_overlay();
                    }
                }
            }
            PlatformEvent::PointerDown {
                button,
                position,
                shift,
                ..
            } => {
                if let Some(metrics) = self.metrics {
                    let viewport = self.content_viewport(metrics);
                    let focused_link_before = self.interaction.focused_link();
                    self.interaction
                        .pointer_down(&self.scene, viewport, button, position);
                    let focus_changed = focused_link_before != self.interaction.focused_link();
                    let image_outcome =
                        self.image_selection
                            .pointer_down(&self.scene, viewport, button, position);
                    let text_changed = if image_outcome.targeted_image {
                        self.text_selection.cancel()
                    } else {
                        self.text_selection
                            .pointer_down(&self.scene, viewport, button, position, shift)
                            .changed
                    };
                    if image_outcome.changed || text_changed || focus_changed {
                        self.update_selection_overlay();
                    }
                }
            }
            PlatformEvent::PointerUp {
                button, position, ..
            } => {
                if let Some(metrics) = self.metrics {
                    let viewport = self.content_viewport(metrics);
                    let image_gesture = self.image_selection.has_pending_gesture();
                    let focused_link_before = self.interaction.focused_link();
                    let outcome =
                        self.interaction
                            .pointer_up(&self.scene, viewport, button, position);
                    let focus_changed = focused_link_before != self.interaction.focused_link();
                    let link_activated = outcome.activated_link.is_some();
                    if let Some(request) = outcome.activated_link {
                        self.record_navigation_request(request);
                    }
                    if let Some(intent) = outcome.context_link {
                        eprintln!(
                            "native context-link intent: href={:?} node={:?}",
                            intent.href, intent.source_node
                        );
                    }
                    let changed = if image_gesture {
                        self.image_selection
                            .pointer_up(&self.scene, viewport, button, position, link_activated)
                            .changed
                    } else {
                        self.text_selection
                            .pointer_up(&self.scene, viewport, button, position, link_activated)
                            .changed
                    };
                    if changed || focus_changed {
                        self.update_selection_overlay();
                    }
                }
            }
            PlatformEvent::PointerLeft { .. } => {
                self.interaction.pointer_left();
                self.image_selection.pointer_left();
                self.text_selection.pointer_left();
            }
            PlatformEvent::FocusChanged { focused, .. } => {
                self.interaction.set_active(focused);
                self.image_selection.set_active(focused);
                self.text_selection.set_active(focused);
                self.update_selection_overlay();
            }
            PlatformEvent::KeyDown { key, shift, .. } => match key {
                KeyboardKey::Tab => {
                    if self.interaction.focus_next_link(&self.scene, shift) {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::Enter => {
                    if let Some(request) = self.interaction.activate_focused_link(&self.scene) {
                        self.record_navigation_request(request);
                    }
                }
                KeyboardKey::Space => {}
                KeyboardKey::Escape => {
                    if self.image_selection.cancel() | self.text_selection.cancel() {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::Copy => {
                    let selected_text = self
                        .text_selection
                        .copy_selection(&self.scene)
                        .or_else(|| self.image_selection.copy_alt_text(&self.scene));
                    if let Some(text) = selected_text {
                        if let Err(error) = MacApplication::copy_text_to_clipboard(&text) {
                            eprintln!("copy selection to clipboard failed: {error}");
                        }
                    } else if self.image_selection.selected_image(&self.scene).is_some() {
                        eprintln!(
                            "selected image has no alt text; bitmap clipboard copy is unavailable"
                        );
                    }
                }
                KeyboardKey::Paste => {}
                KeyboardKey::ArrowLeft => {
                    if self.text_selection.move_caret(
                        &self.scene,
                        TextNavigationKey::ArrowLeft,
                        shift,
                    ) {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::ArrowRight => {
                    if self.text_selection.move_caret(
                        &self.scene,
                        TextNavigationKey::ArrowRight,
                        shift,
                    ) {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::ArrowUp => {
                    if self.text_selection.move_caret(
                        &self.scene,
                        TextNavigationKey::ArrowUp,
                        shift,
                    ) {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::ArrowDown => {
                    if self.text_selection.move_caret(
                        &self.scene,
                        TextNavigationKey::ArrowDown,
                        shift,
                    ) {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::Home => {
                    if self
                        .text_selection
                        .move_caret(&self.scene, TextNavigationKey::Home, shift)
                    {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::End => {
                    if self
                        .text_selection
                        .move_caret(&self.scene, TextNavigationKey::End, shift)
                    {
                        self.update_selection_overlay();
                    }
                }
                KeyboardKey::PageUp | KeyboardKey::PageDown => {
                    if let Some(metrics) = self.metrics {
                        let direction = if key == KeyboardKey::PageUp {
                            -1.0
                        } else {
                            1.0
                        };
                        self.apply_scroll(Point::new(
                            0.0,
                            direction * metrics.logical_viewport().height,
                        ));
                    }
                }
                KeyboardKey::Backspace | KeyboardKey::Delete => {}
                KeyboardKey::Back
                | KeyboardKey::Forward
                | KeyboardKey::Reload
                | KeyboardKey::FocusAddress
                | KeyboardKey::SelectAll
                | KeyboardKey::ZoomIn
                | KeyboardKey::ZoomOut
                | KeyboardKey::ZoomReset => {}
                KeyboardKey::Other => {}
            },
            PlatformEvent::KeyUp { .. } => {}
            PlatformEvent::TextInput { .. }
            | PlatformEvent::PasteText { .. }
            | PlatformEvent::Paste { .. } => {}
        }
    }

    fn cursor_style(&self) -> CursorStyle {
        self.interaction.cursor_style()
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
            viewport.height
                - if self.tall_fixture_active() {
                    48.0
                } else {
                    0.0
                },
        );
        if next_y != self.scroll_offset.y {
            self.scroll_offset.y = next_y;
            self.interaction
                .refresh_hover(&self.scene, self.content_viewport(metrics));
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
        (self.capture_count == 10 && self.block_scroll_probe_phase == 2) || self.error.is_some()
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
    measurements: CaptureMeasurements,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new(capture_path).with_extension("json");
    let frame = capture.frame;
    let CaptureMeasurements {
        pipeline,
        replace_scene_total_ns,
        renderer,
        scene,
        content_height,
    } = measurements;
    let json = format!(
        "{{\n  \"logical_viewport\": [{logical_width}, {logical_height}],\n  \"physical_size\": [{physical_width}, {physical_height}],\n  \"scale_factor\": {scale_factor},\n  \"page_zoom\": {page_zoom},\n  \"scroll_offset\": [{scroll_x}, {scroll_y}],\n  \"content_height\": {content_height},\n  \"pixel_format\": \"{pixel_format:?}\",\n  \"bytes_per_row\": {bytes_per_row},\n  \"scene_generation\": {scene_generation},\n  \"uploaded_bytes\": {uploaded_bytes},\n  \"submission_count\": {submission_count},\n  \"pipeline_parse_ns\": {parse_ns},\n  \"pipeline_style_ns\": {style_ns},\n  \"pipeline_layout_ns\": {layout_ns},\n  \"pipeline_paint_ns\": {paint_ns},\n  \"pipeline_dom_nodes\": {dom_nodes},\n  \"pipeline_style_records\": {style_records},\n  \"pipeline_layout_boxes\": {layout_boxes},\n  \"pipeline_text_fragments\": {text_fragments},\n  \"pipeline_image_fragments\": {image_fragments},\n  \"pipeline_paint_commands\": {paint_commands},\n  \"pipeline_text_resource_count\": {pipeline_text_resource_count},\n  \"pipeline_text_source_bytes\": {pipeline_text_source_bytes},\n  \"pipeline_text_source_capacity_bytes\": {pipeline_text_source_capacity_bytes},\n  \"replace_scene_total_ns\": {replace_scene_total_ns},\n  \"scene_command_count\": {scene_command_count},\n  \"scene_command_capacity\": {scene_command_capacity},\n  \"scene_link_hit_region_count\": {link_count},\n  \"scene_link_hit_region_capacity\": {link_capacity},\n  \"scene_text_resource_count\": {scene_text_resource_count},\n  \"scene_text_source_bytes\": {scene_text_source_bytes},\n  \"scene_text_source_capacity_bytes\": {scene_text_source_capacity_bytes},\n  \"scene_viewport_feedback_rect_count\": {scene_viewport_feedback_rect_count},\n  \"renderer_scene_rebuilt\": {scene_rebuilt},\n  \"renderer_scene_rebuild_cpu_ns\": {scene_rebuild_ns},\n  \"renderer_text_processing_ns\": {text_processing_ns},\n  \"renderer_text_commands_processed\": {text_commands},\n  \"renderer_glyph_count\": {glyph_count},\n  \"renderer_glyph_rasterization_count\": {glyph_rasterizations},\n  \"renderer_glyph_atlas_extent\": [{atlas_width}, {atlas_height}],\n  \"renderer_glyph_atlas_accounted_bytes\": {atlas_bytes},\n  \"renderer_glyph_atlas_capacity_bytes\": {atlas_capacity},\n  \"renderer_glyph_atlas_dirty_bytes\": {atlas_dirty_bytes},\n  \"renderer_glyph_atlas_upload_region_count\": {atlas_upload_region_count},\n  \"renderer_glyph_atlas_upload_bytes\": {atlas_upload_bytes},\n  \"renderer_text_resource_count\": {renderer_text_resource_count},\n  \"renderer_text_source_bytes\": {renderer_text_source_bytes},\n  \"renderer_text_source_capacity_bytes\": {renderer_text_source_capacity_bytes},\n  \"renderer_frame_target_bytes\": {frame_target_bytes},\n  \"renderer_opacity_group_count\": {opacity_group_count},\n  \"renderer_opacity_target_depth\": {opacity_target_depth},\n  \"renderer_opacity_target_required_bytes\": {opacity_target_required_bytes},\n  \"renderer_opacity_target_retained_bytes\": {opacity_target_retained_bytes},\n  \"renderer_opacity_composite_draw_call_count\": {opacity_composite_draw_call_count},\n  \"renderer_opacity_composite_vertex_buffer_bytes\": {opacity_composite_vertex_buffer_bytes},\n  \"renderer_opacity_visibility_scratch_capacity_bytes\": {opacity_visibility_scratch_capacity_bytes},\n  \"renderer_vertex_buffer_used_bytes\": {vertex_buffer_used_bytes},\n  \"renderer_vertex_buffer_capacity_bytes\": {vertex_buffer_capacity_bytes},\n  \"renderer_selection_vertex_buffer_capacity_bytes\": {selection_vertex_buffer_capacity_bytes},\n  \"renderer_selection_draw_call_count\": {selection_draw_call_count},\n  \"renderer_viewport_feedback_rect_count\": {viewport_feedback_rect_count},\n  \"renderer_viewport_feedback_vertex_buffer_capacity_bytes\": {viewport_feedback_vertex_buffer_capacity_bytes},\n  \"renderer_viewport_feedback_draw_call_count\": {viewport_feedback_draw_call_count},\n  \"renderer_viewport_feedback_rebuilt\": {viewport_feedback_rebuilt},\n  \"renderer_gpu_capacity_bytes\": {gpu_capacity_bytes},\n  \"renderer_draw_call_count\": {draw_calls}\n}}\n",
        logical_width = frame.logical_viewport.width,
        logical_height = frame.logical_viewport.height,
        physical_width = frame.physical_size.width,
        physical_height = frame.physical_size.height,
        scale_factor = frame.scale_factor,
        page_zoom = frame.normalized_page_zoom(),
        scroll_x = frame.scroll_offset.x,
        scroll_y = frame.scroll_offset.y,
        content_height = content_height,
        pixel_format = capture.format,
        bytes_per_row = capture.bytes_per_row,
        scene_generation = frame.scene_generation,
        uploaded_bytes = stats.uploaded_bytes,
        submission_count = stats.submission_count,
        parse_ns = pipeline.parse_ns,
        style_ns = pipeline.style_ns,
        layout_ns = pipeline.layout_ns,
        paint_ns = pipeline.paint_ns,
        dom_nodes = pipeline.dom_nodes,
        style_records = pipeline.style_records,
        layout_boxes = pipeline.layout_boxes,
        text_fragments = pipeline.text_fragments,
        image_fragments = pipeline.image_fragments,
        paint_commands = pipeline.paint_commands,
        pipeline_text_resource_count = pipeline.text_resource_count,
        pipeline_text_source_bytes = pipeline.text_source_bytes,
        pipeline_text_source_capacity_bytes = pipeline.text_source_capacity_bytes,
        replace_scene_total_ns = replace_scene_total_ns,
        scene_command_count = scene.command_count,
        scene_command_capacity = scene.command_capacity,
        link_count = scene.link_hit_region_count,
        link_capacity = scene.link_hit_region_capacity,
        scene_text_resource_count = scene.text_resource_count,
        scene_viewport_feedback_rect_count = scene.viewport_feedback_rect_count,
        scene_text_source_bytes = scene.text_source_bytes,
        scene_text_source_capacity_bytes = scene.text_source_capacity_bytes,
        scene_rebuilt = renderer.scene_rebuilt,
        scene_rebuild_ns = renderer.scene_rebuild_cpu_ns,
        text_processing_ns = renderer.text_processing_ns,
        text_commands = renderer.text_commands_processed,
        glyph_count = renderer.glyph_count,
        glyph_rasterizations = renderer.glyph_rasterization_count,
        atlas_width = renderer.glyph_atlas_extent_width,
        atlas_height = renderer.glyph_atlas_extent_height,
        atlas_bytes = renderer.glyph_atlas_accounted_bytes,
        atlas_capacity = renderer.glyph_atlas_capacity_bytes,
        atlas_dirty_bytes = renderer.glyph_atlas_dirty_bytes,
        atlas_upload_region_count = renderer.glyph_atlas_upload_region_count,
        atlas_upload_bytes = renderer.glyph_atlas_upload_bytes,
        renderer_text_resource_count = renderer.text_resource_count,
        renderer_text_source_bytes = renderer.text_source_bytes,
        renderer_text_source_capacity_bytes = renderer.text_source_capacity_bytes,
        frame_target_bytes = renderer.frame_target_bytes,
        opacity_group_count = renderer.opacity_group_count,
        opacity_target_depth = renderer.opacity_target_depth,
        opacity_target_required_bytes = renderer.opacity_target_required_bytes,
        opacity_target_retained_bytes = renderer.opacity_target_retained_bytes,
        opacity_composite_draw_call_count = renderer.opacity_composite_draw_call_count,
        opacity_composite_vertex_buffer_bytes = renderer.opacity_composite_vertex_buffer_bytes,
        opacity_visibility_scratch_capacity_bytes =
            renderer.opacity_visibility_scratch_capacity_bytes,
        vertex_buffer_used_bytes = renderer.vertex_buffer_used_bytes,
        vertex_buffer_capacity_bytes = renderer.vertex_buffer_capacity_bytes,
        selection_vertex_buffer_capacity_bytes = renderer.selection_vertex_buffer_capacity_bytes,
        selection_draw_call_count = renderer.selection_draw_call_count,
        viewport_feedback_rect_count = renderer.viewport_feedback_rect_count,
        viewport_feedback_vertex_buffer_capacity_bytes =
            renderer.viewport_feedback_vertex_buffer_capacity_bytes,
        viewport_feedback_draw_call_count = renderer.viewport_feedback_draw_call_count,
        viewport_feedback_rebuilt = renderer.viewport_feedback_rebuilt,
        gpu_capacity_bytes = renderer.gpu_capacity_bytes,
        draw_calls = renderer.draw_call_count,
    );
    let clip_stats = format!(
        "  \"scene_clip_context_count\": {},\n  \"renderer_clip_context_count\": {},\n  \"renderer_clip_context_buffer_bytes\": {},\n  \"renderer_clip_context_scratch_capacity_bytes\": {},\n  \"renderer_clip_context_upload_bytes\": {},\n  \"renderer_block_scroll_offset_buffer_bytes\": {},\n  \"renderer_block_scroll_offset_scratch_capacity_bytes\": {},\n  \"renderer_block_scroll_port_command_scratch_capacity_bytes\": {},\n  \"renderer_block_scroll_offset_upload_bytes\": {},\n",
        scene.clip_context_count,
        renderer.clip_context_count,
        renderer.clip_context_buffer_bytes,
        renderer.clip_context_scratch_capacity_bytes,
        renderer.clip_context_upload_bytes,
        renderer.block_scroll_offset_buffer_bytes,
        renderer.block_scroll_offset_scratch_capacity_bytes,
        renderer.block_scroll_port_command_scratch_capacity_bytes,
        renderer.block_scroll_offset_upload_bytes,
    );
    let json = json.replace(
        "  \"scene_command_count\":",
        &format!("{clip_stats}  \"scene_command_count\":"),
    );
    let viewport_overlay_stats = format!(
        "  \"renderer_viewport_overlay_vertex_buffer_capacity_bytes\": {},\n",
        renderer.viewport_overlay_vertex_buffer_capacity_bytes,
    );
    let json = json.replace(
        "  \"renderer_gpu_capacity_bytes\":",
        &format!("{viewport_overlay_stats}  \"renderer_gpu_capacity_bytes\":"),
    );
    let image_stats = format!(
        "  \"pipeline_image_resource_count\": {},\n  \"pipeline_image_decoded_bytes\": {},\n  \"scene_image_resource_count\": {},\n  \"scene_image_decoded_bytes\": {},\n  \"renderer_image_texture_count\": {},\n  \"renderer_image_texture_bytes\": {},\n  \"renderer_image_texture_upload_bytes\": {},\n  \"renderer_image_draw_call_count\": {},\n",
        pipeline.image_resource_count,
        pipeline.image_decoded_bytes,
        scene.image_resource_count,
        scene.image_decoded_bytes,
        renderer.image_texture_count,
        renderer.image_texture_bytes,
        renderer.image_texture_upload_bytes,
        renderer.image_draw_call_count,
    );
    let json = json.replace(
        "  \"pipeline_image_fragments\":",
        &format!("{image_stats}  \"pipeline_image_fragments\":"),
    );
    let shaping_stats = format!(
        "  \"renderer_shaping_cache_hit_count\": {},\n  \"renderer_shaping_cache_miss_count\": {},\n  \"renderer_shaping_cache_run_count\": {},\n  \"renderer_shaping_cache_retained_bytes\": {},\n  \"renderer_fallback_font_face_count\": {},\n  \"renderer_fallback_font_retained_bytes\": {},\n  \"renderer_glyph_count\":",
        renderer.shaping_cache_hit_count,
        renderer.shaping_cache_miss_count,
        renderer.shaping_cache_run_count,
        renderer.shaping_cache_retained_bytes,
        renderer.fallback_font_face_count,
        renderer.fallback_font_retained_bytes,
    );
    let json = json.replace("  \"renderer_glyph_count\":", &shaping_stats);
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
        interaction: LinkInteractionController::default(),
        image_selection: ImageSelectionController::default(),
        text_selection: TextSelectionController::default(),
        renderer: None,
        font: None,
        metrics: None,
        content_height: 0.0,
        pipeline_metrics: PipelineMetrics::default(),
        replace_scene_total_ns: 0,
        scroll_offset: Point::default(),
        zoom_reference_scroll_offset: Point::default(),
        tall_page: false,
        list_page: false,
        links_page: false,
        images_page: false,
        css_page: false,
        block_scroll_page: false,
        opacity_page: false,
        block_scroll_probe_phase: 0,
        block_scroll_probe_metrics: None,
        opacity_resize_probe_metrics: None,
        block_scrollbar_style: None,
        capture_count: 0,
        warm_redraw_pending: false,
        image_redraw_pending: false,
        image_restore_pending: false,
        scroll_redraw_pending: false,
        zoom_capture_pending: false,
        steady_upload_bytes: None,
        scroll_upload_bytes: None,
        steady_redraw_metrics: None,
        image_redraw_uploaded_bytes: None,
        image_redraw_metrics: None,
        image_capture_pixels: None,
        image_trim_gpu_capacity: None,
        image_trim_idempotent: false,
        image_restore_uploaded_bytes: None,
        image_restore_metrics: None,
        scroll_metrics: None,
        reload_metrics: None,
        error: None,
    };
    let run_result = MacApplication.run_native(&mut application);
    let error = application
        .error
        .clone()
        .or_else(|| run_result.as_ref().err().map(ToString::to_string))
        .or_else(|| {
            (application.capture_count != 10 || application.block_scroll_probe_phase != 2)
                .then(|| "native render exited before completing all captures".to_owned())
        })
        .or_else(|| {
            (application.steady_upload_bytes != Some(0))
                .then(|| "unchanged redraw did not report zero GPU upload bytes".to_owned())
        })
        .or_else(|| {
            (application.scroll_upload_bytes != Some(16))
                .then(|| "scroll frame did not upload only the view transform".to_owned())
        })
        .or_else(|| {
            application
                .steady_redraw_metrics
                .is_none_or(|metrics| {
                    metrics.scene_rebuilt
                        || metrics.text_commands_processed != 0
                        || metrics.glyph_rasterization_count != 0
                })
                .then(|| "unchanged redraw performed scene/text work".to_owned())
        })
        .or_else(|| {
            application
                .scroll_metrics
                .is_none_or(|metrics| {
                    metrics.scene_rebuilt
                        || metrics.text_commands_processed != 0
                        || metrics.glyph_rasterization_count != 0
                })
                .then(|| "scroll frame performed scene/text work".to_owned())
        })
        .or_else(|| {
            (application.image_redraw_uploaded_bytes != Some(0))
                .then(|| "unchanged image redraw uploaded GPU data".to_owned())
        })
        .or_else(|| {
            application
                .image_redraw_metrics
                .is_none_or(|metrics| {
                    metrics.scene_rebuilt
                        || metrics.image_texture_count != 2
                        || metrics.image_texture_bytes != 4096
                        || metrics.image_texture_upload_bytes != 0
                        || metrics.image_draw_call_count != 3
                })
                .then(|| "unchanged image redraw did not reuse retained textures".to_owned())
        })
        .or_else(|| {
            (!application.image_trim_idempotent || application.image_trim_gpu_capacity.is_none())
                .then(|| "image trim did not release retained textures idempotently".to_owned())
        })
        .or_else(|| {
            application
                .image_restore_uploaded_bytes
                .is_none_or(|bytes| bytes == 0)
                .then(|| "image render after trim did not rebuild resources".to_owned())
        })
        .or_else(|| {
            application
                .image_restore_metrics
                .is_none_or(|metrics| {
                    !metrics.scene_rebuilt
                        || metrics.image_texture_count != 2
                        || metrics.image_texture_bytes != 4096
                        || metrics.image_texture_upload_bytes != 4096
                })
                .then(|| "image render after trim did not restore retained textures".to_owned())
        })
        .or_else(|| {
            application
                .block_scroll_probe_metrics
                .is_none_or(|metrics| {
                    metrics.block_scroll_offset_upload_bytes != 16
                        || metrics.scene_rebuilt
                        || metrics.text_commands_processed != 0
                        || metrics.glyph_rasterization_count != 0
                })
                .then(|| "block-scroll probe did scene/text work".to_owned())
        })
        .or_else(|| {
            application
                .reload_metrics
                .is_none()
                .then(|| "repeated page reload measurement did not complete".to_owned())
        })
        .or_else(|| {
            application
                .opacity_resize_probe_metrics
                .is_none_or(|metrics| {
                    !metrics.budget_rejected
                        || !metrics.resize_pending_after_rejection
                        || !metrics.recovery_pixels_match
                        || !metrics.target_accounting_unchanged_after_rejection
                        || metrics.target_bytes_before == 0
                        || metrics.target_bytes_before > 64 * 1024 * 1024
                        || metrics.target_bytes_before != metrics.target_bytes_after
                        || metrics.recovery_submissions != 1
                })
                .then(|| "opacity rejection/resize recovery probe did not complete".to_owned())
        });
    let error_value = error
        .as_deref()
        .map(json_string)
        .unwrap_or_else(|| "null".to_owned());
    let steady_upload = application
        .steady_upload_bytes
        .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string());
    let steady_metrics = application.steady_redraw_metrics.unwrap_or_default();
    let image_metrics = application.image_redraw_metrics.unwrap_or_default();
    let scroll_metrics = application.scroll_metrics.unwrap_or_default();
    let reload_metrics = application.reload_metrics.unwrap_or_default();
    let status = format!(
        "{{\n  \"successful\": {},\n  \"capture_count\": {},\n  \"steady_redraw_uploaded_bytes\": {},\n  \"steady_redraw_scene_rebuilt\": {},\n  \"steady_redraw_text_commands_processed\": {},\n  \"steady_redraw_glyph_rasterization_count\": {},\n  \"steady_redraw_frame_target_bytes\": {},\n  \"steady_redraw_draw_call_count\": {},\n  \"scroll_uploaded_bytes\": {},\n  \"scroll_scene_rebuilt\": {},\n  \"scroll_text_commands_processed\": {},\n  \"scroll_glyph_rasterization_count\": {},\n  \"scroll_frame_target_bytes\": {},\n  \"scroll_draw_call_count\": {},\n  \"reload_count\": {},\n  \"reload_total_cpu_ns\": {},\n  \"reload_scene_command_count\": {},\n  \"reload_scene_command_capacity\": {},\n  \"reload_scene_text_resource_count\": {},\n  \"reload_scene_text_source_bytes\": {},\n  \"reload_scene_text_source_capacity_bytes\": {},\n  \"reload_gpu_capacity_before\": {},\n  \"reload_gpu_capacity_after\": {},\n  \"reload_glyph_cache_capacity_entries\": {},\n  \"reload_vertex_scratch_capacity_bytes\": {},\n  \"reload_vertex_buffer_used_bytes\": {},\n  \"reload_vertex_buffer_capacity_bytes\": {},\n  \"reload_blit_buffer_bytes\": {},\n  \"reload_glyph_atlas_dirty_bytes\": {},\n  \"reload_glyph_atlas_upload_bytes\": {},\n  \"reload_frame_target_bytes\": {},\n  \"reload_draw_call_count\": {},\n  \"trim_glyph_atlas_capacity_bytes\": {},\n  \"trim_glyph_atlas_dirty_bytes\": {},\n  \"trim_glyph_cache_capacity_entries\": {},\n  \"trim_vertex_scratch_capacity_bytes\": {},\n  \"trim_vertex_buffer_used_bytes\": {},\n  \"trim_vertex_buffer_capacity_bytes\": {},\n  \"trim_frame_target_bytes\": {},\n  \"trim_gpu_capacity_bytes\": {},\n  \"trim_idempotent\": {},\n  \"restore_uploaded_bytes\": {},\n  \"restore_scene_rebuilt\": {},\n  \"restore_glyph_rasterization_count\": {},\n  \"restore_glyph_atlas_dirty_bytes\": {},\n  \"restore_glyph_atlas_upload_bytes\": {},\n  \"restore_glyph_atlas_capacity_bytes\": {},\n  \"restore_vertex_scratch_capacity_bytes\": {},\n  \"restore_vertex_buffer_used_bytes\": {},\n  \"restore_vertex_buffer_capacity_bytes\": {},\n  \"restore_frame_target_bytes\": {},\n  \"error\": {}\n}}\n",
        error.is_none(),
        application.capture_count,
        steady_upload,
        steady_metrics.scene_rebuilt,
        steady_metrics.text_commands_processed,
        steady_metrics.glyph_rasterization_count,
        steady_metrics.frame_target_bytes,
        steady_metrics.draw_call_count,
        application
            .scroll_upload_bytes
            .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string()),
        scroll_metrics.scene_rebuilt,
        scroll_metrics.text_commands_processed,
        scroll_metrics.glyph_rasterization_count,
        scroll_metrics.frame_target_bytes,
        scroll_metrics.draw_call_count,
        reload_metrics.count,
        reload_metrics.total_cpu_ns,
        reload_metrics.scene.command_count,
        reload_metrics.scene.command_capacity,
        reload_metrics.scene.text_resource_count,
        reload_metrics.scene.text_source_bytes,
        reload_metrics.scene.text_source_capacity_bytes,
        reload_metrics.gpu_capacity_before,
        reload_metrics.gpu_capacity_after,
        reload_metrics.glyph_cache_capacity_entries,
        reload_metrics.vertex_scratch_capacity_bytes,
        reload_metrics.vertex_buffer_used_bytes,
        reload_metrics.vertex_buffer_capacity_bytes,
        reload_metrics.blit_buffer_bytes,
        reload_metrics.glyph_atlas_dirty_bytes,
        reload_metrics.glyph_atlas_upload_bytes,
        reload_metrics.frame_target_bytes,
        reload_metrics.draw_call_count,
        reload_metrics.trim_metrics.glyph_atlas_capacity_bytes,
        reload_metrics.trim_metrics.glyph_atlas_dirty_bytes,
        reload_metrics.trim_metrics.glyph_cache_capacity_entries,
        reload_metrics.trim_metrics.vertex_scratch_capacity_bytes,
        reload_metrics.trim_metrics.vertex_buffer_used_bytes,
        reload_metrics.trim_metrics.vertex_buffer_capacity_bytes,
        reload_metrics.trim_metrics.frame_target_bytes,
        reload_metrics.trim_gpu_capacity_bytes,
        reload_metrics.trim_idempotent,
        reload_metrics.restore_upload_bytes,
        reload_metrics.restore_metrics.scene_rebuilt,
        reload_metrics.restore_metrics.glyph_rasterization_count,
        reload_metrics.restore_metrics.glyph_atlas_dirty_bytes,
        reload_metrics.restore_metrics.glyph_atlas_upload_bytes,
        reload_metrics.restore_metrics.glyph_atlas_capacity_bytes,
        reload_metrics.restore_metrics.vertex_scratch_capacity_bytes,
        reload_metrics.restore_metrics.vertex_buffer_used_bytes,
        reload_metrics.restore_metrics.vertex_buffer_capacity_bytes,
        reload_metrics.restore_metrics.frame_target_bytes,
        error_value,
    );
    let image_redraw_upload = application
        .image_redraw_uploaded_bytes
        .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string());
    let image_trim_gpu_capacity = application
        .image_trim_gpu_capacity
        .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string());
    let image_restore_uploaded_bytes = application
        .image_restore_uploaded_bytes
        .map_or_else(|| "null".to_owned(), |bytes| bytes.to_string());
    let image_restore_metrics = application.image_restore_metrics.unwrap_or_default();
    let status = status.replace(
        "  \"reload_count\":",
        &format!(
            "  \"image_redraw_uploaded_bytes\": {image_redraw_upload},\n  \"image_redraw_scene_rebuilt\": {},\n  \"image_redraw_texture_count\": {},\n  \"image_redraw_texture_bytes\": {},\n  \"image_redraw_texture_upload_bytes\": {},\n  \"image_redraw_image_draw_call_count\": {},\n  \"image_redraw_draw_call_count\": {},\n  \"image_trim_gpu_capacity\": {image_trim_gpu_capacity},\n  \"image_trim_idempotent\": {},\n  \"image_restore_uploaded_bytes\": {image_restore_uploaded_bytes},\n  \"image_restore_scene_rebuilt\": {},\n  \"image_restore_texture_count\": {},\n  \"image_restore_texture_bytes\": {},\n  \"image_restore_texture_upload_bytes\": {},\n  \"reload_count\":",
            image_metrics.scene_rebuilt,
            image_metrics.image_texture_count,
            image_metrics.image_texture_bytes,
            image_metrics.image_texture_upload_bytes,
            image_metrics.image_draw_call_count,
            image_metrics.draw_call_count,
            application.image_trim_idempotent,
            image_restore_metrics.scene_rebuilt,
            image_restore_metrics.image_texture_count,
            image_restore_metrics.image_texture_bytes,
            image_restore_metrics.image_texture_upload_bytes,
        ),
    );
    let status = status.replace(
        "  \"reload_glyph_cache_capacity_entries\":",
        &format!(
            "  \"reload_shaping_cache_hit_count\": {},\n  \"reload_glyph_cache_capacity_entries\":",
            reload_metrics.shaping_cache_hit_count
        ),
    );
    let block_scroll_metrics = application.block_scroll_probe_metrics.unwrap_or_default();
    let status = status.replace(
        "  \"reload_count\":",
        &format!(
            "  \"block_scroll_probe_offset_upload_bytes\": {},\n  \"block_scroll_probe_scene_rebuilt\": {},\n  \"block_scroll_probe_text_commands_processed\": {},\n  \"reload_count\":",
            block_scroll_metrics.block_scroll_offset_upload_bytes,
            block_scroll_metrics.scene_rebuilt,
            block_scroll_metrics.text_commands_processed,
        ),
    );
    let opacity_metrics = application.opacity_resize_probe_metrics.unwrap_or_default();
    let status = status.replace(
        "  \"error\": ",
        &format!(
            "  \"opacity_resize_probe_budget_rejected\": {},\n  \"opacity_resize_pending_after_rejection\": {},\n  \"opacity_resize_recovery_pixels_match\": {},\n  \"opacity_target_accounting_unchanged_after_rejection\": {},\n  \"opacity_target_bytes_before_rejection\": {},\n  \"opacity_target_bytes_after_recovery\": {},\n  \"opacity_recovery_submissions\": {},\n  \"error\": ",
            opacity_metrics.budget_rejected,
            opacity_metrics.resize_pending_after_rejection,
            opacity_metrics.recovery_pixels_match,
            opacity_metrics.target_accounting_unchanged_after_rejection,
            opacity_metrics.target_bytes_before,
            opacity_metrics.target_bytes_after,
            opacity_metrics.recovery_submissions,
        ),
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
    use super::{
        GPU_BLOCK_SCROLL_OFFSET_BYTES, GPU_CLIP_CONTEXT_BYTES, GPU_RETAINED_BASE_BYTES,
        WgpuFrameMetrics, bounded_scroll_y, trim_releases_reported_capacity,
    };

    #[test]
    fn trim_capacity_lower_bound_includes_reported_gpu_buffers() {
        let before = WgpuFrameMetrics {
            frame_target_bytes: 1_000,
            image_texture_count: 1,
            image_texture_bytes: 100,
            vertex_buffer_capacity_bytes: 200,
            viewport_overlay_vertex_buffer_capacity_bytes: 300,
            selection_vertex_buffer_capacity_bytes: 400,
            viewport_feedback_vertex_buffer_capacity_bytes: 500,
            clip_context_buffer_bytes: GPU_CLIP_CONTEXT_BYTES + 600,
            block_scroll_offset_buffer_bytes: GPU_BLOCK_SCROLL_OFFSET_BYTES + 800,
            ..WgpuFrameMetrics::default()
        };
        let after = WgpuFrameMetrics {
            clip_context_buffer_bytes: GPU_CLIP_CONTEXT_BYTES,
            block_scroll_offset_buffer_bytes: GPU_BLOCK_SCROLL_OFFSET_BYTES,
            blit_buffer_bytes: 96,
            ..WgpuFrameMetrics::default()
        };

        assert!(trim_releases_reported_capacity(
            before,
            after,
            GPU_RETAINED_BASE_BYTES + 4_060,
            GPU_RETAINED_BASE_BYTES + GPU_CLIP_CONTEXT_BYTES + after.blit_buffer_bytes,
        ));
        assert!(!trim_releases_reported_capacity(
            before,
            after,
            GPU_RETAINED_BASE_BYTES + 3_260,
            GPU_RETAINED_BASE_BYTES + GPU_CLIP_CONTEXT_BYTES + after.blit_buffer_bytes + 1,
        ));
        assert!(!trim_releases_reported_capacity(
            before,
            after,
            GPU_RETAINED_BASE_BYTES + 3_260,
            0,
        ));
        assert!(!trim_releases_reported_capacity(
            before,
            WgpuFrameMetrics {
                frame_target_bytes: 1,
                ..after
            },
            GPU_RETAINED_BASE_BYTES + 3_260,
            GPU_RETAINED_BASE_BYTES + GPU_CLIP_CONTEXT_BYTES + after.blit_buffer_bytes,
        ));
        assert!(!trim_releases_reported_capacity(
            before,
            WgpuFrameMetrics {
                clip_context_buffer_bytes: 0,
                ..after
            },
            GPU_RETAINED_BASE_BYTES + 3_100,
            GPU_RETAINED_BASE_BYTES + GPU_CLIP_CONTEXT_BYTES + after.blit_buffer_bytes,
        ));
    }

    #[test]
    fn scroll_offset_is_clamped_to_document_bounds() {
        assert_eq!(bounded_scroll_y(0.0, 120.0, 900.0, 480.0), 120.0);
        assert_eq!(bounded_scroll_y(350.0, 100.0, 900.0, 480.0), 420.0);
        assert_eq!(bounded_scroll_y(10.0, -30.0, 900.0, 480.0), 0.0);
        assert_eq!(bounded_scroll_y(5.0, f32::NAN, 900.0, 480.0), 5.0);
    }
}
