use std::collections::{HashMap, HashSet};
use std::sync::{Arc, mpsc};
use std::time::Instant;

use ab_glyph::GlyphId;
use acro_geometry::{AxisClip, Point, Rect, RoundedRect, Size};
use acro_gpu::{
    CaptureError, FrameCapture, FrameDescriptor, FrameStats, GpuRenderer, PixelFormat, ScissorRect,
};
use acro_image::{DecodedImage, ImageResourceId};
use acro_layout::{MAX_CLIP_CONTEXT_DEPTH, MAX_CLIP_CONTEXTS};
use acro_paint::{DisplayCommand, PaintOpacityGroup, ViewportOverlayError, viewport_overlay_start};
use acro_platform::{PhysicalSize, SurfaceMetrics};
use acro_scene::Scene;
use acro_style::Color;
use acro_text::{ShapedText, TextDirection, is_zero_width_formatting_text};
use bytemuck::{Pod, Zeroable};
use unicode_segmentation::UnicodeSegmentation;
use wgpu::util::DeviceExt;
use winit::dpi::LogicalSize;
use winit::window::Window;

use crate::atlas::{ATLAS_SIZE, AtlasFull, GlyphAtlas};
use crate::font::{FontError, SystemFont};

const FRAME_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const MAX_RENDER_VERTICES: usize = 1_000_000;
const MAX_ROUNDED_SEGMENTS_PER_CORNER: usize = 32;
const MAX_ROUNDED_OUTLINE_POINTS: usize = 4 * MAX_ROUNDED_SEGMENTS_PER_CORNER + 4;
const MAX_IMAGE_TEXTURE_BYTES: u64 = 32 * 1024 * 1024;
const GPU_CLIP_CONTEXT_BYTES: u64 = 64;
const MAX_CLIP_CONTEXT_BUFFER_BYTES: u64 = 8 * 1024 * 1024;
const GPU_BLOCK_SCROLL_OFFSET_BYTES: u64 = 16;
const MAX_BLOCK_SCROLL_OFFSET_BUFFER_BYTES: u64 = 8 * 1024 * 1024;
const NO_BLOCK_SCROLL_PORT: u32 = u32::MAX;
const MAX_OPACITY_GROUPS: usize = 256;
const MAX_OPACITY_GROUP_DEPTH: usize = 4;
const MAX_OPACITY_TARGET_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WgpuFrameMetrics {
    pub scene_rebuilt: bool,
    pub viewport_overlay_rebuilt: bool,
    pub selection_overlay_rebuilt: bool,
    pub viewport_feedback_rebuilt: bool,
    pub scene_rebuild_cpu_ns: u64,
    pub text_processing_ns: u64,
    pub text_commands_processed: usize,
    pub viewport_overlay_text_processing_ns: u64,
    pub viewport_overlay_text_commands_processed: usize,
    pub shaping_cache_hit_count: usize,
    pub shaping_cache_miss_count: usize,
    pub shaping_cache_run_count: usize,
    pub shaping_cache_retained_bytes: usize,
    pub fallback_font_face_count: usize,
    pub fallback_font_retained_bytes: usize,
    pub glyph_count: usize,
    pub glyph_cache_capacity_entries: usize,
    pub glyph_rasterization_count: usize,
    pub glyph_atlas_extent_width: u32,
    pub glyph_atlas_extent_height: u32,
    pub glyph_atlas_accounted_bytes: usize,
    pub glyph_atlas_capacity_bytes: usize,
    pub glyph_atlas_dirty_bytes: usize,
    pub glyph_atlas_upload_region_count: usize,
    pub glyph_atlas_upload_bytes: u64,
    pub scene_command_count: usize,
    pub selection_rect_count: usize,
    pub image_texture_count: usize,
    pub image_texture_bytes: u64,
    pub image_texture_upload_bytes: u64,
    pub image_draw_call_count: u32,
    pub text_resource_count: usize,
    pub text_source_bytes: usize,
    pub text_source_capacity_bytes: usize,
    pub frame_target_bytes: u64,
    pub opacity_group_count: usize,
    pub opacity_target_depth: usize,
    pub opacity_target_required_bytes: u64,
    pub opacity_target_retained_bytes: u64,
    pub opacity_composite_draw_call_count: u32,
    pub opacity_composite_vertex_buffer_bytes: u64,
    pub opacity_visibility_scratch_capacity_bytes: u64,
    pub vertex_buffer_used_bytes: u64,
    pub vertex_buffer_capacity_bytes: u64,
    pub vertex_scratch_capacity_bytes: u64,
    pub viewport_overlay_vertex_buffer_used_bytes: u64,
    pub viewport_overlay_vertex_buffer_capacity_bytes: u64,
    pub viewport_overlay_vertex_scratch_capacity_bytes: u64,
    pub selection_vertex_scratch_capacity_bytes: u64,
    pub selection_vertex_buffer_capacity_bytes: u64,
    pub viewport_feedback_rect_count: usize,
    pub viewport_feedback_vertex_buffer_capacity_bytes: u64,
    pub viewport_feedback_vertex_scratch_capacity_bytes: u64,
    pub clip_context_count: usize,
    pub clip_context_buffer_bytes: u64,
    pub clip_context_scratch_capacity_bytes: u64,
    pub clip_context_upload_bytes: u64,
    pub block_scroll_offset_buffer_bytes: u64,
    pub block_scroll_offset_scratch_capacity_bytes: u64,
    pub block_scroll_port_command_scratch_capacity_bytes: u64,
    pub block_scroll_offset_upload_bytes: u64,
    pub blit_buffer_bytes: u64,
    pub gpu_capacity_bytes: u64,
    pub draw_call_count: u32,
    pub selection_draw_call_count: u32,
    pub viewport_overlay_draw_call_count: u32,
    pub viewport_feedback_draw_call_count: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct TextProcessingMetrics {
    duration_ns: u64,
    command_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    texture_kind: f32,
    scroll_port_index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatchTexture {
    GlyphAtlas,
    Image(ImageResourceId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DrawBatch {
    texture: BatchTexture,
    start_vertex: u32,
    vertex_count: u32,
    clip_rect: Option<AxisClip>,
    clip_instance: u32,
    viewport_overlay: bool,
    viewport_fixed: bool,
    selection_overlay: bool,
    command_index: usize,
    opacity_group_index: Option<usize>,
    opacity_boundary_revision: usize,
    opacity_outline: bool,
}

#[derive(Clone, Copy)]
struct DrawBatchContext {
    command_index: usize,
    viewport_fixed: bool,
    opacity_group_index: Option<usize>,
    opacity_boundary_revision: usize,
    opacity_outline: bool,
}

#[derive(Clone, Copy)]
struct OpacityOverlayDrawState {
    root_initialized: bool,
    selection_drawn: bool,
    viewport_overlay_drawn: bool,
    viewport_feedback_drawn: bool,
}

struct ImageTexture {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    bytes: u64,
}

#[derive(Default)]
struct ImageTexturePlan {
    active: HashSet<ImageResourceId>,
    missing: HashSet<ImageResourceId>,
}

struct OpacityCommandVisibility<'a> {
    groups: &'a [PaintOpacityGroup],
    next_group: usize,
    active_groups: [usize; MAX_OPACITY_GROUP_DEPTH],
    active_group_count: usize,
    zero_opacity_group_count: usize,
    boundary_revision: usize,
}

impl<'a> OpacityCommandVisibility<'a> {
    fn new(groups: &'a [PaintOpacityGroup]) -> Self {
        Self {
            groups,
            next_group: 0,
            active_groups: [0; MAX_OPACITY_GROUP_DEPTH],
            active_group_count: 0,
            zero_opacity_group_count: 0,
            boundary_revision: 0,
        }
    }

    fn command_is_visible(&mut self, command_index: usize) -> bool {
        while self.active_group_count > 0 {
            let group_index = self.active_groups[self.active_group_count - 1];
            let group = &self.groups[group_index];
            if group.command_end > command_index {
                break;
            }
            self.active_group_count -= 1;
            self.boundary_revision += 1;
            if group.opacity == 0.0 {
                self.zero_opacity_group_count -= 1;
            }
        }

        while self
            .groups
            .get(self.next_group)
            .is_some_and(|group| group.command_start <= command_index)
        {
            let group_index = self.next_group;
            self.next_group += 1;
            let group = &self.groups[group_index];
            if group.command_end <= command_index {
                continue;
            }
            if self.active_group_count == MAX_OPACITY_GROUP_DEPTH {
                return false;
            }
            self.active_groups[self.active_group_count] = group_index;
            self.active_group_count += 1;
            self.boundary_revision += 1;
            if group.opacity == 0.0 {
                self.zero_opacity_group_count += 1;
            }
        }

        self.zero_opacity_group_count == 0
    }

    fn current_group_index(&self) -> Option<usize> {
        self.active_group_count
            .checked_sub(1)
            .map(|index| self.active_groups[index])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OpacityTargetPlan {
    group_count: usize,
    target_depth: usize,
    target_bytes: u64,
    group_target_depths: [usize; MAX_OPACITY_GROUPS],
}

impl Default for OpacityTargetPlan {
    fn default() -> Self {
        Self {
            group_count: 0,
            target_depth: 0,
            target_bytes: 0,
            group_target_depths: [0; MAX_OPACITY_GROUPS],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpacityRenderOp {
    BeginGroup(usize),
    DrawBatch(usize),
    EndGroup(usize),
}

const MAX_RENDER_VERTEX_BYTES: u64 = (MAX_RENDER_VERTICES * std::mem::size_of::<Vertex>()) as u64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlitVertex {
    position: [f32; 2],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OpacityCompositeVertex {
    position: [f32; 2],
    uv: [f32; 2],
    opacity: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct SceneTransform {
    offset: [f32; 2],
    scale: [f32; 2],
}

impl SceneTransform {
    const fn identity() -> Self {
        Self {
            offset: [0.0; 2],
            scale: [1.0; 2],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct GpuRoundedClip {
    bounds: [f32; 4],
    radius_x: [f32; 4],
    radius_y: [f32; 4],
    parent_instance: u32,
    depth: u32,
    padding: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct GpuBlockScrollOffset {
    values: [f32; 4],
}

const SCENE_ATTRIBUTES: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
    0 => Float32x2,
    1 => Float32x2,
    2 => Float32x4,
    3 => Float32,
    4 => Uint32
];
const BLIT_ATTRIBUTES: &[wgpu::VertexAttribute] =
    &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];
const OPACITY_COMPOSITE_ATTRIBUTES: &[wgpu::VertexAttribute] =
    &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32];
const OPACITY_COMPOSITE_VERTEX_BYTES: u64 =
    (MAX_OPACITY_GROUPS * 6 * std::mem::size_of::<OpacityCompositeVertex>()) as u64;
const NO_OPACITY_COMPOSITE_VERTEX: u32 = u32::MAX;

struct FrameTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: PhysicalSize,
}

struct OpacityTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: PhysicalSize,
}

#[derive(Debug)]
pub enum WgpuRendererError {
    Surface(String),
    NoAdapter,
    Device(String),
    Font(FontError),
    AtlasFull,
    MissingTextResource,
    MissingShapedText,
    MissingImageResource,
    MissingFontFace,
    InvalidTextRange,
    InvalidViewportOverlay(ViewportOverlayError),
    InvalidClipContext,
    ClipContextBufferTooLarge,
    BlockScrollOffsetBufferTooLarge,
    SceneTooLarge,
    InvalidFrameSize,
    InvalidOpacityGroup,
    OpacityGroupLimitExceeded,
    OpacityGroupDepthExceeded,
    OpacityTargetDimensionExceeded,
    OpacityTargetBudgetExceeded,
    Capture(CaptureError),
    Readback(String),
}

impl std::fmt::Display for WgpuRendererError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Surface(error) => write!(f, "surface setup failed: {error}"),
            Self::NoAdapter => f.write_str("no Metal adapter supports the native window"),
            Self::Device(error) => write!(f, "GPU device setup failed: {error}"),
            Self::Font(error) => write!(f, "font setup failed: {error}"),
            Self::AtlasFull => f.write_str("glyph atlas is full"),
            Self::MissingTextResource => f.write_str("scene text resource is missing"),
            Self::MissingShapedText => f.write_str("scene shaped text resource is missing"),
            Self::MissingImageResource => f.write_str("scene image resource is missing"),
            Self::MissingFontFace => f.write_str("scene font face is missing"),
            Self::InvalidTextRange => f.write_str("scene text range is invalid"),
            Self::InvalidViewportOverlay(error) => {
                write!(f, "scene viewport overlay is invalid: {error:?}")
            }
            Self::InvalidClipContext => f.write_str("scene rounded clip context is invalid"),
            Self::ClipContextBufferTooLarge => {
                f.write_str("scene rounded clip contexts exceed the bounded GPU buffer")
            }
            Self::BlockScrollOffsetBufferTooLarge => {
                f.write_str("scene block scroll offsets exceed the bounded GPU buffer")
            }
            Self::SceneTooLarge => f.write_str("scene exceeds the bounded vertex capacity"),
            Self::InvalidFrameSize => f.write_str("frame size overflows capture storage"),
            Self::InvalidOpacityGroup => f.write_str("scene opacity group metadata is invalid"),
            Self::OpacityGroupLimitExceeded => {
                f.write_str("scene exceeds the bounded opacity group count")
            }
            Self::OpacityGroupDepthExceeded => {
                f.write_str("scene exceeds the bounded opacity group depth")
            }
            Self::OpacityTargetDimensionExceeded => {
                f.write_str("opacity target exceeds the GPU texture dimension limit")
            }
            Self::OpacityTargetBudgetExceeded => {
                f.write_str("opacity targets exceed the bounded retained memory budget")
            }
            Self::Capture(error) => write!(f, "frame capture failed: {error:?}"),
            Self::Readback(error) => write!(f, "GPU readback failed: {error}"),
        }
    }
}

impl std::error::Error for WgpuRendererError {}

impl From<FontError> for WgpuRendererError {
    fn from(error: FontError) -> Self {
        Self::Font(error)
    }
}

impl From<AtlasFull> for WgpuRendererError {
    fn from(_error: AtlasFull) -> Self {
        Self::AtlasFull
    }
}

impl From<CaptureError> for WgpuRendererError {
    fn from(error: CaptureError) -> Self {
        Self::Capture(error)
    }
}

fn image_texture_plan<T>(scene: &Scene, cached: &HashMap<ImageResourceId, T>) -> ImageTexturePlan {
    let mut plan = ImageTexturePlan::default();
    let mut opacity_visibility = OpacityCommandVisibility::new(scene.opacity_groups());
    for (command_index, command) in scene.commands().iter().enumerate() {
        if !opacity_visibility.command_is_visible(command_index) {
            continue;
        }
        if let DisplayCommand::DrawImage { resource, .. } = command {
            if plan.active.insert(*resource) && !cached.contains_key(resource) {
                plan.missing.insert(*resource);
            }
        }
    }
    plan
}

fn fill_opacity_group_render_visibility(groups: &[PaintOpacityGroup], visible: &mut Vec<bool>) {
    visible.clear();
    visible.resize(groups.len(), false);
    for (group_index, group) in groups.iter().enumerate() {
        let parent_visible = group
            .parent_group
            .and_then(|parent_index| visible.get(parent_index as usize))
            .copied()
            .unwrap_or(true);
        visible[group_index] = group.opacity > 0.0 && parent_visible;
    }
}

fn fill_hidden_opacity_outline_commands(
    scene: &Scene,
    group_visibility: &[bool],
    hidden_commands: &mut Vec<usize>,
) {
    hidden_commands.clear();
    for outline in scene.opacity_outline_commands() {
        if group_visibility
            .get(outline.group_index as usize)
            .is_some_and(|visible| !visible)
        {
            hidden_commands.push(outline.command_index);
        }
    }
    hidden_commands.sort_unstable();
    hidden_commands.dedup();
}

fn is_opacity_draw_command(command: &DisplayCommand) -> bool {
    matches!(
        command,
        DisplayCommand::FillRect { .. }
            | DisplayCommand::FillRoundedRect { .. }
            | DisplayCommand::FillRoundedBorder { .. }
            | DisplayCommand::DrawImage { .. }
            | DisplayCommand::DrawText { .. }
    )
}

fn opacity_target_plan(
    scene: &Scene,
    physical_size: PhysicalSize,
    max_texture_dimension_2d: u32,
) -> Result<OpacityTargetPlan, WgpuRendererError> {
    let groups = scene.opacity_groups();
    if groups.is_empty() {
        return if scene.opacity_outline_commands().is_empty() {
            Ok(OpacityTargetPlan::default())
        } else {
            Err(WgpuRendererError::InvalidOpacityGroup)
        };
    }
    if groups.len() > MAX_OPACITY_GROUPS {
        return Err(WgpuRendererError::OpacityGroupLimitExceeded);
    }

    let commands = scene.commands();
    let outlines = scene.opacity_outline_commands();
    let document_command_end = viewport_overlay_start(commands)
        .map_err(WgpuRendererError::InvalidViewportOverlay)?
        .unwrap_or(commands.len());
    let mut group_depths = [0usize; MAX_OPACITY_GROUPS];
    let mut outline_cursor = 0;
    let opacity_body_command_end = groups
        .iter()
        .map(|group| group.command_end)
        .max()
        .unwrap_or(0);

    for (group_index, group) in groups.iter().enumerate() {
        if !group.opacity.is_finite() || !(0.0..1.0).contains(&group.opacity) {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }
        if group.start_order > group.end_order
            || group.command_start > group.command_end
            || group.command_end > document_command_end
            || group.outline_command_start != outline_cursor
            || group.outline_command_start > group.outline_command_end
            || group.outline_command_end > outlines.len()
        {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }

        let depth = match group.parent_group {
            Some(parent_index) => {
                let parent_index = usize::try_from(parent_index)
                    .map_err(|_| WgpuRendererError::InvalidOpacityGroup)?;
                if parent_index >= group_index {
                    return Err(WgpuRendererError::InvalidOpacityGroup);
                }
                let parent = &groups[parent_index];
                if group.start_order < parent.start_order
                    || group.end_order > parent.end_order
                    || group.command_start < parent.command_start
                    || group.command_end > parent.command_end
                {
                    return Err(WgpuRendererError::InvalidOpacityGroup);
                }
                group_depths[parent_index]
                    .checked_add(1)
                    .ok_or(WgpuRendererError::OpacityGroupDepthExceeded)?
            }
            None => 1,
        };
        if depth > MAX_OPACITY_GROUP_DEPTH {
            return Err(WgpuRendererError::OpacityGroupDepthExceeded);
        }
        group_depths[group_index] = depth;

        if let Some(previous_sibling) = groups[..group_index]
            .iter()
            .rev()
            .find(|previous| previous.parent_group == group.parent_group)
        {
            if previous_sibling.end_order > group.start_order
                || previous_sibling.command_end > group.command_start
            {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            }
        }

        for (outline_index, outline) in outlines
            [group.outline_command_start..group.outline_command_end]
            .iter()
            .enumerate()
        {
            if outline.group_index != group_index as u32
                || outline.command_index >= document_command_end
                || outline.command_index < opacity_body_command_end
                || outline.clip_context_id.is_some_and(|id| {
                    usize::try_from(id).map_or(true, |id| id >= scene.clip_contexts().len())
                })
                || !matches!(
                    commands.get(outline.command_index),
                    Some(
                        DisplayCommand::FillRect { .. }
                            | DisplayCommand::FillRoundedRect { .. }
                            | DisplayCommand::FillRoundedBorder { .. }
                    )
                )
            {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            }
            outline_cursor = group.outline_command_start + outline_index + 1;
        }
    }
    if outline_cursor != outlines.len() {
        return Err(WgpuRendererError::InvalidOpacityGroup);
    }

    let mut group_has_drawable_command = [false; MAX_OPACITY_GROUPS];
    let mut active_groups = [0usize; MAX_OPACITY_GROUP_DEPTH];
    let mut active_group_count = 0usize;
    let mut next_group = 0;
    for (command_index, command) in commands[..document_command_end].iter().enumerate() {
        while active_group_count > 0
            && groups[active_groups[active_group_count - 1]].command_end <= command_index
        {
            active_group_count -= 1;
        }
        while groups
            .get(next_group)
            .is_some_and(|group| group.command_start <= command_index)
        {
            let group_index = next_group;
            next_group += 1;
            if groups[group_index].command_end > command_index {
                if active_group_count == MAX_OPACITY_GROUP_DEPTH {
                    return Err(WgpuRendererError::OpacityGroupDepthExceeded);
                }
                active_groups[active_group_count] = group_index;
                active_group_count += 1;
            }
        }
        if is_opacity_draw_command(command) && active_group_count > 0 {
            group_has_drawable_command[active_groups[active_group_count - 1]] = true;
        }
    }

    let mut visible_group_output = [false; MAX_OPACITY_GROUPS];
    for (group_index, group) in groups.iter().enumerate().rev() {
        let has_group_output = group.opacity > 0.0
            && (group_has_drawable_command[group_index]
                || group.outline_command_start < group.outline_command_end);
        visible_group_output[group_index] = has_group_output;
        if has_group_output {
            if let Some(parent_index) = group.parent_group {
                group_has_drawable_command[parent_index as usize] = true;
            }
        }
    }

    let mut live_group_depths = [0usize; MAX_OPACITY_GROUPS];
    let mut target_depth = 0;
    for (group_index, group) in groups.iter().enumerate() {
        let live_depth = if !visible_group_output[group_index] {
            0
        } else if let Some(parent_index) = group.parent_group {
            let parent_depth = live_group_depths[parent_index as usize];
            if parent_depth == 0 {
                0
            } else {
                parent_depth
                    .checked_add(1)
                    .ok_or(WgpuRendererError::OpacityGroupDepthExceeded)?
            }
        } else {
            1
        };
        if live_depth > MAX_OPACITY_GROUP_DEPTH {
            return Err(WgpuRendererError::OpacityGroupDepthExceeded);
        }
        live_group_depths[group_index] = live_depth;
        target_depth = target_depth.max(live_depth);
    }

    if target_depth == 0 || physical_size.width == 0 || physical_size.height == 0 {
        return Ok(OpacityTargetPlan {
            group_count: groups.len(),
            target_depth,
            target_bytes: 0,
            group_target_depths: live_group_depths,
        });
    }
    if physical_size.width > max_texture_dimension_2d
        || physical_size.height > max_texture_dimension_2d
    {
        return Err(WgpuRendererError::OpacityTargetDimensionExceeded);
    }
    let target_bytes = u64::from(physical_size.width)
        .checked_mul(u64::from(physical_size.height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| bytes.checked_mul(target_depth as u64))
        .ok_or(WgpuRendererError::OpacityTargetBudgetExceeded)?;
    if target_bytes > MAX_OPACITY_TARGET_BYTES {
        return Err(WgpuRendererError::OpacityTargetBudgetExceeded);
    }
    Ok(OpacityTargetPlan {
        group_count: groups.len(),
        target_depth,
        target_bytes,
        group_target_depths: live_group_depths,
    })
}

fn build_opacity_render_ops(
    groups: &[PaintOpacityGroup],
    group_target_depths: &[usize],
    batches: &[DrawBatch],
    document_command_end: usize,
    ops: &mut Vec<OpacityRenderOp>,
) -> Result<(), WgpuRendererError> {
    ops.clear();
    if groups.len() != group_target_depths.len() {
        return Err(WgpuRendererError::InvalidOpacityGroup);
    }
    if groups.is_empty() {
        return Ok(());
    }

    let mut outline_batches = Vec::new();
    for (batch_index, batch) in batches.iter().enumerate() {
        if batch.command_index >= document_command_end
            || batch
                .opacity_group_index
                .is_some_and(|group_index| group_index >= groups.len())
        {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }
        if batch.opacity_outline {
            let Some(group_index) = batch.opacity_group_index else {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            };
            outline_batches.push((group_index, batch_index));
        }
    }
    let group_close_orders = opacity_group_close_orders(groups, document_command_end)?;
    outline_batches.sort_unstable_by_key(|&(group_index, batch_index)| {
        (
            group_close_orders[group_index],
            batches[batch_index].command_index,
        )
    });

    let mut active_groups = [0usize; MAX_OPACITY_GROUP_DEPTH];
    let mut active_group_count = 0usize;
    let mut next_group = 0usize;
    let mut next_batch = 0usize;
    let mut next_outline_batch = 0usize;

    for command_index in 0..=document_command_end {
        while groups
            .get(next_group)
            .is_some_and(|group| group.command_start <= command_index)
        {
            let group_index = next_group;
            let group = &groups[group_index];
            while active_group_count > 0 {
                let parent_index = active_groups[active_group_count - 1];
                if groups[parent_index].command_end > command_index
                    || group.parent_group == Some(parent_index as u32)
                {
                    break;
                }
                append_opacity_group_end_ops(
                    parent_index,
                    group_target_depths,
                    &group_close_orders,
                    &outline_batches,
                    &mut next_outline_batch,
                    ops,
                )?;
                active_group_count -= 1;
            }
            if group.command_start != command_index
                || group_target_depths[group_index] > MAX_OPACITY_GROUP_DEPTH
                || (group_index > 0 && groups[group_index - 1].command_start > group.command_start)
                || active_group_count == MAX_OPACITY_GROUP_DEPTH
                || group.parent_group.is_some_and(|parent_index| {
                    active_group_count == 0
                        || active_groups[active_group_count - 1] != parent_index as usize
                })
                || (group.parent_group.is_none() && active_group_count != 0)
            {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            }
            if group_target_depths[group_index] > 0 {
                ops.push(OpacityRenderOp::BeginGroup(group_index));
            }
            active_groups[active_group_count] = group_index;
            active_group_count += 1;
            next_group += 1;
        }

        while active_group_count > 0
            && groups[active_groups[active_group_count - 1]].command_end <= command_index
        {
            let group_index = active_groups[active_group_count - 1];
            append_opacity_group_end_ops(
                group_index,
                group_target_depths,
                &group_close_orders,
                &outline_batches,
                &mut next_outline_batch,
                ops,
            )?;
            active_group_count -= 1;
        }

        if batches
            .get(next_batch)
            .is_some_and(|batch| batch.command_index < command_index)
        {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }
        while batches
            .get(next_batch)
            .is_some_and(|batch| batch.command_index == command_index)
        {
            let batch = &batches[next_batch];
            if !batch.opacity_outline {
                let active_group = active_group_count
                    .checked_sub(1)
                    .map(|index| active_groups[index]);
                if batch.opacity_group_index != active_group {
                    return Err(WgpuRendererError::InvalidOpacityGroup);
                }
                if batch
                    .opacity_group_index
                    .is_some_and(|group_index| group_target_depths[group_index] == 0)
                {
                    return Err(WgpuRendererError::InvalidOpacityGroup);
                }
                ops.push(OpacityRenderOp::DrawBatch(next_batch));
            }
            next_batch += 1;
        }
    }

    if active_group_count != 0
        || next_group != groups.len()
        || next_batch != batches.len()
        || next_outline_batch != outline_batches.len()
    {
        return Err(WgpuRendererError::InvalidOpacityGroup);
    }
    Ok(())
}

fn opacity_group_close_orders(
    groups: &[PaintOpacityGroup],
    document_command_end: usize,
) -> Result<[usize; MAX_OPACITY_GROUPS], WgpuRendererError> {
    if groups.len() > MAX_OPACITY_GROUPS {
        return Err(WgpuRendererError::OpacityGroupLimitExceeded);
    }
    let mut close_orders = [usize::MAX; MAX_OPACITY_GROUPS];
    let mut active_groups = [0usize; MAX_OPACITY_GROUP_DEPTH];
    let mut active_group_count = 0usize;
    let mut next_group = 0usize;
    let mut close_order = 0usize;

    for command_index in 0..=document_command_end {
        while groups
            .get(next_group)
            .is_some_and(|group| group.command_start <= command_index)
        {
            let group_index = next_group;
            let group = &groups[group_index];
            while active_group_count > 0 {
                let parent_index = active_groups[active_group_count - 1];
                if groups[parent_index].command_end > command_index
                    || group.parent_group == Some(parent_index as u32)
                {
                    break;
                }
                close_orders[parent_index] = close_order;
                close_order = close_order.saturating_add(1);
                active_group_count -= 1;
            }
            if group.command_start != command_index
                || active_group_count == MAX_OPACITY_GROUP_DEPTH
                || group.parent_group.is_some_and(|parent_index| {
                    active_group_count == 0
                        || active_groups[active_group_count - 1] != parent_index as usize
                })
                || (group.parent_group.is_none() && active_group_count != 0)
            {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            }
            active_groups[active_group_count] = group_index;
            active_group_count += 1;
            next_group += 1;
        }

        while active_group_count > 0
            && groups[active_groups[active_group_count - 1]].command_end <= command_index
        {
            let group_index = active_groups[active_group_count - 1];
            close_orders[group_index] = close_order;
            close_order = close_order.saturating_add(1);
            active_group_count -= 1;
        }
    }

    if active_group_count != 0 || next_group != groups.len() {
        return Err(WgpuRendererError::InvalidOpacityGroup);
    }
    Ok(close_orders)
}

fn append_opacity_group_end_ops(
    group_index: usize,
    group_target_depths: &[usize],
    group_close_orders: &[usize; MAX_OPACITY_GROUPS],
    outline_batches: &[(usize, usize)],
    next_outline_batch: &mut usize,
    ops: &mut Vec<OpacityRenderOp>,
) -> Result<(), WgpuRendererError> {
    if group_target_depths[group_index] > 0 {
        while let Some(&(outline_group, batch_index)) = outline_batches.get(*next_outline_batch) {
            if group_close_orders[outline_group] < group_close_orders[group_index] {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            }
            if group_close_orders[outline_group] != group_close_orders[group_index] {
                break;
            }
            if outline_group != group_index {
                return Err(WgpuRendererError::InvalidOpacityGroup);
            }
            ops.push(OpacityRenderOp::DrawBatch(batch_index));
            *next_outline_batch += 1;
        }
        ops.push(OpacityRenderOp::EndGroup(group_index));
    } else if outline_batches
        .get(*next_outline_batch)
        .is_some_and(|&(outline_group, _)| outline_group == group_index)
    {
        return Err(WgpuRendererError::InvalidOpacityGroup);
    }
    Ok(())
}

pub struct WgpuRenderer {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    pending_surface_resize: Option<PhysicalSize>,
    font: SystemFont,
    atlas: GlyphAtlas,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    frame_target: Option<FrameTarget>,
    opacity_targets: Vec<OpacityTarget>,
    opacity_target_bytes: u64,
    texture_layout: wgpu::BindGroupLayout,
    clip_context_layout: wgpu::BindGroupLayout,
    clip_context_buffer: wgpu::Buffer,
    clip_context_bind_group: wgpu::BindGroup,
    clip_context_records: Vec<GpuRoundedClip>,
    block_scroll_offset_layout: wgpu::BindGroupLayout,
    block_scroll_offset_buffer: wgpu::Buffer,
    block_scroll_offset_bind_group: wgpu::BindGroup,
    block_scroll_offset_records: Vec<GpuBlockScrollOffset>,
    block_scroll_port_command_indices: Vec<u32>,
    opacity_group_render_visibility: Vec<bool>,
    hidden_opacity_outline_commands: Vec<usize>,
    opacity_outline_command_groups: Vec<(usize, usize)>,
    opacity_render_ops: Vec<OpacityRenderOp>,
    first_opacity_outline_command: usize,
    transform_buffer: wgpu::Buffer,
    transform_bind_group: wgpu::BindGroup,
    viewport_fixed_transform_buffer: wgpu::Buffer,
    viewport_fixed_transform_bind_group: wgpu::BindGroup,
    cached_viewport_fixed_transform: Option<SceneTransform>,
    viewport_transform_bind_group: wgpu::BindGroup,
    cached_transform: Option<SceneTransform>,
    sampler: wgpu::Sampler,
    scene_pipeline: wgpu::RenderPipeline,
    direct_scene_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    opacity_composite_surface_pipeline: wgpu::RenderPipeline,
    opacity_composite_frame_pipeline: wgpu::RenderPipeline,
    blit_buffer: wgpu::Buffer,
    opacity_composite_vertex_buffer: wgpu::Buffer,
    opacity_composite_vertex_count: u32,
    opacity_composite_vertex_offsets: [u32; MAX_OPACITY_GROUPS],
    vertices: Vec<Vertex>,
    draw_batches: Vec<DrawBatch>,
    viewport_overlay_vertices: Vec<Vertex>,
    viewport_overlay_draw_batches: Vec<DrawBatch>,
    viewport_overlay_vertex_buffer: Option<wgpu::Buffer>,
    viewport_overlay_vertex_count: u32,
    cached_viewport_overlay_revision: Option<u64>,
    cached_viewport_overlay_viewport: Option<Size>,
    cached_viewport_overlay_scale_factor: f32,
    image_textures: HashMap<ImageResourceId, ImageTexture>,
    image_texture_bytes: u64,
    vertex_buffer: Option<wgpu::Buffer>,
    vertex_count: u32,
    selection_vertices: Vec<Vertex>,
    selection_vertex_buffer: Option<wgpu::Buffer>,
    selection_vertex_count: u32,
    selection_draw_batch_start: usize,
    cached_selection_overlay_revision: Option<u64>,
    cached_selection_viewport: Option<Size>,
    viewport_feedback_vertices: Vec<Vertex>,
    viewport_feedback_vertex_buffer: Option<wgpu::Buffer>,
    viewport_feedback_vertex_count: u32,
    cached_viewport_feedback_revision: Option<u64>,
    cached_viewport_feedback_viewport: Option<Size>,
    cached_scene_generation: Option<u64>,
    cached_block_scroll_offset_scene_generation: Option<u64>,
    cached_block_scroll_offset_revision: Option<u64>,
    cached_block_scroll_offset_viewport_width: Option<f32>,
    cached_block_scroll_offset_viewport_height: Option<f32>,
    cached_viewport: Option<Size>,
    cached_scale_factor: f32,
    capture_next_frame: bool,
    capture: Option<FrameCapture>,
    gpu_capacity_bytes: u64,
    frame_target_bytes: u64,
    last_upload_bytes: u64,
    last_frame_metrics: WgpuFrameMetrics,
}

impl WgpuRenderer {
    pub fn new(window: Arc<Window>, font: SystemFont) -> Result<Self, WgpuRendererError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..Default::default()
        });
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|error| WgpuRendererError::Surface(error.to_string()))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
        }))
        .map_err(|_| WgpuRendererError::NoAdapter)?;
        let capabilities = surface.get_capabilities(&adapter);
        let surface_format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or_else(|| WgpuRendererError::Surface("surface has no formats".into()))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Acrolium Metal device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|error| WgpuRendererError::Device(error.to_string()))?;

        let physical_size = window.inner_size();
        let scale_factor = window.scale_factor() as f32;
        let initial_metrics = SurfaceMetrics {
            logical_size: Size::new(
                physical_size.width as f32 / scale_factor,
                physical_size.height as f32 / scale_factor,
            ),
            scale_factor,
        };
        let initial_physical = initial_metrics.physical_size();
        let mut surface_config = surface
            .get_default_config(
                &adapter,
                initial_physical.width.max(1),
                initial_physical.height.max(1),
            )
            .ok_or_else(|| WgpuRendererError::Surface("Metal surface is unsupported".into()))?;
        surface_config.format = surface_format;
        surface_config.present_mode = wgpu::PresentMode::Fifo;
        surface_config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        surface.configure(&device, &surface_config);

        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Acrolium sampled texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let transform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Acrolium document transform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let transform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Acrolium document transform"),
            contents: bytemuck::bytes_of(&SceneTransform::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let transform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Acrolium document transform bind group"),
            layout: &transform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: transform_buffer.as_entire_binding(),
            }],
        });
        let clip_context_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Acrolium rounded clip context layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(GPU_CLIP_CONTEXT_BYTES),
                    },
                    count: None,
                }],
            });
        let initial_clip_context = GpuRoundedClip::zeroed();
        let clip_context_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Acrolium rounded clip contexts"),
            contents: bytemuck::bytes_of(&initial_clip_context),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let clip_context_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Acrolium rounded clip context bind group"),
            layout: &clip_context_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: clip_context_buffer.as_entire_binding(),
            }],
        });
        let block_scroll_offset_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Acrolium block scroll offset layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(GPU_BLOCK_SCROLL_OFFSET_BYTES),
                    },
                    count: None,
                }],
            });
        let initial_block_scroll_offset = GpuBlockScrollOffset::zeroed();
        let block_scroll_offset_buffer =
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Acrolium block scroll offsets"),
                contents: bytemuck::bytes_of(&initial_block_scroll_offset),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            });
        let block_scroll_offset_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Acrolium block scroll offset bind group"),
            layout: &block_scroll_offset_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: block_scroll_offset_buffer.as_entire_binding(),
            }],
        });
        let viewport_transform_buffer =
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Acrolium viewport identity transform"),
                contents: bytemuck::bytes_of(&SceneTransform::identity()),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let viewport_transform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Acrolium viewport identity transform bind group"),
            layout: &transform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: viewport_transform_buffer.as_entire_binding(),
            }],
        });
        let viewport_fixed_transform_buffer =
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Acrolium viewport fixed transform"),
                contents: bytemuck::bytes_of(&SceneTransform::identity()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let viewport_fixed_transform_bind_group =
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Acrolium viewport fixed transform bind group"),
                layout: &transform_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: viewport_fixed_transform_buffer.as_entire_binding(),
                }],
            });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Acrolium linear texture sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Acrolium bounded glyph atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_texture.create_view(&Default::default());
        let atlas_bind_group = texture_bind_group(&device, &texture_layout, &atlas_view, &sampler);
        let scene_pipeline = create_scene_pipeline(
            &device,
            &texture_layout,
            &transform_layout,
            &clip_context_layout,
            &block_scroll_offset_layout,
            FRAME_FORMAT,
        );
        let direct_scene_pipeline = create_scene_pipeline(
            &device,
            &texture_layout,
            &transform_layout,
            &clip_context_layout,
            &block_scroll_offset_layout,
            surface_format,
        );
        let blit_pipeline = create_blit_pipeline(&device, &texture_layout, surface_format);
        let opacity_composite_surface_pipeline =
            create_opacity_composite_pipeline(&device, &texture_layout, surface_format);
        let opacity_composite_frame_pipeline =
            create_opacity_composite_pipeline(&device, &texture_layout, FRAME_FORMAT);
        let blit_vertices = [
            BlitVertex {
                position: [-1.0, 1.0],
                uv: [0.0, 0.0],
            },
            BlitVertex {
                position: [-1.0, -1.0],
                uv: [0.0, 1.0],
            },
            BlitVertex {
                position: [1.0, 1.0],
                uv: [1.0, 0.0],
            },
            BlitVertex {
                position: [1.0, 1.0],
                uv: [1.0, 0.0],
            },
            BlitVertex {
                position: [-1.0, -1.0],
                uv: [0.0, 1.0],
            },
            BlitVertex {
                position: [1.0, -1.0],
                uv: [1.0, 1.0],
            },
        ];
        let blit_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Acrolium fullscreen blit vertices"),
            contents: bytemuck::cast_slice(&blit_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let opacity_composite_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Acrolium bounded opacity composite vertices"),
            size: OPACITY_COMPOSITE_VERTEX_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_gpu_capacity_bytes = u64::from(ATLAS_SIZE) * u64::from(ATLAS_SIZE)
            + 3 * std::mem::size_of::<SceneTransform>() as u64
            + clip_context_buffer.size()
            + block_scroll_offset_buffer.size()
            + blit_buffer.size()
            + opacity_composite_vertex_buffer.size();
        let mut renderer = Self {
            window,
            surface,
            device,
            queue,
            surface_config,
            pending_surface_resize: None,
            font,
            atlas: GlyphAtlas::default(),
            atlas_texture,
            atlas_bind_group,
            frame_target: None,
            opacity_targets: Vec::new(),
            opacity_target_bytes: 0,
            texture_layout,
            clip_context_layout,
            clip_context_buffer,
            clip_context_bind_group,
            clip_context_records: Vec::new(),
            block_scroll_offset_layout,
            block_scroll_offset_buffer,
            block_scroll_offset_bind_group,
            block_scroll_offset_records: Vec::new(),
            block_scroll_port_command_indices: Vec::new(),
            opacity_group_render_visibility: Vec::new(),
            hidden_opacity_outline_commands: Vec::new(),
            opacity_outline_command_groups: Vec::new(),
            opacity_render_ops: Vec::new(),
            first_opacity_outline_command: usize::MAX,
            transform_buffer,
            transform_bind_group,
            viewport_fixed_transform_buffer,
            viewport_fixed_transform_bind_group,
            cached_viewport_fixed_transform: Some(SceneTransform::identity()),
            viewport_transform_bind_group,
            cached_transform: Some(SceneTransform::zeroed()),
            sampler,
            scene_pipeline,
            direct_scene_pipeline,
            blit_pipeline,
            opacity_composite_surface_pipeline,
            opacity_composite_frame_pipeline,
            blit_buffer,
            opacity_composite_vertex_buffer,
            opacity_composite_vertex_count: 0,
            opacity_composite_vertex_offsets: [NO_OPACITY_COMPOSITE_VERTEX; MAX_OPACITY_GROUPS],
            vertices: Vec::new(),
            draw_batches: Vec::new(),
            viewport_overlay_vertices: Vec::new(),
            viewport_overlay_draw_batches: Vec::new(),
            viewport_overlay_vertex_buffer: None,
            viewport_overlay_vertex_count: 0,
            cached_viewport_overlay_revision: None,
            cached_viewport_overlay_viewport: None,
            cached_viewport_overlay_scale_factor: 0.0,
            image_textures: HashMap::new(),
            image_texture_bytes: 0,
            vertex_buffer: None,
            vertex_count: 0,
            selection_vertices: Vec::new(),
            selection_vertex_buffer: None,
            selection_vertex_count: 0,
            selection_draw_batch_start: 0,
            cached_selection_overlay_revision: None,
            cached_selection_viewport: None,
            viewport_feedback_vertices: Vec::new(),
            viewport_feedback_vertex_buffer: None,
            viewport_feedback_vertex_count: 0,
            cached_viewport_feedback_revision: None,
            cached_viewport_feedback_viewport: None,
            cached_scene_generation: None,
            cached_block_scroll_offset_scene_generation: None,
            cached_block_scroll_offset_revision: None,
            cached_block_scroll_offset_viewport_width: None,
            cached_block_scroll_offset_viewport_height: None,
            cached_viewport: None,
            cached_scale_factor: 0.0,
            capture_next_frame: false,
            capture: None,
            gpu_capacity_bytes: initial_gpu_capacity_bytes,
            frame_target_bytes: 0,
            last_upload_bytes: 0,
            last_frame_metrics: WgpuFrameMetrics::default(),
        };
        renderer.resize(initial_metrics).map_err(|error| {
            WgpuRendererError::Surface(format!("initial resize failed: {error}"))
        })?;
        Ok(renderer)
    }

    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    pub fn request_inner_size(&self, size: Size) {
        let _ = self
            .window
            .request_inner_size(LogicalSize::new(size.width as f64, size.height as f64));
    }

    pub fn request_capture_next_frame(&mut self) {
        self.capture_next_frame = true;
    }

    pub fn take_capture(&mut self) -> Option<FrameCapture> {
        self.capture.take()
    }

    #[must_use]
    pub fn glyph_atlas_capacity_bytes(&self) -> usize {
        self.atlas.capacity_bytes()
    }

    #[must_use]
    pub fn gpu_capacity_bytes(&self) -> u64 {
        self.gpu_capacity_bytes
    }

    #[must_use]
    pub fn frame_metrics(&self) -> WgpuFrameMetrics {
        self.last_frame_metrics
    }

    #[must_use]
    pub fn surface_resize_pending(&self) -> bool {
        self.pending_surface_resize.is_some()
    }

    fn refresh_storage_metrics(&mut self) {
        let extent = self.atlas.used_extent();
        let shaping = self.font.shaping_cache_stats();
        self.last_frame_metrics.glyph_count = self.atlas.glyph_count();
        self.last_frame_metrics.glyph_cache_capacity_entries = self.atlas.glyph_capacity();
        self.last_frame_metrics.glyph_atlas_extent_width = extent.0;
        self.last_frame_metrics.glyph_atlas_extent_height = extent.1;
        self.last_frame_metrics.glyph_atlas_accounted_bytes = extent.0 as usize * extent.1 as usize;
        self.last_frame_metrics.glyph_atlas_capacity_bytes = self.atlas.capacity_bytes();
        self.last_frame_metrics.clip_context_buffer_bytes = self.clip_context_buffer.size();
        self.last_frame_metrics.block_scroll_offset_buffer_bytes =
            self.block_scroll_offset_buffer.size();
        self.last_frame_metrics.clip_context_scratch_capacity_bytes = u64::try_from(
            self.clip_context_records
                .capacity()
                .saturating_mul(std::mem::size_of::<GpuRoundedClip>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics
            .block_scroll_offset_scratch_capacity_bytes = u64::try_from(
            self.block_scroll_offset_records
                .capacity()
                .saturating_mul(std::mem::size_of::<GpuBlockScrollOffset>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics
            .block_scroll_port_command_scratch_capacity_bytes = u64::try_from(
            self.block_scroll_port_command_indices
                .capacity()
                .saturating_mul(std::mem::size_of::<u32>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics
            .opacity_visibility_scratch_capacity_bytes = u64::try_from(
            self.opacity_group_render_visibility
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>())
                .saturating_add(
                    self.hidden_opacity_outline_commands
                        .capacity()
                        .saturating_mul(std::mem::size_of::<usize>()),
                )
                .saturating_add(
                    self.opacity_outline_command_groups
                        .capacity()
                        .saturating_mul(std::mem::size_of::<(usize, usize)>()),
                )
                .saturating_add(
                    self.opacity_render_ops
                        .capacity()
                        .saturating_mul(std::mem::size_of::<OpacityRenderOp>()),
                )
                .saturating_add(std::mem::size_of_val(
                    &self.opacity_composite_vertex_offsets,
                )),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics.frame_target_bytes = self.frame_target_bytes;
        self.last_frame_metrics.opacity_target_retained_bytes = self.opacity_target_bytes;
        self.last_frame_metrics
            .opacity_composite_vertex_buffer_bytes = self.opacity_composite_vertex_buffer.size();
        self.last_frame_metrics.vertex_buffer_used_bytes =
            u64::from(self.vertex_count) * std::mem::size_of::<Vertex>() as u64;
        self.last_frame_metrics.vertex_buffer_capacity_bytes =
            self.vertex_buffer.as_ref().map_or(0, wgpu::Buffer::size);
        self.last_frame_metrics
            .viewport_overlay_vertex_buffer_used_bytes =
            u64::from(self.viewport_overlay_vertex_count) * std::mem::size_of::<Vertex>() as u64;
        self.last_frame_metrics
            .viewport_overlay_vertex_buffer_capacity_bytes = self
            .viewport_overlay_vertex_buffer
            .as_ref()
            .map_or(0, wgpu::Buffer::size);
        self.last_frame_metrics
            .selection_vertex_buffer_capacity_bytes = self
            .selection_vertex_buffer
            .as_ref()
            .map_or(0, wgpu::Buffer::size);
        self.last_frame_metrics
            .viewport_feedback_vertex_buffer_capacity_bytes = self
            .viewport_feedback_vertex_buffer
            .as_ref()
            .map_or(0, wgpu::Buffer::size);
        self.last_frame_metrics.vertex_scratch_capacity_bytes = u64::try_from(
            self.vertices
                .capacity()
                .saturating_mul(std::mem::size_of::<Vertex>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics
            .viewport_overlay_vertex_scratch_capacity_bytes = u64::try_from(
            self.viewport_overlay_vertices
                .capacity()
                .saturating_mul(std::mem::size_of::<Vertex>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics
            .selection_vertex_scratch_capacity_bytes = u64::try_from(
            self.selection_vertices
                .capacity()
                .saturating_mul(std::mem::size_of::<Vertex>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics
            .viewport_feedback_vertex_scratch_capacity_bytes = u64::try_from(
            self.viewport_feedback_vertices
                .capacity()
                .saturating_mul(std::mem::size_of::<Vertex>()),
        )
        .unwrap_or(u64::MAX);
        self.last_frame_metrics.blit_buffer_bytes = self.blit_buffer.size();
        self.last_frame_metrics.gpu_capacity_bytes = self.gpu_capacity_bytes;
        self.last_frame_metrics.image_texture_count = self.image_textures.len();
        self.last_frame_metrics.image_texture_bytes = self.image_texture_bytes;
        self.last_frame_metrics.shaping_cache_hit_count = shaping.hit_count;
        self.last_frame_metrics.shaping_cache_miss_count = shaping.miss_count;
        self.last_frame_metrics.shaping_cache_run_count = shaping.cached_run_count;
        self.last_frame_metrics.shaping_cache_retained_bytes = shaping.retained_bytes;
        self.last_frame_metrics.fallback_font_face_count = shaping.fallback_face_count;
        self.last_frame_metrics.fallback_font_retained_bytes = shaping.fallback_retained_bytes;
    }

    fn update_gpu_capacity_bytes(&mut self) {
        self.gpu_capacity_bytes = u64::from(ATLAS_SIZE) * u64::from(ATLAS_SIZE)
            + self.frame_target_bytes
            + self.opacity_target_bytes
            + 3 * std::mem::size_of::<SceneTransform>() as u64
            + self.clip_context_buffer.size()
            + self.block_scroll_offset_buffer.size()
            + self.blit_buffer.size()
            + self.opacity_composite_vertex_buffer.size()
            + self.image_texture_bytes
            + self.vertex_buffer.as_ref().map_or(0, wgpu::Buffer::size)
            + self
                .viewport_overlay_vertex_buffer
                .as_ref()
                .map_or(0, wgpu::Buffer::size)
            + self
                .selection_vertex_buffer
                .as_ref()
                .map_or(0, wgpu::Buffer::size)
            + self
                .viewport_feedback_vertex_buffer
                .as_ref()
                .map_or(0, wgpu::Buffer::size);
    }

    fn retain_scene_image_textures(&mut self, scene: &Scene) -> HashSet<ImageResourceId> {
        let plan = image_texture_plan(scene, &self.image_textures);
        self.image_textures
            .retain(|resource, _| plan.active.contains(resource));
        self.image_texture_bytes = self.image_textures.values().map(|image| image.bytes).sum();
        self.update_gpu_capacity_bytes();
        plan.missing
    }

    fn rebuild_opacity_visibility_metadata(
        &mut self,
        scene: &Scene,
    ) -> Result<(), WgpuRendererError> {
        fill_opacity_group_render_visibility(
            scene.opacity_groups(),
            &mut self.opacity_group_render_visibility,
        );
        fill_hidden_opacity_outline_commands(
            scene,
            &self.opacity_group_render_visibility,
            &mut self.hidden_opacity_outline_commands,
        );
        self.hidden_opacity_outline_commands.sort_unstable();
        self.opacity_outline_command_groups.clear();
        for (group_index, group) in scene.opacity_groups().iter().enumerate() {
            for outline in scene
                .opacity_outline_commands()
                .get(group.outline_command_start..group.outline_command_end)
                .ok_or(WgpuRendererError::InvalidOpacityGroup)?
            {
                self.opacity_outline_command_groups
                    .push((outline.command_index, group_index));
            }
        }
        self.opacity_outline_command_groups
            .sort_unstable_by_key(|&(command_index, _)| command_index);
        if self
            .opacity_outline_command_groups
            .windows(2)
            .any(|pair| pair[0].0 == pair[1].0)
        {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }
        self.first_opacity_outline_command = self
            .hidden_opacity_outline_commands
            .first()
            .copied()
            .unwrap_or(usize::MAX);
        Ok(())
    }

    fn rebuild_opacity_render_ops(
        &mut self,
        scene: &Scene,
        opacity_plan: &OpacityTargetPlan,
    ) -> Result<(), WgpuRendererError> {
        let document_command_end = viewport_overlay_start(scene.commands())
            .map_err(WgpuRendererError::InvalidViewportOverlay)?
            .unwrap_or(scene.commands().len());
        build_opacity_render_ops(
            scene.opacity_groups(),
            &opacity_plan.group_target_depths[..opacity_plan.group_count],
            &self.draw_batches,
            document_command_end,
            &mut self.opacity_render_ops,
        )
    }

    fn upload_opacity_composite_vertices(
        &mut self,
        scene: &Scene,
        opacity_plan: &OpacityTargetPlan,
    ) -> Result<u64, WgpuRendererError> {
        let group_count = scene.opacity_groups().len();
        if group_count != opacity_plan.group_count || group_count > MAX_OPACITY_GROUPS {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }
        let mut vertices = [OpacityCompositeVertex::zeroed(); MAX_OPACITY_GROUPS * 6];
        let vertex_count = fill_opacity_composite_vertices(
            scene.opacity_groups(),
            &opacity_plan.group_target_depths[..group_count],
            &mut vertices,
            &mut self.opacity_composite_vertex_offsets[..group_count],
        )?;
        let count = u32::try_from(vertex_count).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        if vertex_count > 0 {
            self.queue.write_buffer(
                &self.opacity_composite_vertex_buffer,
                0,
                bytemuck::cast_slice(&vertices[..vertex_count]),
            );
        }
        self.opacity_composite_vertex_count = count;
        Ok(u64::from(count) * std::mem::size_of::<OpacityCompositeVertex>() as u64)
    }

    fn encode_opacity_render_ops(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene_view: &wgpu::TextureView,
        capture_frame: bool,
        frame: FrameDescriptor,
        viewport_scissor: ScissorRect,
        opacity_plan: &OpacityTargetPlan,
    ) -> Result<(u32, bool), WgpuRendererError> {
        let mut target_needs_clear = [true; MAX_OPACITY_GROUP_DEPTH + 1];
        let mut active_groups = [0usize; MAX_OPACITY_GROUP_DEPTH];
        let mut active_group_count = 0usize;
        let mut composite_draw_count = 0u32;
        let has_scissor_area = viewport_scissor.width > 0 && viewport_scissor.height > 0;
        let vertex_buffer = self
            .vertex_buffer
            .as_ref()
            .expect("scene rebuild creates the vertex buffer");
        let mut op_index = 0usize;

        while op_index < self.opacity_render_ops.len() {
            match self.opacity_render_ops[op_index] {
                OpacityRenderOp::BeginGroup(group_index) => {
                    if active_group_count == MAX_OPACITY_GROUP_DEPTH
                        || opacity_plan.group_target_depths[group_index] == 0
                    {
                        return Err(WgpuRendererError::InvalidOpacityGroup);
                    }
                    active_groups[active_group_count] = group_index;
                    active_group_count += 1;
                    let target_depth = opacity_plan.group_target_depths[group_index];
                    target_needs_clear[target_depth] = true;
                    op_index += 1;
                }
                OpacityRenderOp::DrawBatch(_) => {
                    let destination_depth = active_group_count
                        .checked_sub(1)
                        .map(|index| opacity_plan.group_target_depths[active_groups[index]])
                        .unwrap_or(0);
                    if destination_depth > MAX_OPACITY_GROUP_DEPTH {
                        return Err(WgpuRendererError::InvalidOpacityGroup);
                    }
                    let run_start = op_index;
                    while matches!(
                        self.opacity_render_ops.get(op_index),
                        Some(OpacityRenderOp::DrawBatch(_))
                    ) {
                        op_index += 1;
                    }
                    if !has_scissor_area {
                        continue;
                    }
                    let target_view = if destination_depth == 0 {
                        scene_view
                    } else {
                        &self.opacity_targets[destination_depth - 1].view
                    };
                    let clear_color = if destination_depth == 0 {
                        color_to_wgpu(frame.clear_color)
                    } else {
                        wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }
                    };
                    let attachments = [Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if target_needs_clear[destination_depth] {
                                wgpu::LoadOp::Clear(clear_color)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })];
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("Acrolium opacity scene batch pass"),
                            color_attachments: &attachments,
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                        });
                        let pipeline = if destination_depth == 0 && !capture_frame {
                            &self.direct_scene_pipeline
                        } else {
                            &self.scene_pipeline
                        };
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(1, &self.transform_bind_group, &[]);
                        pass.set_bind_group(2, &self.clip_context_bind_group, &[]);
                        pass.set_bind_group(3, &self.block_scroll_offset_bind_group, &[]);
                        pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                        pass.set_scissor_rect(
                            viewport_scissor.x,
                            viewport_scissor.y,
                            viewport_scissor.width,
                            viewport_scissor.height,
                        );
                        let mut current_scissor = Some(viewport_scissor);
                        let mut current_viewport_fixed = false;
                        for op in &self.opacity_render_ops[run_start..op_index] {
                            let OpacityRenderOp::DrawBatch(batch_index) = *op else {
                                unreachable!("opacity draw runs contain only draw operations");
                            };
                            let batch = &self.draw_batches[batch_index];
                            if current_viewport_fixed != batch.viewport_fixed {
                                let transform = if batch.viewport_fixed {
                                    &self.viewport_fixed_transform_bind_group
                                } else {
                                    &self.transform_bind_group
                                };
                                pass.set_bind_group(1, transform, &[]);
                                current_viewport_fixed = batch.viewport_fixed;
                            }
                            let scissor = match batch.clip_rect {
                                Some(clip) if batch.viewport_fixed => {
                                    viewport_fixed_clip_scissor(frame, viewport_scissor, clip)
                                }
                                Some(clip) => clip_scissor(frame, viewport_scissor, clip),
                                None => Some(viewport_scissor),
                            };
                            let Some(scissor) = scissor else {
                                continue;
                            };
                            if current_scissor != Some(scissor) {
                                pass.set_scissor_rect(
                                    scissor.x,
                                    scissor.y,
                                    scissor.width,
                                    scissor.height,
                                );
                                current_scissor = Some(scissor);
                            }
                            let bind_group = match batch.texture {
                                BatchTexture::GlyphAtlas => &self.atlas_bind_group,
                                BatchTexture::Image(resource) => {
                                    &self
                                        .image_textures
                                        .get(&resource)
                                        .expect("scene rebuild uploads referenced image textures")
                                        .bind_group
                                }
                            };
                            pass.set_bind_group(0, bind_group, &[]);
                            pass.draw(
                                batch.start_vertex..batch.start_vertex + batch.vertex_count,
                                batch.clip_instance..batch.clip_instance + 1,
                            );
                        }
                    }
                    target_needs_clear[destination_depth] = false;
                }
                OpacityRenderOp::EndGroup(group_index) => {
                    if active_group_count == 0
                        || active_groups[active_group_count - 1] != group_index
                    {
                        return Err(WgpuRendererError::InvalidOpacityGroup);
                    }
                    active_group_count -= 1;
                    let source_depth = opacity_plan.group_target_depths[group_index];
                    if source_depth == 0 || source_depth > MAX_OPACITY_GROUP_DEPTH {
                        return Err(WgpuRendererError::InvalidOpacityGroup);
                    }
                    let destination_depth = active_group_count
                        .checked_sub(1)
                        .map(|index| opacity_plan.group_target_depths[active_groups[index]])
                        .unwrap_or(0);
                    if !has_scissor_area {
                        op_index += 1;
                        continue;
                    }

                    if target_needs_clear[source_depth] {
                        let source_view = &self.opacity_targets[source_depth - 1].view;
                        let attachments = [Some(wgpu::RenderPassColorAttachment {
                            view: source_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.0,
                                    g: 0.0,
                                    b: 0.0,
                                    a: 0.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })];
                        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("Acrolium empty opacity target clear"),
                            color_attachments: &attachments,
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                        });
                        target_needs_clear[source_depth] = false;
                    }

                    let target_view = if destination_depth == 0 {
                        scene_view
                    } else {
                        &self.opacity_targets[destination_depth - 1].view
                    };
                    let clear_color = if destination_depth == 0 {
                        color_to_wgpu(frame.clear_color)
                    } else {
                        wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }
                    };
                    let attachments = [Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if target_needs_clear[destination_depth] {
                                wgpu::LoadOp::Clear(clear_color)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })];
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("Acrolium opacity group composite pass"),
                            color_attachments: &attachments,
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                        });
                        let pipeline = if destination_depth == 0 && !capture_frame {
                            &self.opacity_composite_surface_pipeline
                        } else {
                            &self.opacity_composite_frame_pipeline
                        };
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(
                            0,
                            &self.opacity_targets[source_depth - 1].bind_group,
                            &[],
                        );
                        pass.set_vertex_buffer(0, self.opacity_composite_vertex_buffer.slice(..));
                        pass.set_scissor_rect(
                            viewport_scissor.x,
                            viewport_scissor.y,
                            viewport_scissor.width,
                            viewport_scissor.height,
                        );
                        let start = self.opacity_composite_vertex_offsets[group_index];
                        if start == NO_OPACITY_COMPOSITE_VERTEX
                            || start.saturating_add(6) > self.opacity_composite_vertex_count
                        {
                            return Err(WgpuRendererError::InvalidOpacityGroup);
                        }
                        pass.draw(start..start + 6, 0..1);
                    }
                    target_needs_clear[destination_depth] = false;
                    composite_draw_count = composite_draw_count.saturating_add(1);
                    op_index += 1;
                }
            }
        }

        if active_group_count != 0 {
            return Err(WgpuRendererError::InvalidOpacityGroup);
        }
        Ok((composite_draw_count, !target_needs_clear[0]))
    }

    fn encode_opacity_overlays(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene_view: &wgpu::TextureView,
        capture_frame: bool,
        frame: FrameDescriptor,
        viewport_scissor: ScissorRect,
        draw_state: OpacityOverlayDrawState,
    ) {
        let OpacityOverlayDrawState {
            root_initialized,
            selection_drawn,
            viewport_overlay_drawn,
            viewport_feedback_drawn,
        } = draw_state;
        let attachments = [Some(wgpu::RenderPassColorAttachment {
            view: scene_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if root_initialized {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(color_to_wgpu(frame.clear_color))
                },
                store: wgpu::StoreOp::Store,
            },
        })];
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Acrolium opacity viewport overlay pass"),
            color_attachments: &attachments,
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        let pipeline = if capture_frame {
            &self.scene_pipeline
        } else {
            &self.direct_scene_pipeline
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.atlas_bind_group, &[]);
        pass.set_bind_group(1, &self.transform_bind_group, &[]);
        pass.set_bind_group(2, &self.clip_context_bind_group, &[]);
        pass.set_bind_group(3, &self.block_scroll_offset_bind_group, &[]);
        if selection_drawn {
            pass.set_vertex_buffer(
                0,
                self.selection_vertex_buffer
                    .as_ref()
                    .expect("non-empty overlay allocates a vertex buffer")
                    .slice(..),
            );
            pass.set_scissor_rect(
                frame.scissor.x,
                frame.scissor.y,
                viewport_scissor.width,
                viewport_scissor.height,
            );
            let mut current_viewport_fixed = false;
            for batch in self
                .draw_batches
                .iter()
                .filter(|batch| batch.selection_overlay)
            {
                if current_viewport_fixed != batch.viewport_fixed {
                    let transform = if batch.viewport_fixed {
                        &self.viewport_fixed_transform_bind_group
                    } else {
                        &self.transform_bind_group
                    };
                    pass.set_bind_group(1, transform, &[]);
                    current_viewport_fixed = batch.viewport_fixed;
                }
                pass.draw(
                    batch.start_vertex..batch.start_vertex + batch.vertex_count,
                    batch.clip_instance..batch.clip_instance + 1,
                );
            }
        }
        if viewport_overlay_drawn {
            pass.set_bind_group(1, &self.viewport_transform_bind_group, &[]);
            pass.set_vertex_buffer(
                0,
                self.viewport_overlay_vertex_buffer
                    .as_ref()
                    .expect("non-empty viewport overlay allocates a vertex buffer")
                    .slice(..),
            );
            pass.set_scissor_rect(
                viewport_scissor.x,
                viewport_scissor.y,
                viewport_scissor.width,
                viewport_scissor.height,
            );
            let mut current_scissor = Some(viewport_scissor);
            for batch in &self.viewport_overlay_draw_batches {
                let scissor = match batch.clip_rect {
                    Some(clip) => viewport_clip_scissor(frame, viewport_scissor, clip.rect),
                    None => Some(viewport_scissor),
                };
                let Some(scissor) = scissor else {
                    continue;
                };
                if current_scissor != Some(scissor) {
                    pass.set_scissor_rect(scissor.x, scissor.y, scissor.width, scissor.height);
                    current_scissor = Some(scissor);
                }
                let bind_group = match batch.texture {
                    BatchTexture::GlyphAtlas => &self.atlas_bind_group,
                    BatchTexture::Image(resource) => {
                        &self
                            .image_textures
                            .get(&resource)
                            .expect("scene rebuild uploads referenced image textures")
                            .bind_group
                    }
                };
                pass.set_bind_group(0, bind_group, &[]);
                pass.draw(
                    batch.start_vertex..batch.start_vertex + batch.vertex_count,
                    batch.clip_instance..batch.clip_instance + 1,
                );
            }
        }
        if viewport_feedback_drawn {
            pass.set_bind_group(0, &self.atlas_bind_group, &[]);
            pass.set_bind_group(1, &self.viewport_transform_bind_group, &[]);
            pass.set_vertex_buffer(
                0,
                self.viewport_feedback_vertex_buffer
                    .as_ref()
                    .expect("non-empty feedback allocates a vertex buffer")
                    .slice(..),
            );
            pass.set_scissor_rect(
                viewport_scissor.x,
                viewport_scissor.y,
                viewport_scissor.width,
                viewport_scissor.height,
            );
            pass.draw(0..self.viewport_feedback_vertex_count, 0..1);
        }
    }

    fn ensure_image_texture(
        &mut self,
        resource: ImageResourceId,
        image: &DecodedImage,
        pending: &mut HashSet<ImageResourceId>,
    ) -> Result<(), WgpuRendererError> {
        if !pending.remove(&resource) {
            return Ok(());
        }
        let bytes =
            u64::try_from(image.decoded_bytes()).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        if self.image_texture_bytes.saturating_add(bytes) > MAX_IMAGE_TEXTURE_BYTES {
            return Err(WgpuRendererError::SceneTooLarge);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Acrolium retained image texture"),
            size: wgpu::Extent3d {
                width: image.width(),
                height: image.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            image.rgba8(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width() * 4),
                rows_per_image: Some(image.height()),
            },
            wgpu::Extent3d {
                width: image.width(),
                height: image.height(),
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&Default::default());
        let bind_group =
            texture_bind_group(&self.device, &self.texture_layout, &view, &self.sampler);
        self.image_textures.insert(
            resource,
            ImageTexture {
                _texture: texture,
                bind_group,
                bytes,
            },
        );
        self.image_texture_bytes += bytes;
        self.last_frame_metrics.image_texture_upload_bytes += bytes;
        self.last_upload_bytes += bytes;
        self.update_gpu_capacity_bytes();
        Ok(())
    }

    fn ensure_vertex_buffer_capacity(&mut self, used_bytes: u64) -> Result<(), WgpuRendererError> {
        let minimum_bytes = std::mem::size_of::<Vertex>() as u64;
        let required_bytes = used_bytes.max(minimum_bytes);
        if required_bytes > MAX_RENDER_VERTEX_BYTES {
            return Err(WgpuRendererError::SceneTooLarge);
        }
        let current_bytes = self.vertex_buffer.as_ref().map_or(0, wgpu::Buffer::size);
        if current_bytes >= required_bytes {
            return Ok(());
        }
        let capacity_bytes = next_vertex_buffer_capacity(current_bytes, required_bytes);
        self.vertex_buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Acrolium reusable scene vertices"),
            size: capacity_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        self.update_gpu_capacity_bytes();
        Ok(())
    }

    fn ensure_viewport_overlay_vertex_buffer_capacity(
        &mut self,
        used_bytes: u64,
    ) -> Result<(), WgpuRendererError> {
        let minimum_bytes = std::mem::size_of::<Vertex>() as u64;
        let required_bytes = used_bytes.max(minimum_bytes);
        if required_bytes > MAX_RENDER_VERTEX_BYTES {
            return Err(WgpuRendererError::SceneTooLarge);
        }
        let current_bytes = self
            .viewport_overlay_vertex_buffer
            .as_ref()
            .map_or(0, wgpu::Buffer::size);
        if current_bytes >= required_bytes {
            return Ok(());
        }
        let capacity_bytes = next_vertex_buffer_capacity(current_bytes, required_bytes);
        self.viewport_overlay_vertex_buffer =
            Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Acrolium reusable viewport overlay vertices"),
                size: capacity_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        self.update_gpu_capacity_bytes();
        Ok(())
    }

    fn rebuild_selection_overlay(
        &mut self,
        scene: &Scene,
        frame: FrameDescriptor,
    ) -> Result<(), WgpuRendererError> {
        self.selection_vertices.clear();
        self.draw_batches.truncate(self.selection_draw_batch_start);
        for overlay in scene.selection_overlays() {
            let clip_instance =
                selection_clip_instance(overlay.clip_context_id, scene.clip_contexts().len())
                    .ok_or(WgpuRendererError::InvalidClipContext)?;
            let vertex_start = self.selection_vertices.len();
            if !append_quad(
                &mut self.selection_vertices,
                overlay.rect,
                [0.0; 4],
                Color::rgba(48, 120, 255, 88),
                0.0,
                frame.logical_viewport,
            ) {
                return Err(WgpuRendererError::SceneTooLarge);
            }
            let scroll_port_index = if overlay.viewport_fixed {
                NO_BLOCK_SCROLL_PORT
            } else {
                scene
                    .block_scroll_port_for_clip_context(overlay.clip_context_id)
                    .unwrap_or(NO_BLOCK_SCROLL_PORT)
            };
            for vertex in &mut self.selection_vertices[vertex_start..] {
                vertex.scroll_port_index = scroll_port_index;
            }
            self.append_selection_draw_batch(vertex_start, clip_instance, overlay.viewport_fixed)?;
        }
        for overlay in scene.scrollbar_overlays() {
            let clip_instance =
                selection_clip_instance(overlay.clip_context_id, scene.clip_contexts().len())
                    .ok_or(WgpuRendererError::InvalidClipContext)?;
            let vertex_start = self.selection_vertices.len();
            if !append_quad(
                &mut self.selection_vertices,
                overlay.rect,
                [0.0; 4],
                overlay.color,
                0.0,
                frame.logical_viewport,
            ) {
                return Err(WgpuRendererError::SceneTooLarge);
            }
            let scroll_port_index = overlay.scroll_port_index.unwrap_or(NO_BLOCK_SCROLL_PORT);
            for vertex in &mut self.selection_vertices[vertex_start..] {
                vertex.scroll_port_index = scroll_port_index;
            }
            self.append_selection_draw_batch(vertex_start, clip_instance, false)?;
        }
        self.selection_vertex_count = u32::try_from(self.selection_vertices.len())
            .map_err(|_| WgpuRendererError::SceneTooLarge)?;
        let used_bytes =
            u64::from(self.selection_vertex_count) * std::mem::size_of::<Vertex>() as u64;
        if used_bytes > 0 {
            let current_bytes = self
                .selection_vertex_buffer
                .as_ref()
                .map_or(0, wgpu::Buffer::size);
            if current_bytes < used_bytes {
                let capacity_bytes = next_vertex_buffer_capacity(current_bytes, used_bytes);
                self.selection_vertex_buffer =
                    Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Acrolium transient selection overlay vertices"),
                        size: capacity_bytes,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                self.update_gpu_capacity_bytes();
            }
            self.queue.write_buffer(
                self.selection_vertex_buffer
                    .as_ref()
                    .expect("non-empty overlay allocates its vertex buffer"),
                0,
                bytemuck::cast_slice(self.selection_vertices.as_slice()),
            );
            self.last_upload_bytes = self.last_upload_bytes.saturating_add(used_bytes);
        }
        self.cached_selection_overlay_revision = Some(scene.selection_overlay_revision());
        self.cached_selection_viewport = Some(frame.logical_viewport);
        Ok(())
    }

    fn append_selection_draw_batch(
        &mut self,
        start_vertex: usize,
        clip_instance: u32,
        viewport_fixed: bool,
    ) -> Result<(), WgpuRendererError> {
        let Some(vertex_count) = self.selection_vertices.len().checked_sub(start_vertex) else {
            return Err(WgpuRendererError::SceneTooLarge);
        };
        if vertex_count == 0 {
            return Ok(());
        }
        let start_vertex =
            u32::try_from(start_vertex).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        let vertex_count =
            u32::try_from(vertex_count).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        push_selection_draw_batch(
            &mut self.draw_batches,
            start_vertex,
            vertex_count,
            clip_instance,
            viewport_fixed,
        )
    }

    fn rebuild_viewport_feedback(
        &mut self,
        scene: &Scene,
        frame: FrameDescriptor,
    ) -> Result<(), WgpuRendererError> {
        self.viewport_feedback_vertices.clear();
        for (rect, color) in scene.viewport_feedback_rects() {
            if !append_quad(
                &mut self.viewport_feedback_vertices,
                *rect,
                [0.0; 4],
                *color,
                0.0,
                frame.logical_viewport,
            ) {
                return Err(WgpuRendererError::SceneTooLarge);
            }
        }
        self.viewport_feedback_vertex_count = u32::try_from(self.viewport_feedback_vertices.len())
            .map_err(|_| WgpuRendererError::SceneTooLarge)?;
        let used_bytes =
            u64::from(self.viewport_feedback_vertex_count) * std::mem::size_of::<Vertex>() as u64;
        if used_bytes > 0 {
            let current_bytes = self
                .viewport_feedback_vertex_buffer
                .as_ref()
                .map_or(0, wgpu::Buffer::size);
            if current_bytes < used_bytes {
                let capacity_bytes = next_vertex_buffer_capacity(current_bytes, used_bytes);
                self.viewport_feedback_vertex_buffer =
                    Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Acrolium viewport feedback vertices"),
                        size: capacity_bytes,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                self.update_gpu_capacity_bytes();
            }
            self.queue.write_buffer(
                self.viewport_feedback_vertex_buffer
                    .as_ref()
                    .expect("non-empty feedback allocates its vertex buffer"),
                0,
                bytemuck::cast_slice(self.viewport_feedback_vertices.as_slice()),
            );
            self.last_upload_bytes = self.last_upload_bytes.saturating_add(used_bytes);
        }
        self.cached_viewport_feedback_revision = Some(scene.viewport_feedback_revision());
        self.cached_viewport_feedback_viewport = Some(frame.logical_viewport);
        Ok(())
    }

    fn rebuild_scene(
        &mut self,
        scene: &Scene,
        frame: FrameDescriptor,
        opacity_plan: &OpacityTargetPlan,
    ) -> Result<TextProcessingMetrics, WgpuRendererError> {
        self.rebuild_opacity_visibility_metadata(scene)?;
        let mut pending_image_textures = self.retain_scene_image_textures(scene);
        self.prepare_clip_contexts(scene, frame.logical_viewport)?;
        for attempt in 0..2 {
            self.vertices.clear();
            self.draw_batches.clear();
            self.opacity_render_ops.clear();
            self.viewport_overlay_vertices.clear();
            self.viewport_overlay_draw_batches.clear();
            self.atlas.begin_rebuild();
            let page_text_metrics =
                match self.build_scene_vertices(scene, frame, &mut pending_image_textures) {
                    Ok(metrics) => metrics,
                    Err(WgpuRendererError::AtlasFull) if attempt == 0 => {
                        self.atlas.clear();
                        continue;
                    }
                    Err(error) => return Err(error),
                };
            self.rebuild_opacity_render_ops(scene, opacity_plan)?;
            self.selection_draw_batch_start = self.draw_batches.len();
            std::mem::swap(&mut self.vertices, &mut self.viewport_overlay_vertices);
            std::mem::swap(
                &mut self.draw_batches,
                &mut self.viewport_overlay_draw_batches,
            );
            let overlay_result = self.build_viewport_overlay_vertices(scene, frame);
            std::mem::swap(&mut self.vertices, &mut self.viewport_overlay_vertices);
            std::mem::swap(
                &mut self.draw_batches,
                &mut self.viewport_overlay_draw_batches,
            );
            let overlay_text_metrics = match overlay_result {
                Ok(metrics) => metrics,
                Err(WgpuRendererError::AtlasFull) if attempt == 0 => {
                    self.atlas.clear();
                    continue;
                }
                Err(error) => return Err(error),
            };
            let text_metrics = TextProcessingMetrics {
                duration_ns: page_text_metrics
                    .duration_ns
                    .saturating_add(overlay_text_metrics.duration_ns),
                command_count: page_text_metrics
                    .command_count
                    .saturating_add(overlay_text_metrics.command_count),
            };
            let opacity_composite_upload_bytes =
                self.upload_opacity_composite_vertices(scene, opacity_plan)?;

            let (atlas_upload_region_count, atlas_upload_bytes) = self.upload_dirty_glyph_atlas();

            self.vertex_count =
                u32::try_from(self.vertices.len()).map_err(|_| WgpuRendererError::SceneTooLarge)?;
            let vertex_upload_bytes =
                u64::from(self.vertex_count) * std::mem::size_of::<Vertex>() as u64;
            self.ensure_vertex_buffer_capacity(vertex_upload_bytes)?;
            if vertex_upload_bytes > 0 {
                self.queue.write_buffer(
                    self.vertex_buffer
                        .as_ref()
                        .expect("capacity allocation creates the vertex buffer"),
                    0,
                    bytemuck::cast_slice(self.vertices.as_slice()),
                );
            }
            self.viewport_overlay_vertex_count =
                u32::try_from(self.viewport_overlay_vertices.len())
                    .map_err(|_| WgpuRendererError::SceneTooLarge)?;
            let viewport_overlay_upload_bytes = u64::from(self.viewport_overlay_vertex_count)
                * std::mem::size_of::<Vertex>() as u64;
            self.ensure_viewport_overlay_vertex_buffer_capacity(viewport_overlay_upload_bytes)?;
            if viewport_overlay_upload_bytes > 0 {
                self.queue.write_buffer(
                    self.viewport_overlay_vertex_buffer
                        .as_ref()
                        .expect("capacity allocation creates the viewport overlay buffer"),
                    0,
                    bytemuck::cast_slice(self.viewport_overlay_vertices.as_slice()),
                );
            }
            self.last_frame_metrics.glyph_atlas_upload_bytes = atlas_upload_bytes as u64;
            self.last_frame_metrics.glyph_atlas_upload_region_count = atlas_upload_region_count;
            self.update_gpu_capacity_bytes();
            self.last_upload_bytes += atlas_upload_bytes as u64
                + vertex_upload_bytes
                + viewport_overlay_upload_bytes
                + opacity_composite_upload_bytes;
            self.cached_scene_generation = Some(frame.scene_generation);
            self.cached_viewport = Some(frame.logical_viewport);
            self.cached_scale_factor = frame.scale_factor * frame.normalized_page_zoom();
            self.cached_viewport_overlay_revision = Some(scene.viewport_overlay_revision());
            self.cached_viewport_overlay_viewport = Some(frame.logical_viewport);
            self.cached_viewport_overlay_scale_factor = frame.scale_factor;
            self.last_frame_metrics.viewport_overlay_rebuilt = true;
            self.last_frame_metrics.viewport_overlay_text_processing_ns =
                overlay_text_metrics.duration_ns;
            self.last_frame_metrics
                .viewport_overlay_text_commands_processed = overlay_text_metrics.command_count;
            return Ok(text_metrics);
        }

        Err(WgpuRendererError::AtlasFull)
    }

    fn rebuild_viewport_overlay(
        &mut self,
        scene: &Scene,
        frame: FrameDescriptor,
    ) -> Result<TextProcessingMetrics, WgpuRendererError> {
        std::mem::swap(&mut self.vertices, &mut self.viewport_overlay_vertices);
        std::mem::swap(
            &mut self.draw_batches,
            &mut self.viewport_overlay_draw_batches,
        );
        self.vertices.clear();
        self.draw_batches.clear();
        let started = Instant::now();
        let result = self.build_viewport_overlay_vertices(scene, frame);
        let build_duration_ns = elapsed_ns(started);
        std::mem::swap(&mut self.vertices, &mut self.viewport_overlay_vertices);
        std::mem::swap(
            &mut self.draw_batches,
            &mut self.viewport_overlay_draw_batches,
        );
        let mut text_metrics = result?;
        text_metrics.duration_ns = build_duration_ns;

        self.viewport_overlay_vertex_count = u32::try_from(self.viewport_overlay_vertices.len())
            .map_err(|_| WgpuRendererError::SceneTooLarge)?;
        let overlay_upload_bytes =
            u64::from(self.viewport_overlay_vertex_count) * std::mem::size_of::<Vertex>() as u64;
        self.ensure_viewport_overlay_vertex_buffer_capacity(overlay_upload_bytes)?;
        if overlay_upload_bytes > 0 {
            self.queue.write_buffer(
                self.viewport_overlay_vertex_buffer
                    .as_ref()
                    .expect("capacity allocation creates the viewport overlay buffer"),
                0,
                bytemuck::cast_slice(self.viewport_overlay_vertices.as_slice()),
            );
        }
        let (atlas_upload_region_count, atlas_upload_bytes) = self.upload_dirty_glyph_atlas();
        self.last_frame_metrics.glyph_atlas_upload_bytes = atlas_upload_bytes as u64;
        self.last_frame_metrics.glyph_atlas_upload_region_count = atlas_upload_region_count;
        self.last_upload_bytes = self
            .last_upload_bytes
            .saturating_add(overlay_upload_bytes)
            .saturating_add(atlas_upload_bytes as u64);
        self.cached_viewport_overlay_revision = Some(scene.viewport_overlay_revision());
        self.cached_viewport_overlay_viewport = Some(frame.logical_viewport);
        self.cached_viewport_overlay_scale_factor = frame.scale_factor;
        self.last_frame_metrics.viewport_overlay_rebuilt = true;
        self.last_frame_metrics.viewport_overlay_text_processing_ns = text_metrics.duration_ns;
        self.last_frame_metrics
            .viewport_overlay_text_commands_processed = text_metrics.command_count;
        self.update_gpu_capacity_bytes();
        Ok(text_metrics)
    }

    fn upload_dirty_glyph_atlas(&mut self) -> (usize, usize) {
        let regions = self.atlas.dirty_upload_regions();
        let region_count = regions.len();
        let upload_bytes = regions
            .iter()
            .map(|region| region.width as usize * region.height as usize)
            .sum::<usize>();
        if upload_bytes > 0 {
            let atlas_pixels = self.atlas.pixels();
            for region in regions {
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.atlas_texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: region.x,
                            y: region.y,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &atlas_pixels[(region.y * ATLAS_SIZE + region.x) as usize..],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(ATLAS_SIZE),
                        rows_per_image: Some(region.height),
                    },
                    wgpu::Extent3d {
                        width: region.width,
                        height: region.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        (region_count, upload_bytes)
    }

    fn prepare_clip_contexts(
        &mut self,
        scene: &Scene,
        viewport: Size,
    ) -> Result<(), WgpuRendererError> {
        let contexts = scene.clip_contexts();
        if contexts.len() > MAX_CLIP_CONTEXTS {
            return Err(WgpuRendererError::ClipContextBufferTooLarge);
        }
        self.clip_context_records.clear();
        self.clip_context_records.push(GpuRoundedClip::zeroed());
        let can_project = viewport.width.is_finite()
            && viewport.height.is_finite()
            && viewport.width > 0.0
            && viewport.height > 0.0;
        for (index, context) in contexts.iter().enumerate() {
            let expected_depth = match context.parent_clip {
                Some(parent) if parent < index => self
                    .clip_context_records
                    .get(parent + 1)
                    .and_then(|parent| parent.depth.checked_add(1))
                    .ok_or(WgpuRendererError::InvalidClipContext)?,
                Some(_) => return Err(WgpuRendererError::InvalidClipContext),
                None => 1,
            };
            if context.depth != expected_depth || context.depth > MAX_CLIP_CONTEXT_DEPTH {
                return Err(WgpuRendererError::InvalidClipContext);
            }
            let shape = context.shape;
            let rect = shape.rect;
            let right = rect.origin.x + rect.size.width;
            let bottom = rect.origin.y + rect.size.height;
            if ![
                rect.origin.x,
                rect.origin.y,
                rect.size.width,
                rect.size.height,
                right,
                bottom,
            ]
            .into_iter()
            .all(f32::is_finite)
            {
                return Err(WgpuRendererError::InvalidClipContext);
            }
            let (left_ndc, right_ndc, bottom_ndc, top_ndc, radius_scale_x, radius_scale_y) =
                if can_project {
                    (
                        rect.origin.x * 2.0 / viewport.width - 1.0,
                        right * 2.0 / viewport.width - 1.0,
                        1.0 - bottom * 2.0 / viewport.height,
                        1.0 - rect.origin.y * 2.0 / viewport.height,
                        2.0 / viewport.width,
                        2.0 / viewport.height,
                    )
                } else {
                    (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
                };
            let radii = [
                shape.top_left,
                shape.top_right,
                shape.bottom_right,
                shape.bottom_left,
            ];
            let radius_x = radii.map(|radius| radius.x * radius_scale_x);
            let radius_y = radii.map(|radius| radius.y * radius_scale_y);
            if ![
                left_ndc,
                right_ndc,
                bottom_ndc,
                top_ndc,
                radius_x[0],
                radius_x[1],
                radius_x[2],
                radius_x[3],
                radius_y[0],
                radius_y[1],
                radius_y[2],
                radius_y[3],
            ]
            .into_iter()
            .all(f32::is_finite)
            {
                return Err(WgpuRendererError::InvalidClipContext);
            }
            let parent_instance = context
                .parent_clip
                .and_then(|parent| u32::try_from(parent).ok())
                .and_then(|parent| parent.checked_add(1))
                .unwrap_or(0);
            self.clip_context_records.push(GpuRoundedClip {
                bounds: [left_ndc, right_ndc, bottom_ndc, top_ndc],
                radius_x,
                radius_y,
                parent_instance,
                depth: context.depth,
                padding: [
                    u32::from(context.axes.x) | (u32::from(context.axes.y) << 1),
                    u32::from(context.rounded),
                ],
            });
        }

        let required_bytes = u64::try_from(self.clip_context_records.len())
            .ok()
            .and_then(|count| count.checked_mul(GPU_CLIP_CONTEXT_BYTES))
            .ok_or(WgpuRendererError::ClipContextBufferTooLarge)?;
        if required_bytes > MAX_CLIP_CONTEXT_BUFFER_BYTES {
            return Err(WgpuRendererError::ClipContextBufferTooLarge);
        }
        let current_bytes = self.clip_context_buffer.size();
        if current_bytes < required_bytes {
            let capacity_bytes = required_bytes
                .checked_next_power_of_two()
                .filter(|capacity| *capacity <= MAX_CLIP_CONTEXT_BUFFER_BYTES)
                .ok_or(WgpuRendererError::ClipContextBufferTooLarge)?;
            self.clip_context_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Acrolium bounded rounded clip contexts"),
                size: capacity_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.clip_context_bind_group =
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Acrolium rounded clip context bind group"),
                    layout: &self.clip_context_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.clip_context_buffer.as_entire_binding(),
                    }],
                });
            self.update_gpu_capacity_bytes();
        }
        if contexts.is_empty() {
            return Ok(());
        }
        self.queue.write_buffer(
            &self.clip_context_buffer,
            0,
            bytemuck::cast_slice(&self.clip_context_records),
        );
        self.last_frame_metrics.clip_context_upload_bytes = required_bytes;
        self.last_upload_bytes = self.last_upload_bytes.saturating_add(required_bytes);
        Ok(())
    }

    fn sync_block_scroll_offsets(
        &mut self,
        scene: &Scene,
        viewport: Size,
    ) -> Result<(), WgpuRendererError> {
        let scene_generation = scene.generation().get();
        let offset_revision = scene.block_scroll_offset_revision();
        if self.cached_block_scroll_offset_scene_generation == Some(scene_generation)
            && self.cached_block_scroll_offset_revision == Some(offset_revision)
            && self.cached_block_scroll_offset_viewport_width == Some(viewport.width)
            && self.cached_block_scroll_offset_viewport_height == Some(viewport.height)
        {
            return Ok(());
        }

        self.block_scroll_offset_records.clear();
        if scene.block_scroll_ports().is_empty() {
            self.cached_block_scroll_offset_scene_generation = Some(scene_generation);
            self.cached_block_scroll_offset_revision = Some(offset_revision);
            self.cached_block_scroll_offset_viewport_width = Some(viewport.width);
            self.cached_block_scroll_offset_viewport_height = Some(viewport.height);
            return Ok(());
        }
        if viewport.width.is_finite()
            && viewport.width > 0.0
            && viewport.height.is_finite()
            && viewport.height > 0.0
        {
            for port in scene.block_scroll_ports() {
                let offset_ndc_x = block_scroll_offset_ndc_x(port.scroll_offset_x, viewport.width)
                    .ok_or(WgpuRendererError::BlockScrollOffsetBufferTooLarge)?;
                let offset_ndc_y = block_scroll_offset_ndc_y(port.scroll_offset_y, viewport.height)
                    .ok_or(WgpuRendererError::BlockScrollOffsetBufferTooLarge)?;
                self.block_scroll_offset_records.push(GpuBlockScrollOffset {
                    values: [offset_ndc_x, offset_ndc_y, 0.0, 0.0],
                });
            }
        }
        if self.block_scroll_offset_records.is_empty() {
            self.block_scroll_offset_records
                .push(GpuBlockScrollOffset::zeroed());
        }

        let required_bytes = u64::try_from(self.block_scroll_offset_records.len())
            .ok()
            .and_then(|count| count.checked_mul(GPU_BLOCK_SCROLL_OFFSET_BYTES))
            .ok_or(WgpuRendererError::BlockScrollOffsetBufferTooLarge)?;
        if required_bytes > MAX_BLOCK_SCROLL_OFFSET_BUFFER_BYTES {
            return Err(WgpuRendererError::BlockScrollOffsetBufferTooLarge);
        }
        let current_bytes = self.block_scroll_offset_buffer.size();
        if current_bytes < required_bytes {
            let capacity_bytes = required_bytes
                .checked_next_power_of_two()
                .filter(|capacity| *capacity <= MAX_BLOCK_SCROLL_OFFSET_BUFFER_BYTES)
                .ok_or(WgpuRendererError::BlockScrollOffsetBufferTooLarge)?;
            self.block_scroll_offset_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Acrolium bounded block scroll offsets"),
                size: capacity_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.block_scroll_offset_bind_group =
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Acrolium block scroll offset bind group"),
                    layout: &self.block_scroll_offset_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.block_scroll_offset_buffer.as_entire_binding(),
                    }],
                });
            self.update_gpu_capacity_bytes();
        }
        self.queue.write_buffer(
            &self.block_scroll_offset_buffer,
            0,
            bytemuck::cast_slice(&self.block_scroll_offset_records),
        );
        self.last_frame_metrics.block_scroll_offset_upload_bytes = required_bytes;
        self.last_upload_bytes = self.last_upload_bytes.saturating_add(required_bytes);
        self.cached_block_scroll_offset_scene_generation = Some(scene_generation);
        self.cached_block_scroll_offset_revision = Some(offset_revision);
        self.cached_block_scroll_offset_viewport_width = Some(viewport.width);
        self.cached_block_scroll_offset_viewport_height = Some(viewport.height);
        Ok(())
    }

    fn rebuild_block_scroll_port_command_indices(&mut self, scene: &Scene) {
        self.block_scroll_port_command_indices.clear();
        self.block_scroll_port_command_indices
            .resize(scene.commands().len(), NO_BLOCK_SCROLL_PORT);
        for port in scene.block_scroll_ports() {
            for (start, end) in [
                (port.command_start, port.command_end),
                (port.outline_command_start, port.outline_command_end),
            ] {
                if let Some(indices) = self.block_scroll_port_command_indices.get_mut(start..end) {
                    indices.fill(port.port_index);
                }
            }
        }
    }

    fn build_scene_vertices(
        &mut self,
        scene: &Scene,
        frame: FrameDescriptor,
        pending_image_textures: &mut HashSet<ImageResourceId>,
    ) -> Result<TextProcessingMetrics, WgpuRendererError> {
        let viewport = frame.logical_viewport;
        let scale_factor = frame.scale_factor * frame.normalized_page_zoom();
        viewport_overlay_start(scene.commands())
            .map_err(WgpuRendererError::InvalidViewportOverlay)?;
        acro_paint::viewport_fixed_start(scene.commands())
            .map_err(WgpuRendererError::InvalidViewportOverlay)?;
        self.rebuild_block_scroll_port_command_indices(scene);
        let mut text_metrics = TextProcessingMetrics::default();
        let mut clip_rect: Option<AxisClip> = None;
        let mut clip_instance = 0;
        let mut viewport_overlay = false;
        let mut viewport_fixed = false;
        let mut opacity_visibility = OpacityCommandVisibility::new(scene.opacity_groups());

        for (command_index, command) in scene.commands().iter().enumerate() {
            if matches!(command, DisplayCommand::BeginViewportFixed) {
                viewport_fixed = true;
                clip_rect = None;
                clip_instance = 0;
                continue;
            }
            if matches!(command, DisplayCommand::BeginViewportOverlay) {
                viewport_overlay = true;
                viewport_fixed = false;
                clip_rect = None;
                clip_instance = 0;
                continue;
            }
            if viewport_overlay {
                continue;
            }
            let command_opacity_visible = opacity_visibility.command_is_visible(command_index);
            let opacity_boundary_revision = opacity_visibility.boundary_revision;
            let opacity_outline_group = self
                .opacity_outline_command_groups
                .binary_search_by_key(&command_index, |&(index, _)| index)
                .ok()
                .map(|index| self.opacity_outline_command_groups[index].1);
            let hidden_outline = command_index >= self.first_opacity_outline_command
                && self
                    .hidden_opacity_outline_commands
                    .binary_search(&command_index)
                    .is_ok();
            if (!command_opacity_visible || hidden_outline) && is_opacity_draw_command(command) {
                continue;
            }
            let vertex_start = self.vertices.len();
            let texture = match command {
                DisplayCommand::DrawImage { resource, .. } => BatchTexture::Image(*resource),
                _ => BatchTexture::GlyphAtlas,
            };
            match command {
                DisplayCommand::BeginViewportFixed => unreachable!("marker handled above"),
                DisplayCommand::BeginViewportOverlay => unreachable!("marker handled above"),
                DisplayCommand::ClearCanvas { .. } => {}
                DisplayCommand::SetClip { rect } => clip_rect = *rect,
                DisplayCommand::SetClipContext { context_id } => {
                    clip_instance = match context_id {
                        Some(id) => u32::try_from(*id)
                            .ok()
                            .and_then(|id| id.checked_add(1))
                            .filter(|id| (*id as usize) <= scene.clip_contexts().len())
                            .ok_or(WgpuRendererError::InvalidClipContext)?,
                        None => 0,
                    };
                }
                DisplayCommand::FillRect { rect, color } => {
                    if !append_quad(&mut self.vertices, *rect, [0.0; 4], *color, 0.0, viewport) {
                        return Err(WgpuRendererError::SceneTooLarge);
                    }
                }
                DisplayCommand::FillRoundedRect {
                    rounded_rect,
                    color,
                } => {
                    if !append_rounded_fill(
                        &mut self.vertices,
                        *rounded_rect,
                        *color,
                        scale_factor,
                        viewport,
                    ) {
                        return Err(WgpuRendererError::SceneTooLarge);
                    }
                }
                DisplayCommand::FillRoundedBorder {
                    outer,
                    inner,
                    solid_sides,
                    colors,
                } => {
                    if !append_rounded_border(
                        &mut self.vertices,
                        *outer,
                        *inner,
                        *solid_sides,
                        *colors,
                        scale_factor,
                        viewport,
                    ) {
                        return Err(WgpuRendererError::SceneTooLarge);
                    }
                }
                DisplayCommand::DrawImage {
                    resource,
                    rect,
                    uv_rect,
                } => {
                    let image = scene
                        .image_resource(*resource)
                        .ok_or(WgpuRendererError::MissingImageResource)?;
                    self.ensure_image_texture(*resource, image, pending_image_textures)?;
                    if !append_quad(
                        &mut self.vertices,
                        *rect,
                        [
                            uv_rect.origin.x,
                            uv_rect.origin.y,
                            uv_rect.origin.x + uv_rect.size.width,
                            uv_rect.origin.y + uv_rect.size.height,
                        ],
                        Color::WHITE,
                        2.0,
                        viewport,
                    ) {
                        return Err(WgpuRendererError::SceneTooLarge);
                    }
                }
                DisplayCommand::DrawText {
                    source,
                    range,
                    shaped_text,
                    origin,
                    baseline_y,
                    color,
                    font_size,
                    font_weight,
                    italic,
                    letter_spacing,
                } => {
                    let started = Instant::now();
                    text_metrics.command_count += 1;
                    if let Some(shaped_text) = shaped_text {
                        let shaped = scene
                            .shaped_text(*shaped_text)
                            .ok_or(WgpuRendererError::MissingShapedText)?;
                        self.append_shaped_text(
                            shaped,
                            *origin,
                            *baseline_y,
                            *color,
                            *font_size,
                            *letter_spacing,
                            scale_factor,
                            viewport,
                        )?;
                    } else {
                        let text = scene
                            .rendered_text_source(*source)
                            .ok_or(WgpuRendererError::MissingTextResource)?;
                        let start = usize::try_from(range.start)
                            .map_err(|_| WgpuRendererError::InvalidTextRange)?;
                        let end = start
                            .checked_add(range.len as usize)
                            .ok_or(WgpuRendererError::InvalidTextRange)?;
                        let text = text
                            .get(start..end)
                            .ok_or(WgpuRendererError::InvalidTextRange)?;
                        self.append_text(
                            text,
                            *origin,
                            *baseline_y,
                            *color,
                            *font_size,
                            *font_weight,
                            *italic,
                            *letter_spacing,
                            scale_factor,
                            viewport,
                        )?;
                    }
                    text_metrics.duration_ns =
                        text_metrics.duration_ns.saturating_add(elapsed_ns(started));
                }
                DisplayCommand::DrawViewportText {
                    text,
                    origin,
                    baseline_y,
                    color,
                    font_size,
                    font_weight,
                    italic,
                    ..
                } => {
                    let started = Instant::now();
                    text_metrics.command_count += 1;
                    self.append_text(
                        text,
                        *origin,
                        *baseline_y,
                        *color,
                        *font_size,
                        *font_weight,
                        *italic,
                        0.0,
                        scale_factor,
                        viewport,
                    )?;
                    text_metrics.duration_ns =
                        text_metrics.duration_ns.saturating_add(elapsed_ns(started));
                }
            }
            let scroll_port_index = if viewport_fixed {
                NO_BLOCK_SCROLL_PORT
            } else {
                self.block_scroll_port_command_indices[command_index]
            };
            for vertex in &mut self.vertices[vertex_start..] {
                vertex.scroll_port_index = scroll_port_index;
            }
            self.append_draw_batch(
                texture,
                vertex_start,
                clip_rect,
                clip_instance,
                viewport_overlay,
                DrawBatchContext {
                    command_index,
                    viewport_fixed,
                    opacity_group_index: opacity_outline_group.or_else(|| {
                        command_opacity_visible
                            .then(|| opacity_visibility.current_group_index())
                            .flatten()
                    }),
                    opacity_boundary_revision,
                    opacity_outline: opacity_outline_group.is_some(),
                },
            )?;
        }
        Ok(text_metrics)
    }

    fn build_viewport_overlay_vertices(
        &mut self,
        scene: &Scene,
        frame: FrameDescriptor,
    ) -> Result<TextProcessingMetrics, WgpuRendererError> {
        let Some(overlay_start) = viewport_overlay_start(scene.commands())
            .map_err(WgpuRendererError::InvalidViewportOverlay)?
        else {
            return Ok(TextProcessingMetrics::default());
        };
        let mut text_metrics = TextProcessingMetrics::default();
        for command in &scene.commands()[overlay_start + 1..] {
            let vertex_start = self.vertices.len();
            match command {
                DisplayCommand::FillRect { rect, color } => {
                    if !append_quad(
                        &mut self.vertices,
                        *rect,
                        [0.0; 4],
                        *color,
                        0.0,
                        frame.logical_viewport,
                    ) {
                        return Err(WgpuRendererError::SceneTooLarge);
                    }
                }
                DisplayCommand::DrawViewportText {
                    text,
                    origin,
                    baseline_y,
                    color,
                    font_size,
                    font_weight,
                    italic,
                    ..
                } => {
                    let started = Instant::now();
                    text_metrics.command_count = text_metrics.command_count.saturating_add(1);
                    self.append_text(
                        text,
                        *origin,
                        *baseline_y,
                        *color,
                        *font_size,
                        *font_weight,
                        *italic,
                        0.0,
                        frame.scale_factor,
                        frame.logical_viewport,
                    )?;
                    text_metrics.duration_ns =
                        text_metrics.duration_ns.saturating_add(elapsed_ns(started));
                }
                _ => {
                    return Err(WgpuRendererError::InvalidViewportOverlay(
                        acro_paint::ViewportOverlayError::UnsupportedCommand,
                    ));
                }
            }
            self.append_draw_batch(
                BatchTexture::GlyphAtlas,
                vertex_start,
                match command {
                    DisplayCommand::DrawViewportText { clip_rect, .. } => {
                        clip_rect.map(AxisClip::both)
                    }
                    _ => None,
                },
                0,
                true,
                DrawBatchContext {
                    command_index: usize::MAX,
                    viewport_fixed: false,
                    opacity_group_index: None,
                    opacity_boundary_revision: 0,
                    opacity_outline: false,
                },
            )?;
        }
        Ok(text_metrics)
    }

    fn append_draw_batch(
        &mut self,
        texture: BatchTexture,
        start_vertex: usize,
        clip_rect: Option<AxisClip>,
        clip_instance: u32,
        viewport_overlay: bool,
        context: DrawBatchContext,
    ) -> Result<(), WgpuRendererError> {
        let Some(vertex_count) = self.vertices.len().checked_sub(start_vertex) else {
            return Err(WgpuRendererError::SceneTooLarge);
        };
        if vertex_count == 0 {
            return Ok(());
        }
        let start_vertex =
            u32::try_from(start_vertex).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        let vertex_count =
            u32::try_from(vertex_count).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        if let Some(previous) = self.draw_batches.last_mut() {
            if previous.texture == texture
                && previous.clip_rect == clip_rect
                && previous.clip_instance == clip_instance
                && previous.viewport_overlay == viewport_overlay
                && previous.viewport_fixed == context.viewport_fixed
                && previous.opacity_group_index == context.opacity_group_index
                && previous.opacity_boundary_revision == context.opacity_boundary_revision
                && previous.opacity_outline == context.opacity_outline
                && previous.start_vertex + previous.vertex_count == start_vertex
            {
                previous.vertex_count = previous
                    .vertex_count
                    .checked_add(vertex_count)
                    .ok_or(WgpuRendererError::SceneTooLarge)?;
                return Ok(());
            }
        }
        self.draw_batches.push(DrawBatch {
            texture,
            start_vertex,
            vertex_count,
            clip_rect,
            clip_instance,
            viewport_overlay,
            viewport_fixed: context.viewport_fixed,
            selection_overlay: false,
            command_index: context.command_index,
            opacity_group_index: context.opacity_group_index,
            opacity_boundary_revision: context.opacity_boundary_revision,
            opacity_outline: context.opacity_outline,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn append_text(
        &mut self,
        text: &str,
        origin: acro_geometry::Point,
        baseline_y: f32,
        color: Color,
        font_size: f32,
        font_weight: u16,
        italic: bool,
        letter_spacing: f32,
        scale_factor: f32,
        viewport: Size,
    ) -> Result<(), WgpuRendererError> {
        if !font_size.is_finite()
            || font_size <= 0.0
            || !scale_factor.is_finite()
            || scale_factor <= 0.0
        {
            return Ok(());
        }
        let pixel_size = (font_size * scale_factor)
            .round()
            .clamp(1.0, f32::from(u16::MAX)) as u16;
        let linear_color = color_to_linear_array(color);
        let mut graphemes = text.grapheme_indices(true).peekable();
        let mut previous_visible_grapheme = false;
        let mut added_spacing = 0.0;
        self.font.visit_unshaped_glyphs(
            text,
            font_size,
            font_weight,
            italic,
            |source_offset, font, maybe_id, advance| {
                if graphemes
                    .peek()
                    .is_some_and(|(start, _)| *start == source_offset)
                {
                    let (_, grapheme) = graphemes.next().expect("peeked grapheme exists");
                    if !is_zero_width_formatting_text(grapheme) {
                        if previous_visible_grapheme {
                            added_spacing += letter_spacing;
                        }
                        previous_visible_grapheme = true;
                    }
                }
                let Some(id) = maybe_id else {
                    return Ok(());
                };
                let cursor_x = origin.x + advance + added_spacing;
                if let Some(glyph) = self.atlas.glyph(&font.raster, id, pixel_size, font.id)? {
                    let rect = Rect::new(
                        cursor_x + glyph.bearing_x / scale_factor,
                        baseline_y + glyph.bearing_y / scale_factor,
                        glyph.width as f32 / scale_factor,
                        glyph.height as f32 / scale_factor,
                    );
                    let uv = [
                        glyph.x as f32 / ATLAS_SIZE as f32,
                        glyph.y as f32 / ATLAS_SIZE as f32,
                        (glyph.x + glyph.width) as f32 / ATLAS_SIZE as f32,
                        (glyph.y + glyph.height) as f32 / ATLAS_SIZE as f32,
                    ];
                    if !append_quad_with_linear_color(
                        &mut self.vertices,
                        rect,
                        uv,
                        linear_color,
                        1.0,
                        viewport,
                    ) {
                        return Err(WgpuRendererError::SceneTooLarge);
                    }
                }
                Ok(())
            },
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn append_shaped_text(
        &mut self,
        shaped: &ShapedText,
        origin: Point,
        baseline_y: f32,
        color: Color,
        font_size: f32,
        letter_spacing: f32,
        scale_factor: f32,
        viewport: Size,
    ) -> Result<(), WgpuRendererError> {
        if !font_size.is_finite()
            || font_size <= 0.0
            || !scale_factor.is_finite()
            || scale_factor <= 0.0
        {
            return Ok(());
        }
        let pixel_size = (font_size * scale_factor)
            .round()
            .clamp(1.0, f32::from(u16::MAX)) as u16;
        let linear_color = color_to_linear_array(color);
        let mut run_origin_x = origin.x;
        let letter_spacing = if letter_spacing.is_finite() {
            letter_spacing.max(0.0)
        } else {
            0.0
        };

        for run in &shaped.runs {
            let face = self
                .font
                .font_by_id(run.font_face)
                .ok_or(WgpuRendererError::MissingFontFace)?;
            let run_advance = run
                .glyphs
                .iter()
                .map(|glyph| glyph.x_advance.abs())
                .sum::<f32>();
            let rtl = run.direction == TextDirection::RightToLeft;
            let mut cursor_x = if rtl {
                run_origin_x + run_advance
            } else {
                run_origin_x
            };
            let apply_tracking = letter_spacing > 0.0
                && shaped.runs.len() == 1
                && run.direction == TextDirection::LeftToRight;
            let mut previous_cluster = None;
            let mut added_spacing = 0.0;
            let mut glyph_index = 0;
            while glyph_index < run.glyphs.len() {
                let cluster = run.glyphs[glyph_index].cluster;
                if apply_tracking && previous_cluster.is_some() {
                    cursor_x += letter_spacing;
                    added_spacing += letter_spacing;
                }
                previous_cluster = Some(cluster);
                while glyph_index < run.glyphs.len() && run.glyphs[glyph_index].cluster == cluster {
                    let shaped_glyph = &run.glyphs[glyph_index];
                    let glyph_id = u16::try_from(shaped_glyph.glyph_id)
                        .map_err(|_| WgpuRendererError::InvalidTextRange)?;
                    let id = GlyphId(glyph_id);
                    if let Some(glyph) =
                        self.atlas
                            .glyph(&face.raster, id, pixel_size, run.font_face)?
                    {
                        let rect = Rect::new(
                            cursor_x + shaped_glyph.x_offset + glyph.bearing_x / scale_factor,
                            baseline_y - shaped_glyph.y_offset + glyph.bearing_y / scale_factor,
                            glyph.width as f32 / scale_factor,
                            glyph.height as f32 / scale_factor,
                        );
                        let uv = [
                            glyph.x as f32 / ATLAS_SIZE as f32,
                            glyph.y as f32 / ATLAS_SIZE as f32,
                            (glyph.x + glyph.width) as f32 / ATLAS_SIZE as f32,
                            (glyph.y + glyph.height) as f32 / ATLAS_SIZE as f32,
                        ];
                        if !append_quad_with_linear_color(
                            &mut self.vertices,
                            rect,
                            uv,
                            linear_color,
                            1.0,
                            viewport,
                        ) {
                            return Err(WgpuRendererError::SceneTooLarge);
                        }
                    }
                    cursor_x += if rtl {
                        -shaped_glyph.x_advance.abs()
                    } else {
                        shaped_glyph.x_advance.abs()
                    };
                    glyph_index += 1;
                }
            }
            run_origin_x += run_advance + added_spacing;
        }
        Ok(())
    }

    fn configure_surface(&mut self, size: PhysicalSize) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.surface_config.width != size.width || self.surface_config.height != size.height {
            self.surface_config.width = size.width;
            self.surface_config.height = size.height;
            self.surface.configure(&self.device, &self.surface_config);
        }
    }

    fn apply_deferred_surface_resize(&mut self, size: PhysicalSize) {
        let resize_pending = self.pending_surface_resize.take().is_some();
        if resize_pending
            || self.surface_config.width != size.width
            || self.surface_config.height != size.height
        {
            self.configure_surface(size);
        }
    }

    fn release_frame_target(&mut self) {
        if self.frame_target.take().is_some() || self.frame_target_bytes != 0 {
            self.frame_target_bytes = 0;
            self.update_gpu_capacity_bytes();
            self.refresh_storage_metrics();
        }
    }

    fn ensure_opacity_targets(&mut self, size: PhysicalSize, depth: usize, required_bytes: u64) {
        if depth == 0 || size.width == 0 || size.height == 0 {
            if !self.opacity_targets.is_empty() || self.opacity_target_bytes != 0 {
                self.opacity_targets.clear();
                self.opacity_target_bytes = 0;
                self.update_gpu_capacity_bytes();
                self.refresh_storage_metrics();
            }
            return;
        }
        if self.opacity_targets.len() == depth
            && self
                .opacity_targets
                .iter()
                .all(|target| target.size == size)
        {
            self.opacity_target_bytes = required_bytes;
            return;
        }

        let mut targets = Vec::with_capacity(depth);
        for _ in 0..depth {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Acrolium opacity group target"),
                size: wgpu::Extent3d {
                    width: size.width,
                    height: size.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FRAME_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bind_group =
                texture_bind_group(&self.device, &self.texture_layout, &view, &self.sampler);
            targets.push(OpacityTarget {
                _texture: texture,
                view,
                bind_group,
                size,
            });
        }
        self.opacity_targets = targets;
        self.opacity_target_bytes = required_bytes;
        self.update_gpu_capacity_bytes();
        self.refresh_storage_metrics();
    }

    fn ensure_frame_target(&mut self, size: PhysicalSize) -> Result<(), WgpuRendererError> {
        if size.width == 0 || size.height == 0 {
            self.release_frame_target();
            return Ok(());
        }
        if self
            .frame_target
            .as_ref()
            .is_some_and(|target| target.size == size)
        {
            return Ok(());
        }
        self.frame_target = None;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Acrolium frame target"),
            size: wgpu::Extent3d {
                width: size.width,
                height: size.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FRAME_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind_group =
            texture_bind_group(&self.device, &self.texture_layout, &view, &self.sampler);
        self.frame_target = Some(FrameTarget {
            _texture: texture,
            view,
            bind_group,
            size,
        });
        self.frame_target_bytes = u64::from(size.width) * u64::from(size.height) * 4;
        self.update_gpu_capacity_bytes();
        Ok(())
    }

    fn capture_target(
        &self,
        frame: FrameDescriptor,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<wgpu::Buffer, WgpuRendererError> {
        let row_bytes = usize::try_from(frame.physical_size.width)
            .ok()
            .and_then(|width| width.checked_mul(4))
            .ok_or(WgpuRendererError::InvalidFrameSize)?;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
        let padded_row = row_bytes
            .checked_add(alignment - 1)
            .map(|value| value / alignment * alignment)
            .ok_or(WgpuRendererError::InvalidFrameSize)?;
        let size = padded_row
            .checked_mul(frame.physical_size.height as usize)
            .ok_or(WgpuRendererError::InvalidFrameSize)?;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Acrolium frame capture readback"),
            size: size as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let target = self
            .frame_target
            .as_ref()
            .expect("nonzero frame size has a frame target");
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target._texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row as u32),
                    rows_per_image: Some(frame.physical_size.height),
                },
            },
            wgpu::Extent3d {
                width: frame.physical_size.width,
                height: frame.physical_size.height,
                depth_or_array_layers: 1,
            },
        );
        Ok(buffer)
    }

    fn finish_capture(
        &self,
        frame: FrameDescriptor,
        buffer: wgpu::Buffer,
    ) -> Result<FrameCapture, WgpuRendererError> {
        let (sender, receiver) = mpsc::sync_channel(1);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::wait())
            .map_err(|error| WgpuRendererError::Readback(error.to_string()))?;
        receiver
            .recv()
            .map_err(|error| WgpuRendererError::Readback(error.to_string()))?
            .map_err(|error| WgpuRendererError::Readback(error.to_string()))?;

        let source = buffer.slice(..).get_mapped_range();
        let width_bytes = frame.physical_size.width as usize * 4;
        let padded_row = width_bytes
            .checked_add(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize - 1)
            .map(|value| {
                value / wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize
                    * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize
            })
            .ok_or(WgpuRendererError::InvalidFrameSize)?;
        let mut pixels = Vec::with_capacity(width_bytes * frame.physical_size.height as usize);
        for row in source.chunks_exact(padded_row) {
            pixels.extend_from_slice(&row[..width_bytes]);
        }
        drop(source);
        buffer.unmap();
        FrameCapture::new(frame, PixelFormat::Rgba8, width_bytes, pixels).map_err(Into::into)
    }
}

fn next_vertex_buffer_capacity(current_bytes: u64, required_bytes: u64) -> u64 {
    let rounded_required_bytes = required_bytes.next_power_of_two();
    let grown_bytes = if current_bytes == 0 {
        rounded_required_bytes
    } else {
        current_bytes.saturating_mul(2).max(rounded_required_bytes)
    };
    grown_bytes.min(MAX_RENDER_VERTEX_BYTES).max(required_bytes)
}

impl GpuRenderer for WgpuRenderer {
    type Error = WgpuRendererError;

    fn resize(&mut self, metrics: SurfaceMetrics) -> Result<(), Self::Error> {
        self.pending_surface_resize = Some(metrics.physical_size());
        Ok(())
    }

    fn render(&mut self, scene: &Scene, frame: FrameDescriptor) -> Result<FrameStats, Self::Error> {
        let opacity_plan = opacity_target_plan(
            scene,
            frame.physical_size,
            self.device.limits().max_texture_dimension_2d,
        )?;
        self.last_upload_bytes = 0;
        let resources = scene.resource_stats();
        self.last_frame_metrics = WgpuFrameMetrics {
            scene_command_count: resources.command_count,
            clip_context_count: resources.clip_context_count,
            selection_rect_count: resources.selection_rect_count,
            viewport_feedback_rect_count: resources.viewport_feedback_rect_count,
            text_resource_count: resources.text_resource_count,
            text_source_bytes: resources.text_source_bytes,
            text_source_capacity_bytes: resources.text_source_capacity_bytes,
            opacity_group_count: opacity_plan.group_count,
            opacity_target_depth: opacity_plan.target_depth,
            opacity_target_required_bytes: opacity_plan.target_bytes,
            opacity_target_retained_bytes: self.opacity_target_bytes,
            ..WgpuFrameMetrics::default()
        };
        if self.cached_scene_generation != Some(frame.scene_generation)
            || self.cached_viewport != Some(frame.logical_viewport)
            || self.cached_scale_factor != frame.scale_factor * frame.normalized_page_zoom()
        {
            let started = Instant::now();
            let text_metrics = self.rebuild_scene(scene, frame, &opacity_plan)?;
            self.last_frame_metrics.scene_rebuilt = true;
            self.last_frame_metrics.scene_rebuild_cpu_ns = elapsed_ns(started);
            self.last_frame_metrics.text_processing_ns = text_metrics.duration_ns;
            self.last_frame_metrics.text_commands_processed = text_metrics.command_count;
            self.last_frame_metrics.glyph_rasterization_count = self.atlas.rasterization_count();
            self.last_frame_metrics.glyph_atlas_dirty_bytes = self.atlas.dirty_texel_bytes();
        } else if self.cached_viewport_overlay_revision != Some(scene.viewport_overlay_revision())
            || self.cached_viewport_overlay_viewport != Some(frame.logical_viewport)
            || self.cached_viewport_overlay_scale_factor != frame.scale_factor
        {
            self.atlas.begin_rebuild();
            match self.rebuild_viewport_overlay(scene, frame) {
                Ok(text_metrics) => {
                    self.last_frame_metrics.text_processing_ns = text_metrics.duration_ns;
                    self.last_frame_metrics.text_commands_processed = text_metrics.command_count;
                    self.last_frame_metrics.glyph_rasterization_count =
                        self.atlas.rasterization_count();
                    self.last_frame_metrics.glyph_atlas_dirty_bytes =
                        self.atlas.dirty_texel_bytes();
                }
                Err(WgpuRendererError::AtlasFull) => {
                    self.atlas.clear();
                    let started = Instant::now();
                    let text_metrics = self.rebuild_scene(scene, frame, &opacity_plan)?;
                    self.last_frame_metrics.scene_rebuilt = true;
                    self.last_frame_metrics.scene_rebuild_cpu_ns = elapsed_ns(started);
                    self.last_frame_metrics.text_processing_ns = text_metrics.duration_ns;
                    self.last_frame_metrics.text_commands_processed = text_metrics.command_count;
                    self.last_frame_metrics.glyph_rasterization_count =
                        self.atlas.rasterization_count();
                    self.last_frame_metrics.glyph_atlas_dirty_bytes =
                        self.atlas.dirty_texel_bytes();
                }
                Err(error) => return Err(error),
            }
        }
        if self.cached_selection_overlay_revision != Some(scene.selection_overlay_revision())
            || self.cached_selection_viewport != Some(frame.logical_viewport)
        {
            self.rebuild_selection_overlay(scene, frame)?;
            self.last_frame_metrics.selection_overlay_rebuilt = true;
        }
        if self.cached_viewport_feedback_revision != Some(scene.viewport_feedback_revision())
            || self.cached_viewport_feedback_viewport != Some(frame.logical_viewport)
        {
            self.rebuild_viewport_feedback(scene, frame)?;
            self.last_frame_metrics.viewport_feedback_rebuilt = true;
        }
        self.sync_block_scroll_offsets(scene, frame.logical_viewport)?;
        self.ensure_opacity_targets(
            frame.physical_size,
            opacity_plan.target_depth,
            opacity_plan.target_bytes,
        );
        self.apply_deferred_surface_resize(frame.physical_size);
        if self.capture_next_frame {
            self.ensure_frame_target(frame.physical_size)?;
        } else {
            self.configure_surface(frame.physical_size);
            self.release_frame_target();
        }
        self.refresh_storage_metrics();
        if frame.physical_size.width == 0 || frame.physical_size.height == 0 {
            return Ok(FrameStats {
                uploaded_bytes: self.last_upload_bytes,
                submission_count: 0,
                scene_generation: frame.scene_generation,
            });
        }
        let transform = scene_transform(frame);
        if self.cached_transform != Some(transform) {
            self.queue
                .write_buffer(&self.transform_buffer, 0, bytemuck::bytes_of(&transform));
            self.cached_transform = Some(transform);
            self.last_upload_bytes += std::mem::size_of::<SceneTransform>() as u64;
        }
        let viewport_fixed_transform = viewport_fixed_scene_transform(frame);
        if self.cached_viewport_fixed_transform != Some(viewport_fixed_transform) {
            self.queue.write_buffer(
                &self.viewport_fixed_transform_buffer,
                0,
                bytemuck::bytes_of(&viewport_fixed_transform),
            );
            self.cached_viewport_fixed_transform = Some(viewport_fixed_transform);
            self.last_upload_bytes += std::mem::size_of::<SceneTransform>() as u64;
        }

        let surface_texture = match self.surface.get_current_texture() {
            Ok(texture) => texture,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.surface_config);
                self.surface
                    .get_current_texture()
                    .map_err(|error| WgpuRendererError::Surface(error.to_string()))?
            }
            Err(wgpu::SurfaceError::Timeout) => {
                self.last_frame_metrics.draw_call_count = 0;
                return Ok(FrameStats {
                    uploaded_bytes: self.last_upload_bytes,
                    submission_count: 0,
                    scene_generation: frame.scene_generation,
                });
            }
            Err(error) => return Err(WgpuRendererError::Surface(error.to_string())),
        };
        let surface_view = surface_texture.texture.create_view(&Default::default());
        let capture_frame = self.capture_next_frame;
        let target = self.frame_target.as_ref();
        let scene_view = target.map_or(&surface_view, |target| &target.view);
        let scene_pipeline = if capture_frame {
            &self.scene_pipeline
        } else {
            &self.direct_scene_pipeline
        };
        let vertex_buffer = self
            .vertex_buffer
            .as_ref()
            .expect("scene rebuild creates the vertex buffer");
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Acrolium frame command encoder"),
            });
        let width = frame
            .scissor
            .width
            .min(frame.physical_size.width.saturating_sub(frame.scissor.x));
        let height = frame
            .scissor
            .height
            .min(frame.physical_size.height.saturating_sub(frame.scissor.y));
        let viewport_scissor = ScissorRect {
            width,
            height,
            ..frame.scissor
        };
        let scene_drawn = width > 0 && height > 0 && self.vertex_count > 0;
        let viewport_overlay_drawn =
            width > 0 && height > 0 && self.viewport_overlay_vertex_count > 0;
        let selection_drawn = width > 0 && height > 0 && self.selection_vertex_count > 0;
        let viewport_feedback_drawn =
            width > 0 && height > 0 && self.viewport_feedback_vertex_count > 0;
        let opacity_composite_draw_call_count;
        if opacity_plan.target_depth > 0 {
            let (composite_draw_count, root_initialized) = self.encode_opacity_render_ops(
                &mut encoder,
                scene_view,
                capture_frame,
                frame,
                viewport_scissor,
                &opacity_plan,
            )?;
            self.encode_opacity_overlays(
                &mut encoder,
                scene_view,
                capture_frame,
                frame,
                viewport_scissor,
                OpacityOverlayDrawState {
                    root_initialized,
                    selection_drawn,
                    viewport_overlay_drawn,
                    viewport_feedback_drawn,
                },
            );
            opacity_composite_draw_call_count = composite_draw_count;
        } else {
            opacity_composite_draw_call_count = 0;
            {
                let attachments = [Some(wgpu::RenderPassColorAttachment {
                    view: scene_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color_to_wgpu(frame.clear_color)),
                        store: wgpu::StoreOp::Store,
                    },
                })];
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Acrolium scene pass"),
                    color_attachments: &attachments,
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_pipeline(scene_pipeline);
                pass.set_bind_group(0, &self.atlas_bind_group, &[]);
                pass.set_bind_group(1, &self.transform_bind_group, &[]);
                pass.set_bind_group(2, &self.clip_context_bind_group, &[]);
                pass.set_bind_group(3, &self.block_scroll_offset_bind_group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                if scene_drawn {
                    pass.set_scissor_rect(
                        viewport_scissor.x,
                        viewport_scissor.y,
                        viewport_scissor.width,
                        viewport_scissor.height,
                    );
                    let mut current_scissor = Some(viewport_scissor);
                    let mut current_viewport_fixed = false;
                    for batch in self
                        .draw_batches
                        .iter()
                        .take_while(|batch| !batch.viewport_overlay && !batch.selection_overlay)
                    {
                        if current_viewport_fixed != batch.viewport_fixed {
                            let transform = if batch.viewport_fixed {
                                &self.viewport_fixed_transform_bind_group
                            } else {
                                &self.transform_bind_group
                            };
                            pass.set_bind_group(1, transform, &[]);
                            current_viewport_fixed = batch.viewport_fixed;
                        }
                        let scissor = match batch.clip_rect {
                            Some(clip) if batch.viewport_fixed => {
                                viewport_fixed_clip_scissor(frame, viewport_scissor, clip)
                            }
                            Some(clip) => clip_scissor(frame, viewport_scissor, clip),
                            None if width > 0 && height > 0 => Some(viewport_scissor),
                            None => None,
                        };
                        let Some(scissor) = scissor else {
                            continue;
                        };
                        if current_scissor != Some(scissor) {
                            pass.set_scissor_rect(
                                scissor.x,
                                scissor.y,
                                scissor.width,
                                scissor.height,
                            );
                            current_scissor = Some(scissor);
                        }
                        let bind_group = match batch.texture {
                            BatchTexture::GlyphAtlas => &self.atlas_bind_group,
                            BatchTexture::Image(resource) => {
                                &self
                                    .image_textures
                                    .get(&resource)
                                    .expect("scene rebuild uploads referenced image textures")
                                    .bind_group
                            }
                        };
                        pass.set_bind_group(0, bind_group, &[]);
                        pass.draw(
                            batch.start_vertex..batch.start_vertex + batch.vertex_count,
                            batch.clip_instance..batch.clip_instance + 1,
                        );
                    }
                }
                if selection_drawn {
                    pass.set_bind_group(1, &self.transform_bind_group, &[]);
                    pass.set_bind_group(0, &self.atlas_bind_group, &[]);
                    pass.set_vertex_buffer(
                        0,
                        self.selection_vertex_buffer
                            .as_ref()
                            .expect("non-empty overlay allocates a vertex buffer")
                            .slice(..),
                    );
                    pass.set_scissor_rect(frame.scissor.x, frame.scissor.y, width, height);
                    let mut current_viewport_fixed = false;
                    for batch in self
                        .draw_batches
                        .iter()
                        .filter(|batch| batch.selection_overlay)
                    {
                        if current_viewport_fixed != batch.viewport_fixed {
                            let transform = if batch.viewport_fixed {
                                &self.viewport_fixed_transform_bind_group
                            } else {
                                &self.transform_bind_group
                            };
                            pass.set_bind_group(1, transform, &[]);
                            current_viewport_fixed = batch.viewport_fixed;
                        }
                        pass.draw(
                            batch.start_vertex..batch.start_vertex + batch.vertex_count,
                            batch.clip_instance..batch.clip_instance + 1,
                        );
                    }
                }
                if viewport_overlay_drawn {
                    pass.set_bind_group(1, &self.viewport_transform_bind_group, &[]);
                    pass.set_vertex_buffer(
                        0,
                        self.viewport_overlay_vertex_buffer
                            .as_ref()
                            .expect("non-empty viewport overlay allocates a vertex buffer")
                            .slice(..),
                    );
                    pass.set_scissor_rect(
                        viewport_scissor.x,
                        viewport_scissor.y,
                        viewport_scissor.width,
                        viewport_scissor.height,
                    );
                    let mut current_scissor = Some(viewport_scissor);
                    for batch in &self.viewport_overlay_draw_batches {
                        let scissor = match batch.clip_rect {
                            Some(clip) => viewport_clip_scissor(frame, viewport_scissor, clip.rect),
                            None => Some(viewport_scissor),
                        };
                        let Some(scissor) = scissor else {
                            continue;
                        };
                        if current_scissor != Some(scissor) {
                            pass.set_scissor_rect(
                                scissor.x,
                                scissor.y,
                                scissor.width,
                                scissor.height,
                            );
                            current_scissor = Some(scissor);
                        }
                        let bind_group = match batch.texture {
                            BatchTexture::GlyphAtlas => &self.atlas_bind_group,
                            BatchTexture::Image(resource) => {
                                &self
                                    .image_textures
                                    .get(&resource)
                                    .expect("scene rebuild uploads referenced image textures")
                                    .bind_group
                            }
                        };
                        pass.set_bind_group(0, bind_group, &[]);
                        pass.draw(
                            batch.start_vertex..batch.start_vertex + batch.vertex_count,
                            batch.clip_instance..batch.clip_instance + 1,
                        );
                    }
                }
                if viewport_feedback_drawn {
                    pass.set_bind_group(0, &self.atlas_bind_group, &[]);
                    pass.set_bind_group(1, &self.viewport_transform_bind_group, &[]);
                    pass.set_vertex_buffer(
                        0,
                        self.viewport_feedback_vertex_buffer
                            .as_ref()
                            .expect("non-empty feedback allocates its vertex buffer")
                            .slice(..),
                    );
                    pass.set_scissor_rect(
                        viewport_scissor.x,
                        viewport_scissor.y,
                        viewport_scissor.width,
                        viewport_scissor.height,
                    );
                    pass.draw(0..self.viewport_feedback_vertex_count, 0..1);
                }
            }
        }
        if capture_frame {
            let target = target.expect("capture frames allocate an offscreen target");
            let attachments = [Some(wgpu::RenderPassColorAttachment {
                view: &surface_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(color_to_wgpu(frame.clear_color)),
                    store: wgpu::StoreOp::Store,
                },
            })];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Acrolium presentation blit"),
                color_attachments: &attachments,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.blit_pipeline);
            pass.set_bind_group(0, &target.bind_group, &[]);
            pass.set_vertex_buffer(0, self.blit_buffer.slice(..));
            pass.draw(0..6, 0..1);
        }
        let readback = if capture_frame {
            Some(self.capture_target(frame, &mut encoder)?)
        } else {
            None
        };
        let _submission = self.queue.submit(Some(encoder.finish()));
        surface_texture.present();
        let scene_draw_call_count = if scene_drawn {
            u32::try_from(
                self.draw_batches
                    .iter()
                    .filter(|batch| !batch.selection_overlay && !batch.viewport_overlay)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        } else {
            0
        };
        self.last_frame_metrics.image_draw_call_count = if scene_drawn {
            u32::try_from(
                self.draw_batches
                    .iter()
                    .filter(|batch| matches!(batch.texture, BatchTexture::Image(_)))
                    .count(),
            )
            .unwrap_or(u32::MAX)
        } else {
            0
        };
        self.last_frame_metrics.selection_draw_call_count = if selection_drawn {
            u32::try_from(
                self.draw_batches
                    .iter()
                    .filter(|batch| batch.selection_overlay)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        } else {
            0
        };
        self.last_frame_metrics.viewport_overlay_draw_call_count = if viewport_overlay_drawn {
            u32::try_from(self.viewport_overlay_draw_batches.len()).unwrap_or(u32::MAX)
        } else {
            0
        };
        self.last_frame_metrics.viewport_feedback_draw_call_count =
            u32::from(viewport_feedback_drawn);
        self.last_frame_metrics.opacity_composite_draw_call_count =
            opacity_composite_draw_call_count;
        self.last_frame_metrics.draw_call_count = scene_draw_call_count
            .saturating_add(opacity_composite_draw_call_count)
            .saturating_add(self.last_frame_metrics.viewport_overlay_draw_call_count)
            .saturating_add(u32::from(selection_drawn))
            .saturating_add(u32::from(viewport_feedback_drawn))
            .saturating_add(u32::from(capture_frame));
        self.refresh_storage_metrics();

        if let Some(readback) = readback {
            self.capture = Some(self.finish_capture(frame, readback)?);
            self.capture_next_frame = false;
        }
        Ok(FrameStats {
            uploaded_bytes: self.last_upload_bytes,
            submission_count: 1,
            scene_generation: frame.scene_generation,
        })
    }

    fn trim_memory(&mut self) {
        self.atlas.release();
        self.font.trim_memory();
        self.clip_context_records = Vec::new();
        if self.clip_context_buffer.size() > GPU_CLIP_CONTEXT_BYTES {
            let empty_clip_context = GpuRoundedClip::zeroed();
            self.clip_context_buffer =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Acrolium rounded clip contexts"),
                        contents: bytemuck::bytes_of(&empty_clip_context),
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    });
            self.clip_context_bind_group =
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Acrolium rounded clip context bind group"),
                    layout: &self.clip_context_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.clip_context_buffer.as_entire_binding(),
                    }],
                });
        }
        self.block_scroll_offset_records = Vec::new();
        self.block_scroll_port_command_indices = Vec::new();
        self.opacity_group_render_visibility = Vec::new();
        self.hidden_opacity_outline_commands = Vec::new();
        self.opacity_outline_command_groups = Vec::new();
        self.opacity_render_ops = Vec::new();
        self.first_opacity_outline_command = usize::MAX;
        let empty_block_scroll_offset = GpuBlockScrollOffset::zeroed();
        self.block_scroll_offset_buffer =
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Acrolium block scroll offsets"),
                    contents: bytemuck::bytes_of(&empty_block_scroll_offset),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                });
        self.block_scroll_offset_bind_group =
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Acrolium block scroll offset bind group"),
                layout: &self.block_scroll_offset_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.block_scroll_offset_buffer.as_entire_binding(),
                }],
            });
        self.vertices = Vec::new();
        self.selection_vertices = Vec::new();
        self.viewport_feedback_vertices = Vec::new();
        self.viewport_overlay_vertices = Vec::new();
        self.draw_batches = Vec::new();
        self.viewport_overlay_draw_batches = Vec::new();
        self.selection_draw_batch_start = 0;
        self.image_textures.clear();
        self.image_texture_bytes = 0;
        self.vertex_count = 0;
        self.selection_vertex_count = 0;
        self.vertex_buffer = None;
        self.selection_vertex_buffer = None;
        self.viewport_feedback_vertex_buffer = None;
        self.viewport_overlay_vertex_buffer = None;
        self.viewport_overlay_vertex_count = 0;
        self.frame_target = None;
        self.frame_target_bytes = 0;
        self.opacity_targets.clear();
        self.opacity_target_bytes = 0;
        self.opacity_composite_vertex_count = 0;
        self.cached_scene_generation = None;
        self.cached_block_scroll_offset_scene_generation = None;
        self.cached_block_scroll_offset_revision = None;
        self.cached_block_scroll_offset_viewport_width = None;
        self.cached_block_scroll_offset_viewport_height = None;
        self.cached_viewport_overlay_revision = None;
        self.cached_viewport_overlay_viewport = None;
        self.cached_viewport_overlay_scale_factor = 0.0;
        self.cached_selection_overlay_revision = None;
        self.cached_selection_viewport = None;
        self.viewport_feedback_vertex_count = 0;
        self.cached_viewport_feedback_revision = None;
        self.cached_viewport_feedback_viewport = None;
        self.cached_viewport = None;
        self.cached_scale_factor = 0.0;
        self.cached_transform = None;
        self.cached_viewport_fixed_transform = None;
        self.capture = None;
        self.capture_next_frame = false;
        self.last_upload_bytes = 0;
        self.last_frame_metrics = WgpuFrameMetrics::default();
        self.update_gpu_capacity_bytes();
        self.refresh_storage_metrics();
    }
}

