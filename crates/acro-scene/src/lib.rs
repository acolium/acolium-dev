#![forbid(unsafe_code)]
//! Retained-scene boundary between document paint and GPU backends.

use acro_foundation::{Cursor, NodeId};
use acro_geometry::{AxisClip, CornerMask, CornerRadius, Point, Rect, RoundedRect};
use acro_image::{DecodedImage, ImageResourceId, ImageResourceStats, ImageResources};
use acro_layout::{
    ClipContext, CopyTextNode, MAX_CLIP_CONTEXT_DEPTH, TextInputHitFragment,
    TextareaScrollHitRegion,
};
use acro_paint::{
    DisplayCommand, DisplayList, HitTestItem, ImageHitRegion, LinkHitRegion, NO_CLIP_CONTEXT_ID,
    PaintOpacityGroup, PaintOpacityOutlineCommand, TextHitRegion, ViewportOverlayError,
    viewport_fixed_start, viewport_overlay_start,
};
use acro_style::Color;
use acro_text::{ShapedText, ShapedTextId, TextResourceId, TextResources};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SceneGeneration(u64);

impl SceneGeneration {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneHit {
    Box(NodeId),
    Text(NodeId),
    Image(NodeId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayRect {
    pub rect: Rect,
    pub clip_context_id: u32,
    pub viewport_fixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarOverlayRect {
    pub rect: Rect,
    pub color: Color,
    pub clip_context_id: u32,
    pub scroll_port_index: Option<u32>,
}

/// Generation-scoped block scroll metadata carried from layout through paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneBlockScrollPort {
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
    pub scroll_offset_y: f32,
    pub scroll_offset_x: f32,
}

impl OverlayRect {
    #[must_use]
    pub const fn unclipped(rect: Rect) -> Self {
        Self {
            rect,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            viewport_fixed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneResourceStats {
    pub command_count: usize,
    pub command_capacity: usize,
    pub link_hit_region_count: usize,
    pub link_hit_region_capacity: usize,
    pub image_hit_region_count: usize,
    pub image_hit_region_capacity: usize,
    pub text_hit_region_count: usize,
    pub text_hit_region_capacity: usize,
    pub textarea_scroll_hit_region_count: usize,
    pub textarea_scroll_hit_region_capacity: usize,
    pub block_scroll_port_count: usize,
    pub block_scroll_port_capacity: usize,
    pub opacity_group_count: usize,
    pub opacity_group_capacity: usize,
    pub opacity_outline_command_count: usize,
    pub opacity_outline_command_capacity: usize,
    pub block_scroll_offset_support_capacity_bytes: usize,
    pub clip_context_child_capacity_bytes: usize,
    pub hit_test_item_count: usize,
    pub hit_test_item_capacity: usize,
    pub clip_context_count: usize,
    pub clip_context_capacity: usize,
    pub copy_text_node_count: usize,
    pub copy_text_node_capacity: usize,
    pub selection_rect_count: usize,
    pub selection_rect_capacity: usize,
    pub selection_coordinate_capacity_bytes: usize,
    pub scrollbar_overlay_count: usize,
    pub scrollbar_overlay_capacity: usize,
    pub viewport_feedback_rect_count: usize,
    pub viewport_feedback_rect_capacity: usize,
    pub text_resource_count: usize,
    pub text_source_bytes: usize,
    pub text_source_capacity_bytes: usize,
    pub shaped_text_count: usize,
    pub shaped_glyph_count: usize,
    pub image_resource_count: usize,
    pub image_decoded_bytes: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    generation: SceneGeneration,
    commands: Vec<DisplayCommand>,
    clip_contexts: Vec<ClipContext>,
    text_sources: TextResources,
    image_resources: ImageResources,
    link_hit_regions: Vec<LinkHitRegion>,
    image_hit_regions: Vec<ImageHitRegion>,
    text_hit_regions: Vec<TextHitRegion>,
    text_input_hit_region: Option<TextInputHitFragment>,
    textarea_scroll_hit_regions: Vec<TextareaScrollHitRegion>,
    block_scroll_ports: Vec<SceneBlockScrollPort>,
    opacity_groups: Vec<PaintOpacityGroup>,
    opacity_outline_commands: Vec<PaintOpacityOutlineCommand>,
    block_scroll_offset_supported: Vec<bool>,
    clip_context_has_child: Vec<bool>,
    block_scroll_offset_revision: u64,
    hit_test_items: Vec<HitTestItem>,
    viewport_fixed_hit_test_start: Option<usize>,
    viewport_fixed_text_region_start: Option<usize>,
    canvas_cursor: Option<Cursor>,
    copy_text_nodes: Vec<CopyTextNode>,
    selection_rects: Vec<acro_geometry::Rect>,
    selection_clip_context_ids: Vec<u32>,
    selection_viewport_fixed: Vec<bool>,
    scrollbar_overlays: [Option<ScrollbarOverlayRect>; MAX_SCROLLBAR_OVERLAYS],
    scrollbar_overlay_count: usize,
    selection_overlay_revision: u64,
    viewport_overlay_revision: u64,
    viewport_feedback_rects: Vec<(Rect, Color)>,
    viewport_feedback_revision: u64,
}

pub const MAX_VIEWPORT_FEEDBACK_RECTS: usize = 16;
pub const MAX_SCROLLBAR_OVERLAYS: usize = 4;

impl Scene {
    #[must_use]
    pub const fn generation(&self) -> SceneGeneration {
        self.generation
    }

    #[must_use]
    pub fn commands(&self) -> &[DisplayCommand] {
        &self.commands
    }

    #[must_use]
    pub const fn viewport_overlay_revision(&self) -> u64 {
        self.viewport_overlay_revision
    }

    /// Updates one viewport-text command without replacing page content or its scene generation.
    /// The index counts commands after `BeginViewportOverlay`.
    pub fn update_viewport_overlay_text(
        &mut self,
        overlay_index: usize,
        text: std::sync::Arc<str>,
        origin: Point,
    ) -> Result<bool, ViewportOverlayError> {
        let Some(overlay_start) = viewport_overlay_start(&self.commands)? else {
            return Err(ViewportOverlayError::TextOutsideSection);
        };
        let command_index = overlay_start
            .checked_add(1)
            .and_then(|index| index.checked_add(overlay_index))
            .ok_or(ViewportOverlayError::UnsupportedCommand)?;
        let Some(DisplayCommand::DrawViewportText {
            clip_rect,
            baseline_y,
            font_size,
            ..
        }) = self.commands.get(command_index)
        else {
            return Err(ViewportOverlayError::UnsupportedCommand);
        };
        self.update_viewport_overlay_text_layout(
            overlay_index,
            text,
            origin,
            *clip_rect,
            *baseline_y,
            *font_size,
        )
    }

    /// Updates bounded viewport text, layout, and font size without rebuilding page content.
    /// The index counts commands after `BeginViewportOverlay`.
    pub fn update_viewport_overlay_text_layout(
        &mut self,
        overlay_index: usize,
        text: std::sync::Arc<str>,
        origin: Point,
        clip_rect: Option<Rect>,
        baseline_y: f32,
        font_size: f32,
    ) -> Result<bool, ViewportOverlayError> {
        let Some(overlay_start) = viewport_overlay_start(&self.commands)? else {
            return Err(ViewportOverlayError::TextOutsideSection);
        };
        let command_index = overlay_start
            .checked_add(1)
            .and_then(|index| index.checked_add(overlay_index))
            .ok_or(ViewportOverlayError::UnsupportedCommand)?;
        let Some(DisplayCommand::DrawViewportText {
            text: current_text,
            origin: current_origin,
            clip_rect: current_clip_rect,
            baseline_y: current_baseline_y,
            font_size: current_font_size,
            ..
        }) = self.commands.get(command_index)
        else {
            return Err(ViewportOverlayError::UnsupportedCommand);
        };
        if !origin.x.is_finite()
            || !origin.y.is_finite()
            || !baseline_y.is_finite()
            || clip_rect.is_some_and(|rect| {
                !rect.origin.x.is_finite()
                    || !rect.origin.y.is_finite()
                    || !rect.size.width.is_finite()
                    || !rect.size.height.is_finite()
                    || rect.size.width < 0.0
                    || rect.size.height < 0.0
                    || !(rect.origin.x + rect.size.width).is_finite()
                    || !(rect.origin.y + rect.size.height).is_finite()
            })
        {
            return Err(ViewportOverlayError::InvalidGeometry);
        }
        if !font_size.is_finite() || font_size <= 0.0 {
            return Err(ViewportOverlayError::InvalidTextStyle);
        }
        let current_len = current_text.len();
        if current_text == &text
            && *current_origin == origin
            && *current_clip_rect == clip_rect
            && *current_baseline_y == baseline_y
            && *current_font_size == font_size
        {
            return Ok(false);
        }
        let text_bytes = self.commands[overlay_start + 1..]
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::DrawViewportText { text, .. } => Some(text.len()),
                _ => None,
            })
            .fold(0usize, usize::saturating_add)
            .saturating_sub(current_len)
            .saturating_add(text.len());
        if text_bytes > acro_paint::MAX_VIEWPORT_OVERLAY_TEXT_BYTES {
            return Err(ViewportOverlayError::TextTooLong);
        }
        let Some(DisplayCommand::DrawViewportText {
            text: current_text,
            origin: current_origin,
            clip_rect: current_clip_rect,
            baseline_y: current_baseline_y,
            font_size: current_font_size,
            ..
        }) = self.commands.get_mut(command_index)
        else {
            return Err(ViewportOverlayError::UnsupportedCommand);
        };
        *current_text = text;
        *current_origin = origin;
        *current_clip_rect = clip_rect;
        *current_baseline_y = baseline_y;
        *current_font_size = font_size;
        self.viewport_overlay_revision = self.viewport_overlay_revision.wrapping_add(1);
        Ok(true)
    }

    /// Updates one viewport fill rectangle without replacing page content.
    /// The index counts commands after `BeginViewportOverlay`.
    pub fn update_viewport_overlay_fill_rect(
        &mut self,
        overlay_index: usize,
        rect: Rect,
    ) -> Result<bool, ViewportOverlayError> {
        let Some(overlay_start) = viewport_overlay_start(&self.commands)? else {
            return Err(ViewportOverlayError::TextOutsideSection);
        };
        let command_index = overlay_start
            .checked_add(1)
            .and_then(|index| index.checked_add(overlay_index))
            .ok_or(ViewportOverlayError::UnsupportedCommand)?;
        let Some(DisplayCommand::FillRect {
            rect: current_rect, ..
        }) = self.commands.get_mut(command_index)
        else {
            return Err(ViewportOverlayError::UnsupportedCommand);
        };
        if !rect.origin.x.is_finite()
            || !rect.origin.y.is_finite()
            || !rect.size.width.is_finite()
            || !rect.size.height.is_finite()
            || rect.size.width <= 0.0
            || rect.size.height <= 0.0
            || !(rect.origin.x + rect.size.width).is_finite()
            || !(rect.origin.y + rect.size.height).is_finite()
        {
            return Err(ViewportOverlayError::InvalidGeometry);
        }
        if *current_rect == rect {
            return Ok(false);
        }
        *current_rect = rect;
        self.viewport_overlay_revision = self.viewport_overlay_revision.wrapping_add(1);
        Ok(true)
    }

    #[must_use]
    pub fn clip_contexts(&self) -> &[ClipContext] {
        &self.clip_contexts
    }

    #[must_use]
    pub fn text_source(&self, id: TextResourceId) -> Option<&str> {
        self.text_sources.source(id)
    }

    #[must_use]
    pub fn rendered_text_source(&self, id: TextResourceId) -> Option<&str> {
        self.text_sources.rendered_source(id)
    }

    #[must_use]
    pub fn source_range_for_rendered(
        &self,
        id: TextResourceId,
        range: acro_text::TextRange,
    ) -> Option<acro_text::TextRange> {
        self.text_sources.source_range_for_rendered(id, range)
    }

    #[must_use]
    pub fn rendered_range_for_source(
        &self,
        id: TextResourceId,
        range: acro_text::TextRange,
    ) -> Option<acro_text::TextRange> {
        self.text_sources.rendered_range_for_source(id, range)
    }

    #[must_use]
    pub fn text_range_mapper_for_rendered(
        &self,
        id: TextResourceId,
        rendered_offset: u32,
    ) -> Option<acro_text::TextRangeMapper<'_>> {
        self.text_sources
            .range_mapper_for_rendered(id, rendered_offset)
    }

    #[must_use]
    pub fn shaped_text(&self, id: ShapedTextId) -> Option<&ShapedText> {
        self.text_sources.shaped_text(id)
    }

    #[must_use]
    pub fn image_resource(&self, id: ImageResourceId) -> Option<&DecodedImage> {
        self.image_resources.get(id)
    }

    #[must_use]
    pub fn link_hit_regions(&self) -> &[LinkHitRegion] {
        &self.link_hit_regions
    }

    #[must_use]
    pub fn image_hit_regions(&self) -> &[ImageHitRegion] {
        &self.image_hit_regions
    }

    #[must_use]
    pub fn text_hit_regions(&self) -> &[TextHitRegion] {
        &self.text_hit_regions
    }

    #[must_use]
    pub fn hit_test_items(&self) -> &[HitTestItem] {
        &self.hit_test_items
    }

    #[must_use]
    pub fn block_scroll_ports(&self) -> &[SceneBlockScrollPort] {
        &self.block_scroll_ports
    }

    #[must_use]
    pub fn opacity_groups(&self) -> &[PaintOpacityGroup] {
        &self.opacity_groups
    }

    #[must_use]
    pub fn opacity_outline_commands(&self) -> &[PaintOpacityOutlineCommand] {
        &self.opacity_outline_commands
    }

    #[must_use]
    pub fn block_scroll_port_for_clip_context(&self, clip_context_id: u32) -> Option<u32> {
        self.block_scroll_ports
            .iter()
            .enumerate()
            .find(|(index, port)| {
                port.clip_context_id == clip_context_id
                    && self.block_scroll_port_supports_offset(*index)
            })
            .map(|(_, port)| port.port_index)
    }

    #[must_use]
    pub const fn block_scroll_offset_revision(&self) -> u64 {
        self.block_scroll_offset_revision
    }

    /// Updates one supported vertical block-scroll offset while preserving its horizontal offset.
    /// Nested ports and ports with descendant overflow clips remain inactive until their clip
    /// transforms can be represented independently.
    pub fn set_block_scroll_offset(
        &mut self,
        generation: SceneGeneration,
        port_index: u32,
        offset_y: f32,
    ) -> bool {
        let Some(offset_x) = usize::try_from(port_index)
            .ok()
            .and_then(|index| self.block_scroll_ports.get(index))
            .map(|port| port.scroll_offset_x)
        else {
            return false;
        };
        self.set_block_scroll_offsets(generation, port_index, offset_x, offset_y)
    }

    /// Updates one supported block-scroll offset pair for the current scene generation.
    pub fn set_block_scroll_offsets(
        &mut self,
        generation: SceneGeneration,
        port_index: u32,
        offset_x: f32,
        offset_y: f32,
    ) -> bool {
        if generation != self.generation || !offset_x.is_finite() || !offset_y.is_finite() {
            return false;
        }
        let Ok(index) = usize::try_from(port_index) else {
            return false;
        };
        if !self.block_scroll_port_supports_offset(index) {
            return false;
        }
        let port = &mut self.block_scroll_ports[index];
        let offset_x = offset_x.clamp(0.0, port.max_scroll_x);
        let offset_y = offset_y.clamp(0.0, port.max_scroll_y);
        if port.scroll_offset_x == offset_x && port.scroll_offset_y == offset_y {
            return false;
        }
        port.scroll_offset_x = offset_x;
        port.scroll_offset_y = offset_y;
        self.block_scroll_offset_revision = self.block_scroll_offset_revision.wrapping_add(1);
        true
    }

    #[must_use]
    pub fn copy_text_nodes(&self) -> &[CopyTextNode] {
        &self.copy_text_nodes
    }

    #[must_use]
    pub fn selection_rects(&self) -> &[acro_geometry::Rect] {
        &self.selection_rects
    }

    pub fn selection_overlays(&self) -> impl Iterator<Item = OverlayRect> + Clone + '_ {
        self.selection_rects
            .iter()
            .copied()
            .zip(self.selection_clip_context_ids.iter().copied())
            .zip(self.selection_viewport_fixed.iter().copied())
            .map(|((rect, clip_context_id), viewport_fixed)| OverlayRect {
                rect,
                clip_context_id,
                viewport_fixed,
            })
    }

    #[must_use]
    pub fn is_viewport_fixed_text_region(&self, index: usize) -> bool {
        self.viewport_fixed_text_region_start
            .is_some_and(|start| index >= start && index < self.text_hit_regions.len())
    }

    #[must_use]
    pub fn is_viewport_fixed_image_region(&self, index: usize) -> bool {
        self.hit_test_items
            .iter()
            .enumerate()
            .any(|(item_index, item)| {
                matches!(item, HitTestItem::Image { region_index, .. } if *region_index == index)
                    && self.is_viewport_fixed_hit_test_item(item_index)
            })
    }

    #[must_use]
    pub fn is_viewport_fixed_node(&self, node: NodeId) -> bool {
        self.hit_test_items
            .iter()
            .enumerate()
            .any(|(item_index, item)| {
                let targets_node = match *item {
                    HitTestItem::Box { node: target, .. } => target == node,
                    HitTestItem::Text {
                        region_index,
                        link_region_index,
                        ..
                    } => {
                        self.text_hit_regions
                            .get(region_index)
                            .is_some_and(|region| region.node == node)
                            || link_region_index
                                .and_then(|index| self.link_hit_regions.get(index))
                                .is_some_and(|region| region.target_node == node)
                    }
                    HitTestItem::Image {
                        region_index,
                        link_region_index,
                        ..
                    } => {
                        self.image_hit_regions
                            .get(region_index)
                            .is_some_and(|region| region.node == node)
                            || link_region_index
                                .and_then(|index| self.link_hit_regions.get(index))
                                .is_some_and(|region| region.target_node == node)
                    }
                };
                targets_node && self.is_viewport_fixed_hit_test_item(item_index)
            })
    }

    fn is_viewport_fixed_hit_test_item(&self, index: usize) -> bool {
        self.viewport_fixed_hit_test_start
            .is_some_and(|start| index >= start && index < self.hit_test_items.len())
    }

    pub fn scrollbar_overlays(&self) -> impl Iterator<Item = ScrollbarOverlayRect> + Clone + '_ {
        self.scrollbar_overlays
            .iter()
            .take(self.scrollbar_overlay_count)
            .flatten()
            .copied()
    }

