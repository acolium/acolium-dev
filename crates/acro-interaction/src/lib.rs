#![forbid(unsafe_code)]
//! Backend-neutral pointer and link-focus state above retained scenes.

mod accessibility;
mod scrollbar;

pub use accessibility::{
    AccessibilityFocus, AccessibilityItem, AccessibilityRole, AccessibilitySnapshot,
    accessibility_snapshot,
};
pub use scrollbar::{
    ScrollbarAxis, ScrollbarGeometry, ScrollbarLayout, ScrollbarPlacement, ScrollbarPolicy,
    ScrollbarTrackClickBehavior, ScrollbarVisibility, compute_scrollbar_layout,
    compute_scrollbar_layout_with_visibility,
};

use std::collections::HashMap;
use std::sync::Arc;

use acro_foundation::{Cursor, NodeId};
use acro_geometry::{Point, Rect};
use acro_image::ImageResourceId;
use acro_paint::{HitTestItem, ImageHitRegion, TextHitRegion};
use acro_platform::{CursorStyle, DEFAULT_PAGE_ZOOM, MAX_PAGE_ZOOM, MIN_PAGE_ZOOM, PointerButton};
use acro_scene::{OverlayRect, Scene, SceneGeneration};
use acro_text::{
    ShapedText, TextDirection, TextRange, TextResourceId, is_zero_width_formatting_text,
};
use unicode_segmentation::UnicodeSegmentation;

const DRAG_CANCEL_DISTANCE: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContentViewport {
    pub content_rect: Rect,
    pub scroll_offset: Point,
    pub page_scale: f32,
}

impl ContentViewport {
    #[must_use]
    pub const fn new(content_rect: Rect, scroll_offset: Point) -> Self {
        Self {
            content_rect,
            scroll_offset,
            page_scale: 1.0,
        }
    }

    #[must_use]
    pub const fn new_with_page_scale(
        content_rect: Rect,
        scroll_offset: Point,
        page_scale: f32,
    ) -> Self {
        Self {
            content_rect,
            scroll_offset,
            page_scale,
        }
    }

    /// Converts logical window points to CSS-pixel document coordinates.
    #[must_use]
    pub fn page_position(self, window_position: Point) -> Option<Point> {
        if !point_is_finite(self.scroll_offset) {
            return None;
        }
        let mut point = self.viewport_position(window_position)?;
        point.x += self.scroll_offset.x;
        point.y += self.scroll_offset.y;
        point_is_finite(point).then_some(point)
    }

    /// Converts a logical window point to CSS pixels relative to the content viewport.
    #[must_use]
    pub fn viewport_position(self, window_position: Point) -> Option<Point> {
        if !point_is_finite(window_position) || !self.content_rect.contains(window_position) {
            return None;
        }
        let page_scale = if self.page_scale.is_finite() && self.page_scale > 0.0 {
            self.page_scale
        } else {
            1.0
        };
        let point = Point::new(
            (window_position.x - self.content_rect.origin.x) / page_scale,
            (window_position.y - self.content_rect.origin.y) / page_scale,
        );
        point_is_finite(point).then_some(point)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageZoomAnchorPolicy {
    #[default]
    InputPoint,
    ViewportCenter,
}

/// Configurable page-wide zoom behavior; the event/platform adapters remain independent of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageZoomPolicy {
    minimum: f32,
    maximum: f32,
    keyboard_step: f32,
    anchor: PageZoomAnchorPolicy,
}

impl Default for PageZoomPolicy {
    fn default() -> Self {
        Self {
            minimum: MIN_PAGE_ZOOM,
            maximum: MAX_PAGE_ZOOM,
            keyboard_step: 1.1,
            anchor: PageZoomAnchorPolicy::InputPoint,
        }
    }
}

impl PageZoomPolicy {
    #[must_use]
    pub fn new(
        minimum: f32,
        maximum: f32,
        keyboard_step: f32,
        anchor: PageZoomAnchorPolicy,
    ) -> Option<Self> {
        (minimum.is_finite()
            && maximum.is_finite()
            && keyboard_step.is_finite()
            && (MIN_PAGE_ZOOM..=DEFAULT_PAGE_ZOOM).contains(&minimum)
            && (DEFAULT_PAGE_ZOOM..=MAX_PAGE_ZOOM).contains(&maximum)
            && maximum >= minimum
            && keyboard_step > 1.0)
            .then_some(Self {
                minimum,
                maximum,
                keyboard_step,
                anchor,
            })
    }

    #[must_use]
    pub const fn anchor_policy(self) -> PageZoomAnchorPolicy {
        self.anchor
    }

    #[must_use]
    pub fn clamp(self, zoom: f32) -> f32 {
        if zoom.is_finite() {
            zoom.clamp(self.minimum, self.maximum)
        } else {
            DEFAULT_PAGE_ZOOM
        }
    }

    #[must_use]
    pub fn apply_factor(self, current: f32, factor: f32) -> Option<f32> {
        if !current.is_finite() || current <= 0.0 || !factor.is_finite() || factor <= 0.0 {
            return None;
        }
        let zoom = (current * factor).clamp(self.minimum, self.maximum);
        (zoom.is_finite() && zoom != current).then_some(zoom)
    }

    #[must_use]
    pub fn apply_delta(self, current: f32, delta: f32) -> Option<f32> {
        if !current.is_finite() || current <= 0.0 || !delta.is_finite() {
            return None;
        }
        let zoom = (f64::from(current) + f64::from(delta))
            .clamp(f64::from(self.minimum), f64::from(self.maximum)) as f32;
        (zoom.is_finite() && zoom != current).then_some(zoom)
    }

    #[must_use]
    pub const fn keyboard_step(self) -> f32 {
        self.keyboard_step
    }