fn elapsed_ns(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn selection_clip_instance(clip_context_id: u32, context_count: usize) -> Option<u32> {
    if clip_context_id == acro_paint::NO_CLIP_CONTEXT_ID {
        return Some(0);
    }
    clip_context_id
        .checked_add(1)
        .filter(|instance| (*instance as usize) <= context_count)
}

fn push_selection_draw_batch(
    batches: &mut Vec<DrawBatch>,
    start_vertex: u32,
    vertex_count: u32,
    clip_instance: u32,
    viewport_fixed: bool,
) -> Result<(), WgpuRendererError> {
    if vertex_count == 0 {
        return Ok(());
    }
    if let Some(previous) = batches.last_mut() {
        if previous.selection_overlay
            && previous.clip_instance == clip_instance
            && previous.viewport_fixed == viewport_fixed
            && previous.start_vertex.checked_add(previous.vertex_count) == Some(start_vertex)
        {
            previous.vertex_count = previous
                .vertex_count
                .checked_add(vertex_count)
                .ok_or(WgpuRendererError::SceneTooLarge)?;
            return Ok(());
        }
    }
    batches.push(DrawBatch {
        texture: BatchTexture::GlyphAtlas,
        start_vertex,
        vertex_count,
        clip_rect: None,
        clip_instance,
        viewport_overlay: false,
        viewport_fixed,
        selection_overlay: true,
        command_index: usize::MAX,
        opacity_group_index: None,
        opacity_boundary_revision: 0,
        opacity_outline: false,
    });
    Ok(())
}

fn texture_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Acrolium sampled texture bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn block_scroll_offset_ndc_x(offset_x: f32, viewport_width: f32) -> Option<f32> {
    if !offset_x.is_finite() || !viewport_width.is_finite() || viewport_width <= 0.0 {
        return None;
    }
    let offset_ndc = offset_x / viewport_width * 2.0;
    offset_ndc.is_finite().then_some(offset_ndc)
}

fn block_scroll_offset_ndc_y(offset_y: f32, viewport_height: f32) -> Option<f32> {
    if !offset_y.is_finite() || !viewport_height.is_finite() || viewport_height <= 0.0 {
        return None;
    }
    let offset_ndc = offset_y * 2.0 / viewport_height;
    offset_ndc.is_finite().then_some(offset_ndc)
}

fn create_scene_pipeline(
    device: &wgpu::Device,
    texture_layout: &wgpu::BindGroupLayout,
    transform_layout: &wgpu::BindGroupLayout,
    clip_context_layout: &wgpu::BindGroupLayout,
    block_scroll_offset_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Acrolium rectangle and glyph shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Acrolium scene pipeline layout"),
        bind_group_layouts: &[
            texture_layout,
            transform_layout,
            clip_context_layout,
            block_scroll_offset_layout,
        ],
        push_constant_ranges: &[],
    });
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Acrolium retained scene pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: SCENE_ATTRIBUTES,
            }],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview: None,
        cache: None,
    })
}

