#![forbid(unsafe_code)]
//! Backend-neutral paint command generation.

use std::sync::Arc;

use acro_foundation::{Cursor, NodeId};
use acro_geometry::{AxisClip, CornerMask, CornerRadius, Point, Rect, RoundedRect};
use acro_image::{ImageResourceId, ImageResources};
use acro_layout::{
    BlockScrollPort, ClipContext, ClipContextCursor, CopyTextNode, LayoutOutput, PaintItemKind,
    TextInputHitFragment, TextRange, TextareaScrollHitRegion,
};
use acro_style::{
    Color, LengthPercentage, ObjectPosition, TextDecorationLine, TextDecorationStyle,
};
use acro_text::{ShapedTextId, TextDirection, TextResourceId, TextResources};

#[derive(Clone, Debug, PartialEq)]
pub enum DisplayCommand {
    ClearCanvas {
        color: Color,
    },
    /// Starts the fixed-position page-content section before browser viewport chrome.
    BeginViewportFixed,
    /// Starts the bounded browser-chrome section after page and fixed-position content.
    BeginViewportOverlay,
    SetClip {
        rect: Option<AxisClip>,
    },
    SetClipContext {
        context_id: Option<usize>,
    },
    FillRect {
        rect: Rect,
        color: Color,
    },
    FillRoundedRect {
        rounded_rect: RoundedRect,
        color: Color,
    },
    FillRoundedBorder {
        outer: RoundedRect,
        inner: RoundedRect,
        solid_sides: [bool; 4],
        colors: [Color; 4],
    },
    DrawImage {
        resource: ImageResourceId,
        rect: Rect,
        uv_rect: Rect,
    },
    DrawText {
        source: TextResourceId,
        range: TextRange,
        shaped_text: Option<ShapedTextId>,
        origin: Point,
        baseline_y: f32,
        color: Color,
        font_size: f32,
        font_weight: u16,
        italic: bool,
        letter_spacing: f32,
    },
    /// Draws text in viewport coordinates. This command is valid only within the
    /// browser-chrome overlay section and uses an owned, bounded label.
    DrawViewportText {
        text: Arc<str>,
        origin: Point,
        clip_rect: Option<Rect>,
        baseline_y: f32,
        color: Color,
        font_size: f32,
        font_weight: u16,
        italic: bool,
    },
}

/// Paint and hit ranges corresponding to one layout block scrollport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintBlockScrollPort {
    pub port_index: u32,
    pub node: NodeId,
    pub start_order: u32,
    pub end_order: u32,
    pub clip_context_id: u32,
    pub viewport_rect: Rect,
    pub max_scroll_y: f32,
    pub max_scroll_x: f32,
    pub command_start: usize,
    pub command_end: usize,
    pub outline_command_start: usize,
    pub outline_command_end: usize,
    pub hit_test_item_start: usize,
    pub hit_test_item_end: usize,
    pub owner_hit_test_item: Option<usize>,
}

/// Contiguous document-command range owned by one layout opacity subtree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintOpacityGroup {
    pub node: NodeId,
    pub parent_group: Option<u32>,
    pub start_order: u32,
    pub end_order: u32,
    pub opacity: f32,
    pub command_start: usize,
    pub command_end: usize,
    pub outline_command_start: usize,
    pub outline_command_end: usize,
}

/// One group-owned outline draw, retaining its source command and clip mapping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintOpacityOutlineCommand {
    pub group_index: u32,
    pub command_index: usize,
    pub clip_rect: Option<AxisClip>,
    pub clip_context_id: Option<u32>,
}

struct BlockScrollPortBuild {
    port: BlockScrollPort,
    command_start: usize,
    command_end: usize,
    outline_command_start: usize,
    outline_command_end: usize,
    hit_test_item_start: usize,
    hit_test_item_end: usize,
    owner_hit_test_item: Option<usize>,
}

impl BlockScrollPortBuild {
    fn new(port: BlockScrollPort, command_index: usize, hit_test_item_index: usize) -> Self {
        Self {
            port,
            command_start: command_index,
            command_end: command_index,
            outline_command_start: command_index,
            outline_command_end: command_index,
            hit_test_item_start: hit_test_item_index,
            hit_test_item_end: hit_test_item_index,
            owner_hit_test_item: None,
        }
    }
}

pub const MAX_VIEWPORT_OVERLAY_COMMANDS: usize = 64;
pub const MAX_VIEWPORT_OVERLAY_TEXT_BYTES: usize = 4096;
pub const MAX_VIEWPORT_FIXED_COMMANDS: usize = 65_536;

fn is_viewport_fixed_content_command(command: &DisplayCommand) -> bool {
    matches!(
        command,
        DisplayCommand::SetClip { .. }
            | DisplayCommand::SetClipContext { .. }
            | DisplayCommand::FillRect { .. }
            | DisplayCommand::FillRoundedRect { .. }
            | DisplayCommand::FillRoundedBorder { .. }
            | DisplayCommand::DrawImage { .. }
            | DisplayCommand::DrawText { .. }
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportOverlayError {
    DuplicateSection,
    TextOutsideSection,
    UnsupportedCommand,
    TooManyCommands,
    TextTooLong,
    InvalidGeometry,
    InvalidTextStyle,
}

impl std::fmt::Display for ViewportOverlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::DuplicateSection => "viewport overlay section is duplicated",
            Self::TextOutsideSection => "viewport text appears outside the overlay section",
            Self::UnsupportedCommand => "viewport overlay contains an unsupported command",
            Self::TooManyCommands => "viewport overlay exceeds its command limit",
            Self::TextTooLong => "viewport overlay text exceeds its byte limit",
            Self::InvalidGeometry => "viewport overlay rectangle has invalid geometry",
            Self::InvalidTextStyle => "viewport overlay text has an invalid style",
        })
    }
}

impl std::error::Error for ViewportOverlayError {}

/// Finds and validates the fixed-position page-content section before viewport chrome.
pub fn viewport_fixed_start(
    commands: &[DisplayCommand],
) -> Result<Option<usize>, ViewportOverlayError> {
    let mut marker = None;
    let mut overlay_started = false;
    let mut fixed_command_count = 0usize;

    for (index, command) in commands.iter().enumerate() {
        if matches!(command, DisplayCommand::BeginViewportFixed) {
            if marker.is_some() || overlay_started {
                return Err(ViewportOverlayError::DuplicateSection);
            }
            marker = Some(index);
            continue;
        }
        if matches!(command, DisplayCommand::BeginViewportOverlay) {
            overlay_started = true;
            continue;
        }

        if marker.is_some() && !overlay_started {
            if !is_viewport_fixed_content_command(command) {
                return Err(ViewportOverlayError::UnsupportedCommand);
            }
            fixed_command_count = fixed_command_count.saturating_add(1);
            if fixed_command_count > MAX_VIEWPORT_FIXED_COMMANDS {
                return Err(ViewportOverlayError::TooManyCommands);
            }
        }
    }

    Ok(marker)
}

