use std::collections::{HashMap, HashSet};
use std::ops::Range;

use acro_dom::{Document, ElementData, NodeKind};
use acro_foundation::NodeId;
use acro_paint::HitTestItem;
use acro_scene::{Scene, SceneGeneration};

pub const MAX_ACCESSIBILITY_ITEMS: usize = 2_048;
pub const MAX_ACCESSIBILITY_NAME_BYTES: usize = 256 * 1024;
const MAX_ACCESSIBILITY_VALUE_BYTES: usize = 256 * 1024;

const MAX_SCENE_ITEMS_SCANNED: usize = 65_536;
const MAX_DOCUMENT_NODES_SCANNED: usize = 65_536;
const MAX_NAME_SOURCE_NODES_SCANNED: usize = 65_536;
const MAX_ACCESSIBILITY_NAME_BYTES_PER_ITEM: usize = 1_024;
const MAX_ACCESSIBILITY_VALUE_BYTES_PER_ITEM: usize = 8 * 1024;
const MAX_NAME_REFERENCE_DEPTH: usize = 64;
const GLOBAL_ARIA_ATTRIBUTES: [&str; 24] = [
    "aria-atomic",
    "aria-busy",
    "aria-braillelabel",
    "aria-brailleroledescription",
    "aria-controls",
    "aria-current",
    "aria-describedby",
    "aria-description",
    "aria-details",
    "aria-disabled",
    "aria-dropeffect",
    "aria-errormessage",
    "aria-flowto",
    "aria-grabbed",
    "aria-haspopup",
    "aria-hidden",
    "aria-invalid",
    "aria-keyshortcuts",
    "aria-label",
    "aria-labelledby",
    "aria-live",
    "aria-owns",
    "aria-relevant",
    "aria-roledescription",
];
const NON_ABSTRACT_WAI_ARIA_ROLES: &[&str] = &[
    "alert",
    "alertdialog",
    "application",
    "article",
    "banner",
    "blockquote",
    "button",
    "caption",
    "cell",
    "checkbox",
    "code",
    "columnheader",
    "combobox",
    "comment",
    "complementary",
    "contentinfo",
    "definition",
    "deletion",
    "dialog",
    "directory",
    "document",
    "emphasis",
    "feed",
    "figure",
    "form",
    "generic",
    "grid",
    "gridcell",
    "group",
    "heading",
    "img",
    "image",
    "insertion",
    "link",
    "list",
    "listbox",
    "listitem",
    "log",
    "main",
    "marquee",
    "mark",
    "math",
    "meter",
    "menu",
    "menubar",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "navigation",
    "none",
    "note",
    "option",
    "paragraph",
    "presentation",
    "progressbar",
    "radio",
    "radiogroup",
    "region",
    "row",
    "rowgroup",
    "rowheader",
    "scrollbar",
    "search",
    "searchbox",
    "sectionfooter",
    "sectionheader",
    "separator",
    "slider",
    "spinbutton",
    "status",
    "strong",
    "subscript",
    "suggestion",
    "superscript",
    "switch",
    "tab",
    "table",
    "tablist",
    "tabpanel",
    "term",
    "textbox",
    "time",
    "timer",
    "toolbar",
    "tooltip",
    "tree",
    "treegrid",
    "treeitem",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessibilityRole {
    Link,
    Button,
    Checkbox,
    Radio,
    Textbox,
    Combobox,
    Listbox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessibilityFocus {
    scene_generation: SceneGeneration,
    node: NodeId,
}

impl AccessibilityFocus {
    #[must_use]
    pub const fn new(scene: &Scene, node: NodeId) -> Self {
        Self {
            scene_generation: scene.generation(),
            node,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityItem {
    pub node: NodeId,
    pub role: AccessibilityRole,
    name: Option<Range<usize>>,
    value: Option<Range<usize>>,
    pub focused: bool,
    pub disabled: Option<bool>,
    pub checked: Option<bool>,
    pub selected_index: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilitySnapshot {
    scene_generation: SceneGeneration,
    document_revision: u64,
    items: Vec<AccessibilityItem>,
    names: String,
    values: String,
    truncated: bool,
    has_unsupported_name_reference: bool,
    has_unsupported_role_override: bool,
}

impl AccessibilitySnapshot {
    #[must_use]
    pub const fn scene_generation(&self) -> SceneGeneration {
        self.scene_generation
    }

    #[must_use]
    pub const fn document_revision(&self) -> u64 {
        self.document_revision
    }

    #[must_use]
    pub fn items(&self) -> &[AccessibilityItem] {
        &self.items
    }

    #[must_use]
    pub fn name(&self, item_index: usize) -> Option<&str> {
        let range = self.items.get(item_index)?.name.as_ref()?;
        self.names.get(range.clone())
    }

    #[must_use]
    pub fn value(&self, item_index: usize) -> Option<&str> {
        let range = self.items.get(item_index)?.value.as_ref()?;
        self.values.get(range.clone())
    }

    /// Returns whether a logical item, DOM-walk, name-storage, or value-storage limit was reached.
    #[must_use]
    pub const fn is_truncated(&self) -> bool {
        self.truncated
    }

    /// Returns whether name traversal exceeded the `aria-labelledby` reference-depth limit.
    #[must_use]
    pub const fn has_unsupported_name_reference(&self) -> bool {
        self.has_unsupported_name_reference
    }

    /// Returns whether an item with a role override outside this native subset was omitted.
    #[must_use]
    pub const fn has_unsupported_role_override(&self) -> bool {
        self.has_unsupported_role_override
    }
}

/// Builds an on-demand snapshot of scene-visible links and supported form controls.
///
/// The snapshot is generation-tagged and bounded. It is not constructed on the input-event path.
/// Name computation supports bounded `aria-labelledby` traversal, `aria-label`, associated
/// labels, visible descendant text, image `alt`, and embedded text/select values. It does not
/// implement the complete Accessible Name and Description algorithm.
#[must_use]
pub fn accessibility_snapshot(
    scene: &Scene,
    document: &Document,
    focus: Option<AccessibilityFocus>,
) -> AccessibilitySnapshot {
    let (document_order, mut truncated) = document_tree_order(document);
    let mut visible_links = HashSet::new();
    for region in scene
        .link_hit_regions()
        .iter()
        .take(MAX_SCENE_ITEMS_SCANNED)
    {
        insert_bounded(&mut visible_links, region.target_node, &mut truncated);
    }
    if scene.link_hit_regions().len() > MAX_SCENE_ITEMS_SCANNED {
        truncated = true;
    }

    let mut visible_controls = HashSet::new();
    for item in scene.hit_test_items().iter().take(MAX_SCENE_ITEMS_SCANNED) {
        if let HitTestItem::Box { node, .. } = item {
            insert_bounded(&mut visible_controls, *node, &mut truncated);
        }
    }
    if scene.hit_test_items().len() > MAX_SCENE_ITEMS_SCANNED {
        truncated = true;
    }

    let mut visible_text = HashSet::new();
    for region in scene
        .text_hit_regions()
        .iter()
        .take(MAX_SCENE_ITEMS_SCANNED)
    {
        insert_bounded(&mut visible_text, region.node, &mut truncated);
    }
    if scene.text_hit_regions().len() > MAX_SCENE_ITEMS_SCANNED {
        truncated = true;
    }

    let mut visible_images = HashSet::new();
    for region in scene
        .image_hit_regions()
        .iter()
        .take(MAX_SCENE_ITEMS_SCANNED)
    {
        insert_bounded(&mut visible_images, region.node, &mut truncated);
    }
    if scene.image_hit_regions().len() > MAX_SCENE_ITEMS_SCANNED {
        truncated = true;
    }

    let mut visible_name_nodes = HashSet::new();
    for visible_nodes in [
        &visible_links,
        &visible_controls,
        &visible_text,
        &visible_images,
    ] {
        for node in visible_nodes {
            insert_bounded(&mut visible_name_nodes, *node, &mut truncated);
        }
    }
    for node in document_order.iter().rev() {
        if visible_name_nodes.contains(node)
            && let Some(parent) = document.node(*node).and_then(|node| node.parent())
        {
            insert_bounded(&mut visible_name_nodes, parent, &mut truncated);
        }
    }

    let visible_control_roles = visible_controls
        .iter()
        .filter_map(|node| control_role(document, *node).map(|role| (*node, role)))
        .collect::<HashMap<_, _>>();
    let first_id_by_value = first_id_by_value(document, &document_order);
    let control_relations = control_relations(
        document,
        &document_order,
        &first_id_by_value,
        &visible_control_roles,
    );
    let hidden_nodes = hidden_nodes(document, &document_order);
    let mut snapshot = AccessibilitySnapshot {
        scene_generation: scene.generation(),
        document_revision: document.mutation_revision(),
        items: Vec::new(),
        names: String::new(),
        values: String::new(),
        truncated: truncated || control_relations.truncated,
        has_unsupported_name_reference: false,
        has_unsupported_role_override: false,
    };
    let mut scratch_name = String::new();
    let mut name_node_budget = MAX_NAME_SOURCE_NODES_SCANNED;
    let mut name_reference_path = Vec::with_capacity(MAX_NAME_REFERENCE_DEPTH);
    let mut name_reference_targets = HashSet::with_capacity(MAX_NAME_REFERENCE_DEPTH);
    let name_sources = NameSources {
        document,
        labels_by_control: &control_relations.labels_by_control,
        first_id_by_value: &first_id_by_value,
        visible_text: &visible_text,
        visible_images: &visible_images,
        visible_name_nodes: &visible_name_nodes,
        hidden_nodes: &hidden_nodes,
    };
    let focus = focus.filter(|focus| focus.scene_generation == scene.generation());
    let mut disabled_ancestor_budget = MAX_NAME_SOURCE_NODES_SCANNED;

    for node in document_order {
        if snapshot.items.len() >= MAX_ACCESSIBILITY_ITEMS {
            snapshot.truncated = true;
            break;
        }
        if hidden_nodes.contains(&node) {
            continue;
        }

        let role = if visible_links.contains(&node) {
            Some((AccessibilityRole::Link, None))
        } else if visible_controls.contains(&node) {
            visible_control_roles.get(&node).copied()
        } else {
            None
        };
        let Some((role, selected_index)) = role else {
            continue;
        };
        let role_override = match document.node(node).map(|node| node.kind()) {
            Some(NodeKind::Element(element)) => {
                attribute(element, "role").and_then(first_non_abstract_role_token)
            }
            _ => None,
        };
        let presentational_role = role_override.is_some_and(|value| {
            value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("presentation")
        });
        if let Some(role_override) = role_override
            && !presentational_role
            && !role_override.eq_ignore_ascii_case(accessibility_role_name(role))
        {
            snapshot.has_unsupported_role_override = true;
            continue;
        }

        let disabled = if matches!(role, AccessibilityRole::Link) {
            None
        } else {
            supported_control_disabled(
                document,
                node,
                &control_relations.first_legend_by_fieldset,
                &mut disabled_ancestor_budget,
            )
        };
        if disabled.is_none() && !matches!(role, AccessibilityRole::Link) {
            snapshot.truncated = true;
        }
        if presentational_role
            && let Some(NodeKind::Element(element)) = document.node(node).map(|node| node.kind())
        {
            let has_global_aria_property = has_global_aria_property(element);
            let is_focusable = matches!(role, AccessibilityRole::Link)
                || disabled != Some(true)
                || attribute(element, "tabindex").is_some();
            if !is_focusable && !has_global_aria_property {
                continue;
            }
        }

        scratch_name.clear();
        let name_complete = compute_accessible_name(
            &name_sources,
            node,
            role,
            &mut scratch_name,
            &mut name_node_budget,
            &mut name_reference_path,
            &mut name_reference_targets,
            &mut snapshot.has_unsupported_name_reference,
        );
        if !name_complete {
            snapshot.truncated = true;
            scratch_name.clear();
        }

        let name = if scratch_name.is_empty() {
            None
        } else {
            let remaining = MAX_ACCESSIBILITY_NAME_BYTES.saturating_sub(snapshot.names.len());
            if scratch_name.len() > remaining {
                snapshot.truncated = true;
                None
            } else {
                let start = snapshot.names.len();
                snapshot.names.push_str(&scratch_name);
                Some(start..snapshot.names.len())
            }
        };

        let value = if role == AccessibilityRole::Textbox {
            document.text_input_value_cow(node).and_then(|value| {
                let remaining = MAX_ACCESSIBILITY_VALUE_BYTES.saturating_sub(snapshot.values.len());
                if value.len() > MAX_ACCESSIBILITY_VALUE_BYTES_PER_ITEM || value.len() > remaining {
                    snapshot.truncated = true;
                    None
                } else {
                    let start = snapshot.values.len();
                    snapshot.values.push_str(&value);
                    Some(start..snapshot.values.len())
                }
            })
        } else {
            None
        };

        snapshot.items.push(AccessibilityItem {
            node,
            role,
            name,
            value,
            focused: focus.is_some_and(|focus| focus.node == node),
            disabled,
            checked: document.input_checkedness(node),
            selected_index,
        });
    }

    snapshot
}

const fn accessibility_role_name(role: AccessibilityRole) -> &'static str {
    match role {
        AccessibilityRole::Link => "link",
        AccessibilityRole::Button => "button",
        AccessibilityRole::Checkbox => "checkbox",
        AccessibilityRole::Radio => "radio",
        AccessibilityRole::Textbox => "textbox",
        AccessibilityRole::Combobox => "combobox",
        AccessibilityRole::Listbox => "listbox",
    }
}

fn first_non_abstract_role_token(value: &str) -> Option<&str> {
    value.split_ascii_whitespace().find(|token| {
        NON_ABSTRACT_WAI_ARIA_ROLES
            .iter()
            .any(|role| token.eq_ignore_ascii_case(role))
    })
}

fn insert_bounded(set: &mut HashSet<NodeId>, node: NodeId, truncated: &mut bool) {
    if set.contains(&node) {
        return;
    }
    if set.len() == MAX_ACCESSIBILITY_ITEMS {
        *truncated = true;
        return;
    }
    set.insert(node);
}

fn document_tree_order(document: &Document) -> (Vec<NodeId>, bool) {
    let Some(root) = document.node_ids().find(|node| {
        matches!(
            document.node(*node).map(|node| node.kind()),
            Some(NodeKind::Document)
        )
    }) else {
        return (Vec::new(), false);
    };
    let mut nodes = Vec::new();
    let mut current = Some(root);
    while let Some(node) = current {
        if nodes.len() == MAX_DOCUMENT_NODES_SCANNED {
            return (nodes, true);
        }
        nodes.push(node);
        current = next_node_in_tree(document, node, root);
    }
    (nodes, false)
}

fn next_node_in_tree(document: &Document, node: NodeId, root: NodeId) -> Option<NodeId> {
    if let Some(child) = document.node(node)?.first_child() {
        return Some(child);
    }
    let mut current = node;
    while current != root {
        let current_node = document.node(current)?;
        if let Some(sibling) = current_node.next_sibling() {
            return Some(sibling);
        }
        current = current_node.parent()?;
    }
    None
}

fn first_id_by_value<'a>(
    document: &'a Document,
    document_order: &[NodeId],
) -> HashMap<&'a str, NodeId> {
    let mut ids = HashMap::new();
    for node in document_order {
        let Some(NodeKind::Element(element)) = document.node(*node).map(|node| node.kind()) else {
            continue;
        };
        if let Some(id) = attribute(element, "id") {
            ids.entry(id).or_insert(*node);
        }
    }
    ids
}

struct ControlRelations {
    labels_by_control: HashMap<NodeId, Vec<NodeId>>,
    first_legend_by_fieldset: HashMap<NodeId, Option<NodeId>>,
    truncated: bool,
}

fn control_relations(
    document: &Document,
    document_order: &[NodeId],
    first_id_by_value: &HashMap<&str, NodeId>,
    visible_control_roles: &HashMap<NodeId, (AccessibilityRole, Option<i32>)>,
) -> ControlRelations {
    let mut labels_by_control: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for label in document_order {
        let Some(NodeKind::Element(element)) = document.node(*label).map(|node| node.kind()) else {
            continue;
        };
        if !element.tag_name.eq_ignore_ascii_case("label") {
            continue;
        }
        let Some(control_id) = attribute(element, "for").and_then(|id| first_id_by_value.get(id))
        else {
            continue;
        };
        if visible_control_roles.contains_key(control_id) {
            labels_by_control
                .entry(*control_id)
                .or_default()
                .push(*label);
        }
    }

    let label_order = document_order
        .iter()
        .enumerate()
        .map(|(order, node)| (*node, order))
        .collect::<HashMap<_, _>>();
    let mut ancestor_budget = MAX_NAME_SOURCE_NODES_SCANNED;
    let mut truncated = false;
    for control in visible_control_roles.keys() {
        let mut parent = document.node(*control).and_then(|node| node.parent());
        while let Some(parent_id) = parent {
            if ancestor_budget == 0 {
                truncated = true;
                break;
            }
            ancestor_budget -= 1;
            let parent_node = document.node(parent_id);
            if matches!(
                parent_node.map(|node| node.kind()),
                Some(NodeKind::Element(element))
                    if element.tag_name.eq_ignore_ascii_case("label")
            ) {
                let labels = labels_by_control.entry(*control).or_default();
                if !labels.contains(&parent_id) {
                    labels.push(parent_id);
                }
                break;
            }
            parent = parent_node.and_then(|node| node.parent());
        }
        if truncated {
            break;
        }
    }
    for labels in labels_by_control.values_mut() {
        labels.sort_unstable_by_key(|label| label_order.get(label).copied().unwrap_or(usize::MAX));
    }

    let mut first_legend_by_fieldset = HashMap::new();
    for node in document_order {
        let Some(NodeKind::Element(element)) = document.node(*node).map(|node| node.kind()) else {
            continue;
        };
        if !element.tag_name.eq_ignore_ascii_case("fieldset")
            || attribute(element, "disabled").is_none()
        {
            continue;
        }
        let first_legend = document.children(*node).find(|child| {
            matches!(
                document.node(*child).map(|node| node.kind()),
                Some(NodeKind::Element(child_element))
                    if child_element.tag_name.eq_ignore_ascii_case("legend")
            )
        });
        first_legend_by_fieldset.insert(*node, first_legend);
    }
    ControlRelations {
        labels_by_control,
        first_legend_by_fieldset,
        truncated,
    }
}

fn hidden_nodes(document: &Document, document_order: &[NodeId]) -> HashSet<NodeId> {
    let mut hidden = HashSet::with_capacity(document_order.len().min(MAX_DOCUMENT_NODES_SCANNED));
    for node in document_order.iter().take(MAX_DOCUMENT_NODES_SCANNED) {
        let parent_hidden = document
            .node(*node)
            .and_then(|node| node.parent())
            .is_some_and(|parent| hidden.contains(&parent));
        let self_hidden = matches!(
            document.node(*node).map(|node| node.kind()),
            Some(NodeKind::Element(element))
                if attribute(element, "hidden").is_some()
                    || attribute(element, "aria-hidden")
                        .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
                    || element.tag_name.eq_ignore_ascii_case("script")
                    || element.tag_name.eq_ignore_ascii_case("style")
        );
        if parent_hidden || self_hidden {
            hidden.insert(*node);
        }
    }
    hidden
}

fn control_role(document: &Document, node: NodeId) -> Option<(AccessibilityRole, Option<i32>)> {
    let NodeKind::Element(element) = document.node(node)?.kind() else {
        return None;
    };
    if element.tag_name.eq_ignore_ascii_case("a") {
        return None;
    }
    if element.tag_name.eq_ignore_ascii_case("button") {
        return Some((AccessibilityRole::Button, None));
    }
    if element.tag_name.eq_ignore_ascii_case("textarea") {
        return Some((AccessibilityRole::Textbox, None));
    }
    if element.tag_name.eq_ignore_ascii_case("select") {
        let is_listbox = document.select_is_listbox(node)?;
        let selected_index = document.select_selected_index(node)?;
        let role = if is_listbox {
            AccessibilityRole::Listbox
        } else {
            AccessibilityRole::Combobox
        };
        return Some((role, Some(selected_index)));
    }
    if !element.tag_name.eq_ignore_ascii_case("input") {
        return None;
    }
    match attribute(element, "type").unwrap_or("text") {
        value if value.eq_ignore_ascii_case("checkbox") => {
            Some((AccessibilityRole::Checkbox, None))
        }
        value if value.eq_ignore_ascii_case("radio") => Some((AccessibilityRole::Radio, None)),
        value
            if value.eq_ignore_ascii_case("button")
                || value.eq_ignore_ascii_case("submit")
                || value.eq_ignore_ascii_case("reset") =>
        {
            Some((AccessibilityRole::Button, None))
        }
        _ => document
            .text_input_value_cow(node)
            .map(|_| (AccessibilityRole::Textbox, None)),
    }
}

fn supported_control_disabled(
    document: &Document,
    node: NodeId,
    first_legend_by_fieldset: &HashMap<NodeId, Option<NodeId>>,
    ancestor_budget: &mut usize,
) -> Option<bool> {
    let NodeKind::Element(element) = document.node(node)?.kind() else {
        return None;
    };
    if attribute(element, "disabled").is_some() {
        return Some(true);
    }

    let mut child = node;
    let mut parent = document.node(node)?.parent();
    while let Some(parent_id) = parent {
        if *ancestor_budget == 0 {
            return None;
        }
        *ancestor_budget -= 1;
        if let Some(first_legend) = first_legend_by_fieldset.get(&parent_id)
            && *first_legend != Some(child)
        {
            return Some(true);
        }
        child = parent_id;
        parent = document.node(parent_id)?.parent();
    }
    Some(false)
}

struct NameSources<'a> {
    document: &'a Document,
    labels_by_control: &'a HashMap<NodeId, Vec<NodeId>>,
    first_id_by_value: &'a HashMap<&'a str, NodeId>,
    visible_text: &'a HashSet<NodeId>,
    visible_images: &'a HashSet<NodeId>,
    visible_name_nodes: &'a HashSet<NodeId>,
    hidden_nodes: &'a HashSet<NodeId>,
}

#[allow(clippy::too_many_arguments)]
fn compute_accessible_name(
    sources: &NameSources<'_>,
    node: NodeId,
    role: AccessibilityRole,
    output: &mut String,
    node_budget: &mut usize,
    reference_path: &mut Vec<NodeId>,
    reference_targets: &mut HashSet<NodeId>,
    has_unsupported_name_reference: &mut bool,
) -> bool {
    reference_path.clear();
    reference_targets.clear();
    append_accessible_node_name(
        sources,
        node,
        Some(role),
        false,
        false,
        output,
        node_budget,
        reference_path,
        reference_targets,
        has_unsupported_name_reference,
    )
}

#[allow(clippy::too_many_arguments)]
fn append_accessible_node_name(
    sources: &NameSources<'_>,
    node: NodeId,
    role: Option<AccessibilityRole>,
    include_hidden_subtree: bool,
    is_reference_target: bool,
    output: &mut String,
    node_budget: &mut usize,
    reference_path: &mut Vec<NodeId>,
    reference_targets: &mut HashSet<NodeId>,
    has_unsupported_name_reference: &mut bool,
) -> bool {
    let initial_len = output.len();
    let Some(current_node) = sources.document.node(node) else {
        return true;
    };
    let NodeKind::Element(element) = current_node.kind() else {
        if let NodeKind::Text(text) = current_node.kind()
            && (include_hidden_subtree || sources.visible_text.contains(&node))
        {
            return append_flat_text(output, text, !output.is_empty());
        }
        return true;
    };

    if !reference_path.contains(&node)
        && let Some(labelled_by) = attribute(element, "aria-labelledby")
        && labelled_by
            .split_ascii_whitespace()
            .any(|id| sources.first_id_by_value.contains_key(id))
    {
        if reference_path.len() >= MAX_NAME_REFERENCE_DEPTH {
            *has_unsupported_name_reference = true;
            return false;
        }
        reference_path.push(node);
        let mut has_valid_reference = false;
        for id in labelled_by.split_ascii_whitespace() {
            if *node_budget == 0 {
                reference_path.pop();
                return false;
            }
            *node_budget -= 1;
            let Some(referenced_node) = sources.first_id_by_value.get(id).copied() else {
                continue;
            };
            has_valid_reference = true;
            if !reference_targets.insert(referenced_node) {
                continue;
            }
            if *node_budget == 0 {
                reference_path.pop();
                return false;
            }
            *node_budget -= 1;
            if !append_accessible_node_name(
                sources,
                referenced_node,
                None,
                sources.hidden_nodes.contains(&referenced_node),
                true,
                output,
                node_budget,
                reference_path,
                reference_targets,
                has_unsupported_name_reference,
            ) {
                reference_path.pop();
                return false;
            }
        }
        reference_path.pop();
        if has_valid_reference && output.len() > initial_len {
            return true;
        }
        output.truncate(initial_len);
    }

    let effective_role =
        role.or_else(|| control_role(sources.document, node).map(|(role, _)| role));
    if is_reference_target {
        match effective_role {
            Some(AccessibilityRole::Textbox) => {
                if let Some(value) = sources.document.text_input_value_cow(node)
                    && !append_flat_text(output, &value, !output.is_empty())
                {
                    return false;
                }
                return true;
            }
            Some(AccessibilityRole::Combobox | AccessibilityRole::Listbox) => {
                if let Some(option) = sources.document.select_selected_option(node)
                    && let Some(label) = sources.document.option_label_with_max_bytes(
                        option,
                        MAX_ACCESSIBILITY_NAME_BYTES_PER_ITEM.saturating_add(1),
                    )
                    && !append_flat_text(output, &label, !output.is_empty())
                {
                    return false;
                }
                return true;
            }
            _ => {}
        }
    }

    if let Some(label) = attribute(element, "aria-label")
        && !label.trim().is_empty()
    {
        return append_flat_text(output, label, !output.is_empty());
    }

    if let Some(labels) = sources.labels_by_control.get(&node) {
        for label in labels {
            if sources.hidden_nodes.contains(label) {
                continue;
            }
            if !append_visible_subtree_name(
                sources,
                *label,
                output,
                node_budget,
                reference_path,
                reference_targets,
                has_unsupported_name_reference,
            ) {
                return false;
            }
        }
        if output.len() > initial_len {
            return true;
        }
    }

    if effective_role == Some(AccessibilityRole::Button)
        && element.tag_name.eq_ignore_ascii_case("input")
    {
        if let Some(value) = attribute(element, "value")
            && !append_flat_text(output, value, !output.is_empty())
        {
            return false;
        }
        if output.len() > initial_len {
            return true;
        }
    }

    if element.tag_name.eq_ignore_ascii_case("img")
        && (is_reference_target || sources.visible_images.contains(&node))
        && let Some(alt) = attribute(element, "alt")
    {
        if !append_flat_text(output, alt, !output.is_empty()) {
            return false;
        }
        if output.len() > initial_len {
            return true;
        }
    }

    if is_reference_target
        || matches!(
            effective_role,
            Some(AccessibilityRole::Link | AccessibilityRole::Button)
        )
    {
        let complete = if include_hidden_subtree {
            append_hidden_subtree_name(
                sources,
                node,
                output,
                node_budget,
                reference_path,
                reference_targets,
                has_unsupported_name_reference,
            )
        } else {
            append_visible_subtree_name(
                sources,
                node,
                output,
                node_budget,
                reference_path,
                reference_targets,
                has_unsupported_name_reference,
            )
        };
        if !complete {
            return false;
        }
        if output.len() > initial_len {
            return true;
        }
    }

    if let Some(title) = attribute(element, "title")
        && !title.trim().is_empty()
    {
        return append_flat_text(output, title, !output.is_empty());
    }
    true
}

fn append_visible_subtree_name(
    sources: &NameSources<'_>,
    root: NodeId,
    output: &mut String,
    node_budget: &mut usize,
    reference_path: &mut Vec<NodeId>,
    reference_targets: &mut HashSet<NodeId>,
    has_unsupported_name_reference: &mut bool,
) -> bool {
    append_subtree_name(
        sources,
        root,
        false,
        output,
        node_budget,
        reference_path,
        reference_targets,
        has_unsupported_name_reference,
    )
}

#[allow(clippy::too_many_arguments)]
fn append_hidden_subtree_name(
    sources: &NameSources<'_>,
    root: NodeId,
    output: &mut String,
    node_budget: &mut usize,
    reference_path: &mut Vec<NodeId>,
    reference_targets: &mut HashSet<NodeId>,
    has_unsupported_name_reference: &mut bool,
) -> bool {
    append_subtree_name(
        sources,
        root,
        true,
        output,
        node_budget,
        reference_path,
        reference_targets,
        has_unsupported_name_reference,
    )
}

#[allow(clippy::too_many_arguments)]
fn append_subtree_name(
    sources: &NameSources<'_>,
    root: NodeId,
    include_hidden_subtree: bool,
    output: &mut String,
    node_budget: &mut usize,
    reference_path: &mut Vec<NodeId>,
    reference_targets: &mut HashSet<NodeId>,
    has_unsupported_name_reference: &mut bool,
) -> bool {
    let mut current = sources
        .document
        .node(root)
        .and_then(|node| node.first_child());
    while let Some(node) = current {
        if *node_budget == 0 {
            return false;
        }
        *node_budget -= 1;
        let Some(current_node) = sources.document.node(node) else {
            return false;
        };
        match current_node.kind() {
            NodeKind::Text(text) => {
                if (include_hidden_subtree || sources.visible_text.contains(&node))
                    && !append_flat_text(output, text, true)
                {
                    return false;
                }
                current = next_node_in_subtree(sources.document, node, root);
            }
            NodeKind::Element(element) => {
                let hidden = sources.hidden_nodes.contains(&node);
                let unsupported_subtree = element.tag_name.eq_ignore_ascii_case("script")
                    || element.tag_name.eq_ignore_ascii_case("style");
                if unsupported_subtree || (hidden && !include_hidden_subtree) {
                    current = next_node_in_subtree(sources.document, node, root);
                    continue;
                }

                if !include_hidden_subtree && !sources.visible_name_nodes.contains(&node) {
                    current = next_node_in_subtree(sources.document, node, root);
                    continue;
                }

                if element_has_name_computation_override(sources, node, element) {
                    if !append_accessible_node_name(
                        sources,
                        node,
                        None,
                        include_hidden_subtree,
                        true,
                        output,
                        node_budget,
                        reference_path,
                        reference_targets,
                        has_unsupported_name_reference,
                    ) {
                        return false;
                    }
                    current = next_node_in_subtree(sources.document, node, root);
                    continue;
                }

                current = current_node
                    .first_child()
                    .or_else(|| next_node_in_subtree(sources.document, node, root));
            }
            NodeKind::Document => {
                current = if current_node.first_child().is_some() {
                    current_node.first_child()
                } else {
                    next_node_in_subtree(sources.document, node, root)
                };
            }
        }
    }
    true
}

fn element_has_name_computation_override(
    sources: &NameSources<'_>,
    node: NodeId,
    element: &ElementData,
) -> bool {
    attribute(element, "aria-labelledby").is_some_and(|labelled_by| {
        labelled_by
            .split_ascii_whitespace()
            .any(|id| sources.first_id_by_value.contains_key(id))
    }) || attribute(element, "aria-label").is_some_and(|label| !label.trim().is_empty())
        || (element.tag_name.eq_ignore_ascii_case("img") && attribute(element, "alt").is_some())
        || matches!(
            control_role(sources.document, node).map(|(role, _)| role),
            Some(
                AccessibilityRole::Button
                    | AccessibilityRole::Textbox
                    | AccessibilityRole::Combobox
                    | AccessibilityRole::Listbox
            )
        )
        || attribute(element, "title").is_some_and(|title| !title.trim().is_empty())
}

fn next_node_in_subtree(document: &Document, node: NodeId, root: NodeId) -> Option<NodeId> {
    let mut current = node;
    while current != root {
        let current_node = document.node(current)?;
        if let Some(sibling) = current_node.next_sibling() {
            return Some(sibling);
        }
        current = current_node.parent()?;
    }
    None
}

fn append_flat_text(output: &mut String, source: &str, separate: bool) -> bool {
    let mut pending_space = separate && !output.is_empty();
    for character in source.chars() {
        if character.is_ascii_whitespace() {
            pending_space = !output.is_empty();
            continue;
        }
        let next_bytes = output
            .len()
            .saturating_add(usize::from(pending_space))
            .saturating_add(character.len_utf8());
        if next_bytes > MAX_ACCESSIBILITY_NAME_BYTES_PER_ITEM {
            return false;
        }
        if pending_space {
            output.push(' ');
        }
        output.push(character);
        pending_space = false;
    }
    true
}

fn attribute<'a>(element: &'a ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_ref())
}