fn create_blit_pipeline(
    device: &wgpu::Device,
    texture_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Acrolium presentation shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Acrolium presentation pipeline layout"),
        bind_group_layouts: &[texture_layout],
        push_constant_ranges: &[],
    });
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Acrolium surface presentation pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<BlitVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: BLIT_ATTRIBUTES,
            }],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview: None,
        cache: None,
    })
}

fn create_opacity_composite_pipeline(
    device: &wgpu::Device,
    texture_layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Acrolium opacity group composite shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("opacity_composite.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Acrolium opacity group composite pipeline layout"),
        bind_group_layouts: &[texture_layout],
        push_constant_ranges: &[],
    });
    let targets = [Some(wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Acrolium opacity group composite pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<OpacityCompositeVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: OPACITY_COMPOSITE_ATTRIBUTES,
            }],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview: None,
        cache: None,
    })
}

fn opacity_composite_vertices(opacity: f32) -> [OpacityCompositeVertex; 6] {
    let vertex = |position, uv| OpacityCompositeVertex {
        position,
        uv,
        opacity,
    };
    [
        vertex([-1.0, 1.0], [0.0, 0.0]),
        vertex([-1.0, -1.0], [0.0, 1.0]),
        vertex([1.0, 1.0], [1.0, 0.0]),
        vertex([1.0, 1.0], [1.0, 0.0]),
        vertex([-1.0, -1.0], [0.0, 1.0]),
        vertex([1.0, -1.0], [1.0, 1.0]),
    ]
}