    /// Keeps the same document point under a viewport-space anchor after a zoom change.
    #[must_use]
    pub fn scroll_for_anchor(
        current_scroll: f32,
        anchor_offset: f32,
        old_zoom: f32,
        new_zoom: f32,
    ) -> f32 {
        if !current_scroll.is_finite()
            || !anchor_offset.is_finite()
            || !old_zoom.is_finite()
            || old_zoom <= 0.0
            || !new_zoom.is_finite()
            || new_zoom <= 0.0
        {
            return current_scroll;
        }
        let document_anchor = current_scroll + anchor_offset / old_zoom;
        let next = document_anchor - anchor_offset / new_zoom;
        if next.is_finite() {
            next.max(0.0)
        } else {
            current_scroll
        }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextNavigationKey {
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PressedPointer {
    button: PointerButton,
    position: Point,
    target_node: Option<NodeId>,
    scene_generation: SceneGeneration,
    dragged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PressedElementClick {
    position: Point,
    target_node: NodeId,
    scene_generation: SceneGeneration,
    dragged: bool,
}

/// Owns primary click gestures for element targets resolved by the document adapter.
#[derive(Debug)]
pub struct ElementClickController {
    scene_generation: Option<SceneGeneration>,
    pressed: Option<PressedElementClick>,
    active: bool,
}

impl Default for ElementClickController {
    fn default() -> Self {
        Self {
            scene_generation: None,
            pressed: None,
            active: true,
        }
    }
}

impl ElementClickController {
    #[must_use]
    pub const fn has_pending_gesture(&self) -> bool {
        self.pressed.is_some()
    }

    #[must_use]
    pub const fn pressed_target(&self) -> Option<NodeId> {
        match self.pressed {
            Some(pressed) => Some(pressed.target_node),
            None => None,
        }
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.pressed = None;
        }
    }

    pub fn pointer_down(
        &mut self,
        scene: &Scene,
        button: PointerButton,
        position: Point,
        target: Option<NodeId>,
    ) {
        self.sync_scene(scene);
        self.pressed = if self.active && button == PointerButton::Primary {
            target.map(|target_node| PressedElementClick {
                position,
                target_node,
                scene_generation: scene.generation(),
                dragged: false,
            })
        } else {
            None
        };
    }

    pub fn pointer_moved(&mut self, scene: &Scene, position: Point) -> bool {
        self.sync_scene(scene);
        if !self.active {
            return false;
        }
        let Some(pressed) = self.pressed.as_mut() else {
            return false;
        };
        if pressed.scene_generation != scene.generation() || pressed.dragged {
            return false;
        }
        if exceeds_drag_threshold(pressed.position, position) {
            pressed.dragged = true;
            return true;
        }
        false
    }

    pub fn pointer_up(
        &mut self,
        scene: &Scene,
        button: PointerButton,
        position: Point,
        target: Option<NodeId>,
    ) -> Option<NodeId> {
        self.sync_scene(scene);
        if !self.active {
            return None;
        }
        let pressed = self.pressed.take()?;
        if button != PointerButton::Primary {
            self.pressed = Some(pressed);
            return None;
        }
        (pressed.scene_generation == scene.generation()
            && !pressed.dragged
            && !exceeds_drag_threshold(pressed.position, position)
            && target == Some(pressed.target_node))
        .then_some(pressed.target_node)
    }

    pub fn pointer_left(&mut self) {
        self.pressed = None;
    }

    /// Clears a gesture when the full scene is replaced.
    pub fn scene_changed(&mut self, scene: &Scene) {
        self.scene_generation = Some(scene.generation());
        self.pressed = None;
    }

    /// Retags a gesture only when its element remains hit-testable after a same-document restyle.
    pub fn scene_restyled_preserving_press(
        &mut self,
        scene: &Scene,
        target_still_hit_testable: bool,
    ) {
        self.scene_generation = Some(scene.generation());
        self.pressed = self.pressed.and_then(|mut pressed| {
            if target_still_hit_testable {
                pressed.scene_generation = scene.generation();
                Some(pressed)
            } else {
                None
            }
        });
    }

    /// Clears a press when another same-document scene restyle occurs before release.
    pub fn scene_restyled(&mut self, scene: &Scene) {
        self.scene_generation = Some(scene.generation());
        self.pressed = None;
    }

    fn sync_scene(&mut self, scene: &Scene) {
        if self.scene_generation != Some(scene.generation()) {
            self.scene_generation = Some(scene.generation());
            self.pressed = None;
        }
    }
}

/// Tracks keyboard focus and Space-key activation for a focusable element.
#[derive(Debug)]
pub struct ElementKeyboardController {
    scene_generation: Option<SceneGeneration>,
    focused_target: Option<NodeId>,
    space_pressed_target: Option<NodeId>,
    active: bool,
}

impl Default for ElementKeyboardController {
    fn default() -> Self {
        Self {
            scene_generation: None,
            focused_target: None,
            space_pressed_target: None,
            active: true,
        }
    }
}

impl ElementKeyboardController {
    #[must_use]
    pub const fn focused_target(&self) -> Option<NodeId> {
        self.focused_target
    }

    /// Returns a clipped focus outline when the current target has a visible box hit item.
    #[must_use]
    pub fn focused_target_outline(&self, scene: &Scene) -> Option<[Rect; 4]> {
        if self.scene_generation != Some(scene.generation()) || !self.active {
            return None;
        }
        let target = self.focused_target?;
        scene.hit_test_items().iter().find_map(|item| match *item {
            HitTestItem::Box {
                node,
                rect,
                clip_rect,
                ..
            } if node == target => clipped_outline_rects(rect, clip_rect),
            HitTestItem::Box { .. } | HitTestItem::Text { .. } | HitTestItem::Image { .. } => None,
        })
    }

    #[must_use]
    pub const fn space_pressed_target(&self) -> Option<NodeId> {
        self.space_pressed_target
    }

    pub fn set_focused_target(&mut self, scene: &Scene, target: Option<NodeId>) -> bool {
        self.sync_scene(scene);
        let target = self.active.then_some(target).flatten();
        let changed = self.focused_target != target;
        if changed {
            self.space_pressed_target = None;
            self.focused_target = target;
        }
        changed
    }

    #[must_use]
    pub fn activate_enter(&mut self, scene: &Scene) -> Option<NodeId> {
        self.sync_scene(scene);
        self.active.then_some(self.focused_target).flatten()
    }

    pub fn space_key_down(&mut self, scene: &Scene) {
        self.sync_scene(scene);
        self.space_pressed_target = self.active.then_some(self.focused_target).flatten();
    }

    #[must_use]
    pub fn space_key_up(&mut self, scene: &Scene) -> Option<NodeId> {
        self.sync_scene(scene);
        let target = self.space_pressed_target.take()?;
        (self.active && self.focused_target == Some(target)).then_some(target)
    }

    pub fn cancel_space_key_press(&mut self) {
        self.space_pressed_target = None;
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.focused_target = None;
            self.space_pressed_target = None;
        }
    }

    /// Retains focus and a held Space key only when the target stays visible after a restyle.
    pub fn scene_restyled_preserving_focus(&mut self, scene: &Scene, target_still_visible: bool) {
        self.scene_generation = Some(scene.generation());
        if !target_still_visible {
            self.focused_target = None;
            self.space_pressed_target = None;
        }
    }

    pub fn scene_changed(&mut self, scene: &Scene) {
        self.scene_generation = Some(scene.generation());
        self.focused_target = None;
        self.space_pressed_target = None;
    }

    fn sync_scene(&mut self, scene: &Scene) {
        if self.scene_generation != Some(scene.generation()) {
            self.scene_generation = Some(scene.generation());
            self.focused_target = None;
            self.space_pressed_target = None;
        }
    }
}

#[derive(Debug)]
pub struct LinkInteractionController {
    scene_generation: Option<SceneGeneration>,
    hovered_link: Option<NodeId>,
    cursor: Cursor,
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
            cursor: Cursor::Default,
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
    pub const fn cursor_style(&self) -> CursorStyle {
        match self.cursor {
            Cursor::Pointer => CursorStyle::Link,
            Cursor::Auto | Cursor::Default => CursorStyle::Default,
            Cursor::None => CursorStyle::None,
            Cursor::ContextMenu => CursorStyle::ContextMenu,
            Cursor::Help => CursorStyle::Help,
            Cursor::Progress => CursorStyle::Progress,
            Cursor::Wait => CursorStyle::Wait,
            Cursor::Cell => CursorStyle::Cell,
            Cursor::Crosshair => CursorStyle::Crosshair,
            Cursor::Text => CursorStyle::Text,
            Cursor::VerticalText => CursorStyle::VerticalText,
            Cursor::Alias => CursorStyle::Alias,
            Cursor::Copy => CursorStyle::Copy,
            Cursor::Move => CursorStyle::Move,
            Cursor::NoDrop => CursorStyle::NoDrop,
            Cursor::NotAllowed => CursorStyle::NotAllowed,
            Cursor::Grab => CursorStyle::Grab,
            Cursor::Grabbing => CursorStyle::Grabbing,
            Cursor::EResize => CursorStyle::EResize,
            Cursor::NResize => CursorStyle::NResize,
            Cursor::NeResize => CursorStyle::NeResize,
            Cursor::NwResize => CursorStyle::NwResize,
            Cursor::SResize => CursorStyle::SResize,
            Cursor::SeResize => CursorStyle::SeResize,
            Cursor::SwResize => CursorStyle::SwResize,
            Cursor::WResize => CursorStyle::WResize,
            Cursor::EwResize => CursorStyle::EwResize,
            Cursor::NsResize => CursorStyle::NsResize,
            Cursor::NeswResize => CursorStyle::NeswResize,
            Cursor::NwseResize => CursorStyle::NwseResize,
            Cursor::ColResize => CursorStyle::ColResize,
            Cursor::RowResize => CursorStyle::RowResize,
            Cursor::AllScroll => CursorStyle::AllScroll,
            Cursor::ZoomIn => CursorStyle::ZoomIn,
            Cursor::ZoomOut => CursorStyle::ZoomOut,
        }
    }

    #[must_use]
    pub const fn focused_link(&self) -> Option<NodeId> {
        self.focused_link
    }

    pub fn set_focused_link(&mut self, scene: &Scene, target: Option<NodeId>) -> bool {
        self.sync_scene(scene);
        let target = target.filter(|target| {
            scene
                .link_hit_regions()
                .iter()
                .any(|region| region.target_node == *target)
        });
        let target = self.active.then_some(target).flatten();
        let changed = self.focused_link != target;
        self.focused_link = target;
        changed
    }

    #[must_use]
    pub const fn has_pending_gesture(&self) -> bool {
        self.pressed_pointer.is_some()
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.hovered_link = None;
            self.cursor = Cursor::Default;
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
        let (target, cursor) = hit_target_and_cursor(scene, viewport, position);
        self.cursor = cursor;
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
        let (target, cursor) = hit_target_and_cursor(scene, viewport, position);
        self.cursor = cursor;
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
        let (target, cursor) = hit_target_and_cursor(scene, viewport, position);
        self.cursor = cursor;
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
        self.cursor = Cursor::Default;
        let hover_changed = self.set_hover(None);
        PointerOutcome {
            hover_changed,
            ..PointerOutcome::default()
        }
    }

    pub fn refresh_hover(&mut self, scene: &Scene, viewport: ContentViewport) -> bool {
        self.sync_scene(scene);
        if !self.active {
            self.cursor = Cursor::Default;
            return self.set_hover(None);
        }
        let (target, cursor) = self
            .last_position
            .map_or((None, Cursor::Default), |position| {
                hit_target_and_cursor(scene, viewport, position)
            });
        self.cursor = cursor;
        self.set_hover(target.map(|region| region.target_node))
    }

    /// Keeps link state when a new scene was rendered from the same document.
    pub fn scene_restyled(&mut self, scene: &Scene) {
        self.scene_restyled_with_press(scene, false);
    }

    /// Retains the current press while retagging it for a same-document interaction restyle.
    pub fn scene_restyled_preserving_press(&mut self, scene: &Scene) {
        self.scene_restyled_with_press(scene, true);
    }

    fn scene_restyled_with_press(&mut self, scene: &Scene, preserve_press: bool) {
        self.scene_generation = Some(scene.generation());
        if preserve_press {
            if let Some(pressed) = self.pressed_pointer.as_mut() {
                pressed.scene_generation = scene.generation();
            }
        } else {
            self.pressed_pointer = None;
        }
        if self.hovered_link.is_some_and(|node| {
            !scene
                .link_hit_regions()
                .iter()
                .any(|region| region.target_node == node)
        }) {
            self.hovered_link = None;
        }
        if self.focused_link.is_some_and(|node| {
            !scene
                .link_hit_regions()
                .iter()
                .any(|region| region.target_node == node)
        }) {
            self.focused_link = None;
        }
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

    #[must_use]
    pub fn focused_link_outline(&self, scene: &Scene) -> Option<[Rect; 4]> {
        if self.scene_generation != Some(scene.generation()) || !self.active {
            return None;
        }
        let target_node = self.focused_link?;
        let region = scene
            .link_hit_regions()
            .iter()
            .find(|region| region.target_node == target_node)?;
        clipped_outline_rects(region.rect, region.clip_rect)
    }

    #[must_use]
    pub fn hovered_link_outline(&self, scene: &Scene) -> Option<[Rect; 4]> {
        if self.scene_generation != Some(scene.generation()) || !self.active {
            return None;
        }
        let target_node = self.hovered_link?;
        let region = scene
            .link_hit_regions()
            .iter()
            .find(|region| region.target_node == target_node)?;
        clipped_outline_rects(region.rect, region.clip_rect)
    }

    fn sync_scene(&mut self, scene: &Scene) {
        if self.scene_generation != Some(scene.generation()) {
            self.scene_generation = Some(scene.generation());
            self.hovered_link = None;
            self.cursor = Cursor::Default;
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AltSelectionPolicy {
    #[default]
    Disabled,
    ForceSelection,
    ColumnSelection,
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
    anchor_point: Point,
    anchor_line_y: f32,
    viewport_fixed: bool,
    anchor: TextPosition,
    anchor_affinity: CaretAffinity,
    down_position: TextPosition,
    extends_existing: bool,
    allow_unselectable: bool,
    column_selection: bool,
    dragged: bool,
    retagged_after_restyle: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum CaretAffinity {
    #[default]
    Neutral,
    Upstream,
    Downstream,
}

#[derive(Debug)]
pub struct TextSelectionController {
    scene_generation: Option<SceneGeneration>,
    selection: Option<TextSelection>,
    caret_position: Option<TextPosition>,
    caret_line_y: Option<f32>,
    pressed: Option<TextPress>,
    alt_selection_policy: AltSelectionPolicy,
    selection_allows_unselectable: bool,
    column_selection_active: bool,
    column_selections: Vec<TextSelection>,
    column_selection_scratch: Vec<TextSelection>,
    active: bool,
    selection_rects: Vec<Rect>,
    selection_clip_context_ids: Vec<u32>,
    selection_viewport_fixed: Vec<bool>,
    caret_region_order: Vec<usize>,
    caret_index_generation: Option<SceneGeneration>,
}

impl Default for TextSelectionController {
    fn default() -> Self {
        Self {
            scene_generation: None,
            selection: None,
            caret_position: None,
            caret_line_y: None,
            pressed: None,
            alt_selection_policy: AltSelectionPolicy::Disabled,
            selection_allows_unselectable: false,
            column_selection_active: false,
            column_selections: Vec::new(),
            column_selection_scratch: Vec::new(),
            active: true,
            selection_rects: Vec::new(),
            selection_clip_context_ids: Vec::new(),
            selection_viewport_fixed: Vec::new(),
            caret_region_order: Vec::new(),
            caret_index_generation: None,
        }
    }
}

impl TextSelectionController {
    pub fn set_alt_selection_policy(&mut self, policy: AltSelectionPolicy) {
        self.alt_selection_policy = policy;
    }

    pub fn scene_changed(&mut self, scene: &Scene) {
        self.sync_scene(scene);
    }

    /// Retags stable text positions after layout changed within the same document.
    pub fn scene_restyled(&mut self, scene: &Scene) {
        self.scene_restyled_with_press(scene, false);
    }

    /// Retains a press when its text position still exists after an interaction restyle.
    pub fn scene_restyled_preserving_press(&mut self, scene: &Scene) {
        self.scene_restyled_with_press(scene, true);
    }

    fn scene_restyled_with_press(&mut self, scene: &Scene, preserve_press: bool) {
        self.scene_generation = Some(scene.generation());
        self.pressed = if preserve_press {
            self.pressed.and_then(|mut press| {
                let down_matches_anchor = press.down_position == press.anchor;
                press.anchor = retag_text_position(scene, press.anchor, press.allow_unselectable)?;
                press.down_position = if down_matches_anchor {
                    press.anchor
                } else {
                    retag_text_position(scene, press.down_position, press.allow_unselectable)?
                };
                if press.column_selection {
                    let stop =
                        find_caret_stop_with_affinity(scene, press.anchor, press.anchor_affinity)?;
                    press.anchor_point.x = stop.x;
                    press.anchor_line_y = stop.line_y;
                }
                press.retagged_after_restyle = true;
                Some(press)
            })
        } else {
            None
        };
        self.caret_line_y = None;
        self.caret_region_order.clear();
        self.caret_index_generation = None;

        let selection_allows_unselectable = self.selection_allows_unselectable;
        self.selection = self.selection.and_then(|selection| {
            Some(TextSelection {
                anchor: retag_text_position(
                    scene,
                    selection.anchor,
                    selection_allows_unselectable,
                )?,
                focus: retag_text_position(scene, selection.focus, selection_allows_unselectable)?,
            })
        });
        if self.column_selection_active {
            let mut retained = 0;
            for index in 0..self.column_selections.len() {
                let selection = self.column_selections[index];
                let Some(anchor) = retag_text_position(scene, selection.anchor, false) else {
                    continue;
                };
                let Some(focus) = retag_text_position(scene, selection.focus, false) else {
                    continue;
                };
                self.column_selections[retained] = TextSelection { anchor, focus };
                retained += 1;
            }
            self.column_selections.truncate(retained);
            self.column_selections
                .shrink_to(scene.text_hit_regions().len());
            self.column_selection_scratch
                .shrink_to(scene.text_hit_regions().len());
            self.selection = self.column_selections.last().copied();
            self.column_selection_scratch.clear();
        }
        if self.selection.is_none() {
            self.selection_allows_unselectable = false;
        }
        self.caret_position = if self.column_selection_active {
            self.selection.map(|selection| selection.focus)
        } else {
            self.caret_position.and_then(|position| {
                retag_text_position(scene, position, self.selection_allows_unselectable)
            })
        };
        if self.selection.is_none() && self.caret_position.is_none() {
            self.selection_rects.clear();
            self.selection_clip_context_ids.clear();
            self.selection_viewport_fixed.clear();
            return;
        }

        self.selection_rects.clear();
        self.selection_clip_context_ids.clear();
        self.selection_viewport_fixed.clear();
        if self.column_selection_active {
            for selection in &self.column_selections {
                build_selection_rects_with_policy(
                    scene,
                    *selection,
                    None,
                    false,
                    &mut self.selection_rects,
                    &mut self.selection_clip_context_ids,
                    &mut self.selection_viewport_fixed,
                );
            }
        } else if let Some(selection) = self.selection {
            build_selection_rects_with_policy(
                scene,
                selection,
                None,
                self.selection_allows_unselectable,
                &mut self.selection_rects,
                &mut self.selection_clip_context_ids,
                &mut self.selection_viewport_fixed,
            );
        }
    }

    #[must_use]
    pub const fn selection(&self) -> Option<TextSelection> {
        self.selection
    }

    /// Returns the independent ranges that make up the current Alt column selection.
    #[must_use]
    pub fn column_selection_ranges(&self) -> &[TextSelection] {
        &self.column_selections
    }

    #[must_use]
    pub const fn focused_position(&self) -> Option<TextPosition> {
        self.caret_position
    }

    #[must_use]
    pub const fn has_pending_gesture(&self) -> bool {
        self.pressed.is_some()
    }

    #[must_use]
    pub fn selection_rects(&self) -> &[Rect] {
        &self.selection_rects
    }

    #[must_use]
    pub fn selection_clip_context_ids(&self) -> &[u32] {
        &self.selection_clip_context_ids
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
    pub fn retained_capacity_bytes(&self) -> usize {
        self.selection_rects
            .capacity()
            .saturating_mul(std::mem::size_of::<Rect>())
            .saturating_add(
                self.selection_clip_context_ids
                    .capacity()
                    .saturating_mul(std::mem::size_of::<u32>()),
            )
            .saturating_add(
                self.selection_viewport_fixed
                    .capacity()
                    .saturating_mul(std::mem::size_of::<bool>()),
            )
            .saturating_add(
                self.column_selections
                    .capacity()
                    .saturating_add(self.column_selection_scratch.capacity())
                    .saturating_mul(std::mem::size_of::<TextSelection>()),
            )
    }

    #[must_use]
    pub fn caret_index_capacity_bytes(&self) -> usize {
        self.caret_region_order
            .capacity()
            .saturating_mul(std::mem::size_of::<usize>())
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.selection = None;
            self.selection_allows_unselectable = false;
            self.column_selection_active = false;
            self.column_selections.clear();
            self.column_selection_scratch.clear();
            self.caret_position = None;
            self.caret_line_y = None;
            self.pressed = None;
            self.selection_rects.clear();
            self.selection_clip_context_ids.clear();
            self.selection_viewport_fixed.clear();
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
        self.pointer_down_with_alt(scene, viewport, button, position, extend, false)
    }

    pub fn pointer_down_with_alt(
        &mut self,
        scene: &Scene,
        viewport: ContentViewport,
        button: PointerButton,
        position: Point,
        extend: bool,
        alt: bool,
    ) -> TextSelectionOutcome {
        self.sync_scene(scene);
        if !self.active || button != PointerButton::Primary {
            self.pressed = None;
            return TextSelectionOutcome::default();
        }
        let Some(viewport_point) = viewport.viewport_position(position) else {
            self.pressed = None;
            if !extend {
                return self.replace_selection(scene, None);
            }
            return TextSelectionOutcome::default();
        };
        let Some((region, point, viewport_fixed)) =
            scene.hit_test_text_region_with_point(viewport_point, viewport.scroll_offset)
        else {
            self.pressed = None;
            if !extend {
                return self.replace_selection(scene, None);
            }
            return TextSelectionOutcome::default();
        };
        let allow_unselectable =
            alt && self.alt_selection_policy == AltSelectionPolicy::ForceSelection;
        let column_selection =
            alt && self.alt_selection_policy == AltSelectionPolicy::ColumnSelection;
        if !region.selection_enabled && !allow_unselectable {
            self.pressed = None;
            return TextSelectionOutcome::default();
        }
        let Some((hit, line_y)) =
            text_caret_for_region_with_policy(scene, region, point, allow_unselectable)
        else {
            self.pressed = None;
            return TextSelectionOutcome::default();
        };
        let anchor = if extend {
            self.selection.map_or(hit, |selection| selection.anchor)
        } else {
            hit
        };
        let anchor_affinity = if anchor == hit {
            caret_affinity_for_position(region, anchor)
        } else {
            CaretAffinity::Neutral
        };
        self.pressed = Some(TextPress {
            position,
            anchor_point: point,
            anchor_line_y: line_y,
            viewport_fixed,
            anchor,
            anchor_affinity,
            down_position: hit,
            extends_existing: !column_selection && extend && self.selection.is_some(),
            allow_unselectable,
            column_selection,
            dragged: false,
            retagged_after_restyle: false,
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
        let Some(mut press) = self.pressed else {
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
        self.pressed = Some(press);
        if press.column_selection {
            let focus_point = if press.viewport_fixed {
                viewport.viewport_position(position)
            } else {
                viewport.page_position(position)
            };
            let Some(focus_point) = focus_point else {
                return TextSelectionOutcome {
                    drag_started,
                    ..TextSelectionOutcome::default()
                };
            };
            let mut outcome = self.update_column_selection(
                scene,
                press.anchor_point,
                press.anchor_line_y,
                focus_point,
            );
            outcome.drag_started = drag_started;
            return outcome;
        }
        let anchor = press.anchor;
        let allow_unselectable = press.allow_unselectable;
        let Some((focus, line_y, _)) =
            hit_text_caret_with_policy(scene, viewport, position, allow_unselectable)
        else {
            return TextSelectionOutcome {
                drag_started,
                ..TextSelectionOutcome::default()
            };
        };
        self.caret_line_y = Some(line_y);
        let changed = self.replace_selection_with_policy(
            scene,
            Some(TextSelection { anchor, focus }),
            allow_unselectable,
        );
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
        if press.dragged && press.column_selection {
            let focus_point = if press.viewport_fixed {
                viewport.viewport_position(position)
            } else {
                viewport.page_position(position)
            };
            let Some(focus_point) = focus_point else {
                return TextSelectionOutcome::default();
            };
            return self.update_column_selection(
                scene,
                press.anchor_point,
                press.anchor_line_y,
                focus_point,
            );
        }
        let (focus, line_y, caret_stop) = if press.retagged_after_restyle && !press.dragged {
            let focus = press.down_position;
            let Some(stop) = find_caret_stop(scene, focus, None) else {
                return TextSelectionOutcome::default();
            };
            (focus, stop.line_y, Some(stop))
        } else {
            let Some(hit) =
                hit_text_caret_with_policy(scene, viewport, position, press.allow_unselectable)
            else {
                return TextSelectionOutcome::default();
            };
            (hit.0, hit.1, None)
        };
        if press.dragged {
            self.caret_line_y = Some(line_y);
            let outcome = self.replace_selection_with_policy(
                scene,
                Some(TextSelection {
                    anchor: press.anchor,
                    focus,
                }),
                press.allow_unselectable,
            );
            return outcome;
        }
        if link_activated {
            return TextSelectionOutcome::default();
        }
        let anchor = if press.extends_existing {
            self.selection.map_or(focus, |selection| selection.anchor)
        } else {
            focus
        };
        self.caret_line_y = Some(line_y);
        self.replace_selection_with_caret_stop(
            scene,
            Some(TextSelection { anchor, focus }),
            caret_stop,
        )
    }

    pub fn cancel(&mut self) -> bool {
        self.pressed = None;
        let changed = self.selection.take().is_some()
            || self.column_selection_active
            || !self.column_selections.is_empty();
        self.selection_allows_unselectable = false;
        self.column_selection_active = false;
        self.column_selections.clear();
        self.column_selection_scratch.clear();
        self.caret_position = None;
        self.caret_line_y = None;
        self.selection_rects.clear();
        self.selection_clip_context_ids.clear();
        self.selection_viewport_fixed.clear();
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
        {
            return None;
        }
        if self.column_selection_active {
            let mut copied = String::new();
            let mut copied_row = false;
            for selection in self.column_selections.iter().copied() {
                if selection.anchor.scene_generation != scene.generation()
                    || selection.focus.scene_generation != scene.generation()
                {
                    return None;
                }
                if selection.is_collapsed() {
                    continue;
                }
                if copied_row {
                    copied.push('\n');
                }
                copied.push_str(&copy_selected_text_with_policy(scene, selection, false)?);
                copied_row = true;
            }
            return copied_row.then_some(copied);
        }
        if selection.is_collapsed() {
            return None;
        }
        copy_selected_text_with_policy(scene, selection, self.selection_allows_unselectable)
    }

    /// Selects the rendered text in logical copy order without rebuilding the scene.
    ///
    /// The selection endpoints are the start of the first non-empty copy source and the end of
    /// the last. Empty scenes and scenes without selectable text return false.
    pub fn select_all(&mut self, scene: &Scene) -> bool {
        self.sync_scene(scene);
        if !self.active || scene.text_hit_regions().is_empty() {
            return false;
        }
        let nodes = scene.copy_text_nodes();
        let Some(first) = nodes.iter().find(|node| {
            node.selection_enabled
                && scene
                    .text_source(node.source)
                    .is_some_and(|source| !source.is_empty())
        }) else {
            return false;
        };
        let Some(last) = nodes.iter().rev().find(|node| {
            node.selection_enabled
                && scene
                    .text_source(node.source)
                    .is_some_and(|source| !source.is_empty())
        }) else {
            return false;
        };
        let Some(end_offset) = scene
            .text_source(last.source)
            .and_then(|source| u32::try_from(source.len()).ok())
        else {
            return false;
        };
        let selection = TextSelection {
            anchor: TextPosition {
                node: first.node,
                source: first.source,
                offset: 0,
                scene_generation: scene.generation(),
            },
            focus: TextPosition {
                node: last.node,
                source: last.source,
                offset: end_offset,
                scene_generation: scene.generation(),
            },
        };
        if selection.is_collapsed() {
            return false;
        }
        self.replace_selection(scene, Some(selection)).changed
    }

    fn replace_selection(
        &mut self,
        scene: &Scene,
        selection: Option<TextSelection>,
    ) -> TextSelectionOutcome {
        self.replace_selection_with_caret_stop(scene, selection, None)
    }

    fn replace_selection_with_policy(
        &mut self,
        scene: &Scene,
        selection: Option<TextSelection>,
        allow_unselectable: bool,
    ) -> TextSelectionOutcome {
        self.replace_selection_with_caret_stop_and_policy(
            scene,
            selection,
            None,
            allow_unselectable,
        )
    }

    fn replace_selection_with_caret_stop(
        &mut self,
        scene: &Scene,
        selection: Option<TextSelection>,
        caret_stop: Option<CaretStop>,
    ) -> TextSelectionOutcome {
        self.replace_selection_with_caret_stop_and_policy(scene, selection, caret_stop, false)
    }

    fn replace_selection_with_caret_stop_and_policy(
        &mut self,
        scene: &Scene,
        selection: Option<TextSelection>,
        caret_stop: Option<CaretStop>,
        allow_unselectable: bool,
    ) -> TextSelectionOutcome {
        let changed = self.selection != selection
            || self.selection_allows_unselectable != (selection.is_some() && allow_unselectable)
            || self.column_selection_active
            || !self.column_selections.is_empty();
        self.column_selection_active = false;
        self.column_selections.clear();
        self.column_selection_scratch.clear();
        self.caret_position = selection.map(|selection| selection.focus);
        if selection.is_none() {
            self.caret_line_y = None;
            self.selection_allows_unselectable = false;
        }
        if changed {
            self.selection = selection;
            self.selection_allows_unselectable = selection.is_some() && allow_unselectable;
            self.selection_rects.clear();
            self.selection_clip_context_ids.clear();
            self.selection_viewport_fixed.clear();
            if let Some(selection) = selection {
                if selection.is_collapsed() {
                    let stop = caret_stop
                        .filter(|stop| {
                            stop.position == selection.focus
                                && stop.position.scene_generation == scene.generation()
                        })
                        .or_else(|| {
                            self.caret_line_y
                                .filter(|_| self.caret_index_generation == Some(scene.generation()))
                                .and_then(|line_y| {
                                    find_caret_stop_in_line(
                                        scene,
                                        &self.caret_region_order,
                                        selection.focus,
                                        line_y,
                                    )
                                })
                        })
                        .or_else(|| find_caret_stop(scene, selection.focus, self.caret_line_y));
                    if let Some(stop) = stop {
                        let caret_rect = Rect::new(stop.x, stop.line_y, 1.0, stop.line_height);
                        if let Some(caret_rect) = stop
                            .clip_rect
                            .map_or(Some(caret_rect), |clip| clip.intersect_rect(caret_rect))
                        {
                            self.selection_rects.push(caret_rect);
                            self.selection_clip_context_ids.push(stop.clip_context_id);
                            self.selection_viewport_fixed.push(stop.viewport_fixed);
                        }
                    }
                } else {
                    build_selection_rects_with_policy(
                        scene,
                        selection,
                        self.caret_line_y,
                        self.selection_allows_unselectable,
                        &mut self.selection_rects,
                        &mut self.selection_clip_context_ids,
                        &mut self.selection_viewport_fixed,
                    );
                }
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
            self.selection_allows_unselectable = false;
            self.column_selection_active = false;
            self.column_selections.clear();
            self.column_selections
                .shrink_to(scene.text_hit_regions().len());
            self.column_selection_scratch.clear();
            self.column_selection_scratch
                .shrink_to(scene.text_hit_regions().len());
            self.caret_position = None;
            self.caret_line_y = None;
            self.pressed = None;
            self.selection_rects.clear();
            self.selection_clip_context_ids.clear();
            self.selection_viewport_fixed.clear();
            self.caret_region_order.clear();
            self.caret_region_order
                .shrink_to(scene.text_hit_regions().len());
            self.caret_index_generation = None;
        }
    }

    fn ensure_caret_region_order(&mut self, scene: &Scene) {
        if self.caret_index_generation == Some(scene.generation()) {
            return;
        }
        self.caret_region_order.clear();
        self.caret_region_order
            .extend(0..scene.text_hit_regions().len());
        let regions = scene.text_hit_regions();
        self.caret_region_order.sort_unstable_by(|left, right| {
            regions[*left]
                .rect
                .origin
                .y
                .total_cmp(&regions[*right].rect.origin.y)
                .then_with(|| left.cmp(right))
        });
        self.caret_index_generation = Some(scene.generation());
    }

    fn update_column_selection(
        &mut self,
        scene: &Scene,
        anchor_point: Point,
        anchor_line_y: f32,
        focus_point: Point,
    ) -> TextSelectionOutcome {
        self.ensure_caret_region_order(scene);
        let Some(focus_line_y) =
            nearest_selectable_line_y(scene, &self.caret_region_order, focus_point.y)
        else {
            return TextSelectionOutcome::default();
        };
        let minimum_y = anchor_line_y.min(focus_line_y);
        let maximum_y = anchor_line_y.max(focus_line_y);
        let minimum_x = anchor_point.x.min(focus_point.x);
        let maximum_x = anchor_point.x.max(focus_point.x);
        let region_order = &self.caret_region_order;
        let regions = scene.text_hit_regions();
        let selections = &mut self.column_selection_scratch;
        selections.clear();
        let mut start = 0;
        while start < region_order.len() {
            let line_y = regions[region_order[start]].rect.origin.y;
            let mut end = start + 1;
            while end < region_order.len() && regions[region_order[end]].rect.origin.y == line_y {
                end += 1;
            }
            if line_y >= minimum_y && line_y <= maximum_y {
                let left = nearest_caret_stop_in_line(scene, region_order, start, end, minimum_x);
                let right = nearest_caret_stop_in_line(scene, region_order, start, end, maximum_x);
                if let (Some(left), Some(right)) = (left, right) {
                    let selection = TextSelection {
                        anchor: left.position,
                        focus: right.position,
                    };
                    if !selection.is_collapsed() {
                        selections.push(selection);
                    }
                }
            }
            start = end;
        }

        let changed = !self.column_selection_active
            || self.selection_allows_unselectable
            || self.column_selections != self.column_selection_scratch;
        std::mem::swap(
            &mut self.column_selections,
            &mut self.column_selection_scratch,
        );
        self.column_selection_active = true;
        self.selection_allows_unselectable = false;
        self.selection = self.column_selections.last().copied();
        self.caret_position = self.selection.map(|selection| selection.focus);
        self.caret_line_y = Some(focus_line_y);
        if changed {
            self.selection_rects.clear();
            self.selection_clip_context_ids.clear();
            self.selection_viewport_fixed.clear();
            for selection in &self.column_selections {
                build_selection_rects_with_policy(
                    scene,
                    *selection,
                    None,
                    false,
                    &mut self.selection_rects,
                    &mut self.selection_clip_context_ids,
                    &mut self.selection_viewport_fixed,
                );
            }
        }
        TextSelectionOutcome {
            changed,
            drag_started: false,
        }
    }

    /// Moves between shaped-cluster or fallback-grapheme boundaries using retained scene data.
    /// Its lazy line index stores one region index per text-hit region, not per character.
    pub fn move_caret(&mut self, scene: &Scene, key: TextNavigationKey, extend: bool) -> bool {
        self.sync_scene(scene);
        if !self.active {
            return false;
        }
        let Some(current) = self
            .selection
            .map(|selection| selection.focus)
            .or(self.caret_position)
        else {
            return false;
        };
        if current.scene_generation != scene.generation() {
            return false;
        }
        if !extend {
            if let Some(selection) = self.selection.filter(|value| !value.is_collapsed()) {
                let position = match key {
                    TextNavigationKey::ArrowLeft => {
                        Some(ordered_text_positions(scene, selection.anchor, selection.focus).0)
                    }
                    TextNavigationKey::ArrowRight => {
                        Some(ordered_text_positions(scene, selection.anchor, selection.focus).1)
                    }
                    TextNavigationKey::ArrowUp | TextNavigationKey::ArrowDown => {
                        Some(selection.focus)
                    }
                    TextNavigationKey::Home | TextNavigationKey::End => None,
                };
                if let Some(position) = position {
                    self.caret_line_y =
                        find_caret_stop(scene, position, self.caret_line_y).map(|stop| stop.line_y);
                    let changed = self
                        .replace_selection(
                            scene,
                            Some(TextSelection {
                                anchor: position,
                                focus: position,
                            }),
                        )
                        .changed;
                    return changed;
                }
            }
        }
        self.ensure_caret_region_order(scene);
        let origin = self
            .caret_line_y
            .and_then(|line_y| {
                find_caret_stop_in_line(scene, &self.caret_region_order, current, line_y)
            })
            .or_else(|| find_caret_stop(scene, current, self.caret_line_y));
        let Some(origin) = origin else {
            return false;
        };
        let Some(target) = navigate_caret(scene, origin, key, &self.caret_region_order) else {
            return false;
        };
        let anchor = if extend {
            self.selection.map_or(current, |selection| selection.anchor)
        } else {
            target.position
        };
        self.caret_line_y = Some(target.line_y);
        self.replace_selection(
            scene,
            Some(TextSelection {
                anchor,
                focus: target.position,
            }),
        )
        .changed
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageSelection {
    pub node: NodeId,
    pub resource: Option<ImageResourceId>,
    pub alt_text: Option<TextResourceId>,
    pub rect: Rect,
    pub clip_rect: Option<acro_geometry::AxisClip>,
    pub clip_context_id: u32,
    pub viewport_fixed: bool,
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

    pub fn selection_overlays(&self) -> impl Iterator<Item = OverlayRect> + Clone + '_ {
        let selection = self.selection;
        self.selection_rects
            .iter()
            .copied()
            .map(move |rect| OverlayRect {
                rect,
                clip_context_id: selection.map_or(acro_paint::NO_CLIP_CONTEXT_ID, |selection| {
                    selection.clip_context_id
                }),
                viewport_fixed: selection.is_some_and(|selection| selection.viewport_fixed),
            })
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

    /// Retargets a selected image after layout changed within the same document.
    pub fn scene_restyled(&mut self, scene: &Scene) {
        self.scene_restyled_with_press(scene, false);
    }

    /// Retains an image press when the same image still has a hit region after a restyle.
    pub fn scene_restyled_preserving_press(&mut self, scene: &Scene) {
        self.scene_restyled_with_press(scene, true);
    }

    fn scene_restyled_with_press(&mut self, scene: &Scene, preserve_press: bool) {
        self.scene_generation = Some(scene.generation());
        self.pressed = if preserve_press {
            self.pressed.and_then(|mut press| {
                let (region_index, region) = scene
                    .image_hit_regions()
                    .iter()
                    .enumerate()
                    .find(|(_, region)| region.node == press.selection.node)?;
                press.selection = ImageSelection {
                    node: region.node,
                    resource: region.resource,
                    alt_text: region.alt_text,
                    rect: region.rect,
                    clip_rect: region.clip_rect,
                    clip_context_id: region.clip_context_id,
                    viewport_fixed: scene.is_viewport_fixed_image_region(region_index),
                    scene_generation: scene.generation(),
                };
                Some(press)
            })
        } else {
            None
        };
        let Some(selection) = self.selection else {
            self.selection_rects.clear();
            return;
        };
        self.selection = scene
            .image_hit_regions()
            .iter()
            .enumerate()
            .find(|(_, region)| region.node == selection.node)
            .map(|(region_index, region)| ImageSelection {
                node: region.node,
                resource: region.resource,
                alt_text: region.alt_text,
                rect: region.rect,
                clip_rect: region.clip_rect,
                clip_context_id: region.clip_context_id,
                viewport_fixed: scene.is_viewport_fixed_image_region(region_index),
                scene_generation: scene.generation(),
            });
        self.selection_rects.clear();
        if let Some(selection) = self.selection {
            append_image_outline(
                selection.rect,
                selection.clip_rect,
                &mut self.selection_rects,
            );
        }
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
        let Some((region, viewport_fixed)) = hit_image_region(scene, viewport, position) else {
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
                clip_rect: region.clip_rect,
                clip_context_id: region.clip_context_id,
                viewport_fixed,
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
            .is_none_or(|(region, _)| region.node != press.selection.node)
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
            append_image_outline(
                selection.rect,
                selection.clip_rect,
                &mut self.selection_rects,
            );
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemanticRole {
    Text,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SemanticItem<'a> {
    /// The text or image content node represented by this paint fragment.
    pub node: NodeId,
    pub role: SemanticRole,
    /// The visible text fragment or image alt text, when available.
    pub label: Option<&'a str>,
    /// The anchor node when this text or image fragment belongs to a link.
    pub link_node: Option<NodeId>,
    pub focused: bool,
    pub selected: bool,
}

/// An on-demand, fragment-level semantic snapshot for a future platform adapter.
///
/// It borrows labels from the retained scene and does not compute complete accessible names or a
/// tree. Construct it when queried; it is not part of the input-event hot path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InteractionSemantics<'a> {
    scene_generation: SceneGeneration,
    items: Vec<SemanticItem<'a>>,
}

impl InteractionSemantics<'_> {
    #[must_use]
    pub const fn scene_generation(&self) -> SceneGeneration {
        self.scene_generation
    }

    #[must_use]
    pub fn items(&self) -> &[SemanticItem<'_>] {
        &self.items
    }
}

/// Builds fragment-level role, label, focus and selection metadata without platform APIs.
#[must_use]
pub fn interaction_semantics<'a>(
    scene: &'a Scene,
    links: &LinkInteractionController,
    text: &TextSelectionController,
    images: &ImageSelectionController,
) -> InteractionSemantics<'a> {
    let current_generation = scene.generation();
    let focused_link = (links.scene_generation == Some(current_generation) && links.active)
        .then_some(links.focused_link())
        .flatten();
    let text_is_current = text.scene_generation == Some(current_generation) && text.active;
    let text_selection = text_is_current
        .then_some(text.selection())
        .flatten()
        .filter(|selection| {
            selection.anchor.scene_generation == current_generation
                && selection.focus.scene_generation == current_generation
        });
    let selected_text_order = text_selection
        .filter(|selection| !selection.is_collapsed())
        .map(|_| {
            scene
                .copy_text_nodes()
                .iter()
                .enumerate()
                .map(|(order, item)| (item.node, order))
                .collect::<HashMap<_, _>>()
        });
    let focused_text = text_is_current
        .then_some(text.focused_position())
        .flatten()
        .filter(|position| position.scene_generation == current_generation)
        .map(|position| position.node);
    let selected_image = images.selected_image(scene).map(|selection| selection.node);
    let mut items = Vec::with_capacity(scene.hit_test_items().len());

    for item in scene.hit_test_items() {
        match *item {
            HitTestItem::Box { .. } => {}
            HitTestItem::Text {
                region_index,
                link_region_index,
                ..
            } => {
                let Some(region) = scene.text_hit_regions().get(region_index) else {
                    continue;
                };
                let link_node = link_region_index
                    .and_then(|index| scene.link_hit_regions().get(index))
                    .map(|region| region.target_node);
                items.push(SemanticItem {
                    node: region.node,
                    role: SemanticRole::Text,
                    label: text_region_label(scene, region),
                    link_node,
                    focused: link_node.is_some_and(|node| focused_link == Some(node))
                        || focused_text == Some(region.node),
                    selected: text_selection
                        .zip(selected_text_order.as_ref())
                        .is_some_and(|(selection, order)| {
                            text_region_is_selected(order, region, selection)
                        }),
                });
            }
            HitTestItem::Image {
                region_index,
                link_region_index,
                ..
            } => {
                let Some(region) = scene.image_hit_regions().get(region_index) else {
                    continue;
                };
                let link_node = link_region_index
                    .and_then(|index| scene.link_hit_regions().get(index))
                    .map(|region| region.target_node);
                items.push(SemanticItem {
                    node: region.node,
                    role: SemanticRole::Image,
                    label: region.alt_text.and_then(|source| scene.text_source(source)),
                    link_node,
                    focused: link_node.is_some_and(|node| focused_link == Some(node)),
                    selected: selected_image == Some(region.node),
                });
            }
        }
    }

    InteractionSemantics {
        scene_generation: scene.generation(),
        items,
    }
}

fn text_region_label<'a>(scene: &'a Scene, region: &TextHitRegion) -> Option<&'a str> {
    let source = scene.text_source(region.source)?;
    let start = usize::try_from(region.range.start).ok()?;
    let end = start.checked_add(usize::try_from(region.range.len).ok()?)?;
    source.get(start..end)
}

fn text_region_is_selected(
    text_order: &HashMap<NodeId, usize>,
    region: &TextHitRegion,
    selection: TextSelection,
) -> bool {
    if !region.selection_enabled {
        return false;
    }
    let Some(region_order) = text_order.get(&region.node).copied() else {
        return false;
    };
    let Some(anchor_order) = text_order.get(&selection.anchor.node).copied() else {
        return false;
    };
    let Some(focus_order) = text_order.get(&selection.focus.node).copied() else {
        return false;
    };

    let anchor = (anchor_order, u64::from(selection.anchor.offset));
    let focus = (focus_order, u64::from(selection.focus.offset));
    let (selection_start, selection_end) = if anchor <= focus {
        (anchor, focus)
    } else {
        (focus, anchor)
    };
    let region_start = (region_order, u64::from(region.range.start));
    let region_end = (
        region_order,
        u64::from(region.range.start) + u64::from(region.range.len),
    );
    selection_start < region_end && region_start < selection_end
}

fn hit_image_region(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<(ImageHitRegion, bool)> {
    let point = viewport.viewport_position(window_position)?;
    scene
        .hit_test_pointer_image_region_with_point(point, viewport.scroll_offset)
        .map(|(region, _, viewport_fixed)| (*region, viewport_fixed))
}

fn append_image_outline(
    rect: Rect,
    clip_rect: Option<acro_geometry::AxisClip>,
    output: &mut Vec<Rect>,
) {
    let Some(rects) = outline_rects(rect) else {
        return;
    };
    output.extend(
        rects
            .into_iter()
            .filter_map(|rect| clip_rect.map_or(Some(rect), |clip| clip.intersect_rect(rect))),
    );
}

fn outline_rects(rect: Rect) -> Option<[Rect; 4]> {
    if !rect.origin.x.is_finite()
        || !rect.origin.y.is_finite()
        || !rect.size.width.is_finite()
        || !rect.size.height.is_finite()
        || rect.size.width <= 0.0
        || rect.size.height <= 0.0
    {
        return None;
    }
    let stroke = 2.0_f32
        .min(rect.size.width / 2.0)
        .min(rect.size.height / 2.0);
    let middle_height = (rect.size.height - stroke * 2.0).max(0.0);
    Some([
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
    ])
}

/// Returns four rectangles forming a clipped outline up to two logical pixels wide.
#[must_use]
pub fn clipped_outline_rects(
    rect: Rect,
    clip_rect: Option<acro_geometry::AxisClip>,
) -> Option<[Rect; 4]> {
    let mut rects = outline_rects(rect)?;
    if let Some(clip) = clip_rect {
        for outline in &mut rects {
            *outline = clip
                .intersect_rect(*outline)
                .unwrap_or_else(|| Rect::new(clip.rect.origin.x, clip.rect.origin.y, 0.0, 0.0));
        }
    }
    Some(rects)
}

#[cfg(test)]
fn hit_text_position(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<TextPosition> {
    hit_text_caret(scene, viewport, window_position).map(|(position, _)| position)
}

/// Resolves a pointer position to a focused text input's nearest grapheme caret stop.
#[must_use]
pub fn hit_text_input_caret(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<(NodeId, usize)> {
    let viewport_point = viewport.viewport_position(window_position)?;
    let (region, point) =
        scene.hit_test_text_input_region_with_point(viewport_point, viewport.scroll_offset)?;
    let first_visible_line = region
        .visible_visual_line_start
        .saturating_sub(region.first_visual_line_index);
    let visible_line_end = first_visible_line.saturating_add(region.visible_line_count);
    let line = region
        .lines
        .as_deref()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter(|(index, _)| *index >= first_visible_line && *index < visible_line_end)
        .map(|(_, line)| line)
        .min_by(|left, right| {
            let vertical_distance = |line: &acro_layout::TextInputHitLine| {
                let top = line.rect.origin.y;
                let bottom = top + line.rect.size.height;
                if point.y < top {
                    top - point.y
                } else if point.y > bottom {
                    point.y - bottom
                } else {
                    0.0
                }
            };
            vertical_distance(left)
                .total_cmp(&vertical_distance(right))
                .then_with(|| right.rect.origin.y.total_cmp(&left.rect.origin.y))
        });
    let (source_id, range, shaped_text, text_origin_x, text_width) = line.map_or(
        (
            region.source,
            region.range,
            region.shaped_text,
            region.text_origin_x,
            region.text_width,
        ),
        |line| {
            (
                line.source,
                line.range,
                line.shaped_text,
                line.text_origin_x,
                line.text_width,
            )
        },
    );
    let Some(source_id) = source_id else {
        return (range.len == 0).then_some((region.node, range.start as usize));
    };
    let source = scene.text_source(source_id)?;
    let rendered_source = scene.rendered_text_source(source_id)?;
    let rendered_start = range.start as usize;
    let rendered_end = rendered_start.checked_add(range.len as usize)?;
    rendered_source.get(rendered_start..rendered_end)?;
    let local_x = point.x - text_origin_x;
    let offset = shaped_text
        .and_then(|shaped_id| scene.shaped_text(shaped_id))
        .and_then(|shaped| {
            shaped_source_caret_offset(scene, source_id, range, shaped, 0.0, local_x)
        })
        .or_else(|| {
            let source_range = scene.source_range_for_rendered(source_id, range)?;
            let mut nearest = None;
            visit_fallback_source_cells(
                scene,
                source_id,
                source_range,
                range,
                text_width,
                0.0,
                |cell, left, right, _| {
                    let start = cell.start as usize;
                    let end = start.saturating_add(cell.len as usize);
                    consider_caret(&mut nearest, left, start, local_x);
                    consider_caret(&mut nearest, right, end, local_x);
                    false
                },
            );
            nearest.map(|(_, offset)| offset)
        })
        .or_else(|| fallback_caret_offset(source, 0, text_width, local_x, 0.0, 0.0))?;
    let offset = nearest_grapheme_boundary(source, offset, 0, source.len())?;
    (source.is_char_boundary(offset)).then_some((region.node, offset))
}

/// Resolves the nearest caret stop on an adjacent visual row of a focused textarea.
#[must_use]
pub fn text_input_visual_vertical_target(
    scene: &Scene,
    node: NodeId,
    current_offset: usize,
    key: TextNavigationKey,
    preferred_x: Option<f32>,
) -> Option<(usize, f32, usize)> {
    let moving_up = match key {
        TextNavigationKey::ArrowUp => true,
        TextNavigationKey::ArrowDown => false,
        _ => return None,
    };
    let region = scene.text_input_hit_fragment()?;
    if region.node != node {
        return None;
    }
    let caret = region.caret_rect?;
    let lines = region.lines.as_deref()?;
    if !caret.origin.x.is_finite() || !caret.origin.y.is_finite() || lines.is_empty() {
        return None;
    }
    let caret_center_y = caret.origin.y + caret.size.height * 0.5;
    if !caret_center_y.is_finite() {
        return None;
    }
    let current_source_id = region
        .source
        .or_else(|| lines.iter().find_map(|line| line.source))?;
    let current_source = scene.text_source(current_source_id)?;
    let current_rendered_offset = scene
        .rendered_range_for_source(
            current_source_id,
            TextRange {
                start: u32::try_from(current_offset.min(current_source.len())).ok()?,
                len: 0,
            },
        )?
        .start as usize;
    let current_line = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            let start = line.range.start as usize;
            start
                .checked_add(line.range.len as usize)
                .is_some_and(|end| {
                    start <= current_rendered_offset && current_rendered_offset <= end
                })
        })
        .min_by(|(_, left), (_, right)| {
            let center_y = |line: &acro_layout::TextInputHitLine| {
                line.rect.origin.y + line.rect.size.height * 0.5
            };
            (center_y(left) - caret_center_y)
                .abs()
                .total_cmp(&(center_y(right) - caret_center_y).abs())
        })
        .map(|(index, _)| index)?;
    let target_index = if moving_up {
        current_line.checked_sub(1)?
    } else {
        current_line.checked_add(1)?
    };
    let target_line = lines.get(target_index)?;
    let desired_x = preferred_x.unwrap_or(caret.origin.x);
    if !desired_x.is_finite()
        || !target_line.text_origin_x.is_finite()
        || !target_line.text_width.is_finite()
    {
        return None;
    }
    let source_id = target_line.source?;
    let source = scene.text_source(source_id)?;
    let source_range = scene.source_range_for_rendered(source_id, target_line.range)?;
    let source_start = source_range.start as usize;
    let source_end = source_start.checked_add(source_range.len as usize)?;
    let offset = if target_line.range.len == 0 {
        source_start
    } else {
        let local_x = desired_x - target_line.text_origin_x;
        let offset = target_line
            .shaped_text
            .and_then(|shaped_id| scene.shaped_text(shaped_id))
            .and_then(|shaped| {
                shaped_source_caret_offset(
                    scene,
                    source_id,
                    target_line.range,
                    shaped,
                    0.0,
                    local_x,
                )
            })
            .or_else(|| {
                let mut nearest = None;
                visit_fallback_source_cells(
                    scene,
                    source_id,
                    source_range,
                    target_line.range,
                    target_line.text_width,
                    0.0,
                    |cell, left, right, _| {
                        let source_start = cell.start as usize;
                        let source_end = source_start.saturating_add(cell.len as usize);
                        consider_caret(&mut nearest, left, source_start, local_x);
                        consider_caret(&mut nearest, right, source_end, local_x);
                        false
                    },
                );
                nearest.map(|(_, offset)| offset)
            })?;
        nearest_grapheme_boundary(source, offset, source_start, source_end)?
    };
    let target_visual_line = region.first_visual_line_index.saturating_add(target_index);
    let mut scroll_top_visual_line = region.visible_visual_line_start;
    if target_visual_line < scroll_top_visual_line {
        scroll_top_visual_line = target_visual_line;
    } else if target_visual_line >= scroll_top_visual_line.saturating_add(region.visible_line_count)
    {
        scroll_top_visual_line = target_visual_line
            .saturating_add(1)
            .saturating_sub(region.visible_line_count);
    }
    let maximum_start = region
        .total_visual_line_count
        .saturating_sub(region.visible_line_count);
    Some((offset, desired_x, scroll_top_visual_line.min(maximum_start)))
}

#[cfg(test)]
fn hit_text_caret(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> Option<(TextPosition, f32)> {
    hit_text_caret_with_policy(scene, viewport, window_position, false)
        .map(|(position, line_y, _)| (position, line_y))
}

fn hit_text_caret_with_policy(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
    allow_unselectable: bool,
) -> Option<(TextPosition, f32, bool)> {
    let viewport_point = viewport.viewport_position(window_position)?;
    // CSS UI keeps text selection available even when pointer-events excludes the box
    // from event targeting, so caret mapping uses the geometric text query.
    let (region, point, viewport_fixed) =
        scene.hit_test_text_region_with_point(viewport_point, viewport.scroll_offset)?;
    let (position, line_y) =
        text_caret_for_region_with_policy(scene, region, point, allow_unselectable)?;
    Some((position, line_y, viewport_fixed))
}

fn text_caret_for_region_with_policy(
    scene: &Scene,
    region: &TextHitRegion,
    point: Point,
    allow_unselectable: bool,
) -> Option<(TextPosition, f32)> {
    if !region.selection_enabled && !allow_unselectable {
        return None;
    }
    let source = scene.text_source(region.source)?;
    let start = region.range.start as usize;
    let end = start.checked_add(region.range.len as usize)?;
    source.get(start..end)?;
    let local_x = (point.x - region.rect.origin.x).clamp(0.0, region.rect.size.width);
    let leading_collapsed_spacing = region.leading_collapsed_spacing.max(0.0);
    let offset = if (leading_collapsed_spacing > 0.0 && local_x < leading_collapsed_spacing)
        || (region.collapsed_spacing > 0.0
            && local_x >= region.rect.size.width - region.collapsed_spacing)
        || (region.trailing_spacing != 0.0 && local_x >= region.rect.size.width)
    {
        Some(end)
    } else {
        region
            .shaped_text
            .and_then(|shaped_id| scene.shaped_text(shaped_id))
            .and_then(|shaped| {
                shaped_source_caret_offset(
                    scene,
                    region.source,
                    region.rendered_range,
                    shaped,
                    region.letter_spacing,
                    local_x - leading_collapsed_spacing,
                )
            })
            .or_else(|| fallback_source_caret_offset(scene, region, local_x))
    }?;
    let offset = nearest_grapheme_boundary(source, offset, start, end)?;
    let offset = u32::try_from(offset).ok()?;
    source.is_char_boundary(offset as usize).then_some((
        TextPosition {
            node: region.node,
            source: region.source,
            offset,
            scene_generation: scene.generation(),
        },
        region.rect.origin.y,
    ))
}

fn shaped_source_caret_offset(
    scene: &Scene,
    source: acro_text::TextResourceId,
    rendered_range: TextRange,
    shaped: &ShapedText,
    letter_spacing: f32,
    x: f32,
) -> Option<usize> {
    let mut nearest = None;
    visit_shaped_source_cells(
        scene,
        source,
        rendered_range,
        shaped,
        letter_spacing,
        |cell| {
            let start = cell.range.start as usize;
            let end = start.saturating_add(cell.range.len as usize);
            let (left_offset, right_offset) = if cell.rtl { (end, start) } else { (start, end) };
            consider_caret(&mut nearest, cell.left, left_offset, x);
            consider_caret(&mut nearest, cell.right, right_offset, x);
            false
        },
    );
    nearest.map(|(_, offset)| offset)
}

fn fallback_source_caret_offset(
    scene: &Scene,
    region: &acro_paint::TextHitRegion,
    x: f32,
) -> Option<usize> {
    let mut nearest = None;
    visit_fallback_source_cells(
        scene,
        region.source,
        region.range,
        region.rendered_range,
        region.rect.size.width
            - region.leading_collapsed_spacing.max(0.0)
            - region.trailing_spacing.max(0.0)
            - region.collapsed_spacing.max(0.0),
        region.letter_spacing,
        |range, left, right, is_end| {
            let start = range.start as usize;
            let end = start.saturating_add(range.len as usize);
            consider_caret(
                &mut nearest,
                left + region.leading_collapsed_spacing.max(0.0),
                start,
                x,
            );
            consider_caret(
                &mut nearest,
                right
                    + region.leading_collapsed_spacing.max(0.0)
                    + if is_end {
                        region.trailing_spacing + region.collapsed_spacing
                    } else {
                        0.0
                    },
                end,
                x,
            );
            false
        },
    );
    nearest.map(|(_, offset)| offset)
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

#[derive(Clone, Copy, Debug, PartialEq)]
struct CaretStop {
    position: TextPosition,
    x: f32,
    line_y: f32,
    line_height: f32,
    clip_rect: Option<acro_geometry::AxisClip>,
    clip_context_id: u32,
    viewport_fixed: bool,
    is_range_start: bool,
    is_range_end: bool,
}

fn caret_affinity_for_position(
    region: &acro_paint::TextHitRegion,
    position: TextPosition,
) -> CaretAffinity {
    let range_start = region.range.start as usize;
    let range_end = range_start.saturating_add(region.range.len as usize);
    match position.offset as usize {
        offset if offset == range_end => CaretAffinity::Upstream,
        offset if offset == range_start => CaretAffinity::Downstream,
        _ => CaretAffinity::Neutral,
    }
}

fn find_caret_stop_with_affinity(
    scene: &Scene,
    position: TextPosition,
    affinity: CaretAffinity,
) -> Option<CaretStop> {
    let mut first = None;
    let mut preferred = None;
    visit_caret_stops(scene, |stop| {
        if stop.position != position {
            return false;
        }
        first.get_or_insert(stop);
        let matches_affinity = match affinity {
            CaretAffinity::Neutral => false,
            CaretAffinity::Upstream => stop.is_range_end,
            CaretAffinity::Downstream => stop.is_range_start,
        };
        if matches_affinity {
            preferred = Some(stop);
            true
        } else {
            false
        }
    });
    preferred.or(first)
}

fn find_caret_stop(
    scene: &Scene,
    position: TextPosition,
    preferred_line_y: Option<f32>,
) -> Option<CaretStop> {
    let mut found = None;
    visit_caret_stops(scene, |stop| {
        if stop.position == position {
            if found.is_none() || preferred_line_y == Some(stop.line_y) {
                found = Some(stop);
            }
            preferred_line_y.is_none_or(|line_y| line_y == stop.line_y)
        } else {
            false
        }
    });
    found
}

fn find_caret_stop_in_line(
    scene: &Scene,
    region_order: &[usize],
    position: TextPosition,
    line_y: f32,
) -> Option<CaretStop> {
    let (start, end) = same_line_region_range(scene, region_order, line_y);
    let mut found = None;
    visit_line_caret_stops(scene, region_order, start, end, |stop| {
        if stop.position == position {
            found = Some(stop);
            true
        } else {
            false
        }
    });
    found
}

fn visit_caret_stops(scene: &Scene, mut visit: impl FnMut(CaretStop) -> bool) -> bool {
    for (region_index, region) in scene.text_hit_regions().iter().enumerate() {
        if visit_caret_stops_in_region(scene, region_index, region, &mut visit) {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy)]
struct ShapedSourceCell {
    range: TextRange,
    left: f32,
    right: f32,
    rtl: bool,
    rendered_end: usize,
}

fn visit_shaped_source_cells(
    scene: &Scene,
    source: acro_text::TextResourceId,
    rendered_range: TextRange,
    shaped: &ShapedText,
    letter_spacing: f32,
    mut visit: impl FnMut(ShapedSourceCell) -> bool,
) -> bool {
    let rendered_start = rendered_range.start as usize;
    let Some(rendered_end) = rendered_start.checked_add(rendered_range.len as usize) else {
        return false;
    };
    let mut pending: Option<ShapedSourceCell> = None;
    let mut run_origin = 0.0;
    let apply_tracking = letter_spacing.is_finite()
        && letter_spacing > 0.0
        && shaped.runs.len() == 1
        && shaped
            .runs
            .first()
            .is_some_and(|run| run.direction == TextDirection::LeftToRight);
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
        let mut previous_cluster = false;
        let mut added_spacing = 0.0;
        while index < run.glyphs.len() {
            let cluster = run.glyphs[index].cluster;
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
            if apply_tracking && previous_cluster {
                cursor += letter_spacing;
                added_spacing += letter_spacing;
            }
            previous_cluster = true;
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
            let local_end = local_start.checked_add(cluster.len as usize);
            let Some(local_end) = local_end.filter(|end| *end <= rendered_range.len as usize)
            else {
                continue;
            };
            let absolute_start = rendered_start.checked_add(local_start);
            let absolute_end = rendered_start.checked_add(local_end);
            let (Some(absolute_start), Some(absolute_end)) = (absolute_start, absolute_end) else {
                continue;
            };
            if absolute_start < rendered_start || absolute_end > rendered_end {
                continue;
            }
            let Ok(absolute_start) = u32::try_from(absolute_start) else {
                continue;
            };
            let Some(source_range) = scene.source_range_for_rendered(
                source,
                TextRange {
                    start: absolute_start,
                    len: cluster.len,
                },
            ) else {
                continue;
            };
            let current = ShapedSourceCell {
                range: source_range,
                left,
                right,
                rtl,
                rendered_end: absolute_end,
            };
            match pending {
                Some(previous)
                    if previous.range == current.range && previous.rtl == current.rtl =>
                {
                    pending = Some(ShapedSourceCell {
                        left: previous.left.min(current.left),
                        right: previous.right.max(current.right),
                        rendered_end: previous.rendered_end.max(current.rendered_end),
                        ..previous
                    });
                }
                Some(previous) => {
                    if visit(previous) {
                        return true;
                    }
                    pending = Some(current);
                }
                None => pending = Some(current),
            }
        }
        run_origin += run_advance + added_spacing;
    }
    pending.is_some_and(visit)
}

#[derive(Clone, Copy)]
struct FallbackSourceCell {
    range: TextRange,
    left: f32,
    right: f32,
    rendered_end: usize,
}

fn visit_fallback_source_cells(
    scene: &Scene,
    source: acro_text::TextResourceId,
    source_range: TextRange,
    rendered_range: TextRange,
    width: f32,
    letter_spacing: f32,
    mut visit: impl FnMut(TextRange, f32, f32, bool) -> bool,
) -> bool {
    let Some(rendered) = scene.rendered_text_source(source) else {
        return false;
    };
    let rendered_start = rendered_range.start as usize;
    let Some(rendered_end) = rendered_start.checked_add(rendered_range.len as usize) else {
        return false;
    };
    let Some(text) = rendered.get(rendered_start..rendered_end) else {
        return false;
    };
    let Some(mut mapper) = scene.text_range_mapper_for_rendered(source, rendered_range.start)
    else {
        return false;
    };
    let visible_count = text
        .graphemes(true)
        .filter(|grapheme| !is_zero_width_formatting_text(grapheme))
        .count();
    if visible_count == 0 {
        return false;
    }
    let spacing = if letter_spacing.is_finite() {
        letter_spacing
    } else {
        0.0
    };
    let base_width = ((width - spacing * visible_count.saturating_sub(1) as f32)
        / visible_count as f32)
        .max(0.0);
    let mut x = 0.0;
    let mut visible_index = 0usize;
    let mut rendered_cursor = rendered_start;
    let mut pending: Option<FallbackSourceCell> = None;
    for grapheme in text.graphemes(true) {
        let rendered_cell_start = rendered_cursor;
        let rendered_cell_end = rendered_cell_start + grapheme.len();
        rendered_cursor = rendered_cell_end;
        let Some(source_cell) = mapper.source_range_for_rendered(TextRange {
            start: u32::try_from(rendered_cell_start).unwrap_or(u32::MAX),
            len: u32::try_from(grapheme.len()).unwrap_or(u32::MAX),
        }) else {
            continue;
        };
        let (left, right) = if is_zero_width_formatting_text(grapheme) {
            (x, x)
        } else {
            let left = x;
            let mut right = left + base_width;
            if visible_index + 1 < visible_count {
                right += spacing;
            }
            x = right;
            visible_index += 1;
            (left, right)
        };
        let current = FallbackSourceCell {
            range: source_cell,
            left,
            right,
            rendered_end: rendered_cell_end,
        };
        match pending {
            Some(previous) if previous.range == current.range => {
                pending = Some(FallbackSourceCell {
                    left: previous.left.min(current.left),
                    right: previous.right.max(current.right),
                    rendered_end: current.rendered_end,
                    ..previous
                });
            }
            Some(previous) => {
                let is_end = previous.rendered_end == rendered_end;
                if visit(previous.range, previous.left, previous.right, is_end) {
                    return true;
                }
                pending = Some(current);
            }
            None => pending = Some(current),
        }
    }
    if let Some(pending) = pending {
        let source_end = source_range.start as usize + source_range.len as usize;
        let is_end = pending.rendered_end == rendered_end
            && pending.range.start as usize + pending.range.len as usize == source_end;
        return visit(pending.range, pending.left, pending.right, is_end);
    }
    false
}

fn visit_caret_stops_in_region(
    scene: &Scene,
    region_index: usize,
    region: &acro_paint::TextHitRegion,
    visit: &mut impl FnMut(CaretStop) -> bool,
) -> bool {
    if !region.selection_enabled {
        return false;
    }
    let Some(source) = scene.text_source(region.source) else {
        return false;
    };
    let range_start = region.range.start as usize;
    let Some(range_end) = range_start.checked_add(region.range.len as usize) else {
        return false;
    };
    if source.get(range_start..range_end).is_none() {
        return false;
    }
    let rendered_start = region.rendered_range.start as usize;
    let Some(rendered_end) = rendered_start.checked_add(region.rendered_range.len as usize) else {
        return false;
    };
    let Some(rendered_source) = scene.rendered_text_source(region.source) else {
        return false;
    };
    if rendered_source.get(rendered_start..rendered_end).is_none() {
        return false;
    }
    if let Some(shaped) = region.shaped_text.and_then(|id| scene.shaped_text(id)) {
        visit_shaped_source_cells(
            scene,
            region.source,
            region.rendered_range,
            shaped,
            region.letter_spacing,
            |cell| {
                let start = cell.range.start as usize;
                let end = start.saturating_add(cell.range.len as usize);
                if start < range_start || end > range_end || start >= end {
                    return false;
                }
                let start_x = region.rect.origin.x + if cell.rtl { cell.right } else { cell.left };
                let end_x = region.rect.origin.x
                    + if cell.rtl {
                        cell.left
                    } else {
                        cell.right
                            + if cell.rendered_end == rendered_end {
                                region.trailing_spacing
                            } else {
                                0.0
                            }
                    };
                for (offset, x) in [(start, start_x), (end, end_x)] {
                    if x.is_finite()
                        && region.rect.origin.y.is_finite()
                        && caret_stop_is_visible(region, x)
                        && visit(CaretStop {
                            position: TextPosition {
                                node: region.node,
                                source: region.source,
                                offset: offset as u32,
                                scene_generation: scene.generation(),
                            },
                            x,
                            line_y: region.rect.origin.y,
                            line_height: region.rect.size.height,
                            clip_rect: region.clip_rect,
                            clip_context_id: region.clip_context_id,
                            viewport_fixed: scene.is_viewport_fixed_text_region(region_index),
                            is_range_start: offset == range_start,
                            is_range_end: offset == range_end,
                        })
                    {
                        return true;
                    }
                }
                false
            },
        )
    } else {
        visit_fallback_source_cells(
            scene,
            region.source,
            region.range,
            region.rendered_range,
            region.rect.size.width - region.trailing_spacing.max(0.0),
            region.letter_spacing,
            |cell_range, left, right, is_end| {
                let start = cell_range.start as usize;
                let end = start.saturating_add(cell_range.len as usize);
                let right = right + if is_end { region.trailing_spacing } else { 0.0 };
                for (offset, x) in [(start, left), (end, right)] {
                    let x = region.rect.origin.x + x;
                    if x.is_finite()
                        && region.rect.origin.y.is_finite()
                        && caret_stop_is_visible(region, x)
                        && visit(CaretStop {
                            position: TextPosition {
                                node: region.node,
                                source: region.source,
                                offset: offset as u32,
                                scene_generation: scene.generation(),
                            },
                            x,
                            line_y: region.rect.origin.y,
                            line_height: region.rect.size.height,
                            clip_rect: region.clip_rect,
                            clip_context_id: region.clip_context_id,
                            viewport_fixed: scene.is_viewport_fixed_text_region(region_index),
                            is_range_start: offset == range_start,
                            is_range_end: offset == range_end,
                        })
                    {
                        return true;
                    }
                }
                false
            },
        )
    }
}

fn caret_stop_is_visible(region: &acro_paint::TextHitRegion, x: f32) -> bool {
    region.clip_rect.is_none_or(|clip| {
        clip.intersect_rect(Rect::new(
            x,
            region.rect.origin.y,
            1.0,
            region.rect.size.height,
        ))
        .is_some()
    })
}

fn ordered_text_positions(
    scene: &Scene,
    first: TextPosition,
    second: TextPosition,
) -> (TextPosition, TextPosition) {
    if text_position_order_key(scene, first) <= text_position_order_key(scene, second) {
        (first, second)
    } else {
        (second, first)
    }
}

fn text_position_order_key(scene: &Scene, position: TextPosition) -> (usize, u32) {
    let order = scene
        .copy_text_nodes()
        .iter()
        .position(|node| node.node == position.node && node.source == position.source)
        .unwrap_or(usize::MAX);
    (order, position.offset)
}

fn ordered_after(scene: &Scene, first: TextPosition, second: TextPosition) -> bool {
    first != second
        && text_position_order_key(scene, first) < text_position_order_key(scene, second)
}

fn same_line_region_range(scene: &Scene, region_order: &[usize], line_y: f32) -> (usize, usize) {
    let regions = scene.text_hit_regions();
    let start = region_order.partition_point(|index| regions[*index].rect.origin.y < line_y);
    let end = region_order.partition_point(|index| regions[*index].rect.origin.y <= line_y);
    (start, end)
}

fn nearest_selectable_line_y(scene: &Scene, region_order: &[usize], target_y: f32) -> Option<f32> {
    let regions = scene.text_hit_regions();
    let mut nearest: Option<(f32, f32)> = None;
    let mut start = 0;
    while start < region_order.len() {
        let line_y = regions[region_order[start]].rect.origin.y;
        let mut end = start + 1;
        while end < region_order.len() && regions[region_order[end]].rect.origin.y == line_y {
            end += 1;
        }
        let mut representative = None;
        visit_line_caret_stops(scene, region_order, start, end, |stop| {
            representative = Some(stop);
            true
        });
        if let Some(stop) = representative {
            let line_bottom = stop.line_y + stop.line_height.max(0.0);
            let distance = if target_y < stop.line_y {
                stop.line_y - target_y
            } else if target_y > line_bottom {
                target_y - line_bottom
            } else {
                0.0
            };
            if nearest.is_none_or(|(current, _)| distance < current) {
                nearest = Some((distance, line_y));
            }
        }
        start = end;
    }
    nearest.map(|(_, line_y)| line_y)
}

fn nearest_caret_stop_in_line(
    scene: &Scene,
    region_order: &[usize],
    start: usize,
    end: usize,
    target_x: f32,
) -> Option<CaretStop> {
    let mut nearest: Option<(f32, CaretStop)> = None;
    visit_line_caret_stops(scene, region_order, start, end, |stop| {
        let distance = (stop.x - target_x).abs();
        if distance.is_finite()
            && nearest.is_none_or(|(current_distance, current_stop)| {
                distance < current_distance
                    || (distance == current_distance && stop.x < current_stop.x)
            })
        {
            nearest = Some((distance, stop));
        }
        false
    });
    nearest.map(|(_, stop)| stop)
}

fn adjacent_line_region_range(
    scene: &Scene,
    region_order: &[usize],
    line_y: f32,
    previous: bool,
) -> Option<(f32, usize, usize)> {
    let regions = scene.text_hit_regions();
    if previous {
        let mut end = region_order.partition_point(|index| regions[*index].rect.origin.y < line_y);
        while end > 0 {
            let adjacent_y = regions[region_order[end - 1]].rect.origin.y;
            let mut start = end - 1;
            while start > 0 && regions[region_order[start - 1]].rect.origin.y == adjacent_y {
                start -= 1;
            }
            if line_region_has_caret_stop(scene, region_order, start, end) {
                return Some((adjacent_y, start, end));
            }
            end = start;
        }
    } else {
        let mut start =
            region_order.partition_point(|index| regions[*index].rect.origin.y <= line_y);
        while start < region_order.len() {
            let adjacent_y = regions[region_order[start]].rect.origin.y;
            let mut end = start + 1;
            while end < region_order.len() && regions[region_order[end]].rect.origin.y == adjacent_y
            {
                end += 1;
            }
            if line_region_has_caret_stop(scene, region_order, start, end) {
                return Some((adjacent_y, start, end));
            }
            start = end;
        }
    }
    None
}

fn line_region_has_caret_stop(
    scene: &Scene,
    region_order: &[usize],
    start: usize,
    end: usize,
) -> bool {
    let regions = scene.text_hit_regions();
    region_order[start..end]
        .iter()
        .any(|index| visit_caret_stops_in_region(scene, *index, &regions[*index], &mut |_| true))
}

fn visit_line_caret_stops(
    scene: &Scene,
    region_order: &[usize],
    start: usize,
    end: usize,
    mut visit: impl FnMut(CaretStop) -> bool,
) -> bool {
    let regions = scene.text_hit_regions();
    for index in &region_order[start..end] {
        if visit_caret_stops_in_region(scene, *index, &regions[*index], &mut visit) {
            return true;
        }
    }
    false
}

fn navigate_caret(
    scene: &Scene,
    origin: CaretStop,
    key: TextNavigationKey,
    region_order: &[usize],
) -> Option<CaretStop> {
    if matches!(
        key,
        TextNavigationKey::ArrowUp | TextNavigationKey::ArrowDown
    ) {
        let (line_y, start, end) = adjacent_line_region_range(
            scene,
            region_order,
            origin.line_y,
            key == TextNavigationKey::ArrowUp,
        )?;
        let mut adjacent = None;
        visit_line_caret_stops(scene, region_order, start, end, |stop| {
            if stop.position != origin.position
                && stop.line_y == line_y
                && adjacent.is_none_or(|current: CaretStop| {
                    (stop.x - origin.x).abs() < (current.x - origin.x).abs()
                })
            {
                adjacent = Some(stop);
            }
            false
        });
        return adjacent;
    }

    let (start, end) = same_line_region_range(scene, region_order, origin.line_y);
    let mut same_line = None;
    visit_line_caret_stops(scene, region_order, start, end, |stop| {
        if stop.position == origin.position {
            return false;
        }
        match key {
            TextNavigationKey::ArrowLeft => {
                let before = stop.x < origin.x
                    || (stop.x == origin.x && ordered_after(scene, stop.position, origin.position));
                if before
                    && same_line.is_none_or(|current: CaretStop| {
                        stop.x > current.x
                            || (stop.x == current.x
                                && ordered_after(scene, current.position, stop.position))
                    })
                {
                    same_line = Some(stop);
                }
            }
            TextNavigationKey::ArrowRight => {
                let after = stop.x > origin.x
                    || (stop.x == origin.x && ordered_after(scene, origin.position, stop.position));
                if after
                    && same_line.is_none_or(|current: CaretStop| {
                        stop.x < current.x
                            || (stop.x == current.x
                                && ordered_after(scene, stop.position, current.position))
                    })
                {
                    same_line = Some(stop);
                }
            }
            TextNavigationKey::Home => {
                if same_line.is_none_or(|current: CaretStop| stop.x < current.x) {
                    same_line = Some(stop);
                }
            }
            TextNavigationKey::End => {
                if same_line.is_none_or(|current: CaretStop| stop.x > current.x) {
                    same_line = Some(stop);
                }
            }
            TextNavigationKey::ArrowUp | TextNavigationKey::ArrowDown => {}
        }
        false
    });

    if same_line.is_some() || matches!(key, TextNavigationKey::Home | TextNavigationKey::End) {
        return same_line;
    }
    let previous = key == TextNavigationKey::ArrowLeft;
    let (line_y, start, end) =
        adjacent_line_region_range(scene, region_order, origin.line_y, previous)?;
    let mut adjacent = None;
    visit_line_caret_stops(scene, region_order, start, end, |stop| {
        if stop.position != origin.position && stop.line_y == line_y {
            let preferred = match key {
                TextNavigationKey::ArrowLeft => {
                    adjacent.is_none_or(|current: CaretStop| stop.x > current.x)
                }
                TextNavigationKey::ArrowRight => {
                    adjacent.is_none_or(|current: CaretStop| stop.x < current.x)
                }
                TextNavigationKey::Home
                | TextNavigationKey::End
                | TextNavigationKey::ArrowUp
                | TextNavigationKey::ArrowDown => false,
            };
            if preferred {
                adjacent = Some(stop);
            }
        }
        false
    });
    adjacent
}

fn consider_caret(nearest: &mut Option<(f32, usize)>, x: f32, offset: usize, target_x: f32) {
    let distance = (target_x - x).abs();
    if nearest.is_none_or(|(best, _)| distance < best) {
        *nearest = Some((distance, offset));
    }
}

fn fallback_caret_offset(
    text: &str,
    source_start: usize,
    width: f32,
    x: f32,
    letter_spacing: f32,
    trailing_spacing: f32,
) -> Option<usize> {
    let mut nearest = None;
    visit_fallback_grapheme_cells(
        text,
        source_start,
        width - trailing_spacing.max(0.0),
        letter_spacing,
        |start, end, left, right| {
            consider_caret(&mut nearest, left, start, x);
            consider_caret(
                &mut nearest,
                right
                    + if end == source_start + text.len() {
                        trailing_spacing
                    } else {
                        0.0
                    },
                end,
                x,
            );
            false
        },
    );
    nearest.map(|(_, offset)| offset).or(Some(source_start))
}

fn visit_fallback_grapheme_cells(
    text: &str,
    source_start: usize,
    width: f32,
    letter_spacing: f32,
    mut visit: impl FnMut(usize, usize, f32, f32) -> bool,
) -> bool {
    let visible_count = text
        .graphemes(true)
        .filter(|grapheme| !is_zero_width_formatting_text(grapheme))
        .count();
    if visible_count == 0 {
        return false;
    }
    let spacing = if letter_spacing.is_finite() {
        letter_spacing
    } else {
        0.0
    };
    let base_width = ((width - spacing * visible_count.saturating_sub(1) as f32)
        / visible_count as f32)
        .max(0.0);
    let mut x = 0.0;
    let mut visible_index = 0;
    let mut byte_offset = source_start;
    for grapheme in text.graphemes(true) {
        let next_offset = byte_offset + grapheme.len();
        if is_zero_width_formatting_text(grapheme) {
            if visit(byte_offset, next_offset, x, x) {
                return true;
            }
        } else {
            let left = x;
            let mut right = left + base_width;
            if visible_index + 1 < visible_count {
                right += spacing;
            }
            x = right;
            if visit(byte_offset, next_offset, left, right) {
                return true;
            }
            visible_index += 1;
        }
        byte_offset = next_offset;
    }
    false
}

#[cfg(test)]
fn copy_selected_text(scene: &Scene, selection: TextSelection) -> Option<String> {
    copy_selected_text_with_policy(scene, selection, false)
}

fn copy_selected_text_with_policy(
    scene: &Scene,
    selection: TextSelection,
    allow_unselectable: bool,
) -> Option<String> {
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
        if !node.selection_enabled && !allow_unselectable {
            continue;
        }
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

#[cfg(test)]
fn build_selection_rects(
    scene: &Scene,
    selection: TextSelection,
    preferred_line_y: Option<f32>,
    rects: &mut Vec<Rect>,
    clip_context_ids: &mut Vec<u32>,
) {
    build_selection_rects_with_policy(
        scene,
        selection,
        preferred_line_y,
        false,
        rects,
        clip_context_ids,
        &mut Vec::new(),
    );
}

fn build_selection_rects_with_policy(
    scene: &Scene,
    selection: TextSelection,
    preferred_line_y: Option<f32>,
    allow_unselectable: bool,
    rects: &mut Vec<Rect>,
    clip_context_ids: &mut Vec<u32>,
    viewport_fixed: &mut Vec<bool>,
) {
    if selection.is_collapsed() {
        if let Some(stop) = find_caret_stop(scene, selection.focus, preferred_line_y) {
            rects.push(Rect::new(stop.x, stop.line_y, 1.0, stop.line_height));
            clip_context_ids.push(stop.clip_context_id);
            viewport_fixed.push(stop.viewport_fixed);
        }
        return;
    }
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
    let mut previous_clip = None;
    for (region_index, region) in scene.text_hit_regions().iter().enumerate() {
        if !region.selection_enabled && !allow_unselectable {
            previous_clip = None;
            continue;
        }
        let source_index = region.source.index();
        if source_index < start_source || source_index > end_source {
            previous_clip = None;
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
        let selection_continues =
            source_index < end_source || (source_index == end_source && end_offset > region_end);
        if selected_start >= selected_end {
            if source_index == start_source
                && start_offset >= region_end
                && selection_continues
                && (region.leading_collapsed_spacing > 0.0
                    || region.collapsed_spacing > 0.0
                    || region.trailing_spacing > 0.0)
            {
                let leading_spacing = region.leading_collapsed_spacing.max(0.0);
                let trailing_spacing =
                    region.trailing_spacing.max(0.0) + region.collapsed_spacing.max(0.0);
                let (origin_x, width) = match region.direction {
                    TextDirection::RightToLeft => (region.rect.origin.x, leading_spacing),
                    TextDirection::LeftToRight => (
                        region.rect.origin.x + region.rect.size.width - trailing_spacing,
                        trailing_spacing,
                    ),
                };
                if width > 0.0 {
                    let rect = Rect::new(
                        origin_x,
                        region.rect.origin.y,
                        width,
                        region.rect.size.height,
                    );
                    let Some(rect) = region
                        .clip_rect
                        .map_or(Some(rect), |clip| clip.intersect_rect(rect))
                    else {
                        continue;
                    };
                    rects.push(rect);
                    clip_context_ids.push(region.clip_context_id);
                    viewport_fixed.push(scene.is_viewport_fixed_text_region(region_index));
                }
                previous_clip = Some((region.clip_rect, region.clip_context_id));
            } else {
                previous_clip = None;
            }
            continue;
        }
        let Some(rect) = selection_rect_for_region(
            scene,
            region,
            selected_start,
            selected_end,
            selection_continues,
        ) else {
            previous_clip = None;
            continue;
        };
        let Some(rect) = region
            .clip_rect
            .map_or(Some(rect), |clip| clip.intersect_rect(rect))
        else {
            previous_clip = None;
            continue;
        };
        let clip_key = Some((region.clip_rect, region.clip_context_id));
        let fixed_coordinate = scene.is_viewport_fixed_text_region(region_index);
        if previous_clip == clip_key && viewport_fixed.last() == Some(&fixed_coordinate) {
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
        }
        rects.push(rect);
        clip_context_ids.push(region.clip_context_id);
        viewport_fixed.push(fixed_coordinate);
        previous_clip = clip_key;
    }
}

fn retag_text_position(
    scene: &Scene,
    position: TextPosition,
    allow_unselectable: bool,
) -> Option<TextPosition> {
    let region = scene.text_hit_regions().iter().find(|region| {
        region.node == position.node && (region.selection_enabled || allow_unselectable)
    })?;
    let source = scene.text_source(region.source)?;
    let offset = position.offset as usize;
    source.get(offset..offset)?;
    Some(TextPosition {
        source: region.source,
        scene_generation: scene.generation(),
        ..position
    })
}

fn selection_rect_for_region(
    scene: &Scene,
    region: &acro_paint::TextHitRegion,
    selected_start: usize,
    selected_end: usize,
    selection_continues: bool,
) -> Option<Rect> {
    let rendered = scene.rendered_text_source(region.source)?;
    let rendered_start = region.rendered_range.start as usize;
    let rendered_end = rendered_start.checked_add(region.rendered_range.len as usize)?;
    rendered.get(rendered_start..rendered_end)?;
    let leading_collapsed_spacing = region.leading_collapsed_spacing.max(0.0);
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    if let Some(shaped) = region.shaped_text.and_then(|id| scene.shaped_text(id)) {
        visit_shaped_source_cells(
            scene,
            region.source,
            region.rendered_range,
            shaped,
            region.letter_spacing,
            |cell| {
                let source_start = cell.range.start as usize;
                let source_end = source_start.saturating_add(cell.range.len as usize);
                if source_start < selected_end && selected_start < source_end {
                    min_x = min_x.min(cell.left + leading_collapsed_spacing);
                    max_x = max_x.max(
                        cell.right
                            + leading_collapsed_spacing
                            + if cell.rendered_end == rendered_end
                                && source_end
                                    == region.range.start as usize + region.range.len as usize
                            {
                                region.trailing_spacing.max(0.0)
                                    + if selection_continues
                                        && source_end
                                            == region.range.start as usize
                                                + region.range.len as usize
                                    {
                                        region.collapsed_spacing.max(0.0)
                                    } else {
                                        0.0
                                    }
                            } else {
                                0.0
                            },
                    );
                }
                false
            },
        );
    } else {
        visit_fallback_source_cells(
            scene,
            region.source,
            region.range,
            region.rendered_range,
            region.rect.size.width
                - leading_collapsed_spacing
                - region.trailing_spacing.max(0.0)
                - region.collapsed_spacing.max(0.0),
            region.letter_spacing,
            |cell_range, left, right, is_end| {
                let cell_start = cell_range.start as usize;
                let cell_end = cell_start.saturating_add(cell_range.len as usize);
                if cell_start < selected_end && selected_start < cell_end {
                    min_x = min_x.min(left + leading_collapsed_spacing);
                    max_x = max_x.max(
                        right
                            + leading_collapsed_spacing
                            + if is_end && cell_end == selected_end {
                                region.trailing_spacing.max(0.0)
                                    + if selection_continues
                                        && cell_end
                                            == region.range.start as usize
                                                + region.range.len as usize
                                    {
                                        region.collapsed_spacing.max(0.0)
                                    } else {
                                        0.0
                                    }
                            } else {
                                0.0
                            },
                    );
                }
                false
            },
        );
    }
    if selection_continues
        && selected_start == region.range.start as usize
        && selected_end == region.range.start as usize + region.range.len as usize
        && leading_collapsed_spacing > 0.0
    {
        min_x = 0.0;
    }
    (min_x.is_finite() && max_x > min_x).then_some(Rect::new(
        region.rect.origin.x + min_x,
        region.rect.origin.y,
        max_x - min_x,
        region.rect.size.height,
    ))
}

fn hit_target_and_cursor(
    scene: &Scene,
    viewport: ContentViewport,
    window_position: Point,
) -> (Option<&acro_paint::LinkHitRegion>, Cursor) {
    viewport
        .viewport_position(window_position)
        .map_or((None, Cursor::Default), |viewport_point| {
            scene.hit_test_link_and_cursor(viewport_point, viewport.scroll_offset)
        })
}

fn exceeds_drag_threshold(start: Point, current: Point) -> bool {
    if !point_is_finite(start) || !point_is_finite(current) {
        return true;
    }
    let delta_x = current.x - start.x;
    let delta_y = current.y - start.y;
    delta_x * delta_x + delta_y * delta_y > DRAG_CANCEL_DISTANCE * DRAG_CANCEL_DISTANCE
}

/// Returns whether pointer movement exceeds the shared click-cancel distance.
#[must_use]
pub fn pointer_drag_threshold_exceeded(start: Point, current: Point) -> bool {
    exceeds_drag_threshold(start, current)
}

fn point_is_finite(point: Point) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{ElementClickController, ElementKeyboardController};
    use acro_foundation::{Cursor, NodeId};
    use acro_geometry::{CornerMask, Point, Rect, Size};
    use acro_layout::{
        CopyTextNode, TextInputHitFragment, TextInputHitLine, TextMeasurer, layout_document,
    };
    use acro_paint::{HitTestItem, ImageHitRegion, LinkHitRegion, TextHitRegion};
    use acro_platform::{CursorStyle, PointerButton};
    use acro_scene::{OverlayRect, Scene};
    use acro_style::{
        StyleInteractionState, compute_styles, compute_styles_with_interaction_state,
    };
    use acro_text::{
        FontFaceId, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextRange,
        TextResourcesBuilder,
    };

    struct RelativeLetterSpacingMeasurer;

    impl TextMeasurer for RelativeLetterSpacingMeasurer {
        fn measure(&self, text: &str, font_size: f32) -> Size {
            Size::new(text.chars().count() as f32 * 10.0, font_size)
        }

        fn shape_styled(
            &self,
            text: &str,
            font_size: f32,
            _font_weight: u16,
            _italic: bool,
            direction: TextDirection,
        ) -> Option<Arc<ShapedText>> {
            let mut glyphs = Vec::with_capacity(text.chars().count());
            for (index, (start, character)) in text.char_indices().enumerate() {
                glyphs.push(ShapedGlyph {
                    glyph_id: u32::try_from(index).ok()?.saturating_add(1),
                    cluster: TextRange {
                        start: u32::try_from(start).ok()?,
                        len: u32::try_from(character.len_utf8()).ok()?,
                    },
                    x_advance: 10.0,
                    x_offset: 0.0,
                    y_offset: 0.0,
                });
            }
            let advance = glyphs.iter().map(|glyph| glyph.x_advance).sum();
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
                advance,
                line_height: font_size,
                ascent: font_size * 0.8,
                descent: font_size * 0.2,
                primary_ascent: font_size * 0.8,
                primary_descent: font_size * 0.2,
            }))
        }
    }

    use super::{
        AltSelectionPolicy, ContentViewport, ImageSelectionController, LinkInteractionController,
        PageZoomAnchorPolicy, PageZoomPolicy, SemanticRole, TextNavigationKey, TextPosition,
        TextSelection, TextSelectionController, build_selection_rects, copy_selected_text,
        hit_text_input_caret, hit_text_position, interaction_semantics,
        text_input_visual_vertical_target,
    };

    fn scene_with_links(links: &[(usize, &str, Rect)]) -> Scene {
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            link_hit_regions: links
                .iter()
                .map(|(node, target, rect)| LinkHitRegion {
                    target_node: NodeId::from_index(*node).unwrap(),
                    rect: *rect,
                    clip_rect: None,
                    target: Arc::from(*target),
                })
                .collect(),
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn text_display_list(nodes: &[(usize, &str, Rect, u32)]) -> acro_paint::DisplayList {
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
                selection_enabled: true,
            });
            if rect.size.width > 0.0 && rect.size.height > 0.0 {
                text_hit_regions.push(TextHitRegion {
                    node,
                    source,
                    range: TextRange {
                        start: 0,
                        len: u32::try_from(text.len()).unwrap(),
                    },
                    rendered_range: TextRange {
                        start: 0,
                        len: u32::try_from(text.len()).unwrap(),
                    },
                    shaped_text: None,
                    rect: *rect,
                    clip_rect: None,
                    clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Auto,
                    selection_enabled: true,
                    letter_spacing: 0.0,
                    trailing_spacing: 0.0,
                    collapsed_spacing: 0.0,
                    leading_collapsed_spacing: 0.0,
                    direction: TextDirection::RightToLeft,
                });
            }
        }
        acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions,
            copy_text_nodes,
            ..acro_paint::DisplayList::default()
        }
    }

    fn scene_with_text(nodes: &[(usize, &str, Rect, u32)]) -> Scene {
        let mut scene = Scene::default();
        scene.replace(&text_display_list(nodes));
        scene
    }

    fn scene_with_spaced_text(text: &str, width: f32, letter_spacing: f32) -> Scene {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push(text).unwrap();
        let node = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange {
                    start: 0,
                    len: text.len() as u32,
                },
                rendered_range: TextRange {
                    start: 0,
                    len: text.len() as u32,
                },
                shaped_text: None,
                rect: Rect::new(0.0, 0.0, width, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn scene_with_wrapped_text(text: &str, lines: &[(u32, u32, Rect)]) -> Scene {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push(text).unwrap();
        let node = NodeId::from_index(1).unwrap();
        let text_hit_regions = lines
            .iter()
            .map(|(start, len, rect)| TextHitRegion {
                node,
                source,
                range: TextRange {
                    start: *start,
                    len: *len,
                },
                rendered_range: TextRange {
                    start: *start,
                    len: *len,
                },
                shaped_text: None,
                rect: *rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions,
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn scene_with_input_hit(
        text: Option<&str>,
        text_width: f32,
        shaped: Option<ShapedText>,
    ) -> Scene {
        let mut resources = TextResourcesBuilder::default();
        let source = text.map(|text| resources.push(text).unwrap());
        let shaped_text = shaped.map(|shaped| resources.push_shaped(Arc::new(shaped)).unwrap());
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_input_hit_region: Some(TextInputHitFragment {
                node,
                rect,
                caret_rect: None,
                text_origin_x: 12.0,
                text_width,
                source,
                range: TextRange {
                    start: 0,
                    len: text.map_or(0, |text| u32::try_from(text.len()).unwrap()),
                },
                shaped_text,
                lines: None,
                first_visual_line_index: 0,
                visible_visual_line_start: 0,
                visible_line_count: 1,
                total_visual_line_count: 1,
            }),
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Auto,
            }],
            ..acro_paint::DisplayList::default()
        });
        scene
    }

    fn scene_with_multiline_input_hit() -> Scene {
        scene_with_multiline_input_hit_at(Rect::new(20.0, 20.0, 1.0, 10.0))
    }

    fn scene_with_multiline_input_hit_at(caret_rect: Rect) -> Scene {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("ab\ncd").unwrap();
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_input_hit_region: Some(TextInputHitFragment {
                node,
                rect,
                caret_rect: Some(caret_rect),
                text_origin_x: 12.0,
                text_width: 16.0,
                source: Some(source),
                range: TextRange { start: 0, len: 2 },
                shaped_text: None,
                lines: Some(
                    vec![
                        TextInputHitLine {
                            rect: Rect::new(10.0, 20.0, 40.0, 10.0),
                            text_origin_x: 12.0,
                            text_width: 16.0,
                            source: Some(source),
                            range: TextRange { start: 0, len: 2 },
                            shaped_text: None,
                        },
                        TextInputHitLine {
                            rect: Rect::new(10.0, 30.0, 40.0, 10.0),
                            text_origin_x: 12.0,
                            text_width: 16.0,
                            source: Some(source),
                            range: TextRange { start: 3, len: 2 },
                            shaped_text: None,
                        },
                    ]
                    .into(),
                ),
                first_visual_line_index: 0,
                visible_visual_line_start: 0,
                visible_line_count: 2,
                total_visual_line_count: 2,
            }),
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Auto,
            }],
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
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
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
                    clip_rect: None,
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
    fn scaled_content_viewport_maps_window_positions_to_css_coordinates() {
        let viewport = ContentViewport::new_with_page_scale(
            Rect::new(10.0, 20.0, 100.0, 80.0),
            Point::new(5.0, 7.0),
            2.0,
        );

        assert_eq!(
            viewport.page_position(Point::new(30.0, 40.0)),
            Some(Point::new(15.0, 17.0))
        );
        assert_eq!(
            viewport.viewport_position(Point::new(30.0, 40.0)),
            Some(Point::new(10.0, 10.0))
        );
        assert_eq!(viewport.page_position(Point::new(9.0, 40.0)), None);
        assert_eq!(
            ContentViewport::new_with_page_scale(
                Rect::new(0.0, 0.0, 10.0, 10.0),
                Point::default(),
                f32::NAN,
            )
            .page_position(Point::new(4.0, 6.0)),
            Some(Point::new(4.0, 6.0))
        );
    }

    #[test]
    fn page_zoom_policy_clamps_and_rejects_invalid_factors() {
        let policy = PageZoomPolicy::default();
        assert_eq!(policy.apply_factor(1.0, 1.1), Some(1.1));
        assert_eq!(policy.apply_factor(4.9, 2.0), Some(5.0));
        assert_eq!(policy.apply_factor(1.0, f32::NAN), None);
        assert_eq!(policy.apply_factor(1.0, 0.0), None);
        assert_eq!(policy.clamp(f32::INFINITY), 1.0);
        assert_eq!(
            PageZoomPolicy::new(0.1, 6.0, 1.1, PageZoomAnchorPolicy::InputPoint),
            None
        );
    }

    #[test]
    fn page_zoom_policy_applies_additive_deltas_at_any_current_scale() {
        let policy = PageZoomPolicy::default();
        assert_eq!(policy.apply_delta(1.0, 0.1), Some(1.1));
        assert_eq!(policy.apply_delta(2.0, 0.1), Some(2.1));
        assert_eq!(policy.apply_delta(4.9, 1.0), Some(5.0));
        assert_eq!(policy.apply_delta(0.6, -1.0), Some(policy.minimum));
        assert_eq!(policy.apply_delta(1.0, f32::NAN), None);
        assert_eq!(policy.apply_delta(5.0, 1.0), None);
    }

    #[test]
    fn page_zoom_preserves_the_document_point_under_the_anchor() {
        let next_scroll = PageZoomPolicy::scroll_for_anchor(40.0, 120.0, 1.0, 2.0);
        assert_eq!(next_scroll, 100.0);
        assert_eq!(next_scroll + 120.0 / 2.0, 40.0 + 120.0);
        assert_eq!(
            PageZoomPolicy::scroll_for_anchor(40.0, 120.0, f32::NAN, 2.0),
            40.0
        );
    }

    #[test]
    fn element_click_requires_a_primary_press_and_release_on_the_same_target() {
        let scene = scene_with_text(&[(1, "text", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let target = NodeId::from_index(1).unwrap();
        let position = Point::new(10.0, 5.0);
        let mut controller = ElementClickController::default();

        controller.pointer_down(&scene, PointerButton::Primary, position, Some(target));
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, position, Some(target)),
            Some(target)
        );

        controller.pointer_down(&scene, PointerButton::Primary, position, Some(target));
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, position, None),
            None
        );

        controller.pointer_down(&scene, PointerButton::Secondary, position, Some(target));
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Secondary, position, Some(target)),
            None
        );
    }

    #[test]
    fn element_click_cancels_drag_leave_focus_loss_and_invalid_scene_replacement() {
        let mut scene = scene_with_text(&[(1, "text", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let target = NodeId::from_index(1).unwrap();
        let start = Point::new(10.0, 5.0);
        let mut controller = ElementClickController::default();

        controller.pointer_down(&scene, PointerButton::Primary, start, Some(target));
        assert!(controller.pointer_moved(&scene, Point::new(15.0, 5.0)));
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, start, Some(target)),
            None
        );

        controller.pointer_down(&scene, PointerButton::Primary, start, Some(target));
        controller.pointer_left();
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, start, Some(target)),
            None
        );

        controller.pointer_down(&scene, PointerButton::Primary, start, Some(target));
        controller.set_active(false);
        controller.set_active(true);
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, start, Some(target)),
            None
        );

        controller.pointer_down(&scene, PointerButton::Primary, start, Some(target));
        let previous_generation = scene.generation();
        scene.replace(&text_display_list(&[(
            1,
            "text",
            Rect::new(0.0, 0.0, 40.0, 10.0),
            0,
        )]));
        assert_ne!(scene.generation(), previous_generation);
        controller.scene_changed(&scene);
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, start, Some(target)),
            None
        );
    }

    #[test]
    fn element_click_retags_only_a_hit_testable_target_across_interaction_restyle() {
        let mut scene = scene_with_text(&[(1, "text", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let target = NodeId::from_index(1).unwrap();
        let position = Point::new(10.0, 5.0);
        let mut controller = ElementClickController::default();

        controller.pointer_down(&scene, PointerButton::Primary, position, Some(target));
        scene.replace(&text_display_list(&[(
            1,
            "restyled",
            Rect::new(0.0, 0.0, 60.0, 10.0),
            0,
        )]));
        controller.scene_restyled_preserving_press(&scene, true);
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, position, Some(target)),
            Some(target)
        );

        controller.pointer_down(&scene, PointerButton::Primary, position, Some(target));
        scene.replace(&text_display_list(&[(
            2,
            "other",
            Rect::new(0.0, 0.0, 60.0, 10.0),
            0,
        )]));
        controller.scene_restyled_preserving_press(&scene, false);
        assert_eq!(
            controller.pointer_up(&scene, PointerButton::Primary, position, Some(target)),
            None
        );
    }

    #[test]
    fn element_keyboard_activation_uses_enter_down_and_space_release() {
        let scene = scene_with_text(&[(1, "button", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let target = NodeId::from_index(1).unwrap();
        let mut controller = ElementKeyboardController::default();

        assert!(controller.set_focused_target(&scene, Some(target)));
        assert_eq!(controller.activate_enter(&scene), Some(target));
        controller.space_key_down(&scene);
        assert_eq!(controller.space_pressed_target(), Some(target));
        assert_eq!(controller.space_key_up(&scene), Some(target));
        assert_eq!(controller.space_pressed_target(), None);
    }

    #[test]
    fn element_keyboard_focus_outline_uses_visible_clipped_box_geometry() {
        let target = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 30.0, 12.0);
        let clip = Rect::new(10.0, 20.0, 20.0, 12.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            hit_test_items: vec![HitTestItem::Box {
                node: target,
                rect,
                clip_rect: Some(acro_geometry::AxisClip::both(clip)),
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Default,
            }],
            ..acro_paint::DisplayList::default()
        });
        let mut controller = ElementKeyboardController::default();

        assert!(controller.set_focused_target(&scene, Some(target)));
        assert_eq!(
            controller.focused_target_outline(&scene),
            Some([
                Rect::new(10.0, 20.0, 20.0, 2.0),
                Rect::new(10.0, 30.0, 20.0, 2.0),
                Rect::new(10.0, 22.0, 2.0, 8.0),
                Rect::new(10.0, 20.0, 0.0, 0.0),
            ])
        );

        controller.set_active(false);
        assert_eq!(controller.focused_target_outline(&scene), None);
        controller.set_active(true);
        assert_eq!(controller.focused_target_outline(&scene), None);
        assert!(controller.set_focused_target(&scene, Some(target)));
        scene.replace(&acro_paint::DisplayList::default());
        assert_eq!(controller.focused_target_outline(&scene), None);
    }

    #[test]
    fn element_keyboard_space_cancels_when_focus_or_scene_becomes_invalid() {
        let mut scene = scene_with_text(&[(1, "button", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let target = NodeId::from_index(1).unwrap();
        let mut controller = ElementKeyboardController::default();

        controller.set_focused_target(&scene, Some(target));
        controller.space_key_down(&scene);
        controller.set_focused_target(&scene, None);
        assert_eq!(controller.space_pressed_target(), None);
        assert_eq!(controller.space_key_up(&scene), None);

        controller.set_focused_target(&scene, Some(target));
        controller.space_key_down(&scene);
        controller.scene_restyled_preserving_focus(&scene, true);
        assert_eq!(controller.space_key_up(&scene), Some(target));

        controller.space_key_down(&scene);
        controller.scene_restyled_preserving_focus(&scene, false);
        assert_eq!(controller.focused_target(), None);
        assert_eq!(controller.space_key_up(&scene), None);

        controller.set_focused_target(&scene, Some(target));
        controller.space_key_down(&scene);
        controller.set_active(false);
        controller.set_active(true);
        assert_eq!(controller.space_key_up(&scene), None);

        controller.set_focused_target(&scene, Some(target));
        controller.space_key_down(&scene);
        scene.replace(&text_display_list(&[(
            1,
            "button",
            Rect::new(0.0, 0.0, 40.0, 10.0),
            0,
        )]));
        controller.scene_changed(&scene);
        assert_eq!(controller.focused_target(), None);
        assert_eq!(controller.space_key_up(&scene), None);
    }

    #[test]
    fn element_keyboard_space_press_can_be_canceled_without_blurring() {
        let scene = scene_with_text(&[(1, "button", Rect::new(0.0, 0.0, 40.0, 10.0), 0)]);
        let target = NodeId::from_index(1).unwrap();
        let mut controller = ElementKeyboardController::default();

        controller.set_focused_target(&scene, Some(target));
        controller.space_key_down(&scene);
        controller.cancel_space_key_press();

        assert_eq!(controller.focused_target(), Some(target));
        assert_eq!(controller.space_pressed_target(), None);
        assert_eq!(controller.space_key_up(&scene), None);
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
    fn cursor_tracks_content_coordinates_scene_changes_and_pointer_leave() {
        let mut scene = scene_with_text(&[(0, "text", Rect::new(30.0, 40.0, 20.0, 10.0), 0)]);
        let viewport =
            ContentViewport::new(Rect::new(10.0, 5.0, 60.0, 40.0), Point::new(20.0, 30.0));
        let position = Point::new(20.0, 15.0);
        let mut controller = LinkInteractionController::default();

        controller.pointer_moved(&scene, viewport, position);
        assert_eq!(controller.cursor_style(), CursorStyle::Text);

        scene.replace(&acro_paint::DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: NodeId::from_index(1).unwrap(),
                rect: Rect::new(30.0, 40.0, 20.0, 10.0),
                clip_rect: None,
                target: Arc::from("/target"),
            }],
            ..acro_paint::DisplayList::default()
        });
        controller.refresh_hover(&scene, viewport);
        assert_eq!(controller.cursor_style(), CursorStyle::Link);
        assert_eq!(
            controller.hovered_link(),
            Some(NodeId::from_index(1).unwrap())
        );

        controller.pointer_left();
        assert_eq!(controller.cursor_style(), CursorStyle::Default);
        assert_eq!(controller.hovered_link(), None);
    }

    #[test]
    fn cursor_none_keeps_pointer_activation_and_resets_on_leave() {
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 10.0, 30.0, 16.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: node,
                rect,
                clip_rect: None,
                target: Arc::from("/target"),
            }],
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::None,
                pointer_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::default());
        let point = Point::new(20.0, 15.0);
        let mut controller = LinkInteractionController::default();

        controller.pointer_moved(&scene, viewport, point);
        assert_eq!(controller.cursor_style(), CursorStyle::None);
        controller.pointer_down(&scene, viewport, PointerButton::Primary, point);
        let activation = controller
            .pointer_up(&scene, viewport, PointerButton::Primary, point)
            .activated_link;
        assert_eq!(
            activation.map(|request| request.href),
            Some(Arc::from("/target"))
        );

        controller.pointer_left();
        assert_eq!(controller.cursor_style(), CursorStyle::Default);
    }

    #[test]
    fn predefined_cursors_survive_scene_hit_testing_and_controller_mapping() {
        let cursors = [
            (Cursor::Auto, CursorStyle::Text),
            (Cursor::Default, CursorStyle::Default),
            (Cursor::None, CursorStyle::None),
            (Cursor::ContextMenu, CursorStyle::ContextMenu),
            (Cursor::Help, CursorStyle::Help),
            (Cursor::Pointer, CursorStyle::Link),
            (Cursor::Progress, CursorStyle::Progress),
            (Cursor::Wait, CursorStyle::Wait),
            (Cursor::Cell, CursorStyle::Cell),
            (Cursor::Crosshair, CursorStyle::Crosshair),
            (Cursor::Text, CursorStyle::Text),
            (Cursor::VerticalText, CursorStyle::VerticalText),
            (Cursor::Alias, CursorStyle::Alias),
            (Cursor::Copy, CursorStyle::Copy),
            (Cursor::Move, CursorStyle::Move),
            (Cursor::NoDrop, CursorStyle::NoDrop),
            (Cursor::NotAllowed, CursorStyle::NotAllowed),
            (Cursor::Grab, CursorStyle::Grab),
            (Cursor::Grabbing, CursorStyle::Grabbing),
            (Cursor::EResize, CursorStyle::EResize),
            (Cursor::NResize, CursorStyle::NResize),
            (Cursor::NeResize, CursorStyle::NeResize),
            (Cursor::NwResize, CursorStyle::NwResize),
            (Cursor::SResize, CursorStyle::SResize),
            (Cursor::SeResize, CursorStyle::SeResize),
            (Cursor::SwResize, CursorStyle::SwResize),
            (Cursor::WResize, CursorStyle::WResize),
            (Cursor::EwResize, CursorStyle::EwResize),
            (Cursor::NsResize, CursorStyle::NsResize),
            (Cursor::NeswResize, CursorStyle::NeswResize),
            (Cursor::NwseResize, CursorStyle::NwseResize),
            (Cursor::ColResize, CursorStyle::ColResize),
            (Cursor::RowResize, CursorStyle::RowResize),
            (Cursor::AllScroll, CursorStyle::AllScroll),
            (Cursor::ZoomIn, CursorStyle::ZoomIn),
            (Cursor::ZoomOut, CursorStyle::ZoomOut),
        ];
        let nodes = cursors
            .iter()
            .enumerate()
            .map(|(index, _)| {
                (
                    index + 1,
                    "x",
                    Rect::new(index as f32 * 12.0, 0.0, 10.0, 10.0),
                    0,
                )
            })
            .collect::<Vec<_>>();
        let mut display_list = text_display_list(&nodes);
        for (region, (cursor, _)) in display_list.text_hit_regions.iter_mut().zip(cursors) {
            region.cursor = cursor;
        }
        display_list.hit_test_items = (0..cursors.len())
            .map(|region_index| HitTestItem::Text {
                region_index,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&display_list);
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 500.0, 20.0), Point::default());
        let mut controller = LinkInteractionController::default();

        for (index, (_, expected_style)) in cursors.into_iter().enumerate() {
            controller.pointer_moved(&scene, viewport, Point::new(index as f32 * 12.0 + 1.0, 1.0));
            assert_eq!(controller.cursor_style(), expected_style, "cursor {index}");
        }
    }