    #[must_use]
    pub fn clip_context_id_for_node(&self, target: NodeId) -> Option<u32> {
        self.hit_test_items.iter().find_map(|item| match *item {
            HitTestItem::Box {
                node,
                clip_context_id,
                ..
            } if node == target => Some(clip_context_id),
            HitTestItem::Text {
                region_index,
                link_region_index,
                clip_context_id,
                ..
            } => {
                let text_node = self
                    .text_hit_regions
                    .get(region_index)
                    .is_some_and(|region| region.node == target);
                let link_node = link_region_index
                    .and_then(|index| self.link_hit_regions.get(index))
                    .is_some_and(|region| region.target_node == target);
                (text_node || link_node).then_some(clip_context_id)
            }
            HitTestItem::Image {
                region_index,
                link_region_index,
                clip_context_id,
                ..
            } => {
                let image_node = self
                    .image_hit_regions
                    .get(region_index)
                    .is_some_and(|region| region.node == target);
                let link_node = link_region_index
                    .and_then(|index| self.link_hit_regions.get(index))
                    .is_some_and(|region| region.target_node == target);
                (image_node || link_node).then_some(clip_context_id)
            }
            HitTestItem::Box { .. } => None,
        })
    }

    /// Returns the topmost pointer-enabled target at a viewport point, accounting for scroll.
    /// Linked text includes its merged link bounds, including inline whitespace gaps.
    #[must_use]
    pub fn hit_test_topmost(&self, point: Point, scroll_offset: Point) -> Option<SceneHit> {
        match self
            .topmost_hit_test_item(point, scroll_offset, true, true)?
            .1
        {
            HitTestItem::Box { node, .. } => Some(SceneHit::Box(node)),
            HitTestItem::Text { region_index, .. } => self
                .text_hit_regions
                .get(region_index)
                .map(|region| SceneHit::Text(region.node)),
            HitTestItem::Image { region_index, .. } => self
                .image_hit_regions
                .get(region_index)
                .map(|region| SceneHit::Image(region.node)),
        }
    }

    #[must_use]
    pub const fn selection_overlay_revision(&self) -> u64 {
        self.selection_overlay_revision
    }

    #[must_use]
    pub const fn viewport_feedback_revision(&self) -> u64 {
        self.viewport_feedback_revision
    }

    #[must_use]
    pub fn viewport_feedback_rects(&self) -> &[(Rect, Color)] {
        &self.viewport_feedback_rects
    }

    /// Replaces bounded viewport-space browser-chrome feedback without page clipping.
    pub fn set_viewport_feedback_rects(&mut self, rects: &[(Rect, Color)]) -> bool {
        let is_drawable = |(rect, _): &&(Rect, Color)| {
            rect.origin.x.is_finite()
                && rect.origin.y.is_finite()
                && rect.size.width.is_finite()
                && rect.size.height.is_finite()
                && rect.size.width > 0.0
                && rect.size.height > 0.0
        };
        let mut current = self.viewport_feedback_rects.iter();
        let mut next = rects
            .iter()
            .filter(is_drawable)
            .take(MAX_VIEWPORT_FEEDBACK_RECTS);
        let same = loop {
            match (current.next(), next.next()) {
                (Some(current), Some(next)) if current == next => {}
                (None, None) => break true,
                _ => break false,
            }
        };
        if same {
            return false;
        }
        self.viewport_feedback_rects.clear();
        self.viewport_feedback_rects.extend(
            rects
                .iter()
                .filter(is_drawable)
                .take(MAX_VIEWPORT_FEEDBACK_RECTS)
                .copied(),
        );
        self.viewport_feedback_revision = self.viewport_feedback_revision.wrapping_add(1);
        true
    }

    /// Replaces the transient selection overlay without invalidating retained page content.
    pub fn set_selection_rects(&mut self, rects: &[acro_geometry::Rect]) -> bool {
        self.set_selection_rects_with_additional(rects, &[])
    }

    /// Replaces the transient selection overlay and appends extra visible rectangles.
    pub fn set_selection_rects_with_additional(
        &mut self,
        rects: &[acro_geometry::Rect],
        additional_rects: &[acro_geometry::Rect],
    ) -> bool {
        self.set_selection_overlays(
            rects
                .iter()
                .chain(additional_rects)
                .copied()
                .map(OverlayRect::unclipped),
        )
    }

    /// Replaces page selection and focus overlays with their rounded clip contexts.
    pub fn set_selection_overlays<I>(&mut self, overlays: I) -> bool
    where
        I: Clone + Iterator<Item = OverlayRect>,
    {
        let is_drawable = |rect: acro_geometry::Rect| {
            rect.origin.x.is_finite()
                && rect.origin.y.is_finite()
                && rect.size.width.is_finite()
                && rect.size.height.is_finite()
                && rect.size.width > 0.0
                && rect.size.height > 0.0
        };
        let mut current = self
            .selection_rects
            .iter()
            .copied()
            .zip(self.selection_clip_context_ids.iter().copied())
            .zip(self.selection_viewport_fixed.iter().copied());
        let mut next = overlays.clone().filter(|overlay| is_drawable(overlay.rect));
        let same = loop {
            match (current.next(), next.next()) {
                (Some(current), Some(next))
                    if current == ((next.rect, next.clip_context_id), next.viewport_fixed) => {}
                (None, None) => break true,
                _ => break false,
            }
        };
        if same {
            return false;
        }
        self.selection_rects.clear();
        self.selection_clip_context_ids.clear();
        self.selection_viewport_fixed.clear();
        for overlay in overlays.filter(|overlay| is_drawable(overlay.rect)) {
            self.selection_rects.push(overlay.rect);
            self.selection_clip_context_ids
                .push(overlay.clip_context_id);
            self.selection_viewport_fixed.push(overlay.viewport_fixed);
        }
        self.selection_overlay_revision = self.selection_overlay_revision.wrapping_add(1);
        true
    }

    /// Replaces the fixed-capacity scrollbar overlay without rebuilding page content.
    pub fn set_scrollbar_overlays<I>(&mut self, overlays: I) -> bool
    where
        I: Iterator<Item = ScrollbarOverlayRect>,
    {
        let is_drawable = |overlay: &ScrollbarOverlayRect| {
            overlay.rect.origin.x.is_finite()
                && overlay.rect.origin.y.is_finite()
                && overlay.rect.size.width.is_finite()
                && overlay.rect.size.height.is_finite()
                && overlay.rect.size.width > 0.0
                && overlay.rect.size.height > 0.0
        };
        let mut next_overlays = [None; MAX_SCROLLBAR_OVERLAYS];
        let mut next_count = 0;
        for overlay in overlays.filter(is_drawable).take(MAX_SCROLLBAR_OVERLAYS) {
            next_overlays[next_count] = Some(overlay);
            next_count += 1;
        }
        if self.scrollbar_overlays == next_overlays {
            return false;
        }
        self.scrollbar_overlays = next_overlays;
        self.scrollbar_overlay_count = next_count;
        self.selection_overlay_revision = self.selection_overlay_revision.wrapping_add(1);
        true
    }

    #[must_use]
    pub fn hit_test_link_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&LinkHitRegion> {
        self.hit_test_link_and_cursor(point, scroll_offset).0
    }