fn fill_opacity_composite_vertices(
    groups: &[PaintOpacityGroup],
    group_target_depths: &[usize],
    vertices: &mut [OpacityCompositeVertex],
    vertex_offsets: &mut [u32],
) -> Result<usize, WgpuRendererError> {
    if groups.len() != group_target_depths.len()
        || groups.len() != vertex_offsets.len()
        || groups.len() > MAX_OPACITY_GROUPS
        || vertices.len() < groups.len().saturating_mul(6)
    {
        return Err(WgpuRendererError::InvalidOpacityGroup);
    }
    vertex_offsets.fill(NO_OPACITY_COMPOSITE_VERTEX);
    let mut vertex_count = 0usize;
    for (group_index, group) in groups.iter().enumerate() {
        if group_target_depths[group_index] == 0 {
            continue;
        }
        let vertex_end = vertex_count
            .checked_add(6)
            .filter(|&end| end <= vertices.len())
            .ok_or(WgpuRendererError::SceneTooLarge)?;
        vertex_offsets[group_index] =
            u32::try_from(vertex_count).map_err(|_| WgpuRendererError::SceneTooLarge)?;
        vertices[vertex_count..vertex_end]
            .copy_from_slice(&opacity_composite_vertices(group.opacity));
        vertex_count = vertex_end;
    }
    Ok(vertex_count)
}