fn has_global_aria_property(element: &ElementData) -> bool {
    element.attributes.iter().any(|attribute| {
        GLOBAL_ARIA_ATTRIBUTES
            .iter()
            .any(|name| attribute.name.eq_ignore_ascii_case(name))
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use acro_dom::{Document, NodeKind};
    use acro_foundation::{Cursor, NodeId};
    use acro_geometry::{CornerMask, CornerRadius, Rect};
    use acro_paint::{DisplayList, HitTestItem, LinkHitRegion, NO_CLIP_CONTEXT_ID, TextHitRegion};
    use acro_scene::Scene;
    use acro_text::{TextDirection, TextRange, TextResourcesBuilder};

    use super::{
        AccessibilityFocus, AccessibilityRole, AccessibilitySnapshot, MAX_ACCESSIBILITY_ITEMS,
        MAX_NAME_REFERENCE_DEPTH, accessibility_snapshot,
    };

    fn element(document: &Document, tag: &str, id: &str) -> NodeId {
        document
            .node_ids()
            .find(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case(tag)
                            && element.attributes.iter().any(|attribute| {
                                attribute.name.eq_ignore_ascii_case("id")
                                    && attribute.value.as_ref() == id
                            })
                )
            })
            .expect("fixture element exists")
    }

    fn direct_text(document: &Document, parent: NodeId) -> NodeId {
        document
            .children(parent)
            .find(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(NodeKind::Text(_))
                )
            })
            .expect("fixture has direct text")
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
            rect: Rect::new(0.0, 0.0, 100.0, 16.0),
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

    fn element_with_id(document: &Document, id: &str) -> NodeId {
        document
            .node_ids()
            .find(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.attributes.iter().any(|attribute| {
                            attribute.name.eq_ignore_ascii_case("id")
                                && attribute.value.as_ref() == id
                        })
                )
            })
            .expect("fixture element exists")
    }

    fn name_snapshot(
        document: &Document,
        link_ids: &[&str],
        visible_text_ids: &[&str],
    ) -> AccessibilitySnapshot {
        let link_hit_regions = link_ids
            .iter()
            .map(|id| LinkHitRegion {
                target_node: element(document, "a", id),
                rect: Rect::new(0.0, 0.0, 100.0, 16.0),
                clip_rect: None,
                target: Arc::from("/link"),
            })
            .collect();
        let mut text_sources = TextResourcesBuilder::default();
        let text_hit_regions = visible_text_ids
            .iter()
            .map(|id| {
                let text_node = direct_text(document, element_with_id(document, id));
                let NodeKind::Text(text) = document.node(text_node).unwrap().kind() else {
                    unreachable!("direct text lookup returns a text node")
                };
                let source = text_sources.push(text).unwrap();
                text_hit(text_node, source, text.len())
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            text_sources: text_sources.finish(),
            link_hit_regions,
            text_hit_regions,
            ..DisplayList::default()
        });
        accessibility_snapshot(&scene, document, None)
    }

    fn name_for_node(snapshot: &AccessibilitySnapshot, node: NodeId) -> Option<&str> {
        snapshot
            .items()
            .iter()
            .position(|item| item.node == node)
            .and_then(|index| snapshot.name(index))
    }

    #[test]
    fn snapshot_exposes_visible_link_and_control_roles_names_and_states() {
        let document = acro_html::parse(
            "<html><body><a id='link' href='/go' aria-label='Action link'>Visible link</a><a id='referenced' href='/ref' aria-labelledby='source' aria-label='Ignored fallback'>Visible reference</a><a id='unsupported-role' href='/button' role='button link'>Unsupported override</a><a id='hidden' href='/hidden' aria-hidden='true'>Hidden</a><span id='source'>Referenced name</span><label id='agree-label' for='agree'>Accept policy</label><input id='agree' type='checkbox' checked disabled><button id='continue'>Continue</button><select id='city' aria-label='City'><option>Tokyo</option><option selected>Osaka</option></select></body></html>",
        )
        .unwrap();
        let link = element(&document, "a", "link");
        let referenced_link = element(&document, "a", "referenced");
        let unsupported_role_link = element(&document, "a", "unsupported-role");
        let hidden_link = element(&document, "a", "hidden");
        let checkbox = element(&document, "input", "agree");
        let button = element(&document, "button", "continue");
        let select = element(&document, "select", "city");
        let link_text = direct_text(&document, link);
        let referenced_text = direct_text(&document, referenced_link);
        let label = element(&document, "label", "agree-label");
        let label_text = direct_text(&document, label);
        let button_text = direct_text(&document, button);
        let referenced_name_text = direct_text(&document, element(&document, "span", "source"));

        let mut sources = TextResourcesBuilder::default();
        let link_source = sources.push("Visible link").unwrap();
        let referenced_source = sources.push("Visible reference").unwrap();
        let label_source = sources.push("Accept policy").unwrap();
        let button_source = sources.push("Continue").unwrap();
        let referenced_name_source = sources.push("Referenced name").unwrap();
        let display = DisplayList {
            text_sources: sources.finish(),
            link_hit_regions: vec![
                LinkHitRegion {
                    target_node: link,
                    rect: Rect::new(0.0, 0.0, 100.0, 16.0),
                    clip_rect: None,
                    target: Arc::from("/go"),
                },
                LinkHitRegion {
                    target_node: referenced_link,
                    rect: Rect::new(0.0, 20.0, 100.0, 16.0),
                    clip_rect: None,
                    target: Arc::from("/ref"),
                },
                LinkHitRegion {
                    target_node: unsupported_role_link,
                    rect: Rect::new(0.0, 40.0, 100.0, 16.0),
                    clip_rect: None,
                    target: Arc::from("/button"),
                },
                LinkHitRegion {
                    target_node: hidden_link,
                    rect: Rect::new(0.0, 60.0, 100.0, 16.0),
                    clip_rect: None,
                    target: Arc::from("/hidden"),
                },
            ],
            text_hit_regions: vec![
                text_hit(link_text, link_source, "Visible link".len()),
                text_hit(
                    referenced_text,
                    referenced_source,
                    "Visible reference".len(),
                ),
                text_hit(label_text, label_source, "Accept policy".len()),
                text_hit(button_text, button_source, "Continue".len()),
                text_hit(
                    referenced_name_text,
                    referenced_name_source,
                    "Referenced name".len(),
                ),
            ],
            hit_test_items: vec![
                HitTestItem::Text {
                    region_index: 0,
                    link_region_index: Some(0),
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Text {
                    region_index: 1,
                    link_region_index: Some(1),
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                HitTestItem::Text {
                    region_index: 2,
                    link_region_index: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                box_hit(checkbox),
                HitTestItem::Text {
                    region_index: 3,
                    link_region_index: None,
                    clip_context_id: NO_CLIP_CONTEXT_ID,
                    pointer_enabled: true,
                },
                box_hit(button),
                box_hit(select),
            ],
            ..DisplayList::default()
        };
        let mut scene = Scene::default();
        scene.replace(&display);

        let focus = AccessibilityFocus::new(&scene, checkbox);
        let snapshot = accessibility_snapshot(&scene, &document, Some(focus));
        assert_eq!(snapshot.scene_generation(), scene.generation());
        assert_eq!(snapshot.document_revision(), document.mutation_revision());
        assert_eq!(snapshot.items().len(), 5);
        assert_eq!(snapshot.items()[0].role, AccessibilityRole::Link);
        assert_eq!(snapshot.name(0), Some("Action link"));
        assert_eq!(snapshot.items()[1].role, AccessibilityRole::Link);
        assert_eq!(snapshot.name(1), Some("Referenced name"));
        assert!(!snapshot.has_unsupported_name_reference());
        assert!(snapshot.has_unsupported_role_override());
        assert_eq!(snapshot.items()[2].role, AccessibilityRole::Checkbox);
        assert_eq!(snapshot.name(2), Some("Accept policy"));
        assert_eq!(snapshot.items()[2].checked, Some(true));
        assert_eq!(snapshot.items()[2].disabled, Some(true));
        assert!(snapshot.items()[2].focused);
        assert_eq!(snapshot.items()[3].role, AccessibilityRole::Button);
        assert_eq!(snapshot.name(3), Some("Continue"));
        assert_eq!(snapshot.items()[4].role, AccessibilityRole::Combobox);
        assert_eq!(snapshot.name(4), Some("City"));
        assert_eq!(snapshot.items()[4].selected_index, Some(1));
        assert!(!snapshot.is_truncated());

        scene.replace(&display);
        let stale_focus = accessibility_snapshot(&scene, &document, Some(focus));
        assert!(stale_focus.items().iter().all(|item| !item.focused));
    }

    #[test]
    fn visible_text_controls_expose_bounded_live_values() {
        let mut document = acro_html::parse(
            "<html><body><input id='single-line' value='default'><textarea id='multiline'>default area</textarea><input id='large'></body></html>",
        )
        .unwrap();
        let single_line = element(&document, "input", "single-line");
        let multiline = element(&document, "textarea", "multiline");
        let large = element(&document, "input", "large");
        document
            .set_text_input_value(single_line, "current input")
            .unwrap();
        document
            .set_text_input_value(multiline, "current area\nsecond line")
            .unwrap();
        document
            .set_text_input_value(
                large,
                &"x".repeat(super::MAX_ACCESSIBILITY_VALUE_BYTES_PER_ITEM + 1),
            )
            .unwrap();

        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            hit_test_items: vec![box_hit(single_line), box_hit(multiline), box_hit(large)],
            ..DisplayList::default()
        });
        let snapshot = accessibility_snapshot(&scene, &document, None);

        assert_eq!(snapshot.items().len(), 3);
        assert_eq!(snapshot.value(0), Some("current input"));
        assert_eq!(snapshot.value(1), Some("current area\nsecond line"));
        assert_eq!(snapshot.value(2), None);
        assert!(snapshot.is_truncated());
    }

    #[test]
    fn labelledby_traversal_preserves_order_cycles_hidden_targets_and_self_labels() {
        let document = acro_html::parse(
            "<html><body><a id='ordered' href='/ordered' aria-labelledby='second first second'>Fallback order</a><span id='first'>First</span><span id='second'>Second</span><a id='cycle-a' href='/cycle' aria-labelledby='cycle-b'>Cycle A</a><span id='cycle-b' aria-labelledby='cycle-a'>Cycle B</span><a id='hidden-reference' href='/hidden' aria-labelledby='hidden-source' aria-label='Ignored fallback'>Visible fallback</a><span id='hidden-source' hidden><span hidden>Hidden </span><span hidden aria-labelledby='empty-hidden-label'><span hidden>fallback</span></span>label</span><span id='empty-hidden-label' hidden></span><a id='self-reference' href='/self' aria-label='Delete' aria-labelledby='self-reference filename'>Fallback self</a><span id='filename'>report.pdf</span><a id='empty-reference' href='/empty' aria-labelledby='empty-source' aria-label='Empty fallback'>Visible empty</a><span id='empty-source'></span><a id='unresolved-reference' href='/unresolved' aria-labelledby='missing-source' aria-label='Unresolved fallback'>Visible unresolved</a></body></html>",
        )
        .unwrap();
        let snapshot = name_snapshot(
            &document,
            &[
                "ordered",
                "cycle-a",
                "hidden-reference",
                "self-reference",
                "empty-reference",
                "unresolved-reference",
            ],
            &["first", "second", "cycle-a", "cycle-b", "filename"],
        );

        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "ordered")),
            Some("Second First")
        );
        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "cycle-a")),
            Some("Cycle A")
        );
        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "hidden-reference")),
            Some("Hidden fallback label")
        );
        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "self-reference")),
            Some("Delete report.pdf")
        );
        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "empty-reference")),
            Some("Empty fallback")
        );
        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "unresolved-reference")),
            Some("Unresolved fallback")
        );
        assert!(!snapshot.has_unsupported_name_reference());
        assert!(!snapshot.is_truncated());
    }

    #[test]
    fn labelledby_descendants_use_aria_names_and_embedded_control_values() {
        let mut document = acro_html::parse(
            "<html><body><a id='nested' href='/nested' aria-labelledby='parent-name'>Fallback</a><span id='parent-name'><span id='override' aria-label='Accessible override'>Visible copy</span><span id='child-reference' aria-labelledby='child-name'>Visible fallback</span></span><span id='child-name'>Referenced child</span><a id='controls' href='/controls' aria-labelledby='editable choice'>Fallback controls</a><input id='editable' value='initial'><select id='choice'><option>First option</option><option selected label='Chosen option' value='second'>Second option</option></select></body></html>",
        )
        .unwrap();
        let input = element(&document, "input", "editable");
        let select = element(&document, "select", "choice");
        assert_eq!(
            document.set_text_input_value(input, "Current value"),
            Ok(true)
        );
        assert_eq!(document.set_select_selected_index(select, 1), Ok(true));

        let snapshot = name_snapshot(
            &document,
            &["nested", "controls"],
            &["override", "child-reference", "child-name"],
        );

        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "nested")),
            Some("Accessible override Referenced child")
        );
        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "controls")),
            Some("Current value Chosen option")
        );
        assert!(!snapshot.is_truncated());
    }

    #[test]
    fn labelledby_targets_are_deduplicated_across_nested_traversals() {
        let document = acro_html::parse(
            "<html><body><a id='chained' href='/chained' aria-labelledby='first-reference second-reference'>Fallback</a><span id='first-reference' aria-labelledby='shared-target'></span><span id='second-reference' aria-labelledby='shared-target'></span><span id='shared-target'>Shared name</span></body></html>",
        )
        .unwrap();
        let snapshot = name_snapshot(&document, &["chained"], &["shared-target"]);

        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "chained")),
            Some("Shared name")
        );
        assert!(!snapshot.is_truncated());
    }

    #[test]
    fn labelledby_reference_depth_is_bounded_and_drops_partial_names() {
        let mut html = String::from(
            "<html><body><a id='deep-link' href='/deep' aria-labelledby='ref-0'>Fallback</a>",
        );
        for index in 0..=MAX_NAME_REFERENCE_DEPTH {
            if index == MAX_NAME_REFERENCE_DEPTH {
                html.push_str(&format!("<span id='ref-{index}'>End</span>"));
            } else {
                html.push_str(&format!(
                    "<span id='ref-{index}' aria-labelledby='ref-{}'>Nested</span>",
                    index + 1
                ));
            }
        }
        html.push_str("</body></html>");
        let document = acro_html::parse(&html).unwrap();
        let snapshot = name_snapshot(&document, &["deep-link"], &["ref-64"]);

        assert_eq!(
            name_for_node(&snapshot, element(&document, "a", "deep-link")),
            None
        );
        assert!(snapshot.is_truncated());
        assert!(snapshot.has_unsupported_name_reference());
    }

    #[test]
    fn listbox_selects_and_focusable_presentational_controls_keep_native_roles() {
        let document = acro_html::parse(
            "<html><body><a id='link' href='/go' role='presentation button' aria-label='Go link'>Go</a><input id='check' type='checkbox' role='unknown widget checkbox'><button id='disabled' disabled role='presentation' aria-label='Disabled action'></button><button id='braille-label' disabled role='presentation' aria-braillelabel='Action'></button><button id='braille-role' disabled role='none' aria-brailleroledescription='Control'></button><button id='hidden' disabled role='presentation' aria-level='2'>Hidden semantics</button><select id='list' size='2' aria-label='Visible list'><option>One</option><option selected>Two</option></select></body></html>",
        )
        .unwrap();
        let link = element(&document, "a", "link");
        let checkbox = element(&document, "input", "check");
        let disabled_button = element(&document, "button", "disabled");
        let braille_label_button = element(&document, "button", "braille-label");
        let braille_role_button = element(&document, "button", "braille-role");
        let listbox = element(&document, "select", "list");
        assert_eq!(document.select_is_listbox(listbox), Some(true));

        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions: vec![LinkHitRegion {
                target_node: link,
                rect: Rect::new(0.0, 0.0, 100.0, 16.0),
                clip_rect: None,
                target: Arc::from("/go"),
            }],
            hit_test_items: vec![
                box_hit(checkbox),
                box_hit(disabled_button),
                box_hit(braille_label_button),
                box_hit(braille_role_button),
                box_hit(listbox),
            ],
            ..DisplayList::default()
        });

        let snapshot = accessibility_snapshot(&scene, &document, None);
        assert_eq!(snapshot.items().len(), 6);
        assert_eq!(snapshot.items()[0].role, AccessibilityRole::Link);
        assert_eq!(snapshot.name(0), Some("Go link"));
        assert_eq!(snapshot.items()[1].role, AccessibilityRole::Checkbox);
        assert_eq!(snapshot.items()[2].role, AccessibilityRole::Button);
        assert_eq!(snapshot.name(2), Some("Disabled action"));
        assert_eq!(snapshot.items()[2].disabled, Some(true));
        assert_eq!(snapshot.items()[3].node, braille_label_button);
        assert_eq!(snapshot.items()[3].role, AccessibilityRole::Button);
        assert_eq!(snapshot.items()[3].disabled, Some(true));
        assert_eq!(snapshot.items()[4].node, braille_role_button);
        assert_eq!(snapshot.items()[4].role, AccessibilityRole::Button);
        assert_eq!(snapshot.items()[4].disabled, Some(true));
        assert_eq!(snapshot.items()[5].role, AccessibilityRole::Listbox);
        assert_eq!(snapshot.name(5), Some("Visible list"));
        assert_eq!(snapshot.items()[5].selected_index, Some(1));
        assert!(!snapshot.has_unsupported_role_override());
    }

    #[test]
    fn first_recognized_role_token_takes_precedence_over_later_native_roles() {
        let document = acro_html::parse(
            "<html><body><a id='separator' href='/separator' role='separator link'>Separator</a><a id='slider' href='/slider' role='slider link'>Slider</a><a id='spinbutton' href='/spinbutton' role='spinbutton link'>Spinbutton</a><a id='image' href='/image' role='image link'>Image</a><a id='sectionfooter' href='/sectionfooter' role='sectionfooter link'>Footer</a><a id='sectionheader' href='/sectionheader' role='sectionheader link'>Header</a></body></html>",
        )
        .unwrap();
        let nodes = [
            "separator",
            "slider",
            "spinbutton",
            "image",
            "sectionfooter",
            "sectionheader",
        ]
        .map(|id| element(&document, "a", id));
        let link_hit_regions = nodes
            .iter()
            .map(|node| LinkHitRegion {
                target_node: *node,
                rect: Rect::new(0.0, 0.0, 100.0, 16.0),
                clip_rect: None,
                target: Arc::from("/target"),
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions,
            ..DisplayList::default()
        });

        let snapshot = accessibility_snapshot(&scene, &document, None);
        assert!(snapshot.items().is_empty());
        assert!(snapshot.has_unsupported_role_override());
    }

    #[test]
    fn snapshot_caps_visible_items_and_reports_truncation() {
        let mut html = String::from("<html><body>");
        for _ in 0..=MAX_ACCESSIBILITY_ITEMS {
            html.push_str("<a href='/item'>item</a>");
        }
        html.push_str("</body></html>");
        let document = acro_html::parse(&html).unwrap();
        let links = document
            .node_ids()
            .filter(|node| {
                matches!(
                    document.node(*node).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case("a")
                )
            })
            .map(|node| LinkHitRegion {
                target_node: node,
                rect: Rect::new(0.0, 0.0, 20.0, 16.0),
                clip_rect: None,
                target: Arc::from("/item"),
            })
            .collect();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            link_hit_regions: links,
            ..DisplayList::default()
        });

        let snapshot = accessibility_snapshot(&scene, &document, None);
        assert_eq!(snapshot.items().len(), MAX_ACCESSIBILITY_ITEMS);
        assert!(snapshot.is_truncated());
    }

    #[test]
    fn implicit_labels_and_disabled_fieldset_legend_are_resolved() {
        let document = acro_html::parse(
            "<html><body><fieldset disabled><legend>Options <label><input id='exempt' type='checkbox'>Keep</label></legend><label><input id='blocked' type='checkbox'>Locked</label></fieldset></body></html>",
        )
        .unwrap();
        let exempt = element(&document, "input", "exempt");
        let blocked = element(&document, "input", "blocked");
        let exempt_label = document
            .node(exempt)
            .and_then(|node| node.parent())
            .expect("implicit label parent");
        let blocked_label = document
            .node(blocked)
            .and_then(|node| node.parent())
            .expect("implicit label parent");
        let exempt_text = direct_text(&document, exempt_label);
        let blocked_text = direct_text(&document, blocked_label);

        let mut sources = TextResourcesBuilder::default();
        let exempt_source = sources.push("Keep").unwrap();
        let blocked_source = sources.push("Locked").unwrap();
        let mut scene = Scene::default();
        scene.replace(&DisplayList {
            text_sources: sources.finish(),
            text_hit_regions: vec![
                text_hit(exempt_text, exempt_source, "Keep".len()),
                text_hit(blocked_text, blocked_source, "Locked".len()),
            ],
            hit_test_items: vec![box_hit(exempt), box_hit(blocked)],
            ..DisplayList::default()
        });

        let snapshot = accessibility_snapshot(&scene, &document, None);
        assert_eq!(snapshot.items().len(), 2);
        assert_eq!(snapshot.name(0), Some("Keep"));
        assert_eq!(snapshot.items()[0].disabled, Some(false));
        assert_eq!(snapshot.name(1), Some("Locked"));
        assert_eq!(snapshot.items()[1].disabled, Some(true));
        assert!(!snapshot.is_truncated());
    }
}