    #[test]
    fn semantic_snapshot_exposes_fragment_roles_labels_focus_and_selection() {
        let text_node = NodeId::from_index(1).unwrap();
        let link_node = NodeId::from_index(2).unwrap();
        let image_node = NodeId::from_index(3).unwrap();
        let text_rect = Rect::new(0.0, 0.0, 50.0, 10.0);
        let image_rect = Rect::new(60.0, 20.0, 20.0, 20.0);
        let mut resources = TextResourcesBuilder::default();
        let text_source = resources.push("hello").unwrap();
        let image_alt = resources.push("diagram").unwrap();
        let mut scene = Scene::default();
        let display_list = acro_paint::DisplayList {
            text_sources: resources.finish(),
            link_hit_regions: vec![
                LinkHitRegion {
                    target_node: link_node,
                    rect: text_rect,
                    clip_rect: None,
                    target: Arc::from("/text"),
                },
                LinkHitRegion {
                    target_node: link_node,
                    rect: image_rect,
                    clip_rect: None,
                    target: Arc::from("/image"),
                },
            ],
            text_hit_regions: vec![TextHitRegion {
                node: text_node,
                source: text_source,
                range: TextRange { start: 0, len: 5 },
                rendered_range: TextRange { start: 0, len: 5 },
                shaped_text: None,
                rect: text_rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            image_hit_regions: vec![ImageHitRegion {
                node: image_node,
                resource: None,
                alt_text: Some(image_alt),
                rect: image_rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
            }],
            hit_test_items: vec![
                HitTestItem::Text {
                    region_index: 0,
                    link_region_index: Some(0),
                    clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Image {
                    region_index: 0,
                    link_region_index: Some(1),
                    clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
            ],
            copy_text_nodes: vec![CopyTextNode {
                node: text_node,
                source: text_source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        };
        scene.replace(&display_list);
        let viewport = viewport();
        let mut links = LinkInteractionController::default();
        let mut text = TextSelectionController::default();
        let mut images = ImageSelectionController::default();

        assert!(links.focus_next_link(&scene, false));
        text.pointer_down(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        text.pointer_moved(&scene, viewport, Point::new(49.0, 5.0));
        text.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(49.0, 5.0),
            false,
        );
        images.pointer_down(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(65.0, 25.0),
        );
        images.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(65.0, 25.0),
            false,
        );

        let semantics = interaction_semantics(&scene, &links, &text, &images);
        assert_eq!(semantics.scene_generation(), scene.generation());
        assert_eq!(semantics.items().len(), 2);
        assert_eq!(
            semantics.items()[0],
            super::SemanticItem {
                node: text_node,
                role: SemanticRole::Text,
                label: Some("hello"),
                link_node: Some(link_node),
                focused: true,
                selected: true,
            }
        );
        assert_eq!(
            semantics.items()[1],
            super::SemanticItem {
                node: image_node,
                role: SemanticRole::Image,
                label: Some("diagram"),
                link_node: Some(link_node),
                focused: true,
                selected: true,
            }
        );

        // A new page can recycle compact node IDs. Snapshot queries must not
        // expose previous-page focus or text selection before controllers sync.
        scene.replace(&display_list);
        let stale = interaction_semantics(&scene, &links, &text, &images);
        assert_eq!(stale.scene_generation(), scene.generation());
        assert_eq!(stale.items().len(), 2);
        assert!(
            stale
                .items()
                .iter()
                .all(|item| !item.focused && !item.selected)
        );
    }

    #[test]
    fn text_selection_overlay_and_caret_respect_overflow_clip() {
        let mut display = text_display_list(&[(0, "abcdefgh", Rect::new(0.0, 0.0, 80.0, 10.0), 0)]);
        let visible_clip = Rect::new(20.0, 0.0, 30.0, 10.0);
        display.text_hit_regions[0].clip_rect = Some(acro_geometry::AxisClip::both(visible_clip));
        display.text_hit_regions[0].clip_context_id = 7;
        let mut scene = Scene::default();
        scene.replace(&display);
        let text_node = scene.copy_text_nodes()[0];
        let range = TextSelection {
            anchor: TextPosition {
                node: text_node.node,
                source: text_node.source,
                offset: 0,
                scene_generation: scene.generation(),
            },
            focus: TextPosition {
                node: text_node.node,
                source: text_node.source,
                offset: 8,
                scene_generation: scene.generation(),
            },
        };
        let mut rects = Vec::new();
        let mut clip_context_ids = Vec::new();
        build_selection_rects(&scene, range, None, &mut rects, &mut clip_context_ids);

        assert_eq!(rects, [visible_clip]);
        assert_eq!(clip_context_ids, [7]);

        let mut controller = TextSelectionController::default();
        controller.replace_selection(&scene, Some(range));
        assert_eq!(
            controller.selection_overlays().collect::<Vec<_>>(),
            [OverlayRect {
                rect: visible_clip,
                clip_context_id: 7,
                viewport_fixed: false,
            }]
        );

        let hidden_caret = TextSelection {
            anchor: range.anchor,
            focus: range.anchor,
        };
        rects.clear();
        clip_context_ids.clear();
        build_selection_rects(
            &scene,
            hidden_caret,
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert!(rects.is_empty());
        assert!(clip_context_ids.is_empty());
    }

    #[test]
    fn fixed_text_hit_and_caret_ignore_document_scroll() {
        let mut display =
            text_display_list(&[(0, "fixed text", Rect::new(0.0, 0.0, 80.0, 10.0), 0)]);
        display
            .commands
            .push(acro_paint::DisplayCommand::BeginViewportFixed);
        display.viewport_fixed_hit_test_start = Some(0);
        display.viewport_fixed_text_region_start = Some(0);
        display.hit_test_items = vec![HitTestItem::Text {
            region_index: 0,
            link_region_index: None,
            clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
            pointer_enabled: true,
        }];
        let mut scene = Scene::default();
        scene.replace(&display);
        let viewport =
            ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::new(120.0, 120.0));
        let position = Point::new(1.0, 5.0);

        assert!(hit_text_position(&scene, viewport, position).is_some());
        let mut controller = TextSelectionController::default();
        controller.pointer_down(&scene, viewport, PointerButton::Primary, position, false);
        controller.pointer_up(&scene, viewport, PointerButton::Primary, position, false);
        let overlays = controller.selection_overlays().collect::<Vec<_>>();
        assert_eq!(overlays.len(), 1);
        assert!(overlays[0].viewport_fixed);
        assert_eq!(overlays[0].rect.origin.x, 0.0);
        assert_eq!(overlays[0].rect.origin.y, 0.0);

        controller.pointer_down(&scene, viewport, PointerButton::Primary, position, false);
        controller.pointer_moved(&scene, viewport, Point::new(41.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(41.0, 5.0),
            false,
        );

        assert_eq!(controller.copy_selection(&scene).as_deref(), Some("fixed"));
        let overlays = controller.selection_overlays().collect::<Vec<_>>();
        assert_eq!(overlays.len(), 1);
        assert!(overlays[0].viewport_fixed);
        assert_eq!(overlays[0].rect.origin.x, 0.0);
        assert_eq!(overlays[0].rect.origin.y, 0.0);
        assert!(overlays[0].rect.size.width > 0.0);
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
    fn fixed_link_activation_uses_viewport_coordinates_when_page_is_scrolled() {
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(20.0, 20.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            commands: vec![acro_paint::DisplayCommand::BeginViewportFixed],
            viewport_fixed_hit_test_start: Some(0),
            link_hit_regions: vec![LinkHitRegion {
                target_node: node,
                rect,
                clip_rect: None,
                target: Arc::from("/fixed-link"),
            }],
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                border_radii: [Default::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Pointer,
                pointer_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let viewport =
            ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::new(0.0, 200.0));
        let position = Point::new(25.0, 25.0);
        let mut controller = LinkInteractionController::default();

        controller.pointer_down(&scene, viewport, PointerButton::Primary, position);
        assert_eq!(
            controller
                .pointer_up(&scene, viewport, PointerButton::Primary, position)
                .activated_link
                .unwrap()
                .href
                .as_ref(),
            "/fixed-link"
        );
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
                clip_rect: None,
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
    fn link_focus_clears_at_each_end_and_next_tab_starts_at_the_opposite_end() {
        let first = NodeId::from_index(1).unwrap();
        let last = NodeId::from_index(3).unwrap();
        let scene = scene_with_links(&[
            (3, "/last", Rect::new(30.0, 10.0, 20.0, 10.0)),
            (1, "/first", Rect::new(10.0, 10.0, 20.0, 10.0)),
        ]);
        let mut controller = LinkInteractionController::default();

        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(controller.focused_link(), Some(first));
        assert!(controller.focus_next_link(&scene, true));
        assert_eq!(controller.focused_link(), None);
        assert!(controller.focus_next_link(&scene, true));
        assert_eq!(controller.focused_link(), Some(last));
        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(controller.focused_link(), None);
        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(controller.focused_link(), Some(first));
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
    fn fallback_letter_spacing_aligns_pointer_caret_and_selection_geometry() {
        let scene = scene_with_spaced_text("AB", 20.0, 4.0);
        let node = scene.text_hit_regions()[0].node;
        let source = scene.text_hit_regions()[0].source;
        let position = |offset| TextPosition {
            node,
            source,
            offset,
            scene_generation: scene.generation(),
        };

        assert_eq!(
            hit_text_position(&scene, viewport(), Point::new(10.0, 5.0))
                .unwrap()
                .offset,
            1
        );

        let mut rects = Vec::new();
        let mut clip_context_ids = Vec::new();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(0),
                focus: position(1),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects, [Rect::new(0.0, 0.0, 12.0, 10.0)]);
        assert_eq!(clip_context_ids, [acro_paint::NO_CLIP_CONTEXT_ID]);

        rects.clear();
        clip_context_ids.clear();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(1),
                focus: position(2),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects, [Rect::new(12.0, 0.0, 8.0, 10.0)]);

        rects.clear();
        clip_context_ids.clear();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(1),
                focus: position(1),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects[0].origin.x, 12.0);
        assert_eq!(rects[0].size.width, 1.0);

        let formatted = scene_with_spaced_text("A\u{200b}B", 20.0, 4.0);
        assert_eq!(
            hit_text_position(&formatted, viewport(), Point::new(10.0, 5.0))
                .unwrap()
                .offset,
            1
        );
        assert_eq!(
            hit_text_position(&formatted, viewport(), Point::new(18.0, 5.0))
                .unwrap()
                .offset,
            5
        );
    }

    #[test]
    fn trailing_inline_spacing_keeps_pointer_and_selection_geometry_aligned() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("A").unwrap();
        let shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 1 },
                    glyphs: vec![ShapedGlyph {
                        glyph_id: 1,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 10.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    }],
                }],
                advance: 10.0,
                line_height: 10.0,
                ascent: 8.0,
                descent: 2.0,
                primary_ascent: 8.0,
                primary_descent: 2.0,
            }))
            .unwrap();
        let node = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 1 },
                rendered_range: TextRange { start: 0, len: 1 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 12.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 2.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let position = |offset| TextPosition {
            node,
            source,
            offset,
            scene_generation: scene.generation(),
        };

        assert_eq!(
            hit_text_position(&scene, viewport(), Point::new(11.0, 5.0))
                .unwrap()
                .offset,
            1
        );
        let mut rects = Vec::new();
        let mut clip_context_ids = Vec::new();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(0),
                focus: position(1),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects, [Rect::new(0.0, 0.0, 12.0, 10.0)]);
    }