fn append_quad(
    vertices: &mut Vec<Vertex>,
    rect: Rect,
    uv: [f32; 4],
    color: Color,
    texture_kind: f32,
    viewport: Size,
) -> bool {
    append_quad_with_linear_color(
        vertices,
        rect,
        uv,
        color_to_linear_array(color),
        texture_kind,
        viewport,
    )
}

fn append_quad_with_linear_color(
    vertices: &mut Vec<Vertex>,
    rect: Rect,
    uv: [f32; 4],
    color: [f32; 4],
    texture_kind: f32,
    viewport: Size,
) -> bool {
    if !rect.origin.x.is_finite()
        || !rect.origin.y.is_finite()
        || !rect.size.width.is_finite()
        || !rect.size.height.is_finite()
        || rect.size.width <= 0.0
        || rect.size.height <= 0.0
        || viewport.width <= 0.0
        || viewport.height <= 0.0
    {
        return true;
    }
    if vertices.len().saturating_add(6) > MAX_RENDER_VERTICES {
        return false;
    }
    let x0 = rect.origin.x;
    let y0 = rect.origin.y;
    let x1 = x0 + rect.size.width;
    let y1 = y0 + rect.size.height;
    let position = |x: f32, y: f32| {
        [
            x * 2.0 / viewport.width - 1.0,
            1.0 - y * 2.0 / viewport.height,
        ]
    };
    let [u0, v0, u1, v1] = uv;
    let tl = Vertex {
        position: position(x0, y0),
        uv: [u0, v0],
        color,
        texture_kind,
        scroll_port_index: NO_BLOCK_SCROLL_PORT,
    };
    let bl = Vertex {
        position: position(x0, y1),
        uv: [u0, v1],
        color,
        texture_kind,
        scroll_port_index: NO_BLOCK_SCROLL_PORT,
    };
    let tr = Vertex {
        position: position(x1, y0),
        uv: [u1, v0],
        color,
        texture_kind,
        scroll_port_index: NO_BLOCK_SCROLL_PORT,
    };
    let br = Vertex {
        position: position(x1, y1),
        uv: [u1, v1],
        color,
        texture_kind,
        scroll_port_index: NO_BLOCK_SCROLL_PORT,
    };
    vertices.extend_from_slice(&[tl, bl, tr, tr, bl, br]);
    true
}

