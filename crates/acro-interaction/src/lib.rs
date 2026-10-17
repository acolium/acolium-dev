#![forbid(unsafe_code)]
//! Backend-neutral pointer and link-focus state above retained scenes.

use std::sync::Arc;

use acro_foundation::NodeId;
use acro_geometry::{Point, Rect};
use acro_platform::PointerButton;
use acro_scene::{Scene, SceneGeneration};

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
    use acro_paint::LinkHitRegion;
    use acro_platform::PointerButton;
    use acro_scene::Scene;

    use super::{ContentViewport, LinkInteractionController};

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
}