    #[test]
    fn shaped_letter_spacing_aligns_pointer_caret_and_selection_geometry() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("AB").unwrap();
        let mut shaped = ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange { start: 0, len: 2 },
                glyphs: vec![
                    ShapedGlyph {
                        glyph_id: 1,
                        cluster: TextRange { start: 0, len: 1 },
                        x_advance: 12.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 2,
                        cluster: TextRange { start: 1, len: 1 },
                        x_advance: 8.0,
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
        };
        assert!(acro_text::apply_shaped_letter_spacing(
            &mut shaped,
            "AB",
            4.0
        ));
        assert_eq!(shaped.runs[0].glyphs[0].x_advance, 16.0);
        assert_eq!(shaped.advance, 24.0);
        let shaped = resources.push_shaped(Arc::new(shaped)).unwrap();
        let node = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 2 },
                rendered_range: TextRange { start: 0, len: 2 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 24.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let position = |offset| TextPosition {
            node,
            source,
            offset,
            scene_generation: scene.generation(),
        };

        assert_eq!(
            hit_text_position(&scene, viewport(), Point::new(14.0, 5.0))
                .unwrap()
                .offset,
            1
        );

        let mut rects = Vec::new();
        let mut clip_context_ids = Vec::new();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(0),
                focus: position(1),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects, [Rect::new(0.0, 0.0, 16.0, 10.0)]);