fn append_rounded_fill(
    vertices: &mut Vec<Vertex>,
    rounded_rect: RoundedRect,
    color: Color,
    scale_factor: f32,
    viewport: Size,
) -> bool {
    append_rounded_fill_with_limit(
        vertices,
        rounded_rect,
        color,
        scale_factor,
        viewport,
        MAX_RENDER_VERTICES,
    )
}

fn append_rounded_fill_with_limit(
    vertices: &mut Vec<Vertex>,
    rounded_rect: RoundedRect,
    color: Color,
    scale_factor: f32,
    viewport: Size,
    vertex_limit: usize,
) -> bool {
    if !renderable_rounded_rect(rounded_rect, scale_factor, viewport) {
        return true;
    }
    let rounded_rect = RoundedRect::normalized(
        rounded_rect.rect,
        [
            rounded_rect.top_left,
            rounded_rect.top_right,
            rounded_rect.bottom_right,
            rounded_rect.bottom_left,
        ],
    );
    let segments = rounded_segments(rounded_rect, scale_factor);
    let mut points = [Point::default(); MAX_ROUNDED_OUTLINE_POINTS];
    let point_count = rounded_outline(rounded_rect, segments, &mut points);
    let Some(required_vertices) = point_count.checked_mul(3) else {
        return true;
    };
    if vertices.len().saturating_add(required_vertices) > vertex_limit {
        return false;
    }

    let center = Point::new(
        rounded_rect.rect.origin.x + rounded_rect.rect.size.width * 0.5,
        rounded_rect.rect.origin.y + rounded_rect.rect.size.height * 0.5,
    );
    let linear_color = color_to_linear_array(color);
    for index in 0..point_count {
        append_rounded_triangle(
            vertices,
            center,
            points[index],
            points[(index + 1) % point_count],
            linear_color,
            viewport,
        );
    }
    true
}

fn append_rounded_border(
    vertices: &mut Vec<Vertex>,
    outer: RoundedRect,
    inner: RoundedRect,
    solid_sides: [bool; 4],
    colors: [Color; 4],
    scale_factor: f32,
    viewport: Size,
) -> bool {
    if !renderable_rounded_rect(outer, scale_factor, viewport)
        || !inner.rect.size.width.is_finite()
        || !inner.rect.size.height.is_finite()
        || !inner.rect.origin.x.is_finite()
        || !inner.rect.origin.y.is_finite()
    {
        return true;
    }
    let outer = RoundedRect::normalized(
        outer.rect,
        [
            outer.top_left,
            outer.top_right,
            outer.bottom_right,
            outer.bottom_left,
        ],
    );
    let inner = RoundedRect::normalized(
        inner.rect,
        [
            inner.top_left,
            inner.top_right,
            inner.bottom_right,
            inner.bottom_left,
        ],
    );
    let segments = rounded_segments(outer, scale_factor);
    let mut outer_points = [Point::default(); MAX_ROUNDED_OUTLINE_POINTS];
    let mut inner_points = [Point::default(); MAX_ROUNDED_OUTLINE_POINTS];
    let outer_count = rounded_outline(outer, segments, &mut outer_points);
    let inner_count = rounded_outline(inner, segments, &mut inner_points);
    if outer_count != inner_count {
        return true;
    }
    let solid_segment_count = (0..outer_count)
        .filter(|&index| solid_sides[rounded_border_side(index, segments)])
        .count();
    let Some(required_vertices) = solid_segment_count.checked_mul(6) else {
        return false;
    };
    if vertices.len().saturating_add(required_vertices) > MAX_RENDER_VERTICES {
        return false;
    }

    let linear_colors = colors.map(color_to_linear_array);
    for index in 0..outer_count {
        let side = rounded_border_side(index, segments);
        if !solid_sides[side] {
            continue;
        }
        let next = (index + 1) % outer_count;
        append_rounded_triangle(
            vertices,
            outer_points[index],
            outer_points[next],
            inner_points[next],
            linear_colors[side],
            viewport,
        );
        append_rounded_triangle(
            vertices,
            outer_points[index],
            inner_points[next],
            inner_points[index],
            linear_colors[side],
            viewport,
        );
    }
    true
}

fn rounded_segments(rounded_rect: RoundedRect, scale_factor: f32) -> usize {
    let maximum_radius = [
        rounded_rect.top_left,
        rounded_rect.top_right,
        rounded_rect.bottom_right,
        rounded_rect.bottom_left,
    ]
    .into_iter()
    .map(|radius| radius.x.max(radius.y))
    .fold(0.0_f32, f32::max);
    (1.12 * (maximum_radius * scale_factor).sqrt())
        .ceil()
        .clamp(1.0, MAX_ROUNDED_SEGMENTS_PER_CORNER as f32) as usize
}

fn rounded_outline(
    rounded_rect: RoundedRect,
    segments: usize,
    points: &mut [Point; MAX_ROUNDED_OUTLINE_POINTS],
) -> usize {
    let rect = rounded_rect.rect;
    let x = rect.origin.x;
    let y = rect.origin.y;
    let right = x + rect.size.width;
    let bottom = y + rect.size.height;
    let mut count = 0;
    points[count] = Point::new(x + rounded_rect.top_left.x, y);
    count += 1;

    let arcs = [
        (
            rounded_rect.top_right,
            right - rounded_rect.top_right.x,
            y + rounded_rect.top_right.y,
            -std::f32::consts::FRAC_PI_2,
            0.0,
            segments,
        ),
        (
            rounded_rect.bottom_right,
            right - rounded_rect.bottom_right.x,
            bottom - rounded_rect.bottom_right.y,
            0.0,
            std::f32::consts::FRAC_PI_2,
            segments,
        ),
        (
            rounded_rect.bottom_left,
            x + rounded_rect.bottom_left.x,
            bottom - rounded_rect.bottom_left.y,
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
            segments,
        ),
        (
            rounded_rect.top_left,
            x + rounded_rect.top_left.x,
            y + rounded_rect.top_left.y,
            std::f32::consts::PI,
            3.0 * std::f32::consts::FRAC_PI_2,
            segments.saturating_sub(1),
        ),
    ];
    for (radius, center_x, center_y, start_angle, end_angle, last_step) in arcs {
        for step in 0..=last_step {
            let angle = start_angle + (end_angle - start_angle) * step as f32 / segments as f32;
            points[count] = Point::new(
                center_x + radius.x * angle.cos(),
                center_y + radius.y * angle.sin(),
            );
            count += 1;
        }
    }
    count
}

