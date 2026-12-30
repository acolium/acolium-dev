use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    marker::PhantomData,
    rc::Rc,
    string::String,
    sync::atomic::{AtomicU64, Ordering},
};

use acro_dom::{
    CheckboxActivation, DEFAULT_MAX_DOCUMENT_STRING_BYTES, Document, DomError, ElementData,
    MAX_TEXT_NODE_DATA_BYTES, Node, NodeKind, RadioActivation, TextInputSelectionDirection,
};
use acro_foundation::NodeId;

use crate::engine::{
    self, Array, Context, Ctx, Exception, Function, Object, Persistent, Property,
    Result as JsResult, String as JsString, Value,
};

const BRIDGE_GLOBAL: &str = "__acrolium_dom_bridge";
static NEXT_RUNTIME_ID: AtomicU64 = AtomicU64::new(1);
pub const MAX_EVENT_LISTENERS_PER_DOCUMENT: usize = 64;
pub const MAX_CLICK_LISTENERS: usize = MAX_EVENT_LISTENERS_PER_DOCUMENT;
/// Maximum selection-change events retained before the page task runner drains them.
pub const MAX_PENDING_SELECT_EVENTS: usize = 64;
/// Maximum submit defaults retained before the page task runner drains them.
pub const MAX_PENDING_FORM_SUBMISSIONS: usize = 64;
const MAX_QUERY_SELECTOR_BYTES: usize = 4_096;
const MAX_QUERY_SELECTOR_TERMS: usize = 32;
const MAX_QUERY_SELECTOR_LIST_BRANCHES: usize = 8;
const MAX_QUERY_SELECTOR_LIST_TERMS: usize = 128;
const MAX_QUERY_SELECTOR_NEGATIONS: usize = MAX_QUERY_SELECTOR_LIST_TERMS / 2;
const MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH: usize = 4;
const MAX_QUERY_SELECTOR_LIST_COMPOUNDS: usize = 16;
const QUERY_SELECTOR_LANGUAGE_SOURCE_READY_BITS: usize = u64::BITS as usize;
const QUERY_SELECTOR_LANGUAGE_CACHE_WARMUP_LOOKUPS: usize = 8;
const QUERY_SELECTOR_FIRST_CHILD: u32 = 1 << 0;
const QUERY_SELECTOR_LAST_CHILD: u32 = 1 << 1;
const QUERY_SELECTOR_EMPTY: u32 = 1 << 2;
const QUERY_SELECTOR_ROOT: u32 = 1 << 3;
const QUERY_SELECTOR_FIRST_OF_TYPE: u32 = 1 << 4;
const QUERY_SELECTOR_LAST_OF_TYPE: u32 = 1 << 5;
const QUERY_SELECTOR_CHECKED: u32 = 1 << 6;
const QUERY_SELECTOR_ENABLED: u32 = 1 << 7;
const QUERY_SELECTOR_DISABLED: u32 = 1 << 8;
const QUERY_SELECTOR_REQUIRED: u32 = 1 << 9;
const QUERY_SELECTOR_OPTIONAL: u32 = 1 << 10;
const QUERY_SELECTOR_LINK: u32 = 1 << 11;
const QUERY_SELECTOR_READ_ONLY: u32 = 1 << 12;
const QUERY_SELECTOR_READ_WRITE: u32 = 1 << 13;
const QUERY_SELECTOR_VISITED: u32 = 1 << 14;
const QUERY_SELECTOR_TARGET: u32 = 1 << 15;
const QUERY_SELECTOR_FOCUS: u32 = 1 << 16;
const QUERY_SELECTOR_HOVER: u32 = 1 << 17;
const QUERY_SELECTOR_ACTIVE: u32 = 1 << 18;
const QUERY_SELECTOR_FOCUS_WITHIN: u32 = 1 << 19;
const QUERY_SELECTOR_FOCUS_VISIBLE: u32 = 1 << 20;
const QUERY_SELECTOR_INDETERMINATE: u32 = 1 << 21;
const QUERY_SELECTOR_NODE_STATE_BITS: usize = u64::BITS as usize;
const QUERY_SELECTOR_CHECKED_OPTION_READY_BITS: usize = QUERY_SELECTOR_NODE_STATE_BITS;
const QUERY_SELECTOR_ONLY_CHILD: u32 = QUERY_SELECTOR_FIRST_CHILD | QUERY_SELECTOR_LAST_CHILD;
const QUERY_SELECTOR_ONLY_OF_TYPE: u32 = QUERY_SELECTOR_FIRST_OF_TYPE | QUERY_SELECTOR_LAST_OF_TYPE;

#[derive(Clone, Copy)]
struct QuerySelectorElementState {
    is_first_child: bool,
    is_last_child: bool,
    is_empty: bool,
    is_root: bool,
    element_index: u16,
    element_index_from_end: u16,
    element_type_index: u16,
    element_type_index_from_end: u16,
}

#[derive(Clone, Copy)]
struct NthChildFormula {
    a: i64,
    b: i64,
}

impl NthChildFormula {
    fn matches(self, element_index: u16) -> bool {
        let index = i128::from(element_index);
        let a = i128::from(self.a);
        let b = i128::from(self.b);
        if a == 0 {
            return index == b;
        }

        let difference = index - b;
        difference % a == 0 && difference / a >= 0
    }
}

#[derive(Clone, Copy)]
struct QuerySelectorFormulaPools<'a> {
    nth_child: &'a [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_last_child: &'a [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_of_type: &'a [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_last_of_type: &'a [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
}

#[derive(Clone, Copy)]
struct QuerySelectorMatchCandidate<'a> {
    document: &'a Document,
    node_id: NodeId,
    element: &'a ElementData,
    state: QuerySelectorElementState,
}

#[derive(Clone, Copy)]
struct QuerySelectorMatchTerms<'query, 'source> {
    ids: &'query [Option<&'source str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    classes: &'query [Option<&'source str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    attributes: &'query [Option<AttributeQueryTerm<'source>>; MAX_QUERY_SELECTOR_LIST_TERMS],
    language_tags: &'query [Option<&'source str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    negated_selectors:
        &'query [Option<QuerySelectorNegation<'source>>; MAX_QUERY_SELECTOR_NEGATIONS],
    focus_target: Option<NodeId>,
    focus_visible_target: Option<NodeId>,
    target_target: Option<NodeId>,
    hovered_elements: &'query [u64],
    active_elements: &'query [u64],
    focus_within_elements: &'query [u64],
    language_source_cache: &'query RefCell<QuerySelectorLanguageSourceCache>,
    checked_option_cache: &'query RefCell<QuerySelectorCheckedOptionCache>,
    disabled_state_cache: &'query RefCell<QuerySelectorDisabledStateCache>,
}

#[derive(Default)]
struct QuerySelectorLanguageSourceCache {
    sources: Vec<Option<NodeId>>,
    ready: Vec<u64>,
    uncached_lookups: usize,
}

impl QuerySelectorLanguageSourceCache {
    fn source_for(
        &mut self,
        document: &Document,
        node_id: NodeId,
    ) -> Result<Option<NodeId>, DocumentBindingError> {
        if self.sources.len() != document.len() {
            if self.uncached_lookups < QUERY_SELECTOR_LANGUAGE_CACHE_WARMUP_LOOKUPS {
                self.uncached_lookups += 1;
                return query_selector_language_source(document, node_id);
            }
            self.sources.clear();
            self.sources.resize(document.len(), None);
            self.ready.clear();
            self.ready.resize(
                document
                    .len()
                    .div_ceil(QUERY_SELECTOR_LANGUAGE_SOURCE_READY_BITS),
                0,
            );
        }

        let mut current = Some(node_id);
        let mut source = None;
        let mut boundary = None;
        let mut boundary_is_cached = false;
        while let Some(ancestor_id) = current {
            let index = ancestor_id.index();
            if self.is_ready(index) {
                source = self.sources[index];
                boundary = Some(ancestor_id);
                boundary_is_cached = true;
                break;
            }
            let node = document
                .node(ancestor_id)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if matches!(node.kind(), NodeKind::Element(element)
                if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("lang")))
            {
                source = Some(ancestor_id);
                boundary = Some(ancestor_id);
                break;
            }
            current = node.parent();
        }

        let mut current = Some(node_id);
        while let Some(ancestor_id) = current {
            if Some(ancestor_id) == boundary && boundary_is_cached {
                break;
            }
            let index = ancestor_id.index();
            if !self.is_ready(index) {
                self.sources[index] = source;
                self.mark_ready(index);
            }
            if Some(ancestor_id) == boundary {
                break;
            }
            current = document
                .node(ancestor_id)
                .ok_or(DocumentBindingError::InvalidNode)?
                .parent();
        }
        Ok(source)
    }

    fn is_ready(&self, node_index: usize) -> bool {
        self.ready
            .get(node_index / QUERY_SELECTOR_LANGUAGE_SOURCE_READY_BITS)
            .is_some_and(|bits| {
                bits & (1_u64 << (node_index % QUERY_SELECTOR_LANGUAGE_SOURCE_READY_BITS)) != 0
            })
    }

    fn mark_ready(&mut self, node_index: usize) {
        if let Some(bits) = self
            .ready
            .get_mut(node_index / QUERY_SELECTOR_LANGUAGE_SOURCE_READY_BITS)
        {
            *bits |= 1_u64 << (node_index % QUERY_SELECTOR_LANGUAGE_SOURCE_READY_BITS);
        }
    }
}

#[derive(Default)]
struct QuerySelectorCheckedOptionCache {
    selected_options: Vec<u64>,
    ready: bool,
}

impl QuerySelectorCheckedOptionCache {
    fn contains(&mut self, document: &Document, option_id: NodeId) -> bool {
        if !self.ready {
            self.selected_options.clear();
            self.selected_options.resize(
                document
                    .len()
                    .div_ceil(QUERY_SELECTOR_CHECKED_OPTION_READY_BITS),
                0,
            );
            for select_id in document.node_ids() {
                if let Some(selected_option) = document.select_selected_option(select_id) {
                    let index = selected_option.index();
                    if let Some(bits) = self
                        .selected_options
                        .get_mut(index / QUERY_SELECTOR_CHECKED_OPTION_READY_BITS)
                    {
                        *bits |= 1_u64 << (index % QUERY_SELECTOR_CHECKED_OPTION_READY_BITS);
                    }
                }
            }
            self.ready = true;
        }

        let index = option_id.index();
        self.selected_options
            .get(index / QUERY_SELECTOR_CHECKED_OPTION_READY_BITS)
            .is_some_and(|bits| {
                bits & (1_u64 << (index % QUERY_SELECTOR_CHECKED_OPTION_READY_BITS)) != 0
            })
    }
}

#[derive(Default)]
struct QuerySelectorDisabledStateCache {
    disabled_fieldset_ancestors: Vec<u64>,
    nearest_disabled_select_ancestors: Vec<u64>,
    nearest_disabled_optgroup_ancestors: Vec<u64>,
    stack: Vec<NodeId>,
    ready: bool,
}

impl QuerySelectorDisabledStateCache {
    fn is_disabled(&mut self, document: &Document, node_id: NodeId, element: &ElementData) -> bool {
        if has_query_selector_disabled_attribute(element) {
            return true;
        }
        self.ensure(document);
        if element.tag_name.eq_ignore_ascii_case("option") {
            query_selector_bit_is_set(&self.nearest_disabled_select_ancestors, node_id)
                || query_selector_bit_is_set(&self.nearest_disabled_optgroup_ancestors, node_id)
        } else if element.tag_name.eq_ignore_ascii_case("optgroup") {
            query_selector_bit_is_set(&self.nearest_disabled_select_ancestors, node_id)
        } else {
            query_selector_bit_is_set(&self.disabled_fieldset_ancestors, node_id)
        }
    }

    fn ensure(&mut self, document: &Document) {
        if self.ready {
            return;
        }

        let word_count = document.len().div_ceil(QUERY_SELECTOR_NODE_STATE_BITS);
        self.disabled_fieldset_ancestors.resize(word_count, 0);
        self.disabled_fieldset_ancestors.fill(0);
        self.nearest_disabled_select_ancestors.resize(word_count, 0);
        self.nearest_disabled_select_ancestors.fill(0);
        self.nearest_disabled_optgroup_ancestors
            .resize(word_count, 0);
        self.nearest_disabled_optgroup_ancestors.fill(0);
        self.stack.clear();
        self.stack.extend(document.node_ids().filter(|node_id| {
            document
                .node(*node_id)
                .is_some_and(|node| node.parent().is_none())
        }));

        while let Some(parent_id) = self.stack.pop() {
            let Some(parent_node) = document.node(parent_id) else {
                continue;
            };
            let parent_fieldset_ancestor_disabled =
                query_selector_bit_is_set(&self.disabled_fieldset_ancestors, parent_id);
            let (
                parent_is_disabled_fieldset,
                parent_is_select,
                parent_is_disabled_select,
                parent_is_optgroup,
                parent_is_disabled_optgroup,
            ) = match parent_node.kind() {
                NodeKind::Element(element) => {
                    let is_fieldset = element.tag_name.eq_ignore_ascii_case("fieldset");
                    let is_select = element.tag_name.eq_ignore_ascii_case("select");
                    let is_optgroup = element.tag_name.eq_ignore_ascii_case("optgroup");
                    (
                        is_fieldset
                            && (has_query_selector_disabled_attribute(element)
                                || parent_fieldset_ancestor_disabled),
                        is_select,
                        is_select
                            && (has_query_selector_disabled_attribute(element)
                                || parent_fieldset_ancestor_disabled),
                        is_optgroup,
                        is_optgroup && has_query_selector_disabled_attribute(element),
                    )
                }
                NodeKind::Document | NodeKind::Text(_) => (false, false, false, false, false),
            };
            let mut first_legend_pending = parent_is_disabled_fieldset;

            for child_id in document.children(parent_id) {
                let is_first_legend = if first_legend_pending {
                    let is_legend = document.node(child_id).is_some_and(|child| {
                        matches!(child.kind(), NodeKind::Element(element)
                            if element.tag_name.eq_ignore_ascii_case("legend"))
                    });
                    if is_legend {
                        first_legend_pending = false;
                    }
                    is_legend
                } else {
                    false
                };
                set_query_selector_bit(
                    &mut self.disabled_fieldset_ancestors,
                    child_id,
                    parent_fieldset_ancestor_disabled
                        || (parent_is_disabled_fieldset && !is_first_legend),
                );
                let child_select_ancestor_disabled = if parent_is_select {
                    parent_is_disabled_select
                } else {
                    query_selector_bit_is_set(&self.nearest_disabled_select_ancestors, parent_id)
                };
                set_query_selector_bit(
                    &mut self.nearest_disabled_select_ancestors,
                    child_id,
                    child_select_ancestor_disabled,
                );
                let child_optgroup_ancestor_disabled = if parent_is_optgroup {
                    parent_is_disabled_optgroup
                } else {
                    query_selector_bit_is_set(&self.nearest_disabled_optgroup_ancestors, parent_id)
                };
                set_query_selector_bit(
                    &mut self.nearest_disabled_optgroup_ancestors,
                    child_id,
                    child_optgroup_ancestor_disabled,
                );
                self.stack.push(child_id);
            }
        }
        self.ready = true;
    }
}

#[derive(Clone, Copy)]
struct SimpleQuerySelector<'a> {
    tag_name: Option<&'a str>,
    universal: bool,
    id_start: usize,
    term_count: usize,
    id_count: usize,
    id_category_count: usize,
    class_start: usize,
    class_count: usize,
    class_category_count: usize,
    attribute_start: usize,
    attribute_count: usize,
    attribute_category_count: usize,
    pseudo_class_flags: u32,
    nth_child_start: usize,
    nth_child_count: usize,
    nth_last_child_start: usize,
    nth_last_child_count: usize,
    nth_of_type_start: usize,
    nth_of_type_count: usize,
    nth_last_of_type_start: usize,
    nth_last_of_type_count: usize,
    language_tag_start: usize,
    language_tag_count: usize,
    negated_selector_start: usize,
    negated_selector_count: usize,
}

#[derive(Clone, Copy)]
enum QuerySelectorNegation<'a> {
    Type(&'a str),
    Universal,
    Id(&'a str),
    Class(&'a str),
    Attribute(AttributeQueryTerm<'a>),
    PseudoClass(u32),
    NthChild(NthChildFormula),
    NthLastChild(NthChildFormula),
    NthOfType(NthChildFormula),
    NthLastOfType(NthChildFormula),
    Language(&'a str),
}

#[derive(Clone, Copy, Default)]
struct QuerySelectorSubjectRequirements {
    pseudo_class_flags: u32,
    nth_child: bool,
    nth_last_child: bool,
    nth_of_type: bool,
    nth_last_of_type: bool,
}

impl QuerySelectorSubjectRequirements {
    fn include(&mut self, other: Self) {
        self.pseudo_class_flags |= other.pseudo_class_flags;
        self.nth_child |= other.nth_child;
        self.nth_last_child |= other.nth_last_child;
        self.nth_of_type |= other.nth_of_type;
        self.nth_last_of_type |= other.nth_last_of_type;
    }

    fn has_position_pseudo_class(self) -> bool {
        self.pseudo_class_flags
            & (QUERY_SELECTOR_FIRST_CHILD
                | QUERY_SELECTOR_LAST_CHILD
                | QUERY_SELECTOR_FIRST_OF_TYPE
                | QUERY_SELECTOR_LAST_OF_TYPE)
            != 0
            || self.nth_child
            || self.nth_last_child
            || self.nth_of_type
            || self.nth_last_of_type
    }
}

#[derive(Clone, Copy)]
enum QuerySelectorCombinator {
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

#[derive(Clone, Copy)]
struct QuerySelectorBranch {
    compound_start: usize,
    compound_count: usize,
    has_adjacent_sibling: bool,
    has_general_sibling: bool,
    has_position_pseudo_class: bool,
}

struct QuerySelectorTermPool<'storage, 'source> {
    ids: &'storage mut [Option<&'source str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    id_term_count: &'storage mut usize,
    classes: &'storage mut [Option<&'source str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    class_term_count: &'storage mut usize,
    attributes: &'storage mut [Option<AttributeQueryTerm<'source>>; MAX_QUERY_SELECTOR_LIST_TERMS],
    attribute_term_count: &'storage mut usize,
    nth_child_formulas: &'storage mut [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_child_formula_count: &'storage mut usize,
    nth_last_child_formulas: &'storage mut [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_last_child_formula_count: &'storage mut usize,
    nth_of_type_formulas: &'storage mut [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_of_type_formula_count: &'storage mut usize,
    nth_last_of_type_formulas:
        &'storage mut [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_last_of_type_formula_count: &'storage mut usize,
    language_tags: &'storage mut [Option<&'source str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    language_tag_count: &'storage mut usize,
    negated_selectors:
        &'storage mut [Option<QuerySelectorNegation<'source>>; MAX_QUERY_SELECTOR_NEGATIONS],
    negated_selector_count: &'storage mut usize,
    total_terms: &'storage mut usize,
}

#[derive(Clone, Copy)]
struct ParsedQuerySelectorBranch<'a> {
    compounds: [Option<SimpleQuerySelector<'a>>; MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH],
    combinators:
        [Option<QuerySelectorCombinator>; MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH - 1],
    compound_count: usize,
}

#[derive(Clone, Copy)]
struct QuerySelectorMatchFrame {
    node_id: NodeId,
    matching_prefixes: u16,
    ancestor_prefixes: u16,
    previous_element_prefixes: u16,
    preceding_element_prefixes: u16,
    element_children_seen: u16,
    element_children_remaining: u16,
}

const _: () = assert!(std::mem::size_of::<QuerySelectorMatchFrame>() <= 16);

#[derive(Clone, Copy, Eq)]
struct AsciiInsensitiveQueryTagName<'a>(&'a str);

impl PartialEq for AsciiInsensitiveQueryTagName<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(other.0)
    }
}

impl Hash for AsciiInsensitiveQueryTagName<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.len().hash(state);
        for byte in self.0.bytes() {
            byte.to_ascii_lowercase().hash(state);
        }
    }
}

struct QuerySelectorTypePositions {
    from_start: Option<Vec<u16>>,
    from_end: Option<Vec<u16>>,
}

impl QuerySelectorTypePositions {
    fn build(
        document: &Document,
        selector: &QuerySelectorList<'_>,
    ) -> Result<Self, DocumentBindingError> {
        let from_start =
            selector.has_nth_of_type_pseudo_class || selector.has_first_of_type_pseudo_class;
        let from_end =
            selector.has_nth_last_of_type_pseudo_class || selector.has_last_of_type_pseudo_class;
        if !from_start && !from_end {
            return Ok(Self {
                from_start: None,
                from_end: None,
            });
        }

        let mut positions_from_start = from_start.then(|| vec![0; document.len()]);
        let mut positions_from_end = from_end.then(|| vec![0; document.len()]);
        let mut selected_names = [None; MAX_QUERY_SELECTOR_LIST_COMPOUNDS];
        let mut selected_name_count = 0;
        let mut needs_all_names = false;
        for compound in selector.compounds[..selector.compound_count]
            .iter()
            .flatten()
        {
            let requirements = compound.subject_requirements(&selector.negated_selectors);
            if !requirements.nth_of_type
                && !requirements.nth_last_of_type
                && requirements.pseudo_class_flags
                    & (QUERY_SELECTOR_FIRST_OF_TYPE | QUERY_SELECTOR_LAST_OF_TYPE)
                    == 0
            {
                continue;
            }
            let Some(tag_name) = compound.tag_name else {
                needs_all_names = true;
                continue;
            };
            if !selected_names[..selected_name_count]
                .iter()
                .flatten()
                .any(|existing: &&str| existing.eq_ignore_ascii_case(tag_name))
            {
                selected_names[selected_name_count] = Some(tag_name);
                selected_name_count += 1;
            }
        }
        if needs_all_names {
            fill_query_selector_type_positions_for_all_names(
                document,
                &mut positions_from_start,
                &mut positions_from_end,
            )?;
        } else {
            fill_query_selector_type_positions_for_names(
                document,
                &selected_names,
                selected_name_count,
                &mut positions_from_start,
                &mut positions_from_end,
            )?;
        }

        Ok(Self {
            from_start: positions_from_start,
            from_end: positions_from_end,
        })
    }

    fn positions(&self, node_id: NodeId) -> (u16, u16) {
        (
            self.from_start
                .as_ref()
                .and_then(|positions| positions.get(node_id.index()))
                .copied()
                .unwrap_or(0),
            self.from_end
                .as_ref()
                .and_then(|positions| positions.get(node_id.index()))
                .copied()
                .unwrap_or(0),
        )
    }
}

fn fill_query_selector_type_positions_for_names(
    document: &Document,
    selected_names: &[Option<&str>; MAX_QUERY_SELECTOR_LIST_COMPOUNDS],
    selected_name_count: usize,
    positions_from_start: &mut Option<Vec<u16>>,
    positions_from_end: &mut Option<Vec<u16>>,
) -> Result<(), DocumentBindingError> {
    for parent_id in document.node_ids() {
        let mut counts = [0_u16; MAX_QUERY_SELECTOR_LIST_COMPOUNDS];
        let mut child = document
            .node(parent_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .first_child();
        while let Some(child_id) = child {
            let child_node = document
                .node(child_id)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if let NodeKind::Element(element) = child_node.kind() {
                if let Some(name_index) =
                    selected_names[..selected_name_count]
                        .iter()
                        .position(|name| {
                            name.is_some_and(|name| element.tag_name.eq_ignore_ascii_case(name))
                        })
                {
                    counts[name_index] = counts[name_index]
                        .checked_add(1)
                        .ok_or(DocumentBindingError::InvalidNode)?;
                    if let Some(positions) = positions_from_start {
                        positions[child_id.index()] = counts[name_index];
                    }
                }
            }
            child = child_node.next_sibling();
        }

        if let Some(positions) = positions_from_end {
            let mut child = document
                .node(parent_id)
                .ok_or(DocumentBindingError::InvalidNode)?
                .first_child();
            while let Some(child_id) = child {
                let child_node = document
                    .node(child_id)
                    .ok_or(DocumentBindingError::InvalidNode)?;
                if let NodeKind::Element(element) = child_node.kind() {
                    if let Some(name_index) =
                        selected_names[..selected_name_count]
                            .iter()
                            .position(|name| {
                                name.is_some_and(|name| element.tag_name.eq_ignore_ascii_case(name))
                            })
                    {
                        positions[child_id.index()] = counts[name_index];
                        counts[name_index] = counts[name_index]
                            .checked_sub(1)
                            .ok_or(DocumentBindingError::InvalidNode)?;
                    }
                }
                child = child_node.next_sibling();
            }
        }
    }
    Ok(())
}

fn fill_query_selector_type_positions_for_all_names(
    document: &Document,
    positions_from_start: &mut Option<Vec<u16>>,
    positions_from_end: &mut Option<Vec<u16>>,
) -> Result<(), DocumentBindingError> {
    let mut counts = HashMap::<AsciiInsensitiveQueryTagName<'_>, u16>::new();
    for parent_id in document.node_ids() {
        counts.clear();
        let mut first_tag_name: Option<&str> = None;
        let mut all_same_type = true;
        let mut first_type_count = 0_u16;
        let mut child = document
            .node(parent_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .first_child();
        while let Some(child_id) = child {
            let child_node = document
                .node(child_id)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if let NodeKind::Element(element) = child_node.kind() {
                match first_tag_name {
                    None => {
                        first_tag_name = Some(&element.tag_name);
                        first_type_count = 1;
                        if let Some(positions) = positions_from_start {
                            positions[child_id.index()] = first_type_count;
                        }
                    }
                    Some(first_tag_name)
                        if all_same_type
                            && first_tag_name.eq_ignore_ascii_case(&element.tag_name) =>
                    {
                        first_type_count = first_type_count
                            .checked_add(1)
                            .ok_or(DocumentBindingError::InvalidNode)?;
                        if let Some(positions) = positions_from_start {
                            positions[child_id.index()] = first_type_count;
                        }
                    }
                    Some(first_tag_name) => {
                        if all_same_type {
                            all_same_type = false;
                            counts.insert(
                                AsciiInsensitiveQueryTagName(first_tag_name),
                                first_type_count,
                            );
                        }
                        let count = counts
                            .entry(AsciiInsensitiveQueryTagName(&element.tag_name))
                            .or_default();
                        *count = count
                            .checked_add(1)
                            .ok_or(DocumentBindingError::InvalidNode)?;
                        if let Some(positions) = positions_from_start {
                            positions[child_id.index()] = *count;
                        }
                    }
                }
            }
            child = child_node.next_sibling();
        }

        if all_same_type {
            if let Some(positions) = positions_from_end {
                let mut remaining = first_type_count;
                let mut child = document
                    .node(parent_id)
                    .ok_or(DocumentBindingError::InvalidNode)?
                    .first_child();
                while let Some(child_id) = child {
                    let child_node = document
                        .node(child_id)
                        .ok_or(DocumentBindingError::InvalidNode)?;
                    if let NodeKind::Element(_) = child_node.kind() {
                        positions[child_id.index()] = remaining;
                        remaining = remaining
                            .checked_sub(1)
                            .ok_or(DocumentBindingError::InvalidNode)?;
                    }
                    child = child_node.next_sibling();
                }
            }
            continue;
        }

        if let Some(positions) = positions_from_end {
            let mut child = document
                .node(parent_id)
                .ok_or(DocumentBindingError::InvalidNode)?
                .first_child();
            while let Some(child_id) = child {
                let child_node = document
                    .node(child_id)
                    .ok_or(DocumentBindingError::InvalidNode)?;
                if let NodeKind::Element(element) = child_node.kind() {
                    let remaining = counts
                        .get_mut(&AsciiInsensitiveQueryTagName(&element.tag_name))
                        .ok_or(DocumentBindingError::InvalidNode)?;
                    positions[child_id.index()] = *remaining;
                    *remaining = remaining
                        .checked_sub(1)
                        .ok_or(DocumentBindingError::InvalidNode)?;
                }
                child = child_node.next_sibling();
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct QuerySelectorBacktrackFrame {
    relation_index: u8,
    next_ancestor: Option<NodeId>,
}

const _: () = assert!(std::mem::size_of::<QuerySelectorBacktrackFrame>() <= 16);
const _: () = assert!(
    std::mem::size_of::<
        [Option<QuerySelectorBacktrackFrame>; MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH - 1],
    >() <= 48
);
const _: () = assert!(MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH - 1 <= u8::MAX as usize);

impl QuerySelectorMatchFrame {
    fn for_node(
        document: &Document,
        selector: &QuerySelectorList<'_>,
        node_id: NodeId,
        parent: Option<Self>,
        type_positions: Option<&QuerySelectorTypePositions>,
    ) -> Result<Self, DocumentBindingError> {
        let node = document
            .node(node_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        let ancestor_prefixes =
            parent.map_or(0, |frame| frame.ancestor_prefixes | frame.matching_prefixes);
        let element_index =
            if selector.has_nth_child_pseudo_class && matches!(node.kind(), NodeKind::Element(_)) {
                parent.map_or(Ok(1), |frame| {
                    frame
                        .element_children_seen
                        .checked_add(1)
                        .ok_or(DocumentBindingError::InvalidNode)
                })?
            } else {
                0
            };
        let element_index_from_end = if selector.has_nth_last_child_pseudo_class
            && matches!(node.kind(), NodeKind::Element(_))
        {
            parent.map_or(Ok(1), |frame| {
                if frame.element_children_remaining == 0 {
                    Err(DocumentBindingError::InvalidNode)
                } else {
                    Ok(frame.element_children_remaining)
                }
            })?
        } else {
            0
        };
        let (element_type_index, element_type_index_from_end) =
            if matches!(node.kind(), NodeKind::Element(_))
                && (selector.has_nth_of_type_pseudo_class
                    || selector.has_nth_last_of_type_pseudo_class
                    || selector.has_first_of_type_pseudo_class
                    || selector.has_last_of_type_pseudo_class)
            {
                if let Some(type_positions) = type_positions {
                    type_positions.positions(node_id)
                } else {
                    element_type_sibling_positions(
                        document,
                        node_id,
                        selector.has_nth_of_type_pseudo_class
                            || selector.has_first_of_type_pseudo_class,
                        selector.has_nth_last_of_type_pseudo_class
                            || selector.has_last_of_type_pseudo_class,
                    )?
                }
            } else {
                (0, 0)
            };
        let matching_prefixes = match node.kind() {
            NodeKind::Element(element) => {
                let element_state = selector.element_match_state(
                    document,
                    node_id,
                    element_index,
                    element_index_from_end,
                    element_type_index,
                    element_type_index_from_end,
                )?;
                selector.matching_prefixes(
                    QuerySelectorMatchCandidate {
                        document,
                        node_id,
                        element,
                        state: element_state,
                    },
                    parent.map_or(0, |frame| frame.matching_prefixes),
                    ancestor_prefixes,
                    parent.map_or(0, |frame| frame.previous_element_prefixes),
                    parent.map_or(0, |frame| frame.preceding_element_prefixes),
                )?
            }
            NodeKind::Document | NodeKind::Text(_) => 0,
        };

        Ok(Self {
            node_id,
            matching_prefixes,
            ancestor_prefixes,
            previous_element_prefixes: 0,
            preceding_element_prefixes: 0,
            element_children_seen: 0,
            element_children_remaining: if selector.has_nth_last_child_pseudo_class {
                element_child_count(document, node_id)?
            } else {
                0
            },
        })
    }

    fn record_element_child(
        &mut self,
        matching_prefixes: u16,
        count_element_index: bool,
        count_element_index_from_end: bool,
    ) -> Result<(), DocumentBindingError> {
        self.previous_element_prefixes = matching_prefixes;
        self.preceding_element_prefixes |= matching_prefixes;
        if count_element_index {
            self.element_children_seen = self
                .element_children_seen
                .checked_add(1)
                .ok_or(DocumentBindingError::InvalidNode)?;
        }
        if count_element_index_from_end {
            self.element_children_remaining = self
                .element_children_remaining
                .checked_sub(1)
                .ok_or(DocumentBindingError::InvalidNode)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct AttributeQueryTerm<'a> {
    name: &'a str,
    operator: AttributeQueryOperator,
    value: Option<&'a str>,
}

#[derive(Clone, Copy)]
enum AttributeQueryOperator {
    Presence,
    Equals,
    Includes,
    DashMatch,
    Prefix,
    Suffix,
    Substring,
}

impl AttributeQueryTerm<'_> {
    fn matches_value(self, actual: &str) -> bool {
        let Some(expected) = self.value else {
            return true;
        };

        match self.operator {
            AttributeQueryOperator::Presence => true,
            AttributeQueryOperator::Equals => actual == expected,
            AttributeQueryOperator::Includes => {
                !expected.is_empty()
                    && actual
                        .split(|character| {
                            matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
                        })
                        .any(|token| token == expected)
            }
            AttributeQueryOperator::DashMatch => {
                actual == expected
                    || actual
                        .strip_prefix(expected)
                        .is_some_and(|suffix| suffix.starts_with('-'))
            }
            AttributeQueryOperator::Prefix => !expected.is_empty() && actual.starts_with(expected),
            AttributeQueryOperator::Suffix => !expected.is_empty() && actual.ends_with(expected),
            AttributeQueryOperator::Substring => !expected.is_empty() && actual.contains(expected),
        }
    }
}

impl<'a> SimpleQuerySelector<'a> {
    fn parse(
        source: &'a str,
        terms: &mut QuerySelectorTermPool<'_, 'a>,
        allow_negation: bool,
    ) -> Option<Self> {
        let source = source
            .trim_matches(|character| matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' '));
        let bytes = source.as_bytes();
        if bytes.is_empty() {
            return None;
        }

        let mut selector = Self {
            tag_name: None,
            universal: false,
            term_count: 0,
            id_start: *terms.id_term_count,
            id_count: 0,
            id_category_count: 0,
            class_start: *terms.class_term_count,
            class_count: 0,
            class_category_count: 0,
            attribute_start: *terms.attribute_term_count,
            attribute_count: 0,
            attribute_category_count: 0,
            pseudo_class_flags: 0,
            nth_child_start: *terms.nth_child_formula_count,
            nth_child_count: 0,
            nth_last_child_start: *terms.nth_last_child_formula_count,
            nth_last_child_count: 0,
            nth_of_type_start: *terms.nth_of_type_formula_count,
            nth_of_type_count: 0,
            nth_last_of_type_start: *terms.nth_last_of_type_formula_count,
            nth_last_of_type_count: 0,
            language_tag_start: *terms.language_tag_count,
            language_tag_count: 0,
            negated_selector_start: *terms.negated_selector_count,
            negated_selector_count: 0,
        };
        let mut cursor = 0;
        if bytes[0] == b'*' {
            selector.universal = true;
            selector.term_count += 1;
            cursor = 1;
        } else if query_selector_ident_start(bytes[0]) || bytes[0] == b'-' {
            let end = consume_query_selector_identifier(bytes, 0)?;
            selector.tag_name = Some(&source[..end]);
            selector.term_count += 1;
            cursor = end;
        }

        while cursor < bytes.len() {
            let marker = bytes[cursor];
            match marker {
                b'#' | b'.' => {
                    let start = cursor.checked_add(1)?;
                    let end = consume_query_selector_identifier(bytes, start)?;
                    if marker == b'#' {
                        if selector.id_category_count == MAX_QUERY_SELECTOR_TERMS {
                            return None;
                        }
                        *terms.ids.get_mut(*terms.id_term_count)? = Some(&source[start..end]);
                        *terms.id_term_count = (*terms.id_term_count).checked_add(1)?;
                        selector.id_count += 1;
                        selector.id_category_count += 1;
                    } else {
                        if selector.class_category_count == MAX_QUERY_SELECTOR_TERMS {
                            return None;
                        }
                        *terms.classes.get_mut(*terms.class_term_count)? =
                            Some(&source[start..end]);
                        *terms.class_term_count = (*terms.class_term_count).checked_add(1)?;
                        selector.class_count += 1;
                        selector.class_category_count += 1;
                    }
                    selector.term_count += 1;
                    cursor = end;
                }
                b'[' => {
                    let (end, term) = consume_query_selector_attribute(source, cursor)?;
                    if selector.attribute_category_count == MAX_QUERY_SELECTOR_TERMS {
                        return None;
                    }
                    *terms.attributes.get_mut(*terms.attribute_term_count)? = Some(term);
                    *terms.attribute_term_count = (*terms.attribute_term_count).checked_add(1)?;
                    selector.attribute_count += 1;
                    selector.attribute_category_count += 1;
                    selector.term_count += 1;
                    cursor = end;
                }
                b':' => {
                    let start = cursor.checked_add(1)?;
                    let end = consume_query_selector_identifier(bytes, start)?;
                    let pseudo_class = &source[start..end];
                    if pseudo_class.eq_ignore_ascii_case("not") {
                        if !allow_negation || bytes.get(end) != Some(&b'(') {
                            return None;
                        }
                        let argument_start = end.checked_add(1)?;
                        let close = consume_query_selector_function_close(bytes, end)?;
                        let argument = &source[argument_start..close];
                        let negated = Self::parse(argument, terms, false)?;
                        if negated.term_count() != 1 {
                            return None;
                        }
                        let argument_term = negated.into_negation(terms)?;
                        let id_category_count = selector
                            .id_category_count
                            .checked_add(negated.id_category_count)?;
                        let class_category_count = selector
                            .class_category_count
                            .checked_add(negated.class_category_count)?;
                        let attribute_category_count = selector
                            .attribute_category_count
                            .checked_add(negated.attribute_category_count)?;
                        if id_category_count > MAX_QUERY_SELECTOR_TERMS
                            || class_category_count > MAX_QUERY_SELECTOR_TERMS
                            || attribute_category_count > MAX_QUERY_SELECTOR_TERMS
                        {
                            return None;
                        }
                        *terms
                            .negated_selectors
                            .get_mut(*terms.negated_selector_count)? = Some(argument_term);
                        *terms.negated_selector_count =
                            terms.negated_selector_count.checked_add(1)?;
                        selector.negated_selector_count =
                            selector.negated_selector_count.checked_add(1)?;
                        selector.id_category_count = id_category_count;
                        selector.class_category_count = class_category_count;
                        selector.attribute_category_count = attribute_category_count;
                        selector.term_count =
                            selector.term_count.checked_add(1 + negated.term_count())?;
                        cursor = close.checked_add(1)?;
                        continue;
                    }
                    let nth_last_child = pseudo_class.eq_ignore_ascii_case("nth-last-child");
                    let nth_child = pseudo_class.eq_ignore_ascii_case("nth-child");
                    let nth_of_type = pseudo_class.eq_ignore_ascii_case("nth-of-type");
                    let nth_last_of_type = pseudo_class.eq_ignore_ascii_case("nth-last-of-type");
                    let language = pseudo_class.eq_ignore_ascii_case("lang");
                    if language {
                        if bytes.get(end) != Some(&b'(') {
                            return None;
                        }
                        let argument_start = end.checked_add(1)?;
                        let close_offset = source[argument_start..].find(')')?;
                        let close = argument_start.checked_add(close_offset)?;
                        let argument = source[argument_start..close].trim_matches(|character| {
                            matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
                        });
                        if consume_query_selector_css21_identifier(argument)? != argument.len() {
                            return None;
                        }
                        *terms.language_tags.get_mut(*terms.language_tag_count)? = Some(argument);
                        *terms.language_tag_count = terms.language_tag_count.checked_add(1)?;
                        selector.language_tag_count = selector.language_tag_count.checked_add(1)?;
                        selector.term_count += 1;
                        cursor = close.checked_add(1)?;
                        continue;
                    }
                    if nth_last_child || nth_child || nth_of_type || nth_last_of_type {
                        if bytes.get(end) != Some(&b'(') {
                            return None;
                        }
                        let argument_start = end.checked_add(1)?;
                        let close_offset = source[argument_start..].find(')')?;
                        let close = argument_start.checked_add(close_offset)?;
                        let formula = parse_nth_child_formula(&source[argument_start..close])?;
                        if nth_last_child {
                            *terms
                                .nth_last_child_formulas
                                .get_mut(*terms.nth_last_child_formula_count)? = Some(formula);
                            *terms.nth_last_child_formula_count =
                                terms.nth_last_child_formula_count.checked_add(1)?;
                            selector.nth_last_child_count =
                                selector.nth_last_child_count.checked_add(1)?;
                        } else if nth_child {
                            *terms
                                .nth_child_formulas
                                .get_mut(*terms.nth_child_formula_count)? = Some(formula);
                            *terms.nth_child_formula_count =
                                terms.nth_child_formula_count.checked_add(1)?;
                            selector.nth_child_count = selector.nth_child_count.checked_add(1)?;
                        } else if nth_of_type {
                            *terms
                                .nth_of_type_formulas
                                .get_mut(*terms.nth_of_type_formula_count)? = Some(formula);
                            *terms.nth_of_type_formula_count =
                                terms.nth_of_type_formula_count.checked_add(1)?;
                            selector.nth_of_type_count =
                                selector.nth_of_type_count.checked_add(1)?;
                        } else {
                            *terms
                                .nth_last_of_type_formulas
                                .get_mut(*terms.nth_last_of_type_formula_count)? = Some(formula);
                            *terms.nth_last_of_type_formula_count =
                                terms.nth_last_of_type_formula_count.checked_add(1)?;
                            selector.nth_last_of_type_count =
                                selector.nth_last_of_type_count.checked_add(1)?;
                        }
                        selector.term_count += 1;
                        cursor = close.checked_add(1)?;
                        continue;
                    }
                    let pseudo_class_flag = if pseudo_class.eq_ignore_ascii_case("empty") {
                        QUERY_SELECTOR_EMPTY
                    } else if pseudo_class.eq_ignore_ascii_case("root") {
                        QUERY_SELECTOR_ROOT
                    } else if pseudo_class.eq_ignore_ascii_case("checked") {
                        QUERY_SELECTOR_CHECKED
                    } else if pseudo_class.eq_ignore_ascii_case("indeterminate") {
                        QUERY_SELECTOR_INDETERMINATE
                    } else if pseudo_class.eq_ignore_ascii_case("enabled") {
                        QUERY_SELECTOR_ENABLED
                    } else if pseudo_class.eq_ignore_ascii_case("disabled") {
                        QUERY_SELECTOR_DISABLED
                    } else if pseudo_class.eq_ignore_ascii_case("required") {
                        QUERY_SELECTOR_REQUIRED
                    } else if pseudo_class.eq_ignore_ascii_case("optional") {
                        QUERY_SELECTOR_OPTIONAL
                    } else if pseudo_class.eq_ignore_ascii_case("link") {
                        QUERY_SELECTOR_LINK
                    } else if pseudo_class.eq_ignore_ascii_case("visited") {
                        QUERY_SELECTOR_VISITED
                    } else if pseudo_class.eq_ignore_ascii_case("target") {
                        QUERY_SELECTOR_TARGET
                    } else if pseudo_class.eq_ignore_ascii_case("focus") {
                        QUERY_SELECTOR_FOCUS
                    } else if pseudo_class.eq_ignore_ascii_case("focus-visible") {
                        QUERY_SELECTOR_FOCUS_VISIBLE
                    } else if pseudo_class.eq_ignore_ascii_case("focus-within") {
                        QUERY_SELECTOR_FOCUS_WITHIN
                    } else if pseudo_class.eq_ignore_ascii_case("hover") {
                        QUERY_SELECTOR_HOVER
                    } else if pseudo_class.eq_ignore_ascii_case("active") {
                        QUERY_SELECTOR_ACTIVE
                    } else if pseudo_class.eq_ignore_ascii_case("read-only") {
                        QUERY_SELECTOR_READ_ONLY
                    } else if pseudo_class.eq_ignore_ascii_case("read-write") {
                        QUERY_SELECTOR_READ_WRITE
                    } else if pseudo_class.eq_ignore_ascii_case("first-child") {
                        QUERY_SELECTOR_FIRST_CHILD
                    } else if pseudo_class.eq_ignore_ascii_case("last-child") {
                        QUERY_SELECTOR_LAST_CHILD
                    } else if pseudo_class.eq_ignore_ascii_case("only-child") {
                        QUERY_SELECTOR_ONLY_CHILD
                    } else if pseudo_class.eq_ignore_ascii_case("first-of-type") {
                        QUERY_SELECTOR_FIRST_OF_TYPE
                    } else if pseudo_class.eq_ignore_ascii_case("last-of-type") {
                        QUERY_SELECTOR_LAST_OF_TYPE
                    } else if pseudo_class.eq_ignore_ascii_case("only-of-type") {
                        QUERY_SELECTOR_ONLY_OF_TYPE
                    } else {
                        return None;
                    };
                    selector.pseudo_class_flags |= pseudo_class_flag;
                    selector.term_count += 1;
                    cursor = end;
                }
                _ => return None,
            }
        }

        (selector.tag_name.is_some()
            || selector.universal
            || selector.id_count != 0
            || selector.class_count != 0
            || selector.attribute_count != 0
            || selector.pseudo_class_flags != 0
            || selector.nth_child_count != 0
            || selector.nth_last_child_count != 0
            || selector.nth_of_type_count != 0
            || selector.nth_last_of_type_count != 0
            || selector.language_tag_count != 0
            || selector.negated_selector_count != 0)
            .then_some(selector)
    }

    fn into_negation(
        self,
        terms: &mut QuerySelectorTermPool<'_, 'a>,
    ) -> Option<QuerySelectorNegation<'a>> {
        if let Some(tag_name) = self.tag_name {
            return Some(QuerySelectorNegation::Type(tag_name));
        }
        if self.universal {
            return Some(QuerySelectorNegation::Universal);
        }
        if self.id_count == 1 {
            let id = terms.ids.get(self.id_start).copied().flatten()?;
            if self.id_start.checked_add(1)? != *terms.id_term_count {
                return None;
            }
            *terms.id_term_count = self.id_start;
            return Some(QuerySelectorNegation::Id(id));
        }
        if self.class_count == 1 {
            let class = terms.classes.get(self.class_start).copied().flatten()?;
            if self.class_start.checked_add(1)? != *terms.class_term_count {
                return None;
            }
            *terms.class_term_count = self.class_start;
            return Some(QuerySelectorNegation::Class(class));
        }
        if self.attribute_count == 1 {
            let attribute = terms
                .attributes
                .get(self.attribute_start)
                .copied()
                .flatten()?;
            if self.attribute_start.checked_add(1)? != *terms.attribute_term_count {
                return None;
            }
            *terms.attribute_term_count = self.attribute_start;
            return Some(QuerySelectorNegation::Attribute(attribute));
        }
        if self.nth_child_count == 1 {
            let formula = terms
                .nth_child_formulas
                .get(self.nth_child_start)
                .copied()
                .flatten()?;
            if self.nth_child_start.checked_add(1)? != *terms.nth_child_formula_count {
                return None;
            }
            *terms.nth_child_formula_count = self.nth_child_start;
            return Some(QuerySelectorNegation::NthChild(formula));
        }
        if self.nth_last_child_count == 1 {
            let formula = terms
                .nth_last_child_formulas
                .get(self.nth_last_child_start)
                .copied()
                .flatten()?;
            if self.nth_last_child_start.checked_add(1)? != *terms.nth_last_child_formula_count {
                return None;
            }
            *terms.nth_last_child_formula_count = self.nth_last_child_start;
            return Some(QuerySelectorNegation::NthLastChild(formula));
        }
        if self.nth_of_type_count == 1 {
            let formula = terms
                .nth_of_type_formulas
                .get(self.nth_of_type_start)
                .copied()
                .flatten()?;
            if self.nth_of_type_start.checked_add(1)? != *terms.nth_of_type_formula_count {
                return None;
            }
            *terms.nth_of_type_formula_count = self.nth_of_type_start;
            return Some(QuerySelectorNegation::NthOfType(formula));
        }
        if self.nth_last_of_type_count == 1 {
            let formula = terms
                .nth_last_of_type_formulas
                .get(self.nth_last_of_type_start)
                .copied()
                .flatten()?;
            if self.nth_last_of_type_start.checked_add(1)? != *terms.nth_last_of_type_formula_count
            {
                return None;
            }
            *terms.nth_last_of_type_formula_count = self.nth_last_of_type_start;
            return Some(QuerySelectorNegation::NthLastOfType(formula));
        }
        if self.language_tag_count == 1 {
            let language = terms
                .language_tags
                .get(self.language_tag_start)
                .copied()
                .flatten()?;
            if self.language_tag_start.checked_add(1)? != *terms.language_tag_count {
                return None;
            }
            *terms.language_tag_count = self.language_tag_start;
            return Some(QuerySelectorNegation::Language(language));
        }
        if self.pseudo_class_flags != 0 {
            return Some(QuerySelectorNegation::PseudoClass(self.pseudo_class_flags));
        }
        None
    }

    fn matches(
        &self,
        candidate: QuerySelectorMatchCandidate<'_>,
        terms: QuerySelectorMatchTerms<'_, '_>,
        formula_pools: QuerySelectorFormulaPools<'_>,
    ) -> Result<bool, DocumentBindingError> {
        let QuerySelectorMatchCandidate {
            document,
            node_id,
            element,
            state: element_state,
        } = candidate;
        let QuerySelectorMatchTerms {
            ids,
            classes,
            attributes,
            language_tags,
            negated_selectors,
            focus_target,
            focus_visible_target,
            target_target,
            hovered_elements,
            active_elements,
            focus_within_elements,
            language_source_cache,
            checked_option_cache,
            disabled_state_cache,
        } = terms;
        if self.pseudo_class_flags & QUERY_SELECTOR_VISITED != 0 {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_TARGET != 0 && target_target != Some(node_id) {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_FOCUS != 0 && focus_target != Some(node_id) {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_FOCUS_VISIBLE != 0
            && focus_visible_target != Some(node_id)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_FOCUS_WITHIN != 0
            && !query_selector_node_is_focus_within(focus_within_elements, node_id)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_HOVER != 0
            && !query_selector_node_is_hovered(hovered_elements, node_id)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_ACTIVE != 0
            && !query_selector_node_is_active(active_elements, node_id)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_EMPTY != 0 && !element_state.is_empty {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_ROOT != 0 && !element_state.is_root {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_CHECKED != 0
            && !query_selector_checked(document, node_id, element, checked_option_cache)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_INDETERMINATE != 0
            && !query_selector_indeterminate(document, node_id, element)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_ENABLED != 0
            && !query_selector_enabled_state(document, node_id, element, true, disabled_state_cache)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_DISABLED != 0
            && !query_selector_enabled_state(
                document,
                node_id,
                element,
                false,
                disabled_state_cache,
            )
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_REQUIRED != 0
            && !query_selector_required_state(element, true)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_OPTIONAL != 0
            && !query_selector_required_state(element, false)
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & (QUERY_SELECTOR_READ_ONLY | QUERY_SELECTOR_READ_WRITE) != 0 {
            let read_write =
                query_selector_read_write_state(document, node_id, element, disabled_state_cache);
            if self.pseudo_class_flags & QUERY_SELECTOR_READ_ONLY != 0 && read_write {
                return Ok(false);
            }
            if self.pseudo_class_flags & QUERY_SELECTOR_READ_WRITE != 0 && !read_write {
                return Ok(false);
            }
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_LINK != 0 && !query_selector_link(element) {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_FIRST_OF_TYPE != 0
            && element_state.element_type_index != 1
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_LAST_OF_TYPE != 0
            && element_state.element_type_index_from_end != 1
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_FIRST_CHILD != 0
            && !element_state.is_first_child
        {
            return Ok(false);
        }
        if !formula_pools.nth_last_child
            [self.nth_last_child_start..self.nth_last_child_start + self.nth_last_child_count]
            .iter()
            .flatten()
            .copied()
            .all(|formula| formula.matches(element_state.element_index_from_end))
        {
            return Ok(false);
        }
        if self.pseudo_class_flags & QUERY_SELECTOR_LAST_CHILD != 0 && !element_state.is_last_child
        {
            return Ok(false);
        }
        if !formula_pools.nth_child
            [self.nth_child_start..self.nth_child_start + self.nth_child_count]
            .iter()
            .flatten()
            .copied()
            .all(|formula| formula.matches(element_state.element_index))
        {
            return Ok(false);
        }
        if !formula_pools.nth_of_type
            [self.nth_of_type_start..self.nth_of_type_start + self.nth_of_type_count]
            .iter()
            .flatten()
            .copied()
            .all(|formula| formula.matches(element_state.element_type_index))
            || !formula_pools.nth_last_of_type[self.nth_last_of_type_start
                ..self.nth_last_of_type_start + self.nth_last_of_type_count]
                .iter()
                .flatten()
                .copied()
                .all(|formula| formula.matches(element_state.element_type_index_from_end))
        {
            return Ok(false);
        }
        if self
            .tag_name
            .is_some_and(|tag| !element.tag_name.eq_ignore_ascii_case(tag))
        {
            return Ok(false);
        }

        if ids[self.id_start..self.id_start + self.id_count]
            .iter()
            .flatten()
            .copied()
            .any(|expected| {
                !element.attributes.iter().any(|attribute| {
                    attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected
                })
            })
        {
            return Ok(false);
        }

        if !classes[self.class_start..self.class_start + self.class_count]
            .iter()
            .flatten()
            .copied()
            .all(|expected| {
                element.attributes.iter().any(|attribute| {
                    attribute.name.as_ref() == "class"
                        && attribute
                            .value
                            .split_ascii_whitespace()
                            .any(|token| token == expected)
                })
            })
        {
            return Ok(false);
        }

        if !attributes[self.attribute_start..self.attribute_start + self.attribute_count]
            .iter()
            .flatten()
            .copied()
            .all(|term| {
                element.attributes.iter().any(|attribute| {
                    attribute.name.as_ref().eq_ignore_ascii_case(term.name)
                        && term.matches_value(attribute.value.as_ref())
                })
            })
        {
            return Ok(false);
        }

        for expected in language_tags
            [self.language_tag_start..self.language_tag_start + self.language_tag_count]
            .iter()
            .flatten()
            .copied()
        {
            if !query_selector_language_matches(document, node_id, expected, language_source_cache)?
            {
                return Ok(false);
            }
        }
        for negated in negated_selectors
            [self.negated_selector_start..self.negated_selector_start + self.negated_selector_count]
            .iter()
            .flatten()
            .copied()
        {
            if negated.matches(candidate, terms, formula_pools)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn term_count(&self) -> usize {
        self.term_count
    }

    fn subject_requirements(
        &self,
        negated_selectors: &[Option<QuerySelectorNegation<'a>>; MAX_QUERY_SELECTOR_NEGATIONS],
    ) -> QuerySelectorSubjectRequirements {
        let mut requirements = QuerySelectorSubjectRequirements {
            pseudo_class_flags: self.pseudo_class_flags,
            nth_child: self.nth_child_count != 0,
            nth_last_child: self.nth_last_child_count != 0,
            nth_of_type: self.nth_of_type_count != 0,
            nth_last_of_type: self.nth_last_of_type_count != 0,
        };
        for negated in negated_selectors
            [self.negated_selector_start..self.negated_selector_start + self.negated_selector_count]
            .iter()
            .flatten()
            .copied()
        {
            requirements.include(negated.subject_requirements());
        }
        requirements
    }

    fn pseudo_class_only(pseudo_class_flags: u32) -> Self {
        Self {
            tag_name: None,
            universal: false,
            id_start: 0,
            term_count: 1,
            id_count: 0,
            id_category_count: 0,
            class_start: 0,
            class_count: 0,
            class_category_count: 0,
            attribute_start: 0,
            attribute_count: 0,
            attribute_category_count: 0,
            pseudo_class_flags,
            nth_child_start: 0,
            nth_child_count: 0,
            nth_last_child_start: 0,
            nth_last_child_count: 0,
            nth_of_type_start: 0,
            nth_of_type_count: 0,
            nth_last_of_type_start: 0,
            nth_last_of_type_count: 0,
            language_tag_start: 0,
            language_tag_count: 0,
            negated_selector_start: 0,
            negated_selector_count: 0,
        }
    }
}

impl QuerySelectorNegation<'_> {
    fn subject_requirements(self) -> QuerySelectorSubjectRequirements {
        let mut requirements = QuerySelectorSubjectRequirements::default();
        match self {
            Self::PseudoClass(flags) => requirements.pseudo_class_flags = flags,
            Self::NthChild(_) => requirements.nth_child = true,
            Self::NthLastChild(_) => requirements.nth_last_child = true,
            Self::NthOfType(_) => requirements.nth_of_type = true,
            Self::NthLastOfType(_) => requirements.nth_last_of_type = true,
            Self::Type(_)
            | Self::Universal
            | Self::Id(_)
            | Self::Class(_)
            | Self::Attribute(_)
            | Self::Language(_) => {}
        }
        requirements
    }

    fn matches(
        self,
        candidate: QuerySelectorMatchCandidate<'_>,
        terms: QuerySelectorMatchTerms<'_, '_>,
        formula_pools: QuerySelectorFormulaPools<'_>,
    ) -> Result<bool, DocumentBindingError> {
        let QuerySelectorMatchCandidate {
            document,
            node_id,
            element,
            state,
        } = candidate;
        match self {
            Self::Type(expected) => Ok(element.tag_name.eq_ignore_ascii_case(expected)),
            Self::Universal => Ok(true),
            Self::Id(expected) => Ok(element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "id" && attribute.value.as_ref() == expected
            })),
            Self::Class(expected) => Ok(element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "class"
                    && attribute
                        .value
                        .split_ascii_whitespace()
                        .any(|token| token == expected)
            })),
            Self::Attribute(term) => Ok(element.attributes.iter().any(|attribute| {
                attribute.name.as_ref().eq_ignore_ascii_case(term.name)
                    && term.matches_value(attribute.value.as_ref())
            })),
            Self::PseudoClass(flags) => SimpleQuerySelector::pseudo_class_only(flags).matches(
                candidate,
                terms,
                formula_pools,
            ),
            Self::NthChild(formula) => Ok(formula.matches(state.element_index)),
            Self::NthLastChild(formula) => Ok(formula.matches(state.element_index_from_end)),
            Self::NthOfType(formula) => Ok(formula.matches(state.element_type_index)),
            Self::NthLastOfType(formula) => Ok(formula.matches(state.element_type_index_from_end)),
            Self::Language(expected) => query_selector_language_matches(
                document,
                node_id,
                expected,
                terms.language_source_cache,
            ),
        }
    }
}

struct QuerySelectorList<'a> {
    branches: [Option<QuerySelectorBranch>; MAX_QUERY_SELECTOR_LIST_BRANCHES],
    branch_count: usize,
    has_adjacent_sibling_branches: bool,
    has_first_child_pseudo_class: bool,
    has_last_child_pseudo_class: bool,
    has_empty_pseudo_class: bool,
    has_root_pseudo_class: bool,
    has_target_pseudo_class: bool,
    has_focus_pseudo_class: bool,
    has_focus_visible_pseudo_class: bool,
    has_hover_pseudo_class: bool,
    has_active_pseudo_class: bool,
    has_focus_within_pseudo_class: bool,
    document_element: Option<NodeId>,
    target_target: Option<NodeId>,
    focus_target: Option<NodeId>,
    focus_visible_target: Option<NodeId>,
    hovered_elements: Vec<u64>,
    active_elements: Vec<u64>,
    focus_within_elements: Vec<u64>,
    has_nth_child_pseudo_class: bool,
    has_nth_last_child_pseudo_class: bool,
    has_nth_of_type_pseudo_class: bool,
    has_nth_last_of_type_pseudo_class: bool,
    has_first_of_type_pseudo_class: bool,
    has_last_of_type_pseudo_class: bool,
    compounds: [Option<SimpleQuerySelector<'a>>; MAX_QUERY_SELECTOR_LIST_COMPOUNDS],
    combinators: [Option<QuerySelectorCombinator>; MAX_QUERY_SELECTOR_LIST_COMPOUNDS],
    compound_count: usize,
    ids: [Option<&'a str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    id_term_count: usize,
    classes: [Option<&'a str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    class_term_count: usize,
    attributes: [Option<AttributeQueryTerm<'a>>; MAX_QUERY_SELECTOR_LIST_TERMS],
    attribute_term_count: usize,
    nth_child_formulas: [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_child_formula_count: usize,
    nth_last_child_formulas: [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_last_child_formula_count: usize,
    nth_of_type_formulas: [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_of_type_formula_count: usize,
    nth_last_of_type_formulas: [Option<NthChildFormula>; MAX_QUERY_SELECTOR_LIST_TERMS],
    nth_last_of_type_formula_count: usize,
    language_tags: [Option<&'a str>; MAX_QUERY_SELECTOR_LIST_TERMS],
    language_tag_count: usize,
    negated_selectors: [Option<QuerySelectorNegation<'a>>; MAX_QUERY_SELECTOR_NEGATIONS],
    negated_selector_count: usize,
    language_source_cache: RefCell<QuerySelectorLanguageSourceCache>,
    checked_option_cache: RefCell<QuerySelectorCheckedOptionCache>,
    disabled_state_cache: RefCell<QuerySelectorDisabledStateCache>,
}

const _: () = assert!(MAX_QUERY_SELECTOR_LIST_COMPOUNDS <= u16::BITS as usize);

const _: () = assert!(std::mem::size_of::<QuerySelectorList<'static>>() <= 64 * 1024);

impl<'a> ParsedQuerySelectorBranch<'a> {
    fn parse(source: &'a str, terms: &mut QuerySelectorTermPool<'_, 'a>) -> Option<Self> {
        let bytes = source.as_bytes();
        let mut branch = Self {
            compounds: [None; MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH],
            combinators: [None; MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH - 1],
            compound_count: 0,
        };
        let mut cursor = skip_query_selector_whitespace(bytes, 0);
        let mut function_depth = 0_usize;
        if cursor == bytes.len() {
            return None;
        }

        loop {
            let compound_start = cursor;
            let mut in_attribute = false;
            let mut quote = None;
            while let Some(byte) = bytes.get(cursor).copied() {
                if in_attribute {
                    if let Some(active_quote) = quote {
                        if byte == active_quote {
                            quote = None;
                        }
                    } else {
                        match byte {
                            b'\'' | b'"' => quote = Some(byte),
                            b']' => in_attribute = false,
                            _ => {}
                        }
                    }
                } else {
                    match byte {
                        b'[' => in_attribute = true,
                        b'(' => function_depth += 1,
                        b')' if function_depth != 0 => function_depth -= 1,
                        b'>' | b'+' | b'~' if function_depth == 0 => break,
                        byte if query_selector_whitespace(byte) && function_depth == 0 => break,
                        _ => {}
                    }
                }
                cursor += 1;
            }

            let compound =
                SimpleQuerySelector::parse(&source[compound_start..cursor], terms, true)?;
            *terms.total_terms = terms.total_terms.checked_add(compound.term_count())?;
            if *terms.total_terms > MAX_QUERY_SELECTOR_LIST_TERMS {
                return None;
            }
            let slot = branch.compounds.get_mut(branch.compound_count)?;
            *slot = Some(compound);
            branch.compound_count += 1;

            let next = skip_query_selector_whitespace(bytes, cursor);
            if next == bytes.len() {
                break;
            }

            let (combinator, next_compound) = if matches!(bytes[next], b'>' | b'+' | b'~') {
                let combinator = match bytes[next] {
                    b'>' => QuerySelectorCombinator::Child,
                    b'+' => QuerySelectorCombinator::AdjacentSibling,
                    b'~' => QuerySelectorCombinator::GeneralSibling,
                    _ => unreachable!("selector combinator byte was checked"),
                };
                (
                    combinator,
                    skip_query_selector_whitespace(bytes, next.checked_add(1)?),
                )
            } else if next > cursor {
                (QuerySelectorCombinator::Descendant, next)
            } else {
                return None;
            };
            if next_compound == bytes.len() {
                return None;
            }
            *branch
                .combinators
                .get_mut(branch.compound_count.checked_sub(1)?)? = Some(combinator);
            cursor = next_compound;
        }

        Some(branch)
    }
}

impl<'a> QuerySelectorList<'a> {
    fn parse(source: &'a str) -> Option<Self> {
        let mut list = Self {
            branches: [None; MAX_QUERY_SELECTOR_LIST_BRANCHES],
            branch_count: 0,
            has_adjacent_sibling_branches: false,
            has_first_child_pseudo_class: false,
            has_last_child_pseudo_class: false,
            has_empty_pseudo_class: false,
            has_root_pseudo_class: false,
            has_target_pseudo_class: false,
            has_focus_pseudo_class: false,
            has_focus_visible_pseudo_class: false,
            has_hover_pseudo_class: false,
            has_active_pseudo_class: false,
            has_focus_within_pseudo_class: false,
            document_element: None,
            target_target: None,
            focus_target: None,
            focus_visible_target: None,
            hovered_elements: Vec::new(),
            active_elements: Vec::new(),
            focus_within_elements: Vec::new(),
            has_nth_child_pseudo_class: false,
            has_nth_last_child_pseudo_class: false,
            has_nth_of_type_pseudo_class: false,
            has_nth_last_of_type_pseudo_class: false,
            has_first_of_type_pseudo_class: false,
            has_last_of_type_pseudo_class: false,
            compounds: [None; MAX_QUERY_SELECTOR_LIST_COMPOUNDS],
            combinators: [None; MAX_QUERY_SELECTOR_LIST_COMPOUNDS],
            compound_count: 0,
            ids: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            id_term_count: 0,
            classes: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            class_term_count: 0,
            attributes: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            attribute_term_count: 0,
            nth_child_formulas: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            nth_child_formula_count: 0,
            nth_last_child_formulas: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            nth_last_child_formula_count: 0,
            nth_of_type_formulas: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            nth_of_type_formula_count: 0,
            nth_last_of_type_formulas: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            nth_last_of_type_formula_count: 0,
            language_tags: [None; MAX_QUERY_SELECTOR_LIST_TERMS],
            language_tag_count: 0,
            negated_selectors: [None; MAX_QUERY_SELECTOR_NEGATIONS],
            negated_selector_count: 0,
            language_source_cache: RefCell::new(QuerySelectorLanguageSourceCache::default()),
            checked_option_cache: RefCell::new(QuerySelectorCheckedOptionCache::default()),
            disabled_state_cache: RefCell::new(QuerySelectorDisabledStateCache::default()),
        };
        let mut branch_start = 0;
        let mut total_terms = 0_usize;

        loop {
            let separator = next_query_selector_list_separator(source, branch_start);
            let branch_end = separator.unwrap_or(source.len());
            let parsed_branch = {
                let mut terms = QuerySelectorTermPool {
                    ids: &mut list.ids,
                    id_term_count: &mut list.id_term_count,
                    classes: &mut list.classes,
                    class_term_count: &mut list.class_term_count,
                    attributes: &mut list.attributes,
                    attribute_term_count: &mut list.attribute_term_count,
                    nth_child_formulas: &mut list.nth_child_formulas,
                    nth_child_formula_count: &mut list.nth_child_formula_count,
                    nth_last_child_formulas: &mut list.nth_last_child_formulas,
                    nth_last_child_formula_count: &mut list.nth_last_child_formula_count,
                    nth_of_type_formulas: &mut list.nth_of_type_formulas,
                    nth_of_type_formula_count: &mut list.nth_of_type_formula_count,
                    nth_last_of_type_formulas: &mut list.nth_last_of_type_formulas,
                    nth_last_of_type_formula_count: &mut list.nth_last_of_type_formula_count,
                    language_tags: &mut list.language_tags,
                    language_tag_count: &mut list.language_tag_count,
                    negated_selectors: &mut list.negated_selectors,
                    negated_selector_count: &mut list.negated_selector_count,
                    total_terms: &mut total_terms,
                };
                ParsedQuerySelectorBranch::parse(&source[branch_start..branch_end], &mut terms)?
            };
            let next_compound_count = list
                .compound_count
                .checked_add(parsed_branch.compound_count)?;
            if total_terms > MAX_QUERY_SELECTOR_LIST_TERMS
                || next_compound_count > MAX_QUERY_SELECTOR_LIST_COMPOUNDS
            {
                return None;
            }
            let compound_start = list.compound_count;
            for index in 0..parsed_branch.compound_count {
                list.compounds[compound_start + index] = parsed_branch.compounds[index];
                let compound = parsed_branch.compounds[index]
                    .expect("parsed selector branches contain every compound");
                let requirements = compound.subject_requirements(&list.negated_selectors);
                list.has_first_child_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_FIRST_CHILD != 0;
                list.has_last_child_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_LAST_CHILD != 0;
                list.has_empty_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_EMPTY != 0;
                list.has_root_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_ROOT != 0;
                list.has_target_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_TARGET != 0;
                list.has_focus_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_FOCUS != 0;
                list.has_focus_visible_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_FOCUS_VISIBLE != 0;
                list.has_hover_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_HOVER != 0;
                list.has_active_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_ACTIVE != 0;
                list.has_focus_within_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_FOCUS_WITHIN != 0;
                list.has_nth_child_pseudo_class |= requirements.nth_child;
                list.has_nth_last_child_pseudo_class |= requirements.nth_last_child;
                list.has_nth_of_type_pseudo_class |= requirements.nth_of_type;
                list.has_nth_last_of_type_pseudo_class |= requirements.nth_last_of_type;
                list.has_first_of_type_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_FIRST_OF_TYPE != 0;
                list.has_last_of_type_pseudo_class |=
                    requirements.pseudo_class_flags & QUERY_SELECTOR_LAST_OF_TYPE != 0;
                if index + 1 < parsed_branch.compound_count {
                    list.combinators[compound_start + index] = parsed_branch.combinators[index];
                }
            }
            let has_adjacent_sibling = parsed_branch.combinators
                [..parsed_branch.compound_count.saturating_sub(1)]
                .iter()
                .flatten()
                .any(|combinator| matches!(combinator, QuerySelectorCombinator::AdjacentSibling));
            let has_general_sibling = parsed_branch.combinators
                [..parsed_branch.compound_count.saturating_sub(1)]
                .iter()
                .flatten()
                .any(|combinator| matches!(combinator, QuerySelectorCombinator::GeneralSibling));
            let has_position_pseudo_class = parsed_branch.compounds[..parsed_branch.compound_count]
                .iter()
                .flatten()
                .any(|compound| {
                    compound
                        .subject_requirements(&list.negated_selectors)
                        .has_position_pseudo_class()
                });
            *list.branches.get_mut(list.branch_count)? = Some(QuerySelectorBranch {
                compound_start,
                compound_count: parsed_branch.compound_count,
                has_adjacent_sibling,
                has_general_sibling,
                has_position_pseudo_class,
            });
            list.has_adjacent_sibling_branches |=
                has_adjacent_sibling && !has_general_sibling && !has_position_pseudo_class;
            list.branch_count += 1;
            list.compound_count = next_compound_count;

            match separator {
                Some(separator) => branch_start = separator + 1,
                None => break,
            }
        }

        Some(list)
    }

    fn bind_document(
        &mut self,
        document: &Document,
        target_target: Option<NodeId>,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        hover_target: Option<NodeId>,
        active_target: Option<NodeId>,
    ) {
        self.target_target = if self.has_target_pseudo_class {
            target_target.filter(|target| query_selector_node_is_connected(document, *target))
        } else {
            None
        };
        self.focus_visible_target = if self.has_focus_visible_pseudo_class {
            focus_visible_target.filter(|visible| {
                Some(*visible) == focus_target
                    && query_selector_node_is_connected(document, *visible)
            })
        } else {
            None
        };
        self.focus_target = if self.has_focus_pseudo_class || self.has_focus_within_pseudo_class {
            focus_target.filter(|focus| query_selector_node_is_connected(document, *focus))
        } else {
            None
        };
        self.hovered_elements.clear();
        if self.has_hover_pseudo_class {
            if let Some(hover_target) = hover_target {
                if matches!(
                    document.node(hover_target).map(Node::kind),
                    Some(NodeKind::Element(_))
                ) {
                    self.hovered_elements
                        .resize(document.len().div_ceil(QUERY_SELECTOR_NODE_STATE_BITS), 0);
                    if !query_selector_mark_hovered_elements(
                        document,
                        hover_target,
                        &mut self.hovered_elements,
                    ) {
                        self.hovered_elements.fill(0);
                    }
                }
            }
        }
        self.active_elements.clear();
        if self.has_active_pseudo_class {
            if let Some(active_target) = active_target {
                if matches!(
                    document.node(active_target).map(Node::kind),
                    Some(NodeKind::Element(_))
                ) {
                    self.active_elements
                        .resize(document.len().div_ceil(QUERY_SELECTOR_NODE_STATE_BITS), 0);
                    if !query_selector_mark_active_elements(
                        document,
                        active_target,
                        &mut self.active_elements,
                    ) {
                        self.active_elements.fill(0);
                    }
                }
            }
        }
        self.focus_within_elements.clear();
        if self.has_focus_within_pseudo_class {
            if let Some(focus_target) = self.focus_target {
                if matches!(
                    document.node(focus_target).map(Node::kind),
                    Some(NodeKind::Element(_))
                ) {
                    self.focus_within_elements
                        .resize(document.len().div_ceil(QUERY_SELECTOR_NODE_STATE_BITS), 0);
                    if !query_selector_mark_focus_within_elements(
                        document,
                        focus_target,
                        &mut self.focus_within_elements,
                    ) {
                        self.focus_within_elements.fill(0);
                    }
                }
            }
        }
        self.document_element = if self.has_root_pseudo_class {
            document.children(document.root()).find(|child_id| {
                matches!(
                    document.node(*child_id).map(Node::kind),
                    Some(NodeKind::Element(_))
                )
            })
        } else {
            None
        };
    }

    fn match_terms<'query>(&'query self) -> QuerySelectorMatchTerms<'query, 'a> {
        QuerySelectorMatchTerms {
            ids: &self.ids,
            classes: &self.classes,
            attributes: &self.attributes,
            language_tags: &self.language_tags,
            negated_selectors: &self.negated_selectors,
            focus_target: self.focus_target,
            focus_visible_target: self.focus_visible_target,
            target_target: self.target_target,
            hovered_elements: &self.hovered_elements,
            active_elements: &self.active_elements,
            focus_within_elements: &self.focus_within_elements,
            language_source_cache: &self.language_source_cache,
            checked_option_cache: &self.checked_option_cache,
            disabled_state_cache: &self.disabled_state_cache,
        }
    }

    fn has_frame_matching_branches(&self) -> bool {
        self.branches[..self.branch_count]
            .iter()
            .flatten()
            .any(|branch| {
                branch.has_position_pseudo_class
                    || branch.compound_count > 1
                        && (!branch.has_adjacent_sibling || branch.has_general_sibling)
            })
    }

    fn element_match_state(
        &self,
        document: &Document,
        node_id: NodeId,
        element_index: u16,
        element_index_from_end: u16,
        element_type_index: u16,
        element_type_index_from_end: u16,
    ) -> Result<QuerySelectorElementState, DocumentBindingError> {
        let is_first_child = !self.has_first_child_pseudo_class
            || previous_element_sibling(document, node_id)?.is_none();
        let is_last_child =
            !self.has_last_child_pseudo_class || next_element_sibling(document, node_id)?.is_none();
        Ok(QuerySelectorElementState {
            is_first_child,
            is_last_child,
            is_empty: !self.has_empty_pseudo_class || element_is_empty(document, node_id)?,
            is_root: !self.has_root_pseudo_class || self.document_element == Some(node_id),
            element_index,
            element_index_from_end,
            element_type_index,
            element_type_index_from_end,
        })
    }

    fn matches_single_compounds(
        &self,
        document: &Document,
        node_id: NodeId,
    ) -> Result<bool, DocumentBindingError> {
        for branch in self.branches[..self.branch_count].iter().flatten() {
            if branch.compound_count == 1 {
                let compound = self.compounds[branch.compound_start]
                    .expect("parsed selector branches contain every compound");
                if self.compound_matches_node(compound, document, node_id)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn matching_prefixes(
        &self,
        candidate: QuerySelectorMatchCandidate<'_>,
        parent_prefixes: u16,
        ancestor_prefixes: u16,
        previous_element_prefixes: u16,
        preceding_element_prefixes: u16,
    ) -> Result<u16, DocumentBindingError> {
        let mut matching_prefixes = 0;
        for branch in self.branches[..self.branch_count].iter().flatten() {
            if branch.has_adjacent_sibling
                && !branch.has_general_sibling
                && !branch.has_position_pseudo_class
            {
                continue;
            }
            for compound_index in 0..branch.compound_count {
                let selector_index = branch.compound_start + compound_index;
                let compound = self.compounds[selector_index]
                    .expect("parsed selector branches contain every compound");
                if !compound.matches(
                    candidate,
                    self.match_terms(),
                    QuerySelectorFormulaPools {
                        nth_child: &self.nth_child_formulas,
                        nth_last_child: &self.nth_last_child_formulas,
                        nth_of_type: &self.nth_of_type_formulas,
                        nth_last_of_type: &self.nth_last_of_type_formulas,
                    },
                )? {
                    continue;
                }
                let relation_matches = if compound_index == 0 {
                    true
                } else {
                    let previous_prefix = 1_u16 << (selector_index - 1);
                    match self.combinators[selector_index - 1]
                        .expect("parsed selector compounds have a relation")
                    {
                        QuerySelectorCombinator::Descendant => {
                            ancestor_prefixes & previous_prefix != 0
                        }
                        QuerySelectorCombinator::Child => parent_prefixes & previous_prefix != 0,
                        QuerySelectorCombinator::AdjacentSibling => {
                            previous_element_prefixes & previous_prefix != 0
                        }
                        QuerySelectorCombinator::GeneralSibling => {
                            preceding_element_prefixes & previous_prefix != 0
                        }
                    }
                };
                if relation_matches {
                    matching_prefixes |= 1_u16 << selector_index;
                }
            }
        }
        Ok(matching_prefixes)
    }

    fn matches_frame(&self, frame: QuerySelectorMatchFrame) -> bool {
        self.branches[..self.branch_count]
            .iter()
            .flatten()
            .any(|branch| {
                if branch.has_adjacent_sibling
                    && !branch.has_general_sibling
                    && !branch.has_position_pseudo_class
                {
                    return false;
                }
                let last_prefix = 1_u16 << (branch.compound_start + branch.compound_count - 1);
                frame.matching_prefixes & last_prefix != 0
            })
    }

    fn matches_adjacent_sibling_branches(
        &self,
        document: &Document,
        subject: NodeId,
    ) -> Result<bool, DocumentBindingError> {
        for branch in self.branches[..self.branch_count].iter().flatten() {
            if branch.has_adjacent_sibling
                && !branch.has_general_sibling
                && !branch.has_position_pseudo_class
                && self.matches_adjacent_sibling_branch(document, *branch, subject)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn matches_adjacent_sibling_branch(
        &self,
        document: &Document,
        branch: QuerySelectorBranch,
        subject: NodeId,
    ) -> Result<bool, DocumentBindingError> {
        let mut current_node = subject;
        let mut compound_index = branch.compound_count - 1;
        let mut backtracks = [None; MAX_QUERY_SELECTOR_LIST_COMPOUNDS_PER_BRANCH - 1];
        let mut backtrack_count = 0;

        'matching: loop {
            let compound = self.compounds[branch.compound_start + compound_index]
                .expect("parsed selector branches contain every compound");
            if self.compound_matches_node(compound, document, current_node)? {
                if compound_index == 0 {
                    return Ok(true);
                }

                let relation_index = compound_index;
                let relation = self.combinators[branch.compound_start + relation_index - 1]
                    .expect("parsed selector compounds have a relation");
                match relation {
                    QuerySelectorCombinator::Child => {
                        let parent = document
                            .node(current_node)
                            .ok_or(DocumentBindingError::InvalidNode)?
                            .parent();
                        if let Some(parent) = parent {
                            let previous_compound = self.compounds
                                [branch.compound_start + relation_index - 1]
                                .expect("parsed selector branches contain every compound");
                            if self.compound_matches_node(previous_compound, document, parent)? {
                                current_node = parent;
                                compound_index -= 1;
                                continue;
                            }
                        }
                    }
                    QuerySelectorCombinator::AdjacentSibling => {
                        if let Some(previous) = previous_element_sibling(document, current_node)? {
                            let previous_compound = self.compounds
                                [branch.compound_start + relation_index - 1]
                                .expect("parsed selector branches contain every compound");
                            if self.compound_matches_node(previous_compound, document, previous)? {
                                current_node = previous;
                                compound_index -= 1;
                                continue;
                            }
                        }
                    }
                    QuerySelectorCombinator::GeneralSibling => {
                        unreachable!("general sibling branches use the streaming matcher");
                    }
                    QuerySelectorCombinator::Descendant => {
                        let previous_compound = self.compounds
                            [branch.compound_start + relation_index - 1]
                            .expect("parsed selector branches contain every compound");
                        let mut ancestor = document
                            .node(current_node)
                            .ok_or(DocumentBindingError::InvalidNode)?
                            .parent();
                        while let Some(ancestor_id) = ancestor {
                            if self.compound_matches_node(
                                previous_compound,
                                document,
                                ancestor_id,
                            )? {
                                let next_ancestor = document
                                    .node(ancestor_id)
                                    .ok_or(DocumentBindingError::InvalidNode)?
                                    .parent();
                                if next_ancestor.is_some() {
                                    backtracks[backtrack_count] =
                                        Some(QuerySelectorBacktrackFrame {
                                            relation_index: relation_index as u8,
                                            next_ancestor,
                                        });
                                    backtrack_count += 1;
                                }
                                current_node = ancestor_id;
                                compound_index -= 1;
                                continue 'matching;
                            }
                            ancestor = document
                                .node(ancestor_id)
                                .ok_or(DocumentBindingError::InvalidNode)?
                                .parent();
                        }
                    }
                }
            }

            let mut resumed = false;
            while backtrack_count > 0 {
                let frame = backtracks[backtrack_count - 1]
                    .as_mut()
                    .expect("active selector backtracking frames are initialized");
                let relation_index = usize::from(frame.relation_index);
                let previous_compound = self.compounds[branch.compound_start + relation_index - 1]
                    .expect("parsed selector branches contain every compound");
                let mut ancestor = frame.next_ancestor;
                let mut matching_ancestor = None;
                while let Some(ancestor_id) = ancestor {
                    if self.compound_matches_node(previous_compound, document, ancestor_id)? {
                        matching_ancestor = Some(ancestor_id);
                        break;
                    }
                    ancestor = document
                        .node(ancestor_id)
                        .ok_or(DocumentBindingError::InvalidNode)?
                        .parent();
                }

                if let Some(ancestor_id) = matching_ancestor {
                    frame.next_ancestor = document
                        .node(ancestor_id)
                        .ok_or(DocumentBindingError::InvalidNode)?
                        .parent();
                    current_node = ancestor_id;
                    compound_index = relation_index - 1;
                    resumed = true;
                    break;
                }
                backtracks[backtrack_count - 1] = None;
                backtrack_count -= 1;
            }
            if !resumed {
                return Ok(false);
            }
        }
    }

    fn compound_matches_node(
        &self,
        compound: SimpleQuerySelector<'_>,
        document: &Document,
        node_id: NodeId,
    ) -> Result<bool, DocumentBindingError> {
        let node = document
            .node(node_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        let NodeKind::Element(element) = node.kind() else {
            return Ok(false);
        };
        let requirements = compound.subject_requirements(&self.negated_selectors);
        let element_index = if !requirements.nth_child {
            1
        } else {
            element_sibling_index(document, node_id)?
        };
        let element_index_from_end = if !requirements.nth_last_child {
            1
        } else {
            element_sibling_index_from_end(document, node_id)?
        };
        let from_type_start = requirements.nth_of_type
            || requirements.pseudo_class_flags & QUERY_SELECTOR_FIRST_OF_TYPE != 0;
        let from_type_end = requirements.nth_last_of_type
            || requirements.pseudo_class_flags & QUERY_SELECTOR_LAST_OF_TYPE != 0;
        let (element_type_index, element_type_index_from_end) = if from_type_start || from_type_end
        {
            element_type_sibling_positions(document, node_id, from_type_start, from_type_end)?
        } else {
            (0, 0)
        };
        let element_state = QuerySelectorElementState {
            is_first_child: requirements.pseudo_class_flags & QUERY_SELECTOR_FIRST_CHILD == 0
                || previous_element_sibling(document, node_id)?.is_none(),
            is_last_child: requirements.pseudo_class_flags & QUERY_SELECTOR_LAST_CHILD == 0
                || next_element_sibling(document, node_id)?.is_none(),
            is_empty: requirements.pseudo_class_flags & QUERY_SELECTOR_EMPTY == 0
                || element_is_empty(document, node_id)?,
            is_root: requirements.pseudo_class_flags & QUERY_SELECTOR_ROOT == 0
                || self.document_element == Some(node_id),
            element_index,
            element_index_from_end,
            element_type_index,
            element_type_index_from_end,
        };
        compound.matches(
            QuerySelectorMatchCandidate {
                document,
                node_id,
                element,
                state: element_state,
            },
            self.match_terms(),
            QuerySelectorFormulaPools {
                nth_child: &self.nth_child_formulas,
                nth_last_child: &self.nth_last_child_formulas,
                nth_of_type: &self.nth_of_type_formulas,
                nth_last_of_type: &self.nth_last_of_type_formulas,
            },
        )
    }
}

fn query_selector_node_is_connected(document: &Document, node_id: NodeId) -> bool {
    let mut current = Some(node_id);
    while let Some(current_id) = current {
        if current_id == document.root() {
            return true;
        }
        current = document.node(current_id).and_then(Node::parent);
    }
    false
}

fn query_selector_node_is_hovered(hovered_elements: &[u64], node_id: NodeId) -> bool {
    hovered_elements
        .get(node_id.index() / QUERY_SELECTOR_NODE_STATE_BITS)
        .is_some_and(|bits| {
            bits & (1_u64 << (node_id.index() % QUERY_SELECTOR_NODE_STATE_BITS)) != 0
        })
}

fn query_selector_mark_hovered_elements(
    document: &Document,
    hover_target: NodeId,
    hovered_elements: &mut [u64],
) -> bool {
    let mut current = Some(hover_target);
    for _ in 0..document.len() {
        let Some(node_id) = current else {
            return false;
        };
        if node_id == document.root() {
            return true;
        }
        let Some(node) = document.node(node_id) else {
            return false;
        };
        if matches!(node.kind(), NodeKind::Element(_)) {
            let index = node_id.index();
            let Some(bits) = hovered_elements.get_mut(index / QUERY_SELECTOR_NODE_STATE_BITS)
            else {
                return false;
            };
            *bits |= 1_u64 << (index % QUERY_SELECTOR_NODE_STATE_BITS);
        }
        current = node.parent();
    }
    false
}

fn query_selector_node_is_active(active_elements: &[u64], node_id: NodeId) -> bool {
    active_elements
        .get(node_id.index() / QUERY_SELECTOR_NODE_STATE_BITS)
        .is_some_and(|bits| {
            bits & (1_u64 << (node_id.index() % QUERY_SELECTOR_NODE_STATE_BITS)) != 0
        })
}

fn query_selector_node_is_focus_within(focus_within_elements: &[u64], node_id: NodeId) -> bool {
    focus_within_elements
        .get(node_id.index() / QUERY_SELECTOR_NODE_STATE_BITS)
        .is_some_and(|bits| {
            bits & (1_u64 << (node_id.index() % QUERY_SELECTOR_NODE_STATE_BITS)) != 0
        })
}

fn query_selector_mark_active_elements(
    document: &Document,
    active_target: NodeId,
    active_elements: &mut [u64],
) -> bool {
    let mut current = Some(active_target);
    for _ in 0..document.len() {
        let Some(node_id) = current else {
            return false;
        };
        if node_id == document.root() {
            return true;
        }
        let Some(node) = document.node(node_id) else {
            return false;
        };
        if matches!(node.kind(), NodeKind::Element(_)) {
            let index = node_id.index();
            let Some(bits) = active_elements.get_mut(index / QUERY_SELECTOR_NODE_STATE_BITS) else {
                return false;
            };
            *bits |= 1_u64 << (index % QUERY_SELECTOR_NODE_STATE_BITS);
        }
        current = node.parent();
    }
    false
}

fn query_selector_mark_focus_within_elements(
    document: &Document,
    focus_target: NodeId,
    focus_within_elements: &mut [u64],
) -> bool {
    let mut current = Some(focus_target);
    for _ in 0..document.len() {
        let Some(node_id) = current else {
            return false;
        };
        if node_id == document.root() {
            return true;
        }
        let Some(node) = document.node(node_id) else {
            return false;
        };
        if matches!(node.kind(), NodeKind::Element(_)) {
            let index = node_id.index();
            let Some(bits) = focus_within_elements.get_mut(index / QUERY_SELECTOR_NODE_STATE_BITS)
            else {
                return false;
            };
            *bits |= 1_u64 << (index % QUERY_SELECTOR_NODE_STATE_BITS);
        }
        current = node.parent();
    }
    false
}

fn clear_disconnected_selector_targets(state: &mut BindingState) {
    let Some(document) = state.document.as_ref() else {
        state.focus_target = None;
        state.focus_visible_target = None;
        state.hover_target = None;
        state.active_target = None;
        return;
    };
    if state.focus_target.is_some_and(|target| {
        !matches!(
            document.node(target).map(Node::kind),
            Some(NodeKind::Element(_))
        ) || !query_selector_node_is_connected(document, target)
    }) {
        state.focus_target = None;
        state.focus_visible_target = None;
    }
    if state.focus_visible_target.is_some_and(|target| {
        state.focus_target != Some(target)
            || !matches!(
                document.node(target).map(Node::kind),
                Some(NodeKind::Element(_))
            )
            || !query_selector_node_is_connected(document, target)
    }) {
        state.focus_visible_target = None;
    }
    if state.hover_target.is_some_and(|target| {
        !matches!(
            document.node(target).map(Node::kind),
            Some(NodeKind::Element(_))
        ) || !query_selector_node_is_connected(document, target)
    }) {
        state.hover_target = None;
    }
    if state.active_target.is_some_and(|target| {
        !matches!(
            document.node(target).map(Node::kind),
            Some(NodeKind::Element(_))
        ) || !query_selector_node_is_connected(document, target)
    }) {
        state.active_target = None;
    }
}

fn element_is_empty(document: &Document, node_id: NodeId) -> Result<bool, DocumentBindingError> {
    let mut child = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .first_child();
    while let Some(child_id) = child {
        let child_node = document
            .node(child_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        match child_node.kind() {
            NodeKind::Element(_) => return Ok(false),
            NodeKind::Text(text) if !text.is_empty() => return Ok(false),
            NodeKind::Document | NodeKind::Text(_) => {}
        }
        child = child_node.next_sibling();
    }
    Ok(true)
}

fn query_selector_checked(
    document: &Document,
    node_id: NodeId,
    element: &ElementData,
    checked_option_cache: &RefCell<QuerySelectorCheckedOptionCache>,
) -> bool {
    if element.tag_name.eq_ignore_ascii_case("input") {
        if query_selector_input_has_type(element, "checkbox")
            && document.input_indeterminate(node_id) == Some(true)
        {
            return false;
        }
        return document.input_checkedness(node_id) == Some(true);
    }
    element.tag_name.eq_ignore_ascii_case("option")
        && checked_option_cache
            .borrow_mut()
            .contains(document, node_id)
}

fn query_selector_indeterminate(
    document: &Document,
    node_id: NodeId,
    element: &ElementData,
) -> bool {
    if query_selector_input_has_type(element, "checkbox") {
        return document.input_indeterminate(node_id) == Some(true);
    }
    if query_selector_input_has_type(element, "radio") {
        return document.radio_group_has_checked_member(node_id) == Some(false);
    }
    element.tag_name.eq_ignore_ascii_case("progress")
        && !element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("value"))
}

fn query_selector_input_has_type(element: &ElementData, input_type: &str) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case(input_type))
}

fn query_selector_required_state(element: &ElementData, required: bool) -> bool {
    if !element.required_attribute_applies() {
        return false;
    }

    let has_required_attribute = element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("required"));
    has_required_attribute == required
}

fn query_selector_link(element: &ElementData) -> bool {
    (element.tag_name.eq_ignore_ascii_case("a") || element.tag_name.eq_ignore_ascii_case("area"))
        && element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("href"))
}

fn query_selector_read_write_state(
    document: &Document,
    node_id: NodeId,
    element: &ElementData,
    disabled_state_cache: &RefCell<QuerySelectorDisabledStateCache>,
) -> bool {
    document.text_control_is_read_only(node_id) == Some(false)
        && query_selector_enabled_state(document, node_id, element, true, disabled_state_cache)
}

fn query_selector_enabled_state(
    document: &Document,
    node_id: NodeId,
    element: &ElementData,
    enabled: bool,
    disabled_state_cache: &RefCell<QuerySelectorDisabledStateCache>,
) -> bool {
    if ![
        "button", "input", "select", "textarea", "fieldset", "optgroup", "option",
    ]
    .iter()
    .any(|tag| element.tag_name.eq_ignore_ascii_case(tag))
    {
        return false;
    }
    disabled_state_cache
        .borrow_mut()
        .is_disabled(document, node_id, element)
        != enabled
}

fn has_query_selector_disabled_attribute(element: &ElementData) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("disabled"))
}

fn query_selector_bit_is_set(bits: &[u64], node_id: NodeId) -> bool {
    bits.get(node_id.index() / QUERY_SELECTOR_NODE_STATE_BITS)
        .is_some_and(|word| {
            word & (1_u64 << (node_id.index() % QUERY_SELECTOR_NODE_STATE_BITS)) != 0
        })
}

fn set_query_selector_bit(bits: &mut [u64], node_id: NodeId, value: bool) {
    let Some(word) = bits.get_mut(node_id.index() / QUERY_SELECTOR_NODE_STATE_BITS) else {
        return;
    };
    let mask = 1_u64 << (node_id.index() % QUERY_SELECTOR_NODE_STATE_BITS);
    if value {
        *word |= mask;
    } else {
        *word &= !mask;
    }
}

fn query_selector_language_matches(
    document: &Document,
    node_id: NodeId,
    expected: &str,
    source_cache: &RefCell<QuerySelectorLanguageSourceCache>,
) -> Result<bool, DocumentBindingError> {
    let Some(source_id) = source_cache.borrow_mut().source_for(document, node_id)? else {
        return Ok(false);
    };
    let node = document
        .node(source_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    let NodeKind::Element(element) = node.kind() else {
        return Ok(false);
    };
    let Some(language) = element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("lang"))
        .map(|attribute| attribute.value.as_ref())
    else {
        return Ok(false);
    };

    Ok(language.eq_ignore_ascii_case(expected)
        || language.get(..expected.len()).is_some_and(|prefix| {
            prefix.eq_ignore_ascii_case(expected)
                && language.as_bytes().get(expected.len()) == Some(&b'-')
        }))
}

fn query_selector_language_source(
    document: &Document,
    node_id: NodeId,
) -> Result<Option<NodeId>, DocumentBindingError> {
    let mut current = Some(node_id);
    while let Some(ancestor_id) = current {
        let node = document
            .node(ancestor_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if matches!(node.kind(), NodeKind::Element(element)
            if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("lang")))
        {
            return Ok(Some(ancestor_id));
        }
        current = node.parent();
    }
    Ok(None)
}

fn element_child_count(document: &Document, node_id: NodeId) -> Result<u16, DocumentBindingError> {
    let mut count = 0_u16;
    let mut child = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .first_child();
    while let Some(child_id) = child {
        let node = document
            .node(child_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if matches!(node.kind(), NodeKind::Element(_)) {
            count = count
                .checked_add(1)
                .ok_or(DocumentBindingError::InvalidNode)?;
        }
        child = node.next_sibling();
    }
    Ok(count)
}

fn element_sibling_index(
    document: &Document,
    node_id: NodeId,
) -> Result<u16, DocumentBindingError> {
    let mut index = 1_u16;
    let mut previous = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .previous_sibling();
    while let Some(previous_id) = previous {
        let node = document
            .node(previous_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if matches!(node.kind(), NodeKind::Element(_)) {
            index = index
                .checked_add(1)
                .ok_or(DocumentBindingError::InvalidNode)?;
        }
        previous = node.previous_sibling();
    }
    Ok(index)
}

fn element_sibling_index_from_end(
    document: &Document,
    node_id: NodeId,
) -> Result<u16, DocumentBindingError> {
    let mut index = 1_u16;
    let mut next = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .next_sibling();
    while let Some(next_id) = next {
        let node = document
            .node(next_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if matches!(node.kind(), NodeKind::Element(_)) {
            index = index
                .checked_add(1)
                .ok_or(DocumentBindingError::InvalidNode)?;
        }
        next = node.next_sibling();
    }
    Ok(index)
}

fn element_type_sibling_positions(
    document: &Document,
    node_id: NodeId,
    from_start: bool,
    from_end: bool,
) -> Result<(u16, u16), DocumentBindingError> {
    let node = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    let NodeKind::Element(element) = node.kind() else {
        return Err(DocumentBindingError::InvalidNode);
    };

    let count_matching_siblings = |mut sibling: Option<NodeId>, reverse: bool| {
        let mut index = 1_u16;
        while let Some(sibling_id) = sibling {
            let sibling_node = document
                .node(sibling_id)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if matches!(sibling_node.kind(), NodeKind::Element(sibling_element) if sibling_element.tag_name.eq_ignore_ascii_case(&element.tag_name))
            {
                index = index
                    .checked_add(1)
                    .ok_or(DocumentBindingError::InvalidNode)?;
            }
            sibling = if reverse {
                sibling_node.next_sibling()
            } else {
                sibling_node.previous_sibling()
            };
        }
        Ok::<_, DocumentBindingError>(index)
    };

    let position_from_start = if from_start {
        count_matching_siblings(node.previous_sibling(), false)?
    } else {
        0
    };
    let position_from_end = if from_end {
        count_matching_siblings(node.next_sibling(), true)?
    } else {
        0
    };
    Ok((position_from_start, position_from_end))
}

fn previous_element_sibling(
    document: &Document,
    node_id: NodeId,
) -> Result<Option<NodeId>, DocumentBindingError> {
    let mut previous = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .previous_sibling();
    while let Some(previous_id) = previous {
        let node = document
            .node(previous_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if matches!(node.kind(), NodeKind::Element(_)) {
            return Ok(Some(previous_id));
        }
        previous = node.previous_sibling();
    }
    Ok(None)
}

fn next_element_sibling(
    document: &Document,
    node_id: NodeId,
) -> Result<Option<NodeId>, DocumentBindingError> {
    let mut next = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .next_sibling();
    while let Some(next_id) = next {
        let node = document
            .node(next_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if matches!(node.kind(), NodeKind::Element(_)) {
            return Ok(Some(next_id));
        }
        next = node.next_sibling();
    }
    Ok(None)
}

fn next_query_selector_list_separator(source: &str, start: usize) -> Option<usize> {
    let mut in_attribute = false;
    let mut quote = None;
    let mut function_depth = 0_usize;

    for (index, byte) in source.as_bytes().iter().copied().enumerate().skip(start) {
        if in_attribute {
            if let Some(active_quote) = quote {
                if byte == active_quote {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b']' => in_attribute = false,
                    _ => {}
                }
            }
        } else {
            match byte {
                b'[' => in_attribute = true,
                b'(' => function_depth += 1,
                b')' if function_depth != 0 => function_depth -= 1,
                b',' if function_depth == 0 => return Some(index),
                _ => {}
            }
        }
    }

    None
}

fn consume_query_selector_function_close(bytes: &[u8], open: usize) -> Option<usize> {
    if bytes.get(open) != Some(&b'(') {
        return None;
    }
    let mut function_depth = 1_usize;
    let mut attribute_depth = 0_usize;
    let mut quote = None;
    for (index, byte) in bytes.iter().copied().enumerate().skip(open.checked_add(1)?) {
        if attribute_depth != 0 {
            if let Some(active_quote) = quote {
                if byte == active_quote {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b'[' => attribute_depth = attribute_depth.checked_add(1)?,
                    b']' => attribute_depth = attribute_depth.checked_sub(1)?,
                    _ => {}
                }
            }
        } else {
            match byte {
                b'[' => attribute_depth = 1,
                b'(' => function_depth = function_depth.checked_add(1)?,
                b')' => {
                    function_depth = function_depth.checked_sub(1)?;
                    if function_depth == 0 {
                        return Some(index);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn query_selector_whitespace(character: u8) -> bool {
    matches!(character, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn skip_query_selector_whitespace(bytes: &[u8], mut cursor: usize) -> usize {
    while bytes
        .get(cursor)
        .is_some_and(|byte| query_selector_whitespace(*byte))
    {
        cursor += 1;
    }
    cursor
}

fn parse_nth_child_formula(source: &str) -> Option<NthChildFormula> {
    let bytes = source.as_bytes();
    let start = skip_query_selector_whitespace(bytes, 0);
    let mut end = bytes.len();
    while end > start && query_selector_whitespace(bytes[end - 1]) {
        end -= 1;
    }
    let expression = &source[start..end];
    if expression.eq_ignore_ascii_case("odd") {
        return Some(NthChildFormula { a: 2, b: 1 });
    }
    if expression.eq_ignore_ascii_case("even") {
        return Some(NthChildFormula { a: 2, b: 0 });
    }

    let expression_bytes = expression.as_bytes();
    let Some(n_index) = expression_bytes
        .iter()
        .position(|byte| matches!(byte, b'n' | b'N'))
    else {
        return Some(NthChildFormula {
            a: 0,
            b: parse_nth_child_integer(expression_bytes)?,
        });
    };

    let coefficient = &expression_bytes[..n_index];
    let a = match coefficient {
        [] | [b'+'] => 1,
        [b'-'] => -1,
        _ => parse_nth_child_integer(coefficient)?,
    };

    let suffix_start = skip_query_selector_whitespace(expression_bytes, n_index + 1);
    if suffix_start == expression_bytes.len() {
        return Some(NthChildFormula { a, b: 0 });
    }
    let sign = match expression_bytes[suffix_start] {
        b'+' => 1_i8,
        b'-' => -1_i8,
        _ => return None,
    };
    let digits_start = skip_query_selector_whitespace(expression_bytes, suffix_start + 1);
    let digits = &expression_bytes[digits_start..];
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let magnitude = std::str::from_utf8(digits).ok()?.parse::<u64>().ok()?;
    let signed_offset = if sign < 0 {
        -i128::from(magnitude)
    } else {
        i128::from(magnitude)
    };
    let b = i64::try_from(signed_offset).ok()?;
    Some(NthChildFormula { a, b })
}

fn parse_nth_child_integer(bytes: &[u8]) -> Option<i64> {
    if bytes.is_empty() {
        return None;
    }
    let (sign, digits) = match bytes[0] {
        b'+' => (1_i8, &bytes[1..]),
        b'-' => (-1_i8, &bytes[1..]),
        _ => (1_i8, bytes),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let magnitude = std::str::from_utf8(digits).ok()?.parse::<u64>().ok()?;
    let value = if sign < 0 {
        -i128::from(magnitude)
    } else {
        i128::from(magnitude)
    };
    i64::try_from(value).ok()
}

fn consume_query_selector_attribute(
    source: &str,
    start: usize,
) -> Option<(usize, AttributeQueryTerm<'_>)> {
    let bytes = source.as_bytes();
    if bytes.get(start) != Some(&b'[') {
        return None;
    }

    let name_start = skip_query_selector_whitespace(bytes, start.checked_add(1)?);
    let name_end = consume_query_selector_identifier(bytes, name_start)?;
    let name = &source[name_start..name_end];
    let mut cursor = skip_query_selector_whitespace(bytes, name_end);
    if bytes.get(cursor) == Some(&b']') {
        return Some((
            cursor.checked_add(1)?,
            AttributeQueryTerm {
                name,
                operator: AttributeQueryOperator::Presence,
                value: None,
            },
        ));
    }

    let (operator, operator_len) = match (bytes.get(cursor), bytes.get(cursor.checked_add(1)?)) {
        (Some(b'='), _) => (AttributeQueryOperator::Equals, 1),
        (Some(b'~'), Some(b'=')) => (AttributeQueryOperator::Includes, 2),
        (Some(b'|'), Some(b'=')) => (AttributeQueryOperator::DashMatch, 2),
        (Some(b'^'), Some(b'=')) => (AttributeQueryOperator::Prefix, 2),
        (Some(b'$'), Some(b'=')) => (AttributeQueryOperator::Suffix, 2),
        (Some(b'*'), Some(b'=')) => (AttributeQueryOperator::Substring, 2),
        _ => return None,
    };

    cursor = skip_query_selector_whitespace(bytes, cursor.checked_add(operator_len)?);
    let quote = *bytes.get(cursor)?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    let value_start = cursor.checked_add(1)?;
    cursor = value_start;
    while let Some(byte) = bytes.get(cursor).copied() {
        if byte == quote {
            let value = &source[value_start..cursor];
            cursor = skip_query_selector_whitespace(bytes, cursor.checked_add(1)?);
            if bytes.get(cursor) != Some(&b']') {
                return None;
            }
            return Some((
                cursor.checked_add(1)?,
                AttributeQueryTerm {
                    name,
                    operator,
                    value: Some(value),
                },
            ));
        }
        if matches!(byte, b'\\' | b'\n' | b'\x0c' | b'\r' | 0) {
            return None;
        }
        cursor += 1;
    }
    None
}

fn query_selector_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

fn consume_query_selector_identifier(bytes: &[u8], start: usize) -> Option<usize> {
    let first = *bytes.get(start)?;
    let mut cursor = start;
    if first == b'-' {
        cursor += 1;
        let next = *bytes.get(cursor)?;
        if next == b'-' || query_selector_ident_start(next) {
            cursor += 1;
        } else {
            return None;
        }
    } else if query_selector_ident_start(first) {
        cursor += 1;
    } else {
        return None;
    }

    while bytes.get(cursor).is_some_and(|byte| {
        query_selector_ident_start(*byte) || byte.is_ascii_digit() || *byte == b'-'
    }) {
        cursor += 1;
    }
    Some(cursor)
}

fn consume_query_selector_css21_identifier(source: &str) -> Option<usize> {
    let mut chars = source.char_indices();
    let (_, first) = chars.next()?;
    let start = if first == '-' {
        let (next_index, next) = chars.next()?;
        if next_index != 1 || !query_selector_css21_name_start(next) {
            return None;
        }
        next_index + next.len_utf8()
    } else if query_selector_css21_name_start(first) {
        first.len_utf8()
    } else {
        return None;
    };

    let mut end = start;
    for (index, character) in chars {
        if !query_selector_css21_name_character(character) {
            break;
        }
        end = index + character.len_utf8();
    }
    Some(end)
}

fn query_selector_css21_name_start(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_' || character >= '\u{00a0}'
}

fn query_selector_css21_name_character(character: char) -> bool {
    query_selector_css21_name_start(character) || character.is_ascii_digit() || character == '-'
}

enum QuerySelectorLookup {
    Invalid,
    TooLong,
    Match(Option<NodeHandle>),
}

enum QuerySelectorAllLookup {
    Invalid,
    TooLong,
    Match {
        generation: DocumentGeneration,
        node_ids: Vec<NodeId>,
    },
}

enum QuerySelectorTest {
    Invalid,
    TooLong,
    Match(bool),
}

struct DescendantCursor {
    boundary: NodeId,
    previous: Option<NodeId>,
    current: NodeId,
}

impl DescendantCursor {
    fn new(boundary: NodeId) -> Self {
        Self {
            boundary,
            previous: None,
            current: boundary,
        }
    }

    fn next(&mut self, document: &Document) -> Option<NodeId> {
        if self.previous.is_none() {
            let first = document.node(self.boundary)?.first_child()?;
            self.previous = Some(self.boundary);
            self.current = first;
            return Some(first);
        }

        loop {
            let previous = self.previous?;
            let current = self.current;
            let node = document.node(current)?;
            let next = if node.parent() == Some(previous) {
                node.first_child().or_else(|| node.next_sibling())
            } else {
                document.node(previous)?.next_sibling()
            };

            if let Some(next) = next {
                self.previous = document.node(next)?.parent();
                self.current = next;
                return Some(next);
            }
            if current == self.boundary {
                return None;
            }

            self.previous = Some(current);
            self.current = node.parent()?;
        }
    }
}

const DOM_BOOTSTRAP: &str = r#"
(() => {
  const bridge = globalThis.__acrolium_dom_bridge;
  delete globalThis.__acrolium_dom_bridge;

  const handles = new WeakMap();
  const wrappers = new Map();
  const eventListeners = new Map();
  const eventStates = new WeakMap();
  const specializedEventStates = new WeakMap();
  const customEventDetails = new WeakMap();
  const weakRef = WeakRef;
  const weakRefDeref = WeakRef.prototype.deref;
  const weakMapGet = WeakMap.prototype.get;
  const weakMapHas = WeakMap.prototype.has;
  const weakMapSet = WeakMap.prototype.set;
  const objectHasOwn = Object.hasOwn;
  const objectKeys = Object.keys;
  const ObjectCtor = Object;
  const objectCreate = Object.create;
  const objectDefineProperties = Object.defineProperties;
  const objectGetPrototypeOf = Object.getPrototypeOf;
  const MapCtor = Map;
  const SetCtor = Set;
  const cacheGet = Map.prototype.get;
  const cacheSet = Map.prototype.set;
  const cacheClear = Map.prototype.clear;
  const cacheDelete = Map.prototype.delete;
  const setHas = Set.prototype.has;
  const setAdd = Set.prototype.add;
  const setClear = Set.prototype.clear;
  const setDelete = Set.prototype.delete;
  const clickInProgress = new SetCtor();
  const formResetInProgress = new SetCtor();
  const formSubmissionInProgress = new SetCtor();
  const clickActivationTags = new SetCtor([
    "BUTTON", "INPUT", "LABEL", "OPTION", "SELECT", "SUMMARY", "TEXTAREA"
  ]);
  const arrayPush = Array.prototype.push;
  const arraySplice = Array.prototype.splice;
  const arrayJoin = Array.prototype.join;
  const arrayEntries = Array.prototype.entries;
  const arrayForEach = Array.prototype.forEach;
  const arrayKeys = Array.prototype.keys;
  const arrayValues = Array.prototype.values;
  const apply = Reflect.apply;
  const reflectObject = Reflect;
  const reflectDefineProperty = Reflect.defineProperty;
  const reflectDeleteProperty = Reflect.deleteProperty;
  const reflectGet = Reflect.get;
  const reflectHas = Reflect.has;
  const reflectSet = Reflect.set;
  const symbolIterator = Symbol.iterator;
  const stringify = String;
  const stringCharCodeAt = String.prototype.charCodeAt;
  const stringCodePointAt = String.prototype.codePointAt;
  const stringSlice = String.prototype.slice;
  const stringToWellFormed = String.prototype.toWellFormed;
  const stringIndexArguments = [undefined];
  const codeUnitAt = (value, index) => {
    stringIndexArguments[0] = index;
    return apply(stringCharCodeAt, value, stringIndexArguments);
  };
  const codePointAt = (value, index) => {
    stringIndexArguments[0] = index;
    return apply(stringCodePointAt, value, stringIndexArguments);
  };
  const freeze = Object.freeze;
  const ProxyCtor = Proxy;
  const ErrorCtor = Error;
  const TypeErrorCtor = TypeError;
  const RangeErrorCtor = RangeError;
  const numberIsFinite = Number.isFinite;
  const mathFround = Math.fround;
  const mathPi = Math.PI;
  const maxQuerySelectorCodeUnits = 1024;
  const maxEventTypeBytes = 128;
  const focusTransitionDispatched = 8;
  const maxClassListArguments = 64;
  const maxClassListTokens = 4096;
  const asciiWhitespace = code =>
    code === 9 || code === 10 || code === 12 || code === 13 || code === 32;
  const namedError = (name, message) => {
    const error = new ErrorCtor(message);
    error.name = name;
    return error;
  };
  const isAsciiAlpha = code =>
    (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  const hasUnpairedSurrogate = value => {
    for (let index = 0; index < value.length; index++) {
      const code = codeUnitAt(value, index);
      if (code >= 0xD800 && code <= 0xDBFF) {
        if (index + 1 >= value.length) return true;
        const next = codeUnitAt(value, index + 1);
        if (next < 0xDC00 || next > 0xDFFF) return true;
        index++;
      } else if (code >= 0xDC00 && code <= 0xDFFF) {
        return true;
      }
    }
    return false;
  };
  const requireUtf8DomString = value => {
    if (hasUnpairedSurrogate(value)) {
      throw namedError("NotSupportedError", "DOM strings with unpaired surrogates are unsupported");
    }
    return value;
  };
  const isValidElementLocalName = name => {
    if (name.length === 0) return false;
    const first = codePointAt(name, 0);
    if (isAsciiAlpha(first)) {
      for (const character of name) {
        const code = codePointAt(character, 0);
        if (asciiWhitespace(code) || code === 0 || code === 47 || code === 62) return false;
      }
      return true;
    }
    if (first !== 58 && first !== 95 && first < 128) return false;
    for (const character of name) {
      const code = codePointAt(character, 0);
      if (!isAsciiAlpha(code) && !(code >= 48 && code <= 57)
        && code !== 45 && code !== 46 && code !== 58 && code !== 95 && code < 128) return false;
    }
    return true;
  };
  const listenerOptionCapture = 1;
  const listenerOptionOnce = 2;
  const listenerOptionPassive = 4;
  const toDOMString = value => {
    if (typeof value === "symbol") throw new TypeErrorCtor("Cannot convert a Symbol value to a string");
    return `${value}`;
  };
  const toUSVString = value => apply(stringToWellFormed, toDOMString(value), []);
  const boundedEventType = value => {
    const type = toDOMString(value);
    if (type.length > maxEventTypeBytes) {
      throw new RangeErrorCtor("event type limit exceeded");
    }
    requireUtf8DomString(type);
    let bytes = 0;
    for (let index = 0; index < type.length; index++) {
      const code = codeUnitAt(type, index);
      if (code <= 0x7F) {
        bytes++;
      } else if (code <= 0x7FF) {
        bytes += 2;
      } else if (code >= 0xD800 && code <= 0xDBFF) {
        bytes += 4;
        index++;
      } else {
        bytes += 3;
      }
      if (bytes > maxEventTypeBytes) {
        throw new RangeErrorCtor("event type limit exceeded");
      }
    }
    return type;
  };
  const eventStateFor = event => {
    const state = apply(weakMapGet, eventStates, [event]);
    if (state === undefined) throw new TypeErrorCtor("Invalid Event receiver");
    return state;
  };
  const eventInitDictionary = value => {
    if (value === null || value === undefined) return null;
    const kind = typeof value;
    if (kind !== "object" && kind !== "function") {
      throw new TypeErrorCtor("EventInit must be an object");
    }
    return value;
  };
  const eventInitMember = (dictionary, name, defaultValue) => {
    if (dictionary === null) return defaultValue;
    const value = dictionary[name];
    return value === undefined ? defaultValue : value;
  };
  const toWebIdlDouble = value => {
    const number = +value;
    if (!numberIsFinite(number)) {
      throw new TypeErrorCtor("Event initialization requires a finite double");
    }
    return number;
  };
  const toWebIdlFloat = value => {
    const number = +value;
    if (!numberIsFinite(number)) {
      throw new TypeErrorCtor("Event initialization requires a finite float");
    }
    const rounded = apply(mathFround, null, [number]);
    if (!numberIsFinite(rounded)) {
      throw new TypeErrorCtor("Event initialization float is out of range");
    }
    return rounded;
  };
  const uiEventStateFor = event => {
    const state = apply(weakMapGet, specializedEventStates, [event]);
    if (state === undefined || state.interfaceLevel < 1) {
      throw new TypeErrorCtor("Invalid UIEvent receiver");
    }
    return state;
  };
  const focusEventStateFor = event => {
    const state = apply(weakMapGet, specializedEventStates, [event]);
    if (state === undefined || state.isFocusEvent !== true) {
      throw new TypeErrorCtor("Invalid FocusEvent receiver");
    }
    return state;
  };
  const inputEventStateFor = event => {
    const state = apply(weakMapGet, specializedEventStates, [event]);
    if (state === undefined || state.isInputEvent !== true) {
      throw new TypeErrorCtor("Invalid InputEvent receiver");
    }
    return state;
  };
  const keyboardEventStateFor = event => {
    const state = apply(weakMapGet, specializedEventStates, [event]);
    if (state === undefined || state.isKeyboardEvent !== true) {
      throw new TypeErrorCtor("Invalid KeyboardEvent receiver");
    }
    return state;
  };
  const modifierStateFor = (state, key) => {
    switch (key) {
      case "AltGraph": return state.modifierAltGraph;
      case "CapsLock": return state.modifierCapsLock;
      case "Control": return state.ctrlKey;
      case "Alt": return state.altKey;
      case "Fn": return state.modifierFn;
      case "FnLock": return state.modifierFnLock;
      case "Hyper": return state.modifierHyper;
      case "Meta": return state.metaKey;
      case "NumLock": return state.modifierNumLock;
      case "ScrollLock": return state.modifierScrollLock;
      case "Shift": return state.shiftKey;
      case "Super": return state.modifierSuper;
      case "Symbol": return state.modifierSymbol;
      case "SymbolLock": return state.modifierSymbolLock;
      default: return false;
    }
  };
  const mouseEventStateFor = event => {
    const state = apply(weakMapGet, specializedEventStates, [event]);
    if (state === undefined || state.interfaceLevel < 2) {
      throw new TypeErrorCtor("Invalid MouseEvent receiver");
    }
    return state;
  };
  const pointerEventStateFor = event => {
    const state = apply(weakMapGet, specializedEventStates, [event]);
    if (state === undefined || state.interfaceLevel < 3) {
      throw new TypeErrorCtor("Invalid PointerEvent receiver");
    }
    return state;
  };
  function Event(type, eventInit = undefined) {
    if (!new.target) throw new TypeErrorCtor("Event must be constructed with new");
    if (arguments.length === 0) throw new TypeErrorCtor("Event requires a type");
    const eventType = boundedEventType(type);
    const dictionary = eventInitDictionary(eventInit);
    const state = {
      type: eventType,
      bubbles: dictionary === null ? false : !!dictionary.bubbles,
      cancelable: dictionary === null ? false : !!dictionary.cancelable,
      composed: dictionary === null ? false : !!dictionary.composed,
      isTrusted: false,
      target: null,
      currentTarget: null,
      eventPhase: 0,
      defaultPrevented: false,
      inPassiveListener: false,
      stopPropagation: false,
      stopImmediatePropagation: false,
      dispatching: false,
    };
    apply(weakMapSet, eventStates, [this, state]);
  }
  objectDefineProperties(Event.prototype, {
    type: { enumerable: true, configurable: true, get() { return eventStateFor(this).type; } },
    bubbles: { enumerable: true, configurable: true, get() { return eventStateFor(this).bubbles; } },
    cancelable: { enumerable: true, configurable: true, get() { return eventStateFor(this).cancelable; } },
    composed: { enumerable: true, configurable: true, get() { return eventStateFor(this).composed; } },
    isTrusted: { enumerable: true, configurable: true, get() { return eventStateFor(this).isTrusted; } },
    target: { enumerable: true, configurable: true, get() { return eventStateFor(this).target; } },
    currentTarget: { enumerable: true, configurable: true, get() { return eventStateFor(this).currentTarget; } },
    eventPhase: { enumerable: true, configurable: true, get() { return eventStateFor(this).eventPhase; } },
    defaultPrevented: { enumerable: true, configurable: true, get() { return eventStateFor(this).defaultPrevented; } },
    preventDefault: {
      enumerable: true,
      configurable: true,
      writable: true,
      value() {
        const state = eventStateFor(this);
        if (state.cancelable && !state.inPassiveListener) state.defaultPrevented = true;
      },
    },
    stopPropagation: {
      enumerable: true,
      configurable: true,
      writable: true,
      value() { eventStateFor(this).stopPropagation = true; },
    },
    stopImmediatePropagation: {
      enumerable: true,
      configurable: true,
      writable: true,
      value() {
        const state = eventStateFor(this);
        state.stopPropagation = true;
        state.stopImmediatePropagation = true;
      },
    },
    [Symbol.toStringTag]: { configurable: true, value: "Event" },
  });
  class UIEvent extends Event {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("UIEvent requires a type");
      super(type, eventInitDict);
      const dictionary = eventInitDictionary(eventInitDict);
      const state = objectCreate(null);
      state.interfaceLevel = 1;
      state.detail = toLong(eventInitMember(dictionary, "detail", 0));
      const view = eventInitMember(dictionary, "view", null);
      if (view !== null) {
        throw new TypeErrorCtor("UIEvent view requires an unsupported Window object");
      }
      state.view = null;
      apply(weakMapSet, specializedEventStates, [this, state]);
    }
  }
  objectDefineProperties(UIEvent.prototype, {
    view: { enumerable: true, configurable: true, get() { return uiEventStateFor(this).view; } },
    detail: { enumerable: true, configurable: true, get() { return uiEventStateFor(this).detail; } },
    [Symbol.toStringTag]: { configurable: true, value: "UIEvent" },
  });
  class FocusEvent extends UIEvent {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("FocusEvent requires a type");
      super(type, eventInitDict);
      const dictionary = eventInitDictionary(eventInitDict);
      const state = uiEventStateFor(this);
      state.isFocusEvent = true;
      state.relatedTarget = null;
      const relatedTarget = eventInitMember(dictionary, "relatedTarget", null);
      if (relatedTarget !== null) {
        const handle = handleFor(relatedTarget);
        if (bridge.nodeType(handle) !== 1
          || wrapperRuntime === null
          || wrapperGeneration === null
          || stringify(handle.runtime) !== wrapperRuntime
          || stringify(handle.generation) !== wrapperGeneration) {
          throw new TypeErrorCtor("FocusEvent relatedTarget must be a live Element");
        }
        state.relatedTarget = relatedTarget;
      }
    }
  }
  objectDefineProperties(FocusEvent.prototype, {
    relatedTarget: { enumerable: true, configurable: true, get() { return focusEventStateFor(this).relatedTarget; } },
    [Symbol.toStringTag]: { configurable: true, value: "FocusEvent" },
  });
  class InputEvent extends UIEvent {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("InputEvent requires a type");
      super(type, eventInitDict);
      const dictionary = eventInitDictionary(eventInitDict);
      const state = uiEventStateFor(this);
      state.isInputEvent = true;
      const data = eventInitMember(dictionary, "data", null);
      state.data = data === null ? null : toUSVString(data);
      state.isComposing = !!eventInitMember(dictionary, "isComposing", false);
      state.inputType = toDOMString(eventInitMember(dictionary, "inputType", ""));
    }
  }
  objectDefineProperties(InputEvent.prototype, {
    data: { enumerable: true, configurable: true, get() { return inputEventStateFor(this).data; } },
    isComposing: { enumerable: true, configurable: true, get() { return inputEventStateFor(this).isComposing; } },
    inputType: { enumerable: true, configurable: true, get() { return inputEventStateFor(this).inputType; } },
    [Symbol.toStringTag]: { configurable: true, value: "InputEvent" },
  });
  class KeyboardEvent extends UIEvent {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("KeyboardEvent requires a type");
      const eventType = boundedEventType(type);
      super(eventType, eventInitDict);
      const dictionary = eventInitDictionary(eventInitDict);
      const state = uiEventStateFor(this);
      state.isKeyboardEvent = true;
      state.altKey = !!eventInitMember(dictionary, "altKey", false);
      state.ctrlKey = !!eventInitMember(dictionary, "ctrlKey", false);
      state.metaKey = !!eventInitMember(dictionary, "metaKey", false);
      state.modifierAltGraph = !!eventInitMember(dictionary, "modifierAltGraph", false);
      state.modifierCapsLock = !!eventInitMember(dictionary, "modifierCapsLock", false);
      state.modifierFn = !!eventInitMember(dictionary, "modifierFn", false);
      state.modifierFnLock = !!eventInitMember(dictionary, "modifierFnLock", false);
      state.modifierHyper = !!eventInitMember(dictionary, "modifierHyper", false);
      state.modifierNumLock = !!eventInitMember(dictionary, "modifierNumLock", false);
      state.modifierScrollLock = !!eventInitMember(dictionary, "modifierScrollLock", false);
      state.modifierSuper = !!eventInitMember(dictionary, "modifierSuper", false);
      state.modifierSymbol = !!eventInitMember(dictionary, "modifierSymbol", false);
      state.modifierSymbolLock = !!eventInitMember(dictionary, "modifierSymbolLock", false);
      state.shiftKey = !!eventInitMember(dictionary, "shiftKey", false);
      state.code = toDOMString(eventInitMember(dictionary, "code", ""));
      state.isComposing = !!eventInitMember(dictionary, "isComposing", false);
      state.key = toDOMString(eventInitMember(dictionary, "key", ""));
      state.location = toUnsignedLong(eventInitMember(dictionary, "location", 0));
      state.repeat = !!eventInitMember(dictionary, "repeat", false);
    }
  }
  objectDefineProperties(KeyboardEvent.prototype, {
    altKey: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).altKey; } },
    ctrlKey: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).ctrlKey; } },
    metaKey: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).metaKey; } },
    modifierAltGraph: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierAltGraph; } },
    modifierCapsLock: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierCapsLock; } },
    modifierFn: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierFn; } },
    modifierFnLock: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierFnLock; } },
    modifierHyper: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierHyper; } },
    modifierNumLock: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierNumLock; } },
    modifierScrollLock: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierScrollLock; } },
    modifierSuper: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierSuper; } },
    modifierSymbol: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierSymbol; } },
    modifierSymbolLock: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).modifierSymbolLock; } },
    shiftKey: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).shiftKey; } },
    code: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).code; } },
    isComposing: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).isComposing; } },
    key: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).key; } },
    location: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).location; } },
    repeat: { enumerable: true, configurable: true, get() { return keyboardEventStateFor(this).repeat; } },
    getModifierState: {
      enumerable: true,
      configurable: true,
      writable: true,
      value(keyArg) {
        const state = keyboardEventStateFor(this);
        if (arguments.length === 0) throw new TypeErrorCtor("getModifierState requires a key");
        const key = toDOMString(keyArg);
        return modifierStateFor(state, key);
      },
    },
    DOM_KEY_LOCATION_STANDARD: { enumerable: true, value: 0 },
    DOM_KEY_LOCATION_LEFT: { enumerable: true, value: 1 },
    DOM_KEY_LOCATION_RIGHT: { enumerable: true, value: 2 },
    DOM_KEY_LOCATION_NUMPAD: { enumerable: true, value: 3 },
    [Symbol.toStringTag]: { configurable: true, value: "KeyboardEvent" },
  });
  objectDefineProperties(KeyboardEvent, {
    DOM_KEY_LOCATION_STANDARD: { enumerable: true, value: 0 },
    DOM_KEY_LOCATION_LEFT: { enumerable: true, value: 1 },
    DOM_KEY_LOCATION_RIGHT: { enumerable: true, value: 2 },
    DOM_KEY_LOCATION_NUMPAD: { enumerable: true, value: 3 },
  });
  class MouseEvent extends UIEvent {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("MouseEvent requires a type");
      super(type, eventInitDict);
      const dictionary = eventInitDictionary(eventInitDict);
      const state = uiEventStateFor(this);
      state.interfaceLevel = 2;
      state.altKey = !!eventInitMember(dictionary, "altKey", false);
      state.ctrlKey = !!eventInitMember(dictionary, "ctrlKey", false);
      state.metaKey = !!eventInitMember(dictionary, "metaKey", false);
      state.modifierAltGraph = !!eventInitMember(dictionary, "modifierAltGraph", false);
      state.modifierCapsLock = !!eventInitMember(dictionary, "modifierCapsLock", false);
      state.modifierFn = !!eventInitMember(dictionary, "modifierFn", false);
      state.modifierFnLock = !!eventInitMember(dictionary, "modifierFnLock", false);
      state.modifierHyper = !!eventInitMember(dictionary, "modifierHyper", false);
      state.modifierNumLock = !!eventInitMember(dictionary, "modifierNumLock", false);
      state.modifierScrollLock = !!eventInitMember(dictionary, "modifierScrollLock", false);
      state.modifierSuper = !!eventInitMember(dictionary, "modifierSuper", false);
      state.modifierSymbol = !!eventInitMember(dictionary, "modifierSymbol", false);
      state.modifierSymbolLock = !!eventInitMember(dictionary, "modifierSymbolLock", false);
      state.shiftKey = !!eventInitMember(dictionary, "shiftKey", false);
      state.button = (toLong(eventInitMember(dictionary, "button", 0)) << 16) >> 16;
      state.buttons = toUnsignedLong(eventInitMember(dictionary, "buttons", 0)) & 0xFFFF;
      state.clientX = toLong(eventInitMember(dictionary, "clientX", 0));
      state.clientY = toLong(eventInitMember(dictionary, "clientY", 0));
      state.relatedTarget = null;
      const relatedTarget = eventInitMember(dictionary, "relatedTarget", null);
      if (relatedTarget !== null) {
        const handle = handleFor(relatedTarget);
        if (bridge.nodeType(handle) !== 1
          || wrapperRuntime === null
          || wrapperGeneration === null
          || stringify(handle.runtime) !== wrapperRuntime
          || stringify(handle.generation) !== wrapperGeneration) {
          throw new TypeErrorCtor("MouseEvent relatedTarget must be a live Element");
        }
        state.relatedTarget = relatedTarget;
      }
      state.screenX = toLong(eventInitMember(dictionary, "screenX", 0));
      state.screenY = toLong(eventInitMember(dictionary, "screenY", 0));
    }
  }
  objectDefineProperties(MouseEvent.prototype, {
    ctrlKey: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).ctrlKey; } },
    shiftKey: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).shiftKey; } },
    altKey: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).altKey; } },
    metaKey: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).metaKey; } },
    screenX: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).screenX; } },
    screenY: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).screenY; } },
    clientX: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).clientX; } },
    clientY: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).clientY; } },
    button: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).button; } },
    buttons: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).buttons; } },
    relatedTarget: { enumerable: true, configurable: true, get() { return mouseEventStateFor(this).relatedTarget; } },
    getModifierState: {
      enumerable: true,
      configurable: true,
      writable: true,
      value(keyArg) {
        const state = mouseEventStateFor(this);
        if (arguments.length === 0) throw new TypeErrorCtor("getModifierState requires a key");
        const key = toDOMString(keyArg);
        return modifierStateFor(state, key);
      },
    },
    [Symbol.toStringTag]: { configurable: true, value: "MouseEvent" },
  });
  class PointerEvent extends MouseEvent {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("PointerEvent requires a type");
      super(type, eventInitDict);
      const dictionary = eventInitDictionary(eventInitDict);
      const state = mouseEventStateFor(this);
      state.interfaceLevel = 3;
      state.altitudeAngle = toWebIdlDouble(eventInitMember(dictionary, "altitudeAngle", mathPi / 2));
      state.azimuthAngle = toWebIdlDouble(eventInitMember(dictionary, "azimuthAngle", 0));
      state.height = toWebIdlDouble(eventInitMember(dictionary, "height", 1));
      state.isPrimary = !!eventInitMember(dictionary, "isPrimary", false);
      state.pointerId = toLong(eventInitMember(dictionary, "pointerId", 0));
      state.pointerType = toDOMString(eventInitMember(dictionary, "pointerType", ""));
      state.pressure = toWebIdlFloat(eventInitMember(dictionary, "pressure", 0));
      state.tangentialPressure = toWebIdlFloat(eventInitMember(dictionary, "tangentialPressure", 0));
      state.tiltX = toLong(eventInitMember(dictionary, "tiltX", 0));
      state.tiltY = toLong(eventInitMember(dictionary, "tiltY", 0));
      state.twist = toLong(eventInitMember(dictionary, "twist", 0));
      state.width = toWebIdlDouble(eventInitMember(dictionary, "width", 1));
    }
  }
  objectDefineProperties(PointerEvent.prototype, {
    pointerId: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).pointerId; } },
    width: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).width; } },
    height: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).height; } },
    pressure: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).pressure; } },
    tangentialPressure: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).tangentialPressure; } },
    tiltX: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).tiltX; } },
    tiltY: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).tiltY; } },
    twist: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).twist; } },
    altitudeAngle: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).altitudeAngle; } },
    azimuthAngle: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).azimuthAngle; } },
    pointerType: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).pointerType; } },
    isPrimary: { enumerable: true, configurable: true, get() { return pointerEventStateFor(this).isPrimary; } },
    [Symbol.toStringTag]: { configurable: true, value: "PointerEvent" },
  });
  class CustomEvent extends Event {
    constructor(type, eventInitDict = undefined) {
      if (arguments.length === 0) throw new TypeErrorCtor("CustomEvent requires a type");
      super(type, eventInitDict);
      let detail = null;
      if (eventInitDict != null) {
        const candidate = eventInitDict.detail;
        if (candidate !== undefined) detail = candidate;
      }
      apply(weakMapSet, customEventDetails, [this, detail]);
    }
  }
  objectDefineProperties(CustomEvent.prototype, {
    detail: {
      enumerable: true,
      configurable: true,
      get() {
        if (!apply(weakMapHas, customEventDetails, [this])) {
          throw new TypeErrorCtor("Invalid CustomEvent receiver");
        }
        return apply(weakMapGet, customEventDetails, [this]);
      },
    },
    [Symbol.toStringTag]: { configurable: true, value: "CustomEvent" },
  });
  objectDefineProperties(globalThis, {
    Event: { configurable: true, writable: true, value: Event },
    UIEvent: { configurable: true, writable: true, value: UIEvent },
    FocusEvent: { configurable: true, writable: true, value: FocusEvent },
    InputEvent: { configurable: true, writable: true, value: InputEvent },
    KeyboardEvent: { configurable: true, writable: true, value: KeyboardEvent },
    MouseEvent: { configurable: true, writable: true, value: MouseEvent },
    PointerEvent: { configurable: true, writable: true, value: PointerEvent },
    CustomEvent: { configurable: true, writable: true, value: CustomEvent },
  });
  const toUnsignedLong = value => value >>> 0;
  const toLong = value => value | 0;
  const maxEventListeners = bridge.maxEventListeners;
  const eventTarget = bridge.eventTarget;
  const parentNodeId = bridge.parentNodeId;
  const dispatchFrames = [];
  const maxEventDispatchDepth = 32;
  let eventListenerCount = 0;
  let wrapperRuntime = null;
  let wrapperGeneration = null;
  let dispatchDepth = 0;
  const generationKey = (runtime, generation, type) => `${runtime}:${generation}:${type}`;
  const formResetKey = (runtime, generation, node) => `${runtime}:${generation}:${node}`;
  const beginFormReset = (runtime, generation, node) => {
    const key = formResetKey(runtime, generation, node);
    if (apply(setHas, formResetInProgress, [key])) return false;
    apply(setAdd, formResetInProgress, [key]);
    return true;
  };
  const endFormReset = (runtime, generation, node) =>
    apply(setDelete, formResetInProgress, [formResetKey(runtime, generation, node)]);
  const beginFormSubmission = (runtime, generation, node) => {
    const key = formResetKey(runtime, generation, node);
    if (apply(setHas, formSubmissionInProgress, [key])) return false;
    apply(setAdd, formSubmissionInProgress, [key]);
    return true;
  };
  const endFormSubmission = (runtime, generation, node) =>
    apply(setDelete, formSubmissionInProgress, [formResetKey(runtime, generation, node)]);
  const buildClassListApi = () => {
    const classLists = new WeakMap();
    const classListOwners = new WeakMap();
    const singleArgument = [undefined];
    const pairArguments = [undefined, undefined];
    const applyWithOne = (fn, receiver, argument) => {
      singleArgument[0] = argument;
      return apply(fn, receiver, singleArgument);
    };
    const applyWithTwo = (fn, receiver, first, second) => {
      pairArguments[0] = first;
      pairArguments[1] = second;
      return apply(fn, receiver, pairArguments);
    };
    const classListError = namedError;
    const containsAsciiWhitespace = token => {
      for (let index = 0; index < token.length; index++) {
        if (asciiWhitespace(applyWithOne(stringCharCodeAt, token, index))) return true;
      }
      return false;
    };
    const validateClassToken = token => {
      if (token.length === 0) throw classListError("SyntaxError", "The token must not be empty");
      if (containsAsciiWhitespace(token)) {
        throw classListError("InvalidCharacterError", "The token must not contain ASCII whitespace");
      }
    };
    const classTokenState = handle => {
      const value = bridge.className(handle);
      const tokens = [];
      const seen = new SetCtor();
      let start = -1;
      for (let index = 0; index <= value.length; index++) {
        const atEnd = index === value.length;
        const code = atEnd ? 0 : applyWithOne(stringCharCodeAt, value, index);
        if (atEnd || asciiWhitespace(code)) {
          if (start === -1) continue;
          const token = applyWithTwo(stringSlice, value, start, index);
          if (!applyWithOne(setHas, seen, token)) {
            if (tokens.length >= maxClassListTokens) {
              throw new RangeErrorCtor("classList token limit exceeded");
            }
            applyWithOne(arrayPush, tokens, token);
            applyWithOne(setAdd, seen, token);
          }
          start = -1;
        } else if (start === -1) {
          start = index;
        }
      }
      return { tokens, seen };
    };
    const classListHandle = receiver => {
      const owner = apply(weakMapGet, classListOwners, [receiver]);
      if (owner === undefined) throw new TypeErrorCtor("Invalid DOMTokenList receiver");
      return handleFor(owner);
    };
    const classListArguments = values => {
      if (values.length > maxClassListArguments) {
        throw new RangeErrorCtor("classList argument limit exceeded");
      }
      const tokens = [];
      for (let index = 0; index < values.length; index++) {
        applyWithOne(arrayPush, tokens, toDOMString(values[index]));
      }
      for (let index = 0; index < tokens.length; index++) {
        validateClassToken(tokens[index]);
      }
      return tokens;
    };
    const toUnsignedLong = value => value >>> 0;
    const writeClassTokens = (handle, tokens) => {
      if (tokens.length === 0 && !bridge.hasAttribute(handle, "class")) return;
      bridge.setClassName(handle, apply(arrayJoin, tokens, [" "]));
    };
    const classListPrototype = objectCreate(null);
    objectDefineProperties(classListPrototype, {
      length: { get() { return classTokenState(classListHandle(this)).tokens.length; } },
      value: {
        get() { return bridge.className(classListHandle(this)); },
        set(value) { bridge.setClassName(classListHandle(this), toDOMString(value)); }
      },
      item: { value(index) {
        if (arguments.length === 0) throw new TypeErrorCtor("classList.item requires an index");
        const tokenIndex = toUnsignedLong(index);
        const tokens = classTokenState(classListHandle(this)).tokens;
        return tokenIndex >= tokens.length ? null : tokens[tokenIndex];
      } },
      contains: { value(token) {
        if (arguments.length === 0) throw new TypeErrorCtor("classList.contains requires a token");
        const name = toDOMString(token);
        validateClassToken(name);
        return applyWithOne(setHas, classTokenState(classListHandle(this)).seen, name);
      } },
      add: { value(...values) {
        const additions = classListArguments(values);
        const handle = classListHandle(this);
        const state = classTokenState(handle);
        for (let index = 0; index < additions.length; index++) {
          const token = additions[index];
          if (applyWithOne(setHas, state.seen, token)) continue;
          if (state.tokens.length >= maxClassListTokens) {
            throw new RangeErrorCtor("classList token limit exceeded");
          }
          applyWithOne(arrayPush, state.tokens, token);
          applyWithOne(setAdd, state.seen, token);
        }
        writeClassTokens(handle, state.tokens);
      } },
      remove: { value(...values) {
        const removals = classListArguments(values);
        const handle = classListHandle(this);
        const state = classTokenState(handle);
        const removeSet = new SetCtor();
        for (let index = 0; index < removals.length; index++) {
          applyWithOne(setAdd, removeSet, removals[index]);
        }
        const retained = [];
        for (let index = 0; index < state.tokens.length; index++) {
          const token = state.tokens[index];
          if (applyWithOne(setHas, removeSet, token)) continue;
          else applyWithOne(arrayPush, retained, token);
        }
        writeClassTokens(handle, retained);
      } },
      toggle: { value(token, force) {
        if (arguments.length === 0) throw new TypeErrorCtor("classList.toggle requires a token");
        const name = toDOMString(token);
        validateClassToken(name);
        const handle = classListHandle(this);
        const state = classTokenState(handle);
        const present = applyWithOne(setHas, state.seen, name);
        const shouldAdd = arguments.length > 1 ? !!force : !present;
        if (shouldAdd === present) return present;
        if (shouldAdd) {
          if (state.tokens.length >= maxClassListTokens) {
            throw new RangeErrorCtor("classList token limit exceeded");
          }
          applyWithOne(arrayPush, state.tokens, name);
          writeClassTokens(handle, state.tokens);
          return true;
        }
        const retained = [];
        for (let index = 0; index < state.tokens.length; index++) {
          if (state.tokens[index] !== name) applyWithOne(arrayPush, retained, state.tokens[index]);
        }
        writeClassTokens(handle, retained);
        return false;
      } },
      replace: { value(token, newToken) {
        if (arguments.length < 2) throw new TypeErrorCtor("classList.replace requires two tokens");
        const name = toDOMString(token);
        const replacement = toDOMString(newToken);
        if (name.length === 0 || replacement.length === 0) {
          throw classListError("SyntaxError", "The token must not be empty");
        }
        if (containsAsciiWhitespace(name) || containsAsciiWhitespace(replacement)) {
          throw classListError("InvalidCharacterError", "The token must not contain ASCII whitespace");
        }
        const handle = classListHandle(this);
        const tokens = classTokenState(handle).tokens;
        let oldPresent = false;
        for (let index = 0; index < tokens.length; index++) {
          if (tokens[index] === name) {
            oldPresent = true;
            break;
          }
        }
        if (!oldPresent) return false;
        const replaced = [];
        let inserted = false;
        for (let index = 0; index < tokens.length; index++) {
          const current = tokens[index];
          if (current === name || current === replacement) {
            if (!inserted) {
              applyWithOne(arrayPush, replaced, replacement);
              inserted = true;
            }
          } else {
            applyWithOne(arrayPush, replaced, current);
          }
        }
        writeClassTokens(handle, replaced);
        return true;
      } },
      toString: { value() { return bridge.className(classListHandle(this)); } }
    });
    freeze(classListPrototype);
    return element => {
      const handle = handleFor(element);
      if (bridge.nodeType(handle) !== 1) throw new TypeErrorCtor("classList requires an element");
      let list = apply(weakMapGet, classLists, [element]);
      if (list === undefined) {
        list = objectCreate(classListPrototype);
        apply(weakMapSet, classLists, [element, list]);
        apply(weakMapSet, classListOwners, [list, element]);
        freeze(list);
      }
      return list;
    };
  };
  let classListApi;
  const classListFor = element => {
    if (classListApi === undefined) classListApi = buildClassListApi();
    return classListApi(element);
  };
  const listenersFor = (runtime, generation, type, create) => {
    const key = generationKey(runtime, generation, type);
    let listeners = apply(cacheGet, eventListeners, [key]);
    if (listeners === undefined && create) {
      listeners = new MapCtor();
      apply(cacheSet, eventListeners, [key, listeners]);
    }
    return listeners;
  };
  const listenerOptionsFor = (options, includeAddOptions) => {
    let capture = false;
    let once = false;
    let passive = false;
    let signal = null;
    if (typeof options === "boolean") {
      capture = options;
    } else if (options !== undefined && options !== null) {
      capture = !!options.capture;
      if (includeAddOptions) {
        passive = !!options.passive;
        once = !!options.once;
        signal = options.signal;
      }
    }
    if (signal != null) throw new TypeErrorCtor("AbortSignal event listeners are unsupported");
    return (capture ? listenerOptionCapture : 0)
      | (once ? listenerOptionOnce : 0)
      | (passive ? listenerOptionPassive : 0);
  };
  const invokeListener = (callback, currentTarget, event) => {
    if (typeof callback === "function") {
      apply(callback, currentTarget, [event]);
    } else {
      apply(callback.handleEvent, callback, [event]);
    }
  };
  const removeListenerAt = (listeners, entry, index, runtime, generation, type, node) => {
    apply(arraySplice, entry.callbacks, [index, 1]);
    eventListenerCount--;
    if (entry.callbacks.length !== 0) return;
    apply(cacheDelete, listeners, [node]);
    if (listeners.size === 0) {
      apply(cacheDelete, eventListeners, [generationKey(runtime, generation, type)]);
    }
  };
  const clearDocument = (resetListeners = true) => {
    for (let index = 0; index < dispatchDepth; index++) {
      const frame = dispatchFrames[index];
      frame.aborted = true;
      if (frame.dispatchState !== null) {
        frame.dispatchState.currentTarget = null;
        frame.dispatchState.eventPhase = 0;
        frame.dispatchState.inPassiveListener = false;
      }
    }
    apply(setClear, formResetInProgress, []);
    apply(setClear, formSubmissionInProgress, []);
    if (!resetListeners) return;
    apply(cacheClear, wrappers, []);
    apply(cacheClear, eventListeners, []);
    eventListenerCount = 0;
    wrapperRuntime = null;
    wrapperGeneration = null;
  };
  const dispatchEvent = (type, runtimeId, generationId, node, key, shiftKey, textEdit = null, pointerEvent = null, detail = 0, clientX = 0, clientY = 0, identityToken = null, isTrusted = false, syntheticPointer = false, reportListenerErrors = false, submitterToken = null, scriptEventState = null, scriptEvent = null) => {
    const isScriptEvent = scriptEventState !== null;
    const isClick = !isScriptEvent && type === "click";
    const isDoubleClick = !isScriptEvent && type === "dblclick";
    const isKeyDown = !isScriptEvent && type === "keydown";
    const isKeyUp = !isScriptEvent && type === "keyup";
    const isHostKeyboardEvent = isKeyDown || isKeyUp;
    const isBeforeInput = !isScriptEvent && type === "beforeinput";
    const isPaste = !isScriptEvent && type === "paste";
    const isReset = !isScriptEvent && type === "reset";
    const isSubmit = !isScriptEvent && type === "submit";
    const isPointerMove = !isScriptEvent && type === "pointermove";
    const isPointerDown = !isScriptEvent && type === "pointerdown";
    const isPointerUp = !isScriptEvent && type === "pointerup";
    const isPointerEvent = isPointerMove || isPointerDown || isPointerUp;
    const isTextEdit = textEdit !== null;
    const runtime = stringify(runtimeId);
    const generation = stringify(generationId);
    if (wrapperRuntime !== runtime || wrapperGeneration !== generation) {
      clearDocument();
      wrapperRuntime = runtime;
      wrapperGeneration = generation;
    }
    if (dispatchDepth >= maxEventDispatchDepth) {
      throw new RangeErrorCtor("event dispatch depth limit exceeded");
    }
    const frameIndex = dispatchDepth;
    let frame = dispatchFrames[frameIndex];
    if (frame === undefined) {
      frame = {
        path: [],
        eligibleCallbacks: [],
        dispatchState: null,
        aborted: false,
        nestedListenerError: false
      };
      dispatchFrames[frameIndex] = frame;
    }
    frame.path.length = 0;
    frame.eligibleCallbacks.length = 0;
    frame.dispatchState = null;
    frame.aborted = false;
    frame.nestedListenerError = false;
    dispatchDepth = frameIndex + 1;
    let failed = false;
    let firstError;
    try {
      const listeners = listenersFor(runtime, generation, type, false);
      let hasListeners = false;
      let cursor = node;
      while (cursor >= 0) {
        frame.path.push(cursor);
        const entry = listeners === undefined ? undefined : apply(cacheGet, listeners, [cursor]);
        if (entry !== undefined && entry.callbacks.length > 0) {
          hasListeners = true;
          for (let index = 0; index < entry.callbacks.length; index++) {
            frame.eligibleCallbacks.push(entry.callbacks[index]);
          }
        }
        cursor = identityToken === null
          ? parentNodeId(runtimeId, generationId, cursor)
          : bridge.parentNodeIdFor(identityToken, cursor);
      }
      if (frame.aborted) return 0;
      if (!hasListeners && !isReset && !isSubmit && !isScriptEvent) return 0;

      const target = wrap(isScriptEvent
        ? identityToken
        : identityToken === null
          ? eventTarget(runtimeId, generationId, node)
          : bridge.eventTargetFor(identityToken, node));
      if (target === null) return 0;
      const hostTypedEvent = isHostKeyboardEvent
        ? new KeyboardEvent(type, { bubbles: true, cancelable: true, composed: true, key, shiftKey })
        : isTextEdit
          ? new InputEvent(type, {
            bubbles: true,
            cancelable: isBeforeInput,
            composed: true,
            data: textEdit.hasData ? textEdit.data : null,
            inputType: textEdit.inputType,
            isComposing: false,
          })
          : null;
      let dispatchState = isScriptEvent ? scriptEventState : hostTypedEvent === null ? {
        currentTarget: target,
        eventPhase: 0,
        defaultPrevented: false,
        inPassiveListener: false,
        stopPropagation: false,
        stopImmediatePropagation: false
      } : eventStateFor(hostTypedEvent);
      frame.dispatchState = dispatchState;
      if (isHostKeyboardEvent || isTextEdit) {
        dispatchState.isTrusted = true;
      }
      dispatchState.target = target;
      dispatchState.currentTarget = null;
      dispatchState.eventPhase = 0;
      dispatchState.inPassiveListener = false;
      dispatchState.stopPropagation = false;
      dispatchState.stopImmediatePropagation = false;
      if (isScriptEvent || isHostKeyboardEvent || isTextEdit) {
        dispatchState.dispatching = true;
      }
      const eventInit = isScriptEvent ? scriptEvent : isTextEdit ? null : {
        type,
        isTrusted,
        detail,
        target,
        get currentTarget() { return dispatchState.currentTarget; },
        get eventPhase() { return dispatchState.eventPhase; },
        get defaultPrevented() { return dispatchState.defaultPrevented; },
        bubbles: true,
        cancelable: isClick || isDoubleClick || isKeyDown || isBeforeInput || isPaste || isReset || isSubmit || isPointerMove || isPointerDown || isPointerUp,
        preventDefault() {
          if (eventInit.cancelable && !dispatchState.inPassiveListener) dispatchState.defaultPrevented = true;
        },
        stopPropagation() { dispatchState.stopPropagation = true; },
        stopImmediatePropagation() {
          dispatchState.stopPropagation = true;
          dispatchState.stopImmediatePropagation = true;
        }
      };
      if (isClick || isDoubleClick) {
        eventInit.clientX = clientX;
        eventInit.clientY = clientY;
      }
      if (isSubmit) eventInit.submitter = submitterToken === null ? null : wrap(submitterToken);
      if (isClick) {
        eventInit.pointerId = syntheticPointer ? 0 : detail === 0 ? -1 : 1;
        eventInit.pointerType = detail === 0 ? "" : "mouse";
        eventInit.isPrimary = false;
        eventInit.button = 0;
        eventInit.buttons = 0;
      }
      if (syntheticPointer) {
        eventInit.width = 1;
        eventInit.height = 1;
        eventInit.pressure = 0;
      }
      if (!isTextEdit) {
        if (isPaste) {
          eventInit.composed = true;
          eventInit.clipboardData = null;
        } else if (!isScriptEvent && (type === "input" || type === "change")) {
          eventInit.cancelable = false;
          eventInit.composed = type === "input";
        } else if (!isScriptEvent && type === "select") {
          eventInit.cancelable = false;
          eventInit.composed = false;
        } else if (isReset) {
          eventInit.composed = false;
        } else if (isSubmit) {
          eventInit.composed = false;
        }
      }
      if (syntheticPointer || isPointerEvent || isDoubleClick) eventInit.composed = true;
      if (!isScriptEvent && (type === "keydown" || type === "keyup")) {
        eventInit.key = key;
        eventInit.shiftKey = shiftKey;
      }
      if (pointerEvent !== null) {
        eventInit.pointerId = pointerEvent.pointerId;
        eventInit.pointerType = pointerEvent.pointerType;
        eventInit.isPrimary = pointerEvent.isPrimary;
        eventInit.button = pointerEvent.button;
        eventInit.buttons = pointerEvent.buttons;
        eventInit.clientX = pointerEvent.clientX;
        eventInit.clientY = pointerEvent.clientY;
        eventInit.width = pointerEvent.width;
        eventInit.height = pointerEvent.height;
        eventInit.pressure = pointerEvent.pressure;
      }
      const event = isScriptEvent
        ? scriptEvent
        : apply(freeze, null, [hostTypedEvent === null ? eventInit : hostTypedEvent]);
      const eligibleCallbackIndex = record => {
        for (let index = 0; index < frame.eligibleCallbacks.length; index++) {
          if (frame.eligibleCallbacks[index] === record) return index;
        }
        return -1;
      };
      const invokeListeners = (pathIndex, capture, eventPhase) => {
        if (dispatchState.stopPropagation || frame.aborted) return;
        const currentNode = frame.path[pathIndex];
        const entry = listeners === undefined ? undefined : apply(cacheGet, listeners, [currentNode]);
        if (entry === undefined) return;
        dispatchState.currentTarget = entry.target;
        dispatchState.eventPhase = eventPhase;
        for (;;) {
          let next = -1;
          let eligibleIndex = -1;
          for (let index = 0; index < entry.callbacks.length; index++) {
            const record = entry.callbacks[index];
            const candidateIndex = eligibleCallbackIndex(record);
            if (candidateIndex !== -1 && record.capture === capture) {
              next = index;
              eligibleIndex = candidateIndex;
              break;
            }
          }
          if (next === -1) break;
          const record = entry.callbacks[next];
          frame.eligibleCallbacks[eligibleIndex] = null;
          if (record.once) {
            removeListenerAt(listeners, entry, next, runtime, generation, type, currentNode);
          }
          dispatchState.inPassiveListener = record.passive;
          try {
            invokeListener(record.callback, entry.target, event);
          } catch (error) {
            if (!failed) {
              failed = true;
              firstError = error;
            }
          } finally {
            dispatchState.inPassiveListener = false;
          }
          if (dispatchState.stopImmediatePropagation || frame.aborted) break;
        }
      };
      for (let pathIndex = frame.path.length - 1; pathIndex > 0; pathIndex--) {
        invokeListeners(pathIndex, true, 1);
        if (dispatchState.stopPropagation || frame.aborted) break;
      }
      if (!dispatchState.stopPropagation && !frame.aborted) {
        invokeListeners(0, true, 2);
        invokeListeners(0, false, 2);
      }
      if (!dispatchState.stopPropagation && !frame.aborted && (!isScriptEvent || dispatchState.bubbles)) {
        for (let pathIndex = 1; pathIndex < frame.path.length; pathIndex++) {
          invokeListeners(pathIndex, false, 3);
          if (dispatchState.stopPropagation || frame.aborted) break;
        }
      }
      if (frame.aborted) return 0;
      const listenerError = failed || frame.nestedListenerError;
      const reportsOutcome = isScriptEvent || isClick || isDoubleClick || isKeyDown || isBeforeInput || isPaste || isReset || isSubmit || isPointerMove || isPointerDown || isPointerUp || reportListenerErrors;
      if (failed && !reportsOutcome) throw firstError;
      if (frame.nestedListenerError && !reportsOutcome) {
        throw new ErrorCtor("nested event listener failed");
      }
      if (reportsOutcome) {
        return 1
          | (dispatchState.defaultPrevented ? 2 : 0)
          | (listenerError ? 4 : 0);
      }
      return 1;
    } finally {
      if (failed || frame.nestedListenerError) {
        const parentFrame = frameIndex === 0 ? undefined : dispatchFrames[frameIndex - 1];
        if (parentFrame !== undefined) parentFrame.nestedListenerError = true;
      }
      frame.path.length = 0;
      frame.eligibleCallbacks.length = 0;
      if (frame.dispatchState !== null) {
        frame.dispatchState.currentTarget = null;
        frame.dispatchState.eventPhase = 0;
        frame.dispatchState.inPassiveListener = false;
        frame.dispatchState.dispatching = false;
      }
      frame.dispatchState = null;
      frame.aborted = false;
      dispatchDepth = frameIndex;
    }
  };
  const dispatchScriptEvent = (handle, event, state) => dispatchEvent(
    state.type,
    handle.runtime,
    handle.generation,
    handle.node,
    "",
    false,
    null,
    null,
    0,
    0,
    0,
    handle,
    false,
    false,
    true,
    null,
    state,
    event
  );
  const dispatchTrustedFocusEvent = (target, type, relatedTarget, bubbles = false) => {
    const event = new FocusEvent(type, {
      bubbles,
      cancelable: false,
      composed: true,
      relatedTarget,
    });
    const state = eventStateFor(event);
    state.isTrusted = true;
    return dispatchScriptEvent(handleFor(target), event, state);
  };
  let focusTransitionToken = null;
  const focusedElement = () => {
    const element = document.activeElement;
    return element !== null && querySelectorTestResult(bridge.matches(handleFor(element), ":focus"))
      ? element
      : null;
  };
  const dispatchOwnerFocusTransition = (
    generationId,
    hasPreviousTarget,
    previousNode,
    hasNextTarget,
    nextNode,
    focusVisible,
    ownerFocusRevision
  ) => {
    const previousTarget = hasPreviousTarget
      ? wrap(bridge.focusTransitionTarget(generationId, previousNode))
      : null;
    const nextTarget = hasNextTarget
      ? wrap(bridge.focusTransitionTarget(generationId, nextNode))
      : null;
    if ((hasPreviousTarget && previousTarget === null) ||
        (hasNextTarget && nextTarget === null) || (focusVisible && nextTarget === null)) return 0;
    const previousHandle = previousTarget === null ? null : handleFor(previousTarget);
    const nextHandle = nextTarget === null ? null : handleFor(nextTarget);
    if (!bridge.beginOwnerFocusTransition(
      generationId,
      hasPreviousTarget, previousNode,
      hasNextTarget, nextNode,
      ownerFocusRevision
    )) return 0;

    const transition = {};
    focusTransitionToken = transition;
    let outcome = 0;
    if (previousTarget !== null) {
      outcome |= dispatchTrustedFocusEvent(previousTarget, "blur", nextTarget);
      const focusoutTarget = focusTransitionToken === transition &&
        nextHandle !== null && bridge.canRequestFocus(nextHandle)
        ? nextTarget
        : focusedElement();
      outcome |= dispatchTrustedFocusEvent(previousTarget, "focusout", focusoutTarget, true);
      if (focusTransitionToken !== transition) {
        return outcome | focusTransitionDispatched;
      }
    }
    if (!bridge.finishOwnerFocusTransition(
      generationId,
      hasNextTarget, nextNode,
      focusVisible,
      ownerFocusRevision
    )) {
      return previousTarget === null ? outcome : outcome | focusTransitionDispatched;
    }
    if (nextTarget !== null) {
      outcome |= dispatchTrustedFocusEvent(nextTarget, "focus", previousTarget);
      outcome |= dispatchTrustedFocusEvent(nextTarget, "focusin", previousTarget, true);
    }
    return outcome | focusTransitionDispatched;
  };
  const dispatchSyntheticClickForElement = handle =>
    dispatchEvent(
      "click", handle.runtime, handle.generation, handle.node, "", false,
      null, null, 0, 0, 0, handle, false, true
    );
  const submitFormWithEvent = submitter => {
    const form = bridge.formOwnerForSubmitActivation(submitter);
    if (form === null) return 0;
    if (!beginFormSubmission(form.runtime, form.generation, form.node)) return 0;
    try {
      const outcome = dispatchEvent(
        "submit", form.runtime, form.generation, form.node, "", false,
        null, null, 0, 0, 0, form, true, false, false, submitter
      );
      if ((outcome & 1) !== 0 && (outcome & 2) === 0) {
        bridge.queueFormSubmission(form, submitter);
      }
      return outcome;
    } finally {
      endFormSubmission(form.runtime, form.generation, form.node);
    }
  };
  const dispatchFormSubmitForActivation = (runtimeId, generationId, node) =>
    submitFormWithEvent({
      runtime: stringify(runtimeId),
      generation: stringify(generationId),
      node
    });
  const resetFormWithEvent = handle => {
    if (!beginFormReset(handle.runtime, handle.generation, handle.node)) return;
    try {
      const outcome = dispatchEvent(
        "reset", handle.runtime, handle.generation, handle.node, "", false,
        null, null, 0, 0, 0, handle, true
      );
      if ((outcome & 1) !== 0 && (outcome & 2) === 0) bridge.resetForm(handle);
    } finally {
      endFormReset(handle.runtime, handle.generation, handle.node);
    }
  };
  const dispatchCheckableInputActivationEvent = (handle, type) => {
    if (type === "click") return dispatchSyntheticClickForElement(handle);
    return dispatchEvent(
      type, handle.runtime, handle.generation, handle.node, "", false,
      null, null, 0, 0, 0, handle, true, false, true
    );
  };
  const dispatchClick = (runtimeId, generationId, node, detail, clientX, clientY) =>
    dispatchEvent("click", runtimeId, generationId, node, "", false, null, null, detail, clientX, clientY, null, true);
  const dispatchFixtureEvent = (type, runtimeId, generationId, node, key, shiftKey, detail = 0) =>
    dispatchEvent(type, runtimeId, generationId, node, key, shiftKey, null, null, detail, 0, 0, null, true);
  const dispatchDoubleClick = (runtimeId, generationId, node, clientX, clientY) =>
    dispatchEvent("dblclick", runtimeId, generationId, node, "", false, null, null, 2, clientX, clientY, null, true);
  const dispatchTextEdit = (type, runtimeId, generationId, node, hasData, data, inputType) =>
    dispatchEvent(type, runtimeId, generationId, node, "", false, { hasData, data, inputType }, null, 0, 0, 0, null, true);
  const dispatchPointerEvent = (type, runtimeId, generationId, node, clientX, clientY, buttons) =>
    dispatchEvent(type, runtimeId, generationId, node, "", false, null, {
      pointerId: 1,
      pointerType: "mouse",
      isPrimary: true,
      button: type === "pointermove" ? -1 : 0,
      buttons,
      clientX,
      clientY,
      width: 1,
      height: 1,
      pressure: buttons > 0 ? 0.5 : 0
    }, 0, 0, 0, null, true);
  const nodePrototype = Object.create(null);
  const handleFor = node => {
    const handle = handles.get(node);
    if (handle === undefined) throw new TypeError("Invalid DOM node receiver");
    return handle;
  };
  const wrap = handle => {
    if (handle == null) return null;
    if (wrapperRuntime !== handle.runtime || wrapperGeneration !== handle.generation) {
      clearDocument();
      wrapperRuntime = handle.runtime;
      wrapperGeneration = handle.generation;
    }
    const cachedRef = apply(cacheGet, wrappers, [handle.node]);
    const cached = cachedRef === undefined ? undefined : apply(weakRefDeref, cachedRef, []);
    if (cached !== undefined) return cached;

    const nodeName = bridge.nodeName(handle);
    const prototype = interfacePrototypeFor(handle, nodeName);
    const target = objectCreate(prototype);
    handles.set(target, handle);
    const node = nodeName === "OPTION" || nodeName === "SELECT"
      ? new ProxyCtor(target, selectionInterfaceHandler)
      : target;
    handles.set(node, handle);
    apply(cacheSet, wrappers, [handle.node, new weakRef(node)]);
    return node;
  };

  const nodeListLengths = new WeakMap();
  const nodeListLength = collection => {
    const length = apply(weakMapGet, nodeListLengths, [collection]);
    if (length === undefined) throw new TypeErrorCtor("Invalid NodeList receiver");
    return length;
  };
  const nodeListPrototype = objectCreate(null);
  const nodeListProperties = {
    entries: {
      value: arrayEntries,
      writable: true,
      enumerable: true,
      configurable: true
    },
    forEach: {
      value: arrayForEach,
      writable: true,
      enumerable: true,
      configurable: true
    },
    item: {
      value(index) {
        const length = nodeListLength(this);
        const converted = toUnsignedLong(index);
        return converted < length ? reflectGet(this, converted) : null;
      },
      writable: true,
      enumerable: true,
      configurable: true
    },
    length: {
      get() { return nodeListLength(this); },
      enumerable: true,
      configurable: true
    }
  };
  nodeListProperties.keys = {
    value: arrayKeys,
    writable: true,
    enumerable: true,
    configurable: true
  };
  nodeListProperties.values = {
    value: arrayValues,
    writable: true,
    enumerable: true,
    configurable: true
  };
  nodeListProperties[symbolIterator] = {
    value: arrayValues,
    writable: true,
    enumerable: false,
    configurable: true
  };
  objectDefineProperties(nodeListPrototype, nodeListProperties);

  const isSupportedNodeListIndex = (property, length) => {
    if (typeof property !== "string") {
      return false;
    }
    const index = property >>> 0;
    return `${index}` === property && index < length;
  };

  const querySelectorAllResult = result => {
    if (result === false) {
      throw namedError("SyntaxError", "selector is invalid or outside the supported subset");
    }
    if (result === true) {
      throw namedError("RangeError", "selector exceeds the supported byte limit");
    }

    const collectionTarget = objectCreate(nodeListPrototype);
    const nodeIds = result.nodeIds;
    const length = nodeIds.length;
    const collectionHandler = objectCreate(null);
    collectionHandler.defineProperty = (target, property, descriptor) =>
      isSupportedNodeListIndex(property, length)
        ? false
        : apply(reflectDefineProperty, reflectObject, [target, property, descriptor]);
    collectionHandler.deleteProperty = (target, property) =>
      isSupportedNodeListIndex(property, length)
        ? false
        : apply(reflectDeleteProperty, reflectObject, [target, property]);
    collectionHandler.preventExtensions = () => false;
    const indexedDescriptor = {
      value: undefined,
      writable: false,
      enumerable: true,
      configurable: true
    };
    for (let index = 0; index < length; index++) {
      indexedDescriptor.value = wrap({
        runtime: result.runtime,
        generation: result.generation,
        node: nodeIds[index]
      });
      reflectDefineProperty(collectionTarget, `${index}`, indexedDescriptor);
    }
    const collection = new ProxyCtor(collectionTarget, collectionHandler);
    apply(weakMapSet, nodeListLengths, [collection, length]);
    return collection;
  };

  const querySelectorArgument = selectors => {
    const selector = requireUtf8DomString(toDOMString(selectors));
    if (selector.length > maxQuerySelectorCodeUnits) {
      throw namedError("RangeError", "selector exceeds the supported code-unit limit");
    }
    return selector;
  };
  const querySelectorResult = result => {
    if (result === false) {
      throw namedError("SyntaxError", "selector is invalid or outside the supported subset");
    }
    if (result === true) {
      throw namedError("RangeError", "selector exceeds the supported byte limit");
    }
    return wrap(result);
  };
  const querySelectorTestResult = result => {
    if (result === 2) {
      throw namedError("SyntaxError", "selector is invalid or outside the supported subset");
    }
    if (result === 3) {
      throw namedError("RangeError", "selector exceeds the supported byte limit");
    }
    return result === 1;
  };

  const defineWebIdlProperties = (target, properties) => {
    for (const name of objectKeys(properties)) {
      const descriptor = properties[name];
      descriptor.enumerable = true;
      descriptor.configurable = true;
      if (objectHasOwn(descriptor, "value")) descriptor.writable = true;
    }
    objectDefineProperties(target, properties);
  };

  defineWebIdlProperties(nodePrototype, {
    nodeType: { get() { return bridge.nodeType(handleFor(this)); } },
    nodeName: { get() { return bridge.nodeName(handleFor(this)); } },
    nodeValue: {
      get() {
        const value = bridge.nodeValue(handleFor(this));
        return value === undefined ? null : value;
      },
      set(value) {
        const handle = handleFor(this);
        const text = value == null ? "" : toDOMString(value);
        if (bridge.nodeType(handle) === 3) requireUtf8DomString(text);
        bridge.setNodeValue(handle, text);
      }
    },
    textContent: {
      get() {
        const value = bridge.textContent(handleFor(this));
        return value === undefined ? null : value;
      },
      set(value) {
        const handle = handleFor(this);
        const text = value == null ? "" : toDOMString(value);
        const nodeType = bridge.nodeType(handle);
        if (nodeType === 9) return;
        requireUtf8DomString(text);
        bridge.setTextContent(handle, text);
      }
    },
    isConnected: { get() { return bridge.isConnected(handleFor(this)); } },
    ownerDocument: {
      get() { return wrap(bridge.ownerDocument(handleFor(this))); },
      enumerable: true,
      configurable: true
    },
    parentNode: { get() { return wrap(bridge.parentNode(handleFor(this))); } },
    parentElement: { get() { return wrap(bridge.parentElement(handleFor(this))); } },
    firstChild: { get() { return wrap(bridge.firstChild(handleFor(this))); } },
    lastChild: { get() { return wrap(bridge.lastChild(handleFor(this))); } },
    previousSibling: { get() { return wrap(bridge.previousSibling(handleFor(this))); } },
    nextSibling: { get() { return wrap(bridge.nextSibling(handleFor(this))); } },
    hasChildNodes: { value() { return bridge.hasChildNodes(handleFor(this)); } },
    contains: { value(other) {
      if (arguments.length === 0) throw new TypeErrorCtor("contains requires a node or null argument");
      return bridge.contains(handleFor(this), other == null ? null : handleFor(other));
    } },
    appendChild: { value(child) {
      if (arguments.length === 0) throw new TypeErrorCtor("appendChild requires a node argument");
      const result = bridge.appendChild(handleFor(this), handleFor(child));
      if (result === 1) {
        throw namedError("HierarchyRequestError", "The requested insertion would violate the node hierarchy");
      }
      return child;
    } },
    insertBefore: { value(child, referenceChild) {
      if (arguments.length < 2) throw new TypeErrorCtor("insertBefore requires a node and a reference child");
      const result = bridge.insertBefore(
        handleFor(this),
        referenceChild == null ? null : handleFor(referenceChild),
        handleFor(child));
      if (result === 1) {
        throw namedError("NotFoundError", "The reference node is not a child of this node");
      }
      if (result === 2) {
        throw namedError("HierarchyRequestError", "The requested insertion would violate the node hierarchy");
      }
      return child;
    } },
    replaceChild: { value(newChild, oldChild) {
      if (arguments.length < 2) throw new TypeErrorCtor("replaceChild requires a new and old child");
      const parentHandle = handleFor(this);
      const newHandle = handleFor(newChild);
      const oldHandle = handleFor(oldChild);
      const result = bridge.replaceChild(parentHandle, oldHandle, newHandle);
      if (result === 1) {
        throw namedError("NotFoundError", "The node to be replaced is not a child of this node");
      }
      if (result === 2) {
        throw namedError("HierarchyRequestError", "The requested replacement would violate the node hierarchy");
      }
      return oldChild;
    } },
    removeChild: { value(child) {
      if (arguments.length === 0) throw new TypeErrorCtor("removeChild requires a node argument");
      if (!bridge.removeChild(handleFor(this), handleFor(child))) {
        throw namedError("NotFoundError", "The node to be removed is not a child of this node");
      }
      return child;
    } },
    reset: { value() {
      const handle = handleFor(this);
      if (!bridge.isForm(handle)) throw new TypeErrorCtor("reset requires a form element");
      resetFormWithEvent(handle);
    } },
    addEventListener: { value(type, callback, options) {
      if (arguments.length === 0) throw new TypeErrorCtor("addEventListener requires an event type");
      type = boundedEventType(type);
      const nullCallback = callback === null || callback === undefined;
      if (!nullCallback && typeof callback !== "function" && typeof callback !== "object") {
        throw new TypeErrorCtor("Event listener must be a function or object");
      }
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) throw new TypeErrorCtor("Event listeners require an element");
      const listenerOptions = listenerOptionsFor(options, true);
      if (nullCallback) return;

      let listeners = listenersFor(handle.runtime, handle.generation, type, false);
      let entry = listeners === undefined
        ? undefined
        : apply(cacheGet, listeners, [handle.node]);
      if (entry !== undefined) {
        for (let index = 0; index < entry.callbacks.length; index++) {
          if (entry.callbacks[index].callback === callback
            && entry.callbacks[index].capture === ((listenerOptions & listenerOptionCapture) !== 0)) return;
        }
      }
      if (eventListenerCount >= maxEventListeners) {
        throw new RangeErrorCtor("event listener limit exceeded");
      }
      if (listeners === undefined) {
        listeners = listenersFor(handle.runtime, handle.generation, type, true);
      }
      if (entry === undefined) {
        entry = { target: this, callbacks: [] };
        apply(cacheSet, listeners, [handle.node, entry]);
      }
      apply(arrayPush, entry.callbacks, [{
        callback,
        capture: (listenerOptions & listenerOptionCapture) !== 0,
        once: (listenerOptions & listenerOptionOnce) !== 0,
        passive: (listenerOptions & listenerOptionPassive) !== 0
      }]);
      eventListenerCount++;
    } },
    removeEventListener: { value(type, callback, options) {
      if (arguments.length === 0) throw new TypeErrorCtor("removeEventListener requires an event type");
      type = boundedEventType(type);
      const nullCallback = callback === null || callback === undefined;
      if (!nullCallback && typeof callback !== "function" && typeof callback !== "object") {
        throw new TypeErrorCtor("Event listener must be a function or object");
      }
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) throw new TypeErrorCtor("Event listeners require an element");
      const listenerOptions = listenerOptionsFor(options, false);
      if (nullCallback) return;

      const listeners = listenersFor(handle.runtime, handle.generation, type, false);
      if (listeners === undefined) return;
      const entry = apply(cacheGet, listeners, [handle.node]);
      if (entry === undefined) return;
      const capture = (listenerOptions & listenerOptionCapture) !== 0;
      for (let index = 0; index < entry.callbacks.length; index++) {
        if (entry.callbacks[index].callback !== callback || entry.callbacks[index].capture !== capture) continue;
        removeListenerAt(
          listeners,
          entry,
          index,
          stringify(handle.runtime),
          stringify(handle.generation),
          type,
          handle.node
        );
        return;
      }
    } },
    classList: { get() { return classListFor(this); } },
    className: {
      get() { return bridge.className(handleFor(this)); },
      set(value) {
        if (typeof value === "symbol") {
          throw new TypeErrorCtor("Cannot convert a Symbol value to a string");
        }
        bridge.setClassName(handleFor(this), stringify(value));
      }
    },
    getAttribute: { value(name) {
      const value = bridge.getAttribute(handleFor(this), toDOMString(name));
      return value === undefined ? null : value;
    } },
    hasAttribute: { value(name) {
      return bridge.hasAttribute(handleFor(this), toDOMString(name));
    } },
    setAttribute: { value(name, value) {
      bridge.setAttribute(handleFor(this), toDOMString(name), toDOMString(value));
    } },
    removeAttribute: { value(name) {
      bridge.removeAttribute(handleFor(this), toDOMString(name));
    } },
    toggleAttribute: { value(name, force) {
      return bridge.toggleAttribute(
        handleFor(this), toDOMString(name), arguments.length > 1, !!force
      );
    } },
    checked: {
      get() { return bridge.checked(handleFor(this)); },
      set(value) { bridge.setChecked(handleFor(this), !!value); }
    },
    indeterminate: {
      get() { return bridge.indeterminate(handleFor(this)); },
      set(value) { bridge.setIndeterminate(handleFor(this), !!value); }
    },
    type: {
      get() { return bridge.elementType(handleFor(this)); },
      set(value) { bridge.setElementType(handleFor(this), toDOMString(value)); }
    },
    value: {
      get() { return bridge.inputValue(handleFor(this)); },
      set(value) { bridge.setInputValue(handleFor(this), toDOMString(value)); }
    },
    select: { value() { bridge.selectTextInput(handleFor(this)); } },
    selectionStart: {
      get() { return bridge.inputSelectionOffset(handleFor(this), false) ?? null; },
      set(value) {
        bridge.setInputSelectionOffset(handleFor(this), false, toUnsignedLong(value));
      }
    },
    selectionEnd: {
      get() { return bridge.inputSelectionOffset(handleFor(this), true) ?? null; },
      set(value) {
        bridge.setInputSelectionOffset(handleFor(this), true, toUnsignedLong(value));
      }
    },
    selectionDirection: {
      get() { return bridge.inputSelectionDirection(handleFor(this)) ?? null; },
      set(value) {
        bridge.setInputSelectionDirection(handleFor(this), toDOMString(value));
      }
    },
    setSelectionRange: { value(start, end) {
      if (arguments.length < 2) {
        throw new TypeErrorCtor("setSelectionRange requires start and end arguments");
      }
      const direction = arguments.length > 2 ? toDOMString(arguments[2]) : "none";
      bridge.setTextInputSelectionRange(
        handleFor(this), toUnsignedLong(start), toUnsignedLong(end), direction
      );
    } },
    disabled: {
      get() { return bridge.disabled(handleFor(this)); },
      set(value) { bridge.setDisabled(handleFor(this), !!value); }
    },
    readOnly: {
      get() { return bridge.readOnly(handleFor(this)); },
      set(value) { bridge.setReadOnly(handleFor(this), !!value); }
    },
    data: {
      get() { return bridge.data(handleFor(this)); },
      set(value) { bridge.setData(handleFor(this), String(value)); }
    }
  });
  const insertChildNode = (receiverObject, args, insertBeforeReceiver) => {
    const receiver = handleFor(receiverObject);
    const receiverType = bridge.nodeType(receiver);
    if (receiverType !== 1 && receiverType !== 3) {
      throw new TypeErrorCtor("before and after require an Element or Text receiver");
    }
    if (args.length === 0) return;
    if (args.length !== 1) {
      throw new TypeErrorCtor("before and after support at most one node argument");
    }
    const newChild = handleFor(args[0]);
    const newChildType = bridge.nodeType(newChild);
    if (newChildType !== 1 && newChildType !== 3) {
      throw namedError("HierarchyRequestError", "The requested insertion would violate the node hierarchy");
    }
    const parent = bridge.parentNode(receiver);
    if (parent === null || parent === undefined) return;
    if (bridge.nodeType(parent) === 9) {
      throw namedError("HierarchyRequestError", "The requested insertion would violate the document hierarchy");
    }
    const reference = insertBeforeReceiver ? receiver : bridge.nextSibling(receiver);
    const result = bridge.insertBefore(parent, reference, newChild);
    if (result === 1) {
      throw namedError("NotFoundError", "The reference node is not a child of its parent");
    }
    if (result === 2) {
      throw namedError("HierarchyRequestError", "The requested insertion would violate the node hierarchy");
    }
  };
  const childNodePrototype = objectCreate(nodePrototype);
  defineWebIdlProperties(childNodePrototype, {
    remove: { value() { bridge.removeNode(handleFor(this)); } },
    before: { value() { insertChildNode(this, arguments, true); } },
    after: { value() { insertChildNode(this, arguments, false); } },
    replaceWith: { value() {
      const receiver = handleFor(this);
      const receiverType = bridge.nodeType(receiver);
      if (receiverType !== 1 && receiverType !== 3) {
        throw new TypeErrorCtor("replaceWith requires an Element or Text receiver");
      }
      if (arguments.length === 0) {
        bridge.removeNode(receiver);
        return;
      }
      if (arguments.length !== 1) {
        throw new TypeErrorCtor("replaceWith supports at most one node argument");
      }
      const newChild = handleFor(arguments[0]);
      const replacementType = bridge.nodeType(newChild);
      if (replacementType !== 1 && replacementType !== 3) {
        throw namedError("HierarchyRequestError", "The requested replacement would violate the node hierarchy");
      }
      const parent = bridge.parentNode(receiver);
      if (parent === null || parent === undefined) return;
      if (bridge.nodeType(parent) === 9 && (receiverType !== 1 || replacementType !== 1)) {
        throw namedError("HierarchyRequestError", "The requested replacement would violate the document hierarchy");
      }
      const result = bridge.replaceChild(parent, receiver, newChild);
      if (result === 1) {
        throw namedError("NotFoundError", "The node to be replaced is not a child of its parent");
      }
      if (result === 2) {
        throw namedError("HierarchyRequestError", "The requested replacement would violate the node hierarchy");
      }
    } }
  });
  const elementPrototype = objectCreate(childNodePrototype);
  const insertElementChild = (receiverObject, args, prepend) => {
    const parent = handleFor(receiverObject);
    if (bridge.nodeType(parent) !== 1) {
      throw new TypeErrorCtor("append and prepend require an Element receiver");
    }
    if (args.length === 0) return;
    if (args.length !== 1) {
      throw new TypeErrorCtor("append and prepend support at most one node argument");
    }
    const child = handleFor(args[0]);
    const childType = bridge.nodeType(child);
    if (childType !== 1 && childType !== 3) {
      throw namedError("HierarchyRequestError", "The requested insertion would violate the node hierarchy");
    }
    const reference = prepend ? bridge.firstChild(parent) : null;
    const result = bridge.insertBefore(parent, reference, child);
    if (result === 1) {
      throw namedError("NotFoundError", "The reference node is not a child of its parent");
    }
    if (result === 2) {
      throw namedError("HierarchyRequestError", "The requested insertion would violate the node hierarchy");
    }
  };
  Object.defineProperties(elementPrototype, {
    dispatchEvent: { writable: true, value(event) {
      if (arguments.length === 0) throw new TypeErrorCtor("dispatchEvent requires an Event");
      const state = eventStateFor(event);
      if (state.dispatching) {
        throw namedError("InvalidStateError", "The event is already being dispatched");
      }
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) {
        throw new TypeErrorCtor("dispatchEvent requires an Element receiver");
      }
      dispatchScriptEvent(handle, event, state);
      return !state.defaultPrevented;
    } },
    click: { value() {
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) {
        throw new TypeErrorCtor("click requires an Element receiver");
      }
      if (bridge.isDisabledFormControl(handle)) return;
      const key = stringify(handle.runtime) + ":" + stringify(handle.generation) + ":" + stringify(handle.node);
      if (apply(setHas, clickInProgress, [key])) return;
      const nodeName = bridge.nodeName(handle);
      const inputType = nodeName === "INPUT" ? bridge.elementType(handle) : null;
      const checkableInput = inputType === "checkbox" || inputType === "radio";
      const boundedButtonClick = (nodeName === "BUTTON" || nodeName === "INPUT")
        && bridge.supportsBoundedClickActivation(handle);
      if ((apply(setHas, clickActivationTags, [nodeName]) && !checkableInput && !boundedButtonClick)
        || ((nodeName === "A" || nodeName === "AREA") && bridge.hasAttribute(handle, "href"))) {
        throw namedError("NotSupportedError", "Synthetic click activation is not supported for this element");
      }
      const activationControl = checkableInput ? null : bridge.resetControlForActivation(handle);
      apply(setAdd, clickInProgress, [key]);
      try {
        if (checkableInput) {
          const click = bridge.beginCheckableInputClick(handle);
          let outcome;
          try {
            outcome = dispatchCheckableInputActivationEvent(handle, "click");
          } catch (error) {
            bridge.finishCheckableInputClick(click, true);
            throw error;
          }
          if (bridge.finishCheckableInputClick(click, (outcome & 2) !== 0)) {
            dispatchCheckableInputActivationEvent(handle, "input");
            dispatchCheckableInputActivationEvent(handle, "change");
          }
        } else {
          const outcome = dispatchSyntheticClickForElement(handle);
          if ((outcome & 2) === 0 && activationControl !== null) {
            const resetForm = bridge.resetFormOwnerForActivation(activationControl);
            if (resetForm !== null) {
              resetFormWithEvent(resetForm);
            } else {
              submitFormWithEvent(activationControl);
            }
          }
        }
      } finally {
        apply(setDelete, clickInProgress, [key]);
      }
    } },
    replaceChildren: { value() {
      const parent = handleFor(this);
      if (bridge.nodeType(parent) !== 1) {
        throw new TypeErrorCtor("replaceChildren requires an Element receiver");
      }
      if (arguments.length === 0) {
        bridge.setTextContent(parent, "");
        return;
      }
      if (arguments.length !== 1) {
        throw new TypeErrorCtor("replaceChildren supports at most one node argument");
      }
      const child = handleFor(arguments[0]);
      const childType = bridge.nodeType(child);
      if (childType !== 1 && childType !== 3) {
        throw namedError("HierarchyRequestError", "The requested replacement would violate the node hierarchy");
      }
      const result = bridge.replaceChildrenWithNode(parent, child);
      if (result === 1) {
        throw namedError("HierarchyRequestError", "The requested replacement would violate the node hierarchy");
      }
    } },
    focus: { value() {
      const handle = handleFor(this);
      const previousTarget = focusedElement();
      if (previousTarget === this) {
        bridge.requestFocus(handle);
        return;
      }
      if (!bridge.canRequestFocus(handle)) return;
      const transition = {};
      focusTransitionToken = transition;
      if (previousTarget !== null) {
        bridge.requestBlur(handleFor(previousTarget));
        dispatchTrustedFocusEvent(previousTarget, "blur", this);
        const focusoutTarget = focusTransitionToken === transition && bridge.canRequestFocus(handle)
          ? this
          : focusedElement();
        dispatchTrustedFocusEvent(previousTarget, "focusout", focusoutTarget, true);
        if (focusTransitionToken !== transition) return;
      }
      bridge.requestFocus(handle);
      if (focusTransitionToken === transition && focusedElement() === this) {
        dispatchTrustedFocusEvent(this, "focus", previousTarget);
        dispatchTrustedFocusEvent(this, "focusin", previousTarget, true);
      }
    } },
    blur: { value() {
      const handle = handleFor(this);
      if (focusedElement() !== this) {
        bridge.requestBlur(handle);
        return;
      }
      focusTransitionToken = {};
      bridge.requestBlur(handle);
      dispatchTrustedFocusEvent(this, "blur", null);
      dispatchTrustedFocusEvent(this, "focusout", null, true);
    } },
    append: { value() { insertElementChild(this, arguments, false); } },
    prepend: { value() { insertElementChild(this, arguments, true); } },
    closest: { value(selectors) {
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) {
        throw new TypeErrorCtor("closest requires an element receiver");
      }
      return querySelectorResult(bridge.closest(handle, querySelectorArgument(selectors)));
    } },
    matches: { value(selectors) {
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) {
        throw new TypeErrorCtor("matches requires an element receiver");
      }
      return querySelectorTestResult(bridge.matches(handle, querySelectorArgument(selectors)));
    } },
    querySelector: { value(selectors) {
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) {
        throw new TypeErrorCtor("querySelector requires an element receiver");
      }
      return querySelectorResult(bridge.querySelectorFrom(handle, querySelectorArgument(selectors)));
    } },
    querySelectorAll: { value(selectors) {
      const handle = handleFor(this);
      if (bridge.nodeType(handle) !== 1) {
        throw new TypeErrorCtor("querySelectorAll requires an element receiver");
      }
      return querySelectorAllResult(
        bridge.querySelectorAllFrom(handle, querySelectorArgument(selectors))
      );
    } },
    tabIndex: {
      get() { return bridge.tabIndex(handleFor(this)); },
      set(value) { bridge.setTabIndex(handleFor(this), toLong(value)); }
    }
  });
  freeze(elementPrototype);

  const nameNodePrototype = objectCreate(elementPrototype);
  objectDefineProperties(nameNodePrototype, {
    name: {
      get() { return bridge.elementName(handleFor(this)); },
      set(value) { bridge.setElementName(handleFor(this), toDOMString(value)); }
    }
  });
  freeze(nameNodePrototype);

  const selectNodePrototype = objectCreate(nameNodePrototype);
  objectDefineProperties(selectNodePrototype, {
    value: {
      get() { return bridge.selectValue(handleFor(this)); },
      set(value) { bridge.setSelectValue(handleFor(this), toDOMString(value)); }
    },
    selectedIndex: {
      get() { return bridge.selectSelectedIndex(handleFor(this)); },
      set(value) { bridge.setSelectSelectedIndex(handleFor(this), toLong(value)); }
    }
  });
  freeze(selectNodePrototype);

  const optionNodePrototype = objectCreate(elementPrototype);
  objectDefineProperties(optionNodePrototype, {
    selected: {
      get() { return bridge.optionSelected(handleFor(this)); },
      set(value) { bridge.setOptionSelected(handleFor(this), !!value); }
    }
  });
  freeze(optionNodePrototype);

  const interfacePrototypeFor = (handle, nodeName) => nodeName === "\u0023document"
    ? nodePrototype
    : nodeName === "\u0023text"
      ? childNodePrototype
      : bridge.supportsOptionSelection(handle)
        ? optionNodePrototype
        : bridge.supportsSelect(handle)
          ? selectNodePrototype
          : bridge.supportsElementName(handle) ? nameNodePrototype : elementPrototype;
  const defineExpando = (target, property, value) => reflectDefineProperty(target, property, {
    value,
    writable: true,
    enumerable: true,
    configurable: true
  });
  const selectionInterfaceHandler = {
    get(target, property, receiver) {
      if (!objectHasOwn(target, property)) {
        if (property === "selected") {
          const handle = handleFor(target);
          return bridge.supportsOptionSelection(handle)
            ? bridge.optionSelected(handle)
            : undefined;
        }
        if (property === "selectedIndex") {
          const handle = handleFor(target);
          return bridge.supportsSelect(handle)
            ? bridge.selectSelectedIndex(handle)
            : undefined;
        }
        if (property === "value") {
          const prototype = objectGetPrototypeOf(target);
          if (prototype === selectNodePrototype || prototype === nameNodePrototype) {
            const handle = handleFor(target);
            return bridge.supportsSelect(handle)
              ? bridge.selectValue(handle)
              : undefined;
          }
        }
      }
      return reflectGet(target, property, receiver);
    },
    has(target, property) {
      if (!objectHasOwn(target, property)) {
        if (property === "selected") {
          return bridge.supportsOptionSelection(handleFor(target));
        }
        if (property === "selectedIndex") {
          return bridge.supportsSelect(handleFor(target));
        }
        if (property === "value") {
          const prototype = objectGetPrototypeOf(target);
          if (prototype === selectNodePrototype || prototype === nameNodePrototype) {
            return bridge.supportsSelect(handleFor(target));
          }
        }
      }
      return reflectHas(target, property);
    },
    set(target, property, value, receiver) {
      if (!objectHasOwn(target, property)) {
        if (property === "selected") {
          const handle = handleFor(target);
          if (bridge.supportsOptionSelection(handle)) {
            bridge.setOptionSelected(handle, !!value);
            return true;
          }
          return defineExpando(target, property, value);
        }
        if (property === "selectedIndex") {
          const handle = handleFor(target);
          if (bridge.supportsSelect(handle)) {
            bridge.setSelectSelectedIndex(handle, toLong(value));
            return true;
          }
          return defineExpando(target, property, value);
        }
        if (property === "value") {
          const prototype = objectGetPrototypeOf(target);
          if (prototype === selectNodePrototype || prototype === nameNodePrototype) {
            const handle = handleFor(target);
            if (bridge.supportsSelect(handle)) {
              bridge.setSelectValue(handle, toDOMString(value));
              return true;
            }
            return defineExpando(target, property, value);
          }
        }
      }
      return reflectSet(target, property, value, receiver);
    }
  };

  const document = Object.freeze({
    get activeElement() {
      if (this !== document) throw new TypeErrorCtor("Illegal invocation");
      return wrap(bridge.getActiveElement());
    },
    getElementById(id) { return wrap(bridge.getElementById(String(id))); },
    querySelector(selectors) {
      return querySelectorResult(bridge.querySelector(querySelectorArgument(selectors)));
    },
    querySelectorAll(selectors) {
      return querySelectorAllResult(
        bridge.querySelectorAll(querySelectorArgument(selectors))
      );
    },
    createElement(localName, options) {
      if (arguments.length === 0) throw new TypeErrorCtor("createElement requires a local name");
      if (arguments.length > 1 && options !== undefined) {
        throw namedError("NotSupportedError", "Element creation options are unsupported");
      }
      const name = requireUtf8DomString(toDOMString(localName));
      if (!isValidElementLocalName(name)) {
        throw namedError("InvalidCharacterError", "Invalid element local name");
      }
      return wrap(bridge.createElement(name));
    },
    createTextNode(data) {
      if (arguments.length === 0) throw new TypeErrorCtor("createTextNode requires data");
      return wrap(bridge.createTextNode(requireUtf8DomString(toDOMString(data))));
    }
  });
  Object.defineProperty(globalThis, "document", {
    value: document,
    writable: false
  });
  return freeze({ dispatchClick, dispatchDoubleClick, dispatchFixtureEvent, dispatchTextEdit, dispatchPointerEvent, dispatchOwnerFocusTransition, dispatchFormSubmitForActivation, clearDocument, beginFormReset, endFormReset });
})();
"#;

/// Identifies one document generation owned by one script runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentGeneration {
    runtime_id: u64,
    sequence: u64,
}

/// Opaque node identity scoped to one runtime and document generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeHandle {
    generation: DocumentGeneration,
    node_id: NodeId,
    _owner_thread_bound: PhantomData<Rc<()>>,
}

/// One trusted-fixture request to move the document's focused element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptFocusRequest {
    /// The runtime document generation that produced the request.
    pub generation: DocumentGeneration,
    /// Monotonic request sequence within the document generation.
    pub sequence: u64,
    /// The focus target requested by script, or `None` for blur.
    pub target: Option<NodeId>,
    /// The previous worker-local target observed before this request.
    pub previous_target: Option<NodeId>,
    /// Owner focus revision supplied when the current task began.
    pub owner_focus_revision: u64,
}

/// One trusted-fixture form submission queued for the page-task owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptFormSubmissionRequest {
    /// The form whose submit event was dispatched.
    pub form: NodeId,
    /// The enabled submitter associated with the event.
    pub submitter: NodeId,
}

/// A rejected document or node operation at the script boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentBindingError {
    NoDocument,
    StaleHandle,
    InvalidNode,
    WrongNodeKind,
    GenerationExhausted,
    ListenerRegistryResetFailed,
    Dom(DomError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppendChildResult {
    Appended,
    HierarchyRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InsertBeforeResult {
    Inserted,
    ReferenceNotFound,
    HierarchyRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplaceChildResult {
    Replaced,
    ChildNotFound,
    HierarchyRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplaceChildrenResult {
    Replaced,
    HierarchyRequest,
}

pub(crate) struct DomBindingControls {
    dispatch_click: Persistent<Function<'static>>,
    dispatch_double_click: Persistent<Function<'static>>,
    dispatch_event: Persistent<Function<'static>>,
    dispatch_text_edit: Persistent<Function<'static>>,
    dispatch_pointer_event: Persistent<Function<'static>>,
    dispatch_focus_transition: Persistent<Function<'static>>,
    dispatch_form_submit: Persistent<Function<'static>>,
    clear_document: Persistent<Function<'static>>,
    begin_form_reset: Persistent<Function<'static>>,
    end_form_reset: Persistent<Function<'static>>,
}

pub(crate) struct PointerEventDispatch {
    pub(crate) runtime_id: u64,
    pub(crate) generation_id: u64,
    pub(crate) node_id: usize,
    pub(crate) client_x: f32,
    pub(crate) client_y: f32,
    pub(crate) event_type: &'static str,
    pub(crate) buttons: u8,
}

impl DomBindingControls {
    pub(crate) fn install(context: &Context, binding: &DomBinding) -> JsResult<Self> {
        context.with(|ctx| {
            let bridge = Object::new(ctx.clone())?;
            bridge.set("maxEventListeners", MAX_EVENT_LISTENERS_PER_DOCUMENT)?;
            binding.install_functions(&ctx, &bridge)?;
            ctx.globals()
                .prop(BRIDGE_GLOBAL, Property::from(bridge).configurable())?;
            let controls: Object = ctx.eval(DOM_BOOTSTRAP)?;
            let dispatch_click: Function = controls.get("dispatchClick")?;
            let dispatch_double_click: Function = controls.get("dispatchDoubleClick")?;
            let dispatch_event: Function = controls.get("dispatchFixtureEvent")?;
            let dispatch_text_edit: Function = controls.get("dispatchTextEdit")?;
            let dispatch_pointer_event: Function = controls.get("dispatchPointerEvent")?;
            let dispatch_focus_transition: Function =
                controls.get("dispatchOwnerFocusTransition")?;
            let dispatch_form_submit: Function = controls.get("dispatchFormSubmitForActivation")?;
            let clear_document: Function = controls.get("clearDocument")?;
            let begin_form_reset: Function = controls.get("beginFormReset")?;
            let end_form_reset: Function = controls.get("endFormReset")?;
            Ok(Self {
                dispatch_click: Persistent::save(&ctx, dispatch_click),
                dispatch_double_click: Persistent::save(&ctx, dispatch_double_click),
                dispatch_event: Persistent::save(&ctx, dispatch_event),
                dispatch_text_edit: Persistent::save(&ctx, dispatch_text_edit),
                dispatch_pointer_event: Persistent::save(&ctx, dispatch_pointer_event),
                dispatch_focus_transition: Persistent::save(&ctx, dispatch_focus_transition),
                dispatch_form_submit: Persistent::save(&ctx, dispatch_form_submit),
                clear_document: Persistent::save(&ctx, clear_document),
                begin_form_reset: Persistent::save(&ctx, begin_form_reset),
                end_form_reset: Persistent::save(&ctx, end_form_reset),
            })
        })
    }

    pub(crate) fn begin_form_reset(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
    ) -> JsResult<bool> {
        context.with(|ctx| {
            self.begin_form_reset.clone().restore(&ctx)?.call((
                runtime_id.to_string(),
                generation_id.to_string(),
                node_id,
            ))
        })
    }

    pub(crate) fn end_form_reset(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
    ) -> JsResult<()> {
        context.with(|ctx| {
            self.end_form_reset.clone().restore(&ctx)?.call((
                runtime_id.to_string(),
                generation_id.to_string(),
                node_id,
            ))
        })
    }

    pub(crate) fn dispatch_click(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        detail: i32,
        client_position: (f32, f32),
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_click.clone().restore(&ctx)?.call((
                runtime_id,
                generation_id,
                node_id,
                detail,
                client_position.0,
                client_position.1,
            ))
        })
    }

    pub(crate) fn dispatch_simple_event(
        &self,
        context: &Context,
        event_type: &'static str,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        detail: i32,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_event.clone().restore(&ctx)?.call((
                event_type,
                runtime_id,
                generation_id,
                node_id,
                "",
                false,
                detail,
            ))
        })
    }

    pub(crate) fn dispatch_focus_transition(
        &self,
        context: &Context,
        generation_id: u64,
        previous_target: Option<NodeId>,
        next_target: Option<NodeId>,
        focus_visible: bool,
        owner_focus_revision: u64,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_focus_transition.clone().restore(&ctx)?.call((
                generation_id,
                previous_target.is_some(),
                previous_target.map_or(0, NodeId::index),
                next_target.is_some(),
                next_target.map_or(0, NodeId::index),
                focus_visible,
                owner_focus_revision,
            ))
        })
    }

    pub(crate) fn dispatch_double_click(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        client_x: f32,
        client_y: f32,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_double_click.clone().restore(&ctx)?.call((
                runtime_id,
                generation_id,
                node_id,
                client_x,
                client_y,
            ))
        })
    }

    pub(crate) fn dispatch_before_input(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        data: Option<&str>,
        input_type: &'static str,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_text_edit.clone().restore(&ctx)?.call((
                "beforeinput",
                runtime_id,
                generation_id,
                node_id,
                data.is_some(),
                data.unwrap_or(""),
                input_type,
            ))
        })
    }

    pub(crate) fn dispatch_text_input(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        data: Option<&str>,
        input_type: &'static str,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_text_edit.clone().restore(&ctx)?.call((
                "input",
                runtime_id,
                generation_id,
                node_id,
                data.is_some(),
                data.unwrap_or(""),
                input_type,
            ))
        })
    }

    pub(crate) fn dispatch_pointer_event(
        &self,
        context: &Context,
        event: PointerEventDispatch,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_pointer_event.clone().restore(&ctx)?.call((
                event.event_type,
                event.runtime_id,
                event.generation_id,
                event.node_id,
                event.client_x,
                event.client_y,
                u32::from(event.buttons),
            ))
        })
    }

    pub(crate) fn dispatch_key_down(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        key: &'static str,
        shift_key: bool,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_event.clone().restore(&ctx)?.call((
                "keydown",
                runtime_id,
                generation_id,
                node_id,
                key,
                shift_key,
            ))
        })
    }

    pub(crate) fn dispatch_key_up(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        node_id: usize,
        key: &'static str,
        shift_key: bool,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_event.clone().restore(&ctx)?.call((
                "keyup",
                runtime_id,
                generation_id,
                node_id,
                key,
                shift_key,
            ))
        })
    }

    pub(crate) fn dispatch_form_submit(
        &self,
        context: &Context,
        runtime_id: u64,
        generation_id: u64,
        submitter_node_id: usize,
    ) -> JsResult<u32> {
        context.with(|ctx| {
            self.dispatch_form_submit.clone().restore(&ctx)?.call((
                runtime_id,
                generation_id,
                submitter_node_id,
            ))
        })
    }

    pub(crate) fn abort_dispatch(&self, context: &Context) -> JsResult<()> {
        context.with(|ctx| self.clear_document.clone().restore(&ctx)?.call((false,)))
    }

    pub(crate) fn clear_document(&self, context: &Context) -> JsResult<()> {
        context.with(|ctx| self.clear_document.clone().restore(&ctx)?.call(()))
    }
}

struct BindingState {
    runtime_id: u64,
    next_generation: u64,
    generation: Option<DocumentGeneration>,
    document: Option<Document>,
    target_target: Option<NodeId>,
    focus_target: Option<NodeId>,
    focus_request_sequence: u64,
    owner_focus_revision: u64,
    pending_focus_request: Option<ScriptFocusRequest>,
    outstanding_focus_request_sequence: Option<u64>,
    focus_visible_target: Option<NodeId>,
    hover_target: Option<NodeId>,
    active_target: Option<NodeId>,
    pending_select_events: PendingSelectEvents,
    pending_form_submissions: PendingFormSubmissions,
    /// The clicks on checkboxes and radio buttons whose events run, from the outermost on.
    checkable_clicks: Vec<(NodeHandle, CheckableInputActivation)>,
}

struct PendingSelectEvents {
    entries: [Option<NodeId>; MAX_PENDING_SELECT_EVENTS],
    head: usize,
    len: usize,
    overflow_count: u64,
}

impl PendingSelectEvents {
    const fn new() -> Self {
        Self {
            entries: [None; MAX_PENDING_SELECT_EVENTS],
            head: 0,
            len: 0,
            overflow_count: 0,
        }
    }

    fn push(&mut self, target: NodeId) {
        if self.len == MAX_PENDING_SELECT_EVENTS {
            self.overflow_count = self.overflow_count.saturating_add(1);
            return;
        }
        let tail = (self.head + self.len) % MAX_PENDING_SELECT_EVENTS;
        self.entries[tail] = Some(target);
        self.len += 1;
    }

    fn drain(&mut self, mut enqueue: impl FnMut(NodeId) -> bool) -> u64 {
        let mut overflow_count = std::mem::replace(&mut self.overflow_count, 0);
        while self.len > 0 {
            let target = self.entries[self.head]
                .take()
                .expect("every pending selection slot contains a target");
            self.head = (self.head + 1) % MAX_PENDING_SELECT_EVENTS;
            self.len -= 1;
            if !enqueue(target) {
                overflow_count = overflow_count.saturating_add(1);
            }
        }
        self.head = 0;
        overflow_count
    }

    fn clear(&mut self) {
        self.entries.fill(None);
        self.head = 0;
        self.len = 0;
        self.overflow_count = 0;
    }
}

struct PendingFormSubmissions {
    entries: [Option<(NodeId, NodeId)>; MAX_PENDING_FORM_SUBMISSIONS],
    head: usize,
    len: usize,
    overflow_count: u64,
}

impl PendingFormSubmissions {
    const fn new() -> Self {
        Self {
            entries: [None; MAX_PENDING_FORM_SUBMISSIONS],
            head: 0,
            len: 0,
            overflow_count: 0,
        }
    }

    fn push(&mut self, form: NodeId, submitter: NodeId) {
        if self.len == MAX_PENDING_FORM_SUBMISSIONS {
            self.overflow_count = self.overflow_count.saturating_add(1);
            return;
        }
        let tail = (self.head + self.len) % MAX_PENDING_FORM_SUBMISSIONS;
        self.entries[tail] = Some((form, submitter));
        self.len += 1;
    }

    fn drain(&mut self, mut enqueue: impl FnMut(NodeId, NodeId) -> bool) -> u64 {
        let mut overflow_count = std::mem::replace(&mut self.overflow_count, 0);
        while self.len > 0 {
            let (form, submitter) = self.entries[self.head]
                .take()
                .expect("every pending form-submission slot contains a request");
            self.head = (self.head + 1) % MAX_PENDING_FORM_SUBMISSIONS;
            self.len -= 1;
            if !enqueue(form, submitter) {
                overflow_count = overflow_count.saturating_add(1);
            }
        }
        self.head = 0;
        overflow_count
    }

    fn clear(&mut self) {
        self.entries.fill(None);
        self.head = 0;
        self.len = 0;
        self.overflow_count = 0;
    }
}

pub(crate) struct DomBinding {
    state: Rc<RefCell<BindingState>>,
}

impl DomBinding {
    pub(crate) fn new() -> Option<Self> {
        let runtime_id = NEXT_RUNTIME_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .ok()?;
        Some(Self {
            state: Rc::new(RefCell::new(BindingState {
                runtime_id,
                next_generation: 0,
                generation: None,
                document: None,
                target_target: None,
                focus_target: None,
                focus_request_sequence: 0,
                owner_focus_revision: 0,
                pending_focus_request: None,
                outstanding_focus_request_sequence: None,
                focus_visible_target: None,
                hover_target: None,
                active_target: None,
                pending_select_events: PendingSelectEvents::new(),
                pending_form_submissions: PendingFormSubmissions::new(),
                checkable_clicks: Vec::new(),
            })),
        })
    }

    pub(crate) fn bind_document(
        &mut self,
        document: Document,
    ) -> Result<DocumentGeneration, DocumentBindingError> {
        let generation = self.next_generation()?;
        let mut state = self.state.borrow_mut();
        state.next_generation = generation.sequence;
        state.generation = Some(generation);
        state.document = Some(document);
        state.target_target = None;
        state.focus_target = None;
        state.focus_request_sequence = 0;
        state.owner_focus_revision = 0;
        state.pending_focus_request = None;
        state.outstanding_focus_request_sequence = None;
        state.focus_visible_target = None;
        state.hover_target = None;
        state.active_target = None;
        state.pending_select_events.clear();
        state.pending_form_submissions.clear();
        Ok(generation)
    }

    pub(crate) fn next_generation(&self) -> Result<DocumentGeneration, DocumentBindingError> {
        let state = self.state.borrow();
        let sequence = state
            .next_generation
            .checked_add(1)
            .ok_or(DocumentBindingError::GenerationExhausted)?;
        Ok(DocumentGeneration {
            runtime_id: state.runtime_id,
            sequence,
        })
    }

    pub(crate) fn generation(&self) -> Option<DocumentGeneration> {
        self.state.borrow().generation
    }

    pub(crate) fn focus_transition_generation(&self) -> Option<u64> {
        self.state
            .borrow()
            .generation
            .map(|generation| generation.sequence)
    }

    pub(crate) fn is_focus_owner_revision_current(&self, owner_focus_revision: u64) -> bool {
        let state = self.state.borrow();
        state.generation.is_some() && state.owner_focus_revision == owner_focus_revision
    }

    pub(crate) fn set_document_target(
        &mut self,
        target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        let document = bound_document(&state)?;
        if let Some(target) = target {
            let node = document
                .node(target)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if !matches!(node.kind(), NodeKind::Element(_)) {
                return Err(DocumentBindingError::WrongNodeKind);
            }
            let mut ancestor = target;
            while ancestor != document.root() {
                ancestor = document
                    .node(ancestor)
                    .and_then(Node::parent)
                    .ok_or(DocumentBindingError::InvalidNode)?;
            }
        }
        state.target_target = target;
        Ok(())
    }

    pub(crate) fn set_document_focus_target(
        &mut self,
        focus_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        state.owner_focus_revision = state.owner_focus_revision.saturating_add(1);
        state.pending_focus_request = None;
        state.outstanding_focus_request_sequence = None;
        state.focus_target = None;
        state.focus_visible_target = None;
        let document = bound_document(&state)?;
        if let Some(focus_target) = focus_target {
            let node = document
                .node(focus_target)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if !matches!(node.kind(), NodeKind::Element(_)) {
                return Err(DocumentBindingError::WrongNodeKind);
            }
            if !query_selector_node_is_connected(document, focus_target) {
                return Err(DocumentBindingError::InvalidNode);
            }
        }
        state.focus_target = focus_target;
        Ok(())
    }

    pub(crate) fn set_document_focus_owner_state(
        &mut self,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        let owner_changed = state.owner_focus_revision != owner_focus_revision;
        if state.outstanding_focus_request_sequence.is_some() && !owner_changed {
            return Ok(());
        }
        state.pending_focus_request = None;
        state.outstanding_focus_request_sequence = None;
        state.focus_target = None;
        state.focus_visible_target = None;
        let document = bound_document(&state)?;
        let (focus_target, focus_visible_target) =
            resolved_focus_targets(document, focus_target, focus_visible_target);
        state.owner_focus_revision = owner_focus_revision;
        state.focus_target = focus_target;
        state.focus_visible_target = focus_visible_target;
        Ok(())
    }

    pub(crate) fn take_focus_request(&mut self) -> Option<ScriptFocusRequest> {
        self.state.borrow_mut().pending_focus_request.take()
    }

    pub(crate) fn acknowledge_focus_request(
        &mut self,
        generation: DocumentGeneration,
        sequence: u64,
        focus_target: Option<NodeId>,
        focus_visible_target: Option<NodeId>,
        owner_focus_revision: u64,
    ) -> Result<bool, DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        if state.generation != Some(generation)
            || state.outstanding_focus_request_sequence != Some(sequence)
        {
            return Ok(false);
        }
        let document = bound_document(&state)?;
        let (focus_target, focus_visible_target) =
            resolved_focus_targets(document, focus_target, focus_visible_target);
        state.focus_target = focus_target;
        state.focus_visible_target = focus_visible_target;
        state.owner_focus_revision = owner_focus_revision;
        state.outstanding_focus_request_sequence = None;
        state.pending_focus_request = None;
        Ok(true)
    }

    pub(crate) fn set_document_focus_visible_target(
        &mut self,
        focus_visible_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        state.focus_visible_target = None;
        let document = bound_document(&state)?;
        if let Some(focus_visible_target) = focus_visible_target {
            if state.focus_target != Some(focus_visible_target) {
                return Err(DocumentBindingError::InvalidNode);
            }
            let node = document
                .node(focus_visible_target)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if !matches!(node.kind(), NodeKind::Element(_)) {
                return Err(DocumentBindingError::WrongNodeKind);
            }
            if !query_selector_node_is_connected(document, focus_visible_target) {
                return Err(DocumentBindingError::InvalidNode);
            }
        }
        state.focus_visible_target = focus_visible_target;
        Ok(())
    }

    pub(crate) fn set_document_hover_target(
        &mut self,
        hover_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        state.hover_target = None;
        let document = bound_document(&state)?;
        if let Some(hover_target) = hover_target {
            let node = document
                .node(hover_target)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if !matches!(node.kind(), NodeKind::Element(_)) {
                return Err(DocumentBindingError::WrongNodeKind);
            }
            if !query_selector_node_is_connected(document, hover_target) {
                return Err(DocumentBindingError::InvalidNode);
            }
        }
        state.hover_target = hover_target;
        Ok(())
    }

    pub(crate) fn set_document_active_target(
        &mut self,
        active_target: Option<NodeId>,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        state.active_target = None;
        let document = bound_document(&state)?;
        if let Some(active_target) = active_target {
            let node = document
                .node(active_target)
                .ok_or(DocumentBindingError::InvalidNode)?;
            if !matches!(node.kind(), NodeKind::Element(_)) {
                return Err(DocumentBindingError::WrongNodeKind);
            }
            if !query_selector_node_is_connected(document, active_target) {
                return Err(DocumentBindingError::InvalidNode);
            }
        }
        state.active_target = active_target;
        Ok(())
    }

    pub(crate) fn event_dispatch_target(&self, node_id: NodeId) -> Option<(u64, u64, usize)> {
        let state = self.state.borrow();
        let generation = state.generation?;
        let document = state.document.as_ref()?;
        if !matches!(
            document.node(node_id).map(Node::kind),
            Some(NodeKind::Element(_))
        ) {
            return None;
        }
        Some((generation.runtime_id, generation.sequence, node_id.index()))
    }

    pub(crate) fn take_document(&mut self) -> Result<Document, DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        state.generation = None;
        state.target_target = None;
        state.focus_target = None;
        state.pending_focus_request = None;
        state.outstanding_focus_request_sequence = None;
        state.focus_visible_target = None;
        state.hover_target = None;
        state.active_target = None;
        state.pending_select_events.clear();
        state.pending_form_submissions.clear();
        state
            .document
            .take()
            .ok_or(DocumentBindingError::NoDocument)
    }

    pub(crate) fn queue_select_event(&self, target: NodeId) {
        self.state.borrow_mut().pending_select_events.push(target);
    }

    pub(crate) fn drain_pending_select_events(&self, enqueue: impl FnMut(NodeId) -> bool) -> u64 {
        self.state.borrow_mut().pending_select_events.drain(enqueue)
    }

    pub(crate) fn drain_pending_form_submissions(
        &self,
        enqueue: impl FnMut(NodeId, NodeId) -> bool,
    ) -> u64 {
        self.state
            .borrow_mut()
            .pending_form_submissions
            .drain(enqueue)
    }

    /// Undoes the changes of clicks that script was stopped in. To call after each task.
    pub(crate) fn cancel_unfinished_clicks(&self) {
        cancel_checkable_input_clicks(&self.state, 0);
    }

    pub(crate) fn lookup_element_by_id(
        &self,
        id: &str,
    ) -> Result<Option<NodeHandle>, DocumentBindingError> {
        lookup_element_by_id(&self.state, id)
    }

    pub(crate) fn first_child(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<NodeHandle>, DocumentBindingError> {
        first_child(&self.state, handle)
    }

    pub(crate) fn next_sibling(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<NodeHandle>, DocumentBindingError> {
        next_sibling(&self.state, handle)
    }

    pub(crate) fn read_text_content(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<String>, DocumentBindingError> {
        read_text_content(&self.state, handle)
    }

    pub(crate) fn set_text_content(
        &mut self,
        handle: NodeHandle,
        text: &str,
    ) -> Result<(), DocumentBindingError> {
        set_text_content(&self.state, handle, text)
    }

    pub(crate) fn set_text_node_data(
        &mut self,
        handle: NodeHandle,
        text: &str,
    ) -> Result<(), DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        let document = checked_document_mut(&mut state, handle)?;
        document
            .set_text_node_data(handle.node_id, text)
            .map_err(|error| match error {
                DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
                other => DocumentBindingError::Dom(other),
            })
    }

    pub(crate) fn with_document<R>(
        &self,
        operation: impl FnOnce(&Document) -> R,
    ) -> Result<R, DocumentBindingError> {
        let state = self.state.borrow();
        Ok(operation(bound_document(&state)?))
    }

    pub(crate) fn with_document_mut<R>(
        &mut self,
        operation: impl FnOnce(&mut Document) -> R,
    ) -> Result<R, DocumentBindingError> {
        let mut state = self.state.borrow_mut();
        Ok(operation(bound_document_mut(&mut state)?))
    }

    fn install_functions<'js>(&self, ctx: &Ctx<'js>, bridge: &Object<'js>) -> JsResult<()> {
        let state = Rc::clone(&self.state);
        bridge.set(
            "getElementById",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id: JsString<'js>| {
                let id = id.to_string()?;
                if id.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                    return Ok(None::<Object<'js>>);
                }
                let result = lookup_element_by_id(&state, &id)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                result
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "getActiveElement",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
                lookup_active_element(&state)
                    .map_err(|error| throw_binding_error(&ctx, error))?
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "focusTransitionTarget",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, generation_id: u64, node_index: usize| {
                    match focus_transition_target(&state, generation_id, node_index)
                        .map_err(|error| throw_binding_error(&ctx, error))?
                    {
                        Some(handle) => make_token(ctx, handle).map(Value::from),
                        None => Ok(Value::new_null(ctx)),
                    }
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "querySelector",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, selectors: JsString<'js>| -> JsResult<Value<'js>> {
                    let selectors = selectors.to_cstring()?;
                    if selectors.len() > MAX_QUERY_SELECTOR_BYTES {
                        return Ok(Value::new_bool(ctx, true));
                    }
                    match lookup_element_by_selector(&state, selectors.as_str())
                        .map_err(|error| throw_binding_error(&ctx, error))?
                    {
                        QuerySelectorLookup::Invalid => Ok(Value::new_bool(ctx, false)),
                        QuerySelectorLookup::TooLong => Ok(Value::new_bool(ctx, true)),
                        QuerySelectorLookup::Match(None) => Ok(Value::new_null(ctx)),
                        QuerySelectorLookup::Match(Some(handle)) => {
                            Ok(make_token(ctx, handle)?.into_value())
                        }
                    }
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "querySelectorFrom",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      selectors: JsString<'js>|
                      -> JsResult<Value<'js>> {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let selectors = selectors.to_cstring()?;
                    if selectors.len() > MAX_QUERY_SELECTOR_BYTES {
                        return Ok(Value::new_bool(ctx, true));
                    }
                    match lookup_element_by_selector_from(&state, handle, selectors.as_str())
                        .map_err(|error| throw_binding_error(&ctx, error))?
                    {
                        QuerySelectorLookup::Invalid => Ok(Value::new_bool(ctx, false)),
                        QuerySelectorLookup::TooLong => Ok(Value::new_bool(ctx, true)),
                        QuerySelectorLookup::Match(None) => Ok(Value::new_null(ctx)),
                        QuerySelectorLookup::Match(Some(handle)) => {
                            Ok(make_token(ctx, handle)?.into_value())
                        }
                    }
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "querySelectorAll",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, selectors: JsString<'js>| -> JsResult<Value<'js>> {
                    let selectors = selectors.to_cstring()?;
                    let result = if selectors.len() > MAX_QUERY_SELECTOR_BYTES {
                        QuerySelectorAllLookup::TooLong
                    } else {
                        query_elements_by_selector(&state, selectors.as_str())
                            .map_err(|error| throw_binding_error(&ctx, error))?
                    };
                    make_query_selector_all_result(ctx, result)
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "querySelectorAllFrom",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      selectors: JsString<'js>|
                      -> JsResult<Value<'js>> {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let selectors = selectors.to_cstring()?;
                    let result = if selectors.len() > MAX_QUERY_SELECTOR_BYTES {
                        QuerySelectorAllLookup::TooLong
                    } else {
                        query_elements_by_selector_from(&state, handle, selectors.as_str())
                            .map_err(|error| throw_binding_error(&ctx, error))?
                    };
                    make_query_selector_all_result(ctx, result)
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "matches",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      selectors: JsString<'js>|
                      -> JsResult<u32> {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let selectors = selectors.to_cstring()?;
                    if selectors.len() > MAX_QUERY_SELECTOR_BYTES {
                        return Ok(3_u32);
                    }
                    match matches_element_by_selector(&state, handle, selectors.as_str())
                        .map_err(|error| throw_binding_error(&ctx, error))?
                    {
                        QuerySelectorTest::Invalid => Ok(2_u32),
                        QuerySelectorTest::TooLong => Ok(3_u32),
                        QuerySelectorTest::Match(matches) => Ok(u32::from(matches)),
                    }
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "closest",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      selectors: JsString<'js>|
                      -> JsResult<Value<'js>> {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let selectors = selectors.to_cstring()?;
                    if selectors.len() > MAX_QUERY_SELECTOR_BYTES {
                        return Ok(Value::new_bool(ctx, true));
                    }
                    match lookup_closest_element_by_selector(&state, handle, selectors.as_str())
                        .map_err(|error| throw_binding_error(&ctx, error))?
                    {
                        QuerySelectorLookup::Invalid => Ok(Value::new_bool(ctx, false)),
                        QuerySelectorLookup::TooLong => Ok(Value::new_bool(ctx, true)),
                        QuerySelectorLookup::Match(None) => Ok(Value::new_null(ctx)),
                        QuerySelectorLookup::Match(Some(handle)) => {
                            Ok(make_token(ctx, handle)?.into_value())
                        }
                    }
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "createElement",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, name: JsString<'js>| {
                let name = name.to_string()?;
                let handle = create_element(&state, &name)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                make_token(ctx, handle)
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "createTextNode",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, text: JsString<'js>| {
                let text = text.to_string()?;
                let handle = create_text_node(&state, &text)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                make_token(ctx, handle)
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "appendChild",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, parent: Object<'js>, child: Object<'js>| -> JsResult<i32> {
                    let parent =
                        parse_token(&parent).map_err(|error| throw_binding_error(&ctx, error))?;
                    let child =
                        parse_token(&child).map_err(|error| throw_binding_error(&ctx, error))?;
                    let result = append_child(&state, parent, child)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    Ok(match result {
                        AppendChildResult::Appended => 0,
                        AppendChildResult::HierarchyRequest => 1,
                    })
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "insertBefore",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      parent: Object<'js>,
                      reference: Option<Object<'js>>,
                      child: Object<'js>|
                      -> JsResult<i32> {
                    let parent =
                        parse_token(&parent).map_err(|error| throw_binding_error(&ctx, error))?;
                    let reference = reference
                        .as_ref()
                        .map(parse_token)
                        .transpose()
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    let child =
                        parse_token(&child).map_err(|error| throw_binding_error(&ctx, error))?;
                    let result = insert_before(&state, parent, reference, child)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    Ok(match result {
                        InsertBeforeResult::Inserted => 0,
                        InsertBeforeResult::ReferenceNotFound => 1,
                        InsertBeforeResult::HierarchyRequest => 2,
                    })
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "replaceChild",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      parent: Object<'js>,
                      old_child: Object<'js>,
                      new_child: Object<'js>|
                      -> JsResult<i32> {
                    let parent =
                        parse_token(&parent).map_err(|error| throw_binding_error(&ctx, error))?;
                    let old_child = parse_token(&old_child)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    let new_child = parse_token(&new_child)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    let result = replace_child(&state, parent, old_child, new_child)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    Ok(match result {
                        ReplaceChildResult::Replaced => 0,
                        ReplaceChildResult::ChildNotFound => 1,
                        ReplaceChildResult::HierarchyRequest => 2,
                    })
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "replaceChildrenWithNode",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, parent: Object<'js>, child: Object<'js>| -> JsResult<i32> {
                    let parent =
                        parse_token(&parent).map_err(|error| throw_binding_error(&ctx, error))?;
                    let child =
                        parse_token(&child).map_err(|error| throw_binding_error(&ctx, error))?;
                    let result = replace_children_with_node(&state, parent, child)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    Ok(match result {
                        ReplaceChildrenResult::Replaced => 0,
                        ReplaceChildrenResult::HierarchyRequest => 1,
                    })
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "removeChild",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, parent: Object<'js>, child: Object<'js>| {
                    let parent =
                        parse_token(&parent).map_err(|error| throw_binding_error(&ctx, error))?;
                    let child =
                        parse_token(&child).map_err(|error| throw_binding_error(&ctx, error))?;
                    remove_child(&state, parent, child)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "removeNode",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, node: Object<'js>| {
                let node = parse_token(&node).map_err(|error| throw_binding_error(&ctx, error))?;
                remove_node(&state, node).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "eventTarget",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, runtime: u64, generation: u64, node: usize| {
                    let handle = dispatch_event_target(&state, runtime, generation, node)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    make_token(ctx, handle)
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "parentNodeId",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, runtime: u64, generation: u64, node: usize| {
                    parent_node_index(&state, runtime, generation, node)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "eventTargetFor",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, node: usize| {
                    let base =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let handle = dispatch_event_target_for(&state, base, node)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    make_token(ctx, handle)
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "parentNodeIdFor",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, node: usize| {
                    let base =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    parent_node_index_for(&state, base, node)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "parentNode",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let parent = parent_node(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                parent
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "ownerDocument",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                owner_document(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "parentElement",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let parent = parent_element(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                parent
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "hasChildNodes",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                node_has_child_nodes(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "firstChild",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let child = first_child(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                child
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "nextSibling",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let sibling = next_sibling(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                sibling
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "lastChild",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let child =
                    last_child(&state, handle).map_err(|error| throw_binding_error(&ctx, error))?;
                child
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "previousSibling",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let sibling = previous_sibling(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                sibling
                    .map(|handle| make_token(ctx.clone(), handle))
                    .transpose()
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "contains",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, container: Object<'js>, other: Option<Object<'js>>| {
                    let container = parse_token(&container)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    let other = other
                        .as_ref()
                        .map(parse_token)
                        .transpose()
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    node_contains(&state, container, other)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "isConnected",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                node_is_connected(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "nodeType",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                node_type(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "isForm",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                is_form_element(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "resetForm",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                reset_form_controls(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "nodeName",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                node_name(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "nodeValue",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_node_value(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setNodeValue",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, text: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    if !node_value_is_text(&state, handle)
                        .map_err(|error| throw_binding_error(&ctx, error))?
                    {
                        return Ok(());
                    }
                    let text = text.to_string()?;
                    if text.len() > MAX_TEXT_NODE_DATA_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "text node data exceeds the per-call byte limit",
                        ));
                    }
                    set_text_node_data(&state, handle, &text)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "className",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_class_name(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "getAttribute",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, name: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let name = name.to_string()?;
                    if name.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "attribute name exceeds the document string-payload limit",
                        ));
                    }
                    get_attribute(&state, handle, &name)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "hasAttribute",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, name: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let name = name.to_string()?;
                    if name.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "attribute name exceeds the document string-payload limit",
                        ));
                    }
                    has_attribute(&state, handle, &name)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setAttribute",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      name: JsString<'js>,
                      value: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let name = name.to_string()?;
                    let value = value.to_string()?;
                    if name.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES
                        || value.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES
                    {
                        return Err(Exception::throw_message(
                            &ctx,
                            "attribute name or value exceeds the document string-payload limit",
                        ));
                    }
                    set_attribute(&state, handle, &name, &value)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "removeAttribute",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, name: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let name = name.to_string()?;
                    if name.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "attribute name exceeds the document string-payload limit",
                        ));
                    }
                    remove_attribute(&state, handle, &name)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "toggleAttribute",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      name: JsString<'js>,
                      has_force: bool,
                      force: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let name = name.to_string()?;
                    if name.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "attribute name exceeds the document string-payload limit",
                        ));
                    }
                    toggle_attribute(&state, handle, &name, has_force.then_some(force))
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "checked",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_checkable_checkedness(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setChecked",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, checked: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_checkable_checkedness(&state, handle, checked)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "indeterminate",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_input_indeterminate(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setIndeterminate",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, indeterminate: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_input_indeterminate(&state, handle, indeterminate)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "beginCheckableInputClick",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                begin_checkable_input_click(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "finishCheckableInputClick",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, click: usize, cancel: bool| {
                    finish_checkable_input_click(&state, click, cancel)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "supportsElementName",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                element_supports_name_reflection(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "supportsSelect",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                element_supports_select_reflection(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "supportsOptionSelection",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                element_supports_option_selection(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "optionSelected",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_option_selected(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setOptionSelected",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, selected: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_option_selected(&state, handle, selected)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "elementName",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_element_name(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setElementName",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, name: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let name = name.to_string()?;
                    if name.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "element name exceeds the document string-payload limit",
                        ));
                    }
                    set_element_name(&state, handle, &name)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "elementType",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_element_type(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setElementType",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, element_type: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let element_type = element_type.to_string()?;
                    if element_type.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "element type exceeds the document string-payload limit",
                        ));
                    }
                    set_element_type(&state, handle, &element_type)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "inputValue",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_input_value(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setInputValue",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, value: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let value = value.to_string()?;
                    if value.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "input value exceeds the document string-payload limit",
                        ));
                    }
                    set_input_value(&state, handle, &value)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "selectValue",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_select_value(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setSelectValue",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, value: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let value = value.to_string()?;
                    set_select_value(&state, handle, &value)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "selectSelectedIndex",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_select_selected_index(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setSelectSelectedIndex",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, selected_index: i32| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_select_selected_index(&state, handle, selected_index)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "selectTextInput",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                select_text_input_value(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "inputSelectionOffset",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, is_end: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    read_text_input_selection_offset(&state, handle, is_end)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setInputSelectionOffset",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, is_end: bool, offset: u32| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_text_input_selection_offset(&state, handle, is_end, offset as usize)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setTextInputSelectionRange",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      token: Object<'js>,
                      start: u32,
                      end: u32,
                      direction: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let direction = direction.to_string()?;
                    set_text_input_selection_range(
                        &state,
                        handle,
                        start as usize,
                        end as usize,
                        &direction,
                    )
                    .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "disabled",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_disabled_attribute(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "isDisabledFormControl",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                supported_form_control_is_disabled(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "supportsBoundedClickActivation",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                element_supports_bounded_click_activation(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "resetControlForActivation",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let control = reset_control_activation_target(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                match control {
                    Some(control) => make_token(ctx, control).map(Value::from),
                    None => Ok(Value::new_null(ctx)),
                }
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "resetFormOwnerForActivation",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let form = reset_form_owner_for_activation(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                match form {
                    Some(form) => make_token(ctx, form).map(Value::from),
                    None => Ok(Value::new_null(ctx)),
                }
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "canRequestFocus",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                can_request_document_focus(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "requestFocus",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                request_document_focus(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "requestBlur",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                request_document_blur(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "beginOwnerFocusTransition",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      generation_id: u64,
                      has_previous_target: bool,
                      previous_node_index: usize,
                      has_next_target: bool,
                      next_node_index: usize,
                      owner_focus_revision: u64| {
                    let previous_target = if has_previous_target {
                        let Some(node_id) = NodeId::from_index(previous_node_index) else {
                            return Ok(false);
                        };
                        Some(node_id)
                    } else {
                        None
                    };
                    let next_target = if has_next_target {
                        let Some(node_id) = NodeId::from_index(next_node_index) else {
                            return Ok(false);
                        };
                        Some(node_id)
                    } else {
                        None
                    };
                    begin_owner_focus_transition(
                        &state,
                        generation_id,
                        previous_target,
                        next_target,
                        owner_focus_revision,
                    )
                    .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "finishOwnerFocusTransition",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      generation_id: u64,
                      has_next_target: bool,
                      next_node_index: usize,
                      focus_visible: bool,
                      owner_focus_revision: u64| {
                    let next_target = if has_next_target {
                        let Some(node_id) = NodeId::from_index(next_node_index) else {
                            return Ok(false);
                        };
                        Some(node_id)
                    } else {
                        None
                    };
                    finish_owner_focus_transition(
                        &state,
                        generation_id,
                        next_target,
                        focus_visible,
                        owner_focus_revision,
                    )
                    .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "tabIndex",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_tab_index(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setTabIndex",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, tab_index: i32| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_tab_index(&state, handle, tab_index)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "formOwnerForSubmitActivation",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                let form = form_owner_for_submit_activation(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))?;
                match form {
                    Some(form) => make_token(ctx, form).map(Value::from),
                    None => Ok(Value::new_null(ctx)),
                }
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "queueFormSubmission",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, form: Object<'js>, submitter: Object<'js>| {
                    let form =
                        parse_token(&form).map_err(|error| throw_binding_error(&ctx, error))?;
                    let submitter = parse_token(&submitter)
                        .map_err(|error| throw_binding_error(&ctx, error))?;
                    queue_form_submission(&state, form, submitter)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "inputSelectionDirection",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_text_input_selection_direction(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setInputSelectionDirection",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, direction: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let direction = direction.to_string()?;
                    set_text_input_selection_direction(&state, handle, &direction)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setDisabled",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, disabled: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_disabled_attribute(&state, handle, disabled)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "readOnly",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_readonly_attribute(&state, handle)
                    .map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setReadOnly",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, read_only: bool| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    set_readonly_attribute(&state, handle, read_only)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setClassName",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, value: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let value = value.to_string()?;
                    if value.len() > DEFAULT_MAX_DOCUMENT_STRING_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "className exceeds the document string-payload limit",
                        ));
                    }
                    set_class_name(&state, handle, &value)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "textContent",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_text_content(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setTextContent",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, text: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let text = text.to_string()?;
                    set_text_content(&state, handle, &text)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "data",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, token: Object<'js>| {
                let handle =
                    parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                read_text_data(&state, handle).map_err(|error| throw_binding_error(&ctx, error))
            })?,
        )?;

        let state = Rc::clone(&self.state);
        bridge.set(
            "setData",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, token: Object<'js>, text: JsString<'js>| {
                    let handle =
                        parse_token(&token).map_err(|error| throw_binding_error(&ctx, error))?;
                    let text = text.to_string()?;
                    if text.len() > MAX_TEXT_NODE_DATA_BYTES {
                        return Err(Exception::throw_message(
                            &ctx,
                            "text node data exceeds the per-call byte limit",
                        ));
                    }
                    set_text_node_data(&state, handle, &text)
                        .map_err(|error| throw_binding_error(&ctx, error))
                },
            )?,
        )?;

        Ok(())
    }
}

fn lookup_element_by_id(
    state: &Rc<RefCell<BindingState>>,
    id: &str,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = bound_document(&state)?;
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let mut cursor = Some(document.root());
    while let Some(node_id) = cursor {
        if let Some(NodeKind::Element(element)) = document.node(node_id).map(Node::kind) {
            if element
                .attributes
                .iter()
                .any(|attribute| &*attribute.name == "id" && &*attribute.value == id)
            {
                return Ok(Some(NodeHandle {
                    generation,
                    node_id,
                    _owner_thread_bound: PhantomData,
                }));
            }
        }
        cursor = preorder_next(document, node_id, document.root());
    }
    Ok(None)
}

fn lookup_active_element(
    state: &Rc<RefCell<BindingState>>,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let mut state = state.borrow_mut();
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let (node_id, focus_was_disconnected) = {
        let document = bound_document(&state)?;
        let focus_target = state.focus_target.filter(|target| {
            matches!(
                document.node(*target).map(Node::kind),
                Some(NodeKind::Element(_))
            ) && query_selector_node_is_connected(document, *target)
        });
        let node_id = if let Some(focus_target) = focus_target {
            Some(focus_target)
        } else {
            let document_element = document.children(document.root()).find(|node_id| {
                matches!(
                    document.node(*node_id).map(Node::kind),
                    Some(NodeKind::Element(_))
                )
            });
            document_element.and_then(|document_element| {
                let body = document.children(document_element).find(|node_id| {
                    matches!(
                        document.node(*node_id).map(Node::kind),
                        Some(NodeKind::Element(element))
                            if element.tag_name.eq_ignore_ascii_case("body")
                                || element.tag_name.eq_ignore_ascii_case("frameset")
                    )
                });
                body.or(Some(document_element))
            })
        };
        (node_id, state.focus_target != focus_target)
    };
    if focus_was_disconnected {
        state.focus_target = None;
        state.focus_visible_target = None;
    }

    Ok(node_id.map(|node_id| NodeHandle {
        generation,
        node_id,
        _owner_thread_bound: PhantomData,
    }))
}

fn lookup_element_by_selector(
    state: &Rc<RefCell<BindingState>>,
    source: &str,
) -> Result<QuerySelectorLookup, DocumentBindingError> {
    lookup_element_by_selector_within(state, None, source)
}

fn lookup_element_by_selector_from(
    state: &Rc<RefCell<BindingState>>,
    boundary: NodeHandle,
    source: &str,
) -> Result<QuerySelectorLookup, DocumentBindingError> {
    lookup_element_by_selector_within(state, Some(boundary), source)
}

fn query_elements_by_selector(
    state: &Rc<RefCell<BindingState>>,
    source: &str,
) -> Result<QuerySelectorAllLookup, DocumentBindingError> {
    query_elements_by_selector_within(state, None, source)
}

fn query_elements_by_selector_from(
    state: &Rc<RefCell<BindingState>>,
    boundary: NodeHandle,
    source: &str,
) -> Result<QuerySelectorAllLookup, DocumentBindingError> {
    query_elements_by_selector_within(state, Some(boundary), source)
}

fn seed_query_selector_match_frames(
    document: &Document,
    selector: &QuerySelectorList<'_>,
    node_id: NodeId,
    frames: &mut Vec<QuerySelectorMatchFrame>,
    type_positions: Option<&QuerySelectorTypePositions>,
) -> Result<(), DocumentBindingError> {
    frames.clear();
    let mut current = Some(node_id);
    while let Some(current_id) = current {
        let node = document
            .node(current_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        frames.push(QuerySelectorMatchFrame {
            node_id: current_id,
            matching_prefixes: 0,
            ancestor_prefixes: 0,
            previous_element_prefixes: 0,
            preceding_element_prefixes: 0,
            element_children_seen: 0,
            element_children_remaining: 0,
        });
        current = node.parent();
    }
    frames.reverse();

    let Some(root) = frames.first_mut() else {
        return Err(DocumentBindingError::InvalidNode);
    };
    *root =
        QuerySelectorMatchFrame::for_node(document, selector, root.node_id, None, type_positions)?;

    for index in 1..frames.len() {
        let child_on_path = frames[index].node_id;
        let mut parent_frame = frames[index - 1];
        let mut child = document
            .node(parent_frame.node_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .first_child();
        let mut path_child_frame = None;
        while let Some(child_id) = child {
            let child_node = document
                .node(child_id)
                .ok_or(DocumentBindingError::InvalidNode)?;
            let child_frame = QuerySelectorMatchFrame::for_node(
                document,
                selector,
                child_id,
                Some(parent_frame),
                type_positions,
            )?;
            if matches!(child_node.kind(), NodeKind::Element(_)) {
                parent_frame.record_element_child(
                    child_frame.matching_prefixes,
                    selector.has_nth_child_pseudo_class,
                    selector.has_nth_last_child_pseudo_class,
                )?;
            }
            if child_id == child_on_path {
                path_child_frame = Some(child_frame);
                break;
            }
            child = child_node.next_sibling();
        }
        frames[index - 1] = parent_frame;
        frames[index] = path_child_frame.ok_or(DocumentBindingError::InvalidNode)?;
    }
    Ok(())
}

fn append_query_selector_match_frame(
    document: &Document,
    selector: &QuerySelectorList<'_>,
    node_id: NodeId,
    frames: &mut Vec<QuerySelectorMatchFrame>,
    type_positions: Option<&QuerySelectorTypePositions>,
) -> Result<QuerySelectorMatchFrame, DocumentBindingError> {
    let parent_id = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .parent();
    while frames
        .last()
        .is_some_and(|frame| Some(frame.node_id) != parent_id)
    {
        frames.pop();
    }
    let parent = frames.last().copied();
    let frame =
        QuerySelectorMatchFrame::for_node(document, selector, node_id, parent, type_positions)?;
    if matches!(
        document.node(node_id).map(Node::kind),
        Some(NodeKind::Element(_))
    ) {
        if let Some(parent_frame) = frames.last_mut() {
            parent_frame.record_element_child(
                frame.matching_prefixes,
                selector.has_nth_child_pseudo_class,
                selector.has_nth_last_child_pseudo_class,
            )?;
        }
    }
    frames.push(frame);
    Ok(frame)
}

fn matches_query_selector_candidate(
    selector: &QuerySelectorList<'_>,
    document: &Document,
    node_id: NodeId,
    frame: Option<QuerySelectorMatchFrame>,
) -> Result<bool, DocumentBindingError> {
    let node = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    let frame_match = match node.kind() {
        NodeKind::Element(_) => match frame {
            Some(frame) => selector.matches_frame(frame),
            None => selector.matches_single_compounds(document, node_id)?,
        },
        NodeKind::Document | NodeKind::Text(_) => false,
    };
    if frame_match || !selector.has_adjacent_sibling_branches {
        return Ok(frame_match);
    }
    selector.matches_adjacent_sibling_branches(document, node_id)
}

fn query_elements_by_selector_within(
    state: &Rc<RefCell<BindingState>>,
    boundary: Option<NodeHandle>,
    source: &str,
) -> Result<QuerySelectorAllLookup, DocumentBindingError> {
    if source.len() > MAX_QUERY_SELECTOR_BYTES {
        return Ok(QuerySelectorAllLookup::TooLong);
    }
    let Some(mut selector) = QuerySelectorList::parse(source) else {
        return Ok(QuerySelectorAllLookup::Invalid);
    };

    let state = state.borrow();
    let document = match boundary {
        Some(handle) => checked_document(&state, handle)?,
        None => bound_document(&state)?,
    };
    selector.bind_document(
        document,
        state.target_target,
        state.focus_target,
        state.focus_visible_target,
        state.hover_target,
        state.active_target,
    );
    let type_positions = QuerySelectorTypePositions::build(document, &selector)?;
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let root = boundary.map_or_else(|| document.root(), |handle| handle.node_id);
    if boundary.is_some()
        && !matches!(
            document.node(root).map(Node::kind),
            Some(NodeKind::Element(_))
        )
    {
        return Err(DocumentBindingError::WrongNodeKind);
    }

    let mut node_ids = Vec::new();
    let has_frame_matching_branches = selector.has_frame_matching_branches();
    let mut match_frames = Vec::new();
    if has_frame_matching_branches {
        seed_query_selector_match_frames(
            document,
            &selector,
            root,
            &mut match_frames,
            Some(&type_positions),
        )?;
    }
    let mut cursor = DescendantCursor::new(root);
    while let Some(node_id) = cursor.next(document) {
        let frame = if has_frame_matching_branches {
            Some(append_query_selector_match_frame(
                document,
                &selector,
                node_id,
                &mut match_frames,
                Some(&type_positions),
            )?)
        } else {
            None
        };
        let matches = matches_query_selector_candidate(&selector, document, node_id, frame)?;
        if matches {
            node_ids.push(node_id);
        }
    }

    Ok(QuerySelectorAllLookup::Match {
        generation,
        node_ids,
    })
}

fn matches_element_by_selector(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    source: &str,
) -> Result<QuerySelectorTest, DocumentBindingError> {
    if source.len() > MAX_QUERY_SELECTOR_BYTES {
        return Ok(QuerySelectorTest::TooLong);
    }
    let Some(mut selector) = QuerySelectorList::parse(source) else {
        return Ok(QuerySelectorTest::Invalid);
    };
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    selector.bind_document(
        document,
        state.target_target,
        state.focus_target,
        state.focus_visible_target,
        state.hover_target,
        state.active_target,
    );
    let Some(NodeKind::Element(_)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    let frame = if selector.has_frame_matching_branches() {
        let mut frames = Vec::new();
        seed_query_selector_match_frames(document, &selector, handle.node_id, &mut frames, None)?;
        Some(*frames.last().ok_or(DocumentBindingError::InvalidNode)?)
    } else {
        None
    };
    Ok(QuerySelectorTest::Match(matches_query_selector_candidate(
        &selector,
        document,
        handle.node_id,
        frame,
    )?))
}

fn lookup_closest_element_by_selector(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    source: &str,
) -> Result<QuerySelectorLookup, DocumentBindingError> {
    if source.len() > MAX_QUERY_SELECTOR_BYTES {
        return Ok(QuerySelectorLookup::TooLong);
    }
    let Some(mut selector) = QuerySelectorList::parse(source) else {
        return Ok(QuerySelectorLookup::Invalid);
    };

    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    selector.bind_document(
        document,
        state.target_target,
        state.focus_target,
        state.focus_visible_target,
        state.hover_target,
        state.active_target,
    );
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    if !selector.has_frame_matching_branches() {
        let mut current = Some(handle.node_id);
        while let Some(node_id) = current {
            let node = document
                .node(node_id)
                .ok_or(DocumentBindingError::InvalidNode)?;
            let parent = node.parent();
            if matches_query_selector_candidate(&selector, document, node_id, None)? {
                return Ok(QuerySelectorLookup::Match(Some(NodeHandle {
                    generation,
                    node_id,
                    _owner_thread_bound: PhantomData,
                })));
            }
            current = parent;
        }
        return Ok(QuerySelectorLookup::Match(None));
    }

    let mut frames = Vec::new();
    seed_query_selector_match_frames(document, &selector, handle.node_id, &mut frames, None)?;
    for frame in frames.into_iter().rev() {
        if matches_query_selector_candidate(&selector, document, frame.node_id, Some(frame))?
            && matches!(
                document.node(frame.node_id).map(Node::kind),
                Some(NodeKind::Element(_))
            )
        {
            return Ok(QuerySelectorLookup::Match(Some(NodeHandle {
                generation,
                node_id: frame.node_id,
                _owner_thread_bound: PhantomData,
            })));
        }
    }
    Ok(QuerySelectorLookup::Match(None))
}

fn lookup_element_by_selector_within(
    state: &Rc<RefCell<BindingState>>,
    boundary: Option<NodeHandle>,
    source: &str,
) -> Result<QuerySelectorLookup, DocumentBindingError> {
    if source.len() > MAX_QUERY_SELECTOR_BYTES {
        return Ok(QuerySelectorLookup::TooLong);
    }
    let Some(mut selector) = QuerySelectorList::parse(source) else {
        return Ok(QuerySelectorLookup::Invalid);
    };

    let state = state.borrow();
    let document = match boundary {
        Some(handle) => checked_document(&state, handle)?,
        None => bound_document(&state)?,
    };
    selector.bind_document(
        document,
        state.target_target,
        state.focus_target,
        state.focus_visible_target,
        state.hover_target,
        state.active_target,
    );
    let type_positions = QuerySelectorTypePositions::build(document, &selector)?;
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let root = boundary.map_or_else(|| document.root(), |handle| handle.node_id);
    if boundary.is_some()
        && !matches!(
            document.node(root).map(Node::kind),
            Some(NodeKind::Element(_))
        )
    {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let has_frame_matching_branches = selector.has_frame_matching_branches();
    let mut match_frames = Vec::new();
    if has_frame_matching_branches {
        seed_query_selector_match_frames(
            document,
            &selector,
            root,
            &mut match_frames,
            Some(&type_positions),
        )?;
    }
    let mut cursor = DescendantCursor::new(root);
    while let Some(node_id) = cursor.next(document) {
        let frame = if has_frame_matching_branches {
            Some(append_query_selector_match_frame(
                document,
                &selector,
                node_id,
                &mut match_frames,
                Some(&type_positions),
            )?)
        } else {
            None
        };
        let matches = matches_query_selector_candidate(&selector, document, node_id, frame)?;
        if matches {
            return Ok(QuerySelectorLookup::Match(Some(NodeHandle {
                generation,
                node_id,
                _owner_thread_bound: PhantomData,
            })));
        }
    }
    Ok(QuerySelectorLookup::Match(None))
}

fn create_element(
    state: &Rc<RefCell<BindingState>>,
    local_name: &str,
) -> Result<NodeHandle, DocumentBindingError> {
    let mut state = state.borrow_mut();
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let node_id = bound_document_mut(&mut state)?
        .create_element(local_name.to_ascii_lowercase(), Vec::new())
        .map_err(DocumentBindingError::Dom)?;
    Ok(NodeHandle {
        generation,
        node_id,
        _owner_thread_bound: PhantomData,
    })
}

fn create_text_node(
    state: &Rc<RefCell<BindingState>>,
    data: &str,
) -> Result<NodeHandle, DocumentBindingError> {
    let mut state = state.borrow_mut();
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let node_id = bound_document_mut(&mut state)?
        .create_text(data.to_owned())
        .map_err(DocumentBindingError::Dom)?;
    Ok(NodeHandle {
        generation,
        node_id,
        _owner_thread_bound: PhantomData,
    })
}

fn append_child(
    state: &Rc<RefCell<BindingState>>,
    parent: NodeHandle,
    child: NodeHandle,
) -> Result<AppendChildResult, DocumentBindingError> {
    if parent.generation != child.generation {
        return Err(DocumentBindingError::StaleHandle);
    }
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, parent)?;
    if document.node(child.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }
    let result = match document.append_child(parent.node_id, child.node_id) {
        Ok(()) => Ok(AppendChildResult::Appended),
        Err(DomError::InvalidParent | DomError::AlreadyParented) => {
            Ok(AppendChildResult::HierarchyRequest)
        }
        Err(error) => Err(DocumentBindingError::Dom(error)),
    };
    if matches!(result, Ok(AppendChildResult::Appended)) {
        clear_disconnected_selector_targets(&mut state);
    }
    result
}

fn remove_child(
    state: &Rc<RefCell<BindingState>>,
    parent: NodeHandle,
    child: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    if parent.generation != child.generation {
        return Err(DocumentBindingError::StaleHandle);
    }
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, parent)?;
    if document.node(child.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }
    let result = match document.remove_child(parent.node_id, child.node_id) {
        Ok(()) => Ok(true),
        Err(DomError::NotFoundChild) => Ok(false),
        Err(error) => Err(DocumentBindingError::Dom(error)),
    };
    if matches!(result, Ok(true)) {
        clear_disconnected_selector_targets(&mut state);
    }
    result
}

fn remove_node(
    state: &Rc<RefCell<BindingState>>,
    node: NodeHandle,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, node)?;
    let node_ref = document
        .node(node.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    if !matches!(node_ref.kind(), NodeKind::Element(_) | NodeKind::Text(_)) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let Some(parent) = node_ref.parent() else {
        return Ok(());
    };
    document
        .remove_child(parent, node.node_id)
        .map_err(DocumentBindingError::Dom)?;
    clear_disconnected_selector_targets(&mut state);
    Ok(())
}

fn insert_before(
    state: &Rc<RefCell<BindingState>>,
    parent: NodeHandle,
    reference: Option<NodeHandle>,
    child: NodeHandle,
) -> Result<InsertBeforeResult, DocumentBindingError> {
    if parent.generation != child.generation
        || reference.is_some_and(|reference| parent.generation != reference.generation)
    {
        return Err(DocumentBindingError::StaleHandle);
    }
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, parent)?;
    if document.node(child.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }
    if let Some(reference) = reference {
        let Some(reference_node) = document.node(reference.node_id) else {
            return Err(DocumentBindingError::InvalidNode);
        };
        if reference_node.parent() != Some(parent.node_id) {
            return Ok(InsertBeforeResult::ReferenceNotFound);
        }
    }

    let result = match reference {
        Some(reference) => document.insert_before(parent.node_id, reference.node_id, child.node_id),
        None if document
            .node(child.node_id)
            .is_some_and(|node| node.parent().is_some()) =>
        {
            Err(DomError::AlreadyParented)
        }
        None => document.append_child(parent.node_id, child.node_id),
    };
    let outcome = match result {
        Ok(()) => Ok(InsertBeforeResult::Inserted),
        Err(DomError::InvalidParent | DomError::AlreadyParented) => {
            Ok(InsertBeforeResult::HierarchyRequest)
        }
        Err(error) => Err(DocumentBindingError::Dom(error)),
    };
    if matches!(outcome, Ok(InsertBeforeResult::Inserted)) {
        clear_disconnected_selector_targets(&mut state);
    }
    outcome
}

fn replace_child(
    state: &Rc<RefCell<BindingState>>,
    parent: NodeHandle,
    old_child: NodeHandle,
    new_child: NodeHandle,
) -> Result<ReplaceChildResult, DocumentBindingError> {
    if parent.generation != old_child.generation || parent.generation != new_child.generation {
        return Err(DocumentBindingError::StaleHandle);
    }
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, parent)?;
    if document.node(old_child.node_id).is_none() || document.node(new_child.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }

    let outcome = match document.replace_child(parent.node_id, old_child.node_id, new_child.node_id)
    {
        Ok(()) => Ok(ReplaceChildResult::Replaced),
        Err(DomError::NotFoundChild) => Ok(ReplaceChildResult::ChildNotFound),
        Err(DomError::InvalidParent | DomError::AlreadyParented) => {
            Ok(ReplaceChildResult::HierarchyRequest)
        }
        Err(error) => Err(DocumentBindingError::Dom(error)),
    };
    if matches!(outcome, Ok(ReplaceChildResult::Replaced)) {
        clear_disconnected_selector_targets(&mut state);
    }
    outcome
}

fn replace_children_with_node(
    state: &Rc<RefCell<BindingState>>,
    parent: NodeHandle,
    child: NodeHandle,
) -> Result<ReplaceChildrenResult, DocumentBindingError> {
    if parent.generation != child.generation {
        return Err(DocumentBindingError::StaleHandle);
    }
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, parent)?;
    if document.node(child.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }

    let outcome = match document.replace_children_with_node(parent.node_id, child.node_id) {
        Ok(()) => Ok(ReplaceChildrenResult::Replaced),
        Err(DomError::InvalidParent | DomError::AlreadyParented) => {
            Ok(ReplaceChildrenResult::HierarchyRequest)
        }
        Err(error) => Err(DocumentBindingError::Dom(error)),
    };
    if matches!(outcome, Ok(ReplaceChildrenResult::Replaced)) {
        clear_disconnected_selector_targets(&mut state);
    }
    outcome
}

fn get_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    name: &str,
) -> Result<Option<String>, DocumentBindingError> {
    let state = state.borrow();
    checked_document(&state, handle)?
        .get_element_attribute_value(handle.node_id, name)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn has_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    name: &str,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    checked_document(&state, handle)?
        .has_element_attribute(handle.node_id, name)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn set_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    name: &str,
    value: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .set_element_attribute(handle.node_id, name, value)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn remove_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    name: &str,
) -> Result<bool, DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .remove_element_attribute(handle.node_id, name)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn toggle_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    name: &str,
    force: Option<bool>,
) -> Result<bool, DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .toggle_element_attribute(handle.node_id, name, force)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn read_class_name(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    Ok(element
        .attributes
        .iter()
        .find(|attribute| &*attribute.name == "class")
        .map(|attribute| attribute.value.as_ref())
        .unwrap_or_default()
        .to_owned())
}

fn read_checkable_checkedness(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_checkable_input(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .input_checkedness(handle.node_id)
        .ok_or(DocumentBindingError::WrongNodeKind)
}

fn set_checkable_checkedness(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    checked: bool,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_checkable_input(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .set_input_checkedness(handle.node_id, checked)
        .map(|_| ())
        .map_err(DocumentBindingError::Dom)
}

fn read_input_indeterminate(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !element.tag_name.eq_ignore_ascii_case("input") {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .input_indeterminate(handle.node_id)
        .ok_or(DocumentBindingError::WrongNodeKind)
}

fn set_input_indeterminate(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    indeterminate: bool,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !element.tag_name.eq_ignore_ascii_case("input") {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .set_input_indeterminate(handle.node_id, indeterminate)
        .map(|_| ())
        .map_err(DocumentBindingError::Dom)
}

fn read_input_value(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    if matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if is_button_or_reset_input(element)
    ) {
        return document
            .get_element_attribute_value(handle.node_id, "value")
            .map(|value| value.unwrap_or_default())
            .map_err(|error| match error {
                DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
                other => DocumentBindingError::Dom(other),
            });
    }
    document
        .text_input_value(handle.node_id)
        .or_else(|| document.textarea_value(handle.node_id))
        .ok_or(DocumentBindingError::WrongNodeKind)
}

fn read_element_type(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    const INPUT_TYPE_KEYWORDS: &[&str] = &[
        "hidden",
        "text",
        "search",
        "tel",
        "url",
        "email",
        "password",
        "date",
        "month",
        "week",
        "time",
        "datetime-local",
        "number",
        "range",
        "color",
        "checkbox",
        "radio",
        "file",
        "submit",
        "image",
        "reset",
        "button",
    ];

    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    let type_attribute_value = element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
        .map(|attribute| attribute.value.as_ref());
    if element.tag_name.eq_ignore_ascii_case("input") {
        return Ok(INPUT_TYPE_KEYWORDS
            .iter()
            .find(|keyword| {
                type_attribute_value.is_some_and(|value| value.eq_ignore_ascii_case(keyword))
            })
            .copied()
            .unwrap_or("text")
            .to_owned());
    }
    if !element.tag_name.eq_ignore_ascii_case("button") {
        return Err(DocumentBindingError::WrongNodeKind);
    }

    let button_type = ["submit", "reset", "button"]
        .iter()
        .find(|keyword| {
            type_attribute_value.is_some_and(|value| value.eq_ignore_ascii_case(keyword))
        })
        .copied();
    if let Some(button_type) = button_type {
        return Ok(button_type.to_owned());
    }

    let has_command_attribute = element.attributes.iter().any(|attribute| {
        attribute.name.eq_ignore_ascii_case("command")
            || attribute.name.eq_ignore_ascii_case("commandfor")
    });
    let parent_is_select = document
        .node(handle.node_id)
        .and_then(Node::parent)
        .and_then(|parent| document.node(parent))
        .is_some_and(|parent| {
            matches!(parent.kind(), NodeKind::Element(parent) if parent.tag_name.eq_ignore_ascii_case("select"))
        });
    Ok(if has_command_attribute || parent_is_select {
        "button"
    } else {
        "submit"
    }
    .to_owned())
}

fn element_supports_bounded_click_activation(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    let is_button = element.tag_name.eq_ignore_ascii_case("button");
    let action_attribute_names: &[&str] = if is_button {
        &[
            "command",
            "commandfor",
            "popovertarget",
            "popovertargetaction",
        ]
    } else if element.tag_name.eq_ignore_ascii_case("input") {
        &["popovertarget", "popovertargetaction"]
    } else {
        return Ok(false);
    };

    let mut type_attribute = None;
    let mut has_click_default_attribute = false;
    for attribute in &element.attributes {
        if attribute.name.eq_ignore_ascii_case("type") && type_attribute.is_none() {
            type_attribute = Some(attribute.value.as_ref());
        } else if action_attribute_names
            .iter()
            .any(|name| attribute.name.eq_ignore_ascii_case(name))
        {
            has_click_default_attribute = true;
        }
    }
    let supported_type = type_attribute.is_some_and(|value| {
        value.eq_ignore_ascii_case("button")
            || value.eq_ignore_ascii_case("reset")
            || value.eq_ignore_ascii_case("submit")
    });
    let type_defaults_to_submit = type_attribute.is_none_or(|value| {
        !value.eq_ignore_ascii_case("button")
            && !value.eq_ignore_ascii_case("reset")
            && !value.eq_ignore_ascii_case("submit")
    });
    let default_submit = if is_button && type_defaults_to_submit {
        let has_command_attribute = element.attributes.iter().any(|attribute| {
            attribute.name.eq_ignore_ascii_case("command")
                || attribute.name.eq_ignore_ascii_case("commandfor")
        });
        let parent_is_select = document
            .node(handle.node_id)
            .and_then(Node::parent)
            .and_then(|parent| document.node(parent))
            .is_some_and(|parent| {
                matches!(parent.kind(), NodeKind::Element(parent)
                    if parent.tag_name.eq_ignore_ascii_case("select"))
            });
        !has_command_attribute && !parent_is_select
    } else {
        false
    };
    Ok((supported_type || default_submit) && !has_click_default_attribute)
}

fn reset_control_activation_target(
    state: &Rc<RefCell<BindingState>>,
    target: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, target)?;
    Ok(document
        .reset_control_activation_target(target.node_id)
        .map(|node_id| NodeHandle {
            generation: target.generation,
            node_id,
            _owner_thread_bound: PhantomData,
        }))
}

fn reset_form_owner_for_activation(
    state: &Rc<RefCell<BindingState>>,
    target: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, target)?;
    Ok(document
        .reset_control_form_owner_for_activation(target.node_id)
        .map(|node_id| NodeHandle {
            generation: target.generation,
            node_id,
            _owner_thread_bound: PhantomData,
        }))
}

fn form_owner_for_submit_activation(
    state: &Rc<RefCell<BindingState>>,
    target: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, target)?;
    Ok(document
        .form_owner_for_submit_activation(target.node_id)
        .map(|(form, _)| NodeHandle {
            generation: target.generation,
            node_id: form,
            _owner_thread_bound: PhantomData,
        }))
}

fn queue_form_submission(
    state: &Rc<RefCell<BindingState>>,
    form: NodeHandle,
    submitter: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document(&state, form)?;
    checked_document(&state, submitter)?;
    state
        .pending_form_submissions
        .push(form.node_id, submitter.node_id);
    Ok(true)
}

fn supports_name_reflection(element: &ElementData) -> bool {
    ["input", "button", "textarea", "form", "select"]
        .iter()
        .any(|tag_name| element.tag_name.eq_ignore_ascii_case(tag_name))
}

fn element_supports_select_reflection(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document
        .select_selected_option_is_dirty(handle.node_id)
        .is_some())
}

fn element_supports_option_selection(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document.is_supported_single_select_option(handle.node_id))
}

fn read_option_selected(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    document
        .option_is_selected(handle.node_id)
        .ok_or(DocumentBindingError::WrongNodeKind)
}

fn set_option_selected(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    selected: bool,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .set_option_selected(handle.node_id, selected)
        .map(|_| ())
        .map_err(DocumentBindingError::Dom)
}

fn element_supports_name_reflection(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if supports_name_reflection(element)
    ))
}

fn read_element_name(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !supports_name_reflection(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .get_element_attribute_value(handle.node_id, "name")
        .map(|value| value.unwrap_or_default())
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn set_element_name(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    name: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    if !matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if supports_name_reflection(element)
    ) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .set_element_attribute(handle.node_id, "name", name)
        .map_err(DocumentBindingError::Dom)
}

fn read_select_value(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    document
        .select_value(handle.node_id)
        .ok_or(DocumentBindingError::WrongNodeKind)
}

fn set_select_value(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    value: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .set_select_value(handle.node_id, value)
        .map(|_| ())
        .map_err(DocumentBindingError::Dom)
}

fn read_select_selected_index(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<i32, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    document
        .select_selected_index(handle.node_id)
        .ok_or(DocumentBindingError::WrongNodeKind)
}

fn set_select_selected_index(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    selected_index: i32,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .set_select_selected_index(handle.node_id, selected_index)
        .map(|_| ())
        .map_err(DocumentBindingError::Dom)
}

fn set_element_type(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    element_type: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    if !matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("input") || element.tag_name.eq_ignore_ascii_case("button")
    ) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .set_element_attribute(handle.node_id, "type", element_type)
        .map_err(DocumentBindingError::Dom)
}

fn set_input_value(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    value: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let is_button_or_reset = matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if is_button_or_reset_input(element)
    );
    let is_textarea = matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("textarea")
    );
    let result = if is_button_or_reset {
        document
            .set_element_attribute(handle.node_id, "value", value)
            .map(|()| true)
    } else if is_textarea {
        document.set_textarea_value(handle.node_id, value)
    } else {
        document.set_text_input_value(handle.node_id, value)
    };
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(DocumentBindingError::WrongNodeKind),
        Err(error) => Err(DocumentBindingError::Dom(error)),
    }
}

fn select_text_input_value(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_text_control_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let changed = document
        .select_all_text_input_value(handle.node_id)
        .map_err(DocumentBindingError::Dom)?;
    if changed {
        state.pending_select_events.push(handle.node_id);
    }
    Ok(())
}

fn read_text_input_selection_offset(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    is_end: bool,
) -> Result<Option<usize>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_text_control_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let Some((start, end)) = document.text_input_selection_offsets_utf16(handle.node_id) else {
        return Ok(None);
    };
    Ok(Some(if is_end { end } else { start }))
}

fn read_text_input_selection_direction(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<String>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_text_control_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    Ok(document
        .text_input_selection_direction(handle.node_id)
        .map(|direction| {
            match direction {
                TextInputSelectionDirection::None => "none",
                TextInputSelectionDirection::Forward => "forward",
                TextInputSelectionDirection::Backward => "backward",
            }
            .to_owned()
        }))
}

fn set_text_input_selection_direction(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    direction: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    if document
        .text_input_selection_direction(handle.node_id)
        .is_none()
    {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let direction = match direction {
        "forward" => TextInputSelectionDirection::Forward,
        "backward" => TextInputSelectionDirection::Backward,
        "none" => TextInputSelectionDirection::None,
        _ => TextInputSelectionDirection::None,
    };
    let changed = document
        .set_text_input_selection_direction(handle.node_id, direction)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })?;
    if changed {
        state.pending_select_events.push(handle.node_id);
    }
    Ok(())
}

fn set_text_input_selection_offset(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    is_end: bool,
    offset: usize,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    if document
        .text_input_selection_is_backward(handle.node_id)
        .is_none()
    {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let changed = if is_end {
        document.set_text_input_selection_end_utf16(handle.node_id, offset)
    } else {
        document.set_text_input_selection_start_utf16(handle.node_id, offset)
    }
    .map_err(DocumentBindingError::Dom)?;
    if changed {
        state.pending_select_events.push(handle.node_id);
    }
    Ok(())
}

fn set_text_input_selection_range(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    start: usize,
    end: usize,
    direction: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    if document
        .text_input_selection_is_backward(handle.node_id)
        .is_none()
    {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    let changed = document
        .set_text_input_selection_offsets_utf16(
            handle.node_id,
            start,
            end,
            match direction {
                "forward" => TextInputSelectionDirection::Forward,
                "backward" => TextInputSelectionDirection::Backward,
                _ => TextInputSelectionDirection::None,
            },
        )
        .map_err(DocumentBindingError::Dom)?;
    if changed {
        state.pending_select_events.push(handle.node_id);
    }
    Ok(())
}

fn read_disabled_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_disableable_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    Ok(element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("disabled")))
}

fn supported_form_control_is_disabled(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document.supported_form_control_is_disabled(handle.node_id) == Some(true))
}

fn read_tab_index(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<i32, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if let Some(tab_index) = element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("tabindex"))
        .and_then(|attribute| parse_tab_index_long(&attribute.value))
    {
        return Ok(tab_index);
    }

    let tag_name = element.tag_name.as_ref();
    let default_is_zero = [
        "a", "area", "button", "frame", "iframe", "input", "object", "select", "textarea",
    ]
    .iter()
    .any(|name| tag_name.eq_ignore_ascii_case(name))
        || (tag_name.eq_ignore_ascii_case("summary")
            && is_first_summary_child_of_details(document, handle.node_id));
    Ok(if default_is_zero { 0 } else { -1 })
}

fn set_tab_index(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    tab_index: i32,
) -> Result<(), DocumentBindingError> {
    set_attribute(state, handle, "tabindex", &tab_index.to_string())
}

fn request_document_focus(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document(&state, handle)?;
    if !is_programmatically_focusable(document, handle.node_id)
        || state.focus_target == Some(handle.node_id)
    {
        return Ok(());
    }
    queue_focus_request(&mut state, Some(handle.node_id))
}

fn can_request_document_focus(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(state.focus_target != Some(handle.node_id)
        && is_programmatically_focusable(document, handle.node_id))
}

fn request_document_blur(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document(&state, handle)?;
    if state.focus_target != Some(handle.node_id) {
        return Ok(());
    }
    queue_focus_request(&mut state, None)
}

fn focus_transition_target(
    state: &Rc<RefCell<BindingState>>,
    generation_id: u64,
    node_index: usize,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let Some(generation) = state
        .generation
        .filter(|generation| generation.sequence == generation_id)
    else {
        return Ok(None);
    };
    let Some(node_id) = NodeId::from_index(node_index) else {
        return Ok(None);
    };
    let document = bound_document(&state)?;
    let is_connected_element = matches!(
        document.node(node_id).map(Node::kind),
        Some(NodeKind::Element(_))
    ) && query_selector_node_is_connected(document, node_id);
    Ok(is_connected_element.then_some(NodeHandle {
        generation,
        node_id,
        _owner_thread_bound: PhantomData,
    }))
}

fn begin_owner_focus_transition(
    state: &Rc<RefCell<BindingState>>,
    generation_id: u64,
    previous_target: Option<NodeId>,
    next_target: Option<NodeId>,
    owner_focus_revision: u64,
) -> Result<bool, DocumentBindingError> {
    let mut state = state.borrow_mut();
    if state.generation.is_none_or(|generation| {
        generation.sequence != generation_id || state.owner_focus_revision != owner_focus_revision
    }) || previous_target == next_target
        || state.focus_target != next_target
        || state.outstanding_focus_request_sequence.is_some()
    {
        return Ok(false);
    }
    let document = bound_document(&state)?;
    for target in [previous_target, next_target].into_iter().flatten() {
        if !matches!(
            document.node(target).map(Node::kind),
            Some(NodeKind::Element(_))
        ) || !query_selector_node_is_connected(document, target)
        {
            return Ok(false);
        }
    }
    state.focus_target = None;
    state.focus_visible_target = None;
    Ok(true)
}

fn finish_owner_focus_transition(
    state: &Rc<RefCell<BindingState>>,
    generation_id: u64,
    next_target: Option<NodeId>,
    focus_visible: bool,
    owner_focus_revision: u64,
) -> Result<bool, DocumentBindingError> {
    let mut state = state.borrow_mut();
    if state.generation.is_none_or(|generation| {
        generation.sequence != generation_id || state.owner_focus_revision != owner_focus_revision
    }) || state.focus_target.is_some()
        || state.outstanding_focus_request_sequence.is_some()
    {
        return Ok(false);
    }
    if let Some(target) = next_target {
        let document = bound_document(&state)?;
        if !is_programmatically_focusable(document, target) {
            return Ok(false);
        }
    }
    if focus_visible && next_target.is_none() {
        return Ok(false);
    }
    state.focus_target = next_target;
    state.focus_visible_target = focus_visible.then_some(next_target).flatten();
    Ok(true)
}

fn queue_focus_request(
    state: &mut BindingState,
    target: Option<NodeId>,
) -> Result<(), DocumentBindingError> {
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    let sequence = state
        .focus_request_sequence
        .checked_add(1)
        .ok_or(DocumentBindingError::GenerationExhausted)?;
    let previous_target = state.focus_target;
    state.focus_request_sequence = sequence;
    state.focus_target = target;
    state.focus_visible_target = None;
    state.outstanding_focus_request_sequence = Some(sequence);
    state.pending_focus_request = Some(ScriptFocusRequest {
        generation,
        sequence,
        target,
        previous_target,
        owner_focus_revision: state.owner_focus_revision,
    });
    Ok(())
}

fn is_programmatically_focusable(document: &Document, target: NodeId) -> bool {
    if !query_selector_node_is_connected(document, target)
        || document.is_within_disabled_supported_form_control(target)
    {
        return false;
    }
    let Some(NodeKind::Element(element)) = document.node(target).map(Node::kind) else {
        return false;
    };
    let has_explicit_tab_index = element.attributes.iter().any(|attribute| {
        attribute.name.eq_ignore_ascii_case("tabindex")
            && parse_tab_index_long(&attribute.value).is_some()
    });
    let tag = element.tag_name.as_ref();
    if tag.eq_ignore_ascii_case("area") {
        return false;
    }
    if tag.eq_ignore_ascii_case("input") {
        let input_type = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .map(|attribute| attribute.value.as_ref());
        if input_type.is_some_and(|input_type| input_type.eq_ignore_ascii_case("hidden")) {
            return false;
        }
        if has_explicit_tab_index {
            return true;
        }
        return input_type.is_some_and(|input_type| {
            ["button", "checkbox", "radio", "reset", "submit", "text"]
                .iter()
                .any(|supported| input_type.eq_ignore_ascii_case(supported))
        }) || input_type.is_none();
    }
    if has_explicit_tab_index {
        return true;
    }
    if ["button", "select", "textarea"]
        .iter()
        .any(|name| tag.eq_ignore_ascii_case(name))
    {
        return true;
    }
    if tag.eq_ignore_ascii_case("a") {
        return element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("href"));
    }
    tag.eq_ignore_ascii_case("summary") && document.summary_details_owner(target).is_some()
}

fn resolved_focus_targets(
    document: &Document,
    focus_target: Option<NodeId>,
    focus_visible_target: Option<NodeId>,
) -> (Option<NodeId>, Option<NodeId>) {
    let focus_target = focus_target.filter(|focus_target| {
        document.node(*focus_target).is_some_and(|node| {
            matches!(node.kind(), NodeKind::Element(_))
                && query_selector_node_is_connected(document, *focus_target)
        })
    });
    let focus_visible_target = focus_visible_target.filter(|focus_visible_target| {
        focus_target == Some(*focus_visible_target)
            && document.node(*focus_visible_target).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(_))
                    && query_selector_node_is_connected(document, *focus_visible_target)
            })
    });
    (focus_target, focus_visible_target)
}

fn parse_tab_index_long(value: &str) -> Option<i32> {
    let bytes = value.as_bytes();
    let mut position = 0;
    while bytes
        .get(position)
        .is_some_and(|byte| matches!(*byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '))
    {
        position += 1;
    }

    let negative = match bytes.get(position) {
        Some(b'-') => {
            position += 1;
            true
        }
        Some(b'+') => {
            position += 1;
            false
        }
        _ => false,
    };
    let digits_start = position;
    let magnitude_limit = if negative {
        i32::MAX as u32 + 1
    } else {
        i32::MAX as u32
    };
    let mut magnitude = 0u32;
    while let Some(byte @ b'0'..=b'9') = bytes.get(position).copied() {
        magnitude = magnitude
            .checked_mul(10)?
            .checked_add(u32::from(byte - b'0'))?;
        if magnitude > magnitude_limit {
            return None;
        }
        position += 1;
    }
    if position == digits_start {
        return None;
    }

    if negative {
        if magnitude == i32::MAX as u32 + 1 {
            Some(i32::MIN)
        } else {
            Some(-(magnitude as i32))
        }
    } else {
        Some(magnitude as i32)
    }
}

fn is_first_summary_child_of_details(document: &Document, summary: NodeId) -> bool {
    let Some(parent) = document.node(summary).and_then(Node::parent) else {
        return false;
    };
    let Some(NodeKind::Element(parent_element)) = document.node(parent).map(Node::kind) else {
        return false;
    };
    if !parent_element.tag_name.eq_ignore_ascii_case("details") {
        return false;
    }

    document.children(parent).find(|child| {
        matches!(
            document.node(*child).map(Node::kind),
            Some(NodeKind::Element(element))
                if element.tag_name.eq_ignore_ascii_case("summary")
        )
    }) == Some(summary)
}

fn set_disabled_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    disabled: bool,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_disableable_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .set_element_boolean_attribute(handle.node_id, "disabled", disabled)
        .map_err(DocumentBindingError::Dom)
}

fn read_readonly_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_text_control_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    Ok(element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("readonly")))
}

fn set_readonly_attribute(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    read_only: bool,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_text_control_element(element) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    document
        .set_element_boolean_attribute(handle.node_id, "readonly", read_only)
        .map_err(DocumentBindingError::Dom)
}

fn is_disableable_element(element: &ElementData) -> bool {
    [
        "button", "fieldset", "input", "optgroup", "option", "select", "textarea",
    ]
    .iter()
    .any(|tag_name| element.tag_name.eq_ignore_ascii_case(tag_name))
}

fn is_text_control_element(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        || element.tag_name.eq_ignore_ascii_case("textarea")
}

fn is_form_element(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("form")
    ))
}

fn reset_form_controls(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    match document.reset_form_controls(handle.node_id) {
        Ok(true) => Ok(()),
        Ok(false) => Err(DocumentBindingError::WrongNodeKind),
        Err(error) => Err(DocumentBindingError::Dom(error)),
    }
}

fn is_checkbox_input(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case("checkbox"))
}

enum CheckableInputActivation {
    Checkbox(CheckboxActivation),
    Radio(RadioActivation),
}

/// Changes a checkbox or radio button as a click does before its event, and gives the number of
/// the click for [`finish_checkable_input_click`].
fn begin_checkable_input_click(
    state: &RefCell<BindingState>,
    handle: NodeHandle,
) -> Result<usize, DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let is_checkbox = document
        .node(handle.node_id)
        .and_then(|node| match node.kind() {
            NodeKind::Element(element) => Some(is_checkbox_input(element)),
            NodeKind::Document | NodeKind::Text(_) => None,
        })
        .ok_or(DocumentBindingError::WrongNodeKind)?;
    let activation = if is_checkbox {
        document
            .pre_activate_checkbox(handle.node_id)
            .map(|activation| activation.map(CheckableInputActivation::Checkbox))
    } else {
        document
            .pre_activate_radio(handle.node_id)
            .map(|activation| activation.map(CheckableInputActivation::Radio))
    };
    let activation = activation
        .map_err(DocumentBindingError::Dom)?
        .ok_or(DocumentBindingError::WrongNodeKind)?;
    state.checkable_clicks.push((handle, activation));
    Ok(state.checkable_clicks.len() - 1)
}

/// Ends the click with the number `click`, whose event is over, and undoes its change if `cancel`
/// is set. Gives whether the input and change events follow.
fn finish_checkable_input_click(
    state: &RefCell<BindingState>,
    click: usize,
    cancel: bool,
) -> Result<bool, DocumentBindingError> {
    // Clicks in listeners of this one have ended, unless script had no stack left to say so.
    cancel_checkable_input_clicks(state, click.saturating_add(1));
    let ended = state.borrow_mut().checkable_clicks.pop();
    let (handle, activation) = ended.ok_or(DocumentBindingError::InvalidNode)?;
    if cancel {
        cancel_checkable_input_activation(state, handle, activation)?;
        return Ok(false);
    }
    checkable_input_activation_is_connected(state, handle)
}

/// Undoes the changes of the clicks from the number `first` on, which did not end.
fn cancel_checkable_input_clicks(state: &RefCell<BindingState>, first: usize) {
    loop {
        let unfinished = {
            let mut state = state.borrow_mut();
            if state.checkable_clicks.len() <= first {
                return;
            }
            state.checkable_clicks.pop()
        };
        if let Some((handle, activation)) = unfinished {
            // The document can have changed so that there is nothing to undo.
            let _ = cancel_checkable_input_activation(state, handle, activation);
        }
    }
}

fn cancel_checkable_input_activation(
    state: &RefCell<BindingState>,
    handle: NodeHandle,
    activation: CheckableInputActivation,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let result = match activation {
        CheckableInputActivation::Checkbox(activation) => {
            document.cancel_checkbox_activation(activation)
        }
        CheckableInputActivation::Radio(activation) => document.cancel_radio_activation(activation),
    };
    result.map(|_| ()).map_err(DocumentBindingError::Dom)
}

fn checkable_input_activation_is_connected(
    state: &RefCell<BindingState>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(NodeKind::Element(element)) = document.node(handle.node_id).map(Node::kind) else {
        return Err(DocumentBindingError::WrongNodeKind);
    };
    if !is_checkable_input(element) {
        return Ok(false);
    }

    let mut current = Some(handle.node_id);
    let mut remaining = document.node_ids().len();
    while let Some(node_id) = current {
        if node_id == document.root() {
            return Ok(true);
        }
        if remaining == 0 {
            return Err(DocumentBindingError::InvalidNode);
        }
        remaining -= 1;
        current = document
            .node(node_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .parent();
    }
    Ok(false)
}

fn is_button_or_reset_input(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .is_some_and(|attribute| {
                attribute.value.eq_ignore_ascii_case("button")
                    || attribute.value.eq_ignore_ascii_case("reset")
            })
}

fn is_radio_input(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case("radio"))
}

fn is_checkable_input(element: &ElementData) -> bool {
    is_checkbox_input(element) || is_radio_input(element)
}

fn set_class_name(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    value: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    document
        .set_element_attribute_value(handle.node_id, "class", value)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn dispatch_event_target(
    state: &Rc<RefCell<BindingState>>,
    runtime_id: u64,
    generation_id: u64,
    node_index: usize,
) -> Result<NodeHandle, DocumentBindingError> {
    let handle = dispatch_node_handle(state, runtime_id, generation_id, node_index)?;
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    if !matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(_))
    ) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    Ok(handle)
}

fn dispatch_event_target_for(
    state: &Rc<RefCell<BindingState>>,
    base: NodeHandle,
    node_index: usize,
) -> Result<NodeHandle, DocumentBindingError> {
    let node_id = NodeId::from_index(node_index).ok_or(DocumentBindingError::InvalidNode)?;
    let handle = NodeHandle {
        generation: base.generation,
        node_id,
        _owner_thread_bound: PhantomData,
    };
    let state = state.borrow();
    let document = checked_document(&state, base)?;
    if !matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Element(_))
    ) {
        return Err(DocumentBindingError::WrongNodeKind);
    }
    Ok(handle)
}

fn parent_node_index(
    state: &Rc<RefCell<BindingState>>,
    runtime_id: u64,
    generation_id: u64,
    node_index: usize,
) -> Result<i32, DocumentBindingError> {
    let handle = dispatch_node_handle(state, runtime_id, generation_id, node_index)?;
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let Some(parent) = document.node(handle.node_id).and_then(Node::parent) else {
        return Ok(-1);
    };
    i32::try_from(parent.index()).map_err(|_| DocumentBindingError::InvalidNode)
}

fn parent_node_index_for(
    state: &Rc<RefCell<BindingState>>,
    base: NodeHandle,
    node_index: usize,
) -> Result<i32, DocumentBindingError> {
    let node_id = NodeId::from_index(node_index).ok_or(DocumentBindingError::InvalidNode)?;
    let state = state.borrow();
    let document = checked_document(&state, base)?;
    let node = document
        .node(node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    let Some(parent) = node.parent() else {
        return Ok(-1);
    };
    i32::try_from(parent.index()).map_err(|_| DocumentBindingError::InvalidNode)
}

fn dispatch_node_handle(
    state: &Rc<RefCell<BindingState>>,
    runtime_id: u64,
    generation_id: u64,
    node_index: usize,
) -> Result<NodeHandle, DocumentBindingError> {
    let state = state.borrow();
    let generation = state.generation.ok_or(DocumentBindingError::NoDocument)?;
    if generation.runtime_id != runtime_id || generation.sequence != generation_id {
        return Err(DocumentBindingError::StaleHandle);
    }
    let node_id = NodeId::from_index(node_index).ok_or(DocumentBindingError::InvalidNode)?;
    let document = bound_document(&state)?;
    if document.node(node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }
    Ok(NodeHandle {
        generation,
        node_id,
        _owner_thread_bound: PhantomData,
    })
}

fn parent_node(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let parent_index = parent_node_index_for(state, handle, handle.node_id.index())?;
    let Ok(parent_index) = usize::try_from(parent_index) else {
        return Ok(None);
    };
    let generation = handle.generation;
    dispatch_node_handle(
        state,
        generation.runtime_id,
        generation.sequence,
        parent_index,
    )
    .map(Some)
}

fn parent_element(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let parent_id = document
        .node(handle.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .parent();
    let Some(parent_id) = parent_id else {
        return Ok(None);
    };
    let parent = document
        .node(parent_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    if !matches!(parent.kind(), NodeKind::Element(_)) {
        return Ok(None);
    }
    Ok(Some(NodeHandle {
        generation: handle.generation,
        node_id: parent_id,
        _owner_thread_bound: PhantomData,
    }))
}

fn owner_document(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let node = document
        .node(handle.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    if matches!(node.kind(), NodeKind::Document) {
        return Ok(None);
    }
    Ok(Some(NodeHandle {
        generation: handle.generation,
        node_id: document.root(),
        _owner_thread_bound: PhantomData,
    }))
}

fn first_child(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document
        .node(handle.node_id)
        .and_then(Node::first_child)
        .map(|node_id| NodeHandle {
            generation: handle.generation,
            node_id,
            _owner_thread_bound: PhantomData,
        }))
}

fn next_sibling(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document
        .node(handle.node_id)
        .and_then(Node::next_sibling)
        .map(|node_id| NodeHandle {
            generation: handle.generation,
            node_id,
            _owner_thread_bound: PhantomData,
        }))
}

fn last_child(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document
        .node(handle.node_id)
        .and_then(Node::last_child)
        .map(|node_id| NodeHandle {
            generation: handle.generation,
            node_id,
            _owner_thread_bound: PhantomData,
        }))
}

fn previous_sibling(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<NodeHandle>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document
        .previous_sibling(handle.node_id)
        .map(|node_id| NodeHandle {
            generation: handle.generation,
            node_id,
            _owner_thread_bound: PhantomData,
        }))
}

fn node_has_child_nodes(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(document
        .node(handle.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .first_child()
        .is_some())
}

fn node_contains(
    state: &Rc<RefCell<BindingState>>,
    container: NodeHandle,
    other: Option<NodeHandle>,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, container)?;
    let Some(other) = other else {
        return Ok(false);
    };
    checked_document(&state, other)?;

    let mut current = Some(other.node_id);
    let mut remaining = document.node_ids().len();
    while let Some(node_id) = current {
        if node_id == container.node_id {
            return Ok(true);
        }
        if remaining == 0 {
            return Err(DocumentBindingError::InvalidNode);
        }
        remaining -= 1;
        current = document
            .node(node_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .parent();
    }
    Ok(false)
}

fn node_is_connected(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let mut current = Some(handle.node_id);
    let mut remaining = document.node_ids().len();
    while let Some(node_id) = current {
        if node_id == document.root() {
            return Ok(true);
        }
        if remaining == 0 {
            return Err(DocumentBindingError::InvalidNode);
        }
        remaining -= 1;
        current = document
            .node(node_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .parent();
    }
    Ok(false)
}

fn node_type(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<u8, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let node = document
        .node(handle.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    Ok(match node.kind() {
        NodeKind::Document => 9,
        NodeKind::Element(_) => 1,
        NodeKind::Text(_) => 3,
    })
}

fn node_name(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    let node = document
        .node(handle.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?;
    Ok(match node.kind() {
        NodeKind::Document => "#document".to_owned(),
        NodeKind::Element(element) => element.tag_name.to_ascii_uppercase(),
        NodeKind::Text(_) => "#text".to_owned(),
    })
}

fn read_text_content(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<String>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    copy_text_content(document, handle.node_id)
}

fn read_text_data(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<String, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    match document
        .node(handle.node_id)
        .ok_or(DocumentBindingError::InvalidNode)?
        .kind()
    {
        NodeKind::Text(text) => Ok(text.to_string()),
        _ => Err(DocumentBindingError::WrongNodeKind),
    }
}

fn read_node_value(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<Option<String>, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(
        match document
            .node(handle.node_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .kind()
        {
            NodeKind::Text(text) => Some(text.to_string()),
            NodeKind::Document | NodeKind::Element(_) => None,
        },
    )
}

fn node_value_is_text(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
) -> Result<bool, DocumentBindingError> {
    let state = state.borrow();
    let document = checked_document(&state, handle)?;
    Ok(matches!(
        document
            .node(handle.node_id)
            .ok_or(DocumentBindingError::InvalidNode)?
            .kind(),
        NodeKind::Text(_)
    ))
}

fn set_text_node_data(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    text: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    checked_document_mut(&mut state, handle)?
        .set_text_node_data(handle.node_id, text)
        .map_err(|error| match error {
            DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
            other => DocumentBindingError::Dom(other),
        })
}

fn set_text_content(
    state: &Rc<RefCell<BindingState>>,
    handle: NodeHandle,
    text: &str,
) -> Result<(), DocumentBindingError> {
    let mut state = state.borrow_mut();
    let document = checked_document_mut(&mut state, handle)?;
    let is_document = matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Document)
    );
    if is_document {
        return Ok(());
    }

    let is_text = matches!(
        document.node(handle.node_id).map(Node::kind),
        Some(NodeKind::Text(_))
    );
    let result = if is_text {
        document.set_text_node_data(handle.node_id, text)
    } else {
        document.replace_children_with_text(handle.node_id, text)
    };
    let result = result.map_err(|error| match error {
        DomError::InvalidNode => DocumentBindingError::WrongNodeKind,
        other => DocumentBindingError::Dom(other),
    });
    if result.is_ok() {
        clear_disconnected_selector_targets(&mut state);
    }
    result
}

fn copy_text_content(
    document: &Document,
    root: NodeId,
) -> Result<Option<String>, DocumentBindingError> {
    let node = document
        .node(root)
        .ok_or(DocumentBindingError::InvalidNode)?;
    match node.kind() {
        NodeKind::Document => return Ok(None),
        NodeKind::Text(text) => return Ok(Some(text.to_string())),
        NodeKind::Element(_) => {}
    }

    let mut output = String::new();
    let mut cursor = preorder_next(document, root, root);
    while let Some(node_id) = cursor {
        let node = document
            .node(node_id)
            .ok_or(DocumentBindingError::InvalidNode)?;
        if let NodeKind::Text(text) = node.kind() {
            output.push_str(text);
        }
        cursor = preorder_next(document, node_id, root);
    }
    Ok(Some(output))
}

fn preorder_next(document: &Document, current: NodeId, boundary: NodeId) -> Option<NodeId> {
    if let Some(child) = document.node(current).and_then(Node::first_child) {
        return Some(child);
    }

    let mut cursor = current;
    loop {
        if cursor == boundary {
            return None;
        }
        let node = document.node(cursor)?;
        if let Some(sibling) = node.next_sibling() {
            return Some(sibling);
        }
        cursor = node.parent()?;
    }
}

fn bound_document(state: &BindingState) -> Result<&Document, DocumentBindingError> {
    state
        .document
        .as_ref()
        .ok_or(DocumentBindingError::NoDocument)
}

fn bound_document_mut(state: &mut BindingState) -> Result<&mut Document, DocumentBindingError> {
    state
        .document
        .as_mut()
        .ok_or(DocumentBindingError::NoDocument)
}

fn checked_document(
    state: &BindingState,
    handle: NodeHandle,
) -> Result<&Document, DocumentBindingError> {
    if state.generation != Some(handle.generation) {
        return Err(DocumentBindingError::StaleHandle);
    }
    let document = bound_document(state)?;
    if document.node(handle.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }
    Ok(document)
}

fn checked_document_mut(
    state: &mut BindingState,
    handle: NodeHandle,
) -> Result<&mut Document, DocumentBindingError> {
    if state.generation != Some(handle.generation) {
        return Err(DocumentBindingError::StaleHandle);
    }
    let document = bound_document_mut(state)?;
    if document.node(handle.node_id).is_none() {
        return Err(DocumentBindingError::InvalidNode);
    }
    Ok(document)
}

fn parse_token(token: &Object<'_>) -> Result<NodeHandle, DocumentBindingError> {
    let runtime_id = token
        .get::<_, String>("runtime")
        .map_err(|_| DocumentBindingError::InvalidNode)?
        .parse()
        .map_err(|_| DocumentBindingError::InvalidNode)?;
    let sequence = token
        .get::<_, String>("generation")
        .map_err(|_| DocumentBindingError::InvalidNode)?
        .parse()
        .map_err(|_| DocumentBindingError::InvalidNode)?;
    let index = token
        .get::<_, usize>("node")
        .map_err(|_| DocumentBindingError::InvalidNode)?;
    let node_id = NodeId::from_index(index).ok_or(DocumentBindingError::InvalidNode)?;
    Ok(NodeHandle {
        generation: DocumentGeneration {
            runtime_id,
            sequence,
        },
        node_id,
        _owner_thread_bound: PhantomData,
    })
}

fn make_token<'js>(ctx: Ctx<'js>, handle: NodeHandle) -> JsResult<Object<'js>> {
    let token = Object::new(ctx)?;
    token.set("runtime", handle.generation.runtime_id.to_string())?;
    token.set("generation", handle.generation.sequence.to_string())?;
    token.set("node", handle.node_id.index())?;
    Ok(token)
}

fn make_query_selector_all_result<'js>(
    ctx: Ctx<'js>,
    result: QuerySelectorAllLookup,
) -> JsResult<Value<'js>> {
    match result {
        QuerySelectorAllLookup::Invalid => Ok(Value::new_bool(ctx, false)),
        QuerySelectorAllLookup::TooLong => Ok(Value::new_bool(ctx, true)),
        QuerySelectorAllLookup::Match {
            generation,
            node_ids,
        } => {
            let nodes = Array::new(ctx.clone())?;
            for (index, node_id) in node_ids.into_iter().enumerate() {
                nodes.set(index, node_id.index())?;
            }

            let result = Object::new(ctx.clone())?;
            result.set("runtime", generation.runtime_id.to_string())?;
            result.set("generation", generation.sequence.to_string())?;
            result.set("nodeIds", nodes)?;
            Ok(result.into_value())
        }
    }
}

fn throw_binding_error(ctx: &Ctx<'_>, error: DocumentBindingError) -> engine::Error {
    let message = match error {
        DocumentBindingError::NoDocument => "no document is bound",
        DocumentBindingError::StaleHandle => {
            "DOM node handle belongs to a stale document generation"
        }
        DocumentBindingError::InvalidNode => "invalid DOM node handle",
        DocumentBindingError::WrongNodeKind => "operation is not supported for this node type",
        DocumentBindingError::GenerationExhausted => "document generation counter exhausted",
        DocumentBindingError::ListenerRegistryResetFailed => {
            "click listener registry could not be reset"
        }
        DocumentBindingError::Dom(DomError::TextDataTooLarge) => {
            "text node data exceeds the per-call byte limit"
        }
        DocumentBindingError::Dom(DomError::StringPayloadLimitExceeded) => {
            "DOM string payload exceeds the document limit"
        }
        DocumentBindingError::Dom(DomError::TextInputValueCapacityLimitExceeded) => {
            "text input value buffers exceed the document capacity limit"
        }
        DocumentBindingError::Dom(DomError::InvalidAttributeName) => {
            "attribute name is outside the supported ASCII subset"
        }
        DocumentBindingError::Dom(_) => "DOM mutation was rejected",
    };
    Exception::throw_type(ctx, message)
}

#[cfg(test)]
mod tests {
    use super::{
        DocumentBindingError, DomBinding, MAX_QUERY_SELECTOR_LIST_TERMS, NodeHandle,
        QUERY_SELECTOR_FOCUS, QUERY_SELECTOR_FOCUS_VISIBLE, QUERY_SELECTOR_FOCUS_WITHIN,
        QUERY_SELECTOR_LINK, QUERY_SELECTOR_OPTIONAL, QUERY_SELECTOR_READ_ONLY,
        QUERY_SELECTOR_READ_WRITE, QUERY_SELECTOR_REQUIRED, QUERY_SELECTOR_VISITED,
        QuerySelectorList, query_selector_link,
    };
    use acro_dom::{Attribute, Document, DocumentLimits, DomError, ElementData};

    #[test]
    fn selector_lists_are_bounded_and_keep_quoted_commas_inside_branches() {
        let selectors = QuerySelectorList::parse(r#"[data-label="red,blue"], button.action"#)
            .expect("quoted commas are part of attribute values");
        assert_eq!(selectors.branch_count, 2);
        assert_eq!(selectors.compound_count, 2);
        assert!(QuerySelectorList::parse(",button").is_none());
        assert!(QuerySelectorList::parse("button,").is_none());
        assert!(QuerySelectorList::parse("button,,span").is_none());
        assert!(QuerySelectorList::parse("button, > span").is_none());

        let combinators = QuerySelectorList::parse(" main \t>\n section \r button ")
            .expect("CSS whitespace may surround child and descendant combinators");
        assert_eq!(combinators.compound_count, 3);
        assert!(QuerySelectorList::parse("button >").is_none());
        assert!(QuerySelectorList::parse("> button").is_none());
        assert!(QuerySelectorList::parse("button >> span").is_none());
        assert!(QuerySelectorList::parse("button > > span").is_none());
        assert!(QuerySelectorList::parse("button +").is_none());
        assert!(QuerySelectorList::parse("+ button").is_none());
        assert!(QuerySelectorList::parse("button ++ span").is_none());
        assert!(QuerySelectorList::parse("button + + span").is_none());
        assert!(QuerySelectorList::parse("button > + span").is_none());
        assert!(QuerySelectorList::parse("button ~").is_none());
        assert!(QuerySelectorList::parse("~ button").is_none());
        assert!(QuerySelectorList::parse("button ~~ span").is_none());
        assert!(QuerySelectorList::parse("button ~ ~ span").is_none());
        assert!(QuerySelectorList::parse("button > ~ span").is_none());
        let quoted_combinators = QuerySelectorList::parse(
            r#"[data-label="red > blue + green ~ yellow, orange"] > button[data-note='a + b ~ c']"#,
        )
        .expect("combinator characters, spaces and commas inside quoted values remain data");
        assert_eq!(quoted_combinators.compound_count, 2);
        let adjacent_combinator = QuerySelectorList::parse("main > .before + span")
            .expect("adjacent sibling can compose with a child prefix");
        assert_eq!(adjacent_combinator.compound_count, 3);
        let general_combinator = QuerySelectorList::parse("main > .before ~ span")
            .expect("general sibling can compose with a child prefix");
        assert_eq!(general_combinator.compound_count, 3);
        assert!(
            QuerySelectorList::parse(r#"[data~="token"]"#)
                .is_some_and(|selector| selector.compound_count == 1)
        );
    }

    #[test]
    fn selector_pseudo_classes_are_supported_and_reject_invalid_forms() {
        let structural =
            QuerySelectorList::parse("main > button:FIRST-CHILD, .item:last-child, :only-child")
                .expect(
                    "the bounded structural child pseudo-classes are accepted case-insensitively",
                );
        assert_eq!(structural.compound_count, 4);
        assert!(structural.has_first_child_pseudo_class);
        assert!(structural.has_last_child_pseudo_class);
        let empty =
            QuerySelectorList::parse("div:EMPTY").expect(":empty is accepted case-insensitively");
        assert!(empty.has_empty_pseudo_class);
        assert!(!empty.has_frame_matching_branches());
        let root = QuerySelectorList::parse(":ROOT").expect(":root is accepted case-insensitively");
        assert!(root.has_root_pseudo_class);
        assert!(!root.has_frame_matching_branches());
        let focus =
            QuerySelectorList::parse(":FoCuS").expect(":focus is accepted case-insensitively");
        assert!(focus.has_focus_pseudo_class);
        assert_eq!(
            focus.compounds[0]
                .expect("focus selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_FOCUS,
            QUERY_SELECTOR_FOCUS
        );
        let focus_visible = QuerySelectorList::parse(":FoCuS-ViSiBlE")
            .expect(":focus-visible is accepted case-insensitively");
        assert!(focus_visible.has_focus_visible_pseudo_class);
        assert_eq!(
            focus_visible.compounds[0]
                .expect("focus-visible selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_FOCUS_VISIBLE,
            QUERY_SELECTOR_FOCUS_VISIBLE
        );
        let focus_within = QuerySelectorList::parse(":FoCuS-WiThIn")
            .expect(":focus-within is accepted case-insensitively");
        assert!(focus_within.has_focus_within_pseudo_class);
        assert_eq!(
            focus_within.compounds[0]
                .expect("focus-within selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_FOCUS_WITHIN,
            QUERY_SELECTOR_FOCUS_WITHIN
        );
        let required = QuerySelectorList::parse("input:ReQuIrEd")
            .expect(":required is accepted case-insensitively");
        assert_eq!(
            required.compounds[0]
                .expect("required selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_REQUIRED,
            QUERY_SELECTOR_REQUIRED
        );
        let optional = QuerySelectorList::parse("textarea:OPTIONAL")
            .expect(":optional is accepted case-insensitively");
        assert_eq!(
            optional.compounds[0]
                .expect("optional selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_OPTIONAL,
            QUERY_SELECTOR_OPTIONAL
        );
        let link = QuerySelectorList::parse(":LiNk").expect(":link is accepted case-insensitively");
        assert_eq!(
            link.compounds[0]
                .expect("link selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_LINK,
            QUERY_SELECTOR_LINK
        );
        let visited =
            QuerySelectorList::parse(":ViSiTeD").expect(":visited is accepted case-insensitively");
        assert_eq!(
            visited.compounds[0]
                .expect("visited selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_VISITED,
            QUERY_SELECTOR_VISITED
        );
        let read_only =
            QuerySelectorList::parse(":READ-ONLY").expect(":read-only is case-insensitive");
        assert_eq!(
            read_only.compounds[0]
                .expect("read-only selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_READ_ONLY,
            QUERY_SELECTOR_READ_ONLY
        );
        let read_write =
            QuerySelectorList::parse(":read-WRITE").expect(":read-write is case-insensitive");
        assert_eq!(
            read_write.compounds[0]
                .expect("read-write selector has one compound")
                .pseudo_class_flags
                & QUERY_SELECTOR_READ_WRITE,
            QUERY_SELECTOR_READ_WRITE
        );
        let of_type = QuerySelectorList::parse("p:nth-of-type(odd), P:nth-last-of-type(2)")
            .expect("same-type positional pseudo-classes are case-insensitive");
        assert!(of_type.has_nth_of_type_pseudo_class);
        assert!(of_type.has_nth_last_of_type_pseudo_class);
        assert!(of_type.has_frame_matching_branches());
        let language = QuerySelectorList::parse("button:LANG( en-US ), :lang(日本語)")
            .expect("language selector names and arguments accept the bounded form");
        assert_eq!(language.language_tag_count, 2);
        let empty_adjacent = QuerySelectorList::parse("div:empty + button")
            .expect(":empty composes with the adjacent-sibling matcher");
        assert!(empty_adjacent.has_adjacent_sibling_branches);
        assert!(!empty_adjacent.has_frame_matching_branches());
        for invalid in [
            ":",
            "::first-child",
            ":first-child()",
            ":empty()",
            ":emptying",
            "::root",
            ":root()",
            ":rooting",
            ":focus()",
            ":required()",
            ":optional(value)",
            ":requireding",
            ":link()",
            ":linking",
            ":visited()",
            ":visiteding",
            ":read-only()",
            ":read-write(value)",
            ":readwrite",
            ":any-link",
            ":nth-of-type",
            ":nth-of-type()",
            ":nth-last-of-type(1n+)",
            ":nth-last-of-type(9223372036854775808)",
            ":first-of-type()",
            ":last-of-type()",
            ":only-of-type()",
            ":lang",
            ":lang()",
            ":lang('en')",
            ":lang(\"en\")",
            ":lang(2en)",
            ":lang(-)",
            ":lang(--en)",
            ":lang(en US)",
            ":lang(en,fr)",
            r":lang(en\-US)",
            ":lang(\u{0080})",
            ":lang(en)tail",
            ":last-childish",
            "button::only-child",
            "::link",
        ] {
            assert!(
                QuerySelectorList::parse(invalid).is_none(),
                "unsupported or malformed pseudo-class {invalid:?} is rejected"
            );
        }
    }

    #[test]
    fn selector_parser_enforces_term_branch_and_compound_limits() {
        let exact_pseudo_term_limit = ":first-child".repeat(MAX_QUERY_SELECTOR_LIST_TERMS);
        assert!(QuerySelectorList::parse(&exact_pseudo_term_limit).is_some());
        let exact_empty_term_limit = ":empty".repeat(MAX_QUERY_SELECTOR_LIST_TERMS);
        assert!(QuerySelectorList::parse(&exact_empty_term_limit).is_some());
        let exact_root_term_limit = ":root".repeat(MAX_QUERY_SELECTOR_LIST_TERMS);
        assert!(QuerySelectorList::parse(&exact_root_term_limit).is_some());
        let exact_link_term_limit = ":link".repeat(MAX_QUERY_SELECTOR_LIST_TERMS);
        assert!(QuerySelectorList::parse(&exact_link_term_limit).is_some());
        let over_link_term_limit = ":link".repeat(MAX_QUERY_SELECTOR_LIST_TERMS + 1);
        assert!(QuerySelectorList::parse(&over_link_term_limit).is_none());
        let exact_required_optional_term_limit = format!(
            "{}{}",
            ":required".repeat(MAX_QUERY_SELECTOR_LIST_TERMS / 2),
            ":root".repeat(MAX_QUERY_SELECTOR_LIST_TERMS / 2)
        );
        assert!(QuerySelectorList::parse(&exact_required_optional_term_limit).is_some());
        let over_required_optional_term_limit =
            format!("{exact_required_optional_term_limit}:optional");
        assert!(QuerySelectorList::parse(&over_required_optional_term_limit).is_none());
        let exact_of_type_term_limit = ":nth-of-type(1)".repeat(MAX_QUERY_SELECTOR_LIST_TERMS);
        assert!(QuerySelectorList::parse(&exact_of_type_term_limit).is_some());
        let exact_language_term_limit = ":lang(a)".repeat(MAX_QUERY_SELECTOR_LIST_TERMS);
        assert!(QuerySelectorList::parse(&exact_language_term_limit).is_some());
        let over_language_term_limit = ":lang(a)".repeat(MAX_QUERY_SELECTOR_LIST_TERMS + 1);
        assert!(QuerySelectorList::parse(&over_language_term_limit).is_none());
        let over_pseudo_term_limit = ":first-child".repeat(MAX_QUERY_SELECTOR_LIST_TERMS + 1);
        assert!(QuerySelectorList::parse(&over_pseudo_term_limit).is_none());
        let over_of_type_term_limit =
            ":nth-last-of-type(1)".repeat(MAX_QUERY_SELECTOR_LIST_TERMS + 1);
        assert!(QuerySelectorList::parse(&over_of_type_term_limit).is_none());

        let four_compounds = QuerySelectorList::parse("a b > c d")
            .expect("four compounds are accepted in one branch");
        assert_eq!(four_compounds.compound_count, 4);
        assert!(QuerySelectorList::parse("a b c d e").is_none());
        let sixteen_compounds = std::iter::repeat_n("a b > c d", 4)
            .collect::<Vec<_>>()
            .join(",");
        assert!(QuerySelectorList::parse(&sixteen_compounds).is_some());
        let over_compounds = std::iter::repeat_n("a b > c d", 5)
            .collect::<Vec<_>>()
            .join(",");
        assert!(QuerySelectorList::parse(&over_compounds).is_none());

        let eight_branches = std::iter::repeat_n("button", 8)
            .collect::<Vec<_>>()
            .join(",");
        assert!(QuerySelectorList::parse(&eight_branches).is_some());
        let nine_branches = std::iter::repeat_n("button", 9)
            .collect::<Vec<_>>()
            .join(",");
        assert!(QuerySelectorList::parse(&nine_branches).is_none());

        let id_terms = "#shared".repeat(32);
        let exact_term_limit = [id_terms.as_str(); 4].join(",");
        assert!(QuerySelectorList::parse(&exact_term_limit).is_some());
        let over_term_limit = [id_terms.as_str(); 5].join(",");
        assert!(QuerySelectorList::parse(&over_term_limit).is_none());
        assert!(std::mem::size_of::<QuerySelectorList<'static>>() <= 64 * 1024);
    }

    #[test]
    fn not_selector_arguments_are_simple_bounded_and_quote_aware() {
        let multiple = QuerySelectorList::parse(
            r#"button.action:not(#skip):not([data-label="left, (middle)"])"#,
        )
        .expect(":not() accepts independent simple-selector arguments with quoted punctuation");
        assert_eq!(multiple.compound_count, 1);
        let functional = QuerySelectorList::parse(
            ":not(:lang(en)), :not(:nth-child(2n + 1)), :not(:nth-last-of-type(2))",
        )
        .expect(":not() accepts supported functional pseudo-classes");
        assert!(functional.has_nth_child_pseudo_class);
        assert!(functional.has_nth_last_of_type_pseudo_class);
        assert!(functional.has_frame_matching_branches());
        for invalid in [
            ":not()",
            ":not(.a.b)",
            ":not(div.foo)",
            ":not(#one#two)",
            ":not([data-x], [data-y])",
            ":not(div > span)",
            ":not(::before)",
            ":not(:not(.nested))",
            ":not(.open",
            ":not(.closed))",
        ] {
            assert!(
                QuerySelectorList::parse(invalid).is_none(),
                "unsupported or malformed negation argument {invalid:?} is rejected"
            );
        }
        assert!(QuerySelectorList::parse(&":not(:empty)".repeat(64)).is_some());
        assert!(QuerySelectorList::parse(&":not(:empty)".repeat(65)).is_none());
        assert!(QuerySelectorList::parse(&":not(.class)".repeat(32)).is_some());
        assert!(QuerySelectorList::parse(&":not(.class)".repeat(33)).is_none());
        assert!(QuerySelectorList::parse(&":not(#id)".repeat(32)).is_some());
        assert!(QuerySelectorList::parse(&":not(#id)".repeat(33)).is_none());
        assert!(QuerySelectorList::parse(&":not([data])".repeat(32)).is_some());
        assert!(QuerySelectorList::parse(&":not([data])".repeat(33)).is_none());
    }

    #[test]
    fn link_matcher_uses_ascii_insensitive_html_names_and_href_presence() {
        let anchor = ElementData {
            tag_name: "A".into(),
            attributes: vec![Attribute::new("HREF", "")],
        };
        let area = ElementData {
            tag_name: "AREA".into(),
            attributes: vec![Attribute::new("href", "map")],
        };
        let anchor_without_href = ElementData {
            tag_name: "a".into(),
            attributes: vec![],
        };
        let unrelated_with_href = ElementData {
            tag_name: "div".into(),
            attributes: vec![Attribute::new("href", "target")],
        };

        assert!(query_selector_link(&anchor));
        assert!(query_selector_link(&area));
        assert!(!query_selector_link(&anchor_without_href));
        assert!(!query_selector_link(&unrelated_with_href));
    }

    fn document_with_text(text: &str) -> (DomBinding, NodeHandle, NodeHandle) {
        let mut document = Document::new();
        let element = document
            .create_element("div", vec![Attribute::new("id", "status")])
            .expect("element is within default limits");
        let text_node = document
            .create_text(text)
            .expect("text is within default limits");
        document
            .append_child(document.root(), element)
            .expect("element is detached");
        document
            .append_child(element, text_node)
            .expect("text is detached");
        let mut binding = DomBinding::new().expect("runtime identity is available");
        binding.bind_document(document).expect("generation starts");
        let element_handle = binding
            .lookup_element_by_id("status")
            .expect("lookup works")
            .expect("element exists");
        let child = binding
            .first_child(element_handle)
            .expect("child lookup works")
            .expect("text exists");
        (binding, element_handle, child)
    }

    fn root_handle(binding: &DomBinding) -> NodeHandle {
        NodeHandle {
            generation: binding.generation().expect("document is bound"),
            node_id: binding
                .with_document(Document::root)
                .expect("document is bound"),
            _owner_thread_bound: std::marker::PhantomData,
        }
    }

    #[test]
    fn tree_reads_are_copied_and_text_updates_use_document_limits() {
        let (mut binding, element, text) = document_with_text("Ready");
        assert_eq!(binding.read_text_content(element), Ok(Some("Ready".into())));
        assert_eq!(binding.read_text_content(text), Ok(Some("Ready".into())));
        assert_eq!(binding.set_text_node_data(text, "Working"), Ok(()));
        assert_eq!(
            binding.read_text_content(element),
            Ok(Some("Working".into()))
        );
        assert_eq!(binding.set_text_node_data(text, "Working"), Ok(()));
        assert_eq!(binding.with_document(|doc| doc.mutation_revision()), Ok(5));
    }

    #[test]
    fn document_text_content_is_null_and_ignores_writes() {
        let (mut binding, _, _) = document_with_text("Ready");
        let root = root_handle(&binding);
        let revision = binding
            .with_document(|document| document.mutation_revision())
            .unwrap();

        assert_eq!(binding.read_text_content(root), Ok(None));
        assert_eq!(binding.set_text_content(root, "ignored"), Ok(()));
        assert_eq!(binding.read_text_content(root), Ok(None));
        assert_eq!(
            binding.with_document(|document| document.mutation_revision()),
            Ok(revision)
        );
    }

    #[test]
    fn element_text_content_replaces_children_and_preserves_detached_subtrees() {
        let (mut binding, element, old_text) = document_with_text("Ready");
        let old_nested = binding
            .with_document_mut(|document| {
                let nested = document.create_element("span", Vec::new())?;
                let nested_text = document.create_text("nested")?;
                document.append_child(nested, nested_text)?;
                document.append_child(element.node_id, nested)?;
                Ok::<_, DomError>(nested)
            })
            .unwrap()
            .unwrap();
        let revision = binding
            .with_document(|document| document.mutation_revision())
            .unwrap();

        assert_eq!(binding.set_text_content(element, "Replacement"), Ok(()));
        let replacement = binding.first_child(element).unwrap().unwrap();
        assert_ne!(replacement.node_id, old_text.node_id);
        assert_eq!(
            binding.read_text_content(element),
            Ok(Some("Replacement".into()))
        );
        assert_eq!(
            binding.read_text_content(old_text),
            Ok(Some("Ready".into()))
        );
        assert_eq!(
            binding.with_document(|document| {
                let old_text_node = document.node(old_text.node_id).unwrap();
                let old_nested_node = document.node(old_nested).unwrap();
                (
                    old_text_node.parent(),
                    old_nested_node.parent(),
                    old_nested_node.first_child().is_some(),
                )
            }),
            Ok((None, None, true))
        );
        assert_eq!(
            binding.with_document(|document| document.mutation_revision()),
            Ok(revision + 3),
            "replacement creates one Text node, detaches existing children, then attaches it"
        );

        let revision = binding
            .with_document(|document| document.mutation_revision())
            .unwrap();
        assert_eq!(binding.set_text_content(element, ""), Ok(()));
        assert_eq!(binding.first_child(element), Ok(None));
        assert_eq!(
            binding.with_document(|document| document.mutation_revision()),
            Ok(revision + 1)
        );
        assert_eq!(binding.set_text_content(element, ""), Ok(()));
        assert_eq!(
            binding.with_document(|document| document.mutation_revision()),
            Ok(revision + 1),
            "replacing empty content with empty content is a no-op"
        );
    }

    #[test]
    fn lookup_and_text_content_follow_tree_order_with_nested_nodes() {
        let mut document = Document::new();
        let outer = document
            .create_element("div", vec![Attribute::new("id", "target")])
            .unwrap();
        let inner = document
            .create_element("span", vec![Attribute::new("id", "target")])
            .unwrap();
        let first_text = document.create_text("A").unwrap();
        let second_text = document.create_text("B").unwrap();
        document.append_child(document.root(), outer).unwrap();
        document.append_child(outer, inner).unwrap();
        document.append_child(inner, first_text).unwrap();
        document.append_child(outer, second_text).unwrap();

        let mut binding = DomBinding::new().unwrap();
        binding.bind_document(document).unwrap();
        let outer = binding.lookup_element_by_id("target").unwrap().unwrap();
        let inner = binding.first_child(outer).unwrap().unwrap();
        let first_text = binding.first_child(inner).unwrap().unwrap();
        let second_text = binding.next_sibling(inner).unwrap().unwrap();

        assert_eq!(binding.read_text_content(outer), Ok(Some("AB".into())));
        assert_eq!(binding.read_text_content(inner), Ok(Some("A".into())));
        assert_eq!(binding.read_text_content(first_text), Ok(Some("A".into())));
        assert_eq!(binding.read_text_content(second_text), Ok(Some("B".into())));
    }

    #[test]
    fn unknown_and_wrong_kind_nodes_are_rejected() {
        let (mut binding, element, text) = document_with_text("Ready");
        assert_eq!(binding.lookup_element_by_id("missing"), Ok(None));
        assert_eq!(
            binding.set_text_node_data(element, "invalid"),
            Err(DocumentBindingError::WrongNodeKind)
        );
        assert_eq!(binding.set_text_node_data(text, "Done"), Ok(()));
    }

    #[test]
    fn replacing_document_rejects_old_generation_handles() {
        let (mut binding, element, text) = document_with_text("Ready");
        let previous = binding.generation().expect("document is bound");
        let mut replacement = Document::new();
        replacement
            .create_text("new")
            .expect("text is within default limits");
        let next = binding
            .bind_document(replacement)
            .expect("next generation fits");
        assert_ne!(previous, next);
        assert_eq!(
            binding.read_text_content(element),
            Err(DocumentBindingError::StaleHandle)
        );
        assert_eq!(
            binding.set_text_node_data(text, "stale"),
            Err(DocumentBindingError::StaleHandle)
        );
    }

    #[test]
    fn runtime_and_document_identity_reject_cross_binding_handles() {
        let (binding, _, text) = document_with_text("Ready");
        let mut other = DomBinding::new().expect("runtime identity is available");
        other
            .bind_document(Document::new())
            .expect("generation starts");
        assert_eq!(
            other.read_text_content(text),
            Err(DocumentBindingError::StaleHandle)
        );
        drop(binding);
    }

    #[test]
    fn per_call_and_aggregate_text_limits_leave_document_unchanged() {
        let limits = DocumentLimits {
            max_nodes: 3,
            max_attributes: 1,
            max_string_payload_bytes: 12,
        };
        let mut document = Document::with_limits(limits).expect("limits fit maxima");
        let element = document
            .create_element("div", vec![Attribute::new("id", "x")])
            .expect("element uses six bytes");
        let text = document.create_text("abc").expect("payload totals nine");
        document
            .append_child(document.root(), element)
            .expect("append succeeds");
        document
            .append_child(element, text)
            .expect("append succeeds");
        let mut binding = DomBinding::new().expect("runtime identity is available");
        binding.bind_document(document).expect("generation starts");
        let handle = binding
            .first_child(binding.lookup_element_by_id("x").unwrap().unwrap())
            .unwrap()
            .unwrap();
        let revision = binding
            .with_document(|doc| doc.mutation_revision())
            .unwrap();
        assert_eq!(
            binding.set_text_node_data(handle, "1234567"),
            Err(DocumentBindingError::Dom(
                DomError::StringPayloadLimitExceeded
            ))
        );
        assert_eq!(
            binding.set_text_node_data(handle, &"x".repeat(1024 * 1024 + 1)),
            Err(DocumentBindingError::Dom(DomError::TextDataTooLarge))
        );
        let element = binding
            .lookup_element_by_id("x")
            .unwrap()
            .expect("element exists");
        assert_eq!(
            binding.set_text_content(element, "replacement"),
            Err(DocumentBindingError::Dom(DomError::NodeLimitExceeded)),
            "replacement allocates one new text node while the detached subtree remains in the arena"
        );
        assert_eq!(binding.read_text_content(handle), Ok(Some("abc".into())));
        assert_eq!(
            binding.with_document(|doc| doc.mutation_revision()),
            Ok(revision)
        );
    }

    #[test]
    fn text_content_replacement_respects_aggregate_payload_budget_atomically() {
        let limits = DocumentLimits {
            max_nodes: 4,
            max_attributes: 1,
            max_string_payload_bytes: 11,
        };
        let mut document = Document::with_limits(limits).expect("limits fit maxima");
        let element = document
            .create_element("div", vec![Attribute::new("id", "x")])
            .expect("element uses six bytes");
        let text = document.create_text("abc").expect("payload totals nine");
        document.append_child(document.root(), element).unwrap();
        document.append_child(element, text).unwrap();
        let mut binding = DomBinding::new().unwrap();
        binding.bind_document(document).unwrap();
        let element = binding.lookup_element_by_id("x").unwrap().unwrap();
        let text = binding.first_child(element).unwrap().unwrap();
        let revision = binding
            .with_document(|document| document.mutation_revision())
            .unwrap();

        assert_eq!(
            binding.set_text_content(element, "new"),
            Err(DocumentBindingError::Dom(
                DomError::StringPayloadLimitExceeded
            ))
        );
        assert_eq!(binding.read_text_content(element), Ok(Some("abc".into())));
        assert_eq!(binding.read_text_content(text), Ok(Some("abc".into())));
        assert_eq!(
            binding.with_document(|document| document.mutation_revision()),
            Ok(revision)
        );
    }
}