    #[must_use]
    pub fn hit_test_link_and_cursor(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> (Option<&LinkHitRegion>, Cursor) {
        let document_point = Point::new(point.x + scroll_offset.x, point.y + scroll_offset.y);
        if self.hit_test_items.is_empty() {
            let link =
                self.link_hit_regions.iter().rev().find(|region| {
                    contains_with_clip(region.rect, region.clip_rect, document_point)
                });
            let cursor = if link.is_some() {
                Cursor::Pointer
            } else if self
                .text_hit_regions
                .iter()
                .rev()
                .any(|region| contains_with_clip(region.rect, region.clip_rect, document_point))
            {
                Cursor::Text
            } else {
                resolve_cursor(self.canvas_cursor.unwrap_or(Cursor::Default), false)
            };
            return (link, cursor);
        }

        for (item_index, item) in self.hit_test_items.iter().enumerate().rev() {
            let (geometry_point, clip_point) =
                self.hit_test_points_for_item(item_index, point, document_point);
            match *item {
                HitTestItem::Box {
                    node,
                    rect,
                    clip_rect,
                    clip_context_id,
                    border_radii,
                    border_radius_corners,
                    cursor: item_cursor,
                    pointer_enabled: true,
                } if contains_box_at_points(
                    rect,
                    border_radii,
                    border_radius_corners,
                    clip_rect,
                    clip_context_id,
                    (geometry_point, clip_point),
                    &self.clip_contexts,
                ) =>
                {
                    let link = self.link_hit_regions.iter().rev().find(|region| {
                        region.target_node == node
                            && contains_with_clip_at_points(
                                region.rect,
                                region.clip_rect,
                                geometry_point,
                                clip_point,
                            )
                    });
                    return (link, resolve_cursor(item_cursor, false));
                }
                HitTestItem::Box { .. } => {}
                HitTestItem::Text {
                    region_index,
                    link_region_index,
                    clip_context_id,
                    pointer_enabled: true,
                } => {
                    if !contains_clip_context(clip_context_id, clip_point, &self.clip_contexts) {
                        continue;
                    }
                    let Some(text_region) = self.text_hit_regions.get(region_index) else {
                        continue;
                    };
                    let link_region =
                        link_region_index.and_then(|index| self.link_hit_regions.get(index));
                    if link_region.is_some_and(|region| {
                        contains_with_clip_at_points(
                            region.rect,
                            region.clip_rect,
                            geometry_point,
                            clip_point,
                        )
                    }) {
                        return (link_region, resolve_cursor(text_region.cursor, true));
                    }
                    if contains_with_clip_at_points(
                        text_region.rect,
                        text_region.clip_rect,
                        geometry_point,
                        clip_point,
                    ) {
                        return (link_region, resolve_cursor(text_region.cursor, true));
                    }
                }
                HitTestItem::Text { .. } => {}
                HitTestItem::Image {
                    region_index,
                    link_region_index,
                    clip_context_id,
                    pointer_enabled: true,
                } => {
                    if !contains_clip_context(clip_context_id, clip_point, &self.clip_contexts) {
                        continue;
                    }
                    if let Some(region) = self.image_hit_regions.get(region_index) {
                        if contains_with_clip_at_points(
                            region.rect,
                            region.clip_rect,
                            geometry_point,
                            clip_point,
                        ) {
                            let link = link_region_index
                                .and_then(|index| self.link_hit_regions.get(index));
                            return (link, resolve_cursor(region.cursor, false));
                        }
                    }
                }
                HitTestItem::Image { .. } => {}
            }
        }
        (
            None,
            resolve_cursor(self.canvas_cursor.unwrap_or(Cursor::Default), false),
        )
    }

    #[must_use]
    pub fn hit_test_text_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&TextHitRegion> {
        self.hit_test_text_region_with_point(point, scroll_offset)
            .map(|(region, _, _)| region)
    }

    /// Returns the topmost text hit with the geometry point in that item's coordinate space.
    #[must_use]
    pub fn hit_test_text_region_with_point(
        &self,
        viewport_point: Point,
        scroll_offset: Point,
    ) -> Option<(&TextHitRegion, Point, bool)> {
        let document_point = Point::new(
            viewport_point.x + scroll_offset.x,
            viewport_point.y + scroll_offset.y,
        );
        if self.hit_test_items.is_empty() {
            return self
                .text_hit_regions
                .iter()
                .rev()
                .find(|region| contains_with_clip(region.rect, region.clip_rect, document_point))
                .map(|region| (region, document_point, false));
        }
        let (item_index, item) =
            self.topmost_hit_test_item(viewport_point, scroll_offset, false, false)?;
        let HitTestItem::Text { region_index, .. } = item else {
            return None;
        };
        let region = self.text_hit_regions.get(region_index)?;
        let (geometry_point, _) =
            self.hit_test_points_for_item(item_index, viewport_point, document_point);
        let viewport_fixed = self
            .viewport_fixed_text_region_start
            .is_some_and(|start| region_index >= start);
        Some((region, geometry_point, viewport_fixed))
    }

    #[must_use]
    pub fn hit_test_image_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&ImageHitRegion> {
        self.hit_test_image_region_with_point(point, scroll_offset)
            .map(|(region, _, _)| region)
    }

    /// Returns the topmost image hit with its geometry point and coordinate space.
    #[must_use]
    pub fn hit_test_image_region_with_point(
        &self,
        viewport_point: Point,
        scroll_offset: Point,
    ) -> Option<(&ImageHitRegion, Point, bool)> {
        let document_point = Point::new(
            viewport_point.x + scroll_offset.x,
            viewport_point.y + scroll_offset.y,
        );
        if self.hit_test_items.is_empty() {
            return self
                .image_hit_regions
                .iter()
                .rev()
                .find(|region| contains_with_clip(region.rect, region.clip_rect, document_point))
                .map(|region| (region, document_point, false));
        }
        let (item_index, item) =
            self.topmost_hit_test_item(viewport_point, scroll_offset, false, false)?;
        let HitTestItem::Image { region_index, .. } = item else {
            return None;
        };
        let region = self.image_hit_regions.get(region_index)?;
        let (geometry_point, _) =
            self.hit_test_points_for_item(item_index, viewport_point, document_point);
        Some((
            region,
            geometry_point,
            self.is_viewport_fixed_hit_test_item(item_index),
        ))
    }

    /// Returns image geometry only when it belongs to the topmost pointer-enabled hit record.
    /// Scenes without explicit hit records retain the geometry-only compatibility path.
    #[must_use]
    pub fn hit_test_pointer_image_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&ImageHitRegion> {
        self.hit_test_pointer_image_region_with_point(point, scroll_offset)
            .map(|(region, _, _)| region)
    }

    /// Returns the topmost pointer-enabled image hit with its coordinate space.
    #[must_use]
    pub fn hit_test_pointer_image_region_with_point(
        &self,
        viewport_point: Point,
        scroll_offset: Point,
    ) -> Option<(&ImageHitRegion, Point, bool)> {
        if self.hit_test_items.is_empty() {
            return self.hit_test_image_region_with_point(viewport_point, scroll_offset);
        }
        let (item_index, item) =
            self.topmost_hit_test_item(viewport_point, scroll_offset, false, true)?;
        let HitTestItem::Image { region_index, .. } = item else {
            return None;
        };
        let document_point = Point::new(
            viewport_point.x + scroll_offset.x,
            viewport_point.y + scroll_offset.y,
        );
        let (geometry_point, _) =
            self.hit_test_points_for_item(item_index, viewport_point, document_point);
        Some((
            self.image_hit_regions.get(region_index)?,
            geometry_point,
            self.is_viewport_fixed_hit_test_item(item_index),
        ))
    }

    /// Returns focused text-input metadata when its box is the topmost geometric hit.
    /// This caret query remains independent of the CSS pointer-target policy.
    #[must_use]
    pub fn hit_test_text_input_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&TextInputHitFragment> {
        self.hit_test_text_input_region_with_point(point, scroll_offset)
            .map(|(region, _)| region)
    }

    /// Returns the focused text input and the winning box's geometry point.
    #[must_use]
    pub fn hit_test_text_input_region_with_point(
        &self,
        viewport_point: Point,
        scroll_offset: Point,
    ) -> Option<(&TextInputHitFragment, Point)> {
        let region = self.text_input_hit_region.as_ref()?;
        let (item_index, item) =
            self.topmost_hit_test_item(viewport_point, scroll_offset, false, false)?;
        let document_point = Point::new(
            viewport_point.x + scroll_offset.x,
            viewport_point.y + scroll_offset.y,
        );
        let (geometry_point, _) =
            self.hit_test_points_for_item(item_index, viewport_point, document_point);
        if !region.rect.contains(geometry_point) {
            return None;
        }
        match item {
            HitTestItem::Box { node, .. } if node == region.node => Some((region, geometry_point)),
            HitTestItem::Box { .. } | HitTestItem::Text { .. } | HitTestItem::Image { .. } => None,
        }
    }

    /// Returns compact wheel-scroll metadata for the topmost pointer-enabled textarea target.
    #[must_use]
    pub fn hit_test_textarea_scroll_region(
        &self,
        point: Point,
        scroll_offset: Point,
    ) -> Option<&TextareaScrollHitRegion> {
        let node = match self
            .topmost_hit_test_item(point, scroll_offset, false, true)?
            .1
        {
            HitTestItem::Box { node, .. } => node,
            HitTestItem::Text { region_index, .. } => self.text_hit_regions.get(region_index)?.node,
            HitTestItem::Image { region_index, .. } => {
                self.image_hit_regions.get(region_index)?.node
            }
        };
        self.textarea_scroll_hit_regions
            .binary_search_by_key(&node, |region| region.node)
            .ok()
            .and_then(|index| self.textarea_scroll_hit_regions.get(index))
    }

    /// Returns the focused text input's bounded caret and visual-row map.
    #[must_use]
    pub fn text_input_hit_fragment(&self) -> Option<&TextInputHitFragment> {
        self.text_input_hit_region.as_ref()
    }

    fn topmost_hit_test_item(
        &self,
        viewport_point: Point,
        scroll_offset: Point,
        include_linked_text_gaps: bool,
        pointer_target_only: bool,
    ) -> Option<(usize, HitTestItem)> {
        let document_point = Point::new(
            viewport_point.x + scroll_offset.x,
            viewport_point.y + scroll_offset.y,
        );
        self.hit_test_items
            .iter()
            .enumerate()
            .rev()
            .find_map(|(item_index, item)| {
                let (geometry_point, clip_point) =
                    self.hit_test_points_for_item(item_index, viewport_point, document_point);
                let hit = match *item {
                    HitTestItem::Box {
                        rect,
                        clip_rect,
                        clip_context_id,
                        border_radii,
                        border_radius_corners,
                        pointer_enabled,
                        ..
                    } => {
                        (!pointer_target_only || pointer_enabled)
                            && contains_box_at_points(
                                rect,
                                border_radii,
                                border_radius_corners,
                                clip_rect,
                                clip_context_id,
                                (geometry_point, clip_point),
                                &self.clip_contexts,
                            )
                    }
                    HitTestItem::Text {
                        region_index,
                        link_region_index,
                        clip_context_id,
                        pointer_enabled,
                    } => self
                        .text_hit_regions
                        .get(region_index)
                        .is_some_and(|region| {
                            (!pointer_target_only || pointer_enabled)
                                && contains_clip_context(
                                    clip_context_id,
                                    clip_point,
                                    &self.clip_contexts,
                                )
                                && (contains_with_clip_at_points(
                                    region.rect,
                                    region.clip_rect,
                                    geometry_point,
                                    clip_point,
                                ) || (include_linked_text_gaps
                                    && link_region_index
                                        .and_then(|index| self.link_hit_regions.get(index))
                                        .is_some_and(|link| {
                                            contains_with_clip_at_points(
                                                link.rect,
                                                link.clip_rect,
                                                geometry_point,
                                                clip_point,
                                            )
                                        })))
                        }),
                    HitTestItem::Image {
                        region_index,
                        clip_context_id,
                        pointer_enabled,
                        ..
                    } => self
                        .image_hit_regions
                        .get(region_index)
                        .is_some_and(|region| {
                            (!pointer_target_only || pointer_enabled)
                                && contains_clip_context(
                                    clip_context_id,
                                    clip_point,
                                    &self.clip_contexts,
                                )
                                && contains_with_clip_at_points(
                                    region.rect,
                                    region.clip_rect,
                                    geometry_point,
                                    clip_point,
                                )
                        }),
                };
                hit.then_some((item_index, *item))
            })
    }

    fn block_scroll_port_supports_offset(&self, index: usize) -> bool {
        self.block_scroll_offset_supported
            .get(index)
            .copied()
            .unwrap_or(false)
    }

    fn refresh_block_scroll_offset_support(&mut self) {
        self.block_scroll_offset_supported
            .resize(self.block_scroll_ports.len(), true);
        self.block_scroll_offset_supported.fill(true);
        self.clip_context_has_child
            .resize(self.clip_contexts.len(), false);
        self.clip_context_has_child.fill(false);
        for context in &self.clip_contexts {
            if let Some(parent) = context.parent_clip {
                if let Some(has_child) = self.clip_context_has_child.get_mut(parent) {
                    *has_child = true;
                }
            }
        }

        let mut active_port: Option<usize> = None;
        for index in 0..self.block_scroll_ports.len() {
            let port = self.block_scroll_ports[index];
            if active_port
                .is_some_and(|active| self.block_scroll_ports[active].end_order <= port.start_order)
            {
                active_port = None;
            }
            if let Some(active) = active_port {
                self.block_scroll_offset_supported[active] = false;
                self.block_scroll_offset_supported[index] = false;
                if port.end_order > self.block_scroll_ports[active].end_order {
                    active_port = Some(index);
                }
            } else {
                active_port = Some(index);
            }

            let has_child_clip = usize::try_from(port.clip_context_id)
                .ok()
                .and_then(|clip_index| self.clip_context_has_child.get(clip_index))
                .copied()
                .unwrap_or(true);
            self.block_scroll_offset_supported[index] &= !has_child_clip;
        }
    }

    fn hit_test_points_for_item(
        &self,
        item_index: usize,
        viewport_point: Point,
        document_point: Point,
    ) -> (Point, Point) {
        let point = if self
            .viewport_fixed_hit_test_start
            .is_some_and(|start| item_index >= start)
        {
            viewport_point
        } else {
            document_point
        };
        let port_index = self
            .block_scroll_ports
            .partition_point(|port| port.hit_test_item_start <= item_index)
            .checked_sub(1);
        let (scroll_offset_x, scroll_offset_y) = port_index
            .and_then(|index| self.block_scroll_ports.get(index))
            .filter(|port| {
                self.viewport_fixed_hit_test_start
                    .is_none_or(|start| item_index < start)
                    && item_index < port.hit_test_item_end
            })
            .map_or((0.0, 0.0), |port| {
                (port.scroll_offset_x, port.scroll_offset_y)
            });
        (
            Point::new(point.x + scroll_offset_x, point.y + scroll_offset_y),
            point,
        )
    }

    #[must_use]
    pub fn hit_test_link(&self, point: Point, scroll_offset: Point) -> Option<&str> {
        self.hit_test_link_region(point, scroll_offset)
            .map(|region| region.target.as_ref())
    }

    #[must_use]
    pub fn hit_test_cursor(&self, point: Point, scroll_offset: Point) -> Cursor {
        self.hit_test_link_and_cursor(point, scroll_offset).1
    }

    #[must_use]
    pub fn canvas_background(&self) -> Color {
        match self.commands.first() {
            Some(DisplayCommand::ClearCanvas { color }) => *color,
            _ => Color::WHITE,
        }
    }

    #[must_use]
    pub fn text_resource_stats(&self) -> acro_text::TextResourceStats {
        self.text_sources.stats()
    }

    #[must_use]
    pub fn image_resource_stats(&self) -> ImageResourceStats {
        self.image_resources.stats()
    }

    #[must_use]
    pub fn resource_stats(&self) -> SceneResourceStats {
        let text = self.text_sources.stats();
        let images = self.image_resources.stats();
        SceneResourceStats {
            command_count: self.commands.len(),
            command_capacity: self.commands.capacity(),
            link_hit_region_count: self.link_hit_regions.len(),
            link_hit_region_capacity: self.link_hit_regions.capacity(),
            image_hit_region_count: self.image_hit_regions.len(),
            image_hit_region_capacity: self.image_hit_regions.capacity(),
            text_hit_region_count: self.text_hit_regions.len(),
            text_hit_region_capacity: self.text_hit_regions.capacity(),
            textarea_scroll_hit_region_count: self.textarea_scroll_hit_regions.len(),
            textarea_scroll_hit_region_capacity: self.textarea_scroll_hit_regions.capacity(),
            block_scroll_port_count: self.block_scroll_ports.len(),
            block_scroll_port_capacity: self.block_scroll_ports.capacity(),
            opacity_group_count: self.opacity_groups.len(),
            opacity_group_capacity: self.opacity_groups.capacity(),
            opacity_outline_command_count: self.opacity_outline_commands.len(),
            opacity_outline_command_capacity: self.opacity_outline_commands.capacity(),
            block_scroll_offset_support_capacity_bytes: self
                .block_scroll_offset_supported
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
            clip_context_child_capacity_bytes: self
                .clip_context_has_child
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
            hit_test_item_count: self.hit_test_items.len(),
            hit_test_item_capacity: self.hit_test_items.capacity(),
            clip_context_count: self.clip_contexts.len(),
            clip_context_capacity: self.clip_contexts.capacity(),
            copy_text_node_count: self.copy_text_nodes.len(),
            copy_text_node_capacity: self.copy_text_nodes.capacity(),
            selection_rect_count: self.selection_rects.len(),
            selection_rect_capacity: self.selection_rects.capacity(),
            selection_coordinate_capacity_bytes: self
                .selection_viewport_fixed
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
            scrollbar_overlay_count: self.scrollbar_overlay_count,
            scrollbar_overlay_capacity: MAX_SCROLLBAR_OVERLAYS,
            viewport_feedback_rect_count: self.viewport_feedback_rects.len(),
            viewport_feedback_rect_capacity: self.viewport_feedback_rects.capacity(),
            text_resource_count: text.resource_count,
            text_source_bytes: text.source_bytes,
            text_source_capacity_bytes: text.source_capacity_bytes,
            shaped_text_count: text.shaped_text_count,
            shaped_glyph_count: text.shaped_glyph_count,
            image_resource_count: images.resource_count,
            image_decoded_bytes: images.decoded_bytes,
        }
    }

    /// Reports scene-owned paint and hit-test buffers. Text and image tables are shared with the
    /// display list and must be counted by the owner of the underlying resource collection.
    #[must_use]
    pub fn memory_stats(&self) -> SceneMemoryStats {
        SceneMemoryStats {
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
                .saturating_mul(std::mem::size_of::<SceneBlockScrollPort>()),
            opacity_group_capacity_bytes: self
                .opacity_groups
                .capacity()
                .saturating_mul(std::mem::size_of::<PaintOpacityGroup>()),
            opacity_outline_command_capacity_bytes: self
                .opacity_outline_commands
                .capacity()
                .saturating_mul(std::mem::size_of::<PaintOpacityOutlineCommand>()),
            block_scroll_offset_support_capacity_bytes: self
                .block_scroll_offset_supported
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
            clip_context_child_capacity_bytes: self
                .clip_context_has_child
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
            hit_test_item_capacity_bytes: self
                .hit_test_items
                .capacity()
                .saturating_mul(std::mem::size_of::<HitTestItem>()),
            clip_context_capacity_bytes: self
                .clip_contexts
                .capacity()
                .saturating_mul(std::mem::size_of::<ClipContext>()),
            copy_text_node_capacity_bytes: self
                .copy_text_nodes
                .capacity()
                .saturating_mul(std::mem::size_of::<CopyTextNode>()),
            selection_rect_capacity_bytes: self
                .selection_rects
                .capacity()
                .saturating_mul(std::mem::size_of::<acro_geometry::Rect>()),
            selection_clip_context_capacity_bytes: self
                .selection_clip_context_ids
                .capacity()
                .saturating_mul(std::mem::size_of::<u32>()),
            selection_coordinate_capacity_bytes: self
                .selection_viewport_fixed
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>()),
            viewport_feedback_capacity_bytes: self
                .viewport_feedback_rects
                .capacity()
                .saturating_mul(std::mem::size_of::<(Rect, Color)>()),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Reuses the scene command allocation while replacing document paint.
    ///
    /// This is intentionally the simplest retained boundary. Later damage and
    /// diffing can replace the copy policy without changing GPU-facing ownership.
    pub fn replace(&mut self, display_list: &DisplayList) -> SceneGeneration {
        self.commands.clear();
        self.block_scroll_ports.clear();
        self.opacity_groups.clear();
        self.opacity_outline_commands.clear();
        self.block_scroll_offset_supported.clear();
        self.clip_context_has_child.clear();
        self.commands.extend_from_slice(&display_list.commands);
        let command_count = self.commands.len();
        let fixed_section = viewport_fixed_start(&self.commands).ok().flatten();
        self.viewport_fixed_hit_test_start = fixed_section
            .and(display_list.viewport_fixed_hit_test_start)
            .filter(|start| *start <= display_list.hit_test_items.len());
        self.viewport_fixed_text_region_start = self
            .viewport_fixed_hit_test_start
            .and(display_list.viewport_fixed_text_region_start)
            .filter(|start| *start <= display_list.text_hit_regions.len());
        for port in &display_list.block_scroll_ports {
            let valid_rect = port.viewport_rect.origin.x.is_finite()
                && port.viewport_rect.origin.y.is_finite()
                && port.viewport_rect.size.width.is_finite()
                && port.viewport_rect.size.height.is_finite()
                && port.viewport_rect.size.width > 0.0
                && port.viewport_rect.size.height > 0.0;
            if usize::try_from(port.port_index).ok() != Some(self.block_scroll_ports.len())
                || port.start_order > port.end_order
                || usize::try_from(port.clip_context_id)
                    .ok()
                    .is_none_or(|id| id >= display_list.clip_contexts.len())
                || !valid_rect
                || !port.max_scroll_y.is_finite()
                || port.max_scroll_y < 0.0
                || !port.max_scroll_x.is_finite()
                || port.max_scroll_x < 0.0
                || port.command_start > port.command_end
                || port.command_end > command_count
                || port.outline_command_start > port.outline_command_end
                || port.outline_command_end > command_count
                || port.hit_test_item_start > port.hit_test_item_end
                || port.hit_test_item_end > display_list.hit_test_items.len()
                || port.owner_hit_test_item.is_some_and(|index| {
                    display_list.hit_test_items.get(index).is_none_or(
                        |item| !matches!(item, HitTestItem::Box { node, .. } if *node == port.node),
                    )
                })
            {
                continue;
            }
            self.block_scroll_ports.push(SceneBlockScrollPort {
                port_index: port.port_index,
                node: port.node,
                start_order: port.start_order,
                end_order: port.end_order,
                clip_context_id: port.clip_context_id,
                viewport_rect: port.viewport_rect,
                max_scroll_y: port.max_scroll_y,
                max_scroll_x: port.max_scroll_x,
                command_start: port.command_start,
                command_end: port.command_end,
                outline_command_start: port.outline_command_start,
                outline_command_end: port.outline_command_end,
                hit_test_item_start: port.hit_test_item_start,
                hit_test_item_end: port.hit_test_item_end,
                owner_hit_test_item: port.owner_hit_test_item,
                scroll_offset_y: 0.0,
                scroll_offset_x: 0.0,
            });
        }
        self.opacity_groups
            .extend_from_slice(&display_list.opacity_groups);
        self.opacity_outline_commands
            .extend_from_slice(&display_list.opacity_outline_commands);
        self.clip_contexts.clear();
        self.clip_contexts
            .extend_from_slice(&display_list.clip_contexts);
        self.refresh_block_scroll_offset_support();
        self.text_sources = display_list.text_sources.clone();
        self.image_resources = display_list.image_resources.clone();
        self.link_hit_regions.clear();
        self.link_hit_regions
            .extend_from_slice(&display_list.link_hit_regions);
        self.image_hit_regions.clear();
        self.image_hit_regions
            .extend_from_slice(&display_list.image_hit_regions);
        self.text_hit_regions.clear();
        self.text_hit_regions
            .extend_from_slice(&display_list.text_hit_regions);
        self.text_input_hit_region = display_list.text_input_hit_region.clone();
        self.textarea_scroll_hit_regions.clear();
        self.textarea_scroll_hit_regions
            .extend_from_slice(&display_list.textarea_scroll_hit_regions);
        self.hit_test_items.clear();
        self.hit_test_items
            .extend_from_slice(&display_list.hit_test_items);
        self.canvas_cursor = display_list.canvas_cursor;
        self.copy_text_nodes.clear();
        self.copy_text_nodes
            .extend_from_slice(&display_list.copy_text_nodes);
        let mut selection_overlay_changed = false;
        if !self.selection_rects.is_empty() {
            self.selection_rects.clear();
            self.selection_clip_context_ids.clear();
            self.selection_viewport_fixed.clear();
            selection_overlay_changed = true;
        }
        if self.scrollbar_overlay_count != 0 {
            self.scrollbar_overlays = [None; MAX_SCROLLBAR_OVERLAYS];
            self.scrollbar_overlay_count = 0;
            selection_overlay_changed = true;
        }
        if selection_overlay_changed {
            self.selection_overlay_revision = self.selection_overlay_revision.wrapping_add(1);
        }
        if !self.viewport_feedback_rects.is_empty() {
            self.viewport_feedback_rects.clear();
            self.viewport_feedback_revision = self.viewport_feedback_revision.wrapping_add(1);
        }
        self.generation.0 = self.generation.0.wrapping_add(1);
        self.viewport_overlay_revision = self.viewport_overlay_revision.wrapping_add(1);
        self.generation
    }

    /// Trims retained command capacity after a document/tab has become inactive.
    pub fn shrink_to_fit(&mut self) {
        self.commands.shrink_to_fit();
        self.link_hit_regions.shrink_to_fit();
        self.image_hit_regions.shrink_to_fit();
        self.text_hit_regions.shrink_to_fit();
        self.textarea_scroll_hit_regions.shrink_to_fit();
        self.block_scroll_ports.shrink_to_fit();
        self.opacity_groups.shrink_to_fit();
        self.opacity_outline_commands.shrink_to_fit();
        self.block_scroll_offset_supported.shrink_to_fit();
        self.clip_context_has_child.shrink_to_fit();
        self.hit_test_items.shrink_to_fit();
        self.clip_contexts.shrink_to_fit();
        self.copy_text_nodes.shrink_to_fit();
        self.selection_rects.shrink_to_fit();
        self.selection_clip_context_ids.shrink_to_fit();
        self.selection_viewport_fixed.shrink_to_fit();
        self.viewport_feedback_rects.shrink_to_fit();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneMemoryStats {
    pub command_capacity_bytes: usize,
    pub link_region_capacity_bytes: usize,
    pub image_hit_region_capacity_bytes: usize,
    pub text_hit_region_capacity_bytes: usize,
    pub textarea_scroll_hit_region_capacity_bytes: usize,
    pub block_scroll_port_capacity_bytes: usize,
    pub opacity_group_capacity_bytes: usize,
    pub opacity_outline_command_capacity_bytes: usize,
    pub block_scroll_offset_support_capacity_bytes: usize,
    pub clip_context_child_capacity_bytes: usize,
    pub hit_test_item_capacity_bytes: usize,
    pub clip_context_capacity_bytes: usize,
    pub copy_text_node_capacity_bytes: usize,
    pub selection_rect_capacity_bytes: usize,
    pub selection_clip_context_capacity_bytes: usize,
    pub selection_coordinate_capacity_bytes: usize,
    pub viewport_feedback_capacity_bytes: usize,
}

impl SceneMemoryStats {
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
            .saturating_add(self.block_scroll_offset_support_capacity_bytes)
            .saturating_add(self.clip_context_child_capacity_bytes)
            .saturating_add(self.hit_test_item_capacity_bytes)
            .saturating_add(self.clip_context_capacity_bytes)
            .saturating_add(self.copy_text_node_capacity_bytes)
            .saturating_add(self.selection_rect_capacity_bytes)
            .saturating_add(self.selection_clip_context_capacity_bytes)
            .saturating_add(self.selection_coordinate_capacity_bytes)
            .saturating_add(self.viewport_feedback_capacity_bytes)
    }
}

fn contains_with_clip(
    rect: acro_geometry::Rect,
    clip_rect: Option<AxisClip>,
    point: Point,
) -> bool {
    rect.contains(point) && clip_rect.is_none_or(|clip| clip.contains(point))
}

fn contains_box_at_points(
    rect: Rect,
    border_radii: [CornerRadius; 4],
    border_radius_corners: CornerMask,
    clip_rect: Option<AxisClip>,
    clip_context_id: u32,
    points: (Point, Point),
    clip_contexts: &[ClipContext],
) -> bool {
    let (geometry_point, clip_point) = points;
    let inside_shape = if border_radii.iter().any(|radius| {
        radius.x.is_finite() && radius.x > 0.0 || radius.y.is_finite() && radius.y > 0.0
    }) {
        RoundedRect::masked(rect, border_radii, border_radius_corners).contains(geometry_point)
    } else {
        rect.contains(geometry_point)
    };
    inside_shape
        && clip_rect.is_none_or(|clip| clip.contains(clip_point))
        && contains_clip_context(clip_context_id, clip_point, clip_contexts)
}

fn contains_with_clip_at_points(
    rect: Rect,
    clip_rect: Option<AxisClip>,
    geometry_point: Point,
    clip_point: Point,
) -> bool {
    rect.contains(geometry_point) && clip_rect.is_none_or(|clip| clip.contains(clip_point))
}

fn contains_clip_context(
    clip_context_id: u32,
    point: Point,
    clip_contexts: &[ClipContext],
) -> bool {
    if clip_context_id == NO_CLIP_CONTEXT_ID {
        return true;
    }
    let Ok(mut index) = usize::try_from(clip_context_id) else {
        return false;
    };
    for _ in 0..MAX_CLIP_CONTEXT_DEPTH {
        let Some(context) = clip_contexts.get(index) else {
            return false;
        };
        if !context.contains(point) {
            return false;
        }
        let Some(parent) = context.parent_clip else {
            return true;
        };
        index = parent;
    }
    false
}

fn resolve_cursor(cursor: Cursor, text_target: bool) -> Cursor {
    match cursor {
        Cursor::Auto if text_target => Cursor::Text,
        Cursor::Auto => Cursor::Default,
        cursor => cursor,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acro_foundation::{Cursor, NodeId};
    use acro_geometry::{AxisClip, CornerMask, CornerRadius, Point, Rect, RoundedRect, Size};
    use acro_html::parse;
    use acro_layout::{ClipContext, TextMeasurer, TextareaScrollHitRegion, layout_document};
    use acro_paint::{
        DisplayCommand, DisplayList, HitTestItem, ImageHitRegion, LinkHitRegion,
        NO_CLIP_CONTEXT_ID, TextHitRegion, ViewportOverlayError, build_display_list,
    };
    use acro_style::{
        Color, StyleInteractionState, compute_styles, compute_styles_with_interaction_state,
    };

    use super::{
        MAX_SCROLLBAR_OVERLAYS, MAX_VIEWPORT_FEEDBACK_RECTS, OverlayRect, PaintOpacityGroup,
        PaintOpacityOutlineCommand, Scene, SceneBlockScrollPort, SceneHit, ScrollbarOverlayRect,
    };

    struct FixedMeasurer;
    struct FullWidthMeasurer;
    struct UppercaseMeasurer;

    impl TextMeasurer for UppercaseMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            let width = text
                .chars()
                .map(|character| {
                    if character == 'A' {
                        font_size
                    } else {
                        font_size * 0.5
                    }
                })
                .sum();
            Size::new(width, font_size)
        }
    }

    impl TextMeasurer for FixedMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * font_size * 0.5, font_size)
        }
    }