fn rounded_border_side(segment: usize, segments: usize) -> usize {
    let first_half = |position: usize| position * 2 < segments;
    if segment == 0 {
        0
    } else if segment <= segments {
        if first_half(segment - 1) { 0 } else { 1 }
    } else if segment == segments + 1 {
        1
    } else if segment <= 2 * segments + 1 {
        if first_half(segment - segments - 2) {
            1
        } else {
            2
        }
    } else if segment == 2 * segments + 2 {
        2
    } else if segment <= 3 * segments + 2 {
        if first_half(segment - 2 * segments - 3) {
            2
        } else {
            3
        }
    } else if segment == 3 * segments + 3 || first_half(segment - 3 * segments - 4) {
        3
    } else {
        0
    }
}

fn renderable_rounded_rect(rounded_rect: RoundedRect, scale_factor: f32, viewport: Size) -> bool {
    rounded_rect.rect.origin.x.is_finite()
        && rounded_rect.rect.origin.y.is_finite()
        && rounded_rect.rect.size.width.is_finite()
        && rounded_rect.rect.size.height.is_finite()
        && (rounded_rect.rect.origin.x + rounded_rect.rect.size.width).is_finite()
        && (rounded_rect.rect.origin.y + rounded_rect.rect.size.height).is_finite()
        && rounded_rect.rect.size.width > 0.0
        && rounded_rect.rect.size.height > 0.0
        && scale_factor.is_finite()
        && scale_factor > 0.0
        && viewport.width.is_finite()
        && viewport.height.is_finite()
        && viewport.width > 0.0
        && viewport.height > 0.0
}

fn append_rounded_triangle(
    vertices: &mut Vec<Vertex>,
    first: Point,
    second: Point,
    third: Point,
    color: [f32; 4],
    viewport: Size,
) {
    let position = |point: Point| {
        [
            point.x * 2.0 / viewport.width - 1.0,
            1.0 - point.y * 2.0 / viewport.height,
        ]
    };
    vertices.extend_from_slice(&[
        Vertex {
            position: position(first),
            uv: [0.0; 2],
            color,
            texture_kind: 0.0,
            scroll_port_index: NO_BLOCK_SCROLL_PORT,
        },
        Vertex {
            position: position(second),
            uv: [0.0; 2],
            color,
            texture_kind: 0.0,
            scroll_port_index: NO_BLOCK_SCROLL_PORT,
        },
        Vertex {
            position: position(third),
            uv: [0.0; 2],
            color,
            texture_kind: 0.0,
            scroll_port_index: NO_BLOCK_SCROLL_PORT,
        },
    ]);
}

fn color_to_wgpu(color: Color) -> wgpu::Color {
    wgpu::Color {
        r: f64::from(srgb_channel_to_linear(color.r)),
        g: f64::from(srgb_channel_to_linear(color.g)),
        b: f64::from(srgb_channel_to_linear(color.b)),
        a: color.a as f64 / 255.0,
    }
}

fn color_to_linear_array(color: Color) -> [f32; 4] {
    [
        srgb_channel_to_linear(color.r),
        srgb_channel_to_linear(color.g),
        srgb_channel_to_linear(color.b),
        color.a as f32 / 255.0,
    ]
}

fn srgb_channel_to_linear(channel: u8) -> f32 {
    let srgb = f32::from(channel) / 255.0;
    if srgb <= 0.04045 {
        srgb / 12.92
    } else {
        ((srgb + 0.055) / 1.055).powf(2.4)
    }
}

