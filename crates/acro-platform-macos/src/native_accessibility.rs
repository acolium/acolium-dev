use std::collections::{HashMap, HashSet};

use accesskit::{
    Action, ActionRequest, Node, NodeId as AccessNodeId, Rect as AccessRect, Role, Toggled, TreeId,
    TreeInfo, TreeUpdate,
};
use acro_foundation::NodeId;
use acro_geometry::Rect;
use acro_interaction::{AccessibilityRole, AccessibilitySnapshot};

const ROOT_NODE_ID: AccessNodeId = AccessNodeId(1);
const FIRST_PAGE_NODE_ID: u64 = 2;
const MAX_ACTIVE_NODE_IDS: usize = 65_536;

pub(crate) struct NativeAccessibilityTree {
    document_generation: Option<u64>,
    next_node_id: Option<u64>,
    node_ids: HashMap<NodeId, AccessNodeId>,
    current_snapshot_nodes: HashSet<NodeId>,
    action_targets: HashMap<AccessNodeId, ActionTarget>,
}

impl Default for NativeAccessibilityTree {
    fn default() -> Self {
        Self {
            document_generation: None,
            next_node_id: Some(FIRST_PAGE_NODE_ID),
            node_ids: HashMap::new(),
            current_snapshot_nodes: HashSet::new(),
            action_targets: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy)]
struct ActionTarget {
    node: NodeId,
    can_focus: bool,
    can_click: bool,
    can_set_value: bool,
}

impl NativeAccessibilityTree {
    pub(crate) fn update(
        &mut self,
        snapshot: Option<(u64, AccessibilitySnapshot)>,
        mut bounds_for_node: impl FnMut(NodeId) -> Option<Rect>,
        mut supports_action: impl FnMut(NodeId, Action) -> bool,
    ) -> TreeUpdate {
        let snapshot = match snapshot {
            Some((generation, snapshot)) => {
                if self.document_generation != Some(generation) {
                    self.node_ids.clear();
                    self.document_generation = Some(generation);
                }
                self.retain_current_node_ids(snapshot.items().iter().map(|item| item.node));
                Some(snapshot)
            }
            None => {
                self.node_ids.clear();
                self.current_snapshot_nodes.clear();
                self.document_generation = None;
                None
            }
        };

        self.action_targets.clear();
        let mut children = Vec::new();
        let mut nodes = Vec::new();
        let mut focus = ROOT_NODE_ID;

        if let Some(snapshot) = snapshot {
            children.reserve(snapshot.items().len().min(MAX_ACTIVE_NODE_IDS));
            nodes.reserve(snapshot.items().len().min(MAX_ACTIVE_NODE_IDS) + 1);

            for (index, item) in snapshot.items().iter().enumerate() {
                let Some(id) = self.access_node_id(item.node) else {
                    continue;
                };
                let role = accesskit_role(item.role);

                let disabled = item.disabled == Some(true);
                let can_focus = !disabled && supports_action(item.node, Action::Focus);
                let can_click = !disabled
                    && item.role != AccessibilityRole::Textbox
                    && supports_action(item.node, Action::Click);
                let can_set_value = !disabled
                    && item.role == AccessibilityRole::Textbox
                    && supports_action(item.node, Action::SetValue);
                let mut node = Node::new(role);
                if let Some(name) = snapshot.name(index) {
                    node.set_label(name);
                }
                if let Some(value) = snapshot.value(index) {
                    node.set_value(value);
                }
                if let Some(bounds) = bounds_for_node(item.node) {
                    let right = bounds.origin.x + bounds.size.width;
                    let bottom = bounds.origin.y + bounds.size.height;
                    if bounds.origin.x.is_finite()
                        && bounds.origin.y.is_finite()
                        && bounds.size.width.is_finite()
                        && bounds.size.height.is_finite()
                        && bounds.size.width > 0.0
                        && bounds.size.height > 0.0
                        && right.is_finite()
                        && bottom.is_finite()
                    {
                        node.set_bounds(AccessRect::new(
                            f64::from(bounds.origin.x),
                            f64::from(bounds.origin.y),
                            f64::from(right),
                            f64::from(bottom),
                        ));
                    }
                }
                if disabled {
                    node.set_disabled();
                }
                match item.role {
                    AccessibilityRole::Checkbox => {
                        if let Some(checked) = item.checked {
                            node.set_toggled(Toggled::from(checked));
                        }
                    }
                    AccessibilityRole::Radio => {
                        if let Some(checked) = item.checked {
                            node.set_selected(checked);
                        }
                    }
                    _ => {}
                }
                if can_focus {
                    node.add_action(Action::Focus);
                }
                if can_click {
                    node.add_action(Action::Click);
                }
                if can_set_value {
                    node.add_action(Action::SetValue);
                }
                children.push(id);
                nodes.push((id, node));
                self.action_targets.insert(
                    id,
                    ActionTarget {
                        node: item.node,
                        can_focus,
                        can_click,
                        can_set_value,
                    },
                );
                if item.focused {
                    focus = id;
                }
            }
        }

        let mut root = Node::new(Role::RootWebArea);
        root.set_label("Page content");
        root.set_children(children);
        nodes.insert(0, (ROOT_NODE_ID, root));

        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(ROOT_NODE_ID)),
            tree_id: TreeId::ROOT,
            focus,
        }
    }

    pub(crate) fn action_target(&self, request: &ActionRequest) -> Option<(NodeId, Action)> {
        if request.target_tree != TreeId::ROOT {
            return None;
        }
        let target = self.action_targets.get(&request.target_node)?;
        let supported = match request.action {
            Action::Focus => target.can_focus,
            Action::Click => target.can_click,
            Action::SetValue => target.can_set_value,
            _ => false,
        };
        supported.then_some((target.node, request.action))
    }

    fn access_node_id(&mut self, node: NodeId) -> Option<AccessNodeId> {
        if let Some(id) = self.node_ids.get(&node) {
            return Some(*id);
        }
        if self.node_ids.len() >= MAX_ACTIVE_NODE_IDS {
            return None;
        }
        let id = AccessNodeId(self.next_node_id?);
        self.next_node_id = id.0.checked_add(1);
        self.node_ids.insert(node, id);
        Some(id)
    }

    fn retain_current_node_ids(&mut self, nodes: impl Iterator<Item = NodeId>) {
        self.current_snapshot_nodes.clear();
        self.current_snapshot_nodes.extend(nodes);

        let previous_len = self.node_ids.len();
        let current_nodes = &self.current_snapshot_nodes;
        self.node_ids.retain(|node, _| current_nodes.contains(node));
        if self.node_ids.len().saturating_mul(2) < previous_len {
            self.node_ids.shrink_to(self.node_ids.len());
        }
    }
}