/// Finds and validates the terminal browser-chrome section in a display stream.
pub fn viewport_overlay_start(
    commands: &[DisplayCommand],
) -> Result<Option<usize>, ViewportOverlayError> {
    let mut marker = None;
    let mut overlay_command_count = 0usize;
    let mut overlay_text_bytes = 0usize;

    for (index, command) in commands.iter().enumerate() {
        if matches!(command, DisplayCommand::BeginViewportOverlay) {
            if marker.is_some() {
                return Err(ViewportOverlayError::DuplicateSection);
            }
            marker = Some(index);
            continue;
        }

        match (marker, command) {
            (None, DisplayCommand::BeginViewportFixed) => {}
            (None, DisplayCommand::DrawViewportText { .. }) => {
                return Err(ViewportOverlayError::TextOutsideSection);
            }
            (Some(_), DisplayCommand::FillRect { .. }) => {}
            (Some(_), DisplayCommand::DrawViewportText { text, .. }) => {
                overlay_text_bytes = overlay_text_bytes.saturating_add(text.len());
            }
            (Some(_), _) => return Err(ViewportOverlayError::UnsupportedCommand),
            (None, _) => {}
        }

        if marker.is_some() {
            overlay_command_count = overlay_command_count.saturating_add(1);
            if overlay_command_count > MAX_VIEWPORT_OVERLAY_COMMANDS {
                return Err(ViewportOverlayError::TooManyCommands);
            }
            if overlay_text_bytes > MAX_VIEWPORT_OVERLAY_TEXT_BYTES {
                return Err(ViewportOverlayError::TextTooLong);
            }
        }
    }

    Ok(marker)
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkHitRegion {
    pub target_node: NodeId,
    pub rect: Rect,
    pub clip_rect: Option<AxisClip>,
    pub target: Arc<str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextHitRegion {
    pub node: NodeId,
    pub source: TextResourceId,
    /// Bidi direction for source-order selection geometry.
    pub direction: TextDirection,
    /// Original-source byte range used for selection, accessibility labels and copy.
    pub range: TextRange,
    /// Rendered-source byte range used to address shaped clusters and glyphs.
    pub rendered_range: TextRange,
    pub shaped_text: Option<ShapedTextId>,
    pub rect: Rect,
    pub clip_rect: Option<AxisClip>,
    pub clip_context_id: u32,
    pub cursor: Cursor,
    pub selection_enabled: bool,
    /// Additional tracking for unshaped fallback text or bounded shaped justification.
    pub letter_spacing: f32,
    /// Extra advance after the final cluster at a supported inline text boundary.
    pub trailing_spacing: f32,
    /// Advance of a collapsed whitespace gap following this region.
    pub collapsed_spacing: f32,
    /// Advance of a collapsed whitespace gap immediately preceding this region.
    pub leading_collapsed_spacing: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageHitRegion {
    pub node: NodeId,
    pub resource: Option<ImageResourceId>,
    pub alt_text: Option<TextResourceId>,
    pub rect: Rect,
    pub clip_rect: Option<AxisClip>,
    pub clip_context_id: u32,
    pub cursor: Cursor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HitTestItem {
    Box {
        node: NodeId,
        rect: Rect,
        clip_rect: Option<AxisClip>,
        clip_context_id: u32,
        border_radii: [CornerRadius; 4],
        border_radius_corners: CornerMask,
        cursor: Cursor,
        /// False omits this item from pointer-target and cursor/link hit scans.
        pointer_enabled: bool,
    },
    Text {
        region_index: usize,
        link_region_index: Option<usize>,
        clip_context_id: u32,
        /// False omits this item from pointer-target and cursor/link hit scans.
        pointer_enabled: bool,
    },
    Image {
        region_index: usize,
        link_region_index: Option<usize>,
        clip_context_id: u32,
        /// False omits this item from pointer-target and cursor/link hit scans.
        pointer_enabled: bool,
    },
}

pub const NO_CLIP_CONTEXT_ID: u32 = u32::MAX;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    pub commands: Vec<DisplayCommand>,
    /// First fixed-position hit item; the remaining hit items use viewport coordinates.
    pub viewport_fixed_hit_test_start: Option<usize>,
    /// First fixed-position text hit region, when the section contains selectable text.
    pub viewport_fixed_text_region_start: Option<usize>,
    pub clip_contexts: Vec<ClipContext>,
    pub text_sources: TextResources,
    pub image_resources: ImageResources,
    pub link_hit_regions: Vec<LinkHitRegion>,
    pub image_hit_regions: Vec<ImageHitRegion>,
    pub text_hit_regions: Vec<TextHitRegion>,
    pub text_input_hit_region: Option<TextInputHitFragment>,
    pub textarea_scroll_hit_regions: Vec<TextareaScrollHitRegion>,
    pub block_scroll_ports: Vec<PaintBlockScrollPort>,
    pub opacity_groups: Vec<PaintOpacityGroup>,
    pub opacity_outline_commands: Vec<PaintOpacityOutlineCommand>,
    pub hit_test_items: Vec<HitTestItem>,
    pub copy_text_nodes: Vec<CopyTextNode>,
    pub canvas_cursor: Option<Cursor>,
    /// Peak temporary capacity used to combine nested overflow clips during paint-list creation.
    pub peak_clip_stack_capacity_bytes: usize,
    /// Peak temporary capacity used to build block scrollport command and hit ranges.
    pub peak_block_scroll_port_scratch_capacity_bytes: usize,
    /// Peak temporary capacity used to track nested opacity groups during paint.
    pub peak_opacity_group_scratch_capacity_bytes: usize,
}

impl DisplayList {
    /// Appends page content that remains fixed to the viewport as document scrolling changes.
    pub fn append_viewport_fixed_content(
        &mut self,
        commands: &[DisplayCommand],
        hit_test_item_start: usize,
        text_hit_region_start: Option<usize>,
    ) -> Result<(), ViewportOverlayError> {
        if viewport_fixed_start(&self.commands)?.is_some()
            || viewport_overlay_start(&self.commands)?.is_some()
        {
            return Err(ViewportOverlayError::DuplicateSection);
        }
        if commands.len() > MAX_VIEWPORT_FIXED_COMMANDS {
            return Err(ViewportOverlayError::TooManyCommands);
        }
        if hit_test_item_start > self.hit_test_items.len()
            || text_hit_region_start.is_some_and(|start| start > self.text_hit_regions.len())
        {
            return Err(ViewportOverlayError::InvalidGeometry);
        }
        if commands
            .iter()
            .any(|command| !is_viewport_fixed_content_command(command))
        {
            return Err(ViewportOverlayError::UnsupportedCommand);
        }
        self.commands.reserve(commands.len().saturating_add(1));
        self.commands.push(DisplayCommand::BeginViewportFixed);
        self.commands.extend_from_slice(commands);
        self.viewport_fixed_hit_test_start = Some(hit_test_item_start);
        self.viewport_fixed_text_region_start = text_hit_region_start;
        Ok(())
    }

    /// Appends the bounded browser-chrome section after all page content.
    pub fn append_viewport_overlay(
        &mut self,
        commands: &[DisplayCommand],
    ) -> Result<(), ViewportOverlayError> {
        if viewport_overlay_start(&self.commands)?.is_some() {
            return Err(ViewportOverlayError::DuplicateSection);
        }
        if commands.len() > MAX_VIEWPORT_OVERLAY_COMMANDS {
            return Err(ViewportOverlayError::TooManyCommands);
        }
        let mut text_bytes = 0usize;
        for command in commands {
            match command {
                DisplayCommand::FillRect { .. } => {}
                DisplayCommand::DrawViewportText { text, .. } => {
                    text_bytes = text_bytes.saturating_add(text.len());
                }
                _ => return Err(ViewportOverlayError::UnsupportedCommand),
            }
        }
        if text_bytes > MAX_VIEWPORT_OVERLAY_TEXT_BYTES {
            return Err(ViewportOverlayError::TextTooLong);
        }
        self.commands.reserve(commands.len().saturating_add(1));
        self.commands.push(DisplayCommand::BeginViewportOverlay);
        self.commands.extend_from_slice(commands);
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    #[must_use]
    pub fn memory_stats(&self) -> DisplayListMemoryStats {
        DisplayListMemoryStats {
            command_capacity_bytes: self
                .commands
                .capacity()
                .saturating_mul(std::mem::size_of::<DisplayCommand>()),
            link_region_capacity_bytes: self
                .link_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<LinkHitRegion>()),
            image_hit_region_capacity_bytes: self
                .image_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<ImageHitRegion>()),
            text_hit_region_capacity_bytes: self
                .text_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<TextHitRegion>()),
            textarea_scroll_hit_region_capacity_bytes: self
                .textarea_scroll_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<TextareaScrollHitRegion>()),
            block_scroll_port_capacity_bytes: self
                .block_scroll_ports
                .capacity()
                .saturating_mul(std::mem::size_of::<PaintBlockScrollPort>()),
            opacity_group_capacity_bytes: self
                .opacity_groups
                .capacity()
                .saturating_mul(std::mem::size_of::<PaintOpacityGroup>()),
            opacity_outline_command_capacity_bytes: self
                .opacity_outline_commands
                .capacity()
                .saturating_mul(std::mem::size_of::<PaintOpacityOutlineCommand>()),
            clip_context_capacity_bytes: self
                .clip_contexts
                .capacity()
                .saturating_mul(std::mem::size_of::<ClipContext>()),
            hit_test_item_capacity_bytes: self
                .hit_test_items
                .capacity()
                .saturating_mul(std::mem::size_of::<HitTestItem>()),
            copy_text_node_capacity_bytes: self
                .copy_text_nodes
                .capacity()
                .saturating_mul(std::mem::size_of::<CopyTextNode>()),
            peak_clip_stack_capacity_bytes: self.peak_clip_stack_capacity_bytes,
            peak_block_scroll_port_scratch_capacity_bytes: self
                .peak_block_scroll_port_scratch_capacity_bytes,
            peak_opacity_group_scratch_capacity_bytes: self
                .peak_opacity_group_scratch_capacity_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplayListMemoryStats {
    pub command_capacity_bytes: usize,
    pub link_region_capacity_bytes: usize,
    pub image_hit_region_capacity_bytes: usize,
    pub text_hit_region_capacity_bytes: usize,
    pub textarea_scroll_hit_region_capacity_bytes: usize,
    pub block_scroll_port_capacity_bytes: usize,
    pub opacity_group_capacity_bytes: usize,
    pub opacity_outline_command_capacity_bytes: usize,
    pub clip_context_capacity_bytes: usize,
    pub hit_test_item_capacity_bytes: usize,
    pub copy_text_node_capacity_bytes: usize,
    pub peak_clip_stack_capacity_bytes: usize,
    pub peak_block_scroll_port_scratch_capacity_bytes: usize,
    pub peak_opacity_group_scratch_capacity_bytes: usize,
}

impl DisplayListMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.command_capacity_bytes
            .saturating_add(self.link_region_capacity_bytes)
            .saturating_add(self.image_hit_region_capacity_bytes)
            .saturating_add(self.text_hit_region_capacity_bytes)
            .saturating_add(self.textarea_scroll_hit_region_capacity_bytes)
            .saturating_add(self.block_scroll_port_capacity_bytes)
            .saturating_add(self.opacity_group_capacity_bytes)
            .saturating_add(self.opacity_outline_command_capacity_bytes)
            .saturating_add(self.clip_context_capacity_bytes)
            .saturating_add(self.hit_test_item_capacity_bytes)
            .saturating_add(self.copy_text_node_capacity_bytes)
    }
}

#[must_use]
pub fn build_display_list(layout: &LayoutOutput) -> DisplayList {
    build_display_list_with_images(layout, &ImageResources::default())
}

#[must_use]
pub fn build_display_list_with_images(
    layout: &LayoutOutput,
    image_resources: &ImageResources,
) -> DisplayList {
    let additional_decoration_command_capacity =
        layout.text.iter().fold(0usize, |capacity, fragment| {
            let line_count = fragment.text_decoration_line.line_count();
            let strip_count = line_count.saturating_mul(
                if fragment.text_decoration_style == TextDecorationStyle::Double {
                    2
                } else {
                    1
                },
            );
            capacity.saturating_add(strip_count.saturating_sub(1))
        });
    let command_capacity = 1usize
        .saturating_add(layout.boxes.len().saturating_mul(5))
        .saturating_add(layout.images.len())
        .saturating_add(layout.text.len().saturating_mul(2))
        .saturating_add(additional_decoration_command_capacity)
        .saturating_add(layout.clip_contexts.len().saturating_mul(2))
        .saturating_add(if layout.text_input_caret.is_some() {
            3
        } else {
            0
        });
    let command_capacity = command_capacity.saturating_add(
        layout.text_input_selection.as_ref().map_or(0, |selection| {
            selection
                .additional_rects
                .len()
                .saturating_add(1)
                .saturating_mul(3)
        }),
    );
    let (outline_command_capacity, outlined_fragment_count) =
        layout
            .boxes
            .iter()
            .fold((0usize, 0usize), |(capacity, count), fragment| {
                let fragment_capacity = outline_command_capacity(fragment);
                (
                    capacity.saturating_add(fragment_capacity),
                    count.saturating_add(usize::from(fragment_capacity != 0)),
                )
            });
    let outline_clip_command_capacity = if outlined_fragment_count == 0 {
        0
    } else {
        outlined_fragment_count.saturating_mul(2).saturating_add(2)
    };
    let command_capacity = command_capacity
        .saturating_add(outline_command_capacity)
        .saturating_add(outline_clip_command_capacity);
    let reserved_command_capacity = command_capacity;
    let mut commands = Vec::with_capacity(command_capacity);
    let mut link_hit_regions: Vec<LinkHitRegion> = Vec::new();
    let mut image_hit_regions = Vec::with_capacity(layout.images.len());
    let mut text_hit_regions = Vec::with_capacity(layout.text.len());
    let mut hit_test_items = Vec::with_capacity(layout.paint_order.len());
    let mut block_scroll_ports = layout
        .block_scroll_ports
        .iter()
        .copied()
        .map(|port| BlockScrollPortBuild::new(port, 0, 0))
        .collect::<Vec<_>>();
    let mut next_block_scroll_port = 0;
    let mut active_block_scroll_ports = Vec::with_capacity(layout.block_scroll_ports.len());
    let mut opacity_groups = layout
        .opacity_groups
        .iter()
        .map(|group| PaintOpacityGroup {
            node: group.node,
            parent_group: group.parent_group,
            start_order: group.start_order,
            end_order: group.end_order,
            opacity: group.opacity,
            command_start: 0,
            command_end: 0,
            outline_command_start: 0,
            outline_command_end: 0,
        })
        .collect::<Vec<_>>();
    let mut next_opacity_group = 0;
    let mut active_opacity_groups = Vec::new();
    commands.push(DisplayCommand::ClearCanvas {
        color: layout.canvas_background.color,
    });

    let mut below_text_decoration_commands = [None; 4];
    let mut active_below_text_decoration = None;
    let mut pending_line_through_rects = [None; 2];
    let mut pending_line_through_style = None;
    let mut pending_line_through_color = None;
    let mut link_merge_allowed = false;
    let mut current_clip = None;
    let mut current_clip_context = None;
    let mut viewport_fixed_content_started = false;
    let mut viewport_fixed_marker_index = None;
    let mut viewport_fixed_page_clip = None;
    let mut viewport_fixed_page_clip_context = None;
    let mut viewport_fixed_hit_test_start = None;
    let mut viewport_fixed_text_region_start = None;
    let mut clip_cursor = ClipContextCursor::new(&layout.clip_contexts);
    for item in &layout.paint_order {
        let opacity_boundary = active_opacity_groups
            .last()
            .is_some_and(|index: &usize| opacity_groups[*index].end_order <= item.node_order)
            || opacity_groups
                .get(next_opacity_group)
                .is_some_and(|group| group.start_order <= item.node_order);
        if opacity_boundary {
            flush_line_through(
                &mut commands,
                &mut pending_line_through_rects,
                &mut pending_line_through_color,
                &mut pending_line_through_style,
            );
        }
        while active_opacity_groups
            .last()
            .is_some_and(|index: &usize| opacity_groups[*index].end_order <= item.node_order)
        {
            let index = active_opacity_groups.pop().expect("active group exists");
            opacity_groups[index].command_end = commands.len();
        }
        while opacity_groups
            .get(next_opacity_group)
            .is_some_and(|group| group.start_order <= item.node_order)
        {
            let index = next_opacity_group;
            next_opacity_group += 1;
            if opacity_groups[index].end_order <= item.node_order {
                opacity_groups[index].command_start = commands.len();
                opacity_groups[index].command_end = commands.len();
            } else {
                opacity_groups[index].command_start = commands.len();
                active_opacity_groups.push(index);
            }
        }
        while active_block_scroll_ports
            .last()
            .is_some_and(|index: &usize| {
                block_scroll_ports[*index].port.end_order <= item.node_order
            })
        {
            flush_line_through(
                &mut commands,
                &mut pending_line_through_rects,
                &mut pending_line_through_color,
                &mut pending_line_through_style,
            );
            let index = active_block_scroll_ports.pop().expect("active port exists");
            block_scroll_ports[index].command_end = commands.len();
            block_scroll_ports[index].hit_test_item_end = hit_test_items.len();
        }
        while block_scroll_ports
            .get(next_block_scroll_port)
            .is_some_and(|build| build.port.start_order <= item.node_order)
        {
            let index = next_block_scroll_port;
            next_block_scroll_port += 1;
            block_scroll_ports[index].command_start = commands.len();
            block_scroll_ports[index].hit_test_item_start = hit_test_items.len();
            if block_scroll_ports[index].port.end_order <= item.node_order {
                block_scroll_ports[index].command_end = commands.len();
                block_scroll_ports[index].hit_test_item_end = hit_test_items.len();
            } else {
                active_block_scroll_ports.push(index);
            }
        }
        if !viewport_fixed_content_started
            && layout
                .viewport_fixed_start_order
                .is_some_and(|start| item.node_order >= start)
        {
            flush_line_through(
                &mut commands,
                &mut pending_line_through_rects,
                &mut pending_line_through_color,
                &mut pending_line_through_style,
            );
            viewport_fixed_marker_index = Some(commands.len());
            viewport_fixed_page_clip = Some(current_clip);
            viewport_fixed_page_clip_context = Some(current_clip_context);
            commands.push(DisplayCommand::BeginViewportFixed);
            viewport_fixed_hit_test_start = Some(hit_test_items.len());
            viewport_fixed_text_region_start = Some(text_hit_regions.len());
            viewport_fixed_content_started = true;
            current_clip = None;
            current_clip_context = None;
            below_text_decoration_commands = [None; 4];
            active_below_text_decoration = None;
            link_merge_allowed = false;
        }
        let clip_state = clip_cursor.clip_for_order(item.node_order);
        let clip_rect = clip_state.clip;
        if !item.visible {
            flush_line_through(
                &mut commands,
                &mut pending_line_through_rects,
                &mut pending_line_through_color,
                &mut pending_line_through_style,
            );
            below_text_decoration_commands = [None; 4];
            active_below_text_decoration = None;
            link_merge_allowed = false;
            continue;
        }
        if clip_rect != current_clip {
            flush_line_through(
                &mut commands,
                &mut pending_line_through_rects,
                &mut pending_line_through_color,
                &mut pending_line_through_style,
            );
            commands.push(DisplayCommand::SetClip { rect: clip_rect });
            current_clip = clip_rect;
            below_text_decoration_commands = [None; 4];
            active_below_text_decoration = None;
            link_merge_allowed = false;
        }
        if clip_state.context_id != current_clip_context {
            flush_line_through(
                &mut commands,
                &mut pending_line_through_rects,
                &mut pending_line_through_color,
                &mut pending_line_through_style,
            );
            commands.push(DisplayCommand::SetClipContext {
                context_id: clip_state.context_id,
            });
            current_clip_context = clip_state.context_id;
            below_text_decoration_commands = [None; 4];
            active_below_text_decoration = None;
            link_merge_allowed = false;
        }
        match item.kind {
            PaintItemKind::Box => {
                flush_line_through(
                    &mut commands,
                    &mut pending_line_through_rects,
                    &mut pending_line_through_color,
                    &mut pending_line_through_style,
                );
                let Some(fragment) = layout.boxes.get(item.fragment_index) else {
                    continue;
                };
                push_box_commands(
                    &mut commands,
                    fragment,
                    &layout.background_clip_paddings,
                    Some(fragment.node) != layout.canvas_background.source,
                );
                if is_hit_rect_available(
                    fragment.rect,
                    clip_rect,
                    !active_block_scroll_ports.is_empty(),
                ) {
                    let hit_test_item_index = hit_test_items.len();
                    hit_test_items.push(HitTestItem::Box {
                        node: fragment.node,
                        rect: fragment.rect,
                        clip_rect,
                        clip_context_id: encoded_clip_context_id(clip_state.context_id),
                        border_radii: fragment.border_radii,
                        border_radius_corners: fragment.border_radius_corners,
                        cursor: fragment.cursor,
                        pointer_enabled: fragment.pointer_events == acro_style::PointerEvents::Auto,
                    });
                    while block_scroll_ports
                        .get(next_block_scroll_port)
                        .is_some_and(|build| {
                            build.port.start_order.saturating_sub(1) < item.node_order
                        })
                    {
                        next_block_scroll_port += 1;
                    }
                    if let Some(build) = block_scroll_ports.get_mut(next_block_scroll_port) {
                        if build.port.start_order.saturating_sub(1) == item.node_order
                            && usize::try_from(build.port.source_box_index).ok()
                                == Some(item.fragment_index)
                        {
                            build.owner_hit_test_item = Some(hit_test_item_index);
                        }
                    }
                }
                below_text_decoration_commands = [None; 4];
                active_below_text_decoration = None;
                link_merge_allowed = false;
            }
            PaintItemKind::Image => {
                flush_line_through(
                    &mut commands,
                    &mut pending_line_through_rects,
                    &mut pending_line_through_color,
                    &mut pending_line_through_style,
                );
                let Some(fragment) = layout.images.get(item.fragment_index) else {
                    continue;
                };
                let region_index = if is_hit_rect_available(
                    fragment.rect,
                    clip_rect,
                    !active_block_scroll_ports.is_empty(),
                ) {
                    image_hit_regions.push(ImageHitRegion {
                        node: fragment.node,
                        resource: fragment.resource,
                        alt_text: fragment.alt_text,
                        rect: fragment.rect,
                        clip_rect,
                        clip_context_id: encoded_clip_context_id(clip_state.context_id),
                        cursor: fragment.cursor,
                    });
                    Some(image_hit_regions.len() - 1)
                } else {
                    None
                };
                let link_region_index = if let (Some(_), Some(target_node), Some(target)) = (
                    region_index,
                    fragment.link_node,
                    fragment.link_target.as_ref(),
                ) {
                    push_link_hit_region(
                        &mut link_hit_regions,
                        fragment.rect,
                        clip_rect,
                        target_node,
                        target,
                        link_merge_allowed,
                    )
                } else {
                    None
                };
                if let Some(region_index) = region_index {
                    hit_test_items.push(HitTestItem::Image {
                        region_index,
                        link_region_index,
                        clip_context_id: encoded_clip_context_id(clip_state.context_id),
                        pointer_enabled: fragment.pointer_events == acro_style::PointerEvents::Auto,
                    });
                }
                if let Some(resource) = fragment
                    .resource
                    .filter(|resource| image_resources.get(*resource).is_some())
                {
                    let (rect, uv_rect) = image_draw_geometry(
                        fragment.rect,
                        fragment.object_size,
                        fragment.object_position,
                    );
                    commands.push(DisplayCommand::DrawImage {
                        resource,
                        rect,
                        uv_rect,
                    });
                } else {
                    commands.push(DisplayCommand::FillRect {
                        rect: fragment.rect,
                        color: Color::rgb(224, 224, 224),
                    });
                }
                below_text_decoration_commands = [None; 4];
                active_below_text_decoration = None;
                link_merge_allowed = link_region_index.is_some();
            }
            PaintItemKind::Text => {
                let Some(fragment) = layout.text.get(item.fragment_index) else {
                    continue;
                };
                let line_through_rects = if fragment
                    .text_decoration_line
                    .contains(TextDecorationLine::LineThrough)
                    && is_hittable_rect(fragment.rect)
                {
                    let strike_rect = Rect::new(
                        fragment.rect.origin.x,
                        fragment.rect.origin.y + ((fragment.rect.size.height - 1.0).max(0.0) * 0.5),
                        fragment.rect.size.width,
                        1.0,
                    );
                    match fragment.text_decoration_style {
                        TextDecorationStyle::Solid => [None, Some(strike_rect)],
                        TextDecorationStyle::Double => [
                            Some(Rect::new(
                                strike_rect.origin.x,
                                strike_rect.origin.y - 2.0,
                                strike_rect.size.width,
                                strike_rect.size.height,
                            )),
                            Some(strike_rect),
                        ],
                    }
                } else {
                    [None; 2]
                };
                let can_defer_line_through = fragment.clip_rect.is_none()
                    && line_through_rects[1].is_some()
                    && (clip_rect.is_none_or(|clip| is_visible_rect(fragment.rect, Some(clip))));
                let can_merge_pending_line_through = can_defer_line_through
                    && pending_line_through_style == Some(fragment.text_decoration_style)
                    && pending_line_through_color == Some(fragment.text_decoration_color)
                    && pending_line_through_rects
                        .iter()
                        .zip(line_through_rects.iter())
                        .all(|(previous, next)| match (*previous, *next) {
                            (Some(previous), Some(next)) => {
                                previous.origin.y == next.origin.y
                                    && previous.origin.x + previous.size.width <= next.origin.x
                            }
                            (None, None) => true,
                            _ => false,
                        });
                if !can_merge_pending_line_through {
                    flush_line_through(
                        &mut commands,
                        &mut pending_line_through_rects,
                        &mut pending_line_through_color,
                        &mut pending_line_through_style,
                    );
                }
                let image_alt_text = hit_test_items.last().is_some_and(|item| match item {
                    HitTestItem::Image { region_index, .. } => {
                        image_hit_regions.get(*region_index).is_some_and(|image| {
                            image.node == fragment.node && image.alt_text == Some(fragment.source)
                        })
                    }
                    HitTestItem::Box { .. } | HitTestItem::Text { .. } => false,
                });
                // Rendered fallback text belongs to the atomic image hit target.
                let mut fragment_hit_rect = fragment.rect;
                let leading_collapsed_spacing = fragment.leading_collapsed_spacing.max(0.0);
                fragment_hit_rect.origin.x = (f64::from(fragment_hit_rect.origin.x)
                    - f64::from(leading_collapsed_spacing))
                .max(-f64::from(f32::MAX)) as f32;
                fragment_hit_rect.size.width = (f64::from(fragment_hit_rect.size.width)
                    + f64::from(leading_collapsed_spacing)
                    + f64::from(fragment.trailing_spacing.max(0.0))
                    + f64::from(fragment.collapsed_spacing.max(0.0)))
                .min(f64::from(f32::MAX)) as f32;
                let region_index = if fragment.selectable
                    && !image_alt_text
                    && is_hit_rect_available(
                        fragment_hit_rect,
                        clip_rect,
                        !active_block_scroll_ports.is_empty(),
                    ) {
                    layout
                        .text_sources
                        .source_range_for_rendered(fragment.source, fragment.range)
                        .map(|source_range| {
                            text_hit_regions.push(TextHitRegion {
                                node: fragment.node,
                                source: fragment.source,
                                direction: fragment.direction,
                                range: source_range,
                                rendered_range: fragment.range,
                                shaped_text: fragment.shaped_text,
                                rect: fragment_hit_rect,
                                clip_rect,
                                clip_context_id: encoded_clip_context_id(clip_state.context_id),
                                cursor: fragment.cursor,
                                selection_enabled: fragment.selection_enabled,
                                letter_spacing: fragment.letter_spacing,
                                trailing_spacing: fragment.trailing_spacing,
                                collapsed_spacing: fragment.collapsed_spacing,
                                leading_collapsed_spacing: fragment.leading_collapsed_spacing,
                            });
                            text_hit_regions.len() - 1
                        })
                } else {
                    None
                };
                let link_region_index = if let (Some(_), Some(target_node), Some(target)) = (
                    region_index,
                    fragment.link_node,
                    fragment.link_target.as_ref(),
                ) {
                    push_link_hit_region(
                        &mut link_hit_regions,
                        fragment_hit_rect,
                        clip_rect,
                        target_node,
                        target,
                        link_merge_allowed,
                    )
                } else {
                    None
                };
                if let Some(region_index) = region_index {
                    hit_test_items.push(HitTestItem::Text {
                        region_index,
                        link_region_index,
                        clip_context_id: encoded_clip_context_id(clip_state.context_id),
                        pointer_enabled: fragment.pointer_events == acro_style::PointerEvents::Auto,
                    });
                }
                let (underline_lower, overline_upper) = if is_hittable_rect(fragment.rect) {
                    let underline = fragment
                        .text_decoration_line
                        .contains(TextDecorationLine::Underline)
                        .then(|| {
                            Rect::new(
                                fragment.rect.origin.x,
                                fragment.rect.origin.y + (fragment.rect.size.height - 1.0).max(0.0),
                                fragment.rect.size.width,
                                1.0,
                            )
                        });
                    let overline = fragment
                        .text_decoration_line
                        .contains(TextDecorationLine::Overline)
                        .then(|| {
                            Rect::new(
                                fragment.rect.origin.x,
                                fragment.rect.origin.y,
                                fragment.rect.size.width,
                                1.0,
                            )
                        });
                    (underline, overline)
                } else {
                    (None, None)
                };
                let below_text_decoration_rects = match fragment.text_decoration_style {
                    TextDecorationStyle::Solid => [None, underline_lower, None, overline_upper],
                    TextDecorationStyle::Double => [
                        underline_lower.map(|rect| {
                            Rect::new(
                                rect.origin.x,
                                rect.origin.y - 2.0,
                                rect.size.width,
                                rect.size.height,
                            )
                        }),
                        underline_lower,
                        overline_upper,
                        overline_upper.map(|rect| {
                            Rect::new(
                                rect.origin.x,
                                rect.origin.y + 2.0,
                                rect.size.width,
                                rect.size.height,
                            )
                        }),
                    ],
                };
                if below_text_decoration_rects.iter().any(Option::is_some) {
                    let current_decoration = (
                        fragment.text_decoration_line,
                        fragment.text_decoration_style,
                    );
                    if active_below_text_decoration != Some(current_decoration) {
                        below_text_decoration_commands = [None; 4];
                        active_below_text_decoration = Some(current_decoration);
                    }
                    let mut decoration_merged = false;
                    for (line_index, decoration_rect) in
                        below_text_decoration_rects.into_iter().enumerate()
                    {
                        let Some(decoration_rect) = decoration_rect else {
                            continue;
                        };
                        if let Some(index) = below_text_decoration_commands[line_index] {
                            if let Some(DisplayCommand::FillRect { rect, color }) =
                                commands.get_mut(index)
                            {
                                if *color == fragment.text_decoration_color
                                    && rect.origin.y == decoration_rect.origin.y
                                    && rect.origin.x + rect.size.width <= decoration_rect.origin.x
                                {
                                    rect.size.width = decoration_rect.origin.x
                                        + decoration_rect.size.width
                                        - rect.origin.x;
                                    decoration_merged = true;
                                }
                            }
                        }
                        if !decoration_merged {
                            commands.push(DisplayCommand::FillRect {
                                rect: decoration_rect,
                                color: fragment.text_decoration_color,
                            });
                            below_text_decoration_commands[line_index] = Some(commands.len() - 1);
                        }
                        decoration_merged = false;
                    }
                } else {
                    below_text_decoration_commands = [None; 4];
                    active_below_text_decoration = None;
                }
                let text_clip = fragment.clip_rect.map_or(clip_rect, |local_clip| {
                    match (clip_rect, AxisClip::both(local_clip)) {
                        (Some(parent), local) => parent.intersection(local),
                        (None, local) => Some(local),
                    }
                });
                if fragment.clip_rect.is_none() || text_clip.is_some() {
                    if fragment.clip_rect.is_some() {
                        commands.push(DisplayCommand::SetClip { rect: text_clip });
                    }
                    commands.push(DisplayCommand::DrawText {
                        source: fragment.source,
                        range: fragment.range,
                        shaped_text: fragment.shaped_text,
                        origin: fragment.rect.origin,
                        baseline_y: fragment.baseline_y,
                        color: fragment.color,
                        font_size: fragment.font_size,
                        font_weight: fragment.font_weight,
                        italic: fragment.italic,
                        letter_spacing: fragment.letter_spacing,
                    });
                    if line_through_rects[1].is_some() {
                        if can_defer_line_through {
                            if can_merge_pending_line_through {
                                for (previous, next) in pending_line_through_rects
                                    .iter_mut()
                                    .zip(line_through_rects)
                                {
                                    if let (Some(previous), Some(next)) = (previous, next) {
                                        previous.size.width =
                                            next.origin.x + next.size.width - previous.origin.x;
                                    }
                                }
                            } else {
                                pending_line_through_rects = line_through_rects;
                                pending_line_through_color = Some(fragment.text_decoration_color);
                                pending_line_through_style = Some(fragment.text_decoration_style);
                            }
                        } else {
                            for rect in line_through_rects.into_iter().flatten() {
                                commands.push(DisplayCommand::FillRect {
                                    rect,
                                    color: fragment.text_decoration_color,
                                });
                            }
                        }
                    }
                    if fragment.clip_rect.is_some() {
                        commands.push(DisplayCommand::SetClip { rect: clip_rect });
                    }
                }
                link_merge_allowed = link_region_index.is_some();
            }
            PaintItemKind::TextInputSelection => {
                flush_line_through(
                    &mut commands,
                    &mut pending_line_through_rects,
                    &mut pending_line_through_color,
                    &mut pending_line_through_style,
                );
                if let Some(selection) = layout.text_input_selection.as_ref() {
                    let selection_clip =
                        clip_rect.map_or(Some(AxisClip::both(selection.clip_rect)), |parent| {
                            Some(parent.intersection_or_empty(AxisClip::both(selection.clip_rect)))
                        });
                    for rect in
                        std::iter::once(&selection.rect).chain(selection.additional_rects.iter())
                    {
                        if !is_visible_rect(*rect, selection_clip) {
                            continue;
                        }
                        commands.push(DisplayCommand::SetClip {
                            rect: selection_clip,
                        });
                        commands.push(DisplayCommand::FillRect {
                            rect: *rect,
                            color: Color::rgb(173, 216, 255),
                        });
                        commands.push(DisplayCommand::SetClip { rect: clip_rect });
                    }
                }
                below_text_decoration_commands = [None; 4];
                active_below_text_decoration = None;
                link_merge_allowed = false;
            }
            PaintItemKind::TextInputCaret => {
                flush_line_through(
                    &mut commands,
                    &mut pending_line_through_rects,
                    &mut pending_line_through_color,
                    &mut pending_line_through_style,
                );
                if let Some(caret) = layout.text_input_caret {
                    let caret_clip =
                        clip_rect.map_or(Some(AxisClip::both(caret.clip_rect)), |parent| {
                            Some(parent.intersection_or_empty(AxisClip::both(caret.clip_rect)))
                        });
                    if is_visible_rect(caret.rect, caret_clip) {
                        commands.push(DisplayCommand::SetClip { rect: caret_clip });
                        commands.push(DisplayCommand::FillRect {
                            rect: caret.rect,
                            color: caret.color,
                        });
                        commands.push(DisplayCommand::SetClip { rect: clip_rect });
                    }
                }
                below_text_decoration_commands = [None; 4];
                active_below_text_decoration = None;
                link_merge_allowed = false;
            }
        }
    }

    flush_line_through(
        &mut commands,
        &mut pending_line_through_rects,
        &mut pending_line_through_color,
        &mut pending_line_through_style,
    );
    while let Some(index) = active_block_scroll_ports.pop() {
        block_scroll_ports[index].command_end = commands.len();
        block_scroll_ports[index].hit_test_item_end = hit_test_items.len();
    }
    while let Some(index) = active_opacity_groups.pop() {
        opacity_groups[index].command_end = commands.len();
    }
    while next_opacity_group < opacity_groups.len() {
        opacity_groups[next_opacity_group].command_start = commands.len();
        opacity_groups[next_opacity_group].command_end = commands.len();
        next_opacity_group += 1;
    }
    while let Some(build) = block_scroll_ports.get_mut(next_block_scroll_port) {
        build.command_start = commands.len();
        build.command_end = commands.len();
        build.hit_test_item_start = hit_test_items.len();
        build.hit_test_item_end = hit_test_items.len();
        next_block_scroll_port += 1;
    }

    let mut peak_clip_stack_capacity_bytes = clip_cursor.capacity_bytes();
    drop(clip_cursor);
    let main_commands_end = commands.len();
    let mut opacity_outline_commands = Vec::new();
    let mut viewport_fixed_outline_command_start = None;
    if outlined_fragment_count != 0 {
        next_block_scroll_port = 0;
        next_opacity_group = 0;
        active_opacity_groups.clear();
        let mut outline_clip_cursor = ClipContextCursor::new(&layout.clip_contexts);
        let mut outline_clip = viewport_fixed_page_clip.unwrap_or(current_clip);
        let mut outline_clip_context =
            viewport_fixed_page_clip_context.unwrap_or(current_clip_context);
        let mut outline_fixed_content_started = false;
        for item in &layout.paint_order {
            while active_opacity_groups
                .last()
                .is_some_and(|index: &usize| opacity_groups[*index].end_order <= item.node_order)
            {
                active_opacity_groups.pop();
            }
            while layout
                .opacity_groups
                .get(next_opacity_group)
                .is_some_and(|group| group.start_order <= item.node_order)
            {
                let index = next_opacity_group;
                next_opacity_group += 1;
                if layout.opacity_groups[index].end_order > item.node_order {
                    active_opacity_groups.push(index);
                }
            }
            while active_block_scroll_ports
                .last()
                .is_some_and(|index: &usize| {
                    block_scroll_ports[*index].port.end_order <= item.node_order
                })
            {
                let index = active_block_scroll_ports.pop().expect("active port exists");
                block_scroll_ports[index].outline_command_end = commands.len();
            }
            while block_scroll_ports
                .get(next_block_scroll_port)
                .is_some_and(|build| build.port.start_order <= item.node_order)
            {
                let index = next_block_scroll_port;
                next_block_scroll_port += 1;
                block_scroll_ports[index].outline_command_start = commands.len();
                if block_scroll_ports[index].port.end_order <= item.node_order {
                    block_scroll_ports[index].outline_command_end = commands.len();
                } else {
                    active_block_scroll_ports.push(index);
                }
            }
            if !outline_fixed_content_started
                && layout
                    .viewport_fixed_start_order
                    .is_some_and(|start| item.node_order >= start)
            {
                viewport_fixed_outline_command_start = Some(commands.len());
                outline_fixed_content_started = true;
                outline_clip = current_clip;
                outline_clip_context = current_clip_context;
            }
            if !item.visible || item.kind != PaintItemKind::Box {
                continue;
            }
            let Some(fragment) = layout.boxes.get(item.fragment_index) else {
                continue;
            };
            if !fragment.outline.is_painted() {
                continue;
            }

            let clip_state = outline_clip_cursor.clip_for_order(item.node_order);
            if clip_state.clip != outline_clip {
                commands.push(DisplayCommand::SetClip {
                    rect: clip_state.clip,
                });
                outline_clip = clip_state.clip;
            }
            if clip_state.context_id != outline_clip_context {
                commands.push(DisplayCommand::SetClipContext {
                    context_id: clip_state.context_id,
                });
                outline_clip_context = clip_state.context_id;
            }
            let outline_command_start = commands.len();
            push_outline_commands(&mut commands, fragment);
            if let Some(group_index) = active_opacity_groups.last().copied() {
                for command_index in outline_command_start..commands.len() {
                    if matches!(
                        commands.get(command_index),
                        Some(
                            DisplayCommand::FillRect { .. }
                                | DisplayCommand::FillRoundedRect { .. }
                                | DisplayCommand::FillRoundedBorder { .. }
                        )
                    ) {
                        opacity_outline_commands.push(PaintOpacityOutlineCommand {
                            group_index: u32::try_from(group_index).unwrap_or(u32::MAX),
                            command_index,
                            clip_rect: clip_state.clip,
                            clip_context_id: clip_state
                                .context_id
                                .and_then(|id| u32::try_from(id).ok()),
                        });
                    }
                }
            }
        }
        if viewport_fixed_marker_index.is_some() && !outline_fixed_content_started {
            viewport_fixed_outline_command_start = Some(commands.len());
            outline_clip = current_clip;
            outline_clip_context = current_clip_context;
        }
        while let Some(index) = active_block_scroll_ports.pop() {
            block_scroll_ports[index].outline_command_end = commands.len();
        }
        while let Some(build) = block_scroll_ports.get_mut(next_block_scroll_port) {
            build.outline_command_start = commands.len();
            build.outline_command_end = commands.len();
            next_block_scroll_port += 1;
        }
        if outline_clip != current_clip {
            commands.push(DisplayCommand::SetClip { rect: current_clip });
        }
        if outline_clip_context != current_clip_context {
            commands.push(DisplayCommand::SetClipContext {
                context_id: current_clip_context,
            });
        }
        peak_clip_stack_capacity_bytes =
            peak_clip_stack_capacity_bytes.max(outline_clip_cursor.capacity_bytes());
    } else {
        for build in &mut block_scroll_ports {
            build.outline_command_start = commands.len();
            build.outline_command_end = commands.len();
        }
    }

    if let (Some(marker_index), Some(fixed_outline_start)) = (
        viewport_fixed_marker_index,
        viewport_fixed_outline_command_start,
    ) {
        let fixed_main_command_count = main_commands_end.saturating_sub(marker_index);
        let page_outline_command_count = fixed_outline_start.saturating_sub(main_commands_end);
        if page_outline_command_count != 0 {
            commands[marker_index..fixed_outline_start].rotate_right(page_outline_command_count);
            for build in &mut block_scroll_ports {
                build.outline_command_start = move_page_outline_index_before_fixed(
                    build.outline_command_start,
                    main_commands_end,
                    fixed_outline_start,
                    fixed_main_command_count,
                );
                build.outline_command_end = move_page_outline_index_before_fixed(
                    build.outline_command_end,
                    main_commands_end,
                    fixed_outline_start,
                    fixed_main_command_count,
                );
            }
            for outline in &mut opacity_outline_commands {
                outline.command_index = move_page_outline_index_before_fixed(
                    outline.command_index,
                    main_commands_end,
                    fixed_outline_start,
                    fixed_main_command_count,
                );
            }
        }
    }

    opacity_outline_commands
        .sort_unstable_by_key(|outline| (outline.group_index, outline.command_index));
    let mut outline_sidecar_index = 0;
    for (group_index, group) in opacity_groups.iter_mut().enumerate() {
        group.outline_command_start = outline_sidecar_index;
        while opacity_outline_commands
            .get(outline_sidecar_index)
            .is_some_and(|outline| outline.group_index == group_index as u32)
        {
            outline_sidecar_index += 1;
        }
        group.outline_command_end = outline_sidecar_index;
    }

    let peak_block_scroll_port_scratch_capacity_bytes = block_scroll_ports
        .capacity()
        .saturating_mul(std::mem::size_of::<BlockScrollPortBuild>())
        .saturating_add(
            active_block_scroll_ports
                .capacity()
                .saturating_mul(std::mem::size_of::<usize>()),
        );
    let peak_opacity_group_scratch_capacity_bytes = active_opacity_groups
        .capacity()
        .saturating_mul(std::mem::size_of::<usize>());
    debug_assert!(
        commands.len() <= reserved_command_capacity,
        "display-list command reservation underestimated output"
    );

    let block_scroll_ports = block_scroll_ports
        .into_iter()
        .enumerate()
        .map(|(port_index, build)| PaintBlockScrollPort {
            port_index: u32::try_from(port_index).unwrap_or(u32::MAX),
            node: build.port.node,
            start_order: build.port.start_order,
            end_order: build.port.end_order,
            clip_context_id: u32::try_from(build.port.clip_context_id).unwrap_or(u32::MAX),
            viewport_rect: build.port.viewport_rect,
            max_scroll_y: build.port.max_scroll_y,
            max_scroll_x: build.port.max_scroll_x,
            command_start: build.command_start,
            command_end: build.command_end,
            outline_command_start: build.outline_command_start,
            outline_command_end: build.outline_command_end,
            hit_test_item_start: build.hit_test_item_start,
            hit_test_item_end: build.hit_test_item_end,
            owner_hit_test_item: build.owner_hit_test_item,
        })
        .collect();

    DisplayList {
        commands,
        viewport_fixed_hit_test_start,
        viewport_fixed_text_region_start,
        clip_contexts: layout.clip_contexts.clone(),
        text_sources: layout.text_sources.clone(),
        image_resources: image_resources.clone(),
        link_hit_regions,
        image_hit_regions,
        text_hit_regions,
        text_input_hit_region: layout.text_input_hit_fragment.clone(),
        textarea_scroll_hit_regions: layout.textarea_scroll_hit_regions.clone(),
        block_scroll_ports,
        opacity_groups,
        opacity_outline_commands,
        hit_test_items,
        copy_text_nodes: layout.copy_text_nodes.clone(),
        canvas_cursor: layout.canvas_cursor,
        peak_clip_stack_capacity_bytes,
        peak_block_scroll_port_scratch_capacity_bytes,
        peak_opacity_group_scratch_capacity_bytes,
    }
}

fn encoded_clip_context_id(context_id: Option<usize>) -> u32 {
    context_id
        .and_then(|id| u32::try_from(id).ok())
        .unwrap_or(NO_CLIP_CONTEXT_ID)
}

fn push_box_commands(
    commands: &mut Vec<DisplayCommand>,
    fragment: &acro_layout::BoxFragment,
    background_clip_paddings: &[[f32; 4]],
    paint_background: bool,
) {
    let background_padding = fragment
        .background_clip_padding
        .and_then(|index| index.get().checked_sub(1))
        .and_then(|index| background_clip_paddings.get(index as usize))
        .copied()
        .unwrap_or([0.0; 4]);
    let background_clip_insets = fragment
        .background_clip
        .insets(fragment.border.used_widths(), background_padding);
    let rounded_rect = fragment
        .border_radii
        .iter()
        .any(|radius| {
            radius.x.is_finite() && radius.x > 0.0 || radius.y.is_finite() && radius.y > 0.0
        })
        .then(|| {
            RoundedRect::masked(
                fragment.rect,
                fragment.border_radii,
                fragment.border_radius_corners,
            )
        });
    let background_rect = if background_clip_insets == [0.0; 4] {
        fragment.rect
    } else {
        RoundedRect::uniform(fragment.rect, 0.0)
            .inset(background_clip_insets)
            .rect
    };
    let background_rounded_rect = rounded_rect.map(|rounded_rect| {
        if background_clip_insets == [0.0; 4] {
            rounded_rect
        } else {
            rounded_rect.inset(background_clip_insets)
        }
    });
    if paint_background && fragment.background.a != 0 && fragment.rect.size.height > 0.0 {
        if let Some(rounded_rect) = background_rounded_rect {
            commands.push(DisplayCommand::FillRoundedRect {
                rounded_rect,
                color: fragment.background,
            });
        } else {
            commands.push(DisplayCommand::FillRect {
                rect: background_rect,
                color: fragment.background,
            });
        }
    }

    let [top, right, bottom, left] = fragment.border.used_widths();
    let rect = fragment.rect;
    let width = rect.size.width.max(0.0);
    let height = rect.size.height.max(0.0);
    if width == 0.0 || height == 0.0 {
        return;
    }

    let top = top.min(height);
    let bottom = bottom.min(height - top);
    let left = left.min(width);
    let right = right.min(width - left);

    if let Some(outer) = rounded_rect {
        if top > 0.0 || right > 0.0 || bottom > 0.0 || left > 0.0 {
            commands.push(DisplayCommand::FillRoundedBorder {
                outer,
                inner: outer.inset([top, right, bottom, left]),
                solid_sides: fragment.border.solid_sides(),
                colors: fragment.border.colors,
            });
        }
        return;
    }
    if (top > 0.0 || right > 0.0 || bottom > 0.0 || left > 0.0)
        && fragment
            .border
            .colors
            .iter()
            .any(|color| *color != fragment.border.colors[0])
    {
        let outer = RoundedRect::uniform(rect, 0.0);
        commands.push(DisplayCommand::FillRoundedBorder {
            outer,
            inner: outer.inset([top, right, bottom, left]),
            solid_sides: fragment.border.solid_sides(),
            colors: fragment.border.colors,
        });
        return;
    }
    push_border_rect(
        commands,
        Rect::new(rect.origin.x, rect.origin.y, width, top),
        fragment.border.colors[0],
    );
    push_border_rect(
        commands,
        Rect::new(
            rect.origin.x,
            rect.origin.y + height - bottom,
            width,
            bottom,
        ),
        fragment.border.colors[2],
    );
    let inner_height = height - top - bottom;
    push_border_rect(
        commands,
        Rect::new(rect.origin.x, rect.origin.y + top, left, inner_height),
        fragment.border.colors[3],
    );
    push_border_rect(
        commands,
        Rect::new(
            rect.origin.x + width - right,
            rect.origin.y + top,
            right,
            inner_height,
        ),
        fragment.border.colors[1],
    );
}

fn positioned_object_rect(
    element_rect: Rect,
    object_size: acro_geometry::Size,
    object_position: ObjectPosition,
) -> Rect {
    let horizontal_free_space = element_rect.size.width - object_size.width;
    let vertical_free_space = element_rect.size.height - object_size.height;
    let horizontal_offset = if object_position.horizontal_from_far_edge() {
        position_offset(
            object_position.horizontal(),
            f64::from(horizontal_free_space),
            true,
        ) as f32
    } else {
        horizontal_free_space
            * (position_percent(object_position.horizontal()).unwrap_or(50.0) / 100.0)
    };
    let vertical_offset = if object_position.vertical_from_far_edge() {
        position_offset(
            object_position.vertical(),
            f64::from(vertical_free_space),
            true,
        ) as f32
    } else {
        vertical_free_space * (position_percent(object_position.vertical()).unwrap_or(50.0) / 100.0)
    };
    Rect::new(
        element_rect.origin.x + horizontal_offset,
        element_rect.origin.y + vertical_offset,
        object_size.width,
        object_size.height,
    )
}

fn rect_has_finite_bounds(rect: Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
        && rect.size.width >= 0.0
        && rect.size.height >= 0.0
        && (rect.origin.x + rect.size.width).is_finite()
        && (rect.origin.y + rect.size.height).is_finite()
}

fn empty_rect_at_finite_origin(rect: Rect) -> Rect {
    Rect::new(
        if rect.origin.x.is_finite() {
            rect.origin.x
        } else {
            0.0
        },
        if rect.origin.y.is_finite() {
            rect.origin.y
        } else {
            0.0
        },
        0.0,
        0.0,
    )
}

fn valid_position_percent(value: f32) -> f32 {
    if value.is_finite() { value } else { 50.0 }
}

fn position_percent(position: LengthPercentage) -> Option<f32> {
    match position {
        LengthPercentage::Percentage(value) => Some(valid_position_percent(value)),
        LengthPercentage::Length(_) => None,
    }
}

fn image_draw_geometry(
    element_rect: Rect,
    object_size: acro_geometry::Size,
    object_position: ObjectPosition,
) -> (Rect, Rect) {
    let full_uv_rect = Rect::new(0.0, 0.0, 1.0, 1.0);
    if !rect_has_finite_bounds(element_rect) {
        return (empty_rect_at_finite_origin(element_rect), full_uv_rect);
    }
    let horizontal_percent = position_percent(object_position.horizontal());
    let vertical_percent = position_percent(object_position.vertical());
    let position_is_within_box =
        horizontal_percent
            .zip(vertical_percent)
            .is_some_and(|(horizontal, vertical)| {
                (0.0..=100.0).contains(&horizontal) && (0.0..=100.0).contains(&vertical)
            });
    if position_is_within_box
        && object_size.width <= element_rect.size.width
        && object_size.height <= element_rect.size.height
    {
        let object_rect = positioned_object_rect(element_rect, object_size, object_position);
        if rect_has_finite_bounds(object_rect) {
            return (object_rect, full_uv_rect);
        }
    }

    if !object_size.width.is_finite()
        || !object_size.height.is_finite()
        || object_size.width <= 0.0
        || object_size.height <= 0.0
        || !element_rect.size.width.is_finite()
        || !element_rect.size.height.is_finite()
        || element_rect.size.width < 0.0
        || element_rect.size.height < 0.0
    {
        return (element_rect, full_uv_rect);
    }

    if !position_is_within_box {
        return clipped_out_of_range_object_geometry(element_rect, object_size, object_position);
    }

    let object_rect = positioned_object_rect(element_rect, object_size, object_position);
    let element_right = element_rect.origin.x + element_rect.size.width;
    let element_bottom = element_rect.origin.y + element_rect.size.height;
    let object_right = object_rect.origin.x + object_rect.size.width;
    let object_bottom = object_rect.origin.y + object_rect.size.height;
    if !rect_has_finite_bounds(object_rect) {
        return (element_rect, full_uv_rect);
    }

    let clipped_left = object_rect.origin.x.max(element_rect.origin.x);
    let clipped_top = object_rect.origin.y.max(element_rect.origin.y);
    let clipped_right = object_right.min(element_right);
    let clipped_bottom = object_bottom.min(element_bottom);
    let clipped_width = (clipped_right - clipped_left).clamp(0.0, object_size.width);
    let clipped_height = (clipped_bottom - clipped_top).clamp(0.0, object_size.height);
    let uv_rect = Rect::new(
        ((clipped_left - object_rect.origin.x) / object_size.width).clamp(0.0, 1.0),
        ((clipped_top - object_rect.origin.y) / object_size.height).clamp(0.0, 1.0),
        (clipped_width / object_size.width).clamp(0.0, 1.0),
        (clipped_height / object_size.height).clamp(0.0, 1.0),
    );
    (
        Rect::new(clipped_left, clipped_top, clipped_width, clipped_height),
        uv_rect,
    )
}

fn clipped_out_of_range_object_geometry(
    element_rect: Rect,
    object_size: acro_geometry::Size,
    object_position: ObjectPosition,
) -> (Rect, Rect) {
    if !element_rect.origin.x.is_finite()
        || !element_rect.origin.y.is_finite()
        || !element_rect.size.width.is_finite()
        || !element_rect.size.height.is_finite()
        || element_rect.size.width < 0.0
        || element_rect.size.height < 0.0
    {
        return (element_rect, Rect::new(0.0, 0.0, 1.0, 1.0));
    }

    let element_left = f64::from(element_rect.origin.x);
    let element_top = f64::from(element_rect.origin.y);
    let element_right = element_left + f64::from(element_rect.size.width);
    let element_bottom = element_top + f64::from(element_rect.size.height);
    let object_width = f64::from(object_size.width);
    let object_height = f64::from(object_size.height);
    let object_left = element_left
        + position_offset(
            object_position.horizontal(),
            f64::from(element_rect.size.width) - object_width,
            object_position.horizontal_from_far_edge(),
        );
    let object_top = element_top
        + position_offset(
            object_position.vertical(),
            f64::from(element_rect.size.height) - object_height,
            object_position.vertical_from_far_edge(),
        );
    let object_right = object_left + object_width;
    let object_bottom = object_top + object_height;

    let clipped_left = object_left.max(element_left).min(element_right);
    let clipped_top = object_top.max(element_top).min(element_bottom);
    let clipped_right = object_right.min(element_right).max(element_left);
    let clipped_bottom = object_bottom.min(element_bottom).max(element_top);
    let clipped_width = (clipped_right - clipped_left).clamp(0.0, object_width);
    let clipped_height = (clipped_bottom - clipped_top).clamp(0.0, object_height);
    let uv_rect = Rect::new(
        ((clipped_left - object_left) / object_width).clamp(0.0, 1.0) as f32,
        ((clipped_top - object_top) / object_height).clamp(0.0, 1.0) as f32,
        (clipped_width / object_width).clamp(0.0, 1.0) as f32,
        (clipped_height / object_height).clamp(0.0, 1.0) as f32,
    );
    (
        Rect::new(
            clipped_left as f32,
            clipped_top as f32,
            clipped_width as f32,
            clipped_height as f32,
        ),
        uv_rect,
    )
}

fn position_offset(position: LengthPercentage, free_space: f64, from_far_edge: bool) -> f64 {
    let offset = match position {
        LengthPercentage::Length(value) if value.is_finite() => f64::from(value),
        LengthPercentage::Length(_) => free_space * 0.5,
        LengthPercentage::Percentage(value) => {
            free_space * f64::from(valid_position_percent(value)) / 100.0
        }
    };
    if from_far_edge {
        free_space - offset
    } else {
        offset
    }
}

fn is_hittable_rect(rect: Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
        && rect.size.width > 0.0
        && rect.size.height > 0.0
}

fn flush_line_through(
    commands: &mut Vec<DisplayCommand>,
    rects: &mut [Option<Rect>; 2],
    color: &mut Option<Color>,
    style: &mut Option<TextDecorationStyle>,
) {
    if let Some(color) = color.take() {
        for rect in rects.iter_mut().filter_map(Option::take) {
            commands.push(DisplayCommand::FillRect { rect, color });
        }
    } else {
        *rects = [None; 2];
    }
    *style = None;
}

fn is_visible_rect(rect: Rect, clip_rect: Option<AxisClip>) -> bool {
    is_hittable_rect(rect) && clip_rect.is_none_or(|clip| clip.intersect_rect(rect).is_some())
}

fn is_hit_rect_available(rect: Rect, clip_rect: Option<AxisClip>, in_scroll_content: bool) -> bool {
    is_hittable_rect(rect) && (in_scroll_content || is_visible_rect(rect, clip_rect))
}

fn push_link_hit_region(
    regions: &mut Vec<LinkHitRegion>,
    rect: Rect,
    clip_rect: Option<AxisClip>,
    target_node: NodeId,
    target: &Arc<str>,
    allow_merge: bool,
) -> Option<usize> {
    if !is_hittable_rect(rect) {
        return None;
    }
    if allow_merge {
        if let Some(previous) = regions.last_mut() {
            if previous.target_node == target_node
                && Arc::ptr_eq(&previous.target, target)
                && previous.clip_rect == clip_rect
                && previous.rect.origin.y == rect.origin.y
                && previous.rect.origin.x + previous.rect.size.width <= rect.origin.x
            {
                previous.rect.size.width = rect.origin.x + rect.size.width - previous.rect.origin.x;
                previous.rect.size.height = previous.rect.size.height.max(rect.size.height);
                return Some(regions.len() - 1);
            }
        }
    }
    regions.push(LinkHitRegion {
        target_node,
        rect,
        clip_rect,
        target: Arc::clone(target),
    });
    Some(regions.len() - 1)
}

fn outline_command_capacity(fragment: &acro_layout::BoxFragment) -> usize {
    if !fragment.outline.is_painted() {
        return 0;
    }
    if fragment.border_radii.iter().any(|radius| {
        radius.x.is_finite() && radius.x > 0.0 || radius.y.is_finite() && radius.y > 0.0
    }) {
        1
    } else {
        4
    }
}

fn push_outline_commands(commands: &mut Vec<DisplayCommand>, fragment: &acro_layout::BoxFragment) {
    let outline = fragment.outline;
    let width = outline.used_width();
    let rect = fragment.rect;
    if !outline.is_painted()
        || !width.is_finite()
        || !outline.offset.is_finite()
        || outline.offset.abs() > acro_style::MAX_OUTLINE_OFFSET_PX
        || !rect.origin.x.is_finite()
        || !rect.origin.y.is_finite()
        || !rect.size.width.is_finite()
        || !rect.size.height.is_finite()
        || rect.size.width < 0.0
        || rect.size.height < 0.0
    {
        return;
    }

    let horizontal_offset = outline.offset.max(-rect.size.width * 0.5);
    let vertical_offset = outline.offset.max(-rect.size.height * 0.5);
    let inner_rect = Rect::new(
        rect.origin.x - horizontal_offset,
        rect.origin.y - vertical_offset,
        (rect.size.width + horizontal_offset * 2.0).max(0.0),
        (rect.size.height + vertical_offset * 2.0).max(0.0),
    );
    let outer_x_offset = horizontal_offset + width;
    let outer_y_offset = vertical_offset + width;
    let outer_rect = Rect::new(
        rect.origin.x - outer_x_offset,
        rect.origin.y - outer_y_offset,
        rect.size.width + outer_x_offset * 2.0,
        rect.size.height + outer_y_offset * 2.0,
    );
    if !is_hittable_rect(outer_rect)
        || !inner_rect.origin.x.is_finite()
        || !inner_rect.origin.y.is_finite()
        || !inner_rect.size.width.is_finite()
        || !inner_rect.size.height.is_finite()
    {
        return;
    }

    let rounded = fragment.border_radii.iter().any(|radius| {
        radius.x.is_finite() && radius.x > 0.0 || radius.y.is_finite() && radius.y > 0.0
    });
    if rounded {
        let inner_radii = fragment.border_radii.map(|radius| {
            CornerRadius::new(
                (radius.x.max(0.0) + horizontal_offset).max(0.0),
                (radius.y.max(0.0) + vertical_offset).max(0.0),
            )
        });
        let outer_radii =
            inner_radii.map(|radius| CornerRadius::new(radius.x + width, radius.y + width));
        if outer_radii
            .iter()
            .chain(inner_radii.iter())
            .any(|radius| !radius.x.is_finite() || !radius.y.is_finite())
        {
            return;
        }
        commands.push(DisplayCommand::FillRoundedBorder {
            outer: RoundedRect::masked(outer_rect, outer_radii, fragment.border_radius_corners),
            inner: RoundedRect::masked(inner_rect, inner_radii, fragment.border_radius_corners),
            solid_sides: [true; 4],
            colors: [outline.color; 4],
        });
        return;
    }

    let inner_right = inner_rect.origin.x + inner_rect.size.width;
    let inner_bottom = inner_rect.origin.y + inner_rect.size.height;
    let outer_right = outer_rect.origin.x + outer_rect.size.width;
    let outer_bottom = outer_rect.origin.y + outer_rect.size.height;
    if !inner_right.is_finite()
        || !inner_bottom.is_finite()
        || !outer_right.is_finite()
        || !outer_bottom.is_finite()
    {
        return;
    }
    push_outline_rect(
        commands,
        Rect::new(
            outer_rect.origin.x,
            outer_rect.origin.y,
            outer_rect.size.width,
            inner_rect.origin.y - outer_rect.origin.y,
        ),
        outline.color,
    );
    push_outline_rect(
        commands,
        Rect::new(
            inner_right,
            inner_rect.origin.y,
            outer_right - inner_right,
            inner_rect.size.height,
        ),
        outline.color,
    );
    push_outline_rect(
        commands,
        Rect::new(
            outer_rect.origin.x,
            inner_bottom,
            outer_rect.size.width,
            outer_bottom - inner_bottom,
        ),
        outline.color,
    );
    push_outline_rect(
        commands,
        Rect::new(
            outer_rect.origin.x,
            inner_rect.origin.y,
            inner_rect.origin.x - outer_rect.origin.x,
            inner_rect.size.height,
        ),
        outline.color,
    );
}

fn push_outline_rect(commands: &mut Vec<DisplayCommand>, rect: Rect, color: Color) {
    if is_hittable_rect(rect) {
        push_border_rect(commands, rect, color);
    }
}

fn move_page_outline_index_before_fixed(
    index: usize,
    main_commands_end: usize,
    fixed_outline_start: usize,
    fixed_main_command_count: usize,
) -> usize {
    if (main_commands_end..=fixed_outline_start).contains(&index) {
        index.saturating_sub(fixed_main_command_count)
    } else {
        index
    }
}

fn push_border_rect(commands: &mut Vec<DisplayCommand>, rect: Rect, color: Color) {
    if rect.size.width > 0.0 && rect.size.height > 0.0 {
        commands.push(DisplayCommand::FillRect { rect, color });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acro_dom::{NodeKind, TextInputCaretMove};
    use acro_geometry::{ClipAxes, Rect, Size};
    use acro_html::parse;
    use acro_image::ImageResourcesBuilder;
    use acro_layout::{
        ClipContextCursor, LayoutOutput, PaintItemKind, TextMeasurer, TextareaScrollHitRegion,
        layout_document, layout_document_with_images,
    };
    use acro_style::{
        Color, LengthPercentage, ObjectPosition, OutlineStyle, StyleInteractionState,
        compute_styles, compute_styles_with_interaction_state,
    };
    use acro_text::{FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange};

    use super::{
        AxisClip, DisplayCommand, HitTestItem, build_display_list, build_display_list_with_images,
        image_draw_geometry, positioned_object_rect, rect_has_finite_bounds,
    };

    struct FixedMeasurer;

    struct InterCharacterMeasurer;

    impl TextMeasurer for InterCharacterMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * 8.0, font_size)
        }

        fn shape_styled(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
            let mut glyphs = Vec::new();
            for (index, (start, character)) in text.char_indices().enumerate() {
                glyphs.push(ShapedGlyph {
                    glyph_id: index as u32 + 1,
                    cluster: TextRange {
                        start: u32::try_from(start).ok()?,
                        len: character.len_utf8() as u32,
                    },
                    x_advance: 8.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                });
            }
            Some(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1)?,
                    direction,
                    source_range: TextRange {
                        start: 0,
                        len: u32::try_from(text.len()).ok()?,
                    },
                    glyphs,
                }],
                advance: text.chars().count() as f32 * 8.0,
                line_height: font_size,
                ascent: font_size * 0.75,
                descent: font_size * 0.25,
                primary_ascent: font_size * 0.75,
                primary_descent: font_size * 0.25,
            }))
        }
    }

    fn circular_radii(
        [top_left, top_right, bottom_right, bottom_left]: [f32; 4],
    ) -> [acro_geometry::CornerRadius; 4] {
        [top_left, top_right, bottom_right, bottom_left]
            .map(|radius| acro_geometry::CornerRadius::new(radius, radius))
    }

    #[test]
    fn viewport_overlay_is_terminal_and_bounded() {
        use std::sync::Arc;

        use acro_geometry::{Point, Rect};

        use super::{
            DisplayList, MAX_VIEWPORT_OVERLAY_COMMANDS, MAX_VIEWPORT_OVERLAY_TEXT_BYTES,
            ViewportOverlayError, viewport_overlay_start,
        };

        let label = DisplayCommand::DrawViewportText {
            text: Arc::from("Back"),
            origin: Point::new(8.0, 8.0),
            clip_rect: Some(Rect::new(8.0, 8.0, 40.0, 32.0)),
            baseline_y: 24.0,
            color: Color::BLACK,
            font_size: 14.0,
            font_weight: 400,
            italic: false,
        };
        let mut display = DisplayList::default();
        display.commands.push(DisplayCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 80.0, 48.0),
            color: Color::WHITE,
        });
        display
            .append_viewport_overlay(std::slice::from_ref(&label))
            .unwrap();
        assert_eq!(viewport_overlay_start(&display.commands), Ok(Some(1)));

        let original_commands = display.commands.clone();
        assert_eq!(
            display.append_viewport_overlay(&[]),
            Err(ViewportOverlayError::DuplicateSection)
        );
        assert_eq!(display.commands, original_commands);

        assert_eq!(
            viewport_overlay_start(std::slice::from_ref(&label)),
            Err(ViewportOverlayError::TextOutsideSection)
        );
        assert_eq!(
            viewport_overlay_start(&[
                DisplayCommand::BeginViewportOverlay,
                DisplayCommand::BeginViewportOverlay,
            ]),
            Err(ViewportOverlayError::DuplicateSection)
        );

        let mut unsupported = DisplayList::default();
        assert_eq!(
            unsupported.append_viewport_overlay(&[DisplayCommand::ClearCanvas {
                color: Color::WHITE,
            }]),
            Err(ViewportOverlayError::UnsupportedCommand)
        );
        assert!(unsupported.commands.is_empty());

        let too_many = vec![
            DisplayCommand::FillRect {
                rect: Rect::new(0.0, 0.0, 1.0, 1.0),
                color: Color::WHITE,
            };
            MAX_VIEWPORT_OVERLAY_COMMANDS + 1
        ];
        assert_eq!(
            unsupported.append_viewport_overlay(&too_many),
            Err(ViewportOverlayError::TooManyCommands)
        );

        let too_long = DisplayCommand::DrawViewportText {
            text: Arc::from("x".repeat(MAX_VIEWPORT_OVERLAY_TEXT_BYTES + 1)),
            origin: Point::default(),
            clip_rect: None,
            baseline_y: 0.0,
            color: Color::BLACK,
            font_size: 14.0,
            font_weight: 400,
            italic: false,
        };
        assert_eq!(
            viewport_overlay_start(&[DisplayCommand::BeginViewportOverlay, too_long,]),
            Err(ViewportOverlayError::TextTooLong)
        );
    }

    #[test]
    fn viewport_fixed_content_precedes_bounded_browser_chrome() {
        use acro_geometry::Rect;

        use super::{
            DisplayList, ViewportOverlayError, viewport_fixed_start, viewport_overlay_start,
        };

        let fixed_fill = DisplayCommand::FillRect {
            rect: Rect::new(8.0, 12.0, 32.0, 24.0),
            color: Color::BLACK,
        };
        let mut display = DisplayList::default();
        display.commands.push(DisplayCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 80.0),
            color: Color::WHITE,
        });
        display
            .append_viewport_fixed_content(std::slice::from_ref(&fixed_fill), 0, None)
            .unwrap();
        display
            .append_viewport_overlay(&[DisplayCommand::FillRect {
                rect: Rect::new(0.0, 0.0, 100.0, 8.0),
                color: Color::BLACK,
            }])
            .unwrap();

        assert_eq!(viewport_fixed_start(&display.commands), Ok(Some(1)));
        assert_eq!(viewport_overlay_start(&display.commands), Ok(Some(3)));
        assert_eq!(display.viewport_fixed_hit_test_start, Some(0));
        assert_eq!(display.viewport_fixed_text_region_start, None);

        let original_commands = display.commands.clone();
        assert_eq!(
            display.append_viewport_fixed_content(
                &[DisplayCommand::ClearCanvas {
                    color: Color::WHITE,
                }],
                0,
                None
            ),
            Err(ViewportOverlayError::DuplicateSection)
        );
        assert_eq!(display.commands, original_commands);

        let mut unsupported = DisplayList::default();
        assert_eq!(
            unsupported.append_viewport_fixed_content(
                &[DisplayCommand::DrawViewportText {
                    text: std::sync::Arc::from("unowned"),
                    origin: acro_geometry::Point::default(),
                    clip_rect: None,
                    baseline_y: 0.0,
                    color: Color::BLACK,
                    font_size: 14.0,
                    font_weight: 400,
                    italic: false,
                }],
                0,
                None,
            ),
            Err(ViewportOverlayError::UnsupportedCommand)
        );
        assert!(unsupported.commands.is_empty());
    }

    #[test]
    fn display_list_carries_and_accounts_compact_textarea_scroll_regions() {
        let region = TextareaScrollHitRegion {
            node: acro_foundation::NodeId::from_index(3).unwrap(),
            box_index: 0,
            content_rect: acro_geometry::Rect::new(0.0, 0.0, 200.0, 48.0),
            visible_line_count: 2,
            total_visual_line_count: 8,
            total_visual_line_count_is_exact: true,
            content_width: 200.0,
            line_height: 16.0,
        };
        let layout = LayoutOutput {
            textarea_scroll_hit_regions: vec![region],
            ..LayoutOutput::default()
        };

        let display = build_display_list(&layout);
        assert_eq!(display.textarea_scroll_hit_regions, [region]);
        let stats = display.memory_stats();
        assert_eq!(
            stats.textarea_scroll_hit_region_capacity_bytes,
            display
                .textarea_scroll_hit_regions
                .capacity()
                .saturating_mul(std::mem::size_of::<TextareaScrollHitRegion>())
        );
        assert!(stats.accounted_bytes() >= stats.textarea_scroll_hit_region_capacity_bytes);
    }

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
        }
    }

    #[test]
    fn text_decoration_changes_keep_link_hit_regions_unchanged() {
        let document = parse(
            "<style>#link { text-decoration:none } #plain { text-decoration-line:underline }</style><a id='link' href='/target'>Open page</a> <a id='plain'>plain</a> <span style='text-decoration:underline;color:red'><span style='color:blue'>colored</span></span> <span style='text-decoration:underline;color:red;text-decoration-color:green'><span style='color:blue'>explicit</span></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(&*display.link_hit_regions[0].target, "/target");
        assert_eq!(display.link_hit_regions[0].rect.size.width, 72.0);
        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert!(
            display
                .text_hit_regions
                .iter()
                .zip(&layout.text)
                .all(|(region, fragment)| region.node == fragment.node
                    && region.source == fragment.source
                    && region.direction == fragment.direction
                    && region.rendered_range == fragment.range
                    && region.rect.origin.x
                        == fragment.rect.origin.x - fragment.leading_collapsed_spacing.max(0.0)
                    && region.rect.origin.y == fragment.rect.origin.y
                    && region.rect.size.height == fragment.rect.size.height
                    && region.rect.size.width
                        == fragment.rect.size.width
                            + fragment.leading_collapsed_spacing.max(0.0)
                            + fragment.trailing_spacing.max(0.0)
                            + fragment.collapsed_spacing.max(0.0))
        );
        assert_eq!(display.copy_text_nodes, layout.copy_text_nodes);
        let emitted_baselines = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawText { baseline_y, .. } => Some(*baseline_y),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            emitted_baselines,
            layout
                .text
                .iter()
                .map(|fragment| fragment.baseline_y)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { rect, color }
                        if rect.size.height == 1.0 && *color == Color::BLACK))
                .count(),
            1
        );
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { rect, color }
                        if rect.size.height == 1.0 && *color == Color::rgb(255, 0, 0)))
                .count(),
            1
        );
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { rect, color }
                        if rect.size.height == 1.0 && *color == Color::rgb(0, 128, 0)))
                .count(),
            1
        );
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::DrawText { color, .. } if *color == Color::rgb(0, 0, 255))));
    }

    #[test]
    fn inter_character_spacing_reaches_shaped_draw_and_hit_records() {
        let document = parse(
            "<div style='width:40px;text-align:left;text-align-last:justify;text-justify:distribute'>日本語</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &InterCharacterMeasurer,
        )
        .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(layout.text.len(), 1);
        assert_eq!(layout.text[0].letter_spacing, 8.0);
        assert_eq!(display.text_hit_regions.len(), 1);
        assert_eq!(display.text_hit_regions[0].letter_spacing, 8.0);
        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText {
                letter_spacing: 8.0,
                ..
            }
        )));
    }

    #[test]
    fn inline_letter_spacing_extends_text_and_link_hit_regions() {
        let document = parse(
            "<a href='/target' style='letter-spacing:0px'>A<span style='letter-spacing:4px'>B</span></a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 80.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.trailing_spacing == 2.0)
            .expect("missing inline boundary tracking");
        let display = build_display_list(&layout);
        let text_hit = display
            .text_hit_regions
            .iter()
            .find(|region| region.node == fragment.node)
            .expect("missing text hit region");
        assert_eq!(
            text_hit.rect.size.width,
            fragment.rect.size.width + fragment.trailing_spacing
        );
        let link = display
            .link_hit_regions
            .iter()
            .find(|region| &*region.target == "/target")
            .expect("missing link hit region");
        assert!(
            link.rect.origin.x + link.rect.size.width
                >= fragment.rect.origin.x + fragment.rect.size.width + fragment.trailing_spacing
        );
    }

    #[test]
    fn justification_keeps_inline_background_image_and_link_hit_geometry_aligned() {
        let document = parse(
            "<div style='width:60px;text-align:justify'><a href='/target'><span id='painted' style='background-color:#abcdef'>aa bb</span></a> <img id='image' width='8' height='8'> cc</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let painted_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "painted"))
                })
            })
            .unwrap();
        let image_node = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "image"))
                })
            })
            .unwrap();
        let painted = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == painted_node)
            .unwrap();
        let image = layout
            .images
            .iter()
            .find(|fragment| fragment.node == image_node)
            .unwrap();
        let link = display
            .link_hit_regions
            .iter()
            .find(|region| &*region.target == "/target")
            .unwrap();

        assert_eq!(painted.rect.origin.x, 0.0);
        assert_eq!(painted.rect.size.width, 42.0);
        assert_eq!(image.rect.origin.x, 52.0);
        assert_eq!(link.rect.origin.x, 0.0);
        assert_eq!(link.rect.size.width, painted.rect.size.width);
        assert!(link.rect.origin.x + 16.0 < 19.0);
        assert!(19.0 < link.rect.origin.x + link.rect.size.width);
        assert!(
            display
                .text_hit_regions
                .iter()
                .zip(&layout.text)
                .all(|(region, fragment)| {
                    region.direction == fragment.direction
                        && region.rect.origin.x
                            == fragment.rect.origin.x - fragment.leading_collapsed_spacing.max(0.0)
                        && region.rect.origin.y == fragment.rect.origin.y
                        && region.rect.size.height == fragment.rect.size.height
                        && region.rect.size.width
                            == fragment.rect.size.width
                                + fragment.leading_collapsed_spacing.max(0.0)
                                + fragment.trailing_spacing.max(0.0)
                                + fragment.collapsed_spacing.max(0.0)
                })
        );
    }

    #[test]
    fn last_line_justification_keeps_inline_paint_image_and_link_geometry_aligned() {
        let document = parse(
            "<div style='width:96px;text-align:left;text-align-last:justify'><a href='/last-target'><span id='painted' style='background-color:#abcdef'>aa bb</span></a> <img id='image' width='8' height='8'> cc</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let node_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                    })
                })
                .unwrap()
        };
        let painted = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == node_with_id("painted"))
            .unwrap();
        let image = layout
            .images
            .iter()
            .find(|fragment| fragment.node == node_with_id("image"))
            .unwrap();
        let link = display
            .link_hit_regions
            .iter()
            .find(|region| &*region.target == "/last-target")
            .unwrap();
        let text_rect = |value: &str| {
            layout
                .text
                .iter()
                .find_map(|fragment| {
                    let source = layout.text_sources.source(fragment.source)?;
                    let start = fragment.range.start as usize;
                    let end = start + fragment.range.len as usize;
                    (source.get(start..end) == Some(value)).then_some(fragment.rect)
                })
                .unwrap()
        };
        let first_word = text_rect("aa");
        let second_word = text_rect("bb");
        let expanded_gap_midpoint =
            (first_word.origin.x + first_word.size.width + second_word.origin.x) * 0.5;

        assert!(painted.rect.size.width > 40.0);
        assert!(image.rect.origin.x > 48.0);
        assert_eq!(link.rect.origin.x, painted.rect.origin.x);
        assert!((link.rect.size.width - painted.rect.size.width).abs() < 0.001);
        assert!(link.rect.origin.x <= expanded_gap_midpoint);
        assert!(expanded_gap_midpoint <= link.rect.origin.x + link.rect.size.width);
        assert!(
            layout
                .text
                .iter()
                .all(|fragment| fragment.rect.origin.y == first_word.origin.y)
        );
    }

    #[test]
    fn user_select_none_reaches_geometric_text_hit_regions() {
        let document = parse(
            "<style>#blocked { user-select:none } #enabled { user-select:text }</style><span id='blocked'>blocked</span><span id='enabled'>enabled</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 40.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert_eq!(
            display
                .text_hit_regions
                .iter()
                .map(|region| region.selection_enabled)
                .collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn double_text_decoration_paints_two_parallel_lines_and_keeps_hits() {
        let document = parse(
            "<a href='/target'>link</a> <span style='text-decoration:underline double;text-decoration-color:green'>dou</span><span style='text-decoration:double underline;text-decoration-color:green'>ble</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let double_lines = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color }
                    if rect.size.height == 1.0 && *color == Color::rgb(0, 128, 0) =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(&*display.link_hit_regions[0].target, "/target");
        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert_eq!(double_lines.len(), 2);
        assert_eq!(double_lines[0].size.width, 48.0);
        assert_eq!(double_lines[1].size.width, 48.0);
        assert_eq!(double_lines[1].origin.y - double_lines[0].origin.y, 2.0);
    }

    #[test]
    fn solid_overline_paints_at_the_fragment_top_before_text() {
        let document = parse("<span style='text-decoration:overline'>over</span>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let text_index = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();
        let overline = display
            .commands
            .iter()
            .enumerate()
            .find_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color } if *color == Color::BLACK => {
                    Some((index, *rect))
                }
                _ => None,
            })
            .unwrap();

        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert_eq!(layout.text.len(), 1);
        assert!(overline.0 < text_index);
        assert_eq!(overline.1.origin.y, layout.text[0].rect.origin.y);
        assert_eq!(overline.1.size.width, layout.text[0].rect.size.width);
        assert_eq!(overline.1.size.height, 1.0);
    }

    #[test]
    fn overline_paints_above_text_and_keeps_link_hits() {
        let document = parse(
            "<a href='/target' style='text-decoration:overline double;text-decoration-color:red'><span>ov</span><span>er</span></a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let text_indices = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| {
                matches!(command, DisplayCommand::DrawText { .. }).then_some(index)
            })
            .collect::<Vec<_>>();
        let overlines = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color }
                    if rect.size.height == 1.0 && *color == Color::rgb(255, 0, 0) =>
                {
                    Some((index, *rect))
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(&*display.link_hit_regions[0].target, "/target");
        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert_eq!(layout.text.len(), 2);
        assert_eq!(text_indices.len(), 2);
        assert_eq!(overlines.len(), 2);
        assert!(overlines.iter().all(|(index, _)| *index < text_indices[0]));
        assert_eq!(overlines[0].1.origin.y, layout.text[0].rect.origin.y);
        assert_eq!(overlines[1].1.origin.y - overlines[0].1.origin.y, 2.0);
        let text_width = layout
            .text
            .iter()
            .map(|fragment| fragment.rect.size.width)
            .sum::<f32>();
        assert_eq!(overlines[0].1.size.width, text_width);
        assert_eq!(overlines[1].1.size.width, text_width);
    }

    #[test]
    fn combined_double_text_decorations_reserve_and_paint_all_six_strips() {
        let document = parse(
            "<a href='/target' style='text-decoration:underline overline line-through double;text-decoration-color:red'>all</a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let text_index = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();
        let strips = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color }
                    if rect.size.height == 1.0 && *color == Color::rgb(255, 0, 0) =>
                {
                    Some((index, *rect))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let below_text = strips
            .iter()
            .filter(|(index, _)| *index < text_index)
            .collect::<Vec<_>>();
        let over_text = strips
            .iter()
            .filter(|(index, _)| *index > text_index)
            .collect::<Vec<_>>();

        assert_eq!(layout.text.len(), 1);
        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(&*display.link_hit_regions[0].target, "/target");
        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert_eq!(strips.len(), 6);
        assert_eq!(below_text.len(), 4);
        assert_eq!(over_text.len(), 2);
        assert_eq!(below_text[1].1.origin.y - below_text[0].1.origin.y, 2.0);
        assert_eq!(below_text[3].1.origin.y - below_text[2].1.origin.y, 2.0);
        assert_eq!(over_text[1].1.origin.y - over_text[0].1.origin.y, 2.0);
        assert!(strips.iter().all(|(_, rect)| {
            rect.origin.x == layout.text[0].rect.origin.x
                && rect.size.width == layout.text[0].rect.size.width
        }));
    }

    #[test]
    fn line_through_paints_over_text_and_keeps_link_hits() {
        let document = parse(
            "<a href='/target'>link</a> <span style='text-decoration:line-through double;text-decoration-color:green'><span style='color:blue'>strike through</span></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let strike_text_indices = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| {
                matches!(command, DisplayCommand::DrawText { color, .. } if *color == Color::rgb(0, 0, 255))
                    .then_some(index)
            })
            .collect::<Vec<_>>();
        let strike_lines = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color }
                    if rect.size.height == 1.0 && *color == Color::rgb(0, 128, 0) =>
                {
                    Some((index, *rect))
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(&*display.link_hit_regions[0].target, "/target");
        assert_eq!(display.text_hit_regions.len(), layout.text.len());
        assert_eq!(strike_text_indices.len(), 2);
        assert_eq!(strike_lines.len(), 2);
        assert!(
            strike_lines
                .iter()
                .all(|(index, _)| *index > strike_text_indices[1])
        );
        assert_eq!(strike_lines[0].1.size.width, 112.0);
        assert_eq!(strike_lines[1].1.size.width, 112.0);
        assert_eq!(strike_lines[1].1.origin.y - strike_lines[0].1.origin.y, 2.0);
    }

    #[test]
    fn overflow_clip_commands_and_hit_regions_share_the_layout_clip() {
        let document = parse(
            "<div style='width:30px;height:24px;padding:2px;border-style:solid;border-width:1px;overflow:hidden'><div style='width:40px;height:34px;padding:1px;overflow:clip'><a href='/target'>linked</a></div></div><p>outside</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let text_item = layout
            .paint_order
            .iter()
            .find(|item| item.kind == PaintItemKind::Text)
            .unwrap();
        let clip_state =
            ClipContextCursor::new(&layout.clip_contexts).clip_for_order(text_item.node_order);
        let clip_rect = clip_state.clip.unwrap();
        let expected_clip = AxisClip::both(
            layout.clip_contexts[0]
                .shape
                .rect
                .intersection(layout.clip_contexts[1].shape.rect)
                .unwrap(),
        );

        assert_eq!(layout.clip_contexts.len(), 2);
        assert_eq!(clip_state.context_id, Some(1));
        assert_eq!(display.clip_contexts, layout.clip_contexts);
        assert!(display.hit_test_items.iter().any(|item| matches!(
            item,
            HitTestItem::Text {
                clip_context_id: 1,
                ..
            }
        )));
        assert_eq!(clip_rect, expected_clip);
        assert!(!display.text_hit_regions.is_empty());
        assert!(!display.link_hit_regions.is_empty());
        assert!(display
            .commands
            .iter()
            .any(|command| matches!(command, DisplayCommand::SetClip { rect: Some(rect) } if *rect == clip_rect)));
        assert!(
            display
                .commands
                .iter()
                .any(|command| matches!(command, DisplayCommand::SetClip { rect: None }))
        );
        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::SetClipContext {
                context_id: Some(1)
            }
        )));
        assert!(
            display
                .text_hit_regions
                .iter()
                .any(|region| region.clip_rect == Some(clip_rect))
        );
        assert!(
            display
                .link_hit_regions
                .iter()
                .any(|region| region.clip_rect == Some(clip_rect))
        );
        assert!(display.hit_test_items.iter().any(|item| matches!(
            item,
            HitTestItem::Box {
                clip_rect: None,
                ..
            }
        )));
    }

    #[test]
    fn block_scroll_metadata_covers_descendant_paint_outline_and_hit_ranges() {
        let document = parse(
            "<div style='width:40px;height:20px;overflow:auto'><div style='height:60px;white-space:nowrap;outline:1px solid red'><a href='/target'>linked content</a></div></div><p>outside</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let metadata = display.block_scroll_ports.first().unwrap();
        let layout_port = layout.block_scroll_ports.first().unwrap();

        assert_eq!(layout.block_scroll_ports.len(), 1);
        assert_eq!(metadata.port_index, 0);
        assert_eq!(metadata.node, layout_port.node);
        assert_eq!(metadata.start_order, layout_port.start_order);
        assert_eq!(metadata.end_order, layout_port.end_order);
        assert_eq!(metadata.clip_context_id, layout_port.clip_context_id as u32);
        assert_eq!(metadata.viewport_rect, layout_port.viewport_rect);
        assert_eq!(metadata.max_scroll_y, layout_port.max_scroll_y);
        assert_eq!(metadata.max_scroll_x, layout_port.max_scroll_x);
        assert!(metadata.max_scroll_x > 0.0);
        assert!(metadata.command_start < metadata.command_end);
        assert!(metadata.outline_command_start < metadata.outline_command_end);
        assert!(metadata.hit_test_item_start < metadata.hit_test_item_end);
        let owner_hit_test_item = metadata.owner_hit_test_item.unwrap();
        assert!(matches!(
            display.hit_test_items.get(owner_hit_test_item),
            Some(HitTestItem::Box { node, .. }) if *node == layout_port.node
        ));
        assert!(
            display.hit_test_items[metadata.hit_test_item_start..metadata.hit_test_item_end]
                .iter()
                .any(|item| matches!(item, HitTestItem::Text { .. }))
        );
        assert!(
            display.commands[metadata.command_start..metadata.command_end]
                .iter()
                .any(|command| matches!(command, DisplayCommand::DrawText { .. }))
        );
        assert!(display.commands[metadata.outline_command_start
            ..metadata.outline_command_end]
            .iter()
            .any(|command| matches!(command, DisplayCommand::FillRect { color, .. } if *color == Color::rgb(255, 0, 0))));
    }

    #[test]
    fn nested_block_scroll_metadata_preserves_nested_command_and_hit_ranges() {
        let document = parse(
            "<div style='width:80px;height:40px;overflow-y:auto'><div style='height:60px;overflow-y:auto'><div style='height:100px'><a href='/target'>nested content</a></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 120.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert_eq!(layout.block_scroll_ports.len(), 2);
        assert_eq!(display.block_scroll_ports.len(), 2);
        let outer = display.block_scroll_ports[0];
        let inner = display.block_scroll_ports[1];
        assert!(outer.start_order < inner.start_order);
        assert!(inner.end_order <= outer.end_order);
        assert!(outer.command_start <= inner.command_start);
        assert!(inner.command_end <= outer.command_end);
        assert!(outer.hit_test_item_start <= inner.hit_test_item_start);
        assert!(inner.hit_test_item_end <= outer.hit_test_item_end);
    }

    #[test]
    fn opacity_groups_own_visual_commands_and_outline_sidecars() {
        let document = parse(
            "<div id='outer' style='width:40px;height:20px;overflow:auto;opacity:.5;outline:1px solid red'><div id='inner' style='height:60px;white-space:nowrap;opacity:.25;outline:2px solid blue'><a href='/target'>linked content</a></div></div><div id='flex' style='display:flex;opacity:.8'><div id='late' style='width:10px;height:10px;order:2;opacity:.3;background:red'></div><div id='early' style='width:10px;height:10px;order:-1;opacity:.4;background:blue'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let node_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    document.node(node).is_some_and(|node| {
                        matches!(node.kind(), NodeKind::Element(element) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                    })
                })
                .unwrap_or_else(|| panic!("missing node id {target}"))
        };
        let group_for = |target: &str| {
            let node = node_with_id(target);
            display
                .opacity_groups
                .iter()
                .enumerate()
                .find(|(_, group)| group.node == node)
                .unwrap_or_else(|| panic!("missing paint opacity group for {target}"))
        };

        let (outer_index, outer) = group_for("outer");
        let (inner_index, inner) = group_for("inner");
        assert_eq!(inner.parent_group, Some(outer_index as u32));
        assert!(outer.command_start <= inner.command_start);
        assert!(inner.command_end <= outer.command_end);
        assert!(
            display.commands[inner.command_start..inner.command_end]
                .iter()
                .any(|command| matches!(command, DisplayCommand::DrawText { .. }))
        );

        let (flex_index, flex) = group_for("flex");
        let (_, early) = group_for("early");
        let (_, late) = group_for("late");
        assert_eq!(early.parent_group, Some(flex_index as u32));
        assert_eq!(late.parent_group, Some(flex_index as u32));
        assert!(flex.command_start < early.command_start);
        assert!(early.command_end <= late.command_start);
        assert!(late.command_end <= flex.command_end);

        let scroll_port = display
            .block_scroll_ports
            .iter()
            .find(|port| port.node == outer.node)
            .unwrap();
        assert!(outer.command_start <= scroll_port.command_start);
        assert!(scroll_port.command_end <= outer.command_end);
        assert!(scroll_port.command_start < scroll_port.command_end);
        let inner_outline_sidecar = &display.opacity_outline_commands
            [inner.outline_command_start..inner.outline_command_end];
        assert!(!inner_outline_sidecar.is_empty());
        assert!(inner_outline_sidecar.iter().all(|outline| {
            outline.group_index == inner_index as u32
                && (scroll_port.outline_command_start..scroll_port.outline_command_end)
                    .contains(&outline.command_index)
                && matches!(
                    display.commands.get(outline.command_index),
                    Some(
                        DisplayCommand::FillRect { .. }
                            | DisplayCommand::FillRoundedRect { .. }
                            | DisplayCommand::FillRoundedBorder { .. }
                    )
                )
        }));
        assert!(
            inner_outline_sidecar
                .iter()
                .any(|outline| outline.clip_rect.is_some() && outline.clip_context_id.is_some())
        );

        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(&*display.link_hit_regions[0].target, "/target");
        assert!(
            display
                .hit_test_items
                .iter()
                .any(|item| matches!(item, HitTestItem::Text { .. }))
        );
        let stats = display.memory_stats();
        assert_eq!(
            stats.opacity_group_capacity_bytes,
            display
                .opacity_groups
                .capacity()
                .saturating_mul(std::mem::size_of::<super::PaintOpacityGroup>())
        );
        assert_eq!(
            stats.opacity_outline_command_capacity_bytes,
            display
                .opacity_outline_commands
                .capacity()
                .saturating_mul(std::mem::size_of::<super::PaintOpacityOutlineCommand>())
        );
        assert!(stats.accounted_bytes() >= stats.opacity_group_capacity_bytes);
        assert!(stats.accounted_bytes() >= stats.opacity_outline_command_capacity_bytes);
        assert!(flex.command_end > flex.command_start);
    }

    #[test]
    fn single_axis_overflow_clip_reaches_paint_and_hit_regions_without_rounding() {
        let document = parse(
            "<div id='clip' style='width:20px;height:16px;overflow-x:clip;overflow-y:visible;border-radius:8px'><div style='width:100px;height:60px'><a href='/target'>linked</a></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 20.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let clip = layout.clip_contexts.first().unwrap();
        let text_item = layout
            .paint_order
            .iter()
            .find(|item| item.kind == PaintItemKind::Text)
            .unwrap();
        let paint_clip = ClipContextCursor::new(&layout.clip_contexts)
            .clip_for_order(text_item.node_order)
            .clip
            .unwrap();

        assert_eq!(clip.axes, ClipAxes::X);
        assert!(!clip.rounded);
        assert_eq!(paint_clip.axes, ClipAxes::X);
        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::SetClip { rect: Some(rect) } if *rect == paint_clip
        )));
        assert!(
            display
                .text_hit_regions
                .iter()
                .any(|region| region.clip_rect == Some(paint_clip))
        );
        assert!(
            display
                .link_hit_regions
                .iter()
                .any(|region| region.clip_rect == Some(paint_clip))
        );
        let text_region = display.text_hit_regions.first().unwrap();
        let visible_text = paint_clip.intersect_rect(text_region.rect).unwrap();
        assert_eq!(visible_text.size.height, text_region.rect.size.height);
    }

    #[test]
    fn single_axis_clip_context_is_attached_to_text_selection_and_caret_overlays() {
        let mut document = parse(
            "<div style='width:24px;height:16px;overflow-x:clip;overflow-y:visible;border-radius:8px'><input id='field' value='ab'></div>",
        )
        .unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let context = &layout.clip_contexts[0];
        assert_eq!(context.axes, ClipAxes::X);
        assert!(!context.rounded);
        let selection = layout.text_input_selection.as_ref().unwrap();
        let caret = layout.text_input_caret.unwrap();
        let display = build_display_list(&layout);
        let parent_context_is_active = |fill_index: usize| {
            display.commands[..fill_index]
                .iter()
                .rev()
                .find(|command| matches!(command, DisplayCommand::SetClipContext { .. }))
                .is_some_and(|command| {
                    matches!(
                        command,
                        DisplayCommand::SetClipContext {
                            context_id: Some(0)
                        }
                    )
                })
        };
        let selection_fill = display
            .commands
            .iter()
            .position(|command| {
                matches!(command, DisplayCommand::FillRect { rect, color }
                    if *rect == selection.rect && *color == Color::rgb(173, 216, 255))
            })
            .unwrap();
        let caret_fill = display
            .commands
            .iter()
            .position(|command| {
                matches!(command, DisplayCommand::FillRect { rect, color }
                    if *rect == caret.rect && *color == caret.color)
            })
            .unwrap();

        assert!(parent_context_is_active(selection_fill));
        assert!(parent_context_is_active(caret_fill));
        assert!(matches!(
            display.commands.get(selection_fill - 1),
            Some(DisplayCommand::SetClip {
                rect: Some(AxisClip {
                    axes: ClipAxes::BOTH,
                    ..
                })
            })
        ));
        assert!(matches!(
            display.commands.get(caret_fill - 1),
            Some(DisplayCommand::SetClip {
                rect: Some(AxisClip {
                    axes: ClipAxes::BOTH,
                    ..
                })
            })
        ));
        assert!(selection.rect.size.height > 0.0);
    }

    #[test]
    fn focused_outline_keeps_its_single_axis_clip_context() {
        let document = parse(
            "<style>#target:focus { outline: 2px solid #123456 }</style><div style='width:24px;height:16px;overflow-x:clip;overflow-y:visible;border-radius:8px'><a id='target' href='/target' style='display:block;width:80px;height:24px'>target</a></div>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|&node| {
                document.node(node).is_some_and(|node| {
                    matches!(node.kind(), NodeKind::Element(element)
                    if element.attributes.iter().any(|attribute| {
                        &*attribute.name == "id" && &*attribute.value == "target"
                    }))
                })
            })
            .unwrap();
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        assert_eq!(layout.clip_contexts[0].axes, ClipAxes::X);
        assert!(!layout.clip_contexts[0].rounded);
        let display = build_display_list(&layout);
        let focused_color = Color::rgb(18, 52, 86);
        let parent_context_is_active = |fill_index: usize| {
            display.commands[..fill_index]
                .iter()
                .rev()
                .find(|command| matches!(command, DisplayCommand::SetClipContext { .. }))
                .is_some_and(|command| {
                    matches!(
                        command,
                        DisplayCommand::SetClipContext {
                            context_id: Some(0)
                        }
                    )
                })
        };
        let outline_fills = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { color, .. } if *color == focused_color => Some(index),
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(outline_fills.len(), 4);
        assert!(
            outline_fills
                .iter()
                .all(|&fill_index| parent_context_is_active(fill_index))
        );
    }

    #[test]
    fn hidden_visibility_preserves_layout_and_suppresses_paint_hits_and_copy() {
        let document = parse(
            "<div id='hidden' style='visibility:hidden;width:80px;height:40px;background-color:#123456'><a href='/hidden'>secret</a><img src='/missing' alt='hidden image' width='8' height='8'><span style='visibility:visible'>shown</span></div><p id='after'>after</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let hidden_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.background == Color::rgb(18, 52, 86))
            .unwrap();
        let hidden_node = hidden_box.node;
        let hidden_text_index = layout
            .text
            .iter()
            .position(|fragment| layout.text_sources.source(fragment.source) == Some("secret"))
            .unwrap();
        let visible_text_index = layout
            .text
            .iter()
            .position(|fragment| layout.text_sources.source(fragment.source) == Some("shown"))
            .unwrap();
        let after_text = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("after"))
            .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(hidden_box.rect.size.height, 40.0);
        assert!(after_text.rect.origin.y >= hidden_box.rect.origin.y + hidden_box.rect.size.height);
        let hidden_box_index = layout
            .boxes
            .iter()
            .position(|fragment| fragment.node == hidden_node)
            .unwrap();
        assert!(layout.paint_order.iter().any(|item| {
            item.kind == PaintItemKind::Box
                && item.fragment_index == hidden_box_index
                && !item.visible
        }));
        assert!(
            layout
                .paint_order
                .iter()
                .any(|item| item.kind == PaintItemKind::Text
                    && item.fragment_index == hidden_text_index
                    && !item.visible)
        );
        assert!(
            layout
                .paint_order
                .iter()
                .any(|item| item.kind == PaintItemKind::Text
                    && item.fragment_index == visible_text_index
                    && item.visible)
        );
        assert!(
            display
                .text_hit_regions
                .iter()
                .any(|region| { display.text_sources.source(region.source) == Some("shown") })
        );
        assert!(
            !display
                .text_hit_regions
                .iter()
                .any(|region| { display.text_sources.source(region.source) == Some("secret") })
        );
        assert!(display.copy_text_nodes.iter().all(|node| !matches!(
            display.text_sources.source(node.source),
            Some("secret" | "hidden image")
        )));
        assert!(
            display
                .copy_text_nodes
                .iter()
                .any(|node| { display.text_sources.source(node.source) == Some("shown") })
        );
        assert!(display.link_hit_regions.is_empty());
        assert!(display.image_hit_regions.is_empty());
        assert!(
            layout
                .images
                .iter()
                .all(|image| !display.commands.iter().any(|command| {
                    matches!(command, DisplayCommand::FillRect { rect, color }
                if *rect == image.rect && *color == Color::rgb(224, 224, 224))
                }))
        );
        assert!(!display.hit_test_items.iter().any(|item| matches!(
            item,
            HitTestItem::Box { node, .. } if *node == hidden_node
        )));
        assert!(!display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { color, .. } if *color == Color::rgb(18, 52, 86)
        )));
        assert!(!display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, .. }
                if display.text_sources.source(*source) == Some("secret")
        )));
    }

    #[test]
    fn linked_images_emit_hit_regions_for_the_anchor_node() {
        let document = parse(
            "<a href='/image'><img src='/missing' alt='image label' width='20' height='12'></a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let image = &layout.images[0];
        let display = build_display_list(&layout);

        assert_eq!(display.link_hit_regions.len(), 1);
        assert_eq!(
            display.link_hit_regions[0].target_node,
            image.link_node.unwrap()
        );
        assert_eq!(&*display.link_hit_regions[0].target, "/image");
        assert_eq!(display.link_hit_regions[0].rect, image.rect);
        let image_hit = &display.image_hit_regions[0];
        assert_eq!(image_hit.node, image.node);
        assert_eq!(image_hit.resource, image.resource);
        assert_eq!(image_hit.alt_text, image.alt_text);
        assert_eq!(image_hit.rect, image.rect);
        assert_eq!(
            display.text_sources.source(image_hit.alt_text.unwrap()),
            Some("image label")
        );
    }

    #[test]
    fn contained_image_paints_inside_element_while_hits_keep_element_bounds() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:contained.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<a href='/image'><img src='memory:contained.png' style='width:80px;height:36px;object-fit:contain'></a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let image = &layout.images[0];
        let display = build_display_list_with_images(&layout, &images);
        let object_rect = Rect::new(image.rect.origin.x + 4.0, image.rect.origin.y, 72.0, 36.0);

        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawImage { rect, .. } if *rect == object_rect
        )));
        assert_eq!(display.image_hit_regions[0].rect, image.rect);
        assert_eq!(display.link_hit_regions[0].rect, image.rect);
    }

    #[test]
    fn covered_image_crops_centered_source_while_hits_keep_element_bounds() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:covered.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<a href='/image'><img src='memory:covered.png' style='width:80px;height:36px;object-fit:cover'></a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let image = &layout.images[0];
        let display = build_display_list_with_images(&layout, &images);
        let expected_uv = Rect::new(0.0, 0.05, 1.0, 0.9);
        let draw = display.commands.iter().find_map(|command| match command {
            DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
            _ => None,
        });

        let (draw_rect, uv_rect) = draw.expect("decoded image emits a draw command");
        assert_eq!(draw_rect, image.rect);
        assert!((uv_rect.origin.x - expected_uv.origin.x).abs() < 0.000_01);
        assert!((uv_rect.origin.y - expected_uv.origin.y).abs() < 0.000_01);
        assert!((uv_rect.size.width - expected_uv.size.width).abs() < 0.000_01);
        assert!((uv_rect.size.height - expected_uv.size.height).abs() < 0.000_01);
        assert_eq!(display.image_hit_regions[0].rect, image.rect);
        assert_eq!(display.link_hit_regions[0].rect, image.rect);
    }

    #[test]
    fn object_fit_none_clips_mixed_axis_overflow_without_stretching_and_keeps_hits() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:unscaled.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/wide'><img src='memory:unscaled.png' style='width:16px;height:24px;object-fit:none'></a></p><p><a href='/tall'><img src='memory:unscaled.png' style='width:64px;height:8px;object-fit:none'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let mut draws = display.commands.iter().filter_map(|command| match command {
            DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
            _ => None,
        });
        let (wide_rect, wide_uv) = draws.next().expect("wide image emits a draw command");
        let (tall_rect, tall_uv) = draws.next().expect("tall image emits a draw command");
        let wide_image = &layout.images[0];
        let tall_image = &layout.images[1];

        assert_eq!(
            wide_rect,
            Rect::new(
                wide_image.rect.origin.x,
                wide_image.rect.origin.y + 4.0,
                16.0,
                16.0
            )
        );
        assert_eq!(wide_uv, Rect::new(0.25, 0.0, 0.5, 1.0));
        assert_eq!(
            tall_rect,
            Rect::new(
                tall_image.rect.origin.x + 16.0,
                tall_image.rect.origin.y,
                32.0,
                8.0
            )
        );
        assert_eq!(tall_uv, Rect::new(0.0, 0.25, 1.0, 0.5));
        assert_eq!(display.image_hit_regions[0].rect, wide_image.rect);
        assert_eq!(display.image_hit_regions[1].rect, tall_image.rect);
        assert_eq!(display.link_hit_regions[0].rect, wide_image.rect);
        assert_eq!(display.link_hit_regions[1].rect, tall_image.rect);
    }

    #[test]
    fn object_fit_scale_down_centers_the_selected_size_without_clipping_or_changing_hits() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:scaled-down.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/intrinsic'><img src='memory:scaled-down.png' style='width:80px;height:36px;object-fit:scale-down'></a></p><p><a href='/contained'><img src='memory:scaled-down.png' style='width:16px;height:8px;object-fit:scale-down'></a></p><p><a href='/equal'><img src='memory:scaled-down.png' style='width:32px;height:16px;object-fit:scale-down'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();
        let full_uv = Rect::new(0.0, 0.0, 1.0, 1.0);

        assert_eq!(draws.len(), 3);
        assert_eq!(
            draws[0],
            (
                Rect::new(
                    layout.images[0].rect.origin.x + 24.0,
                    layout.images[0].rect.origin.y + 10.0,
                    32.0,
                    16.0,
                ),
                full_uv,
            )
        );
        assert_eq!(draws[1], (layout.images[1].rect, full_uv));
        assert_eq!(draws[2], (layout.images[2].rect, full_uv));
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn object_position_aligns_contain_and_scale_down_without_changing_hits() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:positioned.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/contain'><img src='memory:positioned.png' style='width:80px;height:36px;object-fit:contain;object-position:100% 50%'></a></p><p><a href='/scale-down'><img src='memory:positioned.png' style='width:80px;height:48px;object-fit:scale-down;object-position:0% 100%'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();

        assert_eq!(
            draws,
            [
                (
                    Rect::new(
                        layout.images[0].rect.origin.x + 8.0,
                        layout.images[0].rect.origin.y,
                        72.0,
                        36.0,
                    ),
                    Rect::new(0.0, 0.0, 1.0, 1.0),
                ),
                (
                    Rect::new(
                        layout.images[1].rect.origin.x,
                        layout.images[1].rect.origin.y + 32.0,
                        32.0,
                        16.0,
                    ),
                    Rect::new(0.0, 0.0, 1.0, 1.0),
                ),
            ]
        );
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn object_position_pixel_offsets_clip_and_preserve_full_hit_bounds() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:position-length.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/both'><img src='memory:position-length.png' style='width:16px;height:8px;object-fit:none;object-position:4px -2px'></a><a href='/horizontal-keyword'><img src='memory:position-length.png' style='width:16px;height:8px;object-fit:none;object-position:left 4px'></a><a href='/vertical-keyword'><img src='memory:position-length.png' style='width:16px;height:8px;object-fit:none;object-position:4px top'></a><a href='/zero'><img src='memory:position-length.png' style='width:16px;height:8px;object-fit:none;object-position:0'></a></p><p><a href='/contained-length'><img src='memory:position-length.png' style='width:80px;height:36px;object-fit:contain;object-position:4px 0'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(240.0, 80.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();

        assert_eq!(draws.len(), 5);
        assert_eq!(
            draws[0],
            (
                Rect::new(
                    layout.images[0].rect.origin.x + 4.0,
                    layout.images[0].rect.origin.y,
                    12.0,
                    8.0,
                ),
                Rect::new(0.0, 0.125, 0.375, 0.5),
            )
        );
        assert_eq!(
            draws[1],
            (
                Rect::new(
                    layout.images[1].rect.origin.x,
                    layout.images[1].rect.origin.y + 4.0,
                    16.0,
                    4.0,
                ),
                Rect::new(0.0, 0.0, 0.5, 0.25),
            )
        );
        assert_eq!(
            draws[2],
            (
                Rect::new(
                    layout.images[2].rect.origin.x + 4.0,
                    layout.images[2].rect.origin.y,
                    12.0,
                    8.0,
                ),
                Rect::new(0.0, 0.0, 0.375, 0.5),
            )
        );
        assert_eq!(
            draws[3],
            (
                Rect::new(
                    layout.images[3].rect.origin.x,
                    layout.images[3].rect.origin.y,
                    16.0,
                    8.0,
                ),
                Rect::new(0.0, 0.25, 0.5, 0.5),
            )
        );
        assert_eq!(
            draws[4],
            (
                Rect::new(
                    layout.images[4].rect.origin.x + 4.0,
                    layout.images[4].rect.origin.y,
                    72.0,
                    36.0,
                ),
                Rect::new(0.0, 0.0, 1.0, 1.0),
            )
        );
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn object_position_four_value_edge_offsets_clip_and_preserve_full_hit_bounds() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:position-edge-offset.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/left-top'><img src='memory:position-edge-offset.png' style='width:16px;height:8px;object-fit:none;object-position:left 4px top 2px'></a></p><p><a href='/right-bottom'><img src='memory:position-edge-offset.png' style='width:16px;height:8px;object-fit:none;object-position:right 4px bottom 2px'></a></p><p><a href='/bottom-left'><img src='memory:position-edge-offset.png' style='width:16px;height:8px;object-fit:none;object-position:bottom 2px left 4px'></a></p><p><a href='/contained-edge'><img src='memory:position-edge-offset.png' style='width:80px;height:36px;object-fit:contain;object-position:right 4px bottom 0'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(240.0, 120.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();

        assert_eq!(draws.len(), 4);
        assert_eq!(
            draws[0],
            (
                Rect::new(
                    layout.images[0].rect.origin.x + 4.0,
                    layout.images[0].rect.origin.y + 2.0,
                    12.0,
                    6.0,
                ),
                Rect::new(0.0, 0.0, 0.375, 0.375),
            )
        );
        assert_eq!(
            draws[1],
            (
                Rect::new(
                    layout.images[1].rect.origin.x,
                    layout.images[1].rect.origin.y,
                    12.0,
                    6.0,
                ),
                Rect::new(0.625, 0.625, 0.375, 0.375),
            )
        );
        assert_eq!(
            draws[2],
            (
                Rect::new(
                    layout.images[2].rect.origin.x + 4.0,
                    layout.images[2].rect.origin.y,
                    12.0,
                    6.0,
                ),
                Rect::new(0.0, 0.625, 0.375, 0.375),
            )
        );
        assert_eq!(
            draws[3],
            (
                Rect::new(
                    layout.images[3].rect.origin.x + 4.0,
                    layout.images[3].rect.origin.y,
                    72.0,
                    36.0,
                ),
                Rect::new(0.0, 0.0, 1.0, 1.0),
            )
        );
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn object_position_four_value_percentage_offsets_use_available_free_space() {
        let (inside_draw_rect, inside_uv_rect) = image_draw_geometry(
            Rect::new(10.0, 20.0, 80.0, 40.0),
            acro_geometry::Size::new(32.0, 16.0),
            ObjectPosition::from_edge_positions(
                LengthPercentage::Percentage(25.0),
                LengthPercentage::Percentage(50.0),
                true,
                true,
            ),
        );
        assert_eq!(inside_draw_rect, Rect::new(46.0, 32.0, 32.0, 16.0));
        assert_eq!(inside_uv_rect, Rect::new(0.0, 0.0, 1.0, 1.0));

        let (clipped_draw_rect, clipped_uv_rect) = image_draw_geometry(
            Rect::new(10.0, 20.0, 16.0, 10.0),
            acro_geometry::Size::new(32.0, 16.0),
            ObjectPosition::from_edge_positions(
                LengthPercentage::Percentage(25.0),
                LengthPercentage::Percentage(50.0),
                true,
                true,
            ),
        );
        assert_eq!(clipped_draw_rect, Rect::new(10.0, 20.0, 16.0, 10.0));
        assert_eq!(clipped_uv_rect, Rect::new(0.375, 0.1875, 0.5, 0.625));
    }

    #[test]
    fn object_position_full_percentage_keeps_extreme_free_space_finite() {
        let object_rect = positioned_object_rect(
            Rect::new(0.0, 0.0, f32::MAX, 80.0),
            Size::new(16.0, 16.0),
            ObjectPosition::new(100.0, 50.0),
        );
        assert_eq!(object_rect.origin.x, f32::MAX);
        assert_eq!(object_rect.origin.y, 32.0);
        assert!(object_rect.origin.x.is_finite());
    }

    #[test]
    fn object_position_falls_back_when_extreme_quad_edge_overflows() {
        let element_rect = Rect::new(2.0_f32.powi(102), 0.0, f32::MAX, 80.0);
        let object_size = Size::new(f32::MAX * 0.5, 16.0);
        let object_rect =
            positioned_object_rect(element_rect, object_size, ObjectPosition::new(100.0, 50.0));
        assert!(object_rect.origin.x.is_finite());
        assert!(!(object_rect.origin.x + object_rect.size.width).is_finite());

        let (draw_rect, uv_rect) =
            image_draw_geometry(element_rect, object_size, ObjectPosition::new(100.0, 50.0));

        assert_eq!(draw_rect, element_rect);
        assert!(rect_has_finite_bounds(draw_rect));
        assert_eq!(uv_rect, Rect::new(0.0, 0.0, 1.0, 1.0));
    }

    #[test]
    fn object_position_selects_cover_and_mixed_axis_none_source_regions() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:positioned-crop.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/cover'><img src='memory:positioned-crop.png' style='width:80px;height:36px;object-fit:cover;object-position:50% 100%'></a></p><p><a href='/wide'><img src='memory:positioned-crop.png' style='width:16px;height:24px;object-fit:none;object-position:100% 100%'></a></p><p><a href='/tall'><img src='memory:positioned-crop.png' style='width:64px;height:8px;object-fit:none;object-position:0% 0%'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 120.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();

        assert_eq!(draws.len(), 3);
        assert_eq!(draws[0].0, layout.images[0].rect);
        assert_eq!(draws[0].1, Rect::new(0.0, 0.1, 1.0, 0.9));
        assert_eq!(
            draws[1],
            (
                Rect::new(
                    layout.images[1].rect.origin.x,
                    layout.images[1].rect.origin.y + 8.0,
                    16.0,
                    16.0,
                ),
                Rect::new(0.5, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[2],
            (
                Rect::new(
                    layout.images[2].rect.origin.x,
                    layout.images[2].rect.origin.y,
                    32.0,
                    8.0,
                ),
                Rect::new(0.0, 0.0, 1.0, 0.5),
            )
        );
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn single_and_out_of_range_object_positions_align_and_clip() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:positioned.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/single'><img src='memory:positioned.png' style='width:80px;height:36px;object-fit:contain;object-position:0%'></a></p><p><a href='/right'><img src='memory:positioned.png' style='width:80px;height:36px;object-fit:contain;object-position:200% 50%'></a></p><p><a href='/left'><img src='memory:positioned.png' style='width:80px;height:36px;object-fit:contain;object-position:-100% 50%'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();

        assert_eq!(draws.len(), 3);
        assert_eq!(
            draws[0],
            (
                Rect::new(
                    layout.images[0].rect.origin.x,
                    layout.images[0].rect.origin.y,
                    72.0,
                    36.0,
                ),
                Rect::new(0.0, 0.0, 1.0, 1.0),
            )
        );
        assert_eq!(
            draws[1].0,
            Rect::new(
                layout.images[1].rect.origin.x + 16.0,
                layout.images[1].rect.origin.y,
                64.0,
                36.0,
            )
        );
        assert_eq!(draws[1].1.origin.x, 0.0);
        assert_eq!(draws[1].1.origin.y, 0.0);
        assert_eq!(draws[1].1.size.height, 1.0);
        assert!((draws[1].1.size.width - (8.0 / 9.0)).abs() < 0.000_01);
        assert_eq!(
            draws[2].0,
            Rect::new(
                layout.images[2].rect.origin.x,
                layout.images[2].rect.origin.y,
                64.0,
                36.0,
            )
        );
        assert!((draws[2].1.origin.x - (1.0 / 9.0)).abs() < 0.000_01);
        assert!((draws[2].1.size.width - (8.0 / 9.0)).abs() < 0.000_01);
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn keyword_and_mixed_object_positions_assign_axes_and_preserve_hit_bounds() {
        let mut builder = ImageResourcesBuilder::default();
        builder
            .push_encoded(
                "memory:positioned-keyword.png",
                include_bytes!("../../../tests/fixtures/explicit.png"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse(
            "<p><a href='/single'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:bottom'></a></p><p><a href='/reversed'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:left bottom'></a></p><p><a href='/center-right'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:center right'></a></p><p><a href='/left-half'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:left 50%'></a></p><p><a href='/center-vertical'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:center 20%'></a></p><p><a href='/percent-top'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:20% top'></a></p><p><a href='/percent-center'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:20% center'></a></p><p><a href='/negative-bottom'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:-50% bottom'></a></p><p><a href='/overflow-vertical'><img src='memory:positioned-keyword.png' style='width:16px;height:24px;object-fit:none;object-position:left 150%'></a></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 120.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);
        let draws: Vec<_> = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawImage { rect, uv_rect, .. } => Some((*rect, *uv_rect)),
                _ => None,
            })
            .collect();

        assert_eq!(draws.len(), 9);
        assert_eq!(
            draws[0],
            (
                Rect::new(
                    layout.images[0].rect.origin.x,
                    layout.images[0].rect.origin.y + 8.0,
                    16.0,
                    16.0,
                ),
                Rect::new(0.25, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[1],
            (
                Rect::new(
                    layout.images[1].rect.origin.x,
                    layout.images[1].rect.origin.y + 8.0,
                    16.0,
                    16.0,
                ),
                Rect::new(0.0, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[2],
            (
                Rect::new(
                    layout.images[2].rect.origin.x,
                    layout.images[2].rect.origin.y + 4.0,
                    16.0,
                    16.0,
                ),
                Rect::new(0.5, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[3],
            (
                Rect::new(
                    layout.images[3].rect.origin.x,
                    layout.images[3].rect.origin.y + 4.0,
                    16.0,
                    16.0,
                ),
                Rect::new(0.0, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[4],
            (
                Rect::new(
                    layout.images[4].rect.origin.x,
                    layout.images[4].rect.origin.y + 1.6,
                    16.0,
                    16.0,
                ),
                Rect::new(0.25, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[5],
            (
                Rect::new(
                    layout.images[5].rect.origin.x,
                    layout.images[5].rect.origin.y,
                    16.0,
                    16.0,
                ),
                Rect::new(0.1, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[6],
            (
                Rect::new(
                    layout.images[6].rect.origin.x,
                    layout.images[6].rect.origin.y + 4.0,
                    16.0,
                    16.0,
                ),
                Rect::new(0.1, 0.0, 0.5, 1.0),
            )
        );
        assert_eq!(
            draws[7],
            (
                Rect::new(
                    layout.images[7].rect.origin.x + 8.0,
                    layout.images[7].rect.origin.y + 8.0,
                    8.0,
                    16.0,
                ),
                Rect::new(0.0, 0.0, 0.25, 1.0),
            )
        );
        assert_eq!(
            draws[8],
            (
                Rect::new(
                    layout.images[8].rect.origin.x,
                    layout.images[8].rect.origin.y + 12.0,
                    16.0,
                    12.0,
                ),
                Rect::new(0.0, 0.0, 0.5, 0.75),
            )
        );
        assert_eq!(
            display
                .image_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            display
                .link_hit_regions
                .iter()
                .map(|region| region.rect)
                .collect::<Vec<_>>(),
            layout
                .images
                .iter()
                .map(|image| image.rect)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn large_finite_object_position_clips_without_nonfinite_geometry() {
        let element_rect = Rect::new(10.0, 20.0, 300.0, 80.0);
        let (draw_rect, uv_rect) = image_draw_geometry(
            element_rect,
            acro_geometry::Size::new(600.0, 80.0),
            ObjectPosition::new(f32::MAX, 50.0),
        );

        assert_eq!(draw_rect, Rect::new(10.0, 20.0, 0.0, 80.0));
        assert!(
            [
                draw_rect.origin.x,
                draw_rect.origin.y,
                draw_rect.size.width,
                draw_rect.size.height,
                uv_rect.origin.x,
                uv_rect.origin.y,
                uv_rect.size.width,
                uv_rect.size.height,
            ]
            .into_iter()
            .all(f32::is_finite)
        );

        let (length_draw_rect, length_uv_rect) = image_draw_geometry(
            element_rect,
            acro_geometry::Size::new(600.0, 80.0),
            ObjectPosition::from_components(
                LengthPercentage::Length(f32::MAX),
                LengthPercentage::Percentage(50.0),
            ),
        );
        assert_eq!(length_draw_rect, Rect::new(310.0, 20.0, 0.0, 80.0));
        assert!(
            [
                length_draw_rect.origin.x,
                length_draw_rect.origin.y,
                length_draw_rect.size.width,
                length_draw_rect.size.height,
                length_uv_rect.origin.x,
                length_uv_rect.origin.y,
                length_uv_rect.size.width,
                length_uv_rect.size.height,
            ]
            .into_iter()
            .all(f32::is_finite)
        );

        let (edge_draw_rect, edge_uv_rect) = image_draw_geometry(
            element_rect,
            acro_geometry::Size::new(600.0, 80.0),
            ObjectPosition::from_edge_offsets(f32::MAX, 0.0, true, false),
        );
        assert_eq!(edge_draw_rect, Rect::new(10.0, 20.0, 0.0, 80.0));
        assert!(
            [
                edge_draw_rect.origin.x,
                edge_draw_rect.origin.y,
                edge_draw_rect.size.width,
                edge_draw_rect.size.height,
                edge_uv_rect.origin.x,
                edge_uv_rect.origin.y,
                edge_uv_rect.size.width,
                edge_uv_rect.size.height,
            ]
            .into_iter()
            .all(f32::is_finite)
        );

        let (edge_draw_rect, edge_uv_rect) = image_draw_geometry(
            element_rect,
            acro_geometry::Size::new(600.0, 80.0),
            ObjectPosition::from_edge_positions(
                LengthPercentage::Percentage(f32::MAX),
                LengthPercentage::Percentage(-f32::MAX),
                true,
                true,
            ),
        );
        assert!(
            [
                edge_draw_rect.origin.x,
                edge_draw_rect.origin.y,
                edge_draw_rect.size.width,
                edge_draw_rect.size.height,
                edge_uv_rect.origin.x,
                edge_uv_rect.origin.y,
                edge_uv_rect.size.width,
                edge_uv_rect.size.height,
            ]
            .into_iter()
            .all(f32::is_finite)
        );
    }

    #[test]
    fn cover_geometry_crops_the_wider_source_axis() {
        let element_rect = Rect::new(10.0, 20.0, 36.0, 80.0);
        let (draw_rect, uv_rect) = image_draw_geometry(
            element_rect,
            acro_geometry::Size::new(160.0, 80.0),
            ObjectPosition::CENTER,
        );

        assert_eq!(draw_rect, element_rect);
        assert!((uv_rect.origin.x - 0.3875).abs() < 0.000_01);
        assert_eq!(uv_rect.origin.y, 0.0);
        assert!((uv_rect.size.width - 0.225).abs() < 0.000_01);
        assert_eq!(uv_rect.size.height, 1.0);
    }

    #[test]
    fn image_fragments_paint_neutral_placeholder_rectangles() {
        let document = parse("<img width='80' height='36'>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == layout.images[0].rect
                    && *color == Color::rgb(224, 224, 224)
        )));
    }

    #[test]
    fn text_input_value_is_clipped_and_excluded_from_page_text_selection() {
        let document = parse("before<input id='field' size='3' value='default'>after").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let input = layout
            .boxes
            .iter()
            .find(|fragment| fragment.border.used_widths() == [1.0; 4])
            .unwrap()
            .node;
        let value = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();
        let clip_rect = value.clip_rect.unwrap();
        let display = build_display_list(&layout);

        assert_eq!(display.text_sources.source(value.source), Some("defaul"));
        assert!(
            display
                .text_hit_regions
                .iter()
                .all(|region| region.node != input)
        );
        assert!(
            display
                .copy_text_nodes
                .iter()
                .all(|node| { display.text_sources.source(node.source) != Some("default") })
        );
        assert!(display.hit_test_items.iter().any(|item| matches!(
            item,
            HitTestItem::Box { node, rect, cursor, .. }
                if *node == input && *rect == layout.boxes.iter().find(|item| item.node == input).unwrap().rect
                    && *cursor == acro_foundation::Cursor::Text
        )));
        let draw_index = display
            .commands
            .iter()
            .position(|command| {
                matches!(
                    command,
                    DisplayCommand::DrawText { source, .. } if *source == value.source
                )
            })
            .unwrap();
        assert!(matches!(
            display.commands.get(draw_index - 1),
            Some(DisplayCommand::SetClip { rect: Some(rect) })
                if *rect == AxisClip::both(clip_rect)
        ));
        assert!(matches!(
            display.commands.get(draw_index + 1),
            Some(DisplayCommand::SetClip { rect: None })
        ));
    }

    #[test]
    fn focused_empty_input_placeholder_is_painted_but_not_copied_or_hit_as_text() {
        let document = parse(
            "<style>#field::placeholder { color:#abcdef; background-color:#fedcba; }</style><input id='field' placeholder='Type here' style='width:120px;color:rgb(20,30,40);caret-color:#28323c'>",
        )
        .unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == input)
            .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(
            display.text_sources.source(fragment.source),
            Some("Type here")
        );
        assert_eq!(fragment.color, Color::rgb(0xab, 0xcd, 0xef));
        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, range, color, .. }
                if *source == fragment.source
                    && range.len == "Type here".len() as u32
                    && *color == Color::rgb(0xab, 0xcd, 0xef)
        )));
        assert!(
            display
                .copy_text_nodes
                .iter()
                .all(|node| { display.text_sources.source(node.source) != Some("Type here") })
        );
        assert!(
            display
                .text_hit_regions
                .iter()
                .all(|region| region.node != input)
        );
        let input_hit = display.text_input_hit_region.as_ref().unwrap();
        assert_eq!(input_hit.node, input);
        assert_eq!(input_hit.source, None);
        assert_eq!(input_hit.range.start, 0);
        assert_eq!(input_hit.range.len, 0);

        let caret = layout.text_input_caret.unwrap();
        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == caret.rect && *color == Color::rgb(0x28, 0x32, 0x3c)
        )));
    }

    #[test]
    fn focused_empty_textarea_placeholder_is_painted_but_not_copied_or_hit_as_text() {
        let document = parse(
            "<style>#field::placeholder { color:#abcdef; background-color:#fedcba; }</style><textarea id='field' placeholder='Type here' style='width:120px;height:48px;color:rgb(20,30,40);caret-color:#28323c'></textarea>",
        )
        .unwrap();
        let textarea = document
            .node_ids()
            .find(|&node| document.textarea_value_cow(node).is_some())
            .unwrap();
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(textarea),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == textarea)
            .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(document.textarea_value_cow(textarea).as_deref(), Some(""));
        assert_eq!(
            display.text_sources.source(fragment.source),
            Some("Type here")
        );
        assert_eq!(fragment.color, Color::rgb(0xab, 0xcd, 0xef));
        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawText { source, range, color, .. }
                if *source == fragment.source
                    && range.len == "Type here".len() as u32
                    && *color == Color::rgb(0xab, 0xcd, 0xef)
        )));
        assert!(
            display
                .copy_text_nodes
                .iter()
                .all(|node| { display.text_sources.source(node.source) != Some("Type here") })
        );
        assert!(
            display
                .text_hit_regions
                .iter()
                .all(|region| region.node != textarea)
        );
        let control_hit = display.text_input_hit_region.as_ref().unwrap();
        assert_eq!(control_hit.node, textarea);
        assert_eq!(control_hit.source, None);
        assert_eq!(control_hit.range.start, 0);
        assert_eq!(control_hit.range.len, 0);
        assert!(layout.text_input_caret.is_some());
        assert_eq!(document.text_input_caret_offset(textarea), Some(0));
    }

    #[test]
    fn focused_text_input_paints_a_clipped_caret_without_text_hit_regions() {
        let document = parse(
            "<style>#field:focus { caret-color:blue }</style><input id='field' value='ab' style='color:red'>",
        )
        .unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let caret = layout.text_input_caret.unwrap();
        let display = build_display_list(&layout);
        let fill_index = display
            .commands
            .iter()
            .position(|command| {
                matches!(command,
                DisplayCommand::FillRect { rect, color }
                    if *rect == caret.rect && *color == Color::rgb(0, 0, 255))
            })
            .unwrap();

        assert!(matches!(
            display.commands.get(fill_index - 1),
            Some(DisplayCommand::SetClip { rect: Some(rect) })
                if *rect == AxisClip::both(caret.clip_rect)
        ));
        assert!(matches!(
            display.commands.get(fill_index + 1),
            Some(DisplayCommand::SetClip { rect: None })
        ));
        assert!(
            display
                .text_hit_regions
                .iter()
                .all(|region| region.node != input)
        );
        assert!(
            display
                .copy_text_nodes
                .iter()
                .all(|node| { display.text_sources.source(node.source) != Some("ab") })
        );

        let blurred = layout_document(
            &document,
            &compute_styles(&document),
            Size::new(200.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        assert!(blurred.text_input_caret.is_none());
    }

    #[test]
    fn placeholder_text_decoration_reaches_the_existing_paint_path() {
        let document = parse(
            "<style>input::placeholder { text-decoration-line:underline; text-decoration-style:double; text-decoration-color:red; }</style><input placeholder='hint'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let text_index = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();
        let strips = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color }
                    if rect.size.height == 1.0 && *color == Color::rgb(255, 0, 0) =>
                {
                    Some((index, *rect))
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(strips.len(), 2);
        assert!(strips.iter().all(|(index, _)| *index < text_index));
        assert_eq!(strips[1].1.origin.y - strips[0].1.origin.y, 2.0);
    }

    #[test]
    fn focused_text_input_selection_is_clipped_and_painted_behind_text() {
        let mut document = parse("<input id='field' value='ab'>").unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let selection = layout.text_input_selection.as_ref().unwrap();
        let display = build_display_list(&layout);
        let fill_index = display
            .commands
            .iter()
            .position(|command| {
                matches!(command, DisplayCommand::FillRect { rect, color }
                    if *rect == selection.rect && *color == Color::rgb(173, 216, 255))
            })
            .unwrap();
        let text_index = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();

        assert!(matches!(
            display.commands.get(fill_index - 1),
            Some(DisplayCommand::SetClip { rect: Some(rect) })
                if *rect == AxisClip::both(selection.clip_rect)
        ));
        assert!(matches!(
            display.commands.get(fill_index + 1),
            Some(DisplayCommand::SetClip { rect: None })
        ));
        assert!(fill_index < text_index);
        assert!(
            display
                .text_hit_regions
                .iter()
                .all(|region| region.node != input)
        );
    }

    #[test]
    fn focused_textarea_paints_each_selected_visual_row_before_text() {
        let mut document =
            parse("<textarea id='field' rows='3' cols='4'>ab\ncd\n</textarea>").unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        for _ in 0..4 {
            assert_eq!(
                document.move_text_input_caret_with_selection(
                    input,
                    TextInputCaretMove::Right,
                    true,
                ),
                Ok(true)
            );
        }
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let selection = layout.text_input_selection.as_ref().unwrap();
        assert_eq!(selection.additional_rects.len(), 1);
        let display = build_display_list(&layout);
        let selected_rects = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color } if *color == Color::rgb(173, 216, 255) => {
                    Some((index, *rect))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let text_index = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();

        assert_eq!(
            selected_rects
                .iter()
                .map(|(_, rect)| *rect)
                .collect::<Vec<_>>(),
            std::iter::once(&selection.rect)
                .chain(selection.additional_rects.iter())
                .copied()
                .collect::<Vec<_>>()
        );
        assert!(selected_rects.iter().all(|(index, _)| *index < text_index));
    }

    #[test]
    fn inherited_current_color_uses_focused_input_text_color_for_caret() {
        let document = parse(
            "<div style='color:red; caret-color:currentColor'><input id='field' value='ab' style='color:blue'></div>",
        )
        .unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(input),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let caret = layout.text_input_caret.unwrap();
        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| {
            matches!(command,
            DisplayCommand::FillRect { rect, color }
                if *rect == caret.rect && *color == Color::rgb(0, 0, 255))
        }));
    }

    #[test]
    fn solid_box_borders_emit_non_overlapping_fill_rectangles() {
        let document = parse(
            "<div style='width:40px;height:20px;border-style:solid;border-width:1px 2px 3px 4px;border-color:#123456'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let box_rect = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == [Color::rgb(18, 52, 86); 4]
                    && fragment.border.used_widths() == [1.0, 2.0, 3.0, 4.0]
            })
            .unwrap()
            .rect;
        let display = build_display_list(&layout);
        let border_rects = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color } if *color == Color::rgb(18, 52, 86) => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(border_rects.len(), 4);
        assert_eq!(
            border_rects[0],
            acro_geometry::Rect::new(
                box_rect.origin.x,
                box_rect.origin.y,
                box_rect.size.width,
                1.0
            )
        );
        assert_eq!(
            border_rects[1],
            acro_geometry::Rect::new(
                box_rect.origin.x,
                box_rect.origin.y + box_rect.size.height - 3.0,
                box_rect.size.width,
                3.0
            )
        );
        assert_eq!(
            border_rects[2],
            acro_geometry::Rect::new(
                box_rect.origin.x,
                box_rect.origin.y + 1.0,
                4.0,
                box_rect.size.height - 4.0
            )
        );
        assert_eq!(
            border_rects[3],
            acro_geometry::Rect::new(
                box_rect.origin.x + box_rect.size.width - 2.0,
                box_rect.origin.y + 1.0,
                2.0,
                box_rect.size.height - 4.0
            )
        );
    }

    #[test]
    fn border_shorthand_reaches_solid_box_paint() {
        let document =
            parse("<div style='width:40px;height:20px;border:#123456 solid 2px'></div>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        assert!(layout.boxes.iter().any(|fragment| {
            fragment.border.colors == [Color::rgb(18, 52, 86); 4]
                && fragment.border.styles == [acro_style::BorderStyle::Solid; 4]
                && fragment.border.used_widths() == [2.0; 4]
        }));

        let display = build_display_list(&layout);
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == Color::rgb(18, 52, 86)))
                .count(),
            4
        );
    }

    #[test]
    fn css_ui_outline_paints_rectangular_strips_and_rounded_ring_after_content() {
        let rectangular_color = Color::rgb(18, 52, 86);
        let rounded_color = Color::rgb(101, 67, 33);
        let focused_color = Color::rgb(170, 187, 204);
        let document = parse(
            "<style>#focused:focus{outline:2px solid #aabbcc;outline-offset:3px}</style><div style='width:40px;height:20px;outline:2px solid #123456'>rect</div><div style='width:40px;height:20px;outline:2px solid #654321;border-radius:8px'>round</div><a id='focused' href='/focus' style='display:block;width:40px;height:20px'>focus</a>",
        )
        .unwrap();
        let focused_node = document
            .node_ids()
            .find(|&node| matches!(document.node(node).map(|node| node.kind()), Some(acro_dom::NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "focused")))
            .unwrap();
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(focused_node),
                ..StyleInteractionState::default()
            },
        );
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rectangular = layout
            .boxes
            .iter()
            .find(|fragment| fragment.outline.color == rectangular_color)
            .unwrap();
        let rounded = layout
            .boxes
            .iter()
            .find(|fragment| fragment.outline.color == rounded_color)
            .unwrap();
        let display = build_display_list(&layout);
        let rectangular_strips = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| match command {
                DisplayCommand::FillRect { rect, color } if *color == rectangular_color => {
                    Some((index, *rect))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let rounded_outer = acro_geometry::Rect::new(
            rounded.rect.origin.x - 2.0,
            rounded.rect.origin.y - 2.0,
            rounded.rect.size.width + 4.0,
            rounded.rect.size.height + 4.0,
        );
        let focused = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == focused_node && fragment.outline.is_painted())
            .unwrap();

        assert_eq!(rectangular_strips.len(), 4);
        assert_eq!(
            rectangular_strips
                .iter()
                .map(|(_, rect)| *rect)
                .collect::<Vec<_>>(),
            [
                acro_geometry::Rect::new(
                    rectangular.rect.origin.x - 2.0,
                    rectangular.rect.origin.y - 2.0,
                    rectangular.rect.size.width + 4.0,
                    2.0,
                ),
                acro_geometry::Rect::new(
                    rectangular.rect.origin.x + rectangular.rect.size.width,
                    rectangular.rect.origin.y,
                    2.0,
                    rectangular.rect.size.height,
                ),
                acro_geometry::Rect::new(
                    rectangular.rect.origin.x - 2.0,
                    rectangular.rect.origin.y + rectangular.rect.size.height,
                    rectangular.rect.size.width + 4.0,
                    2.0,
                ),
                acro_geometry::Rect::new(
                    rectangular.rect.origin.x - 2.0,
                    rectangular.rect.origin.y,
                    2.0,
                    rectangular.rect.size.height,
                ),
            ]
        );
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer, inner, solid_sides, colors }
                if outer.rect == rounded_outer
                    && inner.rect == rounded.rect
                    && *solid_sides == [true; 4]
                    && *colors == [rounded_color; 4])));
        let last_text = display
            .commands
            .iter()
            .rposition(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();
        assert!(
            rectangular_strips
                .iter()
                .all(|(index, _)| *index > last_text)
        );
        assert!(display.commands.iter().enumerate().any(|(index, command)| {
            index > last_text
                && matches!(command,
                    DisplayCommand::FillRoundedBorder { colors, .. }
                        if *colors == [rounded_color; 4])
        }));
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == focused_color))
                .count(),
            4
        );
        assert!(display.commands.iter().any(|command| {
            matches!(command,
            DisplayCommand::FillRect { rect, color }
                if *color == focused_color
                    && *rect == acro_geometry::Rect::new(
                        focused.rect.origin.x - 5.0,
                        focused.rect.origin.y - 5.0,
                        focused.rect.size.width + 10.0,
                        2.0,
                    ))
        }));
    }

    #[test]
    fn outline_style_reset_suppresses_outline_without_changing_layout_or_border_paint() {
        let border_color = Color::rgb(18, 52, 86);
        let outline_color = Color::rgb(101, 67, 33);
        let document = parse(
            "<div id='reset' style='width:40px;height:20px;border:2px solid #123456;outline:6px solid #654321;outline-offset:3px;outline-style:initial'></div><div id='solid' style='width:40px;height:20px;border:2px solid #123456;outline:6px solid #654321;outline-style:solid'></div>",
        )
        .unwrap();
        let node_for = |id_value: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id_value))
                })
                .unwrap()
        };
        let reset_node = node_for("reset");
        let solid_node = node_for("solid");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let reset = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == reset_node)
            .unwrap();
        let solid = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == solid_node)
            .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(reset.outline.style, OutlineStyle::None);
        assert_eq!(reset.outline.width, 6.0);
        assert_eq!(reset.outline.offset, 3.0);
        assert_eq!(reset.outline.color, outline_color);
        assert!(!reset.outline.is_painted());
        assert_eq!(reset.rect.size, solid.rect.size);
        assert_eq!(reset.border.used_widths(), [2.0; 4]);
        assert_eq!(solid.border.used_widths(), [2.0; 4]);
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == border_color))
                .count(),
            8
        );
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == outline_color))
                .count(),
            4
        );
        assert!(solid.outline.is_painted());
    }

    #[test]
    fn outline_css_wide_resets_reach_paint_without_resetting_offset_or_border() {
        let outline_color = Color::rgb(18, 52, 86);
        let border_color = Color::rgb(101, 67, 33);
        let document = parse(
            "<div id='longhand' style='width:40px;height:20px;color:#123456;border:1px solid #654321;outline:8px solid red;outline-offset:4px;outline-color:initial;outline-width:initial;outline-offset:initial'></div><div id='shorthand' style='width:40px;height:20px;border:1px solid #654321;outline:7px solid red;outline-offset:5px;outline:initial'></div>",
        )
        .unwrap();
        let node_for = |id_value: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id_value))
                })
                .unwrap()
        };
        let longhand_node = node_for("longhand");
        let shorthand_node = node_for("shorthand");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let longhand = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == longhand_node)
            .unwrap();
        let shorthand = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == shorthand_node)
            .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(longhand.outline.style, OutlineStyle::Solid);
        assert_eq!(longhand.outline.width, 3.0);
        assert_eq!(longhand.outline.offset, 0.0);
        assert_eq!(longhand.outline.color, outline_color);
        assert!(longhand.outline.is_painted());
        assert_eq!(shorthand.outline.style, OutlineStyle::None);
        assert_eq!(shorthand.outline.width, 3.0);
        assert_eq!(shorthand.outline.offset, 5.0);
        assert!(!shorthand.outline.is_painted());
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == outline_color))
                .count(),
            4
        );
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == border_color))
                .count(),
            8
        );
    }

    #[test]
    fn inherited_outline_shorthand_reaches_paint_as_parent_computed_values() {
        let outline_color = Color::rgb(101, 67, 33);
        let document = parse(
            "<div style='color:#123456;outline:4px solid currentColor'><div id='inherited' style='color:#654321;width:40px;height:20px;outline:inherit'></div></div><div id='explicit' style='color:#654321;width:40px;height:20px;outline:4px solid currentColor'></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let inherited_node = node_for("inherited");
        let explicit_node = node_for("explicit");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let inherited = fragment_for(inherited_node);
        let explicit = fragment_for(explicit_node);
        let display = build_display_list(&layout);

        assert_eq!(inherited.rect.size, explicit.rect.size);
        assert_eq!(inherited.outline, explicit.outline);
        assert_eq!(inherited.outline.width, 4.0);
        assert_eq!(inherited.outline.style, acro_style::OutlineStyle::Solid);
        assert_eq!(inherited.outline.color, outline_color);
        for fragment in [inherited, explicit] {
            let expected_top = acro_geometry::Rect::new(
                fragment.rect.origin.x - 4.0,
                fragment.rect.origin.y - 4.0,
                fragment.rect.size.width + 8.0,
                4.0,
            );
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRect { rect, color }
                    if *rect == expected_top && *color == outline_color)));
        }
    }

    #[test]
    fn page_outlines_precede_fixed_content_and_fixed_outlines_follow_it() {
        let page_outline_color = Color::rgb(220, 0, 0);
        let fixed_outline_color = Color::rgb(0, 0, 220);
        let document = parse(
            "<div id='page' style='width:30px;height:20px;opacity:.5;outline:2px solid #dc0000'>page</div><div id='fixed' style='position:fixed;left:8px;top:8px;width:30px;height:20px;outline:2px solid #0000dc'>fixed</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let fixed_section = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::BeginViewportFixed))
            .unwrap();
        let page_outline = display
            .commands
            .iter()
            .position(|command| {
                matches!(command,
                DisplayCommand::FillRect { color, .. } if *color == page_outline_color)
            })
            .unwrap();
        let fixed_outline = display
            .commands
            .iter()
            .position(|command| {
                matches!(command,
                DisplayCommand::FillRect { color, .. } if *color == fixed_outline_color)
            })
            .unwrap();

        assert!(page_outline < fixed_section);
        assert!(fixed_section < fixed_outline);
        assert!(display.opacity_outline_commands.iter().any(|outline| {
            matches!(display.commands.get(outline.command_index),
                Some(DisplayCommand::FillRect { color, .. }) if *color == page_outline_color)
        }));
    }

    #[test]
    fn css_ui_outline_offset_moves_ring_and_clamps_negative_geometry() {
        let positive_color = Color::rgb(30, 60, 90);
        let negative_color = Color::rgb(90, 60, 30);
        let clamped_color = Color::rgb(60, 30, 90);
        let rounded_color = Color::rgb(90, 30, 60);
        let document = parse(
            "<div style='width:40px;height:20px;outline:2px solid #1e3c5a;outline-offset:3px'></div><div style='width:40px;height:20px;outline:2px solid #5a3c1e;outline-offset:-4px'></div><div style='width:40px;height:20px;outline:2px solid #3c1e5a;outline-offset:-100px'></div><div style='width:40px;height:20px;border-radius:8px;outline:2px solid #5a1e3c;outline-offset:3px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment_for = |color| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.outline.color == color)
                .unwrap()
        };
        let display = build_display_list(&layout);
        let rects_for = |color| {
            display
                .commands
                .iter()
                .filter_map(|command| match command {
                    DisplayCommand::FillRect {
                        rect,
                        color: command_color,
                    } if *command_color == color => Some(*rect),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        let positive = fragment_for(positive_color).rect;
        assert_eq!(
            rects_for(positive_color),
            [
                acro_geometry::Rect::new(
                    positive.origin.x - 5.0,
                    positive.origin.y - 5.0,
                    positive.size.width + 10.0,
                    2.0,
                ),
                acro_geometry::Rect::new(
                    positive.origin.x + positive.size.width + 3.0,
                    positive.origin.y - 3.0,
                    2.0,
                    positive.size.height + 6.0,
                ),
                acro_geometry::Rect::new(
                    positive.origin.x - 5.0,
                    positive.origin.y + positive.size.height + 3.0,
                    positive.size.width + 10.0,
                    2.0,
                ),
                acro_geometry::Rect::new(
                    positive.origin.x - 5.0,
                    positive.origin.y - 3.0,
                    2.0,
                    positive.size.height + 6.0,
                ),
            ]
        );

        let negative = fragment_for(negative_color).rect;
        assert_eq!(
            rects_for(negative_color),
            [
                acro_geometry::Rect::new(
                    negative.origin.x + 2.0,
                    negative.origin.y + 2.0,
                    negative.size.width - 4.0,
                    2.0,
                ),
                acro_geometry::Rect::new(
                    negative.origin.x + negative.size.width - 4.0,
                    negative.origin.y + 4.0,
                    2.0,
                    negative.size.height - 8.0,
                ),
                acro_geometry::Rect::new(
                    negative.origin.x + 2.0,
                    negative.origin.y + negative.size.height - 4.0,
                    negative.size.width - 4.0,
                    2.0,
                ),
                acro_geometry::Rect::new(
                    negative.origin.x + 2.0,
                    negative.origin.y + 4.0,
                    2.0,
                    negative.size.height - 8.0,
                ),
            ]
        );

        let clamped = fragment_for(clamped_color).rect;
        assert_eq!(
            rects_for(clamped_color),
            [
                acro_geometry::Rect::new(clamped.origin.x + 18.0, clamped.origin.y + 8.0, 4.0, 2.0),
                acro_geometry::Rect::new(
                    clamped.origin.x + 18.0,
                    clamped.origin.y + 10.0,
                    4.0,
                    2.0
                ),
            ]
        );

        let rounded = fragment_for(rounded_color).rect;
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer, inner, colors, .. }
                if outer.rect == acro_geometry::Rect::new(
                    rounded.origin.x - 5.0,
                    rounded.origin.y - 5.0,
                    rounded.size.width + 10.0,
                    rounded.size.height + 10.0,
                )
                    && inner.rect == acro_geometry::Rect::new(
                        rounded.origin.x - 3.0,
                        rounded.origin.y - 3.0,
                        rounded.size.width + 6.0,
                        rounded.size.height + 6.0,
                    )
                    && *colors == [rounded_color; 4])));
    }

    #[test]
    fn css_ui_outline_paints_zero_width_and_zero_height_boxes() {
        let zero_width_color = Color::rgb(119, 136, 153);
        let zero_height_color = Color::rgb(153, 136, 119);
        let document = parse(
            "<div style='width:0;height:20px;outline:2px solid #778899'></div><div style='width:40px;height:0;outline:2px solid #998877'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let zero_width = layout
            .boxes
            .iter()
            .find(|fragment| fragment.outline.color == zero_width_color)
            .unwrap();
        let zero_height = layout
            .boxes
            .iter()
            .find(|fragment| fragment.outline.color == zero_height_color)
            .unwrap();
        assert_eq!(zero_width.rect.size.width, 0.0);
        assert_eq!(zero_height.rect.size.height, 0.0);

        let display = build_display_list(&layout);
        let zero_width_rects = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color } if *color == zero_width_color => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let zero_height_rects = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color } if *color == zero_height_color => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(zero_width_rects.len(), 4);
        assert_eq!(
            zero_width_rects[0],
            acro_geometry::Rect::new(
                zero_width.rect.origin.x - 2.0,
                zero_width.rect.origin.y - 2.0,
                4.0,
                2.0,
            )
        );
        assert_eq!(
            zero_width_rects[1],
            acro_geometry::Rect::new(
                zero_width.rect.origin.x,
                zero_width.rect.origin.y,
                2.0,
                zero_width.rect.size.height,
            )
        );
        assert_eq!(
            zero_width_rects[2],
            acro_geometry::Rect::new(
                zero_width.rect.origin.x - 2.0,
                zero_width.rect.origin.y + zero_width.rect.size.height,
                4.0,
                2.0,
            )
        );
        assert_eq!(
            zero_width_rects[3],
            acro_geometry::Rect::new(
                zero_width.rect.origin.x - 2.0,
                zero_width.rect.origin.y,
                2.0,
                zero_width.rect.size.height,
            )
        );
        assert_eq!(zero_height_rects.len(), 2);
        assert_eq!(
            zero_height_rects[0],
            acro_geometry::Rect::new(
                zero_height.rect.origin.x - 2.0,
                zero_height.rect.origin.y - 2.0,
                zero_height.rect.size.width + 4.0,
                2.0,
            )
        );
        assert_eq!(
            zero_height_rects[1],
            acro_geometry::Rect::new(
                zero_height.rect.origin.x - 2.0,
                zero_height.rect.origin.y,
                zero_height.rect.size.width + 4.0,
                2.0,
            )
        );
    }

    #[test]
    fn css_ui_outline_calculated_lengths_reach_paint_geometry() {
        let outline_color = Color::rgb(18, 52, 86);
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><div style='width:40px;height:20px;font-size:10px;outline:calc(1em + 2px) solid #123456;outline-offset:calc(1rem - 25px)'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.outline.color == outline_color)
            .unwrap();
        let rect = fragment.rect;

        assert_eq!(fragment.outline.width, 12.0);
        assert_eq!(fragment.outline.offset, -5.0);

        let display = build_display_list(&layout);
        let outline_rects = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color } if *color == outline_color => Some(*rect),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            outline_rects,
            [
                acro_geometry::Rect::new(
                    rect.origin.x - 7.0,
                    rect.origin.y - 7.0,
                    rect.size.width + 14.0,
                    12.0,
                ),
                acro_geometry::Rect::new(
                    rect.origin.x + rect.size.width - 5.0,
                    rect.origin.y + 5.0,
                    12.0,
                    rect.size.height - 10.0,
                ),
                acro_geometry::Rect::new(
                    rect.origin.x - 7.0,
                    rect.origin.y + rect.size.height - 5.0,
                    rect.size.width + 14.0,
                    12.0,
                ),
                acro_geometry::Rect::new(
                    rect.origin.x - 7.0,
                    rect.origin.y + 5.0,
                    12.0,
                    rect.size.height - 10.0,
                ),
            ]
        );
    }

    #[test]
    fn css_ui_outline_reserves_nested_clip_transitions() {
        let document = parse(
            "<div style='overflow:hidden;width:120px;height:120px'><div style='width:100px;height:100px;background-color:#eeeeee;border:1px solid #111111;outline:2px solid red'><div style='overflow:hidden;width:80px;height:80px'><div style='width:60px;height:60px;background-color:#dddddd;border:1px solid #222222;outline:2px solid green'><div style='overflow:hidden;width:40px;height:40px'><div style='width:20px;height:20px;background-color:#cccccc;border:1px solid #333333;outline:2px solid blue'></div></div></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 200.0), &FixedMeasurer).unwrap();

        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { color, .. } if *color == Color::rgb(255, 0, 0))));
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { color, .. } if *color == Color::rgb(0, 128, 0))));
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { color, .. } if *color == Color::rgb(0, 0, 255))));
        assert!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command, DisplayCommand::SetClipContext { .. }))
                .count()
                >= 4
        );
    }

    #[test]
    fn hidden_border_has_zero_used_width_and_emits_no_paint() {
        let document =
            parse("<div style='width:40px;height:20px;border:thick hidden #123456'></div>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();

        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.border.colors == [Color::rgb(18, 52, 86); 4])
            .unwrap();
        assert_eq!(fragment.border.styles, [acro_style::BorderStyle::Hidden; 4]);
        assert_eq!(fragment.border.widths, [5.0; 4]);
        assert_eq!(fragment.border.used_widths(), [0.0; 4]);

        let display = build_display_list(&layout);
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == Color::rgb(18, 52, 86)))
                .count(),
            0
        );
    }

    #[test]
    fn per_side_border_width_longhands_reach_asymmetric_painted_rectangles() {
        let document = parse(
            "<div style='width:40px;height:20px;border:4px solid #123456;border-top-width:thin;border-right-width:medium;border-bottom-width:thick;border-left-width:4px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();

        let box_fragment = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == [Color::rgb(18, 52, 86); 4]
                    && fragment.border.styles == [acro_style::BorderStyle::Solid; 4]
                    && fragment.border.used_widths() == [1.0, 3.0, 5.0, 4.0]
            })
            .unwrap();
        let box_rect = box_fragment.rect;
        let display = build_display_list(&layout);
        let border_rects = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color } if *color == Color::rgb(18, 52, 86) => {
                    Some(*rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(border_rects.len(), 4);
        assert_eq!(
            border_rects[0],
            acro_geometry::Rect::new(
                box_rect.origin.x,
                box_rect.origin.y,
                box_rect.size.width,
                1.0
            )
        );
        assert_eq!(
            border_rects[1],
            acro_geometry::Rect::new(
                box_rect.origin.x,
                box_rect.origin.y + box_rect.size.height - 5.0,
                box_rect.size.width,
                5.0
            )
        );
        assert_eq!(
            border_rects[2],
            acro_geometry::Rect::new(
                box_rect.origin.x,
                box_rect.origin.y + 1.0,
                4.0,
                box_rect.size.height - 6.0
            )
        );
        assert_eq!(
            border_rects[3],
            acro_geometry::Rect::new(
                box_rect.origin.x + box_rect.size.width - 3.0,
                box_rect.origin.y + 1.0,
                3.0,
                box_rect.size.height - 6.0
            )
        );
    }

    #[test]
    fn border_width_css_wide_resets_match_explicit_medium_geometry_and_paint() {
        let color = Color::rgb(18, 52, 86);
        let document = parse(
            "<div id='rect-initial' style='width:40px;height:20px;border:1px solid #123456;border-width:initial'></div><div id='rect-medium' style='width:40px;height:20px;border:1px solid #123456;border-width:medium'></div><div id='rounded-unset' style='width:40px;height:20px;border:1px solid #123456;border-width:unset;border-radius:8px'></div><div id='rounded-medium' style='width:40px;height:20px;border:1px solid #123456;border-width:medium;border-radius:8px'></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 140.0), &FixedMeasurer).unwrap();
        let fragment_for = |target: &str| {
            let node = node_for(target);
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let rect_initial = fragment_for("rect-initial");
        let rect_medium = fragment_for("rect-medium");
        let rounded_unset = fragment_for("rounded-unset");
        let rounded_medium = fragment_for("rounded-medium");

        assert_eq!(rect_initial.rect.size, rect_medium.rect.size);
        assert_eq!(rounded_unset.rect.size, rounded_medium.rect.size);
        for fragment in [rect_initial, rect_medium, rounded_unset, rounded_medium] {
            assert_eq!(fragment.border.widths, [3.0; 4]);
            assert_eq!(fragment.border.used_widths(), [3.0; 4]);
            assert_eq!(fragment.border.styles, [acro_style::BorderStyle::Solid; 4]);
            assert_eq!(fragment.border.colors, [color; 4]);
        }

        let display = build_display_list(&layout);
        let rect_border_count = display
            .commands
            .iter()
            .filter(|command| {
                matches!(command,
                DisplayCommand::FillRect { color: command_color, .. } if *command_color == color)
            })
            .count();
        assert_eq!(rect_border_count, 8);
        let rounded_borders = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRoundedBorder {
                    outer,
                    inner,
                    colors,
                    ..
                } if *colors == [color; 4] => Some((*outer, *inner)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(rounded_borders.len(), 2);
        assert!(
            rounded_borders
                .iter()
                .all(|(outer, inner)| *inner == outer.inset([3.0; 4]))
        );
    }

    #[test]
    fn inherited_border_widths_reach_rounded_paint_as_computed_values() {
        let colors = [
            Color::rgb(128, 0, 128),
            Color::rgb(255, 165, 0),
            Color::rgb(0, 0, 0),
            Color::rgb(255, 255, 255),
        ];
        let document = parse(
            "<div style='visibility:hidden;border-width:7px 8px 9px 10px;border-style:solid hidden none solid'><div id='all-inherit' style='visibility:visible;width:40px;height:20px;border-width:inherit;border-style:solid;border-color:purple orange black white;border-radius:8px'></div><div id='all-explicit' style='visibility:visible;width:40px;height:20px;border-width:7px 0 0 10px;border-style:solid;border-color:purple orange black white;border-radius:8px'></div><div id='side-inherit' style='visibility:visible;width:40px;height:20px;border-width:1px 2px 3px 4px;border-style:solid;border-color:purple orange black white;border-radius:8px;border-right-width:inherit'></div><div id='side-explicit' style='visibility:visible;width:40px;height:20px;border-width:1px 0 3px 4px;border-style:solid;border-color:purple orange black white;border-radius:8px'></div></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let node_pairs = [
            (node_for("all-inherit"), node_for("all-explicit")),
            (node_for("side-inherit"), node_for("side-explicit")),
        ];
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let display = build_display_list(&layout);

        for (inherited_node, explicit_node) in node_pairs {
            let inherited = fragment_for(inherited_node);
            let explicit = fragment_for(explicit_node);
            assert_eq!(inherited.rect.size, explicit.rect.size);
            assert_eq!(inherited.border.widths, explicit.border.widths);
            assert_eq!(
                inherited.border.used_widths(),
                explicit.border.used_widths()
            );
            assert_eq!(inherited.border.styles, [acro_style::BorderStyle::Solid; 4]);
            assert_eq!(inherited.border.styles, explicit.border.styles);
            assert_eq!(inherited.border.colors, colors);
            assert_eq!(inherited.border.colors, explicit.border.colors);

            let outer = acro_geometry::RoundedRect::masked(
                inherited.rect,
                inherited.border_radii,
                inherited.border_radius_corners,
            );
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides, colors: command_colors }
                    if *command_outer == outer
                        && *inner == outer.inset(inherited.border.used_widths())
                        && *solid_sides == [true; 4]
                        && *command_colors == colors)));
        }
    }

    #[test]
    fn border_shorthand_css_wide_resets_match_explicit_initial_components() {
        let color = Color::rgb(18, 52, 86);
        let red = Color::rgb(255, 0, 0);
        let side_colors = [color, red, red, red];
        let side_widths = [0.0, 4.0, 4.0, 4.0];
        let document = parse(
            "<div id='all-initial' style='width:40px;height:20px;color:#123456;border:4px solid red;border:initial'></div><div id='all-none' style='width:40px;height:20px;color:#123456;border:none'></div><div id='all-unset' style='width:40px;height:20px;color:#123456;border:4px solid red;border:unset;border-radius:8px'></div><div id='all-rounded-none' style='width:40px;height:20px;color:#123456;border:none;border-radius:8px'></div><div id='top-initial' style='width:40px;height:20px;color:#123456;border:4px solid red;border-top:initial'></div><div id='top-none' style='width:40px;height:20px;color:#123456;border:4px solid red;border-top:none'></div><div id='rounded-top-unset' style='width:40px;height:20px;color:#123456;border:4px solid red;border-top:unset;border-radius:8px'></div><div id='rounded-top-none' style='width:40px;height:20px;color:#123456;border:4px solid red;border-top:none;border-radius:8px'></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 240.0), &FixedMeasurer).unwrap();
        let fragment_for = |target: &str| {
            let node = node_for(target);
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let all_initial = fragment_for("all-initial");
        let all_none = fragment_for("all-none");
        let all_unset = fragment_for("all-unset");
        let all_rounded_none = fragment_for("all-rounded-none");
        let top_initial = fragment_for("top-initial");
        let top_none = fragment_for("top-none");
        let rounded_top_unset = fragment_for("rounded-top-unset");
        let rounded_top_none = fragment_for("rounded-top-none");

        assert_eq!(all_initial.rect.size, all_none.rect.size);
        assert_eq!(all_unset.rect.size, all_rounded_none.rect.size);
        for fragment in [all_initial, all_none, all_unset, all_rounded_none] {
            assert_eq!(fragment.border.widths, [3.0; 4]);
            assert_eq!(fragment.border.styles, [acro_style::BorderStyle::None; 4]);
            assert_eq!(fragment.border.colors, [color; 4]);
            assert_eq!(fragment.border.used_widths(), [0.0; 4]);
        }

        for (reset, explicit) in [
            (top_initial, top_none),
            (rounded_top_unset, rounded_top_none),
        ] {
            assert_eq!(reset.rect.size, explicit.rect.size);
            assert_eq!(reset.border.widths, [3.0, 4.0, 4.0, 4.0]);
            assert_eq!(reset.border.widths, explicit.border.widths);
            assert_eq!(reset.border.styles, explicit.border.styles);
            assert_eq!(reset.border.colors, explicit.border.colors);
            assert_eq!(reset.border.colors, side_colors);
            assert_eq!(reset.border.used_widths(), side_widths);
        }

        let display = build_display_list(&layout);
        let side_borders = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRoundedBorder {
                    outer,
                    inner,
                    solid_sides,
                    colors,
                } if *solid_sides == [false, true, true, true] && *colors == side_colors => {
                    Some((*outer, *inner))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(side_borders.len(), 4);
        assert!(
            side_borders
                .iter()
                .all(|(outer, inner)| *inner == outer.inset(side_widths))
        );
    }

    #[test]
    fn inherited_border_shorthands_reach_rectangular_and_rounded_paint() {
        let colors = [
            Color::rgb(18, 52, 86),
            Color::rgb(0, 128, 0),
            Color::rgb(0, 0, 255),
            Color::rgb(255, 255, 0),
        ];
        let widths = [1.0, 0.0, 3.0, 4.0];
        let sides = [true, false, true, true];
        let document = parse(
            "<div style='color:#123456;visibility:hidden;border-width:1px 2px 3px 4px;border-style:solid hidden solid solid;border-color:currentColor green blue yellow'><div id='rect-inherit' style='visibility:visible;width:40px;height:20px;border:4px solid red;border:inherit'></div><div id='rect-explicit' style='visibility:visible;width:40px;height:20px;border-width:1px 2px 3px 4px;border-style:solid hidden solid solid;border-color:#123456 green blue yellow'></div><div id='rounded-inherit' style='visibility:visible;width:40px;height:20px;border:4px solid red;border:inherit;border-radius:8px'></div><div id='rounded-explicit' style='visibility:visible;width:40px;height:20px;border-width:1px 2px 3px 4px;border-style:solid hidden solid solid;border-color:#123456 green blue yellow;border-radius:8px'></div></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let rect_inherit_node = node_for("rect-inherit");
        let rect_explicit_node = node_for("rect-explicit");
        let rounded_inherit_node = node_for("rounded-inherit");
        let rounded_explicit_node = node_for("rounded-explicit");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 180.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let rect_inherit = fragment_for(rect_inherit_node);
        let rect_explicit = fragment_for(rect_explicit_node);
        let rounded_inherit = fragment_for(rounded_inherit_node);
        let rounded_explicit = fragment_for(rounded_explicit_node);
        let display = build_display_list(&layout);
        let outer_for = |fragment: &acro_layout::BoxFragment| {
            acro_geometry::RoundedRect::masked(
                fragment.rect,
                fragment.border_radii,
                fragment.border_radius_corners,
            )
        };

        for (inherited, explicit) in [
            (rect_inherit, rect_explicit),
            (rounded_inherit, rounded_explicit),
        ] {
            assert_eq!(inherited.rect.size, explicit.rect.size);
            assert_eq!(inherited.border.widths, [1.0, 2.0, 3.0, 4.0]);
            assert_eq!(inherited.border.used_widths(), widths);
            assert_eq!(inherited.border.styles, explicit.border.styles);
            assert_eq!(inherited.border.colors, colors);
            assert_eq!(inherited.border.widths, explicit.border.widths);
            let outer = outer_for(inherited);
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides: command_sides, colors: command_colors }
                    if *command_outer == outer
                        && *inner == outer.inset(widths)
                        && *command_sides == sides
                        && *command_colors == colors)));
        }
    }

    #[test]
    fn physical_border_side_shorthands_reach_asymmetric_painted_ring() {
        let colors = [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 128, 0),
            Color::rgb(0, 0, 255),
            Color::rgb(255, 255, 0),
        ];
        let widths = [1.0, 2.0, 3.0, 4.0];
        let document = parse(
            "<div style='width:40px;height:20px;border-top:thin solid red;border-right:2px solid green;border-bottom:3px solid blue;border-left:4px solid yellow'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == colors
                    && fragment.border.styles == [acro_style::BorderStyle::Solid; 4]
                    && fragment.border.used_widths() == widths
            })
            .unwrap();
        let outer = acro_geometry::RoundedRect::uniform(fragment.rect, 0.0);
        let inner = outer.inset(widths);
        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer: command_outer, inner: command_inner, solid_sides, colors: command_colors }
                if *command_outer == outer
                    && *command_inner == inner
                    && *solid_sides == [true; 4]
                    && *command_colors == colors)));
    }

    #[test]
    fn per_side_border_styles_reach_rectangular_and_rounded_paint() {
        let color = Color::rgb(18, 52, 86);
        let document = parse(
            "<div style='width:40px;height:20px;border:4px solid #123456;border-style:solid hidden none solid'></div><div style='width:40px;height:20px;border:4px solid #123456;border-style:solid hidden none solid;border-radius:8px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rectangular = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == [color; 4]
                    && fragment
                        .border_radii
                        .iter()
                        .all(|radius| radius.x == 0.0 && radius.y == 0.0)
            })
            .unwrap();
        let rounded = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == [color; 4]
                    && fragment
                        .border_radii
                        .iter()
                        .any(|radius| radius.x > 0.0 || radius.y > 0.0)
            })
            .unwrap();
        let expected_sides = [true, false, false, true];
        assert_eq!(rectangular.border.used_widths(), [4.0, 0.0, 0.0, 4.0]);
        assert_eq!(rounded.border.used_widths(), [4.0, 0.0, 0.0, 4.0]);

        let display = build_display_list(&layout);
        let rectangular_borders = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect {
                    rect,
                    color: command_color,
                } if *command_color == color => Some(*rect),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(rectangular_borders.len(), 2);
        assert_eq!(
            rectangular_borders[0],
            acro_geometry::Rect::new(
                rectangular.rect.origin.x,
                rectangular.rect.origin.y,
                rectangular.rect.size.width,
                4.0,
            )
        );
        assert_eq!(
            rectangular_borders[1],
            acro_geometry::Rect::new(
                rectangular.rect.origin.x,
                rectangular.rect.origin.y + 4.0,
                4.0,
                rectangular.rect.size.height - 4.0,
            )
        );

        let rounded_rect = acro_geometry::RoundedRect::masked(
            rounded.rect,
            rounded.border_radii,
            rounded.border_radius_corners,
        );
        let expected_inner = rounded_rect.inset([4.0, 0.0, 0.0, 4.0]);
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer, inner, solid_sides, colors: command_colors }
                if *outer == rounded_rect
                    && *inner == expected_inner
                    && *solid_sides == expected_sides
                    && *command_colors == [color; 4])));
    }

    #[test]
    fn border_style_css_wide_resets_match_explicit_none_geometry_and_paint() {
        let border_color = Color::rgb(18, 52, 86);
        let document = parse(
            "<div id='rect-initial' style='width:40px;height:20px;border:4px solid #123456;border-style:initial'></div><div id='rect-none' style='width:40px;height:20px;border:4px none #123456'></div><div id='rounded-unset' style='width:40px;height:20px;border:4px solid #123456;border-style:unset;border-radius:8px'></div><div id='rounded-none' style='width:40px;height:20px;border:4px none #123456;border-radius:8px'></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let fragment_for = |target: &str| {
            let node = node_for(target);
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let rect_initial = fragment_for("rect-initial");
        let rect_none = fragment_for("rect-none");
        let rounded_unset = fragment_for("rounded-unset");
        let rounded_none = fragment_for("rounded-none");

        assert_eq!(rect_initial.rect.size, rect_none.rect.size);
        assert_eq!(rounded_unset.rect.size, rounded_none.rect.size);
        for fragment in [rect_initial, rect_none, rounded_unset, rounded_none] {
            assert_eq!(fragment.border.styles, [acro_style::BorderStyle::None; 4]);
            assert_eq!(fragment.border.used_widths(), [0.0; 4]);
        }
        assert!(
            rounded_unset
                .border_radii
                .iter()
                .any(|radius| radius.x > 0.0 || radius.y > 0.0)
        );

        let display = build_display_list(&layout);
        assert!(!display.commands.iter().any(|command| match command {
            DisplayCommand::FillRect { color, .. } => *color == border_color,
            DisplayCommand::FillRoundedBorder { colors, .. } => colors.contains(&border_color),
            _ => false,
        }));
    }

    #[test]
    fn inherited_border_styles_reach_rounded_side_paint_without_copying_other_fields() {
        let colors = [
            Color::rgb(128, 0, 128),
            Color::rgb(255, 165, 0),
            Color::rgb(0, 0, 0),
            Color::rgb(255, 255, 255),
        ];
        let document = parse(
            "<div style='visibility:hidden;border-style:solid hidden none solid'><div id='all-inherit' style='visibility:visible;width:40px;height:20px;border-width:4px;border-color:purple orange black white;border-radius:8px;border-style:inherit'></div><div id='all-explicit' style='visibility:visible;width:40px;height:20px;border-width:4px;border-color:purple orange black white;border-radius:8px;border-style:solid hidden none solid'></div><div id='side-inherit' style='visibility:visible;width:40px;height:20px;border-width:4px;border-color:purple orange black white;border-radius:8px;border-style:solid solid solid solid;border-right-style:inherit'></div><div id='side-explicit' style='visibility:visible;width:40px;height:20px;border-width:4px;border-color:purple orange black white;border-radius:8px;border-style:solid hidden solid solid'></div></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let node_pairs = [
            (node_for("all-inherit"), node_for("all-explicit")),
            (node_for("side-inherit"), node_for("side-explicit")),
        ];
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let display = build_display_list(&layout);

        for (inherited_node, explicit_node) in node_pairs {
            let inherited = fragment_for(inherited_node);
            let explicit = fragment_for(explicit_node);
            assert_eq!(inherited.rect.size, explicit.rect.size);
            assert_eq!(inherited.border.styles, explicit.border.styles);
            assert_eq!(inherited.border.widths, [4.0; 4]);
            assert_eq!(
                inherited.border.used_widths(),
                explicit.border.used_widths()
            );
            assert_eq!(inherited.border.colors, colors);
            assert_eq!(inherited.border.colors, explicit.border.colors);

            let outer = acro_geometry::RoundedRect::masked(
                inherited.rect,
                inherited.border_radii,
                inherited.border_radius_corners,
            );
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides, colors: command_colors }
                    if *command_outer == outer
                        && *inner == outer.inset(inherited.border.used_widths())
                        && *solid_sides == inherited.border.solid_sides()
                        && *command_colors == colors)));
        }
    }

    #[test]
    fn per_side_border_colors_reach_rectangular_and_rounded_paint() {
        let colors = [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 128, 0),
            Color::rgb(0, 0, 255),
            Color::rgb(255, 255, 0),
        ];
        let document = parse(
            "<div style='width:40px;height:20px;border:4px solid;border-color:red green blue yellow'></div><div style='width:40px;height:20px;border:4px solid;border-color:red green blue yellow;border-radius:8px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let rectangular = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == colors
                    && fragment
                        .border_radii
                        .iter()
                        .all(|radius| radius.x == 0.0 && radius.y == 0.0)
            })
            .unwrap();
        let rounded = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.border.colors == colors
                    && fragment
                        .border_radii
                        .iter()
                        .any(|radius| radius.x > 0.0 || radius.y > 0.0)
            })
            .unwrap();
        let display = build_display_list(&layout);
        let rectangular_outer = acro_geometry::RoundedRect::uniform(rectangular.rect, 0.0);
        let rounded_outer = acro_geometry::RoundedRect::masked(
            rounded.rect,
            rounded.border_radii,
            rounded.border_radius_corners,
        );

        for outer in [rectangular_outer, rounded_outer] {
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides, colors: command_colors }
                    if *command_outer == outer
                        && *inner == outer.inset([4.0; 4])
                        && *solid_sides == [true; 4]
                        && *command_colors == colors)));
        }
    }

    #[test]
    fn border_color_css_wide_resets_reach_rectangular_and_rounded_paint() {
        let current = Color::rgb(18, 52, 86);
        let red = Color::rgb(255, 0, 0);
        let document = parse(
            "<div id='rect' style='width:40px;height:20px;color:#123456;border:4px solid red;border-color:initial'></div><div id='rounded' style='width:40px;height:20px;color:#123456;border:4px solid red;border-top-color:unset;border-radius:8px'></div><div id='baseline' style='width:40px;height:20px;color:#123456;border:4px solid red;border-radius:8px'></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let rect_node = node_for("rect");
        let rounded_node = node_for("rounded");
        let baseline_node = node_for("baseline");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let rect = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == rect_node)
            .unwrap();
        let rounded = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == rounded_node)
            .unwrap();
        let baseline = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == baseline_node)
            .unwrap();
        let display = build_display_list(&layout);
        let rounded_outer = acro_geometry::RoundedRect::masked(
            rounded.rect,
            rounded.border_radii,
            rounded.border_radius_corners,
        );

        assert_eq!(rect.border.colors, [current; 4]);
        assert_eq!(rounded.border.colors, [current, red, red, red]);
        assert_eq!(rect.border.used_widths(), [4.0; 4]);
        assert_eq!(rounded.border.used_widths(), [4.0; 4]);
        assert_eq!(rect.rect.size, baseline.rect.size);
        assert_eq!(rounded.rect.size, baseline.rect.size);
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(command,
                    DisplayCommand::FillRect { color, .. } if *color == current))
                .count(),
            4
        );
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer, inner, solid_sides, colors }
                if *outer == rounded_outer
                    && *inner == rounded_outer.inset([4.0; 4])
                    && *solid_sides == [true; 4]
                    && *colors == [current, red, red, red])));
    }

    #[test]
    fn inherited_border_colors_reach_rectangular_and_rounded_paint() {
        let colors = [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 128, 0),
            Color::rgb(0, 0, 255),
            Color::rgb(255, 255, 0),
        ];
        let document = parse(
            "<div style='color:#123456;border-color:red green blue yellow'><div id='rect-inherit' style='width:40px;height:20px;border:4px solid;border-color:inherit'></div><div id='rect-explicit' style='width:40px;height:20px;border:4px solid;border-color:red green blue yellow'></div><div id='rounded-inherit' style='width:40px;height:20px;border:4px solid;border-color:inherit;border-radius:8px'></div><div id='rounded-explicit' style='width:40px;height:20px;border:4px solid;border-color:red green blue yellow;border-radius:8px'></div></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let rect_inherit_node = node_for("rect-inherit");
        let rect_explicit_node = node_for("rect-explicit");
        let rounded_inherit_node = node_for("rounded-inherit");
        let rounded_explicit_node = node_for("rounded-explicit");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 180.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let rect_inherit = fragment_for(rect_inherit_node);
        let rect_explicit = fragment_for(rect_explicit_node);
        let rounded_inherit = fragment_for(rounded_inherit_node);
        let rounded_explicit = fragment_for(rounded_explicit_node);
        let display = build_display_list(&layout);
        let outer_for = |fragment: &acro_layout::BoxFragment| {
            acro_geometry::RoundedRect::masked(
                fragment.rect,
                fragment.border_radii,
                fragment.border_radius_corners,
            )
        };

        assert_eq!(rect_inherit.border.colors, colors);
        assert_eq!(rounded_inherit.border.colors, colors);
        assert_eq!(rect_inherit.rect.size, rect_explicit.rect.size);
        assert_eq!(rounded_inherit.rect.size, rounded_explicit.rect.size);
        for fragment in [
            rect_inherit,
            rect_explicit,
            rounded_inherit,
            rounded_explicit,
        ] {
            let outer = outer_for(fragment);
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides, colors: command_colors }
                    if *command_outer == outer
                        && *inner == outer.inset([4.0; 4])
                        && *solid_sides == [true; 4]
                        && *command_colors == colors)));
        }
    }

    #[test]
    fn visible_rounded_boxes_share_normalized_paint_and_hit_geometry() {
        let background = Color::rgb(12, 34, 56);
        let border = Color::rgb(78, 90, 123);
        let document = parse(
            "<div id='rounded' style='width:40px;height:24px;padding:2px;background-color:#0c2238;border-style:solid;border-width:1px 2px 3px 4px;border-color:#4e5a7b;border-radius:12px 6px 4px 2px'></div><div style='width:40px;height:24px;overflow:hidden;background-color:#cba987;border-radius:12px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| {
                fragment.background == background
                    && fragment.border_radii == circular_radii([12.0, 6.0, 4.0, 2.0])
            })
            .unwrap();
        let rounded = acro_geometry::RoundedRect::masked(
            fragment.rect,
            fragment.border_radii,
            fragment.border_radius_corners,
        );
        let expected_inner = rounded.inset([1.0, 2.0, 3.0, 4.0]);
        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedRect { rounded_rect, color }
                if *rounded_rect == rounded && *color == background)));
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer, inner, solid_sides, colors }
                if *outer == rounded && *inner == expected_inner && *solid_sides == [true; 4] && *colors == [border; 4])));
        assert!(display.hit_test_items.iter().any(|item| matches!(item,
            HitTestItem::Box { node, border_radii, .. }
                if *node == fragment.node
                    && *border_radii == circular_radii([12.0, 6.0, 4.0, 2.0]))));
        assert_eq!(
            display
                .commands
                .iter()
                .filter(|command| matches!(
                    command,
                    DisplayCommand::FillRoundedRect { .. }
                        | DisplayCommand::FillRoundedBorder { .. }
                ))
                .count(),
            3
        );
    }

    #[test]
    fn background_clip_insets_solid_fills_and_keeps_border_and_hit_geometry() {
        let border_box = Color::rgba(0x12, 0x34, 0x56, 0x80);
        let padding_box = Color::rgb(0x34, 0x56, 0x78);
        let content_box = Color::rgb(0x56, 0x78, 0x9a);
        let document = parse(
            "<div style='width:40px;height:24px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;border-radius:14px 10px 8px 6px;background-color:#12345680'></div><div style='width:40px;height:24px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;border-radius:14px 10px 8px 6px;background-color:#345678;background-clip:padding-box'></div><div style='width:40px;height:24px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;border-radius:14px 10px 8px 6px;background-color:#56789a;background-clip:content-box'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        for (color, insets) in [
            (border_box, [0.0, 0.0, 0.0, 0.0]),
            (padding_box, [1.0, 2.0, 3.0, 4.0]),
            (content_box, [6.0, 8.0, 10.0, 12.0]),
        ] {
            let fragment = layout
                .boxes
                .iter()
                .find(|fragment| fragment.background == color)
                .unwrap();
            let outer = acro_geometry::RoundedRect::masked(
                fragment.rect,
                fragment.border_radii,
                fragment.border_radius_corners,
            );
            let expected_background = outer.inset(insets);
            let border_insets = fragment.border.used_widths();

            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedRect { rounded_rect, color: command_color }
                    if *rounded_rect == expected_background && *command_color == color)));
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, .. }
                    if *command_outer == outer && *inner == outer.inset(border_insets))));
            assert!(display.hit_test_items.iter().any(|item| matches!(item,
                HitTestItem::Box { node, rect, border_radii, .. }
                    if *node == fragment.node && *rect == fragment.rect
                        && *border_radii == fragment.border_radii)));
        }
    }

    #[test]
    fn background_clip_initial_and_unset_reach_border_box_paint() {
        let initial_color = Color::rgb(0x12, 0x34, 0x56);
        let unset_color = Color::rgb(0x34, 0x56, 0x78);
        let document = parse(
            "<div style='width:40px;height:24px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;background-color:#123456;background-clip:content-box;background-clip:initial'></div><div style='width:40px;height:24px;padding:5px 6px 7px 8px;border-style:solid;border-width:1px 2px 3px 4px;background-color:#345678;background-clip:content-box;background-clip:unset'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        for color in [initial_color, unset_color] {
            let fragment = layout
                .boxes
                .iter()
                .find(|fragment| fragment.background == color)
                .unwrap();

            assert_eq!(
                fragment.background_clip,
                acro_style::BackgroundClip::BorderBox
            );
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRect { rect, color: command_color }
                    if *rect == fragment.rect && *command_color == color)));
        }
    }

    #[test]
    fn solid_background_shorthand_reaches_border_box_paint() {
        let color = Color::rgb(0x12, 0x34, 0x56);
        let document = parse(
            "<div style='width:40px;height:24px;padding:5px;background-clip:content-box;background:#123456'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.background == color)
            .unwrap();

        assert_eq!(
            fragment.background_clip,
            acro_style::BackgroundClip::BorderBox
        );
        assert!(layout.background_clip_paddings.is_empty());
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { rect, color: command_color }
                if *rect == fragment.rect && *command_color == color)));
    }

    #[test]
    fn current_color_background_shorthand_reaches_border_box_paint() {
        let color = Color::rgb(0x12, 0x34, 0x56);
        let document = parse(
            "<div style='width:40px;height:24px;padding:5px;color:#123456;background-clip:content-box;background:currentColor'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.background == color)
            .unwrap();

        assert_eq!(
            fragment.background_clip,
            acro_style::BackgroundClip::BorderBox
        );
        assert!(layout.background_clip_paddings.is_empty());
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { rect, color: command_color }
                if *rect == fragment.rect && *command_color == color)));
    }

    #[test]
    fn inherited_background_color_reaches_the_child_box_fill() {
        let color = Color::rgb(0x12, 0x34, 0x56);
        let document = parse(
            "<div id='parent' style='width:60px;height:30px;background-color:#123456'><div id='child' style='width:20px;height:10px;background-color:inherit'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let child = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "child"))
            })
            .unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == child)
            .unwrap();
        let display = build_display_list(&layout);

        assert_eq!(fragment.background, color);
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { rect, color: command_color }
                if *rect == fragment.rect && *command_color == color)));
    }

    #[test]
    fn inherited_background_shorthand_reaches_child_content_box_fill() {
        let color = Color::rgb(0x12, 0x34, 0x56);
        let document = parse(
            "<div id='parent' style='width:60px;height:30px;padding:5px;background:#123456;background-clip:content-box'><div id='child' style='width:20px;height:10px;padding:4px;background:inherit'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let child = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "child"))
            })
            .unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == child)
            .unwrap();
        let display = build_display_list(&layout);
        let padding = fragment
            .background_clip_padding
            .and_then(|index| {
                layout
                    .background_clip_paddings
                    .get(index.get() as usize - 1)
            })
            .copied()
            .unwrap();
        let expected_background = acro_geometry::RoundedRect::uniform(fragment.rect, 0.0)
            .inset(padding)
            .rect;

        assert_eq!(fragment.background, color);
        assert_eq!(
            fragment.background_clip,
            acro_style::BackgroundClip::ContentBox
        );
        assert_eq!(padding, [4.0; 4]);
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { rect, color: command_color }
                if *rect == expected_background && *command_color == color)));
    }

    #[test]
    fn background_clip_inherit_reaches_child_content_box_fill_without_inheriting_color() {
        let parent_color = Color::rgb(0x12, 0x34, 0x56);
        let child_color = Color::rgb(0x34, 0x56, 0x78);
        let document = parse(
            "<div id='parent' style='width:60px;height:30px;padding:5px;background:#123456;background-clip:content-box'><div id='child' style='width:20px;height:10px;padding:4px;background-color:#345678;background-clip:inherit'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let child = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "child"))
            })
            .unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == child)
            .unwrap();
        let display = build_display_list(&layout);
        let padding = fragment
            .background_clip_padding
            .and_then(|index| {
                layout
                    .background_clip_paddings
                    .get(index.get() as usize - 1)
            })
            .copied()
            .unwrap();
        let expected_background = acro_geometry::RoundedRect::uniform(fragment.rect, 0.0)
            .inset(padding)
            .rect;

        assert_eq!(fragment.background, child_color);
        assert_ne!(fragment.background, parent_color);
        assert_eq!(
            fragment.background_clip,
            acro_style::BackgroundClip::ContentBox
        );
        assert_eq!(padding, [4.0; 4]);
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { rect, color }
                if *rect == expected_background && *color == child_color)));
    }

    #[test]
    fn background_color_unset_skips_child_fill_but_keeps_border_and_hit_geometry() {
        let parent_color = Color::rgb(0x12, 0x34, 0x56);
        let border_color = Color::rgb(0xff, 0, 0);
        let document = parse(
            "<div id='parent' style='width:60px;height:30px;background:#123456'><div id='child' style='width:20px;height:10px;padding:4px;border:1px solid red;border-radius:4px;background-clip:content-box;background-color:unset'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let child = document
            .node_ids()
            .find(|&node| {
                matches!(document.node(node).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "child"))
            })
            .unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == child)
            .unwrap();
        let display = build_display_list(&layout);
        let content_rect = acro_geometry::RoundedRect::uniform(fragment.rect, 0.0)
            .inset([5.0; 4])
            .rect;

        assert_eq!(fragment.background, Color::TRANSPARENT);
        assert_eq!(
            fragment.background_clip,
            acro_style::BackgroundClip::ContentBox
        );
        assert_eq!(fragment.background_clip_padding, None);
        assert!(!display.commands.iter().any(|command| match command {
            DisplayCommand::FillRect { rect, .. } => {
                *rect == content_rect || *rect == fragment.rect
            }
            DisplayCommand::FillRoundedRect { rounded_rect, .. } => {
                rounded_rect.rect == content_rect || rounded_rect.rect == fragment.rect
            }
            _ => false,
        }));
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedBorder { outer, colors, .. }
                if outer.rect == fragment.rect && *colors == [border_color; 4])));
        assert!(display.hit_test_items.iter().any(|item| matches!(item,
            HitTestItem::Box { node, rect, .. }
                if *node == child && *rect == fragment.rect)));
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { rect, color }
                if *rect != fragment.rect && *color == parent_color)));
    }

    #[test]
    fn current_color_on_link_color_reaches_text_paint_as_inherited_color() {
        let color = Color::rgb(0x12, 0x34, 0x56);
        let document =
            parse("<div style='color:#123456'><a href='/target' style='color:currentColor'>link</a></div>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::DrawText { color: command_color, .. } if *command_color == color)));
    }

    #[test]
    fn explicit_color_inherit_on_link_reaches_text_paint_as_parent_color() {
        let color = Color::rgb(0x12, 0x34, 0x56);
        let document = parse(
            "<div style='color:#123456'><a href='/target' style='color:inherit'>link</a></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::DrawText { color: command_color, .. } if *command_color == color)));
    }

    #[test]
    fn root_background_clip_keeps_canvas_background_propagation() {
        let canvas = Color::rgb(18, 52, 86);
        let document = parse(
            "<html style='background-color:#123456;background-clip:content-box;padding:20px'><body><p>canvas</p></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert_eq!(layout.canvas_background.color, canvas);
        assert!(layout.background_clip_paddings.is_empty());
        assert!(
            matches!(display.commands.first(), Some(DisplayCommand::ClearCanvas { color }) if *color == canvas)
        );
        assert!(!display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { color, .. } | DisplayCommand::FillRoundedRect { color, .. }
                if *color == canvas)));

        let body_document = parse(
            "<html><body style='background-color:#123456;background-clip:content-box;padding:20px'><p>canvas</p></body></html>",
        )
        .unwrap();
        let body_styles = compute_styles(&body_document);
        let body_layout = layout_document(
            &body_document,
            &body_styles,
            Size::new(100.0, 80.0),
            &FixedMeasurer,
        )
        .unwrap();
        let body_display = build_display_list(&body_layout);

        assert_eq!(body_layout.canvas_background.color, canvas);
        assert!(body_layout.background_clip_paddings.is_empty());
        assert!(
            matches!(body_display.commands.first(), Some(DisplayCommand::ClearCanvas { color }) if *color == canvas)
        );
        assert!(
            !body_display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRect { color, .. } | DisplayCommand::FillRoundedRect { color, .. }
                if *color == canvas))
        );
    }

    #[test]
    fn elliptical_percentage_radii_reach_paint_and_hit_geometry() {
        let background = Color::rgb(12, 34, 56);
        let document = parse(
            "<div style='width:100px;height:40px;background-color:#0c2238;border-radius:50% / 25%'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .boxes
            .iter()
            .find(|fragment| fragment.background == background)
            .unwrap();
        let expected_radii = [acro_geometry::CornerRadius::new(50.0, 10.0); 4];
        let expected_shape = acro_geometry::RoundedRect::masked(
            fragment.rect,
            expected_radii,
            fragment.border_radius_corners,
        );
        let display = build_display_list(&layout);

        assert_eq!(fragment.border_radii, expected_radii);
        assert!(display.commands.iter().any(|command| matches!(command,
            DisplayCommand::FillRoundedRect { rounded_rect, color }
                if *rounded_rect == expected_shape && *color == background)));
        assert!(display.hit_test_items.iter().any(|item| matches!(item,
            HitTestItem::Box { node, border_radii, .. }
                if *node == fragment.node && *border_radii == expected_radii)));
    }

    #[test]
    fn border_radius_css_wide_resets_match_explicit_zero_paint_and_hit_geometry() {
        let background = Color::rgb(18, 52, 86);
        let border = Color::rgb(254, 220, 186);
        let document = parse(
            "<div id='initial' style='width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:12px 8px 6px 4px / 3px 5px 7px 9px;border-radius:initial'></div><div id='zero' style='width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:0'></div><div id='corner-unset' style='width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:12px 8px 6px 4px / 3px 5px 7px 9px;border-top-left-radius:unset'></div><div id='corner-zero' style='width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:12px 8px 6px 4px / 3px 5px 7px 9px;border-top-left-radius:0'></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let initial_node = node_for("initial");
        let zero_node = node_for("zero");
        let corner_unset_node = node_for("corner-unset");
        let corner_zero_node = node_for("corner-zero");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 160.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let initial = fragment_for(initial_node);
        let zero = fragment_for(zero_node);
        let corner_unset = fragment_for(corner_unset_node);
        let corner_zero = fragment_for(corner_zero_node);
        let display = build_display_list(&layout);
        let expected_explicit_radii = [
            acro_geometry::CornerRadius::new(12.0, 3.0),
            acro_geometry::CornerRadius::new(8.0, 5.0),
            acro_geometry::CornerRadius::new(6.0, 7.0),
            acro_geometry::CornerRadius::new(4.0, 9.0),
        ];

        assert_eq!(
            initial.border_radii,
            [acro_geometry::CornerRadius::default(); 4]
        );
        assert_eq!(initial.rect.size, zero.rect.size);
        assert_eq!(initial.border.widths, zero.border.widths);
        assert_eq!(initial.border.colors, zero.border.colors);
        assert_eq!(initial.border_radii, zero.border_radii);
        assert_eq!(
            corner_unset.border_radii,
            [
                acro_geometry::CornerRadius::default(),
                expected_explicit_radii[1],
                expected_explicit_radii[2],
                expected_explicit_radii[3]
            ]
        );
        assert_eq!(corner_unset.rect.size, corner_zero.rect.size);
        assert_eq!(corner_unset.border.widths, corner_zero.border.widths);
        assert_eq!(corner_unset.border_radii, corner_zero.border_radii);

        for fragment in [initial, zero, corner_unset, corner_zero] {
            let outer = acro_geometry::RoundedRect::masked(
                fragment.rect,
                fragment.border_radii,
                fragment.border_radius_corners,
            );
            assert!(display.hit_test_items.iter().any(|item| matches!(item,
                HitTestItem::Box { node, border_radii, border_radius_corners, .. }
                    if *node == fragment.node
                        && *border_radii == fragment.border_radii
                        && *border_radius_corners == fragment.border_radius_corners)));
            if fragment
                .border_radii
                .iter()
                .any(|radius| radius.x > 0.0 || radius.y > 0.0)
            {
                assert!(display.commands.iter().any(|command| matches!(command,
                    DisplayCommand::FillRoundedRect { rounded_rect, color: command_color }
                        if *rounded_rect == outer && *command_color == background)));
                assert!(display.commands.iter().any(|command| matches!(command,
                    DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides, colors }
                        if *command_outer == outer
                            && *inner == outer.inset([4.0; 4])
                            && *solid_sides == [true; 4]
                            && *colors == [border; 4])));
            } else {
                assert!(display.commands.iter().any(|command| matches!(command,
                    DisplayCommand::FillRect { rect, color: command_color }
                        if *rect == fragment.rect && *command_color == background)));
                let width = fragment.rect.size.width;
                let height = fragment.rect.size.height;
                let origin = fragment.rect.origin;
                let border_rects = [
                    acro_geometry::Rect::new(origin.x, origin.y, width, 4.0),
                    acro_geometry::Rect::new(origin.x, origin.y + height - 4.0, width, 4.0),
                    acro_geometry::Rect::new(origin.x, origin.y + 4.0, 4.0, height - 8.0),
                    acro_geometry::Rect::new(
                        origin.x + width - 4.0,
                        origin.y + 4.0,
                        4.0,
                        height - 8.0,
                    ),
                ];
                for expected in border_rects {
                    assert!(display.commands.iter().any(|command| matches!(command,
                        DisplayCommand::FillRect { rect, color: command_color }
                            if *rect == expected && *command_color == border)));
                }
            }
        }
    }

    #[test]
    fn inherited_border_radii_reach_percent_based_paint_and_hit_geometry() {
        let background = Color::rgb(18, 52, 86);
        let border = Color::rgb(254, 220, 186);
        let document = parse(
            "<div style='visibility:hidden;border-radius:50% 8px 20% 4px / 25% 6px 35% 10px'><div id='all-inherit' style='visibility:visible;width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:inherit'></div><div id='all-explicit' style='visibility:visible;width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:50% 8px 20% 4px / 25% 6px 35% 10px'></div><div id='corner-inherit' style='visibility:visible;width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:1px 2px 3px 4px;border-top-left-radius:inherit'></div><div id='corner-explicit' style='visibility:visible;width:40px;height:20px;background-color:#123456;border:4px solid #fedcba;border-radius:1px 2px 3px 4px;border-top-left-radius:50% 25%'></div></div>",
        )
        .unwrap();
        let node_for = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    matches!(document.node(node).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let all_inherit_node = node_for("all-inherit");
        let all_explicit_node = node_for("all-explicit");
        let corner_inherit_node = node_for("corner-inherit");
        let corner_explicit_node = node_for("corner-explicit");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 180.0), &FixedMeasurer).unwrap();
        let fragment_for = |node| {
            layout
                .boxes
                .iter()
                .find(|fragment| fragment.node == node)
                .unwrap()
        };
        let all_inherit = fragment_for(all_inherit_node);
        let all_explicit = fragment_for(all_explicit_node);
        let corner_inherit = fragment_for(corner_inherit_node);
        let corner_explicit = fragment_for(corner_explicit_node);
        let display = build_display_list(&layout);

        for (inherited, explicit) in [
            (all_inherit, all_explicit),
            (corner_inherit, corner_explicit),
        ] {
            assert_eq!(inherited.rect.size, explicit.rect.size);
            assert_eq!(inherited.border_radii, explicit.border_radii);
            assert_eq!(inherited.border.widths, [4.0; 4]);
            assert_eq!(inherited.border.used_widths(), [4.0; 4]);
            let outer = acro_geometry::RoundedRect::masked(
                inherited.rect,
                inherited.border_radii,
                inherited.border_radius_corners,
            );
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedRect { rounded_rect, color }
                    if *rounded_rect == outer && *color == background)));
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedBorder { outer: command_outer, inner, solid_sides, colors }
                    if *command_outer == outer
                        && *inner == outer.inset([4.0; 4])
                        && *solid_sides == [true; 4]
                        && *colors == [border; 4])));
            assert!(display.hit_test_items.iter().any(|item| matches!(item,
                HitTestItem::Box { node, border_radii, border_radius_corners, .. }
                    if *node == inherited.node
                        && *border_radii == inherited.border_radii
                        && *border_radius_corners == inherited.border_radius_corners)));
        }
    }

    #[test]
    fn wrapped_inline_radius_masks_match_paint_and_hit_shapes() {
        let document = parse(
            "<div style='width:40px'><span style='background-color:red;border-radius:6px'>alpha beta gamma</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let fragments: Vec<_> = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.border_radii == circular_radii([6.0; 4]))
            .collect();
        assert_eq!(fragments.len(), 3);

        let expected_masks = [
            acro_geometry::CornerMask::new(true, false, false, true),
            acro_geometry::CornerMask::NONE,
            acro_geometry::CornerMask::new(false, true, true, false),
        ];
        let display = build_display_list(&layout);
        for (fragment, expected_mask) in fragments.into_iter().zip(expected_masks) {
            assert_eq!(fragment.border_radius_corners, expected_mask);
            let expected_shape = acro_geometry::RoundedRect::masked(
                fragment.rect,
                fragment.border_radii,
                expected_mask,
            );
            assert!(display.commands.iter().any(|command| matches!(command,
                DisplayCommand::FillRoundedRect { rounded_rect, .. }
                    if *rounded_rect == expected_shape)));
            assert!(display.hit_test_items.iter().any(|item| matches!(item,
                HitTestItem::Box { rect, border_radii, border_radius_corners, .. }
                    if acro_geometry::RoundedRect::masked(
                        *rect,
                        *border_radii,
                        *border_radius_corners,
                    ) == expected_shape)));
        }
    }

    #[test]
    fn parent_border_paints_before_descendant_background() {
        let document = parse(
            "<div style='width:40px;height:20px;border-style:solid;border-width:4px;border-color:#123456'><div style='position:relative;left:-4px;top:-4px;width:8px;height:8px;background-color:#fedcba'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let parent_border = Color::rgb(18, 52, 86);
        let child_background = Color::rgb(254, 220, 186);
        let last_parent_border = display
            .commands
            .iter()
            .rposition(|command| matches!(command, DisplayCommand::FillRect { color, .. } if *color == parent_border))
            .unwrap();
        let child_background = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::FillRect { color, .. } if *color == child_background))
            .unwrap();

        assert!(last_parent_border < child_background);
    }

    #[test]
    fn inline_box_fragments_paint_each_wrapped_line_and_its_open_edges() {
        let document = parse(
            "<span style='margin-left:3px;padding:2px 4px;border-style:solid;border-width:1px 2px 1px 1px;border-color:#123456;background-color:#fedcba'>ab cd</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(40.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let background = Color::rgb(254, 220, 186);
        let border = Color::rgb(18, 52, 86);
        let backgrounds = display
            .commands
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, color } if *color == background => Some(*rect),
                _ => None,
            })
            .collect::<Vec<_>>();
        let inline_backgrounds = layout
            .boxes
            .iter()
            .filter(|fragment| fragment.background == background)
            .map(|fragment| fragment.rect)
            .collect::<Vec<_>>();
        let background_positions = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| {
                matches!(command, DisplayCommand::FillRect { color, .. } if *color == background)
                    .then_some(index)
            })
            .collect::<Vec<_>>();
        let border_positions = display
            .commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| {
                matches!(command, DisplayCommand::FillRect { color, .. } if *color == border)
                    .then_some(index)
            })
            .collect::<Vec<_>>();

        assert_eq!(backgrounds.len(), 2);
        assert_eq!(backgrounds, inline_backgrounds);
        assert_eq!(border_positions.len(), 6);
        assert!(background_positions[0] < border_positions[0]);
        assert!(border_positions[2] < background_positions[1]);
        assert!(background_positions[1] < border_positions[3]);
    }

    #[test]
    fn decoded_image_fragments_carry_resource_ids_into_the_display_list() {
        let mut builder = ImageResourcesBuilder::default();
        let resource = builder
            .push_encoded(
                "memory:intrinsic.jpg",
                include_bytes!("../../../tests/fixtures/intrinsic.jpg"),
            )
            .unwrap();
        let images = builder.finish();
        let document = parse("<img src='memory:intrinsic.jpg' alt='photo'>").unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document_with_images(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &FixedMeasurer,
            &images,
        )
        .unwrap();
        let display = build_display_list_with_images(&layout, &images);

        assert!(display.commands.iter().any(|command| matches!(
            command,
            DisplayCommand::DrawImage {
                resource: found,
                rect,
                uv_rect,
            }
                if *found == resource && *rect == layout.images[0].rect
                    && *uv_rect == Rect::new(0.0, 0.0, 1.0, 1.0)
        )));
        assert!(display.commands.iter().all(|command| !matches!(
            command,
            DisplayCommand::FillRect { rect, color }
                if *rect == layout.images[0].rect && *color == Color::rgb(224, 224, 224)
        )));
        assert_eq!(display.image_resources.get(resource).unwrap().width(), 32);
    }
}