fn clip_scissor(
    frame: FrameDescriptor,
    viewport_scissor: ScissorRect,
    clip: AxisClip,
) -> Option<ScissorRect> {
    let viewport_width = frame.logical_viewport.width;
    let viewport_height = frame.logical_viewport.height;
    let rect = clip.rect;
    if !frame.scale_factor.is_finite()
        || frame.scale_factor <= 0.0
        || !viewport_width.is_finite()
        || viewport_width <= 0.0
        || !viewport_height.is_finite()
        || viewport_height <= 0.0
        || frame.physical_size.width == 0
        || frame.physical_size.height == 0
        || (clip.axes.x
            && (!rect.origin.x.is_finite()
                || !rect.size.width.is_finite()
                || rect.size.width <= 0.0
                || !(rect.origin.x + rect.size.width).is_finite()))
        || (clip.axes.y
            && (!rect.origin.y.is_finite()
                || !rect.size.height.is_finite()
                || rect.size.height <= 0.0
                || !(rect.origin.y + rect.size.height).is_finite()))
        || viewport_scissor.width == 0
        || viewport_scissor.height == 0
    {
        return None;
    }
    let scroll_x = if frame.scroll_offset.x.is_finite() {
        frame.scroll_offset.x
    } else {
        0.0
    };
    let scroll_y = if frame.scroll_offset.y.is_finite() {
        frame.scroll_offset.y
    } else {
        0.0
    };
    let origin_x = if frame.document_origin.x.is_finite() {
        frame.document_origin.x
    } else {
        0.0
    };
    let origin_y = if frame.document_origin.y.is_finite() {
        frame.document_origin.y
    } else {
        0.0
    };
    let base_left = f64::from(viewport_scissor.x);
    let base_top = f64::from(viewport_scissor.y);
    let base_right = f64::from(
        viewport_scissor
            .x
            .saturating_add(viewport_scissor.width)
            .min(frame.physical_size.width),
    );
    let base_bottom = f64::from(
        viewport_scissor
            .y
            .saturating_add(viewport_scissor.height)
            .min(frame.physical_size.height),
    );
    let scale_x = f64::from(frame.physical_size.width) / f64::from(viewport_width);
    let scale_y = f64::from(frame.physical_size.height) / f64::from(viewport_height);
    let page_zoom = f64::from(frame.normalized_page_zoom());
    let project_x = |value: f32| {
        (base_left
            + (f64::from(origin_x) + (f64::from(value) - f64::from(scroll_x)) * page_zoom)
                * scale_x
            - 0.5)
            .ceil()
            .clamp(base_left, base_right)
    };
    let project_y = |value: f32| {
        (base_top
            + (f64::from(origin_y) + (f64::from(value) - f64::from(scroll_y)) * page_zoom)
                * scale_y
            - 0.5)
            .ceil()
            .clamp(base_top, base_bottom)
    };
    let (left, right) = if clip.axes.x {
        (
            project_x(rect.origin.x),
            project_x(rect.origin.x + rect.size.width),
        )
    } else {
        (base_left, base_right)
    };
    let (top, bottom) = if clip.axes.y {
        (
            project_y(rect.origin.y),
            project_y(rect.origin.y + rect.size.height),
        )
    } else {
        (base_top, base_bottom)
    };
    if right <= left || bottom <= top {
        return None;
    }
    Some(ScissorRect {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

fn viewport_clip_scissor(
    frame: FrameDescriptor,
    viewport_scissor: ScissorRect,
    clip: Rect,
) -> Option<ScissorRect> {
    let viewport_width = frame.logical_viewport.width;
    let viewport_height = frame.logical_viewport.height;
    if !frame.scale_factor.is_finite()
        || frame.scale_factor <= 0.0
        || !viewport_width.is_finite()
        || viewport_width <= 0.0
        || !viewport_height.is_finite()
        || viewport_height <= 0.0
        || frame.physical_size.width == 0
        || frame.physical_size.height == 0
        || !clip.origin.x.is_finite()
        || !clip.origin.y.is_finite()
        || !clip.size.width.is_finite()
        || !clip.size.height.is_finite()
        || clip.size.width <= 0.0
        || clip.size.height <= 0.0
        || viewport_scissor.width == 0
        || viewport_scissor.height == 0
    {
        return None;
    }
    let base_left = f64::from(viewport_scissor.x);
    let base_top = f64::from(viewport_scissor.y);
    let base_right = f64::from(
        viewport_scissor
            .x
            .saturating_add(viewport_scissor.width)
            .min(frame.physical_size.width),
    );
    let base_bottom = f64::from(
        viewport_scissor
            .y
            .saturating_add(viewport_scissor.height)
            .min(frame.physical_size.height),
    );
    let scale_x = f64::from(frame.physical_size.width) / f64::from(viewport_width);
    let scale_y = f64::from(frame.physical_size.height) / f64::from(viewport_height);
    let left = (base_left + f64::from(clip.origin.x) * scale_x - 0.5)
        .ceil()
        .clamp(base_left, base_right);
    let top = (base_top + f64::from(clip.origin.y) * scale_y - 0.5)
        .ceil()
        .clamp(base_top, base_bottom);
    let right = (base_left + (f64::from(clip.origin.x) + f64::from(clip.size.width)) * scale_x
        - 0.5)
        .ceil()
        .clamp(base_left, base_right);
    let bottom = (base_top + (f64::from(clip.origin.y) + f64::from(clip.size.height)) * scale_y
        - 0.5)
        .ceil()
        .clamp(base_top, base_bottom);
    if right <= left || bottom <= top {
        return None;
    }
    Some(ScissorRect {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

fn scene_transform(frame: FrameDescriptor) -> SceneTransform {
    let width = frame.logical_viewport.width;
    let height = frame.logical_viewport.height;
    let scroll_x = if frame.scroll_offset.x.is_finite() {
        frame.scroll_offset.x
    } else {
        0.0
    };
    let scroll_y = if frame.scroll_offset.y.is_finite() {
        frame.scroll_offset.y
    } else {
        0.0
    };
    let origin_x = if frame.document_origin.x.is_finite() {
        frame.document_origin.x
    } else {
        0.0
    };
    let origin_y = if frame.document_origin.y.is_finite() {
        frame.document_origin.y
    } else {
        0.0
    };
    let page_zoom = frame.normalized_page_zoom();
    let x = if width.is_finite() && width > 0.0 {
        2.0 * (origin_x - scroll_x * page_zoom) / width + (page_zoom - 1.0)
    } else {
        0.0
    };
    let y = if height.is_finite() && height > 0.0 {
        2.0 * (scroll_y * page_zoom - origin_y) / height + (1.0 - page_zoom)
    } else {
        0.0
    };
    SceneTransform {
        offset: [x, y],
        scale: [page_zoom; 2],
    }
}

fn viewport_fixed_scene_transform(frame: FrameDescriptor) -> SceneTransform {
    scene_transform(FrameDescriptor {
        scroll_offset: Point::default(),
        ..frame
    })
}

fn viewport_fixed_clip_scissor(
    frame: FrameDescriptor,
    viewport_scissor: ScissorRect,
    clip: AxisClip,
) -> Option<ScissorRect> {
    clip_scissor(
        FrameDescriptor {
            scroll_offset: Point::default(),
            ..frame
        },
        viewport_scissor,
        clip,
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use acro_foundation::NodeId;
    use acro_geometry::{AxisClip, ClipAxes, CornerRadius, Point, Rect, RoundedRect, Size};
    use acro_gpu::{FrameDescriptor, ScissorRect};
    use acro_image::{ImageResourceId, ImageResources, ImageResourcesBuilder};
    use acro_paint::{DisplayCommand, DisplayList, PaintOpacityGroup, PaintOpacityOutlineCommand};
    use acro_scene::Scene;
    use acro_style::Color;
    use bytemuck::Zeroable;

    use super::{
        BatchTexture, DrawBatch, GPU_BLOCK_SCROLL_OFFSET_BYTES, GPU_CLIP_CONTEXT_BYTES,
        GpuBlockScrollOffset, GpuRoundedClip, MAX_CLIP_CONTEXT_BUFFER_BYTES,
        MAX_OPACITY_GROUP_DEPTH, MAX_OPACITY_GROUPS, MAX_OPACITY_TARGET_BYTES,
        MAX_RENDER_VERTEX_BYTES, MAX_RENDER_VERTICES, MAX_ROUNDED_OUTLINE_POINTS,
        NO_OPACITY_COMPOSITE_VERTEX, OpacityCommandVisibility, OpacityRenderOp, OpacityTargetPlan,
        SceneTransform, WgpuRendererError, append_quad, append_rounded_border, append_rounded_fill,
        append_rounded_fill_with_limit, block_scroll_offset_ndc_x, block_scroll_offset_ndc_y,
        build_opacity_render_ops, clip_scissor, color_to_linear_array, color_to_wgpu,
        fill_hidden_opacity_outline_commands, fill_opacity_composite_vertices,
        fill_opacity_group_render_visibility, image_texture_plan, next_vertex_buffer_capacity,
        opacity_target_plan, push_selection_draw_batch, rounded_border_side, rounded_outline,
        rounded_segments, scene_transform, selection_clip_instance, viewport_clip_scissor,
        viewport_fixed_clip_scissor, viewport_fixed_scene_transform,
    };
    use acro_platform::PhysicalSize;

    fn image_display_list(resource: ImageResourceId, images: ImageResources) -> DisplayList {
        DisplayList {
            commands: vec![DisplayCommand::DrawImage {
                resource,
                rect: Rect::new(0.0, 0.0, 32.0, 16.0),
                uv_rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            }],
            image_resources: images,
            ..DisplayList::default()
        }
    }

    fn opacity_group(
        index: usize,
        parent_group: Option<u32>,
        start_order: u32,
        end_order: u32,
        opacity: f32,
        command_start: usize,
        command_end: usize,
    ) -> PaintOpacityGroup {
        PaintOpacityGroup {
            node: NodeId::from_index(index).expect("test node ID fits"),
            parent_group,
            start_order,
            end_order,
            opacity,
            command_start,
            command_end,
            outline_command_start: 0,
            outline_command_end: 0,
        }
    }

    fn opacity_depth_array(depths: &[usize]) -> [usize; MAX_OPACITY_GROUPS] {
        let mut result = [0; MAX_OPACITY_GROUPS];
        result[..depths.len()].copy_from_slice(depths);
        result
    }

    fn opacity_batch(
        command_index: usize,
        opacity_group_index: Option<usize>,
        opacity_outline: bool,
    ) -> DrawBatch {
        DrawBatch {
            texture: BatchTexture::GlyphAtlas,
            clip_rect: None,
            start_vertex: 0,
            vertex_count: 6,
            clip_instance: 0,
            viewport_overlay: false,
            viewport_fixed: false,
            selection_overlay: false,
            command_index,
            opacity_group_index,
            opacity_boundary_revision: 0,
            opacity_outline,
        }
    }

    fn opacity_scene(
        groups: Vec<PaintOpacityGroup>,
        opacity_outlines: Vec<PaintOpacityOutlineCommand>,
        commands: Vec<DisplayCommand>,
    ) -> Scene {
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            commands,
            opacity_groups: groups,
            opacity_outline_commands: opacity_outlines,
            ..DisplayList::default()
        });
        scene
    }

    fn fill_command() -> DisplayCommand {
        DisplayCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            color: Color::WHITE,
        }
    }

    #[test]
    fn opacity_preflight_computes_nested_target_depth_and_checked_bytes() {
        let commands = vec![fill_command()];
        let groups = (0..MAX_OPACITY_GROUP_DEPTH)
            .map(|index| {
                opacity_group(
                    index,
                    index.checked_sub(1).map(|parent| parent as u32),
                    0,
                    10,
                    0.5,
                    0,
                    1,
                )
            })
            .collect();
        let scene = opacity_scene(groups, Vec::new(), commands.clone());
        assert_eq!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 2048,
                    height: 2048,
                },
                8192,
            )
            .unwrap(),
            OpacityTargetPlan {
                group_count: MAX_OPACITY_GROUP_DEPTH,
                target_depth: MAX_OPACITY_GROUP_DEPTH,
                target_bytes: MAX_OPACITY_TARGET_BYTES,
                group_target_depths: opacity_depth_array(
                    &(1..=MAX_OPACITY_GROUP_DEPTH).collect::<Vec<_>>(),
                ),
            }
        );

        let too_deep = (0..=MAX_OPACITY_GROUP_DEPTH)
            .map(|index| {
                opacity_group(
                    index,
                    index.checked_sub(1).map(|parent| parent as u32),
                    0,
                    10,
                    0.5,
                    0,
                    1,
                )
            })
            .collect();
        let scene = opacity_scene(too_deep, Vec::new(), commands);
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::OpacityGroupDepthExceeded)
        ));
    }

    #[test]
    fn opacity_preflight_enforces_group_count_dimensions_and_target_budget() {
        let groups = (0..MAX_OPACITY_GROUPS)
            .map(|index| {
                opacity_group(
                    index,
                    None,
                    (index * 2) as u32,
                    (index * 2 + 1) as u32,
                    0.5,
                    0,
                    0,
                )
            })
            .collect();
        let scene = opacity_scene(groups, Vec::new(), Vec::new());
        assert_eq!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            )
            .unwrap()
            .group_count,
            MAX_OPACITY_GROUPS
        );

        let groups = (0..=MAX_OPACITY_GROUPS)
            .map(|index| {
                opacity_group(
                    index,
                    None,
                    (index * 2) as u32,
                    (index * 2 + 1) as u32,
                    0.5,
                    0,
                    0,
                )
            })
            .collect();
        let scene = opacity_scene(groups, Vec::new(), Vec::new());
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::OpacityGroupLimitExceeded)
        ));

        let scene = opacity_scene(
            vec![opacity_group(0, None, 0, 1, 0.5, 0, 1)],
            Vec::new(),
            vec![fill_command()],
        );
        assert_eq!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 4096,
                    height: 4096,
                },
                8192,
            )
            .unwrap()
            .target_bytes,
            MAX_OPACITY_TARGET_BYTES
        );
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 4097,
                    height: 4096,
                },
                8192,
            ),
            Err(WgpuRendererError::OpacityTargetBudgetExceeded)
        ));

        let empty_scene = opacity_scene(
            vec![opacity_group(0, None, 0, 1, 0.5, 0, 0)],
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(
            opacity_target_plan(
                &empty_scene,
                PhysicalSize {
                    width: u32::MAX,
                    height: u32::MAX,
                },
                1,
            )
            .unwrap(),
            OpacityTargetPlan {
                group_count: 1,
                target_depth: 0,
                target_bytes: 0,
                group_target_depths: opacity_depth_array(&[0]),
            }
        );
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 8193,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::OpacityTargetDimensionExceeded)
        ));
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: u32::MAX,
                    height: u32::MAX,
                },
                u32::MAX,
            ),
            Err(WgpuRendererError::OpacityTargetBudgetExceeded)
        ));
    }

    #[test]
    fn opacity_preflight_skips_targets_below_zero_opacity_ancestors() {
        let scene = opacity_scene(
            vec![
                opacity_group(0, None, 0, 4, 0.0, 0, 1),
                opacity_group(1, Some(0), 1, 3, 0.5, 0, 1),
            ],
            Vec::new(),
            vec![fill_command()],
        );
        assert_eq!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: u32::MAX,
                    height: u32::MAX,
                },
                1,
            )
            .unwrap(),
            OpacityTargetPlan {
                group_count: 2,
                target_depth: 0,
                target_bytes: 0,
                group_target_depths: opacity_depth_array(&[0, 0]),
            }
        );

        let invisible_subtree = opacity_scene(
            vec![
                opacity_group(0, None, 0, 4, 0.5, 0, 1),
                opacity_group(1, Some(0), 1, 3, 0.0, 0, 1),
            ],
            Vec::new(),
            vec![fill_command()],
        );
        assert_eq!(
            opacity_target_plan(
                &invisible_subtree,
                PhysicalSize {
                    width: u32::MAX,
                    height: u32::MAX,
                },
                1,
            )
            .unwrap(),
            OpacityTargetPlan {
                group_count: 2,
                target_depth: 0,
                target_bytes: 0,
                group_target_depths: opacity_depth_array(&[0, 0]),
            }
        );
    }

    #[test]
    fn opacity_composite_vertices_skip_groups_without_visible_targets() {
        let hidden_scene = opacity_scene(
            vec![opacity_group(0, None, 0, 1, 0.0, 0, 1)],
            Vec::new(),
            vec![fill_command()],
        );
        let hidden_plan = opacity_target_plan(
            &hidden_scene,
            PhysicalSize {
                width: 16,
                height: 16,
            },
            8192,
        )
        .unwrap();
        let mut vertices = [super::OpacityCompositeVertex::zeroed(); MAX_OPACITY_GROUPS * 6];
        let mut offsets = [NO_OPACITY_COMPOSITE_VERTEX; 1];
        assert_eq!(
            fill_opacity_composite_vertices(
                hidden_scene.opacity_groups(),
                &hidden_plan.group_target_depths[..hidden_plan.group_count],
                &mut vertices,
                &mut offsets,
            )
            .unwrap(),
            0
        );
        assert_eq!(offsets, [NO_OPACITY_COMPOSITE_VERTEX]);

        let mixed_scene = opacity_scene(
            vec![
                opacity_group(0, None, 0, 1, 0.0, 0, 1),
                opacity_group(1, None, 2, 3, 0.5, 1, 2),
            ],
            Vec::new(),
            vec![fill_command(), fill_command()],
        );
        let mixed_plan = opacity_target_plan(
            &mixed_scene,
            PhysicalSize {
                width: 16,
                height: 16,
            },
            8192,
        )
        .unwrap();
        let mut offsets = [NO_OPACITY_COMPOSITE_VERTEX; 2];
        assert_eq!(
            fill_opacity_composite_vertices(
                mixed_scene.opacity_groups(),
                &mixed_plan.group_target_depths[..mixed_plan.group_count],
                &mut vertices,
                &mut offsets,
            )
            .unwrap(),
            6
        );
        assert_eq!(offsets, [NO_OPACITY_COMPOSITE_VERTEX, 0]);
    }

    #[test]
    fn opacity_render_ops_close_nested_groups_before_their_parent_outlines() {
        let groups = vec![
            PaintOpacityGroup {
                outline_command_start: 0,
                outline_command_end: 1,
                ..opacity_group(0, None, 0, 3, 0.5, 0, 2)
            },
            PaintOpacityGroup {
                outline_command_start: 1,
                outline_command_end: 2,
                ..opacity_group(1, Some(0), 1, 2, 0.5, 1, 2)
            },
        ];
        let batches = vec![
            opacity_batch(0, Some(0), false),
            opacity_batch(1, Some(1), false),
            opacity_batch(2, Some(0), true),
            opacity_batch(3, Some(1), true),
        ];
        let mut ops = Vec::new();

        build_opacity_render_ops(&groups, &[1, 2], &batches, 4, &mut ops).unwrap();

        assert_eq!(
            ops,
            [
                OpacityRenderOp::BeginGroup(0),
                OpacityRenderOp::DrawBatch(0),
                OpacityRenderOp::BeginGroup(1),
                OpacityRenderOp::DrawBatch(1),
                OpacityRenderOp::DrawBatch(3),
                OpacityRenderOp::EndGroup(1),
                OpacityRenderOp::DrawBatch(2),
                OpacityRenderOp::EndGroup(0),
            ]
        );
    }

    #[test]
    fn opacity_preflight_rejects_invalid_ranges_and_outline_ownership() {
        let scene = opacity_scene(
            vec![opacity_group(0, None, 0, 1, 0.5, 0, 2)],
            Vec::new(),
            vec![fill_command()],
        );
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::InvalidOpacityGroup)
        ));

        let scene = opacity_scene(
            vec![PaintOpacityGroup {
                outline_command_end: 1,
                ..opacity_group(0, None, 0, 1, 0.5, 0, 1)
            }],
            vec![PaintOpacityOutlineCommand {
                group_index: 1,
                command_index: 0,
                clip_rect: None,
                clip_context_id: None,
            }],
            vec![fill_command()],
        );
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::InvalidOpacityGroup)
        ));

        let scene = opacity_scene(
            vec![PaintOpacityGroup {
                outline_command_end: 1,
                ..opacity_group(0, None, 0, 1, 0.5, 0, 1)
            }],
            vec![PaintOpacityOutlineCommand {
                group_index: 0,
                command_index: 0,
                clip_rect: None,
                clip_context_id: None,
            }],
            vec![fill_command()],
        );
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::InvalidOpacityGroup)
        ));

        let scene = opacity_scene(
            vec![PaintOpacityGroup {
                outline_command_end: 1,
                ..opacity_group(0, None, 0, 1, 0.5, 0, 1)
            }],
            vec![PaintOpacityOutlineCommand {
                group_index: 0,
                command_index: 1,
                clip_rect: None,
                clip_context_id: None,
            }],
            vec![fill_command(), fill_command()],
        );
        assert!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            )
            .is_ok()
        );

        let scene = opacity_scene(
            Vec::new(),
            vec![PaintOpacityOutlineCommand {
                group_index: 0,
                command_index: 0,
                clip_rect: None,
                clip_context_id: None,
            }],
            vec![fill_command()],
        );
        assert!(matches!(
            opacity_target_plan(
                &scene,
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                8192,
            ),
            Err(WgpuRendererError::InvalidOpacityGroup)
        ));
    }

    #[test]
    fn opacity_command_visibility_suppresses_nested_zero_groups_and_restores_siblings() {
        let groups = [
            opacity_group(0, None, 0, 10, 0.5, 0, 5),
            opacity_group(1, Some(0), 1, 5, 0.0, 1, 3),
            opacity_group(2, Some(1), 2, 4, 0.25, 2, 3),
            opacity_group(3, Some(0), 5, 8, 0.4, 3, 4),
        ];
        let mut visibility = OpacityCommandVisibility::new(&groups);
        assert!(visibility.command_is_visible(0));
        assert!(!visibility.command_is_visible(1));
        assert!(!visibility.command_is_visible(2));
        assert!(visibility.command_is_visible(3));
        assert!(visibility.command_is_visible(4));
        assert!(visibility.command_is_visible(5));
    }

    #[test]
    fn opacity_outline_visibility_inherits_zero_ancestors() {
        let groups = vec![
            PaintOpacityGroup {
                outline_command_start: 0,
                outline_command_end: 1,
                ..opacity_group(0, None, 0, 4, 0.0, 0, 1)
            },
            PaintOpacityGroup {
                outline_command_start: 1,
                outline_command_end: 2,
                ..opacity_group(1, Some(0), 1, 3, 0.5, 0, 1)
            },
            PaintOpacityGroup {
                outline_command_start: 2,
                outline_command_end: 3,
                ..opacity_group(2, None, 4, 6, 0.5, 1, 2)
            },
        ];
        let scene = opacity_scene(
            groups,
            vec![
                PaintOpacityOutlineCommand {
                    group_index: 0,
                    command_index: 0,
                    clip_rect: None,
                    clip_context_id: None,
                },
                PaintOpacityOutlineCommand {
                    group_index: 1,
                    command_index: 1,
                    clip_rect: None,
                    clip_context_id: None,
                },
                PaintOpacityOutlineCommand {
                    group_index: 2,
                    command_index: 2,
                    clip_rect: None,
                    clip_context_id: None,
                },
            ],
            vec![fill_command(), fill_command(), fill_command()],
        );
        let mut group_visibility = Vec::new();
        fill_opacity_group_render_visibility(scene.opacity_groups(), &mut group_visibility);
        assert_eq!(group_visibility, [false, false, true]);

        let mut hidden_commands = Vec::new();
        fill_hidden_opacity_outline_commands(&scene, &group_visibility, &mut hidden_commands);
        assert_eq!(hidden_commands, [0, 1]);
    }

    #[test]
    fn vertex_buffer_capacity_grows_geometrically_with_a_hard_limit() {
        assert_eq!(next_vertex_buffer_capacity(0, 36_072), 65_536);
        assert_eq!(next_vertex_buffer_capacity(65_536, 100_000), 131_072);
        assert_eq!(next_vertex_buffer_capacity(65_536, 200_000), 262_144);
        assert_eq!(
            next_vertex_buffer_capacity(262_144, MAX_RENDER_VERTEX_BYTES),
            MAX_RENDER_VERTEX_BYTES
        );
    }

    #[test]
    fn cropped_image_uvs_reach_the_quad_vertices() {
        let mut vertices = Vec::new();
        let uv_rect = Rect::new(0.0, 0.05, 1.0, 0.9);

        assert!(append_quad(
            &mut vertices,
            Rect::new(10.0, 20.0, 80.0, 36.0),
            [
                uv_rect.origin.x,
                uv_rect.origin.y,
                uv_rect.origin.x + uv_rect.size.width,
                uv_rect.origin.y + uv_rect.size.height,
            ],
            Color::WHITE,
            2.0,
            Size::new(100.0, 100.0),
        ));

        assert_eq!(vertices.len(), 6);
        assert_eq!(vertices[0].uv, [0.0, 0.05]);
        assert_eq!(vertices[1].uv, [0.0, 0.95]);
        assert_eq!(vertices[2].uv, [1.0, 0.05]);
        assert_eq!(vertices[5].uv, [1.0, 0.95]);
    }

    #[test]
    fn rounded_clip_records_match_the_bounded_storage_buffer_stride() {
        assert_eq!(
            std::mem::size_of::<GpuRoundedClip>() as u64,
            GPU_CLIP_CONTEXT_BYTES
        );
        assert_eq!(MAX_CLIP_CONTEXT_BUFFER_BYTES, 8 * 1024 * 1024);
    }

    #[test]
    fn block_scroll_offsets_use_the_gpu_storage_stride_and_axis_normalized_translation() {
        assert_eq!(
            std::mem::size_of::<GpuBlockScrollOffset>() as u64,
            GPU_BLOCK_SCROLL_OFFSET_BYTES
        );
        assert_eq!(block_scroll_offset_ndc_x(10.0, 100.0), Some(0.2));
        assert_eq!(block_scroll_offset_ndc_x(0.0, 100.0), Some(0.0));
        assert_eq!(block_scroll_offset_ndc_x(10.0, 0.0), None);
        assert_eq!(block_scroll_offset_ndc_x(f32::NAN, 100.0), None);
        assert_eq!(block_scroll_offset_ndc_x(f32::MAX, f32::MAX), Some(2.0));
        assert_eq!(block_scroll_offset_ndc_y(10.0, 100.0), Some(0.2));

        let shader = include_str!("scene.wgsl");
        assert!(
            shader
                .contains("position.x -= block_scroll_offsets[input.scroll_port_index].values.x;")
        );
        assert!(
            shader
                .contains("position.y += block_scroll_offsets[input.scroll_port_index].values.y;")
        );
        let module = naga::front::wgsl::parse_str(shader).expect("scene WGSL must parse");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("scene WGSL must validate");
    }

    #[test]
    fn selection_batches_coalesce_only_adjacent_matching_clip_contexts() {
        let mut batches = Vec::new();
        push_selection_draw_batch(&mut batches, 0, 6, 2, false).unwrap();
        push_selection_draw_batch(&mut batches, 6, 6, 2, false).unwrap();
        push_selection_draw_batch(&mut batches, 12, 6, 3, true).unwrap();
        push_selection_draw_batch(&mut batches, 18, 6, 2, false).unwrap();

        assert_eq!(batches.len(), 3);
        assert_eq!((batches[0].start_vertex, batches[0].vertex_count), (0, 12));
        assert_eq!(batches[0].clip_instance, 2);
        assert_eq!((batches[1].start_vertex, batches[1].vertex_count), (12, 6));
        assert_eq!(batches[1].clip_instance, 3);
        assert_eq!((batches[2].start_vertex, batches[2].vertex_count), (18, 6));
        assert!(!batches[0].viewport_fixed);
        assert!(batches[1].viewport_fixed);
        assert!(!batches[2].viewport_fixed);
        assert!(batches.iter().all(|batch| {
            batch.selection_overlay
                && !batch.viewport_overlay
                && batch.texture == BatchTexture::GlyphAtlas
        }));
        assert_eq!(
            selection_clip_instance(acro_paint::NO_CLIP_CONTEXT_ID, 0),
            Some(0)
        );
        assert_eq!(selection_clip_instance(0, 1), Some(1));
        assert_eq!(selection_clip_instance(1, 1), None);
    }

    #[test]
    fn rounded_mesh_work_has_a_fixed_corner_and_vertex_bound() {
        let rounded = RoundedRect::uniform(Rect::new(10.0, 20.0, 80.0, 40.0), 20.0);
        let segments = rounded_segments(rounded, 2.0);
        let mut points = [Point::default(); MAX_ROUNDED_OUTLINE_POINTS];
        let point_count = rounded_outline(rounded, segments, &mut points);

        assert!(segments <= 32);
        assert_eq!(point_count, 4 * segments + 4);
        assert!(point_count <= MAX_ROUNDED_OUTLINE_POINTS);
        assert_eq!(points[0], Point::new(30.0, 20.0));
        assert_eq!(points[1], Point::new(70.0, 20.0));

        let mut vertices = Vec::new();
        assert!(append_rounded_fill(
            &mut vertices,
            rounded,
            Color::rgb(12, 34, 56),
            2.0,
            Size::new(100.0, 100.0),
        ));
        assert_eq!(vertices.len(), point_count * 3);
        assert!(vertices.len() <= MAX_RENDER_VERTICES);
    }

    #[test]
    fn rounded_border_emits_only_selected_side_segments() {
        let outer = RoundedRect::uniform(Rect::new(8.0, 10.0, 80.0, 50.0), 14.0);
        let inner = outer.inset([2.0, 3.0, 4.0, 5.0]);
        let segments = rounded_segments(outer, 2.0);
        let outline_count = 4 * segments + 4;
        let count_for = |solid_sides: [bool; 4]| {
            (0..outline_count)
                .filter(|&index| solid_sides[rounded_border_side(index, segments)])
                .count()
        };

        for side in 0..4 {
            let solid_sides = std::array::from_fn(|index| index == side);
            let required_vertices = count_for(solid_sides) * 6;
            let mut vertices = Vec::with_capacity(required_vertices);
            let capacity = vertices.capacity();

            assert!(append_rounded_border(
                &mut vertices,
                outer,
                inner,
                solid_sides,
                [Color::rgb(12, 34, 56); 4],
                2.0,
                Size::new(100.0, 80.0),
            ));
            assert_eq!(vertices.len(), required_vertices);
            assert_eq!(vertices.capacity(), capacity);
        }

        let mixed_sides = [true, true, false, false];
        let mut vertices = Vec::with_capacity(count_for(mixed_sides) * 6);
        let capacity = vertices.capacity();
        assert!(append_rounded_border(
            &mut vertices,
            outer,
            inner,
            mixed_sides,
            [Color::rgb(12, 34, 56); 4],
            2.0,
            Size::new(100.0, 80.0),
        ));
        assert_eq!(vertices.len(), count_for(mixed_sides) * 6);
        assert_eq!(vertices.capacity(), capacity);

        let mut hidden_vertices = Vec::new();
        assert!(append_rounded_border(
            &mut hidden_vertices,
            outer,
            inner,
            [false; 4],
            [Color::rgb(12, 34, 56); 4],
            2.0,
            Size::new(100.0, 80.0),
        ));
        assert!(hidden_vertices.is_empty());
    }

    #[test]
    fn rounded_border_emits_the_color_for_each_contour_side_without_growth() {
        let outer = RoundedRect::uniform(Rect::new(8.0, 10.0, 80.0, 50.0), 14.0);
        let inner = outer.inset([2.0; 4]);
        let colors = [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 128, 0),
            Color::rgb(0, 0, 255),
            Color::rgb(255, 255, 0),
        ];
        let segments = rounded_segments(outer, 2.0);
        let outline_count = 4 * segments + 4;
        let mut vertices = Vec::with_capacity(outline_count * 6);
        let capacity = vertices.capacity();

        assert!(append_rounded_border(
            &mut vertices,
            outer,
            inner,
            [true; 4],
            colors,
            2.0,
            Size::new(100.0, 80.0),
        ));
        assert_eq!(vertices.len(), outline_count * 6);
        assert_eq!(vertices.capacity(), capacity);
        for segment in 0..outline_count {
            let expected = color_to_linear_array(colors[rounded_border_side(segment, segments)]);
            assert!(
                vertices[segment * 6..segment * 6 + 6]
                    .iter()
                    .all(|vertex| vertex.color == expected)
            );
        }

        let square = RoundedRect::uniform(Rect::new(8.0, 10.0, 80.0, 50.0), 0.0);
        let mut square_vertices = Vec::new();
        assert!(append_rounded_border(
            &mut square_vertices,
            square,
            square.inset([2.0; 4]),
            [true; 4],
            colors,
            2.0,
            Size::new(100.0, 80.0),
        ));
        assert_eq!(square_vertices.len(), 8 * 6);
        for segment in 0..8 {
            let expected = color_to_linear_array(colors[rounded_border_side(segment, 1)]);
            assert!(
                square_vertices[segment * 6..segment * 6 + 6]
                    .iter()
                    .all(|vertex| vertex.color == expected)
            );
        }
    }

    #[test]
    fn rounded_border_corner_segments_split_at_each_angular_bisector() {
        let sides = (0..12)
            .map(|segment| rounded_border_side(segment, 2))
            .collect::<Vec<_>>();
        assert_eq!(sides, [0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 0]);
    }

    #[test]
    fn rounded_mesh_uses_each_circular_corner_radius() {
        let rounded = RoundedRect::circular_masked(
            Rect::new(10.0, 20.0, 40.0, 20.0),
            [10.0, 0.0, 4.0, 6.0],
            acro_geometry::CornerMask::ALL,
        );
        let segments = rounded_segments(rounded, 2.0);
        let mut points = [Point::default(); MAX_ROUNDED_OUTLINE_POINTS];
        let point_count = rounded_outline(rounded, segments, &mut points);

        assert_eq!(points[0], Point::new(20.0, 20.0));
        assert!(
            points[1..=segments + 1]
                .iter()
                .all(|point| *point == Point::new(50.0, 20.0))
        );
        assert_eq!(points[segments + 2], Point::new(50.0, 36.0));
        assert_eq!(point_count, 4 * segments + 4);
    }

    #[test]
    fn rounded_mesh_preserves_elliptical_corner_extents() {
        let rounded = RoundedRect::masked(
            Rect::new(10.0, 20.0, 40.0, 20.0),
            [
                CornerRadius::new(20.0, 5.0),
                CornerRadius::default(),
                CornerRadius::default(),
                CornerRadius::default(),
            ],
            acro_geometry::CornerMask::ALL,
        );
        let segments = rounded_segments(rounded, 2.0);
        let mut points = [Point::default(); MAX_ROUNDED_OUTLINE_POINTS];
        let point_count = rounded_outline(rounded, segments, &mut points);

        assert_eq!(points[0], Point::new(30.0, 20.0));
        assert!(points[..point_count].contains(&Point::new(10.0, 25.0)));
        assert_eq!(point_count, 4 * segments + 4);
    }

    #[test]
    fn rounded_fill_rejects_vertex_overflow_without_partial_meshes() {
        let rounded = RoundedRect::uniform(Rect::new(0.0, 0.0, 40.0, 20.0), 8.0);
        let mut vertices = Vec::new();

        assert!(!append_rounded_fill_with_limit(
            &mut vertices,
            rounded,
            Color::BLACK,
            1.0,
            Size::new(100.0, 100.0),
            59,
        ));
        assert!(vertices.is_empty());
    }

    #[test]
    fn overflow_clip_scissor_tracks_scroll_scale_and_content_viewport() {
        let frame = FrameDescriptor {
            logical_viewport: Size::new(100.0, 50.0),
            physical_size: acro_platform::PhysicalSize {
                width: 200,
                height: 100,
            },
            scale_factor: 2.0,
            page_zoom: 1.0,
            scroll_offset: Point::new(5.0, 10.0),
            document_origin: Point::new(3.0, 8.0),
            clear_color: Color::WHITE,
            scene_generation: 0,
            scissor: ScissorRect {
                x: 20,
                y: 30,
                width: 180,
                height: 70,
            },
        };

        assert_eq!(
            clip_scissor(
                frame,
                frame.scissor,
                AxisClip::both(Rect::new(10.0, 20.0, 30.0, 15.0)),
            ),
            Some(ScissorRect {
                x: 36,
                y: 66,
                width: 60,
                height: 30,
            })
        );
        assert_eq!(
            clip_scissor(
                frame,
                frame.scissor,
                AxisClip::both(Rect::new(500.0, 20.0, 30.0, 15.0)),
            ),
            None
        );
        assert_eq!(
            clip_scissor(
                frame,
                frame.scissor,
                AxisClip::new(Rect::new(10.0, -100.0, 30.0, 15.0), ClipAxes::X),
            ),
            Some(ScissorRect {
                x: 36,
                y: 30,
                width: 60,
                height: 70,
            })
        );
        assert_eq!(
            clip_scissor(
                frame,
                frame.scissor,
                AxisClip::new(Rect::new(-500.0, 20.0, 30.0, 15.0), ClipAxes::Y),
            ),
            Some(ScissorRect {
                x: 20,
                y: 66,
                width: 180,
                height: 30,
            })
        );
        assert_eq!(
            viewport_clip_scissor(frame, frame.scissor, Rect::new(10.0, 20.0, 30.0, 15.0)),
            Some(ScissorRect {
                x: 40,
                y: 70,
                width: 60,
                height: 30,
            })
        );
        assert_eq!(
            viewport_clip_scissor(frame, frame.scissor, Rect::new(500.0, 20.0, 30.0, 15.0)),
            None
        );
    }

    #[test]
    fn overflow_clip_scissor_covers_fractional_drawable_edges() {
        let frame = FrameDescriptor {
            logical_viewport: Size::new(10.1, 8.1),
            physical_size: acro_platform::PhysicalSize {
                width: 16,
                height: 13,
            },
            scale_factor: 1.5,
            page_zoom: 1.0,
            scroll_offset: Point::default(),
            document_origin: Point::default(),
            clear_color: Color::WHITE,
            scene_generation: 0,
            scissor: ScissorRect {
                x: 0,
                y: 0,
                width: 16,
                height: 13,
            },
        };

        assert_eq!(
            clip_scissor(
                frame,
                frame.scissor,
                AxisClip::both(Rect::new(0.0, 0.0, 10.1, 8.1)),
            ),
            Some(frame.scissor)
        );
    }

    #[test]
    fn document_transform_applies_origin_and_scroll_together() {
        let frame = FrameDescriptor {
            logical_viewport: Size::new(200.0, 100.0),
            physical_size: acro_platform::PhysicalSize {
                width: 400,
                height: 200,
            },
            scale_factor: 2.0,
            page_zoom: 1.0,
            scroll_offset: Point::new(4.0, 20.0),
            document_origin: Point::new(10.0, 48.0),
            clear_color: Color::WHITE,
            scene_generation: 0,
            scissor: ScissorRect {
                x: 0,
                y: 0,
                width: 400,
                height: 200,
            },
        };

        let transform = scene_transform(frame);
        assert_eq!(
            transform.offset,
            [2.0 * (10.0 - 4.0) / 200.0, 2.0 * (20.0 - 48.0) / 100.0,]
        );
        assert_eq!(transform.scale, [1.0, 1.0]);
    }

    #[test]
    fn viewport_identity_transform_preserves_clip_space_positions() {
        let transform = SceneTransform::identity();
        for position in [[-1.0, -0.5], [0.0, 0.0], [0.75, 1.0]] {
            let transformed = [
                position[0] * transform.scale[0] + transform.offset[0],
                position[1] * transform.scale[1] + transform.offset[1],
            ];
            assert_eq!(transformed, position);
        }
    }

    #[test]
    fn page_zoom_scales_document_geometry_around_the_scroll_origin() {
        let frame = FrameDescriptor {
            logical_viewport: Size::new(200.0, 100.0),
            physical_size: acro_platform::PhysicalSize {
                width: 400,
                height: 200,
            },
            scale_factor: 2.0,
            page_zoom: 2.0,
            scroll_offset: Point::new(4.0, 20.0),
            document_origin: Point::new(10.0, 48.0),
            clear_color: Color::WHITE,
            scene_generation: 0,
            scissor: ScissorRect {
                x: 0,
                y: 0,
                width: 400,
                height: 200,
            },
        };

        let transform = scene_transform(frame);
        assert_eq!(transform.offset, [1.02, -1.16]);
        assert_eq!(transform.scale, [2.0, 2.0]);
        assert_eq!(
            clip_scissor(
                frame,
                frame.scissor,
                AxisClip::both(Rect::new(10.0, 20.0, 30.0, 15.0)),
            ),
            Some(ScissorRect {
                x: 44,
                y: 96,
                width: 120,
                height: 60,
            })
        );
    }

    #[test]
    fn viewport_fixed_transform_ignores_scroll_and_keeps_page_zoom() {
        let frame = FrameDescriptor {
            logical_viewport: Size::new(200.0, 100.0),
            physical_size: acro_platform::PhysicalSize {
                width: 400,
                height: 200,
            },
            scale_factor: 2.0,
            page_zoom: 1.5,
            scroll_offset: Point::new(80.0, 120.0),
            document_origin: Point::new(10.0, 20.0),
            clear_color: Color::WHITE,
            scene_generation: 0,
            scissor: ScissorRect {
                x: 0,
                y: 0,
                width: 400,
                height: 200,
            },
        };
        let fixed_transform = viewport_fixed_scene_transform(frame);
        let zero_scroll_transform = scene_transform(FrameDescriptor {
            scroll_offset: Point::default(),
            ..frame
        });

        assert_eq!(fixed_transform, zero_scroll_transform);
        assert_eq!(
            viewport_fixed_scene_transform(FrameDescriptor {
                scroll_offset: Point::new(900.0, 700.0),
                ..frame
            }),
            fixed_transform
        );
        assert_eq!(fixed_transform.scale, [1.5, 1.5]);
        assert_ne!(
            viewport_fixed_scene_transform(FrameDescriptor {
                page_zoom: 1.0,
                ..frame
            }),
            fixed_transform
        );
        let clip = AxisClip::both(Rect::new(10.0, 20.0, 30.0, 15.0));
        assert_eq!(
            viewport_fixed_clip_scissor(frame, frame.scissor, clip),
            viewport_fixed_clip_scissor(
                FrameDescriptor {
                    scroll_offset: Point::default(),
                    ..frame
                },
                frame.scissor,
                clip,
            )
        );
    }

    #[test]
    fn css_colors_are_linearized_for_srgb_render_targets() {
        let color = Color::rgb(240, 248, 255);
        let vertex_color = color_to_linear_array(color);
        let clear_color = color_to_wgpu(color);

        assert!((vertex_color[0] - 0.871_367_1).abs() < 0.000_001);
        assert!((vertex_color[1] - 0.938_685_7).abs() < 0.000_001);
        assert_eq!(vertex_color[2..], [1.0, 1.0]);
        assert!((clear_color.r as f32 - vertex_color[0]).abs() < 0.000_001);
        assert!((clear_color.g as f32 - vertex_color[1]).abs() < 0.000_001);
        assert_eq!(clear_color.a, 1.0);
    }

    #[test]
    fn scene_image_cache_plan_distinguishes_collections_and_reuses_clones() {
        let mut first_builder = ImageResourcesBuilder::default();
        let first_id = first_builder
            .push_encoded(
                "memory:first.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        let first_images = first_builder.finish();

        let mut second_builder = ImageResourcesBuilder::default();
        let second_id = second_builder
            .push_encoded(
                "memory:second.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let second_images = second_builder.finish();

        assert_eq!(first_id.get(), second_id.get());
        assert_ne!(first_id, second_id);
        assert_ne!(
            first_images.get(first_id).unwrap().rgba8(),
            second_images.get(second_id).unwrap().rgba8()
        );

        let mut scene = Scene::default();
        scene.replace(&image_display_list(first_id, first_images.clone()));
        let cached = HashMap::from([(first_id, ())]);

        let same_collection_plan = image_texture_plan(&scene, &cached);
        assert!(same_collection_plan.missing.is_empty());

        scene.replace(&image_display_list(second_id, second_images.clone()));
        let replacement_plan = image_texture_plan(&scene, &cached);
        assert!(!replacement_plan.active.contains(&first_id));
        assert!(replacement_plan.active.contains(&second_id));
        assert!(!replacement_plan.missing.contains(&first_id));
        assert!(replacement_plan.missing.contains(&second_id));
        assert_eq!(
            scene.image_resource(second_id).unwrap().rgba8(),
            second_images.get(second_id).unwrap().rgba8()
        );
    }

    #[test]
    fn scene_image_cache_plan_ignores_images_inside_zero_opacity_groups() {
        let mut image_builder = ImageResourcesBuilder::default();
        let image_id = image_builder
            .push_encoded(
                "memory:hidden.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = image_builder.finish();
        let mut display_list = image_display_list(image_id, images);
        display_list.opacity_groups = vec![opacity_group(0, None, 0, 1, 0.0, 0, 1)];

        let mut scene = Scene::default();
        scene.replace(&display_list);
        let plan = image_texture_plan(&scene, &HashMap::<ImageResourceId, ()>::new());
        assert!(plan.active.is_empty());
        assert!(plan.missing.is_empty());

        display_list.opacity_groups[0].opacity = 0.5;
        scene.replace(&display_list);
        let plan = image_texture_plan(&scene, &HashMap::<ImageResourceId, ()>::new());
        assert!(plan.active.contains(&image_id));
        assert!(plan.missing.contains(&image_id));
    }
}