    impl TextMeasurer for FullWidthMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            let width = text
                .chars()
                .map(|character| {
                    if character.is_ascii() {
                        font_size * 0.5
                    } else {
                        font_size
                    }
                })
                .sum();
            Size::new(width, font_size)
        }
    }

    #[test]
    fn replacing_scene_advances_generation_and_reuses_boundary() {
        let mut scene = Scene::default();
        let first = scene.replace(&DisplayList::default());
        let second = scene.replace(&DisplayList::default());
        assert!(second > first);
    }

    #[test]
    fn fixed_hit_items_use_viewport_coordinates_and_skip_scroll_offsets() {
        let flow_node = NodeId::from_index(1).unwrap();
        let fixed_node = NodeId::from_index(2).unwrap();
        let clip_rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let fixed_hit_item = HitTestItem::Box {
            node: fixed_node,
            rect: Rect::new(20.0, 20.0, 10.0, 10.0),
            clip_rect: None,
            clip_context_id: 0,
            border_radii: [CornerRadius::default(); 4],
            border_radius_corners: CornerMask::ALL,
            cursor: Cursor::Pointer,
            pointer_enabled: true,
        };
        let mut scene = Scene::default();
        let display = DisplayList {
            commands: vec![
                DisplayCommand::FillRect {
                    rect: Rect::new(0.0, 0.0, 100.0, 100.0),
                    color: Color::WHITE,
                },
                DisplayCommand::BeginViewportFixed,
                DisplayCommand::FillRect {
                    rect: Rect::new(20.0, 20.0, 10.0, 10.0),
                    color: Color::BLACK,
                },
            ],
            viewport_fixed_hit_test_start: Some(1),
            clip_contexts: vec![ClipContext {
                start_order: 0,
                end_order: 1,
                source_box_index: 0,
                shape: RoundedRect::uniform(clip_rect, 0.0),
                axes: acro_geometry::ClipAxes::BOTH,
                rounded: false,
                parent_clip: None,
                depth: 1,
            }],
            block_scroll_ports: vec![acro_paint::PaintBlockScrollPort {
                port_index: 0,
                node: fixed_node,
                start_order: 0,
                end_order: 1,
                clip_context_id: 0,
                viewport_rect: clip_rect,
                max_scroll_y: 40.0,
                max_scroll_x: 40.0,
                command_start: 0,
                command_end: 3,
                outline_command_start: 0,
                outline_command_end: 0,
                hit_test_item_start: 1,
                hit_test_item_end: 2,
                owner_hit_test_item: None,
            }],
            link_hit_regions: vec![LinkHitRegion {
                target_node: fixed_node,
                rect: Rect::new(20.0, 20.0, 10.0, 10.0),
                clip_rect: None,
                target: Arc::from("/fixed"),
            }],
            hit_test_items: vec![
                HitTestItem::Box {
                    node: flow_node,
                    rect: Rect::new(110.0, 110.0, 10.0, 10.0),
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    border_radii: [CornerRadius::default(); 4],
                    border_radius_corners: CornerMask::ALL,
                    cursor: Cursor::Default,
                    pointer_enabled: true,
                },
                fixed_hit_item,
            ],
            ..DisplayList::default()
        };
        let generation = scene.replace(&display);
        assert_eq!(scene.block_scroll_ports().len(), 1);
        assert!(scene.is_viewport_fixed_node(fixed_node));
        assert!(!scene.is_viewport_fixed_node(flow_node));
        assert!(scene.set_block_scroll_offset(generation, 0, 10.0));

        let page_scroll = Point::new(100.0, 100.0);
        assert_eq!(
            scene.hit_test_topmost(Point::new(15.0, 15.0), page_scroll),
            Some(SceneHit::Box(flow_node))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(25.0, 25.0), page_scroll),
            Some(SceneHit::Box(fixed_node))
        );
        assert_eq!(
            scene
                .hit_test_link_region(Point::new(25.0, 25.0), page_scroll)
                .map(|region| region.target.as_ref()),
            Some("/fixed")
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(125.0, 125.0), page_scroll),
            None
        );
    }

    #[test]
    fn scene_retains_generation_scoped_block_scroll_metadata() {
        let document = parse(
            "<div style='width:40px;height:20px;overflow-y:auto'><div style='height:60px'><a href='/target'>linked content</a></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let paint_port = display.block_scroll_ports.first().unwrap();
        let expected = SceneBlockScrollPort {
            port_index: paint_port.port_index,
            node: paint_port.node,
            start_order: paint_port.start_order,
            end_order: paint_port.end_order,
            clip_context_id: paint_port.clip_context_id,
            viewport_rect: paint_port.viewport_rect,
            max_scroll_y: paint_port.max_scroll_y,
            max_scroll_x: paint_port.max_scroll_x,
            command_start: paint_port.command_start,
            command_end: paint_port.command_end,
            outline_command_start: paint_port.outline_command_start,
            outline_command_end: paint_port.outline_command_end,
            hit_test_item_start: paint_port.hit_test_item_start,
            hit_test_item_end: paint_port.hit_test_item_end,
            owner_hit_test_item: paint_port.owner_hit_test_item,
            scroll_offset_y: 0.0,
            scroll_offset_x: 0.0,
        };
        let mut scene = Scene::default();
        let first_generation = scene.replace(&display);

        assert_eq!(scene.block_scroll_ports(), &[expected]);
        assert_eq!(scene.resource_stats().block_scroll_port_count, 1);
        let resources = scene.resource_stats();
        let memory = scene.memory_stats();
        assert_eq!(
            memory.block_scroll_port_capacity_bytes,
            scene
                .resource_stats()
                .block_scroll_port_capacity
                .saturating_mul(std::mem::size_of::<SceneBlockScrollPort>())
        );
        assert_eq!(
            memory.block_scroll_offset_support_capacity_bytes,
            resources.block_scroll_offset_support_capacity_bytes
        );
        assert_eq!(
            memory.clip_context_child_capacity_bytes,
            resources.clip_context_child_capacity_bytes
        );
        assert_eq!(
            resources.block_scroll_offset_support_capacity_bytes,
            scene
                .block_scroll_offset_supported
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>())
        );
        assert_eq!(
            resources.clip_context_child_capacity_bytes,
            scene
                .clip_context_has_child
                .capacity()
                .saturating_mul(std::mem::size_of::<bool>())
        );
        assert!(memory.accounted_bytes() >= memory.block_scroll_port_capacity_bytes);

        let next_generation = scene.replace(&DisplayList::default());
        assert!(next_generation > first_generation);
        assert!(scene.block_scroll_ports().is_empty());
    }

    #[test]
    fn scene_retains_opacity_groups_outline_mappings_and_memory_accounting() {
        let document = parse(
            "<div style='opacity:.5;outline:1px solid red'><div style='opacity:.25;overflow:hidden;outline:2px solid blue'><a href='/target'>linked</a></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        assert_eq!(display.opacity_groups.len(), 2);
        assert!(!display.opacity_outline_commands.is_empty());

        let mut scene = Scene::default();
        scene.replace(&display);
        assert_eq!(scene.opacity_groups(), display.opacity_groups);
        assert_eq!(
            scene.opacity_outline_commands(),
            display.opacity_outline_commands
        );
        assert_eq!(scene.resource_stats().opacity_group_count, 2);
        assert_eq!(
            scene.resource_stats().opacity_outline_command_count,
            display.opacity_outline_commands.len()
        );
        let memory = scene.memory_stats();
        assert_eq!(
            memory.opacity_group_capacity_bytes,
            scene
                .resource_stats()
                .opacity_group_capacity
                .saturating_mul(std::mem::size_of::<PaintOpacityGroup>())
        );
        assert_eq!(
            memory.opacity_outline_command_capacity_bytes,
            scene
                .resource_stats()
                .opacity_outline_command_capacity
                .saturating_mul(std::mem::size_of::<PaintOpacityOutlineCommand>())
        );
        assert!(memory.accounted_bytes() >= memory.opacity_group_capacity_bytes);
        assert!(memory.accounted_bytes() >= memory.opacity_outline_command_capacity_bytes);

        scene.replace(&DisplayList::default());
        assert!(scene.opacity_groups().is_empty());
        assert!(scene.opacity_outline_commands().is_empty());
    }

    #[test]
    fn absolute_positioned_text_remains_the_topmost_hit_target() {
        let document = parse(include_str!(
            "../../../tests/fixtures/absolute-position.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let target = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("move"))
            .unwrap();
        let point = Point::new(target.rect.origin.x + 4.0, target.rect.origin.y + 3.0);
        let display = build_display_list(&layout);
        let mut scene = Scene::default();
        scene.replace(&display);

        assert_eq!(
            scene.hit_test_topmost(point, Point::default()),
            Some(SceneHit::Text(target.node))
        );
    }

    #[test]
    fn fixed_text_stays_topmost_and_hit_testable_after_page_scroll() {
        let document = parse(
            "<a id='fixed' href='/fixed' style='display:block;position:fixed;left:10%;top:25%;width:40px;height:20px'>fixed</a><a id='page' href='/page' style='display:block;position:absolute;left:10px;top:110px;width:40px;height:20px'>page</a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 80.0), &FixedMeasurer).unwrap();
        let fixed_text = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("fixed"))
            .unwrap();
        let page_text = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("page"))
            .unwrap();
        let fixed_node = fixed_text.node;
        let page_node = page_text.node;
        let point = Point::new(
            fixed_text.rect.origin.x + 2.0,
            fixed_text.rect.origin.y + 2.0,
        );
        let display = build_display_list(&layout);
        assert!(display.viewport_fixed_hit_test_start.is_some());
        assert!(
            acro_paint::viewport_fixed_start(&display.commands)
                .unwrap()
                .is_some()
        );
        let mut scene = Scene::default();
        scene.replace(&display);

        assert!(scene.is_viewport_fixed_node(fixed_node));
        assert!(!scene.is_viewport_fixed_node(page_node));
        assert_eq!(
            scene
                .hit_test_text_region_with_point(point, Point::new(0.0, 100.0))
                .map(|(region, _, fixed)| (region.node, fixed)),
            Some((fixed_node, true))
        );
        assert_eq!(
            scene.hit_test_topmost(point, Point::new(0.0, 100.0)),
            Some(SceneHit::Text(fixed_node))
        );
        assert_eq!(
            scene
                .hit_test_link_region(point, Point::new(0.0, 100.0))
                .map(|region| region.target.as_ref()),
            Some("/fixed")
        );
    }

    #[test]
    fn right_bottom_absolute_text_keeps_paint_and_hit_order_aligned() {
        let document = parse(
            "<div style='position:relative;width:40px;height:12px'><div style='position:absolute;left:0;top:0;width:40px;height:12px'>back</div><div style='position:absolute;right:0;bottom:0;width:40px;height:12px'>move</div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let target = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("move"))
            .unwrap();
        let point = Point::new(target.rect.origin.x + 4.0, target.rect.origin.y + 3.0);
        let display = build_display_list(&layout);
        let mut scene = Scene::default();
        scene.replace(&display);

        assert_eq!(target.rect.origin, Point::new(0.0, 0.0));
        assert_eq!(
            scene.hit_test_topmost(point, Point::default()),
            Some(SceneHit::Text(target.node))
        );
    }

    #[test]
    fn overconstrained_absolute_text_uses_left_top_for_paint_and_hit_order() {
        let document = parse(
            "<div style='position:relative;width:40px;height:12px'><div style='position:absolute;left:0;top:0;width:40px;height:12px'>back</div><div style='position:absolute;left:0;right:5px;top:0;bottom:3px;width:40px;height:12px'>move</div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let target = layout
            .text
            .iter()
            .find(|fragment| layout.text_sources.source(fragment.source) == Some("move"))
            .unwrap();
        let point = Point::new(target.rect.origin.x + 4.0, target.rect.origin.y + 3.0);
        let display = build_display_list(&layout);
        let mut scene = Scene::default();
        scene.replace(&display);

        assert_eq!(target.rect.origin, Point::new(0.0, 0.0));
        assert_eq!(
            scene.hit_test_topmost(point, Point::default()),
            Some(SceneHit::Text(target.node))
        );
    }

    #[test]
    fn scene_rejects_block_scroll_owner_hit_items_for_other_targets() {
        let document = parse(
            "<div style='width:40px;height:20px;overflow-y:auto'><div style='height:60px'><a href='/target'>linked content</a></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let port = display.block_scroll_ports.first().unwrap();
        let owner_index = port.owner_hit_test_item.unwrap();
        assert!(matches!(
            display.hit_test_items.get(owner_index),
            Some(HitTestItem::Box { node, .. }) if *node == port.node
        ));

        let other_box_index = display
            .hit_test_items
            .iter()
            .position(|item| matches!(item, HitTestItem::Box { node, .. } if *node != port.node))
            .unwrap();
        let text_index = display
            .hit_test_items
            .iter()
            .position(|item| matches!(item, HitTestItem::Text { .. }))
            .unwrap();

        for invalid_owner_index in [other_box_index, text_index] {
            let mut malformed = display.clone();
            malformed.block_scroll_ports[0].owner_hit_test_item = Some(invalid_owner_index);
            let mut scene = Scene::default();
            scene.replace(&malformed);

            assert!(scene.block_scroll_ports().is_empty());
        }
    }

    #[test]
    fn scene_rejects_invalid_horizontal_block_scroll_ranges() {
        let document = parse(
            "<div style='width:40px;height:20px;overflow-x:auto'><div style='width:80px;height:40px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        assert_eq!(display.block_scroll_ports.len(), 1);

        for invalid_range in [f32::NAN, -1.0] {
            let mut malformed = display.clone();
            malformed.block_scroll_ports[0].max_scroll_x = invalid_range;
            let mut scene = Scene::default();
            scene.replace(&malformed);
            assert!(scene.block_scroll_ports().is_empty());
        }
    }

    #[test]
    fn block_scroll_offsets_move_descendant_hits_with_a_fixed_scrollport_clip() {
        let document = parse(
            "<div style='width:80px;height:20px;overflow-y:auto'><div style='height:40px'></div><a href='/visible'>first visible link</a><br><a href='/clipped'>second clipped link</a></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let mut scene = Scene::default();
        let generation = scene.replace(&display);
        let port = scene.block_scroll_ports()[0];
        let visible_link = scene.link_hit_regions()[0].clone();
        let clipped_link = scene.link_hit_regions()[1].clone();
        let visible_center = Point::new(
            visible_link.rect.origin.x + visible_link.rect.size.width * 0.5,
            visible_link.rect.origin.y + visible_link.rect.size.height * 0.5,
        );
        let clipped_center = Point::new(
            clipped_link.rect.origin.x + clipped_link.rect.size.width * 0.5,
            clipped_link.rect.origin.y + clipped_link.rect.size.height * 0.5,
        );
        let outside_point = Point::new(
            clipped_center.x,
            port.viewport_rect.origin.y + port.viewport_rect.size.height + 1.0,
        );
        let offset_y = clipped_center.y - outside_point.y;
        let visible_point = Point::new(visible_center.x, visible_center.y - offset_y);
        assert!(offset_y > 0.0 && offset_y <= port.max_scroll_y);
        assert!(port.viewport_rect.contains(visible_point));
        assert!(
            scene
                .hit_test_link_region(visible_center, Point::default())
                .is_none(),
            "offscreen scrollport content must remain clipped before scrolling"
        );

        assert!(scene.set_block_scroll_offset(generation, port.port_index, offset_y));
        assert_eq!(scene.block_scroll_ports()[0].scroll_offset_y, offset_y);
        assert_eq!(
            scene
                .hit_test_link_region(visible_point, Point::default())
                .map(|region| region.target.as_ref()),
            Some("/visible")
        );
        assert!(matches!(
            scene.hit_test_topmost(visible_point, Point::default()),
            Some(SceneHit::Text(_))
        ));
        assert!(
            scene
                .hit_test_link_region(outside_point, Point::default())
                .is_none(),
            "scrollport clip must stay fixed while descendant geometry moves"
        );
        assert!(
            scene
                .hit_test_link_region(visible_center, Point::default())
                .is_none(),
            "the link must no longer hit its original document position"
        );

        let old_revision = scene.block_scroll_offset_revision();
        assert!(!scene.set_block_scroll_offset(generation, port.port_index, f32::NAN));
        assert!(!scene.set_block_scroll_offset(generation, port.port_index, f32::INFINITY));
        assert!(scene.set_block_scroll_offset(
            generation,
            port.port_index,
            port.max_scroll_y + 100.0,
        ));
        assert_eq!(
            scene.block_scroll_ports()[0].scroll_offset_y,
            port.max_scroll_y
        );
        assert!(scene.block_scroll_offset_revision() > old_revision);

        let next_generation = scene.replace(&display);
        assert!(!scene.set_block_scroll_offset(generation, port.port_index, offset_y,));
        assert_eq!(scene.generation(), next_generation);
        assert_eq!(scene.block_scroll_ports()[0].scroll_offset_y, 0.0);
    }

    #[test]
    fn block_scroll_offsets_reject_nested_ports_and_descendant_overflow_clips() {
        for source in [
            "<div style='height:20px;overflow-y:auto'><div style='height:20px;overflow-y:auto'><div style='height:60px'></div></div></div>",
            "<div style='height:20px;overflow-y:auto'><div style='height:60px;overflow:hidden'><div style='height:40px'></div></div></div>",
        ] {
            let document = parse(source).unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer)
                    .unwrap();
            let display = build_display_list(&layout);
            let mut scene = Scene::default();
            let generation = scene.replace(&display);

            assert!(!scene.block_scroll_ports().is_empty());
            let ports = scene.block_scroll_ports().to_vec();
            for port in ports {
                assert!(
                    !scene.set_block_scroll_offset(generation, port.port_index, 1.0),
                    "unexpectedly active port for {source}: {port:?}; clips={:?}",
                    scene.clip_contexts
                );
                assert_eq!(
                    scene.block_scroll_ports()[port.port_index as usize].scroll_offset_y,
                    0.0
                );
            }
        }
    }

    #[test]
    fn horizontal_block_scroll_moves_descendant_hits_inside_a_fixed_scrollport_clip() {
        let document = parse(
            "<div style='width:80px;height:20px;overflow:auto'><div style='height:40px;white-space:nowrap'>prefix text long enough to overflow well beyond the scrollport <a href='/target'>target link</a></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        let mut scene = Scene::default();
        let generation = scene.replace(&display);
        let port = scene.block_scroll_ports()[0];
        let target = scene.link_hit_regions()[0].clone();
        let target_center = Point::new(
            target.rect.origin.x + target.rect.size.width * 0.5,
            target.rect.origin.y + target.rect.size.height * 0.5,
        );
        let viewport_right = port.viewport_rect.origin.x + port.viewport_rect.size.width;
        assert!(target.rect.origin.x > viewport_right);

        let offset_x = target_center.x - (viewport_right - 1.0);
        let visible_point = Point::new(target_center.x - offset_x, target_center.y);
        assert!(offset_x > 0.0 && offset_x <= port.max_scroll_x);
        assert!(port.viewport_rect.contains(visible_point));
        assert!(
            scene
                .hit_test_link_region(visible_point, Point::default())
                .is_none(),
            "unscrolled offscreen content must remain outside the fixed clip"
        );

        assert!(scene.set_block_scroll_offsets(generation, port.port_index, offset_x, 0.0,));
        assert_eq!(scene.block_scroll_ports()[0].scroll_offset_x, offset_x);
        assert_eq!(
            scene
                .hit_test_link_region(visible_point, Point::default())
                .map(|region| region.target.as_ref()),
            Some("/target")
        );
        let outside_point = Point::new(viewport_right + 1.0, visible_point.y);
        assert!(
            scene
                .hit_test_link_region(outside_point, Point::default())
                .is_none()
        );

        assert!(scene.set_block_scroll_offset(generation, port.port_index, port.max_scroll_y,));
        assert_eq!(scene.block_scroll_ports()[0].scroll_offset_x, offset_x);
        assert_eq!(
            scene.block_scroll_ports()[0].scroll_offset_y,
            port.max_scroll_y
        );
        assert!(!scene.set_block_scroll_offsets(generation, port.port_index, f32::NAN, 0.0,));
        assert!(scene.set_block_scroll_offsets(
            generation,
            port.port_index,
            port.max_scroll_x + 1.0,
            port.max_scroll_y + 1.0,
        ));
        assert_eq!(
            scene.block_scroll_ports()[0].scroll_offset_x,
            port.max_scroll_x
        );
        assert_eq!(
            scene.block_scroll_ports()[0].scroll_offset_y,
            port.max_scroll_y
        );
    }

    #[test]
    fn focused_input_hit_region_obeys_topmost_box_and_clip_order() {
        let document = parse(
            "<div id='cover'></div><input id='field' value='ab' style='pointer-events:none'>",
        )
        .unwrap();
        let input = document
            .node_ids()
            .find(|&node| document.text_input_caret_offset(node).is_some())
            .unwrap();
        let cover = document
            .node_ids()
            .find(|&node| {
                document
                    .get_element_attribute_value(node, "id")
                    .ok()
                    .flatten()
                    .as_deref()
                    == Some("cover")
            })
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
        let region = layout.text_input_hit_fragment.as_ref().unwrap();
        let point = Point::new(
            region.rect.origin.x + region.rect.size.width * 0.5,
            region.rect.origin.y + region.rect.size.height * 0.5,
        );
        let mut display_list = build_display_list(&layout);
        let mut scene = Scene::default();
        scene.replace(&display_list);

        assert_eq!(
            scene
                .hit_test_text_input_region(point, Point::default())
                .map(|hit| hit.node),
            Some(input)
        );
        assert_ne!(
            scene.hit_test_topmost(point, Point::default()),
            Some(SceneHit::Box(input))
        );
        assert!(
            scene
                .hit_test_text_region(point, Point::default())
                .is_none()
        );
        assert!(
            scene
                .copy_text_nodes()
                .iter()
                .all(|node| { scene.text_source(node.source) != Some("ab") })
        );

        display_list.hit_test_items.push(HitTestItem::Box {
            node: cover,
            rect: region.rect,
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            border_radii: [CornerRadius::default(); 4],
            border_radius_corners: CornerMask::ALL,
            cursor: Cursor::Default,
            pointer_enabled: true,
        });
        scene.replace(&display_list);
        assert!(
            scene
                .hit_test_text_input_region(point, Point::default())
                .is_none()
        );

        let mut clipped = build_display_list(&layout);
        let visible_clip = Rect::new(
            region.rect.origin.x,
            region.rect.origin.y,
            region.rect.size.width * 0.5,
            region.rect.size.height,
        );
        for item in &mut clipped.hit_test_items {
            if let HitTestItem::Box {
                node, clip_rect, ..
            } = item
            {
                if *node == input {
                    *clip_rect = Some(AxisClip::both(visible_clip));
                }
            }
        }
        scene.replace(&clipped);
        let visible_point = Point::new(
            region.rect.origin.x + region.rect.size.width * 0.25,
            point.y,
        );
        let clipped_point = Point::new(
            region.rect.origin.x + region.rect.size.width * 0.75,
            point.y,
        );
        assert!(
            scene
                .hit_test_text_input_region(visible_point, Point::default())
                .is_some()
        );
        assert!(
            scene
                .hit_test_text_input_region(clipped_point, Point::default())
                .is_none()
        );
    }

    #[test]
    fn textarea_scroll_hit_testing_uses_topmost_pointer_box_and_clip() {
        let textarea = NodeId::from_index(1).unwrap();
        let cover = NodeId::from_index(2).unwrap();
        let rect = Rect::new(10.0, 20.0, 100.0, 50.0);
        let region = TextareaScrollHitRegion {
            node: textarea,
            box_index: 0,
            content_rect: rect,
            visible_line_count: 2,
            total_visual_line_count: 8,
            total_visual_line_count_is_exact: true,
            content_width: 100.0,
            line_height: 16.0,
        };
        let mut display = DisplayList {
            textarea_scroll_hit_regions: vec![region],
            hit_test_items: vec![
                HitTestItem::Box {
                    node: textarea,
                    rect,
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    border_radii: [CornerRadius::default(); 4],
                    border_radius_corners: CornerMask::ALL,
                    cursor: Cursor::Text,
                    pointer_enabled: true,
                },
                HitTestItem::Box {
                    node: cover,
                    rect,
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    border_radii: [CornerRadius::default(); 4],
                    border_radius_corners: CornerMask::ALL,
                    cursor: Cursor::Default,
                    pointer_enabled: true,
                },
            ],
            ..DisplayList::default()
        };
        let point = Point::new(30.0, 30.0);
        let mut scene = Scene::default();
        scene.replace(&display);

        assert!(
            scene
                .hit_test_textarea_scroll_region(point, Point::default())
                .is_none()
        );

        if let HitTestItem::Box {
            pointer_enabled, ..
        } = &mut display.hit_test_items[1]
        {
            *pointer_enabled = false;
        }
        scene.replace(&display);
        assert_eq!(
            scene.hit_test_textarea_scroll_region(point, Point::default()),
            Some(&region)
        );
        assert_eq!(scene.resource_stats().textarea_scroll_hit_region_count, 1);
        let stats = scene.memory_stats();
        assert_eq!(
            stats.textarea_scroll_hit_region_capacity_bytes,
            scene
                .resource_stats()
                .textarea_scroll_hit_region_capacity
                .saturating_mul(std::mem::size_of::<TextareaScrollHitRegion>())
        );
        assert!(stats.accounted_bytes() >= stats.textarea_scroll_hit_region_capacity_bytes);

        if let HitTestItem::Box { clip_rect, .. } = &mut display.hit_test_items[0] {
            *clip_rect = Some(AxisClip::both(Rect::new(10.0, 20.0, 40.0, 50.0)));
        }
        scene.replace(&display);
        assert!(
            scene
                .hit_test_textarea_scroll_region(Point::new(80.0, 30.0), Point::default())
                .is_none()
        );
    }

    #[test]
    fn pointer_events_none_falls_through_and_keeps_selection_and_auto_descendants() {
        let document = parse(
            "<a id='under' href='/under' style='display:block;width:80px;height:50px'>under link</a><div id='cover' style='position:relative;top:-50px;width:80px;height:50px;pointer-events:none;cursor:wait'>overlay text<span id='child' style='display:block;width:20px;height:16px;pointer-events:auto;cursor:crosshair'></span></div>",
        )
        .unwrap();
        let node_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&node| {
                    document
                        .get_element_attribute_value(node, "id")
                        .ok()
                        .flatten()
                        .as_deref()
                        == Some(target)
                })
                .unwrap()
        };
        let cover = node_with_id("cover");
        let child = node_with_id("child");
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let child_rect = layout
            .boxes
            .iter()
            .find(|fragment| fragment.node == child)
            .unwrap()
            .rect;
        let mut scene = Scene::default();
        scene.replace(&build_display_list(&layout));
        let overlay_text = scene
            .text_hit_regions()
            .iter()
            .find(|region| scene.text_source(region.source) == Some("overlay text"))
            .unwrap();
        let under_text = scene
            .text_hit_regions()
            .iter()
            .find(|region| scene.text_source(region.source) == Some("under link"))
            .unwrap();
        let text_point = Point::new(
            overlay_text.rect.origin.x + 4.0,
            overlay_text.rect.origin.y + overlay_text.rect.size.height * 0.5,
        );

        assert_eq!(
            styles.get(cover).pointer_events,
            acro_style::PointerEvents::None
        );
        assert_eq!(
            styles.get(child).pointer_events,
            acro_style::PointerEvents::Auto
        );
        assert_eq!(
            scene.hit_test_link(text_point, Point::default()),
            Some("/under")
        );
        assert_eq!(
            scene.hit_test_cursor(text_point, Point::default()),
            Cursor::Pointer
        );
        assert_eq!(
            scene.hit_test_topmost(text_point, Point::default()),
            Some(SceneHit::Text(under_text.node))
        );
        assert_eq!(
            scene
                .hit_test_text_region(text_point, Point::default())
                .map(|region| region.node),
            Some(overlay_text.node)
        );
        let child_point = Point::new(
            child_rect.origin.x + child_rect.size.width * 0.5,
            child_rect.origin.y + child_rect.size.height * 0.5,
        );
        assert_eq!(
            scene.hit_test_topmost(child_point, Point::default()),
            Some(SceneHit::Box(child))
        );
        assert_eq!(
            scene.hit_test_cursor(child_point, Point::default()),
            Cursor::Crosshair
        );

        let image_node = NodeId::from_index(99).unwrap();
        let image_rect = Rect::new(200.0, 200.0, 12.0, 10.0);
        let image = ImageHitRegion {
            node: image_node,
            resource: None,
            alt_text: None,
            rect: image_rect,
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            cursor: Cursor::Auto,
        };
        let mut image_scene = Scene::default();
        image_scene.replace(&DisplayList {
            image_hit_regions: vec![image],
            hit_test_items: vec![HitTestItem::Image {
                region_index: 0,
                link_region_index: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                pointer_enabled: false,
            }],
            ..DisplayList::default()
        });
        let image_point = Point::new(205.0, 205.0);
        assert_eq!(
            image_scene
                .hit_test_image_region(image_point, Point::default())
                .map(|region| region.node),
            Some(image_node)
        );
        assert_eq!(
            image_scene
                .hit_test_pointer_image_region(image_point, Point::default())
                .map(|region| region.node),
            None
        );
    }

    #[test]
    fn repeated_equal_scene_replacements_keep_retained_capacities_stable() {
        let display_list = DisplayList {
            commands: vec![
                acro_paint::DisplayCommand::ClearCanvas {
                    color: acro_style::Color::WHITE,
                },
                acro_paint::DisplayCommand::FillRect {
                    rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                    color: acro_style::Color::BLACK,
                },
            ],
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(0).unwrap(),
                rect: Rect::new(1.0, 1.0, 4.0, 4.0),
                clip_rect: None,
                target: Arc::from("/same"),
            }],
            hit_test_items: vec![HitTestItem::Box {
                node: NodeId::from_index(0).unwrap(),
                rect: Rect::new(1.0, 1.0, 4.0, 4.0),
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                border_radii: [CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Auto,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        };
        let mut scene = Scene::default();
        let mut expected = None;

        for _ in 0..32 {
            scene.replace(&display_list);
            let stats = scene.resource_stats();
            assert_eq!(stats.hit_test_item_count, 1);
            assert!(stats.hit_test_item_capacity >= stats.hit_test_item_count);
            if let Some(expected) = expected {
                assert_eq!(stats, expected);
            } else {
                expected = Some(stats);
            }
        }
    }

    #[test]
    fn link_hit_testing_uses_logical_document_coordinates_and_replaces_regions() {
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(0).unwrap(),
                rect: Rect::new(10.0, 20.0, 40.0, 16.0),
                clip_rect: None,
                target: Arc::from("/local"),
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_link(Point::new(15.0, 10.0), Point::new(0.0, 10.0)),
            Some("/local")
        );
        assert_eq!(
            scene.hit_test_link(Point::new(50.0, 10.0), Point::new(0.0, 10.0)),
            None
        );

        scene.replace(&DisplayList::default());
        assert!(scene.link_hit_regions().is_empty());
    }

    #[test]
    fn link_hit_testing_keeps_inline_box_gaps_clickable() {
        let target_node = NodeId::from_index(1).unwrap();
        let link_rect = Rect::new(10.0, 20.0, 72.0, 16.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node,
                rect: link_rect,
                clip_rect: None,
                target: Arc::from("/inline"),
            }],
            hit_test_items: vec![HitTestItem::Box {
                node: target_node,
                rect: link_rect,
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                border_radii: [CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_link(Point::new(46.0, 24.0), Point::default()),
            Some("/inline")
        );
        let (link, cursor) =
            scene.hit_test_link_and_cursor(Point::new(46.0, 24.0), Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/inline"));
        assert_eq!(cursor, Cursor::Pointer);
    }

    #[test]
    fn rounded_box_hit_testing_uses_the_painted_corner_shape() {
        let target = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            hit_test_items: vec![HitTestItem::Box {
                node: target,
                rect,
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                border_radii: [CornerRadius::new(10.0, 10.0); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_topmost(Point::new(30.0, 30.0), Point::default()),
            Some(SceneHit::Box(target))
        );
        assert_ne!(
            scene.hit_test_topmost(Point::new(11.0, 21.0), Point::default()),
            Some(SceneHit::Box(target))
        );
        assert_eq!(
            scene.hit_test_cursor(Point::new(11.0, 21.0), Point::default()),
            Cursor::Default
        );
    }

    #[test]
    fn rounded_box_hit_testing_uses_independent_corner_radii() {
        let target = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            hit_test_items: vec![HitTestItem::Box {
                node: target,
                rect: Rect::new(10.0, 20.0, 40.0, 20.0),
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                border_radii: [
                    CornerRadius::new(10.0, 10.0),
                    CornerRadius::default(),
                    CornerRadius::new(4.0, 4.0),
                    CornerRadius::new(6.0, 6.0),
                ],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_topmost(Point::new(30.0, 30.0), Point::default()),
            Some(SceneHit::Box(target))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(49.0, 21.0), Point::default()),
            Some(SceneHit::Box(target))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(11.0, 21.0), Point::default()),
            None
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(49.0, 39.0), Point::default()),
            None
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(11.0, 39.0), Point::default()),
            None
        );
    }

    #[test]
    fn rounded_overflow_hit_testing_checks_the_full_parent_clip_chain() {
        let target = NodeId::from_index(1).unwrap();
        let rect = Rect::new(0.0, 0.0, 40.0, 40.0);
        let display_list = DisplayList {
            clip_contexts: vec![
                ClipContext {
                    start_order: 0,
                    end_order: 2,
                    source_box_index: 0,
                    shape: RoundedRect::uniform(rect, 20.0),
                    axes: acro_geometry::ClipAxes::BOTH,
                    rounded: true,
                    parent_clip: None,
                    depth: 1,
                },
                ClipContext {
                    start_order: 1,
                    end_order: 2,
                    source_box_index: 1,
                    shape: RoundedRect::uniform(rect, 0.0),
                    axes: acro_geometry::ClipAxes::BOTH,
                    rounded: true,
                    parent_clip: Some(0),
                    depth: 2,
                },
            ],
            hit_test_items: vec![HitTestItem::Box {
                node: target,
                rect,
                clip_rect: None,
                clip_context_id: 1,
                border_radii: [CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        };
        let mut scene = Scene::default();
        scene.replace(&display_list);

        assert_eq!(scene.clip_contexts(), display_list.clip_contexts);
        assert_eq!(scene.resource_stats().clip_context_count, 2);
        assert_eq!(
            scene.hit_test_topmost(Point::new(20.0, 20.0), Point::default()),
            Some(SceneHit::Box(target))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(2.0, 2.0), Point::default()),
            None
        );

        let mut text_sources = acro_text::TextResourcesBuilder::default();
        let source = text_sources.push("linked").unwrap();
        let mut text_display_list = display_list.clone();
        text_display_list.text_sources = text_sources.finish();
        text_display_list.text_hit_regions = vec![TextHitRegion {
            node: target,
            source,
            range: acro_layout::TextRange { start: 0, len: 6 },
            rendered_range: acro_layout::TextRange { start: 0, len: 6 },
            shaped_text: None,
            letter_spacing: 0.0,
            trailing_spacing: 0.0,
            collapsed_spacing: 0.0,
            leading_collapsed_spacing: 0.0,
            direction: acro_text::TextDirection::LeftToRight,
            rect,
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            cursor: Cursor::Pointer,
            selection_enabled: true,
        }];
        text_display_list.link_hit_regions = vec![LinkHitRegion {
            target_node: target,
            rect,
            clip_rect: None,
            target: Arc::from("/clipped"),
        }];
        text_display_list.hit_test_items = vec![HitTestItem::Text {
            region_index: 0,
            link_region_index: Some(0),
            clip_context_id: 1,
            pointer_enabled: true,
        }];
        scene.replace(&text_display_list);
        assert_eq!(
            scene.hit_test_text_region(Point::new(20.0, 20.0), Point::default()),
            text_display_list.text_hit_regions.first()
        );
        assert_eq!(
            scene.hit_test_link(Point::new(20.0, 20.0), Point::default()),
            Some("/clipped")
        );
        assert_eq!(
            scene.hit_test_text_region(Point::new(2.0, 2.0), Point::default()),
            None
        );
        assert_eq!(
            scene.hit_test_link(Point::new(2.0, 2.0), Point::default()),
            None
        );

        let mut image_display_list = display_list;
        image_display_list.image_hit_regions = vec![ImageHitRegion {
            node: target,
            resource: None,
            alt_text: None,
            rect,
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            cursor: Cursor::Pointer,
        }];
        image_display_list.hit_test_items = vec![HitTestItem::Image {
            region_index: 0,
            link_region_index: None,
            clip_context_id: 1,
            pointer_enabled: true,
        }];
        scene.replace(&image_display_list);
        assert_eq!(
            scene
                .hit_test_image_region(Point::new(20.0, 20.0), Point::default())
                .map(|region| region.node),
            Some(target)
        );
        assert!(
            scene
                .hit_test_image_region(Point::new(2.0, 2.0), Point::default())
                .is_none()
        );
    }

    #[test]
    fn hit_testing_keeps_unselected_inline_fragment_corners_square() {
        let target = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            hit_test_items: vec![HitTestItem::Box {
                node: target,
                rect,
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                border_radii: [CornerRadius::new(10.0, 10.0); 4],
                border_radius_corners: CornerMask::new(true, false, false, true),
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_ne!(
            scene.hit_test_topmost(Point::new(11.0, 21.0), Point::default()),
            Some(SceneHit::Box(target))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(49.0, 21.0), Point::default()),
            Some(SceneHit::Box(target))
        );
    }

    #[test]
    fn elliptical_hit_testing_uses_horizontal_and_vertical_corner_radii() {
        let target = NodeId::from_index(1).unwrap();
        let rect = Rect::new(0.0, 0.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            hit_test_items: vec![HitTestItem::Box {
                node: target,
                rect,
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                border_radii: [
                    CornerRadius::new(20.0, 5.0),
                    CornerRadius::default(),
                    CornerRadius::default(),
                    CornerRadius::default(),
                ],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_topmost(Point::new(1.0, 1.0), Point::default()),
            None
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(5.0, 2.0), Point::default()),
            Some(SceneHit::Box(target))
        );
    }

    #[test]
    fn overflow_clips_link_and_text_hits_to_the_visible_padding_box() {
        let target_node = NodeId::from_index(1).unwrap();
        let mut text_sources = acro_text::TextResourcesBuilder::default();
        let source = text_sources.push("clipped link").unwrap();
        let visible_clip = acro_geometry::Rect::new(10.0, 20.0, 20.0, 16.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            text_sources: text_sources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: target_node,
                source,
                range: acro_layout::TextRange { start: 0, len: 12 },
                rendered_range: acro_layout::TextRange { start: 0, len: 12 },
                shaped_text: None,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
                rect: acro_geometry::Rect::new(10.0, 20.0, 60.0, 16.0),
                clip_rect: Some(AxisClip::both(visible_clip)),
                clip_context_id: NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Pointer,
                selection_enabled: true,
            }],
            link_hit_regions: vec![LinkHitRegion {
                target_node,
                rect: acro_geometry::Rect::new(10.0, 20.0, 60.0, 16.0),
                clip_rect: Some(AxisClip::both(visible_clip)),
                target: Arc::from("/clipped"),
            }],
            hit_test_items: vec![HitTestItem::Text {
                region_index: 0,
                link_region_index: Some(0),
                clip_context_id: NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_link(Point::new(25.0, 24.0), Point::default()),
            Some("/clipped")
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(35.0, 24.0), Point::default()),
            None
        );
        assert_eq!(
            scene.hit_test_text_region(Point::new(35.0, 24.0), Point::default()),
            None
        );
    }

    #[test]
    fn auto_and_scroll_overflow_clip_link_hits_to_the_scrollport() {
        for overflow in ["auto", "scroll"] {
            let document = parse(&format!(
                "<div id='scroll' style='width:20px;height:16px;overflow-y:{overflow}'><a href='/target' style='white-space:pre'>long-scrollport-link</a></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);
            let layout =
                layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer)
                    .unwrap();
            let display = build_display_list(&layout);
            let link = display
                .link_hit_regions
                .iter()
                .find(|region| region.target.as_ref() == "/target")
                .unwrap();
            let clip = display.clip_contexts.first().unwrap().shape.rect;
            let link_y = link.rect.origin.y + link.rect.size.height * 0.5;
            let visible_point = Point::new(clip.origin.x + 1.0, link_y);
            let clipped_point = Point::new(clip.origin.x + clip.size.width + 1.0, link_y);
            let mut scene = Scene::default();
            scene.replace(&display);

            assert!(link.rect.origin.x + link.rect.size.width > clipped_point.x);
            assert_eq!(
                scene.hit_test_link(visible_point, Point::default()),
                Some("/target")
            );
            assert_eq!(scene.hit_test_link(clipped_point, Point::default()), None);
        }
    }

    #[test]
    fn one_axis_clip_hit_testing_ignores_the_visible_axis_and_rounded_corners() {
        let target_node = NodeId::from_index(1).unwrap();
        let clip_rect = Rect::new(10.0, 20.0, 20.0, 20.0);
        let mut text_sources = acro_text::TextResourcesBuilder::default();
        let source = text_sources.push("clipped link").unwrap();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            clip_contexts: vec![ClipContext {
                start_order: 0,
                end_order: 1,
                source_box_index: 0,
                shape: RoundedRect::uniform(clip_rect, 10.0),
                axes: acro_geometry::ClipAxes::X,
                rounded: false,
                parent_clip: None,
                depth: 1,
            }],
            text_sources: text_sources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: target_node,
                source,
                range: acro_layout::TextRange { start: 0, len: 12 },
                rendered_range: acro_layout::TextRange { start: 0, len: 12 },
                shaped_text: None,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
                rect: Rect::new(10.0, 0.0, 20.0, 100.0),
                clip_rect: Some(AxisClip::new(clip_rect, acro_geometry::ClipAxes::X)),
                clip_context_id: 0,
                cursor: Cursor::Pointer,
                selection_enabled: true,
            }],
            link_hit_regions: vec![LinkHitRegion {
                target_node,
                rect: Rect::new(10.0, 0.0, 20.0, 100.0),
                clip_rect: Some(AxisClip::new(clip_rect, acro_geometry::ClipAxes::X)),
                target: Arc::from("/axis-clipped"),
            }],
            hit_test_items: vec![HitTestItem::Text {
                region_index: 0,
                link_region_index: Some(0),
                clip_context_id: 0,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.hit_test_link(Point::new(10.1, 20.1), Point::default()),
            Some("/axis-clipped")
        );
        assert_eq!(
            scene.hit_test_link(Point::new(20.0, 80.0), Point::default()),
            Some("/axis-clipped")
        );
        assert_eq!(
            scene.hit_test_link(Point::new(30.0, 30.0), Point::default()),
            None
        );
    }

    #[test]
    fn link_and_cursor_share_text_inline_gap_hit() {
        let mut text_sources = acro_text::TextResourcesBuilder::default();
        let source = text_sources.push("linked text").unwrap();
        let target_node = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            text_sources: text_sources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: target_node,
                source,
                range: acro_layout::TextRange { start: 0, len: 6 },
                rendered_range: acro_layout::TextRange { start: 0, len: 6 },
                shaped_text: None,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
                rect: Rect::new(10.0, 20.0, 24.0, 16.0),
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Pointer,
                selection_enabled: true,
            }],
            link_hit_regions: vec![LinkHitRegion {
                target_node,
                rect: Rect::new(10.0, 20.0, 72.0, 16.0),
                clip_rect: None,
                target: Arc::from("/inline"),
            }],
            hit_test_items: vec![HitTestItem::Text {
                region_index: 0,
                link_region_index: Some(0),
                clip_context_id: NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        let (link, cursor) =
            scene.hit_test_link_and_cursor(Point::new(46.0, 24.0), Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/inline"));
        assert_eq!(cursor, Cursor::Pointer);
        assert_eq!(
            scene.hit_test_topmost(Point::new(46.0, 24.0), Point::default()),
            Some(SceneHit::Text(target_node))
        );
        assert!(
            scene
                .hit_test_text_region(Point::new(46.0, 24.0), Point::default())
                .is_none()
        );
    }

    #[test]
    fn selection_overlay_updates_without_rebuilding_retained_page_content() {
        let mut scene = Scene::default();
        scene.replace(&DisplayList::default());
        let generation = scene.generation();
        let revision = scene.selection_overlay_revision();
        let selection = [Rect::new(2.0, 3.0, 12.0, 16.0)];

        assert!(scene.set_selection_rects(&selection));
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.selection_overlay_revision(), revision + 1);
        assert_eq!(scene.selection_rects(), selection);
        assert!(!scene.set_selection_rects(&selection));

        scene.replace(&DisplayList::default());
        assert!(scene.selection_rects().is_empty());
        assert_eq!(scene.generation().get(), generation.get() + 1);
        assert_eq!(scene.selection_overlay_revision(), revision + 2);
    }

    #[test]
    fn scrollbar_overlay_is_fixed_capacity_and_revisions_are_stable() {
        let mut scene = Scene::default();
        scene.replace(&DisplayList::default());
        let generation = scene.generation();
        let revision = scene.selection_overlay_revision();
        let overlays = [
            ScrollbarOverlayRect {
                rect: Rect::new(90.0, 10.0, 10.0, 100.0),
                color: Color::rgba(1, 2, 3, 4),
                clip_context_id: 7,
                scroll_port_index: None,
            },
            ScrollbarOverlayRect {
                rect: Rect::new(90.0, 12.0, 10.0, 30.0),
                color: Color::rgba(5, 6, 7, 8),
                clip_context_id: 7,
                scroll_port_index: Some(3),
            },
            ScrollbarOverlayRect {
                rect: Rect::new(0.0, 90.0, 100.0, 10.0),
                color: Color::rgba(9, 10, 11, 12),
                clip_context_id: 7,
                scroll_port_index: None,
            },
            ScrollbarOverlayRect {
                rect: Rect::new(10.0, 90.0, 30.0, 10.0),
                color: Color::rgba(13, 14, 15, 16),
                clip_context_id: 7,
                scroll_port_index: Some(3),
            },
            ScrollbarOverlayRect {
                rect: Rect::new(0.0, 120.0, 100.0, 10.0),
                color: Color::rgba(17, 18, 19, 20),
                clip_context_id: 7,
                scroll_port_index: None,
            },
            ScrollbarOverlayRect {
                rect: Rect::new(0.0, 0.0, 0.0, 10.0),
                color: Color::BLACK,
                clip_context_id: 0,
                scroll_port_index: None,
            },
        ];

        assert!(scene.set_scrollbar_overlays(overlays.into_iter()));
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.selection_overlay_revision(), revision + 1);
        assert_eq!(
            scene.scrollbar_overlays().collect::<Vec<_>>(),
            overlays[..MAX_SCROLLBAR_OVERLAYS]
        );
        assert_eq!(
            scene.resource_stats().scrollbar_overlay_count,
            MAX_SCROLLBAR_OVERLAYS
        );
        assert_eq!(
            scene.resource_stats().scrollbar_overlay_capacity,
            MAX_SCROLLBAR_OVERLAYS
        );
        assert!(!scene.set_scrollbar_overlays(overlays[..MAX_SCROLLBAR_OVERLAYS].iter().copied()));

        scene.replace(&DisplayList::default());
        assert_eq!(scene.generation().get(), generation.get() + 1);
        assert_eq!(scene.selection_overlay_revision(), revision + 2);
        assert!(scene.scrollbar_overlays().next().is_none());
    }

    #[test]
    fn selection_overlay_appends_focus_outline_without_losing_selection() {
        let mut scene = Scene::default();
        let selection = [Rect::new(2.0, 3.0, 12.0, 16.0)];
        let focus_outline = [
            Rect::new(1.0, 1.0, 20.0, 2.0),
            Rect::new(1.0, 19.0, 20.0, 2.0),
            Rect::new(1.0, 3.0, 2.0, 16.0),
            Rect::new(19.0, 3.0, 2.0, 16.0),
        ];
        let combined = [
            selection[0],
            focus_outline[0],
            focus_outline[1],
            focus_outline[2],
            focus_outline[3],
        ];

        assert!(scene.set_selection_rects_with_additional(&selection, &focus_outline));
        assert_eq!(scene.selection_rects(), combined);
        assert!(!scene.set_selection_rects_with_additional(&selection, &focus_outline));
    }

    #[test]
    fn selection_overlay_preserves_clip_context_ids() {
        let mut scene = Scene::default();
        let rect = Rect::new(4.0, 6.0, 8.0, 10.0);
        let overlay = OverlayRect {
            rect,
            clip_context_id: 3,
            viewport_fixed: false,
        };

        assert!(scene.set_selection_overlays(std::iter::once(overlay)));
        assert_eq!(scene.selection_rects(), [rect]);
        assert_eq!(scene.selection_overlays().collect::<Vec<_>>(), [overlay]);
        assert!(!scene.set_selection_overlays(std::iter::once(overlay)));

        let changed_clip = OverlayRect {
            clip_context_id: 4,
            ..overlay
        };
        assert!(scene.set_selection_overlays(std::iter::once(changed_clip)));
        assert_eq!(
            scene.selection_overlays().collect::<Vec<_>>(),
            [changed_clip]
        );
    }

    #[test]
    fn node_clip_context_resolves_text_and_link_overlay_targets() {
        let target_node = NodeId::from_index(4).unwrap();
        let mut text_sources = acro_text::TextResourcesBuilder::default();
        let source = text_sources.push("linked").unwrap();
        let rect = Rect::new(2.0, 4.0, 40.0, 12.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            text_sources: text_sources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: NodeId::from_index(5).unwrap(),
                source,
                range: acro_layout::TextRange { start: 0, len: 6 },
                rendered_range: acro_layout::TextRange { start: 0, len: 6 },
                shaped_text: None,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
                rect,
                clip_rect: None,
                clip_context_id: 2,
                cursor: Cursor::Pointer,
                selection_enabled: true,
            }],
            link_hit_regions: vec![LinkHitRegion {
                target_node,
                rect,
                clip_rect: None,
                target: Arc::from("/target"),
            }],
            hit_test_items: vec![HitTestItem::Text {
                region_index: 0,
                link_region_index: Some(0),
                clip_context_id: 2,
                pointer_enabled: true,
            }],
            ..DisplayList::default()
        });

        assert_eq!(
            scene.clip_context_id_for_node(NodeId::from_index(5).unwrap()),
            Some(2)
        );
        assert_eq!(scene.clip_context_id_for_node(target_node), Some(2));
        assert_eq!(
            scene.clip_context_id_for_node(NodeId::from_index(6).unwrap()),
            None
        );
    }

    #[test]
    fn viewport_feedback_is_bounded_and_does_not_rebuild_page_content() {
        let mut scene = Scene::default();
        scene.replace(&DisplayList::default());
        let generation = scene.generation();
        let revision = scene.viewport_feedback_revision();
        let feedback = [(Rect::new(2.0, 3.0, 12.0, 16.0), Color::rgba(4, 8, 12, 128))];

        assert!(scene.set_viewport_feedback_rects(&feedback));
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.viewport_feedback_revision(), revision + 1);
        assert_eq!(scene.viewport_feedback_rects(), feedback);
        assert!(!scene.set_viewport_feedback_rects(&feedback));

        let oversized = vec![feedback[0]; MAX_VIEWPORT_FEEDBACK_RECTS + 1];
        assert!(scene.set_viewport_feedback_rects(&oversized));
        assert_eq!(
            scene.viewport_feedback_rects().len(),
            MAX_VIEWPORT_FEEDBACK_RECTS
        );
        assert_eq!(
            scene.memory_stats().viewport_feedback_capacity_bytes,
            scene.resource_stats().viewport_feedback_rect_capacity
                * std::mem::size_of::<(Rect, Color)>()
        );

        scene.replace(&DisplayList::default());
        assert!(scene.viewport_feedback_rects().is_empty());
        assert_eq!(scene.viewport_feedback_revision(), revision + 3);
    }

    #[test]
    fn viewport_overlay_text_updates_without_replacing_page_content() {
        let page_command = DisplayCommand::ClearCanvas {
            color: Color::rgb(12, 16, 20),
        };
        let initial = [
            DisplayCommand::FillRect {
                rect: Rect::new(0.0, 0.0, 100.0, 48.0),
                color: Color::rgb(32, 36, 44),
            },
            DisplayCommand::DrawViewportText {
                text: Arc::from("fixture://local/index.html"),
                origin: Point::new(204.0, 0.0),
                clip_rect: Some(Rect::new(204.0, 8.0, 580.0, 32.0)),
                baseline_y: 28.0,
                color: Color::WHITE,
                font_size: 13.0,
                font_weight: 400,
                italic: false,
            },
            DisplayCommand::DrawViewportText {
                text: Arc::from(""),
                origin: Point::new(204.0, 0.0),
                clip_rect: None,
                baseline_y: 45.0,
                color: Color::rgb(255, 132, 132),
                font_size: 8.0,
                font_weight: 400,
                italic: false,
            },
        ];
        let mut display = DisplayList {
            commands: vec![page_command.clone()],
            ..DisplayList::default()
        };
        display.append_viewport_overlay(&initial).unwrap();
        let mut scene = Scene::default();
        scene.replace(&display);
        let generation = scene.generation();
        let overlay_revision = scene.viewport_overlay_revision();
        assert_eq!(scene.commands()[0], page_command);
        assert!(
            scene
                .update_viewport_overlay_text(
                    1,
                    Arc::from("fixture://local/details.html"),
                    Point::new(196.0, 0.0),
                )
                .unwrap()
        );
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 1);
        assert_eq!(scene.commands()[0], page_command);
        assert!(matches!(
            &scene.commands()[3],
            DisplayCommand::DrawViewportText { text, origin, .. }
                if text.as_ref() == "fixture://local/details.html"
                    && *origin == Point::new(196.0, 0.0)
        ));
        assert!(
            !scene
                .update_viewport_overlay_text(
                    1,
                    Arc::from("fixture://local/details.html"),
                    Point::new(196.0, 0.0),
                )
                .unwrap()
        );
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 1);
        assert!(
            scene
                .update_viewport_overlay_text(
                    1,
                    Arc::from("fixture://local/details.html"),
                    Point::new(197.0, 0.0),
                )
                .unwrap()
        );
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 2);
        let updated_clip = Some(Rect::new(197.0, 11.0, 240.0, 20.0));
        assert!(
            scene
                .update_viewport_overlay_text_layout(
                    1,
                    Arc::from("fixture://local/details.html"),
                    Point::new(197.0, 11.0),
                    updated_clip,
                    27.0,
                    16.0,
                )
                .unwrap()
        );
        assert!(matches!(
            &scene.commands()[3],
            DisplayCommand::DrawViewportText {
                text,
                origin,
                clip_rect,
                baseline_y,
                font_size,
                ..
            } if text.as_ref() == "fixture://local/details.html"
                && *origin == Point::new(197.0, 11.0)
                && *clip_rect == updated_clip
                && *baseline_y == 27.0
                && *font_size == 16.0
        ));
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 3);

        let updated_command = scene.commands()[3].clone();
        for invalid_font_size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                scene.update_viewport_overlay_text_layout(
                    1,
                    Arc::from("fixture://local/details.html"),
                    Point::new(197.0, 11.0),
                    updated_clip,
                    27.0,
                    invalid_font_size,
                ),
                Err(ViewportOverlayError::InvalidTextStyle)
            );
            assert_eq!(scene.commands()[3], updated_command);
            assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 3);
        }
        assert_eq!(
            scene.update_viewport_overlay_text_layout(
                1,
                Arc::from("fixture://local/details.html"),
                Point::new(f32::NAN, 11.0),
                updated_clip,
                27.0,
                16.0,
            ),
            Err(ViewportOverlayError::InvalidGeometry)
        );
        assert_eq!(scene.commands()[3], updated_command);
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 3);

        let too_long =
            Arc::<str>::from("x".repeat(acro_paint::MAX_VIEWPORT_OVERLAY_TEXT_BYTES + 1));
        assert_eq!(
            scene.update_viewport_overlay_text(2, too_long, Point::new(204.0, 0.0)),
            Err(ViewportOverlayError::TextTooLong)
        );
        assert_eq!(scene.commands()[0], page_command);
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 3);
    }

    #[test]
    fn viewport_overlay_fill_rect_updates_without_replacing_page_content() {
        let page_command = DisplayCommand::ClearCanvas {
            color: Color::rgb(12, 16, 20),
        };
        let initial_rect = Rect::new(0.0, 0.0, 0.0, 0.0);
        let color = Color::rgb(255, 255, 255);
        let mut display = DisplayList {
            commands: vec![page_command.clone()],
            ..DisplayList::default()
        };
        display
            .append_viewport_overlay(&[DisplayCommand::FillRect {
                rect: initial_rect,
                color,
            }])
            .unwrap();
        let mut scene = Scene::default();
        scene.replace(&display);
        let generation = scene.generation();
        let overlay_revision = scene.viewport_overlay_revision();
        let rect = Rect::new(40.0, 48.0, 180.0, 96.0);

        assert!(scene.update_viewport_overlay_fill_rect(0, rect).unwrap());
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 1);
        assert_eq!(scene.commands()[0], page_command);
        assert!(matches!(
            scene.commands().get(2),
            Some(DisplayCommand::FillRect {
                rect: updated_rect,
                color: updated_color,
            }) if *updated_rect == rect && *updated_color == color
        ));
        assert!(!scene.update_viewport_overlay_fill_rect(0, rect).unwrap());
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 1);
        assert_eq!(
            scene.update_viewport_overlay_fill_rect(1, rect),
            Err(ViewportOverlayError::UnsupportedCommand)
        );
        let invalid_rects = [
            Rect::new(f32::NAN, 0.0, 1.0, 1.0),
            Rect::new(0.0, f32::INFINITY, 1.0, 1.0),
            Rect::new(0.0, 0.0, f32::INFINITY, 1.0),
            Rect::new(0.0, 0.0, 0.0, 1.0),
            Rect::new(0.0, 0.0, 1.0, -1.0),
            Rect::new(f32::MAX, 0.0, f32::MAX, 1.0),
            Rect::new(0.0, f32::MAX, 1.0, f32::MAX),
        ];
        for invalid_rect in invalid_rects {
            assert_eq!(
                scene.update_viewport_overlay_fill_rect(0, invalid_rect),
                Err(ViewportOverlayError::InvalidGeometry)
            );
            assert!(matches!(
                scene.commands().get(2),
                Some(DisplayCommand::FillRect {
                    rect: updated_rect,
                    color: updated_color,
                }) if *updated_rect == rect && *updated_color == color
            ));
        }
        assert_eq!(scene.generation(), generation);
        assert_eq!(scene.viewport_overlay_revision(), overlay_revision + 1);
    }

    #[test]
    fn image_hit_testing_uses_scroll_and_reverse_paint_order() {
        let first = NodeId::from_index(1).unwrap();
        let second = NodeId::from_index(2).unwrap();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            image_hit_regions: vec![
                ImageHitRegion {
                    node: first,
                    resource: None,
                    alt_text: None,
                    rect: Rect::new(10.0, 20.0, 40.0, 30.0),
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Auto,
                },
                ImageHitRegion {
                    node: second,
                    resource: None,
                    alt_text: None,
                    rect: Rect::new(20.0, 25.0, 40.0, 30.0),
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Auto,
                },
            ],
            ..DisplayList::default()
        });

        assert_eq!(
            scene
                .hit_test_image_region(Point::new(25.0, 15.0), Point::new(0.0, 10.0))
                .map(|region| region.node),
            Some(second)
        );
        scene.replace(&DisplayList::default());
        assert!(scene.image_hit_regions().is_empty());
    }

    #[test]
    fn cursor_hit_testing_uses_topmost_item_and_scroll_offset() {
        let mut text_sources = acro_text::TextResourcesBuilder::default();
        let source = text_sources.push("text").unwrap();
        let text_rect = Rect::new(10.0, 20.0, 10.0, 10.0);
        let auto_image_rect = Rect::new(20.0, 20.0, 10.0, 10.0);
        let pointer_image_rect = Rect::new(30.0, 20.0, 10.0, 10.0);
        let blocker_rect = Rect::new(21.0, 22.0, 5.0, 5.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            text_sources: text_sources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: NodeId::from_index(0).unwrap(),
                source,
                range: acro_layout::TextRange { start: 0, len: 4 },
                rendered_range: acro_layout::TextRange { start: 0, len: 4 },
                shaped_text: None,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
                rect: text_rect,
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
            }],
            image_hit_regions: vec![
                ImageHitRegion {
                    node: NodeId::from_index(1).unwrap(),
                    resource: None,
                    alt_text: None,
                    rect: auto_image_rect,
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Auto,
                },
                ImageHitRegion {
                    node: NodeId::from_index(2).unwrap(),
                    resource: None,
                    alt_text: None,
                    rect: pointer_image_rect,
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Pointer,
                },
            ],
            hit_test_items: vec![
                HitTestItem::Text {
                    region_index: 0,
                    link_region_index: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Image {
                    region_index: 0,
                    link_region_index: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Image {
                    region_index: 1,
                    link_region_index: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Box {
                    node: NodeId::from_index(3).unwrap(),
                    rect: blocker_rect,
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    border_radii: [CornerRadius::default(); 4],
                    border_radius_corners: CornerMask::ALL,
                    cursor: Cursor::Default,
                    pointer_enabled: true,
                },
            ],
            ..DisplayList::default()
        });

        let scroll = Point::new(10.0, 20.0);
        assert_eq!(
            scene.hit_test_topmost(Point::new(1.0, 1.0), scroll),
            Some(SceneHit::Text(NodeId::from_index(0).unwrap()))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(12.0, 5.0), scroll),
            Some(SceneHit::Box(NodeId::from_index(3).unwrap()))
        );
        assert_eq!(
            scene.hit_test_topmost(Point::new(22.0, 5.0), scroll),
            Some(SceneHit::Image(NodeId::from_index(2).unwrap()))
        );
        assert_eq!(
            scene.hit_test_cursor(Point::new(1.0, 1.0), scroll),
            Cursor::Text
        );
        assert_eq!(
            scene.hit_test_cursor(Point::new(12.0, 5.0), scroll),
            Cursor::Default
        );
        assert_eq!(
            scene.hit_test_cursor(Point::new(22.0, 5.0), scroll),
            Cursor::Pointer
        );
    }

    #[test]
    fn computed_cursor_reaches_painted_text_and_image_hit_regions() {
        let document = parse(
            "<p style='cursor:pointer'>pointer</p><p style='cursor:default'>default</p><img style='cursor:col-resize' width='10' height='10'><input size='1' style='cursor:auto'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = acro_paint::build_display_list(&layout);

        assert_eq!(layout.text[0].cursor, Cursor::Pointer);
        assert_eq!(layout.text[1].cursor, Cursor::Default);
        assert_eq!(layout.images[0].cursor, Cursor::ColResize);
        assert_eq!(display.text_hit_regions[0].cursor, Cursor::Pointer);
        assert_eq!(display.text_hit_regions[1].cursor, Cursor::Default);
        assert_eq!(display.image_hit_regions[0].cursor, Cursor::ColResize);

        let mut scene = Scene::default();
        scene.replace(&display);
        let image_point = Point::new(
            display.image_hit_regions[0].rect.origin.x + 1.0,
            display.image_hit_regions[0].rect.origin.y + 1.0,
        );
        assert_eq!(
            scene.hit_test_cursor(image_point, Point::default()),
            Cursor::ColResize
        );
        let input_box = layout
            .boxes
            .iter()
            .find(|fragment| fragment.cursor == Cursor::Text)
            .unwrap();
        let input_point = Point::new(input_box.rect.origin.x + 1.0, input_box.rect.origin.y + 1.0);
        assert_eq!(
            scene.hit_test_cursor(input_point, Point::default()),
            Cursor::Text
        );
    }

    #[test]
    fn uppercase_text_transform_changes_display_and_keeps_original_copy_interactive() {
        let document = parse("<a href='/target' style='text-transform:uppercase'>aﬀ</a>").unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 40.0),
            &UppercaseMeasurer,
        )
        .unwrap();
        let fragment = layout.text.first().expect("text fragment exists");

        assert_eq!(fragment.rect.size.width, 32.0);
        assert_eq!(fragment.range.start, 0);
        assert_eq!(fragment.range.len, 3);
        assert_eq!(layout.text_sources.source(fragment.source), Some("aﬀ"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("AFF")
        );
        let copy = layout
            .copy_text_nodes
            .iter()
            .find(|copy| copy.node == fragment.node)
            .expect("copy source exists");
        assert_eq!(layout.text_sources.source(copy.source), Some("aﬀ"));

        let mut scene = Scene::default();
        let display = build_display_list(&layout);
        assert_eq!(display.text_hit_regions[0].range.len, 4);
        assert_eq!(display.text_hit_regions[0].rendered_range.len, 3);
        scene.replace(&display);
        assert_eq!(scene.text_source(fragment.source), Some("aﬀ"));
        assert_eq!(scene.rendered_text_source(fragment.source), Some("AFF"));
        let point = Point::new(
            fragment.rect.origin.x + fragment.rect.size.width * 0.75,
            fragment.rect.origin.y + 1.0,
        );
        let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/target"));
        assert_eq!(cursor, Cursor::Pointer);
    }

    #[test]
    fn word_spacing_keeps_the_expanded_link_gap_interactive() {
        let document = parse("<a href='/target' style='word-spacing:8px'>aa bb</a>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer).unwrap();
        let word_rect = |value: &str| {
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
        let first = word_rect("aa");
        let second = word_rect("bb");
        assert_eq!(second.origin.x - first.origin.x, 32.0);

        let mut scene = Scene::default();
        scene.replace(&build_display_list(&layout));
        let gap_point = Point::new(
            first.origin.x + first.size.width - layout.text[0].collapsed_spacing * 0.5,
            first.origin.y + 1.0,
        );
        let (link, cursor) = scene.hit_test_link_and_cursor(gap_point, Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/target"));
        assert_eq!(cursor, Cursor::Pointer);
    }

    #[test]
    fn full_width_collapsed_space_keeps_the_expanded_link_gap_interactive() {
        let document =
            parse("<a href='/target'>x<span style='text-transform:full-width'> </span>x</a>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 40.0),
            &FullWidthMeasurer,
        )
        .unwrap();
        let first = &layout.text[0].rect;
        let second = &layout.text[1].rect;
        assert_eq!(second.origin.x - first.origin.x, 24.0);

        let mut scene = Scene::default();
        scene.replace(&build_display_list(&layout));
        let gap_point = Point::new(
            first.origin.x + first.size.width + 8.0,
            first.origin.y + 1.0,
        );
        let (link, cursor) = scene.hit_test_link_and_cursor(gap_point, Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/target"));
        assert_eq!(cursor, Cursor::Pointer);
    }

    #[test]
    fn font_relative_word_spacing_keeps_the_expanded_link_gap_interactive() {
        let document =
            parse("<html style='font-size:16px'><body><a href='/target' style='word-spacing:2em'>aa bb</a></body></html>")
                .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer).unwrap();
        let word_rect = |value: &str| {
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
        let first = word_rect("aa");
        let second = word_rect("bb");
        assert_eq!(second.origin.x - first.origin.x, 56.0);

        let mut scene = Scene::default();
        scene.replace(&build_display_list(&layout));
        let gap_point = Point::new(
            first.origin.x + first.size.width + 24.0,
            first.origin.y + 1.0,
        );
        let (link, cursor) = scene.hit_test_link_and_cursor(gap_point, Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/target"));
        assert_eq!(cursor, Cursor::Pointer);
    }

    #[test]
    fn font_relative_letter_spacing_keeps_the_link_gap_interactive() {
        let document = parse(
            "<html style='font-size:20px'><body><a href='/target' style='font-size:12px;letter-spacing:calc(.5em + .25rem)'>AB</a></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 40.0), &FixedMeasurer).unwrap();
        let fragment = layout
            .text
            .iter()
            .find(|fragment| {
                layout
                    .text_sources
                    .source(fragment.source)
                    .and_then(|source| source.get(fragment.range.start as usize..))
                    .is_some_and(|text| text.starts_with("AB"))
            })
            .unwrap();
        assert_eq!(fragment.letter_spacing, 11.0);
        assert_eq!(fragment.rect.size.width, 23.0);

        let mut scene = Scene::default();
        scene.replace(&build_display_list(&layout));
        let gap_point = Point::new(
            fragment.rect.origin.x + 6.0 + 5.5,
            fragment.rect.origin.y + 1.0,
        );
        let (link, cursor) = scene.hit_test_link_and_cursor(gap_point, Point::default());
        assert_eq!(link.map(|region| region.target.as_ref()), Some("/target"));
        assert_eq!(cursor, Cursor::Pointer);
    }

    #[test]
    fn canvas_cursor_applies_to_misses_and_defaults_when_root_has_no_box() {
        let document = parse("<html style='cursor:none'><body></body></html>").unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);
        assert_eq!(display.canvas_cursor, Some(Cursor::None));

        let mut scene = Scene::default();
        scene.replace(&display);
        let canvas_miss = Point::new(99.0, 99.0);
        assert_eq!(scene.hit_test_topmost(canvas_miss, Point::default()), None);
        assert_eq!(
            scene.hit_test_cursor(canvas_miss, Point::default()),
            Cursor::None
        );

        let hidden_document =
            parse("<html style='display:none;cursor:none'><body>hidden</body></html>").unwrap();
        let hidden_styles = compute_styles(&hidden_document);
        let hidden_layout = layout_document(
            &hidden_document,
            &hidden_styles,
            Size::new(100.0, 100.0),
            &FixedMeasurer,
        )
        .unwrap();
        let hidden_display = build_display_list(&hidden_layout);
        assert_eq!(hidden_display.canvas_cursor, None);

        scene.replace(&hidden_display);
        assert_eq!(scene.hit_test_topmost(canvas_miss, Point::default()), None);
        assert_eq!(
            scene.hit_test_cursor(canvas_miss, Point::default()),
            Cursor::Default
        );
    }

    #[test]
    fn auto_height_flex_space_evenly_gap_links_remain_clickable_in_painted_locations() {
        let document = parse(
            "<nav style='display:flex;width:220px;column-gap:12px;justify-content:space-evenly;align-items:center'><a href='/first' style='width:80px;height:32px;align-self:flex-end'>First</a><a href='/second' style='width:80px;height:48px'>Second</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(320.0, 100.0), &FixedMeasurer).unwrap();
        let first = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/first"))
            .unwrap();
        let second = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/second"))
            .unwrap();
        assert_eq!(second.rect.origin.x - first.rect.origin.x, 108.0);
        assert_eq!(first.rect.origin.y - second.rect.origin.y, 16.0);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in [(first, "/first"), (second, "/second")] {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn percentage_flex_gap_moves_link_hit_regions_with_painted_items() {
        let document = parse(
            "<nav style='display:flex;width:100px;height:20px;gap:10%'><a href='/first' style='width:20px;height:10px'>A</a><a href='/second' style='width:20px;height:10px'>B</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 60.0), &FixedMeasurer).unwrap();
        let first = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/first"))
            .unwrap();
        let second = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/second"))
            .unwrap();
        assert_eq!(second.rect.origin.x - first.rect.origin.x, 30.0);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in [(first, "/first"), (second, "/second")] {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn font_relative_flex_gaps_keep_wrapped_links_hit_testable() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><nav style='display:flex;flex-wrap:wrap;width:50px;font-size:10px;gap:2em 2rem'><a href='/first' style='width:20px;height:10px'>A</a><a href='/second' style='width:20px;height:10px'>B</a></nav></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 80.0), &FixedMeasurer).unwrap();
        let first = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/first"))
            .unwrap();
        let second = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/second"))
            .unwrap();
        assert_eq!(second.rect.origin.y - first.rect.origin.y, 30.0);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in [(first, "/first"), (second, "/second")] {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn relative_flex_gap_calculations_keep_wrapped_links_hit_testable() {
        let document = parse(
            "<html style='font-size:20px'><body style='margin:0'><nav style='display:flex;flex-wrap:wrap;width:50px;font-size:10px;gap:calc(2em + 1px) calc(2rem + 4px)'><a href='/first' style='width:20px;height:10px'>A</a><a href='/second' style='width:20px;height:10px'>B</a></nav></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 80.0), &FixedMeasurer).unwrap();
        let first = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/first"))
            .unwrap();
        let second = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/second"))
            .unwrap();
        assert_eq!(first.rect.origin.y, 0.0);
        assert_eq!(second.rect.origin.y - first.rect.origin.y, 31.0);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in [(first, "/first"), (second, "/second")] {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn wrapped_auto_height_flex_links_hit_their_painted_lines() {
        let document = parse(
            "<nav style='display:flex;flex-wrap:wrap;width:120px;column-gap:8px;row-gap:6px;justify-content:space-evenly;align-items:center'><a href='/first' style='width:60px;height:20px'>First</a><a href='/second' style='width:50px;height:30px'>Second</a><a href='/third' style='width:60px;height:12px'>Third</a><a href='/fourth' style='width:50px;height:24px'>Fourth</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragments = ["/first", "/second", "/third", "/fourth"].map(|target| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.link_target.as_deref() == Some(target))
                .unwrap()
        });
        assert!(fragments[2].rect.origin.y > fragments[0].rect.origin.y);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in fragments
            .into_iter()
            .zip(["/first", "/second", "/third", "/fourth"])
        {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn definite_height_flex_line_distribution_keeps_links_interactive() {
        let document = parse(
            "<nav style='display:flex;flex-wrap:wrap;width:120px;height:100px;column-gap:8px;row-gap:6px;align-content:space-between;justify-content:space-evenly;align-items:center'><a href='/first' style='width:60px;height:20px'>First</a><a href='/second' style='width:50px;height:30px'>Second</a><a href='/third' style='width:60px;height:12px'>Third</a><a href='/fourth' style='width:50px;height:24px'>Fourth</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 120.0), &FixedMeasurer).unwrap();
        let fragments = ["/first", "/second", "/third", "/fourth"].map(|target| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.link_target.as_deref() == Some(target))
                .unwrap()
        });
        assert_eq!(fragments[0].rect.origin.y, 5.0);
        assert_eq!(fragments[2].rect.origin.y, 82.0);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in fragments
            .into_iter()
            .zip(["/first", "/second", "/third", "/fourth"])
        {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn percentage_flex_basis_links_hit_their_resolved_positions() {
        let document = parse(
            "<nav style='display:flex;width:100px;height:20px'><a href='/first' style='display:block;width:20px;height:10px;flex-basis:50%;flex-shrink:0'>First</a><a href='/second' style='display:block;width:20px;height:10px;flex:0 0 25%'>Second</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(120.0, 40.0), &FixedMeasurer).unwrap();
        let fragments = ["/first", "/second"].map(|target| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.link_target.as_deref() == Some(target))
                .unwrap()
        });
        assert_eq!(
            fragments[1].rect.origin.x - fragments[0].rect.origin.x,
            50.0
        );

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in fragments.into_iter().zip(["/first", "/second"]) {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn wrapped_reverse_auto_height_flex_links_hit_their_painted_lines() {
        let document = parse(
            "<nav style='display:flex;flex-wrap:wrap-reverse;width:120px;column-gap:8px;row-gap:6px;justify-content:space-evenly;align-items:center'><a href='/first' style='width:60px;height:20px'>First</a><a href='/second' style='width:50px;height:30px'>Second</a><a href='/third' style='width:60px;height:12px'>Third</a><a href='/fourth' style='width:50px;height:24px'>Fourth</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let fragments = ["/first", "/second", "/third", "/fourth"].map(|target| {
            layout
                .text
                .iter()
                .find(|fragment| fragment.link_target.as_deref() == Some(target))
                .unwrap()
        });
        assert!(fragments[2].rect.origin.y < fragments[0].rect.origin.y);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in fragments
            .into_iter()
            .zip(["/first", "/second", "/third", "/fourth"])
        {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn row_reverse_keeps_links_interactive_at_their_visual_positions() {
        let document = parse(
            "<nav style='display:flex;flex-direction:row-reverse;width:100px;column-gap:10px'><a href='/first' style='width:20px;height:20px'>First</a><a href='/second' style='width:20px;height:20px'>Second</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(200.0, 100.0), &FixedMeasurer).unwrap();
        let first = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/first"))
            .unwrap();
        let second = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/second"))
            .unwrap();
        assert!(first.rect.origin.x > second.rect.origin.x);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        for (fragment, expected_target) in [(first, "/first"), (second, "/second")] {
            let point = Point::new(
                fragment.rect.origin.x + fragment.rect.size.width / 2.0,
                fragment.rect.origin.y + fragment.rect.size.height / 2.0,
            );
            let (link, cursor) = scene.hit_test_link_and_cursor(point, Point::default());
            assert_eq!(
                link.map(|region| region.target.as_ref()),
                Some(expected_target)
            );
            assert_eq!(cursor, Cursor::Pointer);
        }
    }

    #[test]
    fn flex_order_controls_overlapping_link_paint_and_hit_precedence() {
        let document = parse(
            "<nav style='display:flex;width:40px;height:20px'><div style='width:20px;height:20px;flex-shrink:0;order:1'><a href='/first' style='display:block;position:relative;width:20px;height:20px'>A</a></div><div style='width:20px;height:20px;flex-shrink:0;order:-1'><a href='/second' style='display:block;position:relative;left:20px;width:20px;height:20px'>B</a></div></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 60.0), &FixedMeasurer).unwrap();
        let first = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/first"))
            .unwrap();
        let second = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/second"))
            .unwrap();
        assert_eq!(first.rect.origin, second.rect.origin);

        let display = build_display_list(&layout);
        assert_eq!(
            display
                .commands
                .iter()
                .filter_map(|command| match command {
                    DisplayCommand::DrawText { source, .. } => display.text_sources.source(*source),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            ["B", "A"]
        );
        let mut scene = Scene::default();
        scene.replace(&display);
        let point = Point::new(first.rect.origin.x + 1.0, first.rect.origin.y + 1.0);
        assert_eq!(
            scene
                .hit_test_link_region(point, Point::default())
                .map(|region| region.target.as_ref()),
            Some("/first")
        );
    }

    #[test]
    fn nested_flex_order_composes_visual_item_subtrees() {
        let document = parse(
            "<div style='display:flex;width:60px;height:20px'><div style='width:30px;height:20px;flex-shrink:0;order:1'><div style='display:flex;width:30px;height:10px'><div style='width:10px;height:10px;order:1'>A</div><div style='width:10px;height:10px;order:-1'>B</div></div></div><div style='width:30px;height:20px;flex-shrink:0;order:-1'><div>O</div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 60.0), &FixedMeasurer).unwrap();
        let display = build_display_list(&layout);

        assert_eq!(
            display
                .commands
                .iter()
                .filter_map(|command| match command {
                    DisplayCommand::DrawText { source, .. } => display.text_sources.source(*source),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            ["O", "B", "A"]
        );
    }

    #[test]
    fn flex_order_rebases_overflow_clip_ranges_with_visual_item_subtrees() {
        let document = parse(
            "<nav style='display:flex;width:40px;height:20px'><div style='width:20px;height:20px;overflow:hidden;order:1'><a href='/clip' style='display:block;position:relative;left:15px;width:20px;height:20px'>C</a></div><a href='/outside' style='width:20px;height:20px;order:-1'>O</a></nav>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 60.0), &FixedMeasurer).unwrap();
        let clipped = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/clip"))
            .unwrap();
        let outside = layout
            .text
            .iter()
            .find(|fragment| fragment.link_target.as_deref() == Some("/outside"))
            .unwrap();
        let mut scene = Scene::default();
        scene.replace(&build_display_list(&layout));

        let visible_point = Point::new(clipped.rect.origin.x + 1.0, clipped.rect.origin.y + 1.0);
        assert_eq!(
            scene
                .hit_test_link_region(visible_point, Point::default())
                .map(|region| region.target.as_ref()),
            Some("/clip")
        );
        let outside_clip_point =
            Point::new(outside.rect.origin.x + 1.0, outside.rect.origin.y + 1.0);
        assert_eq!(
            scene
                .hit_test_link_region(outside_clip_point, Point::default())
                .map(|region| region.target.as_ref()),
            Some("/outside")
        );
        let clipped_point = Point::new(
            clipped.rect.origin.x + clipped.rect.size.width - 1.0,
            clipped.rect.origin.y + 1.0,
        );
        assert_eq!(
            scene.hit_test_link_region(clipped_point, Point::default()),
            None
        );
        let clip = layout.clip_contexts.first().unwrap();
        let clipped_order = layout
            .paint_order
            .iter()
            .find(|item| {
                item.kind == acro_layout::PaintItemKind::Text
                    && layout
                        .text
                        .get(item.fragment_index)
                        .is_some_and(|fragment| fragment.node == clipped.node)
            })
            .unwrap()
            .node_order;
        assert!(clip.start_order <= clipped_order && clipped_order < clip.end_order);
    }

    #[test]
    fn later_overlapping_image_paints_and_hits_above_linked_text() {
        let document = parse(
            "<div><a href='/under'>abc</a></div><img style='display:block;position:relative;top:-16px' width='24' height='16'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout =
            layout_document(&document, &styles, Size::new(100.0, 100.0), &FixedMeasurer).unwrap();
        assert_eq!(
            layout.paint_order.len(),
            layout.boxes.len() + layout.images.len() + layout.text.len()
        );
        assert!(layout.paint_order.windows(2).all(|pair| pair[0] <= pair[1]));
        let text = &layout.text[0];
        let image = &layout.images[0];
        let overlap_left = text.rect.origin.x.max(image.rect.origin.x);
        let overlap_top = text.rect.origin.y.max(image.rect.origin.y);
        let overlap_right = (text.rect.origin.x + text.rect.size.width)
            .min(image.rect.origin.x + image.rect.size.width);
        let overlap_bottom = (text.rect.origin.y + text.rect.size.height)
            .min(image.rect.origin.y + image.rect.size.height);
        assert!(overlap_right > overlap_left);
        assert!(overlap_bottom > overlap_top);
        let point = Point::new(overlap_left + 1.0, overlap_top + 1.0);

        let display = acro_paint::build_display_list(&layout);
        let text_command = display
            .commands
            .iter()
            .position(|command| matches!(command, DisplayCommand::DrawText { .. }))
            .unwrap();
        let image_command = display
            .commands
            .iter()
            .position(|command| {
                matches!(command,
                    DisplayCommand::FillRect { rect, color }
                        if *rect == image.rect && *color == Color::rgb(224, 224, 224))
            })
            .unwrap();
        assert!(text_command < image_command);

        let mut scene = Scene::default();
        scene.replace(&display);
        assert_eq!(
            scene
                .hit_test_image_region(point, Point::default())
                .map(|region| region.node),
            Some(image.node)
        );
        assert!(
            scene
                .hit_test_text_region(point, Point::default())
                .is_none()
        );
        assert!(
            scene
                .hit_test_link_region(point, Point::default())
                .is_none()
        );
    }

    #[test]
    fn later_box_blocks_link_and_image_hits_under_its_area() {
        let rect = Rect::new(10.0, 12.0, 24.0, 16.0);
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(0).unwrap(),
                rect,
                clip_rect: None,
                target: Arc::from("/under"),
            }],
            image_hit_regions: vec![ImageHitRegion {
                node: NodeId::from_index(1).unwrap(),
                resource: None,
                alt_text: None,
                rect,
                clip_rect: None,
                clip_context_id: NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
            }],
            hit_test_items: vec![
                HitTestItem::Image {
                    region_index: 0,
                    link_region_index: Some(0),
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Box {
                    node: NodeId::from_index(2).unwrap(),
                    rect,
                    clip_rect: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    border_radii: [CornerRadius::default(); 4],
                    border_radius_corners: CornerMask::ALL,
                    cursor: Cursor::Default,
                    pointer_enabled: true,
                },
            ],
            ..DisplayList::default()
        });

        let point = Point::new(14.0, 16.0);
        assert!(
            scene
                .hit_test_image_region(point, Point::default())
                .is_none()
        );
        assert!(
            scene
                .hit_test_link_region(point, Point::default())
                .is_none()
        );
        assert_eq!(
            scene.hit_test_cursor(point, Point::default()),
            Cursor::Default
        );
        assert_eq!(
            scene.hit_test_topmost(point, Point::default()),
            Some(SceneHit::Box(NodeId::from_index(2).unwrap()))
        );
    }
}