        rects.clear();
        clip_context_ids.clear();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(1),
                focus: position(2),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects, [Rect::new(16.0, 0.0, 8.0, 10.0)]);

        rects.clear();
        clip_context_ids.clear();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position(1),
                focus: position(1),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(rects[0].origin.x, 16.0);
    }

    #[test]
    fn shaped_justification_spacing_aligns_pointer_and_selection_geometry() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("AB").unwrap();
        let shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 2 },
                    glyphs: vec![
                        ShapedGlyph {
                            glyph_id: 1,
                            cluster: TextRange { start: 0, len: 1 },
                            x_advance: 12.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 2,
                            cluster: TextRange { start: 1, len: 1 },
                            x_advance: 8.0,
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
        let node = NodeId::from_index(1).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 2 },
                rendered_range: TextRange { start: 0, len: 2 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 24.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 4.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let position = |offset| TextPosition {
            node,
            source,
            offset,
            scene_generation: scene.generation(),
        };

        assert_eq!(
            hit_text_position(&scene, viewport(), Point::new(18.0, 5.0))
                .unwrap()
                .offset,
            1
        );

        let mut rects = Vec::new();
        let mut clip_context_ids = Vec::new();
        for (start, end, expected) in [
            (0, 1, Rect::new(0.0, 0.0, 12.0, 10.0)),
            (1, 2, Rect::new(16.0, 0.0, 8.0, 10.0)),
        ] {
            rects.clear();
            clip_context_ids.clear();
            build_selection_rects(
                &scene,
                TextSelection {
                    anchor: position(start),
                    focus: position(end),
                },
                None,
                &mut rects,
                &mut clip_context_ids,
            );
            assert_eq!(rects, [expected]);
        }
    }

    #[test]
    fn font_relative_letter_spacing_preserves_shaped_caret_and_selection_geometry() {
        let document = acro_html::parse(
            "<html style='font-size:20px'><body><span style='font-size:12px;letter-spacing:calc(.5em + .25rem)'>AB</span></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let layout = layout_document(
            &document,
            &styles,
            Size::new(100.0, 100.0),
            &RelativeLetterSpacingMeasurer,
        )
        .unwrap();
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
        assert_eq!(fragment.rect.size.width, 31.0);

        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        let region = scene
            .text_hit_regions()
            .iter()
            .find(|region| region.node == fragment.node)
            .unwrap();
        assert!(region.shaped_text.is_some());
        let pointer = Point::new(
            region.rect.origin.x + 24.0,
            region.rect.origin.y + region.rect.size.height * 0.5,
        );
        let position = hit_text_position(&scene, viewport(), pointer).unwrap();
        assert_eq!(position.offset, 1);

        let position_for = |offset| TextPosition {
            node: region.node,
            source: region.source,
            offset,
            scene_generation: scene.generation(),
        };
        let mut rects = Vec::new();
        let mut clip_context_ids = Vec::new();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position_for(0),
                focus: position_for(1),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(
            rects,
            [Rect::new(
                region.rect.origin.x,
                region.rect.origin.y,
                21.0,
                region.rect.size.height,
            )]
        );

        rects.clear();
        clip_context_ids.clear();
        build_selection_rects(
            &scene,
            TextSelection {
                anchor: position_for(1),
                focus: position_for(2),
            },
            None,
            &mut rects,
            &mut clip_context_ids,
        );
        assert_eq!(
            rects,
            [Rect::new(
                region.rect.origin.x + 21.0,
                region.rect.origin.y,
                10.0,
                region.rect.size.height,
            )]
        );
    }

    #[test]
    fn text_input_pointer_hits_choose_nearest_shaped_cluster_boundary() {
        let shaped = ShapedText {
            runs: vec![ShapedRun {
                font_face: FontFaceId::new(1).unwrap(),
                direction: TextDirection::LeftToRight,
                source_range: TextRange { start: 0, len: 3 },
                glyphs: vec![
                    ShapedGlyph {
                        glyph_id: 1,
                        cluster: TextRange { start: 0, len: 2 },
                        x_advance: 10.0,
                        x_offset: 0.0,
                        y_offset: 0.0,
                    },
                    ShapedGlyph {
                        glyph_id: 2,
                        cluster: TextRange { start: 2, len: 1 },
                        x_advance: 10.0,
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
        };
        let scene = scene_with_input_hit(Some("fix"), 20.0, Some(shaped));
        let node = NodeId::from_index(1).unwrap();
        let viewport =
            ContentViewport::new(Rect::new(100.0, 200.0, 100.0, 50.0), Point::new(5.0, 7.0));

        assert_eq!(
            hit_text_input_caret(&scene, viewport, Point::new(115.0, 218.0)),
            Some((node, 2)),
            "a pointer inside the fi ligature resolves to its nearest shaped cluster stop"
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport, Point::new(130.0, 218.0)),
            Some((node, 3)),
            "the shaped suffix remains reachable after the ligature"
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport, Point::new(99.0, 218.0)),
            None,
            "positions outside the content viewport are rejected"
        );
    }

    #[test]
    fn text_input_pointer_fallback_and_empty_value_keep_grapheme_offsets() {
        let node = NodeId::from_index(1).unwrap();
        let viewport = viewport();
        let scene = scene_with_input_hit(Some("e\u{301}x"), 20.0, None);
        assert_eq!(
            hit_text_input_caret(&scene, viewport, Point::new(20.0, 25.0)),
            Some((node, 3))
        );

        let empty = scene_with_input_hit(None, 0.0, None);
        assert_eq!(
            hit_text_input_caret(&empty, viewport, Point::new(20.0, 25.0)),
            Some((node, 0))
        );
    }

    #[test]
    fn transformed_textarea_placeholder_pointer_maps_to_empty_value_offset() {
        let document = acro_html::parse(
            "<textarea id='field' rows='3' cols='8' placeholder='first line\nsecond line' style='text-transform:full-width'>",
        )
        .unwrap();
        let field = document
            .node_ids()
            .find(|&node| document.textarea_value_cow(node).is_some())
            .expect("textarea exists");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(field),
                ..StyleInteractionState::default()
            },
        );
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 120.0),
            &RelativeLetterSpacingMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        let hit = scene
            .text_input_hit_fragment()
            .expect("focused textarea has an input hit region");
        assert_eq!(hit.source, None);
        assert_eq!(hit.range.len, 0);
        assert!(hit.lines.is_none());

        let pointer = Point::new(
            hit.rect.origin.x + hit.rect.size.width * 0.5,
            hit.rect.origin.y + hit.rect.size.height * 0.5,
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport(), pointer),
            Some((field, 0))
        );
        assert_eq!(document.textarea_value_cow(field).as_deref(), Some(""));
    }

    #[test]
    fn transformed_text_input_pointer_maps_expansion_to_source_boundary() {
        let document =
            acro_html::parse("<input id='field' value='ßx' style='text-transform:uppercase'>")
                .unwrap();
        let field = document
            .node_ids()
            .find(|&node| document.text_input_value_cow(node).is_some())
            .expect("text input exists");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(field),
                ..StyleInteractionState::default()
            },
        );
        let layout = layout_document(
            &document,
            &styles,
            Size::new(200.0, 100.0),
            &RelativeLetterSpacingMeasurer,
        )
        .unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::build_display_list(&layout));
        let hit = scene
            .text_input_hit_fragment()
            .expect("focused input has a caret hit region");
        let fragment = layout
            .text
            .iter()
            .find(|fragment| fragment.node == field)
            .unwrap();
        assert_eq!(layout.text_sources.source(fragment.source), Some("ßx"));
        assert_eq!(
            layout.text_sources.rendered_source(fragment.source),
            Some("SSX")
        );

        let pointer = Point::new(
            hit.text_origin_x + 20.0,
            hit.rect.origin.y + hit.rect.size.height * 0.5,
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport(), pointer),
            Some((field, 2)),
            "the boundary after an uppercase expansion maps to the source grapheme end"
        );
    }

    #[test]
    fn transformed_text_input_fallback_pointer_maps_contraction_to_source_boundary() {
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources
            .push_full_size_kana_shared(Arc::from("𛄲x"))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("こx"));
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_input_hit_region: Some(TextInputHitFragment {
                node,
                rect,
                caret_rect: None,
                text_origin_x: 12.0,
                text_width: 20.0,
                source: Some(source),
                range: TextRange { start: 0, len: 4 },
                shaped_text: None,
                lines: None,
                first_visual_line_index: 0,
                visible_visual_line_start: 0,
                visible_line_count: 1,
                total_visual_line_count: 1,
            }),
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Auto,
            }],
            ..acro_paint::DisplayList::default()
        });

        assert_eq!(
            hit_text_input_caret(&scene, viewport(), Point::new(22.0, 30.0)),
            Some((node, 4)),
            "the fallback cell after the kana contraction maps to its source byte boundary"
        );
    }

    #[test]
    fn textarea_pointer_hits_use_the_nearest_visual_row() {
        let scene = scene_with_multiline_input_hit();
        let node = NodeId::from_index(1).unwrap();

        assert_eq!(
            hit_text_input_caret(&scene, viewport(), Point::new(31.0, 25.0)),
            Some((node, 2)),
            "a click in the first row resolves against its hard-line range"
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport(), Point::new(31.0, 35.0)),
            Some((node, 5)),
            "a click in the second row resolves after the newline"
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport(), Point::new(31.0, 30.0)),
            Some((node, 5)),
            "a pointer exactly at a row boundary chooses the following row"
        );
    }

    #[test]
    fn textarea_vertical_targets_follow_visual_rows_and_keep_preferred_x() {
        let scene = scene_with_multiline_input_hit();
        let node = NodeId::from_index(1).unwrap();

        assert_eq!(
            text_input_visual_vertical_target(&scene, node, 1, TextNavigationKey::ArrowDown, None,),
            Some((4, 20.0, 0)),
        );
        assert_eq!(
            text_input_visual_vertical_target(
                &scene_with_multiline_input_hit_at(Rect::new(20.0, 30.0, 1.0, 10.0)),
                node,
                4,
                TextNavigationKey::ArrowUp,
                Some(32.0),
            ),
            Some((2, 32.0, 0)),
        );
        assert_eq!(
            text_input_visual_vertical_target(&scene, node, 1, TextNavigationKey::ArrowUp, None,),
            None,
            "movement beyond the bounded visual rows requests the caller's fallback",
        );
    }

    #[test]
    fn transformed_textarea_pointer_and_vertical_targets_map_to_source_offsets() {
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources.push_full_width_shared(Arc::from("a\nb")).unwrap();
        assert_eq!(rendered.as_deref(), Some("ａ\nｂ"));
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let lines = [
            TextInputHitLine {
                rect: Rect::new(10.0, 20.0, 10.0, 10.0),
                text_origin_x: 12.0,
                text_width: 10.0,
                source: Some(source),
                range: TextRange { start: 0, len: 3 },
                shaped_text: None,
            },
            TextInputHitLine {
                rect: Rect::new(10.0, 30.0, 10.0, 10.0),
                text_origin_x: 12.0,
                text_width: 10.0,
                source: Some(source),
                range: TextRange { start: 4, len: 3 },
                shaped_text: None,
            },
        ];
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_input_hit_region: Some(TextInputHitFragment {
                node,
                rect,
                caret_rect: Some(Rect::new(20.0, 20.0, 1.0, 10.0)),
                text_origin_x: 12.0,
                text_width: 10.0,
                source: Some(source),
                range: TextRange { start: 0, len: 3 },
                shaped_text: None,
                lines: Some(lines.into()),
                first_visual_line_index: 0,
                visible_visual_line_start: 0,
                visible_line_count: 2,
                total_visual_line_count: 2,
            }),
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Auto,
            }],
            ..acro_paint::DisplayList::default()
        });

        assert_eq!(
            super::hit_text_input_caret(&scene, viewport(), Point::new(20.0, 35.0)),
            Some((node, 3))
        );
        assert_eq!(
            super::text_input_visual_vertical_target(
                &scene,
                node,
                1,
                TextNavigationKey::ArrowDown,
                None,
            ),
            Some((3, 20.0, 0))
        );
    }

    #[test]
    fn textarea_visual_navigation_scrolls_by_one_row_and_pointer_ignores_overscan() {
        let mut resources = TextResourcesBuilder::default();
        let source = resources.push("0\n1\n2\n3\n4\n5").unwrap();
        let node = NodeId::from_index(1).unwrap();
        let rect = Rect::new(10.0, 20.0, 40.0, 20.0);
        let lines = [(4, 10.0), (6, 20.0), (8, 30.0), (10, 40.0)]
            .into_iter()
            .map(|(start, y)| TextInputHitLine {
                rect: Rect::new(10.0, y, 40.0, 10.0),
                text_origin_x: 12.0,
                text_width: 8.0,
                source: Some(source),
                range: TextRange { start, len: 1 },
                shaped_text: None,
            })
            .collect::<Vec<_>>();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_input_hit_region: Some(TextInputHitFragment {
                node,
                rect,
                caret_rect: Some(Rect::new(12.0, 30.0, 1.0, 10.0)),
                text_origin_x: 12.0,
                text_width: 8.0,
                source: Some(source),
                range: TextRange { start: 8, len: 1 },
                shaped_text: None,
                lines: Some(lines.into()),
                first_visual_line_index: 2,
                visible_visual_line_start: 3,
                visible_line_count: 2,
                total_visual_line_count: 6,
            }),
            hit_test_items: vec![HitTestItem::Box {
                node,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
                border_radii: [acro_geometry::CornerRadius::default(); 4],
                border_radius_corners: CornerMask::ALL,
                cursor: Cursor::Auto,
            }],
            ..acro_paint::DisplayList::default()
        });

        assert_eq!(
            text_input_visual_vertical_target(&scene, node, 8, TextNavigationKey::ArrowDown, None,),
            Some((10, 12.0, 4))
        );
        assert_eq!(
            text_input_visual_vertical_target(&scene, node, 6, TextNavigationKey::ArrowUp, None,),
            Some((4, 12.0, 2))
        );
        assert_eq!(
            hit_text_input_caret(&scene, viewport(), Point::new(12.0, 21.0)),
            Some((node, 6)),
            "pointer mapping uses visible rows and ignores the row above the clip"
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
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 2,
                            cluster: TextRange { start: 2, len: 2 },
                            x_advance: 10.0,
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
                rendered_range: TextRange { start: 0, len: 4 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node: NodeId::from_index(0).unwrap(),
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 2,
                            cluster: TextRange { start: 2, len: 2 },
                            x_advance: 20.0,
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
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 4,
                            cluster: TextRange { start: 1, len: 1 },
                            x_advance: 10.0,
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
                    rendered_range: TextRange { start: 5, len: 2 },
                    shaped_text: Some(ltr_shaped),
                    rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                    clip_rect: None,
                    clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Auto,
                    selection_enabled: true,
                    letter_spacing: 0.0,
                    trailing_spacing: 0.0,
                    collapsed_spacing: 0.0,
                    leading_collapsed_spacing: 0.0,
                    direction: acro_text::TextDirection::LeftToRight,
                },
                TextHitRegion {
                    node,
                    source,
                    range: TextRange { start: 0, len: 4 },
                    rendered_range: TextRange { start: 0, len: 4 },
                    shaped_text: Some(rtl_shaped),
                    rect: Rect::new(20.0, 0.0, 40.0, 10.0),
                    clip_rect: None,
                    clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                    cursor: Cursor::Auto,
                    selection_enabled: true,
                    letter_spacing: 0.0,
                    trailing_spacing: 0.0,
                    collapsed_spacing: 0.0,
                    leading_collapsed_spacing: 0.0,
                    direction: acro_text::TextDirection::LeftToRight,
                },
            ],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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
                rendered_range: TextRange { start: 0, len: 2 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node: NodeId::from_index(0).unwrap(),
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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

        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
        assert_eq!(controller.focused_position().unwrap().offset, 2);
        assert!(!controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
    }

    #[test]
    fn shaped_uppercase_grapheme_boundary_changes_keep_selection_atomic() {
        let original: Arc<str> = Arc::from("α\u{0345}");
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources
            .push_uppercase_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("ΑΙ"));
        let shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 4 },
                    glyphs: vec![
                        ShapedGlyph {
                            glyph_id: 3,
                            cluster: TextRange { start: 0, len: 2 },
                            x_advance: 10.0,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        },
                        ShapedGlyph {
                            glyph_id: 4,
                            cluster: TextRange { start: 2, len: 2 },
                            x_advance: 10.0,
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
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 4 },
                rendered_range: TextRange { start: 0, len: 4 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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
        assert_eq!(offsets, [0, 4]);

        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        controller.pointer_moved(&scene, viewport(), Point::new(19.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(19.0, 5.0),
            false,
        );
        assert_eq!(controller.selection().unwrap().anchor.offset, 0);
        assert_eq!(controller.selection().unwrap().focus.offset, 4);
        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("α\u{0345}")
        );
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(0.0, 0.0, 20.0, 10.0)]
        );
    }

    #[test]
    fn shaped_unicode_full_width_mapping_keeps_grapheme_carets_and_copy_in_source() {
        let original: Arc<str> = Arc::from("ｶﾞ");
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("カ\u{3099}"));
        let shaped = resources
            .push_shaped(Arc::new(ShapedText {
                runs: vec![ShapedRun {
                    font_face: FontFaceId::new(1).unwrap(),
                    direction: TextDirection::LeftToRight,
                    source_range: TextRange { start: 0, len: 6 },
                    glyphs: vec![ShapedGlyph {
                        glyph_id: 3,
                        cluster: TextRange { start: 0, len: 6 },
                        x_advance: 20.0,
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
        let node = NodeId::from_index(0).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 6 },
                rendered_range: TextRange { start: 0, len: 6 },
                shaped_text: Some(shaped),
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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
        assert_eq!(offsets, [0, 6]);
        let mut selection = TextSelectionController::default();
        selection.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        selection.pointer_moved(&scene, viewport(), Point::new(19.0, 5.0));
        selection.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(19.0, 5.0),
            false,
        );
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("ｶﾞ"));
        assert_eq!(
            selection.selection_rects(),
            &[Rect::new(0.0, 0.0, 20.0, 10.0)]
        );
    }

    #[test]
    fn fallback_uppercase_grapheme_boundary_changes_keep_selection_atomic() {
        let original: Arc<str> = Arc::from("α\u{0345}");
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources
            .push_uppercase_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("ΑΙ"));
        let node = NodeId::from_index(0).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 4 },
                rendered_range: TextRange { start: 0, len: 4 },
                shaped_text: None,
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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
        assert_eq!(offsets, [0, 4]);

        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        controller.pointer_moved(&scene, viewport(), Point::new(19.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(19.0, 5.0),
            false,
        );
        assert_eq!(controller.selection().unwrap().anchor.offset, 0);
        assert_eq!(controller.selection().unwrap().focus.offset, 4);
        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("α\u{0345}")
        );
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(0.0, 0.0, 20.0, 10.0)]
        );
    }

    #[test]
    fn fallback_unicode_full_width_mapping_keeps_caret_and_copy_in_source_bytes() {
        let original: Arc<str> = Arc::from("¢");
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources
            .push_full_width_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("￠"));
        let node = NodeId::from_index(0).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 2 },
                rendered_range: TextRange { start: 0, len: 3 },
                shaped_text: None,
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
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
        let mut selection = TextSelectionController::default();
        selection.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        selection.pointer_moved(&scene, viewport(), Point::new(19.0, 5.0));
        selection.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(19.0, 5.0),
            false,
        );
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("¢"));
        assert_eq!(
            selection.selection_rects(),
            &[Rect::new(0.0, 0.0, 20.0, 10.0)]
        );
    }

    #[test]
    fn fallback_preserved_full_width_space_keeps_caret_and_copy_in_source_bytes() {
        let original: Arc<str> = Arc::from("A B");
        let mut resources = TextResourcesBuilder::default();
        let (source, rendered) = resources
            .push_full_width_preserved_spaces_shared(Arc::clone(&original))
            .unwrap();
        assert_eq!(rendered.as_deref(), Some("Ａ\u{3000}Ｂ"));
        let node = NodeId::from_index(0).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: resources.finish(),
            text_hit_regions: vec![TextHitRegion {
                node,
                source,
                range: TextRange { start: 0, len: 3 },
                rendered_range: TextRange { start: 0, len: 9 },
                shaped_text: None,
                rect: Rect::new(0.0, 0.0, 60.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            copy_text_nodes: vec![CopyTextNode {
                node,
                source,
                hard_breaks_before: 0,
                selection_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });

        let offsets = [
            hit_text_position(&scene, viewport(), Point::new(1.0, 5.0))
                .unwrap()
                .offset,
            hit_text_position(&scene, viewport(), Point::new(59.0, 5.0))
                .unwrap()
                .offset,
        ];
        assert_eq!(offsets, [0, 3]);
        let mut selection = TextSelectionController::default();
        selection.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        selection.pointer_moved(&scene, viewport(), Point::new(59.0, 5.0));
        selection.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(59.0, 5.0),
            false,
        );
        assert_eq!(selection.copy_selection(&scene).as_deref(), Some("A B"));
        assert_eq!(
            selection.selection_rects(),
            &[Rect::new(0.0, 0.0, 60.0, 10.0)]
        );
    }

    #[test]
    fn rtl_selection_after_fragment_includes_only_its_logical_end_gap() {
        let mut display = text_display_list(&[(1, "a אב א a", Rect::new(0.0, 0.0, 10.0, 10.0), 0)]);
        let source = display.copy_text_nodes[0].source;
        let node = display.copy_text_nodes[0].node;
        let template = display.text_hit_regions[0];
        let region_for = |start, len, rect, direction| TextHitRegion {
            range: TextRange { start, len },
            rendered_range: TextRange { start, len },
            rect,
            direction,
            ..template
        };
        let preceding = region_for(
            0,
            1,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            TextDirection::LeftToRight,
        );
        let following = region_for(
            7,
            2,
            Rect::new(15.0, 0.0, 10.0, 10.0),
            TextDirection::RightToLeft,
        );
        let mut current = region_for(
            2,
            4,
            Rect::new(25.0, 0.0, 20.0, 10.0),
            TextDirection::RightToLeft,
        );
        current.leading_collapsed_spacing = 5.0;
        current.collapsed_spacing = 5.0;
        let later = region_for(
            10,
            1,
            Rect::new(50.0, 0.0, 10.0, 10.0),
            TextDirection::LeftToRight,
        );
        display.text_hit_regions = vec![preceding, following, current, later];
        let mut scene = Scene::default();
        scene.replace(&display);

        let selection = TextSelection {
            anchor: TextPosition {
                node,
                source,
                offset: 6,
                scene_generation: scene.generation(),
            },
            focus: TextPosition {
                node,
                source,
                offset: 9,
                scene_generation: scene.generation(),
            },
        };
        let mut rects = Vec::new();
        let mut clips = Vec::new();
        build_selection_rects(&scene, selection, None, &mut rects, &mut clips);

        assert!(rects.contains(&Rect::new(25.0, 0.0, 5.0, 10.0)));
        assert!(!rects.contains(&Rect::new(40.0, 0.0, 5.0, 10.0)));
    }

    #[test]
    fn selection_starting_inside_a_fragment_does_not_highlight_its_leading_gap() {
        let mut display = text_display_list(&[(1, "abcd", Rect::new(0.0, 0.0, 20.0, 10.0), 0)]);
        let source = display.copy_text_nodes[0].source;
        let node = display.copy_text_nodes[0].node;
        let template = display.text_hit_regions[0];
        let mut first = TextHitRegion {
            range: TextRange { start: 0, len: 2 },
            rendered_range: TextRange { start: 0, len: 2 },
            ..template
        };
        first.leading_collapsed_spacing = 5.0;
        display.text_hit_regions = vec![
            first,
            TextHitRegion {
                range: TextRange { start: 2, len: 2 },
                rendered_range: TextRange { start: 2, len: 2 },
                rect: Rect::new(25.0, 0.0, 20.0, 10.0),
                ..template
            },
        ];
        let mut scene = Scene::default();
        scene.replace(&display);
        let selection = TextSelection {
            anchor: TextPosition {
                node,
                source,
                offset: 1,
                scene_generation: scene.generation(),
            },
            focus: TextPosition {
                node,
                source,
                offset: 3,
                scene_generation: scene.generation(),
            },
        };
        let mut rects = Vec::new();
        let mut clips = Vec::new();
        build_selection_rects(&scene, selection, None, &mut rects, &mut clips);

        assert_eq!(rects.first().unwrap().origin.x, 12.5);
        assert!(rects.iter().all(|rect| rect.origin.x >= 12.5));
    }

    #[test]
    fn selection_at_logical_end_ignores_an_opposite_side_gap() {
        let rects_for = |direction, leading_spacing, collapsed_spacing| {
            let mut display =
                text_display_list(&[(1, "a אב א a", Rect::new(0.0, 0.0, 10.0, 10.0), 0)]);
            let source = display.copy_text_nodes[0].source;
            let node = display.copy_text_nodes[0].node;
            let template = display.text_hit_regions[0];
            let region_for = |start, len, rect, direction| TextHitRegion {
                range: TextRange { start, len },
                rendered_range: TextRange { start, len },
                rect,
                direction,
                ..template
            };
            let mut current = region_for(2, 4, Rect::new(25.0, 0.0, 20.0, 10.0), direction);
            current.leading_collapsed_spacing = leading_spacing;
            current.collapsed_spacing = collapsed_spacing;
            display.text_hit_regions = vec![
                region_for(
                    0,
                    1,
                    Rect::new(0.0, 0.0, 10.0, 10.0),
                    TextDirection::LeftToRight,
                ),
                region_for(
                    7,
                    2,
                    Rect::new(15.0, 0.0, 10.0, 10.0),
                    TextDirection::RightToLeft,
                ),
                current,
                region_for(
                    10,
                    1,
                    Rect::new(50.0, 0.0, 10.0, 10.0),
                    TextDirection::LeftToRight,
                ),
            ];
            let mut scene = Scene::default();
            scene.replace(&display);

            let selection = TextSelection {
                anchor: TextPosition {
                    node,
                    source,
                    offset: 6,
                    scene_generation: scene.generation(),
                },
                focus: TextPosition {
                    node,
                    source,
                    offset: 9,
                    scene_generation: scene.generation(),
                },
            };
            let mut rects = Vec::new();
            let mut clips = Vec::new();
            build_selection_rects(&scene, selection, None, &mut rects, &mut clips);
            rects
        };

        let rtl = rects_for(TextDirection::RightToLeft, 0.0, 5.0);
        assert!(!rtl.contains(&Rect::new(40.0, 0.0, 5.0, 10.0)));
        let ltr = rects_for(TextDirection::LeftToRight, 5.0, 0.0);
        assert!(!ltr.contains(&Rect::new(25.0, 0.0, 5.0, 10.0)));
    }

    #[test]
    fn pointer_text_selection_remains_available_over_pointer_disabled_text() {
        let rect = Rect::new(0.0, 0.0, 40.0, 10.0);
        let mut display = text_display_list(&[(1, "under", rect, 0), (2, "overlay", rect, 0)]);
        display.hit_test_items = vec![
            HitTestItem::Text {
                region_index: 0,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            },
            HitTestItem::Text {
                region_index: 1,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: false,
            },
        ];
        let mut scene = Scene::default();
        scene.replace(&display);
        let point = Point::new(8.0, 5.0);
        assert_eq!(
            scene
                .hit_test_text_region(point, Point::default())
                .map(|region| region.node),
            Some(NodeId::from_index(2).unwrap()),
            "the geometric query still exposes the overlay text"
        );
        assert_eq!(
            scene.hit_test_topmost(point, Point::default()),
            Some(acro_scene::SceneHit::Text(NodeId::from_index(1).unwrap()))
        );

        let mut selection = TextSelectionController::default();
        selection.pointer_down(&scene, viewport(), PointerButton::Primary, point, false);
        let end = Point::new(39.0, 5.0);
        selection.pointer_moved(&scene, viewport(), end);
        selection.pointer_up(&scene, viewport(), PointerButton::Primary, end, false);
        let selection = selection.selection().unwrap();
        assert_eq!(selection.anchor.node, NodeId::from_index(2).unwrap());
        assert_eq!(selection.focus.node, NodeId::from_index(2).unwrap());
        assert_ne!(selection.anchor.offset, selection.focus.offset);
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
    fn select_all_copies_a_complete_utf8_text_source() {
        let scene = scene_with_text(&[(0, "Aé👩‍💻B", Rect::new(0.0, 0.0, 80.0, 10.0), 0)]);
        let source = scene.copy_text_nodes()[0];
        let mut controller = TextSelectionController::default();

        assert!(controller.select_all(&scene));
        let selection = controller.selection().expect("text is selected");
        assert_eq!(selection.anchor.node, source.node);
        assert_eq!(selection.anchor.source, source.source);
        assert_eq!(selection.anchor.offset, 0);
        assert_eq!(selection.focus.node, source.node);
        assert_eq!(selection.focus.source, source.source);
        assert_eq!(selection.focus.offset, "Aé👩‍💻B".len() as u32);
        assert_eq!(controller.copy_selection(&scene).as_deref(), Some("Aé👩‍💻B"));
    }

    #[test]
    fn user_select_none_blocks_its_text_without_changing_pointer_targeting() {
        let mut display = text_display_list(&[
            (0, "left", Rect::new(0.0, 0.0, 40.0, 10.0), 0),
            (1, "hidden", Rect::new(40.0, 0.0, 60.0, 10.0), 0),
            (2, "right", Rect::new(100.0, 0.0, 50.0, 10.0), 0),
        ]);
        display.copy_text_nodes[1].selection_enabled = false;
        display.text_hit_regions[1].selection_enabled = false;
        display.hit_test_items = (0..display.text_hit_regions.len())
            .map(|region_index| HitTestItem::Text {
                region_index,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&display);
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let mut controller = TextSelectionController::default();

        assert_eq!(
            scene.hit_test_topmost(Point::new(50.0, 5.0), Point::default()),
            Some(acro_scene::SceneHit::Text(NodeId::from_index(1).unwrap()))
        );
        controller.pointer_down(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
        );
        controller.pointer_moved(&scene, viewport, Point::new(149.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(149.0, 5.0),
            false,
        );
        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("leftright")
        );
        assert_eq!(
            controller.selection_rects(),
            [
                Rect::new(0.0, 0.0, 40.0, 10.0),
                Rect::new(100.0, 0.0, 50.0, 10.0)
            ]
        );

        let selection = controller.selection();
        controller.pointer_down(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(50.0, 5.0),
            false,
        );
        assert_eq!(controller.selection(), selection);
        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("leftright")
        );
    }

    #[test]
    fn alt_force_selection_can_select_through_user_select_none() {
        let mut display = text_display_list(&[
            (0, "left", Rect::new(0.0, 0.0, 40.0, 10.0), 0),
            (1, "right", Rect::new(100.0, 0.0, 50.0, 10.0), 0),
        ]);
        display.copy_text_nodes[1].selection_enabled = false;
        display.text_hit_regions[1].selection_enabled = false;
        display.hit_test_items = (0..display.text_hit_regions.len())
            .map(|region_index| HitTestItem::Text {
                region_index,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&display);
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());

        let mut regular = TextSelectionController::default();
        regular.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
            false,
        );
        regular.pointer_moved(&scene, viewport, Point::new(149.0, 5.0));
        regular.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(149.0, 5.0),
            false,
        );
        assert_eq!(regular.copy_selection(&scene), None);

        let mut forced = TextSelectionController::default();
        forced.set_alt_selection_policy(AltSelectionPolicy::ForceSelection);
        forced.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
            true,
        );
        forced.pointer_moved(&scene, viewport, Point::new(149.0, 5.0));
        forced.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(149.0, 5.0),
            false,
        );

        assert_eq!(forced.copy_selection(&scene).as_deref(), Some("leftright"));
        assert_eq!(
            forced.selection_rects(),
            [
                Rect::new(0.0, 0.0, 40.0, 10.0),
                Rect::new(100.0, 0.0, 50.0, 10.0)
            ]
        );

        let mut starts_in_none = TextSelectionController::default();
        starts_in_none.set_alt_selection_policy(AltSelectionPolicy::ForceSelection);
        starts_in_none.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(101.0, 5.0),
            false,
            true,
        );
        starts_in_none.pointer_moved(&scene, viewport, Point::new(149.0, 5.0));
        starts_in_none.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(149.0, 5.0),
            false,
        );
        assert_eq!(
            starts_in_none.copy_selection(&scene).as_deref(),
            Some("right")
        );
    }

    #[test]
    fn alt_force_selection_survives_same_document_restyles() {
        let make_scene = |right_x| {
            let mut display = text_display_list(&[
                (0, "left", Rect::new(0.0, 0.0, 40.0, 10.0), 0),
                (1, "right", Rect::new(right_x, 0.0, 50.0, 10.0), 0),
            ]);
            display.copy_text_nodes[1].selection_enabled = false;
            display.text_hit_regions[1].selection_enabled = false;
            display.hit_test_items = (0..display.text_hit_regions.len())
                .map(|region_index| HitTestItem::Text {
                    region_index,
                    link_region_index: None,
                    clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                })
                .collect();
            let mut scene = Scene::default();
            scene.replace(&display);
            scene
        };
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 400.0, 100.0), Point::default());

        let mut scene = make_scene(100.0);
        let mut selection = TextSelectionController::default();
        selection.set_alt_selection_policy(AltSelectionPolicy::ForceSelection);
        selection.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(1.0, 5.0),
            false,
            true,
        );
        selection.pointer_moved(&scene, viewport, Point::new(149.0, 5.0));
        selection.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(149.0, 5.0),
            false,
        );
        scene = make_scene(200.0);
        selection.scene_restyled(&scene);
        assert_eq!(
            selection.copy_selection(&scene).as_deref(),
            Some("leftright")
        );

        let mut scene = make_scene(100.0);
        let mut press = TextSelectionController::default();
        press.set_alt_selection_policy(AltSelectionPolicy::ForceSelection);
        press.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(101.0, 5.0),
            false,
            true,
        );
        scene = make_scene(300.0);
        press.scene_restyled_preserving_press(&scene);
        press.pointer_moved(&scene, viewport, Point::new(349.0, 5.0));
        press.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(349.0, 5.0),
            false,
        );
        assert_eq!(press.copy_selection(&scene).as_deref(), Some("right"));
    }

    #[test]
    fn alt_column_selection_tracks_each_visual_row_and_copies_top_to_bottom() {
        let scene = scene_with_wrapped_text(
            "abcdefghijABCDEFGHIJ0123456789",
            &[
                (0, 10, Rect::new(0.0, 0.0, 100.0, 10.0)),
                (10, 10, Rect::new(0.0, 10.0, 100.0, 10.0)),
                (20, 10, Rect::new(0.0, 20.0, 100.0, 10.0)),
            ],
        );
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), Point::default());
        let mut controller = TextSelectionController::default();
        controller.set_alt_selection_policy(AltSelectionPolicy::ColumnSelection);

        controller.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(55.0, 25.0),
            false,
            true,
        );
        controller.pointer_moved(&scene, viewport, Point::new(15.0, 5.0));
        controller.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(15.0, 5.0),
            false,
        );

        assert_eq!(controller.column_selection_ranges().len(), 3);
        assert_eq!(
            controller.selection(),
            controller.column_selection_ranges().last().copied()
        );
        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("bcde\nBCDE\n1234")
        );
        assert_eq!(
            controller.selection_rects(),
            [
                Rect::new(10.0, 0.0, 40.0, 10.0),
                Rect::new(10.0, 10.0, 40.0, 10.0),
                Rect::new(10.0, 20.0, 40.0, 10.0),
            ]
        );
    }

    #[test]
    fn alt_column_drag_rebases_its_anchor_after_a_preserving_restyle() {
        let mut scene = scene_with_wrapped_text(
            "abcdefghijABCDEFGHIJ0123456789",
            &[
                (0, 10, Rect::new(0.0, 0.0, 100.0, 10.0)),
                (10, 10, Rect::new(0.0, 10.0, 100.0, 10.0)),
                (20, 10, Rect::new(0.0, 20.0, 100.0, 10.0)),
            ],
        );
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 300.0, 200.0), Point::default());
        let mut controller = TextSelectionController::default();
        controller.set_alt_selection_policy(AltSelectionPolicy::ColumnSelection);
        controller.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(55.0, 25.0),
            false,
            true,
        );
        controller.pointer_moved(&scene, viewport, Point::new(15.0, 5.0));

        scene = scene_with_wrapped_text(
            "abcdefghijABCDEFGHIJ0123456789",
            &[
                (0, 10, Rect::new(100.0, 100.0, 100.0, 10.0)),
                (10, 10, Rect::new(100.0, 110.0, 100.0, 10.0)),
                (20, 10, Rect::new(100.0, 120.0, 100.0, 10.0)),
            ],
        );
        controller.scene_restyled_preserving_press(&scene);
        controller.pointer_moved(&scene, viewport, Point::new(110.0, 105.0));
        controller.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(110.0, 105.0),
            false,
        );

        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("bcde\nBCDE\n1234")
        );
        assert_eq!(
            controller.selection_rects(),
            [
                Rect::new(110.0, 100.0, 40.0, 10.0),
                Rect::new(110.0, 110.0, 40.0, 10.0),
                Rect::new(110.0, 120.0, 40.0, 10.0),
            ]
        );
    }

    #[test]
    fn alt_column_drag_preserves_wrapped_line_boundary_affinity_after_restyle() {
        let text = "abcdefghijABCDEFGHIJ0123456789";
        let mut scene = scene_with_wrapped_text(
            text,
            &[
                (0, 10, Rect::new(0.0, 0.0, 100.0, 10.0)),
                (10, 10, Rect::new(0.0, 10.0, 100.0, 10.0)),
                (20, 10, Rect::new(0.0, 20.0, 100.0, 10.0)),
            ],
        );
        let viewport = ContentViewport::new(Rect::new(0.0, 0.0, 400.0, 200.0), Point::default());
        let mut controller = TextSelectionController::default();
        controller.set_alt_selection_policy(AltSelectionPolicy::ColumnSelection);
        controller.pointer_down_with_alt(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(1.0, 15.0),
            false,
            true,
        );
        let press = controller.pressed.expect("column press is retained");
        assert_eq!(press.anchor.offset, 10);
        assert_eq!(press.anchor_line_y, 10.0);
        assert!(matches!(
            press.anchor_affinity,
            super::CaretAffinity::Downstream
        ));

        scene = scene_with_wrapped_text(
            text,
            &[
                (0, 10, Rect::new(100.0, 100.0, 100.0, 10.0)),
                (10, 10, Rect::new(100.0, 110.0, 100.0, 10.0)),
                (20, 10, Rect::new(100.0, 120.0, 100.0, 10.0)),
            ],
        );
        controller.scene_restyled_preserving_press(&scene);
        assert_eq!(controller.pressed.unwrap().anchor_line_y, 110.0);
        controller.pointer_moved(&scene, viewport, Point::new(140.0, 125.0));
        controller.pointer_up(
            &scene,
            viewport,
            PointerButton::Primary,
            Point::new(140.0, 125.0),
            false,
        );

        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("ABCD\n0123")
        );
        assert_eq!(
            controller.selection_rects(),
            [
                Rect::new(100.0, 110.0, 40.0, 10.0),
                Rect::new(100.0, 120.0, 40.0, 10.0),
            ]
        );

        let mut controller = TextSelectionController::default();
        controller.set_alt_selection_policy(AltSelectionPolicy::ColumnSelection);
        controller.pointer_down_with_alt(
            &scene_with_wrapped_text(
                text,
                &[
                    (0, 10, Rect::new(0.0, 0.0, 100.0, 10.0)),
                    (10, 10, Rect::new(0.0, 10.0, 100.0, 10.0)),
                    (20, 10, Rect::new(0.0, 20.0, 100.0, 10.0)),
                ],
            ),
            viewport,
            PointerButton::Primary,
            Point::new(99.0, 5.0),
            false,
            true,
        );
        let press = controller.pressed.expect("column press is retained");
        assert_eq!(press.anchor.offset, 10);
        assert_eq!(press.anchor_line_y, 0.0);
        assert!(matches!(
            press.anchor_affinity,
            super::CaretAffinity::Upstream
        ));

        let restyled_scene = scene_with_wrapped_text(
            text,
            &[
                (10, 10, Rect::new(100.0, 110.0, 100.0, 10.0)),
                (0, 10, Rect::new(100.0, 100.0, 100.0, 10.0)),
                (20, 10, Rect::new(100.0, 120.0, 100.0, 10.0)),
            ],
        );
        controller.scene_restyled_preserving_press(&restyled_scene);
        let press = controller
            .pressed
            .expect("restyled column press is retained");
        assert_eq!(press.anchor_line_y, 100.0);
        assert!(matches!(
            press.anchor_affinity,
            super::CaretAffinity::Upstream
        ));
    }

    #[test]
    fn select_all_returns_false_when_every_text_node_is_user_select_none() {
        let mut display = text_display_list(&[(0, "blocked", Rect::new(0.0, 0.0, 70.0, 10.0), 0)]);
        display.copy_text_nodes[0].selection_enabled = false;
        display.text_hit_regions[0].selection_enabled = false;
        let mut scene = Scene::default();
        scene.replace(&display);
        let mut controller = TextSelectionController::default();

        assert!(!controller.select_all(&scene));
        assert_eq!(controller.selection(), None);
        assert!(controller.selection_rects().is_empty());
    }

    #[test]
    fn select_all_uses_copy_order_and_preserves_hard_breaks() {
        let scene = scene_with_text(&[
            (0, "  Alpha   ", Rect::new(0.0, 0.0, 90.0, 10.0), 0),
            (1, "  Beta  ", Rect::new(0.0, 10.0, 70.0, 10.0), 0),
            (2, "  Gamma", Rect::new(0.0, 20.0, 70.0, 10.0), 2),
        ]);
        let mut controller = TextSelectionController::default();

        assert!(controller.select_all(&scene));
        assert_eq!(
            controller.copy_selection(&scene).as_deref(),
            Some("Alpha Beta\n\nGamma")
        );
        assert_eq!(controller.selection_rects().len(), 3);
    }

    #[test]
    fn select_all_keeps_the_overlay_clipped_and_clears_old_generation() {
        let mut display = text_display_list(&[(0, "abcdefgh", Rect::new(0.0, 0.0, 80.0, 10.0), 0)]);
        let visible_clip = Rect::new(20.0, 0.0, 30.0, 10.0);
        display.text_hit_regions[0].clip_rect = Some(acro_geometry::AxisClip::both(visible_clip));
        display.text_hit_regions[0].clip_context_id = 7;
        let mut scene = Scene::default();
        scene.replace(&display);
        let mut controller = TextSelectionController::default();

        assert!(controller.select_all(&scene));
        assert_eq!(controller.selection_rects(), [visible_clip]);
        assert_eq!(
            controller.selection_overlays().collect::<Vec<_>>(),
            [OverlayRect {
                rect: visible_clip,
                clip_context_id: 7,
                viewport_fixed: false,
            }]
        );

        scene.replace(&text_display_list(&[(
            0,
            "",
            Rect::new(0.0, 0.0, 10.0, 10.0),
            0,
        )]));
        assert!(!controller.select_all(&scene));
        assert_eq!(controller.selection(), None);
        assert!(controller.selection_rects().is_empty());
        assert_eq!(controller.copy_selection(&scene), None);
    }

    #[test]
    fn select_all_returns_false_when_there_is_no_nonempty_text() {
        let empty_scene = Scene::default();
        let textless_scene = scene_with_text(&[(0, "", Rect::new(0.0, 0.0, 10.0, 10.0), 0)]);
        let unpainted_text_scene =
            scene_with_text(&[(0, "unpainted", Rect::new(0.0, 0.0, 0.0, 10.0), 0)]);
        let mut controller = TextSelectionController::default();

        assert!(!controller.select_all(&empty_scene));
        assert!(!controller.select_all(&textless_scene));
        assert!(!controller.select_all(&unpainted_text_scene));
        assert_eq!(controller.selection(), None);
        assert!(controller.selection_rects().is_empty());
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
    fn pointer_image_selection_ignores_pointer_disabled_image() {
        let image_node = NodeId::from_index(2).unwrap();
        let rect = Rect::new(10.0, 10.0, 24.0, 16.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            image_hit_regions: vec![ImageHitRegion {
                node: image_node,
                resource: None,
                alt_text: None,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
            }],
            hit_test_items: vec![HitTestItem::Image {
                region_index: 0,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: false,
            }],
            ..acro_paint::DisplayList::default()
        });
        let point = Point::new(20.0, 16.0);
        assert_eq!(
            scene
                .hit_test_image_region(point, Point::default())
                .map(|region| region.node),
            Some(image_node),
            "the geometric query remains independent of pointer targeting"
        );

        let mut selection = ImageSelectionController::default();
        assert!(
            !selection
                .pointer_down(&scene, viewport(), PointerButton::Primary, point)
                .targeted_image
        );
        assert_eq!(selection.selection(), None);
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
    fn fixed_image_selection_overlay_uses_the_viewport_transform() {
        let node = NodeId::from_index(3).unwrap();
        let rect = Rect::new(10.0, 12.0, 24.0, 16.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            commands: vec![acro_paint::DisplayCommand::BeginViewportFixed],
            viewport_fixed_hit_test_start: Some(0),
            image_hit_regions: vec![ImageHitRegion {
                node,
                resource: None,
                alt_text: None,
                rect,
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Pointer,
            }],
            hit_test_items: vec![HitTestItem::Image {
                region_index: 0,
                link_region_index: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                pointer_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let viewport =
            ContentViewport::new(Rect::new(0.0, 0.0, 100.0, 100.0), Point::new(0.0, 200.0));
        let position = Point::new(15.0, 16.0);
        let mut images = ImageSelectionController::default();

        images.pointer_down(&scene, viewport, PointerButton::Primary, position);
        assert!(
            images
                .pointer_up(&scene, viewport, PointerButton::Primary, position, false)
                .changed
        );
        let selection = images.selection().unwrap();
        assert!(selection.viewport_fixed);
        assert!(
            images
                .selection_overlays()
                .all(|overlay| overlay.viewport_fixed)
        );
    }

    #[test]
    fn image_selection_outline_is_clipped_to_its_overflow_container() {
        let image_rect = Rect::new(10.0, 10.0, 40.0, 20.0);
        let clip_rect = Rect::new(10.0, 10.0, 20.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            clip_contexts: vec![acro_layout::ClipContext {
                start_order: 0,
                end_order: 1,
                source_box_index: 0,
                shape: acro_geometry::RoundedRect::uniform(clip_rect, 5.0),
                axes: acro_geometry::ClipAxes::BOTH,
                rounded: true,
                parent_clip: None,
                depth: 1,
            }],
            image_hit_regions: vec![ImageHitRegion {
                node: NodeId::from_index(1).unwrap(),
                resource: None,
                alt_text: None,
                rect: image_rect,
                clip_rect: Some(acro_geometry::AxisClip::both(clip_rect)),
                clip_context_id: 0,
                cursor: Cursor::Auto,
            }],
            hit_test_items: vec![HitTestItem::Image {
                region_index: 0,
                link_region_index: None,
                clip_context_id: 0,
                pointer_enabled: true,
            }],
            ..acro_paint::DisplayList::default()
        });
        let mut selection = ImageSelectionController::default();
        let position = Point::new(20.0, 15.0);
        selection.pointer_down(&scene, viewport(), PointerButton::Primary, position);
        selection.pointer_up(&scene, viewport(), PointerButton::Primary, position, false);
        assert_eq!(selection.selection().unwrap().clip_context_id, 0);

        assert_eq!(
            selection.selection_rects(),
            [
                Rect::new(10.0, 10.0, 20.0, 2.0),
                Rect::new(10.0, 28.0, 20.0, 2.0),
                Rect::new(10.0, 12.0, 2.0, 16.0),
            ]
        );
    }

    #[test]
    fn image_selection_copy_preserves_long_alt_text() {
        let alt = "image description ".repeat(1_024);
        assert_eq!(alt.len(), 18_432);
        let mut sources = TextResourcesBuilder::default();
        let alt_text = sources.push(&alt).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: sources.finish(),
            image_hit_regions: vec![ImageHitRegion {
                node: NodeId::from_index(2).unwrap(),
                resource: None,
                alt_text: Some(alt_text),
                rect: Rect::new(10.0, 10.0, 40.0, 24.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
            }],
            ..acro_paint::DisplayList::default()
        });
        let mut images = ImageSelectionController::default();
        let position = Point::new(30.0, 22.0);
        images.pointer_down(&scene, viewport(), PointerButton::Primary, position);
        images.pointer_up(&scene, viewport(), PointerButton::Primary, position, false);

        assert_eq!(images.copy_alt_text(&scene).as_deref(), Some(alt.as_str()));
    }

    #[test]
    fn image_selection_copy_preserves_near_limit_alt_text() {
        const ALT_BYTES: usize = 8 * 1024 * 1024 - 2_048;

        let alt = "a".repeat(ALT_BYTES);
        let mut sources = TextResourcesBuilder::default();
        let alt_text = sources.push(&alt).unwrap();
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            text_sources: sources.finish(),
            image_hit_regions: vec![ImageHitRegion {
                node: NodeId::from_index(2).unwrap(),
                resource: None,
                alt_text: Some(alt_text),
                rect: Rect::new(10.0, 10.0, 40.0, 24.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
            }],
            ..acro_paint::DisplayList::default()
        });
        let mut images = ImageSelectionController::default();
        let position = Point::new(30.0, 22.0);
        images.pointer_down(&scene, viewport(), PointerButton::Primary, position);
        images.pointer_up(&scene, viewport(), PointerButton::Primary, position, false);

        assert_eq!(images.copy_alt_text(&scene).as_deref(), Some(alt.as_str()));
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
                rendered_range: TextRange { start: 0, len: 4 },
                shaped_text: None,
                rect: Rect::new(0.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
                selection_enabled: true,
                letter_spacing: 0.0,
                trailing_spacing: 0.0,
                collapsed_spacing: 0.0,
                leading_collapsed_spacing: 0.0,
                direction: acro_text::TextDirection::LeftToRight,
            }],
            image_hit_regions: vec![ImageHitRegion {
                node: NodeId::from_index(2).unwrap(),
                resource: None,
                alt_text: None,
                rect: Rect::new(30.0, 0.0, 20.0, 10.0),
                clip_rect: None,
                clip_context_id: acro_paint::NO_CLIP_CONTEXT_ID,
                cursor: Cursor::Auto,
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

    #[test]
    fn keyboard_navigation_stays_on_grapheme_boundaries_and_shift_extends() {
        let text = "a👩‍👩‍👧b";
        let scene = scene_with_text(&[(0, text, Rect::new(0.0, 0.0, 30.0, 10.0), 0)]);
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(0.0, 5.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(0.0, 5.0),
            false,
        );

        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
        assert_eq!(controller.focused_position().unwrap().offset, 1);
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
        let emoji_end = u32::try_from("a👩‍👩‍👧".len()).unwrap();
        assert_eq!(controller.focused_position().unwrap().offset, emoji_end);
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
        assert_eq!(
            controller.focused_position().unwrap().offset,
            text.len() as u32
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowLeft, true));
        let selection = controller.selection().unwrap();
        assert_eq!(selection.anchor.offset, text.len() as u32);
        assert_eq!(selection.focus.offset, emoji_end);
        assert_eq!(controller.copy_selection(&scene).as_deref(), Some("b"));

        controller.set_active(false);
        assert_eq!(controller.focused_position(), None);
        assert_eq!(controller.selection(), None);
    }

    #[test]
    fn keyboard_home_end_and_vertical_arrows_follow_wrapped_line_geometry() {
        let scene = scene_with_wrapped_text(
            "abcd",
            &[
                (0, 2, Rect::new(0.0, 0.0, 20.0, 10.0)),
                (2, 2, Rect::new(0.0, 20.0, 20.0, 10.0)),
            ],
        );
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(15.0, 25.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(15.0, 25.0),
            false,
        );
        assert_eq!(controller.focused_position().unwrap().offset, 3);
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(10.0, 20.0, 1.0, 10.0)]
        );

        assert!(controller.move_caret(&scene, TextNavigationKey::Home, false));
        assert_eq!(controller.focused_position().unwrap().offset, 2);
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(0.0, 20.0, 1.0, 10.0)]
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::End, false));
        assert_eq!(controller.focused_position().unwrap().offset, 4);
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(20.0, 20.0, 1.0, 10.0)]
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowUp, false));
        assert_eq!(controller.focused_position().unwrap().offset, 2);
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(20.0, 0.0, 1.0, 10.0)]
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowDown, false));
        assert_eq!(controller.focused_position().unwrap().offset, 4);
        assert_eq!(
            controller.selection_rects(),
            &[Rect::new(20.0, 20.0, 1.0, 10.0)]
        );
    }

    #[test]
    fn caret_region_index_is_rebuilt_after_scene_replacement() {
        let large_nodes = (0..16)
            .map(|node| (node, "x", Rect::new(0.0, node as f32 * 12.0, 10.0, 10.0), 0))
            .collect::<Vec<_>>();
        let mut scene = Scene::default();
        scene.replace(&text_display_list(&large_nodes));
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 1.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 1.0),
            false,
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowDown, false));
        let large_capacity = controller.caret_index_capacity_bytes();
        assert!(large_capacity >= 16 * std::mem::size_of::<usize>());

        scene.replace(&text_display_list(&[
            (20, "a", Rect::new(0.0, 0.0, 10.0, 10.0), 0),
            (21, "b", Rect::new(0.0, 12.0, 10.0, 10.0), 0),
        ]));
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 1.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(1.0, 1.0),
            false,
        );
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowDown, false));
        assert!(controller.caret_index_capacity_bytes() < large_capacity);
        assert_eq!(controller.focused_position().unwrap().offset, 0);
        assert_eq!(
            controller.focused_position().unwrap().node,
            NodeId::from_index(21).unwrap()
        );
    }

    #[test]
    fn tab_focus_exposes_a_bounded_visible_link_outline() {
        let scene = scene_with_links(&[(2, "/target", Rect::new(10.0, 20.0, 30.0, 12.0))]);
        let mut controller = LinkInteractionController::default();
        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(
            controller.focused_link_outline(&scene),
            Some([
                Rect::new(10.0, 20.0, 30.0, 2.0),
                Rect::new(10.0, 30.0, 30.0, 2.0),
                Rect::new(10.0, 22.0, 2.0, 8.0),
                Rect::new(38.0, 22.0, 2.0, 8.0),
            ])
        );
        controller.set_active(false);
        assert_eq!(controller.focused_link_outline(&scene), None);
    }

    #[test]
    fn pointer_hover_exposes_a_bounded_link_outline_for_the_current_scene() {
        let scene = scene_with_links(&[(2, "/target", Rect::new(10.0, 20.0, 30.0, 12.0))]);
        let mut controller = LinkInteractionController::default();
        assert_eq!(controller.hovered_link_outline(&scene), None);

        controller.pointer_moved(&scene, viewport(), Point::new(12.0, 22.0));

        assert_eq!(
            controller.hovered_link_outline(&scene),
            Some([
                Rect::new(10.0, 20.0, 30.0, 2.0),
                Rect::new(10.0, 30.0, 30.0, 2.0),
                Rect::new(10.0, 22.0, 2.0, 8.0),
                Rect::new(38.0, 22.0, 2.0, 8.0),
            ])
        );

        controller.set_active(false);
        assert_eq!(controller.hovered_link_outline(&scene), None);
    }

    #[test]
    fn focused_and_hovered_link_outlines_respect_overflow_clip() {
        let target_node = NodeId::from_index(2).unwrap();
        let link_rect = Rect::new(10.0, 10.0, 40.0, 20.0);
        let clip_rect = Rect::new(10.0, 10.0, 20.0, 20.0);
        let mut scene = Scene::default();
        scene.replace(&acro_paint::DisplayList {
            link_hit_regions: vec![acro_paint::LinkHitRegion {
                target_node,
                rect: link_rect,
                clip_rect: Some(acro_geometry::AxisClip::both(clip_rect)),
                target: Arc::from("/clipped"),
            }],
            ..acro_paint::DisplayList::default()
        });
        let expected = [
            Rect::new(10.0, 10.0, 20.0, 2.0),
            Rect::new(10.0, 28.0, 20.0, 2.0),
            Rect::new(10.0, 12.0, 2.0, 16.0),
            Rect::new(10.0, 10.0, 0.0, 0.0),
        ];
        let mut controller = LinkInteractionController::default();

        assert!(controller.focus_next_link(&scene, false));
        assert_eq!(controller.focused_link_outline(&scene), Some(expected));
        controller.pointer_moved(&scene, viewport(), Point::new(15.0, 15.0));
        assert_eq!(controller.hovered_link_outline(&scene), Some(expected));
    }

    #[test]
    fn keyboard_caret_crosses_adjacent_text_nodes_at_a_shared_visual_edge() {
        let scene = scene_with_text(&[
            (0, "abc", Rect::new(0.0, 0.0, 30.0, 10.0), 0),
            (1, "de", Rect::new(30.0, 0.0, 20.0, 10.0), 0),
        ]);
        let mut controller = TextSelectionController::default();
        controller.pointer_down(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(25.0, 5.0),
            false,
        );
        controller.pointer_up(
            &scene,
            viewport(),
            PointerButton::Primary,
            Point::new(25.0, 5.0),
            false,
        );
        assert_eq!(controller.focused_position().unwrap().offset, 2);
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
        assert_eq!(controller.focused_position().unwrap().offset, 3);
        assert!(controller.move_caret(&scene, TextNavigationKey::ArrowRight, false));
        let second = scene.copy_text_nodes()[1];
        let focus = controller.focused_position().unwrap();
        assert_eq!(
            (focus.node, focus.source, focus.offset),
            (second.node, second.source, 0)
        );
    }
}
