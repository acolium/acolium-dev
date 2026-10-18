#![forbid(unsafe_code)]
//! Backend-neutral pointer and link-focus state above retained scenes.

use std::sync::Arc;

use acro_foundation::NodeId;
use acro_geometry::{Point, Rect};
use acro_image::ImageResourceId;
use acro_paint::ImageHitRegion;
use acro_platform::PointerButton;
use acro_scene::{Scene, SceneGeneration};
use acro_text::{ShapedText, TextDirection, TextRange, TextResourceId};
use unicode_segmentation::UnicodeSegmentation;

const DRAG_CANCEL_DISTANCE: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentViewport {
    pub content_rect: Rect,
    pub scroll_offset: Point,
}

impl ContentViewport {
    #[must_use]
    pub const fn new(content_rect: Rect, scroll_offset: Point) -> Self {
        Self {
            content_rect,
            scroll_offset,
        }
    }

    /// Converts logical window points to CSS-pixel document coordinates.
    #[must_use]
    pub fn page_position(self, window_position: Point) -> Option<Point> {
        if !point_is_finite(window_position)
            || !point_is_finite(self.scroll_offset)
            || !self.content_rect.contains(window_position)
        {
            return None;
        }
        let point = Point::new(
            window_position.x - self.content_rect.origin.x + self.scroll_offset.x,
            window_position.y - self.content_rect.origin.y + self.scroll_offset.y,
        );
        point_is_finite(point).then_some(point)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationRequest {
    /// The untrusted raw `href` attribute. Resolve it only against an explicit trusted base URL
    /// and allow only HTTP or HTTPS at the browser navigation boundary.
    pub href: Arc<str>,
    pub source_node: NodeId,
    pub scene_generation: SceneGeneration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkContextIntent {
    pub href: Arc<str>,
    pub source_node: NodeId,
    pub scene_generation: SceneGeneration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PointerOutcome {
    pub hover_changed: bool,
    pub drag_started: bool,
    pub activated_link: Option<NavigationRequest>,
    pub context_link: Option<LinkContextIntent>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PressedPointer {
    button: PointerButton,
    position: Point,
    target_node: Option<NodeId>,
    scene_generation: SceneGeneration,
    dragged: bool,
}

#[derive(Debug)]
pub struct LinkInteractionController {
    scene_generation: Option<SceneGeneration>,
    hovered_link: Option<NodeId>,
    focused_link: Option<NodeId>,
    pressed_pointer: Option<PressedPointer>,
    last_position: Option<Point>,
    active: bool,
}

impl Default for LinkInteractionController {
    fn default() -> Self {
        Self {
            scene_generation: None,
            hovered_link: None,
            focused_link: None,
            pressed_pointer: None,
            last_position: None,
            active: true,
        }
    }
}

impl LinkInteractionController {
    #[must_use]
    pub const fn hovered_link(&self) -> Option<NodeId> {
        self.hovered_link
    }

    #[must_use]
    pub const fn focused_link(&self) -> Option<NodeId> {
        self.focused_link
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.hovered_link = None;
            self.focused_link = None;
            self.pressed_pointer = None;
            self.last_position = None;
        }
    }

    pub fn pointer_moved(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        position: Point,
    ) -> PointerOutcome {
        self.sync_scene(scene);
        if !self.active {
            return PointerOutcome::default();
        }
        self.last_position = Some(position);
        let target = hit_target(scene, viewport, position);
        let mut outcome = PointerOutcome {
            hover_changed: self.set_hover(target.map(|region| region.target_node)),
            ..PointerOutcome::default()
        };
        if let Some(pressed) = self.pressed_pointer.as_mut() {
            if pressed.scene_generation != scene.generation() || pressed.dragged {
                return outcome;
            }
            if exceeds_drag_threshold(pressed.position, position) {
                pressed.dragged = true;
                outcome.drag_started = true;
            }
        }
        outcome
    }

    pub fn pointer_down(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
    ) -> PointerOutcome {
        self.sync_scene(scene);
        if !self.active {
            return PointerOutcome::default();
        }
        self.last_position = Some(position);
        let target = hit_target(scene, viewport, position);
        let outcome = PointerOutcome {
            hover_changed: self.set_hover(target.map(|region| region.target_node)),
            ..PointerOutcome::default()
        };
        if matches!(button, PointerButton::Primary | PointerButton::Secondary) {
            self.pressed_pointer = Some(PressedPointer {
                button,
                position,
                target_node: target.map(|region| region.target_node),
                scene_generation: scene.generation(),
                dragged: false,
            });
            if button == PointerButton::Primary && target.is_none() {
                self.focused_link = None;
            }
        } else {
            self.pressed_pointer = None;
        }
        outcome
    }

    pub fn pointer_up(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
    ) -> PointerOutcome {
        self.sync_scene(scene);
        if !self.active {
            return PointerOutcome::default();
        }
        self.last_position = Some(position);
        let target = hit_target(scene, viewport, position);
        let mut outcome = PointerOutcome {
            hover_changed: self.set_hover(target.map(|region| region.target_node)),
            ..PointerOutcome::default()
        };
        let Some(pressed) = self.pressed_pointer.take() else {
            return outcome;
        };
        if pressed.button != button {
            self.pressed_pointer = Some(pressed);
            return outcome;
        }
        if pressed.scene_generation != scene.generation()
            || pressed.dragged
            || exceeds_drag_threshold(pressed.position, position)
            || pressed.target_node.is_none()
            || pressed.target_node != target.map(|region| region.target_node)
        {
            return outcome;
        }
        let region = target.expect("matching link target was checked above");
        if button == PointerButton::Primary {
            self.focused_link = Some(region.target_node);
            outcome.activated_link = Some(NavigationRequest {
                href: Arc::clone(&region.target),
                source_node: region.target_node,
                scene_generation: scene.generation(),
            });
        } else {
            outcome.context_link = Some(LinkContextIntent {
                href: Arc::clone(&region.target),
                source_node: region.target_node,
                scene_generation: scene.generation(),
            });
        }
        outcome
    }

    pub fn pointer_left(&mut self) -> PointerOutcome {
        self.pressed_pointer = None;
        self.last_position = None;
        let hover_changed = self.set_hover(None);
        PointerOutcome {
            hover_changed,
            ..PointerOutcome::default()
        }
    }

    pub fn refresh_hover(&mut self, scene: &Scene, viewport: ContentViewport) -> bool {
        self.sync_scene(scene);
        if !self.active {
            return self.set_hover(None);
        }
        let target = self
            .last_position
            .and_then(|position| hit_target(scene, viewport, position));
        self.set_hover(target.map(|region| region.target_node))
    }

    /// Moves link focus in DOM-node order without allocating or reshaping page text.
    pub fn focus_next_link(&mut self, scene: &Scene, backwards: bool) -> bool {
        self.sync_scene(scene);
        if !self.active {
            return false;
        }
        let current = self.focused_link;
        let next = if backwards {
            scene
                .link_hit_regions()
                .iter()
                .map(|region| region.target_node)
                .filter(|node| current.is_none_or(|focused| *node < focused))
                .max()
        } else {
            scene
                .link_hit_regions()
                .iter()
                .map(|region| region.target_node)
                .filter(|node| current.is_none_or(|focused| *node > focused))
                .min()
        };
        let changed = next != current;
        self.focused_link = next;
        changed
    }

    #[must_use]
    pub fn activate_focused_link(&mut self, scene: &Scene) -> Option<NavigationRequest> {
        self.sync_scene(scene);
        if !self.active {
            return None;
        }
        let target_node = self.focused_link?;
        let region = scene
            .link_hit_regions()
            .iter()
            .find(|region| region.target_node == target_node)?;
        Some(NavigationRequest {
            href: Arc::clone(&region.target),
            source_node: region.target_node,
            scene_generation: scene.generation(),
        })
    }

    fn sync_scene(&mut self, scene: &Scene) {
        if self.scene_generation != Some(scene.generation()) {
            self.scene_generation = Some(scene.generation());
            self.hovered_link = None;
            self.focused_link = None;
            self.pressed_pointer = None;
        }
    }

    fn set_hover(&mut self, target: Option<NodeId>) -> bool {
        let changed = self.hovered_link != target;
        self.hovered_link = target;
        changed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextPosition {
    pub node: NodeId,
    pub source: TextResourceId,
    pub offset: u32,
    pub scene_generation: SceneGeneration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}

impl TextSelection {
    #[must_use]
    pub fn is_collapsed(self) -> bool {
        self.anchor.node == self.focus.node
            && self.anchor.source == self.focus.source
            && self.anchor.offset == self.focus.offset
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSelectionOutcome {
    pub changed: bool,
    pub drag_started: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TextPress {
    position: Point,
    anchor: TextPosition,
    extends_existing: bool,
    dragged: bool,
}

#[derive(Debug)]
pub struct TextSelectionController {
    scene_generation: Option<SceneGeneration>,
    selection: Option<TextSelection>,
    pressed: Option<TextPress>,
    active: bool,
    selection_rects: Vec<Rect>,
}

impl Default for TextSelectionController {
    fn default() -> Self {
        Self {
            scene_generation: None,
            selection: None,
            pressed: None,
            active: true,
            selection_rects: Vec::new(),
        }
    }
}

impl TextSelectionController {
    pub fn scene_changed(&mut self, scene: &Scene) {
        self.sync_scene(scene);
    }

    #[must_use]
    pub const fn selection(&self) -> Option<TextSelection> {
        self.selection
    }

    #[must_use]
    pub fn selection_rects(&self) -> &[Rect] {
        &self.selection_rects
    }

    #[must_use]
    pub fn retained_capacity_bytes(&self) -> usize {
        self.selection_rects
            .capacity()
            .saturating_mul(std::mem::size_of::<Rect>())
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.selection = None;
            self.pressed = None;
            self.selection_rects.clear();
        }
    }

    pub fn pointer_down(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
        extend: bool,
    ) -> TextSelectionOutcome {
        self.sync_scene(scene);
        if !self.active || button != PointerButton::Primary {
            self.pressed = None;
            return TextSelectionOutcome::default();
        }
        let Some(hit) = hit_text_position(scene, viewport, position) else {
            self.pressed = None;
            if !extend {
                return self.replace_selection(scene, None);
            }
            return TextSelectionOutcome::default();
        };
        let anchor = if extend {
            self.selection.map_or(hit, |selection| selection.anchor)
        } else {
            hit
        };
        self.pressed = Some(TextPress {
            position,
            anchor,
            extends_existing: extend && self.selection.is_some(),
            dragged: false,
        });
        TextSelectionOutcome::default()
    }

    pub fn pointer_moved(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        position: Point,
    ) -> TextSelectionOutcome {
        self.sync_scene(scene);
        if !self.active {
            return TextSelectionOutcome::default();
        }
        let Some(press) = self.pressed.as_mut() else {
            return TextSelectionOutcome::default();
        };
        let mut drag_started = false;
        if !press.dragged && exceeds_drag_threshold(press.position, position) {
            press.dragged = true;
            drag_started = true;
        }
        if !press.dragged {
            return TextSelectionOutcome::default();
        }
        let anchor = press.anchor;
        let Some(focus) = hit_text_position(scene, viewport, position) else {
            return TextSelectionOutcome {
                drag_started,
                ..TextSelectionOutcome::default()
            };
        };
        let changed = self.replace_selection(scene, Some(TextSelection { anchor, focus }));
        TextSelectionOutcome {
            changed: changed.changed,
            drag_started,
        }
    }

    /// A short click on a link leaves caret placement to the link activation controller.
    pub fn pointer_up(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
        link_activated: bool,
    ) -> TextSelectionOutcome {
        self.sync_scene(scene);
        let Some(mut press) = self.pressed.take() else {
            return TextSelectionOutcome::default();
        };
        if !self.active || button != PointerButton::Primary {
            return TextSelectionOutcome::default();
        }
        if exceeds_drag_threshold(press.position, position) {
            press.dragged = true;
        }
        let Some(focus) = hit_text_position(scene, viewport, position) else {
            return TextSelectionOutcome::default();
        };
        if press.dragged {
            return self.replace_selection(
                scene,
                Some(TextSelection {
                    anchor: press.anchor,
                    focus,
                }),
            );
        }
        if link_activated {
            return TextSelectionOutcome::default();
        }
        let anchor = if press.extends_existing {
            self.selection.map_or(focus, |selection| selection.anchor)
        } else {
            focus
        };
        self.replace_selection(scene, Some(TextSelection { anchor, focus }))
    }

    pub fn cancel(&mut self) -> bool {
        self.pressed = None;
        let changed = self.selection.take().is_some();
        self.selection_rects.clear();
        changed
    }

    pub fn pointer_left(&mut self) {
        self.pressed = None;
    }

    /// Creates clipboard text only when the caller handles an explicit Copy gesture.
    #[must_use]
    pub fn copy_selection(&self, scene: &Scene) -> Option<String> {
        let selection = self.selection?;
        if !self.active
            || self.scene_generation != Some(scene.generation())
            || selection.anchor.scene_generation != scene.generation()
            || selection.focus.scene_generation != scene.generation()
            || selection.is_collapsed()
        {
            return None;
        }
        copy_selected_text(scene, selection)
    }

    fn replace_selection(
        &mut self,
        scene: &Scene,
        selection: Option<TextSelection>,
    ) -> TextSelectionOutcome {
        let changed = self.selection != selection;
        if changed {
            self.selection = selection;
            self.selection_rects.clear();
            if let Some(selection) = selection {
                build_selection_rects(scene, selection, &mut self.selection_rects);
            }
        }
        TextSelectionOutcome {
            changed,
            drag_started: false,
        }
    }

    fn sync_scene(&mut self, scene: &Scene) {
        if self.scene_generation != Some(scene.generation()) {
            self.scene_generation = Some(scene.generation());
            self.selection = None;
            self.pressed = None;
            self.selection_rects.clear();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageSelection {
    pub node: NodeId,
    pub resource: Option<ImageResourceId>,
    pub alt_text: Option<TextResourceId>,
    pub rect: Rect,
    pub scene_generation: SceneGeneration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageSelectionOutcome {
    pub changed: bool,
    pub drag_started: bool,
    pub targeted_image: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ImagePress {
    position: Point,
    selection: ImageSelection,
    dragged: bool,
}

#[derive(Debug)]
pub struct ImageSelectionController {
    scene_generation: Option<SceneGeneration>,
    selection: Option<ImageSelection>,
    pressed: Option<ImagePress>,
    active: bool,
    selection_rects: Vec<Rect>,
}

impl Default for ImageSelectionController {
    fn default() -> Self {
        Self {
            scene_generation: None,
            selection: None,
            pressed: None,
            active: true,
            selection_rects: Vec::with_capacity(4),
        }
    }
}

impl ImageSelectionController {
    #[must_use]
    pub const fn selection(&self) -> Option<ImageSelection> {
        self.selection
    }

    #[must_use]
    pub fn selection_rects(&self) -> &[Rect] {
        &self.selection_rects
    }

    #[must_use]
    pub fn retained_capacity_bytes(&self) -> usize {
        self.selection_rects
            .capacity()
            .saturating_mul(std::mem::size_of::<Rect>())
    }

    #[must_use]
    pub const fn has_pending_gesture(&self) -> bool {
        self.pressed.is_some()
    }

    #[must_use]
    pub fn copy_alt_text(&self, scene: &Scene) -> Option<String> {
        let selection = self.selected_image(scene)?;
        let source = selection.alt_text?;
        let alt = scene.text_source(source)?;
        (!alt.is_empty()).then(|| alt.to_owned())
    }

    #[must_use]
    pub fn selected_image(&self, scene: &Scene) -> Option<ImageSelection> {
        let selection = self.selection?;
        (self.scene_generation == Some(scene.generation())
            && selection.scene_generation == scene.generation())
        .then_some(selection)
    }

    pub fn scene_changed(&mut self, scene: &Scene) {
        self.sync_scene(scene);
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.selection = None;
            self.pressed = None;
            self.selection_rects.clear();
        }
    }

    pub fn pointer_down(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
    ) -> ImageSelectionOutcome {
        self.sync_scene(scene);
        if !self.active || button != PointerButton::Primary {
            self.pressed = None;
            return ImageSelectionOutcome::default();
        }
        let Some(region) = hit_image_region(scene, viewport, position) else {
            self.pressed = None;
            return ImageSelectionOutcome {
                changed: self.replace_selection(None),
                ..ImageSelectionOutcome::default()
            };
        };
        self.pressed = Some(ImagePress {
            position,
            selection: ImageSelection {
                node: region.node,
                resource: region.resource,
                alt_text: region.alt_text,
                rect: region.rect,
                scene_generation: scene.generation(),
            },
            dragged: false,
        });
        ImageSelectionOutcome {
            targeted_image: true,
            ..ImageSelectionOutcome::default()
        }
    }

    pub fn pointer_moved(&mut self, scene: &Scene, position: Point) -> ImageSelectionOutcome {
        self.sync_scene(scene);
        if !self.active {
            return ImageSelectionOutcome::default();
        }
        let Some(press) = self.pressed.as_mut() else {
            return ImageSelectionOutcome::default();
        };
        let mut drag_started = false;
        if !press.dragged && exceeds_drag_threshold(press.position, position) {
            press.dragged = true;
            drag_started = true;
        }
        if !press.dragged {
            return ImageSelectionOutcome {
                targeted_image: true,
                ..ImageSelectionOutcome::default()
            };
        }
        let selection = press.selection;
        ImageSelectionOutcome {
            changed: self.replace_selection(Some(selection)),
            drag_started,
            targeted_image: true,
        }
    }

    /// A short click on a linked image leaves activation to the link controller. A drag selects
    /// the image even when it is linked.
    pub fn pointer_up(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
        link_activated: bool,
    ) -> ImageSelectionOutcome {
        self.sync_scene(scene);
        let Some(mut press) = self.pressed.take() else {
            return ImageSelectionOutcome::default();
        };
        if !self.active || button != PointerButton::Primary {
            return ImageSelectionOutcome::default();
        }
        if exceeds_drag_threshold(press.position, position) {
            press.dragged = true;
        }
        if press.dragged {
            return ImageSelectionOutcome {
                changed: self.replace_selection(Some(press.selection)),
                drag_started: true,
                targeted_image: true,
            };
        }
        if link_activated {
            return ImageSelectionOutcome {
                changed: self.replace_selection(None),
                targeted_image: true,
                ..ImageSelectionOutcome::default()
            };
        }
        if hit_image_region(scene, viewport, position)
            .is_none_or(|region| region.node != press.selection.node)
        {
            return ImageSelectionOutcome {
                targeted_image: true,
                ..ImageSelectionOutcome::default()
            };
        }
        ImageSelectionOutcome {
            changed: self.replace_selection(Some(press.selection)),
            targeted_image: true,
            ..ImageSelectionOutcome::default()
        }
    }

    pub fn pointer_left(&mut self) {
        self.pressed = None;
    }

    pub fn cancel(&mut self) -> bool {
        self.pressed = None;
        let changed = self.selection.take().is_some();
        self.selection_rects.clear();
        changed
    }

    fn replace_selection(&mut self, selection: Option<ImageSelection>) -> bool {
        if self.selection == selection {
            return false;
        }
        self.selection = selection;
        self.selection_rects.clear();
        if let Some(selection) = selection {
            append_image_outline(selection.rect, &mut self.selection_rects);
        }
        true
    }

    fn sync_scene(&mut self, scene: &Scene) {
        if self.scene_generation != Some(scene.generation()) {
            self.scene_generation = Some(scene.generation());
            self.selection = None;
            self.pressed = None;
            self.selection_rects.clear();
        }
    }
}

fn hit_image_region(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<ImageHitRegion> {
    let point = viewport.page_position(window_position)?;
    scene
        .hit_test_image_region(point, Point::default())
        .copied()
}

fn append_image_outline(rect: Rect, output: &mut Vec<Rect>) {
    if !rect.origin.x.is_finite()
        || !rect.origin.y.is_finite()
        || !rect.size.width.is_finite()
        || !rect.size.height.is_finite()
        || rect.size.width <= 0.0
        || rect.size.height <= 0.0
    {
        return;
    }
    let stroke = 2.0_f32
        .min(rect.size.width / 2.0)
        .min(rect.size.height / 2.0);
    let middle_height = (rect.size.height - stroke * 2.0).max(0.0);
    output.extend_from_slice(&[
        Rect::new(rect.origin.x, rect.origin.y, rect.size.width, stroke),
        Rect::new(
            rect.origin.x,
            rect.origin.y + rect.size.height - stroke,
            rect.size.width,
            stroke,
        ),
        Rect::new(rect.origin.x, rect.origin.y + stroke, stroke, middle_height),
        Rect::new(
            rect.origin.x + rect.size.width - stroke,
            rect.origin.y + stroke,
            stroke,
            middle_height,
        ),
    ]);
}

fn hit_text_position(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<TextPosition> {
    let point = viewport.page_position(window_position)?;
    let region = scene
        .text_hit_regions()
        .iter()
        .rev()
        .find(|region| region.rect.contains(point))?;
    let source = scene.text_source(region.source)?;
    let start = region.range.start as usize;
    let end = start.checked_add(region.range.len as usize)?;
    let text = source.get(start..end)?;
    let local_x = (point.x - region.rect.origin.x).clamp(0.0, region.rect.size.width);
    let offset = region
        .shaped_text
        .and_then(|shaped_id| scene.shaped_text(shaped_id))
        .and_then(|shaped| shaped_caret_offset(shaped, region.range, local_x))
        .or_else(|| fallback_caret_offset(text, start, region.rect.size.width, local_x))?;
    let offset = nearest_grapheme_boundary(source, offset, start, end)?;
    let offset = u32::try_from(offset).ok()?;
    source
        .is_char_boundary(offset as usize)
        .then_some(TextPosition {
            node: region.node,
            source: region.source,
            offset,
            scene_generation: scene.generation(),
        })
}

fn nearest_grapheme_boundary(
    source: &str,
    candidate: usize,
    range_start: usize,
    range_end: usize,
) -> Option<usize> {
    let text = source.get(range_start..range_end)?;
    let candidate = candidate.clamp(range_start, range_end);
    let mut previous = range_start;
    for (relative_start, grapheme) in text.grapheme_indices(true) {
        let start = range_start + relative_start;
        if candidate == start {
            return Some(start);
        }
        let end = start + grapheme.len();
        if candidate < end {
            return Some(if candidate - start <= end - candidate {
                start
            } else {
                end
            });
        }
        previous = end;
    }
    Some(previous)
}

fn shaped_caret_offset(shaped: &ShapedText, range: TextRange, x: f32) -> Option<usize> {
    let mut run_origin = 0.0;
    let mut nearest = None;
    for run in &shaped.runs {
        let run_advance = run
            .glyphs
            .iter()
            .map(|glyph| glyph.x_advance.abs())
            .sum::<f32>();
        let rtl = run.direction == TextDirection::RightToLeft;
        let mut cursor = if rtl {
            run_origin + run_advance
        } else {
            run_origin
        };
        let mut index = 0;
        while index < run.glyphs.len() {
            let glyph = run.glyphs[index];
            let cluster = glyph.cluster;
            let mut advance = 0.0;
            while index < run.glyphs.len()
                && run.glyphs[index].cluster.start == cluster.start
                && run.glyphs[index].cluster.len == cluster.len
            {
                advance += run.glyphs[index].x_advance.abs();
                index += 1;
            }
            if cluster.len == 0 {
                cursor += if rtl { -advance } else { advance };
                continue;
            }
            let (left, right) = if rtl {
                let right = cursor;
                cursor -= advance;
                (cursor, right)
            } else {
                let left = cursor;
                cursor += advance;
                (left, cursor)
            };
            let local_start = cluster.start as usize;
            let local_end = local_start.checked_add(cluster.len as usize)?;
            if local_end > range.len as usize {
                continue;
            }
            let source_start = range.start as usize + local_start;
            let source_end = range.start as usize + local_end;
            let (left_offset, right_offset) = if rtl {
                (source_end, source_start)
            } else {
                (source_start, source_end)
            };
            consider_caret(&mut nearest, left, left_offset, x);
            consider_caret(&mut nearest, right, right_offset, x);
        }
        run_origin += run_advance;
    }
    nearest.map(|(_, offset)| offset)
}

fn consider_caret(nearest: &mut Option<(f32, usize)>, x: f32, offset: usize, target_x: f32) {
    let distance = (target_x - x).abs();
    if nearest.is_none_or(|(best, _)| distance < best) {
        *nearest = Some((distance, offset));
    }
}

fn fallback_caret_offset(text: &str, source_start: usize, width: f32, x: f32) -> Option<usize> {
    let grapheme_count = text.graphemes(true).count();
    if grapheme_count == 0 {
        return Some(source_start);
    }
    let cell_width = width / grapheme_count as f32;
    let mut nearest = (f32::INFINITY, source_start);
    let mut x_position = 0.0;
    let mut byte_position = source_start;
    for (index, grapheme) in text.graphemes(true).enumerate() {
        let next_x = if index + 1 == grapheme_count {
            width
        } else {
            x_position + cell_width
        };
        let next_byte = byte_position + grapheme.len();
        if (x - x_position).abs() < nearest.0 {
            nearest = ((x - x_position).abs(), byte_position);
        }
        if (x - next_x).abs() < nearest.0 {
            nearest = ((x - next_x).abs(), next_byte);
        }
        x_position = next_x;
        byte_position = next_byte;
    }
    Some(nearest.1)
}

fn copy_selected_text(scene: &Scene, selection: TextSelection) -> Option<String> {
    let anchor_index = scene.copy_text_nodes().iter().position(|node| {
        node.source == selection.anchor.source && node.node == selection.anchor.node
    })?;
    let focus_index = scene.copy_text_nodes().iter().position(|node| {
        node.source == selection.focus.source && node.node == selection.focus.node
    })?;
    let (start_index, start_offset, end_index, end_offset) =
        if (anchor_index, selection.anchor.offset) <= (focus_index, selection.focus.offset) {
            (
                anchor_index,
                selection.anchor.offset as usize,
                focus_index,
                selection.focus.offset as usize,
            )
        } else {
            (
                focus_index,
                selection.focus.offset as usize,
                anchor_index,
                selection.anchor.offset as usize,
            )
        };
    let mut output = String::new();
    let mut pending_collapsible_whitespace = false;
    for (index, node) in scene.copy_text_nodes()[start_index..=end_index]
        .iter()
        .enumerate()
    {
        let absolute_index = start_index + index;
        let source = scene.text_source(node.source)?;
        let start = if absolute_index == start_index {
            start_offset
        } else {
            0
        };
        let end = if absolute_index == end_index {
            end_offset
        } else {
            source.len()
        };
        if node.hard_breaks_before > 0 {
            pending_collapsible_whitespace = false;
            while output
                .chars()
                .next_back()
                .is_some_and(is_collapsible_copy_whitespace)
            {
                output.pop();
            }
            if !output.is_empty() {
                for _ in 0..node.hard_breaks_before {
                    output.push('\n');
                }
            }
        }
        let selected = source.get(start..end)?;
        for character in selected.chars() {
            if is_collapsible_copy_whitespace(character) {
                pending_collapsible_whitespace = true;
            } else {
                if pending_collapsible_whitespace && !output.is_empty() && !output.ends_with('\n') {
                    output.push(' ');
                }
                pending_collapsible_whitespace = false;
                output.push(character);
            }
        }
    }
    Some(output)
}

fn is_collapsible_copy_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}

fn build_selection_rects(scene: &Scene, selection: TextSelection, rects: &mut Vec<Rect>) {
    let Some(anchor_index) = scene.copy_text_nodes().iter().position(|node| {
        node.source == selection.anchor.source && node.node == selection.anchor.node
    }) else {
        return;
    };
    let Some(focus_index) = scene.copy_text_nodes().iter().position(|node| {
        node.source == selection.focus.source && node.node == selection.focus.node
    }) else {
        return;
    };
    let (start_source, start_offset, end_source, end_offset) =
        if (anchor_index, selection.anchor.offset) <= (focus_index, selection.focus.offset) {
            (
                selection.anchor.source.index(),
                selection.anchor.offset as usize,
                selection.focus.source.index(),
                selection.focus.offset as usize,
            )
        } else {
            (
                selection.focus.source.index(),
                selection.focus.offset as usize,
                selection.anchor.source.index(),
                selection.anchor.offset as usize,
            )
        };
    for region in scene.text_hit_regions() {
        let source_index = region.source.index();
        if source_index < start_source || source_index > end_source {
            continue;
        }
        let region_start = region.range.start as usize;
        let region_end = region_start.saturating_add(region.range.len as usize);
        let selected_start = if source_index == start_source {
            start_offset.max(region_start)
        } else {
            region_start
        };
        let selected_end = if source_index == end_source {
            end_offset.min(region_end)
        } else {
            region_end
        };
        if selected_start >= selected_end {
            continue;
        }
        if let Some(rect) = selection_rect_for_region(scene, region, selected_start, selected_end) {
            if let Some(previous) = rects.last_mut() {
                if previous.origin.y == rect.origin.y
                    && previous.size.height == rect.size.height
                    && previous.origin.x + previous.size.width >= rect.origin.x
                {
                    let right = (previous.origin.x + previous.size.width)
                        .max(rect.origin.x + rect.size.width);
                    previous.origin.x = previous.origin.x.min(rect.origin.x);
                    previous.size.width = right - previous.origin.x;
                    continue;
                }
            }
            rects.push(rect);
        }
    }
}

fn selection_rect_for_region(
    scene: &Scene,
    region: &acro_paint::TextHitRegion,
    selected_start: usize,
    selected_end: usize,
) -> Option<Rect> {
    let source = scene.text_source(region.source)?;
    let start = region.range.start as usize;
    let end = start.checked_add(region.range.len as usize)?;
    let text = source.get(start..end)?;
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    if let Some(shaped) = region.shaped_text.and_then(|id| scene.shaped_text(id)) {
        let mut run_origin = 0.0;
        for run in &shaped.runs {
            let run_advance = run
                .glyphs
                .iter()
                .map(|glyph| glyph.x_advance.abs())
                .sum::<f32>();
            let rtl = run.direction == TextDirection::RightToLeft;
            let mut cursor = if rtl {
                run_origin + run_advance
            } else {
                run_origin
            };
            let mut index = 0;
            while index < run.glyphs.len() {
                let glyph = run.glyphs[index];
                let cluster = glyph.cluster;
                let mut advance = 0.0;
                while index < run.glyphs.len()
                    && run.glyphs[index].cluster.start == cluster.start
                    && run.glyphs[index].cluster.len == cluster.len
                {
                    advance += run.glyphs[index].x_advance.abs();
                    index += 1;
                }
                if cluster.len == 0 {
                    cursor += if rtl { -advance } else { advance };
                    continue;
                }
                let (left, right) = if rtl {
                    let right = cursor;
                    cursor -= advance;
                    (cursor, right)
                } else {
                    let left = cursor;
                    cursor += advance;
                    (left, cursor)
                };
                let cluster_start = start + cluster.start as usize;
                let cluster_end = cluster_start.saturating_add(cluster.len as usize);
                if cluster_start < selected_end && selected_start < cluster_end {
                    min_x = min_x.min(left);
                    max_x = max_x.max(right);
                }
            }
            run_origin += run_advance;
        }
    } else {
        let count = text.graphemes(true).count();
        if count == 0 {
            return None;
        }
        let cell_width = region.rect.size.width / count as f32;
        let mut offset = start;
        for (index, grapheme) in text.graphemes(true).enumerate() {
            let next_offset = offset + grapheme.len();
            if offset < selected_end && selected_start < next_offset {
                min_x = min_x.min(index as f32 * cell_width);
                max_x = max_x.max((index + 1) as f32 * cell_width);
            }
            offset = next_offset;
        }
    }
    (min_x.is_finite() && max_x > min_x).then_some(Rect::new(
        region.rect.origin.x + min_x,
        region.rect.origin.y,
        max_x - min_x,
        region.rect.size.height,
    ))
}

fn hit_target(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<&acro_paint::LinkHitRegion> {
    let page_position = viewport.page_position(window_position)?;
    scene.hit_test_link_region(page_position, Point::default())
}

fn exceeds_drag_threshold(start: Point, current: Point) -> bool {
    if !point_is_finite(start) || !point_is_finite(current) {
        return true;
    }
    let delta_x = current.x - start.x;
    let delta_y = current.y - start.y;
    delta_x * delta_x + delta_y * delta_y > DRAG_CANCEL_DISTANCE * DRAG_CANCEL_DISTANCE
}

fn point_is_finite(point: Point) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acro_foundation::NodeId;
    use acro_geometry::{Point, Rect};
    use acro_layout::CopyTextNode;
    use acro_paint::{ImageHitRegion, LinkHitRegion, TextHitRegion};
    use acro_platform::PointerButton;
    use acro_scene::Scene;
    use acro_text::{
        FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange,
        TextResourcesBuilder,
    };

    use super::{
        ContentViewport, ImageSelectionController, LinkInteractionController, TextPosition,
        TextSelection, TextSelectionController, copy_selected_text, hit_text_position,
    };

    fn scene_with_links(links: &[(usize, &str, Rect)]) -> Scene {
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            link_hit_regions: links
                .iter()
                .map(|(node, target, rect)| LinkHitRegion {
                    target_node: NodeId::from_index(*node).unwrap(),
                    rect: *rect,
                    target: Arc::from(*target),
                })
                .collect(),
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn scene_with_text(nodes: &[(usize, &str, Rect, u32)]) -> Scene {
        let mut resources = TextResourcesBuilder::default();
        let mut text_hit_regions = Vec::new();
        let mut copy_text_nodes = Vec::new();
        for (node, text, rect, hard_breaks_before) in nodes {
            let source = resources.push(text).unwrap();
            let node = NodeId::from_index(*node).unwrap();
            copy_text_nodes.push(CopyTextNode {
                node,
                source,
                hard_breaks_before: *hard_breaks_before,
            });
            if rect.size.width > 0.0 && rect.size.height > 0.0 {
                text_hit_regions.push(TextHitRegion {
                    node,
                    source,
                    range: TextRange {
                        start: 0,
                        len: u32::try_from(text.len()).unwrap(),
                    },
                    shaped_text: None,
                    rect: *rect,
                });
            }
        }
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions,
            copy_text_nodes,
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn scene_with_images(images: &[(usize, Rect, Option<&str>)], links: &[(usize, &str)]) -> Scene {
        let mut text_sources = TextResourcesBuilder::default();
        let image_hit_regions = images
            .iter()
            .map(|(node, rect, alt)| ImageHitRegion {
                node: NodeId::from_index(*node).unwrap(),
                resource: None,
                alt_text: alt.map(|alt| text_sources.push(alt).unwrap()),
                rect: *rect,
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: text_sources.finish(),
            image_hit_regions,
            link_hit_regions: links
                .iter()
                .map(|(node, target)| LinkHitRegion {
                    target_node: NodeId::from_index(*node).unwrap(),
                    rect: images
                        .iter()
                        .find(|(image_node, _, _)| image_node == node)
                        .unwrap()
                        .1,
                    target: Arc::from(*target),
                })
                .collect(),
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn viewport() -> ContentViewport {
        ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::default())
    }

    #[test]
    fn pointer_coordinates_apply_inset_scroll_and_clip_to_the_content_viewport() {
        let scene = scene_with_links(&[(2, "/inset", Rect::new(30.0, 40.0, 20.0, 10.0))]);
        let viewport =
            ContentViewport::new(Rect::new(10.0, 5.0, 60.0, 40.0), Point::new(20.0, 30.0));
        let mut controller = LinkInteractionController::default();

        controller.pointer_moved(&scene, viewport, Point::new(20.0, 15.0));
        assert_eq!(
            controller.hovered_link(),
            Some(NodeId::from_index(2).unwrap())
        );
        controller.pointer_moved(&scene, viewport, Point::new(9.0, 15.0));
        assert_eq!(controller.hovered_link(), None);
        controller.pointer_moved(&scene, viewport, Point::new(70.0, 15.0));
        assert_eq!(controller.hovered_link(), None);
    }

    #[test]
    fn negative_scroll_offsets_and_negative_document_rectangles_are_supported() {
        let scene = scene_with_links(&[(0, "/negative", Rect::new(-5.0, -15.0, 10.0, 10.0))]);
        let viewport =
            ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::new(-10.0, -20.0));
        let mut controller = LinkInteractionController::default();

        controller.pointer_moved(&scene, viewport, Point::new(5.0, 5.0));
        assert_eq!(
            controller.hovered_link(),
            Some(NodeId::from_index(0).unwrap())
        );
    }

    #[test]
    fn stationary_hover_retargets_after_scroll_without_rebuilding_the_scene() {
        let scene = scene_with_links(&[
            (0, "/before", Rect::new(10.0, 10.0, 20.0, 10.0)),
            (1, "/after", Rect::new(10.0, 30.0, 20.0, 10.0)),
        ]);
        let generation = scene.generation();
        let mut controller = LinkInteractionController::default();
        controller.pointer_moved(&scene, viewport(), Point::new(12.0, 12.0));
        assert_eq!(
            controller.hovered_link(),
            Some(NodeId::from_index(0).unwrap())
        );

        assert!(controller.refresh_hover(
            &scene,
            ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::new(0.0, 20.0),),
        ));
        assert_eq!(
            controller.hovered_link(),
            Some(NodeId::from_index(1).unwrap())
        );
        assert_eq!(scene.generation(), generation);
    }

    #[test]
    fn overlapping_links_resolve_to_the_last_painted_region() {
        let scene = scene_with_links(&[
            (0, "/behind", Rect::new(10.0, 10.0, 20.0, 20.0)),
            (1, "/front", Rect::new(15.0, 15.0, 20.0, 20.0)),
        ]);
        let mut controller = LinkInteractionController::default();

        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(16.0, 16.0),
        );
        let outcome = controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(16.0, 16.0),
        );

        assert_eq!(outcome.activated_link.unwrap().href.as_ref(), "/front");
    }

    #[test]
    fn drag_secondary_and_other_buttons_do_not_activate_links() {
        let scene = scene_with_links(&[(0, "/link", Rect::new(10.0, 10.0, 60.0, 20.0))]);
        let mut controller = LinkInteractionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(12.0, 12.0),
        );
        let movement = controller.pointer_moved(&scene, viewport(), Point::new(17.0, 12.0));
        assert!(movement.drag_started);
        assert!(
            controller
                .pointer_up(
                    &scene,
                    viewport(),
                    PointerButton::Primary,
                    Point::new(17.0, 12.0)
                )
                .activated_link
                .is_none()
        );

        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Secondary,
            Point::new(12.0, 12.0),
        );
        let context = controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Secondary,
            Point::new(12.0, 12.0),
        );
        assert_eq!(context.context_link.unwrap().href.as_ref(), "/link");

        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Middle,
            Point::new(12.0, 12.0),
        );
        assert!(
            controller
                .pointer_up(
                    &scene,
                    viewport(),
                    PointerButton::Middle,
                    Point::new(12.0, 12.0)
                )
                .activated_link
                .is_none()
        );
    }

    #[test]
    fn scene_replacement_cancels_a_still_matching_gesture() {
        let mut scene = scene_with_links(&[(0, "/same", Rect::new(10.0, 10.0, 60.0, 20.0))]);
        let mut controller = LinkInteractionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(12.0, 12.0),
        );
        scene.replace(&acro_paint::DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(0).unwrap(),
                rect: Rect::new(10.0, 10.0, 60.0, 20.0),
                target: Arc::from("/same"),
            }],
            ..acro_paint::DisplayList::default()
        });

        assert!(
            controller
                .pointer_up(
                    &scene,
                    viewport(),
                    PointerButton::Primary,
                    Point::new(12.0, 12.0)
                )
                .activated_link
                .is_none()
        );
    }

    #[test]
    fn pointer_leave_and_deactivation_cancel_stale_gestures() {
        let scene = scene_with_links(&[(0, "/link", Rect::new(10.0, 10.0, 60.0, 20.0))]);
        let mut controller = LinkInteractionController::default();
        controller.pointer_moved(&scene, viewport(), Point::new(12.0, 12.0));
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(12.0, 12.0),
        );

        assert!(controller.pointer_left().hover_changed);
        assert_eq!(controller.hovered_link(), None);
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(12.0, 12.0),
        );
        controller.set_active(false);
        assert!(
            controller
                .pointer_up(
                    &scene,
                    viewport(),
                    PointerButton::Primary,
                    Point::new(12.0, 12.0)
                )
                .activated_link
                .is_none()
        );
    }

    #[test]
    fn keyboard_focus_uses_dom_order_and_enter_returns_a_typed_request() {
        let scene = scene_with_links(&[
            (3, "/third", Rect::new(50.0, 10.0, 20.0, 10.0)),
            (1, "/first", Rect::new(10.0, 10.0, 20.0, 10.0)),
            (2, "/second", Rect::new(30.0, 10.0, 20.0, 10.0)),
        ]);
        let mut controller = LinkInteractionController::default();

        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(
            controller.focused_link(),
            Some(NodeId::from_index(1).unwrap())
        );
        assert_eq!(
            controller
                .activate_focused_link(&scene)
                .unwrap()
                .href
                .as_ref(),
            "/first"
        );
        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(
            controller.focused_link(),
            Some(NodeId::from_index(2).unwrap())
        );
        assert!(controller.focus_next_link(&scene, true));
        assert_eq!(
            controller.focused_link(),
            Some(NodeId::from_index(1).unwrap())
        );
    }

    #[test]
    fn fallback_text_hits_stop_only_at_grapheme_boundaries() {
        let scene = scene_with_text(&[(0, "Aé👩‍💻B", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let viewport = viewport();

        let positions = [
            (1.0, 0),
            (11.0, 1),
            (19.0, 3),
            (21.0, 3),
            (29.0, 14),
            (39.0, 15),
        ];
        for (x, offset) in positions {
            assert_eq!(
                hit_text_position(&scene, viewport, Point::new(x, 5.0))
                    .unwrap()
                    .offset,
                offset
            );
        }

        let scene = scene_with_text(&[(0, "e\u{301}界", Rect::new(0.0, 0.0, 20.0, 10.0), 0)]);
        assert_eq!(
            hit_text_position(&scene, viewport, Point::new(4.0, 5.0))
                .unwrap()
                .offset,
            0
        );
        assert_eq!(
            hit_text_position(&scene, viewport, Point::new(11.0, 5.0))
                .unwrap()
                .offset,
            3
        );
        assert_eq!(
            hit_text_position(&scene, viewport, Point::new(19.0, 5.0))
                .unwrap()
                .offset,
            6
        );
    }

    #[test]
    fn shaped_rtl_hits_follow_visual_cluster_advances_and_logical_offsets() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("אב").unwrap();
        let shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::RightToLeft,
                    source_range: TextRange { start: 0, len: 4 },
                    glyphs: vec![
                        ShapedGlyph {
                            glyph_id: 1,
                            cluster: TextRange { start: 0, len: 2 },
                            x_advance: 10.0,
                            y_advance: 0.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 2,
                            cluster: TextRange { start: 2, len: 2 },
                            x_advance: 10.0,
                            y_advance: 0.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                    ],
                }],
                advance: 20.0,
                line_height: 10.0,
                ascent: 8.0,
                descent: 2.0,
                primary_ascent: 8.0,
                primary_descent: 2.0,
            }))
            .unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: NodeId::from_index(0).unwrap(),
                source,
                range: TextRange { start: 0, len: 4 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
            }],
            copy_text_nodes: vec![CopyTextNode {
                node: NodeId::from_index(0).unwrap(),
                source,
                hard_breaks_before: 0,
            }],
            ..acro_paint::DisplayList::default()
        });

        assert_eq!(
            hit_text_position(&scene, viewport(), Point::new(19.0, 5.0))
                .unwrap()
                .offset,
            0
        );
        assert_eq!(
            hit_text_position(&scene, viewport(), Point::new(1.0, 5.0))
                .unwrap()
                .offset,
            4
        );
    }

    #[test]
    fn mixed_rtl_ltr_drag_preserves_pointer_direction_and_copies_logical_order() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("אב 12").unwrap();
        let rtl_shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::RightToLeft,
                    source_range: TextRange { start: 0, len: 4 },
                    glyphs: vec![
                        ShapedGlyph {
                            glyph_id: 1,
                            cluster: TextRange { start: 0, len: 2 },
                            x_advance: 20.0,
                            y_advance: 0.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 2,
                            cluster: TextRange { start: 2, len: 2 },
                            x_advance: 20.0,
                            y_advance: 0.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                    ],
                }],
                advance: 40.0,
                line_height: 10.0,
                ascent: 8.0,
                descent: 2.0,
                primary_ascent: 8.0,
                primary_descent: 2.0,
            }))
            .unwrap();
        let ltr_shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 2 },
                    glyphs: vec![
                        ShapedGlyph {
                            glyph_id: 3,
                            cluster: TextRange { start: 0, len: 1 },
                            x_advance: 10.0,
                            y_advance: 0.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 4,
                            cluster: TextRange { start: 1, len: 1 },
                            x_advance: 10.0,
                            y_advance: 0.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                    ],
                }],
                advance: 20.0,
                line_height: 10.0,
                ascent: 8.0,
                descent: 2.0,
                primary_ascent: 8.0,
                primary_descent: 2.0,
            }))
            .unwrap();
        let node = NodeId::from_index(0).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![
                TextHitRegion {
                    node,
                    source,
                    range: TextRange { start: 5, len: 2 },
                    shaped_text: Some(ltr_shaped),
                    rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                },
                TextHitRegion {
                    node,
                    source,
                    range: TextRange { start: 0, len: 4 },
                    shaped_text: Some(rtl_shaped),
                    rect: Rect::new(20.0, 0.0, 40.0, 10.0),
                },
            ],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
            }],
            ..acro_paint::DisplayList::default()
        });
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(19.0, 5.0),
            false,
        );
        controller.pointer_moved(&scene, viewport(), Point::new(59.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(59.0, 5.0),
            false,
        );

        let selection = controller.selection().unwrap();
        assert_eq!(selection.anchor.offset, 7);
        assert_eq!(selection.focus.offset, 0);
        assert_eq!(controller.copy_selection(&scene).as_deref(), Some("אב 12"));
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(0.0, 0.0, 60.0, 10.0)]
        );
    }

    #[test]
    fn shaped_ligature_cluster_does_not_expose_an_interior_caret() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("fi").unwrap();
        let shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 2 },
                    glyphs: vec![ShapedGlyph {
                        glyph_id: 3,
                        cluster: TextRange { start: 0, len: 2 },
                        x_advance: 20.0,
                        y_advance: 0.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    }],
                }],
                advance: 20.0,
                line_height: 10.0,
                ascent: 8.0,
                descent: 2.0,
                primary_ascent: 8.0,
                primary_descent: 2.0,
            }))
            .unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node: NodeId::from_index(0).unwrap(),
                source,
                range: TextRange { start: 0, len: 2 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
            }],
            copy_text_nodes: vec![CopyTextNode {
                node: NodeId::from_index(0).unwrap(),
                source,
                hard_breaks_before: 0,
            }],
            ..acro_paint::DisplayList::default()
        });

        let offsets = [
            hit_text_position(&scene, viewport(), Point::new(1.0, 5.0))
                .unwrap()
                .offset,
            hit_text_position(&scene, viewport(), Point::new(19.0, 5.0))
                .unwrap()
                .offset,
        ];
        assert_eq!(offsets, [0, 2]);
    }

    #[test]
    fn drag_selection_copies_dom_order_text_and_marks_hard_line_breaks() {
        let scene = scene_with_text(&[
            (0, "first", Rect::new(0.0, 0.0, 50.0, 10.0), 0),
            (1, " ", Rect::new(50.0, 0.0, 0.0, 10.0), 0),
            (2, "second", Rect::new(0.0, 20.0, 60.0, 10.0), 1),
        ]);
        let mut controller = TextSelectionController::default();

        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        assert!(
            controller
                .pointer_moved(&scene, viewport(), Point::new(59.0, 25.0))
                .drag_started
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(59.0, 25.0),
            false,
        );

        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("first\nsecond")
        );
        assert!(controller.selection_rects().len() >= 2);
    }

    #[test]
    fn copy_selection_collapses_source_whitespace_and_preserves_adjacent_breaks() {
        let scene = scene_with_text(&[
            (0, "  Alpha   ", Rect::new(0.0, 0.0, 90.0, 10.0), 0),
            (1, "  Beta  ", Rect::new(0.0, 10.0, 70.0, 10.0), 0),
            (2, "  Gamma", Rect::new(0.0, 20.0, 70.0, 10.0), 2),
        ]);
        let nodes = scene.copy_text_nodes();
        let selection = TextSelection {
            anchor: TextPosition {
                node: nodes[0].node,
                source: nodes[0].source,
                offset: 0,
                scene_generation: scene.generation(),
            },
            focus: TextPosition {
                node: nodes[2].node,
                source: nodes[2].source,
                offset: 7,
                scene_generation: scene.generation(),
            },
        };

        assert_eq!(
            copy_selected_text(&scene, selection).as_deref(),
            Some("Alpha Beta\n\nGamma")
        );
    }

    #[test]
    fn linked_broken_image_click_activates_but_drag_selects_alt_and_outline() {
        let mut scene = scene_with_images(
            &[(5, Rect::new(10.0, 10.0, 20.0, 12.0), Some("broken logo"))],
            &[(5, "/logo")],
        );
        let viewport = viewport();
        let position = Point::new(15.0, 15.0);
        let mut images = ImageSelectionController::default();
        let mut links = LinkInteractionController::default();

        assert!(
            images
                .pointer_down(&scene, viewport, PointerButton::Primary, position)
                .targeted_image
        );
        links.pointer_down(&scene, viewport, PointerButton::Primary, position);
        let activated = links
            .pointer_up(&scene, viewport, PointerButton::Primary, position)
            .activated_link
            .is_some();
        assert!(activated);
        assert!(
            !images
                .pointer_up(
                    &scene,
                    viewport,
                    PointerButton::Primary,
                    position,
                    activated,
                )
                .changed
        );
        assert_eq!(images.selection(), None);

        images.pointer_down(&scene, viewport, PointerButton::Primary, position);
        links.pointer_down(&scene, viewport, PointerButton::Primary, position);
        let drag_end = Point::new(22.0, 18.0);
        images.pointer_moved(&scene, drag_end);
        links.pointer_moved(&scene, viewport, drag_end);
        let link_outcome = links.pointer_up(&scene, viewport, PointerButton::Primary, drag_end);
        assert!(link_outcome.activated_link.is_none());
        images.pointer_up(&scene, viewport, PointerButton::Primary, drag_end, false);

        let selected = images.selected_image(&scene).unwrap();
        assert_eq!(selected.node, NodeId::from_index(5).unwrap());
        assert_eq!(selected.resource, None);
        assert_eq!(
            scene.text_source(selected.alt_text.unwrap()),
            Some("broken logo")
        );
        assert_eq!(images.copy_alt_text(&scene).as_deref(), Some("broken logo"));
        assert_eq!(images.selection_rects().len(), 4);
        assert_eq!(
            images.selection_rects(),
            &[
                Rect::new(10.0, 10.0, 20.0, 2.0),
                Rect::new(10.0, 20.0, 20.0, 2.0),
                Rect::new(10.0, 12.0, 2.0, 8.0),
                Rect::new(28.0, 12.0, 2.0, 8.0),
            ]
        );

        scene.replace(&acro_paint::DisplayList::default());
        images.scene_changed(&scene);
        assert_eq!(images.selected_image(&scene), None);
        assert!(images.selection_rects().is_empty());
    }

    #[test]
    fn image_selection_respects_scroll_and_does_not_claim_a_bitmap_copy() {
        let scene = scene_with_images(&[(2, Rect::new(20.0, 30.0, 24.0, 16.0), None)], &[]);
        let mut images = ImageSelectionController::default();
        let scrolled =
            ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::new(0.0, 20.0));
        let point = Point::new(25.0, 15.0);
        images.pointer_down(&scene, scrolled, PointerButton::Primary, point);
        assert!(
            images
                .pointer_up(&scene, scrolled, PointerButton::Primary, point, false)
                .changed
        );
        assert_eq!(
            images.selection().unwrap().rect,
            Rect::new(20.0, 30.0, 24.0, 16.0)
        );
        assert_eq!(images.copy_alt_text(&scene), None);
        assert_eq!(images.selected_image(&scene).unwrap().resource, None);

        let outside = Point::new(5.0, 5.0);
        assert!(
            images
                .pointer_down(&scene, viewport(), PointerButton::Primary, outside)
                .changed
        );
        assert_eq!(images.selection(), None);
    }

    #[test]
    fn image_selection_does_not_capture_adjacent_text() {
        let mut text_sources = TextResourcesBuilder::default();
        let source = text_sources.push("word").unwrap();
        let node = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: text_sources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 4 },
                shaped_text: None,
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
            }],
            image_hit_regions: vec![ImageHitRegion {
                node: NodeId::from_index(2).unwrap(),
                resource: None,
                alt_text: None,
                rect: Rect::new(30.0, 0.0, 20.0, 10.0),
            }],
            ..acro_paint::DisplayList::default()
        });
        let mut selection = ImageSelectionController::default();

        let outcome = selection.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(10.0, 5.0),
        );
        assert!(!outcome.targeted_image);
        assert_eq!(selection.selection(), None);
    }

    #[test]
    fn selection_geometry_tracks_grapheme_offsets_and_scene_replacement_clears_it() {
        let mut scene = scene_with_text(&[(0, "abcd", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(11.0, 5.0),
            false,
        );
        controller.pointer_moved(&scene, viewport(), Point::new(29.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(29.0, 5.0),
            false,
        );

        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(10.0, 0.0, 20.0, 10.0)]
        );
        scene.replace(&acro_paint::DisplayList::default());
        controller.scene_changed(&scene);
        assert_eq!(controller.selection(), None);
        assert!(controller.selection_rects().is_empty());
        assert_eq!(controller.copy_selection(&scene), None);
    }

    #[test]
    fn shift_click_extends_the_existing_anchor_and_escape_clears_selection() {
        let scene = scene_with_text(&[(0, "abcd", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(11.0, 5.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(11.0, 5.0),
            false,
        );
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(39.0, 5.0),
            true,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(39.0, 5.0),
            false,
        );

        let selection = controller.selection().unwrap();
        assert_eq!(selection.anchor.offset, 1);
        assert_eq!(selection.focus.offset, 4);
        assert!(controller.cancel());
        assert_eq!(controller.selection(), None);
        assert!(controller.selection_rects().is_empty());
    }
}
