#![forbid(unsafe_code)]
//! Compact, document-owned DOM storage.

mod text_input_render;

use acro_foundation::NodeId;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// Maximum UTF-8 payload accepted by one text-node replacement.
pub const MAX_TEXT_NODE_DATA_BYTES: usize = 1024 * 1024;
/// Default maximum number of nodes, including the document root and detached nodes.
pub const DEFAULT_MAX_DOCUMENT_NODES: usize = 65_536;
/// Default maximum total number of element attributes in one document.
pub const DEFAULT_MAX_DOCUMENT_ATTRIBUTES: usize = 65_536;
/// Default maximum UTF-8 bytes owned by DOM tag names, attributes, text and dirty text-input values.
pub const DEFAULT_MAX_DOCUMENT_STRING_BYTES: usize = 8 * 1024 * 1024;

const CHECKEDNESS_STATES_PER_BYTE: usize = 4;
const INPUT_INDETERMINATE_STATES_PER_BYTE: usize = 8;
const SELECT_SELECTED_OPTION_CLEAN: u32 = 0;
const SELECT_SELECTED_OPTION_DIRTY_NONE: u32 = u32::MAX;
const CHECKEDNESS_CLEAN: u8 = 0;
const CHECKEDNESS_DIRTY_UNCHECKED: u8 = 1;
const CHECKEDNESS_DIRTY_CHECKED: u8 = 2;
const CHECKEDNESS_CLEAN_UNCHECKED: u8 = 3;
const CHECKEDNESS_STATE_MASK: u8 = 0b11;

/// Logical ownership limits for one document, each at or below its default maximum.
///
/// These limits exclude allocator metadata, vector spare capacity and process memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentLimits {
    /// Maximum number of arena nodes, including the document root and detached nodes.
    pub max_nodes: usize,
    /// Maximum total number of attributes across all element nodes.
    pub max_attributes: usize,
    /// Maximum UTF-8 bytes across tag names, attribute names/values, text data and dirty input values.
    pub max_string_payload_bytes: usize,
}

impl Default for DocumentLimits {
    fn default() -> Self {
        Self {
            max_nodes: DEFAULT_MAX_DOCUMENT_NODES,
            max_attributes: DEFAULT_MAX_DOCUMENT_ATTRIBUTES,
            max_string_payload_bytes: DEFAULT_MAX_DOCUMENT_STRING_BYTES,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: Box<str>,
    pub value: Arc<str>,
}

impl Attribute {
    #[must_use]
    pub fn new(name: impl Into<Box<str>>, value: impl Into<Arc<str>>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElementData {
    pub tag_name: Box<str>,
    pub attributes: Vec<Attribute>,
}

impl ElementData {
    /// Returns whether the HTML `required` attribute applies to this supported control.
    #[must_use]
    pub fn required_attribute_applies(&self) -> bool {
        if self.tag_name.eq_ignore_ascii_case("input") {
            let input_type = self
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
                .map_or("text", |attribute| attribute.value.as_ref());
            return ![
                "hidden", "range", "color", "submit", "image", "reset", "button",
            ]
            .iter()
            .any(|input_type_without_required| {
                input_type.eq_ignore_ascii_case(input_type_without_required)
            });
        }

        self.tag_name.eq_ignore_ascii_case("select")
            || self.tag_name.eq_ignore_ascii_case("textarea")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Document,
    Element(ElementData),
    Text(Arc<str>),
}

#[derive(Clone, Debug)]
pub struct Node {
    kind: NodeKind,
    parent: Option<NodeId>,
    first_child: Option<NodeId>,
    last_child: Option<NodeId>,
    previous_sibling: Option<NodeId>,
    next_sibling: Option<NodeId>,
    has_textarea_ancestor: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextInputSelectionDirection {
    #[default]
    None,
    Forward,
    Backward,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TextInputCaretState {
    offset: Option<u32>,
    selection_anchor: Option<u32>,
    preferred_vertical_column: Option<u32>,
    preferred_vertical_x_bits: Option<u32>,
    textarea_scroll_top_visual_line: Option<f32>,
    selection_direction: TextInputSelectionDirection,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct RadioGroupScope {
    tree_root: NodeId,
    form_owner: Option<NodeId>,
}

#[derive(Clone, Debug)]
struct RadioGroupIndexKey {
    scope: RadioGroupScope,
    name: Box<str>,
}

#[derive(Clone, Debug)]
struct RadioIndex {
    node_ids: Vec<NodeId>,
    checked_groups: HashMap<RadioGroupScope, HashMap<Box<str>, NodeId>>,
    form_owner_references: HashMap<Box<str>, FormOwnerReference>,
    explicit_form_radios: HashSet<NodeId>,
    form_owner_index_valid: bool,
}

fn insert_radio_group_name(
    groups: &mut HashMap<RadioGroupScope, HashSet<Box<str>>>,
    scope: RadioGroupScope,
    name: &str,
) -> bool {
    let names = groups.entry(scope).or_default();
    if names.contains(name) {
        false
    } else {
        names.insert(name.into())
    }
}

#[derive(Clone, Copy)]
enum PendingFormResetKind<'a> {
    TextInputValue,
    TextareaValue,
    Checkbox,
    Radio {
        default_checked: bool,
        group: Option<(RadioGroupScope, &'a str)>,
    },
}

#[derive(Clone, Copy)]
struct PendingFormResetControl<'a> {
    node: NodeId,
    kind: PendingFormResetKind<'a>,
}

#[derive(Clone, Copy)]
enum FormResetKind {
    TextInputValue,
    TextareaValue,
    Checkbox { state: u8 },
    Radio { state: u8, checked: bool },
}

#[derive(Clone, Copy)]
struct FormResetControl {
    node: NodeId,
    kind: FormResetKind,
}

#[derive(Clone, Copy, Default)]
struct FormSubmissionContext {
    nearest_form: Option<NodeId>,
    in_datalist: bool,
    disabled_by_fieldset: bool,
    is_disabled_fieldset: bool,
    first_legend: Option<NodeId>,
}

/// Tree-ordered successful string entries for a form submission.
pub struct FormSubmissionEntries<'a> {
    document: &'a Document,
    submitter: Option<NodeId>,
    form: NodeId,
    tree_root: NodeId,
    current: Option<NodeId>,
    contexts: Vec<FormSubmissionContext>,
    form_id: Option<&'a str>,
    form_id_is_first_match: bool,
}

/// The bounded implicit-submission state for a supported connected text input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImplicitSubmissionInfo {
    /// The form has a first submit button in tree order.
    DefaultButton { form: NodeId, button: NodeId },
    /// The form has no submit button. The count is saturated at two.
    NoSubmitButton { form: NodeId, blocking_fields: u8 },
}

impl ImplicitSubmissionInfo {
    /// Returns the current form owner.
    #[must_use]
    pub const fn form(self) -> NodeId {
        match self {
            Self::DefaultButton { form, .. } | Self::NoSubmitButton { form, .. } => form,
        }
    }

    /// Returns the first submit button, or `None` when the form has no submit button.
    #[must_use]
    pub const fn default_button(self) -> Option<NodeId> {
        match self {
            Self::DefaultButton { button, .. } => Some(button),
            Self::NoSubmitButton { .. } => None,
        }
    }

    /// Returns whether more than one input field blocks implicit submission.
    #[must_use]
    pub const fn has_multiple_blocking_fields(self) -> bool {
        matches!(
            self,
            Self::NoSubmitButton {
                blocking_fields: 2..,
                ..
            }
        )
    }
}

#[derive(Clone, Debug, Default)]
struct TextareaValueRevisions {
    values: HashMap<NodeId, u64>,
}

#[derive(Clone, Debug, Default)]
struct SelectSelectedOptions(Vec<u32>);

impl Default for RadioIndex {
    fn default() -> Self {
        Self {
            node_ids: Vec::new(),
            checked_groups: HashMap::new(),
            form_owner_references: HashMap::new(),
            explicit_form_radios: HashSet::new(),
            form_owner_index_valid: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct FormOwnerReference {
    count: usize,
    first_candidate: Option<NodeId>,
}

impl Node {
    #[must_use]
    pub fn kind(&self) -> &NodeKind {
        &self.kind
    }

    #[must_use]
    pub const fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    #[must_use]
    pub const fn first_child(&self) -> Option<NodeId> {
        self.first_child
    }

    #[must_use]
    pub const fn last_child(&self) -> Option<NodeId> {
        self.last_child
    }

    #[must_use]
    pub const fn previous_sibling(&self) -> Option<NodeId> {
        self.previous_sibling
    }

    #[must_use]
    pub const fn next_sibling(&self) -> Option<NodeId> {
        self.next_sibling
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomError {
    NodeCapacityExceeded,
    InvalidLimits,
    NodeLimitExceeded,
    AttributeLimitExceeded,
    StringPayloadLimitExceeded,
    InvalidAttributeName,
    MutationRevisionExhausted,
    FormResetCapacityExceeded,
    FormSubmissionCapacityExceeded,
    TextInputValueCapacityLimitExceeded,
    InvalidTextInputCaretOffset,
    AlreadyParented,
    InvalidParent,
    NotFoundChild,
    InvalidNode,
    TextDataTooLarge,
}

/// Grapheme-aware movement for a supported text control's insertion caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextInputCaretMove {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Node>,
    radio_index: Option<Box<RadioIndex>>,
    checkedness_states: Vec<u8>,
    input_indeterminate_states: Vec<u8>,
    select_selected_options: Option<Box<SelectSelectedOptions>>,
    text_input_values: Vec<Option<String>>,
    text_input_caret_states: Vec<TextInputCaretState>,
    textarea_value_revisions: Option<Box<TextareaValueRevisions>>,
    text_input_value_buffer_capacity_bytes: usize,
    limits: DocumentLimits,
    attribute_count: usize,
    string_payload_bytes: usize,
    mutation_revision: u64,
}

/// Reversible pre-activation checkedness and indeterminateness for one checkbox click.
///
/// The token is consumed by [`Document::cancel_checkbox_activation`] when activation is
/// canceled. Do not publish a document snapshot while the token is live.
#[must_use]
pub struct CheckboxActivation {
    node: NodeId,
    previous_checkedness: bool,
    previous_indeterminate: bool,
    revision_before_activation: u64,
}

/// Reversible pre-activation state for one radio click.
///
/// The token retains the target's prior checkedness, indeterminateness, and group selection so
/// canceled activation can follow the input's current-type branch after click listeners run.
#[must_use]
pub struct RadioActivation {
    node: NodeId,
    previous_checked: Option<NodeId>,
    previous_target_checkedness: bool,
    previous_target_indeterminate: bool,
    revision_before_activation: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DomMemoryStats {
    pub node_count: usize,
    pub node_buffer_capacity_bytes: usize,
    pub radio_node_index_buffer_capacity_bytes: usize,
    pub radio_form_owner_index_buffer_capacity_bytes: usize,
    pub radio_form_owner_index_key_bytes: usize,
    pub checked_radio_group_index_buffer_capacity_bytes: usize,
    pub checked_radio_group_index_key_bytes: usize,
    pub checkedness_state_bytes: usize,
    pub checkedness_state_buffer_capacity_bytes: usize,
    pub input_indeterminate_state_bytes: usize,
    pub input_indeterminate_state_buffer_capacity_bytes: usize,
    pub select_selected_option_state_bytes: usize,
    /// Bytes for the boxed select sidecar, including its vector header and element capacity.
    pub select_selected_option_state_buffer_capacity_bytes: usize,
    pub text_input_value_state_bytes: usize,
    pub text_input_value_state_buffer_capacity_bytes: usize,
    pub text_input_caret_state_bytes: usize,
    pub text_input_caret_state_buffer_capacity_bytes: usize,
    pub text_input_selection_state_bytes: usize,
    pub text_input_selection_state_buffer_capacity_bytes: usize,
    pub text_input_vertical_navigation_state_bytes: usize,
    pub text_input_vertical_navigation_state_buffer_capacity_bytes: usize,
    pub textarea_scroll_state_bytes: usize,
    pub textarea_scroll_state_buffer_capacity_bytes: usize,
    pub textarea_value_revision_count: usize,
    pub textarea_value_revision_buffer_capacity_bytes: usize,
    /// Dirty text-input string bytes, also included in `string_payload_bytes`.
    pub text_input_value_payload_bytes: usize,
    /// Allocated capacities of dirty input value strings.
    pub text_input_value_buffer_capacity_bytes: usize,
    pub attribute_count: usize,
    pub attribute_buffer_capacity_bytes: usize,
    pub string_payload_bytes: usize,
}

impl DomMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.node_buffer_capacity_bytes
            .saturating_add(self.radio_node_index_buffer_capacity_bytes)
            .saturating_add(self.radio_form_owner_index_buffer_capacity_bytes)
            .saturating_add(self.radio_form_owner_index_key_bytes)
            .saturating_add(self.checked_radio_group_index_buffer_capacity_bytes)
            .saturating_add(self.checked_radio_group_index_key_bytes)
            .saturating_add(self.checkedness_state_buffer_capacity_bytes)
            .saturating_add(self.input_indeterminate_state_buffer_capacity_bytes)
            .saturating_add(self.select_selected_option_state_buffer_capacity_bytes)
            .saturating_add(self.text_input_value_state_buffer_capacity_bytes)
            .saturating_add(self.text_input_caret_state_buffer_capacity_bytes)
            .saturating_add(self.text_input_selection_state_buffer_capacity_bytes)
            .saturating_add(self.text_input_vertical_navigation_state_buffer_capacity_bytes)
            .saturating_add(self.textarea_scroll_state_buffer_capacity_bytes)
            .saturating_add(self.textarea_value_revision_buffer_capacity_bytes)
            .saturating_add(self.text_input_value_buffer_capacity_bytes)
            .saturating_add(self.attribute_buffer_capacity_bytes)
            .saturating_add(
                self.string_payload_bytes
                    .saturating_sub(self.text_input_value_payload_bytes),
            )
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    #[must_use]
    pub fn new() -> Self {
        Self::with_limits(DocumentLimits::default()).expect("default document limits are valid")
    }

    /// Creates a document with caller-selected logical ownership limits.
    ///
    /// `max_nodes` must allow the document root, and no limit may exceed its default maximum.
    /// The limits do not bound allocator or process memory; see [`DocumentLimits`].
    pub fn with_limits(limits: DocumentLimits) -> Result<Self, DomError> {
        if limits.max_nodes == 0
            || limits.max_nodes > DEFAULT_MAX_DOCUMENT_NODES
            || limits.max_attributes > DEFAULT_MAX_DOCUMENT_ATTRIBUTES
            || limits.max_string_payload_bytes > DEFAULT_MAX_DOCUMENT_STRING_BYTES
        {
            return Err(DomError::InvalidLimits);
        }
        Ok(Self {
            nodes: vec![Node {
                kind: NodeKind::Document,
                parent: None,
                first_child: None,
                last_child: None,
                previous_sibling: None,
                next_sibling: None,
                has_textarea_ancestor: false,
            }],
            radio_index: None,
            checkedness_states: Vec::new(),
            input_indeterminate_states: Vec::new(),
            select_selected_options: None,
            text_input_values: Vec::new(),
            text_input_caret_states: Vec::new(),
            textarea_value_revisions: None,
            text_input_value_buffer_capacity_bytes: 0,
            limits,
            attribute_count: 0,
            string_payload_bytes: 0,
            mutation_revision: 0,
        })
    }

    /// Returns the logical ownership limits in effect for this document.
    #[must_use]
    pub const fn limits(&self) -> DocumentLimits {
        self.limits
    }

    #[must_use]
    pub const fn root(&self) -> NodeId {
        match NodeId::from_index(0) {
            Some(root) => root,
            None => panic!("zero always fits in NodeId"),
        }
    }

    /// Returns the revision of effective document-owned mutations.
    #[must_use]
    pub const fn mutation_revision(&self) -> u64 {
        self.mutation_revision
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn memory_stats(&self) -> DomMemoryStats {
        let mut stats = DomMemoryStats {
            node_count: self.nodes.len(),
            node_buffer_capacity_bytes: self.nodes.capacity() * std::mem::size_of::<Node>(),
            radio_node_index_buffer_capacity_bytes: self.radio_index.as_ref().map_or(0, |index| {
                index
                    .node_ids
                    .capacity()
                    .saturating_mul(std::mem::size_of::<NodeId>())
            }),
            radio_form_owner_index_buffer_capacity_bytes: self.radio_index.as_ref().map_or(
                0,
                |index| {
                    index
                        .form_owner_references
                        .capacity()
                        .saturating_mul(std::mem::size_of::<(Box<str>, FormOwnerReference)>())
                        .saturating_add(
                            index
                                .explicit_form_radios
                                .capacity()
                                .saturating_mul(std::mem::size_of::<NodeId>()),
                        )
                },
            ),
            checked_radio_group_index_buffer_capacity_bytes: self.radio_index.as_ref().map_or(
                0,
                |index| {
                    std::mem::size_of::<RadioIndex>().saturating_add(
                        index
                            .checked_groups
                            .capacity()
                            .saturating_mul(std::mem::size_of::<(
                                RadioGroupScope,
                                HashMap<Box<str>, NodeId>,
                            )>()),
                    )
                },
            ),
            checkedness_state_bytes: self.checkedness_states.len(),
            checkedness_state_buffer_capacity_bytes: self.checkedness_states.capacity(),
            input_indeterminate_state_bytes: self.input_indeterminate_states.len(),
            input_indeterminate_state_buffer_capacity_bytes: self
                .input_indeterminate_states
                .capacity(),
            select_selected_option_state_bytes: self
                .select_selected_options
                .as_ref()
                .map_or(0, |state| {
                    state.0.len().saturating_mul(std::mem::size_of::<u32>())
                }),
            select_selected_option_state_buffer_capacity_bytes: self
                .select_selected_options
                .as_ref()
                .map_or(0, |state| {
                    std::mem::size_of::<SelectSelectedOptions>().saturating_add(
                        state
                            .0
                            .capacity()
                            .saturating_mul(std::mem::size_of::<u32>()),
                    )
                }),
            text_input_value_state_bytes: self
                .text_input_values
                .len()
                .saturating_mul(std::mem::size_of::<Option<String>>()),
            text_input_value_state_buffer_capacity_bytes: self
                .text_input_values
                .capacity()
                .saturating_mul(std::mem::size_of::<Option<String>>()),
            text_input_caret_state_bytes: self
                .text_input_caret_states
                .len()
                .saturating_mul(std::mem::size_of::<Option<u32>>()),
            text_input_caret_state_buffer_capacity_bytes: self
                .text_input_caret_states
                .capacity()
                .saturating_mul(std::mem::size_of::<Option<u32>>()),
            text_input_selection_state_bytes: self.text_input_caret_states.len().saturating_mul(
                std::mem::size_of::<TextInputCaretState>()
                    .saturating_sub(std::mem::size_of::<Option<u32>>() * 3),
            ),
            text_input_selection_state_buffer_capacity_bytes: self
                .text_input_caret_states
                .capacity()
                .saturating_mul(
                    std::mem::size_of::<TextInputCaretState>()
                        .saturating_sub(std::mem::size_of::<Option<u32>>() * 3),
                ),
            text_input_vertical_navigation_state_bytes: self
                .text_input_caret_states
                .len()
                .saturating_mul(std::mem::size_of::<Option<u32>>()),
            text_input_vertical_navigation_state_buffer_capacity_bytes: self
                .text_input_caret_states
                .capacity()
                .saturating_mul(std::mem::size_of::<Option<u32>>()),
            textarea_scroll_state_bytes: self
                .text_input_caret_states
                .len()
                .saturating_mul(std::mem::size_of::<Option<u32>>()),
            textarea_scroll_state_buffer_capacity_bytes: self
                .text_input_caret_states
                .capacity()
                .saturating_mul(std::mem::size_of::<Option<u32>>()),
            textarea_value_revision_count: self
                .textarea_value_revisions
                .as_ref()
                .map_or(0, |revisions| revisions.values.len()),
            textarea_value_revision_buffer_capacity_bytes: self
                .textarea_value_revisions
                .as_ref()
                .map_or(0, |revisions| {
                    revisions
                        .values
                        .capacity()
                        .saturating_mul(std::mem::size_of::<(NodeId, u64)>())
                        .saturating_add(std::mem::size_of::<TextareaValueRevisions>())
                }),
            ..DomMemoryStats::default()
        };
        for groups in self
            .radio_index
            .iter()
            .flat_map(|index| index.checked_groups.values())
        {
            stats.checked_radio_group_index_buffer_capacity_bytes = stats
                .checked_radio_group_index_buffer_capacity_bytes
                .saturating_add(
                    groups
                        .capacity()
                        .saturating_mul(std::mem::size_of::<(Box<str>, NodeId)>()),
                );
            stats.checked_radio_group_index_key_bytes = stats
                .checked_radio_group_index_key_bytes
                .saturating_add(groups.keys().map(|name| name.len()).sum::<usize>());
        }
        if let Some(index) = &self.radio_index {
            stats.radio_form_owner_index_key_bytes =
                index.form_owner_references.keys().map(|id| id.len()).sum();
        }
        for node in &self.nodes {
            match node.kind() {
                NodeKind::Element(element) => {
                    stats.string_payload_bytes = stats
                        .string_payload_bytes
                        .saturating_add(element.tag_name.len());
                    stats.attribute_count = stats
                        .attribute_count
                        .saturating_add(element.attributes.len());
                    stats.attribute_buffer_capacity_bytes =
                        stats.attribute_buffer_capacity_bytes.saturating_add(
                            element.attributes.capacity() * std::mem::size_of::<Attribute>(),
                        );
                    for attribute in &element.attributes {
                        stats.string_payload_bytes = stats
                            .string_payload_bytes
                            .saturating_add(attribute.name.len())
                            .saturating_add(attribute.value.len());
                    }
                }
                NodeKind::Text(text) => {
                    stats.string_payload_bytes =
                        stats.string_payload_bytes.saturating_add(text.len());
                }
                NodeKind::Document => {}
            }
        }
        for value in self.text_input_values.iter().flatten() {
            stats.string_payload_bytes = stats.string_payload_bytes.saturating_add(value.len());
            stats.text_input_value_payload_bytes = stats
                .text_input_value_payload_bytes
                .saturating_add(value.len());
            stats.text_input_value_buffer_capacity_bytes = stats
                .text_input_value_buffer_capacity_bytes
                .saturating_add(value.capacity());
        }
        debug_assert_eq!(
            stats.text_input_value_buffer_capacity_bytes,
            self.text_input_value_buffer_capacity_bytes
        );
        stats
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn create_element(
        &mut self,
        tag_name: impl Into<Box<str>>,
        attributes: Vec<Attribute>,
    ) -> Result<NodeId, DomError> {
        self.push_node(NodeKind::Element(ElementData {
            tag_name: tag_name.into(),
            attributes,
        }))
    }

    pub fn create_text(&mut self, text: impl Into<Arc<str>>) -> Result<NodeId, DomError> {
        self.push_node(NodeKind::Text(text.into()))
    }

    pub fn set_element_attributes(
        &mut self,
        id: NodeId,
        attributes: Vec<Attribute>,
    ) -> Result<(), DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        if element.attributes == attributes {
            return Ok(());
        }

        let previous_radio = is_radio_input(element);
        let previous_checkedness_state = checkedness_state(&self.checkedness_states, id.index());
        let previous_form_reference = element_attribute_value(element, "form").map(str::to_owned);
        let previous_id = element_attribute_value(element, "id").map(str::to_owned);
        let next_radio = is_radio_input_with_attributes(&element.tag_name, &attributes);
        let radio_name_changed = element_attribute_value(element, "name")
            != attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("name"))
                .map(|attribute| attribute.value.as_ref());
        let checked_attribute_changed = has_checked_attribute(element)
            != attributes
                .iter()
                .any(|attribute| attribute.name.eq_ignore_ascii_case("checked"));
        let form_attribute_changed = element_attribute_value(element, "form")
            != attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("form"))
                .map(|attribute| attribute.value.as_ref());
        let id_attribute_changed = element_attribute_value(element, "id")
            != attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("id"))
                .map(|attribute| attribute.value.as_ref());
        let radio_group_changed = previous_radio != next_radio
            || radio_name_changed
            || checked_attribute_changed
            || form_attribute_changed;
        let normalize_radio_group = next_radio && radio_group_changed;
        let old_value_mode = input_value_mode(element);
        let new_value_mode = element.tag_name.eq_ignore_ascii_case("input").then(|| {
            input_value_mode_for_type(
                attributes
                    .iter()
                    .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
                    .map(|attribute| attribute.value.as_ref()),
            )
        });
        let mut attributes = attributes;
        let value_attribute_changed =
            first_value_attribute(&element.attributes) != first_value_attribute(&attributes);
        let mut clear_dirty_value = false;
        if let Some(old_mode) = old_value_mode {
            if let Some(new_mode) = new_value_mode {
                if old_mode != new_mode {
                    if old_mode == InputValueMode::Value
                        && matches!(
                            new_mode,
                            InputValueMode::Default | InputValueMode::DefaultOrOn
                        )
                    {
                        let current_value = self
                            .text_input_values
                            .get(id.index())
                            .and_then(Option::as_deref)
                            .map(str::to_owned)
                            .unwrap_or_else(|| current_input_value(element));
                        if !current_value.is_empty() {
                            set_attribute_value_in_list(&mut attributes, "value", &current_value);
                        }
                    }
                    clear_dirty_value = true;
                }
            }
        }

        let previous_string_bytes = attributes_string_payload_bytes(&element.attributes)?;
        let added_string_bytes = attributes_string_payload_bytes(&attributes)?;
        let next_attribute_count = self
            .attribute_count
            .checked_sub(element.attributes.len())
            .and_then(|count| count.checked_add(attributes.len()))
            .filter(|&count| count <= self.limits.max_attributes)
            .ok_or(DomError::AttributeLimitExceeded)?;
        let removed_dirty_value_bytes = if clear_dirty_value {
            self.text_input_values
                .get(id.index())
                .and_then(Option::as_deref)
                .map_or(0, str::len)
        } else {
            0
        };
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_string_bytes)
            .and_then(|bytes| bytes.checked_sub(removed_dirty_value_bytes))
            .and_then(|bytes| bytes.checked_add(added_string_bytes))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_value_buffer_capacity_bytes = if clear_dirty_value {
            self.text_input_value_buffer_capacity_bytes
                .checked_sub(
                    self.text_input_values
                        .get(id.index())
                        .and_then(Option::as_ref)
                        .map_or(0, String::capacity),
                )
                .ok_or(DomError::TextInputValueCapacityLimitExceeded)?
        } else {
            self.text_input_value_buffer_capacity_bytes
        };
        let next_revision = self.next_mutation_revision()?;
        let previous_checked_radio_group = radio_group_changed
            .then(|| self.checked_radio_group_index_key(id))
            .flatten();
        let node = &mut self.nodes[id.index()];
        let NodeKind::Element(element) = &mut node.kind else {
            unreachable!("element kind was checked before mutation");
        };
        element.attributes = attributes;
        if clear_dirty_value {
            if let Some(slot) = self.text_input_values.get_mut(id.index()) {
                *slot = None;
            }
        }
        let reset_caret = clear_dirty_value
            || (value_attribute_changed
                && is_text_input(element)
                && self
                    .text_input_values
                    .get(id.index())
                    .is_none_or(Option::is_none));
        if reset_caret {
            if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
                state.offset = None;
                state.preferred_vertical_column = None;
                state.preferred_vertical_x_bits = None;
            }
            self.store_text_input_selection_anchor_offset(id, None);
        }
        self.attribute_count = next_attribute_count;
        self.string_payload_bytes = next_string_payload_bytes;
        self.text_input_value_buffer_capacity_bytes = next_value_buffer_capacity_bytes;
        self.mutation_revision = next_revision;
        self.update_radio_node_index(id, previous_radio, next_radio);
        if (checked_attribute_changed || previous_radio != next_radio)
            && previous_checkedness_state == CHECKEDNESS_CLEAN_UNCHECKED
        {
            set_checkedness_state(&mut self.checkedness_states, id.index(), CHECKEDNESS_CLEAN);
        }
        let owner_index_rebuilt =
            id_attribute_changed && self.handle_radio_owner_id_mutation(id, previous_id.as_deref());
        if !owner_index_rebuilt {
            if previous_radio != next_radio || form_attribute_changed {
                self.update_form_owner_reference(
                    id,
                    previous_radio,
                    previous_form_reference.as_deref(),
                );
            }
            if let Some(key) = previous_checked_radio_group {
                self.remove_checked_radio_group_index_key(id, &key);
            }
            if normalize_radio_group {
                self.normalize_checked_radio_group(id);
            }
        }
        Ok(())
    }

    /// Sets or adds one exact-name attribute while preserving the order of other attributes.
    ///
    /// Failed updates leave the element and document accounting unchanged.
    pub fn set_element_attribute_value(
        &mut self,
        id: NodeId,
        name: &str,
        value: &str,
    ) -> Result<(), DomError> {
        if name.eq_ignore_ascii_case("type") {
            return self.set_element_attribute(id, name, value);
        }
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        let attribute_index = element
            .attributes
            .iter()
            .position(|attribute| &*attribute.name == name);
        let previous_value_bytes = attribute_index
            .map(|index| element.attributes[index].value.len())
            .unwrap_or(0);
        if attribute_index.is_some_and(|index| &*element.attributes[index].value == value) {
            return Ok(());
        }

        let added_string_bytes = value
            .len()
            .checked_add(if attribute_index.is_none() {
                name.len()
            } else {
                0
            })
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_attribute_count = if attribute_index.is_none() {
            self.attribute_count
                .checked_add(1)
                .filter(|&count| count <= self.limits.max_attributes)
                .ok_or(DomError::AttributeLimitExceeded)?
        } else {
            self.attribute_count
        };
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_value_bytes)
            .and_then(|bytes| bytes.checked_add(added_string_bytes))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_revision = self.next_mutation_revision()?;
        let was_radio = is_radio_input(element);
        let previously_checked = has_checked_attribute(element);
        let previous_form_reference = name
            .eq_ignore_ascii_case("form")
            .then(|| element_attribute_value(element, "form").map(str::to_owned))
            .flatten();
        let previous_id = name
            .eq_ignore_ascii_case("id")
            .then(|| element_attribute_value(element, "id").map(str::to_owned))
            .flatten();
        let previous_checked_radio_group = (name.eq_ignore_ascii_case("name")
            || name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form"))
        .then(|| self.checked_radio_group_index_key(id))
        .flatten();

        let node = &mut self.nodes[id.index()];
        let NodeKind::Element(element) = &mut node.kind else {
            unreachable!("element kind was checked before mutation");
        };
        if let Some(index) = attribute_index {
            element.attributes[index].value = value.into();
        } else {
            element.attributes.push(Attribute::new(name, value));
        }
        self.attribute_count = next_attribute_count;
        self.string_payload_bytes = next_string_payload_bytes;
        self.mutation_revision = next_revision;
        if name.eq_ignore_ascii_case("value") {
            self.reset_clean_text_input_caret(id);
        }
        if name.eq_ignore_ascii_case("id") {
            self.handle_radio_owner_id_mutation(id, previous_id.as_deref());
        }
        if name.eq_ignore_ascii_case("form") {
            self.update_form_owner_reference(id, was_radio, previous_form_reference.as_deref());
        }
        if name.eq_ignore_ascii_case("checked") && !previously_checked {
            self.clear_clean_radio_unchecked_override(id);
        }
        if name.eq_ignore_ascii_case("name")
            || name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form")
        {
            if let Some(key) = previous_checked_radio_group {
                self.remove_checked_radio_group_index_key(id, &key);
            }
            self.normalize_checked_radio_group(id);
        }
        Ok(())
    }

    /// Returns the first ASCII-case-insensitive attribute value on an element.
    pub fn get_element_attribute_value(
        &self,
        id: NodeId,
        name: &str,
    ) -> Result<Option<String>, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        Ok(element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
            .map(|attribute| attribute.value.to_string()))
    }

    /// Returns whether an element has an ASCII-case-insensitive HTML attribute match.
    pub fn has_element_attribute(&self, id: NodeId, name: &str) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        Ok(element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case(name)))
    }

    /// Returns the first `summary` element child of a `details` element.
    pub fn details_summary(&self, details: NodeId) -> Option<NodeId> {
        let NodeKind::Element(element) = self.node(details)?.kind() else {
            return None;
        };
        if !element.tag_name.eq_ignore_ascii_case("details") {
            return None;
        }
        self.children(details).find(|&child| {
            matches!(
                self.node(child).map(|node| node.kind()),
                Some(NodeKind::Element(element))
                    if element.tag_name.eq_ignore_ascii_case("summary")
            )
        })
    }

    /// Returns the owning `details` element when this is its first `summary` element child.
    pub fn summary_details_owner(&self, summary: NodeId) -> Option<NodeId> {
        let NodeKind::Element(element) = self.node(summary)?.kind() else {
            return None;
        };
        if !element.tag_name.eq_ignore_ascii_case("summary") {
            return None;
        }
        let details = self.node(summary)?.parent()?;
        (self.details_summary(details) == Some(summary)).then_some(details)
    }

    /// Returns whether a `details` element has its `open` boolean attribute.
    pub fn details_is_open(&self, details: NodeId) -> Option<bool> {
        let NodeKind::Element(element) = self.node(details)?.kind() else {
            return None;
        };
        if element.tag_name.eq_ignore_ascii_case("details") {
            self.has_element_attribute(details, "open").ok()
        } else {
            None
        }
    }

    /// Toggles the `open` boolean attribute and returns the new state.
    pub fn toggle_details_open(&mut self, details: NodeId) -> Result<bool, DomError> {
        let open = self.details_is_open(details).ok_or(DomError::InvalidNode)?;
        self.set_element_boolean_attribute(details, "open", !open)?;
        Ok(!open)
    }

    /// Sets one HTML attribute, lowercasing its supported ASCII name and preserving list order.
    ///
    /// Names use the bounded ASCII subset `[A-Za-z_:][A-Za-z0-9_.:-]*`. Failed updates leave
    /// the element and document accounting unchanged.
    pub fn set_element_attribute(
        &mut self,
        id: NodeId,
        name: &str,
        value: &str,
    ) -> Result<(), DomError> {
        if !is_supported_attribute_name(name) {
            return Err(DomError::InvalidAttributeName);
        }
        if name.len() > self.limits.max_string_payload_bytes {
            return Err(DomError::StringPayloadLimitExceeded);
        }
        if name.eq_ignore_ascii_case("type") {
            let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
            let NodeKind::Element(element) = &node.kind else {
                return Err(DomError::InvalidNode);
            };
            let mut attributes = element.attributes.clone();
            if let Some(attribute) = attributes
                .iter_mut()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            {
                attribute.name = name.to_ascii_lowercase().into_boxed_str();
                attribute.value = value.into();
            } else {
                attributes.push(Attribute {
                    name: name.to_ascii_lowercase().into_boxed_str(),
                    value: value.into(),
                });
            }
            return self.set_element_attributes(id, attributes);
        }
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        let attribute_index = element
            .attributes
            .iter()
            .position(|attribute| attribute.name.eq_ignore_ascii_case(name));
        let previous_value_bytes = attribute_index
            .map(|index| element.attributes[index].value.len())
            .unwrap_or(0);
        if attribute_index.is_some_and(|index| {
            !element.attributes[index]
                .name
                .bytes()
                .any(|byte| byte.is_ascii_uppercase())
                && &*element.attributes[index].value == value
        }) {
            return Ok(());
        }

        let added_string_bytes = value
            .len()
            .checked_add(if attribute_index.is_none() {
                name.len()
            } else {
                0
            })
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_attribute_count = if attribute_index.is_none() {
            self.attribute_count
                .checked_add(1)
                .filter(|&count| count <= self.limits.max_attributes)
                .ok_or(DomError::AttributeLimitExceeded)?
        } else {
            self.attribute_count
        };
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_value_bytes)
            .and_then(|bytes| bytes.checked_add(added_string_bytes))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_revision = self.next_mutation_revision()?;
        let was_radio = is_radio_input(element);
        let previously_checked = has_checked_attribute(element);
        let previous_form_reference = name
            .eq_ignore_ascii_case("form")
            .then(|| element_attribute_value(element, "form").map(str::to_owned))
            .flatten();
        let previous_id = name
            .eq_ignore_ascii_case("id")
            .then(|| element_attribute_value(element, "id").map(str::to_owned))
            .flatten();
        let previous_checked_radio_group = (name.eq_ignore_ascii_case("name")
            || name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form"))
        .then(|| self.checked_radio_group_index_key(id))
        .flatten();

        let node = &mut self.nodes[id.index()];
        let NodeKind::Element(element) = &mut node.kind else {
            unreachable!("element kind was checked before mutation");
        };
        let normalized_name = name.to_ascii_lowercase();
        if let Some(index) = attribute_index {
            element.attributes[index].name = normalized_name.into_boxed_str();
            element.attributes[index].value = value.into();
        } else {
            element.attributes.push(Attribute {
                name: normalized_name.into_boxed_str(),
                value: value.into(),
            });
        }
        self.attribute_count = next_attribute_count;
        self.string_payload_bytes = next_string_payload_bytes;
        self.mutation_revision = next_revision;
        if name.eq_ignore_ascii_case("value") {
            self.reset_clean_text_input_caret(id);
        }
        if name.eq_ignore_ascii_case("id") {
            self.handle_radio_owner_id_mutation(id, previous_id.as_deref());
        }
        if name.eq_ignore_ascii_case("form") {
            self.update_form_owner_reference(id, was_radio, previous_form_reference.as_deref());
        }
        if name.eq_ignore_ascii_case("checked") && !previously_checked {
            self.clear_clean_radio_unchecked_override(id);
        }
        if name.eq_ignore_ascii_case("name")
            || name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form")
        {
            if let Some(key) = previous_checked_radio_group {
                self.remove_checked_radio_group_index_key(id, &key);
            }
            self.normalize_checked_radio_group(id);
        }
        Ok(())
    }

    /// Removes the first ASCII-case-insensitive attribute match from an element.
    ///
    /// Returns `false` without changing the mutation revision when no attribute matches.
    pub fn remove_element_attribute(&mut self, id: NodeId, name: &str) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        let Some(index) = element
            .attributes
            .iter()
            .position(|attribute| attribute.name.eq_ignore_ascii_case(name))
        else {
            return Ok(false);
        };
        if element.attributes[index].name.eq_ignore_ascii_case("type") {
            let mut attributes = element.attributes.clone();
            attributes.remove(index);
            self.set_element_attributes(id, attributes)?;
            return Ok(true);
        }
        let attribute = &element.attributes[index];
        let removed_value_attribute = attribute.name.eq_ignore_ascii_case("value");
        let removed_string_bytes = attribute
            .name
            .len()
            .checked_add(attribute.value.len())
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_attribute_count = self
            .attribute_count
            .checked_sub(1)
            .ok_or(DomError::AttributeLimitExceeded)?;
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(removed_string_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_revision = self.next_mutation_revision()?;
        let was_radio = is_radio_input(element);
        let previously_checked = has_checked_attribute(element);
        let previous_form_reference = name
            .eq_ignore_ascii_case("form")
            .then(|| element_attribute_value(element, "form").map(str::to_owned))
            .flatten();
        let previous_id = name
            .eq_ignore_ascii_case("id")
            .then(|| element_attribute_value(element, "id").map(str::to_owned))
            .flatten();
        let previous_checked_radio_group = (name.eq_ignore_ascii_case("name")
            || name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form"))
        .then(|| self.checked_radio_group_index_key(id))
        .flatten();

        let node = &mut self.nodes[id.index()];
        let NodeKind::Element(element) = &mut node.kind else {
            unreachable!("element kind was checked before mutation");
        };
        element.attributes.remove(index);
        self.attribute_count = next_attribute_count;
        self.string_payload_bytes = next_string_payload_bytes;
        self.mutation_revision = next_revision;
        if removed_value_attribute {
            self.reset_clean_text_input_caret(id);
        }
        if name.eq_ignore_ascii_case("id") {
            self.handle_radio_owner_id_mutation(id, previous_id.as_deref());
        }
        if name.eq_ignore_ascii_case("form") {
            self.update_form_owner_reference(id, was_radio, previous_form_reference.as_deref());
        }
        if name.eq_ignore_ascii_case("checked")
            && previously_checked
            && !self.has_element_attribute(id, "checked")?
        {
            self.clear_clean_radio_unchecked_override(id);
        }
        if name.eq_ignore_ascii_case("name")
            || name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form")
        {
            if let Some(key) = previous_checked_radio_group {
                self.remove_checked_radio_group_index_key(id, &key);
            }
            self.normalize_checked_radio_group(id);
        }
        Ok(true)
    }

    /// Toggles one bounded HTML attribute using the DOM return semantics.
    ///
    /// `force` selects whether the attribute should be present; `None` toggles its current state.
    /// Names use the same bounded ASCII subset as [`Self::set_element_attribute`]. When duplicate
    /// names exist, removal deletes the first match and returns `false`, even if another remains.
    pub fn toggle_element_attribute(
        &mut self,
        id: NodeId,
        name: &str,
        force: Option<bool>,
    ) -> Result<bool, DomError> {
        if !is_supported_attribute_name(name) {
            return Err(DomError::InvalidAttributeName);
        }
        if name.len() > self.limits.max_string_payload_bytes {
            return Err(DomError::StringPayloadLimitExceeded);
        }
        let present = self.has_element_attribute(id, name)?;
        let should_be_present = force.unwrap_or(!present);
        if present == should_be_present {
            return Ok(present);
        }
        if should_be_present {
            self.set_element_attribute(id, name, "")?;
            Ok(true)
        } else {
            self.remove_element_attribute(id, name)?;
            Ok(false)
        }
    }

    /// Sets or removes one HTML boolean attribute while preserving attribute order.
    ///
    /// Setting a present attribute normalizes its value to the empty string. Attribute names
    /// compare ASCII-case-insensitively. Failed updates leave the element and document accounting
    /// unchanged.
    pub fn set_element_boolean_attribute(
        &mut self,
        id: NodeId,
        name: &str,
        present: bool,
    ) -> Result<(), DomError> {
        if name.eq_ignore_ascii_case("type") {
            if present {
                return self.set_element_attribute(id, name, "");
            }
            self.remove_element_attribute(id, name)?;
            return Ok(());
        }
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        let matching_attributes = element
            .attributes
            .iter()
            .filter(|attribute| attribute.name.eq_ignore_ascii_case(name));
        let mut matching_count = 0usize;
        let mut matching_string_bytes = 0usize;
        let mut matching_value_bytes = 0usize;
        for attribute in matching_attributes {
            matching_count = matching_count
                .checked_add(1)
                .ok_or(DomError::AttributeLimitExceeded)?;
            matching_string_bytes = matching_string_bytes
                .checked_add(attribute.name.len())
                .and_then(|bytes| bytes.checked_add(attribute.value.len()))
                .ok_or(DomError::StringPayloadLimitExceeded)?;
            matching_value_bytes = matching_value_bytes
                .checked_add(attribute.value.len())
                .ok_or(DomError::StringPayloadLimitExceeded)?;
        }
        if !present && matching_count == 0 {
            return Ok(());
        }
        let was_radio = is_radio_input(element);
        let previously_checked = has_checked_attribute(element);
        let previous_form_reference = name
            .eq_ignore_ascii_case("form")
            .then(|| element_attribute_value(element, "form").map(str::to_owned))
            .flatten();
        let previous_id = name
            .eq_ignore_ascii_case("id")
            .then(|| element_attribute_value(element, "id").map(str::to_owned))
            .flatten();
        let previous_checked_radio_group = (name.eq_ignore_ascii_case("checked")
            || name.eq_ignore_ascii_case("form"))
        .then(|| self.checked_radio_group_index_key(id))
        .flatten();

        if present {
            if matching_count > 0 {
                if matching_value_bytes == 0 {
                    return Ok(());
                }
                let next_string_payload_bytes = self
                    .string_payload_bytes
                    .checked_sub(matching_value_bytes)
                    .ok_or(DomError::StringPayloadLimitExceeded)?;
                let next_revision = self.next_mutation_revision()?;
                let node = &mut self.nodes[id.index()];
                let NodeKind::Element(element) = &mut node.kind else {
                    unreachable!("element kind was checked before mutation");
                };
                for attribute in &mut element.attributes {
                    if attribute.name.eq_ignore_ascii_case(name) {
                        attribute.value = Arc::from("");
                    }
                }
                self.string_payload_bytes = next_string_payload_bytes;
                self.mutation_revision = next_revision;
                if name.eq_ignore_ascii_case("value") {
                    self.reset_clean_text_input_caret(id);
                }
                if name.eq_ignore_ascii_case("id") {
                    self.handle_radio_owner_id_mutation(id, previous_id.as_deref());
                }
                if name.eq_ignore_ascii_case("form") {
                    self.update_form_owner_reference(
                        id,
                        was_radio,
                        previous_form_reference.as_deref(),
                    );
                    if let Some(key) = previous_checked_radio_group {
                        self.remove_checked_radio_group_index_key(id, &key);
                    }
                    self.normalize_checked_radio_group(id);
                }
                return Ok(());
            }

            let next_attribute_count = self
                .attribute_count
                .checked_add(1)
                .filter(|&count| count <= self.limits.max_attributes)
                .ok_or(DomError::AttributeLimitExceeded)?;
            let next_string_payload_bytes = self
                .string_payload_bytes
                .checked_add(name.len())
                .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
                .ok_or(DomError::StringPayloadLimitExceeded)?;
            let next_revision = self.next_mutation_revision()?;
            let node = &mut self.nodes[id.index()];
            let NodeKind::Element(element) = &mut node.kind else {
                unreachable!("element kind was checked before mutation");
            };
            element.attributes.push(Attribute::new(name, ""));
            self.attribute_count = next_attribute_count;
            self.string_payload_bytes = next_string_payload_bytes;
            self.mutation_revision = next_revision;
            if name.eq_ignore_ascii_case("value") {
                self.reset_clean_text_input_caret(id);
            }
        } else {
            let next_attribute_count = self
                .attribute_count
                .checked_sub(matching_count)
                .ok_or(DomError::AttributeLimitExceeded)?;
            let next_string_payload_bytes = self
                .string_payload_bytes
                .checked_sub(matching_string_bytes)
                .ok_or(DomError::StringPayloadLimitExceeded)?;
            let next_revision = self.next_mutation_revision()?;
            let node = &mut self.nodes[id.index()];
            let NodeKind::Element(element) = &mut node.kind else {
                unreachable!("element kind was checked before mutation");
            };
            element
                .attributes
                .retain(|attribute| !attribute.name.eq_ignore_ascii_case(name));
            self.attribute_count = next_attribute_count;
            self.string_payload_bytes = next_string_payload_bytes;
            self.mutation_revision = next_revision;
            if name.eq_ignore_ascii_case("value") {
                self.reset_clean_text_input_caret(id);
            }
        }
        if name.eq_ignore_ascii_case("checked") || name.eq_ignore_ascii_case("form") {
            if name.eq_ignore_ascii_case("checked")
                && previously_checked != self.has_element_attribute(id, "checked")?
            {
                self.clear_clean_radio_unchecked_override(id);
            }
            if name.eq_ignore_ascii_case("form") {
                self.update_form_owner_reference(id, was_radio, previous_form_reference.as_deref());
            }
            if let Some(key) = previous_checked_radio_group {
                self.remove_checked_radio_group_index_key(id, &key);
            }
            self.normalize_checked_radio_group(id);
        }
        if name.eq_ignore_ascii_case("id") {
            self.handle_radio_owner_id_mutation(id, previous_id.as_deref());
        }
        Ok(())
    }

    /// Replaces a text node's UTF-8 data if it fits the per-call byte limit.
    pub fn set_text_node_data(&mut self, id: NodeId, text: &str) -> Result<(), DomError> {
        if text.len() > MAX_TEXT_NODE_DATA_BYTES {
            return Err(DomError::TextDataTooLarge);
        }

        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Text(previous_text) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        if &**previous_text == text {
            return Ok(());
        }
        let parent = node.parent.filter(|_| node.has_textarea_ancestor);

        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_text.len())
            .and_then(|bytes| bytes.checked_add(text.len()))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_revision = self.next_mutation_revision()?;
        let node = &mut self.nodes[id.index()];
        let NodeKind::Text(previous_text) = &mut node.kind else {
            unreachable!("text kind was checked before mutation");
        };
        *previous_text = Arc::from(text);
        self.string_payload_bytes = next_string_payload_bytes;
        self.mutation_revision = next_revision;
        self.invalidate_textarea_value_revisions_for_ancestors(parent, next_revision);
        self.reset_clean_textarea_carets_for_ancestors(parent);
        Ok(())
    }

    /// Returns the checkedness of a checkbox or radio input, or `None` for other nodes.
    #[must_use]
    pub fn input_checkedness(&self, id: NodeId) -> Option<bool> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !is_checkable_input(element) {
            return None;
        }

        let state = checkedness_state(&self.checkedness_states, id.index());
        match state {
            CHECKEDNESS_CLEAN => Some(has_checked_attribute(element)),
            CHECKEDNESS_DIRTY_UNCHECKED | CHECKEDNESS_CLEAN_UNCHECKED => Some(false),
            CHECKEDNESS_DIRTY_CHECKED => Some(true),
            _ => None,
        }
    }

    /// Returns an input's indeterminateness, or `None` for non-input nodes.
    #[must_use]
    pub fn input_indeterminate(&self, id: NodeId) -> Option<bool> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        is_input_element(element)
            .then(|| input_indeterminate_state(&self.input_indeterminate_states, id.index()))
    }

    /// Sets an input's indeterminateness independently of its type and checkedness.
    ///
    /// Returns `false` for valid non-input nodes or unchanged values. The compact sidecar uses
    /// at most one bit per document node and is allocated only when a value becomes true.
    pub fn set_input_indeterminate(
        &mut self,
        id: NodeId,
        indeterminate: bool,
    ) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if !is_input_element(element) {
            return Ok(false);
        }

        let current = input_indeterminate_state(&self.input_indeterminate_states, id.index());
        if current == indeterminate {
            return Ok(false);
        }

        let next_revision = self.next_mutation_revision()?;
        if indeterminate {
            self.input_indeterminate_states.resize(
                self.nodes
                    .len()
                    .div_ceil(INPUT_INDETERMINATE_STATES_PER_BYTE),
                0,
            );
        }
        set_input_indeterminate_state(
            &mut self.input_indeterminate_states,
            id.index(),
            indeterminate,
        );
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Returns the selected option for a supported single-select element.
    ///
    /// Clean selectedness follows the supported option list's `selected` attributes. A listbox
    /// with no selected attribute remains unselected; a size-one select falls back to its first
    /// enabled option, including options directly inside a direct `optgroup` child.
    #[must_use]
    pub fn select_selected_option(&self, select_id: NodeId) -> Option<NodeId> {
        let NodeKind::Element(select) = self.node(select_id)?.kind() else {
            return None;
        };
        if !is_supported_single_select(select) {
            return None;
        }

        match self
            .select_selected_options
            .as_ref()
            .and_then(|state| state.0.get(select_id.index()))
            .copied()
            .unwrap_or(0)
        {
            SELECT_SELECTED_OPTION_CLEAN => {
                let mut selected = None;
                let mut first_enabled = None;
                for option_id in self.single_select_options(select_id)? {
                    let Some(NodeKind::Element(option)) = self.node(option_id).map(Node::kind)
                    else {
                        continue;
                    };
                    if has_attribute(option, "selected") {
                        selected = Some(option_id);
                    }
                    if first_enabled.is_none() && self.option_is_disabled(option_id) == Some(false)
                    {
                        first_enabled = Some(option_id);
                    }
                }
                selected.or_else(|| {
                    select_display_size_is_one(select)
                        .then_some(first_enabled)
                        .flatten()
                })
            }
            SELECT_SELECTED_OPTION_DIRTY_NONE => None,
            encoded => {
                let option_id = NodeId::from_index((encoded - 1) as usize)?;
                self.node(option_id)
                    .filter(|option| matches!(option.kind(), NodeKind::Element(element) if is_option_element(element)))
                    .map(|_| option_id)
                    .filter(|option_id| {
                        self.single_select_options(select_id)
                            .is_some_and(|options| options.into_iter().any(|candidate| candidate == *option_id))
                    })
            }
        }
    }

    /// Returns live selectedness for an option in a supported single-select list.
    #[must_use]
    pub fn option_is_selected(&self, option_id: NodeId) -> Option<bool> {
        let select_id = self.supported_single_select_for_option(option_id)?;
        Some(self.select_selected_option(select_id) == Some(option_id))
    }

    /// Returns whether an option belongs to the supported single-select option list.
    #[must_use]
    pub fn is_supported_single_select_option(&self, option_id: NodeId) -> bool {
        self.supported_single_select_for_option(option_id).is_some()
    }

    /// Returns the supported single-select options in tree order without allocating.
    ///
    /// This subset includes direct `option` children and direct `option` children of direct
    /// `optgroup` children. Nested groups and other select-content forms are not traversed.
    #[must_use]
    pub fn single_select_options(&self, select_id: NodeId) -> Option<SelectOptionNodes<'_>> {
        let NodeKind::Element(select) = self.node(select_id)?.kind() else {
            return None;
        };
        is_supported_single_select(select).then(|| SelectOptionNodes {
            document: self,
            select_children: self.children(select_id),
            optgroup_children: None,
        })
    }

    fn supported_single_select_for_option(&self, option_id: NodeId) -> Option<NodeId> {
        let option = self.node(option_id)?;
        if !matches!(option.kind(), NodeKind::Element(element) if is_option_element(element)) {
            return None;
        }

        let parent_id = option.parent()?;
        let parent = self.node(parent_id)?;
        let select_id = match parent.kind() {
            NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("select") => {
                parent_id
            }
            NodeKind::Element(element) if is_optgroup_element(element) => {
                let select_id = parent.parent()?;
                matches!(
                    self.node(select_id).map(Node::kind),
                    Some(NodeKind::Element(select)) if select.tag_name.eq_ignore_ascii_case("select")
                )
                .then_some(select_id)?
            }
            _ => return None,
        };
        self.single_select_options(select_id).map(|_| select_id)
    }

    /// Returns whether an option is directly disabled or disabled by its nearest `optgroup`.
    #[must_use]
    pub fn option_is_disabled(&self, option_id: NodeId) -> Option<bool> {
        let NodeKind::Element(option) = self.node(option_id)?.kind() else {
            return None;
        };
        if !is_option_element(option) {
            return None;
        }
        if has_attribute(option, "disabled") {
            return Some(true);
        }

        let mut ancestor = self.node(option_id)?.parent();
        while let Some(ancestor_id) = ancestor {
            let node = self.node(ancestor_id)?;
            if let NodeKind::Element(element) = node.kind() {
                if element.tag_name.eq_ignore_ascii_case("select")
                    || element.tag_name.eq_ignore_ascii_case("hr")
                    || element.tag_name.eq_ignore_ascii_case("datalist")
                    || is_option_element(element)
                {
                    return Some(false);
                }
                if element.tag_name.eq_ignore_ascii_case("optgroup") {
                    return Some(has_attribute(element, "disabled"));
                }
            }
            ancestor = node.parent();
        }
        Some(false)
    }

    /// Returns whether a supported single-select's selectedness has been set programmatically.
    #[must_use]
    pub fn select_selected_option_is_dirty(&self, select_id: NodeId) -> Option<bool> {
        let NodeKind::Element(select) = self.node(select_id)?.kind() else {
            return None;
        };
        is_supported_single_select(select).then(|| {
            self.select_selected_options
                .as_ref()
                .and_then(|state| state.0.get(select_id.index()))
                .is_some_and(|state| *state != SELECT_SELECTED_OPTION_CLEAN)
        })
    }

    /// Returns whether a supported single-select uses the visible listbox presentation.
    #[must_use]
    pub fn select_is_listbox(&self, select_id: NodeId) -> Option<bool> {
        let NodeKind::Element(select) = self.node(select_id)?.kind() else {
            return None;
        };
        is_supported_single_select(select).then(|| select_display_size_is_listbox(select))
    }

    /// Returns whether a supported single-select has display size one.
    #[must_use]
    pub fn select_is_display_size_one(&self, select_id: NodeId) -> Option<bool> {
        let NodeKind::Element(select) = self.node(select_id)?.kind() else {
            return None;
        };
        is_supported_single_select(select).then(|| select_display_size_is_one(select))
    }

    /// Returns a supported single-select's selected index, or `-1` when no option is selected.
    #[must_use]
    pub fn select_selected_index(&self, select_id: NodeId) -> Option<i32> {
        let selected = self.select_selected_option(select_id);
        self.select_selected_option_is_dirty(select_id)?;
        let Some(selected) = selected else {
            return Some(-1);
        };
        Some(
            self.single_select_options(select_id)?
                .position(|option| option == selected)
                .and_then(|index| i32::try_from(index).ok())
                .unwrap_or(-1),
        )
    }

    /// Returns a supported single-select's selected value, or the empty string when unselected.
    #[must_use]
    pub fn select_value(&self, select_id: NodeId) -> Option<String> {
        self.select_selected_option_is_dirty(select_id)?;
        Some(
            self.select_selected_option(select_id)
                .and_then(|option| self.option_value(option))
                .unwrap_or_default(),
        )
    }

    /// Returns an option's value attribute or its ASCII-whitespace-collapsed text value.
    #[must_use]
    pub fn option_value(&self, option_id: NodeId) -> Option<String> {
        let NodeKind::Element(option) = self.node(option_id)?.kind() else {
            return None;
        };
        if !is_option_element(option) {
            return None;
        }
        if let Some(value) = element_attribute_value(option, "value") {
            return Some(value.to_owned());
        }

        self.collapsed_option_text(option_id)
    }

    /// Returns an option's nonempty `label` attribute or its ASCII-whitespace-collapsed text.
    #[must_use]
    pub fn option_label(&self, option_id: NodeId) -> Option<String> {
        self.option_label_with_max_bytes(option_id, DEFAULT_MAX_DOCUMENT_STRING_BYTES)
    }

    /// Returns an option's display label with at most `maximum_bytes` of UTF-8 output.
    ///
    /// Label attributes are truncated at a UTF-8 scalar boundary. Text labels retain the normal
    /// ASCII-whitespace collapse and stop before the first scalar that would exceed the limit.
    #[must_use]
    pub fn option_label_with_max_bytes(
        &self,
        option_id: NodeId,
        maximum_bytes: usize,
    ) -> Option<String> {
        let NodeKind::Element(option) = self.node(option_id)?.kind() else {
            return None;
        };
        if !is_option_element(option) {
            return None;
        }
        let maximum_bytes = maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES);
        if let Some(label) =
            element_attribute_value(option, "label").filter(|label| !label.is_empty())
        {
            let end = label
                .char_indices()
                .map(|(index, character)| index + character.len_utf8())
                .take_while(|end| *end <= maximum_bytes)
                .last()
                .unwrap_or(0);
            return Some(label[..end].to_owned());
        }

        self.collapsed_option_text_with_max_bytes(option_id, maximum_bytes)
    }

    fn collapsed_option_text(&self, option_id: NodeId) -> Option<String> {
        self.collapsed_option_text_with_max_bytes(option_id, DEFAULT_MAX_DOCUMENT_STRING_BYTES)
    }

    fn collapsed_option_text_with_max_bytes(
        &self,
        option_id: NodeId,
        maximum_bytes: usize,
    ) -> Option<String> {
        let mut value = String::new();
        let mut pending_space = false;
        let mut current = self.node(option_id)?.first_child();
        while let Some(node_id) = current {
            let node = self.node(node_id)?;
            match node.kind() {
                NodeKind::Text(text) => {
                    for character in text.chars() {
                        if is_ascii_html_whitespace(character) {
                            pending_space = !value.is_empty();
                        } else {
                            let additional_bytes =
                                character.len_utf8() + usize::from(pending_space);
                            if value.len().saturating_add(additional_bytes) > maximum_bytes {
                                return Some(value);
                            }
                            if pending_space {
                                value.push(' ');
                                pending_space = false;
                            }
                            value.push(character);
                        }
                    }
                    current = self.next_node_within_subtree(node_id, option_id);
                }
                NodeKind::Element(element)
                    if element.tag_name.eq_ignore_ascii_case("script")
                        || element.tag_name.eq_ignore_ascii_case("img") =>
                {
                    current = self.next_node_after_subtree(node_id, option_id);
                }
                _ => current = self.next_node_within_subtree(node_id, option_id),
            }
        }
        Some(value)
    }

    /// Returns whether an option's nonempty `label` attribute or collapsed text label starts
    /// with `prefix`, using ASCII-insensitive matching for ASCII characters.
    #[must_use]
    pub fn option_label_starts_with(&self, option_id: NodeId, prefix: &str) -> Option<bool> {
        let NodeKind::Element(option) = self.node(option_id)?.kind() else {
            return None;
        };
        if !is_option_element(option) {
            return None;
        }
        if prefix.is_empty() {
            return Some(true);
        }
        if let Some(label) =
            element_attribute_value(option, "label").filter(|label| !label.is_empty())
        {
            return Some(
                label
                    .get(..prefix.len())
                    .is_some_and(|label_prefix| label_prefix.eq_ignore_ascii_case(prefix)),
            );
        }

        let mut expected = prefix.chars();
        let mut has_text = false;
        let mut pending_space = false;
        let mut current = self.node(option_id)?.first_child();
        while let Some(node_id) = current {
            let node = self.node(node_id)?;
            match node.kind() {
                NodeKind::Text(text) => {
                    for character in text.chars() {
                        if is_ascii_html_whitespace(character) {
                            pending_space |= has_text;
                            continue;
                        }
                        if pending_space {
                            let Some(expected_character) = expected.next() else {
                                return Some(true);
                            };
                            if !characters_match_ascii_case_insensitively(expected_character, ' ') {
                                return Some(false);
                            }
                            pending_space = false;
                            if expected.as_str().is_empty() {
                                return Some(true);
                            }
                        }
                        has_text = true;
                        let Some(expected_character) = expected.next() else {
                            return Some(true);
                        };
                        if !characters_match_ascii_case_insensitively(expected_character, character)
                        {
                            return Some(false);
                        }
                        if expected.as_str().is_empty() {
                            return Some(true);
                        }
                    }
                    current = self.next_node_within_subtree(node_id, option_id);
                }
                NodeKind::Element(element)
                    if element.tag_name.eq_ignore_ascii_case("script")
                        || element.tag_name.eq_ignore_ascii_case("img") =>
                {
                    current = self.next_node_after_subtree(node_id, option_id);
                }
                _ => current = self.next_node_within_subtree(node_id, option_id),
            }
        }
        Some(expected.as_str().is_empty())
    }

    /// Sets the selected index of a supported single-select. Negative or out-of-range indexes
    /// clear its selection. The first write makes selectedness dirty, even when its visible
    /// selection already matches the requested index.
    pub fn set_select_selected_index(
        &mut self,
        select_id: NodeId,
        selected_index: i32,
    ) -> Result<bool, DomError> {
        let selected_option = if selected_index < 0 {
            None
        } else {
            self.single_select_options(select_id)
                .into_iter()
                .flatten()
                .nth(selected_index as usize)
        };
        self.set_select_selected_option(select_id, selected_option)
    }

    /// Selects the first supported option whose value equals `value`, or clears selection.
    pub fn set_select_value(&mut self, select_id: NodeId, value: &str) -> Result<bool, DomError> {
        self.validate_supported_single_select(select_id)?;
        let selected_option = self
            .single_select_options(select_id)
            .expect("validated select has an option iterator")
            .find(|option_id| self.option_value(*option_id).as_deref() == Some(value));
        self.set_select_selected_option(select_id, selected_option)
    }

    /// Sets selectedness for an option in a supported single-select list.
    ///
    /// The write keeps content attributes unchanged. Clearing the selected option in a size-one
    /// select follows the existing first-enabled fallback; listboxes can remain unselected.
    pub fn set_option_selected(
        &mut self,
        option_id: NodeId,
        selected: bool,
    ) -> Result<bool, DomError> {
        let select_id = self
            .supported_single_select_for_option(option_id)
            .ok_or(DomError::InvalidNode)?;
        let current = self.select_selected_option(select_id);
        let next = if selected {
            Some(option_id)
        } else if current != Some(option_id) {
            current
        } else if self.node(select_id).is_some_and(|node| {
            matches!(node.kind(), NodeKind::Element(select)
                if select_display_size_is_one(select))
        }) {
            self.single_select_options(select_id)
                .and_then(|mut options| {
                    options.find(|candidate| self.option_is_disabled(*candidate) == Some(false))
                })
        } else {
            None
        };
        self.set_select_selected_option(select_id, next)
    }

    fn validate_supported_single_select(&self, select_id: NodeId) -> Result<(), DomError> {
        self.node(select_id)
            .filter(|node| {
                matches!(node.kind(), NodeKind::Element(element) if is_supported_single_select(element))
            })
            .map(|_| ())
            .ok_or(DomError::InvalidNode)
    }

    fn set_select_selected_option(
        &mut self,
        select_id: NodeId,
        option_id: Option<NodeId>,
    ) -> Result<bool, DomError> {
        self.validate_supported_single_select(select_id)?;
        if option_id.is_some_and(|option_id| {
            !self
                .single_select_options(select_id)
                .is_some_and(|options| options.into_iter().any(|candidate| candidate == option_id))
        }) {
            return Err(DomError::InvalidNode);
        }

        let encoded = option_id.map_or(SELECT_SELECTED_OPTION_DIRTY_NONE, |option_id| {
            u32::try_from(option_id.index() + 1)
                .expect("document nodes are bounded below the dirty-none sentinel")
        });
        let previous = self
            .select_selected_options
            .as_ref()
            .and_then(|state| state.0.get(select_id.index()))
            .copied()
            .unwrap_or(SELECT_SELECTED_OPTION_CLEAN);
        if previous != SELECT_SELECTED_OPTION_CLEAN && previous == encoded {
            return Ok(false);
        }

        let next_revision = self.next_mutation_revision()?;
        let state = self
            .select_selected_options
            .get_or_insert_with(Box::default);
        state
            .0
            .resize(self.nodes.len(), SELECT_SELECTED_OPTION_CLEAN);
        state.0[select_id.index()] = encoded;
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Resets supported text controls and checkable inputs owned by a form.
    ///
    /// The caller is responsible for dispatching the cancelable `reset` event first. Controls
    /// are collected in tree order, including connected controls with an explicit `form` owner.
    /// Failed bounds checks leave all control values and checkedness unchanged.
    pub fn reset_form_controls(&mut self, form_id: NodeId) -> Result<bool, DomError> {
        let form_node = self
            .nodes
            .get(form_id.index())
            .ok_or(DomError::InvalidNode)?;
        if !matches!(form_node.kind(), NodeKind::Element(element)
            if element.tag_name.eq_ignore_ascii_case("form"))
        {
            return Ok(false);
        }
        let tree_root = self.tree_root(form_id).ok_or(DomError::InvalidNode)?;

        let controls = {
            let mut first_element_by_id = HashMap::<&str, NodeId>::new();
            first_element_by_id
                .try_reserve(self.nodes.len())
                .map_err(|_| DomError::FormResetCapacityExceeded)?;
            let mut current = Some(tree_root);
            while let Some(id) = current {
                if let Some(NodeKind::Element(element)) = self.node(id).map(Node::kind) {
                    if let Some(value) = element_attribute_value(element, "id") {
                        first_element_by_id.entry(value).or_insert(id);
                    }
                }
                current = self.next_node_within_subtree(id, tree_root);
            }

            let mut pending = Vec::new();
            pending
                .try_reserve(self.nodes.len())
                .map_err(|_| DomError::FormResetCapacityExceeded)?;
            let mut radio_winners = HashMap::<(RadioGroupScope, &str), NodeId>::new();
            radio_winners
                .try_reserve(self.nodes.len())
                .map_err(|_| DomError::FormResetCapacityExceeded)?;
            current = Some(tree_root);
            while let Some(id) = current {
                let Some(NodeKind::Element(element)) = self.node(id).map(Node::kind) else {
                    current = self.next_node_within_subtree(id, tree_root);
                    continue;
                };
                if self.form_owner_for_reset(id, tree_root, &first_element_by_id) == Some(form_id) {
                    if is_textarea(element) {
                        pending.push(PendingFormResetControl {
                            node: id,
                            kind: PendingFormResetKind::TextareaValue,
                        });
                    } else if is_text_input(element) {
                        pending.push(PendingFormResetControl {
                            node: id,
                            kind: PendingFormResetKind::TextInputValue,
                        });
                    } else if is_checkbox_input(element) {
                        pending.push(PendingFormResetControl {
                            node: id,
                            kind: PendingFormResetKind::Checkbox,
                        });
                    } else if is_radio_input(element) {
                        let default_checked = has_checked_attribute(element);
                        let group =
                            self.radio_group_key(id)
                                .map(|(group_tree_root, form_owner, name)| {
                                    (
                                        RadioGroupScope {
                                            tree_root: group_tree_root,
                                            form_owner,
                                        },
                                        name,
                                    )
                                });
                        if default_checked {
                            if let Some(group) = group {
                                radio_winners.insert(group, id);
                            }
                        }
                        pending.push(PendingFormResetControl {
                            node: id,
                            kind: PendingFormResetKind::Radio {
                                default_checked,
                                group,
                            },
                        });
                    }
                }
                current = self.next_node_within_subtree(id, tree_root);
            }

            let mut controls = Vec::new();
            controls
                .try_reserve(pending.len())
                .map_err(|_| DomError::FormResetCapacityExceeded)?;
            for control in pending {
                let kind = match control.kind {
                    PendingFormResetKind::TextInputValue => FormResetKind::TextInputValue,
                    PendingFormResetKind::TextareaValue => FormResetKind::TextareaValue,
                    PendingFormResetKind::Checkbox => FormResetKind::Checkbox {
                        state: CHECKEDNESS_CLEAN,
                    },
                    PendingFormResetKind::Radio {
                        default_checked,
                        group,
                    } => {
                        let checked = default_checked
                            && group
                                .is_none_or(|key| radio_winners.get(&key) == Some(&control.node));
                        FormResetKind::Radio {
                            state: if default_checked && !checked {
                                CHECKEDNESS_CLEAN_UNCHECKED
                            } else {
                                CHECKEDNESS_CLEAN
                            },
                            checked,
                        }
                    }
                };
                controls.push(FormResetControl {
                    node: control.node,
                    kind,
                });
            }
            controls
        };

        let mut mutation_count = 0usize;
        let mut textarea_revision_count = 0usize;
        let mut checkedness_changes = false;
        let mut next_string_payload_bytes = self.string_payload_bytes;
        let mut next_value_capacity_bytes = self.text_input_value_buffer_capacity_bytes;
        for control in &controls {
            match control.kind {
                FormResetKind::TextInputValue | FormResetKind::TextareaValue => {
                    if let Some(value) = self
                        .text_input_values
                        .get(control.node.index())
                        .and_then(Option::as_ref)
                    {
                        next_string_payload_bytes = next_string_payload_bytes
                            .checked_sub(value.len())
                            .ok_or(DomError::FormResetCapacityExceeded)?;
                        next_value_capacity_bytes = next_value_capacity_bytes
                            .checked_sub(value.capacity())
                            .ok_or(DomError::FormResetCapacityExceeded)?;
                        mutation_count = mutation_count
                            .checked_add(1)
                            .ok_or(DomError::FormResetCapacityExceeded)?;
                        if matches!(control.kind, FormResetKind::TextareaValue) {
                            textarea_revision_count += 1;
                        }
                    }
                }
                FormResetKind::Checkbox { state } => {
                    if checkedness_state(&self.checkedness_states, control.node.index()) != state {
                        mutation_count = mutation_count
                            .checked_add(1)
                            .ok_or(DomError::FormResetCapacityExceeded)?;
                        checkedness_changes = true;
                    }
                }
                FormResetKind::Radio { state, .. } => {
                    if checkedness_state(&self.checkedness_states, control.node.index()) != state {
                        mutation_count = mutation_count
                            .checked_add(1)
                            .ok_or(DomError::FormResetCapacityExceeded)?;
                        checkedness_changes = true;
                    }
                }
            }
        }
        if mutation_count == 0 {
            return Ok(true);
        }
        let mutation_count =
            u64::try_from(mutation_count).map_err(|_| DomError::FormResetCapacityExceeded)?;
        let final_revision = self
            .mutation_revision
            .checked_add(mutation_count)
            .ok_or(DomError::MutationRevisionExhausted)?;
        let mut revision = self.mutation_revision;

        if checkedness_changes {
            let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
            self.checkedness_states
                .try_reserve(state_bytes.saturating_sub(self.checkedness_states.len()))
                .map_err(|_| DomError::FormResetCapacityExceeded)?;
        }
        if textarea_revision_count > 0 {
            if let Some(revisions) = self.textarea_value_revisions.as_mut() {
                revisions
                    .values
                    .try_reserve(textarea_revision_count)
                    .map_err(|_| DomError::FormResetCapacityExceeded)?;
            } else {
                let mut revisions = Box::<TextareaValueRevisions>::default();
                revisions
                    .values
                    .try_reserve(textarea_revision_count)
                    .map_err(|_| DomError::FormResetCapacityExceeded)?;
                self.textarea_value_revisions = Some(revisions);
            }
        }
        if checkedness_changes {
            self.checkedness_states
                .resize(self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE), 0);
        }

        for control in &controls {
            if matches!(control.kind, FormResetKind::Radio { .. })
                && self.input_checkedness(control.node) == Some(true)
            {
                self.remove_checked_radio_group_index_for_node(control.node);
            }
        }
        for control in &controls {
            let state = match control.kind {
                FormResetKind::TextInputValue | FormResetKind::TextareaValue => {
                    let Some(value) = self
                        .text_input_values
                        .get_mut(control.node.index())
                        .and_then(Option::take)
                    else {
                        continue;
                    };
                    self.string_payload_bytes -= value.len();
                    self.text_input_value_buffer_capacity_bytes -= value.capacity();
                    if matches!(control.kind, FormResetKind::TextareaValue) {
                        revision += 1;
                        self.textarea_value_revisions
                            .as_mut()
                            .expect("textarea reset revisions were preflighted")
                            .values
                            .insert(control.node, revision);
                    } else {
                        revision += 1;
                    }
                    self.reset_text_control_caret(control.node);
                    self.mutation_revision = revision;
                    continue;
                }
                FormResetKind::Checkbox { state } | FormResetKind::Radio { state, .. } => state,
            };
            if checkedness_state(&self.checkedness_states, control.node.index()) != state {
                set_checkedness_state(&mut self.checkedness_states, control.node.index(), state);
                revision += 1;
                self.mutation_revision = revision;
            }
        }
        debug_assert_eq!(revision, final_revision);
        self.string_payload_bytes = next_string_payload_bytes;
        self.text_input_value_buffer_capacity_bytes = next_value_capacity_bytes;
        for control in &controls {
            if matches!(control.kind, FormResetKind::Radio { checked: true, .. }) {
                self.normalize_checked_radio_group(control.node);
            }
        }
        Ok(true)
    }

    /// Returns the supported radio group's tree root, form owner and nonempty name.
    ///
    /// Connected controls with a `form` attribute use the first exact-ID match in tree order,
    /// and that match owns the controls only when it is a form element. Disconnected controls
    /// use their nearest ancestor form, including when they have a `form` attribute.
    #[must_use]
    pub fn radio_group_key(&self, id: NodeId) -> Option<(NodeId, Option<NodeId>, &str)> {
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        if !is_radio_input(element) {
            return None;
        }
        let name = element_attribute_value(element, "name").filter(|name| !name.is_empty())?;
        let tree_root = self.tree_root(id)?;
        Some((tree_root, self.radio_form_owner(id, tree_root), name))
    }

    fn radio_group_key_in_context(
        &self,
        id: NodeId,
        tree_root: NodeId,
        form_owner: Option<NodeId>,
    ) -> Option<(RadioGroupScope, &str)> {
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        if !is_radio_input(element) {
            return None;
        }
        let name = element_attribute_value(element, "name").filter(|name| !name.is_empty())?;
        Some((
            RadioGroupScope {
                tree_root,
                form_owner,
            },
            name,
        ))
    }

    /// Returns whether the radio group containing `id` has any checked member.
    ///
    /// Returns `None` for invalid nodes and non-radio inputs. A checked radio counts as a checked
    /// member even when it has no group name; unchecked unnamed radios have no checked peers.
    #[must_use]
    pub fn radio_group_has_checked_member(&self, id: NodeId) -> Option<bool> {
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        if !is_radio_input(element) {
            return None;
        }

        if self.input_checkedness(id)? {
            return Some(true);
        }

        Some(self.checked_radio_group_member(id).is_some_and(|member| {
            self.same_radio_group(id, member) && self.input_checkedness(member) == Some(true)
        }))
    }

    /// Returns the live value of a supported text-state input or textarea.
    ///
    /// Clean input values come from the first `value` content attribute with CR/LF removed;
    /// clean textarea values come from descendant text with line endings normalized to LF. Dirty
    /// values are stored independently of their default source.
    #[must_use]
    pub fn text_input_value(&self, id: NodeId) -> Option<String> {
        self.text_input_value_cow(id).map(Cow::into_owned)
    }

    /// Returns the live value of an HTML text-state input without copying when it needs no
    /// sanitization. Clean values containing CR or LF are returned as an owned sanitized string.
    #[must_use]
    pub fn text_input_value_cow(&self, id: NodeId) -> Option<Cow<'_, str>> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if is_textarea(element) {
            return self.textarea_value_cow(id);
        }
        if !is_text_input(element) {
            return None;
        }
        if let Some(value) = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref)
        {
            return Some(Cow::Borrowed(value));
        }
        let value = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("value"))
            .map_or("", |attribute| attribute.value.as_ref());
        Some(if value.bytes().any(|byte| matches!(byte, b'\r' | b'\n')) {
            Cow::Owned(sanitize_text_input_value(value))
        } else {
            Cow::Borrowed(value)
        })
    }

    /// Returns the live value of a textarea, or `None` for other nodes.
    ///
    /// A clean value follows the element's descendant text and normalizes CRLF and lone CR to
    /// LF. A dirty value is stored independently of its children. The common parsed shape—a
    /// single text child without carriage returns—can be borrowed without allocating.
    #[must_use]
    pub fn textarea_value(&self, id: NodeId) -> Option<String> {
        self.textarea_value_cow(id).map(Cow::into_owned)
    }

    /// Returns the live textarea value, borrowing the clean default when it is one text child.
    #[must_use]
    pub fn textarea_value_cow(&self, id: NodeId) -> Option<Cow<'_, str>> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !element.tag_name.eq_ignore_ascii_case("textarea") {
            return None;
        }
        if let Some(value) = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref)
        {
            return Some(Cow::Borrowed(value));
        }

        let Some(first_child) = node.first_child else {
            return Some(Cow::Borrowed(""));
        };
        if node.last_child == Some(first_child) {
            if let Some(Node {
                kind: NodeKind::Text(text),
                ..
            }) = self.nodes.get(first_child.index())
            {
                if !text.contains('\r') {
                    return Some(Cow::Borrowed(text));
                }
            }
        }

        let mut value = String::new();
        let mut pending_carriage_return = false;
        let mut current = Some(first_child);
        while let Some(node_id) = current {
            if let Some(Node {
                kind: NodeKind::Text(text),
                ..
            }) = self.nodes.get(node_id.index())
            {
                append_normalized_textarea_chunk(text, &mut value, &mut pending_carriage_return);
            }
            current = self.next_node_within_subtree(node_id, id);
        }
        if pending_carriage_return {
            value.push('\n');
        }
        Some(Cow::Owned(value))
    }

    /// Returns the invalidation revision for a textarea's live value.
    ///
    /// The revision changes when descendant text or tree structure changes and when the live
    /// value is written. A newly created textarea starts at revision zero; unrelated document
    /// mutations and caret movement do not change it.
    #[must_use]
    pub fn textarea_value_revision(&self, id: NodeId) -> Option<u64> {
        let node = self.nodes.get(id.index())?;
        if !matches!(&node.kind, NodeKind::Element(element) if is_textarea(element)) {
            return None;
        }
        Some(
            self.textarea_value_revisions
                .as_ref()
                .and_then(|revisions| revisions.values.get(&id).copied())
                .unwrap_or(0),
        )
    }

    /// Returns a textarea value suitable for bounded layout rendering.
    ///
    /// Dirty values and simple clean defaults are borrowed. When a clean default needs line-ending
    /// normalization, only the requested prefix is materialized; a truncated prefix ends at a
    /// grapheme boundary. Callers must still apply their own prefix limit to borrowed values.
    #[must_use]
    pub fn textarea_render_value_cow(
        &self,
        id: NodeId,
        maximum_bytes: usize,
    ) -> Option<Cow<'_, str>> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        if !element.tag_name.eq_ignore_ascii_case("textarea") {
            return None;
        }
        if let Some(value) = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref)
        {
            return Some(Cow::Borrowed(value));
        }

        let Some(first_child) = node.first_child else {
            return Some(Cow::Borrowed(""));
        };
        if node.last_child == Some(first_child) {
            if let Some(Node {
                kind: NodeKind::Text(text),
                ..
            }) = self.nodes.get(first_child.index())
            {
                if !text.contains('\r') {
                    return Some(Cow::Borrowed(text));
                }
            }
        }

        let maximum_bytes = maximum_bytes.min(DEFAULT_MAX_DOCUMENT_STRING_BYTES);
        let capacity_limit = maximum_bytes.saturating_add(4);
        let mut value = String::new();
        let mut pending_carriage_return = false;
        let mut overflow_character = None;
        let mut source_bytes = 0_usize;
        let mut current = Some(first_child);
        'subtree: while let Some(node_id) = current {
            if let Some(Node {
                kind: NodeKind::Text(text),
                ..
            }) = self.nodes.get(node_id.index())
            {
                source_bytes = source_bytes.saturating_add(text.len()).min(capacity_limit);
                let capacity_hint = value
                    .capacity()
                    .saturating_mul(2)
                    .max(source_bytes)
                    .min(capacity_limit);
                if capacity_hint > value.capacity() {
                    value.reserve_exact(capacity_hint.saturating_sub(value.len()));
                }
                for character in text.chars() {
                    if pending_carriage_return {
                        if value.len() == maximum_bytes {
                            overflow_character = Some('\n');
                            break 'subtree;
                        }
                        value.push('\n');
                        pending_carriage_return = false;
                        if character == '\n' {
                            continue;
                        }
                    }
                    if character == '\r' {
                        pending_carriage_return = true;
                    } else if value.len().saturating_add(character.len_utf8()) > maximum_bytes {
                        overflow_character = Some(character);
                        break 'subtree;
                    } else {
                        value.push(character);
                    }
                }
            }
            current = self.next_node_within_subtree(node_id, id);
        }

        if overflow_character.is_none() && pending_carriage_return {
            if value.len() == maximum_bytes {
                overflow_character = Some('\n');
            } else {
                value.push('\n');
            }
        }
        if let Some(character) = overflow_character {
            let prefix_end = value.len();
            value.push(character);
            let complete_grapheme_end = value
                .grapheme_indices(true)
                .take_while(|(start, grapheme)| start + grapheme.len() <= prefix_end)
                .map(|(start, grapheme)| start + grapheme.len())
                .last()
                .unwrap_or(0);
            value.truncate(complete_grapheme_end);
        }
        Some(Cow::Owned(value))
    }

    /// Sets the live value of a textarea without changing its child text.
    ///
    /// CRLF and lone CR are normalized to LF. The first write marks the value dirty even when it
    /// equals the current default; dirty bytes and retained capacity use the document's existing
    /// text-input budgets.
    pub fn set_textarea_value(&mut self, id: NodeId, value: &str) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if !element.tag_name.eq_ignore_ascii_case("textarea") {
            return Ok(false);
        }

        let current_dirty_value = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref);
        if current_dirty_value.is_some_and(|current| textarea_value_matches(current, value)) {
            return Ok(true);
        }
        let value_changed = !self
            .textarea_value_cow(id)
            .is_some_and(|current| textarea_value_matches(&current, value));
        let next_value_bytes = normalized_textarea_value_bytes(value);
        let previous_value_bytes = current_dirty_value.map_or(0, str::len);
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_value_bytes)
            .and_then(|bytes| bytes.checked_add(next_value_bytes))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let current_value_capacity = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_ref)
            .map_or(0, String::capacity);
        let reuse_value_buffer =
            current_dirty_value.is_some() && current_value_capacity >= next_value_bytes;
        let replacement_value = if reuse_value_buffer {
            None
        } else {
            let mut normalized = String::with_capacity(next_value_bytes);
            append_normalized_textarea_text(value, &mut normalized);
            Some(normalized)
        };
        let next_value_buffer_capacity_bytes = if let Some(replacement) = &replacement_value {
            self.text_input_value_buffer_capacity_bytes
                .checked_sub(current_value_capacity)
                .and_then(|bytes| bytes.checked_add(replacement.capacity()))
                .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
                .ok_or(DomError::TextInputValueCapacityLimitExceeded)?
        } else {
            self.text_input_value_buffer_capacity_bytes
        };
        let next_revision = self.next_mutation_revision()?;
        if self.text_input_values.len() < self.nodes.len() {
            self.text_input_values.resize(self.nodes.len(), None);
        }
        let slot = &mut self.text_input_values[id.index()];
        if reuse_value_buffer {
            let current = slot
                .as_mut()
                .expect("a reusable value buffer has a dirty slot");
            current.clear();
            append_normalized_textarea_text(value, current);
        } else {
            *slot = replacement_value;
        }
        if value_changed {
            self.store_text_input_caret_offset(id, next_value_bytes);
            self.store_text_input_selection_anchor_offset(id, None);
        }
        self.string_payload_bytes = next_string_payload_bytes;
        self.text_input_value_buffer_capacity_bytes = next_value_buffer_capacity_bytes;
        self.mutation_revision = next_revision;
        self.textarea_value_revisions
            .get_or_insert_with(|| Box::new(TextareaValueRevisions::default()))
            .values
            .insert(id, next_revision);
        Ok(true)
    }

    /// Returns the insertion caret's UTF-8 byte offset in a supported text input or textarea.
    ///
    /// A control without an explicitly moved caret reports its value start. The offset is always
    /// an extended-grapheme boundary in the normalized live value.
    #[must_use]
    pub fn text_input_caret_offset(&self, id: NodeId) -> Option<usize> {
        let node = self.nodes.get(id.index())?;
        let NodeKind::Element(element) = &node.kind else {
            return None;
        };
        (is_text_input(element) || is_textarea(element)).then(|| {
            self.text_input_caret_states
                .get(id.index())
                .and_then(|state| state.offset)
                .map_or(0, |offset| offset as usize)
        })
    }

    /// Returns the retained horizontal caret position for visual textarea navigation.
    #[must_use]
    pub fn text_input_preferred_vertical_x(&self, id: NodeId) -> Option<f32> {
        self.text_input_value_cow(id)?;
        self.text_input_caret_states
            .get(id.index())?
            .preferred_vertical_x_bits
            .map(f32::from_bits)
            .filter(|x| x.is_finite())
    }

    /// Returns the retained first visual row for a textarea's bounded scroll window.
    #[must_use]
    pub fn textarea_scroll_top_visual_line(&self, id: NodeId) -> Option<usize> {
        self.textarea_scroll_top_visual_line_offset(id)
            .map(|line| line.floor() as usize)
    }

    /// Returns the retained fractional visual-row offset for a textarea's scroll window.
    #[must_use]
    pub fn textarea_scroll_top_visual_line_offset(&self, id: NodeId) -> Option<f32> {
        self.nodes
            .get(id.index())
            .is_some_and(
                |node| matches!(&node.kind, NodeKind::Element(element) if is_textarea(element)),
            )
            .then(|| {
                self.text_input_caret_states
                    .get(id.index())
                    .and_then(|state| state.textarea_scroll_top_visual_line)
                    .filter(|line| line.is_finite() && *line >= 0.0)
                    .unwrap_or(0.0)
            })
    }

    /// Applies a bounded textarea wheel delta measured in visual rows.
    ///
    /// Fractional movement is retained without advancing the document revision until it changes
    /// the visible row, avoiding a layout snapshot for every small trackpad sample.
    pub fn scroll_textarea_visual_lines_by(
        &mut self,
        id: NodeId,
        delta_visual_lines: f32,
        maximum_top_visual_line: usize,
    ) -> Result<bool, DomError> {
        if !self.nodes.get(id.index()).is_some_and(
            |node| matches!(&node.kind, NodeKind::Element(element) if is_textarea(element)),
        ) || !delta_visual_lines.is_finite()
        {
            return Ok(false);
        }
        let previous_state = self
            .text_input_caret_states
            .get(id.index())
            .copied()
            .unwrap_or_default();
        let previous = previous_state
            .textarea_scroll_top_visual_line
            .filter(|line| line.is_finite() && *line >= 0.0)
            .unwrap_or(0.0);
        let maximum = maximum_top_visual_line as f32;
        let next = (previous + delta_visual_lines).clamp(0.0, maximum);
        if next == previous {
            return Ok(false);
        }
        let visible_row_changed = next.floor() != previous.floor();
        let revision = visible_row_changed
            .then(|| self.next_mutation_revision())
            .transpose()?;
        self.store_textarea_scroll_top_visual_line(id, Some(next));
        if let Some(revision) = revision {
            self.mutation_revision = revision;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Returns the ordered selected UTF-8 byte range for a supported text input or textarea.
    ///
    /// Both endpoints are extended grapheme boundaries. Collapsed selections return `None`.
    #[must_use]
    pub fn text_input_selection_range(&self, id: NodeId) -> Option<(usize, usize)> {
        let anchor = self
            .text_input_caret_states
            .get(id.index())
            .and_then(|state| state.selection_anchor)? as usize;
        let focus = self.text_input_caret_offset(id)?;
        (anchor != focus).then_some((anchor.min(focus), anchor.max(focus)))
    }

    /// Returns selection endpoints as UTF-16 code-unit offsets for a supported text control.
    ///
    /// A collapsed selection returns the caret offset twice. The conversion reads the existing
    /// grapheme-safe UTF-8 state and does not retain JavaScript-specific selection data.
    #[must_use]
    pub fn text_input_selection_offsets_utf16(&self, id: NodeId) -> Option<(usize, usize)> {
        let value = self.text_input_value_cow(id)?;
        let (start, end) = match self.text_input_selection_range(id) {
            Some(range) => range,
            None => {
                let caret = self.text_input_caret_offset(id)?;
                (caret, caret)
            }
        };
        let prefix = value.get(..start)?;
        let selected = value.get(start..end)?;
        let start_utf16 = prefix.encode_utf16().count();
        Some((start_utf16, start_utf16 + selected.encode_utf16().count()))
    }

    /// Returns whether a non-collapsed text-input selection has its anchor after its focus.
    #[must_use]
    pub fn text_input_selection_is_backward(&self, id: NodeId) -> Option<bool> {
        let focus = self.text_input_caret_offset(id)?;
        let anchor = self
            .text_input_caret_states
            .get(id.index())
            .and_then(|state| state.selection_anchor)
            .map_or(focus, |offset| offset as usize);
        Some(anchor > focus)
    }

    /// Returns the stored selection direction for a supported text-state input.
    #[must_use]
    pub fn text_input_selection_direction(
        &self,
        id: NodeId,
    ) -> Option<TextInputSelectionDirection> {
        self.text_input_value_cow(id)?;
        Some(
            self.text_input_caret_states
                .get(id.index())
                .map(|state| state.selection_direction)
                .unwrap_or_default(),
        )
    }

    /// Sets selection endpoints from UTF-16 code-unit offsets for a supported text control.
    ///
    /// Offsets are clamped to the sanitized live value and snap to the preceding extended
    /// grapheme boundary. Collapsed ranges use the end offset. The DOM retains UTF-8 anchor and
    /// focus offsets plus the requested direction.
    pub fn set_text_input_selection_offsets_utf16(
        &mut self,
        id: NodeId,
        start: usize,
        end: usize,
        direction: TextInputSelectionDirection,
    ) -> Result<bool, DomError> {
        let Some(value) = self.text_input_value_cow(id) else {
            return Ok(false);
        };
        let value = value.as_ref();
        let value_length = value.encode_utf16().count();
        let start = text_input_grapheme_byte_offset_for_utf16(value, start.min(value_length));
        let end = text_input_grapheme_byte_offset_for_utf16(value, end.min(value_length));
        let (anchor, focus) = if end <= start {
            (end, end)
        } else if direction == TextInputSelectionDirection::Backward {
            (end, start)
        } else {
            (start, end)
        };
        self.set_text_input_selection_offsets_with_direction(id, anchor, focus, direction)
    }

    /// Updates selection direction while preserving the ordered endpoints.
    pub fn set_text_input_selection_direction(
        &mut self,
        id: NodeId,
        direction: TextInputSelectionDirection,
    ) -> Result<bool, DomError> {
        let Some((start, end)) = self.text_input_selection_offsets_utf16(id) else {
            return Ok(false);
        };
        self.set_text_input_selection_offsets_utf16(id, start, end, direction)
    }

    /// Updates `selectionStart` while preserving the current ordered end and orientation.
    pub fn set_text_input_selection_start_utf16(
        &mut self,
        id: NodeId,
        start: usize,
    ) -> Result<bool, DomError> {
        let Some((_, current_end)) = self.text_input_selection_offsets_utf16(id) else {
            return Ok(false);
        };
        let direction = self.text_input_selection_direction(id).unwrap_or_default();
        self.set_text_input_selection_offsets_utf16(id, start, start.max(current_end), direction)
    }

    /// Updates `selectionEnd` while preserving the current ordered start and orientation.
    pub fn set_text_input_selection_end_utf16(
        &mut self,
        id: NodeId,
        end: usize,
    ) -> Result<bool, DomError> {
        let Some((current_start, _)) = self.text_input_selection_offsets_utf16(id) else {
            return Ok(false);
        };
        let direction = self.text_input_selection_direction(id).unwrap_or_default();
        self.set_text_input_selection_offsets_utf16(id, current_start, end, direction)
    }

    /// Moves the insertion caret by grapheme boundaries or to a value endpoint.
    ///
    /// Returns `false` for unsupported inputs and when the caret does not move.
    pub fn move_text_input_caret(
        &mut self,
        id: NodeId,
        movement: TextInputCaretMove,
    ) -> Result<bool, DomError> {
        self.move_text_input_caret_with_selection(id, movement, false)
    }

    /// Moves a text-control caret and optionally extends its selection from the current anchor.
    ///
    /// Without extension, Left and Right collapse a non-empty selection to the corresponding
    /// edge. Home and End move to the current line boundary for textareas and to a value endpoint
    /// for inputs. Up and Down preserve the grapheme column across textarea hard lines.
    pub fn move_text_input_caret_with_selection(
        &mut self,
        id: NodeId,
        movement: TextInputCaretMove,
        extend_selection: bool,
    ) -> Result<bool, DomError> {
        let Some(value) = self.text_input_value_cow(id) else {
            return Ok(false);
        };
        let value = value.as_ref();
        let current = self
            .text_input_caret_offset(id)
            .expect("the text input value belongs to a supported input");
        let is_textarea = self.nodes.get(id.index()).is_some_and(
            |node| matches!(&node.kind, NodeKind::Element(element) if is_textarea(element)),
        );
        if !is_textarea && matches!(movement, TextInputCaretMove::Up | TextInputCaretMove::Down) {
            return Ok(false);
        }
        let current_anchor = self
            .text_input_caret_states
            .get(id.index())
            .and_then(|state| state.selection_anchor)
            .map(|offset| offset as usize);
        let preferred_vertical_column =
            matches!(movement, TextInputCaretMove::Up | TextInputCaretMove::Down).then(|| {
                self.text_input_caret_states
                    .get(id.index())
                    .and_then(|state| state.preferred_vertical_column)
                    .map_or_else(
                        || textarea_grapheme_column(value, current),
                        |column| column as usize,
                    )
            });
        let next = if !extend_selection {
            match (current_anchor, movement) {
                (Some(anchor), TextInputCaretMove::Left) if anchor != current => {
                    anchor.min(current)
                }
                (Some(anchor), TextInputCaretMove::Right) if anchor != current => {
                    anchor.max(current)
                }
                _ => match movement {
                    TextInputCaretMove::Left => value
                        .grapheme_indices(true)
                        .rfind(|(start, _)| *start < current)
                        .map_or(0, |(start, _)| start),
                    TextInputCaretMove::Right => value
                        .grapheme_indices(true)
                        .find(|(start, _)| *start >= current)
                        .map_or(value.len(), |(start, grapheme)| start + grapheme.len()),
                    TextInputCaretMove::Up => move_textarea_caret_vertically(
                        value,
                        current,
                        false,
                        preferred_vertical_column.unwrap_or_default(),
                    ),
                    TextInputCaretMove::Down => move_textarea_caret_vertically(
                        value,
                        current,
                        true,
                        preferred_vertical_column.unwrap_or_default(),
                    ),
                    TextInputCaretMove::Home if is_textarea => {
                        textarea_line_bounds(value, current).0
                    }
                    TextInputCaretMove::End if is_textarea => {
                        textarea_line_bounds(value, current).1
                    }
                    TextInputCaretMove::Home => 0,
                    TextInputCaretMove::End => value.len(),
                },
            }
        } else {
            match movement {
                TextInputCaretMove::Left => value
                    .grapheme_indices(true)
                    .rfind(|(start, _)| *start < current)
                    .map_or(0, |(start, _)| start),
                TextInputCaretMove::Right => value
                    .grapheme_indices(true)
                    .find(|(start, _)| *start >= current)
                    .map_or(value.len(), |(start, grapheme)| start + grapheme.len()),
                TextInputCaretMove::Up => move_textarea_caret_vertically(
                    value,
                    current,
                    false,
                    preferred_vertical_column.unwrap_or_default(),
                ),
                TextInputCaretMove::Down => move_textarea_caret_vertically(
                    value,
                    current,
                    true,
                    preferred_vertical_column.unwrap_or_default(),
                ),
                TextInputCaretMove::Home if is_textarea => textarea_line_bounds(value, current).0,
                TextInputCaretMove::End if is_textarea => textarea_line_bounds(value, current).1,
                TextInputCaretMove::Home => 0,
                TextInputCaretMove::End => value.len(),
            }
        };
        let next_anchor = if extend_selection {
            current_anchor
                .or(Some(current))
                .filter(|anchor| *anchor != next)
        } else {
            None
        };
        let next_direction = match next_anchor {
            Some(anchor) if anchor < next => TextInputSelectionDirection::Forward,
            Some(_) => TextInputSelectionDirection::Backward,
            None => TextInputSelectionDirection::None,
        };
        if next == current
            && next_anchor == current_anchor
            && self.text_input_selection_direction(id) == Some(next_direction)
        {
            self.store_text_input_preferred_vertical_column(id, preferred_vertical_column);
            return Ok(false);
        }
        let revision = self.next_mutation_revision()?;
        self.store_text_input_caret_offset(id, next);
        self.store_text_input_selection_anchor_offset(id, next_anchor);
        self.store_text_input_selection_direction(id, next_direction);
        self.store_text_input_preferred_vertical_column(id, preferred_vertical_column);
        self.mutation_revision = revision;
        Ok(true)
    }

    /// Places a textarea caret at a layout-resolved visual-row offset and retains its X position.
    pub fn set_textarea_visual_caret_with_selection(
        &mut self,
        id: NodeId,
        focus: usize,
        extend_selection: bool,
        preferred_x: f32,
    ) -> Result<bool, DomError> {
        self.set_textarea_visual_caret_with_scroll_and_selection(
            id,
            focus,
            extend_selection,
            preferred_x,
            None,
        )
    }

    /// Places a textarea caret and applies the scroll window resolved from current layout.
    pub fn set_textarea_visual_caret_with_scroll_and_selection(
        &mut self,
        id: NodeId,
        focus: usize,
        extend_selection: bool,
        preferred_x: f32,
        scroll_top_visual_line: Option<usize>,
    ) -> Result<bool, DomError> {
        if !self.nodes.get(id.index()).is_some_and(
            |node| matches!(&node.kind, NodeKind::Element(element) if is_textarea(element)),
        ) || !preferred_x.is_finite()
        {
            return Ok(false);
        }
        let scroll_top_visual_line = scroll_top_visual_line
            .map(u32::try_from)
            .transpose()
            .map_err(|_| DomError::InvalidTextInputCaretOffset)?;
        let previous_state = self.text_input_caret_states.get(id.index()).copied();
        let previous_preferred_x = previous_state
            .and_then(|state| state.preferred_vertical_x_bits)
            .map(f32::from_bits);
        let previous_scroll_top =
            previous_state.and_then(|state| state.textarea_scroll_top_visual_line);
        let previous_preferred_column =
            previous_state.and_then(|state| state.preferred_vertical_column);
        let current = self
            .text_input_caret_offset(id)
            .expect("the textarea value belongs to a supported text input");
        let selection_anchor = self
            .text_input_caret_states
            .get(id.index())
            .and_then(|state| state.selection_anchor)
            .map_or(current, |offset| offset as usize);
        let anchor = if extend_selection {
            selection_anchor
        } else {
            focus
        };
        let changed = self.set_text_input_selection_offsets(id, anchor, focus)?;
        let desired_preferred_x = Some(preferred_x.to_bits());
        let metadata_changed = previous_preferred_x.map(f32::to_bits) != desired_preferred_x
            || scroll_top_visual_line.is_some_and(|line| previous_scroll_top != Some(line as f32))
            || previous_preferred_column.is_some();
        if metadata_changed && !changed {
            let revision = match self.next_mutation_revision() {
                Ok(revision) => revision,
                Err(error) => {
                    if let (Some(previous_state), Some(state)) = (
                        previous_state,
                        self.text_input_caret_states.get_mut(id.index()),
                    ) {
                        *state = previous_state;
                    }
                    return Err(error);
                }
            };
            self.mutation_revision = revision;
        }
        self.store_text_input_preferred_vertical_x(id, Some(preferred_x));
        if let Some(scroll_top_visual_line) = scroll_top_visual_line {
            self.store_textarea_scroll_top_visual_line(id, Some(scroll_top_visual_line as f32));
        }
        Ok(changed || metadata_changed)
    }

    /// Places the insertion caret at a UTF-8 byte offset on an extended grapheme boundary.
    ///
    /// Returns `false` for nodes and input types outside the supported text-input subset and
    /// when the caret is already at `offset` with no active selection.
    pub fn set_text_input_caret_offset(
        &mut self,
        id: NodeId,
        offset: usize,
    ) -> Result<bool, DomError> {
        let Some(value) = self.text_input_value_cow(id) else {
            return Ok(false);
        };
        let value = value.as_ref();
        if offset > value.len()
            || !value.is_char_boundary(offset)
            || (offset != value.len()
                && !value
                    .grapheme_indices(true)
                    .any(|(start, _)| start == offset))
        {
            return Err(DomError::InvalidTextInputCaretOffset);
        }
        if self.text_input_caret_offset(id) == Some(offset)
            && self
                .text_input_caret_states
                .get(id.index())
                .is_none_or(|state| state.selection_anchor.is_none())
            && self.text_input_selection_direction(id) == Some(TextInputSelectionDirection::None)
        {
            self.store_text_input_preferred_vertical_column(id, None);
            return Ok(false);
        }

        let revision = self.next_mutation_revision()?;
        self.store_text_input_caret_offset(id, offset);
        self.store_text_input_selection_anchor_offset(id, None);
        self.mutation_revision = revision;
        Ok(true)
    }

    /// Sets a supported text control's selection endpoints on extended grapheme boundaries.
    ///
    /// Equal endpoints produce a collapsed selection. Returns `false` for unsupported inputs or
    /// when the requested range already matches the live selection.
    pub fn set_text_input_selection_offsets(
        &mut self,
        id: NodeId,
        anchor: usize,
        focus: usize,
    ) -> Result<bool, DomError> {
        let direction = match anchor.cmp(&focus) {
            std::cmp::Ordering::Less => TextInputSelectionDirection::Forward,
            std::cmp::Ordering::Equal => TextInputSelectionDirection::None,
            std::cmp::Ordering::Greater => TextInputSelectionDirection::Backward,
        };
        self.set_text_input_selection_offsets_with_direction(id, anchor, focus, direction)
    }

    fn set_text_input_selection_offsets_with_direction(
        &mut self,
        id: NodeId,
        anchor: usize,
        focus: usize,
        direction: TextInputSelectionDirection,
    ) -> Result<bool, DomError> {
        let Some(value) = self.text_input_value_cow(id) else {
            return Ok(false);
        };
        let value = value.as_ref();
        if anchor > value.len() || focus > value.len() {
            return Err(DomError::InvalidTextInputCaretOffset);
        }
        let mut anchor_is_boundary = anchor == 0 || anchor == value.len();
        let mut focus_is_boundary = focus == 0 || focus == value.len();
        if !anchor_is_boundary || !focus_is_boundary {
            let last_offset = anchor.max(focus);
            for (start, _) in value.grapheme_indices(true) {
                anchor_is_boundary |= start == anchor;
                focus_is_boundary |= start == focus;
                if anchor_is_boundary && focus_is_boundary || start > last_offset {
                    break;
                }
            }
        }
        if !anchor_is_boundary || !focus_is_boundary {
            return Err(DomError::InvalidTextInputCaretOffset);
        }
        let next_anchor = (anchor != focus).then_some(anchor);
        let current_anchor = self
            .text_input_caret_states
            .get(id.index())
            .and_then(|state| state.selection_anchor)
            .map(|offset| offset as usize);
        if self.text_input_caret_offset(id) == Some(focus)
            && current_anchor == next_anchor
            && self.text_input_selection_direction(id) == Some(direction)
        {
            self.store_text_input_preferred_vertical_column(id, None);
            return Ok(false);
        }

        let revision = self.next_mutation_revision()?;
        self.store_text_input_caret_offset(id, focus);
        self.store_text_input_selection_anchor_offset(id, next_anchor);
        self.store_text_input_selection_direction(id, direction);
        self.mutation_revision = revision;
        Ok(true)
    }

    /// Selects the full live value of a supported text input or textarea.
    ///
    /// Returns `false` for nodes and input types outside this bounded text-input subset, or when
    /// the full value is already selected.
    pub fn select_all_text_input_value(&mut self, id: NodeId) -> Result<bool, DomError> {
        let Some(value_length) = self.text_input_value_cow(id).map(|value| value.len()) else {
            return Ok(false);
        };
        self.set_text_input_selection_offsets_with_direction(
            id,
            0,
            value_length,
            TextInputSelectionDirection::None,
        )
    }

    /// Sets the live value of a supported HTML text-state input or textarea without changing its
    /// default source. Input CR/LF are stripped and textarea line endings normalize to LF. The
    /// first write marks the value dirty even when it equals the current default; dirty payload
    /// bytes count against the document string limit.
    pub fn set_text_input_value(&mut self, id: NodeId, value: &str) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if is_textarea(element) {
            return self.set_textarea_value(id, value);
        }
        if !is_text_input(element) {
            return Ok(false);
        }

        let current_dirty_value = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref);
        if current_dirty_value.is_some_and(|current| text_input_value_matches(current, value)) {
            return Ok(true);
        }
        let value_changed = {
            let current_value = self
                .text_input_value_cow(id)
                .expect("the element is a supported text input");
            !text_input_value_matches(&current_value, value)
        };

        let next_value_bytes = sanitized_text_input_value_bytes(value);
        let previous_value_bytes = current_dirty_value.map_or(0, str::len);
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_value_bytes)
            .and_then(|bytes| bytes.checked_add(next_value_bytes))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let current_value_capacity = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_ref)
            .map_or(0, String::capacity);
        let reuse_value_buffer =
            current_dirty_value.is_some() && current_value_capacity >= next_value_bytes;
        let replacement_value = (!reuse_value_buffer).then(|| sanitize_text_input_value(value));
        let next_value_buffer_capacity_bytes = if let Some(replacement) = &replacement_value {
            self.text_input_value_buffer_capacity_bytes
                .checked_sub(current_value_capacity)
                .and_then(|bytes| bytes.checked_add(replacement.capacity()))
                .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
                .ok_or(DomError::TextInputValueCapacityLimitExceeded)?
        } else {
            self.text_input_value_buffer_capacity_bytes
        };
        let next_revision = self.next_mutation_revision()?;
        if self.text_input_values.len() < self.nodes.len() {
            self.text_input_values.resize(self.nodes.len(), None);
        }
        let slot = &mut self.text_input_values[id.index()];
        if reuse_value_buffer {
            let current = slot
                .as_mut()
                .expect("a reusable value buffer has a dirty slot");
            current.clear();
            current.extend(
                value
                    .chars()
                    .filter(|character| !matches!(*character, '\r' | '\n')),
            );
        } else {
            *slot = replacement_value;
        }
        if value_changed {
            self.store_text_input_caret_offset(id, next_value_bytes);
            self.store_text_input_selection_anchor_offset(id, None);
        }
        self.string_payload_bytes = next_string_payload_bytes;
        self.text_input_value_buffer_capacity_bytes = next_value_buffer_capacity_bytes;
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Appends committed text to the end of an existing text input or textarea.
    ///
    /// CR/LF-only commits are ignored. The insertion caret moves to the new value end.
    pub fn append_text_input_value(&mut self, id: NodeId, text: &str) -> Result<bool, DomError> {
        self.insert_text_input_value(id, text, true)
    }

    /// Inserts committed text at the current caret in an existing text input or textarea.
    ///
    /// The live value uses the same payload and retained-capacity limits as
    /// [`Self::set_text_input_value`]. Text inputs ignore CR/LF-only commits; textarea preserves
    /// normalized line breaks. Returns `false` when no supported text-control value changes.
    pub fn insert_text_input_value_at_caret(
        &mut self,
        id: NodeId,
        text: &str,
    ) -> Result<bool, DomError> {
        self.insert_text_input_value(id, text, false)
    }

    fn insert_text_input_value(
        &mut self,
        id: NodeId,
        text: &str,
        append_to_end: bool,
    ) -> Result<bool, DomError> {
        let Some(node) = self.nodes.get(id.index()) else {
            return Ok(false);
        };
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        let textarea = is_textarea(element);
        if !textarea && !is_text_input(element) {
            return Ok(false);
        }

        let current_dirty_value = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref);
        let current_value = self
            .text_input_value_cow(id)
            .expect("the node is a supported text control");
        let current_value_bytes = current_value.len();
        let sanitized_text = if textarea {
            if text.contains('\r') {
                let mut normalized = String::with_capacity(text.len());
                append_normalized_textarea_text(text, &mut normalized);
                Cow::Owned(normalized)
            } else {
                Cow::Borrowed(text)
            }
        } else if text.bytes().any(|byte| matches!(byte, b'\r' | b'\n')) {
            Cow::Owned(sanitize_text_input_value(text))
        } else {
            Cow::Borrowed(text)
        };
        let appended_value_bytes = sanitized_text.len();
        if appended_value_bytes == 0 {
            return Ok(false);
        }
        let (insertion_offset, selection_end) = if append_to_end {
            (current_value_bytes, current_value_bytes)
        } else if let Some((start, end)) = self.text_input_selection_range(id) {
            (start.min(current_value_bytes), end.min(current_value_bytes))
        } else {
            let caret = self
                .text_input_caret_offset(id)
                .expect("the input was checked before reading its caret")
                .min(current_value_bytes);
            (caret, caret)
        };
        let replaced_value_bytes = selection_end.saturating_sub(insertion_offset);
        if !append_to_end && replaced_value_bytes == appended_value_bytes {
            let current_value = self
                .text_input_value_cow(id)
                .expect("the input was checked before reading its value");
            let replacement_is_identical = current_value
                .get(insertion_offset..selection_end)
                .is_some_and(|selected| selected == sanitized_text.as_ref());
            if replacement_is_identical {
                let collapsed_caret = grapheme_boundary_at_or_after(
                    current_value.as_ref(),
                    insertion_offset + appended_value_bytes,
                );
                let selection_is_active = self.text_input_selection_range(id).is_some();
                let caret_changed = self.text_input_caret_offset(id) != Some(collapsed_caret);
                if selection_is_active || caret_changed {
                    let next_revision = self.next_mutation_revision()?;
                    self.store_text_input_caret_offset(id, collapsed_caret);
                    self.store_text_input_selection_anchor_offset(id, None);
                    self.mutation_revision = next_revision;
                }
                return Ok(false);
            }
        }
        let next_value_bytes = current_value_bytes
            .checked_sub(replaced_value_bytes)
            .and_then(|bytes| bytes.checked_add(appended_value_bytes))
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let previous_value_bytes = current_dirty_value.map_or(0, str::len);
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_sub(previous_value_bytes)
            .and_then(|bytes| bytes.checked_add(next_value_bytes))
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let current_value_capacity = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_ref)
            .map_or(0, String::capacity);
        let reuse_value_buffer =
            current_dirty_value.is_some() && current_value_capacity >= next_value_bytes;
        let replacement_value = if reuse_value_buffer {
            None
        } else {
            let mut value = String::with_capacity(next_value_bytes);
            value.push_str(&current_value);
            value.replace_range(insertion_offset..selection_end, &sanitized_text);
            Some(value)
        };
        let next_value_buffer_capacity_bytes = if let Some(replacement) = &replacement_value {
            self.text_input_value_buffer_capacity_bytes
                .checked_sub(current_value_capacity)
                .and_then(|bytes| bytes.checked_add(replacement.capacity()))
                .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
                .ok_or(DomError::TextInputValueCapacityLimitExceeded)?
        } else {
            self.text_input_value_buffer_capacity_bytes
        };
        let next_revision = self.next_mutation_revision()?;
        if self.text_input_values.len() < self.nodes.len() {
            self.text_input_values.resize(self.nodes.len(), None);
        }
        let slot = &mut self.text_input_values[id.index()];
        if reuse_value_buffer {
            let current = slot
                .as_mut()
                .expect("a reusable value buffer has a dirty slot");
            current.replace_range(insertion_offset..selection_end, &sanitized_text);
        } else {
            *slot = replacement_value;
        }
        let inserted_offset = insertion_offset + appended_value_bytes;
        let caret_offset = {
            let current_value = self.text_input_values[id.index()]
                .as_deref()
                .expect("committed text leaves the input value dirty");
            grapheme_boundary_at_or_after(current_value, inserted_offset)
        };
        self.store_text_input_caret_offset(id, caret_offset);
        self.store_text_input_selection_anchor_offset(id, None);
        self.string_payload_bytes = next_string_payload_bytes;
        self.text_input_value_buffer_capacity_bytes = next_value_buffer_capacity_bytes;
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Removes the grapheme cluster immediately before a text control's insertion caret.
    ///
    /// A dirty value is truncated in place and retains its existing bounded buffer capacity.
    /// Returns `false` for unsupported nodes and when the caret is at the value start.
    pub fn delete_text_input_grapheme_backward(&mut self, id: NodeId) -> Result<bool, DomError> {
        self.delete_text_input_grapheme_at_caret(id, false)
    }

    /// Removes the grapheme cluster immediately after a text control's insertion caret.
    ///
    /// A dirty value is updated in place and retains its existing bounded buffer capacity.
    /// Returns `false` for unsupported nodes and when the caret is at the value end.
    pub fn delete_text_input_grapheme_forward(&mut self, id: NodeId) -> Result<bool, DomError> {
        self.delete_text_input_grapheme_at_caret(id, true)
    }

    fn delete_text_input_grapheme_at_caret(
        &mut self,
        id: NodeId,
        forward: bool,
    ) -> Result<bool, DomError> {
        let Some(current_value) = self.text_input_value_cow(id) else {
            return Ok(false);
        };

        let dirty_value = self
            .text_input_values
            .get(id.index())
            .and_then(Option::as_deref);
        let current_value = current_value.as_ref();
        let caret_offset = self
            .text_input_caret_offset(id)
            .expect("the supported text control has a caret")
            .min(current_value.len());
        let delete_range = self.text_input_selection_range(id).or_else(|| {
            if forward {
                current_value
                    .grapheme_indices(true)
                    .find(|(start, _)| *start == caret_offset)
                    .map(|(start, grapheme)| (start, start + grapheme.len()))
            } else {
                current_value
                    .grapheme_indices(true)
                    .rfind(|(start, _)| *start < caret_offset)
                    .map(|(start, _)| (start, caret_offset))
            }
        });
        let Some((delete_from, delete_to)) = delete_range else {
            return Ok(false);
        };
        let removed_bytes = delete_to - delete_from;

        if dirty_value.is_some() {
            let next_payload_bytes = self
                .string_payload_bytes
                .checked_sub(removed_bytes)
                .ok_or(DomError::StringPayloadLimitExceeded)?;
            let next_revision = self.next_mutation_revision()?;
            let current_value = self
                .text_input_values
                .get_mut(id.index())
                .and_then(Option::as_mut)
                .expect("the input retains its dirty value slot");
            current_value.replace_range(delete_from..delete_to, "");
            self.store_text_input_caret_offset(id, delete_from);
            self.store_text_input_selection_anchor_offset(id, None);
            self.string_payload_bytes = next_payload_bytes;
            self.mutation_revision = next_revision;
            return Ok(true);
        }

        let mut value = current_value.to_owned();
        value.replace_range(delete_from..delete_to, "");
        self.set_text_input_value(id, &value)?;
        self.store_text_input_caret_offset(id, delete_from);
        self.store_text_input_selection_anchor_offset(id, None);
        Ok(true)
    }

    /// Returns whether a supported form control is disabled by itself or an ancestor fieldset.
    ///
    /// Supported controls include buttons, supported inputs, textareas and single-selects. The
    /// first legend element child of each disabled fieldset exempts its descendants from that
    /// fieldset's disabled state. Returns `None` for other nodes and unsupported controls.
    #[must_use]
    pub fn supported_form_control_is_disabled(&self, id: NodeId) -> Option<bool> {
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        if !(is_checkbox_input(element)
            || is_radio_input(element)
            || is_button_input(element)
            || is_text_input(element)
            || is_textarea(element)
            || is_supported_single_select(element)
            || element.tag_name.eq_ignore_ascii_case("button"))
        {
            return None;
        }
        if has_attribute(element, "disabled") {
            return Some(true);
        }

        let mut child = id;
        let mut parent = node.parent();
        while let Some(parent_id) = parent {
            let parent_node = self.node(parent_id)?;
            if let NodeKind::Element(element) = parent_node.kind() {
                if element.tag_name.eq_ignore_ascii_case("fieldset")
                    && has_attribute(element, "disabled")
                {
                    let first_legend = self.children(parent_id).find(|child_id| {
                        self.node(*child_id).is_some_and(|candidate| {
                            matches!(candidate.kind(), NodeKind::Element(legend)
                                if legend.tag_name.eq_ignore_ascii_case("legend"))
                        })
                    });
                    if first_legend != Some(child) {
                        return Some(true);
                    }
                }
            }
            child = parent_id;
            parent = parent_node.parent();
        }
        Some(false)
    }

    /// Resolves the reset-form owner for a click targeting a reset button or input.
    ///
    /// The nearest button or reset input decides activation. Its current `type` and `form`
    /// attributes are read when called, after click listeners may have changed them. Connected
    /// explicit `form` IDs use the first same-tree element in tree order; a missing, empty or
    /// non-form first match blocks ancestor fallback. Detached controls retain the bounded
    /// ancestor-form behavior used by resettable controls.
    #[must_use]
    pub fn reset_control_form_owner_for_activation(&self, target: NodeId) -> Option<NodeId> {
        let mut current = Some(target);
        while let Some(node_id) = current {
            let node = self.node(node_id)?;
            if let NodeKind::Element(element) = node.kind() {
                if element.tag_name.eq_ignore_ascii_case("button") {
                    if !element_attribute_value(element, "type")
                        .is_some_and(|value| value.eq_ignore_ascii_case("reset"))
                    {
                        return None;
                    }
                    if self.is_within_disabled_supported_form_control(node_id) {
                        return None;
                    }
                    return self.form_associated_control_owner(node_id);
                }
                if is_reset_input(element) {
                    if self.is_within_disabled_supported_form_control(node_id) {
                        return None;
                    }
                    return self.form_associated_control_owner(node_id);
                }
            }
            current = node.parent();
        }
        None
    }

    /// Captures the activation control for a click before its listeners can mutate the tree.
    #[must_use]
    pub fn reset_control_activation_target(&self, target: NodeId) -> Option<NodeId> {
        let mut current = Some(target);
        while let Some(node_id) = current {
            let node = self.node(node_id)?;
            if let NodeKind::Element(element) = node.kind() {
                if element.tag_name.eq_ignore_ascii_case("button") {
                    return Some(node_id);
                }
                if node_id == target && element.tag_name.eq_ignore_ascii_case("input") {
                    return Some(node_id);
                }
            }
            current = node.parent();
        }
        None
    }

    /// Creates a tree-ordered view of supported successful entries for an enabled submitter activation.
    ///
    /// The returned iterator includes named text inputs, textareas, checked checkboxes and radios,
    /// and only the activated submitter. The target may be a descendant of its submit button. It
    /// omits disabled controls, datalist descendants and unsupported control types. Connected
    /// explicit `form` references use the first matching ID in tree order. The iterator keeps only
    /// one bounded ancestry context per document node.
    pub fn form_submission_entries_for_activation(
        &self,
        activation_target: NodeId,
    ) -> Result<Option<FormSubmissionEntries<'_>>, DomError> {
        let Some(submitter) = self.form_submitter_for_activation(activation_target) else {
            return Ok(None);
        };
        let Some(NodeKind::Element(_)) = self.node(submitter).map(Node::kind) else {
            return Ok(None);
        };
        let Some(form) = self.form_associated_control_owner(submitter) else {
            return Ok(None);
        };
        self.form_submission_entries_for_form(form, Some(submitter), true)
    }

    /// Creates successful entries for a form captured before trusted submit-event dispatch.
    ///
    /// Use this after the event when the submitter or its form owner may have changed. The
    /// captured form must remain connected; entries reflect its current controls, and the
    /// submitter is included only if it is still among that form's associated controls.
    pub fn form_submission_entries_for_captured_submission(
        &self,
        form: NodeId,
        submitter: NodeId,
    ) -> Result<Option<FormSubmissionEntries<'_>>, DomError> {
        if self.tree_root(form) != Some(self.root())
            || !matches!(
                self.node(submitter).map(Node::kind),
                Some(NodeKind::Element(element))
                    if element.tag_name.eq_ignore_ascii_case("button")
                        || element.tag_name.eq_ignore_ascii_case("input")
            )
        {
            return Ok(None);
        }
        self.form_submission_entries_for_form(form, Some(submitter), false)
    }

    /// Creates successful entries for the no-button implicit-submission fallback.
    ///
    /// Returns no entries unless the connected supported text input has a form owner with no
    /// submit button and at most one blocking input field. No submitter entry is included.
    pub fn form_submission_entries_for_implicit_fallback(
        &self,
        text_input: NodeId,
    ) -> Result<Option<FormSubmissionEntries<'_>>, DomError> {
        let Some(ImplicitSubmissionInfo::NoSubmitButton {
            form,
            blocking_fields: 0..=1,
        }) = self.implicit_submission_info(text_input)?
        else {
            return Ok(None);
        };
        self.form_submission_entries_for_form(form, None, true)
    }

    /// Resolves the implicit-submission state for a supported single-line text input.
    ///
    /// The first owned submit button is returned even when disabled or unsupported for
    /// activation. If there is no submit button, the number of form-owned blocking input fields
    /// is counted and saturated at two. Explicit form ownership follows the first-ID-match rule.
    /// The bounded ancestry scratch is proportional to the document node limit.
    pub fn implicit_submission_info(
        &self,
        text_input: NodeId,
    ) -> Result<Option<ImplicitSubmissionInfo>, DomError> {
        let Some(NodeKind::Element(input)) = self.node(text_input).map(Node::kind) else {
            return Ok(None);
        };
        if !is_text_input(input) || self.tree_root(text_input) != Some(self.root()) {
            return Ok(None);
        }
        let Some(form) = self.form_associated_control_owner(text_input) else {
            return Ok(None);
        };
        let Some(NodeKind::Element(form_element)) = self.node(form).map(Node::kind) else {
            return Ok(None);
        };
        if !form_element.tag_name.eq_ignore_ascii_case("form") {
            return Ok(None);
        }

        let form_id = element_attribute_value(form_element, "id");
        let form_id_is_first_match =
            form_id.is_some_and(|id| self.first_element_with_id(id) == Some(form));
        let tree_root = self.root();
        let mut nearest_forms = Vec::new();
        nearest_forms
            .try_reserve_exact(self.nodes.len())
            .map_err(|_| DomError::FormSubmissionCapacityExceeded)?;
        nearest_forms.resize(self.nodes.len(), None);

        let mut blocking_fields = 0_u8;
        let mut current = Some(tree_root);
        while let Some(node_id) = current {
            let Some(node) = self.node(node_id) else {
                return Ok(None);
            };
            let parent_form = node
                .parent()
                .and_then(|parent| nearest_forms.get(parent.index()).copied().flatten());
            let Some(NodeKind::Element(element)) = self.node(node_id).map(Node::kind) else {
                nearest_forms[node_id.index()] = parent_form;
                current = self.next_node_within_subtree(node_id, tree_root);
                continue;
            };

            let owner = match element_attribute_value(element, "form") {
                Some(reference)
                    if !reference.is_empty()
                        && form_id_is_first_match
                        && form_id == Some(reference) =>
                {
                    Some(form)
                }
                Some(_) => None,
                None => parent_form,
            };
            let is_submit_button = if element.tag_name.eq_ignore_ascii_case("input") {
                input_type(element).is_some_and(|input_type| {
                    input_type.eq_ignore_ascii_case("submit")
                        || input_type.eq_ignore_ascii_case("image")
                })
            } else {
                self.is_form_submitter(node_id, element)
            };
            if owner == Some(form) && is_submit_button {
                return Ok(Some(ImplicitSubmissionInfo::DefaultButton {
                    form,
                    button: node_id,
                }));
            }
            if owner == Some(form)
                && element.tag_name.eq_ignore_ascii_case("input")
                && is_implicit_submission_blocking_input(element)
            {
                blocking_fields = blocking_fields.saturating_add(1).min(2);
            }

            nearest_forms[node_id.index()] = if element.tag_name.eq_ignore_ascii_case("form") {
                Some(node_id)
            } else {
                parent_form
            };
            current = self.next_node_within_subtree(node_id, tree_root);
        }

        Ok(Some(ImplicitSubmissionInfo::NoSubmitButton {
            form,
            blocking_fields,
        }))
    }

    /// Returns the first submit button in tree order for a supported single-line text input.
    ///
    /// The result may be disabled or unsupported for activation. Callers must not skip that
    /// default button to choose a later one. Explicit form ownership follows the first-ID-match
    /// rule. The bounded ancestry scratch is proportional to the document node limit.
    pub fn implicit_submission_default_button(
        &self,
        text_input: NodeId,
    ) -> Result<Option<NodeId>, DomError> {
        Ok(self
            .implicit_submission_info(text_input)?
            .and_then(ImplicitSubmissionInfo::default_button))
    }

    fn form_submission_entries_for_form(
        &self,
        form: NodeId,
        submitter: Option<NodeId>,
        require_current_submitter_owner: bool,
    ) -> Result<Option<FormSubmissionEntries<'_>>, DomError> {
        let Some(NodeKind::Element(form_element)) = self.node(form).map(Node::kind) else {
            return Ok(None);
        };
        if !form_element.tag_name.eq_ignore_ascii_case("form")
            || (require_current_submitter_owner
                && submitter.is_some_and(|submitter| {
                    self.form_associated_control_owner(submitter) != Some(form)
                }))
        {
            return Ok(None);
        }

        let tree_root = self.root();
        let mut contexts = Vec::new();
        contexts
            .try_reserve_exact(self.nodes.len())
            .map_err(|_| DomError::FormSubmissionCapacityExceeded)?;
        contexts.resize(self.nodes.len(), FormSubmissionContext::default());

        let form_id = element_attribute_value(form_element, "id");
        let form_id_is_first_match =
            form_id.is_some_and(|id| self.first_element_with_id(id) == Some(form));

        Ok(Some(FormSubmissionEntries {
            document: self,
            submitter,
            form,
            tree_root,
            current: Some(tree_root),
            contexts,
            form_id,
            form_id_is_first_match,
        }))
    }

    /// Resolves an enabled submit button at or above a trusted activation target.
    ///
    /// Disconnected, disabled, ordinary and command buttons are not submitters.
    #[must_use]
    pub fn form_submitter_for_activation(&self, activation_target: NodeId) -> Option<NodeId> {
        let mut current = Some(activation_target);
        while let Some(node_id) = current {
            let node = self.node(node_id)?;
            if let NodeKind::Element(element) = node.kind() {
                if element.tag_name.eq_ignore_ascii_case("button")
                    || element.tag_name.eq_ignore_ascii_case("input")
                {
                    return (self.tree_root(node_id) == Some(self.root())
                        && self.is_form_submitter(node_id, element)
                        && !self.is_within_disabled_supported_form_control(node_id))
                    .then_some(node_id);
                }
            }
            current = node.parent();
        }
        None
    }

    /// Resolves the current form owner and submitter for a supported activation target.
    #[must_use]
    pub fn form_owner_for_submit_activation(
        &self,
        activation_target: NodeId,
    ) -> Option<(NodeId, NodeId)> {
        let submitter = self.form_submitter_for_activation(activation_target)?;
        let form = self.form_associated_control_owner(submitter)?;
        Some((form, submitter))
    }

    /// Returns whether a supported text input has the boolean `readonly` attribute.
    ///
    /// Attribute values are ignored. Returns `None` for other nodes and unsupported inputs.
    #[must_use]
    pub fn text_input_is_read_only(&self, id: NodeId) -> Option<bool> {
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        is_text_input(element).then(|| has_attribute(element, "readonly"))
    }

    /// Returns whether a supported text control has the boolean `readonly` attribute.
    ///
    /// Attribute values are ignored. Returns `None` for other nodes and unsupported controls.
    #[must_use]
    pub fn text_control_is_read_only(&self, id: NodeId) -> Option<bool> {
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        (is_text_input(element) || is_textarea(element)).then(|| has_attribute(element, "readonly"))
    }

    /// Resolves an explicit `<label for>` reference to a supported control in the same tree.
    ///
    /// The first element with the referenced ID in tree order decides the result. This bounded
    /// helper supports buttons, reset/checkable inputs and the fixture's text-input state.
    #[must_use]
    pub fn explicit_supported_label_control(&self, label_id: NodeId) -> Option<NodeId> {
        let NodeKind::Element(label) = self.node(label_id)?.kind() else {
            return None;
        };
        if !label.tag_name.eq_ignore_ascii_case("label") {
            return None;
        }
        let referenced_id = element_attribute_value(label, "for")?;
        let tree_root = self.tree_root(label_id)?;
        let mut current = Some(tree_root);
        while let Some(node_id) = current {
            let node = self.node(node_id)?;
            if let NodeKind::Element(element) = node.kind() {
                if element_attribute_value(element, "id") == Some(referenced_id) {
                    return is_supported_label_control(element).then_some(node_id);
                }
            }
            current = self.next_node_within_subtree(node_id, tree_root);
        }
        None
    }

    /// Returns whether a node is inside a supported form control disabled for user interaction.
    #[must_use]
    pub fn is_within_disabled_supported_form_control(&self, id: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(node_id) = current {
            if self.node(node_id).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element) if is_option_element(element))
                    && self.option_is_disabled(node_id) == Some(true)
            }) {
                return true;
            }
            if self.supported_form_control_is_disabled(node_id) == Some(true) {
                return true;
            }
            current = self.node(node_id).and_then(Node::parent);
        }
        false
    }

    /// Returns whether an existing checkbox is disabled by itself or an ancestor fieldset.
    #[must_use]
    pub fn checkbox_is_disabled(&self, id: NodeId) -> Option<bool> {
        self.node(id)
            .is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element) if is_checkbox_input(element))
            })
            .then(|| self.supported_form_control_is_disabled(id))
            .flatten()
    }

    /// Toggles a checkbox and marks its checkedness dirty without changing its attributes.
    ///
    /// Returns `false` for a valid non-checkbox node. The compact per-node state buffer is
    /// allocated only for the first activation and uses at most one 2-bit entry per node.
    pub fn toggle_checkbox_checkedness(&mut self, id: NodeId) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if !is_checkbox_input(element) {
            return Ok(false);
        }

        let checked = self
            .input_checkedness(id)
            .expect("checkbox inputs expose checkedness");
        let next_revision = self.next_mutation_revision()?;
        let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
        self.checkedness_states.resize(state_bytes, 0);
        set_checkedness_state(
            &mut self.checkedness_states,
            id.index(),
            if checked {
                CHECKEDNESS_DIRTY_UNCHECKED
            } else {
                CHECKEDNESS_DIRTY_CHECKED
            },
        );
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Applies checkbox pre-activation and returns a token that can restore canceled activation.
    ///
    /// Returns `None` for non-checkbox nodes without changing their state.
    ///
    /// Checkedness and indeterminateness are updated under one revision before listeners run so
    /// their reads and writes observe ordinary live state. A cancellation token keeps both prior
    /// values available even if listener mutations exhaust the revision counter before rollback.
    pub fn pre_activate_checkbox(
        &mut self,
        id: NodeId,
    ) -> Result<Option<CheckboxActivation>, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(None);
        };
        if !is_checkbox_input(element) {
            return Ok(None);
        }
        let previous_checkedness = self
            .input_checkedness(id)
            .expect("checkbox inputs expose checkedness");
        let previous_indeterminate = self
            .input_indeterminate(id)
            .expect("checkbox inputs expose indeterminateness");
        let revision_before_activation = self.mutation_revision;
        let next_revision = self.next_mutation_revision()?;
        let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
        self.checkedness_states.resize(state_bytes, 0);
        set_checkedness_state(
            &mut self.checkedness_states,
            id.index(),
            if previous_checkedness {
                CHECKEDNESS_DIRTY_UNCHECKED
            } else {
                CHECKEDNESS_DIRTY_CHECKED
            },
        );
        if previous_indeterminate {
            set_input_indeterminate_state(&mut self.input_indeterminate_states, id.index(), false);
        }
        self.mutation_revision = next_revision;
        Ok(Some(CheckboxActivation {
            node: id,
            previous_checkedness,
            previous_indeterminate,
            revision_before_activation,
        }))
    }

    /// Applies the canceled-activation behavior for the input's current type and consumes its token.
    ///
    /// The rollback keeps the checkedness dirty. If the revision counter is exhausted, the
    /// pre-activation mutation has already advanced it beyond the token's prior revision, so the
    /// restored state remains visible to the task's final snapshot without wrapping the counter.
    pub fn cancel_checkbox_activation(
        &mut self,
        activation: CheckboxActivation,
    ) -> Result<bool, DomError> {
        let node = self
            .nodes
            .get(activation.node.index())
            .ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        if is_radio_input(element) {
            return match self.set_radio_checkedness(activation.node, false) {
                Err(DomError::MutationRevisionExhausted)
                    if self.mutation_revision > activation.revision_before_activation =>
                {
                    self.restore_radio_checkedness_without_revision(activation.node, false)
                }
                result => result,
            };
        }
        if !is_checkbox_input(element) {
            return Ok(false);
        }
        self.restore_checkbox_activation_state(
            activation.node,
            activation.previous_checkedness,
            activation.previous_indeterminate,
            activation.revision_before_activation,
        )
    }

    /// Sets checkbox checkedness and marks it dirty without changing its attributes.
    ///
    /// Returns `false` for a valid non-checkbox node or when the requested value and dirty
    /// state are already present. Marking an initially clean checkbox dirty is a mutation even
    /// when its live value already matches the requested value.
    pub fn set_checkbox_checkedness(
        &mut self,
        id: NodeId,
        checked: bool,
    ) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if !is_checkbox_input(element) {
            return Ok(false);
        }

        let current = self
            .input_checkedness(id)
            .expect("checkbox inputs expose checkedness");
        let state = checkedness_state(&self.checkedness_states, id.index());
        if checkedness_is_dirty(state) && current == checked {
            return Ok(false);
        }

        let next_revision = self.next_mutation_revision()?;
        let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
        self.checkedness_states.resize(state_bytes, 0);
        set_checkedness_state(
            &mut self.checkedness_states,
            id.index(),
            if checked {
                CHECKEDNESS_DIRTY_CHECKED
            } else {
                CHECKEDNESS_DIRTY_UNCHECKED
            },
        );
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Sets radio checkedness and enforces exclusivity within its supported group.
    ///
    /// Groups use a non-empty, exact `name` match, the same tree and the nearest ancestor form
    /// owner. Explicit `form` association is not implemented. Returns `false` for a valid
    /// non-radio node or when the dirty state already matches and no group member must change.
    pub fn set_radio_checkedness(&mut self, id: NodeId, checked: bool) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if !is_radio_input(element) {
            return Ok(false);
        }

        let current = self
            .input_checkedness(id)
            .expect("radio inputs expose checkedness");
        let state = checkedness_state(&self.checkedness_states, id.index());
        if checkedness_is_dirty(state) && current == checked {
            if !checked {
                return Ok(false);
            }
            if !self.has_checked_radio_group_peer(id) {
                return Ok(false);
            }
        }

        let next_revision = self.next_mutation_revision()?;
        let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
        self.checkedness_states.resize(state_bytes, 0);
        set_checkedness_state(
            &mut self.checkedness_states,
            id.index(),
            if checked {
                CHECKEDNESS_DIRTY_CHECKED
            } else {
                CHECKEDNESS_DIRTY_UNCHECKED
            },
        );
        if checked {
            self.normalize_checked_radio_group(id);
        } else {
            self.remove_checked_radio_group_index_for_node(id);
        }
        self.mutation_revision = next_revision;
        Ok(true)
    }

    /// Sets checkedness for a supported checkbox or radio input.
    pub fn set_input_checkedness(&mut self, id: NodeId, checked: bool) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(false);
        };
        if is_checkbox_input(element) {
            self.set_checkbox_checkedness(id, checked)
        } else if is_radio_input(element) {
            self.set_radio_checkedness(id, checked)
        } else {
            Ok(false)
        }
    }

    /// Applies radio pre-activation and returns a token that can restore the previous selection.
    pub fn pre_activate_radio(&mut self, id: NodeId) -> Result<Option<RadioActivation>, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Ok(None);
        };
        if !is_radio_input(element) {
            return Ok(None);
        }

        let previous_target_checkedness = self
            .input_checkedness(id)
            .expect("radio inputs expose checkedness");
        let previous_target_indeterminate = self
            .input_indeterminate(id)
            .expect("radio inputs expose indeterminateness");
        let revision_before_activation = self.mutation_revision;
        let previous_checked = self.checked_radio_group_member(id).filter(|candidate| {
            self.same_radio_group(id, *candidate)
                && self.input_checkedness(*candidate) == Some(true)
        });
        self.set_radio_checkedness(id, true)?;
        Ok(Some(RadioActivation {
            node: id,
            previous_checked,
            previous_target_checkedness,
            previous_target_indeterminate,
            revision_before_activation,
        }))
    }

    /// Applies the canceled-activation behavior for the input's current type and consumes its token.
    pub fn cancel_radio_activation(
        &mut self,
        activation: RadioActivation,
    ) -> Result<bool, DomError> {
        let node = self
            .nodes
            .get(activation.node.index())
            .ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        if is_checkbox_input(element) {
            return self.restore_checkbox_activation_state(
                activation.node,
                activation.previous_target_checkedness,
                activation.previous_target_indeterminate,
                activation.revision_before_activation,
            );
        }
        if !is_radio_input(element) {
            return Ok(false);
        }

        let restore = if let Some(previous) = activation
            .previous_checked
            .filter(|previous| self.same_radio_group(activation.node, *previous))
        {
            (previous, true)
        } else {
            (activation.node, false)
        };
        match self.set_radio_checkedness(restore.0, restore.1) {
            Err(DomError::MutationRevisionExhausted)
                if self.mutation_revision > activation.revision_before_activation =>
            {
                self.restore_radio_checkedness_without_revision(restore.0, restore.1)
            }
            result => result,
        }
    }

    fn restore_radio_checkedness_without_revision(
        &mut self,
        id: NodeId,
        checked: bool,
    ) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        if !is_radio_input(element) {
            return Err(DomError::InvalidNode);
        }

        let current = self
            .input_checkedness(id)
            .expect("radio inputs expose checkedness");
        if current == checked {
            if !checked {
                return Ok(false);
            }
            if !self.has_checked_radio_group_peer(id) {
                return Ok(false);
            }
        }

        let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
        self.checkedness_states.resize(state_bytes, 0);
        set_checkedness_state(
            &mut self.checkedness_states,
            id.index(),
            if checked {
                CHECKEDNESS_DIRTY_CHECKED
            } else {
                CHECKEDNESS_DIRTY_UNCHECKED
            },
        );
        if checked {
            self.normalize_checked_radio_group(id);
        } else {
            self.remove_checked_radio_group_index_for_node(id);
        }
        Ok(true)
    }

    fn restore_checkbox_activation_state(
        &mut self,
        id: NodeId,
        checked: bool,
        indeterminate: bool,
        revision_before_activation: u64,
    ) -> Result<bool, DomError> {
        let node = self.nodes.get(id.index()).ok_or(DomError::InvalidNode)?;
        let NodeKind::Element(element) = &node.kind else {
            return Err(DomError::InvalidNode);
        };
        if !is_checkbox_input(element) {
            return Err(DomError::InvalidNode);
        }

        let current = self
            .input_checkedness(id)
            .expect("checkbox inputs expose checkedness");
        let current_indeterminate = self
            .input_indeterminate(id)
            .expect("checkbox inputs expose indeterminateness");
        let checkedness_changed = current != checked;
        let indeterminate_changed = current_indeterminate != indeterminate;
        if !checkedness_changed && !indeterminate_changed {
            return Ok(false);
        }

        let next_revision = match self.next_mutation_revision() {
            Ok(revision) => Some(revision),
            Err(DomError::MutationRevisionExhausted)
                if self.mutation_revision > revision_before_activation =>
            {
                None
            }
            Err(error) => return Err(error),
        };
        if checkedness_changed {
            let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
            self.checkedness_states.resize(state_bytes, 0);
            set_checkedness_state(
                &mut self.checkedness_states,
                id.index(),
                if checked {
                    CHECKEDNESS_DIRTY_CHECKED
                } else {
                    CHECKEDNESS_DIRTY_UNCHECKED
                },
            );
        }
        if indeterminate_changed {
            set_input_indeterminate_state(
                &mut self.input_indeterminate_states,
                id.index(),
                indeterminate,
            );
        }
        if let Some(next_revision) = next_revision {
            self.mutation_revision = next_revision;
        }
        Ok(true)
    }

    fn same_radio_group(&self, first: NodeId, second: NodeId) -> bool {
        self.radio_group_key(first)
            .zip(self.radio_group_key(second))
            .is_some_and(|(first, second)| first == second)
    }

    fn normalize_checked_radio_group(&mut self, id: NodeId) {
        let checked_radio = self.node(id).is_some_and(
            |node| matches!(node.kind(), NodeKind::Element(element) if is_radio_input(element)),
        ) && self.input_checkedness(id) == Some(true);
        if !checked_radio {
            return;
        }

        if self.tree_root(id) == Some(self.root()) {
            let Some(tree_root) = self.tree_root(id) else {
                return;
            };
            let form_owner = self.radio_form_owner(id, tree_root);
            let Some(name) = self.nodes.get(id.index()).and_then(|node| {
                let NodeKind::Element(element) = node.kind() else {
                    return None;
                };
                element_attribute_value(element, "name").filter(|name| !name.is_empty())
            }) else {
                return;
            };
            let scope = RadioGroupScope {
                tree_root,
                form_owner,
            };
            let previous = self
                .radio_index
                .as_ref()
                .and_then(|index| index.checked_groups.get(&scope))
                .and_then(|groups| groups.get(name))
                .copied();
            if let Some(previous) = previous.filter(|previous| *previous != id) {
                let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
                self.checkedness_states.resize(state_bytes, 0);
                set_checkedness_state(
                    &mut self.checkedness_states,
                    previous.index(),
                    CHECKEDNESS_DIRTY_UNCHECKED,
                );
            }
            let groups = self
                .radio_index
                .get_or_insert_with(Box::default)
                .checked_groups
                .entry(scope)
                .or_default();
            if let Some(member) = groups.get_mut(name) {
                *member = id;
            } else {
                groups.insert(name.into(), id);
            }
            return;
        }

        let radio_node_ids = self
            .radio_index
            .as_ref()
            .map_or(&[][..], |index| index.node_ids.as_slice());
        for candidate in radio_node_ids.iter().copied() {
            if candidate != id
                && self.input_checkedness(candidate) == Some(true)
                && self.same_radio_group(id, candidate)
            {
                let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
                self.checkedness_states.resize(state_bytes, 0);
                set_checkedness_state(
                    &mut self.checkedness_states,
                    candidate.index(),
                    CHECKEDNESS_DIRTY_UNCHECKED,
                );
            }
        }
    }

    fn connected_radio_group(&self, id: NodeId) -> Option<(RadioGroupScope, &str)> {
        let (tree_root, form_owner, name) = self.radio_group_key(id)?;
        if tree_root != self.root() {
            return None;
        }
        Some((
            RadioGroupScope {
                tree_root,
                form_owner,
            },
            name,
        ))
    }

    fn checked_radio_group_index_key(&self, id: NodeId) -> Option<RadioGroupIndexKey> {
        if self.input_checkedness(id) != Some(true) {
            return None;
        }
        let (scope, name) = self.connected_radio_group(id)?;
        Some(RadioGroupIndexKey {
            scope,
            name: name.into(),
        })
    }

    fn remove_checked_radio_group_index_key(&mut self, id: NodeId, key: &RadioGroupIndexKey) {
        let Some(index) = self.radio_index.as_mut() else {
            return;
        };
        let remove_scope = index
            .checked_groups
            .get_mut(&key.scope)
            .is_some_and(|groups| {
                if groups.get(&*key.name) == Some(&id) {
                    groups.remove(&*key.name);
                }
                groups.is_empty()
            });
        if remove_scope {
            index.checked_groups.remove(&key.scope);
        }
    }

    fn remove_checked_radio_group_index_for_node(&mut self, id: NodeId) {
        if self.tree_root(id) != Some(self.root()) {
            return;
        }
        let Some(tree_root) = self.tree_root(id) else {
            return;
        };
        let form_owner = self.radio_form_owner(id, tree_root);
        let Some(name) = self.nodes.get(id.index()).and_then(|node| {
            let NodeKind::Element(element) = node.kind() else {
                return None;
            };
            element_attribute_value(element, "name").filter(|name| !name.is_empty())
        }) else {
            return;
        };
        let scope = RadioGroupScope {
            tree_root,
            form_owner,
        };
        let Some(index) = self.radio_index.as_mut() else {
            return;
        };
        let remove_scope = index.checked_groups.get_mut(&scope).is_some_and(|groups| {
            if groups.get(name) == Some(&id) {
                groups.remove(name);
            }
            groups.is_empty()
        });
        if remove_scope {
            index.checked_groups.remove(&scope);
        }
    }

    fn checked_radio_group_member(&self, id: NodeId) -> Option<NodeId> {
        if let Some((scope, name)) = self.connected_radio_group(id) {
            return self
                .radio_index
                .as_ref()
                .and_then(|index| index.checked_groups.get(&scope))
                .and_then(|groups| groups.get(name))
                .copied();
        }
        if self.tree_root(id) == Some(self.root()) {
            return None;
        }
        self.radio_node_ids().iter().copied().find(|candidate| {
            self.input_checkedness(*candidate) == Some(true)
                && self.same_radio_group(id, *candidate)
        })
    }

    fn has_checked_radio_group_peer(&self, id: NodeId) -> bool {
        if let Some((scope, name)) = self.connected_radio_group(id) {
            return self
                .radio_index
                .as_ref()
                .and_then(|index| index.checked_groups.get(&scope))
                .and_then(|groups| groups.get(name))
                .is_some_and(|candidate| *candidate != id);
        }
        if self.tree_root(id) == Some(self.root()) {
            return false;
        }
        self.radio_node_ids().iter().copied().any(|candidate| {
            candidate != id
                && self.input_checkedness(candidate) == Some(true)
                && self.same_radio_group(id, candidate)
        })
    }

    fn normalize_radio_subtree_after_tree_change(&mut self, subtree_root: NodeId) {
        if self.tree_root(subtree_root) != Some(self.root()) {
            return;
        }
        let mut contains_explicit_form_radio = false;
        let mut contains_referenced_id = false;
        let mut form_references = Vec::new();
        let mut first_checked_radio = None;
        let mut checked_radios = Vec::new();
        let track_referenced_ids = self
            .radio_index
            .as_ref()
            .is_some_and(|index| !index.form_owner_references.is_empty());
        let mut current = Some(subtree_root);
        while let Some(id) = current {
            if let Some(NodeKind::Element(element)) = self.node(id).map(Node::kind) {
                if track_referenced_ids
                    && element_attribute_value(element, "id").is_some_and(|value| {
                        self.radio_index
                            .as_ref()
                            .is_some_and(|index| index.form_owner_references.contains_key(value))
                    })
                {
                    contains_referenced_id = true;
                }
                if is_radio_input(element) {
                    if let Some(reference) = element_attribute_value(element, "form") {
                        contains_explicit_form_radio = true;
                        form_references.push((id, reference.to_owned()));
                    }
                    if self.input_checkedness(id) == Some(true) {
                        if let Some(first) = first_checked_radio {
                            if checked_radios.is_empty() {
                                checked_radios.push(first);
                            }
                            checked_radios.push(id);
                        } else {
                            first_checked_radio = Some(id);
                        }
                    }
                }
            }
            current = self.next_node_within_subtree(id, subtree_root);
        }

        if contains_explicit_form_radio && !self.radio_form_owner_index_is_valid() {
            self.rebuild_connected_radio_groups();
            return;
        }
        if contains_referenced_id {
            self.rebuild_connected_radio_groups();
            return;
        }
        for (id, reference) in form_references {
            self.add_form_owner_reference(id, &reference);
        }
        if checked_radios.is_empty() {
            if let Some(id) = first_checked_radio {
                self.normalize_checked_radio_group(id);
            }
        } else {
            for id in checked_radios.into_iter().rev() {
                self.normalize_checked_radio_group(id);
            }
        }
    }

    fn normalize_disconnected_radio_subtree_after_tree_change(
        &mut self,
        subtree_root: NodeId,
        tree_root: NodeId,
    ) {
        let mut pending = vec![(subtree_root, None)];
        let mut has_checked_subtree_radio = false;
        while let Some((id, _)) = pending.pop() {
            let node = &self.nodes[id.index()];
            if self.input_checkedness(id) == Some(true)
                && matches!(&node.kind, NodeKind::Element(element) if is_radio_input(element)
                    && element_attribute_value(element, "name").is_some_and(|name| !name.is_empty()))
            {
                has_checked_subtree_radio = true;
                break;
            }
            if id != subtree_root {
                if let Some(next_sibling) = node.next_sibling {
                    pending.push((next_sibling, None));
                }
            }
            if let Some(first_child) = node.first_child {
                pending.push((first_child, None));
            }
        }
        if !has_checked_subtree_radio {
            return;
        }

        let mut occupied_groups: HashMap<RadioGroupScope, HashSet<Box<str>>> = HashMap::new();
        let mut subtree_parent_form_owner = None;
        pending.clear();
        pending.push((tree_root, None));
        while let Some((id, parent_form_owner)) = pending.pop() {
            let node = &self.nodes[id.index()];
            let current_form_owner = match &node.kind {
                NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("form") => {
                    Some(id)
                }
                _ => parent_form_owner,
            };
            if id == subtree_root {
                subtree_parent_form_owner = parent_form_owner;
            } else if self.input_checkedness(id) == Some(true) {
                if let Some((scope, name)) =
                    self.radio_group_key_in_context(id, tree_root, current_form_owner)
                {
                    insert_radio_group_name(&mut occupied_groups, scope, name);
                }
            }
            if let Some(next_sibling) = node.next_sibling {
                pending.push((next_sibling, parent_form_owner));
            }
            if id != subtree_root {
                if let Some(first_child) = node.first_child {
                    pending.push((first_child, current_form_owner));
                }
            }
        }

        pending.clear();
        pending.push((subtree_root, subtree_parent_form_owner));
        while let Some((id, parent_form_owner)) = pending.pop() {
            let node = &self.nodes[id.index()];
            let current_form_owner = match &node.kind {
                NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("form") => {
                    Some(id)
                }
                _ => parent_form_owner,
            };
            if self.input_checkedness(id) == Some(true) {
                if let Some((scope, name)) =
                    self.radio_group_key_in_context(id, tree_root, current_form_owner)
                {
                    if !insert_radio_group_name(&mut occupied_groups, scope, name) {
                        let state_bytes = self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
                        self.checkedness_states.resize(state_bytes, 0);
                        set_checkedness_state(
                            &mut self.checkedness_states,
                            id.index(),
                            CHECKEDNESS_DIRTY_UNCHECKED,
                        );
                    }
                }
            }
            if id != subtree_root {
                if let Some(next_sibling) = node.next_sibling {
                    pending.push((next_sibling, parent_form_owner));
                }
            }
            if let Some(first_child) = node.first_child {
                pending.push((first_child, current_form_owner));
            }
        }
    }

    fn rebuild_connected_radio_groups(&mut self) {
        if self.radio_index.is_none() {
            return;
        }
        self.rebuild_radio_form_owner_index();
        if let Some(index) = self.radio_index.as_mut() {
            index.checked_groups.clear();
        }

        let root = self.root();
        let mut checked_radios = Vec::new();
        let mut current = Some(root);
        while let Some(id) = current {
            let is_checked_radio = matches!(
                self.nodes[id.index()].kind(),
                NodeKind::Element(element) if is_radio_input(element)
            ) && self.input_checkedness(id) == Some(true);
            if is_checked_radio {
                checked_radios.push(id);
            }
            current = self.next_node_within_subtree(id, root);
        }
        for id in checked_radios.into_iter().rev() {
            self.normalize_checked_radio_group(id);
        }
    }

    fn rebuild_radio_form_owner_index(&mut self) {
        let Some(index) = self.radio_index.as_mut() else {
            return;
        };
        index.form_owner_references.clear();
        index.explicit_form_radios.clear();
        index.form_owner_index_valid = false;

        let root = self.root();
        let mut current = Some(root);
        while let Some(id) = current {
            if let NodeKind::Element(element) = self.nodes[id.index()].kind() {
                if is_radio_input(element) {
                    if let Some(reference) = element_attribute_value(element, "form") {
                        let index = self
                            .radio_index
                            .as_mut()
                            .expect("radio index remains allocated during rebuild");
                        index.explicit_form_radios.insert(id);
                        if !reference.is_empty() {
                            let entry = index
                                .form_owner_references
                                .entry(reference.into())
                                .or_default();
                            entry.count = entry.count.saturating_add(1);
                        }
                    }
                }
            }
            current = self.next_node_within_subtree(id, root);
        }

        current = Some(root);
        while let Some(id) = current {
            let id_value = match self.nodes[id.index()].kind() {
                NodeKind::Element(element) => element_attribute_value(element, "id"),
                _ => None,
            };
            if let Some(id_value) = id_value {
                if let Some(owner) = self
                    .radio_index
                    .as_mut()
                    .and_then(|index| index.form_owner_references.get_mut(id_value))
                {
                    if owner.first_candidate.is_none() {
                        owner.first_candidate = Some(id);
                    }
                }
            }
            current = self.next_node_within_subtree(id, root);
        }
        if let Some(index) = self.radio_index.as_mut() {
            index.form_owner_index_valid = true;
        }
    }

    fn radio_form_owner_index_is_valid(&self) -> bool {
        self.radio_index
            .as_ref()
            .is_some_and(|index| index.form_owner_index_valid)
    }

    fn add_form_owner_reference(&mut self, id: NodeId, reference: &str) {
        let existing = self.radio_index.as_mut().and_then(|index| {
            index.explicit_form_radios.insert(id);
            index.form_owner_references.get_mut(reference)
        });
        if reference.is_empty() {
            return;
        }
        if let Some(existing) = existing {
            existing.count = existing.count.saturating_add(1);
            return;
        }
        let first_candidate = self.first_element_with_id(reference);
        if let Some(index) = self.radio_index.as_mut() {
            index.form_owner_references.insert(
                reference.into(),
                FormOwnerReference {
                    count: 1,
                    first_candidate,
                },
            );
        }
    }

    fn update_form_owner_reference(
        &mut self,
        id: NodeId,
        was_radio: bool,
        previous_reference: Option<&str>,
    ) {
        if self.tree_root(id) != Some(self.root()) {
            return;
        }
        let previous_reference = was_radio.then_some(previous_reference).flatten();
        let next_reference = if self.is_connected_radio(id) {
            self.node(id).and_then(|node| match node.kind() {
                NodeKind::Element(element) => {
                    element_attribute_value(element, "form").map(str::to_owned)
                }
                _ => None,
            })
        } else {
            None
        };
        if previous_reference == next_reference.as_deref() {
            return;
        }
        if !self.radio_form_owner_index_is_valid() {
            self.rebuild_radio_form_owner_index();
            return;
        }
        if let Some(index) = self.radio_index.as_mut() {
            index.explicit_form_radios.remove(&id);
        }
        if let Some(reference) = previous_reference.filter(|reference| !reference.is_empty()) {
            if let Some(index) = self.radio_index.as_mut() {
                let remove = index
                    .form_owner_references
                    .get_mut(reference)
                    .is_some_and(|entry| {
                        entry.count = entry.count.saturating_sub(1);
                        entry.count == 0
                    });
                if remove {
                    index.form_owner_references.remove(reference);
                }
            }
        }
        if let Some(reference) = next_reference.as_deref() {
            self.add_form_owner_reference(id, reference);
        }
    }

    fn handle_radio_owner_id_mutation(&mut self, id: NodeId, previous_id: Option<&str>) -> bool {
        if self.tree_root(id) != Some(self.root()) {
            return false;
        }
        let next_id = self.node(id).and_then(|node| match node.kind() {
            NodeKind::Element(element) => element_attribute_value(element, "id"),
            _ => None,
        });
        let used_reference_changed = self.radio_index.as_ref().is_some_and(|index| {
            (!index.form_owner_index_valid && !index.form_owner_references.is_empty())
                || previous_id.is_some_and(|value| index.form_owner_references.contains_key(value))
                || next_id.is_some_and(|value| index.form_owner_references.contains_key(value))
        });
        if used_reference_changed {
            self.rebuild_connected_radio_groups();
        }
        used_reference_changed
    }

    fn is_connected_radio(&self, id: NodeId) -> bool {
        self.tree_root(id) == Some(self.root())
            && self.node(id).is_some_and(
                |node| matches!(node.kind(), NodeKind::Element(element) if is_radio_input(element)),
            )
    }

    fn next_node_within_subtree(&self, id: NodeId, subtree_root: NodeId) -> Option<NodeId> {
        if let Some(first_child) = self.node(id)?.first_child() {
            return Some(first_child);
        }

        let mut current = id;
        loop {
            if current == subtree_root {
                return None;
            }
            let node = self.node(current)?;
            if let Some(next_sibling) = node.next_sibling() {
                return Some(next_sibling);
            }
            current = node.parent()?;
        }
    }

    fn next_node_after_subtree(&self, id: NodeId, subtree_root: NodeId) -> Option<NodeId> {
        let mut current = id;
        loop {
            if current == subtree_root {
                return None;
            }
            let node = self.node(current)?;
            if let Some(next_sibling) = node.next_sibling() {
                return Some(next_sibling);
            }
            current = node.parent()?;
        }
    }

    fn tree_root(&self, mut id: NodeId) -> Option<NodeId> {
        loop {
            let node = self.node(id)?;
            if let Some(parent) = node.parent() {
                id = parent;
            } else {
                return Some(id);
            }
        }
    }

    fn nearest_ancestor_form(&self, id: NodeId) -> Option<NodeId> {
        let mut ancestor = self.node(id)?.parent();
        while let Some(ancestor_id) = ancestor {
            let node = self.node(ancestor_id)?;
            if matches!(node.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("form"))
            {
                return Some(ancestor_id);
            }
            ancestor = node.parent();
        }
        None
    }

    fn form_associated_control_owner(&self, control: NodeId) -> Option<NodeId> {
        let tree_root = self.tree_root(control)?;
        if tree_root != self.root() {
            return self.nearest_ancestor_form(control);
        }
        let NodeKind::Element(element) = self.node(control)?.kind() else {
            return None;
        };
        let Some(reference) = element_attribute_value(element, "form") else {
            return self.nearest_ancestor_form(control);
        };
        if reference.is_empty() {
            return None;
        }
        let owner = self.first_element_with_id(reference)?;
        self.node(owner).and_then(|node| {
            matches!(node.kind(), NodeKind::Element(element)
                if element.tag_name.eq_ignore_ascii_case("form"))
            .then_some(owner)
        })
    }

    fn is_form_submitter(&self, submitter: NodeId, element: &ElementData) -> bool {
        if element.tag_name.eq_ignore_ascii_case("input") {
            return input_type(element)
                .is_some_and(|input_type| input_type.eq_ignore_ascii_case("submit"));
        }
        if !element.tag_name.eq_ignore_ascii_case("button") {
            return false;
        }

        match element_attribute_value(element, "type") {
            Some(kind) if kind.eq_ignore_ascii_case("submit") => return true,
            Some(kind)
                if kind.eq_ignore_ascii_case("reset") || kind.eq_ignore_ascii_case("button") =>
            {
                return false;
            }
            _ => {}
        }

        if has_attribute(element, "command") || has_attribute(element, "commandfor") {
            return false;
        }
        !self
            .node(submitter)
            .and_then(Node::parent)
            .is_some_and(|parent| {
                matches!(self.node(parent).map(Node::kind),
                Some(NodeKind::Element(parent)) if parent.tag_name.eq_ignore_ascii_case("select"))
            })
    }

    #[inline]
    fn radio_form_owner(&self, id: NodeId, tree_root: NodeId) -> Option<NodeId> {
        if tree_root != self.root() {
            return self.nearest_ancestor_form(id);
        }
        if self.radio_index.as_ref().is_some_and(|index| {
            index.form_owner_index_valid && index.explicit_form_radios.is_empty()
        }) {
            return self.nearest_ancestor_form(id);
        }
        let node = self.node(id)?;
        let NodeKind::Element(element) = node.kind() else {
            return None;
        };
        let form_reference = match self.radio_index.as_deref() {
            Some(index) if index.form_owner_index_valid => {
                if index.explicit_form_radios.is_empty()
                    || !index.explicit_form_radios.contains(&id)
                {
                    return self.nearest_ancestor_form(id);
                }
                element_attribute_value(element, "form")
            }
            _ => element_attribute_value(element, "form"),
        };
        let Some(form_reference) = form_reference else {
            return self.nearest_ancestor_form(id);
        };
        if form_reference.is_empty() {
            return None;
        }

        let owner_candidate = match self.radio_index.as_deref() {
            Some(index) if index.form_owner_index_valid => {
                match index.form_owner_references.get(form_reference) {
                    Some(reference) => reference.first_candidate,
                    None => self.first_element_with_id(form_reference),
                }
            }
            _ => self.first_element_with_id(form_reference),
        }?;
        self.node(owner_candidate).and_then(|owner| {
            matches!(owner.kind(), NodeKind::Element(element)
                if element.tag_name.eq_ignore_ascii_case("form"))
            .then_some(owner_candidate)
        })
    }

    fn form_owner_for_reset(
        &self,
        id: NodeId,
        tree_root: NodeId,
        first_element_by_id: &HashMap<&str, NodeId>,
    ) -> Option<NodeId> {
        if tree_root != self.root() {
            return self.nearest_ancestor_form(id);
        }
        let NodeKind::Element(element) = self.node(id)?.kind() else {
            return None;
        };
        if is_radio_input(element) {
            return self.radio_form_owner(id, tree_root);
        }
        let Some(reference) = element_attribute_value(element, "form") else {
            return self.nearest_ancestor_form(id);
        };
        if reference.is_empty() {
            return None;
        }
        let owner = *first_element_by_id.get(reference)?;
        self.node(owner).and_then(|node| {
            matches!(node.kind(), NodeKind::Element(element)
                if element.tag_name.eq_ignore_ascii_case("form"))
            .then_some(owner)
        })
    }

    fn first_element_with_id(&self, expected_id: &str) -> Option<NodeId> {
        let root = self.root();
        let mut current = Some(root);
        while let Some(id) = current {
            if self.node(id).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element)
                    if element_attribute_value(element, "id") == Some(expected_id))
            }) {
                return Some(id);
            }
            current = self.next_node_within_subtree(id, root);
        }
        None
    }

    fn push_node(&mut self, kind: NodeKind) -> Result<NodeId, DomError> {
        if self.nodes.len() >= self.limits.max_nodes {
            return Err(DomError::NodeLimitExceeded);
        }
        let id = NodeId::from_index(self.nodes.len()).ok_or(DomError::NodeCapacityExceeded)?;
        let is_radio_element = matches!(
            &kind,
            NodeKind::Element(element) if is_radio_input(element)
        );
        let (added_attributes, added_string_bytes) = node_kind_usage(&kind)?;
        let next_attribute_count = self
            .attribute_count
            .checked_add(added_attributes)
            .filter(|&count| count <= self.limits.max_attributes)
            .ok_or(DomError::AttributeLimitExceeded)?;
        let next_string_payload_bytes = self
            .string_payload_bytes
            .checked_add(added_string_bytes)
            .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
            .ok_or(DomError::StringPayloadLimitExceeded)?;
        let next_revision = self.next_mutation_revision()?;
        self.nodes.push(Node {
            kind,
            parent: None,
            first_child: None,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
            has_textarea_ancestor: false,
        });
        if is_radio_element {
            self.radio_index
                .get_or_insert_with(Box::default)
                .node_ids
                .push(id);
        }
        if !self.checkedness_states.is_empty() {
            self.checkedness_states
                .resize(self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE), 0);
        }
        if let Some(state) = self.select_selected_options.as_mut() {
            state
                .0
                .resize(self.nodes.len(), SELECT_SELECTED_OPTION_CLEAN);
        }
        if !self.text_input_values.is_empty() {
            self.text_input_values.resize(self.nodes.len(), None);
        }
        if !self.text_input_caret_states.is_empty() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        self.attribute_count = next_attribute_count;
        self.string_payload_bytes = next_string_payload_bytes;
        self.mutation_revision = next_revision;
        Ok(id)
    }

    fn update_radio_node_index(&mut self, id: NodeId, was_radio: bool, is_radio: bool) {
        match (was_radio, is_radio) {
            (false, true) => self
                .radio_index
                .get_or_insert_with(Box::default)
                .node_ids
                .push(id),
            (true, false) => {
                if let Some(radio_index) = self.radio_index.as_mut() {
                    // Removing the most recently indexed radio needs no scan or shift.
                    // Preserve order for other removals because detached-group lookups
                    // may observe which member is encountered first.
                    if radio_index.node_ids.last() == Some(&id) {
                        let _ = radio_index.node_ids.pop();
                    } else if let Some(index) = radio_index
                        .node_ids
                        .iter()
                        .position(|candidate| *candidate == id)
                    {
                        radio_index.node_ids.remove(index);
                    }
                }
            }
            _ => {}
        }
    }

    fn radio_node_ids(&self) -> &[NodeId] {
        self.radio_index
            .as_deref()
            .map_or(&[], |index| index.node_ids.as_slice())
    }

    fn next_mutation_revision(&self) -> Result<u64, DomError> {
        self.mutation_revision
            .checked_add(1)
            .ok_or(DomError::MutationRevisionExhausted)
    }

    fn store_text_input_caret_offset(&mut self, id: NodeId, offset: usize) {
        if self.text_input_caret_states.len() < self.nodes.len() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        self.text_input_caret_states[id.index()].offset = Some(
            u32::try_from(offset).expect("text input values are bounded below the u32 byte limit"),
        );
        self.text_input_caret_states[id.index()].preferred_vertical_column = None;
        self.text_input_caret_states[id.index()].preferred_vertical_x_bits = None;
    }

    fn store_text_input_preferred_vertical_column(&mut self, id: NodeId, column: Option<usize>) {
        if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
            state.preferred_vertical_x_bits = None;
        }
        let Some(column) = column else {
            if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
                state.preferred_vertical_column = None;
            }
            return;
        };
        if self.text_input_caret_states.len() < self.nodes.len() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        self.text_input_caret_states[id.index()].preferred_vertical_column = Some(
            u32::try_from(column)
                .expect("text control grapheme columns are bounded below the u32 byte limit"),
        );
    }

    fn store_text_input_preferred_vertical_x(&mut self, id: NodeId, x: Option<f32>) {
        if self.text_input_caret_states.len() < self.nodes.len() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        let state = &mut self.text_input_caret_states[id.index()];
        state.preferred_vertical_column = None;
        state.preferred_vertical_x_bits = x.filter(|x| x.is_finite()).map(f32::to_bits);
    }

    fn store_textarea_scroll_top_visual_line(&mut self, id: NodeId, line: Option<f32>) {
        if self.text_input_caret_states.len() < self.nodes.len() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        self.text_input_caret_states[id.index()].textarea_scroll_top_visual_line =
            line.filter(|line| line.is_finite() && *line >= 0.0);
    }

    fn store_text_input_selection_anchor_offset(&mut self, id: NodeId, offset: Option<usize>) {
        let Some(offset) = offset else {
            if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
                state.selection_anchor = None;
            }
            self.store_text_input_selection_direction(id, TextInputSelectionDirection::None);
            return;
        };
        if self.text_input_caret_states.len() < self.nodes.len() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        self.text_input_caret_states[id.index()].selection_anchor = Some(
            u32::try_from(offset).expect("text input values are bounded below the u32 byte limit"),
        );
    }

    fn store_text_input_selection_direction(
        &mut self,
        id: NodeId,
        direction: TextInputSelectionDirection,
    ) {
        if self.text_input_caret_states.is_empty() && direction == TextInputSelectionDirection::None
        {
            return;
        }
        if self.text_input_caret_states.len() < self.nodes.len() {
            self.text_input_caret_states
                .resize(self.nodes.len(), TextInputCaretState::default());
        }
        self.text_input_caret_states[id.index()].selection_direction = direction;
    }

    fn reset_clean_text_input_caret(&mut self, id: NodeId) {
        if !self.nodes.get(id.index()).is_some_and(
            |node| matches!(&node.kind, NodeKind::Element(element) if is_text_input(element)),
        ) || self
            .text_input_values
            .get(id.index())
            .is_some_and(Option::is_some)
        {
            return;
        }
        if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
            state.offset = None;
            state.textarea_scroll_top_visual_line = None;
        }
        self.store_text_input_selection_anchor_offset(id, None);
    }

    fn reset_text_control_caret(&mut self, id: NodeId) {
        if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
            state.offset = None;
            state.selection_anchor = None;
            state.preferred_vertical_column = None;
            state.preferred_vertical_x_bits = None;
            state.textarea_scroll_top_visual_line = None;
            state.selection_direction = TextInputSelectionDirection::None;
        }
    }

    fn clear_clean_radio_unchecked_override(&mut self, id: NodeId) {
        if checkedness_state(&self.checkedness_states, id.index()) == CHECKEDNESS_CLEAN_UNCHECKED {
            set_checkedness_state(&mut self.checkedness_states, id.index(), CHECKEDNESS_CLEAN);
        }
    }

    fn reset_clean_textarea_carets_for_ancestors(&mut self, mut current: Option<NodeId>) {
        if self.text_input_caret_states.is_empty() {
            return;
        }
        if !current.is_some_and(|id| {
            self.nodes.get(id.index()).is_some_and(|node| {
                node.has_textarea_ancestor
                    || matches!(&node.kind, NodeKind::Element(element) if is_textarea(element))
            })
        }) {
            return;
        }
        while let Some(id) = current {
            let Some(node) = self.nodes.get(id.index()) else {
                break;
            };
            let parent = node.parent;
            let is_clean_textarea = matches!(&node.kind, NodeKind::Element(element)
                if is_textarea(element))
                && self
                    .text_input_values
                    .get(id.index())
                    .is_none_or(Option::is_none);
            if is_clean_textarea {
                if let Some(state) = self.text_input_caret_states.get_mut(id.index()) {
                    state.offset = None;
                    state.preferred_vertical_column = None;
                    state.preferred_vertical_x_bits = None;
                    state.textarea_scroll_top_visual_line = None;
                }
                self.store_text_input_selection_anchor_offset(id, None);
            }
            current = parent;
        }
    }

    fn invalidate_textarea_value_revisions_for_ancestors(
        &mut self,
        mut current: Option<NodeId>,
        revision: u64,
    ) {
        if !current.is_some_and(|id| {
            self.nodes.get(id.index()).is_some_and(|node| {
                node.has_textarea_ancestor
                    || matches!(&node.kind, NodeKind::Element(element) if is_textarea(element))
            })
        }) {
            return;
        }
        while let Some(id) = current {
            let Some(node) = self.nodes.get(id.index()) else {
                break;
            };
            let parent = node.parent;
            let is_textarea =
                matches!(&node.kind, NodeKind::Element(element) if is_textarea(element));
            if is_textarea {
                self.textarea_value_revisions
                    .get_or_insert_with(|| Box::new(TextareaValueRevisions::default()))
                    .values
                    .insert(id, revision);
            }
            current = parent;
        }
    }

    fn update_textarea_ancestor_state_for_subtree(&mut self, subtree_root: NodeId) {
        let Some(parent) = self.nodes[subtree_root.index()].parent else {
            return;
        };
        let parent = &self.nodes[parent.index()];
        if !parent.has_textarea_ancestor
            && !matches!(&parent.kind, NodeKind::Element(element) if is_textarea(element))
        {
            return;
        }

        let mut current = Some(subtree_root);
        while let Some(id) = current {
            self.nodes[id.index()].has_textarea_ancestor = true;
            current = self.next_node_within_subtree(id, subtree_root);
        }
    }

    fn recompute_subtree_state_after_removal(
        &mut self,
        subtree_root: NodeId,
        was_connected: bool,
    ) -> bool {
        let mut rebuild_radio_groups = was_connected
            && self.radio_index.as_ref().is_some_and(|index| {
                !index.form_owner_index_valid && !index.explicit_form_radios.is_empty()
            });
        let track_referenced_ids = was_connected
            && self
                .radio_index
                .as_ref()
                .is_some_and(|index| !index.form_owner_references.is_empty());
        let mut checked_groups: HashMap<RadioGroupScope, HashSet<Box<str>>> = HashMap::new();
        let mut current = Some(subtree_root);
        while let Some(id) = current {
            let has_textarea_ancestor = self.nodes[id.index()].parent.is_some_and(|parent_id| {
                let parent = &self.nodes[parent_id.index()];
                parent.has_textarea_ancestor
                    || matches!(&parent.kind, NodeKind::Element(element) if is_textarea(element))
            });
            self.nodes[id.index()].has_textarea_ancestor = has_textarea_ancestor;
            if let Some(NodeKind::Element(element)) = self.node(id).map(Node::kind) {
                let is_radio = is_radio_input(element);
                if was_connected && is_radio {
                    rebuild_radio_groups = true;
                }
                if was_connected
                    && track_referenced_ids
                    && element_attribute_value(element, "id").is_some_and(|value| {
                        self.radio_index
                            .as_ref()
                            .is_some_and(|index| index.form_owner_references.contains_key(value))
                    })
                {
                    rebuild_radio_groups = true;
                }
                if is_radio && self.input_checkedness(id) == Some(true) {
                    if let Some((tree_root, form_owner, name)) = self.radio_group_key(id) {
                        let scope = RadioGroupScope {
                            tree_root,
                            form_owner,
                        };
                        if !checked_groups.entry(scope).or_default().insert(name.into()) {
                            let state_bytes =
                                self.nodes.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE);
                            self.checkedness_states.resize(state_bytes, 0);
                            set_checkedness_state(
                                &mut self.checkedness_states,
                                id.index(),
                                CHECKEDNESS_DIRTY_UNCHECKED,
                            );
                        }
                    }
                }
            }
            current = self.next_node_within_subtree(id, subtree_root);
        }
        rebuild_radio_groups
    }

    fn subtree_affects_connected_radio_groups(
        &self,
        subtree_root: NodeId,
        was_connected: bool,
    ) -> bool {
        if !was_connected {
            return false;
        }
        let Some(index) = self.radio_index.as_ref() else {
            return false;
        };
        if !index.form_owner_index_valid && !index.explicit_form_radios.is_empty() {
            return true;
        }

        let mut current = Some(subtree_root);
        while let Some(id) = current {
            if let Some(NodeKind::Element(element)) = self.node(id).map(Node::kind) {
                if is_radio_input(element)
                    || (!index.form_owner_references.is_empty()
                        && element_attribute_value(element, "id")
                            .is_some_and(|value| index.form_owner_references.contains_key(value)))
                {
                    return true;
                }
            }
            current = self.next_node_within_subtree(id, subtree_root);
        }
        false
    }

    fn recompute_subtree_textarea_ancestor_state(&mut self, subtree_root: NodeId) {
        let mut current = Some(subtree_root);
        while let Some(id) = current {
            let has_textarea_ancestor = self.nodes[id.index()].parent.is_some_and(|parent_id| {
                let parent = &self.nodes[parent_id.index()];
                parent.has_textarea_ancestor
                    || matches!(&parent.kind, NodeKind::Element(element) if is_textarea(element))
            });
            self.nodes[id.index()].has_textarea_ancestor = has_textarea_ancestor;
            current = self.next_node_within_subtree(id, subtree_root);
        }
    }

    /// Detaches a direct child while preserving its node IDs and internal subtree links.
    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len() || child.index() >= self.nodes.len() {
            return Err(DomError::InvalidNode);
        }
        if self.nodes[child.index()].parent != Some(parent) {
            return Err(DomError::NotFoundChild);
        }
        if !self.sibling_links_are_consistent(parent, child) {
            return Err(DomError::InvalidParent);
        }
        let was_connected = self.tree_root(parent) == Some(self.root());

        let next_revision = self.next_mutation_revision()?;
        self.detach_child_links(parent, child);
        self.mutation_revision = next_revision;

        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), next_revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        let rebuild_radio_groups = self.recompute_subtree_state_after_removal(child, was_connected);
        if rebuild_radio_groups {
            self.rebuild_connected_radio_groups();
        }
        Ok(())
    }

    /// Replaces a parent's children with one new text node, or with no children for empty text.
    ///
    /// Removed subtrees remain in the document arena with their IDs and internal links intact.
    /// All fallible bounds and revision checks happen before the tree is changed.
    pub fn replace_children_with_text(
        &mut self,
        parent: NodeId,
        text: &str,
    ) -> Result<(), DomError> {
        let parent_node = self
            .nodes
            .get(parent.index())
            .ok_or(DomError::InvalidNode)?;
        if matches!(&parent_node.kind, NodeKind::Text(_)) {
            return Err(DomError::InvalidParent);
        }

        let create_text = !text.is_empty();
        if create_text && text.len() > MAX_TEXT_NODE_DATA_BYTES {
            return Err(DomError::TextDataTooLarge);
        }

        let mut child_count = 0usize;
        let mut child = parent_node.first_child;
        while let Some(child_id) = child {
            if child_count >= self.nodes.len()
                || self.nodes.get(child_id.index()).is_none()
                || !self.sibling_links_are_consistent(parent, child_id)
            {
                return Err(DomError::InvalidParent);
            }
            child_count += 1;
            child = self.nodes[child_id.index()].next_sibling;
        }

        if create_text {
            if self.nodes.len() >= self.limits.max_nodes {
                return Err(DomError::NodeLimitExceeded);
            }
            self.string_payload_bytes
                .checked_add(text.len())
                .filter(|&bytes| bytes <= self.limits.max_string_payload_bytes)
                .ok_or(DomError::StringPayloadLimitExceeded)?;
        }

        let has_children = child_count != 0;
        let revision_steps = if create_text {
            2 + usize::from(has_children)
        } else {
            usize::from(has_children)
        };
        let revision_steps =
            u64::try_from(revision_steps).map_err(|_| DomError::MutationRevisionExhausted)?;
        let final_revision = self
            .mutation_revision
            .checked_add(revision_steps)
            .ok_or(DomError::MutationRevisionExhausted)?;
        if revision_steps == 0 {
            return Ok(());
        }

        let new_text = if create_text {
            Some(self.create_text(text)?)
        } else {
            None
        };
        let was_connected = self.tree_root(parent) == Some(self.root());
        if has_children {
            let next_revision = self
                .next_mutation_revision()
                .expect("replacement revisions were preflighted");
            self.detach_all_children_for_replacement(parent, was_connected, next_revision);
        }
        if let Some(new_text) = new_text {
            let next_revision = self
                .next_mutation_revision()
                .expect("replacement revisions were preflighted");
            self.append_child_with_revision(parent, new_text, next_revision);
        }

        debug_assert_eq!(self.mutation_revision, final_revision);
        Ok(())
    }

    /// Replaces an Element's children with one detached Element or Text subtree atomically.
    pub fn replace_children_with_node(
        &mut self,
        parent: NodeId,
        new_child: NodeId,
    ) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len() || new_child.index() >= self.nodes.len() {
            return Err(DomError::InvalidNode);
        }
        if parent == new_child || !matches!(&self.nodes[parent.index()].kind, NodeKind::Element(_))
        {
            return Err(DomError::InvalidParent);
        }
        if !matches!(
            &self.nodes[new_child.index()].kind,
            NodeKind::Element(_) | NodeKind::Text(_)
        ) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[new_child.index()].parent.is_some() || new_child == self.root() {
            return Err(DomError::AlreadyParented);
        }
        if self.would_create_cycle(parent, new_child) {
            return Err(DomError::InvalidParent);
        }

        let mut child_count = 0usize;
        let mut last_child = None;
        let mut child = self.nodes[parent.index()].first_child;
        while let Some(child_id) = child {
            if child_count >= self.nodes.len()
                || self.nodes.get(child_id.index()).is_none()
                || !self.sibling_links_are_consistent(parent, child_id)
            {
                return Err(DomError::InvalidParent);
            }
            child_count += 1;
            last_child = Some(child_id);
            child = self.nodes[child_id.index()].next_sibling;
        }
        if last_child != self.nodes[parent.index()].last_child {
            return Err(DomError::InvalidParent);
        }

        let revision = self.next_mutation_revision()?;
        let was_connected = self.tree_root(parent) == Some(self.root());
        if child_count != 0 {
            self.detach_all_children_for_replacement(parent, was_connected, revision);
        }
        self.append_child_with_revision(parent, new_child, revision);
        Ok(())
    }

    /// Replaces a direct child with a detached subtree, preserving both subtrees with one revision.
    pub fn replace_child(
        &mut self,
        parent: NodeId,
        old_child: NodeId,
        new_child: NodeId,
    ) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len()
            || old_child.index() >= self.nodes.len()
            || new_child.index() >= self.nodes.len()
        {
            return Err(DomError::InvalidNode);
        }
        if matches!(&self.nodes[parent.index()].kind, NodeKind::Text(_)) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[old_child.index()].parent != Some(parent) {
            return Err(DomError::NotFoundChild);
        }
        if !self.sibling_links_are_consistent(parent, old_child) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[new_child.index()].parent.is_some() || new_child == self.root() {
            return Err(DomError::AlreadyParented);
        }
        if self.would_create_cycle(parent, new_child) {
            return Err(DomError::InvalidParent);
        }

        let was_connected = self.tree_root(parent) == Some(self.root());
        let previous = self.nodes[old_child.index()].previous_sibling;
        let next_revision = self.next_mutation_revision()?;
        let next_sibling = self.nodes[old_child.index()].next_sibling;
        self.nodes[new_child.index()].parent = Some(parent);
        self.nodes[new_child.index()].previous_sibling = previous;
        self.nodes[new_child.index()].next_sibling = next_sibling;
        if let Some(previous) = previous {
            self.nodes[previous.index()].next_sibling = Some(new_child);
        } else {
            self.nodes[parent.index()].first_child = Some(new_child);
        }
        if let Some(next_sibling) = next_sibling {
            self.nodes[next_sibling.index()].previous_sibling = Some(new_child);
        } else {
            self.nodes[parent.index()].last_child = Some(new_child);
        }
        self.nodes[old_child.index()].parent = None;
        self.nodes[old_child.index()].previous_sibling = None;
        self.nodes[old_child.index()].next_sibling = None;
        self.mutation_revision = next_revision;

        self.update_textarea_ancestor_state_for_subtree(new_child);
        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), next_revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        let rebuild_radio_groups =
            self.recompute_subtree_state_after_removal(old_child, was_connected);
        if rebuild_radio_groups && self.radio_index.is_some() {
            self.rebuild_connected_radio_groups();
        } else {
            self.normalize_radio_subtree_after_tree_change(new_child);
        }
        Ok(())
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len() || child.index() >= self.nodes.len() {
            return Err(DomError::InvalidNode);
        }
        if parent == child || matches!(&self.nodes[parent.index()].kind, NodeKind::Text(_)) {
            return Err(DomError::InvalidParent);
        }
        if child == self.root() {
            return Err(DomError::AlreadyParented);
        }
        if self.would_create_cycle(parent, child) {
            return Err(DomError::InvalidParent);
        }

        let Some(old_parent) = self.nodes[child.index()].parent else {
            let next_revision = self.next_mutation_revision()?;
            self.append_child_with_revision(parent, child, next_revision);
            return Ok(());
        };
        if !self.sibling_links_are_consistent(old_parent, child) {
            return Err(DomError::InvalidParent);
        }
        if old_parent == parent && self.nodes[parent.index()].last_child == Some(child) {
            return Ok(());
        }

        let next_revision = self.next_mutation_revision()?;
        let old_tree_root = self
            .tree_root(child)
            .expect("a parented node has a tree root");
        let destination_tree_root = self
            .tree_root(parent)
            .expect("the destination parent has a tree root");
        let was_connected = old_tree_root == self.root();
        let rebuild_radio_groups =
            self.subtree_affects_connected_radio_groups(child, was_connected);
        self.detach_child_links(old_parent, child);
        self.mutation_revision = next_revision;
        self.invalidate_textarea_value_revisions_for_ancestors(Some(old_parent), next_revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(old_parent));

        self.append_child_links(parent, child);
        self.recompute_subtree_textarea_ancestor_state(child);
        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), next_revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        if rebuild_radio_groups && self.radio_index.is_some() {
            self.rebuild_connected_radio_groups();
        }
        if destination_tree_root != self.root() {
            self.normalize_disconnected_radio_subtree_after_tree_change(
                child,
                destination_tree_root,
            );
        } else if !rebuild_radio_groups || self.radio_index.is_none() {
            self.normalize_radio_subtree_after_tree_change(child);
        }
        Ok(())
    }

    fn append_child_with_revision(&mut self, parent: NodeId, child: NodeId, revision: u64) {
        self.append_child_links(parent, child);
        self.mutation_revision = revision;
        self.update_textarea_ancestor_state_for_subtree(child);
        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        self.normalize_radio_subtree_after_tree_change(child);
    }

    fn append_child_links(&mut self, parent: NodeId, child: NodeId) {
        let previous_last = self.nodes[parent.index()].last_child;
        self.nodes[child.index()].parent = Some(parent);
        self.nodes[child.index()].previous_sibling = previous_last;
        self.nodes[child.index()].next_sibling = None;
        if let Some(last) = previous_last {
            self.nodes[last.index()].next_sibling = Some(child);
        } else {
            self.nodes[parent.index()].first_child = Some(child);
        }
        self.nodes[parent.index()].last_child = Some(child);
    }

    fn detach_child_links(&mut self, parent: NodeId, child: NodeId) {
        let previous = self.nodes[child.index()].previous_sibling;
        let next = self.nodes[child.index()].next_sibling;
        if let Some(previous) = previous {
            self.nodes[previous.index()].next_sibling = next;
        } else {
            self.nodes[parent.index()].first_child = next;
        }
        if let Some(next) = next {
            self.nodes[next.index()].previous_sibling = previous;
        } else {
            self.nodes[parent.index()].last_child = previous;
        }
        self.nodes[child.index()].parent = None;
        self.nodes[child.index()].previous_sibling = None;
        self.nodes[child.index()].next_sibling = None;
    }

    fn detach_all_children_for_replacement(
        &mut self,
        parent: NodeId,
        was_connected: bool,
        revision: u64,
    ) {
        let mut child = self.nodes[parent.index()].first_child;
        self.nodes[parent.index()].first_child = None;
        self.nodes[parent.index()].last_child = None;

        let mut rebuild_radio_groups = false;
        while let Some(child_id) = child {
            let next_sibling = self.nodes[child_id.index()].next_sibling;
            let child_node = &mut self.nodes[child_id.index()];
            child_node.parent = None;
            child_node.previous_sibling = None;
            child_node.next_sibling = None;
            rebuild_radio_groups |=
                self.recompute_subtree_state_after_removal(child_id, was_connected);
            child = next_sibling;
        }

        self.mutation_revision = revision;
        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        if rebuild_radio_groups {
            self.rebuild_connected_radio_groups();
        }
    }

    pub fn insert_before(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        child: NodeId,
    ) -> Result<(), DomError> {
        self.validate_insert_before(parent, reference, child)?;

        let previous = self.nodes[reference.index()].previous_sibling;
        let next_revision = self.next_mutation_revision()?;
        self.link_before(parent, reference, previous, child);
        self.mutation_revision = next_revision;
        self.update_textarea_ancestor_state_for_subtree(child);
        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), next_revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        Ok(())
    }

    /// Inserts before `reference` when the caller already knows its adjacent predecessor.
    /// Returns `InvalidParent` without mutation if `previous` is not adjacent to `reference`.
    pub fn insert_before_with_predecessor(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        previous: Option<NodeId>,
        child: NodeId,
    ) -> Result<(), DomError> {
        self.validate_insert_before(parent, reference, child)?;

        let is_adjacent = match previous {
            Some(previous) => self.nodes.get(previous.index()).is_some_and(|node| {
                node.parent == Some(parent)
                    && node.next_sibling == Some(reference)
                    && self.nodes[reference.index()].previous_sibling == Some(previous)
            }),
            None => {
                self.nodes[parent.index()].first_child == Some(reference)
                    && self.nodes[reference.index()].previous_sibling.is_none()
            }
        };
        if !is_adjacent {
            return Err(DomError::InvalidParent);
        }

        let next_revision = self.next_mutation_revision()?;
        self.link_before(parent, reference, previous, child);
        self.mutation_revision = next_revision;
        self.update_textarea_ancestor_state_for_subtree(child);
        self.invalidate_textarea_value_revisions_for_ancestors(Some(parent), next_revision);
        self.reset_clean_textarea_carets_for_ancestors(Some(parent));
        Ok(())
    }

    fn validate_insert_before(
        &self,
        parent: NodeId,
        reference: NodeId,
        child: NodeId,
    ) -> Result<(), DomError> {
        if parent.index() >= self.nodes.len()
            || reference.index() >= self.nodes.len()
            || child.index() >= self.nodes.len()
        {
            return Err(DomError::InvalidNode);
        }
        if parent == child || matches!(&self.nodes[parent.index()].kind, NodeKind::Text(_)) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[reference.index()].parent != Some(parent) {
            return Err(DomError::InvalidParent);
        }
        if !self.sibling_links_are_consistent(parent, reference) {
            return Err(DomError::InvalidParent);
        }
        if self.nodes[child.index()].parent.is_some() || child == self.root() {
            return Err(DomError::AlreadyParented);
        }
        if self.would_create_cycle(parent, child) {
            return Err(DomError::InvalidParent);
        }
        Ok(())
    }

    fn sibling_links_are_consistent(&self, parent: NodeId, child: NodeId) -> bool {
        let node = &self.nodes[child.index()];
        let previous_is_consistent = match node.previous_sibling {
            Some(previous) => self.nodes.get(previous.index()).is_some_and(|sibling| {
                sibling.parent == Some(parent) && sibling.next_sibling == Some(child)
            }),
            None => self.nodes[parent.index()].first_child == Some(child),
        };
        let next_is_consistent = match node.next_sibling {
            Some(next) => self.nodes.get(next.index()).is_some_and(|sibling| {
                sibling.parent == Some(parent) && sibling.previous_sibling == Some(child)
            }),
            None => self.nodes[parent.index()].last_child == Some(child),
        };
        previous_is_consistent && next_is_consistent
    }

    fn link_before(
        &mut self,
        parent: NodeId,
        reference: NodeId,
        previous: Option<NodeId>,
        child: NodeId,
    ) {
        self.nodes[child.index()].parent = Some(parent);
        self.nodes[child.index()].previous_sibling = previous;
        self.nodes[child.index()].next_sibling = Some(reference);
        if let Some(previous) = previous {
            self.nodes[previous.index()].next_sibling = Some(child);
        } else {
            self.nodes[parent.index()].first_child = Some(child);
        }
        self.nodes[reference.index()].previous_sibling = Some(child);
        self.normalize_radio_subtree_after_tree_change(child);
    }

    fn would_create_cycle(&self, parent: NodeId, child: NodeId) -> bool {
        // Newly created nodes are leaves, so parser appends take this constant-time fast path.
        if self.nodes[child.index()].first_child.is_none() {
            return false;
        }

        let mut ancestor = Some(parent);
        while let Some(node_id) = ancestor {
            if node_id == child {
                return true;
            }
            ancestor = self.nodes[node_id.index()].parent;
        }
        false
    }

    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    #[must_use]
    pub fn previous_sibling(&self, child: NodeId) -> Option<NodeId> {
        self.node(child)?.previous_sibling()
    }

    pub fn node_ids(&self) -> impl ExactSizeIterator<Item = NodeId> + '_ {
        (0..self.nodes.len())
            .map(|index| NodeId::from_index(index).expect("stored node index fits"))
    }

    pub fn children(&self, parent: NodeId) -> Children<'_> {
        Children {
            document: self,
            next: self.node(parent).and_then(Node::first_child),
        }
    }
}

fn attributes_string_payload_bytes(attributes: &[Attribute]) -> Result<usize, DomError> {
    attributes.iter().try_fold(0usize, |bytes, attribute| {
        bytes
            .checked_add(attribute.name.len())
            .and_then(|bytes| bytes.checked_add(attribute.value.len()))
            .ok_or(DomError::StringPayloadLimitExceeded)
    })
}

fn is_supported_attribute_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || matches!(first, b'_' | b':'))
        && bytes
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b':' | b'-'))
}

fn checkedness_state(states: &[u8], node_index: usize) -> u8 {
    states
        .get(node_index / CHECKEDNESS_STATES_PER_BYTE)
        .map_or(CHECKEDNESS_CLEAN, |byte| {
            (byte >> ((node_index % CHECKEDNESS_STATES_PER_BYTE) * 2)) & CHECKEDNESS_STATE_MASK
        })
}

fn checkedness_is_dirty(state: u8) -> bool {
    matches!(
        state,
        CHECKEDNESS_DIRTY_UNCHECKED | CHECKEDNESS_DIRTY_CHECKED
    )
}

fn input_indeterminate_state(states: &[u8], node_index: usize) -> bool {
    states
        .get(node_index / INPUT_INDETERMINATE_STATES_PER_BYTE)
        .is_some_and(|byte| byte & (1 << (node_index % INPUT_INDETERMINATE_STATES_PER_BYTE)) != 0)
}

fn set_input_indeterminate_state(states: &mut [u8], node_index: usize, indeterminate: bool) {
    let byte_index = node_index / INPUT_INDETERMINATE_STATES_PER_BYTE;
    let mask = 1 << (node_index % INPUT_INDETERMINATE_STATES_PER_BYTE);
    if indeterminate {
        states[byte_index] |= mask;
    } else {
        states[byte_index] &= !mask;
    }
}

fn set_checkedness_state(states: &mut [u8], node_index: usize, state: u8) {
    let byte_index = node_index / CHECKEDNESS_STATES_PER_BYTE;
    let shift = (node_index % CHECKEDNESS_STATES_PER_BYTE) * 2;
    let mask = CHECKEDNESS_STATE_MASK << shift;
    states[byte_index] = (states[byte_index] & !mask) | (state << shift);
}

fn is_checkable_input(element: &ElementData) -> bool {
    is_input_element(element)
        && input_type(element).is_some_and(|input_type| {
            input_type.eq_ignore_ascii_case("checkbox") || input_type.eq_ignore_ascii_case("radio")
        })
}

fn is_input_element(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
}

fn is_supported_label_control(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("button")
        || is_button_input(element)
        || is_checkbox_input(element)
        || is_radio_input(element)
        || is_text_input(element)
        || is_textarea(element)
        || is_supported_single_select(element)
}

fn is_checkbox_input(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && input_type(element).is_some_and(|input_type| input_type.eq_ignore_ascii_case("checkbox"))
}

fn is_reset_input(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && input_type(element).is_some_and(|input_type| input_type.eq_ignore_ascii_case("reset"))
}

fn is_button_input(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && input_type(element).is_some_and(|input_type| {
            input_type.eq_ignore_ascii_case("button")
                || input_type.eq_ignore_ascii_case("reset")
                || input_type.eq_ignore_ascii_case("submit")
        })
}

fn is_radio_input(element: &ElementData) -> bool {
    is_radio_input_with_attributes(&element.tag_name, &element.attributes)
}

fn is_radio_input_with_attributes(tag_name: &str, attributes: &[Attribute]) -> bool {
    tag_name.eq_ignore_ascii_case("input")
        && attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case("radio"))
}

fn element_attribute_value<'a>(element: &'a ElementData, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value.as_ref())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputValueMode {
    Value,
    Default,
    DefaultOrOn,
    Filename,
}

fn input_value_mode(element: &ElementData) -> Option<InputValueMode> {
    element
        .tag_name
        .eq_ignore_ascii_case("input")
        .then(|| input_value_mode_for_type(input_type(element)))
}

fn input_value_mode_for_type(input_type: Option<&str>) -> InputValueMode {
    let Some(input_type) = input_type else {
        return InputValueMode::Value;
    };
    if input_type.eq_ignore_ascii_case("checkbox") || input_type.eq_ignore_ascii_case("radio") {
        InputValueMode::DefaultOrOn
    } else if input_type.eq_ignore_ascii_case("file") {
        InputValueMode::Filename
    } else if ["hidden", "submit", "image", "reset", "button"]
        .iter()
        .any(|known_type| input_type.eq_ignore_ascii_case(known_type))
    {
        InputValueMode::Default
    } else {
        InputValueMode::Value
    }
}

fn current_input_value(element: &ElementData) -> String {
    let value = element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("value"))
        .map_or("", |attribute| attribute.value.as_ref());
    if is_text_input(element) {
        sanitize_text_input_value(value)
    } else {
        value.to_owned()
    }
}

fn set_attribute_value_in_list(attributes: &mut Vec<Attribute>, name: &str, value: &str) {
    if let Some(attribute) = attributes
        .iter_mut()
        .find(|attribute| attribute.name.eq_ignore_ascii_case(name))
    {
        attribute.value = value.into();
    } else {
        attributes.push(Attribute::new(name, value));
    }
}

fn is_text_input(element: &ElementData) -> bool {
    if !element.tag_name.eq_ignore_ascii_case("input") {
        return false;
    }
    let Some(input_type) = input_type(element) else {
        return true;
    };
    ![
        "hidden",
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
    ]
    .iter()
    .any(|known_type| input_type.eq_ignore_ascii_case(known_type))
}

fn is_implicit_submission_blocking_input(element: &ElementData) -> bool {
    is_text_input(element)
        || input_type(element).is_some_and(|input_type| {
            [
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
            ]
            .iter()
            .any(|kind| input_type.eq_ignore_ascii_case(kind))
        })
}

fn is_textarea(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("textarea")
}

fn textarea_line_bounds(value: &str, offset: usize) -> (usize, usize) {
    let start = value[..offset].rfind('\n').map_or(0, |newline| newline + 1);
    let end = value[offset..]
        .find('\n')
        .map_or(value.len(), |newline| offset + newline);
    (start, end)
}

fn textarea_grapheme_column(value: &str, current: usize) -> usize {
    let (line_start, _) = textarea_line_bounds(value, current);
    value[line_start..current].graphemes(true).count()
}

fn move_textarea_caret_vertically(
    value: &str,
    current: usize,
    down: bool,
    preferred_column: usize,
) -> usize {
    let (current_start, current_end) = textarea_line_bounds(value, current);
    let Some((target_start, target_end)) = (if down {
        (current_end < value.len()).then(|| {
            let start = current_end + 1;
            let end = value[start..]
                .find('\n')
                .map_or(value.len(), |newline| start + newline);
            (start, end)
        })
    } else {
        (current_start > 0).then(|| {
            let end = current_start - 1;
            let start = value[..end].rfind('\n').map_or(0, |newline| newline + 1);
            (start, end)
        })
    }) else {
        return current;
    };
    value[target_start..target_end]
        .grapheme_indices(true)
        .nth(preferred_column)
        .map_or(target_end, |(offset, _)| target_start + offset)
}

fn input_type(element: &ElementData) -> Option<&str> {
    element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
        .map(|attribute| attribute.value.as_ref())
}

fn first_value_attribute(element_attributes: &[Attribute]) -> Option<&str> {
    element_attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("value"))
        .map(|attribute| attribute.value.as_ref())
}

fn grapheme_boundary_at_or_after(value: &str, offset: usize) -> usize {
    let offset = offset.min(value.len());
    if offset == value.len() {
        return value.len();
    }
    value
        .grapheme_indices(true)
        .find_map(|(start, grapheme)| {
            let end = start + grapheme.len();
            (offset < end).then_some(if offset <= start { start } else { end })
        })
        .unwrap_or(value.len())
}

fn has_checked_attribute(element: &ElementData) -> bool {
    has_attribute(element, "checked")
}

fn has_attribute(element: &ElementData, name: &str) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case(name))
}

fn is_supported_single_select(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("select") && !has_attribute(element, "multiple")
}

fn is_option_element(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("option")
}

fn is_optgroup_element(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("optgroup")
}

fn select_display_size_is_one(element: &ElementData) -> bool {
    let Some(size) = element_attribute_value(element, "size") else {
        return true;
    };
    let size = size.trim_matches(is_ascii_html_whitespace);
    if size.is_empty() || !size.bytes().all(|byte| byte.is_ascii_digit()) {
        return true;
    }
    size.trim_start_matches('0') == "1"
}

fn select_display_size_is_listbox(element: &ElementData) -> bool {
    let Some(size) = element_attribute_value(element, "size") else {
        return false;
    };
    let size = size.trim_matches(is_ascii_html_whitespace);
    if size.is_empty() || !size.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let significant = size.trim_start_matches('0');
    significant.len() > 1
        || significant
            .as_bytes()
            .first()
            .is_some_and(|digit| *digit > b'1')
}

fn is_ascii_html_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}

fn characters_match_ascii_case_insensitively(expected: char, actual: char) -> bool {
    if expected.is_ascii() && actual.is_ascii() {
        expected.eq_ignore_ascii_case(&actual)
    } else {
        expected == actual
    }
}

fn sanitized_text_input_value_bytes(value: &str) -> usize {
    value
        .bytes()
        .filter(|byte| !matches!(*byte, b'\r' | b'\n'))
        .count()
}

fn text_input_grapheme_byte_offset_for_utf16(value: &str, offset: usize) -> usize {
    let mut utf16_offset = 0;
    for (byte_offset, grapheme) in value.grapheme_indices(true) {
        if offset <= utf16_offset {
            return byte_offset;
        }
        let next_utf16_offset = utf16_offset + grapheme.encode_utf16().count();
        if offset < next_utf16_offset {
            return byte_offset;
        }
        utf16_offset = next_utf16_offset;
    }
    value.len()
}

fn text_input_value_matches(current: &str, next: &str) -> bool {
    current.chars().eq(next
        .chars()
        .filter(|character| !matches!(*character, '\r' | '\n')))
}

fn normalized_textarea_chars(value: &str) -> impl Iterator<Item = char> + '_ {
    let mut characters = value.chars().peekable();
    std::iter::from_fn(move || match characters.next()? {
        '\r' => {
            if characters.peek() == Some(&'\n') {
                characters.next();
            }
            Some('\n')
        }
        character => Some(character),
    })
}

fn textarea_value_matches(current: &str, next: &str) -> bool {
    current.chars().eq(normalized_textarea_chars(next))
}

fn normalized_textarea_value_bytes(value: &str) -> usize {
    normalized_textarea_chars(value).map(char::len_utf8).sum()
}

fn append_normalized_textarea_text(value: &str, destination: &mut String) {
    destination.extend(normalized_textarea_chars(value));
}

fn append_normalized_textarea_chunk(
    value: &str,
    destination: &mut String,
    pending_carriage_return: &mut bool,
) {
    for character in value.chars() {
        if *pending_carriage_return {
            destination.push('\n');
            *pending_carriage_return = false;
            if character == '\n' {
                continue;
            }
        }
        if character == '\r' {
            *pending_carriage_return = true;
        } else {
            destination.push(character);
        }
    }
}

fn sanitize_text_input_value(value: &str) -> String {
    let mut sanitized = String::with_capacity(sanitized_text_input_value_bytes(value));
    sanitized.extend(
        value
            .chars()
            .filter(|character| !matches!(*character, '\r' | '\n')),
    );
    sanitized
}

fn node_kind_usage(kind: &NodeKind) -> Result<(usize, usize), DomError> {
    match kind {
        NodeKind::Document => Ok((0, 0)),
        NodeKind::Element(element) => {
            let strings = attributes_string_payload_bytes(&element.attributes)?
                .checked_add(element.tag_name.len())
                .ok_or(DomError::StringPayloadLimitExceeded)?;
            Ok((element.attributes.len(), strings))
        }
        NodeKind::Text(text) => Ok((0, text.len())),
    }
}

pub struct Children<'a> {
    document: &'a Document,
    next: Option<NodeId>,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.next?;
        self.next = self.document.node(current).and_then(Node::next_sibling);
        Some(current)
    }
}

pub struct SelectOptionNodes<'a> {
    document: &'a Document,
    select_children: Children<'a>,
    optgroup_children: Option<Children<'a>>,
}

impl Iterator for SelectOptionNodes<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(children) = self.optgroup_children.as_mut() {
                if let Some(option_id) = children.next() {
                    if self.document.node(option_id).is_some_and(|node| {
                        matches!(node.kind(), NodeKind::Element(element) if is_option_element(element))
                    }) {
                        return Some(option_id);
                    }
                    continue;
                }
                self.optgroup_children = None;
            }

            let child_id = self.select_children.next()?;
            let Some(NodeKind::Element(element)) = self.document.node(child_id).map(Node::kind)
            else {
                continue;
            };
            if is_option_element(element) {
                return Some(child_id);
            }
            if is_optgroup_element(element) {
                self.optgroup_children = Some(self.document.children(child_id));
            }
        }
    }
}

impl FormSubmissionEntries<'_> {
    /// Returns the activated submitter, or `None` for a no-button implicit fallback.
    #[must_use]
    pub const fn submitter(&self) -> Option<NodeId> {
        self.submitter
    }

    /// Returns the form associated with this submission.
    #[must_use]
    pub const fn form(&self) -> NodeId {
        self.form
    }
}

impl<'a> Iterator for FormSubmissionEntries<'a> {
    type Item = (Cow<'a, str>, Cow<'a, str>);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let node_id = self.current?;
            self.current = self
                .document
                .next_node_within_subtree(node_id, self.tree_root);
            let node = self.document.node(node_id)?;
            let NodeKind::Element(element) = node.kind() else {
                continue;
            };

            let inherited = node
                .parent()
                .and_then(|parent| self.contexts.get(parent.index()).copied())
                .unwrap_or_default();
            let is_disabled_fieldset = element.tag_name.eq_ignore_ascii_case("fieldset")
                && has_attribute(element, "disabled");
            let context = FormSubmissionContext {
                nearest_form: if element.tag_name.eq_ignore_ascii_case("form") {
                    Some(node_id)
                } else {
                    inherited.nearest_form
                },
                in_datalist: inherited.in_datalist
                    || element.tag_name.eq_ignore_ascii_case("datalist"),
                disabled_by_fieldset: inherited.disabled_by_fieldset
                    || (inherited.is_disabled_fieldset
                        && inherited.first_legend != Some(node_id)),
                is_disabled_fieldset,
                first_legend: is_disabled_fieldset.then(|| {
                    self.document.children(node_id).find(|child_id| {
                        matches!(self.document.node(*child_id).map(Node::kind),
                            Some(NodeKind::Element(child)) if child.tag_name.eq_ignore_ascii_case("legend"))
                    })
                }).flatten(),
            };
            self.contexts[node_id.index()] = context;

            let is_input = element.tag_name.eq_ignore_ascii_case("input");
            let is_textarea = element.tag_name.eq_ignore_ascii_case("textarea");
            let is_button = element.tag_name.eq_ignore_ascii_case("button");
            if !is_input && !is_textarea && !is_button {
                continue;
            }
            if context.in_datalist
                || context.disabled_by_fieldset
                || has_attribute(element, "disabled")
            {
                continue;
            }

            let form_owner = match element_attribute_value(element, "form") {
                Some(reference)
                    if !reference.is_empty()
                        && self.form_id_is_first_match
                        && self.form_id == Some(reference) =>
                {
                    Some(self.form)
                }
                Some(_) => None,
                None => context.nearest_form,
            };
            if form_owner != Some(self.form) {
                continue;
            }

            let Some(name) =
                element_attribute_value(element, "name").filter(|name| !name.is_empty())
            else {
                continue;
            };

            if self.submitter == Some(node_id) {
                let value = element_attribute_value(element, "value").unwrap_or("");
                return Some((Cow::Borrowed(name), Cow::Borrowed(value)));
            }
            if is_button {
                continue;
            }
            if is_input {
                if is_checkable_input(element) {
                    if self.document.input_checkedness(node_id) != Some(true) {
                        continue;
                    }
                    let value = element_attribute_value(element, "value").unwrap_or("on");
                    return Some((Cow::Borrowed(name), Cow::Borrowed(value)));
                }
                if is_text_input(element) {
                    let Some(value) = self.document.text_input_value_cow(node_id) else {
                        continue;
                    };
                    return Some((Cow::Borrowed(name), value));
                }
                continue;
            }
            if is_textarea {
                let Some(value) = self.document.textarea_value_cow(node_id) else {
                    continue;
                };
                return Some((Cow::Borrowed(name), value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Attribute, CHECKEDNESS_STATES_PER_BYTE, Document, DocumentLimits, DomError, ElementData,
        INPUT_INDETERMINATE_STATES_PER_BYTE, ImplicitSubmissionInfo, MAX_TEXT_NODE_DATA_BYTES,
        NodeId, NodeKind, TextInputCaretMove, TextInputSelectionDirection,
    };
    use std::borrow::Cow;
    use std::sync::Arc;

    fn limits(nodes: usize, attributes: usize, strings: usize) -> DocumentLimits {
        DocumentLimits {
            max_nodes: nodes,
            max_attributes: attributes,
            max_string_payload_bytes: strings,
        }
    }

    #[test]
    fn append_preserves_child_order_without_child_vectors() {
        let mut document = Document::new();
        let a = document.create_element("a", vec![]).unwrap();
        let b = document.create_text("b").unwrap();
        document.append_child(document.root(), a).unwrap();
        document.append_child(document.root(), b).unwrap();

        assert_eq!(
            document.children(document.root()).collect::<Vec<_>>(),
            vec![a, b]
        );
        assert!(matches!(document.node(b).unwrap().kind(), NodeKind::Text(text) if &**text == "b"));
    }

    #[test]
    fn append_moves_attached_subtrees_to_the_destination_end() {
        let mut document = Document::new();
        let source = document.create_element("source", vec![]).unwrap();
        let destination = document.create_element("destination", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let moving = document.create_element("moving", vec![]).unwrap();
        let source_last = document.create_element("source-last", vec![]).unwrap();
        let nested = document.create_text("nested").unwrap();
        let destination_first = document
            .create_element("destination-first", vec![])
            .unwrap();
        document.append_child(document.root(), source).unwrap();
        document.append_child(document.root(), destination).unwrap();
        document.append_child(source, first).unwrap();
        document.append_child(source, moving).unwrap();
        document.append_child(source, source_last).unwrap();
        document.append_child(moving, nested).unwrap();
        document
            .append_child(destination, destination_first)
            .unwrap();

        let before_move = document.mutation_revision();
        document.append_child(destination, moving).unwrap();
        assert_eq!(document.mutation_revision(), before_move + 1);
        assert_eq!(
            document.children(source).collect::<Vec<_>>(),
            [first, source_last]
        );
        assert_eq!(
            document.children(destination).collect::<Vec<_>>(),
            [destination_first, moving]
        );
        assert_eq!(document.node(moving).unwrap().parent(), Some(destination));
        assert_eq!(
            document.node(moving).unwrap().previous_sibling(),
            Some(destination_first)
        );
        assert_eq!(document.node(moving).unwrap().next_sibling(), None);
        assert_eq!(document.node(nested).unwrap().parent(), Some(moving));

        let before_reorder = document.mutation_revision();
        document.append_child(source, first).unwrap();
        assert_eq!(document.mutation_revision(), before_reorder + 1);
        assert_eq!(
            document.children(source).collect::<Vec<_>>(),
            [source_last, first]
        );

        let before_no_op = document.mutation_revision();
        document.append_child(source, first).unwrap();
        assert_eq!(document.mutation_revision(), before_no_op);
    }

    #[test]
    fn append_reparent_preserves_connected_radio_groups_and_textarea_ancestry() {
        let mut document = Document::new();
        let first_form = document
            .create_element("form", vec![Attribute::new("id", "first-form")])
            .unwrap();
        let second_form = document
            .create_element("form", vec![Attribute::new("id", "second-form")])
            .unwrap();
        let source = document.create_element("section", vec![]).unwrap();
        let destination = document.create_element("aside", vec![]).unwrap();
        let detached_destination = document.create_element("detached", vec![]).unwrap();
        let wrapper = document.create_element("div", vec![]).unwrap();
        let first_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("form", "first-form"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("form", "second-form"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), first_form).unwrap();
        document.append_child(document.root(), second_form).unwrap();
        document.append_child(document.root(), source).unwrap();
        document.append_child(document.root(), destination).unwrap();
        document.append_child(wrapper, first_radio).unwrap();
        document.append_child(wrapper, second_radio).unwrap();
        document.append_child(source, wrapper).unwrap();
        document.set_input_checkedness(first_radio, true).unwrap();
        document.set_input_checkedness(second_radio, true).unwrap();
        assert_eq!(document.input_checkedness(first_radio), Some(true));
        assert_eq!(document.input_checkedness(second_radio), Some(true));

        document.append_child(destination, wrapper).unwrap();
        assert_eq!(document.input_checkedness(first_radio), Some(true));
        assert_eq!(document.input_checkedness(second_radio), Some(true));
        assert_eq!(
            document.radio_group_key(first_radio).unwrap().1,
            Some(first_form)
        );
        assert_eq!(
            document.radio_group_key(second_radio).unwrap().1,
            Some(second_form)
        );

        document
            .append_child(detached_destination, wrapper)
            .unwrap();
        assert_eq!(document.input_checkedness(first_radio), Some(true));
        assert_eq!(document.input_checkedness(second_radio), Some(false));
        assert_eq!(document.radio_group_key(first_radio).unwrap().1, None);
        assert_eq!(document.radio_group_key(second_radio).unwrap().1, None);

        let occupied_destination = document
            .create_element("form", vec![Attribute::new("id", "detached-form")])
            .unwrap();
        let destination_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document
            .append_child(occupied_destination, destination_radio)
            .unwrap();
        document
            .append_child(occupied_destination, wrapper)
            .unwrap();
        assert_eq!(document.input_checkedness(destination_radio), Some(true));
        assert_eq!(document.input_checkedness(first_radio), Some(false));
        assert_eq!(document.input_checkedness(second_radio), Some(false));
        assert_eq!(
            document.radio_group_key(destination_radio).unwrap().1,
            Some(occupied_destination)
        );
        assert_eq!(
            document.radio_group_key(first_radio).unwrap().1,
            Some(occupied_destination)
        );

        let first_textarea = document.create_element("textarea", vec![]).unwrap();
        let second_textarea = document.create_element("textarea", vec![]).unwrap();
        let outside = document.create_element("div", vec![]).unwrap();
        let textarea_child = document.create_element("span", vec![]).unwrap();
        let text = document.create_text("value").unwrap();
        document
            .append_child(document.root(), first_textarea)
            .unwrap();
        document
            .append_child(document.root(), second_textarea)
            .unwrap();
        document.append_child(document.root(), outside).unwrap();
        document
            .append_child(first_textarea, textarea_child)
            .unwrap();
        document.append_child(textarea_child, text).unwrap();
        assert!(document.node(textarea_child).unwrap().has_textarea_ancestor);
        assert!(document.node(text).unwrap().has_textarea_ancestor);

        document.append_child(outside, textarea_child).unwrap();
        assert!(!document.node(textarea_child).unwrap().has_textarea_ancestor);
        assert!(!document.node(text).unwrap().has_textarea_ancestor);
        document
            .append_child(second_textarea, textarea_child)
            .unwrap();
        assert!(document.node(textarea_child).unwrap().has_textarea_ancestor);
        assert!(document.node(text).unwrap().has_textarea_ancestor);
        assert_eq!(
            document.textarea_value(second_textarea).as_deref(),
            Some("value")
        );
    }

    #[test]
    fn append_reparent_rejects_cycles_and_revision_exhaustion_atomically() {
        let mut document = Document::new();
        let source = document.create_element("source", vec![]).unwrap();
        let destination = document.create_element("destination", vec![]).unwrap();
        let moving = document.create_element("moving", vec![]).unwrap();
        let descendant = document.create_element("descendant", vec![]).unwrap();
        let source_last = document.create_element("source-last", vec![]).unwrap();
        document.append_child(document.root(), source).unwrap();
        document.append_child(document.root(), destination).unwrap();
        document.append_child(source, moving).unwrap();
        document.append_child(moving, descendant).unwrap();
        document.append_child(source, source_last).unwrap();

        let revision = document.mutation_revision();
        assert_eq!(
            document.append_child(descendant, moving),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(document.node(moving).unwrap().parent(), Some(source));
        assert_eq!(document.node(descendant).unwrap().first_child(), None);

        document.mutation_revision = u64::MAX;
        assert_eq!(
            document.append_child(destination, moving),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.node(moving).unwrap().parent(), Some(source));
        assert_eq!(document.node(moving).unwrap().previous_sibling(), None);
        assert_eq!(
            document.node(moving).unwrap().next_sibling(),
            Some(source_last)
        );
        assert_eq!(document.node(source).unwrap().first_child(), Some(moving));
        assert_eq!(
            document.node(source).unwrap().last_child(),
            Some(source_last)
        );
        assert_eq!(document.node(destination).unwrap().first_child(), None);

        document.append_child(source, source_last).unwrap();
        assert_eq!(document.mutation_revision(), u64::MAX);
    }

    #[test]
    fn document_snapshots_share_immutable_text_and_attribute_values() {
        let mut document = Document::new();
        let image = document
            .create_element(
                "img",
                vec![Attribute::new("alt", "a detailed image description")],
            )
            .unwrap();
        let text = document.create_text("a long paragraph source").unwrap();
        document.append_child(document.root(), image).unwrap();
        document.append_child(document.root(), text).unwrap();
        let snapshot = document.clone();

        let NodeKind::Text(source) = document.node(text).unwrap().kind() else {
            panic!("expected a text node");
        };
        let NodeKind::Text(snapshot_source) = snapshot.node(text).unwrap().kind() else {
            panic!("expected a text snapshot");
        };
        assert!(Arc::ptr_eq(source, snapshot_source));

        let NodeKind::Element(element) = document.node(image).unwrap().kind() else {
            panic!("expected an image element");
        };
        let NodeKind::Element(snapshot_element) = snapshot.node(image).unwrap().kind() else {
            panic!("expected an image snapshot");
        };
        assert!(Arc::ptr_eq(
            &element.attributes[0].value,
            &snapshot_element.attributes[0].value
        ));

        document
            .set_text_node_data(text, "updated paragraph")
            .unwrap();
        document
            .set_element_attribute_value(image, "alt", "updated description")
            .unwrap();
        assert!(matches!(
            snapshot.node(text).unwrap().kind(),
            NodeKind::Text(source) if source.as_ref() == "a long paragraph source"
        ));
        assert_eq!(
            snapshot
                .get_element_attribute_value(image, "alt")
                .unwrap()
                .as_deref(),
            Some("a detailed image description")
        );
    }

    #[test]
    fn single_select_value_and_index_keep_bounded_live_selectedness() {
        let mut document = Document::new();
        let select = document
            .create_element(
                "select",
                vec![Attribute::new("id", "choices"), Attribute::new("size", "2")],
            )
            .unwrap();
        let first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "first"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        let first_text = document.create_text("  First\n  choice ").unwrap();
        let second = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "second"),
                    Attribute::new("value", "two"),
                ],
            )
            .unwrap();
        let second_text = document.create_text("Second").unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, first).unwrap();
        document.append_child(first, first_text).unwrap();
        document.append_child(select, second).unwrap();
        document.append_child(second, second_text).unwrap();

        assert_eq!(document.select_selected_option(select), Some(first));
        assert_eq!(document.select_selected_index(select), Some(0));
        assert_eq!(
            document.select_value(select).as_deref(),
            Some("First choice")
        );
        assert_eq!(
            document.select_selected_option_is_dirty(select),
            Some(false)
        );
        assert_eq!(
            document.memory_stats().select_selected_option_state_bytes,
            0
        );

        let before_write = document.mutation_revision();
        assert_eq!(document.set_select_selected_index(select, 0), Ok(true));
        assert_eq!(document.mutation_revision(), before_write + 1);
        assert_eq!(document.select_selected_option_is_dirty(select), Some(true));
        let stats = document.memory_stats();
        assert_eq!(
            stats.select_selected_option_state_bytes,
            document.len() * std::mem::size_of::<u32>()
        );
        assert!(
            stats.select_selected_option_state_buffer_capacity_bytes
                >= stats.select_selected_option_state_bytes
        );
        assert!(
            stats.accounted_bytes() >= stats.select_selected_option_state_buffer_capacity_bytes
        );
        document.create_element("div", vec![]).unwrap();
        assert_eq!(
            document.memory_stats().select_selected_option_state_bytes,
            document.len() * std::mem::size_of::<u32>()
        );

        let snapshot = document.clone();
        assert_eq!(document.set_select_value(select, "two"), Ok(true));
        assert_eq!(document.select_selected_index(select), Some(1));
        assert_eq!(document.select_value(select).as_deref(), Some("two"));
        assert_eq!(snapshot.select_selected_index(select), Some(0));
        assert_eq!(document.set_select_value(select, "missing"), Ok(true));
        assert_eq!(document.select_selected_index(select), Some(-1));
        assert_eq!(document.select_value(select).as_deref(), Some(""));
        let revision = document.mutation_revision();
        assert_eq!(document.set_select_selected_index(select, 99), Ok(false));
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(
            document.option_value(first).as_deref(),
            Some("First choice")
        );
    }

    #[test]
    fn single_select_reflection_includes_direct_optgroup_options() {
        let mut document = Document::new();
        let select = document
            .create_element("select", vec![Attribute::new("size", "2")])
            .unwrap();
        let first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("value", "first"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        let enabled_group = document
            .create_element("optgroup", vec![Attribute::new("label", "Enabled")])
            .unwrap();
        let grouped = document
            .create_element("option", vec![Attribute::new("value", "second")])
            .unwrap();
        let disabled_group = document
            .create_element(
                "optgroup",
                vec![
                    Attribute::new("label", "Disabled"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        let disabled_group_option = document
            .create_element("option", vec![Attribute::new("value", "third")])
            .unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, first).unwrap();
        document.append_child(select, enabled_group).unwrap();
        document.append_child(enabled_group, grouped).unwrap();
        document.append_child(select, disabled_group).unwrap();
        document
            .append_child(disabled_group, disabled_group_option)
            .unwrap();

        assert_eq!(
            document
                .single_select_options(select)
                .unwrap()
                .collect::<Vec<_>>(),
            [first, grouped, disabled_group_option]
        );
        assert_eq!(document.option_is_disabled(grouped), Some(false));
        assert_eq!(
            document.option_is_disabled(disabled_group_option),
            Some(true)
        );
        assert_eq!(document.select_selected_index(select), Some(0));
        assert_eq!(document.set_select_value(select, "second"), Ok(true));
        assert_eq!(document.select_selected_index(select), Some(1));
        assert_eq!(document.select_value(select).as_deref(), Some("second"));
        assert_eq!(
            document.set_select_selected_index(select, 2),
            Ok(true),
            "script selection can refer to a disabled option in the option list"
        );
        assert_eq!(document.select_selected_index(select), Some(2));
        assert_eq!(document.select_value(select).as_deref(), Some("third"));

        let default_select = document.create_element("select", Vec::new()).unwrap();
        let default_disabled_group = document
            .create_element("optgroup", vec![Attribute::new("disabled", "")])
            .unwrap();
        let default_disabled_option = document.create_element("option", Vec::new()).unwrap();
        let default_enabled_group = document.create_element("optgroup", Vec::new()).unwrap();
        let default_enabled_option = document
            .create_element("option", vec![Attribute::new("value", "fallback")])
            .unwrap();
        document
            .append_child(document.root(), default_select)
            .unwrap();
        document
            .append_child(default_select, default_disabled_group)
            .unwrap();
        document
            .append_child(default_disabled_group, default_disabled_option)
            .unwrap();
        document
            .append_child(default_select, default_enabled_group)
            .unwrap();
        document
            .append_child(default_enabled_group, default_enabled_option)
            .unwrap();

        assert_eq!(
            document.select_selected_option(default_select),
            Some(default_enabled_option)
        );
        assert_eq!(document.select_selected_index(default_select), Some(1));
        assert_eq!(
            document.select_value(default_select).as_deref(),
            Some("fallback")
        );
    }

    #[test]
    fn option_selected_reflection_uses_supported_single_select_state() {
        let mut document = Document::new();
        let select = document
            .create_element("select", vec![Attribute::new("size", "2")])
            .unwrap();
        let first = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        let group = document.create_element("optgroup", Vec::new()).unwrap();
        let grouped = document.create_element("option", Vec::new()).unwrap();
        let nested_group = document.create_element("optgroup", Vec::new()).unwrap();
        let nested = document.create_element("option", Vec::new()).unwrap();
        let disabled_group = document
            .create_element("optgroup", vec![Attribute::new("disabled", "")])
            .unwrap();
        let disabled = document.create_element("option", Vec::new()).unwrap();
        let outside = document.create_element("option", Vec::new()).unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, first).unwrap();
        document.append_child(select, group).unwrap();
        document.append_child(group, grouped).unwrap();
        document.append_child(group, nested_group).unwrap();
        document.append_child(nested_group, nested).unwrap();
        document.append_child(select, disabled_group).unwrap();
        document.append_child(disabled_group, disabled).unwrap();
        document.append_child(document.root(), outside).unwrap();

        assert_eq!(document.option_is_selected(first), Some(true));
        assert_eq!(document.option_is_selected(grouped), Some(false));
        assert_eq!(document.option_is_selected(nested), None);
        assert_eq!(document.option_is_selected(disabled), Some(false));
        assert_eq!(document.option_is_selected(outside), None);
        assert!(document.is_supported_single_select_option(first));
        assert!(document.is_supported_single_select_option(grouped));
        assert!(document.is_supported_single_select_option(disabled));
        assert!(!document.is_supported_single_select_option(nested));
        assert!(!document.is_supported_single_select_option(outside));
        let initial_revision = document.mutation_revision();
        let initial_snapshot = document.clone();

        assert_eq!(document.set_option_selected(grouped, true), Ok(true));
        assert_eq!(document.mutation_revision(), initial_revision + 1);
        assert_eq!(document.select_selected_option(select), Some(grouped));
        assert_eq!(document.option_is_selected(first), Some(false));
        assert_eq!(document.option_is_selected(grouped), Some(true));
        assert_eq!(document.has_element_attribute(first, "selected"), Ok(true));
        assert_eq!(
            document.has_element_attribute(grouped, "selected"),
            Ok(false)
        );
        assert_eq!(initial_snapshot.select_selected_option(select), Some(first));
        assert_eq!(initial_snapshot.option_is_selected(first), Some(true));

        assert_eq!(document.set_option_selected(disabled, true), Ok(true));
        assert_eq!(document.option_is_selected(grouped), Some(false));
        assert_eq!(document.option_is_selected(disabled), Some(true));
        assert_eq!(document.set_option_selected(disabled, false), Ok(true));
        assert_eq!(document.select_selected_option(select), None);
        assert_eq!(document.option_is_selected(disabled), Some(false));
        assert_eq!(document.has_element_attribute(first, "selected"), Ok(true));
        assert_eq!(
            document.set_option_selected(outside, true),
            Err(DomError::InvalidNode)
        );
        assert_eq!(
            document.set_option_selected(nested, true),
            Err(DomError::InvalidNode)
        );

        let multiple = document
            .create_element("select", vec![Attribute::new("multiple", "")])
            .unwrap();
        let multiple_option = document.create_element("option", Vec::new()).unwrap();
        document.append_child(document.root(), multiple).unwrap();
        document.append_child(multiple, multiple_option).unwrap();
        assert_eq!(document.option_is_selected(multiple_option), None);
        assert!(!document.is_supported_single_select_option(multiple_option));
        assert_eq!(
            document.set_option_selected(multiple_option, true),
            Err(DomError::InvalidNode)
        );

        let dropdown = document.create_element("select", Vec::new()).unwrap();
        let dropdown_first = document.create_element("option", Vec::new()).unwrap();
        let dropdown_second = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        document.append_child(document.root(), dropdown).unwrap();
        document.append_child(dropdown, dropdown_first).unwrap();
        document.append_child(dropdown, dropdown_second).unwrap();
        assert_eq!(
            document.set_option_selected(dropdown_second, false),
            Ok(true)
        );
        assert_eq!(
            document.select_selected_option(dropdown),
            Some(dropdown_first),
            "a size-one select keeps its first enabled fallback"
        );
    }

    #[test]
    fn option_label_prefix_uses_label_attribute_or_collapsed_text() {
        let mut document = Document::new();
        let labeled = document
            .create_element(
                "option",
                vec![
                    Attribute::new("label", "Morning delivery"),
                    Attribute::new("value", "am"),
                ],
            )
            .unwrap();
        let ignored_label_text = document.create_text("Different text").unwrap();
        let text_labeled = document
            .create_element(
                "option",
                vec![Attribute::new("label", ""), Attribute::new("value", "pm")],
            )
            .unwrap();
        let leading_text = document.create_text(" \tEven").unwrap();
        let span = document.create_element("span", Vec::new()).unwrap();
        let span_text = document.create_text("ing  today ").unwrap();
        let script = document.create_element("script", Vec::new()).unwrap();
        let script_text = document.create_text("ignored script").unwrap();
        document.append_child(document.root(), labeled).unwrap();
        document.append_child(labeled, ignored_label_text).unwrap();
        document
            .append_child(document.root(), text_labeled)
            .unwrap();
        document.append_child(text_labeled, leading_text).unwrap();
        document.append_child(text_labeled, span).unwrap();
        document.append_child(span, span_text).unwrap();
        document.append_child(text_labeled, script).unwrap();
        document.append_child(script, script_text).unwrap();

        assert_eq!(
            document.option_label_starts_with(labeled, "mOR"),
            Some(true)
        );
        assert_eq!(
            document.option_label_starts_with(labeled, "different"),
            Some(false)
        );
        assert_eq!(
            document.option_label_starts_with(labeled, "am"),
            Some(false)
        );
        assert_eq!(
            document.option_label(labeled).as_deref(),
            Some("Morning delivery")
        );
        assert_eq!(
            document.option_label_starts_with(text_labeled, "EVENING T"),
            Some(true)
        );
        assert_eq!(
            document.option_label(text_labeled).as_deref(),
            Some("Evening today")
        );
        assert_eq!(
            document.option_label_starts_with(text_labeled, "pm"),
            Some(false)
        );
        assert_eq!(
            document.option_label_starts_with(text_labeled, "ignored"),
            Some(false)
        );
        assert_eq!(
            document.option_label_starts_with(leading_text, "Even"),
            None
        );
        assert_eq!(document.option_label(leading_text), None);
    }

    #[test]
    fn option_label_maximum_preserves_utf8_and_collapsed_whitespace() {
        let mut document = Document::new();
        let attributed = document
            .create_element("option", vec![Attribute::new("label", "日a本語")])
            .unwrap();
        let text_labeled = document.create_element("option", Vec::new()).unwrap();
        let text = document.create_text("A \t日本語 tail").unwrap();
        document.append_child(document.root(), attributed).unwrap();
        document
            .append_child(document.root(), text_labeled)
            .unwrap();
        document.append_child(text_labeled, text).unwrap();

        assert_eq!(
            document.option_label_with_max_bytes(attributed, 4),
            Some("日a".into())
        );
        assert_eq!(
            document.option_label_with_max_bytes(attributed, 5),
            Some("日a".into())
        );
        assert_eq!(
            document.option_label_with_max_bytes(text_labeled, 5),
            Some("A 日".into())
        );
        assert_eq!(
            document.option_label_with_max_bytes(text_labeled, 4),
            Some("A".into())
        );
        assert_eq!(
            document.option_label_with_max_bytes(text_labeled, usize::MAX),
            Some("A 日本語 tail".into())
        );
    }

    #[test]
    fn single_select_clean_defaults_follow_selected_attributes_and_size() {
        let mut document = Document::new();
        let select = document
            .create_element(
                "select",
                vec![Attribute::new("id", "choices"), Attribute::new("size", "2")],
            )
            .unwrap();
        let first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "first"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element("option", vec![Attribute::new("id", "second")])
            .unwrap();
        let empty = document
            .create_element(
                "select",
                vec![Attribute::new("id", "empty"), Attribute::new("size", "2")],
            )
            .unwrap();
        let no_selection = document
            .create_element("option", vec![Attribute::new("id", "none-a")])
            .unwrap();
        let default_size = document
            .create_element("select", vec![Attribute::new("id", "default-size")])
            .unwrap();
        let oversized_size = document
            .create_element(
                "select",
                vec![
                    Attribute::new("id", "oversized-size"),
                    Attribute::new("size", "999999999999999999999999999"),
                ],
            )
            .unwrap();
        let zero_size = document
            .create_element("select", vec![Attribute::new("size", "0")])
            .unwrap();
        let invalid_size = document
            .create_element("select", vec![Attribute::new("size", "invalid")])
            .unwrap();
        let disabled = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "disabled"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        let enabled = document
            .create_element("option", vec![Attribute::new("id", "enabled")])
            .unwrap();
        let oversized_option = document
            .create_element("option", vec![Attribute::new("id", "oversized-option")])
            .unwrap();
        for node in [
            select,
            empty,
            default_size,
            oversized_size,
            zero_size,
            invalid_size,
        ] {
            document.append_child(document.root(), node).unwrap();
        }
        document.append_child(select, first).unwrap();
        document.append_child(select, second).unwrap();
        document.append_child(empty, no_selection).unwrap();
        document.append_child(default_size, disabled).unwrap();
        document.append_child(default_size, enabled).unwrap();
        document
            .append_child(oversized_size, oversized_option)
            .unwrap();

        assert_eq!(document.select_selected_index(select), Some(0));
        document
            .set_element_boolean_attribute(second, "selected", true)
            .unwrap();
        assert_eq!(document.select_selected_index(select), Some(1));
        assert_eq!(document.select_selected_index(empty), Some(-1));
        assert_eq!(document.select_selected_index(default_size), Some(1));
        assert_eq!(document.select_selected_option(default_size), Some(enabled));
        assert_eq!(document.select_selected_index(oversized_size), Some(-1));
        assert_eq!(document.select_is_listbox(select), Some(true));
        assert_eq!(document.select_is_listbox(default_size), Some(false));
        assert_eq!(document.select_is_listbox(oversized_size), Some(true));
        assert_eq!(document.select_is_listbox(zero_size), Some(false));
        assert_eq!(document.select_is_listbox(invalid_size), Some(false));
        assert_eq!(document.select_is_display_size_one(select), Some(false));
        assert_eq!(
            document.select_is_display_size_one(default_size),
            Some(true)
        );
        assert_eq!(
            document.select_is_display_size_one(oversized_size),
            Some(false)
        );
        assert_eq!(document.select_is_display_size_one(zero_size), Some(false));
        assert_eq!(
            document.select_is_display_size_one(invalid_size),
            Some(true)
        );

        assert_eq!(document.set_select_selected_index(select, 0), Ok(true));
        document
            .set_element_boolean_attribute(first, "selected", false)
            .unwrap();
        assert_eq!(document.select_selected_option(select), Some(first));
    }

    #[test]
    fn listbox_disabled_options_and_selects_block_user_interaction() {
        let mut document = Document::new();
        let listbox = document
            .create_element("select", vec![Attribute::new("size", "2")])
            .unwrap();
        let disabled_group = document
            .create_element("optgroup", vec![Attribute::new("disabled", "")])
            .unwrap();
        let grouped_option = document.create_element("option", Vec::new()).unwrap();
        let grouped_text = document.create_text("Unavailable in this group").unwrap();
        let disabled_select = document
            .create_element(
                "select",
                vec![Attribute::new("size", "2"), Attribute::new("disabled", "")],
            )
            .unwrap();
        let disabled_option = document
            .create_element("option", vec![Attribute::new("disabled", "")])
            .unwrap();
        let option_text = document.create_text("Unavailable").unwrap();
        let multiple = document
            .create_element(
                "select",
                vec![Attribute::new("size", "2"), Attribute::new("multiple", "")],
            )
            .unwrap();
        document.append_child(document.root(), listbox).unwrap();
        document.append_child(listbox, disabled_group).unwrap();
        document
            .append_child(disabled_group, grouped_option)
            .unwrap();
        document.append_child(grouped_option, grouped_text).unwrap();
        document
            .append_child(document.root(), disabled_select)
            .unwrap();
        document
            .append_child(disabled_select, disabled_option)
            .unwrap();
        document.append_child(disabled_option, option_text).unwrap();
        document.append_child(document.root(), multiple).unwrap();

        assert_eq!(document.select_is_listbox(listbox), Some(true));
        assert_eq!(document.select_is_listbox(disabled_select), Some(true));
        assert_eq!(document.select_is_listbox(multiple), None);
        assert_eq!(document.option_is_disabled(grouped_option), Some(true));
        assert!(document.is_within_disabled_supported_form_control(grouped_option));
        assert!(document.is_within_disabled_supported_form_control(grouped_text));
        assert_eq!(
            document.supported_form_control_is_disabled(disabled_select),
            Some(true)
        );
        assert!(document.is_within_disabled_supported_form_control(disabled_option));
        assert!(document.is_within_disabled_supported_form_control(option_text));
    }

    #[test]
    fn mutation_revision_tracks_effective_changes_and_ignores_noops() {
        let mut document = Document::new();
        assert_eq!(document.mutation_revision(), 0);

        let element = document.create_element("div", vec![]).unwrap();
        assert_eq!(document.mutation_revision(), 1);
        let text = document.create_text("before").unwrap();
        assert_eq!(document.mutation_revision(), 2);

        let attributes = vec![Attribute::new("class", "ready")];
        document
            .set_element_attributes(element, attributes.clone())
            .unwrap();
        assert_eq!(document.mutation_revision(), 3);
        document
            .set_element_attributes(element, attributes)
            .unwrap();
        assert_eq!(document.mutation_revision(), 3);

        document.set_text_node_data(text, "after").unwrap();
        assert_eq!(document.mutation_revision(), 4);
        document.set_text_node_data(text, "after").unwrap();
        assert_eq!(document.mutation_revision(), 4);

        document.append_child(document.root(), element).unwrap();
        assert_eq!(document.mutation_revision(), 5);
        document.append_child(element, text).unwrap();
        assert_eq!(document.mutation_revision(), 6);
    }

    #[test]
    fn textarea_value_revision_tracks_value_sources_without_caret_or_unrelated_changes() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let default_text = document.create_text("ab").unwrap();
        let unrelated = document.create_element("div", vec![]).unwrap();

        assert_eq!(document.textarea_value_revision(textarea), Some(0));
        assert_eq!(document.textarea_value_revision(unrelated), None);
        assert_eq!(document.textarea_value_revision(document.root()), None);
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, default_text).unwrap();
        let mut revision = document.textarea_value_revision(textarea).unwrap();
        assert!(revision > 0);

        document.set_text_input_caret_offset(textarea, 1).unwrap();
        assert_eq!(document.textarea_value_revision(textarea), Some(revision));
        document.append_child(document.root(), unrelated).unwrap();
        document
            .set_element_attribute(unrelated, "title", "unrelated")
            .unwrap();
        assert_eq!(document.textarea_value_revision(textarea), Some(revision));

        document.set_text_node_data(default_text, "abcd").unwrap();
        let next_revision = document.textarea_value_revision(textarea).unwrap();
        assert!(next_revision > revision);
        revision = next_revision;
        document.set_text_node_data(default_text, "abcd").unwrap();
        assert_eq!(document.textarea_value_revision(textarea), Some(revision));

        let wrapper = document.create_element("span", vec![]).unwrap();
        let nested_text = document.create_text("nested").unwrap();
        document.append_child(wrapper, nested_text).unwrap();
        document.append_child(textarea, wrapper).unwrap();
        let next_revision = document.textarea_value_revision(textarea).unwrap();
        assert!(next_revision > revision);
        revision = next_revision;

        let anchor = document.create_text("tail").unwrap();
        let before_anchor_append = revision;
        document.append_child(textarea, anchor).unwrap();
        revision = document.textarea_value_revision(textarea).unwrap();
        assert!(revision > before_anchor_append);
        let first_inserted = document.create_text("first").unwrap();
        document
            .insert_before(textarea, anchor, first_inserted)
            .unwrap();
        let next_revision = document.textarea_value_revision(textarea).unwrap();
        assert!(next_revision > revision);
        revision = next_revision;
        let second_inserted = document.create_text("second").unwrap();
        document
            .insert_before_with_predecessor(textarea, anchor, Some(first_inserted), second_inserted)
            .unwrap();
        let next_revision = document.textarea_value_revision(textarea).unwrap();
        assert!(next_revision > revision);
        revision = next_revision;

        let clean_value = document.textarea_value(textarea).unwrap();
        assert_eq!(
            document.set_textarea_value(textarea, &clean_value),
            Ok(true)
        );
        let next_revision = document.textarea_value_revision(textarea).unwrap();
        assert!(
            next_revision > revision,
            "the first equal write changes the live-value source"
        );
        revision = next_revision;
        assert_eq!(
            document.set_textarea_value(textarea, &clean_value),
            Ok(true)
        );
        assert_eq!(document.textarea_value_revision(textarea), Some(revision));
        assert_eq!(document.set_textarea_value(textarea, "live"), Ok(true));
        let next_revision = document.textarea_value_revision(textarea).unwrap();
        assert!(next_revision > revision);

        let stats = document.memory_stats();
        assert_eq!(stats.textarea_value_revision_count, 1);
        assert_eq!(
            stats.textarea_value_revision_buffer_capacity_bytes,
            document
                .textarea_value_revisions
                .as_ref()
                .map_or(0, |revisions| {
                    revisions
                        .values
                        .capacity()
                        .saturating_mul(std::mem::size_of::<(super::NodeId, u64)>())
                        .saturating_add(std::mem::size_of::<super::TextareaValueRevisions>())
                })
        );
        assert!(stats.accounted_bytes() >= stats.textarea_value_revision_buffer_capacity_bytes);
    }

    #[test]
    fn single_attribute_updates_preserve_order_and_ignore_noops() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "p",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("class", "idle"),
                    Attribute::new("title", "fixture"),
                ],
            )
            .unwrap();
        let before_revision = document.mutation_revision();

        document
            .set_element_attribute_value(element, "class", "active")
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "status"),
                    Attribute::new("class", "active"),
                    Attribute::new("title", "fixture"),
                ]
        ));

        let before_add_revision = document.mutation_revision();
        document
            .set_element_attribute_value(element, "data-state", "ready")
            .unwrap();
        assert_eq!(document.mutation_revision(), before_add_revision + 1);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes.last() == Some(&Attribute::new("data-state", "ready"))
        ));

        let before_noop_revision = document.mutation_revision();
        document
            .set_element_attribute_value(element, "class", "active")
            .unwrap();
        assert_eq!(document.mutation_revision(), before_noop_revision);
    }

    #[test]
    fn details_summary_ownership_and_open_toggle_follow_element_children() {
        let mut document = Document::new();
        let details = document
            .create_element("DETAILS", vec![])
            .expect("details fits default document limits");
        let text = document.create_text("before").unwrap();
        let intervening = document.create_element("div", vec![]).unwrap();
        let first_summary = document.create_element("SUMMARY", vec![]).unwrap();
        let second_summary = document.create_element("summary", vec![]).unwrap();
        document.append_child(document.root(), details).unwrap();
        document.append_child(details, text).unwrap();
        document.append_child(details, intervening).unwrap();
        document.append_child(details, first_summary).unwrap();
        document.append_child(details, second_summary).unwrap();

        assert_eq!(document.details_summary(details), Some(first_summary));
        assert_eq!(document.summary_details_owner(first_summary), Some(details));
        assert_eq!(document.summary_details_owner(second_summary), None);
        assert_eq!(document.details_is_open(details), Some(false));

        let closed_revision = document.mutation_revision();
        assert_eq!(document.toggle_details_open(details), Ok(true));
        assert_eq!(document.details_is_open(details), Some(true));
        assert_eq!(document.mutation_revision(), closed_revision + 1);

        let open_revision = document.mutation_revision();
        assert_eq!(document.toggle_details_open(details), Ok(false));
        assert_eq!(document.details_is_open(details), Some(false));
        assert_eq!(document.mutation_revision(), open_revision + 1);
        assert_eq!(
            document.toggle_details_open(first_summary),
            Err(DomError::InvalidNode)
        );
    }

    #[test]
    fn html_attribute_mutations_are_case_insensitive_ordered_and_bounded() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("TITLE", "old"),
                    Attribute::new("class", "idle"),
                ],
            )
            .unwrap();
        assert_eq!(
            document.get_element_attribute_value(element, "title"),
            Ok(Some("old".into()))
        );
        assert_eq!(
            document.get_element_attribute_value(element, "missing"),
            Ok(None)
        );
        let initial_bytes = document.memory_stats().string_payload_bytes;
        let initial_revision = document.mutation_revision();

        document
            .set_element_attribute(element, "TiTle", "fresh")
            .unwrap();
        assert_eq!(document.mutation_revision(), initial_revision + 1);
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            initial_bytes + "fresh".len() - "old".len()
        );
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "status"),
                    Attribute::new("title", "fresh"),
                    Attribute::new("class", "idle"),
                ]
        ));
        document
            .set_element_attribute(element, "title", "fresh")
            .unwrap();
        assert_eq!(document.mutation_revision(), initial_revision + 1);

        document
            .set_element_attribute(element, "DATA-state", "ready")
            .unwrap();
        assert_eq!(document.mutation_revision(), initial_revision + 2);
        assert_eq!(document.memory_stats().attribute_count, 4);
        document.remove_element_attribute(element, "TITLE").unwrap();
        assert_eq!(document.mutation_revision(), initial_revision + 3);
        assert_eq!(
            document.get_element_attribute_value(element, "title"),
            Ok(None)
        );
        assert_eq!(
            document.remove_element_attribute(element, "title"),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), initial_revision + 3);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "status"),
                    Attribute::new("class", "idle"),
                    Attribute::new("data-state", "ready"),
                ]
        ));

        let before_invalid = document.memory_stats();
        assert_eq!(
            document.set_element_attribute(element, "bad name", "value"),
            Err(DomError::InvalidAttributeName)
        );
        assert_eq!(document.memory_stats(), before_invalid);
        assert_eq!(document.mutation_revision(), initial_revision + 3);
    }

    #[test]
    fn html_attribute_presence_and_toggle_preserve_noops_and_order() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("TITLE", "ready"),
                ],
            )
            .unwrap();
        let initial_bytes = document.memory_stats().string_payload_bytes;
        let initial_revision = document.mutation_revision();

        assert_eq!(document.has_element_attribute(element, "title"), Ok(true));
        assert_eq!(document.has_element_attribute(element, "TiTlE"), Ok(true));
        assert_eq!(
            document.has_element_attribute(element, "bad name"),
            Ok(false)
        );
        assert_eq!(
            document.has_element_attribute(document.root(), "id"),
            Err(DomError::InvalidNode)
        );

        assert_eq!(
            document.toggle_element_attribute(element, "title", Some(true)),
            Ok(true)
        );
        assert_eq!(document.mutation_revision(), initial_revision);
        assert_eq!(document.memory_stats().string_payload_bytes, initial_bytes);

        assert_eq!(
            document.toggle_element_attribute(element, "TITLE", None),
            Ok(false)
        );
        assert_eq!(document.has_element_attribute(element, "title"), Ok(false));
        assert_eq!(document.mutation_revision(), initial_revision + 1);

        assert_eq!(
            document.toggle_element_attribute(element, "data-state", Some(false)),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), initial_revision + 1);
        assert_eq!(
            document.toggle_element_attribute(element, "DATA-state", None),
            Ok(true)
        );
        assert_eq!(
            document.get_element_attribute_value(element, "data-state"),
            Ok(Some(String::new()))
        );
        assert_eq!(document.memory_stats().attribute_count, 2);
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            initial_bytes - "TITLE".len() - "ready".len() + "data-state".len()
        );
        assert_eq!(document.mutation_revision(), initial_revision + 2);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "status"),
                    Attribute::new("data-state", ""),
                ]
        ));
        assert_eq!(
            document.toggle_element_attribute(element, "data-state", Some(true)),
            Ok(true)
        );
        assert_eq!(document.mutation_revision(), initial_revision + 2);
        assert_eq!(
            document.toggle_element_attribute(element, "data-state", Some(false)),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), initial_revision + 3);
        assert_eq!(
            document.toggle_element_attribute(element, "bad name", Some(true)),
            Err(DomError::InvalidAttributeName)
        );
    }

    #[test]
    fn attribute_toggle_removes_only_first_duplicate_and_returns_dom_result() {
        let mut document = Document::new();
        let forced = document
            .create_element(
                "input",
                vec![
                    Attribute::new("disabled", "first"),
                    Attribute::new("DISABLED", "second"),
                ],
            )
            .unwrap();
        let unforced = document
            .create_element(
                "div",
                vec![
                    Attribute::new("aria-hidden", "first"),
                    Attribute::new("ARIA-HIDDEN", "second"),
                ],
            )
            .unwrap();

        assert_eq!(
            document.toggle_element_attribute(forced, "disabled", Some(false)),
            Ok(false)
        );
        assert_eq!(document.has_element_attribute(forced, "disabled"), Ok(true));
        assert_eq!(
            document.get_element_attribute_value(forced, "disabled"),
            Ok(Some("second".to_owned()))
        );
        assert_eq!(
            document.toggle_element_attribute(unforced, "aria-hidden", None),
            Ok(false)
        );
        assert_eq!(
            document.has_element_attribute(unforced, "aria-hidden"),
            Ok(true)
        );
        assert!(matches!(
            document.node(unforced).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [Attribute::new("ARIA-HIDDEN", "second")]
        ));
    }

    #[test]
    fn attribute_toggle_rejects_budget_overflow_atomically() {
        let mut attribute_limited = Document::with_limits(limits(2, 1, 32)).unwrap();
        let element = attribute_limited
            .create_element("p", vec![Attribute::new("id", "status")])
            .unwrap();
        let before_stats = attribute_limited.memory_stats();
        let before_revision = attribute_limited.mutation_revision();
        assert_eq!(
            attribute_limited.toggle_element_attribute(element, "class", Some(true)),
            Err(DomError::AttributeLimitExceeded)
        );
        assert_eq!(attribute_limited.memory_stats(), before_stats);
        assert_eq!(attribute_limited.mutation_revision(), before_revision);

        let mut string_limited = Document::with_limits(limits(2, 2, 7)).unwrap();
        let element = string_limited
            .create_element("p", vec![Attribute::new("class", "x")])
            .unwrap();
        let before_stats = string_limited.memory_stats();
        let before_revision = string_limited.mutation_revision();
        assert_eq!(
            string_limited.toggle_element_attribute(element, "title", None),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(string_limited.memory_stats(), before_stats);
        assert_eq!(string_limited.mutation_revision(), before_revision);
    }

    #[test]
    fn boolean_attribute_updates_preserve_order_and_ignore_noops() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "choice"),
                    Attribute::new("DISABLED", "false"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .unwrap();
        let before_revision = document.mutation_revision();
        let before_bytes = document.memory_stats().string_payload_bytes;

        document
            .set_element_boolean_attribute(element, "disabled", true)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            before_bytes - "false".len()
        );
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "choice"),
                    Attribute::new("DISABLED", ""),
                    Attribute::new("type", "checkbox"),
                ]
        ));

        document
            .set_element_boolean_attribute(element, "disabled", true)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);

        document
            .set_element_boolean_attribute(element, "disabled", false)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 2);
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            before_bytes - "DISABLEDfalse".len()
        );
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "choice"),
                    Attribute::new("type", "checkbox"),
                ]
        ));

        document
            .set_element_boolean_attribute(element, "disabled", true)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 3);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "choice"),
                    Attribute::new("type", "checkbox"),
                    Attribute::new("disabled", ""),
                ]
        ));
        document
            .set_element_boolean_attribute(element, "disabled", true)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 3);
    }

    #[test]
    fn boolean_attribute_updates_enforce_document_budgets_atomically() {
        let mut attribute_limited = Document::with_limits(limits(2, 1, 32)).unwrap();
        let element = attribute_limited
            .create_element("input", vec![Attribute::new("id", "x")])
            .unwrap();
        let before_stats = attribute_limited.memory_stats();
        let before_revision = attribute_limited.mutation_revision();
        assert_eq!(
            attribute_limited.set_element_boolean_attribute(element, "disabled", true),
            Err(DomError::AttributeLimitExceeded)
        );
        assert_eq!(attribute_limited.memory_stats(), before_stats);
        assert_eq!(attribute_limited.mutation_revision(), before_revision);

        let mut string_limited = Document::with_limits(limits(2, 2, 10)).unwrap();
        let element = string_limited
            .create_element("input", vec![Attribute::new("id", "x")])
            .unwrap();
        let before_stats = string_limited.memory_stats();
        let before_revision = string_limited.mutation_revision();
        assert_eq!(
            string_limited.set_element_boolean_attribute(element, "disabled", true),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(string_limited.memory_stats(), before_stats);
        assert_eq!(string_limited.mutation_revision(), before_revision);
        assert_eq!(
            string_limited.set_element_boolean_attribute(string_limited.root(), "disabled", true),
            Err(DomError::InvalidNode)
        );
    }

    #[test]
    fn single_attribute_updates_enforce_document_budgets_atomically() {
        let mut attribute_limited = Document::with_limits(limits(2, 1, 32)).unwrap();
        let element = attribute_limited
            .create_element("p", vec![Attribute::new("id", "status")])
            .unwrap();
        let before_stats = attribute_limited.memory_stats();
        let before_revision = attribute_limited.mutation_revision();
        assert_eq!(
            attribute_limited.set_element_attribute_value(element, "class", "active"),
            Err(DomError::AttributeLimitExceeded)
        );
        assert_eq!(
            attribute_limited.set_element_attribute(element, "data-state", "ready"),
            Err(DomError::AttributeLimitExceeded)
        );
        assert_eq!(attribute_limited.memory_stats(), before_stats);
        assert_eq!(attribute_limited.mutation_revision(), before_revision);

        let mut string_limited = Document::with_limits(limits(2, 1, 7)).unwrap();
        let element = string_limited
            .create_element("p", vec![Attribute::new("class", "x")])
            .unwrap();
        let before_stats = string_limited.memory_stats();
        let before_revision = string_limited.mutation_revision();
        assert_eq!(
            string_limited.set_element_attribute_value(element, "class", "long"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(string_limited.memory_stats(), before_stats);
        assert_eq!(string_limited.mutation_revision(), before_revision);
        assert!(matches!(
            string_limited.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [Attribute::new("class", "x")]
        ));
        assert_eq!(
            string_limited.set_element_attribute_value(string_limited.root(), "class", "active",),
            Err(DomError::InvalidNode)
        );

        let mut attribute_string_limited = Document::with_limits(limits(2, 2, 10)).unwrap();
        let element = attribute_string_limited
            .create_element("p", vec![Attribute::new("id", "x")])
            .unwrap();
        let before_stats = attribute_string_limited.memory_stats();
        let before_revision = attribute_string_limited.mutation_revision();
        assert_eq!(
            attribute_string_limited.set_element_attribute(element, "title", "value"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(attribute_string_limited.memory_stats(), before_stats);
        assert_eq!(
            attribute_string_limited.mutation_revision(),
            before_revision
        );
    }

    #[test]
    fn single_attribute_update_preserves_other_attribute_order_and_accounts_bytes() {
        let mut document = Document::new();
        let element = document
            .create_element(
                "p",
                vec![
                    Attribute::new("id", "status"),
                    Attribute::new("class", "idle"),
                    Attribute::new("title", "fixture"),
                ],
            )
            .unwrap();
        let before_bytes = document.memory_stats().string_payload_bytes;

        document
            .set_element_attribute_value(element, "class", "ready")
            .unwrap();
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            before_bytes + "ready".len() - "idle".len()
        );
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [
                    Attribute::new("id", "status"),
                    Attribute::new("class", "ready"),
                    Attribute::new("title", "fixture"),
                ]
        ));
    }

    #[test]
    fn text_replacement_enforces_utf8_byte_limit_atomically() {
        let mut document = Document::new();
        let text = document.create_text("kept").unwrap();
        let before_revision = document.mutation_revision();
        let accepted = "é".repeat(MAX_TEXT_NODE_DATA_BYTES / "é".len());
        document.set_text_node_data(text, &accepted).unwrap();
        assert_eq!(
            document.mutation_revision(),
            before_revision + 1,
            "the configured limit is measured in UTF-8 bytes"
        );

        let oversized = "x".repeat(MAX_TEXT_NODE_DATA_BYTES + 1);
        let before_revision = document.mutation_revision();
        assert_eq!(
            document.set_text_node_data(text, &oversized),
            Err(DomError::TextDataTooLarge)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value) if value.as_ref() == accepted)
        );
    }

    #[test]
    fn document_limits_require_capacity_for_the_root() {
        assert_eq!(
            Document::with_limits(limits(0, 0, 0)).map(|_| ()),
            Err(DomError::InvalidLimits)
        );
    }

    #[test]
    fn document_limits_cannot_exceed_the_default_maxima() {
        let defaults = DocumentLimits::default();
        let over_limit = [
            DocumentLimits {
                max_nodes: defaults.max_nodes + 1,
                ..defaults
            },
            DocumentLimits {
                max_attributes: defaults.max_attributes + 1,
                ..defaults
            },
            DocumentLimits {
                max_string_payload_bytes: defaults.max_string_payload_bytes + 1,
                ..defaults
            },
        ];
        for limits in over_limit {
            assert_eq!(
                Document::with_limits(limits).map(|_| ()),
                Err(DomError::InvalidLimits)
            );
        }
    }

    #[test]
    fn node_limit_counts_detached_nodes_and_rejects_atomically() {
        let mut document = Document::with_limits(limits(2, 0, 4)).unwrap();
        let element = document.create_element("x", vec![]).unwrap();
        let before_revision = document.mutation_revision();

        assert_eq!(document.create_text(""), Err(DomError::NodeLimitExceeded));
        assert_eq!(document.len(), 2);
        assert_eq!(document.node(element).unwrap().parent(), None);
        assert_eq!(document.mutation_revision(), before_revision);
    }

    #[test]
    fn attribute_limit_counts_across_elements_and_attribute_replacement_is_atomic() {
        let mut document = Document::with_limits(limits(4, 1, 32)).unwrap();
        let first = document
            .create_element("a", vec![Attribute::new("id", "one")])
            .unwrap();
        let second = document.create_element("b", vec![]).unwrap();
        let before_revision = document.mutation_revision();

        assert_eq!(
            document.create_element("c", vec![Attribute::new("class", "three")]),
            Err(DomError::AttributeLimitExceeded)
        );
        assert_eq!(document.len(), 3);
        assert_eq!(document.mutation_revision(), before_revision);
        assert_eq!(
            document.set_element_attributes(second, vec![Attribute::new("title", "two")]),
            Err(DomError::AttributeLimitExceeded)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert!(matches!(
            document.node(second).unwrap().kind(),
            NodeKind::Element(element) if element.attributes.is_empty()
        ));

        document.set_element_attributes(first, vec![]).unwrap();
        document
            .set_element_attributes(second, vec![Attribute::new("title", "two")])
            .unwrap();
        assert_eq!(document.memory_stats().attribute_count, 1);
    }

    #[test]
    fn aggregate_string_limit_covers_tags_attributes_and_text_mutations() {
        let mut document = Document::with_limits(limits(4, 1, 8)).unwrap();
        let element = document
            .create_element("x", vec![Attribute::new("a", "b")])
            .unwrap();
        let text = document.create_text("12345").unwrap();
        assert_eq!(document.memory_stats().string_payload_bytes, 8);

        let before_revision = document.mutation_revision();
        assert_eq!(
            document.set_text_node_data(text, "123456"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert!(matches!(
            document.node(text).unwrap().kind(),
            NodeKind::Text(value) if &**value == "12345"
        ));
        assert_eq!(
            document.set_element_attributes(element, vec![Attribute::new("a", "long")]),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(value)
                if value.attributes == [Attribute::new("a", "b")]
        ));

        assert_eq!(
            document.create_element("yy", vec![]),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(document.len(), 3);
        assert!(matches!(
            document.node(element).unwrap().kind(),
            NodeKind::Element(value) if value.tag_name.as_ref() == "x"
        ));
    }

    #[test]
    fn exact_document_limits_are_accounted_by_memory_stats() {
        let mut document = Document::with_limits(limits(3, 1, 7)).unwrap();
        let element = document
            .create_element("ab", vec![Attribute::new("x", "y")])
            .unwrap();
        let text = document.create_text("123").unwrap();
        document.append_child(document.root(), element).unwrap();
        document.append_child(element, text).unwrap();

        let stats = document.memory_stats();
        assert_eq!(stats.node_count, 3);
        assert_eq!(stats.attribute_count, 1);
        assert_eq!(stats.string_payload_bytes, 7);
    }

    #[test]
    fn text_input_values_follow_clean_attributes_and_preserve_dirty_snapshot_state() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "INPUT",
                vec![
                    Attribute::new("TYPE", "Text"),
                    Attribute::new("VALUE", "first\r\nline"),
                    Attribute::new("value", "duplicate"),
                ],
            )
            .unwrap();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        let div = document.create_element("div", vec![]).unwrap();
        let invalid_type = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "future-state"),
                    Attribute::new("value", "fallback"),
                ],
            )
            .unwrap();
        let email = document
            .create_element("input", vec![Attribute::new("type", "email")])
            .unwrap();
        let url = document
            .create_element("input", vec![Attribute::new("type", "url")])
            .unwrap();

        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("firstline")
        );
        assert!(matches!(
            document.text_input_value_cow(input),
            Some(Cow::Owned(value)) if value == "firstline"
        ));
        assert_eq!(document.text_input_value(checkbox), None);
        assert_eq!(document.text_input_value(div), None);
        assert_eq!(document.text_input_value(email), None);
        assert_eq!(document.text_input_value(url), None);
        assert_eq!(
            document.text_input_value(invalid_type).as_deref(),
            Some("fallback"),
            "invalid type values use the HTML text-state default"
        );
        assert!(matches!(
            document.text_input_value_cow(invalid_type),
            Some(Cow::Borrowed(value)) if value == "fallback"
        ));
        assert_eq!(
            document.set_text_input_value(checkbox, "ignored"),
            Ok(false)
        );
        assert_eq!(document.set_text_input_value(div, "ignored"), Ok(false));
        assert_eq!(document.set_text_input_value(email, " ignored "), Ok(false));
        assert_eq!(document.set_text_input_value(url, " ignored "), Ok(false));

        let before_default_change = document.mutation_revision();
        document
            .set_element_attribute(input, "value", "new\r\ndefault")
            .unwrap();
        assert_eq!(document.mutation_revision(), before_default_change + 1);
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("newdefault")
        );

        let value = "typed\r\nvalue";
        let before_dirty_write = document.memory_stats();
        let before_dirty_revision = document.mutation_revision();
        assert_eq!(document.set_text_input_value(input, value), Ok(true));
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("typedvalue")
        );
        assert!(matches!(
            document.text_input_value_cow(input),
            Some(Cow::Borrowed(value)) if value == "typedvalue"
        ));
        assert_eq!(document.mutation_revision(), before_dirty_revision + 1);
        assert_eq!(
            document.get_element_attribute_value(input, "value"),
            Ok(Some("new\r\ndefault".to_owned())),
            "live-value assignment does not reflect to the content attribute"
        );
        let stats = document.memory_stats();
        assert_eq!(
            stats.string_payload_bytes,
            before_dirty_write.string_payload_bytes + "typedvalue".len()
        );
        assert_eq!(
            stats.text_input_value_state_bytes,
            document.len() * std::mem::size_of::<Option<String>>()
        );
        assert!(
            stats.text_input_value_state_buffer_capacity_bytes
                >= stats.text_input_value_state_bytes
        );
        assert_eq!(
            stats.accounted_bytes(),
            stats.node_buffer_capacity_bytes
                + stats.checkedness_state_buffer_capacity_bytes
                + stats.text_input_value_state_buffer_capacity_bytes
                + stats.text_input_caret_state_buffer_capacity_bytes
                + stats.text_input_selection_state_buffer_capacity_bytes
                + stats.text_input_vertical_navigation_state_buffer_capacity_bytes
                + stats.textarea_scroll_state_buffer_capacity_bytes
                + stats.textarea_value_revision_buffer_capacity_bytes
                + stats.text_input_value_buffer_capacity_bytes
                + stats.attribute_buffer_capacity_bytes
                + stats.string_payload_bytes
                - stats.text_input_value_payload_bytes
        );

        let before_noop_revision = document.mutation_revision();
        assert_eq!(
            document.set_text_input_value(input, "typed\nvalue"),
            Ok(true)
        );
        assert_eq!(document.mutation_revision(), before_noop_revision);

        let mut snapshot = document.clone();
        snapshot
            .set_element_attribute(input, "value", "snapshot default")
            .unwrap();
        assert_eq!(
            snapshot.text_input_value(input).as_deref(),
            Some("typedvalue")
        );
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("typedvalue")
        );

        let value_capacity = document
            .memory_stats()
            .text_input_value_buffer_capacity_bytes;
        assert_eq!(document.set_text_input_value(input, "x"), Ok(true));
        assert_eq!(document.text_input_value(input).as_deref(), Some("x"));
        assert_eq!(
            document
                .memory_stats()
                .text_input_value_buffer_capacity_bytes,
            value_capacity,
            "shorter edits reuse the dirty value buffer"
        );

        let appended = document.create_element("input", vec![]).unwrap();
        assert_eq!(document.text_input_value(appended).as_deref(), Some(""));
        assert_eq!(
            document.memory_stats().text_input_value_state_bytes,
            document.len() * std::mem::size_of::<Option<String>>()
        );
    }

    #[test]
    fn text_input_render_value_uses_placeholder_only_when_sanitized_value_is_empty() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("TYPE", "text"),
                    Attribute::new("VALUE", "\r\n"),
                    Attribute::new("PLACEHOLDER", "hint\r\nline"),
                ],
            )
            .unwrap();

        let (rendered, is_placeholder) = document
            .text_input_render_value_or_placeholder_cow(input, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "hintli");
        assert!(is_placeholder);
        assert_eq!(document.text_input_value_cow(input).as_deref(), Some(""));

        assert_eq!(document.set_text_input_value(input, "typed"), Ok(true));
        let (rendered, is_placeholder) = document
            .text_input_render_value_or_placeholder_cow(input, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "typed");
        assert!(!is_placeholder);

        assert_eq!(document.set_text_input_value(input, ""), Ok(true));
        let (rendered, is_placeholder) = document
            .text_input_render_value_or_placeholder_cow(input, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "hintli");
        assert!(is_placeholder);

        let (rendered, is_placeholder) = document
            .text_input_render_value_or_placeholder_cow(input, 0)
            .unwrap();
        assert_eq!(rendered.as_ref(), "");
        assert!(is_placeholder);
        assert_eq!(document.set_text_input_value(input, "typed"), Ok(true));
        let (rendered, is_placeholder) = document
            .text_input_render_value_or_placeholder_cow(input, 0)
            .unwrap();
        assert_eq!(rendered.as_ref(), "typed");
        assert!(!is_placeholder);
    }

    #[test]
    fn reset_input_render_label_uses_value_or_default_with_a_render_bound() {
        let mut document = Document::new();
        let default_label = document
            .create_element("input", vec![Attribute::new("type", "reset")])
            .unwrap();
        let value_label = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "reset"),
                    Attribute::new("value", "Clear form"),
                ],
            )
            .unwrap();
        let empty_label = document
            .create_element(
                "input",
                vec![Attribute::new("type", "reset"), Attribute::new("value", "")],
            )
            .unwrap();

        assert_eq!(
            document
                .reset_input_render_value_cow(default_label, 16)
                .as_deref(),
            Some("Reset")
        );
        assert_eq!(
            document
                .reset_input_render_value_cow(value_label, 6)
                .as_deref(),
            Some("Clear ")
        );
        assert_eq!(
            document
                .reset_input_render_value_cow(empty_label, 16)
                .as_deref(),
            Some("")
        );
    }

    #[test]
    fn button_input_render_label_uses_live_value_attribute_and_a_grapheme_bound() {
        let mut document = Document::new();
        let button = document
            .create_element("input", vec![Attribute::new("type", "button")])
            .unwrap();
        assert_eq!(
            document
                .button_input_render_value_cow(button, 16)
                .as_deref(),
            Some("")
        );
        assert_eq!(document.reset_input_render_value_cow(button, 16), None);

        document
            .set_element_attribute(button, "value", "A👨‍👩‍👧‍👦B")
            .unwrap();
        assert_eq!(
            document.button_input_render_value_cow(button, 6).as_deref(),
            Some("A"),
            "a capped label ends before a partial grapheme"
        );
        assert_eq!(
            document
                .button_input_render_value_cow(button, 64)
                .as_deref(),
            Some("A👨‍👩‍👧‍👦B")
        );
    }

    #[test]
    fn textarea_values_follow_descendant_text_then_keep_dirty_values_separate() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let first = document.create_text("first\r").unwrap();
        let wrapper = document.create_element("span", vec![]).unwrap();
        let second = document.create_text("\nsecond\rthird").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, first).unwrap();
        document.append_child(textarea, wrapper).unwrap();
        document.append_child(wrapper, second).unwrap();

        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("first\nsecond\nthird")
        );
        assert!(matches!(
            document.textarea_value_cow(textarea),
            Some(Cow::Owned(value)) if value == "first\nsecond\nthird"
        ));
        assert_eq!(
            document.text_input_value(textarea).as_deref(),
            Some("first\nsecond\nthird"),
            "the shared text-control value accessor includes textarea"
        );
        document.set_text_node_data(first, "changed\r").unwrap();
        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("changed\nsecond\nthird"),
            "a clean textarea value follows descendant text updates"
        );

        let before_default_payload = document.memory_stats().string_payload_bytes;
        assert_eq!(
            document.set_textarea_value(textarea, "live\r\nvalue\rlast"),
            Ok(true)
        );
        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("live\nvalue\nlast")
        );
        assert_eq!(
            document.memory_stats().text_input_value_payload_bytes,
            "live\nvalue\nlast".len()
        );
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            before_default_payload + "live\nvalue\nlast".len()
        );
        assert!(document.node(first).is_some_and(|node| {
            matches!(node.kind(), NodeKind::Text(text) if text.as_ref() == "changed\r")
        }));
        assert_eq!(
            document.set_textarea_value(textarea, "live\nvalue\nlast"),
            Ok(true)
        );

        let snapshot = document.clone();
        document.set_text_node_data(first, "changed").unwrap();
        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("live\nvalue\nlast")
        );
        assert_eq!(
            snapshot.textarea_value(textarea).as_deref(),
            Some("live\nvalue\nlast")
        );
    }

    #[test]
    fn textarea_reuses_grapheme_safe_text_control_selection_and_editing_state() {
        let mut document = Document::new();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("readonly", "false")])
            .unwrap();
        let family = "👨‍👩‍👧‍👦";
        let default = format!("A{family}\r\nB");
        let text = document.create_text(default.as_str()).unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();

        assert_eq!(document.text_control_is_read_only(textarea), Some(true));
        assert_eq!(document.text_input_caret_offset(textarea), Some(0));
        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                textarea,
                1,
                1 + family.encode_utf16().count(),
                TextInputSelectionDirection::Forward,
            ),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_range(textarea),
            Some((1, 1 + family.len()))
        );
        assert_eq!(
            document.text_input_selection_offsets_utf16(textarea),
            Some((1, 1 + family.encode_utf16().count()))
        );

        assert_eq!(
            document.set_text_input_value(textarea, "live\r\nvalue"),
            Ok(true)
        );
        assert_eq!(
            document.text_input_value(textarea).as_deref(),
            Some("live\nvalue")
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some("live\nvalue".len()),
            "a changed script value places the caret at its normalized end"
        );
        assert_eq!(document.text_input_selection_range(textarea), None);
        assert!(
            document.node(text).is_some_and(|node| matches!(
                node.kind(),
                NodeKind::Text(value) if value.as_ref() == default
            )),
            "live edits leave textarea child text unchanged"
        );

        assert_eq!(
            document.set_text_input_selection_offsets(textarea, 0, 4),
            Ok(true)
        );
        assert_eq!(
            document.insert_text_input_value_at_caret(textarea, "new\r\nline"),
            Ok(true)
        );
        assert_eq!(
            document.text_input_value(textarea).as_deref(),
            Some("new\nline\nvalue")
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some("new\nline".len())
        );
        assert_eq!(document.text_input_selection_range(textarea), None);
        assert_eq!(
            document.delete_text_input_grapheme_backward(textarea),
            Ok(true)
        );
        assert_eq!(
            document.text_input_value(textarea).as_deref(),
            Some("new\nlin\nvalue")
        );
        assert_eq!(
            document.memory_stats().text_input_value_payload_bytes,
            "new\nlin\nvalue".len()
        );
    }

    #[test]
    fn clean_textarea_default_mutations_reset_stale_caret_and_selection_offsets() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let text = document.create_text("ab").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();
        assert_eq!(
            document.set_text_input_selection_offsets(textarea, 0, 1),
            Ok(true)
        );

        document.set_text_node_data(text, "🙂").unwrap();
        assert_eq!(document.text_input_caret_offset(textarea), Some(0));
        assert_eq!(document.text_input_selection_range(textarea), None);
        assert_eq!(
            document.text_input_selection_offsets_utf16(textarea),
            Some((0, 0))
        );
        assert_eq!(
            document.insert_text_input_value_at_caret(textarea, "x"),
            Ok(true)
        );
        assert_eq!(document.textarea_value(textarea).as_deref(), Some("x🙂"));

        let appended_textarea = document.create_element("textarea", vec![]).unwrap();
        let appended_default = document.create_text("ab").unwrap();
        document
            .append_child(document.root(), appended_textarea)
            .unwrap();
        document
            .append_child(appended_textarea, appended_default)
            .unwrap();
        document
            .set_text_input_caret_offset(appended_textarea, 1)
            .unwrap();
        let suffix = document.create_text("cd").unwrap();
        document.append_child(appended_textarea, suffix).unwrap();
        assert_eq!(document.text_input_caret_offset(appended_textarea), Some(0));

        let inserted_textarea = document.create_element("textarea", vec![]).unwrap();
        let reference = document.create_text("ab").unwrap();
        document
            .append_child(document.root(), inserted_textarea)
            .unwrap();
        document.append_child(inserted_textarea, reference).unwrap();
        document
            .set_text_input_caret_offset(inserted_textarea, 1)
            .unwrap();
        let inserted = document.create_text("c").unwrap();
        document
            .insert_before(inserted_textarea, reference, inserted)
            .unwrap();
        assert_eq!(document.text_input_caret_offset(inserted_textarea), Some(0));

        let cached_insert_textarea = document.create_element("textarea", vec![]).unwrap();
        let cached_reference = document.create_text("ab").unwrap();
        document
            .append_child(document.root(), cached_insert_textarea)
            .unwrap();
        document
            .append_child(cached_insert_textarea, cached_reference)
            .unwrap();
        document
            .set_text_input_caret_offset(cached_insert_textarea, 1)
            .unwrap();
        let cached_inserted = document.create_text("c").unwrap();
        document
            .insert_before_with_predecessor(
                cached_insert_textarea,
                cached_reference,
                None,
                cached_inserted,
            )
            .unwrap();
        assert_eq!(
            document.text_input_caret_offset(cached_insert_textarea),
            Some(0)
        );

        let nested_textarea = document.create_element("textarea", vec![]).unwrap();
        let wrapper = document.create_element("div", vec![]).unwrap();
        let nested_default = document.create_text("ab").unwrap();
        document
            .append_child(document.root(), nested_textarea)
            .unwrap();
        document.append_child(wrapper, nested_default).unwrap();
        document.append_child(nested_textarea, wrapper).unwrap();
        assert!(document.node(nested_default).unwrap().has_textarea_ancestor);
        document
            .set_text_input_caret_offset(nested_textarea, 1)
            .unwrap();
        document.set_text_node_data(nested_default, "🙂").unwrap();
        assert_eq!(document.text_input_caret_offset(nested_textarea), Some(0));

        let dirty_textarea = document.create_element("textarea", vec![]).unwrap();
        let dirty_default = document.create_text("ab").unwrap();
        document
            .append_child(document.root(), dirty_textarea)
            .unwrap();
        document
            .append_child(dirty_textarea, dirty_default)
            .unwrap();
        document.set_textarea_value(dirty_textarea, "live").unwrap();
        document
            .set_text_input_selection_offsets(dirty_textarea, 1, 3)
            .unwrap();
        document
            .set_text_node_data(dirty_default, "changed")
            .unwrap();
        assert_eq!(
            document.text_input_selection_range(dirty_textarea),
            Some((1, 3))
        );
        assert_eq!(
            document.textarea_value(dirty_textarea).as_deref(),
            Some("live")
        );
    }

    #[test]
    fn textarea_is_a_disabled_control_and_keeps_the_first_legend_exemption() {
        let mut document = Document::new();
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .unwrap();
        let legend = document.create_element("legend", vec![]).unwrap();
        let legend_textarea = document.create_element("textarea", vec![]).unwrap();
        let outside_textarea = document.create_element("textarea", vec![]).unwrap();
        let direct_disabled = document
            .create_element("textarea", vec![Attribute::new("disabled", "")])
            .unwrap();
        let label = document
            .create_element("label", vec![Attribute::new("for", "textarea")])
            .unwrap();
        let labeled_textarea = document
            .create_element("textarea", vec![Attribute::new("id", "textarea")])
            .unwrap();
        document.append_child(document.root(), fieldset).unwrap();
        document.append_child(fieldset, legend).unwrap();
        document.append_child(legend, legend_textarea).unwrap();
        document.append_child(fieldset, outside_textarea).unwrap();
        document
            .append_child(document.root(), direct_disabled)
            .unwrap();
        document.append_child(document.root(), label).unwrap();
        document
            .append_child(document.root(), labeled_textarea)
            .unwrap();

        assert_eq!(
            document.supported_form_control_is_disabled(legend_textarea),
            Some(false)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(outside_textarea),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(direct_disabled),
            Some(true)
        );
        assert_eq!(
            document.explicit_supported_label_control(label),
            Some(labeled_textarea),
            "an explicit supported label may target textarea"
        );
    }

    #[test]
    fn textarea_values_borrow_simple_defaults_and_enforce_payload_limits_atomically() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let text = document.create_text("one\ntwo").unwrap();
        document.append_child(textarea, text).unwrap();
        assert!(matches!(
            document.textarea_value_cow(textarea),
            Some(Cow::Borrowed("one\ntwo"))
        ));

        let mut limited = Document::with_limits(limits(4, 0, 16)).unwrap();
        let textarea = limited.create_element("textarea", vec![]).unwrap();
        let text = limited.create_text("base").unwrap();
        limited.append_child(textarea, text).unwrap();
        let before_stats = limited.memory_stats();
        let before_revision = limited.mutation_revision();
        assert_eq!(
            limited.set_textarea_value(textarea, "more than sixteen bytes"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(limited.memory_stats(), before_stats);
        assert_eq!(limited.mutation_revision(), before_revision);
        assert_eq!(limited.textarea_value(textarea).as_deref(), Some("base"));
    }

    #[test]
    fn textarea_render_values_bound_normalized_defaults_and_preserve_graphemes() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let first = document.create_text("ab\r").unwrap();
        let second = document.create_text("\ncd\refgh").unwrap();
        document.append_child(textarea, first).unwrap();
        document.append_child(textarea, second).unwrap();

        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("ab\ncd\nefgh")
        );
        assert_eq!(
            document.textarea_render_value_cow(textarea, 7).as_deref(),
            Some("ab\ncd\ne")
        );

        let grapheme_textarea = document.create_element("textarea", vec![]).unwrap();
        let grapheme_text = document.create_text("\re\u{301}x").unwrap();
        document
            .append_child(grapheme_textarea, grapheme_text)
            .unwrap();
        assert_eq!(
            document
                .textarea_render_value_cow(grapheme_textarea, 2)
                .as_deref(),
            Some("\n"),
            "a bounded render prefix must not end inside a grapheme"
        );

        let short_textarea = document.create_element("textarea", vec![]).unwrap();
        let short_first = document.create_text("short\r").unwrap();
        let short_second = document.create_text("\nvalue").unwrap();
        document.append_child(short_textarea, short_first).unwrap();
        document.append_child(short_textarea, short_second).unwrap();
        let Some(Cow::Owned(rendered)) = document.textarea_render_value_cow(short_textarea, 4096)
        else {
            panic!("a normalized clean default must be materialized for rendering");
        };
        assert_eq!(rendered, "short\nvalue");
        assert!(
            rendered.capacity() < 4096,
            "short defaults must not reserve the full render prefix"
        );

        let large_textarea = document.create_element("textarea", vec![]).unwrap();
        let large_first = document.create_text("short\r").unwrap();
        let large_second = document
            .create_text("\n".to_owned() + &"x".repeat(65_536))
            .unwrap();
        document.append_child(large_textarea, large_first).unwrap();
        document.append_child(large_textarea, large_second).unwrap();
        let Some(Cow::Owned(rendered)) = document.textarea_render_value_cow(large_textarea, 4096)
        else {
            panic!("a normalized clean default must be materialized for rendering");
        };
        assert_eq!(rendered.len(), 4096);
        assert!(
            rendered.capacity() <= 4100,
            "multi-node defaults must stay within the prefix and overflow-byte capacity"
        );
    }

    #[test]
    fn textarea_render_value_uses_placeholder_without_changing_the_live_value() {
        let mut document = Document::new();
        let textarea = document
            .create_element(
                "textarea",
                vec![Attribute::new("placeholder", "hint\r\nline")],
            )
            .unwrap();
        let empty_first = document.create_text("").unwrap();
        let empty_second = document.create_text("").unwrap();
        document.append_child(textarea, empty_first).unwrap();
        document.append_child(textarea, empty_second).unwrap();

        let revision = document.mutation_revision();
        let (rendered, is_placeholder) = document
            .textarea_render_value_or_placeholder_cow(textarea, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "hintli");
        assert!(is_placeholder);
        assert_eq!(document.textarea_value_cow(textarea).as_deref(), Some(""));

        let (rendered, is_placeholder) = document
            .textarea_render_value_or_placeholder_cow(textarea, 0)
            .unwrap();
        assert!(matches!(rendered, Cow::Borrowed("")));
        assert!(is_placeholder);
        assert_eq!(document.mutation_revision(), revision);

        assert_eq!(document.set_textarea_value(textarea, "entered"), Ok(true));
        let (rendered, is_placeholder) = document
            .textarea_render_value_or_placeholder_cow(textarea, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "entered");
        assert!(!is_placeholder);
        assert_eq!(
            document.textarea_value_cow(textarea).as_deref(),
            Some("entered")
        );

        assert_eq!(document.set_textarea_value(textarea, ""), Ok(true));
        let (rendered, is_placeholder) = document
            .text_control_render_value_or_placeholder_cow(textarea, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "hintli");
        assert!(is_placeholder);
        assert_eq!(document.textarea_value_cow(textarea).as_deref(), Some(""));

        document
            .remove_element_attribute(textarea, "placeholder")
            .unwrap();
        let (rendered, is_placeholder) = document
            .textarea_render_value_or_placeholder_cow(textarea, 6)
            .unwrap();
        assert_eq!(rendered.as_ref(), "");
        assert!(!is_placeholder);
    }

    #[test]
    fn textarea_caret_offsets_follow_clean_default_mutations() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let first = document.create_text("prefix\r").unwrap();
        let second = document.create_text("\nsuffix").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, first).unwrap();
        document.append_child(textarea, second).unwrap();

        let value_len = document.textarea_value_cow(textarea).unwrap().len();
        assert_eq!(
            document.set_text_input_caret_offset(textarea, value_len),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(value_len));

        document.set_text_node_data(second, "short").unwrap();
        assert_eq!(document.text_input_caret_offset(textarea), Some(0));
        assert_eq!(
            document.textarea_value_cow(textarea).as_deref(),
            Some("prefix\nshort")
        );
    }

    #[test]
    fn text_input_caret_offsets_follow_boolean_value_mutations() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abc"),
                ],
            )
            .unwrap();

        assert_eq!(document.set_text_input_caret_offset(input, 3), Ok(true));
        document
            .set_element_boolean_attribute(input, "value", true)
            .unwrap();
        assert_eq!(document.text_input_value(input).as_deref(), Some(""));
        assert_eq!(document.text_input_caret_offset(input), Some(0));

        document
            .set_element_attribute(input, "value", "abc")
            .unwrap();
        assert_eq!(document.set_text_input_caret_offset(input, 3), Ok(true));
        document
            .set_element_boolean_attribute(input, "value", false)
            .unwrap();
        assert_eq!(document.text_input_value(input).as_deref(), Some(""));
        assert_eq!(document.text_input_caret_offset(input), Some(0));

        document
            .set_element_attribute(input, "value", "abc")
            .unwrap();
        document.set_text_input_value(input, "livevalue").unwrap();
        assert_eq!(document.set_text_input_caret_offset(input, 4), Ok(true));
        document
            .set_element_boolean_attribute(input, "value", true)
            .unwrap();
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("livevalue")
        );
        assert_eq!(document.text_input_caret_offset(input), Some(4));
    }

    #[test]
    fn textarea_caret_and_selection_ignore_value_attribute_mutations() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let text = document.create_text("abcdef").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();
        assert_eq!(
            document.set_text_input_selection_offsets(textarea, 2, 5),
            Ok(true)
        );

        document
            .set_element_boolean_attribute(textarea, "value", true)
            .unwrap();
        assert_eq!(
            document.text_input_value(textarea).as_deref(),
            Some("abcdef")
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(5));
        assert_eq!(document.text_input_selection_range(textarea), Some((2, 5)));

        document
            .set_element_attribute(textarea, "value", "attribute value")
            .unwrap();
        assert_eq!(document.text_input_selection_range(textarea), Some((2, 5)));
        document
            .set_element_attributes(textarea, vec![Attribute::new("value", "bulk value")])
            .unwrap();
        assert_eq!(document.text_input_selection_range(textarea), Some((2, 5)));
        document
            .set_element_boolean_attribute(textarea, "value", true)
            .unwrap();
        assert_eq!(document.text_input_selection_range(textarea), Some((2, 5)));

        document
            .set_element_boolean_attribute(textarea, "value", false)
            .unwrap();
        assert_eq!(
            document.text_input_value(textarea).as_deref(),
            Some("abcdef")
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(5));
        assert_eq!(document.text_input_selection_range(textarea), Some((2, 5)));
    }

    #[test]
    fn text_input_value_mutations_obey_aggregate_string_budget_atomically() {
        let mut document = Document::with_limits(limits(2, 2, 22)).unwrap();
        let input = document
            .create_element(
                "input",
                vec![Attribute::new("type", "text"), Attribute::new("value", "x")],
            )
            .unwrap();
        assert_eq!(document.memory_stats().string_payload_bytes, 19);
        let before_stats = document.memory_stats();
        let before_revision = document.mutation_revision();

        assert_eq!(
            document.set_text_input_value(input, "abcd"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(document.memory_stats(), before_stats);
        assert_eq!(document.mutation_revision(), before_revision);

        assert_eq!(document.set_text_input_value(input, "a\r\nb"), Ok(true));
        assert_eq!(document.text_input_value(input).as_deref(), Some("ab"));
        assert_eq!(document.memory_stats().string_payload_bytes, 21);
        assert_eq!(document.mutation_revision(), before_revision + 1);

        let mut exhausted = Document::new();
        let clean = exhausted.create_element("input", vec![]).unwrap();
        exhausted.mutation_revision = u64::MAX;
        let before_exhaustion = exhausted.memory_stats();
        assert_eq!(
            exhausted.set_text_input_value(clean, "value"),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(exhausted.memory_stats(), before_exhaustion);
        assert_eq!(exhausted.text_input_value(clean).as_deref(), Some(""));
    }

    #[test]
    fn committed_text_appends_to_live_value_and_ignores_line_break_only_input() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "seed"),
                ],
            )
            .expect("input fits default document limits");
        let div = document
            .create_element("div", vec![])
            .expect("div fits default document limits");
        let before_revision = document.mutation_revision();

        assert_eq!(document.append_text_input_value(input, "東京"), Ok(true));
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("seed東京")
        );
        assert_eq!(
            document.get_element_attribute_value(input, "value"),
            Ok(Some("seed".to_owned()))
        );
        assert_eq!(document.mutation_revision(), before_revision + 1);

        let after_text_revision = document.mutation_revision();
        assert_eq!(document.append_text_input_value(input, "\r\n"), Ok(false));
        assert_eq!(document.mutation_revision(), after_text_revision);
        assert_eq!(document.append_text_input_value(div, "ignored"), Ok(false));
    }

    #[test]
    fn text_input_caret_moves_and_edits_at_grapheme_boundaries() {
        let value = "A👨‍👩‍👧‍👦e\u{301}Z";
        let family_start = "A".len();
        let combining_start = family_start + "👨‍👩‍👧‍👦".len();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();

        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(
            document.set_text_input_caret_offset(input, value.len()),
            Ok(true)
        );
        let before_move = document.mutation_revision();
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Left),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(input),
            Some(value.len() - 1)
        );
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Left),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(input),
            Some(combining_start)
        );
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Left),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(family_start));
        assert_eq!(document.mutation_revision(), before_move + 3);

        assert_eq!(
            document.insert_text_input_value_at_caret(input, "中"),
            Ok(true)
        );
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("A中👨‍👩‍👧‍👦e\u{301}Z")
        );
        let after_insert = document.mutation_revision();
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some(value));
        assert_eq!(document.mutation_revision(), after_insert + 1);

        assert_eq!(document.append_text_input_value(input, "!"), Ok(true));
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("A👨‍👩‍👧‍👦e\u{301}Z!")
        );
        assert_eq!(
            document.text_input_caret_offset(input),
            Some(value.len() + 1)
        );
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some(value));

        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Home),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Up),
            Ok(false)
        );
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Down),
            Ok(false)
        );
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(false),
            "Backspace at the value start does nothing"
        );
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::End),
            Ok(true)
        );
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("A👨‍👩‍👧‍👦e\u{301}")
        );
    }

    #[test]
    fn textarea_caret_navigation_uses_hard_lines_and_grapheme_columns() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let value = "first\nA👨‍👩‍👧‍👦B\nxy\n";
        let default_text = document.create_text(value).unwrap();
        document.append_child(textarea, default_text).unwrap();
        let second_line_start = "first\n".len();
        let after_family = second_line_start + "A👨‍👩‍👧‍👦".len();
        let second_line_end = second_line_start + "A👨‍👩‍👧‍👦B".len();

        assert_eq!(
            document.set_text_input_caret_offset(textarea, after_family),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Home),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some(second_line_start)
        );
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::End),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some(second_line_end)
        );

        assert_eq!(
            document.set_text_input_caret_offset(textarea, after_family),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Up),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(2));
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Down),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some(after_family)
        );

        assert_eq!(
            document.set_text_input_caret_offset(textarea, second_line_end),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Down),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some(second_line_end + 1 + "xy".len())
        );
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Down),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some(value.len()),
            "Down reaches the empty line after a trailing newline"
        );

        assert_eq!(
            document.set_text_input_caret_offset(textarea, second_line_end),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret_with_selection(textarea, TextInputCaretMove::Up, true,),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_range(textarea),
            Some((3, second_line_end))
        );
        assert_eq!(
            document.text_input_selection_direction(textarea),
            Some(TextInputSelectionDirection::Backward)
        );
    }

    #[test]
    fn textarea_visual_caret_retains_preferred_x_and_extends_selection() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let text = document.create_text("abcdef").unwrap();
        document.append_child(textarea, text).unwrap();

        assert_eq!(
            document.set_textarea_visual_caret_with_selection(textarea, 2, false, 24.5),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(2));
        assert_eq!(document.text_input_selection_range(textarea), None);
        assert_eq!(
            document.text_input_preferred_vertical_x(textarea),
            Some(24.5)
        );

        assert_eq!(
            document.set_textarea_visual_caret_with_selection(textarea, 4, true, 24.5),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(4));
        assert_eq!(document.text_input_selection_range(textarea), Some((2, 4)));
        assert_eq!(
            document.text_input_preferred_vertical_x(textarea),
            Some(24.5)
        );

        assert_eq!(document.set_text_input_caret_offset(textarea, 1), Ok(true));
        assert_eq!(document.text_input_preferred_vertical_x(textarea), None);
        assert_eq!(
            document.set_textarea_visual_caret_with_selection(textarea, 3, false, f32::NAN),
            Ok(false)
        );
    }

    #[test]
    fn textarea_vertical_navigation_keeps_its_grapheme_column_after_clamping() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let value = "abcdef\nxy\n123456";
        let text = document.create_text(value).unwrap();
        document.append_child(textarea, text).unwrap();

        assert_eq!(document.set_text_input_caret_offset(textarea, 5), Ok(true));
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Down),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(9));
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Up),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(textarea),
            Some(5),
            "returning from a short line restores the original grapheme column"
        );

        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Down),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(9));
        assert_eq!(
            document.set_text_input_caret_offset(textarea, 9),
            Ok(false),
            "an explicit caret placement at the same offset resets the preferred column"
        );
        assert_eq!(
            document.move_text_input_caret(textarea, TextInputCaretMove::Up),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(2));
    }

    #[test]
    fn text_input_unmoved_caret_starts_at_value_start_and_edits_keep_position() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "A\r\nB"),
                ],
            )
            .unwrap();
        let empty = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let selected_clean = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "AB"),
                ],
            )
            .unwrap();

        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(document.text_input_caret_offset(empty), Some(0));
        assert_eq!(document.set_text_input_value(input, "AB"), Ok(true));
        assert_eq!(
            document.text_input_caret_offset(input),
            Some(0),
            "assigning the unchanged clean value preserves its initial caret"
        );
        assert_eq!(
            document.set_text_input_selection_offsets(selected_clean, 0, 1),
            Ok(true)
        );
        assert_eq!(
            document.set_text_input_value(selected_clean, "AB"),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_range(selected_clean),
            Some((0, 1)),
            "assigning the unchanged clean value preserves its selection"
        );
        assert_eq!(
            document.insert_text_input_value_at_caret(input, "x"),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some("xAB"));
        assert_eq!(document.text_input_caret_offset(input), Some(1));

        let mut assigned = Document::new();
        let assigned_input = assigned.create_element("input", vec![]).unwrap();
        assert_eq!(
            assigned.set_text_input_value(assigned_input, "updated"),
            Ok(true)
        );
        assert_eq!(
            assigned.text_input_caret_offset(assigned_input),
            Some("updated".len())
        );
        assert!(assigned.memory_stats().text_input_caret_state_bytes > 0);

        let mut deleted = Document::new();
        let delete_input = deleted
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "AB"),
                ],
            )
            .unwrap();
        assert_eq!(deleted.text_input_caret_offset(delete_input), Some(0));
        assert_eq!(
            deleted.delete_text_input_grapheme_forward(delete_input),
            Ok(true)
        );
        assert_eq!(deleted.text_input_value(delete_input).as_deref(), Some("B"));
        assert_eq!(deleted.text_input_caret_offset(delete_input), Some(0));
    }

    #[test]
    fn text_input_selection_extends_collapses_and_replaces_grapheme_ranges() {
        let value = "A👨‍👩‍👧‍👦e\u{301}Z";
        let family_start = "A".len();
        let family_end = family_start + "👨‍👩‍👧‍👦".len();
        let combining_end = family_end + "e\u{301}".len();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();

        assert_eq!(
            document.set_text_input_caret_offset(input, family_start),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_range(input),
            Some((family_start, family_end))
        );
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_range(input),
            Some((family_start, combining_end))
        );
        let selection_stats = document.memory_stats();
        assert_eq!(
            selection_stats.text_input_selection_state_bytes,
            document.text_input_caret_states.len()
                * (std::mem::size_of::<super::TextInputCaretState>()
                    - std::mem::size_of::<Option<u32>>() * 3)
        );
        assert_eq!(
            selection_stats.text_input_selection_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity()
                * (std::mem::size_of::<super::TextInputCaretState>()
                    - std::mem::size_of::<Option<u32>>() * 3)
        );
        assert_eq!(
            selection_stats.text_input_vertical_navigation_state_bytes,
            document.text_input_caret_states.len() * std::mem::size_of::<Option<u32>>()
        );
        assert_eq!(
            selection_stats.text_input_vertical_navigation_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity() * std::mem::size_of::<Option<u32>>()
        );
        assert!(
            selection_stats.text_input_selection_state_buffer_capacity_bytes
                >= selection_stats.text_input_selection_state_bytes
        );
        assert!(selection_stats.accounted_bytes() > 0);

        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Left),
            Ok(true)
        );
        assert_eq!(document.text_input_selection_range(input), None);
        assert_eq!(document.text_input_caret_offset(input), Some(family_start));

        assert_eq!(
            document.set_text_input_caret_offset(input, combining_end),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Left, true,),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_range(input),
            Some((family_end, combining_end))
        );
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Right),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(combining_end));
        assert_eq!(document.text_input_selection_range(input), None);

        assert_eq!(
            document.set_text_input_caret_offset(input, family_start),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        assert_eq!(
            document.insert_text_input_value_at_caret(input, "中"),
            Ok(true)
        );
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("A中e\u{301}Z")
        );
        assert_eq!(document.text_input_selection_range(input), None);
        assert_eq!(document.text_input_caret_offset(input), Some("A中".len()));

        assert_eq!(
            document.set_text_input_caret_offset(input, family_start),
            Ok(true)
        );
        assert_eq!(
            document.move_text_input_caret_with_selection(input, TextInputCaretMove::Right, true,),
            Ok(true)
        );
        assert_eq!(document.delete_text_input_grapheme_forward(input), Ok(true));
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("Ae\u{301}Z")
        );
        assert_eq!(document.text_input_selection_range(input), None);
        assert_eq!(document.text_input_caret_offset(input), Some(family_start));
    }

    #[test]
    fn text_input_selection_direction_is_independent_and_memory_accounted() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abcd"),
                ],
            )
            .unwrap();
        let email = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "email"),
                    Attribute::new("value", "abcd"),
                ],
            )
            .unwrap();

        assert_eq!(
            document.text_input_selection_direction(input),
            Some(TextInputSelectionDirection::None)
        );
        assert_eq!(
            document
                .memory_stats()
                .text_input_selection_state_buffer_capacity_bytes,
            0
        );
        assert_eq!(document.text_input_selection_direction(email), None);

        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                input,
                1,
                3,
                TextInputSelectionDirection::Forward,
            ),
            Ok(true)
        );
        let revision = document.mutation_revision();
        assert_eq!(
            document
                .set_text_input_selection_direction(input, TextInputSelectionDirection::Backward),
            Ok(true)
        );
        assert_eq!(document.mutation_revision(), revision + 1);
        assert_eq!(document.text_input_selection_range(input), Some((1, 3)));
        assert_eq!(document.text_input_selection_is_backward(input), Some(true));
        assert_eq!(
            document.text_input_selection_direction(input),
            Some(TextInputSelectionDirection::Backward)
        );

        let mut snapshot = document.clone();
        assert_eq!(
            snapshot.set_text_input_selection_direction(input, TextInputSelectionDirection::None),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_direction(input),
            Some(TextInputSelectionDirection::Backward),
            "selection direction remains isolated in document snapshots"
        );
        let later_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "later"),
                ],
            )
            .unwrap();
        assert_eq!(
            document.text_input_selection_direction(later_input),
            Some(TextInputSelectionDirection::None)
        );
        assert_eq!(document.text_input_caret_states.len(), document.len());

        assert_eq!(
            document.set_text_input_selection_start_utf16(input, 0),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_direction(input),
            Some(TextInputSelectionDirection::Backward),
            "endpoint writes preserve direction independently from range orientation"
        );
        assert_eq!(document.text_input_selection_range(input), Some((0, 3)));

        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                input,
                2,
                2,
                TextInputSelectionDirection::Backward,
            ),
            Ok(true)
        );
        assert_eq!(document.text_input_selection_range(input), None);
        assert_eq!(
            document.text_input_selection_direction(input),
            Some(TextInputSelectionDirection::Backward)
        );
        let revision = document.mutation_revision();
        assert_eq!(document.set_text_input_caret_offset(input, 2), Ok(true));
        assert_eq!(
            document.text_input_selection_direction(input),
            Some(TextInputSelectionDirection::None)
        );
        assert_eq!(document.mutation_revision(), revision + 1);

        let stats = document.memory_stats();
        assert_eq!(
            stats.text_input_selection_state_bytes,
            document.text_input_caret_states.len()
                * (std::mem::size_of::<super::TextInputCaretState>()
                    - std::mem::size_of::<Option<u32>>() * 3)
        );
        assert_eq!(
            stats.text_input_selection_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity().saturating_mul(
                std::mem::size_of::<super::TextInputCaretState>()
                    .saturating_sub(std::mem::size_of::<Option<u32>>() * 3),
            )
        );
        assert_eq!(
            stats.accounted_bytes(),
            stats.node_buffer_capacity_bytes
                + stats.checkedness_state_buffer_capacity_bytes
                + stats.text_input_value_state_buffer_capacity_bytes
                + stats.text_input_caret_state_buffer_capacity_bytes
                + stats.text_input_selection_state_buffer_capacity_bytes
                + stats.text_input_vertical_navigation_state_buffer_capacity_bytes
                + stats.textarea_scroll_state_buffer_capacity_bytes
                + stats.textarea_value_revision_buffer_capacity_bytes
                + stats.text_input_value_buffer_capacity_bytes
                + stats.attribute_buffer_capacity_bytes
                + stats.string_payload_bytes
                - stats.text_input_value_payload_bytes
        );
    }

    #[test]
    fn text_input_selection_offsets_validate_graphemes_and_set_reversed_ranges() {
        let value = "A👨‍👩‍👧‍👦e\u{301}Z";
        let family_start = "A".len();
        let family_end = family_start + "👨‍👩‍👧‍👦".len();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();

        assert_eq!(
            document.set_text_input_selection_offsets(input, family_end, family_start),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(family_start));
        assert_eq!(
            document.text_input_selection_range(input),
            Some((family_start, family_end))
        );

        let revision = document.mutation_revision();
        assert_eq!(
            document.set_text_input_selection_offsets(input, family_start + 1, family_end),
            Err(DomError::InvalidTextInputCaretOffset),
            "the anchor cannot split a UTF-8 grapheme"
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(
            document.set_text_input_selection_offsets(input, family_start + 4, family_end),
            Err(DomError::InvalidTextInputCaretOffset),
            "the focus cannot split the family grapheme at a valid UTF-8 boundary"
        );
        assert_eq!(document.mutation_revision(), revision);

        assert_eq!(
            document.set_text_input_selection_offsets(input, value.len(), value.len()),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(value.len()));
        assert_eq!(document.text_input_selection_range(input), None);
        assert_eq!(
            document.set_text_input_selection_offsets(input, value.len(), value.len()),
            Ok(false)
        );
    }

    #[test]
    fn text_input_utf16_selection_offsets_clamp_and_snap_to_graphemes() {
        let family = "👨‍👩‍👧‍👦";
        let combining = "e\u{301}";
        let value = format!("A{family}{combining}Z");
        let family_start_utf16 = 1;
        let family_end_utf16 = family_start_utf16 + family.encode_utf16().count();
        let combining_end_utf16 = family_end_utf16 + combining.encode_utf16().count();
        let family_start_bytes = 1;
        let family_end_bytes = family_start_bytes + family.len();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value.as_str()),
                ],
            )
            .unwrap();

        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                input,
                family_start_utf16 + 1,
                family_end_utf16 + 1,
                TextInputSelectionDirection::Forward,
            ),
            Ok(true),
            "offsets inside graphemes snap to their preceding grapheme boundaries"
        );
        assert_eq!(
            document.text_input_selection_range(input),
            Some((family_start_bytes, family_end_bytes))
        );
        assert_eq!(
            document.text_input_selection_is_backward(input),
            Some(false)
        );

        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                input,
                family_start_utf16,
                family_end_utf16,
                TextInputSelectionDirection::Backward,
            ),
            Ok(true),
            "changing only the anchor/focus orientation is observable"
        );
        assert_eq!(document.text_input_selection_is_backward(input), Some(true));
        assert_eq!(
            document.text_input_selection_offsets_utf16(input),
            Some((family_start_utf16, family_end_utf16))
        );

        assert_eq!(
            document.set_text_input_selection_start_utf16(input, family_start_utf16 + 1),
            Ok(false),
            "the existing backward orientation and snapped endpoints are retained"
        );
        assert_eq!(document.text_input_selection_is_backward(input), Some(true));
        assert_eq!(
            document.set_text_input_selection_end_utf16(input, combining_end_utf16),
            Ok(true)
        );
        assert_eq!(document.text_input_selection_is_backward(input), Some(true));
        assert_eq!(
            document.text_input_selection_offsets_utf16(input),
            Some((family_start_utf16, combining_end_utf16))
        );

        let utf16_length = value.encode_utf16().count();
        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                input,
                usize::MAX,
                usize::MAX,
                TextInputSelectionDirection::None,
            ),
            Ok(true),
            "offsets past the sanitized value clamp to its end"
        );
        assert_eq!(document.text_input_caret_offset(input), Some(value.len()));
        assert_eq!(
            document.text_input_selection_offsets_utf16(input),
            Some((utf16_length, utf16_length))
        );

        let sanitized = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "A\r\nB"),
                ],
            )
            .unwrap();
        assert_eq!(
            document.set_text_input_selection_offsets_utf16(
                sanitized,
                1,
                usize::MAX,
                TextInputSelectionDirection::None,
            ),
            Ok(true)
        );
        assert_eq!(
            document.text_input_selection_offsets_utf16(sanitized),
            Some((1, 2)),
            "offsets apply to the sanitized live value"
        );
    }

    #[test]
    fn text_input_delete_forward_removes_the_next_grapheme_at_the_caret() {
        let value = "A👨‍👩‍👧‍👦e\u{301}Z";
        let after_first = "Ae\u{301}Z";
        let after_second = "AZ";
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();
        let caret = "A".len();

        assert_eq!(document.set_text_input_caret_offset(input, caret), Ok(true));
        assert_eq!(document.delete_text_input_grapheme_forward(input), Ok(true));
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some(after_first)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(caret));

        assert_eq!(document.delete_text_input_grapheme_forward(input), Ok(true));
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some(after_second)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(caret));

        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::End),
            Ok(true)
        );
        let revision = document.mutation_revision();
        assert_eq!(
            document.delete_text_input_grapheme_forward(input),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), revision);
    }

    #[test]
    fn text_input_caret_can_be_set_only_at_grapheme_boundaries() {
        let value = "A👨‍👩‍👧‍👦e\u{301}Z";
        let family_end = "A👨‍👩‍👧‍👦".len();
        let combining_end = "A👨‍👩‍👧‍👦e\u{301}".len();
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();
        let before = document.mutation_revision();

        assert_eq!(
            document.set_text_input_caret_offset(input, family_end),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(family_end));
        assert_eq!(document.mutation_revision(), before + 1);
        assert_eq!(
            document.set_text_input_caret_offset(input, family_end),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), before + 1);
        assert_eq!(
            document.set_text_input_caret_offset(input, "A👨".len()),
            Err(DomError::InvalidTextInputCaretOffset)
        );
        assert_eq!(
            document.set_text_input_caret_offset(input, "A👨‍👩‍👧‍👦e".len()),
            Err(DomError::InvalidTextInputCaretOffset)
        );
        assert_eq!(
            document.set_text_input_caret_offset(input, value.len() + 1),
            Err(DomError::InvalidTextInputCaretOffset)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(family_end));
        assert_eq!(document.mutation_revision(), before + 1);
        assert_eq!(
            document.set_text_input_caret_offset(input, combining_end),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(combining_end));

        let email = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "email"),
                    Attribute::new("value", value),
                ],
            )
            .unwrap();
        assert_eq!(document.set_text_input_caret_offset(email, 0), Ok(false));
    }

    #[test]
    fn text_input_insertion_keeps_caret_outside_merged_graphemes() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![Attribute::new("type", "text"), Attribute::new("value", "🇧")],
            )
            .unwrap();
        assert_eq!(document.text_input_caret_offset(input), Some(0));

        assert_eq!(
            document.insert_text_input_value_at_caret(input, "🇦"),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some("🇦🇧"));
        assert_eq!(document.text_input_caret_offset(input), Some("🇦🇧".len()));
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some(""));
    }

    #[test]
    fn text_input_caret_state_is_bounded_accounted_and_tracks_value_replacement() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "abcd"),
                ],
            )
            .unwrap();
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::End),
            Ok(true)
        );
        let stats = document.memory_stats();
        assert_eq!(
            stats.text_input_caret_state_bytes,
            document.len() * std::mem::size_of::<Option<u32>>()
        );
        assert_eq!(
            stats.text_input_caret_state_buffer_capacity_bytes,
            document
                .text_input_caret_states
                .capacity()
                .saturating_mul(std::mem::size_of::<Option<u32>>())
        );
        assert_eq!(
            stats.text_input_selection_state_bytes,
            document.len()
                * (std::mem::size_of::<super::TextInputCaretState>()
                    - std::mem::size_of::<Option<u32>>() * 3)
        );
        assert_eq!(
            stats.text_input_selection_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity().saturating_mul(
                std::mem::size_of::<super::TextInputCaretState>()
                    .saturating_sub(std::mem::size_of::<Option<u32>>() * 3),
            )
        );
        assert_eq!(
            stats.text_input_vertical_navigation_state_bytes,
            document.len() * std::mem::size_of::<Option<u32>>()
        );
        assert_eq!(
            stats.text_input_vertical_navigation_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity() * std::mem::size_of::<Option<u32>>()
        );
        assert_eq!(
            stats.textarea_scroll_state_bytes,
            document.text_input_caret_states.len() * std::mem::size_of::<Option<u32>>()
        );
        assert_eq!(
            stats.textarea_scroll_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity() * std::mem::size_of::<Option<u32>>()
        );
        assert_eq!(
            stats.text_input_caret_state_bytes
                + stats.text_input_selection_state_bytes
                + stats.text_input_vertical_navigation_state_bytes
                + stats.textarea_scroll_state_bytes,
            document.text_input_caret_states.len()
                * std::mem::size_of::<super::TextInputCaretState>()
        );
        assert_eq!(
            stats.text_input_caret_state_buffer_capacity_bytes
                + stats.text_input_selection_state_buffer_capacity_bytes
                + stats.text_input_vertical_navigation_state_buffer_capacity_bytes
                + stats.textarea_scroll_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity()
                * std::mem::size_of::<super::TextInputCaretState>()
        );
        assert_eq!(
            stats.accounted_bytes(),
            stats.node_buffer_capacity_bytes
                + stats.checkedness_state_buffer_capacity_bytes
                + stats.text_input_value_state_buffer_capacity_bytes
                + stats.text_input_caret_state_buffer_capacity_bytes
                + stats.text_input_selection_state_buffer_capacity_bytes
                + stats.text_input_vertical_navigation_state_buffer_capacity_bytes
                + stats.textarea_scroll_state_buffer_capacity_bytes
                + stats.textarea_value_revision_buffer_capacity_bytes
                + stats.text_input_value_buffer_capacity_bytes
                + stats.attribute_buffer_capacity_bytes
                + stats.string_payload_bytes
                - stats.text_input_value_payload_bytes
        );

        document
            .set_element_attribute(input, "value", "new default")
            .unwrap();
        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(
            document.set_text_input_value(input, "replacement"),
            Ok(true)
        );
        assert_eq!(
            document.text_input_caret_offset(input),
            Some("replacement".len())
        );
        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::Home),
            Ok(true)
        );
        assert_eq!(
            document.insert_text_input_value_at_caret(input, "x"),
            Ok(true)
        );
        assert_eq!(document.text_input_caret_offset(input), Some(1));

        let mut exhausted = Document::new();
        let input = exhausted.create_element("input", vec![]).unwrap();
        exhausted.set_text_input_value(input, "value").unwrap();
        exhausted.mutation_revision = u64::MAX;
        let before = exhausted.memory_stats();
        assert_eq!(
            exhausted.move_text_input_caret(input, TextInputCaretMove::Home),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(exhausted.memory_stats(), before);
        assert_eq!(exhausted.text_input_caret_offset(input), Some(5));
    }

    #[test]
    fn textarea_scroll_state_is_revisioned_atomic_and_capacity_accounted() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let text = document.create_text("a\nb\nc").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, text).unwrap();
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(0));
        let initial_revision = document.mutation_revision();

        assert_eq!(
            document.set_textarea_visual_caret_with_scroll_and_selection(
                textarea,
                0,
                false,
                5.0,
                Some(1),
            ),
            Ok(true)
        );
        assert_eq!(document.mutation_revision(), initial_revision + 1);
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(1));
        assert_eq!(
            document.text_input_preferred_vertical_x(textarea),
            Some(5.0)
        );
        let revision = document.mutation_revision();
        assert_eq!(
            document.set_textarea_visual_caret_with_scroll_and_selection(
                textarea,
                0,
                false,
                5.0,
                Some(1),
            ),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), revision);

        let previous_state = document.text_input_caret_states[textarea.index()];
        document.mutation_revision = u64::MAX;
        let previous_stats = document.memory_stats();
        assert_eq!(
            document.set_textarea_visual_caret_with_scroll_and_selection(
                textarea,
                0,
                false,
                5.0,
                Some(2),
            ),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.text_input_caret_states[textarea.index()],
            previous_state
        );
        assert_eq!(document.memory_stats(), previous_stats);
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(1));

        let stats = document.memory_stats();
        assert_eq!(
            stats.text_input_caret_state_bytes
                + stats.text_input_selection_state_bytes
                + stats.text_input_vertical_navigation_state_bytes
                + stats.textarea_scroll_state_bytes,
            document.text_input_caret_states.len()
                * std::mem::size_of::<super::TextInputCaretState>()
        );
        assert_eq!(
            stats.text_input_caret_state_buffer_capacity_bytes
                + stats.text_input_selection_state_buffer_capacity_bytes
                + stats.text_input_vertical_navigation_state_buffer_capacity_bytes
                + stats.textarea_scroll_state_buffer_capacity_bytes,
            document.text_input_caret_states.capacity()
                * std::mem::size_of::<super::TextInputCaretState>()
        );
    }

    #[test]
    fn textarea_trackpad_scroll_accumulates_fractional_rows_before_revisioning() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        document.append_child(document.root(), textarea).unwrap();
        let revision = document.mutation_revision();

        assert_eq!(
            document.scroll_textarea_visual_lines_by(textarea, 0.4, 3),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(
            document.textarea_scroll_top_visual_line_offset(textarea),
            Some(0.4)
        );
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(0));

        assert_eq!(
            document.scroll_textarea_visual_lines_by(textarea, 0.7, 3),
            Ok(true)
        );
        assert_eq!(document.mutation_revision(), revision + 1);
        assert_eq!(document.textarea_scroll_top_visual_line(textarea), Some(1));
        assert!(
            document
                .textarea_scroll_top_visual_line_offset(textarea)
                .unwrap()
                > 1.0
        );

        assert_eq!(
            document.scroll_textarea_visual_lines_by(textarea, 10.0, 3),
            Ok(true)
        );
        assert_eq!(
            document.textarea_scroll_top_visual_line_offset(textarea),
            Some(3.0)
        );
        let revision = document.mutation_revision();
        assert_eq!(
            document.scroll_textarea_visual_lines_by(textarea, 1.0, 3),
            Ok(false)
        );
        assert_eq!(document.mutation_revision(), revision);
    }

    #[test]
    fn text_input_backspace_deletes_one_grapheme_and_keeps_dirty_capacity_bounded() {
        let mut document = Document::new();
        let value = "A👨‍👩‍👧‍👦e\u{301}";
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", value),
                ],
            )
            .expect("input fits default document limits");
        let div = document.create_element("div", vec![]).unwrap();

        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::End),
            Ok(true)
        );
        let before_revision = document.mutation_revision();
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some("A👨‍👩‍👧‍👦"));
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.get_element_attribute_value(input, "value"),
            Ok(Some(value.to_owned())),
            "editing the live value does not change the default attribute"
        );

        let capacity = document
            .memory_stats()
            .text_input_value_buffer_capacity_bytes;
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some("A"));
        assert_eq!(
            document
                .memory_stats()
                .text_input_value_buffer_capacity_bytes,
            capacity,
            "deleting from a dirty value truncates its existing buffer"
        );
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some(""));

        let after_empty = document.mutation_revision();
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(false)
        );
        assert_eq!(document.delete_text_input_grapheme_backward(div), Ok(false));
        assert_eq!(document.mutation_revision(), after_empty);
    }

    #[test]
    fn text_input_backspace_sanitizes_clean_default_before_finding_grapheme() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "A\r\ne\u{301}"),
                ],
            )
            .unwrap();

        assert_eq!(
            document.move_text_input_caret(input, TextInputCaretMove::End),
            Ok(true)
        );
        assert_eq!(
            document.delete_text_input_grapheme_backward(input),
            Ok(true)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some("A"));
        assert_eq!(
            document.get_element_attribute_value(input, "value"),
            Ok(Some("A\r\ne\u{301}".to_owned()))
        );
    }

    #[test]
    fn committed_text_respects_aggregate_payload_limit_atomically() {
        let mut document = Document::with_limits(limits(2, 2, 22)).unwrap();
        let input = document
            .create_element(
                "input",
                vec![Attribute::new("type", "text"), Attribute::new("value", "x")],
            )
            .unwrap();
        assert_eq!(document.append_text_input_value(input, "ab"), Ok(true));
        let before_stats = document.memory_stats();
        let before_revision = document.mutation_revision();

        assert_eq!(
            document.append_text_input_value(input, "d"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(document.memory_stats(), before_stats);
        assert_eq!(document.mutation_revision(), before_revision);
        assert_eq!(document.text_input_value(input).as_deref(), Some("xab"));
    }

    #[test]
    fn text_input_type_changes_transfer_values_and_reset_dirty_state() {
        let mut document = Document::new();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "default"),
                ],
            )
            .unwrap();
        assert_eq!(document.set_text_input_value(input, "live"), Ok(true));
        assert!(
            document
                .memory_stats()
                .text_input_value_buffer_capacity_bytes
                >= 4
        );

        let before_type_change = document.mutation_revision();
        document
            .set_element_attribute(input, "TYPE", "checkbox")
            .unwrap();
        assert_eq!(document.mutation_revision(), before_type_change + 1);
        assert_eq!(document.text_input_value(input), None);
        assert_eq!(
            document.get_element_attribute_value(input, "value"),
            Ok(Some("live".to_owned()))
        );
        assert_eq!(document.memory_stats().text_input_value_payload_bytes, 0);
        assert_eq!(
            document
                .memory_stats()
                .text_input_value_buffer_capacity_bytes,
            0
        );

        document
            .set_element_attribute(input, "value", "checkbox default")
            .unwrap();
        document.remove_element_attribute(input, "type").unwrap();
        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("checkbox default"),
            "returning to value mode reloads the content attribute as a clean value"
        );

        let mut empty_dirty = Document::new();
        let empty_input = empty_dirty
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "preserved default"),
                ],
            )
            .unwrap();
        assert_eq!(empty_dirty.set_text_input_value(empty_input, ""), Ok(true));
        empty_dirty
            .set_element_attributes(
                empty_input,
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("value", "preserved default"),
                ],
            )
            .unwrap();
        assert_eq!(
            empty_dirty.get_element_attribute_value(empty_input, "value"),
            Ok(Some("preserved default".to_owned())),
            "switching an empty live value does not overwrite a non-empty default"
        );
        empty_dirty
            .remove_element_attribute(empty_input, "type")
            .unwrap();
        assert_eq!(
            empty_dirty.text_input_value(empty_input).as_deref(),
            Some("preserved default")
        );

        let mut limited = Document::with_limits(limits(2, 2, 18)).unwrap();
        let limited_input = limited
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        assert_eq!(
            limited.set_text_input_value(limited_input, "live"),
            Ok(true)
        );
        let before_rejection = limited.memory_stats();
        let revision_before_rejection = limited.mutation_revision();
        assert_eq!(
            limited.set_element_attribute(limited_input, "type", "checkbox"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(limited.memory_stats(), before_rejection);
        assert_eq!(limited.mutation_revision(), revision_before_rejection);
        assert_eq!(
            limited.text_input_value(limited_input).as_deref(),
            Some("live")
        );
    }

    #[test]
    fn exact_type_attribute_updates_follow_html_case_insensitive_lifecycle() {
        for stored_type_name in ["type", "TYPE"] {
            let mut document = Document::new();
            let input = document
                .create_element(
                    "input",
                    vec![
                        Attribute::new(stored_type_name, "text"),
                        Attribute::new("value", "default"),
                    ],
                )
                .unwrap();
            assert_eq!(document.set_text_input_value(input, "live"), Ok(true));

            let attributes_before = document.memory_stats().attribute_count;
            document
                .set_element_attribute_value(input, "TYPE", "checkbox")
                .unwrap();
            assert_eq!(document.memory_stats().attribute_count, attributes_before);
            assert_eq!(
                document.get_element_attribute_value(input, "type"),
                Ok(Some("checkbox".to_owned()))
            );
            assert_eq!(document.text_input_value(input), None);
            assert_eq!(
                document.get_element_attribute_value(input, "value"),
                Ok(Some("live".to_owned()))
            );

            document
                .set_element_attribute_value(input, "TYPE", "text")
                .unwrap();
            document
                .set_element_attribute(input, "value", "updated default")
                .unwrap();
            assert_eq!(
                document.text_input_value(input).as_deref(),
                Some("updated default"),
                "returning to text mode must not reveal the previous dirty sidecar"
            );
        }
    }

    #[test]
    fn dirty_text_input_buffer_capacities_are_aggregate_bounded() {
        let mut document = Document::with_limits(limits(21, 0, 256)).unwrap();
        let inputs = (0..20)
            .map(|_| document.create_element("input", vec![]).unwrap())
            .collect::<Vec<_>>();
        let mut capacity_limit_reached = false;

        for input in inputs {
            let before = document.memory_stats();
            let revision = document.mutation_revision();
            match document.set_text_input_value(input, "0123456789abcdef") {
                Ok(true) => {
                    assert_eq!(document.set_text_input_value(input, ""), Ok(true));
                    assert_eq!(document.text_input_value(input).as_deref(), Some(""));
                }
                Err(DomError::TextInputValueCapacityLimitExceeded) => {
                    assert_eq!(document.memory_stats(), before);
                    assert_eq!(document.mutation_revision(), revision);
                    capacity_limit_reached = true;
                    break;
                }
                outcome => panic!("unexpected value-buffer result: {outcome:?}"),
            }
            assert!(
                document
                    .memory_stats()
                    .text_input_value_buffer_capacity_bytes
                    <= document.limits().max_string_payload_bytes
            );
        }

        assert!(capacity_limit_reached);
        assert_eq!(document.memory_stats().string_payload_bytes, 100);
        assert!(
            document
                .memory_stats()
                .text_input_value_buffer_capacity_bytes
                <= document.limits().max_string_payload_bytes
        );
    }

    #[test]
    fn checkbox_activation_keeps_dirty_checkedness_compact_and_attribute_independent() {
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let div = document.create_element("div", vec![]).unwrap();

        assert_eq!(document.input_checkedness(checkbox), Some(true));
        assert_eq!(document.input_checkedness(radio), Some(true));
        assert_eq!(document.input_checkedness(div), None);
        assert_eq!(document.memory_stats().checkedness_state_bytes, 0);
        assert_eq!(document.toggle_checkbox_checkedness(radio), Ok(false));
        assert_eq!(document.toggle_checkbox_checkedness(div), Ok(false));
        assert_eq!(document.memory_stats().checkedness_state_bytes, 0);

        let before_activation = document.mutation_revision();
        assert_eq!(document.toggle_checkbox_checkedness(checkbox), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(false));
        assert_eq!(document.mutation_revision(), before_activation + 1);
        assert!(matches!(
            document.node(checkbox).unwrap().kind(),
            NodeKind::Element(element)
                if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "checked")
        ));
        assert_eq!(document.memory_stats().checkedness_state_bytes, 1);

        let mut snapshot = document.clone();
        assert_eq!(snapshot.input_checkedness(checkbox), Some(false));
        snapshot
            .set_element_attributes(checkbox, vec![Attribute::new("type", "checkbox")])
            .unwrap();
        assert_eq!(snapshot.input_checkedness(checkbox), Some(false));
        assert_eq!(document.input_checkedness(checkbox), Some(false));

        assert_eq!(snapshot.toggle_checkbox_checkedness(checkbox), Ok(true));
        assert_eq!(snapshot.input_checkedness(checkbox), Some(true));
        assert_eq!(document.input_checkedness(checkbox), Some(false));

        let appended = snapshot
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        assert_eq!(snapshot.input_checkedness(appended), Some(false));
        assert_eq!(snapshot.toggle_checkbox_checkedness(appended), Ok(true));
        assert_eq!(snapshot.input_checkedness(appended), Some(true));
        assert_eq!(
            snapshot.memory_stats().checkedness_state_bytes,
            snapshot.len().div_ceil(CHECKEDNESS_STATES_PER_BYTE)
        );
    }

    #[test]
    fn input_indeterminate_state_is_lazy_bounded_revisioned_and_snapshot_owned() {
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let text_input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let div = document.create_element("div", vec![]).unwrap();

        assert_eq!(document.input_indeterminate(checkbox), Some(false));
        assert_eq!(document.input_indeterminate(text_input), Some(false));
        assert_eq!(document.input_indeterminate(div), None);
        assert_eq!(document.set_input_indeterminate(div, true), Ok(false));
        assert_eq!(document.memory_stats().input_indeterminate_state_bytes, 0);

        let before_revision = document.mutation_revision();
        let before_accounted_bytes = document.memory_stats().accounted_bytes();
        assert_eq!(document.set_input_indeterminate(checkbox, true), Ok(true));
        assert_eq!(document.input_indeterminate(checkbox), Some(true));
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        assert_eq!(document.mutation_revision(), before_revision + 1);
        let stats = document.memory_stats();
        assert_eq!(
            stats.input_indeterminate_state_bytes,
            document.len().div_ceil(INPUT_INDETERMINATE_STATES_PER_BYTE)
        );
        assert!(stats.input_indeterminate_state_buffer_capacity_bytes > 0);
        assert_eq!(
            stats.accounted_bytes(),
            before_accounted_bytes + stats.input_indeterminate_state_buffer_capacity_bytes
        );

        let unchanged_revision = document.mutation_revision();
        assert_eq!(document.set_input_indeterminate(checkbox, true), Ok(false));
        assert_eq!(document.mutation_revision(), unchanged_revision);
        document
            .set_element_attribute(text_input, "type", "checkbox")
            .unwrap();
        assert_eq!(document.input_indeterminate(text_input), Some(false));
        document.set_input_indeterminate(text_input, true).unwrap();
        document
            .set_element_attribute(text_input, "type", "text")
            .unwrap();
        assert_eq!(document.input_indeterminate(text_input), Some(true));

        let mut snapshot = document.clone();
        assert_eq!(snapshot.input_indeterminate(checkbox), Some(true));
        assert_eq!(snapshot.input_indeterminate(text_input), Some(true));
        snapshot.set_input_indeterminate(checkbox, false).unwrap();
        assert_eq!(snapshot.input_indeterminate(checkbox), Some(false));
        assert_eq!(document.input_indeterminate(checkbox), Some(true));
    }

    #[test]
    fn checkbox_activation_clears_and_canceled_activation_restores_indeterminateness() {
        let mut document = Document::new();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        document.set_input_indeterminate(checkbox, true).unwrap();
        let before_activation_revision = document.mutation_revision();

        let activation = document.pre_activate_checkbox(checkbox).unwrap().unwrap();
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        assert_eq!(document.input_indeterminate(checkbox), Some(false));
        assert_eq!(document.mutation_revision(), before_activation_revision + 1);
        assert_eq!(document.cancel_checkbox_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(false));
        assert_eq!(document.input_indeterminate(checkbox), Some(true));
        assert_eq!(document.mutation_revision(), before_activation_revision + 2);
    }

    #[test]
    fn checkbox_pre_activation_ignores_checked_radio_state() {
        let mut document = Document::new();
        let radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.set_input_indeterminate(radio, true).unwrap();
        let before_revision = document.mutation_revision();
        let before_memory = document.memory_stats();

        assert!(document.pre_activate_checkbox(radio).unwrap().is_none());
        assert_eq!(document.input_checkedness(radio), Some(true));
        assert_eq!(document.input_indeterminate(radio), Some(true));
        assert_eq!(document.mutation_revision(), before_revision);
        assert_eq!(
            document.memory_stats().checkedness_state_bytes,
            before_memory.checkedness_state_bytes
        );
    }

    #[test]
    fn canceled_checkable_activation_restores_indeterminateness_by_current_type() {
        let mut checkbox_document = Document::new();
        let checkbox = checkbox_document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        checkbox_document
            .set_input_indeterminate(checkbox, true)
            .unwrap();
        let activation = checkbox_document
            .pre_activate_checkbox(checkbox)
            .unwrap()
            .unwrap();
        checkbox_document
            .set_element_attribute(checkbox, "type", "radio")
            .unwrap();
        checkbox_document
            .set_input_indeterminate(checkbox, true)
            .unwrap();
        assert_eq!(
            checkbox_document.cancel_checkbox_activation(activation),
            Ok(true)
        );
        assert_eq!(checkbox_document.input_checkedness(checkbox), Some(false));
        assert_eq!(
            checkbox_document.input_indeterminate(checkbox),
            Some(true),
            "radio cancellation does not restore checkbox indeterminateness"
        );

        let mut radio_document = Document::new();
        let radio = radio_document
            .create_element("input", vec![Attribute::new("type", "radio")])
            .unwrap();
        radio_document.set_input_indeterminate(radio, true).unwrap();
        let activation = radio_document.pre_activate_radio(radio).unwrap().unwrap();
        radio_document
            .set_element_attribute(radio, "type", "checkbox")
            .unwrap();
        radio_document
            .set_input_indeterminate(radio, false)
            .unwrap();
        assert_eq!(radio_document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(radio_document.input_checkedness(radio), Some(false));
        assert_eq!(radio_document.input_indeterminate(radio), Some(true));
    }

    #[test]
    fn checkbox_activation_and_rollback_keep_both_states_atomic_at_revision_limit() {
        let mut pre_activation = Document::new();
        let checkbox = pre_activation
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        pre_activation
            .set_input_indeterminate(checkbox, true)
            .unwrap();
        pre_activation.mutation_revision = u64::MAX;
        assert!(matches!(
            pre_activation.pre_activate_checkbox(checkbox),
            Err(DomError::MutationRevisionExhausted)
        ));
        assert_eq!(pre_activation.input_checkedness(checkbox), Some(false));
        assert_eq!(pre_activation.input_indeterminate(checkbox), Some(true));
        assert_eq!(pre_activation.memory_stats().checkedness_state_bytes, 0);

        let mut rollback = Document::new();
        let checkbox = rollback
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        rollback.set_input_indeterminate(checkbox, true).unwrap();
        rollback.mutation_revision = u64::MAX - 1;
        let activation = rollback.pre_activate_checkbox(checkbox).unwrap().unwrap();
        assert_eq!(rollback.mutation_revision(), u64::MAX);
        assert_eq!(rollback.cancel_checkbox_activation(activation), Ok(true));
        assert_eq!(rollback.mutation_revision(), u64::MAX);
        assert_eq!(rollback.input_checkedness(checkbox), Some(false));
        assert_eq!(rollback.input_indeterminate(checkbox), Some(true));
    }

    #[test]
    fn form_reset_preserves_input_indeterminateness() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, checkbox).unwrap();
        document.set_input_indeterminate(checkbox, true).unwrap();
        document.set_checkbox_checkedness(checkbox, false).unwrap();

        assert_eq!(document.reset_form_controls(form), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        assert_eq!(document.input_indeterminate(checkbox), Some(true));
    }

    #[test]
    fn checkbox_disabled_state_includes_fieldsets_and_exempts_the_first_legend() {
        let mut document = Document::new();
        let direct = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("DISABLED", "false"),
                ],
            )
            .unwrap();
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .unwrap();
        let first_legend = document.create_element("legend", vec![]).unwrap();
        let first_legend_checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        let enabled_descendant = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        let second_legend = document.create_element("legend", vec![]).unwrap();
        let second_legend_checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();

        document.append_child(document.root(), direct).unwrap();
        document.append_child(document.root(), fieldset).unwrap();
        document.append_child(fieldset, first_legend).unwrap();
        document
            .append_child(first_legend, first_legend_checkbox)
            .unwrap();
        document.append_child(fieldset, enabled_descendant).unwrap();
        document.append_child(fieldset, second_legend).unwrap();
        document
            .append_child(second_legend, second_legend_checkbox)
            .unwrap();

        assert_eq!(document.checkbox_is_disabled(direct), Some(true));
        assert_eq!(
            document.checkbox_is_disabled(first_legend_checkbox),
            Some(false)
        );
        assert_eq!(
            document.checkbox_is_disabled(enabled_descendant),
            Some(true)
        );
        assert_eq!(
            document.checkbox_is_disabled(second_legend_checkbox),
            Some(true),
            "only the first legend child receives the disabled-fieldset exemption"
        );
        assert_eq!(document.checkbox_is_disabled(fieldset), None);
    }

    #[test]
    fn explicit_supported_label_control_uses_first_same_tree_id_in_tree_order() {
        let mut document = Document::new();
        let choice_label = document
            .create_element("label", vec![Attribute::new("FOR", "choice")])
            .unwrap();
        let reset_label = document
            .create_element("label", vec![Attribute::new("for", "reset-control")])
            .unwrap();
        let button_label = document
            .create_element("label", vec![Attribute::new("for", "button-control")])
            .unwrap();
        let submit_label = document
            .create_element("label", vec![Attribute::new("for", "submit-control")])
            .unwrap();
        let reset_control = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "reset-control"),
                    Attribute::new("type", "RESET"),
                ],
            )
            .unwrap();
        let button_control = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "button-control"),
                    Attribute::new("type", "BUTTON"),
                ],
            )
            .unwrap();
        let submit_control = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "submit-control"),
                    Attribute::new("type", "SUBMIT"),
                ],
            )
            .unwrap();
        let later_choice = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "choice"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .unwrap();
        let first_choice = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "choice"),
                    Attribute::new("type", "radio"),
                ],
            )
            .unwrap();
        let blocked_label = document
            .create_element("label", vec![Attribute::new("for", "blocked")])
            .unwrap();
        let first_blocked = document
            .create_element("div", vec![Attribute::new("id", "blocked")])
            .unwrap();
        let later_blocked = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "blocked"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .unwrap();
        let missing_label = document
            .create_element("label", vec![Attribute::new("for", "missing")])
            .unwrap();
        let detached_label = document
            .create_element("label", vec![Attribute::new("for", "detached")])
            .unwrap();
        let detached_control = document
            .create_element(
                "input",
                vec![
                    Attribute::new("id", "detached"),
                    Attribute::new("type", "checkbox"),
                ],
            )
            .unwrap();
        let implicit_label = document.create_element("label", vec![]).unwrap();
        let implicit_control = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();

        for node in [
            choice_label,
            reset_label,
            reset_control,
            button_label,
            button_control,
            submit_label,
            submit_control,
            first_choice,
            later_choice,
            blocked_label,
            first_blocked,
            later_blocked,
            missing_label,
            detached_label,
            implicit_label,
        ] {
            document.append_child(document.root(), node).unwrap();
        }
        document
            .append_child(implicit_label, implicit_control)
            .unwrap();

        assert_eq!(
            document.explicit_supported_label_control(choice_label),
            Some(first_choice),
            "tree order, not arena allocation order, chooses among duplicate IDs"
        );
        assert_eq!(
            document.explicit_supported_label_control(reset_label),
            Some(reset_control),
            "reset inputs are explicit label controls"
        );
        assert_eq!(
            document.explicit_supported_label_control(button_label),
            Some(button_control),
            "button inputs are explicit label controls"
        );
        assert_eq!(
            document.explicit_supported_label_control(submit_label),
            Some(submit_control),
            "submit inputs are explicit label controls"
        );
        assert_eq!(
            document.explicit_supported_label_control(blocked_label),
            None
        );
        assert_eq!(
            document.explicit_supported_label_control(missing_label),
            None
        );
        assert_eq!(
            document.explicit_supported_label_control(detached_label),
            None
        );
        assert_eq!(
            document.explicit_supported_label_control(implicit_label),
            None
        );
        assert!(document.node(detached_control).is_some());
    }

    #[test]
    fn supported_form_control_disabled_state_covers_button_and_input_types() {
        let mut document = Document::new();
        let direct_button = document
            .create_element("button", vec![Attribute::new("DISABLED", "false")])
            .unwrap();
        let fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .unwrap();
        let first_legend = document.create_element("legend", vec![]).unwrap();
        let wrapper = document.create_element("span", vec![]).unwrap();
        let legend_input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let disabled_button = document.create_element("button", vec![]).unwrap();
        let disabled_button_child = document.create_element("span", vec![]).unwrap();
        let disabled_text_input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let disabled_radio = document
            .create_element("input", vec![Attribute::new("type", "radio")])
            .unwrap();
        let direct_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("disabled", "false"),
                ],
            )
            .unwrap();
        let direct_button_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "button"),
                    Attribute::new("disabled", "false"),
                ],
            )
            .unwrap();
        let disabled_button_input = document
            .create_element("input", vec![Attribute::new("type", "button")])
            .unwrap();
        let unsupported_input = document
            .create_element("input", vec![Attribute::new("type", "search")])
            .unwrap();
        let other_element = document.create_element("div", vec![]).unwrap();

        document
            .append_child(document.root(), direct_button)
            .unwrap();
        document.append_child(document.root(), fieldset).unwrap();
        document.append_child(fieldset, first_legend).unwrap();
        document.append_child(first_legend, wrapper).unwrap();
        document.append_child(wrapper, legend_input).unwrap();
        document.append_child(fieldset, disabled_button).unwrap();
        document
            .append_child(disabled_button, disabled_button_child)
            .unwrap();
        document
            .append_child(fieldset, disabled_text_input)
            .unwrap();
        document.append_child(fieldset, disabled_radio).unwrap();
        document
            .append_child(document.root(), direct_radio)
            .unwrap();
        document
            .append_child(document.root(), direct_button_input)
            .unwrap();
        document
            .append_child(fieldset, disabled_button_input)
            .unwrap();
        document
            .append_child(document.root(), unsupported_input)
            .unwrap();
        document
            .append_child(document.root(), other_element)
            .unwrap();

        assert_eq!(
            document.supported_form_control_is_disabled(direct_button),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(legend_input),
            Some(false),
            "descendants of the first legend remain enabled"
        );
        assert_eq!(
            document.supported_form_control_is_disabled(disabled_button),
            Some(true)
        );
        assert!(document.is_within_disabled_supported_form_control(disabled_button_child));
        assert_eq!(
            document.supported_form_control_is_disabled(disabled_text_input),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(disabled_radio),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(direct_radio),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(direct_button_input),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(disabled_button_input),
            Some(true)
        );
        assert_eq!(
            document.supported_form_control_is_disabled(unsupported_input),
            None
        );
        assert_eq!(
            document.supported_form_control_is_disabled(other_element),
            None
        );
    }

    #[test]
    fn required_attribute_applicability_matches_supported_html_controls() {
        let input_with_type = |input_type: Option<&str>| ElementData {
            tag_name: "input".into(),
            attributes: input_type
                .map(|value| vec![Attribute::new("TYPE", value)])
                .unwrap_or_default(),
        };

        for input_type in [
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
            "checkbox",
            "radio",
            "file",
        ] {
            assert!(
                input_with_type(Some(input_type)).required_attribute_applies(),
                "input type {input_type:?} supports required"
            );
        }

        for input_type in [
            "hidden", "range", "color", "submit", "image", "reset", "button",
        ] {
            assert!(
                !input_with_type(Some(input_type)).required_attribute_applies(),
                "input type {input_type:?} does not support required"
            );
        }

        for input_type in [None, Some(""), Some("unknown")] {
            assert!(
                input_with_type(input_type).required_attribute_applies(),
                "missing, empty and invalid input types use the text state"
            );
        }
        assert!(
            ElementData {
                tag_name: "INPUT".into(),
                attributes: vec![Attribute::new("Type", "EMAIL")],
            }
            .required_attribute_applies()
        );
        assert!(
            ElementData {
                tag_name: "SELECT".into(),
                attributes: Vec::new(),
            }
            .required_attribute_applies()
        );
        assert!(
            ElementData {
                tag_name: "textarea".into(),
                attributes: Vec::new(),
            }
            .required_attribute_applies()
        );
        assert!(
            !ElementData {
                tag_name: "div".into(),
                attributes: vec![Attribute::new("required", "")],
            }
            .required_attribute_applies()
        );
    }

    #[test]
    fn text_input_readonly_state_uses_boolean_attribute_presence() {
        let mut document = Document::new();
        let editable = document
            .create_element("input", vec![Attribute::new("TYPE", "text")])
            .unwrap();
        let read_only = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "TEXT"),
                    Attribute::new("READONLY", "false"),
                ],
            )
            .unwrap();
        let unsupported_input = document
            .create_element("input", vec![Attribute::new("type", "search")])
            .unwrap();
        let other_element = document.create_element("textarea", vec![]).unwrap();

        for node_id in [editable, read_only, unsupported_input, other_element] {
            document.append_child(document.root(), node_id).unwrap();
        }

        assert_eq!(document.text_input_is_read_only(editable), Some(false));
        assert_eq!(document.text_input_is_read_only(read_only), Some(true));
        assert_eq!(document.text_input_is_read_only(unsupported_input), None);
        assert_eq!(document.text_input_is_read_only(other_element), None);
        assert_eq!(document.text_input_is_read_only(document.root()), None);
    }

    #[test]
    fn checkbox_assignment_marks_dirty_even_when_the_live_value_is_unchanged() {
        let mut document = Document::new();
        let checked = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let unchecked = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        let radio = document
            .create_element("input", vec![Attribute::new("type", "radio")])
            .unwrap();

        assert_eq!(document.set_checkbox_checkedness(radio, true), Ok(false));
        assert_eq!(
            document.set_checkbox_checkedness(document.root(), true),
            Ok(false)
        );
        assert_eq!(document.memory_stats().checkedness_state_bytes, 0);

        let initial_revision = document.mutation_revision();
        assert_eq!(document.set_checkbox_checkedness(checked, true), Ok(true));
        assert_eq!(document.input_checkedness(checked), Some(true));
        assert_eq!(document.mutation_revision(), initial_revision + 1);
        assert_eq!(document.memory_stats().checkedness_state_bytes, 1);

        document
            .set_element_attributes(checked, vec![Attribute::new("type", "checkbox")])
            .unwrap();
        assert_eq!(document.input_checkedness(checked), Some(true));
        let dirty_revision = document.mutation_revision();
        assert_eq!(document.set_checkbox_checkedness(checked, true), Ok(false));
        assert_eq!(document.mutation_revision(), dirty_revision);

        assert_eq!(document.set_checkbox_checkedness(checked, false), Ok(true));
        assert_eq!(document.input_checkedness(checked), Some(false));
        assert_eq!(document.mutation_revision(), dirty_revision + 1);

        assert_eq!(
            document.set_checkbox_checkedness(unchecked, false),
            Ok(true)
        );
        assert_eq!(document.input_checkedness(unchecked), Some(false));
        assert!(matches!(
            document.node(checked).unwrap().kind(),
            NodeKind::Element(element)
                if !element.attributes.iter().any(|attribute| attribute.name.as_ref() == "checked")
        ));
        let snapshot = document.clone();
        assert_eq!(snapshot.input_checkedness(checked), Some(false));
        assert_eq!(snapshot.input_checkedness(unchecked), Some(false));
    }

    #[test]
    fn radio_checkedness_is_dirty_and_exclusive_within_named_groups() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, first).unwrap();
        document.append_child(form, second).unwrap();

        let initial_revision = document.mutation_revision();
        assert_eq!(document.set_radio_checkedness(second, true), Ok(true));
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(second), Some(true));
        assert_eq!(document.mutation_revision(), initial_revision + 1);
        assert_eq!(document.memory_stats().checkedness_state_bytes, 1);
        assert!(matches!(
            document.node(first).unwrap().kind(),
            NodeKind::Element(element)
                if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "checked")
        ));

        document
            .set_element_attributes(
                first,
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        assert_eq!(
            document.input_checkedness(first),
            Some(false),
            "removing the content attribute does not override dirty checkedness"
        );
        let dirty_revision = document.mutation_revision();
        assert_eq!(document.set_radio_checkedness(second, true), Ok(false));
        assert_eq!(document.mutation_revision(), dirty_revision);
        assert_eq!(document.set_radio_checkedness(second, false), Ok(true));
        assert_eq!(document.input_checkedness(second), Some(false));
    }

    #[test]
    fn radio_group_checkedness_query_tracks_group_and_unnamed_inputs() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        let unnamed = document
            .create_element("input", vec![Attribute::new("type", "radio")])
            .unwrap();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, first).unwrap();
        document.append_child(form, second).unwrap();
        document.append_child(form, unnamed).unwrap();
        document.append_child(form, checkbox).unwrap();

        assert_eq!(document.radio_group_has_checked_member(first), Some(true));
        assert_eq!(document.radio_group_has_checked_member(second), Some(true));
        assert_eq!(
            document.radio_group_has_checked_member(unnamed),
            Some(false)
        );
        assert_eq!(document.radio_group_has_checked_member(checkbox), None);

        document.set_radio_checkedness(first, false).unwrap();
        assert_eq!(document.radio_group_has_checked_member(second), Some(false));
        document.set_radio_checkedness(unnamed, true).unwrap();
        assert_eq!(document.radio_group_has_checked_member(unnamed), Some(true));
    }

    #[test]
    fn radio_groups_resolve_explicit_form_owner_and_preserve_other_boundaries() {
        let mut document = Document::new();
        let first_form = document.create_element("form", vec![]).unwrap();
        let nested = document.create_element("div", vec![]).unwrap();
        let second_form = document.create_element("form", vec![]).unwrap();
        let radio = |document: &mut Document, name: Option<&str>, extra: Vec<Attribute>| {
            let mut attributes = vec![Attribute::new("type", "radio")];
            if let Some(name) = name {
                attributes.push(Attribute::new("name", name));
            }
            attributes.extend(extra);
            document.create_element("input", attributes).unwrap()
        };
        let first = radio(&mut document, Some("choice"), vec![]);
        let second = radio(&mut document, Some("choice"), vec![]);
        let other_form = radio(
            &mut document,
            Some("choice"),
            vec![Attribute::new("checked", "")],
        );
        let other_name = radio(
            &mut document,
            Some("other"),
            vec![Attribute::new("checked", "")],
        );
        let unnamed_first = radio(&mut document, None, vec![Attribute::new("checked", "")]);
        let unnamed_second = radio(&mut document, None, vec![]);
        let explicit_form = radio(
            &mut document,
            Some("choice"),
            vec![
                Attribute::new("form", "first"),
                Attribute::new("checked", ""),
            ],
        );
        document
            .set_element_attribute_value(first_form, "id", "first")
            .unwrap();
        document.append_child(document.root(), first_form).unwrap();
        document.append_child(first_form, nested).unwrap();
        document.append_child(nested, first).unwrap();
        document.append_child(first_form, second).unwrap();
        document.append_child(document.root(), second_form).unwrap();
        document.append_child(second_form, other_form).unwrap();
        document.append_child(first_form, other_name).unwrap();
        document.append_child(first_form, unnamed_first).unwrap();
        document.append_child(first_form, unnamed_second).unwrap();
        document.append_child(first_form, explicit_form).unwrap();

        assert_eq!(
            document.radio_group_key(explicit_form),
            Some((document.root(), Some(first_form), "choice"))
        );

        assert_eq!(document.set_radio_checkedness(second, true), Ok(true));
        for unaffected in [other_form, other_name, unnamed_first] {
            assert_eq!(
                document.input_checkedness(unaffected),
                Some(true),
                "different form owners, names and unnamed inputs stay independent"
            );
        }
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(explicit_form), Some(false));
        assert_eq!(
            document.set_radio_checkedness(unnamed_second, true),
            Ok(true)
        );
        assert_eq!(document.input_checkedness(unnamed_first), Some(true));
    }

    #[test]
    fn reset_control_activation_uses_nearest_control_and_current_form_owner() {
        let mut document = Document::new();
        let owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let ancestor = document.create_element("form", vec![]).unwrap();
        let button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "RESET"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        let content = document.create_element("span", vec![]).unwrap();
        let inner_button = document
            .create_element("button", vec![Attribute::new("type", "button")])
            .unwrap();
        let inner_content = document.create_element("span", vec![]).unwrap();
        let shadowing_id = document
            .create_element("div", vec![Attribute::new("id", "shadowed")])
            .unwrap();
        let shadowed_form = document
            .create_element("form", vec![Attribute::new("id", "shadowed")])
            .unwrap();
        let blocked_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "reset"),
                    Attribute::new("form", "shadowed"),
                ],
            )
            .unwrap();
        let reset_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "RESET"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        let blocked_reset_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "reset"),
                    Attribute::new("form", "shadowed"),
                ],
            )
            .unwrap();

        for node in [
            owner,
            ancestor,
            shadowing_id,
            shadowed_form,
            blocked_button,
            reset_input,
            blocked_reset_input,
        ] {
            document.append_child(document.root(), node).unwrap();
        }
        document.append_child(ancestor, button).unwrap();
        document.append_child(button, content).unwrap();
        document.append_child(button, inner_button).unwrap();
        document.append_child(inner_button, inner_content).unwrap();

        assert_eq!(
            document.reset_control_form_owner_for_activation(content),
            Some(owner),
            "the nearest reset button resolves its explicit connected owner"
        );
        assert_eq!(
            document.reset_control_form_owner_for_activation(inner_content),
            None,
            "the nearest non-reset button blocks an outer reset button"
        );
        assert_eq!(
            document.reset_control_form_owner_for_activation(blocked_button),
            None,
            "the first same-tree ID match blocks ancestor fallback when it is not a form"
        );
        assert_eq!(
            document.reset_control_form_owner_for_activation(reset_input),
            Some(owner),
            "reset inputs resolve their explicit connected owner"
        );
        assert_eq!(
            document.reset_control_form_owner_for_activation(blocked_reset_input),
            None,
            "a non-form first ID match blocks the reset input's ancestor fallback"
        );
        document
            .set_element_attribute(reset_input, "type", "text")
            .unwrap();
        assert_eq!(
            document.reset_control_form_owner_for_activation(reset_input),
            None,
            "activation reads the current input type"
        );

        document
            .set_element_attribute(button, "type", "submit")
            .unwrap();
        assert_eq!(
            document.reset_control_form_owner_for_activation(content),
            None,
            "activation reads the current type attribute"
        );
        document
            .set_element_attribute(button, "type", "reset")
            .unwrap();
        document
            .set_element_attribute(button, "form", "missing")
            .unwrap();
        assert_eq!(
            document.reset_control_form_owner_for_activation(content),
            None,
            "an unresolved explicit owner does not fall back to the ancestor form"
        );
    }

    #[test]
    fn form_submission_entries_follow_tree_order_and_only_include_supported_successful_controls() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "primary")])
            .unwrap();
        let title = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("name", "title"),
                    Attribute::new("value", "A\rB"),
                ],
            )
            .unwrap();
        let plain_text = document
            .create_element(
                "input",
                vec![
                    Attribute::new("name", "plain"),
                    Attribute::new("value", "text"),
                ],
            )
            .unwrap();
        let checked = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("name", "agree"),
                    Attribute::new("value", "yes"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let unchecked = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("name", "skip-unchecked"),
                ],
            )
            .unwrap();
        let default_on = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let password = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "password"),
                    Attribute::new("name", "skip-password"),
                    Attribute::new("value", "secret"),
                ],
            )
            .unwrap();
        let hidden = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "hidden"),
                    Attribute::new("name", "skip-hidden"),
                    Attribute::new("value", "hidden"),
                ],
            )
            .unwrap();
        let datalist = document.create_element("datalist", vec![]).unwrap();
        let datalist_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("name", "skip-list"),
                ],
            )
            .unwrap();
        let textarea = document
            .create_element("textarea", vec![Attribute::new("name", "memo")])
            .unwrap();
        let textarea_value = document.create_text("first\r\nsecond\nthird\r").unwrap();
        let ordinary_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "button"),
                    Attribute::new("name", "skip-button"),
                    Attribute::new("value", "ordinary"),
                ],
            )
            .unwrap();
        let other_submitter = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("name", "skip-other-submit"),
                    Attribute::new("value", "other"),
                ],
            )
            .unwrap();
        let submitter = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("name", "intent"),
                    Attribute::new("value", "save"),
                ],
            )
            .unwrap();
        let external = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("form", "primary"),
                    Attribute::new("name", "external"),
                    Attribute::new("value", "outside"),
                ],
            )
            .unwrap();
        let disabled = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("name", "skip-disabled"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        let disabled_fieldset = document
            .create_element("fieldset", vec![Attribute::new("disabled", "")])
            .unwrap();
        let legend = document.create_element("legend", vec![]).unwrap();
        let legend_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("name", "legend"),
                    Attribute::new("value", "allowed"),
                ],
            )
            .unwrap();
        let disabled_fieldset_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("name", "skip-fieldset"),
                ],
            )
            .unwrap();

        for node in [form, external] {
            document.append_child(document.root(), node).unwrap();
        }
        document.append_child(form, title).unwrap();
        document.append_child(form, plain_text).unwrap();
        document.append_child(form, checked).unwrap();
        document.append_child(form, unchecked).unwrap();
        document.append_child(form, default_on).unwrap();
        document.append_child(form, password).unwrap();
        document.append_child(form, hidden).unwrap();
        document.append_child(form, datalist).unwrap();
        document.append_child(datalist, datalist_input).unwrap();
        document.append_child(form, textarea).unwrap();
        document.append_child(textarea, textarea_value).unwrap();
        document.append_child(form, ordinary_button).unwrap();
        document.append_child(form, other_submitter).unwrap();
        document.append_child(form, submitter).unwrap();
        document.append_child(form, disabled).unwrap();
        document.append_child(form, disabled_fieldset).unwrap();
        document.append_child(disabled_fieldset, legend).unwrap();
        document.append_child(legend, legend_input).unwrap();
        document
            .append_child(disabled_fieldset, disabled_fieldset_input)
            .unwrap();

        let entries = document
            .form_submission_entries_for_activation(submitter)
            .unwrap()
            .unwrap();
        assert_eq!(entries.form(), form);
        let entries = entries
            .map(|(name, value)| (name.into_owned(), value.into_owned()))
            .collect::<Vec<_>>();
        assert_eq!(
            entries,
            [
                ("title".to_owned(), "AB".to_owned()),
                ("plain".to_owned(), "text".to_owned()),
                ("agree".to_owned(), "yes".to_owned()),
                ("choice".to_owned(), "on".to_owned()),
                ("memo".to_owned(), "first\nsecond\nthird\n".to_owned()),
                ("intent".to_owned(), "save".to_owned()),
                ("legend".to_owned(), "allowed".to_owned()),
                ("external".to_owned(), "outside".to_owned()),
            ]
        );
    }

    #[test]
    fn form_submission_entries_require_an_enabled_owned_submitter() {
        let mut document = Document::new();
        let owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let shadowing_id = document
            .create_element("div", vec![Attribute::new("id", "shadowed")])
            .unwrap();
        let shadowed_form = document
            .create_element("form", vec![Attribute::new("id", "shadowed")])
            .unwrap();
        let shadowed_submitter = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("form", "shadowed"),
                ],
            )
            .unwrap();
        let input_submitter = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("form", "owner"),
                    Attribute::new("name", "send"),
                    Attribute::new("value", "go"),
                ],
            )
            .unwrap();
        let disabled = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        let disabled_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        let implicit_submitter = document.create_element("button", vec![]).unwrap();
        let implicit_submitter_child = document.create_element("span", vec![]).unwrap();
        let command_button = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "invalid"),
                    Attribute::new("command", "show-modal"),
                ],
            )
            .unwrap();

        for node in [
            owner,
            shadowing_id,
            shadowed_form,
            shadowed_submitter,
            input_submitter,
        ] {
            document.append_child(document.root(), node).unwrap();
        }
        document.append_child(owner, disabled).unwrap();
        document.append_child(owner, disabled_input).unwrap();
        document.append_child(owner, implicit_submitter).unwrap();
        document
            .append_child(implicit_submitter, implicit_submitter_child)
            .unwrap();
        document.append_child(owner, command_button).unwrap();

        assert!(
            document
                .form_submission_entries_for_activation(shadowed_submitter)
                .unwrap()
                .is_none()
        );
        assert!(
            document
                .form_submission_entries_for_activation(disabled)
                .unwrap()
                .is_none()
        );
        assert!(
            document
                .form_submitter_for_activation(disabled_input)
                .is_none()
        );
        assert!(
            document
                .form_submission_entries_for_activation(command_button)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            document
                .form_submission_entries_for_activation(input_submitter)
                .unwrap()
                .unwrap()
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect::<Vec<_>>(),
            [("send".to_owned(), "go".to_owned())]
        );
        assert_eq!(
            document
                .form_submission_entries_for_activation(implicit_submitter)
                .unwrap()
                .unwrap()
                .form(),
            owner
        );
        let descendant_entries = document
            .form_submission_entries_for_activation(implicit_submitter_child)
            .unwrap()
            .unwrap();
        assert_eq!(descendant_entries.submitter(), Some(implicit_submitter));
        assert_eq!(descendant_entries.form(), owner);

        document
            .set_element_attribute(implicit_submitter, "type", "button")
            .unwrap();
        assert!(
            document
                .form_submission_entries_for_activation(implicit_submitter)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn captured_form_submission_uses_original_owner_after_submitter_moves() {
        let mut document = Document::new();
        let owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let other = document
            .create_element("form", vec![Attribute::new("id", "other")])
            .unwrap();
        let field = document
            .create_element(
                "input",
                vec![
                    Attribute::new("name", "q"),
                    Attribute::new("value", "ready"),
                ],
            )
            .unwrap();
        let submitter = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("name", "send"),
                    Attribute::new("value", "go"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), owner).unwrap();
        document.append_child(document.root(), other).unwrap();
        document.append_child(owner, field).unwrap();
        document.append_child(owner, submitter).unwrap();

        document
            .set_element_attribute(submitter, "form", "other")
            .unwrap();
        assert_eq!(
            document.form_associated_control_owner(submitter),
            Some(other)
        );
        let entries = document
            .form_submission_entries_for_captured_submission(owner, submitter)
            .unwrap()
            .unwrap();
        assert_eq!(entries.form(), owner);
        assert_eq!(entries.submitter(), Some(submitter));
        assert_eq!(
            entries
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect::<Vec<_>>(),
            [("q".to_owned(), "ready".to_owned())]
        );

        document.remove_child(document.root(), owner).unwrap();
        assert!(
            document
                .form_submission_entries_for_captured_submission(owner, submitter)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn implicit_submission_uses_first_owned_submit_button_in_tree_order() {
        let mut document = Document::new();
        let external_submitter = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        let form = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let later_submitter = document
            .create_element("button", vec![Attribute::new("type", "submit")])
            .unwrap();

        for node in [external_submitter, form] {
            document.append_child(document.root(), node).unwrap();
        }
        document.append_child(form, input).unwrap();
        document.append_child(form, later_submitter).unwrap();

        assert_eq!(
            document.implicit_submission_default_button(input).unwrap(),
            Some(external_submitter)
        );
    }

    #[test]
    fn implicit_submission_does_not_skip_disabled_or_unsupported_default_buttons() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let disabled_default = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        let enabled_later = document
            .create_element("input", vec![Attribute::new("type", "submit")])
            .unwrap();
        let image_default = document
            .create_element("input", vec![Attribute::new("type", "image")])
            .unwrap();
        let image_later_submitter = document
            .create_element("input", vec![Attribute::new("type", "submit")])
            .unwrap();
        let text_after_image = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let image_form = document.create_element("form", vec![]).unwrap();

        document.append_child(document.root(), form).unwrap();
        document.append_child(form, input).unwrap();
        document.append_child(form, disabled_default).unwrap();
        document.append_child(form, enabled_later).unwrap();
        document.append_child(document.root(), image_form).unwrap();
        document.append_child(image_form, text_after_image).unwrap();
        document.append_child(image_form, image_default).unwrap();
        document
            .append_child(image_form, image_later_submitter)
            .unwrap();

        assert_eq!(
            document.implicit_submission_default_button(input).unwrap(),
            Some(disabled_default)
        );
        assert!(
            document
                .form_submitter_for_activation(disabled_default)
                .is_none()
        );
        assert_eq!(
            document
                .implicit_submission_default_button(text_after_image)
                .unwrap(),
            Some(image_default)
        );
        assert!(
            document
                .form_submitter_for_activation(image_default)
                .is_none()
        );
    }

    #[test]
    fn implicit_submission_requires_a_supported_connected_single_line_input_and_default() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let search_input = document
            .create_element("input", vec![Attribute::new("type", "search")])
            .unwrap();
        let button = document.create_element("button", vec![]).unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, input).unwrap();
        document.append_child(form, textarea).unwrap();
        document.append_child(form, search_input).unwrap();
        document.append_child(form, button).unwrap();

        assert_eq!(
            document.implicit_submission_default_button(input).unwrap(),
            Some(button)
        );
        assert!(
            document
                .implicit_submission_default_button(textarea)
                .unwrap()
                .is_none()
        );
        assert!(
            document
                .implicit_submission_default_button(search_input)
                .unwrap()
                .is_none()
        );
        let detached = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        assert!(
            document
                .implicit_submission_default_button(detached)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn implicit_submission_fallback_requires_no_button_and_at_most_one_blocking_field() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "search")])
            .unwrap();
        let text_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("name", "q"),
                    Attribute::new("value", "ready"),
                ],
            )
            .unwrap();
        let checked = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("name", "active"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, text_input).unwrap();
        document.append_child(form, checked).unwrap();

        assert_eq!(
            document.implicit_submission_info(text_input).unwrap(),
            Some(ImplicitSubmissionInfo::NoSubmitButton {
                form,
                blocking_fields: 1,
            })
        );
        let entries = document
            .form_submission_entries_for_implicit_fallback(text_input)
            .unwrap()
            .unwrap();
        assert_eq!(entries.submitter(), None);
        assert_eq!(entries.form(), form);
        assert_eq!(
            entries.collect::<Vec<_>>(),
            vec![
                (Cow::Borrowed("q"), Cow::Borrowed("ready")),
                (Cow::Borrowed("active"), Cow::Borrowed("on")),
            ]
        );

        let disabled_search = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "search"),
                    Attribute::new("form", "search"),
                    Attribute::new("disabled", ""),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), disabled_search)
            .unwrap();
        assert_eq!(
            document.implicit_submission_info(text_input).unwrap(),
            Some(ImplicitSubmissionInfo::NoSubmitButton {
                form,
                blocking_fields: 2,
            })
        );
        assert!(
            document
                .form_submission_entries_for_implicit_fallback(text_input)
                .unwrap()
                .is_none()
        );

        let unowned_text_input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        document
            .append_child(document.root(), unowned_text_input)
            .unwrap();
        assert_eq!(
            document
                .implicit_submission_info(unowned_text_input)
                .unwrap(),
            None
        );
    }

    #[test]
    fn implicit_submission_fallback_does_not_treat_a_hidden_button_as_absent() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let text_input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let hidden_submit = document
            .create_element(
                "button",
                vec![
                    Attribute::new("type", "submit"),
                    Attribute::new("hidden", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, text_input).unwrap();
        document.append_child(form, hidden_submit).unwrap();

        assert_eq!(
            document.implicit_submission_info(text_input).unwrap(),
            Some(ImplicitSubmissionInfo::DefaultButton {
                form,
                button: hidden_submit,
            })
        );
        assert!(
            document
                .form_submission_entries_for_implicit_fallback(text_input)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn form_reset_restores_current_defaults_and_clears_dirty_control_state() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "account")])
            .unwrap();
        let input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "initial"),
                ],
            )
            .unwrap();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        let first_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        let textarea = document.create_element("textarea", vec![]).unwrap();
        let textarea_default = document.create_text("first\r\nline").unwrap();
        document.append_child(document.root(), form).unwrap();
        for control in [input, checkbox, first_radio, second_radio, textarea] {
            document.append_child(form, control).unwrap();
        }
        document.append_child(textarea, textarea_default).unwrap();

        document.set_text_input_value(input, "live").unwrap();
        document
            .set_element_attribute(input, "value", "new\r\ndefault")
            .unwrap();
        document
            .set_element_boolean_attribute(checkbox, "checked", true)
            .unwrap();
        document.set_checkbox_checkedness(checkbox, false).unwrap();
        document.set_radio_checkedness(second_radio, true).unwrap();
        document.set_textarea_value(textarea, "edited").unwrap();
        document
            .set_text_node_data(textarea_default, "new\r\ndefault")
            .unwrap();
        document
            .set_text_input_selection_offsets(input, 1, 3)
            .unwrap();
        document
            .set_text_input_selection_offsets(textarea, 1, 4)
            .unwrap();
        let textarea_revision_before_reset = document.textarea_value_revision(textarea).unwrap();
        let stats_before_reset = document.memory_stats();
        let dirty_value_capacity = [input, textarea]
            .into_iter()
            .map(|id| {
                document.text_input_values[id.index()]
                    .as_ref()
                    .unwrap()
                    .capacity()
            })
            .sum::<usize>();

        assert_eq!(document.reset_form_controls(form), Ok(true));

        assert_eq!(
            document.text_input_value(input).as_deref(),
            Some("newdefault")
        );
        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("new\ndefault")
        );
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        assert_eq!(document.input_checkedness(first_radio), Some(true));
        assert_eq!(document.input_checkedness(second_radio), Some(false));
        assert_eq!(document.text_input_caret_offset(input), Some(0));
        assert_eq!(document.text_input_caret_offset(textarea), Some(0));
        assert_eq!(document.text_input_selection_range(input), None);
        assert_eq!(document.text_input_selection_range(textarea), None);
        assert!(
            document.textarea_value_revision(textarea).unwrap() > textarea_revision_before_reset
        );
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            stats_before_reset.string_payload_bytes - "live".len() - "edited".len()
        );
        assert_eq!(
            document
                .memory_stats()
                .text_input_value_buffer_capacity_bytes,
            stats_before_reset.text_input_value_buffer_capacity_bytes - dirty_value_capacity
        );

        document
            .set_element_boolean_attribute(checkbox, "checked", false)
            .unwrap();
        assert_eq!(document.input_checkedness(checkbox), Some(false));
        document
            .set_element_boolean_attribute(checkbox, "checked", true)
            .unwrap();
        assert_eq!(document.input_checkedness(checkbox), Some(true));
    }

    #[test]
    fn form_reset_resolves_explicit_owners_and_does_not_fall_back_for_bad_references() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "primary")])
            .unwrap();
        let other_form = document
            .create_element("form", vec![Attribute::new("id", "other")])
            .unwrap();
        let duplicate_id_blocker = document
            .create_element("div", vec![Attribute::new("id", "shadowed")])
            .unwrap();
        let shadowed_form = document
            .create_element("form", vec![Attribute::new("id", "shadowed")])
            .unwrap();
        let external_owner = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("form", "primary"),
                    Attribute::new("value", "owner-default"),
                ],
            )
            .unwrap();
        let invalid_reference = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("form", "missing"),
                    Attribute::new("value", "invalid-default"),
                ],
            )
            .unwrap();
        let other_owner = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("form", "other"),
                    Attribute::new("value", "other-default"),
                ],
            )
            .unwrap();
        let inherited = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "nested"),
                ],
            )
            .unwrap();
        let unrelated = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "other"),
                ],
            )
            .unwrap();
        let shadowed_owner = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("form", "shadowed"),
                    Attribute::new("value", "shadowed-default"),
                ],
            )
            .unwrap();
        let nested = document.create_element("div", vec![]).unwrap();
        document
            .append_child(document.root(), duplicate_id_blocker)
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(document.root(), other_form).unwrap();
        document
            .append_child(document.root(), shadowed_form)
            .unwrap();
        document
            .append_child(document.root(), external_owner)
            .unwrap();
        document
            .append_child(document.root(), invalid_reference)
            .unwrap();
        document.append_child(document.root(), other_owner).unwrap();
        document
            .append_child(document.root(), shadowed_owner)
            .unwrap();
        document.append_child(form, nested).unwrap();
        document.append_child(nested, inherited).unwrap();
        document.append_child(other_form, unrelated).unwrap();
        for input in [
            external_owner,
            invalid_reference,
            other_owner,
            inherited,
            unrelated,
            shadowed_owner,
        ] {
            document.set_text_input_value(input, "live").unwrap();
        }

        assert_eq!(document.reset_form_controls(form), Ok(true));
        assert_eq!(
            document.text_input_value(external_owner).as_deref(),
            Some("owner-default")
        );
        assert_eq!(
            document.text_input_value(inherited).as_deref(),
            Some("nested")
        );
        for unchanged in [invalid_reference, other_owner, unrelated] {
            assert_eq!(
                document.text_input_value(unchanged).as_deref(),
                Some("live")
            );
        }
        assert_eq!(document.reset_form_controls(shadowed_form), Ok(true));
        assert_eq!(
            document.text_input_value(shadowed_owner).as_deref(),
            Some("live")
        );
    }

    #[test]
    fn form_reset_keeps_conflicting_radio_defaults_clean_and_exclusive() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let last = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, first).unwrap();
        document.append_child(form, last).unwrap();
        document.set_radio_checkedness(first, false).unwrap();

        assert_eq!(document.reset_form_controls(form), Ok(true));
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(last), Some(true));

        document.remove_element_attribute(first, "checked").unwrap();
        document
            .set_element_boolean_attribute(first, "checked", true)
            .unwrap();
        assert_eq!(document.input_checkedness(first), Some(true));
        assert_eq!(document.input_checkedness(last), Some(false));
    }

    #[test]
    fn form_reset_rejects_revision_exhaustion_without_partial_control_changes() {
        let mut document = Document::new();
        let form = document.create_element("form", vec![]).unwrap();
        let input = document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, input).unwrap();
        document.append_child(form, checkbox).unwrap();
        document.set_text_input_value(input, "live").unwrap();
        document.set_checkbox_checkedness(checkbox, true).unwrap();
        document.mutation_revision = u64::MAX - 1;
        let before_stats = document.memory_stats();

        assert_eq!(
            document.reset_form_controls(form),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.text_input_value(input).as_deref(), Some("live"));
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        assert_eq!(document.memory_stats(), before_stats);
        assert_eq!(document.mutation_revision(), u64::MAX - 1);
    }

    #[test]
    fn explicit_radio_owner_tracks_tree_order_id_and_connection_changes() {
        let mut document = Document::new();
        let blocker = document
            .create_element("div", vec![Attribute::new("id", "owner")])
            .unwrap();
        let first_form = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let second_form = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let implicit_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let explicit_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("form", "owner"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), blocker).unwrap();
        document.append_child(document.root(), first_form).unwrap();
        document.append_child(first_form, implicit_radio).unwrap();
        document.append_child(document.root(), second_form).unwrap();
        document
            .append_child(document.root(), explicit_radio)
            .unwrap();
        let unowned_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), unowned_radio)
            .unwrap();

        assert_eq!(
            document.radio_group_key(explicit_radio),
            Some((document.root(), None, "choice")),
            "the first exact ID match blocks later forms when it is not a form"
        );
        assert_eq!(
            document.radio_group_key(unowned_radio),
            Some((document.root(), None, "choice")),
            "an unresolved form reference shares the null-owner group"
        );
        assert_eq!(document.input_checkedness(implicit_radio), Some(true));
        assert_eq!(document.input_checkedness(explicit_radio), Some(true));

        document.remove_element_attribute(blocker, "id").unwrap();
        assert_eq!(
            document.radio_group_key(explicit_radio),
            Some((document.root(), Some(first_form), "choice"))
        );
        assert_eq!(document.input_checkedness(implicit_radio), Some(true));
        assert_eq!(document.input_checkedness(explicit_radio), Some(false));

        let earlier_form = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        document
            .insert_before(document.root(), first_form, earlier_form)
            .unwrap();
        assert_eq!(
            document.radio_group_key(explicit_radio),
            Some((document.root(), Some(earlier_form), "choice"))
        );
        assert_eq!(
            document.set_radio_checkedness(explicit_radio, true),
            Ok(true)
        );
        assert_eq!(document.input_checkedness(implicit_radio), Some(true));

        document
            .remove_element_attribute(earlier_form, "id")
            .unwrap();
        assert_eq!(
            document.radio_group_key(explicit_radio),
            Some((document.root(), Some(first_form), "choice"))
        );
        assert_eq!(document.input_checkedness(implicit_radio), Some(true));
        assert_eq!(document.input_checkedness(explicit_radio), Some(false));
        let stats = document.memory_stats();
        assert!(stats.radio_form_owner_index_buffer_capacity_bytes > 0);
        assert_eq!(stats.radio_form_owner_index_key_bytes, "owner".len());
        assert!(stats.accounted_bytes() >= stats.radio_form_owner_index_key_bytes);
        let snapshot = document.clone();
        assert_eq!(
            snapshot.radio_group_key(explicit_radio),
            Some((snapshot.root(), Some(first_form), "choice"))
        );

        let detached_form = document.create_element("form", vec![]).unwrap();
        let detached_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        document
            .append_child(detached_form, detached_radio)
            .unwrap();
        assert_eq!(
            document.radio_group_key(detached_radio),
            Some((detached_form, Some(detached_form), "choice")),
            "disconnected controls use their nearest ancestor form"
        );

        let empty_id_form = document
            .create_element("form", vec![Attribute::new("id", "")])
            .unwrap();
        let empty_reference_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "empty-reference"),
                    Attribute::new("form", ""),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), empty_id_form)
            .unwrap();
        document
            .append_child(document.root(), empty_reference_radio)
            .unwrap();
        assert_eq!(
            document.radio_group_key(empty_reference_radio),
            Some((document.root(), None, "empty-reference")),
            "an empty connected form reference has no owner even if an empty id exists"
        );
    }

    #[test]
    fn canceled_radio_activation_respects_explicit_owner_changes() {
        let mut document = Document::new();
        let form = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let implicit_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let explicit_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), form).unwrap();
        document.append_child(form, implicit_radio).unwrap();
        document
            .append_child(document.root(), explicit_radio)
            .unwrap();

        let activation = document
            .pre_activate_radio(explicit_radio)
            .unwrap()
            .unwrap();
        assert_eq!(document.input_checkedness(implicit_radio), Some(false));
        assert_eq!(document.input_checkedness(explicit_radio), Some(true));
        document
            .set_element_attribute(form, "id", "changed")
            .unwrap();
        assert_eq!(
            document.radio_group_key(explicit_radio),
            Some((document.root(), None, "choice"))
        );
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(implicit_radio), Some(false));
        assert_eq!(document.input_checkedness(explicit_radio), Some(false));
    }

    #[test]
    fn radio_group_mutations_normalize_checked_members() {
        let mut document = Document::new();
        let checked_radio = |document: &mut Document, name: &str| {
            document
                .create_element(
                    "input",
                    vec![
                        Attribute::new("type", "radio"),
                        Attribute::new("name", name),
                        Attribute::new("checked", ""),
                    ],
                )
                .unwrap()
        };
        let name_peer = checked_radio(&mut document, "destination");
        let moved_radio = checked_radio(&mut document, "source");
        document.append_child(document.root(), name_peer).unwrap();
        document.append_child(document.root(), moved_radio).unwrap();

        let revision = document.mutation_revision();
        document
            .set_element_attribute_value(moved_radio, "name", "destination")
            .unwrap();
        assert_eq!(document.input_checkedness(moved_radio), Some(true));
        assert_eq!(document.input_checkedness(name_peer), Some(false));
        assert_eq!(document.mutation_revision(), revision + 1);
        assert_eq!(
            document
                .radio_index
                .as_ref()
                .unwrap()
                .checked_groups
                .values()
                .find_map(|groups| groups.get("destination")),
            Some(&moved_radio)
        );

        let source_peer = checked_radio(&mut document, "source");
        document.append_child(document.root(), source_peer).unwrap();
        assert_eq!(document.input_checkedness(moved_radio), Some(true));
        assert_eq!(document.input_checkedness(source_peer), Some(true));

        let type_peer = checked_radio(&mut document, "type-destination");
        let type_target = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("name", "type-destination"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), type_peer).unwrap();
        document.append_child(document.root(), type_target).unwrap();
        document
            .set_element_attribute(type_target, "type", "radio")
            .unwrap();
        assert_eq!(document.input_checkedness(type_target), Some(true));
        assert_eq!(document.input_checkedness(type_peer), Some(false));

        let checked_peer = checked_radio(&mut document, "checked-choice");
        let checked_target = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "checked-choice"),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), checked_peer)
            .unwrap();
        document
            .append_child(document.root(), checked_target)
            .unwrap();
        document
            .set_element_boolean_attribute(checked_target, "checked", true)
            .unwrap();
        assert_eq!(document.input_checkedness(checked_target), Some(true));
        assert_eq!(document.input_checkedness(checked_peer), Some(false));
        document
            .remove_element_attribute(checked_target, "checked")
            .unwrap();
        assert_eq!(document.input_checkedness(checked_target), Some(false));
        let checked_replacement = checked_radio(&mut document, "checked-choice");
        document
            .append_child(document.root(), checked_replacement)
            .unwrap();
        assert_eq!(document.input_checkedness(checked_replacement), Some(true));
        assert!(
            !document
                .radio_index
                .as_ref()
                .unwrap()
                .checked_groups
                .values()
                .any(|groups| groups.get("checked-choice") == Some(&checked_target))
        );

        let form_owner = document
            .create_element("form", vec![Attribute::new("id", "external-form")])
            .unwrap();
        document.append_child(document.root(), form_owner).unwrap();
        let form_target = checked_radio(&mut document, "form-choice");
        document.append_child(document.root(), form_target).unwrap();
        document
            .set_element_attribute(form_target, "form", "external-form")
            .unwrap();
        assert_eq!(
            document.radio_group_key(form_target),
            Some((document.root(), Some(form_owner), "form-choice"))
        );
        let form_peer = checked_radio(&mut document, "form-choice");
        document.append_child(document.root(), form_peer).unwrap();
        assert_eq!(document.input_checkedness(form_target), Some(true));
        assert_eq!(document.input_checkedness(form_peer), Some(true));
        document
            .remove_element_attribute(form_target, "form")
            .unwrap();
        assert_eq!(document.input_checkedness(form_target), Some(true));
        assert_eq!(document.input_checkedness(form_peer), Some(false));

        let dirty_peer = checked_radio(&mut document, "dirty-choice");
        let dirty_target = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "dirty-choice"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), dirty_peer).unwrap();
        document
            .append_child(document.root(), dirty_target)
            .unwrap();
        assert_eq!(
            document.set_radio_checkedness(dirty_target, false),
            Ok(true)
        );
        document
            .set_element_boolean_attribute(dirty_target, "checked", true)
            .unwrap();
        assert_eq!(document.input_checkedness(dirty_target), Some(false));
        assert_eq!(document.input_checkedness(dirty_peer), Some(true));
    }

    #[test]
    fn checked_radio_subtree_normalizes_in_tree_order_when_connected() {
        let mut document = Document::new();
        let container = document.create_element("div", vec![]).unwrap();
        let first_created = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second_created = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(container, second_created).unwrap();
        document.append_child(container, first_created).unwrap();
        assert_eq!(document.input_checkedness(first_created), Some(true));
        assert_eq!(document.input_checkedness(second_created), Some(true));

        let revision = document.mutation_revision();
        document.append_child(document.root(), container).unwrap();
        assert_eq!(document.input_checkedness(second_created), Some(true));
        assert_eq!(document.input_checkedness(first_created), Some(false));
        assert_eq!(document.mutation_revision(), revision + 1);
    }

    #[test]
    fn insert_before_paths_normalize_newly_connected_checked_radios() {
        let mut document = Document::new();
        let parent = document.create_element("div", vec![]).unwrap();
        let checked_radio = |document: &mut Document| {
            document
                .create_element(
                    "input",
                    vec![
                        Attribute::new("type", "radio"),
                        Attribute::new("name", "choice"),
                        Attribute::new("checked", ""),
                    ],
                )
                .unwrap()
        };
        let first = checked_radio(&mut document);
        let reference = document.create_element("span", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, reference).unwrap();

        let inserted = checked_radio(&mut document);
        document.insert_before(parent, reference, inserted).unwrap();
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(inserted), Some(true));

        let inserted_last = checked_radio(&mut document);
        document
            .insert_before_with_predecessor(parent, reference, Some(inserted), inserted_last)
            .unwrap();
        assert_eq!(document.input_checkedness(inserted), Some(false));
        assert_eq!(document.input_checkedness(inserted_last), Some(true));
    }

    #[test]
    fn radio_index_tail_and_middle_type_changes_preserve_candidate_order() {
        let mut document = Document::new();
        let ids = (0..4)
            .map(|_| {
                document
                    .create_element("input", vec![Attribute::new("type", "radio")])
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(document.radio_node_ids(), ids.as_slice());

        document
            .set_element_attribute(ids[3], "type", "text")
            .unwrap();
        assert_eq!(document.radio_node_ids(), &ids[..3]);
        document
            .set_element_attribute(ids[1], "type", "text")
            .unwrap();
        assert_eq!(document.radio_node_ids(), &[ids[0], ids[2]]);

        document
            .set_element_attribute(ids[1], "type", "radio")
            .unwrap();
        assert_eq!(document.radio_node_ids(), &[ids[0], ids[2], ids[1]]);
        document
            .set_element_attribute(ids[1], "type", "text")
            .unwrap();
        assert_eq!(document.radio_node_ids(), &[ids[0], ids[2]]);
    }

    #[test]
    fn radio_candidate_index_tracks_type_changes_and_is_accounted_in_snapshots() {
        let mut document = Document::new();
        let checked_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "selection"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), checked_radio)
            .unwrap();
        document
            .create_element("input", vec![Attribute::new("type", "text")])
            .unwrap();
        document.create_element("div", vec![]).unwrap();

        let stats = document.memory_stats();
        assert_eq!(document.radio_node_ids().len(), 1);
        assert_eq!(
            stats.radio_node_index_buffer_capacity_bytes,
            document.radio_index.as_ref().unwrap().node_ids.capacity()
                * std::mem::size_of::<acro_foundation::NodeId>()
        );
        assert!(
            stats.radio_node_index_buffer_capacity_bytes
                >= std::mem::size_of_val(document.radio_node_ids())
        );
        assert!(stats.accounted_bytes() >= stats.radio_node_index_buffer_capacity_bytes);
        assert_eq!(stats.checked_radio_group_index_key_bytes, "selection".len());
        assert!(stats.checked_radio_group_index_buffer_capacity_bytes > 0);
        assert!(stats.accounted_bytes() >= stats.checked_radio_group_index_key_bytes);
        let checked_snapshot = document.clone();
        assert_eq!(
            checked_snapshot
                .radio_index
                .as_ref()
                .unwrap()
                .checked_groups
                .values()
                .find_map(|groups| groups.get("selection")),
            Some(&checked_radio)
        );
        assert_eq!(
            checked_snapshot
                .memory_stats()
                .checked_radio_group_index_key_bytes,
            "selection".len()
        );

        let text = document.node_ids().nth(2).unwrap();
        document
            .set_element_attribute(text, "type", "radio")
            .unwrap();
        assert_eq!(document.radio_node_ids().len(), 2);
        let radio = document.node_ids().nth(1).unwrap();
        document
            .set_element_attribute(radio, "type", "text")
            .unwrap();
        assert_eq!(document.radio_node_ids(), [text]);

        let snapshot = document.clone();
        assert_eq!(snapshot.radio_node_ids().len(), 1);
        assert_eq!(
            snapshot
                .memory_stats()
                .radio_node_index_buffer_capacity_bytes,
            snapshot.radio_index.as_ref().unwrap().node_ids.capacity()
                * std::mem::size_of::<acro_foundation::NodeId>()
        );
        assert_eq!(snapshot.radio_node_ids(), [text]);
        assert!(
            snapshot
                .radio_index
                .as_ref()
                .unwrap()
                .checked_groups
                .is_empty()
        );
    }

    #[test]
    fn canceled_radio_activation_restores_selection_and_handles_group_changes() {
        let mut document = Document::new();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), first).unwrap();
        document.append_child(document.root(), second).unwrap();

        let activation = document
            .pre_activate_radio(second)
            .unwrap()
            .expect("radio pre-activation returns a rollback token");
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(second), Some(true));
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(first), Some(true));
        assert_eq!(document.input_checkedness(second), Some(false));

        let activation = document.pre_activate_radio(second).unwrap().unwrap();
        document
            .set_element_attribute_value(second, "name", "changed")
            .unwrap();
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(second), Some(false));

        let unnamed = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), unnamed).unwrap();
        let activation = document.pre_activate_radio(unnamed).unwrap().unwrap();
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(unnamed), Some(false));
    }

    #[test]
    fn canceled_radio_activation_uses_the_current_input_type() {
        let mut document = Document::new();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        let initially_checked = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "other"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let to_text = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "text"),
                ],
            )
            .unwrap();
        for node in [first, second, initially_checked, to_text] {
            document.append_child(document.root(), node).unwrap();
        }

        let activation = document.pre_activate_radio(second).unwrap().unwrap();
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(second), Some(true));
        document
            .set_element_attribute(second, "type", "checkbox")
            .unwrap();
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(second), Some(false));

        let activation = document
            .pre_activate_radio(initially_checked)
            .unwrap()
            .unwrap();
        document
            .set_element_attribute(initially_checked, "type", "checkbox")
            .unwrap();
        assert_eq!(
            document.cancel_radio_activation(activation),
            Ok(false),
            "a target that was already checked remains checked"
        );
        assert_eq!(document.input_checkedness(initially_checked), Some(true));

        let activation = document.pre_activate_radio(to_text).unwrap().unwrap();
        document
            .set_element_attribute(to_text, "type", "text")
            .unwrap();
        assert_eq!(document.cancel_radio_activation(activation), Ok(false));
        document
            .set_element_attribute(to_text, "type", "radio")
            .unwrap();
        assert_eq!(
            document.input_checkedness(to_text),
            Some(true),
            "a non-checkable current type has no canceled-activation rollback branch"
        );
    }

    #[test]
    fn canceled_radio_to_checkbox_activation_survives_revision_exhaustion() {
        let mut document = Document::new();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), first).unwrap();
        document.append_child(document.root(), second).unwrap();
        document.mutation_revision = u64::MAX - 2;

        let activation = document.pre_activate_radio(second).unwrap().unwrap();
        assert_eq!(document.mutation_revision(), u64::MAX - 1);
        document
            .set_element_attribute(second, "type", "checkbox")
            .unwrap();
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.input_checkedness(first), Some(false));
        assert_eq!(document.input_checkedness(second), Some(false));
    }

    #[test]
    fn canceled_radio_activation_rolls_back_when_revision_counter_is_exhausted() {
        let mut document = Document::new();
        let first = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                ],
            )
            .unwrap();
        document.append_child(document.root(), first).unwrap();
        document.append_child(document.root(), second).unwrap();
        document.mutation_revision = u64::MAX - 1;

        let activation = document.pre_activate_radio(second).unwrap().unwrap();
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.cancel_radio_activation(activation), Ok(true));
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.input_checkedness(first), Some(true));
        assert_eq!(document.input_checkedness(second), Some(false));
    }

    #[test]
    fn checkbox_activation_respects_revision_exhaustion() {
        let mut document = Document::new();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        document.mutation_revision = u64::MAX;

        assert_eq!(
            document.toggle_checkbox_checkedness(checkbox),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.set_checkbox_checkedness(checkbox, true),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.input_checkedness(checkbox), Some(false));
        assert_eq!(document.memory_stats().checkedness_state_bytes, 0);
    }

    #[test]
    fn canceled_checkbox_activation_restores_checkedness_without_wrapping_revisions() {
        let mut document = Document::new();
        let checkbox = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "checkbox"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let activation = document
            .pre_activate_checkbox(checkbox)
            .unwrap()
            .expect("checkbox pre-activation returns a rollback token");
        assert_eq!(document.input_checkedness(checkbox), Some(false));
        assert_eq!(document.cancel_checkbox_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        document
            .set_element_attributes(checkbox, vec![Attribute::new("type", "checkbox")])
            .unwrap();
        assert_eq!(
            document.input_checkedness(checkbox),
            Some(true),
            "rollback leaves checkedness dirty so later attribute changes do not reset it"
        );

        let mut exhausted = Document::new();
        let checkbox = exhausted
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        exhausted.mutation_revision = u64::MAX - 1;
        let activation = exhausted
            .pre_activate_checkbox(checkbox)
            .unwrap()
            .expect("one revision remains for pre-activation");
        assert_eq!(exhausted.mutation_revision(), u64::MAX);
        assert_eq!(
            exhausted.cancel_checkbox_activation(activation),
            Ok(true),
            "rollback uses the pre-activation revision when no later revision is available"
        );
        assert_eq!(exhausted.mutation_revision(), u64::MAX);
        assert_eq!(exhausted.input_checkedness(checkbox), Some(false));
    }

    #[test]
    fn canceled_checkbox_activation_uses_the_current_input_type() {
        let mut document = Document::new();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();

        let activation = document.pre_activate_checkbox(checkbox).unwrap().unwrap();
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        document
            .set_element_attribute(checkbox, "type", "text")
            .unwrap();
        assert_eq!(document.input_checkedness(checkbox), None);
        assert_eq!(document.cancel_checkbox_activation(activation), Ok(false));
        document
            .set_element_attribute(checkbox, "type", "checkbox")
            .unwrap();
        assert_eq!(
            document.input_checkedness(checkbox),
            Some(true),
            "a non-checkable current type has no canceled-activation rollback branch"
        );

        let activation = document.pre_activate_checkbox(checkbox).unwrap().unwrap();
        document
            .set_element_attribute(checkbox, "type", "text")
            .unwrap();
        document
            .set_element_attribute(checkbox, "type", "checkbox")
            .unwrap();
        assert_eq!(document.cancel_checkbox_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(true));
    }

    #[test]
    fn canceled_checkbox_activation_clears_checkedness_after_type_changes_to_radio() {
        let mut document = Document::new();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        let activation = document.pre_activate_checkbox(checkbox).unwrap().unwrap();
        assert_eq!(document.input_checkedness(checkbox), Some(true));
        document
            .set_element_attribute(checkbox, "type", "radio")
            .unwrap();

        assert_eq!(document.cancel_checkbox_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(false));
    }

    #[test]
    fn canceled_checkbox_to_radio_activation_survives_revision_exhaustion() {
        let mut document = Document::new();
        let checkbox = document
            .create_element("input", vec![Attribute::new("type", "checkbox")])
            .unwrap();
        document.mutation_revision = u64::MAX - 2;
        let activation = document.pre_activate_checkbox(checkbox).unwrap().unwrap();
        document
            .set_element_attribute(checkbox, "type", "radio")
            .unwrap();
        assert_eq!(document.mutation_revision(), u64::MAX);

        assert_eq!(document.cancel_checkbox_activation(activation), Ok(true));
        assert_eq!(document.input_checkedness(checkbox), Some(false));
        assert_eq!(document.mutation_revision(), u64::MAX);
    }

    #[test]
    fn invalid_mutations_leave_revision_and_nodes_unchanged() {
        let mut document = Document::new();
        let text = document.create_text("kept").unwrap();
        let child = document.create_element("child", vec![]).unwrap();
        let before_revision = document.mutation_revision();

        assert_eq!(
            document.set_text_node_data(document.root(), "wrong node kind"),
            Err(DomError::InvalidNode)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value) if &**value == "kept")
        );

        assert_eq!(
            document.insert_before(document.root(), text, child),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert_eq!(document.node(child).unwrap().parent(), None);
    }

    #[test]
    fn revision_exhaustion_rejects_effective_mutations_atomically() {
        let mut document = Document::new();
        let text = document.create_text("kept").unwrap();
        let child = document.create_element("child", vec![]).unwrap();
        let boolean_attribute = document
            .create_element("input", vec![Attribute::new("disabled", "false")])
            .unwrap();
        let text_input = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "text"),
                    Attribute::new("value", "live"),
                ],
            )
            .unwrap();
        assert_eq!(document.set_text_input_value(text_input, "dirty"), Ok(true));
        let node_count = document.len();
        let memory_stats = document.memory_stats();
        document.mutation_revision = u64::MAX;

        assert_eq!(
            document.set_text_node_data(text, "changed"),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.append_child(document.root(), child),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.create_element("blocked", vec![]),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.set_element_boolean_attribute(boolean_attribute, "disabled", true),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.set_element_attribute(boolean_attribute, "disabled", "true"),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.remove_element_attribute(boolean_attribute, "disabled"),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.toggle_element_attribute(boolean_attribute, "aria-hidden", Some(true)),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(
            document.delete_text_input_grapheme_backward(text_input),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.len(), node_count);
        assert_eq!(document.node(child).unwrap().parent(), None);
        assert_eq!(document.memory_stats(), memory_stats);
        assert!(matches!(
            document.node(boolean_attribute).unwrap().kind(),
            NodeKind::Element(data)
                if data.attributes == [Attribute::new("disabled", "false")]
        ));
        assert!(
            matches!(document.node(text).unwrap().kind(), NodeKind::Text(value) if &**value == "kept")
        );
        assert_eq!(
            document.text_input_value(text_input).as_deref(),
            Some("dirty")
        );
    }

    #[test]
    fn memory_stats_account_for_node_and_attribute_buffers_and_payloads() {
        let mut document = Document::new();
        let element = document
            .create_element("article", vec![Attribute::new("class", "story")])
            .unwrap();
        let text = document.create_text("hello").unwrap();
        document.append_child(document.root(), element).unwrap();
        document.append_child(element, text).unwrap();

        let stats = document.memory_stats();
        assert_eq!(stats.node_count, 3);
        assert_eq!(stats.attribute_count, 1);
        assert_eq!(
            stats.node_buffer_capacity_bytes,
            document.nodes.capacity() * std::mem::size_of::<super::Node>()
        );
        assert_eq!(
            stats.attribute_buffer_capacity_bytes,
            std::mem::size_of::<Attribute>()
        );
        assert_eq!(
            stats.string_payload_bytes,
            "article".len() + "class".len() + 5 + 5
        );
        assert_eq!(
            stats.accounted_bytes(),
            stats.node_buffer_capacity_bytes
                + stats.attribute_buffer_capacity_bytes
                + stats.string_payload_bytes
        );
    }

    #[test]
    fn append_rejects_self_parenting_without_mutating_links() {
        let mut document = Document::new();
        let element = document.create_element("div", vec![]).unwrap();

        assert_eq!(
            document.append_child(element, element),
            Err(DomError::InvalidParent)
        );
        let node = document.node(element).unwrap();
        assert_eq!(node.parent(), None);
        assert_eq!(node.first_child(), None);
    }

    #[test]
    fn insert_before_preserves_sibling_order_and_rejects_wrong_parent() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let last = document.create_element("last", vec![]).unwrap();
        let inserted = document.create_element("inserted", vec![]).unwrap();
        let other_parent = document.create_element("other", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document
            .append_child(document.root(), other_parent)
            .unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, last).unwrap();

        let before_revision = document.mutation_revision();
        document.insert_before(parent, last, inserted).unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![first, inserted, last]
        );
        assert_eq!(
            document.insert_before(other_parent, last, first),
            Err(DomError::InvalidParent)
        );
    }

    #[test]
    fn insert_before_rejects_revision_exhaustion_without_mutating_tree() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let reference = document.create_element("reference", vec![]).unwrap();
        let child = document.create_element("child", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, reference).unwrap();
        document.mutation_revision = u64::MAX;

        assert_eq!(
            document.insert_before(parent, reference, child),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(
            document.node(parent).unwrap().first_child(),
            Some(reference)
        );
        assert_eq!(document.node(reference).unwrap().parent(), Some(parent));
        assert_eq!(document.node(reference).unwrap().next_sibling(), None);
        assert_eq!(document.node(child).unwrap().parent(), None);
        assert_eq!(document.node(child).unwrap().next_sibling(), None);
    }

    #[test]
    fn insert_before_with_predecessor_checks_and_preserves_the_cursor() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let reference = document.create_element("reference", vec![]).unwrap();
        let inserted = document.create_element("inserted", vec![]).unwrap();
        let stale = document.create_element("stale", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, reference).unwrap();

        let before_revision = document.mutation_revision();
        assert_eq!(
            document.insert_before_with_predecessor(parent, reference, None, stale),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.mutation_revision(), before_revision);
        assert_eq!(document.node(stale).unwrap().parent(), None);
        let before_revision = document.mutation_revision();
        document
            .insert_before_with_predecessor(parent, reference, Some(first), inserted)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![first, inserted, reference]
        );
        assert_eq!(
            document.node(inserted).unwrap().previous_sibling(),
            Some(first)
        );
        assert_eq!(
            document.node(reference).unwrap().previous_sibling(),
            Some(inserted)
        );

        let after_first = document.create_element("after-first", vec![]).unwrap();
        let before_revision = document.mutation_revision();
        document
            .insert_before_with_predecessor(parent, first, None, after_first)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![after_first, first, inserted, reference]
        );
        assert_eq!(document.node(after_first).unwrap().previous_sibling(), None);
        assert_eq!(
            document.node(first).unwrap().previous_sibling(),
            Some(after_first)
        );
    }

    #[test]
    fn append_rejects_ancestor_cycles_without_mutating_links() {
        let mut document = Document::new();
        let ancestor = document.create_element("div", vec![]).unwrap();
        let child = document.create_element("span", vec![]).unwrap();
        document.append_child(ancestor, child).unwrap();

        assert_eq!(
            document.append_child(child, ancestor),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.node(ancestor).unwrap().parent(), None);
        assert_eq!(document.node(child).unwrap().parent(), Some(ancestor));
        assert_eq!(document.children(ancestor).collect::<Vec<_>>(), vec![child]);
        assert_eq!(document.children(child).next(), None);
    }

    #[test]
    fn text_nodes_cannot_have_children() {
        let mut document = Document::new();
        let text = document.create_text("text").unwrap();
        let child = document.create_element("div", vec![]).unwrap();

        assert_eq!(
            document.append_child(text, child),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.node(child).unwrap().parent(), None);
    }

    #[test]
    fn remove_child_preserves_subtrees_and_repairs_parent_sibling_links() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let middle = document.create_element("middle", vec![]).unwrap();
        let nested = document.create_element("nested", vec![]).unwrap();
        let nested_last = document.create_element("nested-last", vec![]).unwrap();
        let last = document.create_element("last", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, middle).unwrap();
        document.append_child(middle, nested).unwrap();
        document.append_child(middle, nested_last).unwrap();
        document.append_child(parent, last).unwrap();

        let before_revision = document.mutation_revision();
        document.remove_child(parent, middle).unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![first, last]
        );
        assert_eq!(document.node(first).unwrap().next_sibling(), Some(last));
        assert_eq!(document.node(first).unwrap().previous_sibling(), None);
        assert_eq!(document.node(last).unwrap().next_sibling(), None);
        assert_eq!(document.node(last).unwrap().previous_sibling(), Some(first));
        assert_eq!(document.node(middle).unwrap().parent(), None);
        assert_eq!(document.node(middle).unwrap().previous_sibling(), None);
        assert_eq!(document.node(middle).unwrap().next_sibling(), None);
        assert_eq!(document.node(middle).unwrap().first_child(), Some(nested));
        assert_eq!(document.node(nested).unwrap().parent(), Some(middle));
        assert_eq!(document.node(nested).unwrap().previous_sibling(), None);
        assert_eq!(
            document.node(nested_last).unwrap().previous_sibling(),
            Some(nested)
        );

        document.remove_child(parent, first).unwrap();
        assert_eq!(document.node(parent).unwrap().first_child(), Some(last));
        assert_eq!(document.node(parent).unwrap().last_child, Some(last));
        assert_eq!(document.node(last).unwrap().previous_sibling(), None);
        document.remove_child(parent, last).unwrap();
        assert_eq!(document.node(parent).unwrap().first_child(), None);
        assert_eq!(document.node(parent).unwrap().last_child, None);

        let only = document.create_element("only", vec![]).unwrap();
        document.append_child(parent, only).unwrap();
        document.remove_child(parent, only).unwrap();
        assert_eq!(document.node(parent).unwrap().first_child(), None);
        assert_eq!(document.node(parent).unwrap().last_child, None);
    }

    #[test]
    fn remove_child_rejects_nonchildren_and_revision_exhaustion_atomically() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let other_parent = document.create_element("other", vec![]).unwrap();
        let child = document.create_element("child", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document
            .append_child(document.root(), other_parent)
            .unwrap();
        document.append_child(parent, child).unwrap();
        let revision = document.mutation_revision();

        assert_eq!(
            document.remove_child(other_parent, child),
            Err(DomError::NotFoundChild)
        );
        assert_eq!(
            document.remove_child(parent, document.root()),
            Err(DomError::NotFoundChild)
        );
        assert_eq!(
            document.remove_child(parent, NodeId::from_index(10_000).unwrap()),
            Err(DomError::InvalidNode)
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(document.node(child).unwrap().parent(), Some(parent));
        assert_eq!(document.node(parent).unwrap().first_child(), Some(child));

        document.mutation_revision = u64::MAX;
        assert_eq!(
            document.remove_child(parent, child),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.node(child).unwrap().parent(), Some(parent));
        assert_eq!(document.node(parent).unwrap().first_child(), Some(child));
    }

    #[test]
    fn replace_children_with_text_detaches_subtrees_and_preserves_their_data() {
        let mut document = Document::new();
        let parent = document.create_element("div", Vec::new()).unwrap();
        let first = document.create_text("first").unwrap();
        let nested = document.create_element("span", Vec::new()).unwrap();
        let nested_text = document.create_text("nested").unwrap();
        let last = document.create_text("last").unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, nested).unwrap();
        document.append_child(nested, nested_text).unwrap();
        document.append_child(parent, last).unwrap();
        let before_revision = document.mutation_revision();
        let before_stats = document.memory_stats();

        document
            .replace_children_with_text(parent, "replacement")
            .unwrap();

        let replacement = document.node(parent).unwrap().first_child().unwrap();
        assert_eq!(
            document.node(parent).unwrap().last_child(),
            Some(replacement)
        );
        assert!(matches!(
            document.node(replacement).unwrap().kind(),
            NodeKind::Text(text) if &**text == "replacement"
        ));
        assert_eq!(document.node(replacement).unwrap().parent(), Some(parent));
        assert_eq!(document.node(parent).unwrap().previous_sibling(), None);
        assert_eq!(document.node(parent).unwrap().next_sibling(), None);
        for detached in [first, nested, last] {
            let node = document.node(detached).unwrap();
            assert_eq!(node.parent(), None);
            assert_eq!(node.previous_sibling(), None);
            assert_eq!(node.next_sibling(), None);
        }
        assert!(matches!(
            document.node(first).unwrap().kind(),
            NodeKind::Text(text) if &**text == "first"
        ));
        assert_eq!(
            document.node(nested).unwrap().first_child(),
            Some(nested_text)
        );
        assert_eq!(document.node(nested_text).unwrap().parent(), Some(nested));
        assert_eq!(
            document.memory_stats().node_count,
            before_stats.node_count + 1
        );
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            before_stats.string_payload_bytes + "replacement".len()
        );
        assert_eq!(document.mutation_revision(), before_revision + 3);
    }

    #[test]
    fn replace_children_with_empty_text_detaches_children_without_allocating_a_node() {
        let mut document = Document::new();
        let parent = document.create_element("div", Vec::new()).unwrap();
        let first = document.create_text("first").unwrap();
        let last = document.create_text("last").unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, last).unwrap();
        let before_revision = document.mutation_revision();
        let before_stats = document.memory_stats();

        document.replace_children_with_text(parent, "").unwrap();

        assert_eq!(document.node(parent).unwrap().first_child(), None);
        assert_eq!(document.node(parent).unwrap().last_child(), None);
        assert_eq!(document.node(first).unwrap().parent(), None);
        assert_eq!(document.node(last).unwrap().parent(), None);
        assert_eq!(document.memory_stats().node_count, before_stats.node_count);
        assert_eq!(
            document.memory_stats().string_payload_bytes,
            before_stats.string_payload_bytes
        );
        assert_eq!(document.mutation_revision(), before_revision + 1);

        let empty_revision = document.mutation_revision();
        document.replace_children_with_text(parent, "").unwrap();
        assert_eq!(document.mutation_revision(), empty_revision);
    }

    #[test]
    fn replace_children_with_node_preserves_order_subtrees_and_one_revision() {
        let mut document = Document::new();
        let parent = document.create_element("div", Vec::new()).unwrap();
        let first = document.create_text("first").unwrap();
        let old_subtree = document.create_element("span", Vec::new()).unwrap();
        let old_nested = document.create_element("em", Vec::new()).unwrap();
        let old_nested_text = document.create_text("retained").unwrap();
        let last = document.create_text("last").unwrap();
        let replacement = document.create_element("article", Vec::new()).unwrap();
        let replacement_text = document.create_text("replacement").unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, old_subtree).unwrap();
        document.append_child(old_subtree, old_nested).unwrap();
        document.append_child(old_nested, old_nested_text).unwrap();
        document.append_child(parent, last).unwrap();
        document
            .append_child(replacement, replacement_text)
            .unwrap();
        let before_revision = document.mutation_revision();
        let before_stats = document.memory_stats();

        document
            .replace_children_with_node(parent, replacement)
            .unwrap();

        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![replacement]
        );
        assert_eq!(
            document.node(parent).unwrap().first_child(),
            Some(replacement)
        );
        assert_eq!(
            document.node(parent).unwrap().last_child(),
            Some(replacement)
        );
        assert_eq!(document.node(replacement).unwrap().parent(), Some(parent));
        assert_eq!(document.node(replacement).unwrap().previous_sibling(), None);
        assert_eq!(document.node(replacement).unwrap().next_sibling(), None);
        assert_eq!(
            document.node(replacement).unwrap().first_child(),
            Some(replacement_text)
        );
        assert_eq!(
            document.node(replacement_text).unwrap().parent(),
            Some(replacement)
        );
        for detached in [first, old_subtree, last] {
            let node = document.node(detached).unwrap();
            assert_eq!(node.parent(), None);
            assert_eq!(node.previous_sibling(), None);
            assert_eq!(node.next_sibling(), None);
        }
        assert_eq!(
            document.node(old_subtree).unwrap().first_child(),
            Some(old_nested)
        );
        assert_eq!(
            document.node(old_nested).unwrap().parent(),
            Some(old_subtree)
        );
        assert_eq!(
            document.node(old_nested).unwrap().first_child(),
            Some(old_nested_text)
        );
        assert_eq!(
            document.node(old_nested_text).unwrap().parent(),
            Some(old_nested)
        );
        let after_stats = document.memory_stats();
        assert_eq!(after_stats.node_count, before_stats.node_count);
        assert_eq!(
            after_stats.string_payload_bytes,
            before_stats.string_payload_bytes
        );

        let empty_parent = document.create_element("section", Vec::new()).unwrap();
        let empty_replacement = document.create_text("empty parent insertion").unwrap();
        let before_empty_revision = document.mutation_revision();
        document
            .replace_children_with_node(empty_parent, empty_replacement)
            .unwrap();
        assert_eq!(document.mutation_revision(), before_empty_revision + 1);
        assert_eq!(
            document.node(empty_parent).unwrap().first_child(),
            Some(empty_replacement)
        );
        assert_eq!(
            document.node(empty_parent).unwrap().last_child(),
            Some(empty_replacement)
        );
    }

    #[test]
    fn replace_children_with_node_updates_textarea_radio_and_select_state() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", Vec::new()).unwrap();
        let old_wrapper = document.create_element("div", Vec::new()).unwrap();
        let old_text = document.create_text("old default").unwrap();
        let new_wrapper = document.create_element("div", Vec::new()).unwrap();
        let new_text = document.create_text("new default").unwrap();
        let nested_textarea = document.create_element("textarea", Vec::new()).unwrap();
        let nested_text = document.create_text("nested").unwrap();
        document.append_child(document.root(), textarea).unwrap();
        document.append_child(textarea, old_wrapper).unwrap();
        document.append_child(old_wrapper, old_text).unwrap();
        document.append_child(new_wrapper, new_text).unwrap();
        document.append_child(new_wrapper, nested_textarea).unwrap();
        document.append_child(nested_textarea, nested_text).unwrap();
        document.set_text_input_caret_offset(textarea, 3).unwrap();
        let old_textarea_revision = document.textarea_value_revision(textarea).unwrap();

        document
            .replace_children_with_node(textarea, new_wrapper)
            .unwrap();

        let revision = document.mutation_revision();
        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("new defaultnested")
        );
        assert_eq!(document.text_input_caret_offset(textarea), Some(0));
        assert_eq!(document.textarea_value_revision(textarea), Some(revision));
        assert_ne!(
            document.textarea_value_revision(textarea),
            Some(old_textarea_revision)
        );
        assert!(!document.node(old_wrapper).unwrap().has_textarea_ancestor);
        assert!(!document.node(old_text).unwrap().has_textarea_ancestor);
        assert!(document.node(new_wrapper).unwrap().has_textarea_ancestor);
        assert!(document.node(new_text).unwrap().has_textarea_ancestor);
        assert!(document.node(nested_text).unwrap().has_textarea_ancestor);

        let dirty_textarea = document.create_element("textarea", Vec::new()).unwrap();
        let dirty_old_text = document.create_text("old").unwrap();
        let dirty_new_text = document.create_text("new default").unwrap();
        document
            .append_child(document.root(), dirty_textarea)
            .unwrap();
        document
            .append_child(dirty_textarea, dirty_old_text)
            .unwrap();
        document
            .set_text_input_value(dirty_textarea, "live value")
            .unwrap();
        document
            .set_text_input_caret_offset(dirty_textarea, 2)
            .unwrap();
        document
            .replace_children_with_node(dirty_textarea, dirty_new_text)
            .unwrap();
        assert_eq!(
            document.text_input_value(dirty_textarea).as_deref(),
            Some("live value")
        );
        assert_eq!(document.text_input_caret_offset(dirty_textarea), Some(2));
        assert_eq!(
            document.node(dirty_textarea).unwrap().first_child(),
            Some(dirty_new_text)
        );

        let outer = document.create_element("div", Vec::new()).unwrap();
        let radio_parent = document.create_element("section", Vec::new()).unwrap();
        let old_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let checked_peer = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let replacement_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), outer).unwrap();
        document.append_child(outer, radio_parent).unwrap();
        document.append_child(radio_parent, old_radio).unwrap();
        document.append_child(outer, checked_peer).unwrap();
        assert_eq!(document.input_checkedness(checked_peer), Some(true));
        document
            .replace_children_with_node(radio_parent, replacement_radio)
            .unwrap();
        assert_eq!(document.node(old_radio).unwrap().parent(), None);
        assert_eq!(document.input_checkedness(checked_peer), Some(false));
        assert_eq!(document.input_checkedness(replacement_radio), Some(true));

        let owner_parent = document.create_element("div", Vec::new()).unwrap();
        let old_owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let new_owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let owned_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "owned"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), owner_parent)
            .unwrap();
        document.append_child(owner_parent, old_owner).unwrap();
        document.append_child(document.root(), owned_radio).unwrap();
        assert_eq!(
            document.radio_group_key(owned_radio).unwrap().1,
            Some(old_owner)
        );
        document
            .replace_children_with_node(owner_parent, new_owner)
            .unwrap();
        assert_eq!(document.node(old_owner).unwrap().parent(), None);
        assert_eq!(
            document.radio_group_key(owned_radio).unwrap().1,
            Some(new_owner)
        );

        let select = document.create_element("select", Vec::new()).unwrap();
        let old_option = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        let new_group = document.create_element("optgroup", Vec::new()).unwrap();
        let new_option = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, old_option).unwrap();
        document.append_child(new_group, new_option).unwrap();
        assert_eq!(document.select_selected_option(select), Some(old_option));
        document
            .replace_children_with_node(select, new_group)
            .unwrap();
        assert_eq!(document.node(old_option).unwrap().parent(), None);
        assert_eq!(document.select_selected_option(select), Some(new_option));
    }

    #[test]
    fn replace_children_with_node_rejects_invalid_trees_and_revision_exhaustion_atomically() {
        let mut document = Document::new();
        let parent = document.create_element("div", Vec::new()).unwrap();
        let original = document.create_text("original").unwrap();
        let attached_parent = document.create_element("aside", Vec::new()).unwrap();
        let attached = document.create_element("b", Vec::new()).unwrap();
        let detached = document.create_element("strong", Vec::new()).unwrap();
        let text_parent = document.create_text("text parent").unwrap();
        let cycle_root = document.create_element("article", Vec::new()).unwrap();
        let cycle_parent = document.create_element("section", Vec::new()).unwrap();
        let cycle_child = document.create_text("cycle child").unwrap();
        document.append_child(parent, original).unwrap();
        document.append_child(attached_parent, attached).unwrap();
        document.append_child(cycle_root, cycle_parent).unwrap();
        document.append_child(cycle_parent, cycle_child).unwrap();
        let revision = document.mutation_revision();
        let invalid_node = NodeId::from_index(document.nodes.len() + 1).unwrap();

        assert_eq!(
            document.replace_children_with_node(document.root(), detached),
            Err(DomError::InvalidParent)
        );
        assert_eq!(
            document.replace_children_with_node(text_parent, detached),
            Err(DomError::InvalidParent)
        );
        assert_eq!(
            document.replace_children_with_node(parent, document.root()),
            Err(DomError::InvalidParent)
        );
        assert_eq!(
            document.replace_children_with_node(parent, attached),
            Err(DomError::AlreadyParented)
        );
        assert_eq!(
            document.replace_children_with_node(parent, parent),
            Err(DomError::InvalidParent)
        );
        assert_eq!(
            document.replace_children_with_node(cycle_parent, cycle_root),
            Err(DomError::InvalidParent)
        );
        assert_eq!(
            document.replace_children_with_node(parent, invalid_node),
            Err(DomError::InvalidNode)
        );
        assert_eq!(
            document.replace_children_with_node(invalid_node, detached),
            Err(DomError::InvalidNode)
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(document.node(parent).unwrap().first_child(), Some(original));
        assert_eq!(document.node(original).unwrap().parent(), Some(parent));
        assert_eq!(
            document.node(attached).unwrap().parent(),
            Some(attached_parent)
        );
        assert_eq!(document.node(detached).unwrap().parent(), None);
        assert_eq!(document.node(cycle_root).unwrap().parent(), None);

        document.mutation_revision = u64::MAX;
        assert_eq!(
            document.replace_children_with_node(parent, detached),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.node(parent).unwrap().first_child(), Some(original));
        assert_eq!(document.node(original).unwrap().parent(), Some(parent));
        assert_eq!(document.node(detached).unwrap().parent(), None);
    }

    #[test]
    fn replace_children_with_node_rejects_inconsistent_existing_sibling_links() {
        let mut document = Document::new();
        let parent = document.create_element("div", Vec::new()).unwrap();
        let first = document.create_text("first").unwrap();
        let last = document.create_text("last").unwrap();
        let replacement = document.create_element("b", Vec::new()).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, last).unwrap();
        document.nodes[last.index()].previous_sibling = None;
        let revision = document.mutation_revision();

        assert_eq!(
            document.replace_children_with_node(parent, replacement),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(document.node(parent).unwrap().first_child(), Some(first));
        assert_eq!(document.node(parent).unwrap().last_child(), Some(last));
        assert_eq!(document.node(replacement).unwrap().parent(), None);
    }

    #[test]
    fn replace_children_with_text_updates_textarea_and_radio_derived_state() {
        let mut document = Document::new();
        let textarea = document.create_element("textarea", Vec::new()).unwrap();
        let default_text = document.create_text("old default").unwrap();
        document.append_child(textarea, default_text).unwrap();
        document.append_child(document.root(), textarea).unwrap();
        let textarea_revision = document.textarea_value_revision(textarea).unwrap();

        document
            .replace_children_with_text(textarea, "new default")
            .unwrap();

        assert_eq!(
            document.textarea_value(textarea).as_deref(),
            Some("new default")
        );
        assert_ne!(
            document.textarea_value_revision(textarea),
            Some(textarea_revision)
        );
        assert_eq!(
            document.node(default_text).unwrap().parent(),
            None,
            "the removed default remains detached in the arena"
        );

        let radio_parent = document.create_element("div", Vec::new()).unwrap();
        let first_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), radio_parent)
            .unwrap();
        document.append_child(radio_parent, first_radio).unwrap();
        document.append_child(radio_parent, second_radio).unwrap();
        let first_radio_checked = document.input_checkedness(first_radio).unwrap();
        let second_radio_checked = document.input_checkedness(second_radio).unwrap();
        assert_ne!(first_radio_checked, second_radio_checked);

        document
            .replace_children_with_text(radio_parent, "radios removed")
            .unwrap();

        let connected_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document
            .append_child(document.root(), connected_radio)
            .unwrap();
        assert_eq!(
            document.input_checkedness(first_radio),
            Some(first_radio_checked)
        );
        assert_eq!(
            document.input_checkedness(second_radio),
            Some(second_radio_checked)
        );
        assert_eq!(document.input_checkedness(connected_radio), Some(true));

        let select = document
            .create_element("select", vec![Attribute::new("size", "2")])
            .unwrap();
        let option = document
            .create_element("option", vec![Attribute::new("id", "selected")])
            .unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, option).unwrap();
        assert_eq!(document.set_option_selected(option, true), Ok(true));
        assert_eq!(document.select_selected_option(select), Some(option));

        document
            .replace_children_with_text(select, "selection cleared")
            .unwrap();
        assert_eq!(document.select_selected_option(select), None);
        assert_eq!(document.node(option).unwrap().parent(), None);
        document.append_child(select, option).unwrap();
        assert_eq!(document.select_selected_option(select), Some(option));
    }

    #[test]
    fn replace_children_with_text_checks_all_limits_before_mutating() {
        let mut node_limited = Document::with_limits(DocumentLimits {
            max_nodes: 3,
            max_attributes: 10,
            max_string_payload_bytes: 64,
        })
        .unwrap();
        let parent = node_limited.create_element("div", Vec::new()).unwrap();
        let child = node_limited.create_text("old").unwrap();
        node_limited.append_child(parent, child).unwrap();
        let node_limited_revision = node_limited.mutation_revision();
        assert_eq!(
            node_limited.replace_children_with_text(parent, "new"),
            Err(DomError::NodeLimitExceeded)
        );
        assert_eq!(node_limited.mutation_revision(), node_limited_revision);
        assert_eq!(
            node_limited.node(parent).unwrap().first_child(),
            Some(child)
        );
        assert_eq!(node_limited.node(child).unwrap().parent(), Some(parent));
        assert_eq!(node_limited.memory_stats().node_count, 3);
        assert_eq!(
            node_limited.memory_stats().string_payload_bytes,
            "divold".len()
        );

        let mut string_limited = Document::with_limits(DocumentLimits {
            max_nodes: 10,
            max_attributes: 10,
            max_string_payload_bytes: 6,
        })
        .unwrap();
        let parent = string_limited.create_element("div", Vec::new()).unwrap();
        let child = string_limited.create_text("old").unwrap();
        string_limited.append_child(parent, child).unwrap();
        let string_limited_revision = string_limited.mutation_revision();
        assert_eq!(
            string_limited.replace_children_with_text(parent, "new"),
            Err(DomError::StringPayloadLimitExceeded)
        );
        assert_eq!(string_limited.mutation_revision(), string_limited_revision);
        assert_eq!(
            string_limited.node(parent).unwrap().first_child(),
            Some(child)
        );
        assert_eq!(string_limited.node(child).unwrap().parent(), Some(parent));
        assert_eq!(
            string_limited.memory_stats().string_payload_bytes,
            "divold".len()
        );

        let mut per_call_limited = Document::new();
        let parent = per_call_limited.create_element("div", Vec::new()).unwrap();
        let child = per_call_limited.create_text("old").unwrap();
        per_call_limited.append_child(parent, child).unwrap();
        let per_call_revision = per_call_limited.mutation_revision();
        let oversized = "x".repeat(MAX_TEXT_NODE_DATA_BYTES + 1);
        assert_eq!(
            per_call_limited.replace_children_with_text(parent, &oversized),
            Err(DomError::TextDataTooLarge)
        );
        assert_eq!(per_call_limited.mutation_revision(), per_call_revision);
        assert_eq!(
            per_call_limited.node(parent).unwrap().first_child(),
            Some(child)
        );
        assert_eq!(per_call_limited.node(child).unwrap().parent(), Some(parent));

        let mut exhausted = Document::new();
        let parent = exhausted.create_element("div", Vec::new()).unwrap();
        let child = exhausted.create_text("old").unwrap();
        exhausted.append_child(parent, child).unwrap();
        exhausted.mutation_revision = u64::MAX - 2;
        assert_eq!(
            exhausted.replace_children_with_text(parent, "new"),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(exhausted.mutation_revision(), u64::MAX - 2);
        assert_eq!(exhausted.node(parent).unwrap().first_child(), Some(child));
        assert_eq!(exhausted.node(child).unwrap().parent(), Some(parent));
        assert_eq!(exhausted.memory_stats().node_count, 3);
    }

    #[test]
    fn previous_sibling_and_last_child_follow_live_tree_links() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        assert_eq!(document.node(parent).unwrap().last_child(), None);

        let first = document.create_element("first", vec![]).unwrap();
        let middle = document.create_element("middle", vec![]).unwrap();
        let last = document.create_element("last", vec![]).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, middle).unwrap();
        document.append_child(parent, last).unwrap();

        assert_eq!(document.node(parent).unwrap().last_child(), Some(last));
        assert_eq!(document.node(first).unwrap().previous_sibling(), None);
        assert_eq!(
            document.node(middle).unwrap().previous_sibling(),
            Some(first)
        );
        assert_eq!(
            document.node(last).unwrap().previous_sibling(),
            Some(middle)
        );
        assert_eq!(document.previous_sibling(first), None);
        assert_eq!(document.previous_sibling(middle), Some(first));
        assert_eq!(document.previous_sibling(last), Some(middle));

        let inserted = document.create_element("inserted", vec![]).unwrap();
        document.insert_before(parent, first, inserted).unwrap();
        assert_eq!(document.node(inserted).unwrap().previous_sibling(), None);
        assert_eq!(
            document.node(first).unwrap().previous_sibling(),
            Some(inserted)
        );

        let inserted_before_last = document
            .create_element("inserted-before-last", vec![])
            .unwrap();
        document
            .insert_before(parent, last, inserted_before_last)
            .unwrap();
        assert_eq!(
            document
                .node(inserted_before_last)
                .unwrap()
                .previous_sibling(),
            Some(middle)
        );
        assert_eq!(
            document.node(last).unwrap().previous_sibling(),
            Some(inserted_before_last)
        );
        document.remove_child(parent, inserted_before_last).unwrap();
        assert_eq!(
            document.node(last).unwrap().previous_sibling(),
            Some(middle)
        );

        document.remove_child(parent, middle).unwrap();
        assert_eq!(document.previous_sibling(last), Some(first));
        assert_eq!(document.previous_sibling(middle), None);

        let replacement = document.create_element("replacement", vec![]).unwrap();
        document.replace_child(parent, first, replacement).unwrap();
        assert_eq!(document.previous_sibling(last), Some(replacement));
        assert_eq!(
            document.node(replacement).unwrap().previous_sibling(),
            Some(inserted)
        );
        assert_eq!(document.node(parent).unwrap().last_child(), Some(last));
        assert_eq!(document.node(first).unwrap().previous_sibling(), None);
        document.remove_child(parent, inserted).unwrap();
        assert_eq!(document.node(replacement).unwrap().previous_sibling(), None);
        assert_eq!(
            document.previous_sibling(NodeId::from_index(10_000).unwrap()),
            None
        );
    }

    #[test]
    fn replace_child_preserves_sibling_order_and_detached_subtree_links() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let first = document.create_element("first", vec![]).unwrap();
        let old = document.create_element("old", vec![]).unwrap();
        let nested = document.create_element("nested", vec![]).unwrap();
        let last = document.create_element("last", vec![]).unwrap();
        let replacement = document.create_element("replacement", vec![]).unwrap();
        document.append_child(document.root(), parent).unwrap();
        document.append_child(parent, first).unwrap();
        document.append_child(parent, old).unwrap();
        document.append_child(old, nested).unwrap();
        document.append_child(parent, last).unwrap();

        let before_revision = document.mutation_revision();
        document.replace_child(parent, old, replacement).unwrap();
        assert_eq!(document.mutation_revision(), before_revision + 1);
        assert_eq!(
            document.children(parent).collect::<Vec<_>>(),
            vec![first, replacement, last]
        );
        assert_eq!(
            document.node(replacement).unwrap().previous_sibling(),
            Some(first)
        );
        assert_eq!(
            document.node(last).unwrap().previous_sibling(),
            Some(replacement)
        );
        assert_eq!(
            document.node(first).unwrap().next_sibling(),
            Some(replacement)
        );
        assert_eq!(document.node(replacement).unwrap().parent(), Some(parent));
        assert_eq!(
            document.node(replacement).unwrap().next_sibling(),
            Some(last)
        );
        assert_eq!(document.node(old).unwrap().parent(), None);
        assert_eq!(document.node(old).unwrap().previous_sibling(), None);
        assert_eq!(document.node(old).unwrap().next_sibling(), None);
        assert_eq!(document.node(old).unwrap().first_child(), Some(nested));
        assert_eq!(document.node(nested).unwrap().parent(), Some(old));

        let new_first = document.create_element("new-first", vec![]).unwrap();
        document.replace_child(parent, first, new_first).unwrap();
        assert_eq!(
            document.node(parent).unwrap().first_child(),
            Some(new_first)
        );
        assert_eq!(
            document.node(new_first).unwrap().next_sibling(),
            Some(replacement)
        );
        assert_eq!(document.node(new_first).unwrap().previous_sibling(), None);
        assert_eq!(
            document.node(replacement).unwrap().previous_sibling(),
            Some(new_first)
        );

        let new_last = document.create_element("new-last", vec![]).unwrap();
        document.replace_child(parent, last, new_last).unwrap();
        assert_eq!(document.node(parent).unwrap().last_child, Some(new_last));
        assert_eq!(
            document.node(new_last).unwrap().previous_sibling(),
            Some(replacement)
        );
        assert_eq!(
            document.node(replacement).unwrap().next_sibling(),
            Some(new_last)
        );
        assert_eq!(document.node(new_last).unwrap().next_sibling(), None);

        let single_parent = document.create_element("single-parent", vec![]).unwrap();
        let only = document.create_element("only", vec![]).unwrap();
        let only_replacement = document.create_element("only-replacement", vec![]).unwrap();
        document
            .append_child(document.root(), single_parent)
            .unwrap();
        document.append_child(single_parent, only).unwrap();
        document
            .replace_child(single_parent, only, only_replacement)
            .unwrap();
        assert_eq!(
            document.node(single_parent).unwrap().first_child(),
            Some(only_replacement)
        );
        assert_eq!(
            document.node(single_parent).unwrap().last_child,
            Some(only_replacement)
        );
        assert_eq!(document.node(only).unwrap().parent(), None);
    }

    #[test]
    fn replace_child_rejects_invalid_trees_and_revision_exhaustion_atomically() {
        let mut document = Document::new();
        let parent = document.create_element("parent", vec![]).unwrap();
        let other_parent = document.create_element("other-parent", vec![]).unwrap();
        let text_parent = document.create_text("text").unwrap();
        let old = document.create_element("old", vec![]).unwrap();
        let foreign = document.create_element("foreign", vec![]).unwrap();
        let attached_replacement = document.create_element("attached", vec![]).unwrap();
        let detached_replacement = document.create_element("detached", vec![]).unwrap();
        let replacement_descendant = document
            .create_element("replacement-descendant", vec![])
            .unwrap();
        document.append_child(document.root(), parent).unwrap();
        document
            .append_child(document.root(), other_parent)
            .unwrap();
        document.append_child(parent, old).unwrap();
        document.append_child(other_parent, foreign).unwrap();
        document
            .append_child(other_parent, attached_replacement)
            .unwrap();
        document
            .append_child(detached_replacement, replacement_descendant)
            .unwrap();

        let cycle_root = document.create_element("cycle-root", vec![]).unwrap();
        let cycle_parent = document.create_element("cycle-parent", vec![]).unwrap();
        let cycle_old = document.create_element("cycle-old", vec![]).unwrap();
        document.append_child(cycle_root, cycle_parent).unwrap();
        document.append_child(cycle_parent, cycle_old).unwrap();

        let revision = document.mutation_revision();
        assert_eq!(
            document.replace_child(parent, foreign, detached_replacement),
            Err(DomError::NotFoundChild)
        );
        assert_eq!(
            document.replace_child(text_parent, old, detached_replacement),
            Err(DomError::InvalidParent)
        );
        assert_eq!(
            document.replace_child(parent, old, attached_replacement),
            Err(DomError::AlreadyParented)
        );
        assert_eq!(
            document.replace_child(cycle_parent, cycle_old, cycle_root),
            Err(DomError::InvalidParent)
        );
        assert_eq!(document.mutation_revision(), revision);
        assert_eq!(document.node(parent).unwrap().first_child(), Some(old));
        assert_eq!(document.node(old).unwrap().parent(), Some(parent));
        assert_eq!(document.node(detached_replacement).unwrap().parent(), None);
        assert_eq!(
            document.node(detached_replacement).unwrap().first_child(),
            Some(replacement_descendant)
        );
        assert_eq!(document.node(cycle_root).unwrap().parent(), None);
        assert_eq!(
            document.node(cycle_parent).unwrap().parent(),
            Some(cycle_root)
        );
        assert_eq!(
            document.node(cycle_old).unwrap().parent(),
            Some(cycle_parent)
        );

        document.mutation_revision = u64::MAX;
        assert_eq!(
            document.replace_child(parent, old, detached_replacement),
            Err(DomError::MutationRevisionExhausted)
        );
        assert_eq!(document.mutation_revision(), u64::MAX);
        assert_eq!(document.node(parent).unwrap().first_child(), Some(old));
        assert_eq!(document.node(parent).unwrap().last_child, Some(old));
        assert_eq!(document.node(old).unwrap().parent(), Some(parent));
        assert_eq!(document.node(old).unwrap().next_sibling(), None);
        assert_eq!(document.node(detached_replacement).unwrap().parent(), None);
        assert_eq!(
            document.node(detached_replacement).unwrap().next_sibling(),
            None
        );
        assert_eq!(
            document.node(detached_replacement).unwrap().first_child(),
            Some(replacement_descendant)
        );
    }

    #[test]
    fn removing_subtree_recomputes_textarea_ancestor_state_and_invalidates_value_cache() {
        let mut document = Document::new();
        let outer = document.create_element("textarea", vec![]).unwrap();
        let wrapper = document.create_element("div", vec![]).unwrap();
        let text = document.create_text("value").unwrap();
        let nested = document.create_element("textarea", vec![]).unwrap();
        let nested_text = document.create_text("inner").unwrap();
        document.append_child(document.root(), outer).unwrap();
        document.append_child(outer, wrapper).unwrap();
        document.append_child(wrapper, text).unwrap();
        document.append_child(wrapper, nested).unwrap();
        document.append_child(nested, nested_text).unwrap();
        document.set_text_input_caret_offset(outer, 1).unwrap();
        assert_eq!(document.text_input_caret_offset(outer), Some(1));
        assert!(document.node(text).unwrap().has_textarea_ancestor);
        assert!(document.node(nested_text).unwrap().has_textarea_ancestor);

        document.remove_child(outer, wrapper).unwrap();
        let revision = document.mutation_revision();
        assert_eq!(document.text_input_caret_offset(outer), Some(0));
        assert_eq!(document.text_input_value(outer).as_deref(), Some(""));
        assert_eq!(
            document
                .textarea_value_revisions
                .as_ref()
                .and_then(|revisions| revisions.values.get(&outer)),
            Some(&revision)
        );
        assert!(!document.node(wrapper).unwrap().has_textarea_ancestor);
        assert!(!document.node(text).unwrap().has_textarea_ancestor);
        assert!(!document.node(nested).unwrap().has_textarea_ancestor);
        assert!(document.node(nested_text).unwrap().has_textarea_ancestor);
    }

    #[test]
    fn removal_normalizes_disconnected_radio_groups_and_rebuilds_referenced_form_owners() {
        let mut document = Document::new();
        let first_form = document
            .create_element("form", vec![Attribute::new("id", "first")])
            .unwrap();
        let second_form = document
            .create_element("form", vec![Attribute::new("id", "second")])
            .unwrap();
        let wrapper = document.create_element("div", vec![]).unwrap();
        let first_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "group"),
                    Attribute::new("form", "first"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let second_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "group"),
                    Attribute::new("form", "second"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), first_form).unwrap();
        document.append_child(document.root(), second_form).unwrap();
        document.append_child(document.root(), wrapper).unwrap();
        document.append_child(wrapper, first_radio).unwrap();
        document.append_child(wrapper, second_radio).unwrap();
        assert_eq!(document.input_checkedness(first_radio), Some(true));
        assert_eq!(document.input_checkedness(second_radio), Some(true));

        document.remove_child(document.root(), wrapper).unwrap();
        assert_eq!(document.input_checkedness(first_radio), Some(true));
        assert_eq!(document.input_checkedness(second_radio), Some(false));

        let mut owner_document = Document::new();
        let first_owner = owner_document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let next_owner = owner_document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let radio = owner_document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "group"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        owner_document
            .append_child(owner_document.root(), first_owner)
            .unwrap();
        owner_document
            .append_child(owner_document.root(), next_owner)
            .unwrap();
        owner_document
            .append_child(owner_document.root(), radio)
            .unwrap();
        assert_eq!(
            owner_document.radio_group_key(radio).unwrap().1,
            Some(first_owner)
        );
        owner_document
            .remove_child(owner_document.root(), first_owner)
            .unwrap();
        assert_eq!(
            owner_document.radio_group_key(radio).unwrap().1,
            Some(next_owner)
        );
    }

    #[test]
    fn removing_and_reattaching_option_updates_clean_selectedness() {
        let mut document = Document::new();
        let select = document.create_element("select", vec![]).unwrap();
        let option = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, option).unwrap();
        assert_eq!(document.select_selected_option(select), Some(option));

        document.remove_child(select, option).unwrap();
        assert_eq!(document.select_selected_option(select), None);
        document.append_child(select, option).unwrap();
        assert_eq!(document.select_selected_option(select), Some(option));
    }

    #[test]
    fn replacing_subtree_recomputes_textarea_ancestry_and_value_cache() {
        let mut document = Document::new();
        let outer = document.create_element("textarea", vec![]).unwrap();
        let old_wrapper = document.create_element("div", vec![]).unwrap();
        let old_text = document.create_text("old").unwrap();
        let nested = document.create_element("textarea", vec![]).unwrap();
        let nested_text = document.create_text("inner").unwrap();
        let new_wrapper = document.create_element("div", vec![]).unwrap();
        let new_text = document.create_text("new").unwrap();
        document.append_child(document.root(), outer).unwrap();
        document.append_child(outer, old_wrapper).unwrap();
        document.append_child(old_wrapper, old_text).unwrap();
        document.append_child(old_wrapper, nested).unwrap();
        document.append_child(nested, nested_text).unwrap();
        document.append_child(new_wrapper, new_text).unwrap();
        document.set_text_input_caret_offset(outer, 1).unwrap();
        assert_eq!(document.text_input_caret_offset(outer), Some(1));
        assert!(document.node(old_text).unwrap().has_textarea_ancestor);
        assert!(document.node(nested_text).unwrap().has_textarea_ancestor);

        document
            .replace_child(outer, old_wrapper, new_wrapper)
            .unwrap();
        let revision = document.mutation_revision();
        assert_eq!(document.text_input_caret_offset(outer), Some(0));
        assert_eq!(document.text_input_value(outer).as_deref(), Some("new"));
        assert_eq!(
            document
                .textarea_value_revisions
                .as_ref()
                .and_then(|revisions| revisions.values.get(&outer)),
            Some(&revision)
        );
        assert!(!document.node(old_wrapper).unwrap().has_textarea_ancestor);
        assert!(!document.node(old_text).unwrap().has_textarea_ancestor);
        assert!(!document.node(nested).unwrap().has_textarea_ancestor);
        assert!(document.node(nested_text).unwrap().has_textarea_ancestor);
        assert!(document.node(new_wrapper).unwrap().has_textarea_ancestor);
        assert!(document.node(new_text).unwrap().has_textarea_ancestor);
    }

    #[test]
    fn replacing_subtree_rebuilds_form_owners_and_normalizes_radio_groups() {
        let mut document = Document::new();
        let first_owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let next_owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let replacement_owner = document
            .create_element("form", vec![Attribute::new("id", "owner")])
            .unwrap();
        let owned_radio = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "owned"),
                    Attribute::new("form", "owner"),
                ],
            )
            .unwrap();
        let radio_parent = document.create_element("div", vec![]).unwrap();
        let checked_peer = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        let old = document.create_element("old", vec![]).unwrap();
        let replacement = document
            .create_element(
                "input",
                vec![
                    Attribute::new("type", "radio"),
                    Attribute::new("name", "choice"),
                    Attribute::new("checked", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), first_owner).unwrap();
        document.append_child(document.root(), next_owner).unwrap();
        document.append_child(document.root(), owned_radio).unwrap();
        document
            .append_child(document.root(), radio_parent)
            .unwrap();
        document.append_child(radio_parent, checked_peer).unwrap();
        document.append_child(radio_parent, old).unwrap();
        assert_eq!(
            document.radio_group_key(owned_radio).unwrap().1,
            Some(first_owner)
        );
        assert_eq!(document.input_checkedness(checked_peer), Some(true));

        document
            .replace_child(document.root(), first_owner, replacement_owner)
            .unwrap();
        assert_eq!(
            document.radio_group_key(owned_radio).unwrap().1,
            Some(replacement_owner)
        );
        document
            .replace_child(radio_parent, old, replacement)
            .unwrap();
        assert_eq!(document.input_checkedness(checked_peer), Some(false));
        assert_eq!(document.input_checkedness(replacement), Some(true));
    }

    #[test]
    fn replacing_option_updates_clean_selectedness() {
        let mut document = Document::new();
        let select = document.create_element("select", vec![]).unwrap();
        let old = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        let replacement = document
            .create_element("option", vec![Attribute::new("selected", "")])
            .unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, old).unwrap();
        assert_eq!(document.select_selected_option(select), Some(old));

        document.replace_child(select, old, replacement).unwrap();
        assert_eq!(document.select_selected_option(select), Some(replacement));
        assert_eq!(document.node(old).unwrap().parent(), None);
    }
}