const fn accesskit_role(role: AccessibilityRole) -> Role {
    match role {
        AccessibilityRole::Link => Role::Link,
        AccessibilityRole::Button => Role::Button,
        AccessibilityRole::Checkbox => Role::CheckBox,
        AccessibilityRole::Radio => Role::RadioButton,
        AccessibilityRole::Textbox => Role::TextInput,
        AccessibilityRole::Combobox => Role::ComboBox,
        AccessibilityRole::Listbox => Role::ListBox,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use accesskit::{ActionRequest, NodeId as AccessNodeId, Role, Toggled, TreeId};
    use acro_foundation::{Cursor, NodeId};
    use acro_geometry::{CornerMask, CornerRadius, Rect};
    use acro_interaction::{AccessibilityFocus, AccessibilitySnapshot, accessibility_snapshot};
    use acro_paint::{DisplayList, HitTestItem, LinkHitRegion, NO_CLIP_CONTEXT_ID, TextHitRegion};
    use acro_scene::Scene;
    use acro_text::{TextDirection, TextRange, TextResourcesBuilder};

    use super::{FIRST_PAGE_NODE_ID, MAX_ACTIVE_NODE_IDS, NativeAccessibilityTree};

    fn item_node(document: &acro_dom::Document, tag: &str, id: &str) -> NodeId {
        document
            .node_ids()
            .find(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case(tag)
                            && element.attributes.iter().any(|attribute| {
                                attribute.name.eq_ignore_ascii_case("id")
                                    && attribute.value.as_ref() == id
                            })
                )
            })
            .expect("fixture node exists")
    }

    fn box_hit(node: NodeId) -> HitTestItem {
        HitTestItem::Box {
            node,
            rect: Rect::new(0.0, 0.0, 20.0, 20.0),
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            border_radii: [CornerRadius::default(); 4],
            border_radius_corners: CornerMask::ALL,
            cursor: Cursor::Default,
            pointer_enabled: true,
        }
    }

    fn text_hit(node: NodeId, source: acro_text::TextResourceId, len: usize) -> TextHitRegion {
        let range = TextRange {
            start: 0,
            len: u32::try_from(len).unwrap(),
        };
        TextHitRegion {
            node,
            source,
            range,
            rendered_range: range,
            shaped_text: None,
            direction: TextDirection::LeftToRight,
            rect: Rect::new(0.0, 0.0, 32.0, 16.0),
            clip_rect: None,
            clip_context_id: NO_CLIP_CONTEXT_ID,
            cursor: Cursor::Default,
            selection_enabled: true,
            letter_spacing: 0.0,
            trailing_spacing: 0.0,
            collapsed_spacing: 0.0,
            leading_collapsed_spacing: 0.0,
        }
    }

    fn make_tree() -> (
        NativeAccessibilityTree,
        accesskit::TreeUpdate,
        acro_dom::Document,
        NodeId,
        NodeId,
        AccessibilitySnapshot,
    ) {
        let document = acro_html::parse(
            "<html><body><a id='go' href='/go'>Go</a><input id='text' type='text' value='Current value'><input id='agree' type='checkbox' checked disabled><button id='submit'>Send</button></body></html>",
        )
        .expect("fixture parses");
        let link = item_node(&document, "a", "go");
        let text_input = item_node(&document, "input", "text");
        let checkbox = item_node(&document, "input", "agree");
        let button = item_node(&document, "button", "submit");
        let link_text = document
            .children(link)
            .find(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Text(_))
                )
            })
            .expect("link has text");
        let button_text = document
            .children(button)
            .find(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(acro_dom::NodeKind::Text(_))
                )
            })
            .expect("button has text");
        let acro_dom::NodeKind::Text(text) = document.node(link_text).unwrap().kind() else {
            unreachable!("link text lookup returns text")
        };
        let acro_dom::NodeKind::Text(button_text_value) =
            document.node(button_text).unwrap().kind()
        else {
            unreachable!("button text lookup returns text")
        };
        let mut text_sources = TextResourcesBuilder::default();
        let link_source = text_sources.push(text).unwrap();
        let button_source = text_sources.push(button_text_value).unwrap();
        let scene = {
            let mut scene = Scene::default();
            scene.replace(&DisplayList {
                text_sources: text_sources.finish(),
                link_hit_regions: vec![LinkHitRegion {
                    target_node: link,
                    rect: Rect::new(0.0, 0.0, 32.0, 16.0),
                    clip_rect: None,
                    target: Arc::from("/go"),
                }],
                text_hit_regions: vec![
                    text_hit(link_text, link_source, text.len()),
                    text_hit(button_text, button_source, button_text_value.len()),
                ],
                hit_test_items: vec![box_hit(text_input), box_hit(checkbox), box_hit(button)],
                ..DisplayList::default()
            });
            scene
        };
        let snapshot = accessibility_snapshot(
            &scene,
            &document,
            Some(AccessibilityFocus::new(&scene, button)),
        );
        let mut tree = NativeAccessibilityTree::default();
        let update = tree.update(
            Some((1, snapshot.clone())),
            |_| Some(Rect::new(3.0, 5.0, 17.0, 11.0)),
            |_, _| true,
        );
        assert_eq!(update.nodes[0].1.role(), Role::RootWebArea);
        (tree, update, document, link, button, snapshot)
    }

    #[test]
    fn full_tree_preserves_supported_roles_states_names_and_focus() {
        let (tree, update, _document, link, button, _) = make_tree();
        let root = update
            .nodes
            .iter()
            .find(|(id, _)| *id == AccessNodeId(1))
            .unwrap();
        assert_eq!(root.1.children().len(), 4);
        let link_id = root.1.children()[0];
        let text_input_id = root.1.children()[1];
        let checkbox_id = root.1.children()[2];
        let button_id = root.1.children()[3];
        let link_node = update.nodes.iter().find(|(id, _)| *id == link_id).unwrap();
        assert_eq!(link_node.1.role(), Role::Link);
        assert_eq!(link_node.1.label(), Some("Go"));
        assert_eq!(
            link_node.1.bounds(),
            Some(accesskit::Rect::new(3.0, 5.0, 20.0, 16.0))
        );
        assert!(link_node.1.supports_action(accesskit::Action::Click));
        assert_eq!(link, tree.action_targets[&link_id].node);
        let text_input_node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == text_input_id)
            .unwrap();
        assert_eq!(text_input_node.1.role(), Role::TextInput);
        assert_eq!(text_input_node.1.value(), Some("Current value"));
        assert!(
            text_input_node
                .1
                .supports_action(accesskit::Action::SetValue)
        );
        let checkbox_node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == checkbox_id)
            .unwrap();
        assert_eq!(checkbox_node.1.role(), Role::CheckBox);
        assert!(checkbox_node.1.is_disabled());
        assert_eq!(checkbox_node.1.toggled(), Some(Toggled::True));
        assert!(!checkbox_node.1.supports_action(accesskit::Action::Click));
        let button_node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == button_id)
            .unwrap();
        assert_eq!(button_node.1.role(), Role::Button);
        assert_eq!(update.focus, button_id);
        assert_eq!(button, tree.action_targets[&button_id].node);
    }

    #[test]
    fn actions_are_limited_to_current_root_tree_supported_targets() {
        let (tree, _, _document, link, _, _) = make_tree();
        let link_id = tree
            .action_targets
            .iter()
            .find_map(|(id, target)| (target.node == link).then_some(*id))
            .unwrap();
        let request = ActionRequest {
            action: accesskit::Action::Click,
            target_tree: TreeId::ROOT,
            target_node: link_id,
            data: None,
        };
        assert_eq!(
            tree.action_target(&request),
            Some((link, accesskit::Action::Click))
        );
        let unsupported = ActionRequest {
            action: accesskit::Action::SetValue,
            ..request.clone()
        };
        assert_eq!(tree.action_target(&unsupported), None);

        let (text_input, text_input_id) = tree
            .action_targets
            .iter()
            .find_map(|(id, target)| target.can_set_value.then_some((target.node, *id)))
            .unwrap();
        let set_value = ActionRequest {
            action: accesskit::Action::SetValue,
            target_tree: TreeId::ROOT,
            target_node: text_input_id,
            data: Some(accesskit::ActionData::Value("updated".into())),
        };
        assert_eq!(
            tree.action_target(&set_value),
            Some((text_input, accesskit::Action::SetValue))
        );
    }

    #[test]
    fn actions_are_not_advertised_when_the_handler_cannot_perform_them() {
        let (mut tree, _, _document, link, _, snapshot) = make_tree();
        let update = tree.update(
            Some((1, snapshot)),
            |_| None,
            |_, action| action == accesskit::Action::Focus,
        );
        let link_id = update.nodes[0].1.children()[0];
        let link_node = update.nodes.iter().find(|(id, _)| *id == link_id).unwrap();
        assert!(link_node.1.supports_action(accesskit::Action::Focus));
        assert!(!link_node.1.supports_action(accesskit::Action::Click));
        let text_input_id = update.nodes[0].1.children()[1];
        let text_input_node = update
            .nodes
            .iter()
            .find(|(id, _)| *id == text_input_id)
            .unwrap();
        assert!(
            !text_input_node
                .1
                .supports_action(accesskit::Action::SetValue)
        );
        let request = ActionRequest {
            action: accesskit::Action::Click,
            target_tree: TreeId::ROOT,
            target_node: link_id,
            data: None,
        };
        assert_eq!(tree.action_target(&request), None);
        assert_eq!(tree.action_targets[&link_id].node, link);
    }

    #[test]
    fn document_generation_changes_never_reuse_accessibility_ids() {
        let mut tree = NativeAccessibilityTree::default();
        let document = acro_html::parse("<a id='go' href='/go'>Go</a>").unwrap();
        let link = item_node(&document, "a", "go");
        let scene = {
            let mut scene = Scene::default();
            scene.replace(&DisplayList {
                link_hit_regions: vec![LinkHitRegion {
                    target_node: link,
                    rect: Rect::new(0.0, 0.0, 32.0, 16.0),
                    clip_rect: None,
                    target: Arc::from("/go"),
                }],
                ..DisplayList::default()
            });
            scene
        };
        let first = tree.update(
            Some((1, accessibility_snapshot(&scene, &document, None))),
            |_| None,
            |_, _| true,
        );
        let first_id = first.nodes[1].0;
        let second = tree.update(
            Some((2, accessibility_snapshot(&scene, &document, None))),
            |_| None,
            |_, _| true,
        );
        let second_id = second.nodes[1].0;
        assert_ne!(first_id, second_id);
        assert!(!tree.action_targets.contains_key(&first_id));
        assert_eq!(second_id, AccessNodeId(3));
    }

    #[test]
    fn removed_nodes_free_id_slots_without_reusing_native_ids() {
        let mut tree = NativeAccessibilityTree::default();
        for index in 0..MAX_ACTIVE_NODE_IDS {
            let node = NodeId::from_index(index).unwrap();
            tree.node_ids
                .insert(node, AccessNodeId(FIRST_PAGE_NODE_ID + index as u64));
        }
        tree.next_node_id = Some(FIRST_PAGE_NODE_ID + MAX_ACTIVE_NODE_IDS as u64);
        let new_node = NodeId::from_index(MAX_ACTIVE_NODE_IDS + 1).unwrap();

        assert_eq!(tree.access_node_id(new_node), None);
        tree.retain_current_node_ids([new_node].into_iter());

        assert_eq!(tree.node_ids.len(), 0);
        assert_eq!(
            tree.access_node_id(new_node),
            Some(AccessNodeId(
                FIRST_PAGE_NODE_ID + MAX_ACTIVE_NODE_IDS as u64
            ))
        );
        assert_eq!(tree.node_ids.len(), 1);
    }
}
